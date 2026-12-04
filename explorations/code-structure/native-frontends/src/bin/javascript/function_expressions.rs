//! Authored function expressions, distinct from methods, arrows and inferred names.

use std::{collections::HashMap, ffi::OsStr, io, path::Path};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, ClassType, Comment, Expression, FormalParameterKind,
    Function, FunctionType, VariableDeclaration, VariableDeclarationKind,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{SourceType, Span};
use serde::Serialize;

use super::parse_as;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Name {
    name: String,
    span: (u32, u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct NamedAnchor {
    kind: &'static str,
    name: String,
    span: (u32, u32),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Occurrence {
    span: (u32, u32),
    body_span: (u32, u32),
    function_keyword_span: (u32, u32),
    r#async: bool,
    generator: bool,
    internal_name: Option<Name>,
    binding: Option<NamedAnchor>,
    owner: Option<NamedAnchor>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Census {
    expressions: usize,
    named: usize,
    r#async: usize,
    generator: usize,
    async_generator: usize,
    direct_identifier_bindings: usize,
    with_owner: usize,
    excluded_method_functions: usize,
    arrows: usize,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Projection {
    expressions: Vec<Occurrence>,
    census: Census,
}

fn offsets(span: Span) -> (u32, u32) {
    (span.start, span.end)
}

fn name(identifier: &BindingIdentifier<'_>) -> Name {
    Name { name: identifier.name.as_str().to_owned(), span: offsets(identifier.span) }
}

fn anchor(kind: &'static str, identifier: &BindingIdentifier<'_>) -> NamedAnchor {
    NamedAnchor { kind, name: identifier.name.as_str().to_owned(), span: offsets(identifier.span) }
}

fn declaration<'source>(
    node: AstKind<'source>,
) -> Option<(&'static str, &'source BindingIdentifier<'source>)> {
    match node {
        AstKind::Function(function) if function.r#type == FunctionType::FunctionDeclaration => {
            Some(("function", function.id.as_ref()?))
        }
        AstKind::Class(class) if class.r#type == ClassType::ClassDeclaration => {
            Some(("class", class.id.as_ref()?))
        }
        _ => None,
    }
}

fn keyword_span(source: &str, comments: &[Comment], function: &Function<'_>) -> io::Result<Span> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "unanchored function keyword");
    let mut start = function.span.start as usize;
    let limit = function.params.span.start as usize;
    if function.r#async {
        if source.get(start..start + 5) != Some("async") {
            return Err(invalid());
        }
        start += 5;
        // The AST establishes the header and parameter boundary. Skip only actual
        // parser comments and whitespace after async, never search for a substring.
        while start < limit {
            if let Ok(index) = comments.binary_search_by_key(&(start as u32), |c| c.span.start) {
                let end = comments[index].span.end as usize;
                if end > limit {
                    return Err(invalid());
                }
                start = end;
            } else if let Some(character) = source.get(start..limit).and_then(|s| s.chars().next())
                && (character.is_whitespace() || character == '\u{feff}')
            {
                start += character.len_utf8();
            } else {
                break;
            }
        }
    }
    if start + 8 > limit || source.get(start..start + 8) != Some("function") {
        return Err(invalid());
    }
    // Both positions are before the parser's u32 parameter boundary.
    Ok(Span::new(start as u32, (start + 8) as u32))
}

#[derive(Default)]
struct Collector<'input> {
    source: &'input str,
    comments: &'input [Comment],
    owners: Vec<NamedAnchor>,
    bindings: HashMap<u32, NamedAnchor>,
    expressions: Vec<Occurrence>,
    excluded_method_functions: usize,
    arrows: usize,
    error: Option<io::Error>,
}

impl Collector<'_> {
    fn collect(&mut self, function: &Function<'_>) -> io::Result<()> {
        let body = function.body.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "function expression requires a body")
        })?;
        self.expressions.push(Occurrence {
            span: offsets(function.span),
            body_span: offsets(body.span),
            function_keyword_span: offsets(keyword_span(self.source, self.comments, function)?),
            r#async: function.r#async,
            generator: function.generator,
            internal_name: function.id.as_ref().map(name),
            binding: self.bindings.remove(&function.span.start),
            owner: self.owners.last().cloned(),
        });
        Ok(())
    }
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn enter_node(&mut self, node: AstKind<'ast>) {
        if let Some((kind, identifier)) = declaration(node) {
            self.owners.push(anchor(kind, identifier));
        }
        if let AstKind::ArrowFunctionExpression(_) = node {
            self.arrows += 1;
        }
        if let AstKind::Function(function) = node
            && function.r#type == FunctionType::FunctionExpression
        {
            match function.params.kind {
                FormalParameterKind::UniqueFormalParameters => self.excluded_method_functions += 1,
                FormalParameterKind::FormalParameter if self.error.is_none() => {
                    self.error = self.collect(function).err();
                }
                FormalParameterKind::FormalParameter => {}
                FormalParameterKind::ArrowFormalParameters | FormalParameterKind::Signature => {
                    self.error = Some(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "unexpected function expression parameter kind",
                    ));
                }
            }
        }
    }

    fn leave_node(&mut self, node: AstKind<'ast>) {
        if let Some((_, identifier)) = declaration(node) {
            let owner = self.owners.pop();
            debug_assert_eq!(owner.map(|owner| owner.span), Some(offsets(identifier.span)));
        }
    }

    fn visit_variable_declaration(&mut self, variables: &VariableDeclaration<'ast>) {
        let kind = match variables.kind {
            VariableDeclarationKind::Var => Some("var"),
            VariableDeclarationKind::Let => Some("let"),
            VariableDeclarationKind::Const => Some("const"),
            VariableDeclarationKind::Using | VariableDeclarationKind::AwaitUsing => None,
        };
        if let Some(kind) = kind {
            for item in &variables.declarations {
                if let BindingPattern::BindingIdentifier(identifier) = &item.id
                    && let Some(Expression::FunctionExpression(function)) = &item.init
                {
                    self.bindings.insert(function.span.start, anchor(kind, identifier));
                }
            }
        }
        walk::walk_variable_declaration(self, variables);
    }
}

