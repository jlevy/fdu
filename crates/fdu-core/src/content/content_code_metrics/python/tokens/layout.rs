//! Logical lines and indentation over the shared lexer's committed observations.

use std::ops::Range;

use super::{Context, Kind, Token};
use crate::content::content_code_metrics::python::NewlineMode;

// Match the Python 3.12 tokenizer's grouping and indentation bounds.
const GROUPING_LEVELS: usize = 200;
const INDENT_LEVELS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::content::content_code_metrics::python) enum LayoutKind {
    Newline,
    NonLogicalNewline,
    Indent,
    Dedent,
    End,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Columns {
    tabbed: usize,
    unexpanded: usize,
}

pub(super) struct Layout {
    indents: Vec<Columns>,
    groups: Vec<u8>,
    columns: Columns,
    joined_indent: Option<usize>,
    line_start: usize,
    active: bool,
    comment: bool,
    explicit_join: bool,
    awaiting_joined_line: bool,
    mode: Option<NewlineMode>,
    // CRLF's LF can arrive in the next input chunk.
    pending_cr: Option<(LayoutKind, Range<usize>)>,
}

impl Layout {
    pub(super) fn new() -> Self {
        Self {
            indents: vec![Columns::default()],
            groups: Vec::new(),
            columns: Columns::default(),
            joined_indent: None,
            line_start: 0,
            active: false,
            comment: false,
            explicit_join: false,
            awaiting_joined_line: false,
            mode: None,
            pending_cr: None,
        }
    }

    pub(super) fn bom(&mut self, end: usize) {
        self.line_start = end;
    }

    pub(super) fn whitespace(&mut self, start: usize, bytes: &[u8]) -> Result<(), usize> {
        if self.active || self.comment {
            return Ok(());
        }
        for (index, &byte) in bytes.iter().enumerate() {
            if byte == b'\x0c' {
                self.columns = Columns::default();
                continue;
            }
            let advance = if byte == b'\t' { 8 - self.columns.tabbed % 8 } else { 1 };
            let tabbed = self.columns.tabbed.checked_add(advance).ok_or(start + index)?;
            let unexpanded = self.columns.unexpanded.checked_add(1).ok_or(start + index)?;
            self.columns = Columns { tabbed, unexpanded };
        }
        Ok(())
    }

    pub(super) fn comment(&mut self) {
        self.comment = true;
    }

    pub(super) fn begin(
        &mut self,
        offset: usize,
        output: &mut impl for<'a> FnMut(Token<'a>),
    ) -> Result<(), usize> {
        self.awaiting_joined_line = false;
        if self.active {
            return Ok(());
        }
        let previous = *self.indents.last().expect("module indentation");
        let columns = self
            .joined_indent
            .take()
            .map_or(self.columns, |first| Columns { tabbed: first, unexpanded: first });
        if columns.tabbed > previous.tabbed {
            if columns.unexpanded <= previous.unexpanded || self.indents.len() == INDENT_LEVELS {
                return Err(offset);
            }
            self.indents.push(columns);
            emit(output, LayoutKind::Indent, self.line_start..offset);
        } else {
            // Check the entire target before emitting any dedent. A malformed line
            // cannot produce a partially verified return to an enclosing suite.
            let target = self.indents.iter().rposition(|&level| level == columns).ok_or(offset)?;
            while self.indents.len() > target + 1 {
                self.indents.pop();
                emit(output, LayoutKind::Dedent, offset..offset);
            }
        }
        self.active = true;
        Ok(())
    }

    pub(super) fn token(
        &mut self,
        kind: &Kind<'_>,
        context: Context,
        offset: usize,
        output: &mut impl for<'a> FnMut(Token<'a>),
    ) -> Result<(), usize> {
        if matches!(kind, Kind::Continuation) {
            self.explicit_join = true;
            return Ok(());
        }
        if context == Context::Replacement {
            self.awaiting_joined_line = false;
        } else {
            self.begin(offset, output)?;
        }
        // Field braces and expression delimiters share the same global depth
        // as the brackets surrounding a formatted string.
        if let Kind::Operator(operator) = kind {
            match operator.as_bytes() {
                b"(" | b"[" | b"{" if self.groups.len() == GROUPING_LEVELS => return Err(offset),
                b"(" => self.groups.push(b')'),
                b"[" => self.groups.push(b']'),
                b"{" => self.groups.push(b'}'),
                [close @ (b')' | b']' | b'}')] => {
                    if self.groups.pop() != Some(*close) {
                        return Err(offset);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn announce(
        &mut self,
        mode: NewlineMode,
        output: &mut impl for<'a> FnMut(Token<'a>),
    ) {
        self.flush_cr(output);
        self.mode = Some(mode);
    }

    pub(super) fn resume_format(&mut self) {
        if self.mode == Some(NewlineMode::FormatText) {
            self.mode = Some(NewlineMode::Replacement);
        }
    }

    pub(super) fn ending(
        &mut self,
        start: usize,
        end: usize,
        bytes: &[u8],
        output: &mut impl for<'a> FnMut(Token<'a>),
    ) {
        self.line_start = end;
        let Some(mode) = self.mode.take() else {
            // The classifier announces CRLF before the CR fragment only.
            if let Some((kind, prior)) = self.pending_cr.take() {
                emit(output, kind, prior.start..end);
            }
            return;
        };
        let columns = std::mem::take(&mut self.columns);
        self.comment = false;
        self.awaiting_joined_line = std::mem::take(&mut self.explicit_join);
        if self.awaiting_joined_line {
            // CPython uses the first nonzero column before a leading join
            // for both indentation comparisons, while the emitted span
            // still belongs to the physical line containing the first token.
            if mode == NewlineMode::Code && !self.active && columns.tabbed != 0 {
                self.joined_indent.get_or_insert(columns.tabbed);
            }
            return;
        }
        self.joined_indent = None;
        let kind = match mode {
            NewlineMode::Code if self.groups.is_empty() && self.active => {
                self.active = false;
                LayoutKind::Newline
            }
            NewlineMode::Code | NewlineMode::Replacement => LayoutKind::NonLogicalNewline,
            _ => return,
        };
        if bytes == b"\r" {
            self.pending_cr = Some((kind, start..end));
        } else {
            emit(output, kind, start..end);
        }
    }

    pub(super) fn flush_cr(&mut self, output: &mut impl for<'a> FnMut(Token<'a>)) {
        if let Some((kind, span)) = self.pending_cr.take() {
            emit(output, kind, span);
        }
    }

    pub(super) fn finish(
        &mut self,
        offset: usize,
        output: &mut impl for<'a> FnMut(Token<'a>),
    ) -> Result<(), usize> {
        self.flush_cr(output);
        if !self.groups.is_empty() || (self.awaiting_joined_line && offset == self.line_start) {
            return Err(offset);
        }
        if self.active {
            emit(output, LayoutKind::Newline, offset..offset);
        } else if offset > self.line_start {
            emit(output, LayoutKind::NonLogicalNewline, offset..offset);
        }
        while self.indents.len() > 1 {
            self.indents.pop();
            emit(output, LayoutKind::Dedent, offset..offset);
        }
        emit(output, LayoutKind::End, offset..offset);
        Ok(())
    }
}

fn emit(output: &mut impl for<'a> FnMut(Token<'a>), kind: LayoutKind, span: Range<usize>) {
    output(Token { context: Context::Code, span, kind: Kind::Layout(kind) });
}
