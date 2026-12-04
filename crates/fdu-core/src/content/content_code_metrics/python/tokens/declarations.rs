//! Pre-integration proof of declaration recognition over `TokenSink::with_layout`.
//!
//! Recognizes named classes with qualified or bounded generic bases, and named functions
//! with distinct ASCII parameter names and supported positional or keyword markers.
//! Function headers can use qualified annotations with bounded generic arguments and
//! unions, plus keyword constants, ellipsis and empty-call defaults. Broader header syntax
//! stops the proof. The production scanner still needs the declaration, decorator,
//! binding and recovery contracts.

use std::ops::Range;

use super::{Context, Kind, Token, layout::LayoutKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeclarationKind {
    Class,
    Function,
    AsyncFunction,
}

#[derive(Debug, PartialEq, Eq)]
struct Declaration {
    kind: DeclarationKind,
    name: String,
    parent: Option<usize>,
    span: Range<usize>,
    name_span: Range<usize>,
    header_end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    ContextLost,
    UnverifiedInput,
    UnsupportedHeader,
    IncompleteName,
    HeaderCap,
    ScopeCap,
    GroupingCap,
    DeclarationCap,
}

/// Test bounds, not proposed shipping limits. Record capacity is protective here:
/// exhausting it stops the proof, rather than claiming exact production tallies.
#[derive(Clone, Copy)]
struct Limits {
    header_bytes: usize,
    scopes: usize,
    declarations: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { header_bytes: 512, scopes: 32, declarations: 128 }
    }
}

#[derive(Clone, Copy)]
enum NamePath {
    Start,
    Member,
    Complete,
}

impl NamePath {
    fn accept(self, kind: &Kind<'_>) -> Result<Self, Stop> {
        match (self, kind) {
            (Self::Start | Self::Member, Kind::Name(Some(name))) if !keyword(name) => {
                Ok(Self::Complete)
            }
            (Self::Complete, Kind::Operator(operator)) if operator.as_bytes() == b"." => {
                Ok(Self::Member)
            }
            _ => Err(Stop::UnsupportedHeader),
        }
    }
}

const TYPE_ARGUMENT_DEPTH: usize = 16;

#[derive(Clone, Copy)]
enum TypePosition {
    Start,
    Member,
    Path { callable: bool },
    Atom,
    AfterComma,
    CallableFirstArgument,
    CallableParametersStart,
    CallableReturnSeparator,
    CallableEnd,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeBracket {
    Subscript,
    CallableParameters,
    CallableArguments,
}

/// A token-level subset of type expressions: qualified paths, `None`, unions, and
/// nonempty generic arguments. `Callable` additionally accepts a bracketed first argument
/// (including `[]`) followed by a return type. Brackets share one depth cap.
#[derive(Clone, Copy)]
struct TypeExpression {
    position: TypePosition,
    depth: usize,
    brackets: [TypeBracket; TYPE_ARGUMENT_DEPTH],
}

impl TypeExpression {
    const START: Self = Self {
        position: TypePosition::Start,
        depth: 0,
        brackets: [TypeBracket::Subscript; TYPE_ARGUMENT_DEPTH],
    };

    fn complete(self) -> bool {
        self.depth == 0 && matches!(self.position, TypePosition::Path { .. } | TypePosition::Atom)
    }

    fn open(&mut self, bracket: TypeBracket) -> Result<(), Stop> {
        let slot = self.brackets.get_mut(self.depth).ok_or(Stop::GroupingCap)?;
        *slot = bracket;
        self.depth += 1;
        Ok(())
    }

