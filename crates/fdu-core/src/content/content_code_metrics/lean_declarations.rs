//! Test-only Lean declarations from a deliberately small command grammar.
//!
//! The classifier owns comments, strings and escaped identifiers. Commands must begin
//! at column zero and fit one physical line. Unsupported syntax stops the observer;
//! it never guesses a new command start inside a tactic, quotation or macro body.
//! A terminal literal needs a later nonliteral fragment to prove the classifier left
//! it. EOF alone cannot prove a closing quote through this fragment-only seam.

use std::ops::Range;

use super::{ClassifierSink, LexicalContext};

const NAME_BYTES: usize = 64;
const LINE_TOKENS: usize = 64;
const SCOPES: usize = 16;
const BINDERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Definition,
    Theorem,
    Axiom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    UnsupportedCommand,
    NonAsciiCode,
    NameLimit,
    TokenLimit,
    ScopeLimit,
    ContextLost,
    MultilineLiteral,
    Unfinished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Event {
    Declaration { kind: Kind, name: Range<usize> },
    Stopped { offset: usize, reason: Stop },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Atom {
    Word,
    Symbol(u8),
    Literal,
}

#[derive(Clone, Copy)]
struct Token {
    atom: Atom,
    bytes: [u8; NAME_BYTES],
    len: usize,
    start: usize,
    end: usize,
}

const EMPTY: Token = Token { atom: Atom::Word, bytes: [0; NAME_BYTES], len: 0, start: 0, end: 0 };

impl Token {
    fn word(self, spelling: &[u8]) -> bool {
        self.atom == Atom::Word && &self.bytes[..self.len] == spelling
    }

    fn name(self) -> bool {
        self.atom == Atom::Word
            && self.len != 0
            && (self.bytes[0].is_ascii_alphabetic() || self.bytes[0] == b'_')
            && !reserved(&self.bytes[..self.len])
    }
}

enum Command {
    Enter(Option<Token>),
    Leave(Option<Token>),
    Declaration(Kind, Token),
    Other,
}

enum PendingLiteral {
    None,
    Excluded,
    Declaration(Event),
}

/// All retained state is fixed-size. The caller owns any accumulated output.
pub(super) struct DeclarationSink<F> {
    output: F,
    offset: usize,
    line_start: usize,
    word: Option<Token>,
    tokens: [Token; LINE_TOKENS],
    count: usize,
    scopes: [Option<Token>; SCOPES],
    depth: usize,
    previous_cr: bool,
    literal: bool,
    pending_literal: PendingLiteral,
    lost: bool,
}

impl<F: FnMut(Event)> DeclarationSink<F> {
    pub(super) fn new(output: F) -> Self {
        Self {
            output,
            offset: 0,
            line_start: 0,
            word: None,
            tokens: [EMPTY; LINE_TOKENS],
            count: 0,
            scopes: [None; SCOPES],
            depth: 0,
            previous_cr: false,
            literal: false,
            pending_literal: PendingLiteral::None,
            lost: false,
        }
    }

    pub(super) fn finish(&mut self) -> bool {
        if !self.lost {
            self.finish_line(self.offset);
            if !matches!(self.pending_literal, PendingLiteral::None) || self.depth != 0 {
                self.stop(self.offset, Stop::Unfinished);
            }
        }
        !self.lost
    }

    fn stop(&mut self, offset: usize, reason: Stop) {
        if !self.lost {
            self.lost = true;
            self.word = None;
            self.pending_literal = PendingLiteral::None;
            (self.output)(Event::Stopped { offset, reason });
        }
    }

    fn push(&mut self, token: Token) {
        if self.count == LINE_TOKENS {
            self.stop(token.start, Stop::TokenLimit);
        } else {
            self.tokens[self.count] = token;
            self.count += 1;
        }
    }

    fn finish_word(&mut self) {
        if let Some(word) = self.word.take() {
            self.push(word);
        }
    }

    fn outside_literal(&mut self) {
        self.literal = false;
        if let PendingLiteral::Declaration(event) =
            std::mem::replace(&mut self.pending_literal, PendingLiteral::None)
        {
            (self.output)(event);
        }
    }

    fn code(&mut self, byte: u8, offset: usize) {
        if !byte.is_ascii() {
            self.stop(offset, Stop::NonAsciiCode);
            return;
        }
        if byte.is_ascii_alphanumeric() || byte == b'_' || (byte == b'\'' && self.word.is_some()) {
            let word = self.word.get_or_insert(Token { start: offset, ..EMPTY });
            if word.len == NAME_BYTES {
                self.stop(offset, Stop::NameLimit);
                return;
            }
            word.bytes[word.len] = byte;
            word.len += 1;
            word.end = offset + 1;
        } else {
            self.finish_word();
            if !self.lost && !byte.is_ascii_whitespace() {
                self.push(Token {
                    atom: Atom::Symbol(byte),
                    start: offset,
                    end: offset + 1,
                    ..EMPTY
                });
            }
        }
    }

    fn finish_line(&mut self, end: usize) {
        self.finish_word();
        if self.lost || self.count == 0 {
            return;
        }
        if self.tokens[0].start != self.line_start {
            self.stop(self.tokens[0].start, Stop::UnsupportedCommand);
            return;
        }
        let Some(command) = parse_command(&self.tokens[..self.count]) else {
            self.stop(self.tokens[0].start, Stop::UnsupportedCommand);
            return;
        };
        self.count = 0;
        let event = match command {
            Command::Enter(label) => {
                if self.depth == SCOPES {
                    self.stop(end, Stop::ScopeLimit);
                    return;
                }
                self.scopes[self.depth] = label;
                self.depth += 1;
                None
            }
            Command::Leave(label) => {
                if self.depth == 0 {
                    self.stop(end, Stop::UnsupportedCommand);
                    return;
                }
                if let Some(label) = label
                    && !self.scopes[self.depth - 1]
                        .is_some_and(|scope| scope.word(&label.bytes[..label.len]))
                {
                    self.stop(label.start, Stop::UnsupportedCommand);
                    return;
                }
                self.depth -= 1;
                None
            }
            Command::Declaration(kind, name) => {
                Some(Event::Declaration { kind, name: name.start..name.end })
            }
            Command::Other => None,
        };
        if self.literal {
            self.pending_literal =
                event.map_or(PendingLiteral::Excluded, PendingLiteral::Declaration);
        } else if let Some(event) = event {
            (self.output)(event);
        }
    }
}

impl<F: FnMut(Event)> ClassifierSink for DeclarationSink<F> {
    const ENABLED: bool = true;

    fn fragment(&mut self, context: LexicalContext, bytes: &[u8]) {
        let start = self.offset;
        self.offset += bytes.len();
        if self.lost || bytes.is_empty() {
            return;
        }
        if context != LexicalContext::LineEnding {
            self.previous_cr = false;
        }
        match context {
            LexicalContext::Code | LexicalContext::Whitespace | LexicalContext::Comment => {
                self.outside_literal();
                if context == LexicalContext::Code {
                    for (index, &byte) in bytes.iter().enumerate() {
                        self.code(byte, start + index);
                        if self.lost {
                            break;
                        }
                    }
                } else {
                    self.finish_word();
                }
            }
            LexicalContext::String => {
                if !matches!(self.pending_literal, PendingLiteral::None) {
                    self.stop(start, Stop::MultilineLiteral);
                    return;
                }
                self.finish_word();
                if self.literal && self.count != 0 {
                    self.tokens[self.count - 1].end = self.offset;
                } else {
                    self.push(Token { atom: Atom::Literal, start, end: self.offset, ..EMPTY });
                }
                self.literal = true;
            }
            LexicalContext::LineEnding => {
                for (index, &byte) in bytes.iter().enumerate() {
                    let at = start + index;
                    if !(self.previous_cr && byte == b'\n') {
                        self.finish_line(at);
                    }
                    self.previous_cr = byte == b'\r';
                    self.line_start = at + 1;
                    if self.lost {
                        break;
                    }
                }
            }
            LexicalContext::Bom if start == 0 && self.count == 0 => self.line_start = self.offset,
            _ => self.stop(start, Stop::ContextLost),
        }
    }

    fn context_lost(&mut self) {
        self.stop(self.offset, Stop::ContextLost);
    }
}

struct Cursor<'a> {
    tokens: &'a [Token],
    index: usize,
}

