//! Candidate Python 3.12 parser projection for the whole-source corpus comparison.

use std::borrow::Cow;
use std::env;
use std::fs;
use std::hint::black_box;
use std::io::{self, Read, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use fdu_native_frontend_probes::{benchmark_checksum, worker_protocol};
use ruff_python_ast::statement_visitor::StatementVisitor;
use ruff_python_ast::token::{Token, TokenKind};
use ruff_python_ast::{
    Alias, Decorator, Expr, Identifier, Mod, Parameter, PySourceType, PythonVersion, Stmt,
    StmtFunctionDef, TypeParam, TypeParams,
};
use ruff_python_parser::{ParseOptions, Parsed, parse_unchecked};
use ruff_text_size::{Ranged, TextRange, TextSize};
use serde::Serialize;

#[path = "python/class_base_scope.rs"]
mod class_base_scope;
#[path = "python/future_directives.rs"]
mod future_directives;
#[path = "python/written_type_aliases.rs"]
mod written_type_aliases;

type Record<'source> = (&'static str, &'source str, Option<u32>, u32, u32, u32, u32, u32);

type ImportAlias = (String, Option<String>, u32, u32);
type ImportRecord = (&'static str, Option<String>, u32, Option<u32>, u32, u32, Vec<ImportAlias>);

type Span = (u32, u32);
// kind, written name, lexical parent, statement, name, written RHS.
type TypeAliasRecord<'source> = (&'static str, &'source str, Option<u32>, Span, Span, Span);
type Docstring<'source> = (u32, u32, &'source str);
type AttributeRecord<'source> =
    (&'static str, &'source str, u32, Option<Docstring<'source>>, Vec<Span>, Vec<Span>);
type MemberRecord<'source> = (&'static str, &'source str, u32, u32, u32, bool);
type ParameterRecord<'source> = (&'static str, &'source str, Span, Option<Span>, Option<Span>);
type SignatureRecord<'source> = (u32, Vec<ParameterRecord<'source>>, Option<Span>);
type TypeParameterRecord<'source> = (
    &'static str,
    u32,
    usize,
    &'static str,
    &'source str,
    Span,
    Option<Span>,
    Option<Span>,
    Vec<Span>,
);

#[derive(Clone, Copy)]
enum Projection {
    Declarations,
    Imports,
    Attributes,
    Members,
    Signatures,
    TypeParameters,
    TypeAliases,
    BaseLookups,
    ModuleClassLinks,
    ImportedClassLinks,
}

#[derive(PartialEq, Serialize)]
#[serde(untagged)]
enum Records<'source> {
    Declarations(Vec<Record<'source>>),
    Imports(Vec<ImportRecord>),
    Attributes(Vec<AttributeRecord<'source>>),
    Members(Vec<MemberRecord<'source>>),
    Signatures(Vec<SignatureRecord<'source>>),
    TypeParameters(Vec<TypeParameterRecord<'source>>),
    TypeAliases(Vec<TypeAliasRecord<'source>>),
    BaseLookups(Vec<class_base_scope::BaseLookup<'source>>),
    ModuleClassLinks(Vec<class_base_scope::ModuleBase>),
    ImportedClassLinks(class_base_scope::ImportedClassEvidence),
}

fn encoding_cookie(line: &str) -> Option<&str> {
    let comment = line.trim_start_matches([' ', '\t', '\x0c']).strip_prefix('#')?;
    comment.match_indices("coding").find_map(|(offset, marker)| {
        let text = comment[offset + marker.len()..]
            .strip_prefix([':', '='])?
            .trim_start_matches([' ', '\t']);
        let end = text
            .find(|character: char| {
                !character.is_ascii_alphanumeric() && !matches!(character, '_' | '-' | '.')
            })
            .unwrap_or(text.len());
        (end != 0).then_some(&text[..end])
    })
}

fn validate_encoding(source: &str) -> Result<(), &'static str> {
    // A UTF-8 byte sequence alone does not establish that Python reads it as UTF-8.
    // PEP 263 permits a cookie on line two only after a blank line or a comment.
    let mut lines =
        source.strip_prefix('\u{feff}').unwrap_or(source).split_inclusive(['\r', '\n']).peekable();
    let first = lines.next().unwrap_or_default();
    // A CRLF pair terminates one physical line, just like a lone CR or LF.
    if first.ends_with('\r') && lines.peek() == Some(&"\n") {
        lines.next();
    }
    let first = first.trim_end_matches(['\r', '\n']);
    let cookie = encoding_cookie(first).or_else(|| {
        let first = first.trim_start_matches([' ', '\t', '\x0c']);
        if first.is_empty() || first.starts_with('#') {
            lines.next().and_then(encoding_cookie)
        } else {
            None
        }
    });
    if let Some(cookie) = cookie {
        let normalized =
            cookie.chars().take(12).collect::<String>().to_ascii_lowercase().replace('_', "-");
        if normalized != "utf-8" && !normalized.starts_with("utf-8-") {
            return Err("the corpus projection requires a UTF-8 source encoding");
        }
    }
    Ok(())
}

fn significant(token: &Token) -> bool {
    let kind = token.kind();
    !kind.is_trivia() && !matches!(kind, TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent)
}

fn written(source: &str, range: TextRange) -> Result<&str, &'static str> {
    source
        .get(range.start().to_usize()..range.end().to_usize())
        .ok_or("AST range is outside the source")
}

fn expression_span(source: &str, expression: &Expr) -> Result<Span, &'static str> {
    let range = expression.range();
    written(source, range)?;
    Ok((range.start().to_u32(), range.end().to_u32()))
}

fn signature_record<'source>(
    source: &'source str,
    function: &StmtFunctionDef,
    owner: u32,
) -> Result<SignatureRecord<'source>, &'static str> {
    let span = |expression: &Expr| expression_span(source, expression);
    let mut records = Vec::new();
    let mut record =
        |kind, parameter: &Parameter, default: Option<&Expr>| -> Result<(), &'static str> {
            let name = parameter.name.range;
            records.push((
                kind,
                written(source, name)?,
                (name.start().to_u32(), name.end().to_u32()),
                parameter.annotation().map(span).transpose()?,
                default.map(span).transpose()?,
            ));
            Ok(())
        };

    let parameters = &function.parameters;
    for parameter in &parameters.posonlyargs {
        record("positional_only", &parameter.parameter, parameter.default())?;
    }
    for parameter in &parameters.args {
        record("positional_or_keyword", &parameter.parameter, parameter.default())?;
    }
    if let Some(parameter) = &parameters.vararg {
        record("variadic_positional", parameter, None)?;
    }
    for parameter in &parameters.kwonlyargs {
        record("keyword_only", &parameter.parameter, parameter.default())?;
    }
    if let Some(parameter) = &parameters.kwarg {
        record("variadic_keyword", parameter, None)?;
    }
    Ok((owner, records, function.returns.as_deref().map(span).transpose()?))
}

fn type_parameter_records<'source>(
    source: &'source str,
    owner_kind: &'static str,
    owner: u32,
    parameters: Option<&TypeParams>,
    records: &mut Vec<TypeParameterRecord<'source>>,
) -> Result<(), &'static str> {
    for (index, parameter) in parameters.into_iter().flatten().enumerate() {
        let (kind, name, bound, default) = match parameter {
            TypeParam::TypeVar(node) => {
                ("type_var", &node.name, node.bound.as_deref(), node.default.as_deref())
            }
            TypeParam::TypeVarTuple(node) => {
                ("type_var_tuple", &node.name, None, node.default.as_deref())
            }
            TypeParam::ParamSpec(node) => ("param_spec", &node.name, None, node.default.as_deref()),
        };
        if default.is_some() {
            return Err("type parameter defaults require Python 3.13");
        }
        let (bound_span, constraints_span, constraints) = match bound {
            Some(bound @ Expr::Tuple(tuple)) => (
                None,
                Some(expression_span(source, bound)?),
                tuple
                    .elts
                    .iter()
                    .map(|element| expression_span(source, element))
                    .collect::<Result<_, _>>()?,
            ),
            Some(bound) => (Some(expression_span(source, bound)?), None, Vec::new()),
            None => (None, None, Vec::new()),
        };
        records.push((
            owner_kind,
            owner,
            index,
            kind,
            written(source, name.range)?,
            (name.range.start().to_u32(), name.range.end().to_u32()),
            bound_span,
            constraints_span,
            constraints,
        ));
    }
    Ok(())
}

