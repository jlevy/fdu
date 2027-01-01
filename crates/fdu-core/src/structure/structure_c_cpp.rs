//! C and C++ code-structure extractor (in-tree pure-Rust preprocessor-aware parser).
//!
//! Handles C (C89 through C23) and C++ (C++11 through C++23) together in one zero-dependency,
//! safe-Rust pass behind the `structure` build feature. Preserves exact original byte offsets
//! across backslash line splices, `//` and `/* ... */` comments, normal/prefixed/raw strings,
//! character literals vs C++14 digit separators, `#include` and C++20 `import` edges, `#define`
//! macros, `#if 0` dead-code skipping, and `#ifdef`/`#else`/`#endif` brace reconciliation.

use std::borrow::Cow;

use super::{
    ByteSpan, EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineIndex,
    MAX_FILE_RELATION_TARGET_BYTES, RelationKind, StructureEntity, StructureExtractor,
    StructureLanguage, StructureRelation, decode_utf8, enforce_per_file_limits,
};

/// Maximum scope or delimiter nesting depth admitted before capping a file.
const MAX_NESTING_DEPTH: usize = 256;

/// In-tree pure-Rust declaration and relationship extractor for C and C++.
pub(super) struct CCppExtractor;

impl StructureExtractor for CCppExtractor {
    fn id(&self) -> &'static str {
        "fdu-c-cpp"
    }

    fn version(&self) -> u16 {
        1
    }

    fn languages(&self) -> &'static [StructureLanguage] {
        &[StructureLanguage::C, StructureLanguage::Cpp]
    }

    fn extract(
        &self,
        language: StructureLanguage,
        source: &[u8],
        limits: &ExtractionLimits,
    ) -> FileOutcome {
        if !matches!(language, StructureLanguage::C | StructureLanguage::Cpp) {
            return FileOutcome::Inapplicable;
        }
        if source.len() > limits.max_file_bytes {
            return FileOutcome::Capped(format!(
                "file size {} bytes exceeds max_file_bytes ({})",
                source.len(),
                limits.max_file_bytes
            ));
        }
        if u32::try_from(source.len()).is_err() {
            return FileOutcome::Capped("source exceeds 4 GiB parser byte-offset limit".to_owned());
        }
        let text = match decode_utf8(source) {
            Ok(text) => text,
            Err(outcome) => return outcome,
        };
        let lexed = match lex_c_cpp(text) {
            Ok(lexed) => lexed,
            Err(outcome) => return outcome,
        };
        let line_idx = LineIndex::new(source);
        let mut parser = CParser::new(language, text, &lexed, &line_idx, *limits);
        if let Err(outcome) = parser.parse_all() {
            return outcome;
        }
        if let Err(outcome) = enforce_per_file_limits(&parser.entities, &parser.relations, limits) {
            return outcome;
        }
        FileOutcome::Admitted(FileStructure::new(language, parser.entities, parser.relations))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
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
    Tilde,
    Bang,
    Dot,
    Question,
    Op,
    PreprocInclude(u32),
    PreprocDefineObj(ByteSpan),
    PreprocDefineFn(ByteSpan),
    PreprocIf { is_cplusplus: bool },
    PreprocElif,
    PreprocElse,
    PreprocEndif,
}

#[derive(Clone, Copy, Debug)]
struct Token {
    kind: TokenKind,
    span: ByteSpan,
    line_start: bool,
}

struct Lexed {
    tokens: Vec<Token>,
    includes: Vec<String>,
}

fn is_c_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$' || b >= 0x80
}

fn is_c_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
}

/// Return the un-spliced text of a token span without allocating in the common case.
fn token_text(text: &str, span: ByteSpan) -> Cow<'_, str> {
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

fn skip_line_splice(bytes: &[u8], mut i: usize) -> usize {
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

fn lex_c_cpp(text: &str) -> Result<Lexed, FileOutcome> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    let mut tokens = Vec::with_capacity(len / 8);
    let mut includes: Vec<String> = Vec::new();
    let mut at_line_start = true;
    // Non-zero when skipping a `#if 0` dead-code block.
    let mut if_zero_skip_depth: usize = 0;

    while i < len {
        let b = bytes[i];
        if b == b'\n' || b == b'\r' {
            i += 1 + usize::from(b == b'\r' && bytes.get(i + 1) == Some(&b'\n'));
            at_line_start = true;
            continue;
        }
        if b == b' ' || b == b'\t' || b == 0x0C || b == 0x0B {
            i += 1;
            continue;
        }
        if b == b'\\' {
            let spliced = skip_line_splice(bytes, i);
            if spliced > i {
                i = spliced;
                continue;
            }
        }
        // Comments (tracked even inside `#if 0` so `/* #endif */` cannot terminate `#if 0`).
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i = lex_line_comment(bytes, i + 2);
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i = lex_block_comment(bytes, i + 2)?;
            continue;
        }

        // Preprocessor directive at start of physical line.
        if at_line_start && b == b'#' {
            let dir_start = i;
            let (dir_end, consumed_nl) = lex_logical_directive(bytes, i + 1)?;
            let dir_body = &text[dir_start + 1..dir_end];
            lex_directive(
                dir_body,
                dir_start,
                dir_end,
                &mut if_zero_skip_depth,
                &mut tokens,
                &mut includes,
            );
            i = consumed_nl;
            at_line_start = true;
            continue;
        }

        let line_start = at_line_start;
        at_line_start = false;

        // Inside `#if 0`, skip normal tokens cleanly while honoring strings/raw strings.
        if if_zero_skip_depth > 0 {
            if let Some(after_raw) = lex_raw_string(bytes, i)? {
                i = after_raw;
            } else if b == b'"' || b == b'\'' {
                i = lex_quoted(bytes, i + 1, b);
            } else {
                i += 1;
            }
            continue;
        }

        // Raw string literal (`R"delim(...)delim"`, `u8R"..."`, `LR"..."`, `uR"..."`, `UR"..."`).
        if let Some(end) = lex_raw_string(bytes, i)? {
            tokens.push(Token {
                kind: TokenKind::StringLit,
                span: ByteSpan::new(i, end),
                line_start,
            });
            i = end;
            continue;
        }

        // String literal.
        if b == b'"' {
            let end = lex_quoted(bytes, i + 1, b'"');
            tokens.push(Token {
                kind: TokenKind::StringLit,
                span: ByteSpan::new(i, end),
                line_start,
            });
            i = end;
            continue;
        }

        // Char literal.
        if b == b'\'' {
            let end = lex_quoted(bytes, i + 1, b'\'');
            tokens.push(Token {
                kind: TokenKind::CharLit,
                span: ByteSpan::new(i, end),
                line_start,
            });
            i = end;
            continue;
        }

        // Numeric literal (including `.5` and C++14 `1'000'000` digit separators).
        if b.is_ascii_digit() || (b == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            let end = lex_number(bytes, i);
            tokens.push(Token { kind: TokenKind::Number, span: ByteSpan::new(i, end), line_start });
            i = end;
            continue;
        }

        // Identifier (or prefixed string/char literal like `L"..."`, `u8'x'`).
        if is_c_ident_start(b) {
            let start = i;
            i = advance_ident(bytes, i);
            let ident_slice = &bytes[start..i];
            if matches!(ident_slice, b"L" | b"u" | b"U" | b"u8")
                && let Some(&q @ (b'"' | b'\'')) = bytes.get(i)
            {
                let end = lex_quoted(bytes, i + 1, q);
                tokens.push(Token {
                    kind: if q == b'"' { TokenKind::StringLit } else { TokenKind::CharLit },
                    span: ByteSpan::new(start, end),
                    line_start,
                });
                i = end;
                continue;
            }
            tokens.push(Token {
                kind: TokenKind::Ident,
                span: ByteSpan::new(start, i),
                line_start,
            });
            continue;
        }

        // Multi-character and single-character operators and delimiters.
        let start = i;
        let (kind, end) = lex_punct(bytes, i);
        tokens.push(Token { kind, span: ByteSpan::new(start, end), line_start });
        i = end;
    }

    Ok(Lexed { tokens, includes })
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

fn lex_block_comment(bytes: &[u8], mut i: usize) -> Result<usize, FileOutcome> {
    let len = bytes.len();
    while i + 1 < len {
        if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            return Ok(i + 2);
        }
        i += 1;
    }
    Err(FileOutcome::ParseError("unterminated block comment".to_owned()))
}

fn lex_logical_directive(bytes: &[u8], mut i: usize) -> Result<(usize, usize), FileOutcome> {
    let len = bytes.len();
    while i < len {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i = lex_line_comment(bytes, i + 2);
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i = lex_block_comment(bytes, i + 2)?;
            }
            b'"' | b'\'' => {
                i = lex_quoted(bytes, i + 1, bytes[i]);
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

fn lex_directive(
    dir_body: &str,
    dir_start: usize,
    dir_end: usize,
    if_zero_skip_depth: &mut usize,
    tokens: &mut Vec<Token>,
    includes: &mut Vec<String>,
) {
    let bytes = dir_body.as_bytes();
    let base_offset = dir_start + 1;
    let kw_start = skip_dir_ws(bytes, 0);
    if kw_start >= bytes.len() || !is_c_ident_start(bytes[kw_start]) {
        return;
    }
    let kw_end = advance_ident(bytes, kw_start);
    let kw = &dir_body[kw_start..kw_end];
    let rest_pos = skip_dir_ws(bytes, kw_end);
    let rest = &dir_body[rest_pos..];

    if *if_zero_skip_depth > 0 {
        match kw {
            "if" | "ifdef" | "ifndef" => *if_zero_skip_depth += 1,
            "endif" => *if_zero_skip_depth -= 1,
            "else" if *if_zero_skip_depth == 1 => *if_zero_skip_depth = 0,
            "elif" if *if_zero_skip_depth == 1 && !is_zero_condition(rest) => {
                *if_zero_skip_depth = 0;
            }
            _ => {}
        }
        return;
    }

    let full_span = ByteSpan::new(dir_start, dir_end);
    match kw {
        "include" | "include_next" => {
            if let Some(target) = parse_include_target(rest)
                && let Ok(idx) = u32::try_from(includes.len())
            {
                includes.push(target);
                tokens.push(Token {
                    kind: TokenKind::PreprocInclude(idx),
                    span: full_span,
                    line_start: true,
                });
            }
        }
        "define" => {
            if rest_pos >= bytes.len() || !is_c_ident_start(bytes[rest_pos]) {
                return;
            }
            let name_start = rest_pos;
            let name_end = advance_ident(bytes, name_start);
            let name_span = ByteSpan::new(base_offset + name_start, base_offset + name_end);
            // In C/C++, `(` must immediately follow the macro name with zero whitespace
            // (after any line splice) for a function-like macro.
            let after_name = skip_line_splice(bytes, name_end);
            if bytes.get(after_name) == Some(&b'(') {
                tokens.push(Token {
                    kind: TokenKind::PreprocDefineFn(name_span),
                    span: full_span,
                    line_start: true,
                });
            } else if directive_has_non_empty_body(&bytes[after_name..]) {
                tokens.push(Token {
                    kind: TokenKind::PreprocDefineObj(name_span),
                    span: full_span,
                    line_start: true,
                });
            }
        }
        "if" => {
            if is_zero_condition(rest) {
                *if_zero_skip_depth = 1;
            } else {
                let is_cplusplus = rest_mentions_cplusplus(rest.as_bytes());
                tokens.push(Token {
                    kind: TokenKind::PreprocIf { is_cplusplus },
                    span: full_span,
                    line_start: true,
                });
            }
        }
        "ifdef" => {
            let is_cplusplus = first_ident(rest.as_bytes()) == Some(b"__cplusplus");
            tokens.push(Token {
                kind: TokenKind::PreprocIf { is_cplusplus },
                span: full_span,
                line_start: true,
            });
        }
        "ifndef" => {
            tokens.push(Token {
                kind: TokenKind::PreprocIf { is_cplusplus: false },
                span: full_span,
                line_start: true,
            });
        }
        "elif" => {
            tokens.push(Token { kind: TokenKind::PreprocElif, span: full_span, line_start: true });
        }
        "else" => {
            tokens.push(Token { kind: TokenKind::PreprocElse, span: full_span, line_start: true });
        }
        "endif" => {
            tokens.push(Token { kind: TokenKind::PreprocEndif, span: full_span, line_start: true });
        }
        _ => {}
    }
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

fn is_zero_condition(rest: &str) -> bool {
    let bytes = rest.as_bytes();
    let mut cleaned = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        i = skip_dir_ws(bytes, i);
        if i >= bytes.len() {
            break;
        }
        if !matches!(bytes[i], b'\n' | b'\r') {
            cleaned.push(bytes[i]);
        }
        i += 1;
    }
    matches!(cleaned.as_slice(), b"0" | b"(0)")
}

fn first_ident(bytes: &[u8]) -> Option<&[u8]> {
    let start = skip_dir_ws(bytes, 0);
    if start >= bytes.len() || !is_c_ident_start(bytes[start]) {
        return None;
    }
    let end = advance_ident(bytes, start);
    Some(&bytes[start..end])
}

fn rest_mentions_cplusplus(bytes: &[u8]) -> bool {
    let mut i = 0usize;
    while i < bytes.len() {
        if is_c_ident_start(bytes[i]) {
            let end = advance_ident(bytes, i);
            if &bytes[i..end] == b"__cplusplus" {
                return true;
            }
            i = end;
        } else {
            i += 1;
        }
    }
    false
}

fn parse_include_target(rest: &str) -> Option<String> {
    let bytes = rest.as_bytes();
    let i = skip_dir_ws(bytes, 0);
    let &first = bytes.get(i)?;
    if first == b'<' {
        let close = bytes[i + 1..].iter().position(|&b| b == b'>')?;
        let inner = rest.get(i + 1..i + 1 + close)?.trim();
        if inner.is_empty() {
            return None;
        }
        return Some(format!("<{inner}>"));
    }
    if first == b'"' {
        let close = bytes[i + 1..].iter().position(|&b| b == b'"')?;
        let inner = rest.get(i + 1..i + 1 + close)?.trim();
        if inner.is_empty() {
            return None;
        }
        return Some(inner.to_owned());
    }
    None
}

fn lex_raw_string(bytes: &[u8], i: usize) -> Result<Option<usize>, FileOutcome> {
    let r_pos = if bytes.get(i) == Some(&b'R') {
        i
    } else if matches!(bytes.get(i), Some(b'L' | b'u' | b'U')) && bytes.get(i + 1) == Some(&b'R') {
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
            while k < bytes.len() {
                if bytes[k] == b')'
                    && bytes.get(k + 1..k + 1 + delim.len()) == Some(delim)
                    && bytes.get(k + 1 + delim.len()) == Some(&b'"')
                {
                    return Ok(Some(k + 2 + delim.len()));
                }
                k += 1;
            }
            return Err(FileOutcome::ParseError("unterminated raw string literal".to_owned()));
        }
        if matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b')' | b'\\') {
            return Ok(None);
        }
        j += 1;
    }
    Ok(None)
}

