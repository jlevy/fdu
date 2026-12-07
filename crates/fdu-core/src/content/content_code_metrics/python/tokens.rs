//! Scanner input from the existing classifier's committed Python bytes.

use std::ops::Range;

use super::{Boundary, NewlineMode, Probe, StringKind, string_open, unicode_xid};
use crate::content::content_code_metrics::{ClassifierSink, LexicalContext};

mod layout;
mod number;

#[cfg(test)]
mod declarations;

use layout::{Layout, LayoutKind};
use number::Number;

// A consumer can never use the retained prefix of an overlong spelling as an identity.
const NAME_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Context {
    Code,
    Replacement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Operator {
    bytes: [u8; 3],
    width: usize,
}

impl Operator {
    fn new(first: u8) -> Self {
        Self { bytes: [first, 0, 0], width: 1 }
    }

    pub(super) fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.width]
    }

    fn extend(mut self, next: u8) -> Option<Self> {
        let joined = match self.as_bytes() {
            b"." | b".." => next == b'.',
            b"*" => matches!(next, b'*' | b'='),
            b"/" => matches!(next, b'/' | b'='),
            b"<" => matches!(next, b'<' | b'='),
            b">" => matches!(next, b'>' | b'='),
            b"=" | b"!" | b":" | b"+" | b"%" | b"@" | b"&" | b"|" | b"^" | b"**" | b"//"
            | b"<<" | b">>" => next == b'=',
            b"-" => matches!(next, b'>' | b'='),
            _ => false,
        };
        if !joined {
            return None;
        }
        self.bytes[self.width] = next;
        self.width += 1;
        Some(self)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Kind<'a> {
    Name(Option<&'a str>),
    Number,
    Operator(Operator),
    Continuation,
    String(StringKind),
    FormattedStart(StringKind),
    FormattedEnd,
    Layout(LayoutKind),
    ContextLost,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Token<'a> {
    pub(super) context: Context,
    pub(super) span: Range<usize>,
    pub(super) kind: Kind<'a>,
}

enum Pending {
    Empty,
    Name { start: usize, complete: bool },
    Number { start: usize, state: Number },
    Operator { start: usize, spelling: Operator },
    Continuation { start: usize },
}

struct Ordinary {
    start: usize,
    kind: StringKind,
}

/// Only the observing instantiation owns this state. It assembles adjacent code bytes
/// across any fragment boundary and never scans the contents of a committed literal.
pub(super) struct TokenSink<F> {
    output: F,
    layout: Option<Layout>,
    offset: usize,
    pending: Pending,
    name: [u8; NAME_BYTES],
    utf8: [u8; 4],
    utf8_len: usize,
    ordinary: Option<Ordinary>,
    formatted: usize,
    /// Field and format delimiters are announced before their code fragment.
    skip: usize,
    lost: bool,
}

impl<F: for<'a> FnMut(Token<'a>)> TokenSink<F> {
    pub(super) fn new(output: F) -> Self {
        Self {
            output,
            layout: None,
            offset: 0,
            pending: Pending::Empty,
            name: [0; NAME_BYTES],
            utf8: [0; 4],
            utf8_len: 0,
            ordinary: None,
            formatted: 0,
            skip: 0,
            lost: false,
        }
    }

    pub(super) fn with_layout(output: F) -> Self {
        let mut sink = Self::new(output);
        sink.layout = Some(Layout::new());
        sink
    }

    pub(super) fn finish(&mut self) {
        self.flush_layout_cr();
        self.finish_pending(self.offset);
        if self.ordinary.is_some() || self.formatted != 0 {
            self.lose(self.offset);
        }
        let offset = self.offset;
        self.layout_step(|layout, output| layout.finish(offset, output));
    }

    fn layout_step(&mut self, step: impl FnOnce(&mut Layout, &mut F) -> Result<(), usize>) {
        if !self.lost
            && let Some(layout) = &mut self.layout
            && let Err(offset) = step(layout, &mut self.output)
        {
            self.lose(offset);
        }
    }

