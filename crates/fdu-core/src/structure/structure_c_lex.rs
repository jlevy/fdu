//! Shared zero-dependency C and C++ preprocessor-aware lexer.
//!
//! Compiled unconditionally (outside `cfg(feature = "structure")`) so both the built-in
//! `fdu-c-cpp` extractor and the `.h` C-vs-C++ header disambiguator share one lexical and
//! preprocessor state machine—eliminating drift on `#if 0`, `#elifdef`/`#elifndef`,
//! `__cplusplus` boolean guards, line splices, comments, raw strings, and directive quotes.
//!
//! Every emitted [`Token`] is packed into exactly 16 bytes with `u32` byte offsets in the
//! original UTF-8 buffer, guaranteeing strictly linear O(N) byte scanning and bounded memory.

use std::borrow::Cow;

use super::{ByteSpan, FileOutcome};

/// Maximum scope, delimiter, or preprocessor conditional nesting depth admitted before capping.
pub(crate) const MAX_NESTING_DEPTH: usize = 256;

/// Classification of a preprocessor conditional expression with respect to `__cplusplus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum CppGuardKind {
    /// Unrelated to `__cplusplus` or weakened by boolean operators (`||` / `&&` / negated group).
    None = 0,
    /// Unconditional C++ guard (`#ifdef __cplusplus`, `#if defined(__cplusplus)`, `#if __cplusplus`).
    Positive = 1,
    /// C++ standard-version guard (`#if __cplusplus >= 201703L`, `#if __cplusplus > ...`).
    /// Skipped in C mode; treated as C++ in `.h` sniffing when no C declarations exist outside it.
    PositiveVersion = 2,
    /// Unconditional non-C++ guard (`#ifndef __cplusplus`, `#if !defined(__cplusplus)`, `#if !__cplusplus`).
    Negative = 3,
}

impl CppGuardKind {
    const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Positive,
            2 => Self::PositiveVersion,
            3 => Self::Negative,
            _ => Self::None,
        }
    }

    #[cfg(feature = "structure")]
    pub(crate) const fn is_positive(self) -> bool {
        matches!(self, Self::Positive | Self::PositiveVersion)
    }
}

/// Compact 1-byte discriminant stored inside [`Token`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum TokenTag {
    Ident,
    Number,
    StringLit,
    CharLit,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    LAngle,
    RAngle,
    LShift,
    RShift,
    Spaceship,
    Le,
    Ge,
    ColonColon,
    Arrow,
    Ellipsis,
    Colon,
    Semi,
    Comma,
    Eq,
    Star,
    Amp,
    AmpAmp,
    Tilde,
    Bang,
    Dot,
    Question,
    Op,
    #[cfg(feature = "structure")]
    PreprocInclude,
    #[cfg(feature = "structure")]
    PreprocDefineObj,
    #[cfg(feature = "structure")]
    PreprocDefineFn,
    PreprocIf,
    PreprocElif,
    PreprocElse,
    PreprocEndif,
    PreprocError,
}

/// Expanded token kind decoded on the fly from a 16-byte [`Token`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Ident,
    Number,
    StringLit,
    CharLit,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    LAngle,
    RAngle,
    LShift,
    RShift,
    Spaceship,
    Le,
    Ge,
    ColonColon,
    Arrow,
    Ellipsis,
    Colon,
    Semi,
    Comma,
    Eq,
    Star,
    Amp,
    AmpAmp,
    Tilde,
    Bang,
    Dot,
    Question,
    Op,
    #[cfg(feature = "structure")]
    PreprocInclude(u32),
    #[cfg(feature = "structure")]
    PreprocDefineObj(u32),
    #[cfg(feature = "structure")]
    PreprocDefineFn(u32),
    PreprocIf {
        cpp_guard: CppGuardKind,
    },
    PreprocElif {
        cpp_guard: CppGuardKind,
    },
    PreprocElse,
    PreprocEndif,
    PreprocError,
}

impl TokenKind {
    #[cfg(feature = "structure")]
    pub(crate) const fn is_preproc_cond(self) -> bool {
        matches!(
            self,
            Self::PreprocIf { .. }
                | Self::PreprocElif { .. }
                | Self::PreprocElse
                | Self::PreprocEndif
        )
    }

    #[cfg(feature = "structure")]
    pub(crate) const fn is_preproc_item(self) -> bool {
        matches!(
            self,
            Self::PreprocInclude(_) | Self::PreprocDefineObj(_) | Self::PreprocDefineFn(_)
        )
    }

    #[cfg(feature = "structure")]
    pub(crate) const fn is_preproc(self) -> bool {
        self.is_preproc_cond() || self.is_preproc_item() || matches!(self, Self::PreprocError)
    }
}

/// Compact 16-byte token carrying exact `u32` offsets in the original UTF-8 buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Token {
    pub(crate) start: u32,
    pub(crate) end: u32,
    payload: u32,
    tag: TokenTag,
    pub(crate) line_start: bool,
}

const _: () = assert!(std::mem::size_of::<Token>() == 16);

impl Token {
    const fn new(tag: TokenTag, payload: u32, start: usize, end: usize, line_start: bool) -> Self {
        #[allow(clippy::cast_possible_truncation)]
        Self { start: start as u32, end: end as u32, payload, tag, line_start }
    }

    pub(crate) const fn span(self) -> ByteSpan {
        ByteSpan::new(self.start as usize, self.end as usize)
    }

