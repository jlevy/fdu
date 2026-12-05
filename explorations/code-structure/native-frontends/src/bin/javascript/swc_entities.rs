//! The existing authored-entity projection over the optional SWC Next AST.
//!
//! API source: swc_next_ecma_ast 0.7.0, upstream revision
//! 719aedcf069a4ed4b29caae862c38b4600aa8f6b, crates/swc_ecma_ast/src/ast_ctx.rs
//! and src/generated/ast_visitor.rs. Cargo.lock pins the registry archive checksum.

#![deny(unsafe_code)]

use std::{ffi::OsStr, io, path::Path};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, AstCtx, BindingIdentifier, ClassType, FunctionType, GetSpan, NodeKindData, Visit,
};
use swc_next_ecma_parser::{NoTokenParserConfig, ParseReturn, Parser};

use super::{EntityFact, EntityKind, EntityProjection, parser_pair::Dialect};

#[path = "swc_entities/typescript_class_expression_members.rs"]
pub(super) mod typescript_class_expression_members;

#[path = "swc_entities/compiler_profile.rs"]
mod compiler_profile;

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

fn parse<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    path: &Path,
) -> io::Result<ParseReturn<'a>> {
    if u32::try_from(source.len()).is_err() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "source exceeds a 32-bit byte range",
        ));
    }
    let dialect = Dialect::from_path(path)?;
    Ok(Parser::init(allocator, source, dialect.swc, NoTokenParserConfig).parse())
}

pub(super) fn project(source: &str, path: &Path) -> io::Result<EntityProjection> {
    let allocator = Allocator::new();
    let parsed = parse(&allocator, source, path)?;
    if !parsed.diagnostics.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{:?}", parsed.diagnostics),
        ));
    }

    Ok(entity_facts(&parsed.ast))
}

pub(super) fn project_compiler_profile(source: &str, path: &Path) -> io::Result<EntityProjection> {
    if !matches!(path.extension().and_then(OsStr::to_str), Some("ts" | "tsx" | "mts" | "cts")) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the TypeScript compiler-profile candidate requires a TypeScript source name",
        ));
    }
    let allocator = Allocator::new();
    let parsed = parse(&allocator, source, path)?;
    with_ast(&parsed.ast, |ast| {
        compiler_profile::admit(ast, &parsed.diagnostics, path)?;
        Ok(project_ast(ast))
    })
}

fn with_ast<'source, T>(context: &AstCtx<'source>, inspect: impl FnOnce(&Ast<'source>) -> T) -> T {
    // SAFETY: The immutable context borrow prevents mutation during traversal.
    // The visitor obtains every handle from this same AST, retains none across
    // calls, and copies strings and offsets into owned results before returning.
    // No handle can enter from or escape to another AST.
    #[expect(unsafe_code, reason = "SWC Next requires a read-only AST context borrow")]
    let ast = unsafe { context.ast() };
    inspect(ast)
}

pub(super) fn entity_facts(context: &AstCtx<'_>) -> EntityProjection {
    with_ast(context, project_ast)
}

