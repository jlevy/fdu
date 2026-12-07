//! Admission candidate for the isolated TypeScript 5.9.3 syntactic profile.
//!
//! SWC Next 0.7.0 reports some grammar checks along with syntax errors. A
//! diagnostic is eligible for an exception only when its exact binding survives
//! in the program AST. The profile also rejects escaped constructor tokens
//! which SWC accepts as bare class method names.

use std::{collections::HashMap, io, path::Path};

use swc_next_ecma_ast::{
    Ast, Diagnostic, ExprData, GetSpan, JsxAttributeValue, JsxAttributeValueData,
    MethodDefinitionKind, NodeKindData, PropertyKey, PropertyKeyData, Severity, Span,
    TsTypeParameterDeclaration, VariableDeclaration, VariableKind, Visit, VisitWith,
};

#[path = "contextual_computed_keys.rs"]
mod contextual_computed_keys;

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
    ConstructorGenerator,
    ConstructorAsyncGenerator,
    RecoveredAwaitExpression,
    RecoveredYieldExpression,
    EmptyTypeArguments,
    EmptyTypeParameters,
    EmptyJsxAttributeExpression,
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
            ("Constructor cannot be a generator", None) => Some(Self::ConstructorGenerator),
            ("Constructor cannot be async", None) => Some(Self::ConstructorAsyncGenerator),
            (
                "Await expressions are only allowed within async functions and at the top level of modules",
                None,
            ) => Some(Self::RecoveredAwaitExpression),
            ("A yield expression is only allowed in a generator body", None) => {
                Some(Self::RecoveredYieldExpression)
            }
            ("A type argument list cannot be empty", None) => Some(Self::EmptyTypeArguments),
            ("A type parameter list cannot be empty", None) => Some(Self::EmptyTypeParameters),
            (
                "JSX attribute value cannot be an empty expression",
                Some(
                    "Replace {} with a valid expression or remove the braces to use a string literal",
                ),
            ) => Some(Self::EmptyJsxAttributeExpression),
            _ => None,
        }
    }
}

/// Written escaped constructor identifier used for the accessor and keyword checks.
fn escaped_constructor_span(ast: &Ast<'_>, key: PropertyKey, computed: bool) -> Option<Span> {
    if computed {
        return None;
    }
    let identifier = key.as_identifier_name(ast)?;
    let span = identifier.span(ast);
    (ast.get_utf8(identifier.name(ast)) == "constructor"
        && ast.source().get(span.start as usize..span.end as usize)?.contains('\\'))
    .then_some(span)
}

/// TypeScript retains a generator with this original key as a method. SWC
/// assigns it constructor kind but still retains its flags, parameters and body.
pub(super) fn generator_constructor_span(
    ast: &Ast<'_>,
    kind: MethodDefinitionKind,
    key: PropertyKey,
    computed: bool,
    generator: bool,
) -> Option<Span> {
    if kind != MethodDefinitionKind::Constructor || computed || !generator {
        return None;
    }
    let span = key.span(ast);
    let spelling = ast.source().get(span.start as usize..span.end as usize)?;
    let constructor_key = match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(identifier) => {
            ast.get_utf8(identifier.name(ast)) == "constructor"
        }
        PropertyKeyData::Expr(expression) => matches!(
            ast.expr_data(expression),
            ExprData::StringLiteral(literal)
                if ast.get_wtf8(literal.value(ast)) == "constructor"
                    && !contains_invalid_numeric_string_escape(spelling)
        ),
    };
    (constructor_key && !spelling.is_empty()).then_some(span)
}

// Inspect original escape units: decoded values lose legacy octal spelling.
// TypeScript accepts only a standalone zero among numeric string escapes.
fn contains_invalid_numeric_string_escape(spelling: &str) -> bool {
    if !spelling.contains('\\') {
        return false;
    }
    let mut bytes = spelling.bytes().peekable();
    while let Some(byte) = bytes.next() {
        if byte == b'\\' {
            match bytes.next() {
                Some(b'1'..=b'9') => return true,
                Some(b'0') if bytes.peek().is_some_and(u8::is_ascii_digit) => return true,
                _ => {}
            }
        }
    }
    false
}

struct Witnesses<'ast, 'source> {
    ast: &'ast Ast<'source>,
    exceptions: HashMap<Span, Vec<Exception>>,
    escaped_constructor: Option<Span>,
    invalid_jsx_text: Option<Span>,
    ambiguous_tsx_arrow: Option<Span>,
    invalid_string_literal: Option<Span>,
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