    pub(crate) const fn kind(self) -> TokenKind {
        match self.tag {
            TokenTag::Ident => TokenKind::Ident,
            TokenTag::Number => TokenKind::Number,
            TokenTag::StringLit => TokenKind::StringLit,
            TokenTag::CharLit => TokenKind::CharLit,
            TokenTag::LParen => TokenKind::LParen,
            TokenTag::RParen => TokenKind::RParen,
            TokenTag::LBracket => TokenKind::LBracket,
            TokenTag::RBracket => TokenKind::RBracket,
            TokenTag::LBrace => TokenKind::LBrace,
            TokenTag::RBrace => TokenKind::RBrace,
            TokenTag::LAngle => TokenKind::LAngle,
            TokenTag::RAngle => TokenKind::RAngle,
            TokenTag::LShift => TokenKind::LShift,
            TokenTag::RShift => TokenKind::RShift,
            TokenTag::Spaceship => TokenKind::Spaceship,
            TokenTag::Le => TokenKind::Le,
            TokenTag::Ge => TokenKind::Ge,
            TokenTag::ColonColon => TokenKind::ColonColon,
            TokenTag::Arrow => TokenKind::Arrow,
            TokenTag::Ellipsis => TokenKind::Ellipsis,
            TokenTag::Colon => TokenKind::Colon,
            TokenTag::Semi => TokenKind::Semi,
            TokenTag::Comma => TokenKind::Comma,
            TokenTag::Eq => TokenKind::Eq,
            TokenTag::Star => TokenKind::Star,
            TokenTag::Amp => TokenKind::Amp,
            TokenTag::AmpAmp => TokenKind::AmpAmp,
            TokenTag::Tilde => TokenKind::Tilde,
            TokenTag::Bang => TokenKind::Bang,
            TokenTag::Dot => TokenKind::Dot,
            TokenTag::Question => TokenKind::Question,
            TokenTag::Op => TokenKind::Op,
            #[cfg(feature = "structure")]
            TokenTag::PreprocInclude => TokenKind::PreprocInclude(self.payload),
            #[cfg(feature = "structure")]
            TokenTag::PreprocDefineObj => TokenKind::PreprocDefineObj(self.payload),
            #[cfg(feature = "structure")]
            TokenTag::PreprocDefineFn => TokenKind::PreprocDefineFn(self.payload),
            TokenTag::PreprocIf => {
                TokenKind::PreprocIf { cpp_guard: CppGuardKind::from_u32(self.payload) }
            }
            TokenTag::PreprocElif => {
                TokenKind::PreprocElif { cpp_guard: CppGuardKind::from_u32(self.payload) }
            }
            TokenTag::PreprocElse => TokenKind::PreprocElse,
            TokenTag::PreprocEndif => TokenKind::PreprocEndif,
            TokenTag::PreprocError => TokenKind::PreprocError,
        }
    }
}

/// Complete lexed output consumed by the C/C++ declaration parser.
#[cfg(feature = "structure")]
pub(crate) struct Lexed {
    pub(crate) tokens: Vec<Token>,
    pub(crate) includes: Vec<String>,
    pub(crate) define_name_spans: Vec<(u32, u32)>,
}

/// Lexer strictness mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LexMode {
    /// Strict extraction mode: fail closed on unterminated comments/strings/raw strings,
    /// conditional nesting beyond `MAX_NESTING_DEPTH`, and unclosed `#if` at EOF.
    #[cfg(feature = "structure")]
    Strict { is_cpp: bool },
    /// Lenient `.h` dialect sniffing mode: bounded raw-string lookahead, never allocates
    /// includes or `#define` spans, emits `PreprocError`, and never fails on malformed literals.
    HeaderSniff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LexCondFrame {
    /// Normal conditional whose `#if`/`#elif`/`#else`/`#endif` are emitted into tokens.
    Normal,
    /// Inside a suppressed `#if 0` / `#if (0)` arm; no `PreprocIf` was emitted.
    IfZeroSkipping,
    /// Inside a live `#else` or unconditionally-true `#elif 1` arm of `#if 0`; tokens are emitted,
    /// the matching `#endif` is NOT emitted, and any later `#elif`/`#else` enters [`Self::IfZeroDone`].
    IfZeroActive,
    /// Remaining dead arms after [`Self::IfZeroActive`] until matching `#endif`.
    IfZeroDone,
    /// Any nested `#if`/`#ifdef`/`#ifndef` inside an already-skipped arm.
    NestedSkipped,
}

impl LexCondFrame {
    const fn is_skipping(self) -> bool {
        matches!(self, Self::IfZeroSkipping | Self::IfZeroDone | Self::NestedSkipped)
    }
}

pub(crate) fn is_c_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$' || b >= 0x80
}

pub(crate) fn is_c_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
}

/// Return the un-spliced text of a token span without allocating in the common case.
pub(crate) fn token_text(text: &str, span: ByteSpan) -> Cow<'_, str> {
    let slice = text.get(span.start..span.end).unwrap_or("");
    if !slice.contains('\\') {
        return Cow::Borrowed(slice);
    }
    let bytes = slice.as_bytes();
    let mut out = String::with_capacity(slice.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            if bytes.get(i + 1) == Some(&b'\n') {
                i += 2;
                continue;
            }
            if bytes.get(i + 1) == Some(&b'\r') && bytes.get(i + 2) == Some(&b'\n') {
                i += 3;
                continue;
            }
        }
        let ch = slice[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    Cow::Owned(out)
}

pub(crate) fn skip_line_splice(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i] == b'\\' {
        if bytes.get(i + 1) == Some(&b'\n') {
            i += 2;
        } else if bytes.get(i + 1) == Some(&b'\r') && bytes.get(i + 2) == Some(&b'\n') {
            i += 3;
        } else {
            break;
        }
    }
    i
}

