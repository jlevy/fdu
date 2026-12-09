//! Written immediate members of every authored JavaScript class expression.

use std::{io, path::Path};

use oxc_allocator::Allocator;
use oxc_ast::ast::{Class, ClassElement, ClassType, MethodDefinitionKind};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};
use serde::Serialize;

use super::{MemberAnchor, MemberFact, admission};

type Range = (u32, u32);

#[derive(Serialize)]
pub(super) struct Name {
    pub(super) name: String,
    pub(super) span: Range,
}

#[derive(Serialize)]
struct Member<'source> {
    #[serde(flatten)]
    fact: MemberFact<'source>,
    computed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    r#async: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Expression<'source> {
    span: Range,
    internal_name: Option<Name>,
    members: Vec<Member<'source>>,
    static_blocks: Vec<Range>,
    other_members: Vec<Range>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Census {
    expressions: usize,
    named: usize,
    members: usize,
    computed_members: usize,
    static_members: usize,
    static_blocks: usize,
    other_members: usize,
    zero_member_expressions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    methods: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    async_methods: Option<usize>,
}

#[derive(Serialize)]
pub(super) struct Projection<'source> {
    expressions: Vec<Expression<'source>>,
    census: Census,
}

pub(super) struct AnchorMember {
    pub(super) fact: MemberAnchor,
    pub(super) r#async: Option<bool>,
}

pub(super) struct Anchor {
    pub(super) span: Range,
    pub(super) internal_name: Option<Name>,
    pub(super) members: Vec<AnchorMember>,
    pub(super) static_blocks: Vec<Range>,
    pub(super) other_members: Vec<Range>,
}

fn range(span: Span) -> Range {
    (span.start, span.end)
}

#[derive(Default)]
struct Collector<const INCLUDE_ASYNC: bool> {
    expressions: Vec<Anchor>,
}

impl<'source, const INCLUDE_ASYNC: bool> Visit<'source> for Collector<INCLUDE_ASYNC> {
    fn visit_class(&mut self, class: &Class<'source>) {
        if class.r#type == ClassType::ClassExpression {
            let mut anchor = Anchor {
                span: range(class.span),
                internal_name: class
                    .id
                    .as_ref()
                    .map(|id| Name { name: id.name.as_str().to_owned(), span: range(id.span) }),
                members: Vec::new(),
                static_blocks: Vec::new(),
                other_members: Vec::new(),
            };
            for element in &class.body.body {
                if let Some(member) = MemberAnchor::from_element(element, class.span.start) {
                    let r#async = match element {
                        ClassElement::MethodDefinition(method)
                            if INCLUDE_ASYNC && method.kind == MethodDefinitionKind::Method =>
                        {
                            Some(method.value.r#async)
                        }
                        _ => None,
                    };
                    anchor.members.push(AnchorMember { fact: member, r#async });
                } else if let ClassElement::StaticBlock(block) = element {
                    anchor.static_blocks.push(range(block.span));
                } else {
                    anchor.other_members.push(range(element.span()));
                }
            }
            self.expressions.push(anchor);
        }
        // A nested expression can occur in a member, computed key, heritage or static
        // block. Its members belong to that expression, never the enclosing carrier.
        walk::walk_class(self, class);
    }
}

pub(super) fn project<'source>(
    source: &'source str,
    path: &Path,
) -> io::Result<Projection<'source>> {
    project_with_async::<false>(source, path)
}

/// Add the authored async facet only to ordinary methods, retaining every carrier.
pub(super) fn project_async<'source>(
    source: &'source str,
    path: &Path,
) -> io::Result<Projection<'source>> {
    project_with_async::<true>(source, path)
}

fn project_with_async<'source, const INCLUDE_ASYNC: bool>(
    source: &'source str,
    path: &Path,
) -> io::Result<Projection<'source>> {
    let allocator = Allocator::default();
    let program = admission::parse(&allocator, source, path)?;
    let mut collector = Collector::<INCLUDE_ASYNC>::default();
    collector.visit_program(program);
    materialize::<INCLUDE_ASYNC>(source, collector.expressions)
}

