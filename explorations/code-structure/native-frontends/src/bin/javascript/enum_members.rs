//! Authored enum member occurrences and original UTF-8 ranges, without evaluation.

use std::{ffi::OsStr, io, path::Path};

use oxc_allocator::Allocator;
use oxc_ast::ast::{TSEnumDeclaration, TSEnumMemberName};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};
use serde::Serialize;

use super::{interface_members, parse};

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum KeyKind {
    Identifier,
    String,
    ComputedString,
    ComputedTemplate,
}

#[derive(Debug, Serialize)]
struct Key<'source> {
    kind: KeyKind,
    span: (u32, u32),
    raw: &'source str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Member<'source> {
    owner: u32,
    index: usize,
    span: (u32, u32),
    key: Key<'source>,
    initializer_span: Option<(u32, u32)>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Projection<'source> {
    status: &'static str,
    diagnostics: Vec<String>,
    enum_members: Vec<Member<'source>>,
}

fn offsets(span: Span) -> (u32, u32) {
    (span.start, span.end)
}

struct Collector<'source> {
    source: &'source str,
    members: Vec<Member<'source>>,
    error: Option<io::Error>,
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_ts_enum_declaration(&mut self, declaration: &TSEnumDeclaration<'ast>) {
        if self.error.is_some() {
            return;
        }
        for (index, member) in declaration.body.members.iter().enumerate() {
            let kind = match &member.id {
                TSEnumMemberName::Identifier(_) => KeyKind::Identifier,
                TSEnumMemberName::String(_) => KeyKind::String,
                TSEnumMemberName::ComputedString(_) => KeyKind::ComputedString,
                TSEnumMemberName::ComputedTemplateString(_) => KeyKind::ComputedTemplate,
            };
            let span = member.id.span();
            let Some(raw) = self.source.get(span.start as usize..span.end as usize) else {
                self.error = Some(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Enum key range is outside the source",
                ));
                return;
            };
            self.members.push(Member {
                owner: declaration.id.span.start,
                index,
                span: offsets(member.span),
                key: Key { kind, span: offsets(span), raw },
                initializer_span: member.initializer.as_ref().map(|value| offsets(value.span())),
            });
        }
        // An initializer can contain a function body with another enum declaration.
        walk::walk_ts_enum_declaration(self, declaration);
    }
}

/// Member spans exclude commas; computed key spans exclude their brackets.
/// Initializer spans exclude `=` and retain the authored expression's parentheses.
pub(super) fn project<'source>(
    source: &'source str,
    path: &Path,
) -> io::Result<Projection<'source>> {
    if !matches!(path.extension().and_then(OsStr::to_str), Some("ts" | "tsx" | "mts" | "cts")) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Enum member projection requires TypeScript",
        ));
    }
    // Reuse established whole-file grammar validation, including repairs for
    // parser-admitted malformed type members. Valid unsupported interface
    // accessors remain allowed neighbors; no interface facts feed this projection.
    interface_members::project(source, path)?;
    let allocator = Allocator::default();
    let program = parse(&allocator, source, path)?;
    let mut collector = Collector { source, members: Vec::new(), error: None };
    collector.visit_program(&program);
    if let Some(error) = collector.error {
        return Err(error);
    }
    collector.members.sort_unstable_by_key(|member| member.span);
    Ok(Projection { status: "accepted", diagnostics: Vec::new(), enum_members: collector.members })
}

#[cfg(test)]
mod tests {
    use std::{io, path::Path};

    use serde_json::json;

    use super::project;

    #[test]
    fn preserves_original_unicode_keys_initializers_and_comma_excluding_ranges() {
        let source = concat!(
            "\u{feff}// 🦀\r\nexport const enum \\u0045 {\r\n",
            " /** doc */ \\u0041,\r\n Ω = (Missing + 1),\r\n 'quoted\\u006b' = '🦀',\r\n",
            " [ /* lead */ \"computed\" /* tail */ ] = (call()),\r\n",
            " [`template`] = 0x10,\r\n default,\r\n}\r\n",
        );
        let labels = [
            ("\\u0041", "identifier", "\\u0041", None),
            ("Ω = (Missing + 1)", "identifier", "Ω", Some("(Missing + 1)")),
            ("'quoted\\u006b' = '🦀'", "string", "'quoted\\u006b'", Some("'🦀'")),
            (
                "[ /* lead */ \"computed\" /* tail */ ] = (call())",
                "computed_string",
                "\"computed\"",
                Some("(call())"),
            ),
            ("[`template`] = 0x10", "computed_template", "`template`", Some("0x10")),
            ("default", "identifier", "default", None),
        ];
        let mut expected = Vec::new();
        let mut end = 0;
        for (index, (text, kind, key, initializer)) in labels.iter().copied().enumerate() {
            let start = end + source[end..].find(text).unwrap();
            end = start + text.len();
            let key_start = start + text.find(key).unwrap();
            let initializer_span = initializer.map(|value| {
                let start = start + text.rfind(value).unwrap();
                [start, start + value.len()]
            });
            expected.push(json!({
                "owner": source.find("\\u0045").unwrap(), "index": index, "span": [start, end],
                "key": { "kind": kind, "span": [key_start, key_start + key.len()], "raw": key },
                "initializerSpan": initializer_span,
            }));
        }
        assert_eq!(
            serde_json::to_value(project(source, Path::new("fixture.ts")).unwrap()).unwrap(),
            json!({ "status": "accepted", "diagnostics": [], "enumMembers": expected })
        );
    }

