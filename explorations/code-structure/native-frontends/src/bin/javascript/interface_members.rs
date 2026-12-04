//! Immediate authored interface members with original UTF-8 byte ranges.

use std::{ffi::OsStr, io, path::Path};

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    PropertyKey, TSInterfaceDeclaration, TSMethodSignature, TSMethodSignatureKind, TSSignature,
    TSTypeLiteral,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};
use serde::Serialize;

use super::parse;

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Accepted,
    UnsupportedMember,
}

#[derive(Debug, Serialize)]
struct Diagnostic {
    message: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum MemberKind {
    Property,
    Method,
    Call,
    Construct,
    Index,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum KeyKind {
    Identifier,
    String,
    Number,
    Computed,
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
    kind: MemberKind,
    owner: u32,
    index: usize,
    span: (u32, u32),
    key: Option<Key<'source>>,
    optional: bool,
    readonly: bool,
    type_span: Option<(u32, u32)>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Projection<'source> {
    status: Status,
    diagnostics: Vec<Diagnostic>,
    interface_members: Vec<Member<'source>>,
}

fn offsets(span: Span) -> (u32, u32) {
    (span.start, span.end)
}

fn member<'source>(
    source: &'source str,
    owner: u32,
    index: usize,
    signature: &TSSignature<'_>,
) -> io::Result<Option<Member<'source>>> {
    let (kind, key, optional, readonly, type_span) = match signature {
        TSSignature::TSPropertySignature(property) => (
            MemberKind::Property,
            Some((&property.key, property.computed)),
            property.optional,
            property.readonly,
            property.type_annotation.as_ref().map(|annotation| annotation.type_annotation.span()),
        ),
        TSSignature::TSMethodSignature(method) => {
            if method.kind != TSMethodSignatureKind::Method {
                return Ok(None);
            }
            (
                MemberKind::Method,
                Some((&method.key, method.computed)),
                method.optional,
                false,
                method.return_type.as_ref().map(|annotation| annotation.type_annotation.span()),
            )
        }
        TSSignature::TSCallSignatureDeclaration(call) => (
            MemberKind::Call,
            None,
            false,
            false,
            call.return_type.as_ref().map(|annotation| annotation.type_annotation.span()),
        ),
        TSSignature::TSConstructSignatureDeclaration(construct) => (
            MemberKind::Construct,
            None,
            false,
            false,
            construct.return_type.as_ref().map(|annotation| annotation.type_annotation.span()),
        ),
        TSSignature::TSIndexSignature(signature) => (
            MemberKind::Index,
            None,
            false,
            signature.readonly,
            Some(signature.type_annotation.type_annotation.span()),
        ),
    };
    let key = if let Some((key, computed)) = key {
        let kind = if computed {
            KeyKind::Computed
        } else {
            match key {
                PropertyKey::StaticIdentifier(_) => KeyKind::Identifier,
                PropertyKey::StringLiteral(_) => KeyKind::String,
                PropertyKey::NumericLiteral(_) => KeyKind::Number,
                _ => return Ok(None),
            }
        };
        let span = offsets(key.span());
        let raw = source.get(span.0 as usize..span.1 as usize).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "interface key range is outside the source")
        })?;
        Some(Key { kind, span, raw })
    } else {
        None
    };
    Ok(Some(Member {
        kind,
        owner,
        index,
        span: offsets(signature.span()),
        key,
        optional,
        readonly,
        type_span: type_span.map(offsets),
    }))
}

struct Collector<'source> {
    source: &'source str,
    members: Vec<Member<'source>>,
    unsupported: bool,
    error: Option<io::Error>,
}

