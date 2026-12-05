//! TypeScript and TSX carriers under the existing compiler syntactic profile.
//!
//! SWC Next 0.7.0 supplies the AST; the shared materializer supplies only byte
//! slicing, ordering and the member wire shape, not admission or extraction.

use std::{ffi::OsStr, io, path::Path};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, ClassType, GetSpan, MethodDefinitionKind, NodeKindData, PropertyKey, Visit,
};

use super::super::{
    MemberAnchor, MemberKind,
    class_expression_members::{Anchor, AnchorMember, Name, Projection, materialize},
};

fn method_kind(
    ast: &Ast<'_>,
    kind: MethodDefinitionKind,
    key: PropertyKey,
    computed: bool,
    generator: bool,
) -> MemberKind {
    if super::compiler_profile::generator_constructor_span(ast, kind, key, computed, generator)
        .is_some()
    {
        return MemberKind::Method;
    }
    match kind {
        MethodDefinitionKind::Constructor => MemberKind::Constructor,
        MethodDefinitionKind::Method => MemberKind::Method,
        MethodDefinitionKind::Get => MemberKind::Getter,
        MethodDefinitionKind::Set => MemberKind::Setter,
    }
}

struct Collector<'ast, 'source> {
    ast: &'ast Ast<'source>,
    expressions: Vec<Anchor>,
}

impl<'source> Visit<'source> for Collector<'_, 'source> {
    fn ast(&self) -> &Ast<'source> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let NodeKindData::Class(class) = node else {
            return;
        };
        let ast = self.ast;
        if class.class_type(ast) != ClassType::ClassExpression {
            return;
        }
        let span = class.span(ast);
        let mut anchor = Anchor {
            span: (span.start, span.end),
            internal_name: class.id(ast).map(|id| {
                let span = id.span(ast);
                Name { name: ast.get_utf8(id.name(ast)).to_owned(), span: (span.start, span.end) }
            }),
            members: Vec::new(),
            static_blocks: Vec::new(),
            other_members: Vec::new(),
        };
        for item in class.body(ast).body(ast).iter() {
            let element = ast.get_node_in_sub_range(item);
            let member = match ast.kind_data(element.node_id()) {
                NodeKindData::MethodDefinition(method) => Some((
                    method_kind(
                        ast,
                        method.kind(ast),
                        method.key(ast),
                        method.computed(ast),
                        method.value(ast).generator(ast),
                    ),
                    method.key(ast),
                    method.r#static(ast),
                    method.computed(ast),
                )),
                NodeKindData::TsMethodDefinition(method) => Some((
                    method_kind(
                        ast,
                        method.kind(ast),
                        method.key(ast),
                        method.computed(ast),
                        method.value(ast).generator(ast),
                    ),
                    method.key(ast),
                    method.r#static(ast),
                    method.computed(ast),
                )),
                NodeKindData::PropertyDefinition(field) => Some((
                    MemberKind::Field,
                    field.key(ast),
                    field.r#static(ast),
                    field.computed(ast),
                )),
                NodeKindData::StaticBlock(block) => {
                    let span = block.span(ast);
                    anchor.static_blocks.push((span.start, span.end));
                    None
                }
                _ => {
                    let span = element.span(ast);
                    anchor.other_members.push((span.start, span.end));
                    None
                }
            };
            if let Some((kind, key, r#static, computed)) = member {
                let key = key.span(ast);
                anchor.members.push(AnchorMember {
                    fact: MemberAnchor {
                        kind,
                        span: oxc_span::Span::new(key.start, key.end),
                        owner: span.start,
                        r#static,
                        computed,
                    },
                    r#async: None,
                });
            }
        }
        // The generated visitor still visits heritage, keys, bodies, parameter
        // defaults and static blocks, so each nested class has its own carrier.
        self.expressions.push(anchor);
    }
}

