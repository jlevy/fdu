//! Admission candidate for the isolated TypeScript 5.9.3 syntactic profile.
//!
//! SWC Next 0.7.0 reports some grammar checks along with syntax errors. A
//! diagnostic is eligible for an exception only when its exact binding survives
//! in the program AST. The profile also rejects escaped constructor tokens
//! which SWC accepts as bare class method names.

use std::{collections::HashMap, io};

use swc_next_ecma_ast::{
    Ast, Diagnostic, GetSpan, MethodDefinitionKind, NodeKindData, PropertyKey, Severity, Span,
    VariableDeclaration, VariableKind, Visit,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Exception {
    ConstStatement,
    ConstForInitializer,
    PatternStatement,
    PatternForInitializer,
    UsingBinding,
    AwaitUsingBinding,
    AwaitBindingIdentifier,
    EscapedConstructorAccessor,
    EscapedConstructorGenerator,
    RecoveredAwaitExpression,
    RecoveredYieldExpression,
    EmptyTypeArguments,
    EmptyTypeParameters,
}

impl Exception {
    fn from_diagnostic(diagnostic: &Diagnostic) -> Option<Self> {
        if diagnostic.severity != Severity::Error || !diagnostic.labels.is_empty() {
            return None;
        }
        // The pinned parser exposes messages and spans, without diagnostic codes.
        match (diagnostic.message.as_ref(), diagnostic.help.as_deref()) {
            (
                "'const' declarations must be initialized",
                Some(
                    "Add '= value' to initialize the constant, or use 'let' if you need to assign it later.",
                ),
            ) => Some(Self::ConstStatement),
            ("'const' declarations in for loop initializer must be initialized", None) => {
                Some(Self::ConstForInitializer)
            }
            (
                "Destructuring declaration must have an initializer",
                Some("Add '= value' to provide the object or array to destructure from."),
            ) => Some(Self::PatternStatement),
            ("Destructuring declaration in for loop initializer must be initialized", None) => {
                Some(Self::PatternForInitializer)
            }
            (
                "'using' declarations must be initialized",
                Some(
                    "Disposable resources require an initial value that implements the dispose protocol.",
                ),
            ) => Some(Self::UsingBinding),
            (
                "'await using' declarations must be initialized",
                Some(
                    "Disposable resources require an initial value that implements the dispose protocol.",
                ),
            ) => Some(Self::AwaitUsingBinding),
            ("'await' cannot be used as a binding identifier in this context", None) => {
                Some(Self::AwaitBindingIdentifier)
            }
            ("Constructor can't have get/set modifier", None) => {
                Some(Self::EscapedConstructorAccessor)
            }
            ("Constructor cannot be a generator", None) => Some(Self::EscapedConstructorGenerator),
            (
                "Await expressions are only allowed within async functions and at the top level of modules",
                None,
            ) => Some(Self::RecoveredAwaitExpression),
            ("A yield expression is only allowed in a generator body", None) => {
                Some(Self::RecoveredYieldExpression)
            }
            ("A type argument list cannot be empty", None) => Some(Self::EmptyTypeArguments),
            ("A type parameter list cannot be empty", None) => Some(Self::EmptyTypeParameters),
            _ => None,
        }
    }
}

/// Written escaped identifier witness shared by admission and projection.
/// Quoted and computed keys are different syntax, even when they spell constructor.
pub(super) fn escaped_constructor_span(
    ast: &Ast<'_>,
    key: PropertyKey,
    computed: bool,
) -> Option<Span> {
    if computed {
        return None;
    }
    let identifier = key.as_identifier_name(ast)?;
    let span = identifier.span(ast);
    (ast.get_utf8(identifier.name(ast)) == "constructor"
        && ast.source().get(span.start as usize..span.end as usize)?.contains('\\'))
    .then_some(span)
}

struct Witnesses<'ast, 'source> {
    ast: &'ast Ast<'source>,
    exceptions: HashMap<Span, Vec<Exception>>,
    escaped_constructor: Option<Span>,
    invalid_jsx_text: Option<Span>,
}

impl Witnesses<'_, '_> {
    fn add_exception(&mut self, span: Span, exception: Exception) {
        let exceptions = self.exceptions.entry(span).or_default();
        if !exceptions.contains(&exception) {
            exceptions.push(exception);
        }
    }

    fn spelling(&self, span: Span) -> Option<&str> {
        self.ast
            .source()
            .get(span.start as usize..span.end as usize)
            .filter(|spelling| !spelling.is_empty())
    }

    fn visit_empty_type_list(&mut self, span: Span, exception: Exception) {
        let Some(spelling) = self.spelling(span) else {
            return;
        };
        // In TSX, adjacent `</` starts a closing-tag token unless it
        // begins a block comment. Space before `//` keeps normal trivia.
        if !spelling.starts_with('<')
            || !spelling.ends_with('>')
            || (self.ast.is_jsx() && spelling.starts_with("</") && !spelling.starts_with("</*"))
        {
            return;
        }
        // SWC reports the unsplit lexer token before peeling the first `>`.
        // The visited empty list anchors this byte for arguments and declarations,
        // including the `>=` token in `type Alias<>=Value`.
        let closing = span.end - 1;
        for width in 1..=4 {
            let Some(end) = closing.checked_add(width) else {
                break;
            };
            let diagnostic = Span::new(closing, end);
            if matches!(self.spelling(diagnostic), Some(">" | ">>" | ">>>" | ">=" | ">>=" | ">>>="))
            {
                self.add_exception(diagnostic, exception);
            } else {
                break;
            }
        }
    }

    fn visit_declaration(
        &mut self,
        declaration: VariableDeclaration,
        const_exception: Exception,
        pattern_exception: Exception,
    ) {
        let ast = self.ast;
        let kind = declaration.kind(ast);
        for item in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(item);
            let id = declarator.id(ast);
            let span = id.span(ast);
            if declarator.init(ast).is_some() || self.spelling(span).is_none() {
                continue;
            }
            let exception = if id.is_binding_identifier(ast) {
                match kind {
                    VariableKind::Const => Some(const_exception),
                    VariableKind::Using => Some(Exception::UsingBinding),
                    VariableKind::AwaitUsing => Some(Exception::AwaitUsingBinding),
                    VariableKind::Var | VariableKind::Let => None,
                }
            } else if (id.is_array_pattern(ast) || id.is_object_pattern(ast))
                && matches!(kind, VariableKind::Const | VariableKind::Let | VariableKind::Var)
            {
                Some(pattern_exception)
            } else {
                None
            };
            if let Some(exception) = exception {
                // These grammar diagnostics leave the full binding pattern and its
                // defaults in the AST, unlike an ambient function's discarded body.
                // A regular for node is entered before its initializer declaration.
                if matches!(exception, Exception::ConstStatement | Exception::PatternStatement)
                    && self.exceptions.get(&span).is_some_and(|exceptions| {
                        exceptions.iter().any(|exception| {
                            matches!(
                                exception,
                                Exception::ConstForInitializer | Exception::PatternForInitializer
                            )
                        })
                    })
                {
                    continue;
                }
                self.add_exception(span, exception);
            }
        }
    }

    fn visit_class_method(
        &mut self,
        kind: MethodDefinitionKind,
        key: PropertyKey,
        computed: bool,
        generator: bool,
    ) {
        if let Some(span) = escaped_constructor_span(self.ast, key, computed) {
            // Accessors retain their kind and generators retain their body and flag.
            // Only an ordinary bare method consumes the compiler's constructor keyword.
            if matches!(kind, MethodDefinitionKind::Get | MethodDefinitionKind::Set) {
                self.add_exception(span, Exception::EscapedConstructorAccessor);
            } else if generator {
                if kind == MethodDefinitionKind::Constructor {
                    self.add_exception(span, Exception::EscapedConstructorGenerator);
                }
            } else {
                self.escaped_constructor.get_or_insert(span);
            }
        }
    }
}

