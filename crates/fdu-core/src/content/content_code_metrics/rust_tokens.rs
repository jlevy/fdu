//! Test-only ASCII Rust function-name consumer over committed classifier fragments.
//!
//! Quotes, raw strings and comments belong to the classifier. This consumer only joins
//! code words and suppresses attribute/macro token trees. A function name is confirmed
//! when `fn name` reaches `(` or `<`; it is not a complete declaration or validity proof.
//! Raw names exclude `r#` from their reported identity span. Unsupported code or a bound
//! stops observation permanently, retaining only the previously confirmed prefix.

use std::ops::Range;

use super::{ClassifierSink, LexicalContext};

const NAME_BYTES: usize = 256;
const GROUPS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    NonAsciiCode,
    NameLimit,
    GroupLimit,
    ItemLimit,
    UnsupportedSyntax,
    ContextLost,
    Unfinished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Event {
    Function { name: Range<usize>, raw: bool },
    Stopped { offset: usize, reason: Stop },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Guard {
    None,
    Bang,
    MacroName,
    Attribute,
    InnerAttribute,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Previous {
    Other,
    Word,
    MacroRules,
}

struct Word {
    start: usize,
    len: usize,
    raw: bool,
}

struct Candidate {
    name: Range<usize>,
    raw: bool,
}

/// Fixed-size lexical carry; the caller owns any retained output events.
pub(super) struct TokenSink<F> {
    output: F,
    offset: usize,
    spelling: [u8; NAME_BYTES],
    word: Option<Word>,
    candidate: Option<Candidate>,
    need_name: bool,
    previous: Previous,
    guard: Guard,
    closing: [u8; GROUPS],
    depth: usize,
    lost: bool,
}

impl<F: FnMut(Event)> TokenSink<F> {
    pub(super) fn new(output: F) -> Self {
        Self {
            output,
            offset: 0,
            spelling: [0; NAME_BYTES],
            word: None,
            candidate: None,
            need_name: false,
            previous: Previous::Other,
            guard: Guard::None,
            closing: [0; GROUPS],
            depth: 0,
            lost: false,
        }
    }

    /// Completeness is about the supported observation, not Rust syntax validity.
    pub(super) fn finish(&mut self) -> bool {
        self.finish_word(self.offset);
        if self.depth != 0
            || self.guard != Guard::None
            || self.need_name
            || self.candidate.is_some()
        {
            self.stop(self.offset, Stop::Unfinished);
        }
        !self.lost
    }

    fn stop(&mut self, offset: usize, reason: Stop) {
        if !self.lost {
            self.lost = true;
            self.word = None;
            self.candidate = None;
            (self.output)(Event::Stopped { offset, reason });
        }
    }

    fn finish_word(&mut self, end: usize) {
        let Some(word) = self.word.take() else { return };
        if word.len == 0 {
            self.stop(end, Stop::UnsupportedSyntax);
            return;
        }
        let spelling = &self.spelling[..word.len];
        let keyword = !word.raw && is_keyword(spelling);
        if self.guard == Guard::MacroName {
            if keyword || spelling == b"_" {
                self.stop(word.start, Stop::UnsupportedSyntax);
            } else {
                self.guard = Guard::Bang;
                self.previous = Previous::Other;
            }
            return;
        }
        if !word.raw && spelling == b"macro" {
            self.stop(word.start, Stop::UnsupportedSyntax);
            return;
        }
        if self.need_name {
            self.need_name = false;
            if keyword || spelling == b"_" {
                self.stop(word.start, Stop::UnsupportedSyntax);
                return;
            }
            self.candidate = Some(Candidate { name: word.start..end, raw: word.raw });
        } else if !word.raw && spelling == b"fn" {
            self.need_name = true;
        }
        self.previous = if !word.raw && spelling == b"macro_rules" {
            Previous::MacroRules
        } else if keyword {
            Previous::Other
        } else {
            Previous::Word
        };
    }

    fn append_word(&mut self, byte: u8, offset: usize) {
        if self.word.is_none() {
            if !matches!(self.guard, Guard::None | Guard::MacroName) {
                self.stop(offset, Stop::UnsupportedSyntax);
                return;
            }
            self.candidate = None;
            self.word = Some(Word { start: offset, len: 0, raw: false });
        }
        let word = self.word.as_mut().expect("a word was started");
        if word.len == NAME_BYTES {
            self.stop(offset, Stop::NameLimit);
            return;
        }
        self.spelling[word.len] = byte;
        word.len += 1;
    }

    fn group(&mut self, byte: u8, offset: usize) {
        let close = match byte {
            b'(' => b')',
            b'[' => b']',
            b'{' => b'}',
            b')' | b']' | b'}' => {
                if self.closing[self.depth - 1] == byte {
                    self.depth -= 1;
                } else {
                    self.stop(offset, Stop::UnsupportedSyntax);
                }
                return;
            }
            _ => return,
        };
        if self.depth == GROUPS {
            self.stop(offset, Stop::GroupLimit);
        } else {
            self.closing[self.depth] = close;
            self.depth += 1;
        }
    }

    fn byte(&mut self, byte: u8, offset: usize) {
        if self.depth != 0 {
            self.group(byte, offset);
            return;
        }
        if !byte.is_ascii() {
            self.stop(offset, Stop::NonAsciiCode);
            return;
        }
        if byte.is_ascii_alphabetic()
            || byte == b'_'
            || (byte.is_ascii_digit() && self.word.is_some())
        {
            self.append_word(byte, offset);
            return;
        }
        if byte == b'#'
            && let Some(word) = &mut self.word
            && !word.raw
            && word.len == 1
            && self.spelling[0] == b'r'
        {
            word.raw = true;
            word.start = offset + 1;
            word.len = 0;
            return;
        }
        self.finish_word(offset);
        if self.lost || byte.is_ascii_whitespace() {
            return;
        }
        match self.guard {
            Guard::Bang if matches!(byte, b'(' | b'[' | b'{') => {
                self.guard = Guard::None;
                self.group(byte, offset);
                return;
            }
            Guard::Bang if byte == b'=' => {
                // A preceding identifier and `!=` are not a macro invocation.
                self.guard = Guard::None;
                return;
            }
            Guard::Attribute if byte == b'!' => {
                self.guard = Guard::InnerAttribute;
                return;
            }
            Guard::Attribute | Guard::InnerAttribute if byte == b'[' => {
                self.guard = Guard::None;
                self.group(byte, offset);
                return;
            }
            Guard::None => {}
            _ => {
                self.stop(offset, Stop::UnsupportedSyntax);
                return;
            }
        }
        if let Some(candidate) = self.candidate.take()
            && matches!(byte, b'(' | b'<')
        {
            (self.output)(Event::Function { name: candidate.name, raw: candidate.raw });
        }
        self.need_name = false;
        self.guard = match byte {
            b'!' if self.previous == Previous::MacroRules => Guard::MacroName,
            b'!' if self.previous == Previous::Word => Guard::Bang,
            b'#' => Guard::Attribute,
            _ => Guard::None,
        };
        self.previous = Previous::Other;
    }
}

impl<F: FnMut(Event)> ClassifierSink for TokenSink<F> {
    const ENABLED: bool = true;

    fn fragment(&mut self, context: LexicalContext, bytes: &[u8]) {
        let start = self.offset;
        self.offset += bytes.len();
        if self.lost || bytes.is_empty() {
            return;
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
            LexicalContext::Whitespace | LexicalContext::Comment | LexicalContext::LineEnding => {
                self.finish_word(start);
            }
            LexicalContext::String | LexicalContext::EscapedIdentifier | LexicalContext::Bom => {
                self.finish_word(start);
                self.candidate = None;
                self.need_name = false;
                self.previous = Previous::Other;
                if self.guard != Guard::None {
                    self.stop(start, Stop::UnsupportedSyntax);
                }
            }
            _ => self.stop(start, Stop::ContextLost),
        }
    }

    fn context_lost(&mut self) {
        self.stop(self.offset, Stop::ContextLost);
    }
}

fn is_keyword(word: &[u8]) -> bool {
    matches!(
        word,
        b"as"
            | b"async"
            | b"await"
            | b"break"
            | b"const"
            | b"continue"
            | b"crate"
            | b"dyn"
            | b"else"
            | b"enum"
            | b"extern"
            | b"false"
            | b"fn"
            | b"for"
            | b"if"
            | b"impl"
            | b"in"
            | b"let"
            | b"loop"
            | b"match"
            | b"mod"
            | b"move"
            | b"mut"
            | b"pub"
            | b"ref"
            | b"return"
            | b"self"
            | b"Self"
            | b"static"
            | b"struct"
            | b"super"
            | b"trait"
            | b"true"
            | b"type"
            | b"unsafe"
            | b"use"
            | b"where"
            | b"while"
            | b"abstract"
            | b"become"
            | b"box"
            | b"do"
            | b"final"
            | b"gen"
            | b"macro"
            | b"override"
            | b"priv"
            | b"try"
            | b"typeof"
            | b"unsized"
            | b"virtual"
            | b"yield"
    )
}

#[cfg(test)]
mod function_replay;

#[cfg(test)]
mod function_envelope;

#[cfg(test)]
mod rust_corpus_replay;