/// Pull-based C/C++ preprocessor-aware lexer shared by `.h` sniffing and full extraction.
pub(crate) struct CLexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    at_line_start: bool,
    mode: LexMode,
    cond_stack: Vec<LexCondFrame>,
    cond_overflow: usize,
    raw_scan_budget: usize,
    pub(crate) extra_lookahead_bytes: usize,
    #[cfg(feature = "structure")]
    includes: Vec<String>,
    #[cfg(feature = "structure")]
    define_name_spans: Vec<(u32, u32)>,
}

impl<'a> CLexer<'a> {
    pub(crate) fn new(text: &'a str, mode: LexMode) -> Self {
        let bytes = text.as_bytes();
        let pos = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
        Self {
            text,
            bytes,
            pos,
            at_line_start: true,
            mode,
            cond_stack: Vec::new(),
            cond_overflow: 0,
            raw_scan_budget: bytes.len(),
            extra_lookahead_bytes: 0,
            #[cfg(feature = "structure")]
            includes: Vec::new(),
            #[cfg(feature = "structure")]
            define_name_spans: Vec::new(),
        }
    }

    pub(crate) fn text(&self) -> &'a str {
        self.text
    }

    const fn is_strict(&self) -> bool {
        #[cfg(feature = "structure")]
        {
            matches!(self.mode, LexMode::Strict { .. })
        }
        #[cfg(not(feature = "structure"))]
        {
            let _ = self.mode;
            false
        }
    }

    const fn allow_raw_strings(&self) -> bool {
        match self.mode {
            #[cfg(feature = "structure")]
            LexMode::Strict { is_cpp } => is_cpp,
            LexMode::HeaderSniff => true,
        }
    }

    fn is_skipping(&self) -> bool {
        self.cond_stack.last().is_some_and(|f| f.is_skipping())
    }

    /// Pull the next non-skipped token from the source buffer.
    pub(crate) fn next_token(&mut self) -> Result<Option<Token>, FileOutcome> {
        let len = self.bytes.len();
        while self.pos < len {
            let b = self.bytes[self.pos];
            if b == b'\n' || b == b'\r' {
                self.pos +=
                    1 + usize::from(b == b'\r' && self.bytes.get(self.pos + 1) == Some(&b'\n'));
                self.at_line_start = true;
                continue;
            }
            if b == b' ' || b == b'\t' || b == 0x0C || b == 0x0B {
                self.pos += 1;
                continue;
            }
            if b == b'\\' {
                let spliced = skip_line_splice(self.bytes, self.pos);
                if spliced > self.pos {
                    self.pos = spliced;
                    continue;
                }
            }
            // Comments (tracked even inside `#if 0` so `/* #endif */` cannot terminate `#if 0`).
            if b == b'/' {
                let next = skip_line_splice(self.bytes, self.pos + 1);
                if self.bytes.get(next) == Some(&b'/') {
                    self.pos = lex_line_comment(self.bytes, next + 1);
                    continue;
                }
                if self.bytes.get(next) == Some(&b'*') {
                    self.pos = lex_block_comment(self.bytes, next + 1, self.is_strict())?;
                    continue;
                }
            }

            // Preprocessor directive at start of physical line.
            if self.at_line_start && b == b'#' {
                let dir_start = self.pos;
                let (dir_end, consumed_nl) =
                    lex_logical_directive(self.bytes, dir_start + 1, self.is_strict())?;
                self.pos = consumed_nl;
                self.at_line_start = true;
                if let Some(tok) = self.handle_directive(dir_start, dir_end)? {
                    return Ok(Some(tok));
                }
                continue;
            }

            let line_start = self.at_line_start;
            self.at_line_start = false;

            // Inside `#if 0`, skip normal tokens cleanly while tolerating prose apostrophes.
            if self.is_skipping() {
                if self.allow_raw_strings()
                    && let Some(after_raw) = self.try_lex_raw_string(self.pos)?
                {
                    self.pos = after_raw;
                } else if b == b'"' || b == b'\'' {
                    self.pos = lex_quoted_lenient(self.bytes, self.pos + 1, b);
                } else {
                    self.pos += 1;
                }
                continue;
            }

            // C++11 raw string literal (`R"delim(...)delim"`, `u8R"..."`, `LR"..."`, `uR"..."`, `UR"..."`).
            if self.allow_raw_strings()
                && let Some(end) = self.try_lex_raw_string(self.pos)?
            {
                let start = self.pos;
                self.pos = end;
                return Ok(Some(Token::new(TokenTag::StringLit, 0, start, end, line_start)));
            }

            // String literal.
            if b == b'"' {
                let start = self.pos;
                let end = if self.is_strict() {
                    lex_quoted_strict(self.bytes, start + 1, b'"')?
                } else {
                    lex_quoted_lenient(self.bytes, start + 1, b'"')
                };
                self.pos = end;
                return Ok(Some(Token::new(TokenTag::StringLit, 0, start, end, line_start)));
            }

            // Char literal.
            if b == b'\'' {
                let start = self.pos;
                let end = if self.is_strict() {
                    lex_quoted_strict(self.bytes, start + 1, b'\'')?
                } else {
                    lex_quoted_lenient(self.bytes, start + 1, b'\'')
                };
                self.pos = end;
                return Ok(Some(Token::new(TokenTag::CharLit, 0, start, end, line_start)));
            }

            // Numeric literal (including `.5` and C++14 `1'000'000` digit separators).
            if b.is_ascii_digit()
                || (b == b'.' && self.bytes.get(self.pos + 1).is_some_and(u8::is_ascii_digit))
            {
                let start = self.pos;
                let end = lex_number(self.bytes, start);
                self.pos = end;
                return Ok(Some(Token::new(TokenTag::Number, 0, start, end, line_start)));
            }

            // Identifier (or prefixed string/char literal like `L"..."`, `u8'x'`).
            if is_c_ident_start(b) {
                let start = self.pos;
                let ident_end = advance_ident(self.bytes, start);
                let ident_slice = &self.bytes[start..ident_end];
                if matches!(ident_slice, b"L" | b"u" | b"U" | b"u8")
                    && let Some(&q @ (b'"' | b'\'')) = self.bytes.get(ident_end)
                {
                    let end = if self.is_strict() {
                        lex_quoted_strict(self.bytes, ident_end + 1, q)?
                    } else {
                        lex_quoted_lenient(self.bytes, ident_end + 1, q)
                    };
                    self.pos = end;
                    let tag = if q == b'"' { TokenTag::StringLit } else { TokenTag::CharLit };
                    return Ok(Some(Token::new(tag, 0, start, end, line_start)));
                }
                self.pos = ident_end;
                return Ok(Some(Token::new(TokenTag::Ident, 0, start, ident_end, line_start)));
            }

            // Multi-character and single-character operators and delimiters.
            let start = self.pos;
            let (tag, end) = lex_punct(self.bytes, start);
            self.pos = end;
            return Ok(Some(Token::new(tag, 0, start, end, line_start)));
        }

        if self.is_strict() && (!self.cond_stack.is_empty() || self.cond_overflow > 0) {
            return Err(FileOutcome::ParseError(
                "unterminated preprocessor conditional at end of file".to_owned(),
            ));
        }

        Ok(None)
    }

    fn push_cond(&mut self, frame: LexCondFrame) -> Result<(), FileOutcome> {
        if self.cond_stack.len() >= MAX_NESTING_DEPTH {
            if self.is_strict() {
                return Err(FileOutcome::Capped(format!(
                    "source exceeded maximum C/C++ preprocessor conditional depth ({MAX_NESTING_DEPTH})"
                )));
            }
            self.cond_overflow += 1;
            return Ok(());
        }
        self.cond_stack.push(frame);
        Ok(())
    }

    fn pop_cond(&mut self) -> Option<LexCondFrame> {
        if self.cond_overflow > 0 {
            self.cond_overflow -= 1;
            return None;
        }
        self.cond_stack.pop()
    }

    fn handle_directive(
        &mut self,
        dir_start: usize,
        dir_end: usize,
    ) -> Result<Option<Token>, FileOutcome> {
        let dir_body = &self.text[dir_start + 1..dir_end];
        let bytes = dir_body.as_bytes();
        let kw_start = skip_dir_ws(bytes, 0);
        if kw_start >= bytes.len() || !is_c_ident_start(bytes[kw_start]) {
            return Ok(None);
        }
        let kw_end = advance_ident(bytes, kw_start);
        let kw = token_text(dir_body, ByteSpan::new(kw_start, kw_end));
        let rest_pos = skip_dir_ws(bytes, kw_end);
        let rest = &dir_body[rest_pos..];

        // Maintain balanced conditional frame stack so suppressed `#if 0` blocks never emit
        // unmatched `PreprocElse` / `PreprocElif` / `PreprocEndif` tokens, while symbolic
        // `#elif <expr>` / `#elifdef` / `#elifndef` after `#if 0` transition cleanly to `Normal`.
        if self.is_skipping() {
            match kw.as_ref() {
                "if" | "ifdef" | "ifndef" => self.push_cond(LexCondFrame::NestedSkipped)?,
                "endif" => {
                    self.pop_cond();
                }
                "else" => {
                    if self.cond_overflow == 0
                        && let Some(top) = self.cond_stack.last_mut()
                        && *top == LexCondFrame::IfZeroSkipping
                    {
                        *top = LexCondFrame::IfZeroActive;
                    }
                }
                "elif" | "elifdef" | "elifndef" => {
                    if self.cond_overflow == 0
                        && let Some(top) = self.cond_stack.last_mut()
                        && *top == LexCondFrame::IfZeroSkipping
                        && (kw.as_ref() != "elif" || !is_zero_condition(rest))
                    {
                        if kw.as_ref() == "elif" && is_nonzero_literal_condition(rest) {
                            *top = LexCondFrame::IfZeroActive;
                        } else {
                            *top = LexCondFrame::Normal;
                            let guard = cond_guard_for_kw(kw.as_ref(), rest);
                            return Ok(Some(Token::new(
                                TokenTag::PreprocIf,
                                guard as u32,
                                dir_start,
                                dir_end,
                                true,
                            )));
                        }
                    }
                }
                _ => {}
            }
            return Ok(None);
        }

        match kw.as_ref() {
            #[cfg(feature = "structure")]
            "include" | "include_next" if self.is_strict() => {
                if let Some(target) = parse_include_target(rest)
                    && let Ok(idx) = u32::try_from(self.includes.len())
                {
                    self.includes.push(target);
                    return Ok(Some(Token::new(
                        TokenTag::PreprocInclude,
                        idx,
                        dir_start,
                        dir_end,
                        true,
                    )));
                }
            }
            #[cfg(feature = "structure")]
            "define" if self.is_strict() => {
                if rest_pos >= bytes.len() || !is_c_ident_start(bytes[rest_pos]) {
                    return Ok(None);
                }
                let base_offset = dir_start + 1;
                let name_end = advance_ident(bytes, rest_pos);
                #[allow(clippy::cast_possible_truncation)]
                let abs_span = ((base_offset + rest_pos) as u32, (base_offset + name_end) as u32);
                let after_name = skip_line_splice(bytes, name_end);
                let tag = if bytes.get(after_name) == Some(&b'(') {
                    Some(TokenTag::PreprocDefineFn)
                } else if directive_has_non_empty_body(&bytes[after_name..]) {
                    Some(TokenTag::PreprocDefineObj)
                } else {
                    None
                };
                if let Some(tag) = tag
                    && let Ok(idx) = u32::try_from(self.define_name_spans.len())
                {
                    self.define_name_spans.push(abs_span);
                    return Ok(Some(Token::new(tag, idx, dir_start, dir_end, true)));
                }
            }
            "error" if !self.is_strict() => {
                return Ok(Some(Token::new(TokenTag::PreprocError, 0, dir_start, dir_end, true)));
            }
            "if" | "ifdef" | "ifndef" => {
                if kw.as_ref() == "if" && is_zero_condition(rest) {
                    self.push_cond(LexCondFrame::IfZeroSkipping)?;
                } else {
                    self.push_cond(LexCondFrame::Normal)?;
                    let guard = cond_guard_for_kw(kw.as_ref(), rest);
                    return Ok(Some(Token::new(
                        TokenTag::PreprocIf,
                        guard as u32,
                        dir_start,
                        dir_end,
                        true,
                    )));
                }
            }
            "elif" | "elifdef" | "elifndef" | "else" => {
                if self.cond_overflow == 0
                    && let Some(top) = self.cond_stack.last_mut()
                    && *top == LexCondFrame::IfZeroActive
                {
                    *top = LexCondFrame::IfZeroDone;
                    return Ok(None);
                }
                if kw.as_ref() == "else" {
                    return Ok(Some(Token::new(
                        TokenTag::PreprocElse,
                        0,
                        dir_start,
                        dir_end,
                        true,
                    )));
                }
                let guard = cond_guard_for_kw(kw.as_ref(), rest);
                return Ok(Some(Token::new(
                    TokenTag::PreprocElif,
                    guard as u32,
                    dir_start,
                    dir_end,
                    true,
                )));
            }
            "endif" => {
                if self.pop_cond() == Some(LexCondFrame::IfZeroActive) {
                    return Ok(None);
                }
                return Ok(Some(Token::new(TokenTag::PreprocEndif, 0, dir_start, dir_end, true)));
            }
            _ => {}
        }
        Ok(None)
    }

    fn try_lex_raw_string(&mut self, i: usize) -> Result<Option<usize>, FileOutcome> {
        let bytes = self.bytes;
        let r_pos = if bytes.get(i) == Some(&b'R') {
            i
        } else if matches!(bytes.get(i), Some(b'L' | b'u' | b'U'))
            && bytes.get(i + 1) == Some(&b'R')
        {
            i + 1
        } else if bytes.get(i..i + 3) == Some(b"u8R") {
            i + 2
        } else {
            return Ok(None);
        };
        if bytes.get(r_pos + 1) != Some(&b'"') {
            return Ok(None);
        }
        let delim_start = r_pos + 2;
        let mut j = delim_start;
        while j < bytes.len() && j - delim_start <= 16 {
            let b = bytes[j];
            if b == b'(' {
                let delim = &bytes[delim_start..j];
                let mut k = j + 1;
                if self.is_strict() {
                    while k < bytes.len() {
                        if bytes[k] == b')'
                            && bytes.get(k + 1..k + 1 + delim.len()) == Some(delim)
                            && bytes.get(k + 1 + delim.len()) == Some(&b'"')
                        {
                            return Ok(Some(k + 2 + delim.len()));
                        }
                        k += 1;
                    }
                    return Err(FileOutcome::ParseError(
                        "unterminated raw string literal".to_owned(),
                    ));
                }
                if self.raw_scan_budget == 0 {
                    return Ok(None);
                }
                while k < bytes.len() && self.raw_scan_budget > 0 {
                    self.raw_scan_budget -= 1;
                    self.extra_lookahead_bytes += 1;
                    if bytes[k] == b')'
                        && bytes.get(k + 1..k + 1 + delim.len()) == Some(delim)
                        && bytes.get(k + 1 + delim.len()) == Some(&b'"')
                    {
                        return Ok(Some(k + 2 + delim.len()));
                    }
                    k += 1;
                }
                return Ok(None);
            }
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b')' | b'\\') {
                return Ok(None);
            }
            j += 1;
        }
        Ok(None)
    }
}