impl Cursor<'_> {
    fn word(&mut self, text: &[u8]) -> bool {
        if self.tokens.get(self.index).is_some_and(|token| token.word(text)) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn symbol(&mut self, byte: u8) -> bool {
        if self.tokens.get(self.index).is_some_and(|token| token.atom == Atom::Symbol(byte)) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn operator(&mut self, first: u8, second: u8) -> Option<()> {
        let at = self.index;
        (self.symbol(first)
            && self.symbol(second)
            && self.tokens[at].end == self.tokens[at + 1].start)
            .then_some(())
    }

    fn name(&mut self) -> Option<Token> {
        let token = *self.tokens.get(self.index)?;
        if !token.name() {
            return None;
        }
        self.index += 1;
        Some(token)
    }

    fn simple_type(&mut self) -> Option<()> {
        if self.word(b"Type") || self.word(b"Sort") {
            return Some(());
        }
        self.name().map(|_| ())
    }

    fn body(&mut self, binders: &[Token]) -> Option<()> {
        let token = *self.tokens.get(self.index)?;
        // Arbitrary words can start a built-in or extended term grammar. Only a
        // binder reference or a known closed atom establishes this command boundary.
        if token.atom == Atom::Literal
            || token.word(b"rfl")
            || binders.iter().any(|binder| token.word(&binder.bytes[..binder.len]))
            || (token.atom == Atom::Word
                && token.len != 0
                && token.bytes[..token.len].iter().all(u8::is_ascii_digit))
        {
            self.index += 1;
            Some(())
        } else {
            None
        }
    }

    fn signature(&mut self, axiom: bool) -> Option<()> {
        let mut binders = [EMPTY; BINDERS];
        let mut count = 0;
        while self.symbol(b'(') {
            if count == BINDERS {
                return None;
            }
            binders[count] = self.name()?;
            count += 1;
            if !self.symbol(b':') {
                return None;
            }
            self.simple_type()?;
            if !self.symbol(b')') {
                return None;
            }
        }
        if !self.symbol(b':') {
            return None;
        }
        self.simple_type()?;
        if !axiom {
            if self.symbol(b'=') {
                self.simple_type()?;
            }
            self.operator(b':', b'=')?;
            self.body(&binders[..count])?;
        }
        Some(())
    }
}

fn parse_command(tokens: &[Token]) -> Option<Command> {
    let mut cursor = Cursor { tokens, index: 0 };
    let attributed = cursor.symbol(b'@');
    if attributed && !(cursor.symbol(b'[') && cursor.word(b"simp") && cursor.symbol(b']')) {
        return None;
    }
    let command = if cursor.word(b"def") {
        let name = cursor.name()?;
        cursor.signature(false)?;
        Command::Declaration(Kind::Definition, name)
    } else if cursor.word(b"theorem") {
        let name = cursor.name()?;
        cursor.signature(false)?;
        Command::Declaration(Kind::Theorem, name)
    } else if cursor.word(b"axiom") {
        let name = cursor.name()?;
        cursor.signature(true)?;
        Command::Declaration(Kind::Axiom, name)
    } else if attributed {
        return None;
    } else if cursor.word(b"namespace") {
        Command::Enter(Some(cursor.name()?))
    } else if cursor.word(b"section") {
        Command::Enter(None)
    } else if cursor.word(b"end") {
        Command::Leave(if cursor.index == tokens.len() { None } else { Some(cursor.name()?) })
    } else if cursor.word(b"example") {
        cursor.signature(false)?;
        Command::Other
    } else if cursor.word(b"notation") {
        if !(cursor.symbol(b'(') && cursor.word(b"name")) {
            return None;
        }
        cursor.operator(b':', b'=')?;
        cursor.name()?;
        if !cursor.symbol(b')') {
            return None;
        }
        if cursor.tokens.get(cursor.index)?.atom != Atom::Literal {
            return None;
        }
        cursor.index += 1;
        cursor.operator(b'=', b'>')?;
        cursor.name()?;
        Command::Other
    } else {
        return None;
    };
    (cursor.index == tokens.len()).then_some(command)
}

fn reserved(word: &[u8]) -> bool {
    matches!(
        word,
        b"def"
            | b"theorem"
            | b"axiom"
            | b"namespace"
            | b"section"
            | b"end"
            | b"notation"
            | b"example"
            | b"Type"
            | b"Sort"
            | b"by"
            | b"do"
            | b"fun"
            | b"match"
            | b"let"
            | b"if"
            | b"then"
            | b"else"
            | b"where"
            | b"macro"
            | b"syntax"
            | b"elab"
            | b"termination_by"
            | b"decreasing_by"
            | b"partial"
            | b"calc"
            | b"show"
            | b"have"
            | b"suffices"
            | b"letI"
            | b"haveI"
    )
}

#[cfg(test)]
mod lean_declaration_replay;