    fn flush_layout_cr(&mut self) {
        if let Some(layout) = &mut self.layout {
            layout.flush_cr(&mut self.output);
        }
    }

    fn context(&self) -> Context {
        if self.formatted == 0 { Context::Code } else { Context::Replacement }
    }

    fn emit(&mut self, kind: Kind<'_>, span: Range<usize>) {
        let context = self.context();
        self.layout_step(|layout, output| layout.token(&kind, context, span.start, output));
        if !self.lost {
            (self.output)(Token { context, span, kind });
        }
    }

    fn lose(&mut self, offset: usize) {
        if !self.lost {
            self.flush_layout_cr();
            let context = self.context();
            (self.output)(Token { context, span: offset..offset, kind: Kind::ContextLost });
            self.pending = Pending::Empty;
            self.lost = true;
        }
    }

    fn byte(&mut self, byte: u8, offset: usize) {
        if self.utf8_len == 0 && byte.is_ascii() {
            self.code_character(char::from(byte), offset);
            return;
        }
        self.utf8[self.utf8_len] = byte;
        self.utf8_len += 1;
        let start = offset + 1 - self.utf8_len;
        match std::str::from_utf8(&self.utf8[..self.utf8_len]) {
            Ok(text) => {
                let character = text.chars().next().expect("nonempty UTF-8 input");
                self.utf8_len = 0;
                self.code_character(character, start);
            }
            Err(error) if error.error_len().is_none() && self.utf8_len < 4 => {}
            Err(_) => self.lose(start),
        }
    }

    fn code_character(&mut self, character: char, offset: usize) {
        let ascii = u8::try_from(character).ok().filter(u8::is_ascii);
        loop {
            match std::mem::replace(&mut self.pending, Pending::Empty) {
                Pending::Empty => {
                    self.start_token(character, ascii, offset);
                    return;
                }
                Pending::Name { start, complete } if xid_continue(character) => {
                    let width = character.len_utf8();
                    let relative = offset - start;
                    let complete = complete && relative + width <= NAME_BYTES;
                    if complete {
                        character.encode_utf8(&mut self.name[relative..relative + width]);
                    }
                    self.pending = Pending::Name { start, complete };
                    return;
                }
                Pending::Number { start, state } => {
                    if let Some(state) = ascii.and_then(|byte| state.extend(byte)) {
                        self.pending = Pending::Number { start, state };
                        return;
                    }
                    if ascii.is_some_and(|byte| state.invalid_radix_digit(byte)) {
                        self.lose(start);
                    } else {
                        self.emit_number(start, offset, state);
                    }
                }
                Pending::Operator { start, spelling } => {
                    if let Some(spelling) = ascii.and_then(|byte| spelling.extend(byte)) {
                        self.pending = Pending::Operator { start, spelling };
                        return;
                    }
                    if spelling.as_bytes() == b".." {
                        self.emit(Kind::Operator(Operator::new(b'.')), start..start + 1);
                        self.pending =
                            Pending::Operator { start: start + 1, spelling: Operator::new(b'.') };
                        continue;
                    }
                    if spelling.as_bytes() == b"." && ascii.is_some_and(|b| b.is_ascii_digit()) {
                        self.pending =
                            Pending::Number { start, state: Number::starting_with_point() };
                        return;
                    }
                    self.emit(Kind::Operator(spelling), start..offset);
                }
                Pending::Name { start, complete } => self.emit_name(start..offset, complete),
                Pending::Continuation { start } => self.lose(start),
            }
            if self.lost {
                return;
            }
        }
    }

    fn start_token(&mut self, character: char, ascii: Option<u8>, start: usize) {
        if xid_start(character) {
            character.encode_utf8(&mut self.name);
            self.pending = Pending::Name { start, complete: true };
        } else if let Some(digit) = ascii.filter(u8::is_ascii_digit) {
            self.pending = Pending::Number { start, state: Number::first(digit) };
        } else if let Some(byte) = ascii.filter(|&byte| is_operator(byte)) {
            self.pending = Pending::Operator { start, spelling: Operator::new(byte) };
        } else if ascii == Some(b'\\') {
            self.pending = Pending::Continuation { start };
        } else {
            self.lose(start);
        }
    }