/// Lex an entire UTF-8 C or C++ file into a compact token vector for full structure extraction.
#[cfg(feature = "structure")]
pub(crate) fn lex_c_cpp(is_cpp: bool, text: &str) -> Result<Lexed, FileOutcome> {
    let mut lexer = CLexer::new(text, LexMode::Strict { is_cpp });
    let mut tokens = Vec::with_capacity(text.len() / 8);
    while let Some(tok) = lexer.next_token()? {
        tokens.push(tok);
    }
    Ok(Lexed { tokens, includes: lexer.includes, define_name_spans: lexer.define_name_spans })
}

fn lex_line_comment(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    while i < len {
        if bytes[i] == b'\\' {
            let spliced = skip_line_splice(bytes, i);
            if spliced > i {
                i = spliced;
                continue;
            }
        }
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            break;
        }
        i += 1;
    }
    i
}

fn lex_block_comment(bytes: &[u8], mut i: usize, strict: bool) -> Result<usize, FileOutcome> {
    let len = bytes.len();
    while i < len {
        if bytes[i] == b'*' {
            let next = skip_line_splice(bytes, i + 1);
            if bytes.get(next) == Some(&b'/') {
                return Ok(next + 1);
            }
        }
        i += 1;
    }
    if strict {
        Err(FileOutcome::ParseError("unterminated block comment".to_owned()))
    } else {
        Ok(len)
    }
}