    fn comma_outside_comments(&self, span: Span) -> bool {
        let source = self.ast.source().as_bytes();
        let end = span.end as usize;
        let mut cursor = span.start as usize;
        if source.get(cursor..end).is_none() {
            return false;
        }
        // Comments are retained in source order. Start at the suffix, rather than
        // scanning all earlier comments for each arrow. Only this parameter's
        // trailing trivia is inspected, and comment contents are skipped whole.
        let comments = self.ast.comments();
        let first = comments.partition_point(|comment| comment.span.end <= span.start);
        for comment in comments[first..].iter().take_while(|comment| comment.span.start < span.end)
        {
            let before = (comment.span.start as usize).max(cursor).min(end);
            if source[cursor..before].contains(&b',') {
                return true;
            }
            cursor = (comment.span.end as usize).max(cursor).min(end);
        }
        source[cursor..end].contains(&b',')
    }

    fn visit_tsx_arrow_parameters(&mut self, parameters: TsTypeParameterDeclaration) {
        if self.ambiguous_tsx_arrow.is_some() {
            return;
        }
        let ast = self.ast;
        let items = parameters.params(ast);
        let Some(first) = items.iter().next() else {
            return;
        };
        let first = ast.get_node_in_sub_range(first);
        let span = parameters.span(ast);
        // TypeScript 5.9.3's TSX arrow lookahead skips only an optional `const`.
        // A leading variance modifier leaves another name where it expects the
        // first parameter's comma, constraint or default. Later modifiers do not.
        let leading_variance = first.r#in(ast) || first.out(ast);
        let bare_single =
            items.len() == 1 && first.constraint(ast).is_none() && first.default(ast).is_none();
        if leading_variance
            || (bare_single
                && span.end.checked_sub(1).is_some_and(|closing| {
                    !self.comma_outside_comments(Span::new(first.span(ast).end, closing))
                }))
        {
            self.ambiguous_tsx_arrow.get_or_insert(span);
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
        is_async: bool,
    ) {
        if let Some(span) = generator_constructor_span(self.ast, kind, key, computed, generator) {
            self.add_exception(span, Exception::ConstructorGenerator);
            if is_async {
                self.add_exception(span, Exception::ConstructorAsyncGenerator);
            }
        } else if let Some(span) = escaped_constructor_span(self.ast, key, computed) {
            if matches!(kind, MethodDefinitionKind::Get | MethodDefinitionKind::Set) {
                self.add_exception(span, Exception::EscapedConstructorAccessor);
            } else if !generator {
                self.escaped_constructor.get_or_insert(span);
            }
        }
    }
}

impl<'source> Visit<'source> for Witnesses<'_, 'source> {
    fn ast(&self) -> &Ast<'source> {
        self.ast
    }

