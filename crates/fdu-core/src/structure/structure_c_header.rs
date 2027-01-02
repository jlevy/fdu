//! Content-aware `.h` header disambiguation between C and C++.
//!
//! Runs a single pull-based, strictly O(N) pass over [`CLexer`] in [`LexMode::HeaderSniff`] mode
//! (zero full-file `Vec<Token>` allocation and early exit on the first unambiguous C++ signal),
//! sharing the exact same comment, literal, raw-string, line-splice, `#if 0`, `#elifdef`, and
//! `__cplusplus` conditional-guard engine as `structure_c_cpp.rs`.

use std::collections::VecDeque;

use super::StructureLanguage;
use super::structure_c_lex::{
    CLexer, CppGuardKind, LexMode, MAX_NESTING_DEPTH, Token, TokenKind, token_text,
};

const MAX_LOOKAHEAD_TOKENS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderCondFrame {
    Normal { brace_depth_at_if: usize },
    CppGuardActive { is_version_guard: bool },
    NotCppGuard { saw_error: bool },
    SkipRestOfIf,
}

impl HeaderCondFrame {
    const fn skips_signals(self) -> bool {
        matches!(self, Self::CppGuardActive { .. } | Self::SkipRestOfIf)
    }

    const fn is_version_guard(self) -> bool {
        matches!(self, Self::CppGuardActive { is_version_guard: true })
    }

    const fn from_guard(guard: CppGuardKind, brace_depth: usize) -> Self {
        match guard {
            CppGuardKind::Positive => Self::CppGuardActive { is_version_guard: false },
            CppGuardKind::PositiveVersion => Self::CppGuardActive { is_version_guard: true },
            CppGuardKind::Negative => Self::NotCppGuard { saw_error: false },
            CppGuardKind::None => Self::Normal { brace_depth_at_if: brace_depth },
        }
    }
}

#[derive(Default)]
struct HeaderCondStack {
    frames: Vec<HeaderCondFrame>,
    overflow: usize,
    skip_depth: usize,
    version_guard_depth: usize,
}

impl HeaderCondStack {
    fn adjust_counts(&mut self, frame: HeaderCondFrame, delta: isize) {
        if frame.skips_signals() {
            self.skip_depth = self.skip_depth.saturating_add_signed(delta);
        }
        if frame.is_version_guard() {
            self.version_guard_depth = self.version_guard_depth.saturating_add_signed(delta);
        }
    }

    fn push_if(&mut self, guard: CppGuardKind, brace_depth: usize) {
        if self.frames.len() >= MAX_NESTING_DEPTH {
            self.overflow += 1;
            return;
        }
        let frame = if self.skip_depth > 0 {
            HeaderCondFrame::SkipRestOfIf
        } else {
            HeaderCondFrame::from_guard(guard, brace_depth)
        };
        self.adjust_counts(frame, 1);
        self.frames.push(frame);
    }

    fn transition(&mut self, is_else: bool, guard: CppGuardKind, brace_depth: usize) {
        if self.overflow > 0 || self.frames.is_empty() {
            return;
        }
        let outer_skip =
            self.frames.len() >= 2 && self.frames[self.frames.len() - 2].skips_signals();
        let old = self.frames[self.frames.len() - 1];
        let next = if outer_skip {
            HeaderCondFrame::SkipRestOfIf
        } else if is_else {
            match old {
                HeaderCondFrame::NotCppGuard { saw_error: false } => {
                    HeaderCondFrame::CppGuardActive { is_version_guard: false }
                }
                HeaderCondFrame::NotCppGuard { saw_error: true }
                | HeaderCondFrame::CppGuardActive { .. } => {
                    HeaderCondFrame::Normal { brace_depth_at_if: brace_depth }
                }
                HeaderCondFrame::Normal { brace_depth_at_if } => {
                    if brace_depth == brace_depth_at_if {
                        HeaderCondFrame::Normal { brace_depth_at_if }
                    } else {
                        HeaderCondFrame::SkipRestOfIf
                    }
                }
                HeaderCondFrame::SkipRestOfIf => HeaderCondFrame::SkipRestOfIf,
            }
        } else {
            match old {
                HeaderCondFrame::Normal { brace_depth_at_if } => {
                    if brace_depth == brace_depth_at_if {
                        HeaderCondFrame::from_guard(guard, brace_depth_at_if)
                    } else {
                        HeaderCondFrame::SkipRestOfIf
                    }
                }
                HeaderCondFrame::NotCppGuard { saw_error: true } => {
                    HeaderCondFrame::Normal { brace_depth_at_if: brace_depth }
                }
                HeaderCondFrame::NotCppGuard { saw_error: false } => match guard {
                    CppGuardKind::Positive | CppGuardKind::PositiveVersion => {
                        HeaderCondFrame::from_guard(guard, brace_depth)
                    }
                    _ => HeaderCondFrame::Normal { brace_depth_at_if: brace_depth },
                },
                HeaderCondFrame::CppGuardActive { .. } => {
                    HeaderCondFrame::from_guard(guard, brace_depth)
                }
                HeaderCondFrame::SkipRestOfIf => HeaderCondFrame::SkipRestOfIf,
            }
        };
        self.adjust_counts(old, -1);
        self.adjust_counts(next, 1);
        let last_idx = self.frames.len() - 1;
        self.frames[last_idx] = next;
    }