    fn accept(mut self, kind: &Kind<'_>, operator: &[u8]) -> Result<Self, Stop> {
        use TypePosition::{
            AfterComma, Atom, CallableEnd, CallableFirstArgument, CallableParametersStart,
            CallableReturnSeparator, Member, Path, Start,
        };

        self.position = match (self.position, kind, operator) {
            (
                Start | AfterComma | CallableFirstArgument | CallableParametersStart,
                Kind::Name(Some("None")),
                _,
            ) => Atom,
            (Start | AfterComma | CallableFirstArgument | CallableParametersStart, _, b"...")
                if self.depth != 0 =>
            {
                Atom
            }
            (
                Start | AfterComma | Member | CallableFirstArgument | CallableParametersStart,
                Kind::Name(Some(name)),
                _,
            ) if !keyword(name) => Path { callable: *name == "Callable" },
            (Path { .. }, _, b".") => Member,
            (Path { callable }, _, b"[") => {
                self.open(TypeBracket::Subscript)?;
                if callable { CallableFirstArgument } else { Start }
            }
            (CallableFirstArgument, _, b"[") => {
                self.brackets[self.depth - 1] = TypeBracket::CallableArguments;
                self.open(TypeBracket::CallableParameters)?;
                CallableParametersStart
            }
            (CallableReturnSeparator, _, b",") | (Path { .. } | Atom, _, b"|") => Start,
            (Path { .. } | Atom, _, b",") if self.depth != 0 => {
                if self.brackets[self.depth - 1] == TypeBracket::CallableArguments {
                    CallableEnd
                } else {
                    AfterComma
                }
            }
            (Path { .. } | Atom | AfterComma | CallableParametersStart | CallableEnd, _, b"]")
                if self.depth != 0 =>
            {
                self.depth -= 1;
                if self.brackets[self.depth] == TypeBracket::CallableParameters {
                    CallableReturnSeparator
                } else {
                    Atom
                }
            }
            _ => return Err(Stop::UnsupportedHeader),
        };
        Ok(self)
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Name,
    ClassTail,
    ClassBaseStart,
    ClassBase(TypeExpression),
    ClassColon,
    Open,
    Parameter,
    PositionalSlash,
    Star,
    KeywordRestName,
    AfterParameter(ParameterKind),
    ParameterType(ParameterKind, TypeExpression),
    Default(NamePath),
    EmptyDefaultCall,
    AfterDefault,
    AfterParameters,
    ReturnType(TypeExpression),
}

impl Phase {
    fn completed_parameter(self) -> Option<ParameterKind> {
        match self {
            Self::AfterParameter(kind) => Some(kind),
            Self::ParameterType(kind, annotation) if annotation.complete() => Some(kind),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParameterKind {
    Ordinary,
    Variadic,
}

enum ParameterMode {
    Positional { saw_default: bool, saw_slash: bool },
    KeywordOnly { needs_name: bool },
    Closed,
}

struct Header {
    kind: DeclarationKind,
    start: usize,
    name: Option<(String, Range<usize>)>,
    parameters: Vec<String>,
    phase: Phase,
    parameter_mode: ParameterMode,
}

impl Header {
    fn accept(&mut self, token: &Token<'_>) -> Result<bool, Stop> {
        let operator =
            if let Kind::Operator(operator) = &token.kind { operator.as_bytes() } else { b"" };
        let completed_parameter = self.phase.completed_parameter();
        self.phase = match (self.phase, operator) {
            (Phase::Name, _) => {
                let Kind::Name(Some(name)) = token.kind else {
                    return Err(Stop::UnsupportedHeader);
                };
                if keyword(name) {
                    return Err(Stop::UnsupportedHeader);
                }
                self.name = Some((name.to_owned(), token.span.clone()));
                if self.kind == DeclarationKind::Class { Phase::ClassTail } else { Phase::Open }
            }
            (Phase::ClassTail, b"(") => Phase::ClassBaseStart,
            (Phase::ClassBaseStart, b")") => Phase::ClassColon,
            (Phase::ClassBase(base), b")") if base.complete() => Phase::ClassColon,
            (Phase::ClassBase(base), b",") if base.complete() => Phase::ClassBaseStart,
            (Phase::ClassBaseStart, _) => {
                Phase::ClassBase(Self::accept_base(TypeExpression::START, token, operator)?)
            }
            (Phase::ClassBase(base), _) => {
                Phase::ClassBase(Self::accept_base(base, token, operator)?)
            }
            (Phase::Open, b"(") => Phase::Parameter,
            (Phase::Parameter, _) => self.parameter_start(token, operator)?,
            (Phase::PositionalSlash, b"," | b")") => parameter_end(operator),
            (Phase::Star, b",") => {
                self.parameter_mode = ParameterMode::KeywordOnly { needs_name: true };
                Phase::Parameter
            }
            (Phase::Star, _) => {
                self.parameter_mode = ParameterMode::KeywordOnly { needs_name: false };
                self.parameter_name(token, ParameterKind::Variadic)?
            }
            (Phase::KeywordRestName, _) => self.parameter_name(token, ParameterKind::Variadic)?,
            (Phase::AfterParameter(kind), b":") => {
                Phase::ParameterType(kind, TypeExpression::START)
            }
            (_, b"=") if completed_parameter == Some(ParameterKind::Ordinary) => {
                if let ParameterMode::Positional { saw_default, .. } = &mut self.parameter_mode {
                    *saw_default = true;
                }
                Phase::Default(NamePath::Start)
            }
            (_, b"," | b")") if completed_parameter.is_some() => {
                if completed_parameter == Some(ParameterKind::Ordinary)
                    && matches!(
                        self.parameter_mode,
                        ParameterMode::Positional { saw_default: true, .. }
                    )
                {
                    return Err(Stop::UnsupportedHeader);
                }
                parameter_end(operator)
            }
            (Phase::ParameterType(kind, annotation), _) => {
                Phase::ParameterType(kind, annotation.accept(&token.kind, operator)?)
            }
            (Phase::Default(NamePath::Start), b"...") | (Phase::EmptyDefaultCall, b")") => {
                Phase::AfterDefault
            }
            (Phase::Default(NamePath::Start), _)
                if matches!(token.kind, Kind::Name(Some("None" | "True" | "False"))) =>
            {
                Phase::AfterDefault
            }
            (Phase::Default(NamePath::Complete), b"(") => Phase::EmptyDefaultCall,
            (Phase::Default(NamePath::Complete) | Phase::AfterDefault, b"," | b")") => {
                parameter_end(operator)
            }
            (Phase::Default(path), _) => Phase::Default(path.accept(&token.kind)?),
            (Phase::AfterParameters, b"->") => Phase::ReturnType(TypeExpression::START),
            (Phase::ClassTail | Phase::ClassColon | Phase::AfterParameters, b":") => {
                return Ok(true);
            }
            (Phase::ReturnType(annotation), b":") if annotation.complete() => return Ok(true),
            (Phase::ReturnType(annotation), _) => {
                Phase::ReturnType(annotation.accept(&token.kind, operator)?)
            }
            _ => return Err(Stop::UnsupportedHeader),
        };
        Ok(false)
    }

    fn parameter_start(&mut self, token: &Token<'_>, operator: &[u8]) -> Result<Phase, Stop> {
        match (&mut self.parameter_mode, operator) {
            (ParameterMode::KeywordOnly { needs_name: true }, b")" | b"**") => {
                Err(Stop::UnsupportedHeader)
            }
            (_, b")") => Ok(Phase::AfterParameters),
            (ParameterMode::Closed, _) => Err(Stop::UnsupportedHeader),
            (ParameterMode::Positional { saw_slash, .. }, b"/")
                if !*saw_slash && !self.parameters.is_empty() =>
            {
                *saw_slash = true;
                Ok(Phase::PositionalSlash)
            }
            (ParameterMode::Positional { .. }, b"*") => Ok(Phase::Star),
            (_, b"**") => {
                self.parameter_mode = ParameterMode::Closed;
                Ok(Phase::KeywordRestName)
            }
            _ => self.parameter_name(token, ParameterKind::Ordinary),
        }
    }

    fn parameter_name(&mut self, token: &Token<'_>, kind: ParameterKind) -> Result<Phase, Stop> {
        let Kind::Name(Some(name)) = token.kind else {
            return Err(Stop::UnsupportedHeader);
        };
        if !name.is_ascii()
            || keyword(name)
            || name == "__debug__"
            || self.parameters.iter().any(|prior| prior == name)
        {
            return Err(Stop::UnsupportedHeader);
        }
        self.parameters.push(name.to_owned());
        if let ParameterMode::KeywordOnly { needs_name } = &mut self.parameter_mode {
            *needs_name = false;
        }
        Ok(Phase::AfterParameter(kind))
    }

    fn accept_base(
        base: TypeExpression,
        token: &Token<'_>,
        operator: &[u8],
    ) -> Result<TypeExpression, Stop> {
        // `None` and unions are allowed within generic arguments. At the outer
        // base level the supported expression is one qualified path or subscript.
        if base.depth == 0 && (operator == b"|" || matches!(token.kind, Kind::Name(Some("None")))) {
            return Err(Stop::UnsupportedHeader);
        }
        base.accept(&token.kind, operator)
    }
}

fn parameter_end(operator: &[u8]) -> Phase {
    if operator == b"," { Phase::Parameter } else { Phase::AfterParameters }
}

fn keyword(name: &str) -> bool {
    matches!(
        name,
        "False"
            | "None"
            | "True"
            | "and"
            | "as"
            | "assert"
            | "async"
            | "await"
            | "break"
            | "class"
            | "continue"
            | "def"
            | "del"
            | "elif"
            | "else"
            | "except"
            | "finally"
            | "for"
            | "from"
            | "global"
            | "if"
            | "import"
            | "in"
            | "is"
            | "lambda"
            | "nonlocal"
            | "not"
            | "or"
            | "pass"
            | "raise"
            | "return"
            | "try"
            | "while"
            | "with"
            | "yield"
    )
}

struct Stored {
    declaration: Declaration,
    closed: bool,
}

#[derive(Clone, Copy)]
enum Statement {
    Start,
    Async(usize),
    Other,
}

#[derive(Clone, Copy)]
enum Colon {
    Missing,
    Last,
    Followed,
}

enum SuiteHeader {
    None,
    Hard(Colon),
    Soft(Colon),
}

enum PendingBody {
    Header(usize),
    Inline(usize),
}

enum IndentExpectation {
    None,
    Block,
    Declaration(usize),
}

/// Keeps no source or literal text. Scope entries include non-entity suites, so an
/// `if` or `match` does not replace the immediate enclosing class/function owner.
struct Proof {
    limits: Limits,
    records: Vec<Stored>,
    scopes: Vec<Option<usize>>,
    header: Option<Header>,
    statement: Statement,
    pending_body: Option<PendingBody>,
    expected_indent: IndentExpectation,
    suite_header: SuiteHeader,
    groups: usize,
    last_end: usize,
    stop: Option<Stop>,
    ended: bool,
}

impl Proof {
    fn new(limits: Limits) -> Self {
        Self {
            limits,
            records: Vec::new(),
            scopes: Vec::new(),
            header: None,
            statement: Statement::Start,
            pending_body: None,
            expected_indent: IndentExpectation::None,
            suite_header: SuiteHeader::None,
            groups: 0,
            last_end: 0,
            stop: None,
            ended: false,
        }
    }

    fn observe(&mut self, token: &Token<'_>) {
        if self.stop.is_some() {
            return;
        }
        if self.ended {
            self.stop = Some(Stop::UnverifiedInput);
            return;
        }
        if let Err(stop) = self.accept(token) {
            self.stop = Some(stop);
        }
    }

    fn accept(&mut self, token: &Token<'_>) -> Result<(), Stop> {
        if matches!(token.kind, Kind::ContextLost) {
            return Err(Stop::ContextLost);
        }
        if let Some(header) = &self.header
            && token.span.end.saturating_sub(header.start) > self.limits.header_bytes
        {
            return Err(Stop::HeaderCap);
        }
        if let Kind::Layout(kind) = token.kind {
            return self.layout(kind);
        }
        if matches!(token.kind, Kind::Continuation) {
            return Ok(());
        }
        if !matches!(self.expected_indent, IndentExpectation::None) {
            return Err(Stop::UnverifiedInput);
        }
        self.last_end = token.span.end;
        if token.context == Context::Replacement || matches!(token.kind, Kind::FormattedEnd) {
            return Ok(());
        }
        if matches!(token.kind, Kind::Name(None)) {
            return Err(Stop::IncompleteName);
        }
        if let Some(mut header) = self.header.take() {
            if header.accept(token)? {
                if self.records.len() == self.limits.declarations {
                    return Err(Stop::DeclarationCap);
                }
                let (name, name_span) = header.name.expect("header requires a complete name");
                let parent = self
                    .scopes
                    .iter()
                    .rev()
                    .find_map(|owner| *owner)
                    .map(|index| self.records[index].declaration.span.start);
                let index = self.records.len();
                self.records.push(Stored {
                    declaration: Declaration {
                        kind: header.kind,
                        name,
                        parent,
                        span: header.start..token.span.end,
                        name_span,
                        header_end: token.span.end,
                    },
                    closed: false,
                });
                self.pending_body = Some(PendingBody::Header(index));
            } else {
                self.header = Some(header);
            }
            return Ok(());
        }
        if let Some(PendingBody::Header(index)) = self.pending_body {
            self.pending_body = Some(PendingBody::Inline(index));
        }
        let name = if let Kind::Name(Some(name)) = token.kind { Some(name) } else { None };
        match std::mem::replace(&mut self.statement, Statement::Other) {
            Statement::Async(start) if name == Some("def") => {
                self.begin_header(DeclarationKind::AsyncFunction, start);
                return Ok(());
            }
            Statement::Async(_) => {
                self.suite_header = if matches!(name, Some("for" | "with")) {
                    SuiteHeader::Hard(Colon::Missing)
                } else {
                    SuiteHeader::None
                };
            }
            Statement::Start => match name {
                Some("class") => self.begin_header(DeclarationKind::Class, token.span.start),
                Some("def") => self.begin_header(DeclarationKind::Function, token.span.start),
                Some("async") => self.statement = Statement::Async(token.span.start),
                Some(
                    "if" | "elif" | "else" | "while" | "for" | "try" | "except" | "finally"
                    | "with",
                ) => self.suite_header = SuiteHeader::Hard(Colon::Missing),
                Some("match" | "case") => {
                    self.suite_header = SuiteHeader::Soft(Colon::Missing);
                }
                _ => {}
            },
            Statement::Other if matches!(name, Some("class" | "def")) => {
                // Compound declarations cannot start after `;`, inside an expression,
                // or in a single-line suite. Never reset solely on a keyword spelling.
                return Err(Stop::UnverifiedInput);
            }
            Statement::Other => {}
        }
        if let SuiteHeader::Hard(colon) | SuiteHeader::Soft(colon) = &mut self.suite_header
            && matches!(colon, Colon::Last)
        {
            *colon = Colon::Followed;
        }
        if let Kind::Operator(operator) = &token.kind {
            match operator.as_bytes() {
                b"(" | b"[" | b"{" => {
                    if self.groups == self.limits.scopes {
                        return Err(Stop::GroupingCap);
                    }
                    self.groups += 1;
                }
                b")" | b"]" | b"}" => {
                    self.groups = self.groups.checked_sub(1).ok_or(Stop::UnverifiedInput)?;
                }
                b":" if self.groups == 0 => {
                    if let SuiteHeader::Hard(colon) | SuiteHeader::Soft(colon) =
                        &mut self.suite_header
                    {
                        *colon = Colon::Last;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn begin_header(&mut self, kind: DeclarationKind, start: usize) {
        self.header = Some(Header {
            kind,
            start,
            name: None,
            parameters: Vec::new(),
            phase: Phase::Name,
            parameter_mode: ParameterMode::Positional { saw_default: false, saw_slash: false },
        });
    }

    fn close(&mut self, index: usize) {
        self.records[index].declaration.span.end = self.last_end;
        self.records[index].closed = true;
    }

    fn layout(&mut self, kind: LayoutKind) -> Result<(), Stop> {
        match kind {
            LayoutKind::NonLogicalNewline => {}
            LayoutKind::Newline => {
                if self.header.is_some()
                    || matches!(self.statement, Statement::Async(_))
                    || self.groups != 0
                {
                    return Err(Stop::UnsupportedHeader);
                }
                match self.pending_body.take() {
                    Some(PendingBody::Inline(index)) => self.close(index),
                    Some(PendingBody::Header(index)) => {
                        self.expected_indent = IndentExpectation::Declaration(index);
                    }
                    None => match self.suite_header {
                        SuiteHeader::Hard(Colon::Missing) => return Err(Stop::UnverifiedInput),
                        SuiteHeader::Hard(Colon::Last) | SuiteHeader::Soft(Colon::Last) => {
                            self.expected_indent = IndentExpectation::Block;
                        }
                        _ => {}
                    },
                }
                self.statement = Statement::Start;
                self.suite_header = SuiteHeader::None;
            }
            LayoutKind::Indent => {
                let owner =
                    match std::mem::replace(&mut self.expected_indent, IndentExpectation::None) {
                        IndentExpectation::None => return Err(Stop::UnverifiedInput),
                        IndentExpectation::Block => None,
                        IndentExpectation::Declaration(index) => Some(index),
                    };
                if self.scopes.len() == self.limits.scopes {
                    return Err(Stop::ScopeCap);
                }
                self.scopes.push(owner);
            }
            LayoutKind::Dedent => {
                if !matches!(self.expected_indent, IndentExpectation::None) {
                    return Err(Stop::UnverifiedInput);
                }
                if let Some(index) = self.scopes.pop().ok_or(Stop::UnverifiedInput)? {
                    self.close(index);
                }
            }
            LayoutKind::End => {
                if !matches!(self.expected_indent, IndentExpectation::None)
                    || !self.scopes.is_empty()
                    || self.header.is_some()
                {
                    return Err(Stop::UnverifiedInput);
                }
                self.ended = true;
            }
        }
        Ok(())
    }

    fn finish(mut self) -> (Vec<Declaration>, Option<Stop>) {
        if !self.ended && self.stop.is_none() {
            self.stop = Some(Stop::UnverifiedInput);
        }
        let mut retained = Vec::new();
        for stored in self.records {
            // An unfinished parent cannot support a completed child's containment.
            // Source admission order guarantees every parent is considered first.
            if stored.closed
                && stored.declaration.parent.is_none_or(|parent| {
                    retained.iter().any(|record: &Declaration| record.span.start == parent)
                })
            {
                retained.push(stored.declaration);
            }
        }
        (retained, self.stop)
    }
}

#[cfg(test)]
mod declaration_replay;

#[cfg(test)]
mod corpus_replay;