struct Collector<'source, 'parsed> {
    source: &'source str,
    tokens: &'parsed [Token],
    parent: Option<u32>,
    parent_is_class: bool,
    records: Records<'source>,
    error: Option<&'static str>,
}

impl<'source> Collector<'source, '_> {
    fn declaration_prefix(
        &self,
        kind: &'static str,
        identifier: &Identifier,
    ) -> Result<(TextSize, usize), &'static str> {
        let name = identifier.range;
        let name_index = self.tokens.partition_point(|token| token.start() < name.start());
        let Some(token) = self.tokens.get(name_index) else {
            return Err("declaration identifier has no token");
        };
        if token.kind() != TokenKind::Identifier || token.range() != name {
            return Err("declaration identifier disagrees with its source token");
        }
        // Ruff's AST includes decorators at the start of each declaration.
        // The reference interval starts at the defining keyword, including async.
        let mut preceding =
            self.tokens[..name_index].iter().rev().filter(|token| significant(token));
        let keyword = preceding.next().ok_or("declaration has no defining keyword")?;
        let expected = if kind == "class" { TokenKind::Class } else { TokenKind::Def };
        if keyword.kind() != expected {
            return Err("unexpected declaration keyword");
        }
        let start = if kind == "async_function" {
            preceding
                .next()
                .filter(|token| token.kind() == TokenKind::Async)
                .ok_or("asynchronous declaration has no async token")?
                .start()
        } else {
            keyword.start()
        };

        Ok((start, name_index))
    }

    fn declaration_record(
        &self,
        kind: &'static str,
        name: TextRange,
        range: TextRange,
        body: &[Stmt],
        prefix: (TextSize, usize),
    ) -> Result<Record<'source>, &'static str> {
        let (start, name_index) = prefix;
        let spelling = written(self.source, name)?;

        // The last colon before the first body statement terminates the header.
        // Earlier colons may belong to annotations, dicts, slices or lambdas.
        let body_start = body.first().ok_or("declaration has no body statement")?.start();
        let body_index = self.tokens.partition_point(|token| token.start() < body_start);
        let header_end = self
            .tokens
            .get(name_index + 1..body_index)
            .and_then(|tokens| tokens.iter().rfind(|token| token.kind() == TokenKind::Colon))
            .ok_or("declaration header has no terminating colon")?
            .end();

        // Ruff's node range deliberately omits a terminal semicolon. CPython
        // includes the trailing separator of the final simple-statement suite.
        let end_index = self.tokens.partition_point(|token| token.start() < range.end());
        let end = self
            .tokens
            .get(end_index)
            .filter(|token| token.kind() == TokenKind::Semi)
            .map_or(range.end(), Ranged::end);

        if !(range.start() <= start
            && start < name.start()
            && name.start() < name.end()
            && name.end() < header_end
            && header_end <= body_start
            && body_start < range.end()
            && end.to_usize() <= self.source.len())
        {
            return Err("inconsistent declaration byte ranges");
        }

        Ok((
            kind,
            spelling,
            self.parent,
            start.to_u32(),
            end.to_u32(),
            name.start().to_u32(),
            name.end().to_u32(),
            header_end.to_u32(),
        ))
    }

    fn attribute_record(
        &self,
        kind: &'static str,
        name: TextRange,
        start: TextSize,
        body: &[Stmt],
        decorators: &[Decorator],
        bases: &[Expr],
    ) -> Result<AttributeRecord<'source>, &'static str> {
        // CPython recognizes a docstring only when the first statement is a plain
        // string expression. Its value span excludes enclosing parentheses and
        // includes the source between implicitly concatenated string literals.
        let docstring = match body.first() {
            Some(Stmt::Expr(node)) if matches!(node.value.as_ref(), Expr::StringLiteral(_)) => {
                let range = node.value.range();
                Some((range.start().to_u32(), range.end().to_u32(), written(self.source, range)?))
            }
            _ => None,
        };
        let decorators = decorators
            .iter()
            .map(|decorator| expression_span(self.source, &decorator.expression))
            .collect::<Result<_, &'static str>>()?;
        let bases = bases
            .iter()
            .map(|base| expression_span(self.source, base))
            .collect::<Result<_, &'static str>>()?;
        Ok((kind, written(self.source, name)?, start.to_u32(), docstring, decorators, bases))
    }
}

fn class_members<'source>(
    source: &'source str,
    body: &[Stmt],
    owner: u32,
    records: &mut Vec<MemberRecord<'source>>,
) -> Result<(), &'static str> {
    let mut record = |kind, name: TextRange, asynchronous| {
        let spelling = written(source, name)?;
        records.push((
            kind,
            spelling,
            name.start().to_u32(),
            name.end().to_u32(),
            owner,
            asynchronous,
        ));
        Ok::<_, &'static str>(())
    };
    // Walk just the direct class suite here. The statement visitor separately discovers
    // every nested class, with its own defining keyword as the owner of its members.
    for stmt in body {
        let targets = match stmt {
            Stmt::FunctionDef(node) => {
                let kind = if node.name.as_str() == "__init__" { "constructor" } else { "method" };
                record(kind, node.name.range, node.is_async)?;
                continue;
            }
            Stmt::Assign(node) => node.targets.as_slice(),
            Stmt::AnnAssign(node) => std::slice::from_ref(node.target.as_ref()),
            _ => continue,
        };
        for target in targets {
            if let Expr::Name(name) = target {
                record("field", name.range(), false)?;
            }
        }
    }
    Ok(())
}

