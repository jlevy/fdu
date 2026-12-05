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
    AwaitIndexParameter,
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
                Some(Self::AwaitIndexParameter)
            }
            _ => None,
        }
    }
}

struct Witnesses<'ast, 'source> {
    ast: &'ast Ast<'source>,
    exceptions: HashMap<Span, Exception>,
    escaped_constructor: Option<Span>,
}

impl Witnesses<'_, '_> {
    fn spelling(&self, span: Span) -> Option<&str> {
        self.ast
            .source()
            .get(span.start as usize..span.end as usize)
            .filter(|spelling| !spelling.is_empty())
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
                self.exceptions.entry(span).or_insert(exception);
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
        // The compiler consumes the constructor keyword here. Accessors and
        // generators instead consume an ordinary property name.
        if computed
            || generator
            || !matches!(kind, MethodDefinitionKind::Constructor | MethodDefinitionKind::Method)
        {
            return;
        }
        let Some(key) = key.as_identifier_name(self.ast) else {
            return;
        };
        let span = key.span(self.ast);
        if self.ast.get_utf8(key.name(self.ast)) == "constructor"
            && self.spelling(span).is_some_and(|spelling| spelling.contains('\\'))
        {
            self.escaped_constructor.get_or_insert(span);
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
            NodeKindData::TsIndexSignatureParameter(parameter) => {
                let id = parameter.name(ast);
                let span = id.span(ast);
                if ast.get_utf8(id.name(ast)) == "await" && self.spelling(span).is_some() {
                    self.exceptions.insert(span, Exception::AwaitIndexParameter);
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
            _ => {}
        }
    }
}

pub(super) fn admit(ast: &Ast<'_>, diagnostics: &[Diagnostic]) -> io::Result<()> {
    let mut witnesses = Witnesses { ast, exceptions: HashMap::new(), escaped_constructor: None };
    witnesses.visit_program(ast.root_program());
    for diagnostic in diagnostics {
        let witness = witnesses.exceptions.get(&diagnostic.span).copied();
        if witness.is_none() || witness != Exception::from_diagnostic(diagnostic) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{diagnostics:?}")));
        }
    }
    if let Some(span) = witnesses.escaped_constructor {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("escaped bare constructor keyword at {span:?}"),
        ));
    }
    Ok(())
}