/// Consume a logical preprocessor directive line across backslash continuations in strictly O(N).
fn lex_logical_directive(
    bytes: &[u8],
    mut i: usize,
    strict: bool,
) -> Result<(usize, usize), FileOutcome> {
    let len = bytes.len();
    // Do not treat apostrophes or quotes inside `#error` / `#warning` messages as literals.
    let kw_pos = skip_dir_ws(bytes, i);
    let is_message_dir = if kw_pos < len && is_c_ident_start(bytes[kw_pos]) {
        let kw_end = advance_ident(bytes, kw_pos);
        matches!(&bytes[kw_pos..kw_end], b"error" | b"warning")
    } else {
        false
    };

    // High-water mark eliminating O(N^2) backtracking on repeated `\'` before EOL.
    let mut no_squote_close_before = 0usize;

    while i < len {
        match bytes[i] {
            b'/' if bytes.get(skip_line_splice(bytes, i + 1)) == Some(&b'/') => {
                let next = skip_line_splice(bytes, i + 1);
                i = lex_line_comment(bytes, next + 1);
            }
            b'/' if bytes.get(skip_line_splice(bytes, i + 1)) == Some(&b'*') => {
                let next = skip_line_splice(bytes, i + 1);
                i = lex_block_comment(bytes, next + 1, strict)?;
            }
            b'"' if !is_message_dir => {
                i = lex_quoted_lenient(bytes, i + 1, b'"');
            }
            b'\'' if !is_message_dir => {
                if i < no_squote_close_before {
                    i += 1;
                } else if let Some(closed_end) = lex_quoted_if_closed_on_line(bytes, i + 1, b'\'') {
                    i = closed_end;
                } else {
                    // No unescaped `'` exists before EOL; no later `\'` on this line can
                    // close either, so skip rescanning up to EOL.
                    let mut eol = i + 1;
                    while eol < len && !matches!(bytes[eol], b'\n' | b'\r') {
                        eol += 1;
                    }
                    no_squote_close_before = eol;
                    i += 1;
                }
            }
            b'\\' => {
                let mut j = i + 1;
                while j < len && matches!(bytes[j], b' ' | b'\t') {
                    j += 1;
                }
                if j < len && (bytes[j] == b'\n' || bytes[j] == b'\r') {
                    i = j + 1 + usize::from(bytes[j] == b'\r' && bytes.get(j + 1) == Some(&b'\n'));
                } else {
                    i += 1;
                }
            }
            b'\n' | b'\r' => {
                let nl_end =
                    i + 1 + usize::from(bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n'));
                return Ok((i, nl_end));
            }
            _ => i += 1,
        }
    }
    Ok((len, len))
}

fn lex_quoted_if_closed_on_line(bytes: &[u8], i: usize, quote: u8) -> Option<usize> {
    let mut j = i;
    while j < bytes.len() {
        let b = bytes[j];
        if b == b'\\' {
            if bytes.get(j + 1) == Some(&b'\r') && bytes.get(j + 2) == Some(&b'\n') {
                return None;
            }
            if matches!(bytes.get(j + 1), Some(b'\n' | b'\r') | None) {
                return None;
            }
            j += 2;
            continue;
        }
        if b == quote {
            return Some(j + 1);
        }
        if b == b'\n' || b == b'\r' {
            return None;
        }
        j += 1;
    }
    None
}

fn skip_dir_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | 0x0C | 0x0B => i += 1,
            b'\\' => {
                let spliced = skip_line_splice(bytes, i);
                if spliced > i {
                    i = spliced;
                } else {
                    break;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                return bytes.len();
            }
            _ => break,
        }
    }
    i
}

