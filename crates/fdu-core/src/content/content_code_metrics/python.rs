//! Python's formatted-string modes, shared by counting and fragment observation.

use super::{LexicalContext, leading_utf8_character};

// The structure analyzer will instantiate this input observer when it is integrated.
// Until then the native replay exercises it without linking scanner code into fdu.
#[cfg(test)]
mod tokens;
#[cfg(test)]
mod unicode_xid;

/// The Python 3.12 tokenizer's f-string mode-stack bound (`MAXFSTRINGLEVEL`).
/// See `CPython` v3.12.13, `Parser/tokenizer.h` and `Parser/tokenizer.c`.
const FSTRING_LEVELS: usize = 150;
/// The same tokenizer's global grouping bound (`MAXLEVEL`), including field braces.
const GROUPING_LEVELS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StringKind {
    Text,
    RawText,
    Bytes,
    RawBytes,
    Formatted,
    RawFormatted,
}

/// Transitions whose boundaries cannot be recovered by coalescing lexical fragments.
/// `QuoteStart` starts an ordinary top-level literal at its opening quote. Its
/// optional prefix precedes that quote in the code fragments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Boundary {
    QuoteStart,
    LiteralStart(StringKind),
    LiteralEnd,
    QuoteContextLost,
    FieldStart,
    FormatStart,
    FormatResume,
    FieldEnd,
}

/// Lexical mode at a physical newline, before line-end recovery. A code-mode
/// announcement may follow a line comment. Committed fragments retain that distinction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NewlineMode {
    Code,
    OrdinaryLiteral,
    FormattedText,
    Replacement,
    FormatText,
    Opaque,
}

impl StringKind {
    fn formatted(self) -> bool {
        matches!(self, Self::Formatted | Self::RawFormatted)
    }

    fn named_escapes(self) -> bool {
        matches!(self, Self::Text | Self::Formatted)
    }
}

#[derive(Clone, Copy, Debug)]
struct Literal {
    quote: u8,
    width: usize,
    kind: StringKind,
    named_escape: bool,
    continued: bool,
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    Literal(Literal),
    Expression { base: usize },
    Format { text: Literal, base: usize },
}

/// A field contributes a grouping entry and one expression or format frame. At most
/// `FSTRING_LEVELS` formatted literals and one ordinary nested literal are open, so
/// the mode stack is bounded by their sum with `GROUPING_LEVELS` plus one. No source
/// text or identifier is retained. Over-limit or lost context becomes opaque to EOF;
/// those malformed-input counts are best effort, and observers receive explicit loss.
#[derive(Clone, Debug)]
pub(super) struct FString {
    modes: Vec<Mode>,
    closing: Vec<u8>,
    formatted: usize,
    opaque: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Opening {
    pub(super) consumed: usize,
    literal: Literal,
}

impl Opening {
    pub(super) fn boundary(self) -> Boundary {
        Boundary::LiteralStart(self.literal.kind)
    }
}

pub(super) enum Probe {
    Wait,
    Open(Opening),
    Other,
}

pub(super) struct Step {
    pub(super) consumed: usize,
    pub(super) context: LexicalContext,
    pub(super) lost_context: bool,
    pub(super) boundary: Option<Boundary>,
}

impl Step {
    fn bytes(consumed: usize, context: LexicalContext) -> Self {
        Self { consumed, context, lost_context: false, boundary: None }
    }

    fn at(mut self, boundary: Boundary) -> Self {
        self.boundary = Some(boundary);
        self
    }