    fn emit_name(&mut self, span: Range<usize>, complete: bool) {
        if self.context() == Context::Code {
            self.layout_step(|layout, output| layout.begin(span.start, output));
        }
        if self.lost {
            return;
        }
        let text = complete.then(|| {
            std::str::from_utf8(&self.name[..span.len()]).expect("a name stores complete scalars")
        });
        let context = self.context();
        (self.output)(Token { context, span, kind: Kind::Name(text) });
    }

    fn emit_number(&mut self, start: usize, end: usize, number: Number) {
        if number.complete() {
            self.emit(Kind::Number, start..end);
        } else {
            self.lose(start);
        }
    }

    fn finish_pending(&mut self, offset: usize) {
        if self.lost {
            return;
        }
        if self.utf8_len != 0 {
            self.lose(offset - self.utf8_len);
            return;
        }
        match std::mem::replace(&mut self.pending, Pending::Empty) {
            Pending::Empty => {}
            Pending::Name { start, complete } => self.emit_name(start..offset, complete),
            Pending::Number { start, state } => self.emit_number(start, offset, state),
            Pending::Continuation { start } => self.lose(start),
            Pending::Operator { start, spelling } if spelling.as_bytes() == b".." => {
                let dot = Kind::Operator(Operator::new(b'.'));
                self.emit(dot, start..start + 1);
                self.emit(Kind::Operator(Operator::new(b'.')), start + 1..offset);
            }
            Pending::Operator { start, spelling } => {
                self.emit(Kind::Operator(spelling), start..offset);
            }
        }
    }

    fn ordinary_start(&mut self) -> Ordinary {
        if self.utf8_len == 0
            && let Pending::Name { start, complete: true } = self.pending
        {
            let width = self.offset - start;
            // The top-level classifier reports the quote at this seam. Defer this one
            // adjacent name and ask the existing prefix recognizer whether it belongs
            // to the literal the classifier already opened.
            if width <= 2 {
                let mut opening = [b'"'; 3];
                opening[..width].copy_from_slice(&self.name[..width]);
                if let Probe::Open(open) = string_open(&opening[..=width], None, true, false)
                    && open.consumed == width + 1
                    && !open.literal.kind.formatted()
                {
                    self.pending = Pending::Empty;
                    return Ordinary { start, kind: open.literal.kind };
                }
            }
        }
        self.finish_pending(self.offset);
        Ordinary { start: self.offset, kind: StringKind::Text }
    }
}

impl<F: for<'a> FnMut(Token<'a>)> ClassifierSink for TokenSink<F> {
    const ENABLED: bool = true;

    fn fragment(&mut self, context: LexicalContext, bytes: &[u8]) {
        let skipped = bytes.len().min(self.skip);
        self.skip -= skipped;
        let start = self.offset + skipped;
        self.offset += bytes.len();
        let bytes = &bytes[skipped..];
        if bytes.is_empty() || self.lost {
            return;
        }
        if context != LexicalContext::LineEnding {
            self.flush_layout_cr();
        }
        match context {
            LexicalContext::Code => {
                for (index, &byte) in bytes.iter().enumerate() {
                    self.byte(byte, start + index);
                    if self.lost {
                        break;
                    }
                }
            }
            LexicalContext::LineEnding => {
                if self.utf8_len == 0
                    && let Pending::Continuation { start: slash } = self.pending
                {
                    self.pending = Pending::Empty;
                    self.emit(Kind::Continuation, slash..start);
                }
                self.finish_pending(start);
                let end = self.offset;
                self.layout_step(|layout, output| {
                    layout.ending(start, end, bytes, output);
                    Ok(())
                });
            }
            LexicalContext::Opaque => self.lose(start),
            LexicalContext::Whitespace => {
                self.finish_pending(start);
                if let Some(index) = bytes.iter().position(|&b| !matches!(b, b' ' | b'\t' | 12)) {
                    // The count convention accepts more whitespace than Python source.
                    self.lose(start + index);
                }
                self.layout_step(|layout, _| layout.whitespace(start, bytes));
            }
            LexicalContext::Comment => {
                self.finish_pending(start);
                self.layout_step(|layout, _| {
                    layout.comment();
                    Ok(())
                });
            }
            LexicalContext::Bom => {
                let end = self.offset;
                self.layout_step(|layout, _| {
                    layout.bom(end);
                    Ok(())
                });
            }
            _ => self.finish_pending(start),
        }
    }