fn lex_quoted(bytes: &[u8], mut i: usize, quote: u8) -> usize {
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

fn lex_punct(bytes: &[u8], i: usize) -> (TokenKind, usize) {
    let b = bytes[i];
    let b1 = bytes.get(i + 1).copied();
    let b2 = bytes.get(i + 2).copied();
    match (b, b1, b2) {
        (b'<', Some(b'='), Some(b'>')) => (TokenKind::Spaceship, i + 3),
        (b'.', Some(b'.'), Some(b'.')) => (TokenKind::Ellipsis, i + 3),
        (b'-', Some(b'>'), Some(b'*'))
        | (b'<', Some(b'<'), Some(b'='))
        | (b'>', Some(b'>'), Some(b'=')) => (TokenKind::Op, i + 3),
        (b':', Some(b':'), _) => (TokenKind::ColonColon, i + 2),
        (b'-', Some(b'>'), _) => (TokenKind::Arrow, i + 2),
        (b'<', Some(b'<'), _) => (TokenKind::LShift, i + 2),
        (b'>', Some(b'>'), _) => (TokenKind::RShift, i + 2),
        (b'<', Some(b'='), _) => (TokenKind::Le, i + 2),
        (b'>', Some(b'='), _) => (TokenKind::Ge, i + 2),
        (b'=' | b'!' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|', Some(b'='), _)
        | (b'&', Some(b'&'), _)
        | (b'|', Some(b'|'), _)
        | (b'+', Some(b'+' | b'='), _)
        | (b'-', Some(b'-' | b'='), _)
        | (b'.', Some(b'*'), _)
        | (b'#', Some(b'#'), _) => (TokenKind::Op, i + 2),
        (b'(', _, _) => (TokenKind::LParen, i + 1),
        (b')', _, _) => (TokenKind::RParen, i + 1),
        (b'[', _, _) => (TokenKind::LBracket, i + 1),
        (b']', _, _) => (TokenKind::RBracket, i + 1),
        (b'{', _, _) => (TokenKind::LBrace, i + 1),
        (b'}', _, _) => (TokenKind::RBrace, i + 1),
        (b'<', _, _) => (TokenKind::LAngle, i + 1),
        (b'>', _, _) => (TokenKind::RAngle, i + 1),
        (b':', _, _) => (TokenKind::Colon, i + 1),
        (b';', _, _) => (TokenKind::Semi, i + 1),
        (b',', _, _) => (TokenKind::Comma, i + 1),
        (b'=', _, _) => (TokenKind::Eq, i + 1),
        (b'*', _, _) => (TokenKind::Star, i + 1),
        (b'&', _, _) => (TokenKind::Amp, i + 1),
        (b'~', _, _) => (TokenKind::Tilde, i + 1),
        (b'!', _, _) => (TokenKind::Bang, i + 1),
        (b'.', _, _) => (TokenKind::Dot, i + 1),
        (b'?', _, _) => (TokenKind::Question, i + 1),
        _ => (TokenKind::Op, i + 1),
    }
}

// ---------------------------------------------------------------------------
// Stage 2: Scope-Aware Declaration and Relation Parser
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeKind {
    Namespace,
    Transparent,
    Class,
    Struct,
    Union,
    Enum,
}

impl ScopeKind {
    const fn is_record(self) -> bool {
        matches!(self, Self::Class | Self::Struct | Self::Union)
    }
}

#[derive(Clone, Copy)]
struct PendingTypedef {
    start_byte: usize,
    /// When `Some(idx)`, this was an anonymous `typedef struct/union/enum { ... } Name;`
    /// whose entity name and span will be filled from the trailing typedef alias.
    anon_entity_idx: Option<usize>,
}

struct Scope {
    kind: ScopeKind,
    entity_idx: Option<usize>,
    type_name: Option<String>,
    access: Option<&'static str>,
    pending_typedef: Option<PendingTypedef>,
    nested_ns_entities: Vec<usize>,
}

struct PreprocBranch {
    depth_at_if: usize,
    #[allow(dead_code)]
    is_cplusplus: bool,
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Default)]
struct DeclSpecs {
    is_typedef: bool,
    is_template: bool,
    is_explicit_instantiation: bool,
    is_static: bool,
    is_inline: bool,
    is_extern: bool,
    is_const: bool,
    is_constexpr: bool,
    is_consteval: bool,
    is_constinit: bool,
    is_virtual: bool,
    is_explicit: bool,
    is_mutable: bool,
    is_export: bool,
    is_friend: bool,
}

impl DeclSpecs {
    const fn any(&self) -> bool {
        self.is_typedef
            || self.is_template
            || self.is_static
            || self.is_inline
            || self.is_extern
            || self.is_const
            || self.is_constexpr
            || self.is_consteval
            || self.is_constinit
            || self.is_virtual
            || self.is_explicit
            || self.is_mutable
            || self.is_export
            || self.is_friend
    }
}

struct CParser<'a> {
    language: StructureLanguage,
    text: &'a str,
    tokens: &'a [Token],
    includes: &'a [String],
    line_idx: &'a LineIndex,
    limits: ExtractionLimits,
    pos: usize,
    scopes: Vec<Scope>,
    pp_branches: Vec<PreprocBranch>,
    entities: Vec<StructureEntity>,
    relations: Vec<StructureRelation>,
    relation_target_bytes: usize,
}

impl<'a> CParser<'a> {
    fn new(
        language: StructureLanguage,
        text: &'a str,
        lexed: &'a Lexed,
        line_idx: &'a LineIndex,
        limits: ExtractionLimits,
    ) -> Self {
        Self {
            language,
            text,
            tokens: &lexed.tokens,
            includes: &lexed.includes,
            line_idx,
            limits,
            pos: 0,
            scopes: Vec::new(),
            pp_branches: Vec::new(),
            entities: Vec::new(),
            relations: Vec::new(),
            relation_target_bytes: 0,
        }
    }

    const fn is_cpp(&self) -> bool {
        matches!(self.language, StructureLanguage::Cpp)
    }

    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<Token> {
        self.tokens.get(self.pos + offset).copied()
    }