#[cfg(feature = "structure")]
fn directive_has_non_empty_body(bytes: &[u8]) -> bool {
    let mut i = 0usize;
    while i < bytes.len() {
        i = skip_dir_ws(bytes, i);
        if i >= bytes.len() {
            return false;
        }
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            i += 1;
            continue;
        }
        return true;
    }
    false
}

fn collect_dir_non_ws<const N: usize>(rest: &str) -> Option<([u8; N], usize)> {
    let bytes = rest.as_bytes();
    let mut buf = [0u8; N];
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        i = skip_dir_ws(bytes, i);
        if i >= bytes.len() {
            break;
        }
        if !matches!(bytes[i], b'\n' | b'\r') {
            if count >= N {
                return None;
            }
            buf[count] = bytes[i];
            count += 1;
        }
        i += 1;
    }
    Some((buf, count))
}

/// Zero-allocation check for `#if 0` / `#if (0)`.
fn is_zero_condition(rest: &str) -> bool {
    collect_dir_non_ws::<4>(rest).is_some_and(|(buf, count)| matches!(&buf[..count], b"0" | b"(0)"))
}

/// Zero-allocation check for an unconditionally-true `#elif 1` / `#elif (1)` integer literal.
fn is_nonzero_literal_condition(rest: &str) -> bool {
    let Some((buf, count)) = collect_dir_non_ws::<16>(rest) else {
        return false;
    };
    let slice = &buf[..count];
    let inner = slice.strip_prefix(b"(").and_then(|s| s.strip_suffix(b")")).unwrap_or(slice);
    !inner.is_empty() && inner.iter().all(u8::is_ascii_digit) && inner.iter().any(|&b| b != b'0')
}