pub(super) fn project(source: &str, path: &Path) -> io::Result<Projection> {
    let source_type = match path.extension().and_then(OsStr::to_str) {
        Some("cjs") => SourceType::jsx().with_script(true),
        Some("js" | "jsx" | "mjs") => SourceType::jsx().with_module(true),
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "expected JavaScript source")),
    };
    let allocator = Allocator::default();
    let program = parse_as(&allocator, source, source_type)?;
    let mut collector = Collector { source, comments: &program.comments, ..Collector::default() };
    collector.visit_program(&program);
    if let Some(error) = collector.error {
        return Err(error);
    }
    debug_assert!(collector.owners.is_empty() && collector.bindings.is_empty());
    let mut expressions = collector.expressions;
    expressions.sort_unstable_by_key(|item| item.span.0);
    let census = Census {
        expressions: expressions.len(),
        named: expressions.iter().filter(|item| item.internal_name.is_some()).count(),
        r#async: expressions.iter().filter(|item| item.r#async).count(),
        generator: expressions.iter().filter(|item| item.generator).count(),
        async_generator: expressions.iter().filter(|item| item.r#async && item.generator).count(),
        direct_identifier_bindings: expressions
            .iter()
            .filter(|item| item.binding.is_some())
            .count(),
        with_owner: expressions.iter().filter(|item| item.owner.is_some()).count(),
        excluded_method_functions: collector.excluded_method_functions,
        arrows: collector.arrows,
    };
    Ok(Projection { expressions, census })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn methods_are_excluded_without_hiding_written_functions_in_their_bodies() {
        let source = concat!(
            "// café 🦀\r\nfunction Same(){const Same=async /* function decoy */ function* Same(){yield 1;};",
            "const o={async function(){},get function(){return function Inner(){};}};",
            "const arrow=()=>function(){};const wrapped=(function Wrapped(){});",
            "class Owner extends(function Heritage(){}){method(){return function Body(){};}}}",
        );
        let result = project(source, Path::new("control.jsx")).unwrap();
        assert_eq!(
            result.census,
            Census {
                expressions: 6,
                named: 5,
                r#async: 1,
                generator: 1,
                async_generator: 1,
                direct_identifier_bindings: 1,
                with_owner: 6,
                excluded_method_functions: 3,
                arrows: 1,
            }
        );
        let first = &result.expressions[0];
        let internal = first.internal_name.as_ref().unwrap();
        let binding = first.binding.as_ref().unwrap();
        let owner = first.owner.as_ref().unwrap();
        assert_eq!(
            (internal.name.as_str(), binding.name.as_str(), owner.name.as_str()),
            ("Same", "Same", "Same")
        );
        assert!(owner.span.0 < binding.span.0 && binding.span.0 < internal.span.0);
        assert!(result.expressions[2].internal_name.is_none());
        assert!(result.expressions[3].binding.is_none());
        assert_eq!(result.expressions[4].owner.as_ref().unwrap().name, "Owner");
        for row in &result.expressions {
            assert_eq!(
                &source[row.function_keyword_span.0 as usize..row.function_keyword_span.1 as usize],
                "function"
            );
            assert_eq!(source.as_bytes()[row.body_span.0 as usize], b'{');
            assert_eq!(row.span.1, row.body_span.1);
        }
    }

    #[test]
    fn keyword_anchor_skips_only_header_trivia_and_does_not_infer_async_from_a_name() {
        let source = "const f=async\u{feff}/* 🦀 function */\u{2000}function named(){};const g=function\n* async(){};";
        let result = project(source, Path::new("control.js")).unwrap();
        let first = &result.expressions[0];
        assert_eq!(
            &source[first.function_keyword_span.0 as usize..first.function_keyword_span.1 as usize],
            "function"
        );
        assert!(first.r#async && !first.generator);
        let second = &result.expressions[1];
        assert!(!second.r#async && second.generator);
        assert_eq!(second.internal_name.as_ref().unwrap().name, "async");
        let asi = project("const f=async\nfunction Declared(){}", Path::new("asi.js")).unwrap();
        assert!(asi.expressions.is_empty());
    }

    #[test]
    fn refuses_the_entire_source_and_preserves_anonymous_default_declaration_ownership() {
        for (path, source) in [
            ("bad.ts", "const f=function(){};"),
            ("bad.cjs", "export default function(){};"),
            ("bad.js", "const prefix=function(){};const = ;"),
        ] {
            assert!(project(source, Path::new(path)).is_err());
        }
        let result =
            project("export default function(){return function(){};}", Path::new("ok.js")).unwrap();
        assert_eq!(result.expressions.len(), 1);
        let row = &result.expressions[0];
        assert!(row.internal_name.is_none() && row.binding.is_none() && row.owner.is_none());
    }
}