fn project_ast(ast: &Ast<'_>) -> EntityProjection {
    let mut visitor = Entities { ast, owners: Vec::new(), facts: Vec::new() };
    visitor.visit_program(ast.root_program());
    debug_assert!(visitor.owners.is_empty());
    visitor.facts.sort_unstable_by_key(|fact| fact.start);
    EntityProjection { entities: visitor.facts }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIOR: &str = "\u{feff}// 🦀\r\ninterface Prior { p: number } enum PriorEnum { A }\r\n";

    fn assert_prior_facts(source: &str, projection: &EntityProjection) {
        for (fact, expected) in projection.entities.iter().zip(["Prior", "PriorEnum"]) {
            assert_eq!(fact.name, expected);
            assert_eq!(&source[fact.start as usize..fact.end as usize], expected);
            assert_eq!(fact.owner, None);
        }
        assert!(projection.entities.len() >= 2);
    }

    fn top_level_facts(source: &str, names: Vec<(EntityKind, &str)>) -> EntityProjection {
        EntityProjection {
            entities: names
                .into_iter()
                .map(|(kind, name)| {
                    let start = u32::try_from(source.find(name).unwrap()).unwrap();
                    EntityFact {
                        kind,
                        name: name.to_owned(),
                        start,
                        end: start + u32::try_from(name.len()).unwrap(),
                        owner: None,
                    }
                })
                .collect(),
        }
    }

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

    #[test]
    fn compiler_profile_admits_only_the_witnessed_const_and_await_diagnostics() {
        for (filename, tail, original_refuses) in [
            ("test.ts", "const value: T;", true),
            ("test.tsx", "const value!: T;", true),
            ("test.cts", "const value: T, other = 1, last: T;", true),
            ("test.d.ts", "for (const value: T; condition; step()) {}", true),
            ("test.mts", "for (const value: T; condition; step()) { const local: T; }", true),
            ("test.mts", "interface WithIndex { [await: string]: number }", true),
            ("test.mts", "class WithIndex { [await: string]: number }", true),
            ("test.mts", "const value = class { [await: string]: number };", true),
            ("test.mts", "type WithIndex = { [await: string]: number };", true),
            ("test.mts", r"interface WithIndex { [aw\u0061it: string]: number }", true),
            ("test.mts", "for (const value of values) {} const initialized = 1;", false),
        ] {
            let source = format!("{PRIOR}{tail}");
            let path = Path::new(filename);
            assert_eq!(project(&source, path).is_err(), original_refuses, "{tail}");
            let projected = project_compiler_profile(&source, path)
                .unwrap_or_else(|error| panic!("{tail}: {error}"));
            assert_prior_facts(&source, &projected);
        }
    }

    #[test]
    fn compiler_profile_preserves_complete_rows_for_uninitialized_patterns_and_using_bindings() {
        for filename in ["test.ts", "test.tsx", "test.mts", "test.cts", "test.d.ts"] {
            for tail in [
                "const { value };",
                "let [value];",
                "var { value };",
                "const { value }: Shape;",
                "let [value]: Shape;",
                "for (const { value }; condition;) {}",
                "for (let [value]; condition;) {}",
                "for (var { value }; condition;) {}",
                "const pending: T; using resource;",
                "using resource, other;",
                "for (using resource; condition;) {}",
            ] {
                let source = format!("{PRIOR}{tail}\r\ntype After = number;");
                let expected = top_level_facts(
                    &source,
                    vec![
                        (EntityKind::Interface, "Prior"),
                        (EntityKind::Enum, "PriorEnum"),
                        (EntityKind::TypeAlias, "After"),
                    ],
                );
                let projected = project_compiler_profile(&source, Path::new(filename))
                    .unwrap_or_else(|error| panic!("{filename}: {tail}: {error}"));
                assert_eq!(projected, expected, "{filename}: {tail}");
            }
        }
    }

    #[test]
    fn compiler_profile_requires_retained_defaults_and_refuses_discarded_ambient_bodies() {
        let source = format!(
            "{PRIOR}const {{ handler = function () {{ function Nested() {{}} }} }};\r\ntype After = number;"
        );
        let expected = top_level_facts(
            &source,
            vec![
                (EntityKind::Interface, "Prior"),
                (EntityKind::Enum, "PriorEnum"),
                (EntityKind::Function, "Nested"),
                (EntityKind::TypeAlias, "After"),
            ],
        );
        for filename in ["test.ts", "test.tsx", "test.mts", "test.cts"] {
            assert_eq!(project_compiler_profile(&source, Path::new(filename)).unwrap(), expected);
            let using_source = format!(
                "{PRIOR}async function Work() {{ await using resource; }}\r\ntype After = number;"
            );
            let using_expected = top_level_facts(
                &using_source,
                vec![
                    (EntityKind::Interface, "Prior"),
                    (EntityKind::Enum, "PriorEnum"),
                    (EntityKind::Function, "Work"),
                    (EntityKind::TypeAlias, "After"),
                ],
            );
            assert_eq!(
                project_compiler_profile(&using_source, Path::new(filename)).unwrap(),
                using_expected
            );
        }
        for (filename, declaration) in [
            ("test.d.ts", "function Outer() { function Nested() {} }"),
            ("test.ts", "declare function Outer() { function Nested() {} }"),
            ("test.d.ts", "declare function Outer() { function Nested() {} }"),
        ] {
            let path = Path::new(filename);
            let ambient = format!("{PRIOR}{declaration}\r\ntype After = number;");
            let allocator = Allocator::new();
            let parsed = parse(&allocator, &ambient, path).unwrap();
            assert!(!entity_facts(&parsed.ast).entities.iter().any(|fact| fact.name == "Nested"));
            assert!(project_compiler_profile(&ambient, path).is_err());
        }
    }

    #[test]
    fn compiler_profile_matches_retained_await_and_escaped_member_rows() {
        for filename in ["test.ts", "test.tsx", "test.mts", "test.cts", "test.d.ts"] {
            for (tail, extra, owner) in [
                ("const await = 1;", vec![], None),
                ("const await: T;", vec![], None),
                (
                    "const arrow = async () => { const await = 1; class Nested {} };",
                    vec![(EntityKind::Class, "Nested")],
                    None,
                ),
                (
                    r"class Candidate { get constr\u0075ctor() { class Nested {} return 1; } }",
                    vec![(EntityKind::Class, "Candidate"), (EntityKind::Class, "Nested")],
                    Some("Candidate"),
                ),
                (
                    r"class Candidate { set constr\u{75}ctor(value: number) { type Nested = T; } }",
                    vec![(EntityKind::Class, "Candidate"), (EntityKind::TypeAlias, "Nested")],
                    Some("Candidate"),
                ),
                (
                    r"class Candidate { *constr\u0075ctor() { interface Nested {} } }",
                    vec![(EntityKind::Class, "Candidate"), (EntityKind::Interface, "Nested")],
                    Some("Candidate"),
                ),
            ] {
                let source = format!("{PRIOR}{tail}\r\ntype After = number;");
                let mut names =
                    vec![(EntityKind::Interface, "Prior"), (EntityKind::Enum, "PriorEnum")];
                names.extend(extra);
                names.push((EntityKind::TypeAlias, "After"));
                let mut expected = top_level_facts(&source, names);
                if let Some(owner) = owner {
                    expected
                        .entities
                        .iter_mut()
                        .find(|fact| fact.name == "Nested")
                        .unwrap()
                        .owner = Some(u32::try_from(source.find(owner).unwrap()).unwrap());
                }
                assert_eq!(
                    project_compiler_profile(&source, Path::new(filename))
                        .unwrap_or_else(|error| panic!("{filename}: {tail}: {error}")),
                    expected,
                    "{filename}: {tail}"
                );
            }
        }
    }

    #[test]
    fn compiler_profile_checks_escaped_bare_class_constructor_byte_spans() {
        for filename in ["test.ts", "test.tsx", "test.mts", "test.cts", "test.d.ts"] {
            for (modifier, signature) in
                [("", "(public x: T) {}"), ("static ", "(x: T) {}"), ("", "(x: T);")]
            {
                let key = r"constr\u{75}ctor";
                let source = format!("{PRIOR}class C {{ {modifier}{key}{signature} }}");
                let path = Path::new(filename);
                assert_prior_facts(&source, &project(&source, path).unwrap());
                let error = project_compiler_profile(&source, path).unwrap_err();
                let start = source.find(key).unwrap();
                let end = start + key.len();
                assert_eq!(error.kind(), io::ErrorKind::InvalidData);
                assert_eq!(
                    error.to_string(),
                    format!("escaped bare constructor keyword at {start}..{end}")
                );
            }
        }
    }

    #[test]
    fn compiler_profile_preserves_non_keyword_constructor_spellings() {
        for tail in [
            r"class C { constructor() {} }",
            r"class C { 'constr\u0075ctor'() {} }",
            r"class C { ['constr\u0075ctor']() {} }",
            r"class C { [constr\u0075ctor]() {} }",
            r"class C { static get constr\u0075ctor() { return 1; } }",
            r"class C { static set constr\u0075ctor(value: number) {} }",
            r"class C { static *constr\u0075ctor() {} }",
            r"const x = { constr\u0075ctor() {} }; interface I { constr\u0075ctor(): void; }",
            r"const x = 'constr\u0075ctor'; class C { \u006dethod() {} } // constr\u0075ctor",
        ] {
            let source = format!("{PRIOR}{tail}");
            let path = Path::new("test.ts");
            let raw = project(&source, path).unwrap_or_else(|error| panic!("{tail}: {error}"));
            assert_prior_facts(&source, &raw);
            assert_eq!(project_compiler_profile(&source, path).unwrap(), raw, "{tail}");
        }
    }

    #[test]
    fn compiler_profile_keeps_exact_entities_with_empty_type_arguments() {
        for filename in ["test.ts", "test.tsx", "test.mts", "test.cts", "test.d.ts"] {
            let path = Path::new(filename);
            let source =
                format!("{PRIOR}type Ref = Outer<Middle<Value< /*x*/ >>>; class After {{}}");
            let expected = top_level_facts(
                &source,
                vec![
                    (EntityKind::Interface, "Prior"),
                    (EntityKind::Enum, "PriorEnum"),
                    (EntityKind::TypeAlias, "Ref"),
                    (EntityKind::Class, "After"),
                ],
            );
            assert_eq!(project_compiler_profile(&source, path).unwrap(), expected);
            assert!(project(&source, path).is_err());
            for tail in ["type Ref = Value<,>;", "type Ref = Value<>; const broken = ;"] {
                let invalid = format!("{PRIOR}{tail}");
                let error = project_compiler_profile(&invalid, path).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{filename}: {tail}");
            }
        }
    }

    #[test]
    fn compiler_profile_keeps_exact_entities_with_empty_declaration_parameters() {
        for filename in ["test.ts", "test.tsx", "test.mts", "test.cts"] {
            let path = Path::new(filename);
            for parameters in ["", "/* 🦀 */", " // comment\r\n"] {
                let source = format!(
                    "{PRIOR}function Work<{parameters}>() {{}} \
                     interface Face<{parameters}> {{ method<{parameters}>(): void; }} \
                     type Alias<{parameters}>=Face; class After<{parameters}> {{}}"
                );
                let expected = top_level_facts(
                    &source,
                    vec![
                        (EntityKind::Interface, "Prior"),
                        (EntityKind::Enum, "PriorEnum"),
                        (EntityKind::Function, "Work"),
                        (EntityKind::Interface, "Face"),
                        (EntityKind::TypeAlias, "Alias"),
                        (EntityKind::Class, "After"),
                    ],
                );
                assert_eq!(project_compiler_profile(&source, path).unwrap(), expected);
                assert!(project(&source, path).is_err());
            }
        }
    }

    #[test]
    fn empty_declaration_parameters_preserve_other_refusal_boundaries() {
        for (filename, tail) in [
            ("test.ts", "function Work<>() {} const broken = ;"),
            ("test.ts", "type Alias<>>>=number;"),
            ("test.ts", "declare function Work<>() { class Lost {} }"),
            ("test.ts", "const arrow=<>()=>class Lost{};"),
            ("test.tsx", "function Work<// comment\n>() {}"),
            ("test.tsx", "type Alias<// comment\n>=number;"),
            ("test.tsx", "function Work<>() {} const view=<X>></X>;"),
            ("test.tsx", r"function Work<>() {} class After { constr\u0075ctor() {} }"),
        ] {
            let source = format!("{PRIOR}{tail}");
            let result = project_compiler_profile(&source, Path::new(filename));
            assert!(
                matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData),
                "{filename}: {tail}"
            );
        }
    }

    #[test]
    fn compiler_profile_withholds_facts_when_any_other_error_remains() {
        for tail in [
            "const value: T; function broken(",
            "const value: T; const await = ;",
            "const value: T; const { broken } = ;",
            "for (const value: T; condition; step()) {} for (const [broken]! of values) {}",
            "interface WithIndex { [await: string]: number } using disconnected; function broken(",
        ] {
            let source = format!("{PRIOR}{tail}");
            let result = project_compiler_profile(&source, Path::new("test.mts"));
            assert!(
                matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData),
                "{tail}"
            );
        }
        assert!(project_compiler_profile("function before() {}", Path::new("test.js")).is_err());
    }
}