fn import_record(
    stmt: &Stmt,
    parent: Option<u32>,
    source_len: usize,
) -> Result<Option<ImportRecord>, &'static str> {
    let (kind, module, level, aliases): (_, _, _, &[Alias]) = match stmt {
        Stmt::Import(node) => ("import", None, 0, &node.names),
        Stmt::ImportFrom(node) => {
            ("from_import", node.module.as_ref().map(Identifier::as_str), node.level, &node.names)
        }
        _ => return Ok(None),
    };
    let start = stmt.start();
    let end = stmt.end();
    if start >= end || end.to_usize() > source_len || aliases.is_empty() {
        return Err("inconsistent import statement");
    }
    let aliases = aliases
        .iter()
        .map(|alias| {
            let alias_start = alias.start();
            let alias_end = alias.end();
            if !(start < alias_start && alias_start < alias_end && alias_end <= end)
                || !alias.name.is_valid()
            {
                return Err("inconsistent import alias");
            }
            Ok((
                alias.name.as_str().to_owned(),
                alias.asname.as_ref().map(|name| name.as_str().to_owned()),
                alias_start.to_u32(),
                alias_end.to_u32(),
            ))
        })
        .collect::<Result<_, _>>()?;
    Ok(Some((
        kind,
        module.map(str::to_owned),
        level,
        parent,
        start.to_u32(),
        end.to_u32(),
        aliases,
    )))
}

impl<'ast> StatementVisitor<'ast> for Collector<'_, '_> {
    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        if self.error.is_some() {
            return;
        }
        if let (Stmt::TypeAlias(alias), Records::TypeAliases(records)) = (stmt, &mut self.records) {
            match written_type_aliases::record(
                self.source,
                alias,
                self.tokens,
                self.parent,
                self.parent_is_class,
            ) {
                Ok(record) => records.push(record),
                Err(error) => self.error = Some(error),
            }
            return;
        }
        if let (Stmt::TypeAlias(alias), Records::TypeParameters(records)) =
            (stmt, &mut self.records)
        {
            // A type alias has no decorator prefix; its AST starts at the soft keyword.
            let start = alias.range.start();
            let index = self.tokens.partition_point(|token| token.start() < start);
            // Indent/dedent tokens can share the keyword's original offset.
            if !self.tokens[index..]
                .iter()
                .take_while(|token| token.start() == start)
                .any(|token| token.kind() == TokenKind::Type)
            {
                self.error = Some("type alias has no defining keyword");
                return;
            }
            if let Err(error) = type_parameter_records(
                self.source,
                "type_alias",
                start.to_u32(),
                alias.type_params.as_deref(),
                records,
            ) {
                self.error = Some(error);
            }
            return;
        }
        let (kind, identifier, body, decorators, bases): (_, _, _, _, &[Expr]) = match stmt {
            Stmt::ClassDef(node) => (
                "class",
                &node.name,
                node.body.as_slice(),
                node.decorator_list.as_slice(),
                node.arguments.as_ref().map_or(&[][..], |arguments| arguments.args.as_slice()),
            ),
            Stmt::FunctionDef(node) => (
                if node.is_async { "async_function" } else { "function" },
                &node.name,
                node.body.as_slice(),
                node.decorator_list.as_slice(),
                &[],
            ),
            _ => {
                if let Records::Imports(records) = &mut self.records {
                    match import_record(stmt, self.parent, self.source.len()) {
                        Ok(Some(record)) => records.push(record),
                        Ok(None) => {}
                        Err(error) => self.error = Some(error),
                    }
                }
                ruff_python_ast::statement_visitor::walk_stmt(self, stmt);
                return;
            }
        };

        let prefix = match self.declaration_prefix(kind, identifier) {
            Ok(prefix) => prefix,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        if let Records::TypeParameters(records) = &mut self.records {
            let parameters = match stmt {
                Stmt::ClassDef(node) => node.type_params.as_deref(),
                Stmt::FunctionDef(node) => node.type_params.as_deref(),
                _ => unreachable!("only declarations reach this branch"),
            };
            if let Err(error) =
                type_parameter_records(self.source, kind, prefix.0.to_u32(), parameters, records)
            {
                self.error = Some(error);
                return;
            }
        }
        if matches!(self.records, Records::Declarations(_)) {
            match self.declaration_record(kind, identifier.range, stmt.range(), body, prefix) {
                Ok(record) => {
                    if let Records::Declarations(records) = &mut self.records {
                        records.push(record);
                    }
                }
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            }
        } else if matches!(self.records, Records::Attributes(_)) {
            match self.attribute_record(kind, identifier.range, prefix.0, body, decorators, bases) {
                Ok(record) => {
                    if let Records::Attributes(records) = &mut self.records {
                        records.push(record);
                    }
                }
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            }
        } else if kind == "class"
            && let Records::Members(records) = &mut self.records
            && let Err(error) = class_members(self.source, body, prefix.0.to_u32(), records)
        {
            self.error = Some(error);
            return;
        } else if let (Stmt::FunctionDef(function), Records::Signatures(records)) =
            (stmt, &mut self.records)
        {
            match signature_record(self.source, function, prefix.0.to_u32()) {
                Ok(record) => records.push(record),
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            }
        }
        let previous = self.parent.replace(prefix.0.to_u32());
        let previous_is_class = std::mem::replace(&mut self.parent_is_class, kind == "class");
        self.visit_body(body);
        self.parent = previous;
        self.parent_is_class = previous_is_class;
    }
}

fn parse_source(source: &str) -> Result<Parsed<Mod>, String> {
    parse_projection_source(source, Projection::Declarations)
}

fn parse_projection_source(source: &str, projection: Projection) -> Result<Parsed<Mod>, String> {
    validate_encoding(source)?;
    parse_after_encoding_check(source, projection)
}

fn parse_after_encoding_check(source: &str, projection: Projection) -> Result<Parsed<Mod>, String> {
    if source.as_bytes().contains(&0) {
        return Err("Python source cannot contain a null byte".into());
    }
    if u32::try_from(source.len()).is_err() {
        return Err("source exceeds parser byte offsets".into());
    }
    let options =
        ParseOptions::from(PySourceType::Python).with_target_version(PythonVersion::PY312);
    let parsed = parse_unchecked(source, options.clone());
    let parsed = if matches!(projection, Projection::TypeAliases) {
        future_directives::check_and_apply(source, parsed, options)?
    } else {
        parsed
    };
    if let Some(error) = parsed.errors().first() {
        return Err(error.to_string());
    }
    if let Some(error) = parsed.unsupported_syntax_errors().first() {
        return Err(error.to_string());
    }
    Ok(parsed)
}