impl Collector<'_> {
    fn check_signatures(&mut self, signatures: &[TSSignature<'_>]) -> bool {
        if self.error.is_some() {
            return false;
        }
        // Oxc can split `readonly\nget/set` into a bare property and an accessor.
        // An explicit separator, optional marker or annotation extends the
        // property's span beyond its key. The decoded identifier handles escapes.
        let split_readonly = signatures.windows(2).any(|pair| {
            let (
                TSSignature::TSPropertySignature(property),
                TSSignature::TSMethodSignature(accessor),
            ) = (&pair[0], &pair[1])
            else {
                return false;
            };
            matches!(&property.key, PropertyKey::StaticIdentifier(key)
                if key.name == "readonly" && property.span == key.span)
                && accessor.kind != TSMethodSignatureKind::Method
        });
        if split_readonly {
            self.error = Some(io::Error::new(
                io::ErrorKind::InvalidData,
                "A bare readonly property before an accessor requires an explicit separator",
            ));
        }
        !split_readonly
    }
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_ts_interface_declaration(&mut self, interface: &TSInterfaceDeclaration<'ast>) {
        if !self.check_signatures(&interface.body.body) {
            return;
        }
        for (index, signature) in interface.body.body.iter().enumerate() {
            match member(self.source, interface.id.span.start, index, signature) {
                Ok(Some(member)) => self.members.push(member),
                Ok(None) => {
                    self.unsupported = true;
                }
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            }
        }
        // A computed key can contain another interface declaration. Walking the
        // whole interface finds it without projecting nested type-literal members.
        walk::walk_ts_interface_declaration(self, interface);
    }

    fn visit_ts_type_literal(&mut self, literal: &TSTypeLiteral<'ast>) {
        if self.check_signatures(&literal.members) {
            walk::walk_ts_type_literal(self, literal);
        }
    }

    fn visit_ts_method_signature(&mut self, signature: &TSMethodSignature<'ast>) {
        if self.error.is_some() {
            return;
        }
        // Oxc 0.159.0 drops readonly modifiers on get/set signatures, including
        // inside type literals. Its span still starts at the modifier token;
        // comments and keys containing "readonly" cannot match this position.
        // Escaped modifier keywords are already refused by the parser.
        if signature.kind != TSMethodSignatureKind::Method
            && self
                .source
                .get(signature.span.start as usize..)
                .is_some_and(|head| head.starts_with("readonly"))
        {
            self.error = Some(io::Error::new(
                io::ErrorKind::InvalidData,
                "An accessor cannot have a readonly modifier",
            ));
            return;
        }
        // Validate unprojected nested type literals too. An earlier unsupported
        // interface accessor must not conceal malformed syntax later in the file.
        walk::walk_ts_method_signature(self, signature);
    }
}