/// Shared source-range validation and wire shape; callers own syntax admission.
pub(super) fn materialize<const INCLUDE_ASYNC: bool>(
    source: &str,
    mut anchors: Vec<Anchor>,
) -> io::Result<Projection<'_>> {
    anchors.sort_unstable_by_key(|item| item.span.0);
    let mut census = Census {
        methods: INCLUDE_ASYNC.then_some(0),
        async_methods: INCLUDE_ASYNC.then_some(0),
        ..Census::default()
    };
    let mut expressions = Vec::new();
    for anchor in anchors {
        let mut members = Vec::new();
        for member in anchor.members {
            let computed = member.fact.computed;
            census.computed_members += usize::from(computed);
            census.static_members += usize::from(member.fact.r#static);
            if let Some(r#async) = member.r#async {
                *census.methods.get_or_insert(0) += 1;
                *census.async_methods.get_or_insert(0) += usize::from(r#async);
            }
            members.push(Member {
                fact: member.fact.into_fact(source)?,
                computed,
                r#async: member.r#async,
            });
        }
        members.sort_unstable_by_key(|member| member.fact.start);
        census.expressions += 1;
        census.named += usize::from(anchor.internal_name.is_some());
        census.members += members.len();
        census.static_blocks += anchor.static_blocks.len();
        census.other_members += anchor.other_members.len();
        census.zero_member_expressions += usize::from(members.is_empty());
        expressions.push(Expression {
            span: anchor.span,
            internal_name: anchor.internal_name,
            members,
            static_blocks: anchor.static_blocks,
            other_members: anchor.other_members,
        });
    }
    Ok(Projection { expressions, census })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn async_facet_belongs_only_to_authored_ordinary_methods() {
        let source = concat!(
            "// café 🦀\r\nconst C=class { constructor(){} static async constructor(){} ",
            "async #hidden(){} async [key](){} async(){} field=async()=>{}; ",
            "get value(){} set value(next){} async outer(){return class{inner(){}}} };",
        );
        let path = Path::new("async.jsx");
        let result = project_async(source, path).unwrap();
        assert_eq!(result.census.methods, Some(6));
        assert_eq!(result.census.async_methods, Some(4));
        assert_eq!(
            result.expressions[0].members.iter().map(|member| member.r#async).collect::<Vec<_>>(),
            [None, Some(true), Some(true), Some(true), Some(false), None, None, None, Some(true)]
        );
        assert_eq!(result.expressions[1].members[0].r#async, Some(false));
        let mut extended = serde_json::to_value(result).unwrap();
        for expression in extended["expressions"].as_array_mut().unwrap() {
            for member in expression["members"].as_array_mut().unwrap() {
                member.as_object_mut().unwrap().remove("async");
            }
        }
        extended["census"].as_object_mut().unwrap().remove("methods");
        extended["census"].as_object_mut().unwrap().remove("asyncMethods");
        assert_eq!(extended, serde_json::to_value(project(source, path).unwrap()).unwrap());
    }

    #[test]
    fn async_facet_keeps_zero_results_and_whole_source_refusal() {
        let result = project_async("class C{async excluded(){}}", Path::new("zero.js")).unwrap();
        assert!(result.expressions.is_empty());
        assert_eq!(result.census.methods, Some(0));
        assert_eq!(result.census.async_methods, Some(0));
        for (path, source) in [
            ("a.js", "const C=class{async good(){}}; const = ;"),
            ("a.js", "const C=class{async good(value=await x){}};"),
            ("a.js", "const C=class{field=await x;};"),
            ("a.js", "const C=class{ordinary(){await x;}};"),
            ("a.tsx", "const C=class{async good(){}};"),
        ] {
            assert!(project_async(source, Path::new(path)).is_err(), "{source}");
        }
    }

    #[test]
    fn anonymous_and_nested_carriers_own_only_their_written_immediate_members() {
        let source = concat!(
            "// café 🦀\r\nconst Outer = class Inner { constructor(){} static constructor(){} ",
            "[key](){} #private=0; get value(){} set value(v){} ",
            "field=class { nested(){} }; static { const X=class FromBlock { block(){} }; } }; ",
            "class Declaration { excluded(){} }; const Empty=class { ;;; };",
        );
        let result = project(source, Path::new("fixture.jsx")).unwrap();
        assert_eq!(
            result.census,
            Census {
                expressions: 4,
                named: 2,
                members: 9,
                computed_members: 1,
                static_members: 1,
                static_blocks: 1,
                other_members: 0,
                zero_member_expressions: 1,
                ..Census::default()
            }
        );
        let outer = &result.expressions[0];
        assert_eq!(outer.internal_name.as_ref().unwrap().name, "Inner");
        assert_eq!(
            outer.members.iter().map(|member| member.fact.name).collect::<Vec<_>>(),
            ["constructor", "constructor", "key", "#private", "value", "value", "field"]
        );
        assert_eq!(outer.members[0].fact.kind, super::super::MemberKind::Constructor);
        assert_eq!(outer.members[1].fact.kind, super::super::MemberKind::Method);
        assert!(result.expressions[1].internal_name.is_none());
        for expression in &result.expressions {
            assert!(
                source[expression.span.0 as usize..expression.span.1 as usize].starts_with("class")
            );
            for member in &expression.members {
                assert_eq!(member.fact.owner, expression.span.0);
                assert_eq!(
                    &source[member.fact.start as usize..member.fact.end as usize],
                    member.fact.name
                );
            }
        }
    }

    #[test]
    fn declaration_classes_and_static_blocks_do_not_become_member_records() {
        let result =
            project("class Decl { method(){} }; consume(class { static {} });", Path::new("a.js"))
                .unwrap();
        assert_eq!(result.census.expressions, 1);
        assert_eq!(result.census.members, 0);
        assert_eq!(result.census.static_blocks, 1);
        assert_eq!(result.census.zero_member_expressions, 1);
        let anonymous_default =
            project("export default class { excluded(){} };", Path::new("default.js")).unwrap();
        assert_eq!(anonymous_default.census.expressions, 0);
    }

    #[test]
    fn whole_file_refusal_never_retains_a_valid_prefix() {
        for (path, source) in [
            ("a.js", "const A=class{valid(){}}; const = ;"),
            ("a.cjs", "export const A=class{valid(){}};"),
            ("a.tsx", "const A=class{valid(){}};"),
            ("a.js", "const A=class{field=await value;};"),
        ] {
            assert!(project(source, Path::new(path)).is_err());
        }
    }
}