    fn wait() -> Self {
        Self::bytes(0, LexicalContext::Code)
    }
}

pub(super) enum LineEnd {
    WithinMode,
    ResumeExpression,
    LostContext,
}

/// Lookahead is at most two prefix bytes and three quote bytes, never an identifier.
pub(super) fn formatted_open(rest: &[u8], previous: Option<u8>, final_piece: bool) -> Probe {
    string_open(rest, previous, final_piece, true)
}

fn string_open(
    rest: &[u8],
    previous: Option<u8>,
    final_piece: bool,
    formatted_only: bool,
) -> Probe {
    let first = rest[0].to_ascii_lowercase();
    let quote_only = matches!(first, b'\'' | b'"');
    if (!quote_only && previous.is_some_and(identifier_byte))
        || (formatted_only && !matches!(first, b'f' | b'r'))
    {
        return Probe::Other;
    }
    let (mut prefix, mut raw, mut formatted) = match first {
        b'\'' | b'"' => (0, false, false),
        b'f' => (1, false, true),
        b'r' => (1, true, false),
        b'b' | b'u' => (1, false, false),
        _ => return Probe::Other,
    };
    let mut bytes = first == b'b';
    if prefix != 0 {
        let Some(&next) = rest.get(1) else {
            return if final_piece { Probe::Other } else { Probe::Wait };
        };
        let next = next.to_ascii_lowercase();
        if (first == b'f' && next == b'r')
            || (first == b'r' && matches!(next, b'f' | b'b'))
            || (first == b'b' && next == b'r')
        {
            prefix = 2;
            raw |= next == b'r';
            formatted |= next == b'f';
            bytes |= next == b'b';
        }
    }
    if formatted_only && !formatted {
        return Probe::Other;
    }
    let Some(&quote) = rest.get(prefix) else {
        return if final_piece { Probe::Other } else { Probe::Wait };
    };
    if !matches!(quote, b'\'' | b'"') {
        return Probe::Other;
    }
    let quotes = &rest[prefix..];
    if !final_piece && quotes.len() < 3 && quotes.iter().all(|byte| *byte == quote) {
        return Probe::Wait;
    }
    let width = if quotes.starts_with(&[quote, quote, quote]) { 3 } else { 1 };
    let kind = match (formatted, bytes, raw) {
        (true, _, true) => StringKind::RawFormatted,
        (true, _, false) => StringKind::Formatted,
        (false, true, true) => StringKind::RawBytes,
        (false, true, false) => StringKind::Bytes,
        (false, false, true) => StringKind::RawText,
        (false, false, false) => StringKind::Text,
    };
    Probe::Open(Opening {
        consumed: prefix + width,
        literal: Literal { quote, width, kind, named_escape: false, continued: false },
    })
}

fn identifier_byte(byte: u8) -> bool {
    // A high byte conservatively continues a Python identifier. Decoding a whole name
    // here would require retaining arbitrarily long names just to recognize a prefix.
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

impl FString {
    pub(super) fn new(open: Opening) -> Self {
        Self {
            modes: vec![Mode::Literal(open.literal)],
            closing: Vec::new(),
            formatted: 1,
            opaque: false,
        }
    }

    /// Reuse this state's mode and grouping buffers for a new top-level f-string.
    pub(super) fn reset(&mut self, open: Opening) {
        self.modes.clear();
        self.modes.push(Mode::Literal(open.literal));
        self.closing.clear();
        self.formatted = 1;
        self.opaque = false;
    }

    pub(super) fn context(&self) -> LexicalContext {
        if self.opaque {
            LexicalContext::Opaque
        } else if matches!(self.modes.last(), Some(Mode::Literal(_) | Mode::Format { .. })) {
            LexicalContext::String
        } else {
            LexicalContext::Code
        }
    }

    pub(super) fn newline_mode(&self) -> NewlineMode {
        if self.opaque {
            return NewlineMode::Opaque;
        }
        match self.modes.last().expect("an active f-string has a mode") {
            Mode::Literal(text) if text.kind.formatted() => NewlineMode::FormattedText,
            Mode::Literal(_) => NewlineMode::OrdinaryLiteral,
            Mode::Expression { .. } => NewlineMode::Replacement,
            Mode::Format { .. } => NewlineMode::FormatText,
        }
    }

    pub(super) fn starts_code_line(&self) -> bool {
        matches!(self.context(), LexicalContext::String | LexicalContext::Opaque)
    }

    pub(super) fn is_complete(&self) -> bool {
        !self.opaque && self.modes.is_empty()
    }

    pub(super) fn step(&mut self, rest: &[u8], previous: Option<u8>, final_piece: bool) -> Step {
        if self.opaque {
            return Step::bytes(rest.len(), LexicalContext::Opaque);
        }
        match *self.modes.last().expect("an active f-string has a mode") {
            Mode::Literal(text) => self.literal(rest, text, None, final_piece),
            Mode::Format { text, base } => self.literal(rest, text, Some(base), final_piece),
            Mode::Expression { base } => self.expression(rest, previous, base, final_piece),
        }
    }

    fn expression(
        &mut self,
        rest: &[u8],
        previous: Option<u8>,
        base: usize,
        final_piece: bool,
    ) -> Step {
        let byte = rest[0];
        if byte == b'#' {
            return Step::bytes(rest.len(), LexicalContext::Comment);
        }
        if byte.is_ascii_whitespace() {
            return Step::bytes(1, LexicalContext::Whitespace);
        }
        let utf8_width = match byte {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 1,
        };
        if !final_piece && rest.len() < utf8_width {
            return Step::wait();
        }
        if let Some((character, width)) = leading_utf8_character(rest)
            && super::super::content_basic_metrics::is_content_whitespace(character)
        {
            return Step::bytes(width, LexicalContext::Whitespace);
        }
        match string_open(rest, previous, final_piece, false) {
            Probe::Wait => return Step::wait(),
            Probe::Open(open) => {
                if open.literal.kind.formatted() {
                    if self.formatted >= FSTRING_LEVELS {
                        return self.lose(open.consumed);
                    }
                    self.formatted += 1;
                }
                self.modes.push(Mode::Literal(open.literal));
                return Step::bytes(open.consumed, LexicalContext::String).at(open.boundary());
            }
            Probe::Other => {}
        }
        match byte {
            b'(' | b'[' | b'{' => {
                let close = match byte {
                    b'(' => b')',
                    b'[' => b']',
                    _ => b'}',
                };
                if !self.push_close(close) {
                    return self.lose(1);
                }
            }
            b')' | b']' | b'}' => {
                if self.closing.last() != Some(&byte) {
                    return self.lose(1);
                }
                self.closing.pop();
                if self.closing.len() == base {
                    self.modes.pop();
                    return Step::bytes(1, LexicalContext::Code).at(Boundary::FieldEnd);
                }
            }
            b':' if self.closing.len() == base + 1 => {
                let text = self.enclosing_literal();
                *self.modes.last_mut().expect("the expression being formatted") =
                    Mode::Format { text, base };
                return Step::bytes(1, LexicalContext::Code).at(Boundary::FormatStart);
            }
            _ => {}
        }
        Step::bytes(1, LexicalContext::Code)
    }

    fn literal(
        &mut self,
        rest: &[u8],
        mut text: Literal,
        format_base: Option<usize>,
        final_piece: bool,
    ) -> Step {
        let byte = rest[0];
        if text.named_escape {
            if byte == b'}' {
                text.named_escape = false;
            }
            self.set_text(text, format_base);
            return Step::bytes(1, LexicalContext::String);
        }
        if byte == b'\\' {
            if !final_piece && rest.len() < 2 {
                return Step::wait();
            }
            if rest.len() == 1 {
                text.continued = true;
                self.set_text(text, format_base);
                return Step::bytes(1, LexicalContext::String);
            }
            if text.kind.named_escapes() && rest[1] == b'N' {
                if !final_piece && rest.len() < 3 {
                    return Step::wait();
                }
                if rest.get(2) == Some(&b'{') {
                    text.named_escape = true;
                    self.set_text(text, format_base);
                    return Step::bytes(3, LexicalContext::String);
                }
            }
            // Backslashes protect a quote or another backslash, never a replacement
            // brace. Named Unicode escapes above are the non-raw exception.
            let width = if text.kind.formatted() && matches!(rest[1], b'{' | b'}') { 1 } else { 2 };
            return Step::bytes(width, LexicalContext::String);
        }
        if byte == text.quote {
            if !final_piece
                && rest.len() < text.width
                && rest.iter().all(|byte| *byte == text.quote)
            {
                return Step::wait();
            }
            if rest.len() >= text.width && rest[..text.width].iter().all(|b| *b == text.quote) {
                if format_base.is_some() {
                    return self.lose(text.width);
                }
                self.modes.pop();
                self.formatted -= usize::from(text.kind.formatted());
                return Step::bytes(text.width, LexicalContext::String).at(Boundary::LiteralEnd);
            }
        }
        if text.kind.formatted() && matches!(byte, b'{' | b'}') {
            if format_base.is_none() {
                if !final_piece && rest.len() < 2 {
                    return Step::wait();
                }
                if rest.get(1) == Some(&byte) {
                    return Step::bytes(2, LexicalContext::String);
                }
                if byte == b'}' {
                    return self.lose(1);
                }
            } else if byte == b'}' {
                self.closing.pop();
                self.modes.pop();
                return Step::bytes(1, LexicalContext::Code).at(Boundary::FieldEnd);
            }
            let base = self.closing.len();
            if !self.push_close(b'}') {
                return self.lose(1);
            }
            self.modes.push(Mode::Expression { base });
            return Step::bytes(1, LexicalContext::Code).at(Boundary::FieldStart);
        }
        Step::bytes(1, LexicalContext::String)
    }

    fn set_text(&mut self, text: Literal, format_base: Option<usize>) {
        *self.modes.last_mut().expect("the literal being scanned") =
            format_base.map_or(Mode::Literal(text), |base| Mode::Format { text, base });
    }

    fn enclosing_literal(&self) -> Literal {
        self.modes
            .iter()
            .rev()
            .find_map(|mode| match mode {
                Mode::Literal(text) | Mode::Format { text, .. } => Some(*text),
                Mode::Expression { .. } => None,
            })
            .expect("every field belongs to a formatted literal")
    }

    fn push_close(&mut self, close: u8) -> bool {
        if self.closing.len() == GROUPING_LEVELS {
            return false;
        }
        self.closing.push(close);
        true
    }

    fn lose(&mut self, consumed: usize) -> Step {
        let lost_context = !self.opaque;
        self.opaque = true;
        self.modes.clear();
        self.closing.clear();
        Step { consumed, context: LexicalContext::Opaque, lost_context, boundary: None }
    }

    pub(super) fn finish_line(&mut self) -> LineEnd {
        if self.opaque {
            return LineEnd::WithinMode;
        }
        let mode = *self.modes.last().expect("an active f-string has a mode");
        match mode {
            Mode::Expression { .. } => LineEnd::WithinMode,
            Mode::Literal(mut text) | Mode::Format { mut text, .. } => {
                if text.named_escape {
                    self.lose(0);
                    return LineEnd::LostContext;
                }
                if text.width == 1 && !text.continued {
                    if let Mode::Format { base, .. } = mode {
                        // CPython 3.12 resumes the expression after an uncontinued
                        // newline in a short-quoted format spec, so a following `#`
                        // is a comment. Triple-quoted format text stays literal.
                        *self.modes.last_mut().expect("the format being ended") =
                            Mode::Expression { base };
                        return LineEnd::ResumeExpression;
                    }
                    self.lose(0);
                    return LineEnd::LostContext;
                }
                text.continued = false;
                let base = match mode {
                    Mode::Format { base, .. } => Some(base),
                    _ => None,
                };
                self.set_text(text, base);
                LineEnd::WithinMode
            }
        }
    }

    pub(super) fn finish_input(&mut self) -> bool {
        if self.opaque || self.modes.is_empty() { false } else { self.lose(0).lost_context }
    }
}