fn cond_guard_for_kw(kw: &str, rest: &str) -> CppGuardKind {
    match kw {
        "if" | "elif" => classify_cplusplus_guard_expr(rest),
        "ifdef" | "elifdef" => {
            if first_ident_unspliced(rest).as_deref() == Some("__cplusplus") {
                CppGuardKind::Positive
            } else {
                CppGuardKind::None
            }
        }
        "ifndef" | "elifndef" => {
            if first_ident_unspliced(rest).as_deref() == Some("__cplusplus") {
                CppGuardKind::Negative
            } else {
                CppGuardKind::None
            }
        }
        _ => CppGuardKind::None,
    }
}

fn first_ident_unspliced(rest: &str) -> Option<String> {
    let bytes = rest.as_bytes();
    let start = skip_dir_ws(bytes, 0);
    if start >= bytes.len() || !is_c_ident_start(bytes[start]) {
        return None;
    }
    let end = advance_ident(bytes, start);
    Some(token_text(rest, ByteSpan::new(start, end)).into_owned())
}

/// Classify a `#if` / `#elif` condition expression with respect to `__cplusplus`.
///
/// Rejects compound expressions that weaken the guard:
/// - `#if defined(X) || defined(__cplusplus)` -> `None` (true in C when `X` is set)
/// - `#if !defined(X) && !defined(__cplusplus)` -> `None` (`#else` runs in C when `X` is set)
/// - `#if !defined(__cplusplus) || __cplusplus < 201703L` -> `None` (C++17 version check)
/// - `#if !(defined(X) && defined(__cplusplus))` -> `None` (negated compound group is true in C)
pub(crate) fn classify_cplusplus_guard_expr(rest: &str) -> CppGuardKind {
    let bytes = rest.as_bytes();
    let mut has_or = false;
    let mut has_and = false;
    let mut other_ident = false;
    let mut saw_bang_before_group = false;
    let mut saw_cplusplus = false;
    let mut saw_defined_cplusplus = false;
    let mut cplusplus_negated = false;
    let mut version_at_least = false;
    let mut version_below = false;

    let mut i = 0usize;
    let mut pending_bang = false;
    let mut after_defined = false;

    while i < bytes.len() {
        i = skip_dir_ws(bytes, i);
        if i >= bytes.len() {
            break;
        }
        let b = bytes[i];
        if b == b'|' && bytes.get(i + 1) == Some(&b'|') {
            has_or = true;
            pending_bang = false;
            after_defined = false;
            i += 2;
            continue;
        }
        if b == b'&' && bytes.get(i + 1) == Some(&b'&') {
            has_and = true;
            pending_bang = false;
            after_defined = false;
            i += 2;
            continue;
        }
        if b == b'!' && bytes.get(i + 1) != Some(&b'=') {
            pending_bang = !pending_bang;
            i += 1;
            continue;
        }
        if b == b'(' {
            if pending_bang && !after_defined {
                saw_bang_before_group = true;
            }
            i += 1;
            continue;
        }
        if is_c_ident_start(b) {
            let end = advance_ident(bytes, i);
            let word = token_text(rest, ByteSpan::new(i, end));
            if word.as_ref() == "defined" {
                after_defined = true;
                i = end;
                continue;
            }
            if word.as_ref() == "__cplusplus" {
                saw_cplusplus = true;
                if after_defined && !pending_bang {
                    saw_defined_cplusplus = true;
                }
                cplusplus_negated = pending_bang;
                // Check for a version comparison immediately following `__cplusplus`
                // (e.g., `__cplusplus >= 201703L` vs `__cplusplus < 201703L`).
                let after_ws = skip_dir_ws(bytes, end);
                match (bytes.get(after_ws), bytes.get(after_ws + 1)) {
                    (Some(b'>'), _) => version_at_least = true,
                    (Some(b'<'), _) => version_below = true,
                    (Some(b'='), Some(b'=')) => {
                        let rhs_ws = skip_dir_ws(bytes, after_ws + 2);
                        if bytes.get(rhs_ws) == Some(&b'0')
                            && !bytes.get(rhs_ws + 1).is_some_and(u8::is_ascii_digit)
                        {
                            version_below = true;
                        } else {
                            version_at_least = true;
                        }
                    }
                    _ => {}
                }
            } else {
                other_ident = true;
            }
            pending_bang = false;
            after_defined = false;
            i = end;
            continue;
        }
        if !matches!(b, b')' | b'\n' | b'\r') {
            pending_bang = false;
            after_defined = false;
        }
        i += 1;
    }

    if !saw_cplusplus {
        return CppGuardKind::None;
    }
    if saw_bang_before_group && (has_and || has_or || other_ident) {
        return CppGuardKind::None;
    }
    if cplusplus_negated {
        if has_and || has_or { CppGuardKind::None } else { CppGuardKind::Negative }
    } else if has_or {
        CppGuardKind::None
    } else if version_below && !saw_defined_cplusplus {
        // Standalone `#if __cplusplus < 201703L` evaluates to `0 < 201703L` (true) in C!
        CppGuardKind::None
    } else if version_at_least || (version_below && saw_defined_cplusplus) {
        CppGuardKind::PositiveVersion
    } else {
        CppGuardKind::Positive
    }
}

#[cfg(feature = "structure")]
fn parse_include_target(rest: &str) -> Option<String> {
    let bytes = rest.as_bytes();
    let i = skip_dir_ws(bytes, 0);
    let &first = bytes.get(i)?;
    if first == b'<' {
        let close = bytes[i + 1..].iter().position(|&b| b == b'>')?;
        let raw_inner = token_text(rest, ByteSpan::new(i + 1, i + 1 + close));
        let inner = raw_inner.trim();
        if inner.is_empty() {
            return None;
        }
        return Some(format!("<{inner}>"));
    }
    if first == b'"' {
        let close = bytes[i + 1..].iter().position(|&b| b == b'"')?;
        let raw_inner = token_text(rest, ByteSpan::new(i + 1, i + 1 + close));
        let inner = raw_inner.trim();
        if inner.is_empty() {
            return None;
        }
        return Some(inner.to_owned());
    }
    None
}