    fn python_boundary(&mut self, boundary: Boundary, width: usize) {
        if self.lost {
            return;
        }
        self.flush_layout_cr();
        if boundary == Boundary::QuoteStart {
            let ordinary = self.ordinary_start();
            if self.lost {
                return;
            }
            self.layout_step(|layout, output| layout.begin(ordinary.start, output));
            self.ordinary = Some(ordinary);
            return;
        }
        if boundary == Boundary::QuoteContextLost {
            self.lose(self.offset);
            return;
        }
        self.finish_pending(self.offset);
        if self.lost {
            return;
        }
        let span = self.offset..self.offset + width;
        match boundary {
            Boundary::LiteralStart(kind) if kind.formatted() => {
                self.emit(Kind::FormattedStart(kind), span);
                self.formatted += 1;
            }
            Boundary::LiteralStart(kind) => {
                self.ordinary = Some(Ordinary { start: span.start, kind });
            }
            Boundary::LiteralEnd => {
                if let Some(ordinary) = self.ordinary.take() {
                    self.emit(Kind::String(ordinary.kind), ordinary.start..span.end);
                } else if let Some(depth) = self.formatted.checked_sub(1) {
                    self.formatted = depth;
                    self.emit(Kind::FormattedEnd, span);
                } else {
                    self.lose(span.start);
                }
            }
            Boundary::FieldStart | Boundary::FieldEnd | Boundary::FormatStart => {
                let byte = match boundary {
                    Boundary::FieldStart => b'{',
                    Boundary::FieldEnd => b'}',
                    _ => b':',
                };
                self.emit(Kind::Operator(Operator::new(byte)), span);
                self.skip = width;
            }
            Boundary::FormatResume => self.layout_step(|layout, _| {
                layout.resume_format();
                Ok(())
            }),
            Boundary::QuoteStart | Boundary::QuoteContextLost => unreachable!("handled above"),
        }
    }

    fn python_newline(&mut self, mode: NewlineMode) {
        self.layout_step(|layout, output| {
            layout.announce(mode, output);
            Ok(())
        });
    }

    fn context_lost(&mut self) {
        self.lose(self.offset);
    }
}

fn is_operator(byte: u8) -> bool {
    matches!(
        byte,
        b'(' | b')'
            | b'['
            | b']'
            | b'{'
            | b'}'
            | b':'
            | b','
            | b';'
            | b'.'
            | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'|'
            | b'&'
            | b'<'
            | b'>'
            | b'='
            | b'%'
            | b'~'
            | b'^'
            | b'@'
            | b'!'
    )
}

fn xid_start(character: char) -> bool {
    character == '_'
        || character.is_ascii_alphabetic()
        || (!character.is_ascii() && contains(unicode_xid::START, character))
}

fn xid_continue(character: char) -> bool {
    xid_start(character)
        || character.is_ascii_digit()
        || (!character.is_ascii() && contains(unicode_xid::CONTINUE_ONLY, character))
}

fn contains(ranges: &[(u32, u32)], character: char) -> bool {
    let point = u32::from(character);
    let upper = ranges.partition_point(|&(start, _)| start <= point);
    upper > 0 && point <= ranges[upper - 1].1
}

#[cfg(test)]
mod tests;