fn project<'source>(
    source: &'source str,
    parsed: &Parsed<Mod>,
    projection: Projection,
) -> Result<Records<'source>, String> {
    let Mod::Module(module) = parsed.syntax() else {
        return Err("expected a Python module".into());
    };
    let mut collector = Collector {
        source,
        tokens: parsed.tokens(),
        parent: None,
        parent_is_class: false,
        records: match projection {
            Projection::Declarations => Records::Declarations(Vec::new()),
            Projection::Imports => Records::Imports(Vec::new()),
            Projection::Attributes => Records::Attributes(Vec::new()),
            Projection::Members => Records::Members(Vec::new()),
            Projection::Signatures => Records::Signatures(Vec::new()),
            Projection::TypeParameters => Records::TypeParameters(Vec::new()),
            Projection::TypeAliases => Records::TypeAliases(Vec::new()),
            Projection::BaseLookups => {
                return class_base_scope::collect(source, &module.body, parsed.tokens())
                    .map(Records::BaseLookups)
                    .map_err(str::to_owned);
            }
            Projection::ModuleClassLinks => {
                return class_base_scope::module_class_links(source, &module.body, parsed.tokens())
                    .map(Records::ModuleClassLinks)
                    .map_err(str::to_owned);
            }
            Projection::ImportedClassLinks => {
                return class_base_scope::imported_class_links(
                    source,
                    &module.body,
                    parsed.tokens(),
                )
                .map(Records::ImportedClassLinks)
                .map_err(str::to_owned);
            }
        },
        error: None,
    };
    collector.visit_body(&module.body);
    if let Some(error) = collector.error {
        return Err(error.into());
    }
    match &mut collector.records {
        Records::Declarations(records) => records.sort_unstable_by_key(|record| record.3),
        Records::TypeAliases(records) => records.sort_unstable_by_key(|record| record.3.0),
        Records::Imports(records) => records.sort_unstable_by_key(|record| record.4),
        Records::Attributes(records) => records.sort_unstable_by_key(|record| record.2),
        Records::Members(records) => records.sort_unstable_by_key(|record| record.2),
        Records::BaseLookups(_) | Records::ModuleClassLinks(_) | Records::ImportedClassLinks(_) => {
            unreachable!("base scopes have their own collector")
        }
        Records::Signatures(records) => records.sort_unstable_by_key(|record| record.0),
        Records::TypeParameters(records) => {
            records.sort_unstable_by_key(|record| (record.1, record.2))
        }
    }
    Ok(collector.records)
}

fn collect(source: &str, projection: Projection) -> Result<Records<'_>, String> {
    project(source, &parse_projection_source(source, projection)?, projection)
}

fn serve_declarations(
    input: impl Read,
    output: impl Write,
    typed_encoding: bool,
) -> io::Result<()> {
    worker_protocol::serve(input, output, |request, response| {
        // The supplied bytes establish source identity. The filename is never reopened.
        let source = &request.source;
        if let Err(error) = validate_encoding(source) {
            return if typed_encoding {
                response.refuse_encoding(error)
            } else {
                response.refuse(error)
            };
        }
        let projection = Projection::Declarations;
        match parse_after_encoding_check(source, projection)
            .and_then(|parsed| project(source, &parsed, projection))
        {
            Ok(records) => response.complete(&records),
            Err(error) => response.refuse(&error),
        }
    })
}

const DECLARATION_WORKER_HELLO: &[u8] = concat!(
    r#"{"protocol":"fdu.python-declarations-worker/1","#,
    r#""producer":"ruff-python-parser-0.0.23/py312/declarations","#,
    r#""version":1,"options_fingerprint":0}"#,
)
.as_bytes();

const TYPED_ENCODING_OPTION: &str = "--typed-encoding";
const TYPED_ENCODING_HELLO: &[u8] = concat!(
    r#"{"protocol":"fdu.python-declarations-worker/1-typed-encoding","#,
    r#""producer":"ruff-python-parser-0.0.23/py312/declarations","#,
    r#""version":1,"options_fingerprint":0}"#,
)
.as_bytes();

fn serve_declarations_v1(
    input: impl Read,
    mut output: impl Write,
    typed_encoding: bool,
) -> io::Result<()> {
    // The caller can verify the selected parser before sending source bytes.
    let hello = if typed_encoding { TYPED_ENCODING_HELLO } else { DECLARATION_WORKER_HELLO };
    let length = u32::try_from(hello.len()).map_err(io::Error::other)?;
    output.write_all(&length.to_be_bytes())?;
    output.write_all(hello)?;
    output.flush()?;
    serve_declarations(input, output, typed_encoding)
}

#[derive(Serialize)]
struct ClassGraphRecords<'source> {
    declarations: Records<'source>,
    bases: Vec<class_base_scope::ModuleBase>,
}

fn project_class_graph(source: &str) -> Result<ClassGraphRecords<'_>, String> {
    let parsed = parse_source(source)?;
    let Mod::Module(module) = parsed.syntax() else {
        return Err("expected a Python module".into());
    };
    Ok(ClassGraphRecords {
        declarations: project(source, &parsed, Projection::Declarations)?,
        bases: class_base_scope::module_class_links(source, &module.body, parsed.tokens())
            .map_err(str::to_owned)?,
    })
}

fn serve_class_graph(input: impl Read, output: impl Write) -> io::Result<()> {
    worker_protocol::serve(input, output, |request, response| {
        match project_class_graph(&request.source) {
            Ok(records) => response.complete(&records),
            Err(error) => response.refuse(&error),
        }
    })
}

#[derive(Serialize)]
struct ImportGraphRecords<'source> {
    declarations: Records<'source>,
    bases: Vec<class_base_scope::ModuleBase>,
    imports: class_base_scope::RetainedImportFacts,
    #[serde(skip_serializing_if = "Option::is_none")]
    dependencies: Option<Vec<ImportRecord>>,
}

fn project_import_graph(
    source: &str,
    include_dependencies: bool,
) -> Result<ImportGraphRecords<'_>, String> {
    let parsed = parse_source(source)?;
    let Mod::Module(module) = parsed.syntax() else {
        return Err("expected a Python module".into());
    };
    let (bases, imports) =
        class_base_scope::retained_import_facts(source, &module.body, parsed.tokens())
            .map_err(str::to_owned)?;
    let dependencies = if include_dependencies {
        let Records::Imports(rows) = project(source, &parsed, Projection::Imports)? else {
            unreachable!("import projection only emits import records");
        };
        Some(rows)
    } else {
        None
    };
    Ok(ImportGraphRecords {
        declarations: project(source, &parsed, Projection::Declarations)?,
        bases,
        imports,
        dependencies,
    })
}