    fn text_of(&self, tok: Token) -> Cow<'a, str> {
        token_text(self.text, tok.span)
    }

    fn is_ident(&self, tok: Token, expected: &str) -> bool {
        tok.kind == TokenKind::Ident && self.text_of(tok).as_ref() == expected
    }

    fn current_parent(&self) -> Option<usize> {
        self.scopes.iter().rev().find_map(|s| s.entity_idx)
    }

    fn current_scope(&self) -> Option<&Scope> {
        self.scopes.last()
    }

    fn in_record(&self) -> bool {
        self.scopes
            .iter()
            .rev()
            .find(|s| s.kind != ScopeKind::Transparent)
            .is_some_and(|s| s.kind.is_record())
    }

    fn enclosing_record_type_name(&self) -> Option<&str> {
        self.scopes
            .iter()
            .rev()
            .find(|s| s.kind != ScopeKind::Transparent)
            .filter(|s| s.kind.is_record())
            .and_then(|s| s.type_name.as_deref())
    }

    fn enclosing_record_access(&self) -> Option<&'static str> {
        self.scopes
            .iter()
            .rev()
            .find(|s| s.kind != ScopeKind::Transparent)
            .filter(|s| s.kind.is_record())
            .and_then(|s| s.access)
    }

    fn push_scope(&mut self, scope: Scope) -> Result<(), FileOutcome> {
        if self.scopes.len() >= MAX_NESTING_DEPTH {
            return Err(FileOutcome::Capped(format!(
                "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
            )));
        }
        self.scopes.push(scope);
        Ok(())
    }

    fn push_entity(&mut self, entity: StructureEntity) -> Result<usize, FileOutcome> {
        if self.entities.len() >= self.limits.max_entities_per_file {
            return Err(FileOutcome::Capped(format!(
                "file exceeded max_entities_per_file ({})",
                self.limits.max_entities_per_file
            )));
        }
        let idx = self.entities.len();
        self.entities.push(entity);
        Ok(idx)
    }

    fn push_relation(&mut self, rel: StructureRelation) -> Result<(), FileOutcome> {
        if self.relations.len() >= self.limits.max_relations_per_file {
            return Err(FileOutcome::Capped(format!(
                "file exceeded max_relations_per_file ({})",
                self.limits.max_relations_per_file
            )));
        }
        let next_bytes = self.relation_target_bytes.saturating_add(rel.target.len());
        if next_bytes > MAX_FILE_RELATION_TARGET_BYTES {
            return Err(FileOutcome::Capped(format!(
                "file relation targets exceeded per-file byte limit ({MAX_FILE_RELATION_TARGET_BYTES})"
            )));
        }
        self.relation_target_bytes = next_bytes;
        self.relations.push(rel);
        Ok(())
    }

    fn parse_all(&mut self) -> Result<(), FileOutcome> {
        while let Some(tok) = self.peek() {
            // Enum body has its own comma-separated enumerator grammar.
            if self.current_scope().is_some_and(|s| s.kind == ScopeKind::Enum) {
                self.parse_enum_step()?;
                continue;
            }

            // Preprocessor directive tokens.
            if self.try_handle_preproc(tok)? {
                continue;
            }

            match tok.kind {
                TokenKind::RBrace => {
                    self.handle_close_brace(tok)?;
                }
                TokenKind::Semi => {
                    self.pos += 1;
                }
                TokenKind::LBrace => {
                    // Stray/orphan block at declaration level (e.g. bare `{ ... }`):
                    // skip balanced braces safely.
                    let _ = self.skip_function_body()?;
                }
                _ => {
                    // Access specifier inside class/struct/union (`public:`, `private:`, `protected:`,
                    // plus Qt `signals:`, `public slots:`, `private slots:`, `protected slots:`).
                    if self.is_cpp() && self.in_record() && self.try_consume_access_specifier() {
                        continue;
                    }
                    let before = self.pos;
                    self.parse_declaration()?;
                    // Guarantee strict forward progress so malformed input can never loop.
                    if self.pos == before {
                        self.pos += 1;
                    }
                }
            }
        }
        Ok(())
    }

    fn try_handle_preproc(&mut self, tok: Token) -> Result<bool, FileOutcome> {
        match tok.kind {
            TokenKind::PreprocInclude(idx) => {
                if let Some(target) = self.includes.get(idx as usize) {
                    self.push_relation(StructureRelation {
                        kind: RelationKind::Imports,
                        source: None,
                        target: target.clone(),
                        byte_span: tok.span,
                    })?;
                }
                self.pos += 1;
                Ok(true)
            }
            TokenKind::PreprocDefineObj(name_span) => {
                let name = token_text(self.text, name_span).into_owned();
                if !name.is_empty() {
                    self.push_entity(StructureEntity {
                        kind: EntityKind::Constant,
                        name,
                        parent: None,
                        byte_span: tok.span,
                        name_span,
                        line_span: self.line_idx.line_span(tok.span),
                        modifiers: vec!["macro".to_owned()],
                    })?;
                }
                self.pos += 1;
                Ok(true)
            }
            TokenKind::PreprocDefineFn(name_span) => {
                let name = token_text(self.text, name_span).into_owned();
                if !name.is_empty() {
                    self.push_entity(StructureEntity {
                        kind: EntityKind::Function,
                        name,
                        parent: None,
                        byte_span: tok.span,
                        name_span,
                        line_span: self.line_idx.line_span(tok.span),
                        modifiers: vec!["macro".to_owned()],
                    })?;
                }
                self.pos += 1;
                Ok(true)
            }
            TokenKind::PreprocIf { is_cplusplus } => {
                self.pp_branches
                    .push(PreprocBranch { depth_at_if: self.scopes.len(), is_cplusplus });
                self.pos += 1;
                Ok(true)
            }
            TokenKind::PreprocElse | TokenKind::PreprocElif => {
                self.pos += 1;
                // If the active `#if` branch opened a scope (e.g. split struct/class/namespace
                // header `#ifdef A \n struct S { \n #else \n struct S : B { \n #endif`), skip
                // the alternate header branch through its matching `#endif` so the shared body
                // stays balanced.
                if let Some(branch) = self.pp_branches.last()
                    && self.scopes.len() > branch.depth_at_if
                {
                    self.skip_preproc_branch_to_endif();
                    self.pp_branches.pop();
                }
                Ok(true)
            }
            TokenKind::PreprocEndif => {
                self.pp_branches.pop();
                self.pos += 1;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn skip_preproc_branch_to_endif(&mut self) {
        let mut nested = 0usize;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::PreprocIf { .. } => {
                    nested += 1;
                    self.pos += 1;
                }
                TokenKind::PreprocEndif => {
                    self.pos += 1;
                    if nested == 0 {
                        return;
                    }
                    nested -= 1;
                }
                _ => {
                    self.pos += 1;
                }
            }
        }
    }

    fn handle_close_brace(&mut self, close_tok: Token) -> Result<(), FileOutcome> {
        self.pos += 1;
        let Some(scope) = self.scopes.pop() else {
            return Ok(());
        };
        let mut end_byte = close_tok.span.end;
        // Update nested namespaces or single entity span.
        if !scope.nested_ns_entities.is_empty() {
            for idx in &scope.nested_ns_entities {
                if let Some(ent) = self.entities.get_mut(*idx) {
                    ent.byte_span.end = end_byte;
                    ent.line_span = self.line_idx.line_span(ent.byte_span);
                }
            }
            return Ok(());
        }
        if let Some(pending) = scope.pending_typedef {
            end_byte = self.parse_typedef_tail(pending, end_byte)?;
            if let Some(idx) = scope.entity_idx
                && let Some(ent) = self.entities.get_mut(idx)
            {
                ent.byte_span.end = end_byte;
                ent.line_span = self.line_idx.line_span(ent.byte_span);
            }
            return Ok(());
        }
        if scope.kind.is_record() || scope.kind == ScopeKind::Enum {
            // Skip trailing variable declarators (`struct S { int x; } a, b;`) or `;`.
            if let Some(semi_end) = self.consume_post_record_tail()? {
                end_byte = semi_end;
            }
        }
        if let Some(idx) = scope.entity_idx
            && let Some(ent) = self.entities.get_mut(idx)
        {
            ent.byte_span.end = end_byte;
            ent.line_span = self.line_idx.line_span(ent.byte_span);
        }
        Ok(())
    }

    fn consume_post_record_tail(&mut self) -> Result<Option<usize>, FileOutcome> {
        // Consume optional declarator list after `}` of struct/class/union/enum up to `;`.
        // If the immediately following token is `;`, return its end; if a variable list like
        // `} instance = { 0 };` follows, skip balanced delimiters up to `;` without emitting a
        // phantom function/field (unless inside a record where `struct { int x; } member;` IS
        // a named field!).
        if let Some(tok) = self.peek()
            && tok.kind == TokenKind::Semi
        {
            self.pos += 1;
            return Ok(Some(tok.span.end));
        }
        if self.in_record() {
            // `struct Inner { int a; } inner_field;` inside an outer struct/class: emit
            // `inner_field` as a `Field` of the outer record!
            let start_pos = self.pos;
            let parent = self.current_parent();
            let access = self.enclosing_record_access();
            let mut mods = Vec::new();
            if let Some(acc) = access {
                mods.push(acc.to_owned());
            }
            if let Some(end_byte) = self.parse_field_declarator_list(
                self.peek().map_or(0, |t| t.span.start),
                parent,
                &mods,
            )? {
                return Ok(Some(end_byte));
            }
            self.pos = start_pos;
        }
        // At file/namespace scope: skip optional variable declarators up to `;`.
        let mut depth = 0usize;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::Semi if depth == 0 => {
                    self.pos += 1;
                    return Ok(Some(tok.span.end));
                }
                TokenKind::RBrace if depth == 0 => return Ok(None),
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                    self.pos += 1;
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }
        Ok(None)
    }

    fn parse_typedef_tail(
        &mut self,
        pending: PendingTypedef,
        close_brace_end: usize,
    ) -> Result<usize, FileOutcome> {
        let mut aliases: Vec<(String, ByteSpan)> = Vec::new();
        let mut semi_end = close_brace_end;
        loop {
            self.skip_attributes()?;
            let decl_start = self.pos;
            let mut depth = 0usize;
            while let Some(tok) = self.peek() {
                match tok.kind {
                    TokenKind::Comma | TokenKind::Semi | TokenKind::RBrace if depth == 0 => break,
                    TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                        depth += 1;
                        if depth > MAX_NESTING_DEPTH {
                            return Err(FileOutcome::Capped(format!(
                                "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                            )));
                        }
                        self.pos += 1;
                    }
                    TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                        depth = depth.saturating_sub(1);
                        self.pos += 1;
                    }
                    _ => self.pos += 1,
                }
            }
            if let Some((name, span)) = self.extract_declarator_name(decl_start, self.pos) {
                aliases.push((name, span));
            }
            match self.peek().map(|t| (t.kind, t.span.end)) {
                Some((TokenKind::Comma, _)) => self.pos += 1,
                Some((TokenKind::Semi, end)) => {
                    semi_end = end;
                    self.pos += 1;
                    break;
                }
                _ => break,
            }
        }

        let parent = self.current_parent();
        let mut iter = aliases.into_iter();
        if let Some(anon_idx) = pending.anon_entity_idx {
            if let Some((first_name, first_span)) = iter.next() {
                if let Some(ent) = self.entities.get_mut(anon_idx) {
                    ent.name = first_name;
                    ent.name_span = first_span;
                    ent.byte_span = ByteSpan::new(pending.start_byte, semi_end);
                    ent.line_span = self.line_idx.line_span(ent.byte_span);
                }
            } else if anon_idx + 1 == self.entities.len() {
                self.entities.pop();
            } else if let Some(ent) = self.entities.get_mut(anon_idx) {
                "<anonymous>".clone_into(&mut ent.name);
            }
        }
        for (alias_name, alias_span) in iter {
            let span = ByteSpan::new(pending.start_byte, semi_end);
            self.push_entity(StructureEntity {
                kind: EntityKind::TypeAlias,
                name: alias_name,
                parent,
                byte_span: span,
                name_span: alias_span,
                line_span: self.line_idx.line_span(span),
                modifiers: vec!["typedef".to_owned()],
            })?;
        }
        Ok(semi_end)
    }

    fn parse_enum_step(&mut self) -> Result<(), FileOutcome> {
        let Some(tok) = self.peek() else {
            return Ok(());
        };
        if self.try_handle_preproc(tok)? {
            return Ok(());
        }
        if tok.kind == TokenKind::RBrace {
            return self.handle_close_brace(tok);
        }
        if tok.kind == TokenKind::Comma || tok.kind == TokenKind::Semi {
            self.pos += 1;
            return Ok(());
        }
        self.skip_attributes()?;
        let Some(name_tok) = self.peek() else {
            return Ok(());
        };
        if name_tok.kind != TokenKind::Ident {
            self.pos += 1;
            return Ok(());
        }
        let name = self.text_of(name_tok).into_owned();
        let name_span = name_tok.span;
        self.pos += 1;
        // Skip optional attributes and `= initializer` up to `,` or `}`.
        let mut end_byte = name_span.end;
        let mut depth = 0usize;
        while let Some(t) = self.peek() {
            if depth == 0 && matches!(t.kind, TokenKind::Comma | TokenKind::RBrace) {
                break;
            }
            if matches!(
                t.kind,
                TokenKind::PreprocIf { .. }
                    | TokenKind::PreprocElif
                    | TokenKind::PreprocElse
                    | TokenKind::PreprocEndif
                    | TokenKind::PreprocInclude(_)
                    | TokenKind::PreprocDefineObj(_)
                    | TokenKind::PreprocDefineFn(_)
            ) {
                if depth == 0 {
                    break;
                }
                self.pos += 1;
                continue;
            }
            match t.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            end_byte = t.span.end;
            self.pos += 1;
        }
        if self.peek().is_some_and(|t| t.kind == TokenKind::Comma) {
            self.pos += 1;
        }
        let span = ByteSpan::new(name_span.start, end_byte);
        let parent = self.current_parent();
        self.push_entity(StructureEntity {
            kind: EntityKind::Field,
            name,
            parent,
            byte_span: span,
            name_span,
            line_span: self.line_idx.line_span(span),
            modifiers: Vec::new(),
        })?;
        Ok(())
    }

    fn try_consume_access_specifier(&mut self) -> bool {
        let Some(tok) = self.peek() else {
            return false;
        };
        if tok.kind != TokenKind::Ident {
            return false;
        }
        let text = self.text_of(tok);
        let access: Option<&'static str> = match text.as_ref() {
            "public" | "signals" | "Q_SIGNALS" => Some("public"),
            "protected" => Some("protected"),
            "private" => Some("private"),
            _ => None,
        };
        let Some(acc) = access else {
            return false;
        };
        // Check `public:` or Qt `public slots:` / `public Q_SLOTS:`.
        if self.peek_at(1).is_some_and(|t| t.kind == TokenKind::Colon) {
            self.pos += 2;
            self.set_current_record_access(acc);
            return true;
        }
        if self.peek_at(1).is_some_and(|t| {
            t.kind == TokenKind::Ident && matches!(self.text_of(t).as_ref(), "slots" | "Q_SLOTS")
        }) && self.peek_at(2).is_some_and(|t| t.kind == TokenKind::Colon)
        {
            self.pos += 3;
            self.set_current_record_access(acc);
            return true;
        }
        false
    }

    fn set_current_record_access(&mut self, access: &'static str) {
        if let Some(scope) = self
            .scopes
            .iter_mut()
            .rev()
            .find(|s| s.kind != ScopeKind::Transparent && s.kind.is_record())
        {
            scope.access = Some(access);
        }
    }

    fn parse_declaration(&mut self) -> Result<(), FileOutcome> {
        let decl_start = self.peek().map_or(0, |t| t.span.start);
        let mut specs = DeclSpecs::default();

        // Accumulate leading specifiers, `template<...>`, attributes, `extern "C" {`, etc.
        loop {
            self.skip_attributes()?;
            let Some(tok) = self.peek() else {
                return Ok(());
            };
            if tok.kind != TokenKind::Ident {
                break;
            }
            let word = self.text_of(tok);
            let is_cpp = self.is_cpp();
            match word.as_ref() {
                "template"
                    if is_cpp || self.peek_at(1).is_some_and(|t| t.kind == TokenKind::LAngle) =>
                {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind == TokenKind::LAngle) {
                        specs.is_template = true;
                        self.skip_angle_brackets()?;
                        // Optional C++20 `requires ...` clause before declaration.
                        self.skip_requires_clause()?;
                    } else {
                        // `template class Foo<int>;` / `template void bar(int);` (without `<...>`)
                        // is an explicit template instantiation, not a declaration.
                        specs.is_explicit_instantiation = true;
                    }
                }
                "extern" => {
                    self.pos += 1;
                    specs.is_extern = true;
                    if self.peek().is_some_and(|t| t.kind == TokenKind::StringLit) {
                        self.pos += 1;
                        if self.peek().is_some_and(|t| t.kind == TokenKind::LBrace) {
                            self.pos += 1;
                            self.push_scope(Scope {
                                kind: ScopeKind::Transparent,
                                entity_idx: None,
                                type_name: None,
                                access: None,
                                pending_typedef: None,
                                nested_ns_entities: Vec::new(),
                            })?;
                            return Ok(());
                        }
                    }
                }
                "export" if is_cpp => {
                    self.pos += 1;
                    specs.is_export = true;
                    if self.peek().is_some_and(|t| t.kind == TokenKind::LBrace) {
                        self.pos += 1;
                        self.push_scope(Scope {
                            kind: ScopeKind::Transparent,
                            entity_idx: None,
                            type_name: None,
                            access: None,
                            pending_typedef: None,
                            nested_ns_entities: Vec::new(),
                        })?;
                        return Ok(());
                    }
                }
                "typedef" => {
                    specs.is_typedef = true;
                    self.pos += 1;
                }
                "static" => {
                    specs.is_static = true;
                    self.pos += 1;
                }
                "inline" | "__inline" | "__inline__" | "__forceinline" => {
                    specs.is_inline = true;
                    self.pos += 1;
                }
                "const" | "__const" => {
                    specs.is_const = true;
                    self.pos += 1;
                }
                "constexpr" => {
                    specs.is_constexpr = true;
                    self.pos += 1;
                }
                "consteval" if is_cpp => {
                    specs.is_consteval = true;
                    self.pos += 1;
                }
                "constinit" if is_cpp => {
                    specs.is_constinit = true;
                    self.pos += 1;
                }
                "virtual" if is_cpp => {
                    specs.is_virtual = true;
                    self.pos += 1;
                }
                "explicit" if is_cpp => {
                    specs.is_explicit = true;
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    }
                }
                "mutable" if is_cpp => {
                    specs.is_mutable = true;
                    self.pos += 1;
                }
                "friend" if is_cpp => {
                    specs.is_friend = true;
                    self.pos += 1;
                }
                "volatile" | "register" | "thread_local" | "_Thread_local" | "__thread"
                | "_Noreturn" => {
                    self.pos += 1;
                }
                // Skip macro prefixes like `_Py_ANONYMOUS union {`, `FMT_API struct S {`,
                // `FMT_BEGIN_NAMESPACE \n FMT_BEGIN_EXPORT \n enum class color {`, or
                // `FMT_CONSTEXPR inline ...` right inside the specifier loop without losing sync!
                _ if self.is_macro_prefix_before_decl_keyword() => {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    }
                }
                // Standalone macro lines like `FMT_END_NAMESPACE` / `PyObject_HEAD` before `}`,
                // `#endif`, or a struct member on the next line.
                _ if !specs.any() && self.is_standalone_macro_before_decl() => {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    }
                    return Ok(());
                }
                _ => break,
            }
        }

        let Some(tok) = self.peek() else {
            return Ok(());
        };
        if tok.kind == TokenKind::Semi {
            self.pos += 1;
            return Ok(());
        }
        if tok.kind == TokenKind::RBrace {
            return Ok(());
        }

        // Handle `friend` declarations and C++ explicit template instantiations
        // (`template class Foo<int>;`, `extern template void bar<int>(int);`).
        if specs.is_friend || specs.is_explicit_instantiation {
            self.skip_statement_or_block()?;
            return Ok(());
        }

        if tok.kind == TokenKind::Ident {
            let kw = self.text_of(tok);
            let is_cpp = self.is_cpp();
            match kw.as_ref() {
                "namespace" if is_cpp => return self.parse_namespace(decl_start, &specs),
                "module" if is_cpp && self.scopes.is_empty() && self.looks_like_cpp20_module() => {
                    return self.parse_cpp20_module(decl_start, &specs);
                }
                "import" if is_cpp && self.scopes.is_empty() && self.looks_like_cpp20_import() => {
                    return self.parse_cpp20_import(decl_start);
                }
                "concept" if is_cpp => return self.parse_concept(decl_start, &specs),
                "using" if is_cpp => return self.parse_using(decl_start, &specs),
                "static_assert" | "_Static_assert" => {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    }
                    if self.peek().is_some_and(|t| t.kind == TokenKind::Semi) {
                        self.pos += 1;
                    }
                    return Ok(());
                }
                "class" if is_cpp => {
                    if self.try_parse_record_definition(decl_start, &specs)? {
                        return Ok(());
                    }
                }
                "struct" | "union" => {
                    if self.try_parse_record_definition(decl_start, &specs)? {
                        return Ok(());
                    }
                }
                "enum" if self.try_parse_enum_definition(decl_start, &specs)? => {
                    return Ok(());
                }
                _ => {}
            }
        }

        if specs.is_typedef {
            return self.parse_plain_typedef(decl_start);
        }

        self.parse_declarator_statement(decl_start, &specs)
    }

    /// Detect inline or line-leading macro prefixes before a declaration keyword, such as
    /// `_Py_ANONYMOUS union {`, `FMT_API struct S {`, `FMT_BEGIN_NAMESPACE\n FMT_BEGIN_EXPORT\n enum`,
    /// or `FMT_CONSTEXPR inline void f()`.
    fn is_macro_prefix_before_decl_keyword(&self) -> bool {
        let Some(tok) = self.peek() else {
            return false;
        };
        if tok.kind != TokenKind::Ident {
            return false;
        }
        let word = self.text_of(tok);
        if is_dialect_keyword(word.as_ref(), self.is_cpp()) {
            return false;
        }
        let mut next_idx = self.pos + 1;
        if self.tokens.get(next_idx).is_some_and(|t| t.kind == TokenKind::LParen) {
            let Some(after) =
                self.find_matching_delim(next_idx, TokenKind::LParen, TokenKind::RParen)
            else {
                return false;
            };
            next_idx = after;
        }
        let Some(next) = self.tokens.get(next_idx).copied() else {
            return false;
        };
        if next.kind != TokenKind::Ident {
            return false;
        }
        let next_word = self.text_of(next);
        // Any non-keyword identifier (e.g. `_Py_ANONYMOUS`, `FMT_API`) immediately before a
        // hard declaration-introducing keyword (note: excludes `const` so east-const `MyType const x`
        // stays intact!).
        if matches!(
            next_word.as_ref(),
            "namespace"
                | "template"
                | "class"
                | "struct"
                | "union"
                | "enum"
                | "typedef"
                | "using"
                | "concept"
                | "extern"
                | "virtual"
                | "explicit"
                | "export"
                | "friend"
        ) {
            return true;
        }
        // Macro-like (`ALL_CAPS` or `_Py_...`) prefix before `static`/`inline`/`constexpr`/`consteval`,
        // OR consecutive standalone ALL_CAPS macro lines like `FMT_BEGIN_NAMESPACE \n FMT_BEGIN_EXPORT`.
        let is_macro = is_macro_like_ident(word.as_ref()) || word.as_ref().starts_with("_Py_");
        if is_macro
            && matches!(
                next_word.as_ref(),
                "static" | "inline" | "__inline" | "__inline__" | "constexpr" | "consteval"
            )
        {
            return true;
        }
        if tok.line_start
            && next.line_start
            && is_macro_like_ident(word.as_ref())
            && is_macro_like_ident(next_word.as_ref())
        {
            return true;
        }
        false
    }

    /// Detect standalone macro lines like `FMT_BEGIN_NAMESPACE` or `PyObject_HEAD` that appear
    /// without a semicolon immediately before a real declaration on the next line.
    fn is_standalone_macro_before_decl(&self) -> bool {
        let Some(tok) = self.peek() else {
            return false;
        };
        if !tok.line_start || tok.kind != TokenKind::Ident {
            return false;
        }
        let word = self.text_of(tok);
        // Never skip real C/C++ type or declaration keywords!
        if is_dialect_keyword(word.as_ref(), self.is_cpp()) {
            return false;
        }
        // Look at the token immediately after `IDENT` (or `IDENT(...)`).
        let mut next_idx = self.pos + 1;
        let had_parens = if self.tokens.get(next_idx).is_some_and(|t| t.kind == TokenKind::LParen) {
            let Some(after) =
                self.find_matching_delim(next_idx, TokenKind::LParen, TokenKind::RParen)
            else {
                return false;
            };
            next_idx = after;
            true
        } else {
            false
        };
        let Some(next) = self.tokens.get(next_idx).copied() else {
            return false;
        };
        if !next.line_start {
            return false;
        }
        if next.kind == TokenKind::RBrace {
            return true;
        }
        // Preprocessor directives on the next line: e.g. `FMT_END_NAMESPACE \n #endif`.
        if matches!(
            next.kind,
            TokenKind::PreprocIf { .. }
                | TokenKind::PreprocElif
                | TokenKind::PreprocElse
                | TokenKind::PreprocEndif
                | TokenKind::PreprocInclude(_)
                | TokenKind::PreprocDefineObj(_)
                | TokenKind::PreprocDefineFn(_)
        ) {
            return true;
        }
        if next.kind != TokenKind::Ident {
            return false;
        }
        let next_word = self.text_of(next);
        // Hard declaration-starting keywords on the next line (at any scope).
        if matches!(
            next_word.as_ref(),
            "namespace"
                | "template"
                | "class"
                | "struct"
                | "union"
                | "enum"
                | "typedef"
                | "using"
                | "concept"
                | "public"
                | "private"
                | "protected"
                | "export"
                | "extern"
                | "static_assert"
                | "_Static_assert"
                | "friend"
        ) {
            return true;
        }
        // Inside a struct/class, `PyObject_HEAD` / `PyObject_VAR_HEAD` / `Q_OBJECT` /
        // `DISALLOW_COPY_AND_ASSIGN(X)` is followed on the next line by a type + member name
        // (i.e. NOT `(` or `;` or `,` or `=` directly after the next identifier unless that's
        // another member macro or constructor!). Specifically, if `word` is ALL_CAPS-like
        // (contains uppercase and no lowercase, or starts with `PyObject_`), treat it as a
        // standalone member macro line when followed on the next line by an identifier/type!
        if self.in_record()
            && !had_parens
            && (is_macro_like_ident(word.as_ref()) || word.as_ref().starts_with("PyObject_"))
        {
            return true;
        }
        false
    }

    fn find_matching_delim(
        &self,
        start: usize,
        open: TokenKind,
        close: TokenKind,
    ) -> Option<usize> {
        let mut depth = 0usize;
        let mut idx = start;
        while let Some(t) = self.tokens.get(idx) {
            if t.kind == open {
                depth += 1;
                if depth > MAX_NESTING_DEPTH {
                    return None;
                }
            } else if t.kind == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx + 1);
                }
            }
            idx += 1;
        }
        None
    }

    fn parse_namespace(&mut self, decl_start: usize, specs: &DeclSpecs) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `namespace`
        self.skip_attributes()?;

        // Anonymous `namespace { ... }`
        if self.peek().is_some_and(|t| t.kind == TokenKind::LBrace) {
            self.pos += 1;
            self.push_scope(Scope {
                kind: ScopeKind::Transparent,
                entity_idx: None,
                type_name: None,
                access: None,
                pending_typedef: None,
                nested_ns_entities: Vec::new(),
            })?;
            return Ok(());
        }

        // Collect segments for `namespace a::b::c {` or `namespace a = b::c;`
        let mut segments: Vec<(String, ByteSpan, bool)> = Vec::new();
        loop {
            let mut seg_inline = false;
            if self.peek().is_some_and(|t| self.is_ident(t, "inline")) {
                seg_inline = true;
                self.pos += 1;
            }
            self.skip_attributes()?;
            let Some(name_tok) = self.peek().filter(|t| t.kind == TokenKind::Ident) else {
                break;
            };
            segments.push((self.text_of(name_tok).into_owned(), name_tok.span, seg_inline));
            self.pos += 1;
            if self.peek().is_some_and(|t| t.kind == TokenKind::ColonColon) {
                self.pos += 1;
            } else {
                break;
            }
        }

        // Namespace alias `namespace foo = bar::baz;`
        if self.peek().is_some_and(|t| t.kind == TokenKind::Eq) {
            self.skip_to_semi()?;
            return Ok(());
        }

        if self.peek().is_some_and(|t| t.kind == TokenKind::LBrace) {
            let open_end = self.peek().map_or(decl_start, |t| t.span.end);
            self.pos += 1;
            let mut parent = self.current_parent();
            let mut created = Vec::with_capacity(segments.len());
            for (i, (name, name_span, seg_inline)) in segments.into_iter().enumerate() {
                let mut modifiers = Vec::new();
                if specs.is_export && i == 0 {
                    modifiers.push("export".to_owned());
                }
                if (specs.is_inline && i == 0) || seg_inline {
                    modifiers.push("inline".to_owned());
                }
                let span =
                    ByteSpan::new(if i == 0 { decl_start } else { name_span.start }, open_end);
                let idx = self.push_entity(StructureEntity {
                    kind: EntityKind::Namespace,
                    name,
                    parent,
                    byte_span: span,
                    name_span,
                    line_span: self.line_idx.line_span(span),
                    modifiers,
                })?;
                parent = Some(idx);
                created.push(idx);
            }
            self.push_scope(Scope {
                kind: ScopeKind::Namespace,
                entity_idx: created.last().copied(),
                type_name: None,
                access: None,
                pending_typedef: None,
                nested_ns_entities: created,
            })?;
        }
        Ok(())
    }

    fn looks_like_cpp20_module(&self) -> bool {
        match self.peek_at(1).map(|t| t.kind) {
            Some(TokenKind::Semi | TokenKind::Colon) => true,
            Some(TokenKind::Ident) => matches!(
                self.peek_at(2).map(|t| t.kind),
                Some(TokenKind::Semi | TokenKind::Dot | TokenKind::Colon | TokenKind::LBracket)
            ),
            _ => false,
        }
    }

    fn parse_cpp20_module(
        &mut self,
        decl_start: usize,
        specs: &DeclSpecs,
    ) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `module`
        // Global module fragment `module;`
        if self.peek().is_some_and(|t| t.kind == TokenKind::Semi) {
            self.pos += 1;
            return Ok(());
        }
        // Private module fragment `module :private;`
        if self.peek().is_some_and(|t| t.kind == TokenKind::Colon) {
            self.skip_to_semi()?;
            return Ok(());
        }
        let name_start = self.peek().map_or(decl_start, |t| t.span.start);
        let mut name = String::new();
        let mut name_end = name_start;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::Ident => {
                    name.push_str(&self.text_of(tok));
                    name_end = tok.span.end;
                    self.pos += 1;
                }
                TokenKind::Dot => {
                    name.push('.');
                    name_end = tok.span.end;
                    self.pos += 1;
                }
                TokenKind::Colon => {
                    name.push(':');
                    name_end = tok.span.end;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        self.skip_attributes()?;
        let end_byte = if self.peek().is_some_and(|t| t.kind == TokenKind::Semi) {
            let e = self.peek().map_or(name_end, |t| t.span.end);
            self.pos += 1;
            e
        } else {
            name_end
        };
        if !name.is_empty() {
            let mut modifiers = Vec::new();
            if specs.is_export {
                modifiers.push("export".to_owned());
            }
            modifiers.push("module".to_owned());
            let span = ByteSpan::new(decl_start, end_byte);
            self.push_entity(StructureEntity {
                kind: EntityKind::Namespace,
                name,
                parent: None,
                byte_span: span,
                name_span: ByteSpan::new(name_start, name_end),
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
        }
        Ok(())
    }

    fn looks_like_cpp20_import(&self) -> bool {
        match self.peek_at(1).map(|t| t.kind) {
            Some(TokenKind::LAngle | TokenKind::StringLit | TokenKind::Colon) => true,
            Some(TokenKind::Ident) => matches!(
                self.peek_at(2).map(|t| t.kind),
                Some(TokenKind::Semi | TokenKind::Dot | TokenKind::Colon | TokenKind::LBracket)
            ),
            _ => false,
        }
    }

    fn parse_cpp20_import(&mut self, decl_start: usize) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `import`
        let Some(tok) = self.peek() else {
            return Ok(());
        };
        let target = match tok.kind {
            TokenKind::LAngle => {
                let start = tok.span.start;
                self.pos += 1;
                while let Some(t) = self.peek() {
                    self.pos += 1;
                    if t.kind == TokenKind::RAngle {
                        break;
                    }
                    if t.kind == TokenKind::Semi {
                        return Ok(());
                    }
                }
                let end = self.tokens[self.pos - 1].span.end;
                self.text.get(start..end).unwrap_or("").to_owned()
            }
            TokenKind::StringLit => {
                let raw = self.text_of(tok);
                let inner = raw.trim_matches('"').to_owned();
                self.pos += 1;
                inner
            }
            TokenKind::Colon | TokenKind::Ident => {
                let mut s = String::new();
                while let Some(t) = self.peek() {
                    match t.kind {
                        TokenKind::Ident => {
                            s.push_str(&self.text_of(t));
                            self.pos += 1;
                        }
                        TokenKind::Dot => {
                            s.push('.');
                            self.pos += 1;
                        }
                        TokenKind::Colon => {
                            s.push(':');
                            self.pos += 1;
                        }
                        _ => break,
                    }
                }
                s
            }
            _ => return Ok(()),
        };
        let end_byte = self.skip_to_semi()?.unwrap_or(decl_start);
        if !target.is_empty() {
            self.push_relation(StructureRelation {
                kind: RelationKind::Imports,
                source: None,
                target,
                byte_span: ByteSpan::new(decl_start, end_byte),
            })?;
        }
        Ok(())
    }

    fn parse_concept(&mut self, decl_start: usize, specs: &DeclSpecs) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `concept`
        let Some(name_tok) = self.peek().filter(|t| t.kind == TokenKind::Ident) else {
            self.skip_to_semi()?;
            return Ok(());
        };
        let name = self.text_of(name_tok).into_owned();
        let name_span = name_tok.span;
        self.pos += 1;
        let end_byte = self.skip_to_semi()?.unwrap_or(name_span.end);
        let mut modifiers = vec!["concept".to_owned()];
        if specs.is_template {
            modifiers.push("template".to_owned());
        }
        if specs.is_export {
            modifiers.push("export".to_owned());
        }
        let span = ByteSpan::new(decl_start, end_byte);
        let parent = self.current_parent();
        self.push_entity(StructureEntity {
            kind: EntityKind::Trait,
            name,
            parent,
            byte_span: span,
            name_span,
            line_span: self.line_idx.line_span(span),
            modifiers,
        })?;
        Ok(())
    }

    fn parse_using(&mut self, decl_start: usize, specs: &DeclSpecs) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `using`
        if self.peek().is_some_and(|t| self.is_ident(t, "namespace")) {
            self.skip_to_semi()?;
            return Ok(());
        }
        let Some(name_tok) = self.peek().filter(|t| t.kind == TokenKind::Ident) else {
            self.skip_to_semi()?;
            return Ok(());
        };
        let save = self.pos;
        let name = self.text_of(name_tok).into_owned();
        let name_span = name_tok.span;
        self.pos += 1;
        self.skip_attributes()?;
        if self.peek().is_some_and(|t| t.kind == TokenKind::Eq) {
            let end_byte = self.skip_to_semi()?.unwrap_or(name_span.end);
            let mut modifiers = vec!["using".to_owned()];
            if specs.is_template {
                modifiers.push("template".to_owned());
            }
            if specs.is_export {
                modifiers.push("export".to_owned());
            }
            if let Some(acc) = self.enclosing_record_access() {
                modifiers.push(acc.to_owned());
            }
            let span = ByteSpan::new(decl_start, end_byte);
            let parent = self.current_parent();
            self.push_entity(StructureEntity {
                kind: EntityKind::TypeAlias,
                name,
                parent,
                byte_span: span,
                name_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            return Ok(());
        }
        // `using Base::member;` or `using enum E;` — not a type alias.
        self.pos = save;
        self.skip_to_semi()?;
        Ok(())
    }

    fn try_parse_record_definition(
        &mut self,
        decl_start: usize,
        specs: &DeclSpecs,
    ) -> Result<bool, FileOutcome> {
        let save = self.pos;
        let Some(kw_tok) = self.peek() else {
            return Ok(false);
        };
        let (entity_kind, scope_kind, default_access) = match self.text_of(kw_tok).as_ref() {
            "class" => (EntityKind::Class, ScopeKind::Class, "private"),
            "struct" => (EntityKind::Struct, ScopeKind::Struct, "public"),
            "union" => (EntityKind::Union, ScopeKind::Union, "public"),
            _ => return Ok(false),
        };
        self.pos += 1;
        self.skip_attributes()?;

        // Parse optional export-macro + tag name (including qualified `ns::Foo` and template
        // specialization `Foo<int>`).
        let mut tag_name: Option<(String, ByteSpan)> = None;
        let mut is_final = false;
        let mut look_name_tokens: Vec<(String, ByteSpan)> = Vec::new();
        while let Some(tok) = self.peek() {
            if tok.kind == TokenKind::Ident {
                let text = self.text_of(tok).into_owned();
                if text == "final" && !look_name_tokens.is_empty() {
                    is_final = true;
                    self.pos += 1;
                    break;
                }
                let mut full_name = text;
                let mut end_span = tok.span.end;
                let start_span = tok.span.start;
                self.pos += 1;
                while self.peek().is_some_and(|t| t.kind == TokenKind::ColonColon) {
                    self.pos += 1;
                    if let Some(seg) = self.peek().filter(|t| t.kind == TokenKind::Ident) {
                        full_name.push_str("::");
                        full_name.push_str(&self.text_of(seg));
                        end_span = seg.span.end;
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                look_name_tokens.push((full_name, ByteSpan::new(start_span, end_span)));
                self.skip_attributes()?;
                // Optional template specialization `struct Foo<int, T>`
                if self.peek().is_some_and(|t| t.kind == TokenKind::LAngle) {
                    if let Some(ang_end) = self.skip_angle_brackets()?
                        && let Some((last_name, last_span)) = look_name_tokens.last_mut()
                    {
                        let spec_text = self
                            .text
                            .get(last_span.end..ang_end)
                            .unwrap_or("")
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        last_name.push_str(&spec_text);
                        last_span.end = ang_end;
                    }
                    break;
                }
                if look_name_tokens.len() >= 4 {
                    break;
                }
            } else {
                break;
            }
        }
        // If `final` immediately follows template args:
        if !is_final && self.peek().is_some_and(|t| self.is_ident(t, "final")) {
            is_final = true;
            self.pos += 1;
        }
        if let Some(last) = look_name_tokens.pop() {
            tag_name = Some(last);
        }

        // Check what follows:
        // - `;` => forward declaration (skip unless `typedef`, which falls back to typedef parser)
        // - `:` or `{` => record definition!
        // - anything else => elaborated type specifier in a function/variable/typedef!
        let next_kind = self.peek().map(|t| t.kind);
        if next_kind == Some(TokenKind::Semi) && !specs.is_typedef {
            self.pos += 1;
            return Ok(true);
        }
        if !matches!(next_kind, Some(TokenKind::Colon | TokenKind::LBrace)) {
            self.pos = save;
            return Ok(false);
        }

        // Capture base-class clause tokens if `:` is present, verifying `{` follows!
        let base_start = if next_kind == Some(TokenKind::Colon) {
            self.pos += 1;
            let b_start = self.pos;
            let mut angle_depth = 0usize;
            let mut paren_depth = 0usize;
            while let Some(t) = self.peek() {
                match t.kind {
                    TokenKind::LBrace if angle_depth == 0 && paren_depth == 0 => break,
                    TokenKind::Semi if angle_depth == 0 && paren_depth == 0 => {
                        self.pos = save;
                        return Ok(false);
                    }
                    TokenKind::LAngle => {
                        angle_depth += 1;
                        self.pos += 1;
                    }
                    TokenKind::RAngle => {
                        angle_depth = angle_depth.saturating_sub(1);
                        self.pos += 1;
                    }
                    TokenKind::RShift => {
                        angle_depth = angle_depth.saturating_sub(2);
                        self.pos += 1;
                    }
                    TokenKind::LParen => {
                        paren_depth += 1;
                        self.pos += 1;
                    }
                    TokenKind::RParen => {
                        paren_depth = paren_depth.saturating_sub(1);
                        self.pos += 1;
                    }
                    _ => self.pos += 1,
                }
            }
            Some((b_start, self.pos))
        } else {
            None
        };

        let Some(open_brace) = self.peek().filter(|t| t.kind == TokenKind::LBrace) else {
            self.pos = save;
            return Ok(false);
        };
        self.pos += 1; // consume `{`

        let parent = self.current_parent();
        let mut modifiers = Vec::new();
        if specs.is_template {
            modifiers.push("template".to_owned());
        }
        if specs.is_export {
            modifiers.push("export".to_owned());
        }
        if is_final {
            modifiers.push("final".to_owned());
        }
        if specs.is_typedef {
            modifiers.push("typedef".to_owned());
        }
        if let Some(acc) = self.enclosing_record_access() {
            modifiers.push(acc.to_owned());
        }

        let (entity_idx, type_name, pending_typedef) = if let Some((name, name_span)) = tag_name {
            let short_name = name
                .rsplit("::")
                .next()
                .unwrap_or(&name)
                .split('<')
                .next()
                .unwrap_or(&name)
                .to_owned();
            let span = ByteSpan::new(decl_start, open_brace.span.end);
            let idx = self.push_entity(StructureEntity {
                kind: entity_kind,
                name,
                parent,
                byte_span: span,
                name_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            let pt = specs
                .is_typedef
                .then_some(PendingTypedef { start_byte: decl_start, anon_entity_idx: None });
            (Some(idx), Some(short_name), pt)
        } else if specs.is_typedef {
            // Anonymous `typedef struct { ... } Alias;` — reserve entity so inner fields
            // attach cleanly to `idx`; `handle_close_brace` fills the alias name.
            let span = ByteSpan::new(decl_start, open_brace.span.end);
            let idx = self.push_entity(StructureEntity {
                kind: entity_kind,
                name: String::new(),
                parent,
                byte_span: span,
                name_span: open_brace.span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            (
                Some(idx),
                None,
                Some(PendingTypedef { start_byte: decl_start, anon_entity_idx: Some(idx) }),
            )
        } else {
            // Anonymous non-typedef `struct { ... }` / `union { ... }`:
            // Inside a record, act as a transparent container so fields belong to the outer
            // struct/class! At file scope, still allow inner declarations without polluting parent.
            self.push_scope(Scope {
                kind: if self.in_record() { ScopeKind::Transparent } else { scope_kind },
                entity_idx: None,
                type_name: None,
                access: Some(default_access),
                pending_typedef: None,
                nested_ns_entities: Vec::new(),
            })?;
            return Ok(true);
        };

        if let (Some(idx), Some((b_start, b_end))) = (entity_idx, base_start) {
            self.emit_base_relations(idx, b_start, b_end)?;
        }

        self.push_scope(Scope {
            kind: scope_kind,
            entity_idx,
            type_name,
            access: Some(default_access),
            pending_typedef,
            nested_ns_entities: Vec::new(),
        })?;
        Ok(true)
    }

    fn emit_base_relations(
        &mut self,
        owner_idx: usize,
        start: usize,
        end: usize,
    ) -> Result<(), FileOutcome> {
        let mut i = start;
        while i < end {
            let mut angle_depth = 0usize;
            let mut paren_depth = 0usize;
            let item_start = i;
            while i < end {
                match self.tokens[i].kind {
                    TokenKind::Comma if angle_depth == 0 && paren_depth == 0 => break,
                    TokenKind::LAngle => angle_depth += 1,
                    TokenKind::RAngle => angle_depth = angle_depth.saturating_sub(1),
                    TokenKind::RShift => angle_depth = angle_depth.saturating_sub(2),
                    TokenKind::LParen => paren_depth += 1,
                    TokenKind::RParen => paren_depth = paren_depth.saturating_sub(1),
                    _ => {}
                }
                i += 1;
            }
            let item_end = i;
            if i < end && self.tokens[i].kind == TokenKind::Comma {
                i += 1;
            }
            // Trim leading `public`/`protected`/`private`/`virtual` qualifiers and trailing `...`.
            let mut s = item_start;
            while s < item_end {
                let t = self.tokens[s];
                if t.kind == TokenKind::Ident
                    && matches!(
                        self.text_of(t).as_ref(),
                        "public" | "protected" | "private" | "virtual"
                    )
                {
                    s += 1;
                } else {
                    break;
                }
            }
            let mut e = item_end;
            while e > s && self.tokens[e - 1].kind == TokenKind::Ellipsis {
                e -= 1;
            }
            if s < e {
                let span = ByteSpan::new(self.tokens[s].span.start, self.tokens[e - 1].span.end);
                let target = self
                    .text
                    .get(span.start..span.end)
                    .unwrap_or("")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !target.is_empty() {
                    self.push_relation(StructureRelation {
                        kind: RelationKind::Inherits,
                        source: Some(owner_idx),
                        target,
                        byte_span: span,
                    })?;
                }
            }
        }
        Ok(())
    }

    fn try_parse_enum_definition(
        &mut self,
        decl_start: usize,
        specs: &DeclSpecs,
    ) -> Result<bool, FileOutcome> {
        let save = self.pos;
        self.pos += 1; // consume `enum`
        let mut is_scoped = false;
        if self.peek().is_some_and(|t| self.is_ident(t, "class") || self.is_ident(t, "struct")) {
            is_scoped = true;
            self.pos += 1;
        }
        self.skip_attributes()?;
        let tag_name = if let Some(tok) = self.peek().filter(|t| t.kind == TokenKind::Ident) {
            let mut full = self.text_of(tok).into_owned();
            let start = tok.span.start;
            let mut end = tok.span.end;
            self.pos += 1;
            while self.peek().is_some_and(|t| t.kind == TokenKind::ColonColon) {
                self.pos += 1;
                if let Some(seg) = self.peek().filter(|t| t.kind == TokenKind::Ident) {
                    full.push_str("::");
                    full.push_str(&self.text_of(seg));
                    end = seg.span.end;
                    self.pos += 1;
                } else {
                    break;
                }
            }
            Some((full, ByteSpan::new(start, end)))
        } else {
            None
        };
        // Optional underlying type `: uint32_t`
        if self.peek().is_some_and(|t| t.kind == TokenKind::Colon) {
            self.pos += 1;
            while let Some(t) = self.peek() {
                if matches!(t.kind, TokenKind::LBrace | TokenKind::Semi) {
                    break;
                }
                self.pos += 1;
            }
        }

        if self.peek().is_some_and(|t| t.kind == TokenKind::Semi) && !specs.is_typedef {
            self.pos += 1;
            return Ok(true); // forward declaration `enum class E : int;`
        }
        let Some(open_brace) = self.peek().filter(|t| t.kind == TokenKind::LBrace) else {
            self.pos = save;
            return Ok(false);
        };
        self.pos += 1;

        let parent = self.current_parent();
        let mut modifiers = Vec::new();
        if is_scoped {
            modifiers.push("scoped".to_owned());
        }
        if specs.is_export {
            modifiers.push("export".to_owned());
        }
        if specs.is_typedef {
            modifiers.push("typedef".to_owned());
        }
        if let Some(acc) = self.enclosing_record_access() {
            modifiers.push(acc.to_owned());
        }

        let (entity_idx, pending_typedef) = if let Some((name, name_span)) = tag_name {
            let span = ByteSpan::new(decl_start, open_brace.span.end);
            let idx = self.push_entity(StructureEntity {
                kind: EntityKind::Enum,
                name,
                parent,
                byte_span: span,
                name_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            let pt = specs
                .is_typedef
                .then_some(PendingTypedef { start_byte: decl_start, anon_entity_idx: None });
            (Some(idx), pt)
        } else if specs.is_typedef {
            let span = ByteSpan::new(decl_start, open_brace.span.end);
            let idx = self.push_entity(StructureEntity {
                kind: EntityKind::Enum,
                name: String::new(),
                parent,
                byte_span: span,
                name_span: open_brace.span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            (Some(idx), Some(PendingTypedef { start_byte: decl_start, anon_entity_idx: Some(idx) }))
        } else {
            // Anonymous enum `enum { A = 1, B = 2 };`: emit enumerators under enclosing parent!
            (None, None)
        };

        self.push_scope(Scope {
            kind: ScopeKind::Enum,
            entity_idx,
            type_name: None,
            access: None,
            pending_typedef,
            nested_ns_entities: Vec::new(),
        })?;
        Ok(true)
    }

    fn parse_plain_typedef(&mut self, decl_start: usize) -> Result<(), FileOutcome> {
        let mut declarator_ranges: Vec<(usize, usize)> = Vec::new();
        let mut item_start = self.pos;
        let mut depth = 0usize;
        let mut angle_depth = 0usize;
        let mut semi_end = decl_start;

        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::Comma if depth == 0 && angle_depth == 0 => {
                    declarator_ranges.push((item_start, self.pos));
                    self.pos += 1;
                    item_start = self.pos;
                }
                TokenKind::Semi if depth == 0 && angle_depth == 0 => {
                    declarator_ranges.push((item_start, self.pos));
                    semi_end = tok.span.end;
                    self.pos += 1;
                    break;
                }
                TokenKind::RBrace if depth == 0 => {
                    declarator_ranges.push((item_start, self.pos));
                    semi_end = tok.span.start;
                    break;
                }
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                    self.pos += 1;
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                    self.pos += 1;
                }
                TokenKind::LAngle if depth == 0 => {
                    angle_depth += 1;
                    self.pos += 1;
                }
                TokenKind::RAngle if depth == 0 => {
                    angle_depth = angle_depth.saturating_sub(1);
                    self.pos += 1;
                }
                TokenKind::RShift if depth == 0 => {
                    angle_depth = angle_depth.saturating_sub(2);
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }

        let parent = self.current_parent();
        let access = self.enclosing_record_access();
        for (start, end) in declarator_ranges {
            if let Some((name, name_span)) = self.extract_declarator_name(start, end) {
                let mut modifiers = vec!["typedef".to_owned()];
                if let Some(acc) = access {
                    modifiers.push(acc.to_owned());
                }
                let span = ByteSpan::new(decl_start, semi_end);
                self.push_entity(StructureEntity {
                    kind: EntityKind::TypeAlias,
                    name,
                    parent,
                    byte_span: span,
                    name_span,
                    line_span: self.line_idx.line_span(span),
                    modifiers,
                })?;
            }
        }
        Ok(())
    }

    fn parse_declarator_statement(
        &mut self,
        decl_start: usize,
        specs: &DeclSpecs,
    ) -> Result<(), FileOutcome> {
        let header_start = self.pos;
        let in_rec = self.in_record();

        // Scan up to the first top-level `;`, `{`, or `=` (tracking `(...)` groups so we can
        // distinguish functions, constructors, destructors, operators, `PyAPI_FUNC(Ret) f(...)`,
        // function-pointer variables/fields `int (*cb)(int)`, direct-init variables, and macro calls).
        let mut top_parens: Vec<(usize, usize)> = Vec::new();
        let mut depth = 0usize;
        let mut angle_depth = 0usize;
        let mut term: Option<TokenKind> = None;

        while let Some(tok) = self.peek() {
            if depth == 0 && angle_depth == 0 {
                // `operator=` has `TokenKind::Eq` as part of the operator name, NOT as an
                // initializer or `= default` / `= delete` terminator!
                if tok.kind == TokenKind::Eq && self.prev_is_operator_kw() {
                    self.pos += 1;
                    continue;
                }
                match tok.kind {
                    TokenKind::Semi | TokenKind::LBrace | TokenKind::Eq => {
                        term = Some(tok.kind);
                        break;
                    }
                    TokenKind::RBrace => break,
                    TokenKind::PreprocIf { .. }
                    | TokenKind::PreprocElif
                    | TokenKind::PreprocElse
                    | TokenKind::PreprocEndif
                    | TokenKind::PreprocInclude(_)
                    | TokenKind::PreprocDefineObj(_)
                    | TokenKind::PreprocDefineFn(_) => {
                        // A preprocessor directive inside an unfinished declaration header:
                        // handle `#if`/`#endif` transparently or stop if header is empty.
                        if self.pos == header_start {
                            return Ok(());
                        }
                        self.try_handle_preproc(tok)?;
                        continue;
                    }
                    TokenKind::LParen => {
                        let p_open = self.pos;
                        let Some(p_after) =
                            self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?
                        else {
                            break;
                        };
                        top_parens.push((p_open, p_after));
                        continue;
                    }
                    TokenKind::LBracket => {
                        self.skip_balanced(TokenKind::LBracket, TokenKind::RBracket)?;
                        continue;
                    }
                    // Member initializer list `: x_(x), y_{y} {` after a constructor parameter list!
                    TokenKind::Colon
                        if !top_parens.is_empty() && !self.looks_like_bitfield_colon() =>
                    {
                        // Advance through member initializer list until `{` or `;`.
                        self.skip_member_init_list()?;
                        term = self.peek().map(|t| t.kind);
                        break;
                    }
                    _ => {}
                }
            }
            match tok.kind {
                TokenKind::LAngle if depth == 0 && !self.prev_is_operator_kw() => {
                    // Only treat `<` as template arg open when preceded by an identifier or `>`
                    // (avoiding `operator<` confusion).
                    if self.pos > header_start
                        && matches!(
                            self.tokens[self.pos - 1].kind,
                            TokenKind::Ident | TokenKind::RAngle | TokenKind::RShift
                        )
                    {
                        angle_depth += 1;
                    }
                }
                TokenKind::RAngle if depth == 0 && angle_depth > 0 => {
                    angle_depth -= 1;
                }
                TokenKind::RShift if depth == 0 && angle_depth > 0 => {
                    angle_depth = angle_depth.saturating_sub(2);
                }
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            self.pos += 1;
        }

        let header_end = self.pos;

        // Detect K&R C function definition: `int foo(a, b) int a; int b; { ... }`
        let mut is_knr_def = false;
        if term == Some(TokenKind::Semi)
            && !in_rec
            && !top_parens.is_empty()
            && self.looks_like_knr_params(&top_parens)
        {
            let save_pos = self.pos;
            if self.try_skip_knr_decls_to_brace()? {
                term = Some(TokenKind::LBrace);
                is_knr_def = true;
            } else {
                self.pos = save_pos;
            }
        }

        // Check whether this header represents a function/method/constructor/destructor/operator!
        if let Some(fn_info) = self.classify_callable_header(
            (header_start, header_end),
            &top_parens,
            term,
            in_rec,
            is_knr_def,
            specs,
        ) {
            let (end_byte, extra_mod) = match term {
                Some(TokenKind::LBrace) => {
                    let body_end = self.skip_function_body()?;
                    (body_end, None)
                }
                Some(TokenKind::Eq) => {
                    // `= 0;`, `= default;`, `= delete;`
                    self.pos += 1;
                    let eq_mod = self.peek().and_then(|t| match t.kind {
                        TokenKind::Number if self.text_of(t).as_ref() == "0" => {
                            Some("pure_virtual")
                        }
                        TokenKind::Ident if self.text_of(t).as_ref() == "default" => {
                            Some("default")
                        }
                        TokenKind::Ident if self.text_of(t).as_ref() == "delete" => Some("delete"),
                        _ => None,
                    });
                    let end = self.skip_to_semi()?.unwrap_or(fn_info.name_span.end);
                    (end, eq_mod)
                }
                Some(TokenKind::Semi) => {
                    let end = self.peek().map_or(fn_info.name_span.end, |t| t.span.end);
                    self.pos += 1;
                    let proto_mod = Some("prototype");
                    (end, proto_mod)
                }
                _ => (fn_info.name_span.end, None),
            };

            let mut modifiers = fn_info.modifiers;
            if let Some(m) = extra_mod
                && !modifiers.iter().any(|existing| existing == m)
            {
                modifiers.push(m.to_owned());
            }
            let span = ByteSpan::new(decl_start, end_byte);
            let parent = self.current_parent();
            self.push_entity(StructureEntity {
                kind: fn_info.kind,
                name: fn_info.name,
                parent,
                byte_span: span,
                name_span: fn_info.name_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            return Ok(());
        }

        // Not a callable: either a class/struct/union data member (`Field`), a file/namespace
        // constant (`Constant`), or a non-const global variable / macro call (skip cleanly).
        self.pos = header_start;
        if in_rec {
            let parent = self.current_parent();
            let mut mods = collect_data_modifiers(specs, self.enclosing_record_access());
            // Note: emit `static` `const`/`constexpr`/`constinit` class members as `Constant`
            // (matching Clang `VarDecl` and Rust associated `const`) and regular members as `Field`.
            let is_const_member =
                specs.is_static && (specs.is_const || specs.is_constexpr || specs.is_constinit);
            if is_const_member {
                self.parse_data_declarator_list(decl_start, parent, EntityKind::Constant, &mods)?;
            } else {
                // Check if `const` appeared inside type tokens (e.g., `static const int kX = 1;`).
                if specs.is_const && !mods.iter().any(|m| m == "const") {
                    mods.push("const".to_owned());
                }
                self.parse_field_declarator_list(decl_start, parent, &mods)?;
            }
            return Ok(());
        }

        // At file / namespace scope: emit `Constant` for `const`/`constexpr`/`constinit`
        // declarations (excluding standalone macro invocations).
        let is_const_decl = specs.is_const
            || specs.is_constexpr
            || specs.is_constinit
            || self.tokens[header_start..header_end].iter().any(|t| {
                t.kind == TokenKind::Ident
                    && matches!(self.text_of(*t).as_ref(), "const" | "constexpr" | "constinit")
            });
        if is_const_decl && !is_macro_invocation_only(header_start, header_end, &top_parens) {
            let parent = self.current_parent();
            let mods = collect_data_modifiers(specs, None);
            self.parse_data_declarator_list(decl_start, parent, EntityKind::Constant, &mods)?;
            return Ok(());
        }

        // Mutable global variable or macro invocation: skip statement cleanly.
        self.skip_to_semi()?;
        Ok(())
    }

    fn parse_field_declarator_list(
        &mut self,
        decl_start: usize,
        parent: Option<usize>,
        modifiers: &[String],
    ) -> Result<Option<usize>, FileOutcome> {
        self.parse_data_declarator_list(decl_start, parent, EntityKind::Field, modifiers)
    }

    fn parse_data_declarator_list(
        &mut self,
        decl_start: usize,
        parent: Option<usize>,
        kind: EntityKind,
        modifiers: &[String],
    ) -> Result<Option<usize>, FileOutcome> {
        let mut items: Vec<(String, ByteSpan)> = Vec::new();
        let mut item_start = self.pos;
        let mut item_name_end: Option<usize> = None;
        let mut depth = 0usize;
        let mut angle_depth = 0usize;
        let mut semi_end: Option<usize> = None;

        while let Some(tok) = self.peek() {
            if depth == 0 && angle_depth == 0 {
                match tok.kind {
                    TokenKind::Eq | TokenKind::Colon if item_name_end.is_none() => {
                        item_name_end = Some(self.pos);
                        self.pos += 1;
                        continue;
                    }
                    TokenKind::LBrace if item_name_end.is_none() => {
                        // C++ brace initializer `int x{42};`
                        item_name_end = Some(self.pos);
                        self.skip_balanced(TokenKind::LBrace, TokenKind::RBrace)?;
                        continue;
                    }
                    TokenKind::Comma => {
                        let name_slice_end = item_name_end.unwrap_or(self.pos);
                        if let Some(pair) = self.extract_declarator_name(item_start, name_slice_end)
                        {
                            items.push(pair);
                        }
                        self.pos += 1;
                        item_start = self.pos;
                        item_name_end = None;
                        continue;
                    }
                    TokenKind::Semi => {
                        let name_slice_end = item_name_end.unwrap_or(self.pos);
                        if let Some(pair) = self.extract_declarator_name(item_start, name_slice_end)
                        {
                            items.push(pair);
                        }
                        semi_end = Some(tok.span.end);
                        self.pos += 1;
                        break;
                    }
                    TokenKind::RBrace => {
                        break;
                    }
                    _ => {}
                }
            }
            match tok.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                TokenKind::LAngle if depth == 0 && item_name_end.is_none() => {
                    angle_depth += 1;
                }
                TokenKind::RAngle if depth == 0 && angle_depth > 0 => {
                    angle_depth -= 1;
                }
                TokenKind::RShift if depth == 0 && angle_depth > 0 => {
                    angle_depth = angle_depth.saturating_sub(2);
                }
                _ => {}
            }
            self.pos += 1;
        }

        let end_byte = semi_end.unwrap_or_else(|| self.peek().map_or(decl_start, |t| t.span.start));
        for (name, name_span) in items {
            if is_dialect_keyword(&name, self.is_cpp()) {
                continue;
            }
            let span = ByteSpan::new(decl_start, end_byte);
            self.push_entity(StructureEntity {
                kind,
                name,
                parent,
                byte_span: span,
                name_span,
                line_span: self.line_idx.line_span(span),
                modifiers: modifiers.to_vec(),
            })?;
        }
        Ok(semi_end)
    }

    /// Extract the declared identifier name from a non-callable declarator token slice,
    /// handling arrays (`arr[16]`), pointers (`*ptr`), function pointers (`int (*cb)(int)`),
    /// and member pointers (`int (Cls::*mp)(int)`).
    fn extract_declarator_name(&self, start: usize, end: usize) -> Option<(String, ByteSpan)> {
        if start >= end {
            return None;
        }
        // Check for parenthesized pointer declarator `(*name)` / `(Cls::*name)` followed by `(` or `[`.
        let mut i = start;
        let mut paren_depth = 0usize;
        let mut bracket_depth = 0usize;
        let mut angle_depth = 0usize;
        let mut last_ident: Option<(String, ByteSpan)> = None;

        while i < end {
            let tok = self.tokens[i];
            if paren_depth == 0 && bracket_depth == 0 && angle_depth == 0 {
                if tok.kind == TokenKind::LParen {
                    if let Some(after) =
                        self.find_matching_delim(i, TokenKind::LParen, TokenKind::RParen)
                        && after <= end
                    {
                        // Check if this `(...)` contains `*` (function pointer / array pointer).
                        let has_star =
                            self.tokens[i + 1..after - 1].iter().any(|t| t.kind == TokenKind::Star);
                        if has_star
                            && let Some(inner) = self.extract_declarator_name(i + 1, after - 1)
                        {
                            return Some(inner);
                        }
                        // Otherwise e.g. C++ direct-init `Foo x(10);` — only stop before `(` when
                        // nothing follows `)` (so macro-wrapped types like
                        // `_Py_ALIGNED_DEF(8, uintptr_t) ob_tid;` still advance to `ob_tid`!).
                        if last_ident.is_some() && after == end {
                            return last_ident;
                        }
                        i = after;
                        continue;
                    }
                } else if tok.kind == TokenKind::LBracket {
                    // Array dimension `[...]` follows the declarator name.
                    if let Some(after) =
                        self.find_matching_delim(i, TokenKind::LBracket, TokenKind::RBracket)
                    {
                        i = after;
                        continue;
                    }
                } else if tok.kind == TokenKind::LAngle {
                    angle_depth += 1;
                    i += 1;
                    continue;
                } else if tok.kind == TokenKind::Ident {
                    let word = self.text_of(tok);
                    let is_type_kw = matches!(
                        word.as_ref(),
                        "const"
                            | "volatile"
                            | "restrict"
                            | "__restrict"
                            | "__restrict__"
                            | "struct"
                            | "union"
                            | "enum"
                            | "unsigned"
                            | "signed"
                            | "short"
                            | "long"
                            | "int"
                            | "char"
                            | "void"
                            | "float"
                            | "double"
                            | "bool"
                            | "_Bool"
                            | "auto"
                            | "__attribute__"
                            | "__declspec"
                    ) || (self.is_cpp()
                        && matches!(word.as_ref(), "class" | "typename"));
                    if !is_type_kw {
                        last_ident = Some((word.into_owned(), tok.span));
                    }
                    i += 1;
                    continue;
                }
            }
            match tok.kind {
                TokenKind::LParen => paren_depth += 1,
                TokenKind::RParen => paren_depth = paren_depth.saturating_sub(1),
                TokenKind::LBracket => bracket_depth += 1,
                TokenKind::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
                TokenKind::LAngle if paren_depth == 0 && bracket_depth == 0 => angle_depth += 1,
                TokenKind::RAngle if paren_depth == 0 && bracket_depth == 0 => {
                    angle_depth = angle_depth.saturating_sub(1);
                }
                TokenKind::RShift if paren_depth == 0 && bracket_depth == 0 => {
                    angle_depth = angle_depth.saturating_sub(2);
                }
                _ => {}
            }
            i += 1;
        }
        last_ident
    }

    fn classify_callable_header(
        &self,
        (start, end): (usize, usize),
        top_parens: &[(usize, usize)],
        term: Option<TokenKind>,
        in_rec: bool,
        is_knr_def: bool,
        specs: &DeclSpecs,
    ) -> Option<CallableInfo> {
        if top_parens.is_empty() {
            return None;
        }
        // Only `{`, `;`, or `=` (`= 0;`, `= default;`, `= delete;`) can end a callable header.
        if !matches!(term, Some(TokenKind::LBrace | TokenKind::Semi | TokenKind::Eq)) {
            return None;
        }
        // If `=`, verify it is `= 0`, `= default`, or `= delete`, NOT a variable initializer
        // like `int (*fp)(int) = my_fn;` or `PyAPI_DATA(int) x = 1;`!
        if term == Some(TokenKind::Eq) {
            let next = self.tokens.get(self.pos + 1)?;
            let ok = (next.kind == TokenKind::Number && self.text_of(*next).as_ref() == "0")
                || (next.kind == TokenKind::Ident
                    && matches!(self.text_of(*next).as_ref(), "default" | "delete"));
            if !ok {
                return None;
            }
        }

        // Check for function-returning-function-pointer: `void (*signal(int, void (*)(int)))(int)`
        // vs function-pointer field/variable: `int (*callback)(int)`.
        // Pick the parameter-list paren group:
        // - For `operator()(...)`: the first `()` is the operator name itself, the second `(...)`
        //   is the parameter list!
        // - For `PyAPI_FUNC(PyObject *) Py_GetConstant(unsigned int id)`: `top_parens[0]` is
        //   `(PyObject *)` (return-type macro), `top_parens[1]` is `(unsigned int id)` (params)!
        // - For `int (*callback)(int)`: `top_parens[0]` has `*` inside and NO inner `(...)`
        //   after the identifier -> NOT a function, it's a function-pointer variable/field!
        // - For `void (*signal(int))(int)`: `top_parens[0]` has `*signal(int)` (an inner `(...)`
        //   immediately after `signal`) -> IT IS function `signal`!
        let mut param_paren_idx: Option<usize> = None;
        let mut fn_ptr_return_name: Option<(String, ByteSpan)> = None;

        for (idx, &(p_open, p_after)) in top_parens.iter().enumerate() {
            // Skip `()` belonging to `operator()`!
            if p_open > start && self.is_ident(self.tokens[p_open - 1], "operator") {
                continue;
            }
            // Skip attribute parens `__attribute__((...))` / `__declspec(...)` / `noexcept(...)` /
            // `alignas(...)` / `explicit(...)` / `decltype(...)`!
            if p_open > start
                && self.tokens[p_open - 1].kind == TokenKind::Ident
                && matches!(
                    self.text_of(self.tokens[p_open - 1]).as_ref(),
                    "__attribute__"
                        | "__declspec"
                        | "noexcept"
                        | "alignas"
                        | "_Alignas"
                        | "explicit"
                        | "decltype"
                        | "sizeof"
                        | "typeof"
                        | "__typeof__"
                )
            {
                continue;
            }
            // Check for `(*name)(args)` vs `(*name(args))(ret_args)` vs parenthesized function
            // declarator name `int (test::fileno)(FILE *stream)` (macro-suppression idiom).
            if idx + 1 < top_parens.len() && top_parens[idx + 1].0 == p_after {
                let inner_has_star =
                    self.tokens[p_open + 1..p_after - 1].iter().any(|t| t.kind == TokenKind::Star);
                if inner_has_star {
                    if let Some(found) = self.extract_fn_returning_fn_ptr(p_open + 1, p_after - 1) {
                        fn_ptr_return_name = Some(found);
                        param_paren_idx = Some(idx);
                        break;
                    }
                    // Plain function pointer variable or field `int (*cb)(int);` -> NOT callable!
                    return None;
                }
                if let Some(paren_name) =
                    self.extract_parenthesized_callable_name(p_open + 1, p_after - 1)
                {
                    fn_ptr_return_name = Some(paren_name);
                    param_paren_idx = Some(idx + 1);
                    break;
                }
            }
            // Check if this paren group is a return-type macro wrapper like
            // `PyAPI_FUNC(PyObject *) Py_GetConstant(int)` where ANOTHER identifier + `(...)` follows!
            if idx + 1 < top_parens.len() {
                let next_open = top_parens[idx + 1].0;
                if next_open > p_after
                    && self.tokens[p_after..next_open].iter().any(|t| {
                        t.kind == TokenKind::Ident
                            && !is_post_param_qualifier(self.text_of(*t).as_ref())
                    })
                {
                    // Check we're not past a `->` trailing return type!
                    let has_arrow_between =
                        self.tokens[p_after..next_open].iter().any(|t| t.kind == TokenKind::Arrow);
                    if !has_arrow_between {
                        continue;
                    }
                }
            }
            param_paren_idx = Some(idx);
            break;
        }

        let param_idx = param_paren_idx?;
        let (p_open, p_after) = top_parens[param_idx];

        let (name, name_span, name_start_idx) = if let Some((n, sp)) = fn_ptr_return_name {
            (n, sp, p_open)
        } else {
            self.extract_callable_name(start, p_open)?
        };

        // Reject control-flow or non-declaration keywords that could never be function names.
        if is_non_callable_keyword(&name) {
            return None;
        }

        // For `;`-terminated declarations (prototypes, NOT `{ ... }` definitions), distinguish
        // real declarations from macro invocations (`_Py_DECLARE_STR(a, "b");`,
        // `DISALLOW_COPY_AND_ASSIGN(App);`) and direct-initialized variables (`Foo x(10, 0);`).
        if term == Some(TokenKind::Semi) && !is_knr_def {
            let has_return_type_tokens = name_start_idx > start || specs.any();
            let is_ctor_or_dtor = in_rec
                && (name.starts_with('~')
                    || self.enclosing_record_type_name() == Some(name.as_str()));
            // Reject bare `MACRO_CALL(args);` with no preceding return type (unless ctor/dtor).
            if !has_return_type_tokens && !is_ctor_or_dtor {
                return None;
            }
            // Reject direct-initialized variables like `std::vector<int> v(10, 0);` or
            // `Foo bar("hello");`: check whether parameter list looks like call arguments!
            if !self.params_look_like_declaration(p_open + 1, p_after - 1) {
                return None;
            }
        }

        // Verify post-parameter tokens (between `p_after` and `end`) are valid callable suffixes
        // (`const`, `volatile`, `noexcept`, `override`, `final`, `&`, `&&`, `-> Type`, `requires`,
        // attributes, or macro qualifiers) rather than a binary expression!
        let mut modifiers = Vec::new();
        if let Some(acc) = self.enclosing_record_access() {
            modifiers.push(acc.to_owned());
        }
        if specs.is_template {
            modifiers.push("template".to_owned());
        }
        if specs.is_export {
            modifiers.push("export".to_owned());
        }
        if specs.is_static {
            modifiers.push("static".to_owned());
        }
        if specs.is_inline {
            modifiers.push("inline".to_owned());
        }
        if specs.is_extern {
            modifiers.push("extern".to_owned());
        }
        if specs.is_virtual {
            modifiers.push("virtual".to_owned());
        }
        if specs.is_explicit {
            modifiers.push("explicit".to_owned());
        }
        if specs.is_constexpr {
            modifiers.push("constexpr".to_owned());
        }
        if specs.is_consteval {
            modifiers.push("consteval".to_owned());
        }

        // Inspect post-parameter qualifiers.
        let mut j = p_after;
        while j < end {
            let t = self.tokens[j];
            if t.kind == TokenKind::Arrow {
                // Trailing return type `-> RetType` — stop checking post qualifiers here.
                break;
            }
            if t.kind == TokenKind::Ident {
                match self.text_of(t).as_ref() {
                    "const" => push_unique(&mut modifiers, "const"),
                    "noexcept" => push_unique(&mut modifiers, "noexcept"),
                    "override" => push_unique(&mut modifiers, "override"),
                    "final" => push_unique(&mut modifiers, "final"),
                    "requires" => break,
                    _ => {}
                }
            }
            j += 1;
        }

        // Determine EntityKind: Constructor, Method, or Function.
        let kind = if in_rec {
            if name.starts_with('~') {
                push_unique(&mut modifiers, "destructor");
                EntityKind::Method
            } else if self.enclosing_record_type_name() == Some(name.as_str())
                && name_start_idx == start
            {
                EntityKind::Constructor
            } else {
                EntityKind::Method
            }
        } else if name.contains("::") {
            push_unique(&mut modifiers, "out_of_line");
            let parts: Vec<&str> = name.split("::").collect();
            let last = parts.last().copied().unwrap_or("");
            let prev = if parts.len() >= 2 { parts[parts.len() - 2] } else { "" };
            let prev_base = prev.split('<').next().unwrap_or(prev);
            let last_base = last.split('<').next().unwrap_or(last);
            if last_base.starts_with('~') {
                push_unique(&mut modifiers, "destructor");
                EntityKind::Method
            } else if !prev_base.is_empty() && prev_base == last_base {
                EntityKind::Constructor
            } else {
                EntityKind::Method
            }
        } else {
            EntityKind::Function
        };

        Some(CallableInfo { kind, name, name_span, modifiers })
    }

    fn extract_parenthesized_callable_name(
        &self,
        start: usize,
        end: usize,
    ) -> Option<(String, ByteSpan)> {
        // Matches `(foo)` or `(ns::foo)` — pure identifier/qualified-identifier inside parens
        // used in C/C++ to suppress function-like macro expansion of the function name.
        if start >= end {
            return None;
        }
        let mut saw_ident = false;
        for &t in &self.tokens[start..end] {
            match t.kind {
                TokenKind::Ident => saw_ident = true,
                TokenKind::ColonColon | TokenKind::Tilde => {}
                _ => return None,
            }
        }
        if !saw_ident || self.tokens[end - 1].kind != TokenKind::Ident {
            return None;
        }
        let span = ByteSpan::new(self.tokens[start].span.start, self.tokens[end - 1].span.end);
        let raw = self.text.get(span.start..span.end).unwrap_or("");
        let name = normalize_callable_name(raw);
        if name.is_empty() || is_dialect_keyword(&name, self.is_cpp()) {
            return None;
        }
        Some((name, span))
    }

    fn extract_fn_returning_fn_ptr(&self, start: usize, end: usize) -> Option<(String, ByteSpan)> {
        // Look for `ident(` inside `(*ident(params))`.
        let mut i = start;
        while i + 1 < end {
            if self.tokens[i].kind == TokenKind::Ident
                && self.tokens[i + 1].kind == TokenKind::LParen
            {
                let name = self.text_of(self.tokens[i]).into_owned();
                if !is_dialect_keyword(&name, self.is_cpp()) {
                    return Some((name, self.tokens[i].span));
                }
            }
            i += 1;
        }
        None
    }

    /// Extract the callable name immediately preceding its parameter `(` at `p_open`.
    /// Handles plain names (`foo`), destructors (`~Foo`), operators (`operator==`, `operator()`,
    /// `operator[]`, `operator new`, `operator bool`), and qualified names (`ns::Cls<T>::bar`).
    fn extract_callable_name(
        &self,
        header_start: usize,
        p_open: usize,
    ) -> Option<(String, ByteSpan, usize)> {
        if p_open <= header_start {
            return None;
        }

        // First check if an `operator` keyword appears before `p_open` (possibly qualified
        // like `ns::Cls::operator==`, `operator()`, `operator[]`, `operator bool`).
        let mut op_pos: Option<usize> = None;
        let mut k = p_open;
        while k > header_start {
            k -= 1;
            let t = self.tokens[k];
            if t.kind == TokenKind::Ident && self.text_of(t).as_ref() == "operator" {
                op_pos = Some(k);
                break;
            }
            // Don't cross unrelated parens/braces unless it's `operator()` or `operator[]`.
            if matches!(t.kind, TokenKind::Semi | TokenKind::Comma | TokenKind::LBrace) {
                break;
            }
        }
        if let Some(op_idx) = op_pos {
            let qual_start = self.walk_back_qualifier(header_start, op_idx);
            let span =
                ByteSpan::new(self.tokens[qual_start].span.start, self.tokens[p_open - 1].span.end);
            let raw = self.text.get(span.start..span.end).unwrap_or("");
            let name = normalize_callable_name(raw);
            return Some((name, span, qual_start));
        }

        // Skip optional template argument list on a template-id function name: `foo<int>(...)`
        // (rare in declarations, common in specializations `template<> void foo<int>(int)`).
        let mut name_end_idx = p_open - 1;
        if matches!(self.tokens[name_end_idx].kind, TokenKind::RAngle | TokenKind::RShift)
            && let Some(ang_open) = self.walk_back_angle_brackets(header_start, name_end_idx)
            && ang_open > header_start
        {
            name_end_idx = ang_open - 1;
        }

        let name_tok = self.tokens[name_end_idx];
        if name_tok.kind != TokenKind::Ident {
            return None;
        }

        let mut name_start_idx = name_end_idx;
        // Destructor `~Foo`
        if name_start_idx > header_start && self.tokens[name_start_idx - 1].kind == TokenKind::Tilde
        {
            name_start_idx -= 1;
        }
        // Optional nested-name-specifier `ns::Cls<T>::`
        name_start_idx = self.walk_back_qualifier(header_start, name_start_idx);

        let span = ByteSpan::new(
            self.tokens[name_start_idx].span.start,
            self.tokens[name_end_idx].span.end,
        );
        let raw = self.text.get(span.start..span.end).unwrap_or("");
        let name = normalize_callable_name(raw);
        if name.is_empty() {
            return None;
        }
        Some((name, span, name_start_idx))
    }

    fn walk_back_qualifier(&self, floor: usize, mut idx: usize) -> usize {
        while idx >= floor + 2 && self.tokens[idx - 1].kind == TokenKind::ColonColon {
            let mut prev = idx - 2;
            if matches!(self.tokens[prev].kind, TokenKind::RAngle | TokenKind::RShift) {
                if let Some(ang_open) = self.walk_back_angle_brackets(floor, prev)
                    && ang_open > floor
                {
                    prev = ang_open - 1;
                } else {
                    break;
                }
            }
            if self.tokens[prev].kind == TokenKind::Ident {
                idx = prev;
            } else {
                break;
            }
        }
        idx
    }

    fn walk_back_angle_brackets(&self, floor: usize, close_idx: usize) -> Option<usize> {
        let mut depth = match self.tokens[close_idx].kind {
            TokenKind::RAngle => 1usize,
            TokenKind::RShift => 2usize,
            _ => return None,
        };
        let mut i = close_idx;
        while i > floor {
            i -= 1;
            match self.tokens[i].kind {
                TokenKind::LAngle => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(i);
                    }
                }
                TokenKind::RAngle => depth += 1,
                TokenKind::RShift => depth += 2,
                TokenKind::Semi | TokenKind::LBrace | TokenKind::RBrace => return None,
                _ => {}
            }
        }
        None
    }

    /// Distinguish function prototype parameter lists (`int a, const char *b`, `void`, or empty)
    /// from C++ direct-initialized variable arguments (`10, 0`, `"hello"`, `&x`, `a + b`).
    fn params_look_like_declaration(&self, start: usize, end: usize) -> bool {
        if start >= end {
            return true; // `void foo();`
        }
        let mut i = start;
        let mut depth = 0usize;
        let mut angle_depth = 0usize;
        let mut arg_start = start;
        let mut in_default_expr = false;

        while i <= end {
            let at_sep = i == end
                || (depth == 0 && angle_depth == 0 && self.tokens[i].kind == TokenKind::Comma);
            if at_sep {
                if arg_start < i {
                    let first = self.tokens[arg_start];
                    // Any argument starting with a literal, unary address/negation/not,
                    // `true`/`false`/`nullptr`/`NULL` is an expression argument, NOT a parameter!
                    if matches!(
                        first.kind,
                        TokenKind::Number
                            | TokenKind::StringLit
                            | TokenKind::CharLit
                            | TokenKind::Amp
                            | TokenKind::Star
                            | TokenKind::Bang
                            | TokenKind::Op
                            | TokenKind::Tilde
                    ) {
                        return false;
                    }
                    if first.kind == TokenKind::Ident
                        && matches!(
                            self.text_of(first).as_ref(),
                            "true" | "false" | "nullptr" | "NULL" | "this"
                        )
                    {
                        return false;
                    }
                    // Single non-keyword identifier argument (e.g. `Foo x(arg);`) without a
                    // type vs `int f(MyType);`: `MyType` can be an unnamed parameter type in
                    // C/C++ headers, so allow single identifiers while rejecting `a + b`,
                    // `a.b`, `a->b`, `f(x)` expressions!
                    if !in_default_expr && self.arg_slice_is_expression(arg_start, i) {
                        return false;
                    }
                }
                arg_start = i + 1;
                in_default_expr = false;
                i += 1;
                continue;
            }
            let tok = self.tokens[i];
            if depth == 0 && angle_depth == 0 && tok.kind == TokenKind::Eq {
                in_default_expr = true;
            }
            match tok.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                TokenKind::LAngle if depth == 0 => angle_depth += 1,
                TokenKind::RAngle if depth == 0 => angle_depth = angle_depth.saturating_sub(1),
                TokenKind::RShift if depth == 0 => angle_depth = angle_depth.saturating_sub(2),
                _ => {}
            }
            i += 1;
        }
        true
    }

    fn arg_slice_is_expression(&self, start: usize, end: usize) -> bool {
        let mut depth = 0usize;
        let mut angle_depth = 0usize;
        for &tok in &self.tokens[start..end] {
            if depth == 0 && angle_depth == 0 {
                match tok.kind {
                    TokenKind::Eq => return false, // default value starts here
                    TokenKind::Dot
                    | TokenKind::Arrow
                    | TokenKind::Question
                    | TokenKind::Op
                    | TokenKind::Le
                    | TokenKind::Ge
                    | TokenKind::LShift
                    | TokenKind::Spaceship
                    | TokenKind::StringLit
                    | TokenKind::CharLit
                    | TokenKind::Number => return true,
                    _ => {}
                }
            }
            match tok.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                TokenKind::LAngle if depth == 0 => angle_depth += 1,
                TokenKind::RAngle if depth == 0 => angle_depth = angle_depth.saturating_sub(1),
                TokenKind::RShift if depth == 0 => angle_depth = angle_depth.saturating_sub(2),
                _ => {}
            }
        }
        false
    }

    fn looks_like_bitfield_colon(&self) -> bool {
        // Bitfield: `: <integer-expr> ;` or `: <integer-expr> ,` inside a struct/class.
        self.in_record() && self.peek_at(1).is_some_and(|t| t.kind == TokenKind::Number)
    }

    fn prev_is_operator_kw(&self) -> bool {
        self.pos > 0 && self.is_ident(self.tokens[self.pos - 1], "operator")
    }

    fn looks_like_knr_params(&self, top_parens: &[(usize, usize)]) -> bool {
        // In K&R C (`int foo(a, b) int a; int b; {`), every item inside the last param `(...)`
        // is a single bare identifier (comma-separated).
        let Some(&(p_open, p_after)) = top_parens.last() else {
            return false;
        };
        if p_open + 1 >= p_after - 1 {
            return false;
        }
        let mut expect_ident = true;
        for t in &self.tokens[p_open + 1..p_after - 1] {
            if expect_ident {
                if t.kind != TokenKind::Ident {
                    return false;
                }
                expect_ident = false;
            } else {
                if t.kind != TokenKind::Comma {
                    return false;
                }
                expect_ident = true;
            }
        }
        !expect_ident
    }

    fn try_skip_knr_decls_to_brace(&mut self) -> Result<bool, FileOutcome> {
        // Currently positioned on `;` at end of first K&R parameter decl (Wait: actually on `;`
        // because the main loop stopped at the first `;`!). Check if the tokens between `)` and
        // `{` are 1..=32 simple `;`-terminated parameter declarations ending in `{`.
        if !self.peek().is_some_and(|t| t.kind == TokenKind::Semi) {
            return Ok(false);
        }
        self.pos += 1;
        let mut decls = 1usize;
        while decls <= 64 {
            let Some(tok) = self.peek() else {
                return Ok(false);
            };
            if tok.kind == TokenKind::LBrace {
                return Ok(true);
            }
            if tok.kind == TokenKind::RBrace {
                return Ok(false);
            }
            // Scan one parameter declaration up to `;` (no `=` allowed in K&R param decls).
            let mut depth = 0usize;
            while let Some(t) = self.peek() {
                match t.kind {
                    TokenKind::Semi if depth == 0 => {
                        self.pos += 1;
                        decls += 1;
                        break;
                    }
                    TokenKind::LBrace | TokenKind::RBrace | TokenKind::Eq if depth == 0 => {
                        return Ok(false);
                    }
                    TokenKind::LParen | TokenKind::LBracket => {
                        depth += 1;
                        if depth > MAX_NESTING_DEPTH {
                            return Err(FileOutcome::Capped(format!(
                                "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                            )));
                        }
                        self.pos += 1;
                    }
                    TokenKind::RParen | TokenKind::RBracket => {
                        depth = depth.saturating_sub(1);
                        self.pos += 1;
                    }
                    _ => self.pos += 1,
                }
            }
        }
        Ok(false)
    }

    fn skip_member_init_list(&mut self) -> Result<(), FileOutcome> {
        // Consume `:` and advance over member initializers (`x_(x), Base{a, b}`) up to `{` or `;`.
        if self.peek().is_some_and(|t| t.kind == TokenKind::Colon) {
            self.pos += 1;
        }
        let mut depth = 0usize;
        let mut angle_depth = 0usize;
        while let Some(tok) = self.peek() {
            if depth == 0 && angle_depth == 0 {
                match tok.kind {
                    TokenKind::Semi => return Ok(()),
                    TokenKind::LBrace => {
                        // Distinguish brace-init `member{val}, next(x) {` from the constructor body `{`!
                        // If a matching `}` is immediately followed by `,` or `...`, it's a brace-init!
                        if let Some(after) =
                            self.find_matching_delim(self.pos, TokenKind::LBrace, TokenKind::RBrace)
                            && self.tokens.get(after).is_some_and(|t| {
                                matches!(t.kind, TokenKind::Comma | TokenKind::Ellipsis)
                            })
                        {
                            self.pos = after;
                            continue;
                        }
                        return Ok(());
                    }
                    _ => {}
                }
            }
            match tok.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                TokenKind::LAngle if depth == 0 => angle_depth += 1,
                TokenKind::RAngle if depth == 0 => angle_depth = angle_depth.saturating_sub(1),
                TokenKind::RShift if depth == 0 => angle_depth = angle_depth.saturating_sub(2),
                _ => {}
            }
            self.pos += 1;
        }
        Ok(())
    }

    /// Skip a `{ ... }` function/method body with preprocessor branch-depth reconciliation.
    ///
    /// Handles both:
    /// 1. Conditional braces inside a function body (`#ifdef A \n if (a) { \n #else \n if (b) { \n #endif`), and
    /// 2. Split function headers (`#ifdef A \n int f(int a) { \n #else \n int f(int b) { \n #endif \n ... }`).
    fn skip_function_body(&mut self) -> Result<usize, FileOutcome> {
        let Some(open) = self.peek().filter(|t| t.kind == TokenKind::LBrace) else {
            return Ok(self.peek().map_or(0, |t| t.span.start));
        };
        let mut last_end = open.span.end;
        self.pos += 1;
        let mut depth = 1usize;
        let mut body_pp: Vec<(usize, Option<usize>)> = Vec::new();

        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::PreprocIf { .. } => {
                    body_pp.push((depth, None));
                    self.pos += 1;
                }
                TokenKind::PreprocElse | TokenKind::PreprocElif => {
                    self.pos += 1;
                    if let Some((depth_at_if, first_branch_depth)) = body_pp.last_mut() {
                        if first_branch_depth.is_none() {
                            *first_branch_depth = Some(depth);
                        }
                        depth = *depth_at_if;
                    } else if !self.pp_branches.is_empty() {
                        // Outer `#ifdef` opened the function header `{` before `#else`:
                        // skip the alternate header through `#endif` and resume shared body!
                        self.skip_preproc_branch_to_endif();
                        self.pp_branches.pop();
                    }
                }
                TokenKind::PreprocEndif => {
                    if let Some((_, first_branch_depth)) = body_pp.pop() {
                        if let Some(d) = first_branch_depth {
                            depth = depth.max(d);
                        }
                    } else {
                        self.pp_branches.pop();
                    }
                    self.pos += 1;
                }
                TokenKind::PreprocInclude(_)
                | TokenKind::PreprocDefineObj(_)
                | TokenKind::PreprocDefineFn(_) => {
                    // Still extract `#include` and `#define` that appear inside function bodies!
                    self.try_handle_preproc(tok)?;
                }
                TokenKind::LBrace => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                    last_end = tok.span.end;
                    self.pos += 1;
                }
                TokenKind::RBrace => {
                    depth -= 1;
                    last_end = tok.span.end;
                    self.pos += 1;
                    if depth == 0 {
                        return Ok(last_end);
                    }
                }
                _ => {
                    last_end = tok.span.end;
                    self.pos += 1;
                }
            }
        }
        Ok(last_end)
    }

    fn skip_attributes(&mut self) -> Result<(), FileOutcome> {
        loop {
            let Some(tok) = self.peek() else {
                return Ok(());
            };
            // C++11 / C23 `[[ ... ]]`
            if tok.kind == TokenKind::LBracket
                && self.peek_at(1).is_some_and(|t| t.kind == TokenKind::LBracket)
            {
                self.skip_balanced(TokenKind::LBracket, TokenKind::RBracket)?;
                continue;
            }
            if tok.kind == TokenKind::Ident {
                match self.text_of(tok).as_ref() {
                    "__attribute__" | "__attribute" | "__declspec" | "alignas" | "_Alignas" => {
                        self.pos += 1;
                        if self.peek().is_some_and(|t| t.kind == TokenKind::LParen) {
                            self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                        }
                        continue;
                    }
                    "__extension__" | "__restrict" | "__restrict__" | "restrict" => {
                        self.pos += 1;
                        continue;
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
    }

    fn skip_requires_clause(&mut self) -> Result<(), FileOutcome> {
        if !self.peek().is_some_and(|t| self.is_ident(t, "requires")) {
            return Ok(());
        }
        self.pos += 1;
        // Skip constraint expression up to a declaration keyword or `{`/`;`.
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::LParen => {
                    self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                }
                TokenKind::LBrace => {
                    // `requires(T x) { ... }` expression block vs function body:
                    // if followed by another token that starts a declaration, consume `{...}`.
                    self.skip_balanced(TokenKind::LBrace, TokenKind::RBrace)?;
                }
                TokenKind::LAngle => {
                    self.skip_angle_brackets()?;
                }
                TokenKind::Ident
                    if matches!(
                        self.text_of(tok).as_ref(),
                        "class"
                            | "struct"
                            | "union"
                            | "enum"
                            | "concept"
                            | "using"
                            | "typedef"
                            | "void"
                            | "auto"
                            | "bool"
                            | "int"
                            | "static"
                            | "inline"
                            | "constexpr"
                            | "consteval"
                            | "virtual"
                            | "explicit"
                            | "extern"
                            | "template"
                            | "friend"
                    ) =>
                {
                    return Ok(());
                }
                TokenKind::Semi | TokenKind::RBrace => return Ok(()),
                _ => self.pos += 1,
            }
        }
        Ok(())
    }

    fn skip_balanced(
        &mut self,
        open: TokenKind,
        close: TokenKind,
    ) -> Result<Option<usize>, FileOutcome> {
        if !self.peek().is_some_and(|t| t.kind == open) {
            return Ok(None);
        }
        let mut depth = 0usize;
        while let Some(tok) = self.peek() {
            if tok.kind == open {
                depth += 1;
                if depth > MAX_NESTING_DEPTH {
                    return Err(FileOutcome::Capped(format!(
                        "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                    )));
                }
            } else if tok.kind == close {
                depth -= 1;
                self.pos += 1;
                if depth == 0 {
                    return Ok(Some(self.pos));
                }
                continue;
            }
            self.pos += 1;
        }
        Ok(Some(self.pos))
    }

    /// Skip balanced `< ... >` (handling C++11 `>>` splitting and nested `(...)`/`[...]`/`{...}`).
    /// Returns the byte offset right after the closing `>`.
    fn skip_angle_brackets(&mut self) -> Result<Option<usize>, FileOutcome> {
        if !self.peek().is_some_and(|t| t.kind == TokenKind::LAngle) {
            return Ok(None);
        }
        let mut angle_depth = 0usize;
        let mut paren_depth = 0usize;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    paren_depth += 1;
                    if paren_depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                    self.pos += 1;
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    if paren_depth == 0 {
                        return Ok(Some(tok.span.start));
                    }
                    paren_depth -= 1;
                    self.pos += 1;
                }
                TokenKind::LAngle if paren_depth == 0 => {
                    angle_depth += 1;
                    if angle_depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                    self.pos += 1;
                }
                TokenKind::RAngle if paren_depth == 0 => {
                    angle_depth -= 1;
                    self.pos += 1;
                    if angle_depth == 0 {
                        return Ok(Some(tok.span.end));
                    }
                }
                TokenKind::RShift if paren_depth == 0 => {
                    self.pos += 1;
                    if angle_depth <= 2 {
                        return Ok(Some(tok.span.end));
                    }
                    angle_depth -= 2;
                }
                TokenKind::Semi if paren_depth == 0 => {
                    return Ok(Some(tok.span.start));
                }
                _ => self.pos += 1,
            }
        }
        Ok(None)
    }

    fn skip_to_semi(&mut self) -> Result<Option<usize>, FileOutcome> {
        let mut depth = 0usize;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::Semi if depth == 0 => {
                    self.pos += 1;
                    return Ok(Some(tok.span.end));
                }
                TokenKind::RBrace if depth == 0 => return Ok(None),
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                    self.pos += 1;
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }
        Ok(None)
    }

    fn skip_statement_or_block(&mut self) -> Result<(), FileOutcome> {
        let mut depth = 0usize;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::Semi if depth == 0 => {
                    self.pos += 1;
                    return Ok(());
                }
                TokenKind::LBrace if depth == 0 => {
                    self.skip_function_body()?;
                    return Ok(());
                }
                TokenKind::RBrace if depth == 0 => return Ok(()),
                TokenKind::LParen | TokenKind::LBracket => {
                    depth += 1;
                    if depth > MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
                        )));
                    }
                    self.pos += 1;
                }
                TokenKind::RParen | TokenKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }
        Ok(())
    }
}

struct CallableInfo {
    kind: EntityKind,
    name: String,
    name_span: ByteSpan,
    modifiers: Vec<String>,
}

fn collect_data_modifiers(specs: &DeclSpecs, access: Option<&'static str>) -> Vec<String> {
    let mut mods = Vec::new();
    if let Some(acc) = access {
        mods.push(acc.to_owned());
    }
    if specs.is_static {
        mods.push("static".to_owned());
    }
    if specs.is_extern {
        mods.push("extern".to_owned());
    }
    if specs.is_inline {
        mods.push("inline".to_owned());
    }
    if specs.is_const {
        mods.push("const".to_owned());
    }
    if specs.is_constexpr {
        mods.push("constexpr".to_owned());
    }
    if specs.is_constinit {
        mods.push("constinit".to_owned());
    }
    if specs.is_mutable {
        mods.push("mutable".to_owned());
    }
    mods
}

fn is_macro_invocation_only(start: usize, end: usize, top_parens: &[(usize, usize)]) -> bool {
    if top_parens.len() != 1 {
        return false;
    }
    let (p_open, p_after) = top_parens[0];
    p_open == start + 1 && p_after == end
}

fn push_unique(mods: &mut Vec<String>, value: &str) {
    if !mods.iter().any(|m| m == value) {
        mods.push(value.to_owned());
    }
}

fn normalize_callable_name(raw: &str) -> String {
    // Collapse internal whitespace (e.g. `operator ==` -> `operator==`, `operator ()` -> `operator()`,
    // `Cls::\n    method` -> `Cls::method`, preserving a single space for `operator new`,
    // `operator delete`, `operator bool`).
    let collapsed = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(":: ", "::")
        .replace(" ::", "::");
    if let Some(after) = collapsed.strip_prefix("operator ")
        && after.starts_with(|c: char| !c.is_ascii_alphanumeric() && c != '_')
    {
        return format!("operator{after}");
    }
    collapsed
}

fn is_macro_like_ident(s: &str) -> bool {
    s.len() >= 2
        && s.bytes().any(|b| b.is_ascii_uppercase())
        && !s.bytes().any(|b| b.is_ascii_lowercase())
}

fn is_post_param_qualifier(s: &str) -> bool {
    matches!(s, "const" | "volatile" | "noexcept" | "override" | "final" | "requires" | "throw")
}

fn is_non_callable_keyword(s: &str) -> bool {
    matches!(
        s,
        "if" | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "return"
            | "sizeof"
            | "alignof"
            | "decltype"
            | "typeof"
            | "__typeof__"
            | "static_assert"
            | "_Static_assert"
            | "catch"
            | "throw"
            | "delete"
            | "new"
            | "co_return"
            | "co_await"
            | "co_yield"
    )
}

fn is_dialect_keyword(s: &str, is_cpp: bool) -> bool {
    is_c_keyword(s) || (is_cpp && is_cpp_only_keyword(s))
}

fn is_c_keyword(s: &str) -> bool {
    matches!(
        s,
        "auto"
            | "bool"
            | "break"
            | "case"
            | "char"
            | "const"
            | "constexpr"
            | "continue"
            | "default"
            | "do"
            | "double"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "float"
            | "for"
            | "goto"
            | "if"
            | "inline"
            | "int"
            | "long"
            | "nullptr"
            | "register"
            | "restrict"
            | "return"
            | "short"
            | "signed"
            | "sizeof"
            | "static"
            | "static_assert"
            | "struct"
            | "switch"
            | "thread_local"
            | "true"
            | "typedef"
            | "typeof"
            | "union"
            | "unsigned"
            | "void"
            | "volatile"
            | "while"
            | "_Alignas"
            | "_Atomic"
            | "_Bool"
            | "_Complex"
            | "_Noreturn"
            | "_Static_assert"
            | "_Thread_local"
    )
}

fn is_cpp_only_keyword(s: &str) -> bool {
    matches!(
        s,
        "alignas"
            | "alignof"
            | "catch"
            | "char8_t"
            | "char16_t"
            | "char32_t"
            | "class"
            | "concept"
            | "consteval"
            | "constinit"
            | "decltype"
            | "delete"
            | "explicit"
            | "export"
            | "friend"
            | "mutable"
            | "namespace"
            | "new"
            | "noexcept"
            | "operator"
            | "private"
            | "protected"
            | "public"
            | "requires"
            | "template"
            | "this"
            | "throw"
            | "try"
            | "typeid"
            | "typename"
            | "using"
            | "virtual"
            | "wchar_t"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure::classify_c_or_cpp_header;

    fn extract(lang: StructureLanguage, src: &str) -> FileStructure {
        match CCppExtractor.extract(lang, src.as_bytes(), &ExtractionLimits::default()) {
            FileOutcome::Admitted(s) => s,
            other => panic!("expected Admitted, got {other:?}"),
        }
    }

    #[test]
    fn extracts_c_structs_typedefs_enums_macros_and_functions() {
        let src = r#"
#ifndef DEMO_H
#define DEMO_H

#include <stdint.h>
#include "local.h"

#define MAX_ITEMS 128
#define CLAMP(x, lo, hi) ((x) < (lo) ? (lo) : ((x) > (hi) ? (hi) : (x)))

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    int x;
    int y;
    unsigned flags : 3;
    int (*on_change)(int old_v, int new_v);
} Point;

typedef struct _Node {
    Point pos;
    struct _Node *next;
} Node;

typedef enum {
    COLOR_RED = 1,
    COLOR_GREEN,
    COLOR_BLUE
} Color;

typedef int (*callback_t)(int, void *);

const int DEFAULT_LIMIT = 64;

struct ForwardOnly;
struct ForwardOnly *make_forward(void);

PyAPI_FUNC(Node *) node_create(int x, int y);

static inline int point_sum(const Point *p) {
    return p->x + p->y;
}

#ifdef __cplusplus
}
#endif
#endif
"#;
        let s = extract(StructureLanguage::C, src);
        let imports: Vec<&str> = s
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Imports)
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(imports, vec!["<stdint.h>", "local.h"]);

        // Include guard `DEMO_H` is NOT emitted; MAX_ITEMS & CLAMP ARE emitted.
        assert!(!s.entities.iter().any(|e| e.name == "DEMO_H"));
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "MAX_ITEMS"));
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "CLAMP"));

        // Anonymous `typedef struct { ... } Point;` emits Struct `Point` with fields parented to it.
        let point_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "Point")
            .expect("Point struct");
        let point_fields: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(point_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(point_fields, vec!["x", "y", "flags", "on_change"]);

        // Tagged `typedef struct _Node { ... } Node;` emits Struct `_Node` + TypeAlias `Node`.
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Struct && e.name == "_Node"));
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "Node"));
        assert!(
            s.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "callback_t")
        );

        // Enum `Color` with 3 enumerator fields.
        let color_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Enum && e.name == "Color")
            .expect("Color enum");
        let enumerators: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(color_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(enumerators, vec!["COLOR_RED", "COLOR_GREEN", "COLOR_BLUE"]);

        // Forward declaration `struct ForwardOnly;` is NOT emitted; `make_forward` IS.
        assert!(!s.entities.iter().any(|e| e.name == "ForwardOnly"));
        assert!(
            s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "make_forward")
        );
        assert!(
            s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "node_create")
        );
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "point_sum"));
        assert!(
            s.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "DEFAULT_LIMIT")
        );
    }

    #[test]
    fn extracts_cpp_namespaces_classes_inheritance_templates_concepts_and_out_of_line_methods() {
        let src = r#"
#include <vector>
#include "base.hpp"

namespace app::core {

template <typename T>
concept Hashable = requires(T a) { a.hash(); };

using Index = unsigned long;

enum class Status : int {
    Ok = 0,
    Failed = 1,
};

class API_EXPORT Widget : public Base, virtual protected ns::Mixin<int, std::pair<int, int>> {
public:
    using Callback = void (*)(int);
    static constexpr int kVersion = 2;

    explicit Widget(int id) : id_(id) {}
    ~Widget() override;

    virtual void draw() const noexcept = 0;
    bool operator==(const Widget &other) const;
    auto size() const -> Index { return 1; }

private:
    int id_;
    std::vector<int> items_;
};

Widget::~Widget() {}
bool Widget::operator==(const Widget &other) const { return id_ == other.id_; }

} // namespace app::core
"#;
        let s = extract(StructureLanguage::Cpp, src);
        let app_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Namespace && e.name == "app")
            .expect("app namespace");
        let core_idx = s
            .entities
            .iter()
            .position(|e| {
                e.kind == EntityKind::Namespace && e.name == "core" && e.parent == Some(app_idx)
            })
            .expect("core nested namespace");
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Trait && e.name == "Hashable" && e.parent == Some(core_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::TypeAlias && e.name == "Index" && e.parent == Some(core_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Enum
                && e.name == "Status"
                && e.modifiers.iter().any(|m| m == "scoped")
        }));

        let widget_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Class && e.name == "Widget")
            .expect("Widget class");
        let inherits: Vec<&str> = s
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Inherits && r.source == Some(widget_idx))
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(inherits, vec!["Base", "ns::Mixin<int, std::pair<int, int>>"]);

        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Constructor && e.name == "Widget" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method
                && e.name == "~Widget"
                && e.parent == Some(widget_idx)
                && e.modifiers.iter().any(|m| m == "destructor")
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "draw" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "operator==" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "size" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Constant && e.name == "kVersion" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Field && e.name == "id_" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method
                && e.name == "Widget::~Widget"
                && e.modifiers.iter().any(|m| m == "out_of_line")
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method
                && e.name == "Widget::operator=="
                && e.modifiers.iter().any(|m| m == "out_of_line")
        }));
    }

    #[test]
    fn handles_if_zero_and_split_ifdef_braces_and_raw_strings() {
        let src = r#"
#if 0
void dead_func(void) {
    struct Dead {};
}
#endif

#ifdef _WIN32
int split_fn(int a) {
#else
int split_fn(int a, int b) {
#endif
#ifdef INNER
    if (a > 0) {
#else
    if (a < 0) {
#endif
        const char *raw = R"delim(void fake_in_raw() { })delim";
        int million = 1'000'000;
        return a + million;
    }
    return 0;
}

void after_split(void) {}
"#;
        let s = extract(StructureLanguage::Cpp, src);
        let fns: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Function)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(fns, vec!["split_fn", "after_split"]);
    }

    #[test]
    fn rejects_macro_invocations_and_direct_init_vars_as_functions() {
        let src = r#"
_Py_DECLARE_STR(err_msg, "bad input");
static_assert(sizeof(int) >= 4, "32-bit int");
std::vector<int> global_vec(10, 0);
Foo global_foo("abc", 42);
int real_proto(int a, const char *b);
"#;
        let s = extract(StructureLanguage::Cpp, src);
        let fns: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Function)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(fns, vec!["real_proto"]);
    }

    #[test]
    fn classifies_c_and_cpp_headers_accurately() {
        assert_eq!(
            classify_c_or_cpp_header(
                b"#ifdef __cplusplus\nextern \"C\" {\n#endif\nstruct pid_namespace { int id; };\n#ifdef __cplusplus\n}\n#endif\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#define WRAP_CPP \\\n  template <class T> struct X {};\nint c_only(void);\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(b"namespace demo {\nclass Widget : public Base {};\n}\n"),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(b"class Foo {\n public:\n  void bar() override;\n};\n"),
            StructureLanguage::Cpp
        );
    }

    #[test]
    fn caps_deeply_nested_adversarial_input_without_stack_overflow() {
        let mut src = String::new();
        for _ in 0..400 {
            src.push_str("namespace a { ");
        }
        for _ in 0..400 {
            src.push_str("} ");
        }
        let outcome = CCppExtractor.extract(
            StructureLanguage::Cpp,
            src.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Capped(_)), "got {outcome:?}");
    }

    #[test]
    fn handles_real_world_corpus_idioms_from_cpython_fmt_and_electron() {
        // 1. CPython: `_Py_ANONYMOUS union { ... }`, `_Py_ALIGNED_DEF(...) ob_tid;`, `PyObject_HEAD`
        let c_src = r"
struct _object {
    _Py_ANONYMOUS union {
        int64_t ob_refcnt_full;
        struct {
            uint32_t ob_refcnt;
            uint16_t ob_flags;
        };
        _Py_ALIGNED_DEF(8, char) _aligner;
    };
    _Py_ALIGNED_DEF(8, uintptr_t) ob_tid;
    PyTypeObject *ob_type;
};
struct PyListObject {
    PyObject_VAR_HEAD
    PyObject **ob_item;
};
int (getchar_impl)(void) { return 0; }
";
        let cs = extract(StructureLanguage::C, c_src);
        let obj_idx = cs
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "_object")
            .expect("_object struct");
        let obj_fields: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(obj_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(
            obj_fields,
            vec!["ob_refcnt_full", "ob_refcnt", "ob_flags", "_aligner", "ob_tid", "ob_type"]
        );
        let list_idx = cs
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "PyListObject")
            .expect("PyListObject struct");
        let list_fields: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(list_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(list_fields, vec!["ob_item"]);
        assert!(
            cs.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "getchar_impl")
        );

        // 2. fmt & electron: consecutive ALL_CAPS macros before enum, `operator=`, parenthesized
        // qualified function name, multiline qualified method name, explicit template instantiation,
        // and C++20 modules/imports.
        let cpp_src = r"