    fn pop_endif(&mut self) {
        if self.overflow > 0 {
            self.overflow -= 1;
        } else if let Some(popped) = self.frames.pop() {
            self.adjust_counts(popped, -1);
        }
    }

    fn mark_error(&mut self) {
        if self.overflow == 0
            && let Some(HeaderCondFrame::NotCppGuard { saw_error }) = self.frames.last_mut()
        {
            *saw_error = true;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BraceScope {
    Record { tag: Option<(u32, u32)> },
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingRecord {
    None,
    Anonymous,
    Tagged(u32, u32),
}

#[derive(Default)]
struct RecStmtState {
    idents: usize,
    first_ident: Option<(u32, u32)>,
    last_ident: Option<(u32, u32)>,
    flags: u8,
    call_paren_depth: usize,
}

impl RecStmtState {
    const SAW_TILDE: u8 = 1 << 0;
    const SAW_PAREN_STAR: u8 = 1 << 1;
    const PREV_IDENT: u8 = 1 << 2;
    const CALL_CANDIDATE: u8 = 1 << 3;

    const fn has(&self, bit: u8) -> bool {
        (self.flags & bit) != 0
    }

    fn set(&mut self, bit: u8) {
        self.flags |= bit;
    }

    fn clear(&mut self, bit: u8) {
        self.flags &= !bit;
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PrevPunct {
    #[default]
    Other,
    RParen,
    FnQualAfterRParen,
    ColonColon,
}

#[derive(Default)]
struct LineFlags {
    stmt_prefix: bool,
    prev: PrevPunct,
}

impl LineFlags {
    fn reset(&mut self, stmt_prefix: bool) {
        self.stmt_prefix = stmt_prefix;
        self.prev = PrevPunct::Other;
    }
}

struct TokenStream<'a> {
    lexer: CLexer<'a>,
    buf: VecDeque<Token>,
    eof: bool,
}

impl<'a> TokenStream<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            lexer: CLexer::new(text, LexMode::HeaderSniff),
            buf: VecDeque::with_capacity(16),
            eof: false,
        }
    }

    fn text(&self) -> &'a str {
        self.lexer.text()
    }

    fn word(&self, tok: Token) -> std::borrow::Cow<'a, str> {
        token_text(self.lexer.text(), tok.span())
    }

    fn next_tok(&mut self) -> Option<Token> {
        if let Some(tok) = self.buf.pop_front() {
            return Some(tok);
        }
        if self.eof {
            return None;
        }
        if let Ok(Some(tok)) = self.lexer.next_token() {
            Some(tok)
        } else {
            self.eof = true;
            None
        }
    }

    fn peek(&mut self, offset: usize) -> Option<Token> {
        while self.buf.len() <= offset && !self.eof {
            if let Ok(Some(tok)) = self.lexer.next_token() {
                self.buf.push_back(tok);
            } else {
                self.eof = true;
                break;
            }
        }
        self.buf.get(offset).copied()
    }
}

/// Classify an ambiguous `.h` header as [`StructureLanguage::C`] or [`StructureLanguage::Cpp`].
pub(crate) fn classify_c_or_cpp_header(source: &[u8]) -> StructureLanguage {
    classify_c_or_cpp_header_inner(source).0
}

