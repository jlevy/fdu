//! A bounded refusal witness for contextual await in computed class keys.
//!
//! TypeScript 5.9.3's isAwaitExpression2 accepts an operand across a line
//! terminator only in AwaitContext. Its ordinary same-line lookahead accepts
//! identifiers, keywords, numbers and strings. SWC's unambiguous source mode
//! instead treats a top-level await as evidence that a source is a module.
//! Keep that parser decision separate from an authored external-module witness.

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Ast, GetSpan, Lang, NodeKindData, Span, Visit};
use swc_next_ecma_parser::{TokenReader, TokenTag};

#[derive(Clone, Copy)]
enum Context {
    Source,
    Await,
    Ordinary,
    // These containers are outside this bounded context witness.
    Unqualified,
}

#[derive(Clone, Copy)]
struct Frame {
    node: NodeKindData,
    context: Context,
    key: Option<Span>,
}

struct Keys<'ast, 'source> {
    ast: &'ast Ast<'source>,
    tokens: TokenReader<'ast>,
    frames: Vec<Frame>,
    external_module: bool,
    source_refusal: Option<Span>,
    ordinary_refusal: Option<Span>,
}

fn top_level_module_indicator(ast: &Ast<'_>) -> bool {
    ast.root_program().body(ast).iter().any(|index| {
        let statement = ast.get_node_in_sub_range(index);
        match ast.kind_data(statement.node_id()) {
            NodeKindData::ImportDeclaration(_)
            | NodeKindData::ExportNamedDeclaration(_)
            | NodeKindData::ExportDefaultDeclaration(_)
            | NodeKindData::ExportAllDeclaration(_)
            | NodeKindData::TsExportAssignment(_) => true,
            NodeKindData::TsImportEqualsDeclaration(import) => {
                import.module_reference(ast).is_ts_external_module_reference(ast)
            }
            _ => false,
        }
    })
}

impl Keys<'_, '_> {
    fn line_operand(&mut self, span: Span, argument: Span) -> bool {
        let Some(keyword) = self.tokens.read(span.start) else {
            return false;
        };
        if keyword.start() != span.start || !keyword.is_keyword(TokenTag::Await) {
            return false;
        }
        let Some(operand) = self.tokens.read(keyword.end()) else {
            return false;
        };
        let tag = operand.tag();
        operand.start() == argument.start
            && operand.has_line_terminator_before()
            && (tag.is_identifier_like()
                || tag.is_numeric_literal()
                || matches!(tag, TokenTag::BigIntLiteral | TokenTag::StringLiteral))
    }
}

impl<'source> Visit<'source> for Keys<'_, 'source> {
    fn ast(&self) -> &Ast<'source> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let ast = self.ast;
        let parent = self.frames.last().copied();
        let mut frame = Frame {
            node,
            context: parent.map_or(Context::Source, |parent| parent.context),
            key: parent.and_then(|parent| parent.key),
        };
        // A class key is evaluated in the enclosing context. Its initializer
        // is a different grammar region, even when both are inside an async body.
        if let Some(Frame { node: NodeKindData::PropertyDefinition(field), .. }) = parent
            && field.value(ast).is_some_and(|value| value.node_id() == node.node_id())
        {
            frame.context = Context::Ordinary;
            frame.key = None;
        }
        match node {
            NodeKindData::Function(function) => {
                frame.context =
                    if function.r#async(ast) { Context::Await } else { Context::Ordinary };
                frame.key = None;
            }
            NodeKindData::ArrowFunctionExpression(function) => {
                frame.context =
                    if function.r#async(ast) { Context::Await } else { Context::Ordinary };
                frame.key = None;
            }
            NodeKindData::StaticBlock(_) => {
                // The compiler's syntactic parser enables await here. Runtime
                // restrictions belong to a different diagnostic profile.
                frame.context = Context::Await;
                frame.key = None;
            }
            NodeKindData::Class(_) => {
                if parent.is_some_and(|parent| {
                    matches!(
                        parent.node,
                        NodeKindData::ExportNamedDeclaration(_)
                            | NodeKindData::ExportDefaultDeclaration(_)
                    )
                }) {
                    frame.context = Context::Await;
                }
                // Nested bodies do not inherit an outer computed-key grammar.
                // Each inner computed member establishes its own key below.
                frame.key = None;
            }
            NodeKindData::MethodDefinition(method) if method.computed(ast) => {
                frame.key = Some(method.key(ast).span(ast));
            }
            NodeKindData::TsMethodDefinition(method) if method.computed(ast) => {
                frame.key = Some(method.key(ast).span(ast));
            }
            NodeKindData::PropertyDefinition(field) if field.computed(ast) => {
                frame.key = Some(field.key(ast).span(ast));
            }
            NodeKindData::TsModuleDeclaration(_)
            | NodeKindData::TsTypeAnnotation(_)
            | NodeKindData::TsTypeAliasDeclaration(_)
            | NodeKindData::TsTypeParameterDeclaration(_)
            | NodeKindData::TsTypeParameterInstantiation(_)
            | NodeKindData::TsInterfaceDeclaration(_)
            | NodeKindData::TsEnumDeclaration(_)
            | NodeKindData::Decorator(_) => {
                frame.context = Context::Unqualified;
                frame.key = None;
            }
            NodeKindData::MetaProperty(meta)
                if ast.get_utf8(meta.meta(ast).name(ast)) == "import"
                    && ast.get_utf8(meta.property(ast).name(ast)) == "meta" =>
            {
                // TypeScript's import.meta search includes nested functions.
                self.external_module = true;
            }
            NodeKindData::AwaitExpression(expression) => {
                let span = expression.span(ast);
                if frame.key.is_some_and(|key| key.start <= span.start && span.end <= key.end)
                    && matches!(frame.context, Context::Source | Context::Ordinary)
                    && self.line_operand(span, expression.argument(ast).span(ast))
                {
                    match frame.context {
                        Context::Source => {
                            self.source_refusal.get_or_insert(span);
                        }
                        Context::Ordinary => {
                            self.ordinary_refusal.get_or_insert(span);
                        }
                        Context::Await | Context::Unqualified => {}
                    }
                }
            }
            _ => {}
        }
        self.frames.push(frame);
    }

    fn leave_node(&mut self, node: NodeKindData) {
        let frame = self.frames.pop();
        debug_assert!(frame.is_some_and(|frame| frame.node == node));
    }
}

pub(super) fn refused_span(ast: &Ast<'_>) -> Option<Span> {
    let allocator = Allocator::new();
    let mut keys = Keys {
        ast,
        tokens: TokenReader::new(&allocator, ast.source(), ast.source_type()),
        frames: Vec::new(),
        external_module: top_level_module_indicator(ast),
        source_refusal: None,
        ordinary_refusal: None,
    };
    keys.visit_program(ast.root_program());
    // Declaration files skip the compiler's top-level-await reparse, even when
    // they contain an external-module indicator. An exported class still has
    // its explicit AwaitContext, handled while visiting that class.
    let source_refusal =
        (!keys.external_module || ast.lang() == Lang::Dts).then_some(keys.source_refusal).flatten();
    match (keys.ordinary_refusal, source_refusal) {
        (Some(left), Some(right)) => Some(if left.start <= right.start { left } else { right }),
        (left, right) => left.or(right),
    }
}