impl<'source> Visit<'source> for Witnesses<'_, 'source> {
    fn ast(&self) -> &Ast<'source> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let ast = self.ast;
        match node {
            NodeKindData::VariableDeclaration(declaration) => {
                self.visit_declaration(
                    declaration,
                    Exception::ConstStatement,
                    Exception::PatternStatement,
                );
            }
            NodeKindData::ForStatement(statement) => {
                if let Some(declaration) =
                    statement.init(ast).and_then(|init| init.as_variable_declaration(ast))
                {
                    self.visit_declaration(
                        declaration,
                        Exception::ConstForInitializer,
                        Exception::PatternForInitializer,
                    );
                }
            }
            NodeKindData::BindingIdentifier(identifier) => {
                let span = identifier.span(ast);
                if ast.get_utf8(identifier.name(ast)) == "await" && self.spelling(span).is_some() {
                    self.add_exception(span, Exception::AwaitBindingIdentifier);
                }
            }
            NodeKindData::MethodDefinition(method) => self.visit_class_method(
                method.kind(ast),
                method.key(ast),
                method.computed(ast),
                method.value(ast).generator(ast),
            ),
            NodeKindData::TsMethodDefinition(method) => self.visit_class_method(
                method.kind(ast),
                method.key(ast),
                method.computed(ast),
                method.value(ast).generator(ast),
            ),
            // These context diagnostics leave the complete expression in
            // the AST. Other diagnostics at this node remain disqualifying.
            NodeKindData::AwaitExpression(expression) => {
                self.add_exception(expression.span(ast), Exception::RecoveredAwaitExpression);
            }
            NodeKindData::YieldExpression(expression) => {
                self.add_exception(expression.span(ast), Exception::RecoveredYieldExpression);
            }
            NodeKindData::TsTypeParameterInstantiation(arguments)
                if arguments.params(ast).is_empty() =>
            {
                self.visit_empty_type_list(arguments.span(ast), Exception::EmptyTypeArguments);
            }
            NodeKindData::TsTypeParameterDeclaration(parameters)
                if parameters.params(ast).is_empty() =>
            {
                self.visit_empty_type_list(parameters.span(ast), Exception::EmptyTypeParameters);
            }
            // Inspect the original text span, not its decoded value: JSX
            // entities such as `&gt;` and `&#125;` are valid syntax.
            NodeKindData::JsxText(text) => {
                let span = text.span(ast);
                if let Some(source) = self.spelling(span)
                    && let Some(index) = source.bytes().position(|byte| matches!(byte, b'>' | b'}'))
                {
                    self.invalid_jsx_text.get_or_insert(Span::new(
                        span.start + index as u32,
                        span.start + index as u32 + 1,
                    ));
                }
            }
            _ => {}
        }
    }
}

pub(super) fn admit(ast: &Ast<'_>, diagnostics: &[Diagnostic]) -> io::Result<()> {
    let mut witnesses = Witnesses {
        ast,
        exceptions: HashMap::new(),
        escaped_constructor: None,
        invalid_jsx_text: None,
    };
    witnesses.visit_program(ast.root_program());
    for diagnostic in diagnostics {
        let admitted = Exception::from_diagnostic(diagnostic).is_some_and(|exception| {
            witnesses
                .exceptions
                .get(&diagnostic.span)
                .is_some_and(|witnesses| witnesses.contains(&exception))
        });
        if !admitted {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{diagnostics:?}")));
        }
    }
    if let Some(span) = witnesses.invalid_jsx_text {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unescaped JSX text delimiter at {span:?}"),
        ));
    }
    if let Some(span) = witnesses.escaped_constructor {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("escaped bare constructor keyword at {span:?}"),
        ));
    }
    Ok(())
}