fn classify_c_or_cpp_header_inner(source: &[u8]) -> (StructureLanguage, usize) {
    let Ok(text) = std::str::from_utf8(source) else {
        return (StructureLanguage::C, 0);
    };
    let mut stream = TokenStream::new(text);
    let mut conds = HeaderCondStack::default();
    let mut saw_cpp_in_version_guard = false;
    let mut saw_decl_outside_guard = false;

    let mut brace_stack: Vec<BraceScope> = Vec::new();
    let mut overflow_braces = 0usize;
    let mut pending_record = PendingRecord::None;
    let mut rec_stmt = RecStmtState::default();
    let mut flags = LineFlags { stmt_prefix: true, prev: PrevPunct::Other };
    let mut lookahead_work = 0usize;

    while let Some(tok) = stream.next_tok() {
        let kind = tok.kind();
        let depth = brace_stack.len().saturating_add(overflow_braces);

        match kind {
            TokenKind::PreprocError => {
                conds.mark_error();
                continue;
            }
            TokenKind::PreprocIf { cpp_guard } => {
                conds.push_if(cpp_guard, depth);
                flags.reset(true);
                continue;
            }
            TokenKind::PreprocElif { cpp_guard } => {
                conds.transition(false, cpp_guard, depth);
                flags.reset(true);
                continue;
            }
            TokenKind::PreprocElse => {
                conds.transition(true, CppGuardKind::None, depth);
                flags.reset(true);
                continue;
            }
            TokenKind::PreprocEndif => {
                conds.pop_endif();
                flags.reset(true);
                continue;
            }
            #[cfg(feature = "structure")]
            TokenKind::PreprocInclude(_)
            | TokenKind::PreprocDefineObj(_)
            | TokenKind::PreprocDefineFn(_) => continue,
            _ => {}
        }

        let inside_ver_guard = conds.skip_depth > 0
            && conds.version_guard_depth > 0
            && conds.skip_depth == conds.version_guard_depth;
        if conds.skip_depth > 0 && !inside_ver_guard {
            flags.reset(false);
            rec_stmt.clear(RecStmtState::PREV_IDENT);
            continue;
        }
        if conds.skip_depth == 0 {
            saw_decl_outside_guard = true;
        }

        let in_record_top =
            overflow_braces == 0 && matches!(brace_stack.last(), Some(BraceScope::Record { .. }));
        let in_other_brace =
            overflow_braces > 0 || matches!(brace_stack.last(), Some(BraceScope::Other));

        if tok.line_start {
            flags.stmt_prefix = true;
            // Semicolon-less macro line (`PyObject_HEAD`) inside a struct resets statement state.
            if in_record_top
                && rec_stmt.call_paren_depth == 0
                && rec_stmt.idents == 1
                && let Some((s, e)) = rec_stmt.first_ident
                && is_macro_like_header_ident(
                    token_text(stream.text(), super::ByteSpan::new(s as usize, e as usize))
                        .as_ref(),
                )
            {
                rec_stmt = RecStmtState::default();
            }
        }

        if in_record_top && rec_stmt.call_paren_depth > 0 {
            match kind {
                TokenKind::LParen => {
                    rec_stmt.call_paren_depth += 1;
                    continue;
                }
                TokenKind::RParen => {
                    rec_stmt.call_paren_depth -= 1;
                    let was_cand = rec_stmt.has(RecStmtState::CALL_CANDIDATE);
                    rec_stmt.clear(RecStmtState::CALL_CANDIDATE);
                    if rec_stmt.call_paren_depth == 0
                        && was_cand
                        && let Some(next) = stream.peek(0)
                        && looks_like_member_fn_tail(&stream, next)
                    {
                        if inside_ver_guard {
                            saw_cpp_in_version_guard = true;
                        } else {
                            return (
                                StructureLanguage::Cpp,
                                stream.lexer.extra_lookahead_bytes + lookahead_work,
                            );
                        }
                    }
                    flags.reset(false);
                    flags.prev = PrevPunct::RParen;
                    continue;
                }
                TokenKind::Semi | TokenKind::LBrace | TokenKind::RBrace => {
                    rec_stmt.call_paren_depth = 0;
                    rec_stmt.clear(RecStmtState::CALL_CANDIDATE);
                }
                _ => {
                    flags.reset(false);
                    flags.prev = if kind == TokenKind::ColonColon {
                        PrevPunct::ColonColon
                    } else {
                        PrevPunct::Other
                    };
                    continue;
                }
            }
        }

        if kind == TokenKind::Ident {
            let word = stream.word(tok);
            let w = word.as_ref();
            let mut signal_cpp = check_ident_cpp_signal(
                &mut stream,
                tok,
                w,
                &flags,
                in_record_top,
                in_other_brace,
                &mut pending_record,
                &mut lookahead_work,
            );

            if matches!(flags.prev, PrevPunct::RParen | PrevPunct::FnQualAfterRParen) {
                let next_kind = stream.peek(0).map(Token::kind);
                if (w == "noexcept"
                    && matches!(
                        next_kind,
                        Some(
                            TokenKind::Semi
                                | TokenKind::LBrace
                                | TokenKind::Eq
                                | TokenKind::LParen
                                | TokenKind::Arrow
                        ) | None
                    ))
                    || (matches!(w, "override" | "final")
                        && matches!(
                            next_kind,
                            Some(TokenKind::Semi | TokenKind::LBrace | TokenKind::Eq) | None
                        ))
                {
                    signal_cpp = true;
                }
                if !signal_cpp && matches!(w, "const" | "volatile") {
                    flags.reset(false);
                    flags.prev = PrevPunct::FnQualAfterRParen;
                    rec_stmt.clear(RecStmtState::PREV_IDENT);
                    continue;
                }
            }

            if signal_cpp {
                if inside_ver_guard {
                    saw_cpp_in_version_guard = true;
                } else {
                    return (
                        StructureLanguage::Cpp,
                        stream.lexer.extra_lookahead_bytes + lookahead_work,
                    );
                }
            }

            if in_record_top {
                if rec_stmt.idents == 0 {
                    rec_stmt.first_ident = Some((tok.start, tok.end));
                }
                rec_stmt.idents += 1;
                rec_stmt.last_ident = Some((tok.start, tok.end));
                rec_stmt.set(RecStmtState::PREV_IDENT);
            }
            let keep_prefix = flags.stmt_prefix && matches!(w, "inline" | "export");
            flags.reset(keep_prefix);
            continue;
        }

        match kind {
            TokenKind::LBrace => {
                let scope = match std::mem::replace(&mut pending_record, PendingRecord::None) {
                    PendingRecord::None => BraceScope::Other,
                    PendingRecord::Anonymous => BraceScope::Record { tag: None },
                    PendingRecord::Tagged(s, e) => BraceScope::Record { tag: Some((s, e)) },
                };
                if brace_stack.len() >= MAX_NESTING_DEPTH {
                    overflow_braces += 1;
                } else {
                    brace_stack.push(scope);
                }
                rec_stmt = RecStmtState::default();
                flags.reset(true);
            }
            TokenKind::RBrace => {
                if overflow_braces > 0 {
                    overflow_braces -= 1;
                } else {
                    brace_stack.pop();
                }
                pending_record = PendingRecord::None;
                rec_stmt = RecStmtState::default();
                flags.reset(true);
            }
            TokenKind::Semi => {
                pending_record = PendingRecord::None;
                rec_stmt = RecStmtState::default();
                flags.reset(true);
            }
            TokenKind::Tilde if in_record_top && rec_stmt.idents == 0 => {
                rec_stmt.set(RecStmtState::SAW_TILDE);
                flags.reset(false);
            }
            TokenKind::LParen if in_record_top => {
                if stream.peek(0).is_some_and(|n| n.kind() == TokenKind::Star) {
                    rec_stmt.set(RecStmtState::SAW_PAREN_STAR);
                } else if rec_stmt.has(RecStmtState::PREV_IDENT)
                    && !rec_stmt.has(RecStmtState::SAW_PAREN_STAR)
                {
                    let span_word = |sp: Option<(u32, u32)>| {
                        sp.map(|(s, e)| {
                            token_text(stream.text(), super::ByteSpan::new(s as usize, e as usize))
                        })
                    };
                    let last = span_word(rec_stmt.last_ident);
                    let first = span_word(rec_stmt.first_ident);
                    let last_s = last.as_deref().unwrap_or("");
                    if !is_c_paren_keyword_or_attr(last_s)
                        && !is_all_caps_macro(last_s)
                        && !first.as_deref().is_some_and(|f| matches!(f, "typedef" | "enum"))
                    {
                        let rec_tag = match brace_stack.last().copied() {
                            Some(BraceScope::Record { tag }) => span_word(tag),
                            _ => None,
                        };
                        let is_cand = ((rec_tag.as_deref() == Some(last_s)
                            || rec_stmt.has(RecStmtState::SAW_TILDE))
                            && rec_stmt.idents == 1)
                            || rec_stmt.idents >= 2;
                        if is_cand {
                            rec_stmt.call_paren_depth = 1;
                            rec_stmt.set(RecStmtState::CALL_CANDIDATE);
                        }
                    }
                }
                rec_stmt.clear(RecStmtState::PREV_IDENT);
                flags.reset(false);
            }
            TokenKind::RParen => {
                rec_stmt.clear(RecStmtState::PREV_IDENT);
                flags.reset(false);
                flags.prev = PrevPunct::RParen;
            }
            TokenKind::Amp | TokenKind::AmpAmp
                if matches!(flags.prev, PrevPunct::RParen | PrevPunct::FnQualAfterRParen) =>
            {
                flags.reset(false);
                flags.prev = PrevPunct::FnQualAfterRParen;
            }
            TokenKind::ColonColon => {
                flags.reset(false);
                flags.prev = PrevPunct::ColonColon;
            }
            _ => {
                if !matches!(kind, TokenKind::Star | TokenKind::Amp | TokenKind::Colon) {
                    rec_stmt.clear(RecStmtState::PREV_IDENT);
                }
                flags.reset(false);
            }
        }
    }

    let lang = if saw_cpp_in_version_guard && !saw_decl_outside_guard {
        StructureLanguage::Cpp
    } else {
        StructureLanguage::C
    };
    (lang, stream.lexer.extra_lookahead_bytes + lookahead_work)
}