    fn visit_jsx_attribute_value(&mut self, value: JsxAttributeValue) {
        let ast = self.ast;
        match ast.jsx_attribute_value_data(value) {
            // Quoted JSX attributes are raw text, not ordinary string literals.
            JsxAttributeValueData::StringLiteral(_) => return,
            JsxAttributeValueData::JsxExpressionContainer(container) => {
                if let Some(empty) = container.expression(ast).as_jsx_empty_expression(ast) {
                    let span = container.span(ast);
                    let inside = empty.span(ast);
                    // The pinned parser retains an empty expression only when
                    // trivia separates the original braces. Anchor it in the
                    // attribute-value role; empty JSX children are not witnesses.
                    if span.start.checked_add(1) == Some(inside.start)
                        && inside.end.checked_add(1) == Some(span.end)
                        && self
                            .spelling(span)
                            .is_some_and(|text| text.starts_with('{') && text.ends_with('}'))
                    {
                        self.add_exception(span, Exception::EmptyJsxAttributeExpression);
                    }
                }
            }
            _ => {}
        }
        // Containers and nested JSX still visit ordinary string literals.
        value.visit_children_with(self);
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let ast = self.ast;
        match node {
            NodeKindData::StringLiteral(literal) if self.invalid_string_literal.is_none() => {
                let span = literal.span(ast);
                if self.spelling(span).is_none_or(contains_invalid_numeric_string_escape) {
                    self.invalid_string_literal = Some(span);
                }
            }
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
                method.value(ast).r#async(ast),
            ),
            NodeKindData::TsMethodDefinition(method) => self.visit_class_method(
                method.kind(ast),
                method.key(ast),
                method.computed(ast),
                method.value(ast).generator(ast),
                method.value(ast).r#async(ast),
            ),
            // These context diagnostics leave the complete expression in
            // the AST. Other diagnostics at this node remain disqualifying.
            NodeKindData::AwaitExpression(expression) => {
                self.add_exception(expression.span(ast), Exception::RecoveredAwaitExpression);
            }
            NodeKindData::YieldExpression(expression) => {
                self.add_exception(expression.span(ast), Exception::RecoveredYieldExpression);
            }
            NodeKindData::ArrowFunctionExpression(arrow) if ast.is_jsx() => {
                if let Some(parameters) = arrow.type_parameters(ast) {
                    self.visit_tsx_arrow_parameters(parameters);
                }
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

pub(super) fn admit(ast: &Ast<'_>, diagnostics: &[Diagnostic], path: &Path) -> io::Result<()> {
    admit_witnessed(ast, diagnostics)?;
    contextual_computed_keys::admit(ast, path)
}

// Reparsed keys share the retained-AST checks without recursively invoking
// their own source-context validation.
fn admit_witnessed(ast: &Ast<'_>, diagnostics: &[Diagnostic]) -> io::Result<()> {
    let mut witnesses = Witnesses {
        ast,
        exceptions: HashMap::new(),
        escaped_constructor: None,
        invalid_jsx_text: None,
        ambiguous_tsx_arrow: None,
        invalid_string_literal: None,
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
    if let Some(span) = witnesses.ambiguous_tsx_arrow {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("ambiguous TSX generic arrow at {span:?}"),
        ));
    }
    if let Some(span) = witnesses.invalid_string_literal {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid compiler-profile string literal at {span:?}"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{project, project_compiler_profile};

    #[test]
    fn empty_jsx_attribute_expressions_keep_strict_and_compiler_profiles_separate() {
        for inside in ["", " \t\r\n", "/* 🦀 }> */", "// comment\u{2028}", "\u{a0}\u{feff}"] {
            let source = format!(
                "\u{feff}// café 🦀\r\nfunction outer(){{return <X a={{{inside}}} raw=\"\\08\"/>}}"
            );
            assert!(project(&source, Path::new("a.tsx")).is_err(), "{source}");
            let entities = project_compiler_profile(&source, Path::new("a.tsx")).unwrap();
            assert_eq!(entities.entities.len(), 1);
            let fact = &entities.entities[0];
            assert_eq!(fact.name, "outer");
            assert_eq!(&source[fact.start as usize..fact.end as usize], "outer");
            for extension in ["js", "jsx", "ts", "mts", "cts"] {
                assert!(
                    project_compiler_profile(&source, Path::new(&format!("a.{extension}")))
                        .is_err(),
                    "{extension}: {source}"
                );
            }
        }
    }

    #[test]
    fn empty_jsx_attribute_witness_requires_exact_diagnostic_and_attribute_role() {
        use swc_next_allocator::Allocator;
        use swc_next_ecma_ast::{Label, Severity, Span};

        use super::super::{parse, with_ast};

        let source = "\u{feff}// 🦀\r\nconst x=<X a={/* comment */}/>;";
        let allocator = Allocator::new();
        let parsed = parse(&allocator, source, Path::new("a.tsx")).unwrap();
        assert_eq!(parsed.diagnostics.len(), 1);
        let diagnostic = parsed.diagnostics[0].clone();
        with_ast(&parsed.ast, |ast| {
            assert!(super::admit_witnessed(ast, std::slice::from_ref(&diagnostic)).is_ok());
            for mutation in 0..6 {
                let mut changed = diagnostic.clone();
                match mutation {
                    0 => changed.message = "Different diagnostic".into(),
                    1 => changed.help = None,
                    2 => changed.severity = Severity::Warning,
                    3 => changed
                        .labels
                        .push(Label { span: changed.span, message: "Additional evidence".into() }),
                    4 => changed.span.start += 1,
                    5 => changed.span.end -= 1,
                    _ => unreachable!(),
                }
                assert!(super::admit_witnessed(ast, &[changed]).is_err(), "{mutation}");
            }
        });
        for source in
            ["const x=<X>{/* comment */}</X>;", "const x=<X a={value}/>;", "const x=<X a={{}}/>;"]
        {
            let allocator = Allocator::new();
            let parsed = parse(&allocator, source, Path::new("a.tsx")).unwrap();
            assert!(parsed.diagnostics.is_empty());
            let start = source.find('{').unwrap() as u32;
            let end = source.rfind('}').unwrap() as u32 + 1;
            let mut fake = diagnostic.clone();
            fake.span = Span::new(start, end);
            with_ast(&parsed.ast, |ast| {
                assert!(super::admit_witnessed(ast, &[fake]).is_err(), "{source}");
            });
        }
    }

    #[test]
    fn numeric_string_escape_units_preserve_zero_and_escaped_backslashes() {
        for spelling in [r"'\1'", r"'\141'", r"'\00'", r"'\08'", r"'\09'", r"'\8'", r"'\9'"] {
            assert!(super::contains_invalid_numeric_string_escape(spelling), "{spelling}");
        }
        for spelling in [
            "'plain'",
            r"'\0'",
            r"'\0a'",
            r"'\\08'",
            r"'\x61'",
            r"'\u0061'",
            r"'\a'",
            "'\\\n08'",
            "'\\\r\n08'",
            "'\\\u{2028}08'",
        ] {
            assert!(!super::contains_invalid_numeric_string_escape(spelling), "{spelling}");
        }
    }

    #[test]
    fn numeric_string_admission_keeps_raw_and_jsx_contexts_separate() {
        for source in [
            r#"const value="p\141q";"#,
            r#""p\8q";"#,
            r#"type A=import("p\09q");"#,
            r#"declare module "p\1q" {}"#,
            r#"const el=<x value={<y value={"p\141q"}/>}/>;"#,
            r#"const value=tag`${"p\141q"}`;"#,
        ] {
            assert!(project(source, Path::new("a.tsx")).is_ok(), "{source}");
            assert!(project_compiler_profile(source, Path::new("a.tsx")).is_err(), "{source}");
        }
        for source in [
            r#"const value="p\0q";"#,
            r#"const value="p\\141q";"#,
            r#"const el=<x value="p\141q">p\8q</x>;"#,
            r#"const value=tag`p\141q`;"#,
            r#"const value=/p\141q/u;"#,
            r#"/* "\141" */ const value=1;"#,
        ] {
            assert_eq!(
                project_compiler_profile(source, Path::new("a.tsx")).unwrap(),
                project(source, Path::new("a.tsx")).unwrap(),
                "{source}"
            );
        }
    }

    #[test]
    fn tsx_arrow_commas_must_be_outside_comments() {
        for (parameters, accepted) in [
            ("T", false),
            ("T/*,*/", false),
            ("T//,\r\n", false),
            ("T,", true),
            ("T/*,*/,/*,*/", true),
            ("T//,\r\n,", true),
            ("T extends object", true),
            ("T=unknown", true),
            ("T,U", true),
        ] {
            let source =
                format!("\u{feff}// 🦀\r\nconst f=<{parameters}>(x)=>class Inner{{m(){{}}}};");
            let strict = project(&source, Path::new("arrow.tsx")).unwrap();
            let projected = project_compiler_profile(&source, Path::new("arrow.tsx"));
            assert_eq!(projected.is_ok(), accepted, "{source}");
            if let Ok(projected) = projected {
                assert_eq!(projected, strict);
            }
            for name in ["arrow.ts", "arrow.mts", "arrow.cts"] {
                assert_eq!(project_compiler_profile(&source, Path::new(name)).unwrap(), strict);
            }
        }
    }

    #[test]
    fn only_leading_variance_modifiers_change_tsx_arrow_disambiguation() {
        for (parameters, accepted) in [
            ("out T,", false),
            ("out T=unknown", false),
            ("out T extends object", false),
            ("out T,U", false),
            ("const out T,", false),
            ("T,out U", true),
            ("T,in U", true),
            ("out,", true),
            ("const out,", true),
        ] {
            let source = format!("const f=<{parameters}>(x)=>class Inner{{m(){{}}}};");
            assert!(project(&source, Path::new("arrow.tsx")).is_ok());
            assert_eq!(
                project_compiler_profile(&source, Path::new("arrow.tsx")).is_ok(),
                accepted,
                "{source}"
            );
        }
    }
}