pub(crate) fn project<'source>(
    source: &'source str,
    path: &Path,
) -> io::Result<Projection<'source>> {
    if !matches!(path.extension().and_then(OsStr::to_str), Some("ts" | "mts" | "cts" | "tsx")) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "TypeScript class-expression projection requires .ts/.mts/.cts/.tsx source",
        ));
    }
    let allocator = Allocator::new();
    let parsed = super::parse(&allocator, source, path)?;
    let anchors = super::with_ast(&parsed.ast, |ast| {
        super::compiler_profile::admit(ast, &parsed.diagnostics, path)?;
        let mut collector = Collector { ast, expressions: Vec::new() };
        collector.visit_program(ast.root_program());
        Ok::<_, io::Error>(collector.expressions)
    })?;
    materialize::<false>(source, anchors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_signatures_keep_each_written_occurrence_and_nested_owner() {
        let source = "// 🦀\r\nconst C=class Named<T> { m(x:T):T; m(x:T){return x} field=class{inside(){}}; };";
        let result = serde_json::to_value(project(source, Path::new("a.ts")).unwrap()).unwrap();
        assert_eq!(result["census"]["expressions"], 2);
        assert_eq!(result["census"]["members"], 4);
        assert_eq!(result["expressions"][0]["internalName"]["name"], "Named");
        assert_eq!(result["expressions"][0]["members"][0]["name"], "m");
        assert_eq!(result["expressions"][0]["members"][1]["name"], "m");
        assert_eq!(
            result["expressions"][1]["members"][0]["owner"],
            result["expressions"][1]["span"][0]
        );
    }

    #[test]
    fn generator_constructor_keys_are_methods_with_nested_owners() {
        for key in [
            "constructor",
            r"\u0063onstructor",
            r"construc\u0074or",
            "'constructor'",
            r#""construc\u0074or""#,
        ] {
            for modifier in ["", "public ", "async "] {
                let source = format!(
                    "const X=class {{ {modifier}*{key}(){{return class {{child(){{}}}}}} }};"
                );
                let result =
                    serde_json::to_value(project(&source, Path::new("a.ts")).unwrap()).unwrap();
                assert_eq!(result["census"]["expressions"], 2);
                assert_eq!(result["census"]["members"], 2);
                let member = &result["expressions"][0]["members"][0];
                assert_eq!(member["kind"], "method", "{source}");
                assert_eq!(member["name"], key);
                let start = source.find(key).unwrap();
                assert_eq!(member["start"], start);
                assert_eq!(member["end"], start + key.len());
                assert_eq!(member["owner"], result["expressions"][0]["span"][0]);
                assert_eq!(
                    result["expressions"][1]["members"][0]["owner"],
                    result["expressions"][1]["span"][0]
                );
            }
        }
        let empty =
            project(r"const X=class { *construc\u0074or(){} };", Path::new("a.ts")).unwrap();
        let empty = serde_json::to_value(empty).unwrap();
        assert_eq!(empty["expressions"][0]["members"][0]["kind"], "method");
        let source = r#"const C=class { constructor(){} "constructor"(){} static constructor(){} ["constructor"](){} static *\u0063onstructor(){} *["constructor"](){} };"#;
        let result = serde_json::to_value(project(source, Path::new("a.ts")).unwrap()).unwrap();
        let kinds: Vec<_> = result["expressions"][0]["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|member| member["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["constructor", "constructor", "method", "method", "method", "method"]);
    }

    #[test]
    fn quoted_generator_constructor_legacy_numeric_escapes_still_refuse() {
        for spelling in [r#""construc\164or""#, r"'\143onstructor'"] {
            for modifier in ["", "async "] {
                let source = format!("const C=class{{{modifier}*{spelling}(){{}}}};");
                assert!(project(&source, Path::new("a.tsx")).is_err(), "{source}");
            }
        }
        for spelling in [r#""construc\x74or""#, r"'\u{63}onstructor'"] {
            let source = format!("const C=class{{*{spelling}(){{}}}};");
            assert!(project(&source, Path::new("a.tsx")).is_ok(), "{source}");
        }
    }

    #[test]
    fn unsupported_body_shapes_and_static_blocks_keep_separate_ranges() {
        let source = "const C=class{[key:string]:number; field=0; static{};;;};";
        let result = serde_json::to_value(project(source, Path::new("a.cts")).unwrap()).unwrap();
        assert_eq!(result["census"]["otherMembers"], 1);
        assert_eq!(result["census"]["staticBlocks"], 1);
        assert_eq!(result["census"]["members"], 1);
    }

    #[test]
    fn recovered_computed_fields_keep_keys_and_nested_carriers() {
        for keyword in ["await", "yield"] {
            let source =
                format!("// café 🦀\r\nconst C=class{{[{keyword} value]=class{{child(){{}}}}}};");
            for filename in ["a.ts", "a.mts", "a.cts", "a.tsx"] {
                let result =
                    serde_json::to_value(project(&source, Path::new(filename)).unwrap()).unwrap();
                assert_eq!(result["census"]["expressions"], 2);
                assert_eq!(result["census"]["members"], 2);
                assert_eq!(
                    result["expressions"][0]["members"][0]["name"],
                    format!("{keyword} value")
                );
                assert_eq!(result["expressions"][0]["members"][0]["computed"], true);
                assert_eq!(
                    result["expressions"][1]["members"][0]["owner"],
                    result["expressions"][1]["span"][0]
                );
            }
            let malformed = format!("{source} const =;");
            assert!(project(&malformed, Path::new("a.tsx")).is_err());
        }
    }

    #[test]
    fn empty_jsx_type_arguments_keep_owners_and_do_not_relax_text_syntax() {
        for jsx in
            ["<X<>/>", "<X<>></X>", "<X</*comment*/>></X>", "<X<>>hello</X>", "<X>&gt;&#125;</X>"]
        {
            let source = format!("const C=class{{field=class{{m(){{return {jsx}}}}}}};");
            let result =
                serde_json::to_value(project(&source, Path::new("a.tsx")).unwrap()).unwrap();
            assert_eq!(result["census"]["expressions"], 2);
            assert_eq!(result["census"]["members"], 2);
        }
        for jsx in ["<X<,>/>", "<X<>/>", "<X>></X>", "<X>}</X>", "<X<>>>hello</X>"] {
            let source = format!("const C=class{{field={jsx}}}; const =;");
            assert!(project(&source, Path::new("a.tsx")).is_err());
        }
        for jsx in ["<X<,>/>", "<X>></X>", "<X>}</X>", "<X<>>>hello</X>"] {
            let source = format!("const C=class{{field={jsx}}};");
            assert!(project(&source, Path::new("a.tsx")).is_err());
        }
    }

    #[test]
    fn empty_jsx_type_arguments_preserve_adjacent_slash_tokenization() {
        for tag in ["X", "x", "A.B", "a:b"] {
            for trivia in ["//x\n", "//\r\n", "//x\r", "//x\u{2028}", "//x\u{2029}"] {
                for close in ["/>".to_owned(), format!("></{tag}>")] {
                    let source = format!(
                        "\u{feff}// café 🦀\r\nconst C=class{{view=<{tag}<{trivia}>{close};tail=class{{m(){{}}}}}};"
                    );
                    assert!(project(&source, Path::new("a.tsx")).is_err(), "{source}");
                }
            }
            for trivia in [
                "",
                " ",
                "\n",
                "\r\n",
                "/*x*/",
                "/* //x */",
                "/*\n//x */",
                " //x\n",
                "\n//x\n",
                "/*x*///x\n",
                "\u{feff}//x\n",
            ] {
                for close in ["/>".to_owned(), format!("></{tag}>")] {
                    let source = format!(
                        "const C=class{{view=<{tag}<{trivia}>{close};tail=class{{m(){{}}}}}};"
                    );
                    let result =
                        serde_json::to_value(project(&source, Path::new("a.tsx")).unwrap())
                            .unwrap();
                    assert_eq!(result["census"]["expressions"], 2);
                    assert_eq!(result["census"]["members"], 3);
                }
            }
        }
        assert!(project("<X<//\n>/>", Path::new("a.tsx")).is_err());
    }

    #[test]
    fn syntax_profile_admits_checker_errors_but_refuses_whole_malformed_sources() {
        assert!(project("declare const C=class{abstract m():void;};", Path::new("a.d.ts")).is_ok());
        for (source, path) in [
            ("const C=class{m(){}}; const =;", "a.ts"),
            ("const C=class{m(){}};", "a.jsx"),
            ("const C=class{m(){}};", "a.js"),
            ("const C=class{m(){}};const x=<div/>;", "a.ts"),
        ] {
            assert!(project(source, Path::new(path)).is_err());
        }
    }
}