fn serve_import_graph(
    input: impl Read,
    output: impl Write,
    include_dependencies: bool,
) -> io::Result<()> {
    worker_protocol::serve(input, output, |request, response| {
        match project_import_graph(&request.source, include_dependencies) {
            Ok(records) => response.complete(&records),
            Err(error) => response.refuse(&error),
        }
    })
}

fn benchmark(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<(), String> {
    let rounds = args
        .next()
        .and_then(|rounds| rounds.to_str()?.parse::<NonZeroUsize>().ok())
        .ok_or("benchmark requires a positive round count")?;
    let mut paths = args.peekable();
    paths.next_if(|path| path == "--");
    let files = paths
        .map(|path| {
            let path = PathBuf::from(path);
            let source = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            Ok((path, source))
        })
        .collect::<Result<Vec<_>, String>>()?;
    if files.is_empty() {
        return Err("benchmark requires at least one source file".into());
    }

    let warm = files
        .iter()
        .map(|(path, source)| {
            let parsed =
                parse_source(source).map_err(|error| format!("{}: {error}", path.display()))?;
            drop(black_box(parsed));
            collect(source, Projection::Declarations)
                .map_err(|error| format!("{}: {error}", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut pairs = Vec::with_capacity(rounds.get());
    for round in 0..rounds.get() {
        let arm = |with_declarations| {
            let mut elapsed = 0;
            for ((path, source), expected) in files.iter().zip(&warm) {
                let start = Instant::now();
                let parsed = parse_source(black_box(source))
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                let records = if with_declarations {
                    Some(
                        project(source, &parsed, Projection::Declarations)
                            .map_err(|error| format!("{}: {error}", path.display()))?,
                    )
                } else {
                    None
                };
                black_box(&parsed);
                black_box(&records);
                elapsed += start.elapsed().as_nanos();
                if records.as_ref().is_some_and(|records| records != expected) {
                    return Err(format!("{}: ordered declarations changed", path.display()));
                }
            }
            Ok(elapsed)
        };
        let parse_first = round % 2 == 1;
        let (parse_only, parse_and_declarations) = if parse_first {
            (arm(false)?, arm(true)?)
        } else {
            let with_declarations = arm(true)?;
            (arm(false)?, with_declarations)
        };
        pairs.push(serde_json::json!({
            "order": if parse_first { ["parse", "project"] } else { ["project", "parse"] },
            "parseNs": parse_only,
            "projectNs": parse_and_declarations,
        }));
    }

    let files = files
        .iter()
        .zip(&warm)
        .map(|((path, source), records)| {
            let Records::Declarations(records) = records else {
                unreachable!("benchmark uses declaration records")
            };
            serde_json::json!({
                "path": path.to_string_lossy(),
                "bytes": source.len(),
                "sourceChecksum": benchmark_checksum(source.as_bytes()),
                "declarations": records.len(),
            })
        })
        .collect::<Vec<_>>();
    let receipt = serde_json::json!({
        "schema": 1,
        "backend": "ruff-python-parser/0.0.23",
        "projection": "python-source-declarations-v1",
        "checksum": "fnv1a64",
        "warmupPairs": 1,
        "files": files,
        "pairs": pairs,
    });
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &receipt).map_err(|error| error.to_string())?;
    writeln!(stdout).map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1).peekable();
    if let Some(mode) = args.next_if(|arg| {
        arg == "--worker"
            || arg == "--declaration-worker-v1"
            || arg == "--class-graph-worker"
            || arg == "--import-graph-worker"
            || arg == "--import-dependency-worker"
    }) {
        let option = args.next();
        let typed_encoding = mode == "--declaration-worker-v1"
            && option.as_ref().is_some_and(|arg| arg == TYPED_ENCODING_OPTION);
        if (option.is_some() && !typed_encoding) || args.next().is_some() {
            if mode == "--declaration-worker-v1" {
                eprintln!("usage: python-probe --declaration-worker-v1 [--typed-encoding]");
            } else {
                eprintln!(
                    "usage: python-probe --worker | --class-graph-worker | --import-graph-worker | --import-dependency-worker"
                );
            }
            return ExitCode::FAILURE;
        }
        let outcome = match mode.to_str() {
            Some("--declaration-worker-v1") => {
                serve_declarations_v1(io::stdin().lock(), io::stdout().lock(), typed_encoding)
            }
            Some("--class-graph-worker") => {
                serve_class_graph(io::stdin().lock(), io::stdout().lock())
            }
            Some("--import-graph-worker" | "--import-dependency-worker") => serve_import_graph(
                io::stdin().lock(),
                io::stdout().lock(),
                mode == "--import-dependency-worker",
            ),
            _ => serve_declarations(io::stdin().lock(), io::stdout().lock(), false),
        };
        return match outcome {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("Python worker: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if args.next_if(|arg| arg == "--benchmark").is_some() {
        return match benchmark(args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("Python benchmark: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let (projection, path) = match (args.next(), args.next(), args.next()) {
        (Some(flag), Some(path), None) if flag == "--imports" => (Projection::Imports, path),
        (Some(flag), Some(path), None) if flag == "--attributes" => (Projection::Attributes, path),
        (Some(flag), Some(path), None) if flag == "--members" => (Projection::Members, path),
        (Some(flag), Some(path), None) if flag == "--signatures" => (Projection::Signatures, path),
        (Some(flag), Some(path), None) if flag == "--type-aliases" => {
            (Projection::TypeAliases, path)
        }
        (Some(flag), Some(path), None) if flag == "--type-parameters" => {
            (Projection::TypeParameters, path)
        }
        (Some(flag), Some(path), None) if flag == "--base-lookups" => {
            (Projection::BaseLookups, path)
        }
        (Some(flag), Some(path), None) if flag == "--module-class-links" => {
            (Projection::ModuleClassLinks, path)
        }
        (Some(flag), Some(path), None) if flag == "--imported-class-links" => {
            (Projection::ImportedClassLinks, path)
        }
        (Some(path), None, None)
            if path != "--imports"
                && path != "--attributes"
                && path != "--members"
                && path != "--signatures"
                && path != "--type-parameters"
                && path != "--type-aliases"
                && path != "--base-lookups"
                && path != "--module-class-links"
                && path != "--imported-class-links" =>
        {
            (Projection::Declarations, path)
        }
        _ => {
            eprintln!(
                "usage: python-probe [--imports | --attributes | --members | --signatures | --type-parameters | --type-aliases | --base-lookups | --module-class-links | --imported-class-links] (SOURCE_PATH | --stdin)"
            );
            eprintln!("       python-probe --benchmark ROUNDS [--] SOURCE_PATH...");
            eprintln!(
                "       python-probe --worker | --declaration-worker-v1 [--typed-encoding] | --class-graph-worker | --import-graph-worker | --import-dependency-worker"
            );
            return ExitCode::FAILURE;
        }
    };
    let (label, source) = if path == "--stdin" {
        let mut bytes = Vec::new();
        let result = io::stdin().lock().read_to_end(&mut bytes).map(|_| bytes);
        (Cow::Borrowed("<stdin>"), result)
    } else {
        (path.to_string_lossy(), fs::read(&path))
    };
    let bytes = match source {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{label}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let records = match std::str::from_utf8(&bytes)
        .map_err(|error| error.to_string())
        .and_then(|source| collect(source, projection))
    {
        Ok(records) => records,
        Err(error) => {
            eprintln!("{label}: {error}");
            return ExitCode::from(2);
        }
    };
    let mut stdout = io::stdout().lock();
    let result = serde_json::to_writer(&mut stdout, &records)
        .and_then(|()| writeln!(stdout).map_err(serde_json::Error::io));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("could not write Python records: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framed_request(id: u32, source: &str) -> Vec<u8> {
        let message = serde_json::to_vec(&serde_json::json!({
            "id": id,
            "sourceName": "not-on-disk/example.py",
            "source": source,
        }))
        .unwrap();
        let mut frame = u32::try_from(message.len()).unwrap().to_be_bytes().to_vec();
        frame.extend(message);
        frame
    }

    fn single_response(mut frame: &[u8]) -> &[u8] {
        let mut length = [0; 4];
        frame.read_exact(&mut length).unwrap();
        assert_eq!(frame.len(), u32::from_be_bytes(length) as usize);
        frame
    }

    #[test]
    fn worker_uses_framed_original_sources_and_continues_after_refusal() {
        let valid = "\u{feff}# coding: UTF-8\r\ndef K(): pass\r\n";
        let mut input = Vec::new();
        for (id, source) in [
            (1, valid),
            (2, "# coding: latin-1\ndef declared(): pass\n"),
            (3, "def incomplete("),
            (4, "# no declarations\n"),
        ] {
            input.extend(framed_request(id, source));
        }

        let mut output = Vec::new();
        serve_declarations(input.as_slice(), &mut output, false).unwrap();
        let mut output = output.as_slice();
        for id in 1..=4 {
            let mut header = [0; 4];
            output.read_exact(&mut header).unwrap();
            let length = usize::try_from(u32::from_be_bytes(header)).unwrap();
            let (frame, remaining) = output.split_at(length);
            let response: serde_json::Value = serde_json::from_slice(frame).unwrap();
            assert_eq!(response["id"], id);
            match id {
                1 => {
                    assert_eq!(response["status"], "complete");
                    // CPython 3.12.13 AST and tokenizer offsets in the original bytes.
                    assert_eq!(
                        response["payload"],
                        serde_json::json!([["function", "K", null, 20, 35, 24, 27, 30]])
                    );
                }
                4 => {
                    assert_eq!(response["status"], "complete");
                    assert_eq!(response["payload"], serde_json::json!([]));
                }
                _ => {
                    assert_eq!(response["status"], "error");
                    assert_eq!(response["error"]["code"], "source_refused");
                    assert!(response.get("payload").is_none());
                }
            }
            output = remaining;
        }
        assert!(output.is_empty());
    }

    #[test]
    fn versioned_declaration_worker_hello_precedes_the_unchanged_reply_frames() {
        let request = [
            framed_request(1, "def declared(): pass\n"),
            framed_request(2, "def incomplete("),
            framed_request(3, "# no declarations\n"),
        ]
        .concat();
        let mut legacy = Vec::new();
        serve_declarations(request.as_slice(), &mut legacy, false).unwrap();
        let mut versioned = Vec::new();
        serve_declarations_v1(request.as_slice(), &mut versioned, false).unwrap();

        let hello_end = 4 + u32::from_be_bytes(versioned[..4].try_into().unwrap()) as usize;
        let (hello, replies) = versioned.split_at(hello_end);
        let hello: serde_json::Value = serde_json::from_slice(single_response(hello)).unwrap();
        assert_eq!(
            hello,
            serde_json::json!({
                "protocol": "fdu.python-declarations-worker/1",
                "producer": "ruff-python-parser-0.0.23/py312/declarations",
                "version": 1,
                "options_fingerprint": 0,
            })
        );
        assert_eq!(replies, legacy);
    }

    #[test]
    fn only_the_selected_worker_mode_identifies_an_unsupported_source_encoding() {
        let request = framed_request(1, "#coding:latin1\r\n\r\n\r\n\r\n");
        for (typed, code) in [(false, "source_refused"), (true, "unsupported_encoding")] {
            let mut output = Vec::new();
            serve_declarations_v1(request.as_slice(), &mut output, typed).unwrap();
            let expected = if typed { TYPED_ENCODING_HELLO } else { DECLARATION_WORKER_HELLO };
            let hello_end = 4 + expected.len();
            assert_eq!(single_response(&output[..hello_end]), expected);
            let reply: serde_json::Value =
                serde_json::from_slice(single_response(&output[hello_end..])).unwrap();
            assert_eq!(reply["id"], 1);
            assert_eq!(reply["status"], "error");
            assert_eq!(reply["error"]["code"], code);
            assert!(reply.get("payload").is_none());
        }
    }

    #[test]
    fn versioned_declaration_worker_keeps_hello_separate_from_protocol_failure() {
        let mut output = Vec::new();
        let error = serve_declarations_v1([0, 0, 0, 0].as_slice(), &mut output, false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(single_response(&output), DECLARATION_WORKER_HELLO);
    }

    #[test]
    fn dependency_worker_adds_all_written_imports_to_the_retained_graph_frame() {
        let source = concat!(
            "\u{feff}# coding: UTF-8 🐍\r\n",
            "import facts as marker\r\n",
            "if gate:\r\n",
            "    from ..pack import witness as seen\r\n",
            "from bases import Base\r\n",
            "class Child(Base):\r\n",
            "    def load(self):\r\n",
            "        import tools.ext as helper\r\n",
        );
        let request = framed_request(7, source);
        let mut with_dependencies = Vec::new();
        serve_import_graph(request.as_slice(), &mut with_dependencies, true).unwrap();
        let mut response: serde_json::Value =
            serde_json::from_slice(single_response(&with_dependencies)).unwrap();
        assert_eq!(response["status"], "complete");
        assert_eq!(response["id"], 7);
        assert_eq!(
            response["payload"].as_object_mut().unwrap().remove("dependencies").unwrap(),
            // Original-byte offsets cross-checked against CPython's AST.
            serde_json::json!([
                ["import", null, 0, null, 25, 47, [["facts", "marker", 32, 47]]],
                ["from_import", "pack", 2, null, 63, 97, [["witness", "seen", 82, 97]]],
                ["from_import", "bases", 0, null, 99, 121, [["Base", null, 117, 121]]],
                ["import", null, 0, 147, 172, 198, [["tools.ext", "helper", 179, 198]]],
            ])
        );
        assert_eq!(response["payload"]["imports"]["bases"][0]["outcome"], "import");
        assert_eq!(
            response["payload"]["imports"]["bases"][0]["import_span"],
            serde_json::json!([117, 121])
        );
        let mut existing_graph = Vec::new();
        serve_import_graph(request.as_slice(), &mut existing_graph, false).unwrap();
        assert_eq!(
            response,
            serde_json::from_slice::<serde_json::Value>(single_response(&existing_graph)).unwrap()
        );
    }

    #[test]
    fn worker_modes_keep_distinct_existing_wire_shapes() {
        let request = framed_request(3, "# no declarations or imports\n");
        let mut output = Vec::new();
        serve_declarations(request.as_slice(), &mut output, false).unwrap();
        assert_eq!(single_response(&output), br#"{"status":"complete","id":3,"payload":[]}"#);

        output.clear();
        serve_class_graph(request.as_slice(), &mut output).unwrap();
        assert_eq!(
            single_response(&output),
            br#"{"status":"complete","id":3,"payload":{"declarations":[],"bases":[]}}"#
        );

        output.clear();
        serve_import_graph(request.as_slice(), &mut output, false).unwrap();
        assert_eq!(single_response(&output), br#"{"status":"complete","id":3,"payload":{"declarations":[],"bases":[],"imports":{"classes":[],"bases":[]}}}"#);

        output.clear();
        serve_import_graph(request.as_slice(), &mut output, true).unwrap();
        assert_eq!(single_response(&output), br#"{"status":"complete","id":3,"payload":{"declarations":[],"bases":[],"imports":{"classes":[],"bases":[]},"dependencies":[]}}"#);
    }

    fn project(source: &str) -> Result<Vec<Record<'_>>, String> {
        let Records::Declarations(records) = collect(source, Projection::Declarations)? else {
            unreachable!("declaration collection always returns declaration records");
        };
        Ok(records)
    }

    fn import_facts(source: &str) -> serde_json::Value {
        serde_json::to_value(collect(source, Projection::Imports).unwrap()).unwrap()
    }

    fn attribute_facts(source: &str) -> serde_json::Value {
        serde_json::to_value(collect(source, Projection::Attributes).unwrap()).unwrap()
    }

    #[test]
    fn matches_cpython_direct_class_members_and_original_byte_ranges() {
        // CPython 3.12.13 AST and tokenizer on these original BOM/CRLF bytes.
        let source = concat!(
            "\u{feff}# coding: UTF-8\r\n",
            "class K[T]:\r\n",
            "    field = field = 1\r\n",
            "    Ω: int\r\n",
            "    (named): int = 2\r\n",
            "    a, b = 1, 2\r\n",
            "    ext.name = values[0] = 3\r\n",
            "    prior += 1\r\n",
            "    @decorator\r\n",
            "    async def __𝚒nit__(self):\r\n",
            "        self.instance = 1\r\n",
            "        def hidden(): pass\r\n",
            "        class Local: member = 2\r\n",
            "    def direct(self): pass\r\n",
            "    if flag:\r\n",
            "        ignored = 1\r\n",
            "        def ignored_method(self): pass\r\n",
            "        class Conditional: included: int\r\n",
            "    class Nested:\r\n",
            "        inner = 3\r\n",
            "        def __init__(self): pass\r\n",
            "def free(): pass\r\n",
        );
        let records = collect(source, Projection::Members).unwrap();
        assert_eq!(
            serde_json::to_value(records).unwrap(),
            serde_json::json!([
                ["field", "field", 39, 44, 20, false],
                ["field", "field", 47, 52, 20, false],
                ["field", "Ω", 62, 64, 20, false],
                ["field", "named", 76, 81, 20, false],
                ["constructor", "__𝚒nit__", 186, 197, 20, true],
                ["field", "member", 282, 288, 269, false],
                ["method", "direct", 302, 308, 20, false],
                ["field", "included", 424, 432, 405, false],
                ["field", "inner", 466, 471, 443, false],
                ["constructor", "__init__", 489, 497, 443, false],
            ])
        );
    }

    #[test]
    fn matches_cpython_written_decorators_bases_and_docstrings() {
        // Expected tuples from CPython 3.12.13 AST on these exact bytes.
        let source = concat!(
            "@((wrap))\n",
            "@flag(1)\n",
            "class K[T]((Base), *mixins, metaclass=Meta, **kwargs):\n",
            "    (\"say \\\"hello\\\"\"  # kept in source span\n",
            "     r\"\\u1212\" \"\\ud800\")\n",
            "    @d.decorator(factory(arg))\n",
            "    async def f():\n",
            "        f\"not a docstring\"\n",
            "    def g():\n",
            "        b\"not a docstring\"\n",
            "    def h():\n",
            "        (\"a\", \"b\")\n",
            "    def empty(): \"\"\n",
            "    def later():\n",
            "        value = 1\n",
            "        \"late text\"\n",
        );
        assert_eq!(
            attribute_facts(source),
            serde_json::json!([
                [
                    "class",
                    "K",
                    19,
                    [
                        81,
                        143,
                        "\"say \\\"hello\\\"\"  # kept in source span\n     r\"\\u1212\" \"\\ud800\""
                    ],
                    [[3, 7], [11, 18]],
                    [[33, 37], [40, 47]]
                ],
                ["async_function", "f", 180, null, [[150, 175]], []],
                ["function", "g", 226, null, [], []],
                ["function", "h", 266, null, [], []],
                ["function", "empty", 298, [311, 313, "\"\""], [], []],
                ["function", "later", 318, null, [], []],
            ])
        );
    }

    #[test]
    fn matches_cpython_written_attributes_with_original_crlf_and_bom() {
        // CPython span columns count UTF-8 bytes. The cookie line includes a BOM.
        let source = concat!(
            "\u{feff}# coding: UTF-8\r\n",
            "@((decorator))\r\n",
            "class Über(((Base))):\r\n",
            "    \"\"\"café\r\n    written text \\\\r\"\"\"\r\n",
        );
        assert_eq!(
            attribute_facts(source),
            serde_json::json!([[
                "class",
                "Über",
                36,
                [64, 97, "\"\"\"café\r\n    written text \\\\r\"\"\""],
                [[23, 32]],
                [[50, 54]]
            ]])
        );
    }

    #[test]
    fn matches_cpython_import_syntax_names_levels_and_ranges() {
        let source = concat!(
            "import os.path, K . mod as 𝒆; import sys\n",
            "from ... import (\n",
            "    one as two,\n",
            "    three,  # stay in suite\n",
            ")\n",
            "from .foo import *\n",
            "from ... . K import x\n",
        );
        assert_eq!(
            import_facts(source),
            serde_json::json!([
                [
                    "import",
                    null,
                    0,
                    null,
                    0,
                    33,
                    [["os.path", null, 7, 14], ["K.mod", "e", 16, 33]]
                ],
                ["import", null, 0, null, 35, 45, [["sys", null, 42, 45]]],
                [
                    "from_import",
                    null,
                    3,
                    null,
                    46,
                    109,
                    [["one", "two", 68, 78], ["three", null, 84, 89]]
                ],
                ["from_import", "foo", 1, null, 110, 128, [["*", null, 127, 128]]],
                ["from_import", "K", 4, null, 129, 152, [["x", null, 151, 152]]]
            ])
        );
    }

    #[test]
    fn keeps_import_owners_through_suites_and_decorators_with_original_crlf() {
        let source = concat!(
            "\u{feff}# coding: UTF-8\r\n",
            "@dec\r\n",
            "class Outer:\r\n",
            "    import os\r\n",
            "    if flag:\r\n",
            "        from ..pkg import item\r\n",
            "        @wrapped\r\n",
            "        async def run():\r\n",
            "            from . import (\r\n",
            "                foo as bar,\r\n",
            "            )\r\n",
            "    else:\r\n",
            "        import sys\r\n",
        );
        assert_eq!(
            import_facts(source),
            serde_json::json!([
                ["import", null, 0, 26, 44, 53, [["os", null, 51, 53]]],
                ["from_import", "pkg", 2, 26, 77, 99, [["item", null, 95, 99]]],
                ["from_import", null, 1, 127, 157, 216, [["foo", "bar", 190, 200]]],
                ["import", null, 0, 26, 237, 247, [["sys", null, 244, 247]]]
            ])
        );
    }

    #[test]
    fn rejects_imports_in_a_file_with_a_syntax_error() {
        assert!(collect("import verified\nfrom broken import (", Projection::Imports).is_err());
    }

    #[test]
    fn matches_cpython_decorators_unicode_and_lexical_parents() {
        // Expected tuples from CPython 3.12.13 AST/tokenize on these exact bytes.
        let source = concat!(
            "@dec({'v': 1})\n",
            "class Outer[T](Base, metaclass=Meta):\n",
            "    if ready:\n",
            "        @wrap\n",
            "        async def K(self, /, value: T | None = None, *, flag=True):\n",
            "            def inner() -> lambda x: x: return 0\n",
            "            return inner\n",
            "    else:\n",
            "        def alt(self): ...\n",
            "def after(): pass;\n",
        );
        assert_eq!(
            project(source).unwrap(),
            [
                ("class", "Outer", None, 15, 261, 21, 26, 52),
                ("async_function", "K", Some(15), 89, 224, 99, 102, 150),
                ("function", "inner", Some(89), 163, 199, 167, 172, 190),
                ("function", "alt", Some(15), 243, 261, 247, 250, 257),
                ("function", "after", None, 262, 280, 266, 271, 274),
            ]
        );
    }

    #[test]
    fn keeps_declarations_in_compound_suites_under_the_same_parent() {
        let source = concat!(
            "class type:\n",
            "    try:\n",
            "        match 0:\n",
            "            case 0:\n",
            "                def match(): pass\n",
            "    except* Exception:\n",
            "        async def case(): pass\n",
            "    finally:\n",
            "        def type(): pass\n",
        );
        assert_eq!(
            project(source).unwrap(),
            [
                ("class", "type", None, 0, 183, 6, 10, 11),
                ("function", "match", Some(0), 74, 91, 78, 83, 86),
                ("async_function", "case", Some(0), 123, 145, 133, 137, 140),
                ("function", "type", Some(0), 167, 183, 171, 175, 178),
            ]
        );
    }

    #[test]
    fn retains_original_crlf_and_bom_offsets() {
        let source = "\u{feff}# coding: UTF-8\r\nclass É:\r\n    def fête(self):\r\n        def g(): pass\r\n";
        assert_eq!(
            project(source).unwrap(),
            [
                ("class", "É", None, 20, 74, 26, 28, 29),
                ("function", "fête", Some(20), 35, 74, 39, 44, 51),
                ("function", "g", Some(35), 61, 74, 65, 66, 69),
            ]
        );
    }

    #[test]
    fn keeps_only_the_trailing_semicolon_of_a_suite() {
        let source = concat!(
            "class C:\n",
            "    if True:\n",
            "        x=1;\n",
            "    else:\n",
            "        def g(): ...;\n",
        );
        assert_eq!(
            project(source).unwrap(),
            [("class", "C", None, 0, 66, 6, 7, 8), ("function", "g", Some(0), 53, 66, 57, 58, 61),]
        );
        for (source, end) in [
            ("def f(): pass; pass\n", 19),
            ("def f(): pass  ; # actual comment\n", 16),
            ("def f(): pass \\\n ;\n", 18),
        ] {
            assert_eq!(project(source).unwrap(), [("function", "f", None, 0, end, 4, 5, 8)]);
        }
    }

    #[test]
    fn encoding_cookies_use_only_the_first_two_physical_lines() {
        for ending in ["\n", "\r\n", "\r"] {
            for bom in ["", "\u{feff}"] {
                for prefix in [
                    "# coding: utf-8\n",
                    "# comment\n# coding: UTF_8\n",
                    "\n# coding: utf-8\n",
                    "# comment\ntype A = int\n# coding: latin-1\n",
                    "# comment\ntype A = int\n# coding: no-such-codec\n",
                    "value = 1\n# coding: latin-1\n",
                ] {
                    let source = format!("{bom}{}", prefix.replace('\n', ending));
                    assert!(validate_encoding(&source).is_ok(), "{source:?}");
                }
                for prefix in [
                    "# coding: latin-1\n",
                    "# comment\n# coding: latin-1\n",
                    "# coding: no-such-codec\n",
                    "# comment\n# coding: no-such-codec\n",
                ] {
                    let source = format!("{bom}{}", prefix.replace('\n', ending));
                    assert!(validate_encoding(&source).is_err(), "{source:?}");
                }
            }
        }
    }

    #[test]
    fn encoding_cookie_name_ends_at_a_non_ascii_character() {
        // CPython's PEP 263 cookie accepts the ASCII "utf-8" prefix here.
        let source = "# coding: utf-8é\ndef f(): pass\n";
        assert_eq!(project(source).unwrap(), [("function", "f", None, 18, 31, 22, 23, 26)]);
    }

    #[test]
    fn refuses_invalid_or_unsupported_source_as_a_whole() {
        for source in [
            "def complete(): pass\ndef unfinished(",
            "def complete(): pass\nvalue = '\0'\n",
            "def complete(): pass\ndef too_new[T = int](): pass\n",
            "#!/usr/bin/python\n# coding: latin-1\ndef declared(): pass\n",
            "\u{feff}# coding: latin-1\ndef declared(): pass\n",
        ] {
            assert!(project(source).is_err(), "{source:?}");
        }
        assert!(project("value = 1\n# coding: latin-1\ndef later(): pass\n").is_ok());
    }
}
