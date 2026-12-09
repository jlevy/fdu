//! Bounded, test-only item spans over the shared Rust classifier fragments.
//!
//! Admit a contiguous run of direct `fn` and `pub fn` items with ASCII names,
//! simple named parameters, optional shared-reference parameter types and a
//! simple return type. Balance body delimiters without interpreting expressions
//! or declarations inside the body. The native oracle validates fixture syntax.
//! Unsupported input ends the run and preserves earlier closed items.

use std::ops::Range;

use super::{ClassifierSink, GROUPS, LexicalContext, NAME_BYTES, Stop, is_keyword};

const ITEM_BYTES: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
struct Function {
    item: Range<usize>,
    name: Range<usize>,
    parameters: Range<usize>,
    body: Range<usize>,
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Function(Function),
    Stopped { offset: usize, reason: Stop },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Start,
    Keyword,
    Name,
    ParametersOpen,
    Parameter,
    Colon,
    ParameterType,
    Referent,
    ParameterEnd,
    BodyOrReturn,
    ArrowTail,
    ReturnType,
    BodyOpen,
    Body,
    Lost,
}

struct Item {
    start: usize,
    name: Range<usize>,
    parameters: Range<usize>,
    body_start: usize,
}

struct EnvelopeSink<F> {
    output: F,
    phase: Phase,
    item: Option<Item>,
    offset: usize,
    spelling: [u8; NAME_BYTES],
    word_len: usize,
    closing: [u8; GROUPS],
    depth: usize,
}

impl<F: FnMut(Event)> EnvelopeSink<F> {
    fn new(output: F) -> Self {
        Self {
            output,
            phase: Phase::Start,
            item: None,
            offset: 0,
            spelling: [0; NAME_BYTES],
            word_len: 0,
            closing: [0; GROUPS],
            depth: 0,
        }
    }

    fn stop(&mut self, offset: usize, reason: Stop) {
        if self.phase != Phase::Lost {
            self.phase = Phase::Lost;
            (self.output)(Event::Stopped { offset, reason });
        }
    }

    fn finish(&mut self) -> bool {
        self.finish_word(self.offset);
        if self.phase != Phase::Start {
            self.stop(self.offset, Stop::Unfinished);
        }
        self.phase == Phase::Start
    }

    fn item(&mut self) -> &mut Item {
        self.item.as_mut().expect("item is active")
    }

    fn finish_word(&mut self, end: usize) {
        let len = std::mem::take(&mut self.word_len);
        if len == 0 || self.phase == Phase::Lost {
            return;
        }
        let start = end - len;
        let word = &self.spelling[..len];
        let identifier = word != b"_" && !is_keyword(word);
        self.phase = match (self.phase, word) {
            (Phase::Start, b"fn" | b"pub") => {
                let next = if word == b"fn" { Phase::Name } else { Phase::Keyword };
                self.item = Some(Item { start, name: 0..0, parameters: 0..0, body_start: 0 });
                next
            }
            (Phase::Keyword, b"fn") => Phase::Name,
            (Phase::Name, _) if identifier => {
                self.item().name = start..end;
                Phase::ParametersOpen
            }
            (Phase::Parameter, _) if identifier => Phase::Colon,
            (Phase::ParameterType | Phase::Referent, _) if identifier => Phase::ParameterEnd,
            (Phase::ReturnType, _) if identifier => Phase::BodyOpen,
            _ => return self.stop(start, Stop::UnsupportedSyntax),
        };
    }

    fn header_byte(&mut self, byte: u8, offset: usize) {
        if !byte.is_ascii() {
            self.stop(offset, Stop::NonAsciiCode);
            return;
        }
        // `->` must be adjacent even when its bytes cross a fragment boundary.
        if self.phase != Phase::ArrowTail
            && (byte.is_ascii_alphabetic()
                || byte == b'_'
                || (byte.is_ascii_digit() && self.word_len != 0))
        {
            if self.word_len == NAME_BYTES {
                self.stop(offset, Stop::NameLimit);
            } else {
                self.spelling[self.word_len] = byte;
                self.word_len += 1;
            }
            return;
        }
        self.finish_word(offset);
        self.phase = match (self.phase, byte) {
            (Phase::Lost, _) => return,
            (Phase::ParametersOpen, b'(') => {
                self.item().parameters.start = offset;
                Phase::Parameter
            }
            (Phase::Parameter | Phase::ParameterEnd, b')') => {
                self.item().parameters.end = offset + 1;
                Phase::BodyOrReturn
            }
            (Phase::Colon, b':') => Phase::ParameterType,
            (Phase::ParameterType, b'&') => Phase::Referent,
            (Phase::ParameterEnd, b',') => Phase::Parameter,
            (Phase::BodyOrReturn, b'-') => Phase::ArrowTail,
            (Phase::ArrowTail, b'>') => Phase::ReturnType,
            (Phase::BodyOrReturn | Phase::BodyOpen, b'{') => {
                self.item().body_start = offset;
                self.closing[0] = b'}';
                self.depth = 1;
                Phase::Body
            }
            _ => return self.stop(offset, Stop::UnsupportedSyntax),
        };
    }

    fn body_byte(&mut self, byte: u8, offset: usize) {
        match byte {
            b'(' | b'[' | b'{' => {
                if self.depth == GROUPS {
                    self.stop(offset, Stop::GroupLimit);
                    return;
                }
                self.closing[self.depth] = match byte {
                    b'(' => b')',
                    b'[' => b']',
                    _ => b'}',
                };
                self.depth += 1;
            }
            b')' | b']' | b'}' => {
                if self.closing[self.depth - 1] != byte {
                    self.stop(offset, Stop::UnsupportedSyntax);
                    return;
                }
                self.depth -= 1;
                if self.depth == 0 {
                    let item = self.item.take().expect("body belongs to an item");
                    (self.output)(Event::Function(Function {
                        item: item.start..offset + 1,
                        name: item.name,
                        parameters: item.parameters,
                        body: item.body_start..offset + 1,
                    }));
                    self.phase = Phase::Start;
                }
            }
            _ => {}
        }
    }
}

impl<F: FnMut(Event)> ClassifierSink for EnvelopeSink<F> {
    const ENABLED: bool = true;

    fn fragment(&mut self, context: LexicalContext, bytes: &[u8]) {
        let start = self.offset;
        self.offset += bytes.len();
        if self.phase == Phase::Lost || bytes.is_empty() {
            return;
        }
        if context != LexicalContext::Code {
            self.finish_word(start);
        }
        for (index, &byte) in bytes.iter().enumerate() {
            let offset = start + index;
            if self.item.as_ref().is_some_and(|item| offset - item.start >= ITEM_BYTES) {
                self.stop(offset, Stop::ItemLimit);
            } else {
                match (self.phase, context) {
                    (Phase::Lost, _) => break,
                    (Phase::Body, LexicalContext::Code) => self.body_byte(byte, offset),
                    (
                        Phase::Body,
                        LexicalContext::Whitespace
                        | LexicalContext::LineEnding
                        | LexicalContext::String
                        | LexicalContext::Comment,
                    ) => {}
                    (_, LexicalContext::Code) => self.header_byte(byte, offset),
                    (phase, LexicalContext::Whitespace | LexicalContext::LineEnding)
                        if phase != Phase::ArrowTail => {}
                    _ => self.stop(offset, Stop::UnsupportedSyntax),
                }
            }
            if self.phase == Phase::Lost {
                break;
            }
        }
    }

    fn context_lost(&mut self) {
        self.stop(self.offset, Stop::ContextLost);
    }
}

mod function_envelope_replay;
