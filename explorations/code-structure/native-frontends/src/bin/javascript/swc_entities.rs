//! The existing authored-entity projection over the optional SWC Next AST.
//!
//! API source: swc_next_ecma_ast 0.7.0, upstream revision
//! 719aedcf069a4ed4b29caae862c38b4600aa8f6b, crates/swc_ecma_ast/src/ast_ctx.rs
//! and src/generated/ast_visitor.rs. Cargo.lock pins the registry archive checksum.

#![deny(unsafe_code)]

use std::{io, path::Path};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, AstCtx, BindingIdentifier, ClassType, FunctionType, GetSpan, NodeKindData, Visit,
};
use swc_next_ecma_parser::{NoTokenParserConfig, Parser};

use super::{EntityFact, EntityKind, EntityProjection, parser_pair::Dialect};

fn named_entity(ast: &Ast<'_>, node: NodeKindData) -> Option<(EntityKind, BindingIdentifier)> {
    match node {
        NodeKindData::Function(function)
            if function.function_type(ast) == FunctionType::FunctionDeclaration =>
        {
            Some((EntityKind::Function, function.id(ast)?))
        }
        NodeKindData::TsFunction(function) => Some((EntityKind::Function, function.id(ast)?)),
        NodeKindData::Class(class) if class.class_type(ast) == ClassType::ClassDeclaration => {
            Some((EntityKind::Class, class.id(ast)?))
        }
        NodeKindData::TsInterfaceDeclaration(interface) => {
            Some((EntityKind::Interface, interface.id(ast)))
        }
        NodeKindData::TsTypeAliasDeclaration(alias) => Some((EntityKind::TypeAlias, alias.id(ast))),
        NodeKindData::TsEnumDeclaration(enumeration) => {
            Some((EntityKind::Enum, enumeration.id(ast)))
        }
        _ => None,
    }
}

struct Entities<'ast, 'source> {
    ast: &'ast Ast<'source>,
    owners: Vec<u32>,
    facts: Vec<EntityFact>,
}

impl<'source> Visit<'source> for Entities<'_, 'source> {
    fn ast(&self) -> &Ast<'source> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        if let Some((kind, identifier)) = named_entity(self.ast, node) {
            let span = identifier.span(self.ast);
            self.facts.push(EntityFact {
                kind,
                name: self.ast.get_utf8(identifier.name(self.ast)).to_owned(),
                start: span.start,
                end: span.end,
                owner: self.owners.last().copied(),
            });
            // Class decorators are visited before the class identifier, but their
            // declarations still have the enclosing class as their syntax owner.
            self.owners.push(span.start);
        }
    }

    fn leave_node(&mut self, node: NodeKindData) {
        if let Some((_, identifier)) = named_entity(self.ast, node) {
            let owner = self.owners.pop();
            debug_assert_eq!(owner, Some(identifier.span(self.ast).start));
        }
    }
}

pub(super) fn project(source: &str, path: &Path) -> io::Result<EntityProjection> {
    if u32::try_from(source.len()).is_err() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "source exceeds a 32-bit byte range",
        ));
    }
    let dialect = Dialect::from_path(path)?;
    let allocator = Allocator::new();
    let parsed = Parser::init(&allocator, source, dialect.swc, NoTokenParserConfig).parse();
    if !parsed.diagnostics.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{:?}", parsed.diagnostics),
        ));
    }

    Ok(entity_facts(&parsed.ast))
}

pub(super) fn entity_facts(context: &AstCtx<'_>) -> EntityProjection {
    // SAFETY: The immutable context borrow prevents mutation during traversal.
    // The visitor obtains every handle from this same AST, retains none across
    // calls, and copies strings and offsets into owned facts before returning.
    // No handle can enter from or escape to another AST.
    #[expect(unsafe_code, reason = "SWC Next requires a read-only AST context borrow")]
    let ast = unsafe { context.ast() };
    let mut visitor = Entities { ast, owners: Vec::new(), facts: Vec::new() };
    visitor.visit_program(ast.root_program());
    debug_assert!(visitor.owners.is_empty());
    visitor.facts.sort_unstable_by_key(|fact| fact.start);
    EntityProjection { entities: visitor.facts }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_authored_field_matches_with_overloads_decorators_and_expression_containment() {
        let original = include_str!("../../../fixtures/javascript-entities.ts");
        for source in
            [original.to_owned(), original.replace('\n', "\r\n"), format!("\u{feff}{original}")]
        {
            let path = Path::new("entities.ts");
            let expected = super::super::project_entities(&source, path).unwrap();
            assert_eq!(project(&source, path).unwrap(), expected);
        }
    }

    #[test]
    fn zero_entity_files_are_complete_across_registered_extensions() {
        for extension in ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"] {
            let filename = format!("empty.{extension}");
            let projected = project("// no named declarations", Path::new(&filename)).unwrap();
            assert!(projected.entities.is_empty());
        }
    }

    #[test]
    fn syntax_refusal_never_returns_a_valid_prefix() {
        for (filename, source) in [
            ("broken.ts", "function before() {} function broken("),
            ("typed.js", "function before() {} const value: number = 1;"),
            ("jsx.ts", "function before() {} const view = <span/>;"),
        ] {
            let result = project(source, Path::new(filename));
            assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData));
        }
    }
}