    #[test]
    fn retains_duplicate_names_nested_owners_and_unevaluated_values() {
        let source = concat!(
            "enum E { A, A = Missing } enum E { B } namespace N { export enum E { C } } ",
            "function outer() { enum E { D } } enum Outer { F = (() => { enum Inner { G } return 1; })() }",
        );
        for extension in ["ts", "tsx", "mts", "cts"] {
            let result = project(source, Path::new(&format!("fixture.{extension}"))).unwrap();
            assert_eq!(
                result.enum_members.iter().map(|row| row.key.raw).collect::<Vec<_>>(),
                ["A", "A", "B", "C", "D", "F", "G"]
            );
            assert_eq!(
                result.enum_members.iter().map(|row| row.index).collect::<Vec<_>>(),
                [0, 1, 0, 0, 0, 0, 0]
            );
            assert_eq!(
                result
                    .enum_members
                    .iter()
                    .map(|row| row.owner)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                6
            );
        }
        let ambient = "declare enum E { A, B = call() } declare const enum F { C }";
        assert_eq!(project(ambient, Path::new("ambient.d.ts")).unwrap().enum_members.len(), 3);
        let semantic = "interface I { get x(): T; } const enum E { A = Missing, A = call(), B, '1' = 2, ['2'] = 3 }";
        assert_eq!(project(semantic, Path::new("fixture.ts")).unwrap().enum_members.len(), 5);
        let keywords = "export declare const enum E { string, number, undefined, default, true, null } enum await { yield }";
        assert_eq!(project(keywords, Path::new("fixture.ts")).unwrap().enum_members.len(), 7);
        assert!(
            project("enum Empty {} interface I { x: T }", Path::new("empty.ts"))
                .unwrap()
                .enum_members
                .is_empty()
        );
    }

    #[test]
    fn refuses_malformed_members_and_neighboring_syntax_without_partial_rows() {
        for member in [
            "1 = 2",
            "0x10 = 2",
            "1n = 2",
            "[1] = 2",
            "[name] = 2",
            "[('x')] = 2",
            "['x' + 'y'] = 2",
            "[`x${name}`] = 2",
            "`bare` = 2",
            "A: T",
            "A() {}",
            "...A",
            "#A",
            "@dec A",
            "A =",
            "A; B",
            "A B",
            "A\nB",
            "A,,B",
            "A?",
            "A!",
            "A = (1,)",
        ] {
            let source = format!("enum E {{ Good = 1, {member} }}");
            assert_eq!(
                project(&source, Path::new("bad.ts")).unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "{source}"
            );
        }
        for modifier in [
            "abstract",
            "readonly",
            "private",
            "protected",
            "public",
            "static",
            "async",
            "override",
        ] {
            let source = format!("enum Before {{ Good }} {modifier} enum E {{ A }}");
            assert!(project(&source, Path::new("bad.ts")).is_err(), "{source}");
        }
        for name in [
            "any",
            "unknown",
            "never",
            "number",
            "bigint",
            "boolean",
            "string",
            "symbol",
            "void",
            "object",
            "undefined",
            "str\\u0069ng",
        ] {
            let source = format!("enum Before {{ Good }} enum {name} {{ A }}");
            assert!(project(&source, Path::new("bad.ts")).is_err(), "{source}");
        }
        for source in [
            "enum E { Good } const broken = ;",
            "enum E { Good } interface I { nested: { readonly\nget x(): T; } }",
            "interface I { get valid(): T; } enum E { [bad] = 1 }",
            "enum E<T> { A }",
            "enum E extends Base { A }",
            "declare export enum E { A }",
            "declare declare enum E { A }",
        ] {
            assert!(project(source, Path::new("bad.ts")).is_err(), "{source}");
        }
        assert!(project("enum E { A }", Path::new("bad.js")).is_err());
    }
}