module;
#include <cstdint>
export module demo.mod;
import <string>;
import demo.sub;

FMT_BEGIN_NAMESPACE
FMT_BEGIN_EXPORT

enum class color : uint32_t {
    alice_blue = 0xF0F8FF,
    black = 0x000000,
};

class App {
public:
    App(const App&) = delete;
    App& operator=(const App&) = delete;
    operator bool() const noexcept { return true; }
};

int (test::fileno)(void *stream) { return 0; }

void App::
    OnReady() {}

template FMT_API auto helper(int x) -> int;

FMT_END_EXPORT
FMT_END_NAMESPACE
";
        let cpps = extract(StructureLanguage::Cpp, cpp_src);
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Namespace
                && e.name == "demo.mod"
                && e.modifiers.iter().any(|m| m == "module")
                && e.modifiers.iter().any(|m| m == "export")
        }));
        let imports: Vec<&str> = cpps
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Imports)
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(imports, vec!["<cstdint>", "<string>", "demo.sub"]);
        assert!(cpps.entities.iter().any(|e| e.kind == EntityKind::Enum && e.name == "color"));
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Field && e.name == "alice_blue")
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "operator=")
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "test::fileno")
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "App::OnReady")
        );
        // Explicit template instantiation `template FMT_API auto helper(int x) -> int;` is NOT emitted!
        assert!(!cpps.entities.iter().any(|e| e.name == "helper"));
    }

    #[test]
    fn c_dialect_allows_cpp_keywords_as_field_and_function_names() {
        let src = r"
struct device {
    struct device_class *class;
    void *private;
    int namespace;
    int template;
};
int using(int class) { return class; }
";
        let s = extract(StructureLanguage::C, src);
        let dev_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "device")
            .expect("device struct");
        let fields: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(dev_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(fields, vec!["class", "private", "namespace", "template"]);
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "using"));
    }
}