fn lex_quoted_strict(bytes: &[u8], mut i: usize, quote: u8) -> Result<usize, FileOutcome> {
    let len = bytes.len();
    while i < len {
        let b = bytes[i];
        if b == b'\\' {
            if bytes.get(i + 1) == Some(&b'\r') && bytes.get(i + 2) == Some(&b'\n') {
                i += 3;
            } else if i + 1 < len {
                i += 2;
            } else {
                return Err(FileOutcome::ParseError(
                    "unterminated string or character literal".to_owned(),
                ));
            }
            continue;
        }
        if b == quote {
            return Ok(i + 1);
        }
        if b == b'\n' || b == b'\r' {
            return Err(FileOutcome::ParseError(
                "unterminated string or character literal".to_owned(),
            ));
        }
        i += 1;
    }
    Err(FileOutcome::ParseError("unterminated string or character literal".to_owned()))
}

fn lex_quoted_lenient(bytes: &[u8], mut i: usize, quote: u8) -> usize {
    let len = bytes.len();
    while i < len {
        let b = bytes[i];
        if b == b'\\' {
            if bytes.get(i + 1) == Some(&b'\r') && bytes.get(i + 2) == Some(&b'\n') {
                i += 3;
            } else {
                i = (i + 2).min(len);
            }
            continue;
        }
        if b == quote {
            return i + 1;
        }
        if b == b'\n' || b == b'\r' {
            return i;
        }
        i += 1;
    }
    len
}

fn lex_number(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    i += 1;
    while i < len {
        let b = bytes[i];
        if matches!(b, b'e' | b'E' | b'p' | b'P') && matches!(bytes.get(i + 1), Some(b'+' | b'-')) {
            i += 2;
        } else if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' {
            i += 1;
        } else if b == b'\''
            && bytes.get(i + 1).is_some_and(|&n| n.is_ascii_alphanumeric() || n == b'_')
        {
            i += 2;
        } else if b == b'\\' {
            let spliced = skip_line_splice(bytes, i);
            if spliced > i {
                i = spliced;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    i
}

fn advance_ident(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    i += 1;
    while i < len {
        if is_c_ident_continue(bytes[i]) {
            i += 1;
        } else if bytes[i] == b'\\' {
            let spliced = skip_line_splice(bytes, i);
            if spliced > i && spliced < len && is_c_ident_continue(bytes[spliced]) {
                i = spliced + 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    i
}

fn lex_punct(bytes: &[u8], i: usize) -> (TokenTag, usize) {
    let b = bytes[i];
    let b1 = bytes.get(i + 1).copied();
    let b2 = bytes.get(i + 2).copied();
    match (b, b1, b2) {
        (b'<', Some(b'='), Some(b'>')) => (TokenTag::Spaceship, i + 3),
        (b'.', Some(b'.'), Some(b'.')) => (TokenTag::Ellipsis, i + 3),
        (b'-', Some(b'>'), Some(b'*'))
        | (b'<', Some(b'<'), Some(b'='))
        | (b'>', Some(b'>'), Some(b'=')) => (TokenTag::Op, i + 3),
        (b':', Some(b':'), _) => (TokenTag::ColonColon, i + 2),
        (b'-', Some(b'>'), _) => (TokenTag::Arrow, i + 2),
        (b'<', Some(b'<'), _) => (TokenTag::LShift, i + 2),
        (b'>', Some(b'>'), _) => (TokenTag::RShift, i + 2),
        (b'<', Some(b'='), _) => (TokenTag::Le, i + 2),
        (b'>', Some(b'='), _) => (TokenTag::Ge, i + 2),
        (b'&', Some(b'&'), _) => (TokenTag::AmpAmp, i + 2),
        (b'=' | b'!' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|', Some(b'='), _)
        | (b'|', Some(b'|'), _)
        | (b'+', Some(b'+' | b'='), _)
        | (b'-', Some(b'-' | b'='), _)
        | (b'.', Some(b'*'), _)
        | (b'#', Some(b'#'), _) => (TokenTag::Op, i + 2),
        (b'(', _, _) => (TokenTag::LParen, i + 1),
        (b')', _, _) => (TokenTag::RParen, i + 1),
        (b'[', _, _) => (TokenTag::LBracket, i + 1),
        (b']', _, _) => (TokenTag::RBracket, i + 1),
        (b'{', _, _) => (TokenTag::LBrace, i + 1),
        (b'}', _, _) => (TokenTag::RBrace, i + 1),
        (b'<', _, _) => (TokenTag::LAngle, i + 1),
        (b'>', _, _) => (TokenTag::RAngle, i + 1),
        (b':', _, _) => (TokenTag::Colon, i + 1),
        (b';', _, _) => (TokenTag::Semi, i + 1),
        (b',', _, _) => (TokenTag::Comma, i + 1),
        (b'=', _, _) => (TokenTag::Eq, i + 1),
        (b'*', _, _) => (TokenTag::Star, i + 1),
        (b'&', _, _) => (TokenTag::Amp, i + 1),
        (b'~', _, _) => (TokenTag::Tilde, i + 1),
        (b'!', _, _) => (TokenTag::Bang, i + 1),
        (b'.', _, _) => (TokenTag::Dot, i + 1),
        (b'?', _, _) => (TokenTag::Question, i + 1),
        _ => (TokenTag::Op, i + 1),
    }
}
