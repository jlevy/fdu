//! All authored class expressions, with names and containment kept distinct from binding.

use std::{collections::HashMap, ffi::OsStr, io, path::Path};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, ClassType, Expression, FunctionType, VariableDeclaration,
    VariableDeclarationKind,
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
    internal_name: Option<Name>,
    binding: Option<NamedAnchor>,
    owner: Option<NamedAnchor>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Census {
    expressions: usize,
    named: usize,
    direct_identifier_bindings: usize,
    with_owner: usize,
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

#[derive(Default)]
struct Collector {
    owners: Vec<NamedAnchor>,
    bindings: HashMap<u32, NamedAnchor>,
    expressions: Vec<Occurrence>,
}

impl<'source> Visit<'source> for Collector {
    fn enter_node(&mut self, node: AstKind<'source>) {
        if let Some((kind, identifier)) = declaration(node) {
            self.owners.push(anchor(kind, identifier));
        }
        if let AstKind::Class(class) = node
            && class.r#type == ClassType::ClassExpression
        {
            self.expressions.push(Occurrence {
                span: offsets(class.span),
                internal_name: class.id.as_ref().map(name),
                binding: self.bindings.remove(&class.span.start),
                owner: self.owners.last().cloned(),
            });
        }
    }

    fn leave_node(&mut self, node: AstKind<'source>) {
        if let Some((_, identifier)) = declaration(node) {
            let owner = self.owners.pop();
            debug_assert_eq!(owner.map(|owner| owner.span), Some(offsets(identifier.span)));
        }
    }

    fn visit_variable_declaration(&mut self, variables: &VariableDeclaration<'source>) {
        let kind = match variables.kind {
            VariableDeclarationKind::Var => Some("var"),
            VariableDeclarationKind::Let => Some("let"),
            VariableDeclarationKind::Const => Some("const"),
            VariableDeclarationKind::Using | VariableDeclarationKind::AwaitUsing => None,
        };
        if let Some(kind) = kind {
            // Index only immediate initializer children. The class visit consumes
            // each entry; assignment targets and enclosing parentheses infer no name.
            for item in &variables.declarations {
                if let BindingPattern::BindingIdentifier(identifier) = &item.id
                    && let Some(Expression::ClassExpression(class)) = &item.init
                {
                    self.bindings.insert(class.span.start, anchor(kind, identifier));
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
    let mut collector = Collector::default();
    collector.visit_program(&program);
    debug_assert!(collector.owners.is_empty() && collector.bindings.is_empty());
    let mut expressions = collector.expressions;
    expressions.sort_unstable_by_key(|item| item.span.0);
    let census = Census {
        expressions: expressions.len(),
        named: expressions.iter().filter(|item| item.internal_name.is_some()).count(),
        direct_identifier_bindings: expressions
            .iter()
            .filter(|item| item.binding.is_some())
            .count(),
        with_owner: expressions.iter().filter(|item| item.owner.is_some()).count(),
    };
    Ok(Projection { expressions, census })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_anonymous_occurrences_and_separate_binding_and_owner_names() {
        let source = concat!(
            "// café 🦀\r\nfunction Same() { const Same = class Same { field = class {}; };\n",
            "const wrapped = (class Inner {}); class Decl extends (class Base {}) {} }",
        );
        let result = project(source, Path::new("fixture.jsx")).unwrap();
        assert_eq!(
            result.census,
            Census { expressions: 4, named: 3, direct_identifier_bindings: 1, with_owner: 4 }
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
        assert!(result.expressions[1].internal_name.is_none());
        assert!(result.expressions[2].binding.is_none());
        assert_eq!(result.expressions[3].owner.as_ref().unwrap().name, "Decl");
        for expression in &result.expressions {
            let written = &source[expression.span.0 as usize..expression.span.1 as usize];
            assert!(written.starts_with("class ") && written.ends_with('}'));
        }
    }

    #[test]
    fn refuses_the_whole_source_without_synthesizing_default_names() {
        for (filename, source) in [
            ("bad.ts", "const value = class {};"),
            ("bad.cjs", "export default class {};"),
            ("bad.js", "const prefix = class {}; const = ;"),
        ] {
            assert!(project(source, Path::new(filename)).is_err());
        }
        let result =
            project("export default function () { return class {}; }", Path::new("ok.js")).unwrap();
        assert_eq!(result.expressions.len(), 1);
        let expression = &result.expressions[0];
        assert!(
            expression.internal_name.is_none()
                && expression.binding.is_none()
                && expression.owner.is_none()
        );
    }
}
