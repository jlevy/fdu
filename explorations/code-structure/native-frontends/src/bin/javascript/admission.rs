//! Contextual admission shared by the opt-in JavaScript expression projections.
//!
//! Oxc's fast parser omits some await/yield restrictions in static blocks and
//! formal parameters. The semantic checker also covers binding and reference roles.

use std::{ffi::OsStr, io, path::Path};

use oxc_allocator::Allocator;
use oxc_ast::{
    AstKind,
    ast::{Program, VariableDeclarationKind},
};
use oxc_ast_visit::Visit;
use oxc_semantic::SemanticBuilder;
use oxc_span::{GetSpan, SourceType};

#[derive(Clone, Copy, Default)]
struct Context {
    allow_await: bool,
    allow_yield: bool,
}

#[derive(Default)]
struct Admission<'source> {
    parents: Vec<(AstKind<'source>, Context)>,
    refusal: Option<&'static str>,
}

impl<'source> Visit<'source> for Admission<'source> {
    fn enter_node(&mut self, node: AstKind<'source>) {
        let mut context = self.parents.last().map_or(Context::default(), |(_, context)| *context);
        if let Some((AstKind::PropertyDefinition(property), _)) = self.parents.last()
            && property.value.as_ref().is_some_and(|value| value.span() == node.span())
        {
            // The initializer has its own context; its computed key is evaluated
            // in the outer region and must retain that region's permissions.
            context = Context::default();
        }
        match node {
            AstKind::Program(program) => {
                context.allow_await = program.source_type.is_module();
            }
            AstKind::Function(function) => {
                context =
                    Context { allow_await: function.r#async, allow_yield: function.generator };
            }
            AstKind::ArrowFunctionExpression(function) => {
                context = Context { allow_await: function.r#async, allow_yield: false };
            }
            AstKind::FormalParameters(_) | AstKind::StaticBlock(_) => {
                context = Context::default();
            }
            _ => {}
        }
        let refusal = match node {
            AstKind::AwaitExpression(_) if !context.allow_await => {
                Some("await outside async context")
            }
            AstKind::ForOfStatement(statement) if statement.r#await && !context.allow_await => {
                Some("for await outside async context")
            }
            AstKind::VariableDeclaration(declaration)
                if declaration.kind == VariableDeclarationKind::AwaitUsing
                    && !context.allow_await =>
            {
                Some("await using outside async context")
            }
            AstKind::YieldExpression(_) if !context.allow_yield => {
                Some("yield outside generator body")
            }
            _ => None,
        };
        if self.refusal.is_none() {
            self.refusal = refusal;
        }
        self.parents.push((node, context));
    }

    fn leave_node(&mut self, _node: AstKind<'source>) {
        self.parents.pop();
    }
}

pub(super) fn parse<'source>(
    allocator: &'source Allocator,
    source: &'source str,
    path: &Path,
) -> io::Result<&'source Program<'source>> {
    let source_type = match path.extension().and_then(OsStr::to_str) {
        Some("cjs") => SourceType::jsx().with_script(true),
        Some("js" | "jsx" | "mjs") => SourceType::jsx().with_module(true),
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "expected JavaScript source")),
    };
    let program: &Program<'_> = allocator.alloc(super::parse_as(allocator, source, source_type)?);
    let mut admission = Admission::default();
    admission.visit_program(program);
    debug_assert!(admission.parents.is_empty());
    if let Some(refusal) = admission.refusal {
        return Err(io::Error::new(io::ErrorKind::InvalidData, refusal));
    }
    // Request syntax diagnostics without a stored AST-node index. These callers
    // emit source occurrences and do not use the computed binding graph.
    let semantic = SemanticBuilder::new_compiler().build(program);
    if let Some(diagnostic) = semantic.diagnostics.first() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, diagnostic.to_string()));
    }
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::super::{
        class_expression_members, class_expressions, function_expressions, module_arrows,
    };
    use super::*;

    #[test]
    fn restricted_regions_refuse_every_opt_in_projection_before_emitting_facts() {
        for source in [
            "async function outer(){class C{static{await 1;}}}",
            "async function outer(){class C{static{for await(const x of xs){}}}}",
            "async function outer(){class C{static{await using x=resource;}}}",
            "function* outer(){class C{static{yield 1;}}}",
            "const f=async(value=await 1)=>value;",
            "async function f(value=await 1){}",
            "const f=async function(value=await 1){};",
            "const o={async method(value=await 1){}};",
            "class C{async method(value=await 1){}}",
            "function* f(value=yield 1){}",
            "const f=function*(value=yield 1){};",
            "const o={*method(value=yield 1){}};",
            "class C{*method(value=yield 1){}}",
            "const f=async(value=class{[await key](){}})=>value;",
            "function* f(value=class{[yield key](){}}){}",
        ] {
            let source = format!(
                "const goodArrow=()=>1,GoodClass=class{{}},goodFunction=function(){{}};{source}"
            );
            for extension in ["js", "jsx", "mjs", "cjs"] {
                let filename = format!("restricted.{extension}");
                let path = Path::new(&filename);
                assert!(module_arrows::project(&source, path).is_err(), "{filename}: {source}");
                assert!(class_expressions::project(&source, path).is_err(), "{filename}: {source}");
                assert!(
                    class_expression_members::project(&source, path).is_err(),
                    "{filename}: {source}"
                );
                assert!(
                    class_expression_members::project_async(&source, path).is_err(),
                    "{filename}: {source}"
                );
                assert!(
                    function_expressions::project(&source, path).is_err(),
                    "{filename}: {source}"
                );
            }
        }
    }

    #[test]
    fn nested_function_bodies_and_evaluated_outer_keys_keep_their_own_permissions() {
        for source in [
            "const f=async(value=async()=>await 1)=>value;",
            "async function f(value=async function(){await 1;}){}",
            "function* f(value=function*(){yield 1;}){}",
            "const o={async method(value=async()=>await 1){}};",
            "class C{*method(value=function*(){yield 1;}){}}",
            "const f=async(value=class{field=async()=>await 1;})=>value;",
            "function* f(value=class{field=function*(){yield 1;};}){}",
            "class C{static{using x=resource;const f=async()=>{await using y=resource;for await(const z of xs){}};}}",
            "async function outer(){class C{[await key](){}[await key]=async()=>await 1;}}",
            "function* outer(){class C{[yield key](){}[yield key]=function*(){yield 1;};}}",
            "const f=async(value=class{static{const nested=async()=>await 1;}})=>value;",
        ] {
            for extension in ["js", "jsx", "mjs", "cjs"] {
                let filename = format!("nested.{extension}");
                let allocator = Allocator::default();
                assert!(
                    parse(&allocator, source, Path::new(&filename)).is_ok(),
                    "{filename}: {source}"
                );
            }
        }
    }
}