#[allow(clippy::too_many_arguments)]
fn check_ident_cpp_signal(
    stream: &mut TokenStream<'_>,
    tok: Token,
    w: &str,
    flags: &LineFlags,
    in_record_top: bool,
    in_other_brace: bool,
    pending_record: &mut PendingRecord,
    work: &mut usize,
) -> bool {
    match w {
        "consteval" | "constinit" => true,
        "extern" => stream.peek(0).is_some_and(|n| {
            n.kind() == TokenKind::StringLit && stream.word(n).as_ref() == "\"C++\""
        }),
        "static_cast" | "reinterpret_cast" | "dynamic_cast" | "const_cast" => {
            stream.peek(0).is_some_and(|n| n.kind() == TokenKind::LAngle)
        }
        "std" => stream.peek(0).is_some_and(|n| n.kind() == TokenKind::ColonColon),
        "template" => {
            flags.stmt_prefix && stream.peek(0).is_some_and(|n| n.kind() == TokenKind::LAngle)
        }
        "enum" => {
            stream.peek(0).is_some_and(|t1| {
                t1.kind() == TokenKind::Ident
                    && matches!(stream.word(t1).as_ref(), "class" | "struct")
            }) && stream.peek(1).is_some_and(|t2| t2.kind() == TokenKind::Ident)
                && stream.peek(2).is_some_and(|t3| {
                    matches!(t3.kind(), TokenKind::LBrace | TokenKind::Colon | TokenKind::Semi)
                })
        }
        "using" => {
            flags.stmt_prefix
                && stream.peek(0).is_some_and(|t1| {
                    t1.kind() == TokenKind::Ident
                        && (stream.word(t1).as_ref() == "namespace"
                            || stream.peek(1).is_some_and(|t2| t2.kind() == TokenKind::Eq))
                })
        }
        "concept" => {
            flags.stmt_prefix
                && stream.peek(0).is_some_and(|t1| t1.kind() == TokenKind::Ident)
                && stream.peek(1).is_some_and(|t2| t2.kind() == TokenKind::Eq)
        }
        "namespace" => {
            flags.stmt_prefix
                && stream.peek(0).is_some_and(|t1| {
                    matches!(
                        t1.kind(),
                        TokenKind::LBrace | TokenKind::Ident | TokenKind::ColonColon
                    )
                })
        }
        "class" => flags.stmt_prefix && looks_like_cpp_class_decl(stream, work),
        "struct" | "union" => match inspect_record_head(stream, work) {
            RecordHead::CppSignal => true,
            RecordHead::OpensBody(Some((s, e))) => {
                *pending_record = PendingRecord::Tagged(s, e);
                false
            }
            RecordHead::OpensBody(None) => {
                *pending_record = PendingRecord::Anonymous;
                false
            }
            RecordHead::Other => false,
        },
        "operator" => {
            !in_other_brace
                && looks_like_cpp_operator_decl(
                    stream,
                    in_record_top || flags.prev == PrevPunct::ColonColon,
                    work,
                )
        }
        "public" | "private" | "protected" => {
            tok.line_start
                && in_record_top
                && stream.peek(0).is_some_and(|n| n.kind() == TokenKind::Colon)
        }
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecordHead {
    CppSignal,
    OpensBody(Option<(u32, u32)>),
    Other,
}

fn skip_bounded_parens(stream: &mut TokenStream<'_>, mut off: usize, work: &mut usize) -> usize {
    let mut depth = 1usize;
    while off < MAX_LOOKAHEAD_TOKENS && depth > 0 {
        let Some(t) = stream.peek(off) else {
            return off;
        };
        *work += 1;
        match t.kind() {
            TokenKind::LParen => depth += 1,
            TokenKind::RParen => depth -= 1,
            TokenKind::Semi | TokenKind::LBrace | TokenKind::RBrace => return off,
            _ => {}
        }
        off += 1;
    }
    off
}

fn skip_bounded_attrs(stream: &mut TokenStream<'_>, mut off: usize, work: &mut usize) -> usize {
    while off < MAX_LOOKAHEAD_TOKENS {
        let Some(t0) = stream.peek(off) else {
            break;
        };
        *work += 1;
        if t0.kind() == TokenKind::LBracket
            && stream.peek(off + 1).is_some_and(|t1| t1.kind() == TokenKind::LBracket)
        {
            off += 2;
            let mut depth = 0usize;
            while off < MAX_LOOKAHEAD_TOKENS {
                let Some(t) = stream.peek(off) else {
                    return off;
                };
                *work += 1;
                match t.kind() {
                    TokenKind::LBracket => depth += 1,
                    TokenKind::RBracket if depth > 0 => depth -= 1,
                    TokenKind::RBracket
                        if stream
                            .peek(off + 1)
                            .is_some_and(|n| n.kind() == TokenKind::RBracket) =>
                    {
                        off += 2;
                        break;
                    }
                    TokenKind::Semi | TokenKind::LBrace | TokenKind::RBrace => return off,
                    _ => {}
                }
                off += 1;
            }
            continue;
        }
        if t0.kind() == TokenKind::Ident
            && matches!(
                stream.word(t0).as_ref(),
                "__attribute__" | "__attribute" | "__declspec" | "alignas" | "_Alignas"
            )
            && stream.peek(off + 1).is_some_and(|t1| t1.kind() == TokenKind::LParen)
        {
            off = skip_bounded_parens(stream, off + 2, work);
            continue;
        }
        break;
    }
    off
}

fn looks_like_cpp_class_decl(stream: &mut TokenStream<'_>, work: &mut usize) -> bool {
    let mut off = skip_bounded_attrs(stream, 0, work);
    if !stream.peek(off).is_some_and(|t| t.kind() == TokenKind::Ident) {
        return false;
    }
    *work += 1;
    off += 1;
    if stream.peek(off).is_some_and(|t| t.kind() == TokenKind::LParen) {
        off = skip_bounded_parens(stream, off + 1, work);
        if !stream.peek(off).is_some_and(|t| t.kind() == TokenKind::Ident) {
            return false;
        }
        off += 1;
    }
    let Some(next) = stream.peek(off) else {
        return false;
    };
    *work += 1;
    match next.kind() {
        TokenKind::LBrace | TokenKind::Colon | TokenKind::Semi => true,
        TokenKind::Ident if stream.word(next).as_ref() == "final" => stream
            .peek(off + 1)
            .is_some_and(|t| matches!(t.kind(), TokenKind::LBrace | TokenKind::Colon)),
        TokenKind::Ident => stream.peek(off + 1).is_some_and(|t| {
            matches!(t.kind(), TokenKind::LBrace | TokenKind::Colon | TokenKind::Semi)
                || (t.kind() == TokenKind::Ident && stream.word(t).as_ref() == "final")
        }),
        _ => false,
    }
}

fn inspect_record_head(stream: &mut TokenStream<'_>, work: &mut usize) -> RecordHead {
    let mut off = skip_bounded_attrs(stream, 0, work);
    let Some(t0) = stream.peek(off) else {
        return RecordHead::Other;
    };
    *work += 1;
    if t0.kind() == TokenKind::LBrace {
        return RecordHead::OpensBody(None);
    }
    if t0.kind() != TokenKind::Ident {
        return RecordHead::Other;
    }
    let mut tag = (t0.start, t0.end);
    off += 1;

    if let Some(t1) = stream.peek(off)
        && t1.kind() == TokenKind::Ident
        && stream.word(t1).as_ref() != "final"
        && stream
            .peek(off + 1)
            .is_some_and(|t2| matches!(t2.kind(), TokenKind::LBrace | TokenKind::Colon))
    {
        tag = (t1.start, t1.end);
        off += 1;
    }

    if let Some(tf) = stream.peek(off)
        && tf.kind() == TokenKind::Ident
        && stream.word(tf).as_ref() == "final"
        && stream
            .peek(off + 1)
            .is_some_and(|t2| matches!(t2.kind(), TokenKind::LBrace | TokenKind::Colon))
    {
        return RecordHead::CppSignal;
    }

    let Some(after) = stream.peek(off) else {
        return RecordHead::Other;
    };
    *work += 1;
    match after.kind() {
        TokenKind::LBrace => RecordHead::OpensBody(Some(tag)),
        TokenKind::Colon => {
            if stream
                .peek(off + 1)
                .is_some_and(|b| matches!(b.kind(), TokenKind::Ident | TokenKind::ColonColon))
            {
                RecordHead::CppSignal
            } else {
                RecordHead::Other
            }
        }
        _ => RecordHead::Other,
    }
}

fn scan_for_lparen(stream: &mut TokenStream<'_>, stop_on_eq: bool, work: &mut usize) -> bool {
    for off in 1..MAX_LOOKAHEAD_TOKENS {
        let Some(t) = stream.peek(off) else {
            return false;
        };
        *work += 1;
        match t.kind() {
            TokenKind::LParen => return true,
            TokenKind::Semi | TokenKind::LBrace | TokenKind::RBrace => return false,
            TokenKind::Eq if stop_on_eq => return false,
            _ => {}
        }
    }
    false
}

fn looks_like_cpp_operator_decl(
    stream: &mut TokenStream<'_>,
    allow_conversion: bool,
    work: &mut usize,
) -> bool {
    let Some(t0) = stream.peek(0) else {
        return false;
    };
    *work += 1;
    match t0.kind() {
        TokenKind::Op
        | TokenKind::Eq
        | TokenKind::LAngle
        | TokenKind::RAngle
        | TokenKind::LShift
        | TokenKind::RShift
        | TokenKind::Spaceship
        | TokenKind::Le
        | TokenKind::Ge
        | TokenKind::Arrow
        | TokenKind::Bang
        | TokenKind::Tilde
        | TokenKind::Amp
        | TokenKind::AmpAmp
        | TokenKind::Star
        | TokenKind::Comma => scan_for_lparen(stream, false, work),
        TokenKind::LParen => {
            stream.peek(1).is_some_and(|t1| t1.kind() == TokenKind::RParen)
                && stream.peek(2).is_some_and(|t2| t2.kind() == TokenKind::LParen)
        }
        TokenKind::LBracket => {
            stream.peek(1).is_some_and(|t1| t1.kind() == TokenKind::RBracket)
                && stream.peek(2).is_some_and(|t2| t2.kind() == TokenKind::LParen)
        }
        TokenKind::StringLit => {
            stream.peek(1).is_some_and(|t1| t1.kind() == TokenKind::Ident)
                && stream.peek(2).is_some_and(|t2| t2.kind() == TokenKind::LParen)
        }
        TokenKind::Ident => {
            if matches!(stream.word(t0).as_ref(), "new" | "delete" | "co_await") {
                scan_for_lparen(stream, false, work)
            } else {
                allow_conversion && scan_for_lparen(stream, true, work)
            }
        }
        TokenKind::ColonColon if allow_conversion => scan_for_lparen(stream, true, work),
        _ => false,
    }
}

fn looks_like_member_fn_tail(stream: &TokenStream<'_>, tok: Token) -> bool {
    match tok.kind() {
        TokenKind::Semi
        | TokenKind::LBrace
        | TokenKind::Arrow
        | TokenKind::Colon
        | TokenKind::Eq
        | TokenKind::Amp
        | TokenKind::AmpAmp => true,
        TokenKind::Ident => matches!(
            stream.word(tok).as_ref(),
            "const" | "volatile" | "noexcept" | "override" | "final" | "requires" | "throw"
        ),
        _ => false,
    }
}

fn is_c_paren_keyword_or_attr(word: &str) -> bool {
    matches!(
        word,
        "__attribute__"
            | "__attribute"
            | "__declspec"
            | "alignas"
            | "_Alignas"
            | "_Atomic"
            | "sizeof"
            | "typeof"
            | "__typeof__"
            | "static_assert"
            | "_Static_assert"
            | "decltype"
            | "void"
            | "int"
            | "char"
            | "short"
            | "long"
            | "unsigned"
            | "signed"
            | "float"
            | "double"
            | "bool"
            | "_Bool"
            | "const"
            | "volatile"
    )
}

fn is_all_caps_macro(word: &str) -> bool {
    word.len() >= 2
        && word.bytes().any(|b| b.is_ascii_uppercase())
        && !word.bytes().any(|b| b.is_ascii_lowercase())
}

fn is_macro_like_header_ident(word: &str) -> bool {
    is_all_caps_macro(word) || word.rsplit_once('_').is_some_and(|(_, s)| is_all_caps_macro(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c23_shared_keywords_and_c_identifiers_stay_c() {
        assert_eq!(
            classify_c_or_cpp_header(b"constexpr int LIMIT = 3;\nconst void *p = nullptr;\n"),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(b"int noexcept(void);\nint foo(void);\n"),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(b"enum class { A = 1, B = 2 };\n"),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"static inline int f(int template) { return template < 10; }\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(b"int operator(void);\nint x;\n"),
            StructureLanguage::C
        );
    }

    #[test]
    fn cpp_struct_bases_member_fns_dtors_and_operators_classify_cpp() {
        assert_eq!(
            classify_c_or_cpp_header(b"struct B {};\nstruct D : B { int x; };\n"),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(b"struct S final { int x; };\n"),
            StructureLanguage::Cpp
        );
        assert_eq!(classify_c_or_cpp_header(b"struct S { void f(); };\n"), StructureLanguage::Cpp);
        assert_eq!(classify_c_or_cpp_header(b"struct S { ~S(); };\n"), StructureLanguage::Cpp);
        assert_eq!(classify_c_or_cpp_header(b"struct S { S(int x); };\n"), StructureLanguage::Cpp);
        assert_eq!(
            classify_c_or_cpp_header(b"struct S { bool operator==(const S&) const; };\n"),
            StructureLanguage::Cpp
        );
        assert_eq!(classify_c_or_cpp_header(b"void f() noexcept;\n"), StructureLanguage::Cpp);
        assert_eq!(
            classify_c_or_cpp_header(b"enum class Color : int { Red };\n"),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(b"extern \"C++\" { int cpp_linkage_fn(int x); }\n"),
            StructureLanguage::Cpp
        );
    }

    #[test]
    fn c_struct_with_fn_pointer_fields_and_macros_stays_c() {
        let src = br"
struct ops {
    PyObject_HEAD
    MyMacro(int, x);
    _Py_ALIGNED_DEF(8, uintptr_t) ob_tid;
    int (*cb)(int x, void *ctx);
    unsigned int (__attribute__((cdecl)) *cc_cb)(int);
    void (*const fn)(void);
    int flags __attribute__((aligned(8)));
    unsigned bits : 3;
};
";
        assert_eq!(classify_c_or_cpp_header(src), StructureLanguage::C);
    }

    #[test]
    fn c_split_ifdef_operator_goto_and_elif_one_stay_c() {
        assert_eq!(
            classify_c_or_cpp_header(
                b"#ifdef _WIN32\nstruct Foo {\n#else\nstruct Foo {\n#endif\n int a;\n};\nint top_level_c_fn(int x);\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"static inline int eval(int operator, int x) { return operator + (x * 2); }\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(b"typedef int operator;\noperator add_vals(int a, int b);\n"),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"static inline void f(int x) { if (x) goto private;\nprivate:\n return; }\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#if 0\nint a(void);\n#elif 1\nint live_c(void);\n#else\nnamespace dead_cpp { class X {}; }\n#endif\n"
            ),
            StructureLanguage::C
        );
    }

    #[test]
    fn cplusplus_error_version_and_compound_boolean_guards_classify_accurately() {
        assert_eq!(
            classify_c_or_cpp_header(
                b"#ifndef __cplusplus\n#error \"C++ required\"\n#else\nnamespace foo { class Bar { public: void run(); }; }\n#endif\n"
            ),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#if !defined(__cplusplus) || __cplusplus < 201703L\n#error \"C++17 required\"\n#else\nnamespace foo { class Bar {}; }\n#endif\n"
            ),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#if __cplusplus >= 201703L\nnamespace modern { class Widget {}; }\n#endif\n"
            ),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"int c_api(void);\n#if __cplusplus >= 201703L\nnamespace modern { class Widget {}; }\n#endif\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#if defined(ENABLE_CPP_API) || defined(__cplusplus)\nnamespace helper { class Widget { public: void run(); }; }\n#endif\nint after(void);\n"
            ),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#if !defined(USE_CPP) && !defined(__cplusplus)\nint c_api(void);\n#else\nnamespace cpp_api { class Widget { public: void run(); }; }\n#endif\nint after(void);\n"
            ),
            StructureLanguage::Cpp
        );
    }

    #[test]
    fn guards_directives_if_zero_and_crlf_strings_behave_accurately() {
        assert_eq!(
            classify_c_or_cpp_header(b"#if 0\nnamespace dead {}\n#endif\nint live(void);\n"),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#ifndef __cplusplus\ntypedef int b;\n#else\nnamespace compat { void g(); }\n#endif\nint live(void);\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(b"#define OPEN \"/*\"\nnamespace real { class X {}; }\n"),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(b"const char *s = \"hello\\\r\nnamespace foo;\";\n"),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#define R \"p\"\nconst char *s = R\"(abc\";\nnamespace real {}\n"
            ),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(b"struct S { void f(int /* ) ; */ x); };\n"),
            StructureLanguage::Cpp
        );
    }

    #[test]
    fn repeated_unclosed_class_attributes_and_directives_stay_strictly_linear() {
        let small = "class [[\n".repeat(256);
        let large = "class [[\n".repeat(2048);
        let (lang_small, work_small) = classify_c_or_cpp_header_inner(small.as_bytes());
        let (lang_large, work_large) = classify_c_or_cpp_header_inner(large.as_bytes());
        assert_eq!(lang_small, StructureLanguage::C);
        assert_eq!(lang_large, StructureLanguage::C);
        assert!(work_large <= work_small.max(1) * 10 + 64);

        let dir_sq = format!("#define X {}\nint ok(void);\n", "\\'".repeat(16_384));
        assert_eq!(classify_c_or_cpp_header(dir_sq.as_bytes()), StructureLanguage::C);

        let deep_braces = "{".repeat(65_536);
        assert_eq!(classify_c_or_cpp_header(deep_braces.as_bytes()), StructureLanguage::C);
        let giant_str =
            format!("struct S {{ {} \"{}\" }};\n", "a(".repeat(120), "x".repeat(65_536));
        assert_eq!(classify_c_or_cpp_header(giant_str.as_bytes()), StructureLanguage::C);
    }
}
