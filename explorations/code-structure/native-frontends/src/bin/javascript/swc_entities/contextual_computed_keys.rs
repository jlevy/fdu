//! A bounded refusal witness for contextual await in computed class keys.
//!
//! TypeScript 5.9.3's isAwaitExpression2 accepts an operand across a line
//! terminator only in AwaitContext. Its ordinary same-line lookahead accepts
//! identifiers, keywords, numbers and strings. SWC's unambiguous source mode
//! instead treats a top-level await as evidence that a source is a module.
//! Keep that parser decision separate from an authored external-module witness.
//!
//! The extra parse selects disjoint source-level key spans. For A witnessed
//! awaits, metadata sorting is O(A log A). With K retained keys, additional
//! parser input bytes total at most the original source length plus 2K wrapper
//! bytes. One reparse arena is live at a time; its diagnostic admission does not
//! invoke this pass recursively.

use std::{cmp::Reverse, io, path::Path};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Ast, GetSpan, NodeKindData, SourceType, Span, Visit};
use swc_next_ecma_parser::{
    CommentMode, NoTokenParserConfig, Options, Parser, TokenReader, TokenTag,
};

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
    source_keys: Vec<Span>,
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
            NodeKindData::ExportDefaultDeclaration(_) | NodeKindData::TsExportAssignment(_) => {
                // TypeScript's export-assignment parser explicitly enables
                // AwaitContext for its whole expression, including nested
                // classes, even when a declaration file skips module reparsing.
                frame.context = Context::Await;
                frame.key = None;
            }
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
                if let Some(key) = frame.key
                    && key.start <= span.start
                    && span.end <= key.end
                    && matches!(frame.context, Context::Source)
                {
                    self.source_keys.push(key);
                }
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

fn disjoint_source_keys(mut keys: Vec<Span>) -> io::Result<Vec<Span>> {
    // A large outer key can contain another computed key. Retain only outermost
    // ranges: every original byte is parsed at most once in this extra pass.
    keys.sort_unstable_by_key(|span| (span.start, Reverse(span.end)));
    let mut previous: Option<Span> = None;
    let mut crossing = false;
    keys.retain(|span| {
        if let Some(outer) = previous
            && span.start < outer.end
        {
            crossing |= span.end > outer.end;
            return false;
        }
        previous = Some(*span);
        true
    });
    if crossing {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "crossing computed-key witnesses"));
    }
    Ok(keys)
}

fn admit_source_key(ast: &Ast<'_>, span: Span) -> io::Result<()> {
    let Some(source) = ast.source().get(span.start as usize..span.end as usize) else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid computed-key byte span"));
    };
    // A bare object literal is an expression here, but would be a block as a
    // standalone statement. Parentheses preserve expression position without
    // introducing a function or changing the Source/CommonJS grammar context.
    let expression_source = format!("({source})");
    let allocator = Allocator::new();
    // CommonJS's program wrapper permits new.target. Retain that independent
    // grammar fact while disabling module inference from the await token itself.
    let source_type = if ast.source_type() == SourceType::CommonJs {
        SourceType::CommonJs
    } else {
        SourceType::Script
    };
    let parsed = Parser::init(
        &allocator,
        &expression_source,
        Options {
            source_type,
            lang: ast.lang(),
            preserve_parens: true,
            comments: CommentMode::None,
        },
        NoTokenParserConfig,
    )
    .parse();
    let admitted = super::super::with_ast(&parsed.ast, |key_ast| {
        let mut statements = key_ast.root_program().body(key_ast).iter();
        let single_expression = statements.next().is_some_and(|index| {
            let statement = key_ast.get_node_in_sub_range(index);
            matches!(key_ast.kind_data(statement.node_id()), NodeKindData::ExpressionStatement(_))
        }) && statements.next().is_none();
        // The strict expression-fragment API discards the AST on recoverable
        // diagnostics. This program parse retains the original witnesses for
        // empty lists, const initializers and escaped constructor accessors.
        single_expression && super::admit_witnessed(key_ast, &parsed.diagnostics).is_ok()
    });
    if !admitted {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("computed class key is not one expression in source context at {span:?}"),
        ));
    }
    Ok(())
}

fn compiler_declaration_file(path: &Path) -> bool {
    // TypeScript 5.9.3's isDeclarationFileName includes bare .d.ts/.d.mts/.d.cts
    // and arbitrary-extension .d.*.ts names. Oxc's native predicate deliberately
    // differs on a leading .d.; keep the original parser dialect unchanged.
    let Some(name) = path.to_str().and_then(|path| path.rsplit(['/', '\\']).next()) else {
        return false;
    };
    name.ends_with(".d.mts")
        || name.ends_with(".d.cts")
        || (name.ends_with(".ts") && name.contains(".d."))
}

pub(super) fn admit(ast: &Ast<'_>, path: &Path) -> io::Result<()> {
    let allocator = Allocator::new();
    let mut keys = Keys {
        ast,
        tokens: TokenReader::new(&allocator, ast.source(), ast.source_type()),
        frames: Vec::new(),
        external_module: top_level_module_indicator(ast),
        source_refusal: None,
        ordinary_refusal: None,
        source_keys: Vec::new(),
    };
    keys.visit_program(ast.root_program());
    // Declaration files skip the compiler's top-level-await reparse, even when
    // they contain an external-module indicator. An exported class still has
    // its explicit AwaitContext, handled while visiting that class.
    let declaration_file = compiler_declaration_file(path);
    let source_refusal =
        (!keys.external_module || declaration_file).then_some(keys.source_refusal).flatten();
    let refusal = match (keys.ordinary_refusal, source_refusal) {
        (Some(left), Some(right)) => Some(if left.start <= right.start { left } else { right }),
        (left, right) => left.or(right),
    };
    if let Some(span) = refusal {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "contextual await across a line terminator in a computed class key at {span:?}"
            ),
        ));
    }
    // A source-level key is the only reparse scope qualified here. Ordinary
    // functions retain new.target/super and generator context; field values,
    // static blocks, types and decorators keep the separate boundaries above.
    // Declaration files skip TypeScript's external-module await reparse.
    // Explicit exported classes and export-assignment expressions establish
    // their own AwaitContext above; ordinary modules keep that module context.
    if !keys.external_module || declaration_file {
        for span in disjoint_source_keys(keys.source_keys)? {
            // Each arena and witness table is dropped before the next key.
            admit_source_key(ast, span)?;
        }
    }
    Ok(())
}
