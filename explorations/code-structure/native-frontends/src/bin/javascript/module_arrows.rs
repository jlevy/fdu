//! Immediate source-statement arrow bindings; syntax containment, not value inference.
//!
//! The separate census includes arrows outside this finite projection. Parenthesized
//! initializers are excluded, while parentheses inside an arrow body remain in its span.

use std::{ffi::OsStr, io, path::Path};

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ArrowFunctionExpression, BindingPattern, Declaration, Expression, Statement,
    VariableDeclaration, VariableDeclarationKind,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, SourceType, Span};
use serde::Serialize;

use super::parse_as;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ArrowBinding {
    kind: &'static str,
    name: String,
    name_span: (u32, u32),
    arrow_span: (u32, u32),
    body_span: (u32, u32),
    r#async: bool,
    exported: bool,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Census {
    arrows: usize,
    direct_identifier_bindings: usize,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Projection {
    arrows: Vec<ArrowBinding>,
    census: Census,
}

fn offsets(span: Span) -> (u32, u32) {
    (span.start, span.end)
}

fn kind(kind: VariableDeclarationKind) -> Option<&'static str> {
    match kind {
        VariableDeclarationKind::Var => Some("var"),
        VariableDeclarationKind::Let => Some("let"),
        VariableDeclarationKind::Const => Some("const"),
        VariableDeclarationKind::Using | VariableDeclarationKind::AwaitUsing => None,
    }
}

impl<'source> Visit<'source> for Census {
    fn visit_arrow_function_expression(&mut self, arrow: &ArrowFunctionExpression<'source>) {
        self.arrows += 1;
        walk::walk_arrow_function_expression(self, arrow);
    }

    fn visit_variable_declaration(&mut self, declaration: &VariableDeclaration<'source>) {
        if kind(declaration.kind).is_some() {
            self.direct_identifier_bindings += declaration
                .declarations
                .iter()
                .filter(|item| {
                    matches!(&item.id, BindingPattern::BindingIdentifier(_))
                        && matches!(&item.init, Some(Expression::ArrowFunctionExpression(_)))
                })
                .count();
        }
        walk::walk_variable_declaration(self, declaration);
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
    let mut census = Census::default();
    census.visit_program(&program);
    let mut arrows = Vec::new();
    // Traversal is intentionally limited to this statement list. A missing projected
    // declaration owner does not distinguish a module statement from a nested callback.
    for statement in &program.body {
        let (variables, exported) = match statement {
            Statement::VariableDeclaration(variables) => (variables, false),
            Statement::ExportDeclaration(export) => match &export.declaration {
                Declaration::VariableDeclaration(variables) => (variables, true),
                _ => continue,
            },
            _ => continue,
        };
        let Some(kind) = kind(variables.kind) else { continue };
        for item in &variables.declarations {
            let BindingPattern::BindingIdentifier(identifier) = &item.id else { continue };
            let Some(Expression::ArrowFunctionExpression(arrow)) = &item.init else { continue };
            arrows.push(ArrowBinding {
                kind,
                name: identifier.name.as_str().to_owned(),
                name_span: offsets(identifier.span),
                arrow_span: offsets(arrow.span),
                body_span: offsets(arrow.body.span()),
                r#async: arrow.r#async,
                exported,
            });
        }
    }
    Ok(Projection { arrows, census })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_direct_source_bindings_and_counts_excluded_arrows() {
        let source = concat!(
            "// café 🦀\r\n",
            "export const \\u0066 = async x => ({x}), second = () => {};\n",
            "let local = () => <div/>; var third = x => x;\n",
            "const wrapped = (() => 1);\n",
            "(() => { const nested = () => 2; })();\n",
            "class C { field = () => 3; }\n",
        );
        let result = project(source, Path::new("fixture.jsx")).unwrap();
        assert_eq!(result.census, Census { arrows: 8, direct_identifier_bindings: 5 });
        let slice = |span: (u32, u32)| &source[span.0 as usize..span.1 as usize];
        let facts: Vec<_> = result
            .arrows
            .iter()
            .map(|item| {
                (
                    item.kind,
                    item.name.as_str(),
                    slice(item.name_span),
                    slice(item.arrow_span),
                    slice(item.body_span),
                    item.r#async,
                    item.exported,
                )
            })
            .collect();
        assert_eq!(
            facts,
            vec![
                ("const", "f", "\\u0066", "async x => ({x})", "({x})", true, true),
                ("const", "second", "second", "() => {}", "{}", false, true),
                ("let", "local", "local", "() => <div/>", "<div/>", false, false),
                ("var", "third", "third", "x => x", "x", false, false),
            ]
        );
    }

    #[test]
    fn refuses_whole_source_and_does_not_apply_commonjs_wrappers() {
        for (name, source) in [
            ("bad.js", "const good = () => 1; const = ;"),
            ("bad.js", "const good = () => 1; const typed: number = 2;"),
            ("bad.cjs", "return; const good = () => 1;"),
            ("bad.cjs", "export const good = () => 1;"),
            ("bad.ts", "const good = () => 1;"),
        ] {
            assert!(project(source, Path::new(name)).is_err(), "{name}: {source}");
        }
        let script = project("const f = () => 1;", Path::new("source.cjs")).unwrap();
        assert_eq!(script.arrows.len(), 1);
        assert!(!script.arrows[0].exported);
    }
}