/// Parse before collecting, so a malformed tail cannot publish a valid prefix.
/// Accessors are explicit unsupported results; their containing file yields no rows.
/// Keys and annotation ranges retain parentheses, but exclude brackets and colons.
pub(super) fn project<'source>(
    source: &'source str,
    path: &Path,
) -> io::Result<Projection<'source>> {
    if !matches!(path.extension().and_then(OsStr::to_str), Some("ts" | "tsx" | "mts" | "cts")) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Interface member projection requires TypeScript",
        ));
    }
    let allocator = Allocator::default();
    let program = parse(&allocator, source, path)?;
    let mut collector = Collector { source, members: Vec::new(), unsupported: false, error: None };
    collector.visit_program(&program);
    if let Some(error) = collector.error {
        return Err(error);
    }
    if collector.unsupported {
        return Ok(Projection {
            status: Status::UnsupportedMember,
            diagnostics: vec![Diagnostic {
                message: "Unsupported interface accessor or member key",
            }],
            interface_members: Vec::new(),
        });
    }
    collector.members.sort_unstable_by_key(|member| member.span);
    Ok(Projection {
        status: Status::Accepted,
        diagnostics: Vec::new(),
        interface_members: collector.members,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn keeps_all_five_kinds_and_original_bom_crlf_ranges() {
        // Labels identify authored substrings independently of Oxc's syntax tree.
        // The TypeScript 5.9.3 oracle checks this same shape and these byte rules.
        let source = concat!(
            "\u{feff}// 🦀\r\nexport interface \\u0049<T> {\r\n",
            " /** doc */ readonly \\u0070?: (T),\r\n",
            " \"quoted\\u006b\"?<U>(x: U): T;\r\n",
            " 0x10: string\r\n",
            " [ /* lead */ (Symbol.iterator) /* tail */ ](): Iterator<T>;\r\n",
            " <U>(x: U): T;\r\n new <U>(x: U): I<T>;\r\n readonly [key: string]: T;\r\n",
            " constructor(): I<T>;\r\n new?: T;\r\n missingType?;\r\n}\r\n",
        );
        let labels = [
            (
                "property",
                "readonly \\u0070?: (T),",
                Some(("identifier", "\\u0070")),
                Some("(T)"),
                true,
                true,
            ),
            (
                "method",
                "\"quoted\\u006b\"?<U>(x: U): T;",
                Some(("string", "\"quoted\\u006b\"")),
                Some("T"),
                true,
                false,
            ),
            ("property", "0x10: string", Some(("number", "0x10")), Some("string"), false, false),
            (
                "method",
                "[ /* lead */ (Symbol.iterator) /* tail */ ](): Iterator<T>;",
                Some(("computed", "(Symbol.iterator)")),
                Some("Iterator<T>"),
                false,
                false,
            ),
            ("call", "<U>(x: U): T;", None, Some("T"), false, false),
            ("construct", "new <U>(x: U): I<T>;", None, Some("I<T>"), false, false),
            ("index", "readonly [key: string]: T;", None, Some("T"), false, true),
            (
                "method",
                "constructor(): I<T>;",
                Some(("identifier", "constructor")),
                Some("I<T>"),
                false,
                false,
            ),
            ("property", "new?: T;", Some(("identifier", "new")), Some("T"), true, false),
            ("property", "missingType?;", Some(("identifier", "missingType")), None, true, false),
        ];
        let mut expected = Vec::new();
        let mut end = 0;
        for (index, (kind, text, key, type_text, optional, readonly)) in
            labels.iter().copied().enumerate()
        {
            let start = end + source[end..].find(text).expect("label follows preceding member");
            end = start + text.len();
            let key = key.map(|(kind, raw)| {
                let offset = start + text.find(raw).expect("key label is inside member");
                json!({ "kind": kind, "span": [offset, offset + raw.len()], "raw": raw })
            });
            let type_span = type_text.map(|text_type| {
                let offset = start + text.rfind(text_type).expect("type label is inside member");
                [offset, offset + text_type.len()]
            });
            expected.push(json!({
                "kind": kind, "owner": source.find("\\u0049").unwrap(), "index": index,
                "span": [start, end], "key": key, "optional": optional,
                "readonly": readonly, "typeSpan": type_span,
            }));
        }
        let actual = project(source, Path::new("fixture.tsx")).unwrap();
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            json!({
                "status": "accepted", "diagnostics": [], "interfaceMembers": expected,
            })
        );
    }

    #[test]
    fn preserves_overloads_and_nested_owners_without_type_literal_members() {
        let source = concat!(
            "interface I { f(x: 1): T; f(x: 2): U; p: { nested: T; new(): U }; }\n",
            "interface I { p: string } namespace N { export interface I { local(): void; } }\n",
            "function outer() { interface Local { q: number } }\n",
            "type Unprojected = { extra: T }; class C { extra: T; }",
        );
        for extension in ["ts", "tsx", "mts", "cts"] {
            let result = project(source, Path::new(&format!("fixture.{extension}"))).unwrap();
            let keys: Vec<_> = result
                .interface_members
                .iter()
                .map(|member| member.key.as_ref().unwrap().raw)
                .collect();
            assert_eq!(keys, ["f", "f", "p", "p", "local", "q"]);
            let indices: Vec<_> =
                result.interface_members.iter().map(|member| member.index).collect();
            assert_eq!(indices, [0, 1, 2, 0, 0, 0]);
            let owners: std::collections::BTreeSet<_> =
                result.interface_members.iter().map(|member| member.owner).collect();
            assert_eq!(owners.len(), 4);
        }
        let ambient = "interface I { f(x: 1): T; f(x: 2): U; } interface I { p: string }";
        assert_eq!(project(ambient, Path::new("owners.d.ts")).unwrap().interface_members.len(), 3);
        let nested = "interface I { [(() => { interface Inner { x: T } return key; })()]: T }";
        assert_eq!(project(nested, Path::new("nested.ts")).unwrap().interface_members.len(), 2);
        let empty = "interface Empty {} type T = { x: number }; class C { x: number }";
        assert!(project(empty, Path::new("empty.ts")).unwrap().interface_members.is_empty());
    }

    #[test]
    fn refuses_malformed_files_and_keeps_accessors_explicitly_unsupported() {
        for member in [
            "static x: T;",
            "private x: T;",
            "readonly f(): T;",
            "readonly readonly x: T;",
            "x: T = 1;",
            "f(): T {}",
            "[x: string, y: number]: T;",
            "[x: string,]: T;",
            "[x?: string]: T;",
            "[x: string];",
            "[x: boolean]: T;",
            "[x: 'literal']: T;",
            "f(...x: T[], y: U): V;",
            "f(x?: T, y: U): V;",
            "f(x?: T = 1): V;",
            "new(this: I): I;",
            "set value(x: T): U;",
            "get value(x: T): U;",
            "set value();",
        ] {
            for source in [
                format!("interface I {{ good: T; {member} }}"),
                format!("interface I {{ good: T; nested: {{ {member} }} }}"),
            ] {
                assert_eq!(
                    project(&source, Path::new("bad.ts")).unwrap_err().kind(),
                    io::ErrorKind::InvalidData,
                    "{source}"
                );
            }
        }
        assert!(project("interface I { good: T } const tail = ;", Path::new("tail.ts")).is_err());
        assert!(project("interface I { good: T }", Path::new("wrong.js")).is_err());
        for accessor in ["get value(): T;", "set value(x: T);"] {
            let source = format!("interface I {{ good: T; {accessor} }}");
            let actual: Value =
                serde_json::to_value(project(&source, Path::new("accessor.ts")).unwrap()).unwrap();
            assert_eq!(
                actual,
                json!({
                    "status": "unsupported_member", "interfaceMembers": [],
                    "diagnostics": [{ "message": "Unsupported interface accessor or member key" }],
                })
            );
        }
    }

    #[test]
    fn rejects_readonly_accessors_even_after_unsupported_or_inside_unprojected_types() {
        for accessor in [
            "readonly get x(): T;",
            "readonly /* modifier */ set x(value: T);",
            "\\u0072eadonly get x(): T;",
            "\\u0072eadonly set x(value: T);",
        ] {
            for source in [
                format!("interface I {{ good: T; {accessor} }}"),
                format!("interface I {{ good: T; p: {{ {accessor} }}; }}"),
                format!("interface I {{ get valid(): T; p: {{ {accessor} }}; }}"),
                format!("interface I {{ get valid(): T; }} type Unprojected = {{ {accessor} }};"),
                format!("type Unprojected = {{ {accessor} }}; interface I {{ get valid(): T; }}"),
            ] {
                assert_eq!(
                    project(&source, Path::new("bad.ts")).unwrap_err().kind(),
                    io::ErrorKind::InvalidData,
                    "{source}"
                );
            }
        }
        let source = concat!(
            "interface I { good: T; p: { /** readonly */ get /* readonly */ readonly(): T; ",
            "set /* readonly */ readonly(value: T); get [readonly](): T; }; }",
        );
        let result = project(source, Path::new("valid.ts")).unwrap();
        assert!(matches!(result.status, super::Status::Accepted));
        assert_eq!(result.interface_members.len(), 2);
    }

    #[test]
    fn checks_type_member_parameters_and_preserves_ambient_rest_commas() {
        for member in [
            "f(public x: T): T;",
            "f(private x: T): T;",
            "f(protected x: T): T;",
            "f(readonly x: T): T;",
            "f(x: T, this: I): T;",
            "f(...x: T[],): T;",
            "(public x: T): T;",
            "new(public x: T): I;",
            "(x: T, this: I): T;",
            "(...x: T[],): T;",
            "new(...x: T[],): I;",
            "get x<T>(): T;",
            "set x<T>(value: T);",
        ] {
            for source in [
                format!("interface I {{ good: T; {member} }}"),
                format!("interface I {{ good: T; p: {{ {member} }}; }}"),
            ] {
                assert_eq!(
                    project(&source, Path::new("bad.ts")).unwrap_err().kind(),
                    io::ErrorKind::InvalidData,
                    "{source}"
                );
            }
        }
        let body =
            "{ f(...x: T[],): T; (...x: T[],): T; new(...x: T[],): I; p: { f(...x: T[],): T; }; }";
        for (source, filename) in [
            (format!("interface I {body}"), "ambient.d.ts"),
            (format!("declare interface I {body}"), "ambient.ts"),
            (format!("declare namespace N {{ interface I {body} }}"), "ambient.ts"),
        ] {
            assert_eq!(
                project(&source, Path::new(filename)).unwrap().interface_members.len(),
                4,
                "{source}"
            );
        }
        let source = "interface I { f(this: I, x: T,): T; (this: I,): T; f(...x: T[]): T; }";
        assert_eq!(project(source, Path::new("valid.ts")).unwrap().interface_members.len(), 3);
    }

    #[test]
    fn distinguishes_split_readonly_accessors_from_explicit_property_separators() {
        for accessor in ["get x(): T;", "set x(value: T);"] {
            for prefix in [
                "readonly\n",
                "readonly\r\n",
                "readonly /*\n*/ ",
                "readonly // comment\n",
                "\\u0072eadonly\n",
                "readonl\\u0079\n",
            ] {
                for source in [
                    format!("interface I {{ good: T; {prefix}{accessor} }}"),
                    format!("interface I {{ good: T; nested: {{ {prefix}{accessor} }} }}"),
                    format!(
                        "interface I {{ get valid(): T; }} type Unprojected = {{ {prefix}{accessor} }};"
                    ),
                ] {
                    assert_eq!(
                        project(&source, Path::new("bad.ts")).unwrap_err().kind(),
                        io::ErrorKind::InvalidData,
                        "{source}"
                    );
                }
            }
            for property in [
                "readonly;",
                "readonly,",
                "readonly /* separator */ ;",
                "readonly /* separator */ ,",
                "\\u0072eadonly;",
                "readonly?",
                "readonly: T",
                "\"readonly\"",
            ] {
                let source =
                    format!("interface I {{ good: T; nested: {{ {property}\n{accessor} }} }}");
                assert_eq!(
                    project(&source, Path::new("valid.ts")).unwrap().interface_members.len(),
                    2
                );
                let direct = format!("interface I {{ {property}\n{accessor} }}");
                let result = project(&direct, Path::new("valid.ts")).unwrap();
                assert!(matches!(result.status, super::Status::UnsupportedMember));
                assert!(result.interface_members.is_empty());
            }
        }
        let source = "interface I { nested: { readonly\n[\"get\"](): T; } }";
        assert_eq!(project(source, Path::new("valid.ts")).unwrap().interface_members.len(), 1);
    }

    #[test]
    fn confines_variance_modifiers_to_declaration_type_parameters() {
        for modifier in ["in", "out", "in out"] {
            for member in [
                format!("f<{modifier} T>(): T;"),
                format!("<{modifier} T>(): T;"),
                format!("new<{modifier} T>(): T;"),
                format!("p: <{modifier} T>() => T;"),
                format!("p: new<{modifier} T>() => T;"),
            ] {
                for source in [
                    format!("interface I {{ good: T; {member} }}"),
                    format!("interface I {{ good: T; nested: {{ {member} }} }}"),
                ] {
                    assert_eq!(
                        project(&source, Path::new("bad.ts")).unwrap_err().kind(),
                        io::ErrorKind::InvalidData,
                        "{source}"
                    );
                }
            }
        }
        let source = concat!(
            "interface Consumer<in T> { consume(value: T): void; } interface Producer<out T> { value: T; } ",
            "type Mapper<in T, out U> = (value: T) => U; class C<in out T> {} ",
            "interface I<T> { f<const U>(value: U): T; new<const U>(): I<T>; <const U>(value: U): T; ",
            "p: <const U>(value: U) => T; f<out>(): out; }",
        );
        assert_eq!(project(source, Path::new("valid.ts")).unwrap().interface_members.len(), 7);
    }
}
