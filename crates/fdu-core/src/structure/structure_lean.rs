//! Lean 4 code-structure extractor (in-tree pure-Rust scanner).
//!
//! Performs a zero-dependency lexical pass honoring Lean 4 comment nesting (`/- ... -/`),
//! line comments (`--`), string/raw-string/char literals, identifier primes (`foo'`), and
//! guillemet-quoted names (`«...»`), followed by a scope-aware declaration and import
//! scanner.

use std::collections::HashMap;

use super::{
    ByteSpan, EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineIndex,
    MAX_FILE_RELATION_TARGET_BYTES, RelationKind, StructureEntity, StructureExtractor,
    StructureLanguage, StructureRelation, decode_utf8, enforce_per_file_limits,
};

/// In-tree pure-Rust declaration and import extractor for Lean 4.
pub(super) struct LeanExtractor;

impl StructureExtractor for LeanExtractor {
    fn id(&self) -> &'static str {
        "fdu-lean"
    }

    fn version(&self) -> u16 {
        1
    }

    fn languages(&self) -> &'static [StructureLanguage] {
        &[StructureLanguage::Lean]
    }

    fn is_cacheable(&self) -> bool {
        true
    }

    fn extract(
        &self,
        language: StructureLanguage,
        source: &[u8],
        limits: &ExtractionLimits,
    ) -> FileOutcome {
        if language != StructureLanguage::Lean {
            return FileOutcome::Inapplicable;
        }
        if source.len() > limits.max_file_bytes {
            return FileOutcome::Capped(format!(
                "file size {} bytes exceeds max_file_bytes ({})",
                source.len(),
                limits.max_file_bytes
            ));
        }
        let text = match decode_utf8(source) {
            Ok(text) => text,
            Err(outcome) => return outcome,
        };
        let tokens = match lex_lean(text) {
            Ok(tokens) => tokens,
            Err(outcome) => return outcome,
        };
        let line_idx = LineIndex::new(source);
        let (entities, relations) = match parse_lean(text, &tokens, &line_idx, limits) {
            Ok(parsed) => parsed,
            Err(outcome) => return outcome,
        };
        if let Err(outcome) = enforce_per_file_limits(&entities, &relations, limits) {
            return outcome;
        }
        FileOutcome::Admitted(FileStructure::new(language, entities, relations))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    Ident,
    Guillemet,
    Number,
    StringLit,
    CharLit,
    Dot,
    Colon,
    ColonEq,
    Comma,
    At,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Punct,
}

#[derive(Clone, Copy, Debug)]
struct Token {
    kind: TokenKind,
    span: ByteSpan,
    line_start: bool,
    indent: usize,
}

enum ScopeKind {
    Namespace { entity_idx: Option<usize>, name: String, group_id: usize },
    Section { name: Option<String> },
    Mutual,
}

struct ScopeFrame {
    kind: ScopeKind,
    open_indent: usize,
    body_indent: Option<usize>,
}

fn is_lean_unicode_id_first(c: char) -> bool {
    if matches!(c, 'λ' | 'Π' | 'Σ' | '∀' | '∃' | '«' | '»') {
        return false;
    }
    c.is_alphabetic() || ('\u{2100}'..='\u{214F}').contains(&c)
}

fn is_lean_id_first(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || (!c.is_ascii() && is_lean_unicode_id_first(c))
}

fn is_lean_id_rest(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || matches!(c, '_' | '\'' | '!' | '?');
    }
    is_lean_unicode_id_first(c)
        || c.is_numeric()
        || ('\u{2070}'..='\u{209F}').contains(&c)
        || ('\u{1D62}'..='\u{1D6A}').contains(&c)
        || matches!(c, '\u{00B2}' | '\u{00B3}' | '\u{00B9}' | '\u{2032}'..='\u{2034}')
}

fn next_char(text: &str, pos: usize) -> Option<char> {
    text.get(pos..)?.chars().next()
}

fn scan_raw_string_prefix(bytes: &[u8], pos: usize) -> Option<(usize, usize)> {
    if bytes.get(pos) != Some(&b'r') {
        return None;
    }
    let mut hashes = 0usize;
    let mut scan = pos + 1;
    while bytes.get(scan) == Some(&b'#') {
        hashes += 1;
        scan += 1;
    }
    if hashes > 0 && bytes.get(scan) == Some(&b'"') { Some((hashes, scan + 1)) } else { None }
}

fn scan_char_literal(text: &str, pos: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(pos) != Some(&b'\'') {
        return None;
    }
    let mut i = pos + 1;
    let &first = bytes.get(i)?;
    if first == b'\\' {
        i += 1;
        let &esc = bytes.get(i)?;
        match esc {
            b'\n' | b'\r' => return None,
            b'x' => {
                i += 1;
                for _ in 0..2 {
                    if !bytes.get(i).is_some_and(u8::is_ascii_hexdigit) {
                        return None;
                    }
                    i += 1;
                }
            }
            b'u' => {
                i += 1;
                if bytes.get(i) == Some(&b'{') {
                    i += 1;
                    let hex_start = i;
                    while bytes.get(i).is_some_and(u8::is_ascii_hexdigit) {
                        i += 1;
                    }
                    if i == hex_start || i - hex_start > 6 || bytes.get(i) != Some(&b'}') {
                        return None;
                    }
                    i += 1;
                } else {
                    for _ in 0..4 {
                        if !bytes.get(i).is_some_and(u8::is_ascii_hexdigit) {
                            return None;
                        }
                        i += 1;
                    }
                }
            }
            _ => {
                let ch = next_char(text, i)?;
                i += ch.len_utf8();
            }
        }
    } else if matches!(first, b'\'' | b'\n' | b'\r') {
        return None;
    } else {
        let ch = next_char(text, i)?;
        i += ch.len_utf8();
    }

    if bytes.get(i) == Some(&b'\'') { Some(i + 1) } else { None }
}

fn lex_lean(text: &str) -> Result<Vec<Token>, FileOutcome> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    let mut col = 0usize;
    let mut seen_token_on_line = false;
    let mut first_non_ws_col: Option<usize> = None;

    while pos < len {
        let b = bytes[pos];

        // Newlines.
        if b == b'\n' {
            pos += 1;
            col = 0;
            seen_token_on_line = false;
            first_non_ws_col = None;
            continue;
        }
        if b == b'\r' {
            pos += if bytes.get(pos + 1) == Some(&b'\n') { 2 } else { 1 };
            col = 0;
            seen_token_on_line = false;
            first_non_ws_col = None;
            continue;
        }

        // ASCII horizontal whitespace.
        if matches!(b, b' ' | b'\t' | b'\x0C') {
            pos += 1;
            col += 1;
            continue;
        }

        // Line comment `-- ...` — jump directly to the next line break (col resets on newline).
        if b == b'-' && bytes.get(pos + 1) == Some(&b'-') {
            first_non_ws_col.get_or_insert(col);
            pos += 2;
            match crate::content::find_line_break(&bytes[pos..]) {
                Some(rel) => pos += rel,
                None => pos = len,
            }
            continue;
        }

        // Nested block comment `/- ... -/` (including `/--` and `/-!`).
        if b == b'/' && bytes.get(pos + 1) == Some(&b'-') {
            let open_pos = pos;
            first_non_ws_col.get_or_insert(col);
            pos += 2;
            col += 2;
            let mut depth = 1usize;
            while depth > 0 {
                if pos >= len {
                    return Err(FileOutcome::ParseError(format!(
                        "unclosed Lean block comment starting at byte {open_pos}"
                    )));
                }
                let cb = bytes[pos];
                if cb == b'/' && bytes.get(pos + 1) == Some(&b'-') {
                    depth += 1;
                    pos += 2;
                    col += 2;
                } else if cb == b'-' && bytes.get(pos + 1) == Some(&b'/') {
                    depth -= 1;
                    pos += 2;
                    col += 2;
                } else if cb == b'\n' {
                    pos += 1;
                    col = 0;
                    seen_token_on_line = false;
                    first_non_ws_col = None;
                } else if cb == b'\r' {
                    pos += if bytes.get(pos + 1) == Some(&b'\n') { 2 } else { 1 };
                    col = 0;
                    seen_token_on_line = false;
                    first_non_ws_col = None;
                } else if cb < 0x80 {
                    pos += 1;
                    col += 1;
                } else if let Some(ch) = next_char(text, pos) {
                    pos += ch.len_utf8();
                    col += 1;
                } else {
                    break;
                }
            }
            continue;
        }

        // Non-ASCII whitespace.
        if b >= 0x80
            && let Some(ch) = next_char(text, pos)
            && ch.is_whitespace()
        {
            pos += ch.len_utf8();
            col += 1;
            continue;
        }

        let tok_start = pos;
        let line_start = !seen_token_on_line;
        let indent = first_non_ws_col.unwrap_or(col);
        first_non_ws_col.get_or_insert(col);
        seen_token_on_line = true;

        // Raw string literal `r#"..."#`, `r##"..."##`, etc.
        if let Some((hashes, body_start)) = scan_raw_string_prefix(bytes, pos) {
            pos = body_start;
            col += 2 + hashes;
            while pos < len {
                if bytes[pos] == b'"' {
                    let mut matched = 0usize;
                    while matched < hashes && bytes.get(pos + 1 + matched) == Some(&b'#') {
                        matched += 1;
                    }
                    if matched == hashes {
                        pos += 1 + hashes;
                        col += 1 + hashes;
                        break;
                    }
                    pos += 1;
                    col += 1;
                } else if bytes[pos] == b'\n' {
                    pos += 1;
                    col = 0;
                    seen_token_on_line = true;
                    first_non_ws_col = Some(0);
                } else if bytes[pos] == b'\r' {
                    pos += if bytes.get(pos + 1) == Some(&b'\n') { 2 } else { 1 };
                    col = 0;
                    seen_token_on_line = true;
                    first_non_ws_col = Some(0);
                } else if let Some(ch) = next_char(text, pos) {
                    pos += ch.len_utf8();
                    col += 1;
                } else {
                    break;
                }
            }
            tokens.push(Token {
                kind: TokenKind::StringLit,
                span: ByteSpan::new(tok_start, pos),
                line_start,
                indent,
            });
            continue;
        }

        // Double-quoted string literal `"..."`.
        if b == b'"' {
            pos += 1;
            col += 1;
            while pos < len {
                if bytes[pos] == b'\\' {
                    pos += 1;
                    col += 1;
                    if pos < len {
                        if bytes[pos] == b'\n' {
                            pos += 1;
                            col = 0;
                            seen_token_on_line = true;
                            first_non_ws_col = Some(0);
                        } else if bytes[pos] == b'\r' {
                            pos += if bytes.get(pos + 1) == Some(&b'\n') { 2 } else { 1 };
                            col = 0;
                            seen_token_on_line = true;
                            first_non_ws_col = Some(0);
                        } else if let Some(ch) = next_char(text, pos) {
                            pos += ch.len_utf8();
                            col += 1;
                        }
                    }
                } else if bytes[pos] == b'"' {
                    pos += 1;
                    col += 1;
                    break;
                } else if bytes[pos] == b'\n' {
                    pos += 1;
                    col = 0;
                    seen_token_on_line = true;
                    first_non_ws_col = Some(0);
                } else if bytes[pos] == b'\r' {
                    pos += if bytes.get(pos + 1) == Some(&b'\n') { 2 } else { 1 };
                    col = 0;
                    seen_token_on_line = true;
                    first_non_ws_col = Some(0);
                } else if let Some(ch) = next_char(text, pos) {
                    pos += ch.len_utf8();
                    col += 1;
                } else {
                    break;
                }
            }
            tokens.push(Token {
                kind: TokenKind::StringLit,
                span: ByteSpan::new(tok_start, pos),
                line_start,
                indent,
            });
            continue;
        }

        // Character literal `'c'` / `'\n'`.
        if b == b'\''
            && let Some(end) = scan_char_literal(text, pos)
        {
            col += text[pos..end].chars().count();
            pos = end;
            tokens.push(Token {
                kind: TokenKind::CharLit,
                span: ByteSpan::new(tok_start, pos),
                line_start,
                indent,
            });
            continue;
        }

        // Guillemet-quoted identifier `«...»`.
        if text[pos..].starts_with('«') {
            pos += '«'.len_utf8();
            col += 1;
            while pos < len {
                if text[pos..].starts_with('»') {
                    pos += '»'.len_utf8();
                    col += 1;
                    break;
                }
                if matches!(bytes[pos], b'\n' | b'\r') {
                    break;
                }
                let Some(ch) = next_char(text, pos) else {
                    break;
                };
                pos += ch.len_utf8();
                col += 1;
            }
            tokens.push(Token {
                kind: TokenKind::Guillemet,
                span: ByteSpan::new(tok_start, pos),
                line_start,
                indent,
            });
            continue;
        }

        // Numeric literal.
        if b.is_ascii_digit() {
            pos += 1;
            col += 1;
            if b == b'0' && matches!(bytes.get(pos), Some(b'x' | b'X' | b'b' | b'B' | b'o' | b'O'))
            {
                pos += 1;
                col += 1;
                while bytes.get(pos).is_some_and(|&c| c.is_ascii_hexdigit() || c == b'_') {
                    pos += 1;
                    col += 1;
                }
            } else {
                while bytes.get(pos).is_some_and(|&c| c.is_ascii_digit() || c == b'_') {
                    pos += 1;
                    col += 1;
                }
                if bytes.get(pos) == Some(&b'.')
                    && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit)
                {
                    pos += 1;
                    col += 1;
                    while bytes.get(pos).is_some_and(|&c| c.is_ascii_digit() || c == b'_') {
                        pos += 1;
                        col += 1;
                    }
                }
            }
            tokens.push(Token {
                kind: TokenKind::Number,
                span: ByteSpan::new(tok_start, pos),
                line_start,
                indent,
            });
            continue;
        }

        // Identifier or keyword (consumes trailing primes `'` as part of the identifier).
        if let Some(ch) = next_char(text, pos)
            && is_lean_id_first(ch)
        {
            pos += ch.len_utf8();
            col += 1;
            while let Some(next_ch) = next_char(text, pos) {
                if !is_lean_id_rest(next_ch) {
                    break;
                }
                pos += next_ch.len_utf8();
                col += 1;
            }
            tokens.push(Token {
                kind: TokenKind::Ident,
                span: ByteSpan::new(tok_start, pos),
                line_start,
                indent,
            });
            continue;
        }

        // Multi-char and single-char punctuation.
        let kind = match b {
            b':' if bytes.get(pos + 1) == Some(&b'=') => {
                pos += 2;
                col += 2;
                TokenKind::ColonEq
            }
            b':' => {
                pos += 1;
                col += 1;
                TokenKind::Colon
            }
            b'.' => {
                pos += 1;
                col += 1;
                TokenKind::Dot
            }
            b',' => {
                pos += 1;
                col += 1;
                TokenKind::Comma
            }
            b'@' => {
                pos += 1;
                col += 1;
                TokenKind::At
            }
            b'(' => {
                pos += 1;
                col += 1;
                TokenKind::LParen
            }
            b')' => {
                pos += 1;
                col += 1;
                TokenKind::RParen
            }
            b'[' => {
                pos += 1;
                col += 1;
                TokenKind::LBracket
            }
            b']' => {
                pos += 1;
                col += 1;
                TokenKind::RBracket
            }
            b'{' => {
                pos += 1;
                col += 1;
                TokenKind::LBrace
            }
            b'}' => {
                pos += 1;
                col += 1;
                TokenKind::RBrace
            }
            _ => {
                if let Some(ch) = next_char(text, pos) {
                    pos += ch.len_utf8();
                    col += 1;
                } else {
                    break;
                }
                TokenKind::Punct
            }
        };
        tokens.push(Token { kind, span: ByteSpan::new(tok_start, pos), line_start, indent });
    }

    Ok(tokens)
}

fn token_text(text: &str, tok: Token) -> &str {
    &text[tok.span.start..tok.span.end]
}

const fn is_name_component(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::Ident | TokenKind::Guillemet)
}

fn parse_hierarchical_segments(
    text: &str,
    tokens: &[Token],
    start: usize,
) -> Option<(String, Vec<String>, ByteSpan, usize)> {
    let first = *tokens.get(start)?;
    if !is_name_component(first.kind) {
        return None;
    }
    let span_start = first.span.start;
    let mut span_end = first.span.end;
    let mut segments = vec![token_text(text, first).to_owned()];
    let mut idx = start + 1;
    while let (Some(&dot), Some(&next)) = (tokens.get(idx), tokens.get(idx + 1)) {
        if dot.kind != TokenKind::Dot
            || !is_name_component(next.kind)
            || span_end != dot.span.start
            || dot.span.end != next.span.start
        {
            break;
        }
        segments.push(token_text(text, next).to_owned());
        span_end = next.span.end;
        idx += 2;
    }
    Some((
        text[span_start..span_end].to_owned(),
        segments,
        ByteSpan::new(span_start, span_end),
        idx,
    ))
}

fn parse_hierarchical_name(
    text: &str,
    tokens: &[Token],
    start: usize,
) -> Option<(String, ByteSpan, usize)> {
    let (full, _, span, idx) = parse_hierarchical_segments(text, tokens, start)?;
    Some((full, span, idx))
}

fn skip_balanced(tokens: &[Token], start: usize, open: TokenKind, close: TokenKind) -> usize {
    let mut depth = 1usize;
    let mut idx = start + 1;
    while idx < tokens.len() && depth > 0 {
        let kind = tokens[idx].kind;
        if kind == open {
            depth += 1;
        } else if kind == close {
            depth -= 1;
        }
        idx += 1;
    }
    idx
}

fn skip_balanced_within_decl(
    tokens: &[Token],
    start: usize,
    open: TokenKind,
    close: TokenKind,
    decl_indent: usize,
) -> usize {
    let mut depth = 1usize;
    let mut idx = start + 1;
    while idx < tokens.len() && depth > 0 {
        let tok = tokens[idx];
        if tok.line_start && tok.indent <= decl_indent {
            return idx;
        }
        if tok.kind == open {
            depth += 1;
        } else if tok.kind == close {
            depth -= 1;
        }
        idx += 1;
    }
    idx
}

fn is_leading_modifier(word: &str) -> bool {
    matches!(
        word,
        "private"
            | "protected"
            | "noncomputable"
            | "partial"
            | "unsafe"
            | "scoped"
            | "local"
            | "meta"
            | "public"
            | "nonrec"
    )
}

fn is_boundary_command(word: &str) -> bool {
    matches!(
        word,
        "module"
            | "prelude"
            | "open"
            | "variable"
            | "variables"
            | "universe"
            | "universes"
            | "set_option"
            | "attribute"
            | "export"
            | "example"
            | "notation"
            | "prefix"
            | "infix"
            | "infixl"
            | "infixr"
            | "postfix"
            | "macro"
            | "macro_rules"
            | "syntax"
            | "declare_syntax_cat"
            | "elab"
            | "elab_rules"
            | "initialize"
            | "builtin_initialize"
    )
}

fn is_command_keyword(word: &str) -> bool {
    matches!(
        word,
        "import"
            | "namespace"
            | "section"
            | "mutual"
            | "structure"
            | "class"
            | "inductive"
            | "coinductive"
            | "instance"
            | "abbrev"
            | "def"
            | "theorem"
            | "lemma"
            | "axiom"
            | "opaque"
            | "constant"
    ) || is_boundary_command(word)
}

#[derive(Default)]
struct ScopeStack {
    frames: Vec<ScopeFrame>,
    namespaces: Vec<usize>,
    name_counts: HashMap<String, usize>,
    next_group_id: usize,
}

impl ScopeStack {
    fn alloc_group_id(&mut self) -> usize {
        self.next_group_id = self.next_group_id.wrapping_add(1);
        self.next_group_id
    }

    fn push(&mut self, frame: ScopeFrame) {
        if let ScopeKind::Namespace { entity_idx: Some(idx), .. } = frame.kind {
            self.namespaces.push(idx);
        }
        if let Some(name) = scope_frame_name(&frame) {
            *self.name_counts.entry(name.to_owned()).or_insert(0) += 1;
        }
        self.frames.push(frame);
    }

    fn pop(&mut self) -> Option<ScopeFrame> {
        let frame = self.frames.pop()?;
        if matches!(frame.kind, ScopeKind::Namespace { entity_idx: Some(_), .. }) {
            self.namespaces.pop();
        }
        if let Some(name) = scope_frame_name(&frame)
            && let Some(count) = self.name_counts.get_mut(name)
        {
            if *count <= 1 {
                self.name_counts.remove(name);
            } else {
                *count -= 1;
            }
        }
        Some(frame)
    }

    fn current_namespace_parent(&self) -> Option<usize> {
        self.namespaces.last().copied()
    }

    fn is_command_indent_allowed(&self, indent: usize, is_end: bool) -> bool {
        let Some(top) = self.frames.last() else {
            return indent == 0;
        };
        if is_end {
            return indent <= top.body_indent.unwrap_or(top.open_indent);
        }
        match top.body_indent {
            Some(body_indent) => indent <= body_indent,
            None => indent >= top.open_indent,
        }
    }

    fn record_body_indent(&mut self, indent: usize) {
        if let Some(top) = self.frames.last_mut()
            && top.body_indent.is_none()
        {
            top.body_indent = Some(indent);
        }
    }
}

fn close_active_decl(
    active_decl: &mut Option<usize>,
    entities: &mut [StructureEntity],
    line_idx: &LineIndex,
    end_byte: usize,
) {
    if let Some(idx) = active_decl.take() {
        let entity = &mut entities[idx];
        let clamped_end = end_byte.max(entity.byte_span.start);
        entity.byte_span = ByteSpan::new(entity.byte_span.start, clamped_end);
        entity.line_span = line_idx.line_span(entity.byte_span);
    }
}

fn close_namespace_frame(
    frame: &ScopeFrame,
    entities: &mut [StructureEntity],
    line_idx: &LineIndex,
    end_byte: usize,
) {
    if let ScopeKind::Namespace { entity_idx: Some(idx), .. } = frame.kind {
        let entity = &mut entities[idx];
        let clamped_end = end_byte.max(entity.byte_span.start);
        entity.byte_span = ByteSpan::new(entity.byte_span.start, clamped_end);
        entity.line_span = line_idx.line_span(entity.byte_span);
    }
}

fn scope_frame_name(frame: &ScopeFrame) -> Option<&str> {
    match &frame.kind {
        ScopeKind::Namespace { name, .. } => Some(name.as_str()),
        ScopeKind::Section { name } => name.as_deref(),
        ScopeKind::Mutual => None,
    }
}

fn handle_end_command(
    text: &str,
    tokens: &[Token],
    kw_idx: usize,
    scopes: &mut ScopeStack,
    entities: &mut [StructureEntity],
    line_idx: &LineIndex,
) -> usize {
    let (end_name, end_byte, next_idx) =
        if tokens.get(kw_idx + 1).is_some_and(|t| !t.line_start && is_name_component(t.kind))
            && let Some((name, span, after)) = parse_hierarchical_name(text, tokens, kw_idx + 1)
        {
            (Some(name), span.end, after)
        } else {
            (None, tokens[kw_idx].span.end, kw_idx + 1)
        };

    let Some(target_name) = end_name else {
        if let Some(frame) = scopes.pop() {
            let pop_group = match frame.kind {
                ScopeKind::Namespace { group_id, .. } => Some(group_id),
                ScopeKind::Section { .. } | ScopeKind::Mutual => None,
            };
            close_namespace_frame(&frame, entities, line_idx, end_byte);
            if let Some(gid) = pop_group {
                while scopes.frames.last().is_some_and(|top| {
                    matches!(top.kind, ScopeKind::Namespace { group_id, .. } if group_id == gid)
                }) {
                    if let Some(sib) = scopes.pop() {
                        close_namespace_frame(&sib, entities, line_idx, end_byte);
                    }
                }
            }
        }
        return next_idx;
    };

    // 1. Exact match from innermost scope outward (O(1) skip when not open).
    // Because dotted `namespace Foo.Bar` pushes individual segment frames (`Foo`, `Bar`),
    // single-segment closes like `end Bar` pop in amortized O(1) without string cloning.
    if scopes.name_counts.contains_key(&target_name)
        && let Some(match_pos) = scopes
            .frames
            .iter()
            .rposition(|frame| scope_frame_name(frame) == Some(target_name.as_str()))
    {
        while scopes.frames.len() > match_pos {
            if let Some(frame) = scopes.pop() {
                close_namespace_frame(&frame, entities, line_idx, end_byte);
            }
        }
        return next_idx;
    }

    // 2. Dotted close of consecutive nested namespaces/sections (e.g. `end Foo.Bar`),
    // matched right-to-left with zero heap allocations.
    if target_name.contains('.') {
        let mut remaining = target_name.as_str();
        let mut matched_from: Option<usize> = None;
        for idx in (0..scopes.frames.len()).rev() {
            let Some(seg) = scope_frame_name(&scopes.frames[idx]) else {
                break;
            };
            let Some(prefix) = remaining.strip_suffix(seg) else {
                break;
            };
            if prefix.is_empty() {
                matched_from = Some(idx);
                break;
            }
            let Some(rest) = prefix.strip_suffix('.') else {
                break;
            };
            remaining = rest;
        }
        if let Some(match_pos) = matched_from {
            while scopes.frames.len() > match_pos {
                if let Some(frame) = scopes.pop() {
                    close_namespace_frame(&frame, entities, line_idx, end_byte);
                }
            }
            return next_idx;
        }
    }

    next_idx
}

struct LeanSink {
    entities: Vec<StructureEntity>,
    relations: Vec<StructureRelation>,
    relation_target_bytes: usize,
    limits: ExtractionLimits,
}

impl LeanSink {
    const fn new(limits: ExtractionLimits) -> Self {
        Self { entities: Vec::new(), relations: Vec::new(), relation_target_bytes: 0, limits }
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

    fn push_relation(&mut self, relation: StructureRelation) -> Result<(), FileOutcome> {
        if self.relations.len() >= self.limits.max_relations_per_file {
            return Err(FileOutcome::Capped(format!(
                "file exceeded max_relations_per_file ({})",
                self.limits.max_relations_per_file
            )));
        }
        let next_bytes = self.relation_target_bytes.saturating_add(relation.target.len());
        if next_bytes > MAX_FILE_RELATION_TARGET_BYTES {
            return Err(FileOutcome::Capped(format!(
                "file relation targets exceeded per-file byte limit ({MAX_FILE_RELATION_TARGET_BYTES})"
            )));
        }
        self.relation_target_bytes = next_bytes;
        self.relations.push(relation);
        Ok(())
    }
}

fn parse_extends_clauses(
    text: &str,
    tokens: &[Token],
    start_idx: usize,
    decl_indent: usize,
    entity_idx: usize,
    sink: &mut LeanSink,
) -> Result<usize, FileOutcome> {
    let mut idx = start_idx;
    while idx < tokens.len() {
        let tok = tokens[idx];
        if tok.line_start && tok.indent <= decl_indent {
            return Ok(idx);
        }
        match tok.kind {
            TokenKind::LParen => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LParen,
                    TokenKind::RParen,
                    decl_indent,
                );
            }
            TokenKind::LBrace => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LBrace,
                    TokenKind::RBrace,
                    decl_indent,
                );
            }
            TokenKind::LBracket => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LBracket,
                    TokenKind::RBracket,
                    decl_indent,
                );
            }
            TokenKind::ColonEq => return Ok(idx + 1),
            TokenKind::Ident => {
                let word = token_text(text, tok);
                if matches!(word, "where" | "deriving") {
                    return Ok(idx + 1);
                }
                if word == "extends" {
                    idx += 1;
                    return parse_extends_list(text, tokens, idx, decl_indent, entity_idx, sink);
                }
                idx += 1;
            }
            _ => idx += 1,
        }
    }
    Ok(idx)
}

fn parse_extends_list(
    text: &str,
    tokens: &[Token],
    start_idx: usize,
    decl_indent: usize,
    entity_idx: usize,
    sink: &mut LeanSink,
) -> Result<usize, FileOutcome> {
    let mut idx = start_idx;
    while idx < tokens.len() {
        let tok = tokens[idx];
        if tok.line_start && tok.indent <= decl_indent {
            return Ok(idx);
        }
        if matches!(tok.kind, TokenKind::ColonEq | TokenKind::Colon) {
            return Ok(idx);
        }
        if tok.kind == TokenKind::Ident && matches!(token_text(text, tok), "where" | "deriving") {
            return Ok(idx + 1);
        }

        let Some((first_name, first_span, after_first)) =
            parse_hierarchical_name(text, tokens, idx)
        else {
            return Ok(idx);
        };

        // Distinguish `extends toBase : Base` (named parent projection) from
        // `extends Base : Type` (result sort annotation ending the extends clause).
        let (parent_name, parent_span, mut scan) =
            if tokens.get(after_first).is_some_and(|t| t.kind == TokenKind::Colon) {
                if let Some((rhs_name, rhs_span, after_rhs)) =
                    parse_hierarchical_name(text, tokens, after_first + 1)
                    && !matches!(rhs_name.as_str(), "Type" | "Prop" | "Sort")
                {
                    (rhs_name, rhs_span, after_rhs)
                } else {
                    sink.push_relation(StructureRelation::new(
                        RelationKind::Inherits,
                        Some(entity_idx),
                        first_name,
                        first_span,
                    ))?;
                    return Ok(after_first);
                }
            } else {
                (first_name, first_span, after_first)
            };

        sink.push_relation(StructureRelation::new(
            RelationKind::Inherits,
            Some(entity_idx),
            parent_name,
            parent_span,
        ))?;

        // Skip type arguments for this parent up to `,` or the end of `extends`.
        let mut saw_comma = false;
        while scan < tokens.len() {
            let st = tokens[scan];
            if st.line_start && st.indent <= decl_indent {
                return Ok(scan);
            }
            match st.kind {
                TokenKind::Comma => {
                    scan += 1;
                    saw_comma = true;
                    break;
                }
                TokenKind::ColonEq | TokenKind::Colon => return Ok(scan),
                TokenKind::Ident if matches!(token_text(text, st), "where" | "deriving") => {
                    return Ok(scan + 1);
                }
                TokenKind::LParen => {
                    scan = skip_balanced_within_decl(
                        tokens,
                        scan,
                        TokenKind::LParen,
                        TokenKind::RParen,
                        decl_indent,
                    );
                }
                TokenKind::LBrace => {
                    scan = skip_balanced_within_decl(
                        tokens,
                        scan,
                        TokenKind::LBrace,
                        TokenKind::RBrace,
                        decl_indent,
                    );
                }
                TokenKind::LBracket => {
                    scan = skip_balanced_within_decl(
                        tokens,
                        scan,
                        TokenKind::LBracket,
                        TokenKind::RBracket,
                        decl_indent,
                    );
                }
                _ => scan += 1,
            }
        }
        idx = scan;
        if !saw_comma {
            break;
        }
    }
    Ok(idx)
}

fn extract_instance_class(
    text: &str,
    tokens: &[Token],
    start_idx: usize,
    decl_indent: usize,
) -> (Option<(String, ByteSpan)>, usize) {
    let mut idx = start_idx;
    while idx < tokens.len() {
        let tok = tokens[idx];
        if tok.line_start && tok.indent <= decl_indent {
            return (None, idx);
        }
        match tok.kind {
            TokenKind::LParen => {
                idx += 1;
            }
            TokenKind::LBrace => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LBrace,
                    TokenKind::RBrace,
                    decl_indent,
                );
                idx = skip_optional_arrow(text, tokens, idx, decl_indent);
            }
            TokenKind::LBracket => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LBracket,
                    TokenKind::RBracket,
                    decl_indent,
                );
                idx = skip_optional_arrow(text, tokens, idx, decl_indent);
            }
            TokenKind::Punct | TokenKind::Ident
                if matches!(token_text(text, tok), "∀" | "forall") =>
            {
                match skip_quantifier_to_comma(tokens, idx + 1, decl_indent) {
                    Ok(next) => idx = next,
                    Err(stopped) => return (None, stopped),
                }
            }
            TokenKind::Ident | TokenKind::Guillemet => {
                let word = token_text(text, tok);
                if matches!(word, "fun" | "let" | "by" | "where" | "match" | "if" | "do") {
                    return (None, idx);
                }
                return match parse_hierarchical_name(text, tokens, idx) {
                    Some((name, span, after)) => (Some((name, span)), after),
                    None => (None, idx),
                };
            }
            _ => return (None, idx),
        }
    }
    (None, idx)
}

fn skip_optional_arrow(text: &str, tokens: &[Token], idx: usize, decl_indent: usize) -> usize {
    if idx >= tokens.len() {
        return idx;
    }
    let tok = tokens[idx];
    if tok.line_start && tok.indent <= decl_indent {
        return idx;
    }
    if tok.kind == TokenKind::Punct && token_text(text, tok) == "→" {
        return idx + 1;
    }
    if tok.kind == TokenKind::Punct
        && token_text(text, tok) == "-"
        && idx + 1 < tokens.len()
        && tokens[idx + 1].kind == TokenKind::Punct
        && token_text(text, tokens[idx + 1]) == ">"
        && (!tokens[idx + 1].line_start || tokens[idx + 1].indent > decl_indent)
    {
        return idx + 2;
    }
    idx
}

fn skip_quantifier_to_comma(
    tokens: &[Token],
    start_idx: usize,
    decl_indent: usize,
) -> Result<usize, usize> {
    let mut idx = start_idx;
    while idx < tokens.len() {
        let tok = tokens[idx];
        if tok.line_start && tok.indent <= decl_indent {
            return Err(idx);
        }
        match tok.kind {
            TokenKind::Comma => return Ok(idx + 1),
            TokenKind::LParen => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LParen,
                    TokenKind::RParen,
                    decl_indent,
                );
            }
            TokenKind::LBrace => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LBrace,
                    TokenKind::RBrace,
                    decl_indent,
                );
            }
            TokenKind::LBracket => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LBracket,
                    TokenKind::RBracket,
                    decl_indent,
                );
            }
            TokenKind::ColonEq => return Err(idx),
            _ => idx += 1,
        }
    }
    Err(idx)
}

struct InstanceHeader {
    kw_idx: usize,
    cmd_start: usize,
    decl_indent: usize,
    modifiers: Vec<String>,
    parent: Option<usize>,
}

fn parse_instance(
    text: &str,
    tokens: &[Token],
    header: InstanceHeader,
    line_idx: &LineIndex,
    sink: &mut LeanSink,
    active_decl: &mut Option<usize>,
) -> Result<usize, FileOutcome> {
    let InstanceHeader { kw_idx, cmd_start, decl_indent, modifiers, parent } = header;
    let mut idx = kw_idx + 1;
    let mut explicit_name: Option<(String, ByteSpan)> = None;
    let mut colon_idx: Option<usize> = None;

    while idx < tokens.len() {
        let tok = tokens[idx];
        if tok.line_start && tok.indent <= decl_indent {
            break;
        }
        match tok.kind {
            TokenKind::Colon => {
                colon_idx = Some(idx);
                idx += 1;
                break;
            }
            TokenKind::ColonEq => {
                idx += 1;
                break;
            }
            TokenKind::Ident if matches!(token_text(text, tok), "where" | "deriving") => {
                idx += 1;
                break;
            }
            TokenKind::LParen => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LParen,
                    TokenKind::RParen,
                    decl_indent,
                );
            }
            TokenKind::LBrace => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LBrace,
                    TokenKind::RBrace,
                    decl_indent,
                );
            }
            TokenKind::LBracket => {
                idx = skip_balanced_within_decl(
                    tokens,
                    idx,
                    TokenKind::LBracket,
                    TokenKind::RBracket,
                    decl_indent,
                );
            }
            TokenKind::Ident | TokenKind::Guillemet if explicit_name.is_none() => {
                if let Some((name, span, after)) = parse_hierarchical_name(text, tokens, idx) {
                    explicit_name = Some((name, span));
                    idx = after;
                } else {
                    idx += 1;
                }
            }
            _ => idx += 1,
        }
    }

    let (class_target, after_scan) = match colon_idx {
        Some(c_idx) => extract_instance_class(text, tokens, c_idx + 1, decl_indent),
        None => (None, idx),
    };

    let (name, name_span) = if let Some((ename, espan)) = explicit_name {
        (ename, espan)
    } else if let Some((cname, cspan)) = &class_target {
        (cname.clone(), *cspan)
    } else {
        ("instance".to_owned(), tokens[kw_idx].span)
    };

    let init_span = ByteSpan::new(cmd_start, name_span.end);
    let entity_idx = sink.push_entity(StructureEntity::new(
        EntityKind::Impl,
        name,
        parent,
        init_span,
        name_span,
        line_idx.line_span(init_span),
        modifiers,
    ))?;
    *active_decl = Some(entity_idx);

    if let Some((class_name, class_span)) = class_target {
        sink.push_relation(StructureRelation::new(
            RelationKind::Implements,
            Some(entity_idx),
            class_name,
            class_span,
        ))?;
    }

    Ok(after_scan)
}

fn parse_lean(
    text: &str,
    tokens: &[Token],
    line_idx: &LineIndex,
    limits: &ExtractionLimits,
) -> Result<(Vec<StructureEntity>, Vec<StructureRelation>), FileOutcome> {
    let mut sink = LeanSink::new(*limits);
    let mut scopes = ScopeStack::default();
    let mut active_decl: Option<usize> = None;

    let mut i = 0usize;
    while i < tokens.len() {
        let tok = tokens[i];
        if !tok.line_start {
            i += 1;
            continue;
        }

        // `#check`, `#eval`, `#print`, etc. act as top-level command boundaries.
        if tok.kind == TokenKind::Punct
            && token_text(text, tok) == "#"
            && tokens
                .get(i + 1)
                .is_some_and(|t| t.kind == TokenKind::Ident && t.span.start == tok.span.end)
            && scopes.is_command_indent_allowed(tok.indent, false)
        {
            if let Some(prev_end) = i.checked_sub(1).map(|p| tokens[p].span.end) {
                close_active_decl(&mut active_decl, &mut sink.entities, line_idx, prev_end);
            }
            scopes.record_body_indent(tok.indent);
            i += 2;
            continue;
        }

        // Handle `end [Name]` directly (never has leading modifiers or attributes).
        if tok.kind == TokenKind::Ident && token_text(text, tok) == "end" {
            if scopes.is_command_indent_allowed(tok.indent, true) {
                if let Some(prev_end) = i.checked_sub(1).map(|p| tokens[p].span.end) {
                    close_active_decl(&mut active_decl, &mut sink.entities, line_idx, prev_end);
                }
                i = handle_end_command(text, tokens, i, &mut scopes, &mut sink.entities, line_idx);
            } else {
                i += 1;
            }
            continue;
        }

        if !scopes.is_command_indent_allowed(tok.indent, false) {
            i += 1;
            continue;
        }

        let cmd_start = tok.span.start;
        let cmd_indent = tok.indent;

        // Collect optional leading `@[...]` attributes and modifier keywords without
        // allocating Strings unless a command keyword actually follows. Advance `i` past
        // the scanned prefix on mismatch to guarantee O(N) runtime.
        let mut j = i;
        let mut modifier_slices: Vec<&str> = Vec::new();
        while j < tokens.len() {
            let cur = tokens[j];
            if cur.kind == TokenKind::At
                && tokens.get(j + 1).is_some_and(|t| t.kind == TokenKind::LBracket)
            {
                j = skip_balanced(tokens, j + 1, TokenKind::LBracket, TokenKind::RBracket);
                continue;
            }
            if cur.kind == TokenKind::Ident && is_leading_modifier(token_text(text, cur)) {
                modifier_slices.push(token_text(text, cur));
                j += 1;
                continue;
            }
            break;
        }

        let Some(&kw_tok) = tokens.get(j) else {
            i = j.max(i + 1);
            continue;
        };
        if kw_tok.kind != TokenKind::Ident {
            i = j.max(i + 1);
            continue;
        }
        let kw = token_text(text, kw_tok);
        if !is_command_keyword(kw) {
            i = j.max(i + 1);
            continue;
        }

        let mut modifiers: Vec<String> = modifier_slices.into_iter().map(str::to_owned).collect();

        // Confirmed top-level / namespace-level command: close any prior declaration.
        if let Some(prev_end) = i.checked_sub(1).map(|p| tokens[p].span.end) {
            close_active_decl(&mut active_decl, &mut sink.entities, line_idx, prev_end);
        }

        match kw {
            "import" => {
                scopes.record_body_indent(cmd_indent);
                let mut name_idx = j + 1;
                // Handle `import all <Module>` while preserving a hypothetical `import all`.
                if tokens.get(name_idx).is_some_and(|t| {
                    !t.line_start && t.kind == TokenKind::Ident && token_text(text, *t) == "all"
                }) && tokens
                    .get(name_idx + 1)
                    .is_some_and(|t| !t.line_start && is_name_component(t.kind))
                {
                    name_idx += 1;
                }
                if let Some((mod_name, mod_span, after)) =
                    parse_hierarchical_name(text, tokens, name_idx)
                {
                    sink.push_relation(StructureRelation::new(
                        RelationKind::Imports,
                        None,
                        mod_name,
                        ByteSpan::new(cmd_start, mod_span.end),
                    ))?;
                    i = after;
                } else {
                    i = j + 1;
                }
            }
            "namespace" => {
                scopes.record_body_indent(cmd_indent);
                let parent = scopes.current_namespace_parent();
                if let Some((ns_name, segments, name_span, after)) =
                    parse_hierarchical_segments(text, tokens, j + 1)
                {
                    let init_span = ByteSpan::new(cmd_start, name_span.end);
                    let entity_idx = sink.push_entity(StructureEntity::new(
                        EntityKind::Namespace,
                        ns_name,
                        parent,
                        init_span,
                        name_span,
                        line_idx.line_span(init_span),
                        modifiers,
                    ))?;
                    let group_id = scopes.alloc_group_id();
                    for (seg_idx, seg) in segments.into_iter().enumerate() {
                        scopes.push(ScopeFrame {
                            kind: ScopeKind::Namespace {
                                entity_idx: (seg_idx == 0).then_some(entity_idx),
                                name: seg,
                                group_id,
                            },
                            open_indent: cmd_indent,
                            body_indent: None,
                        });
                    }
                    i = after;
                } else {
                    i = j + 1;
                }
            }
            "section" => {
                scopes.record_body_indent(cmd_indent);
                let (sec_name, after) = if tokens
                    .get(j + 1)
                    .is_some_and(|t| !t.line_start && is_name_component(t.kind))
                    && let Some((name, _, after)) = parse_hierarchical_name(text, tokens, j + 1)
                {
                    (Some(name), after)
                } else {
                    (None, j + 1)
                };
                scopes.push(ScopeFrame {
                    kind: ScopeKind::Section { name: sec_name },
                    open_indent: cmd_indent,
                    body_indent: None,
                });
                i = after;
            }
            "mutual" => {
                scopes.record_body_indent(cmd_indent);
                scopes.push(ScopeFrame {
                    kind: ScopeKind::Mutual,
                    open_indent: cmd_indent,
                    body_indent: None,
                });
                i = j + 1;
            }
            "structure" | "class" => {
                scopes.record_body_indent(cmd_indent);
                let parent = scopes.current_namespace_parent();
                let kind = if kw == "structure" { EntityKind::Struct } else { EntityKind::Class };
                // Handle `class inductive <Name>` without mistaking `inductive` for the name.
                let mut name_idx = j + 1;
                if kw == "class"
                    && tokens.get(name_idx).is_some_and(|t| {
                        t.kind == TokenKind::Ident && token_text(text, *t) == "inductive"
                    })
                {
                    modifiers.push("inductive".to_owned());
                    name_idx += 1;
                }
                if let Some((decl_name, name_span, after)) =
                    parse_hierarchical_name(text, tokens, name_idx)
                {
                    let init_span = ByteSpan::new(cmd_start, name_span.end);
                    let entity_idx = sink.push_entity(StructureEntity::new(
                        kind,
                        decl_name,
                        parent,
                        init_span,
                        name_span,
                        line_idx.line_span(init_span),
                        modifiers,
                    ))?;
                    active_decl = Some(entity_idx);
                    i = parse_extends_clauses(
                        text, tokens, after, cmd_indent, entity_idx, &mut sink,
                    )?;
                } else {
                    i = j + 1;
                }
            }
            "inductive" | "coinductive" => {
                scopes.record_body_indent(cmd_indent);
                let parent = scopes.current_namespace_parent();
                if kw == "coinductive" {
                    modifiers.push("coinductive".to_owned());
                }
                if let Some((decl_name, name_span, after)) =
                    parse_hierarchical_name(text, tokens, j + 1)
                {
                    let init_span = ByteSpan::new(cmd_start, name_span.end);
                    let entity_idx = sink.push_entity(StructureEntity::new(
                        EntityKind::Enum,
                        decl_name,
                        parent,
                        init_span,
                        name_span,
                        line_idx.line_span(init_span),
                        modifiers,
                    ))?;
                    active_decl = Some(entity_idx);
                    i = after;
                } else {
                    i = j + 1;
                }
            }
            "instance" => {
                scopes.record_body_indent(cmd_indent);
                let parent = scopes.current_namespace_parent();
                i = parse_instance(
                    text,
                    tokens,
                    InstanceHeader {
                        kw_idx: j,
                        cmd_start,
                        decl_indent: cmd_indent,
                        modifiers,
                        parent,
                    },
                    line_idx,
                    &mut sink,
                    &mut active_decl,
                )?;
            }
            "abbrev" => {
                scopes.record_body_indent(cmd_indent);
                let parent = scopes.current_namespace_parent();
                modifiers.push("abbrev".to_owned());
                if let Some((decl_name, name_span, after)) =
                    parse_hierarchical_name(text, tokens, j + 1)
                {
                    let init_span = ByteSpan::new(cmd_start, name_span.end);
                    let entity_idx = sink.push_entity(StructureEntity::new(
                        EntityKind::TypeAlias,
                        decl_name,
                        parent,
                        init_span,
                        name_span,
                        line_idx.line_span(init_span),
                        modifiers,
                    ))?;
                    active_decl = Some(entity_idx);
                    i = after;
                } else {
                    i = j + 1;
                }
            }
            "def" | "theorem" | "lemma" | "axiom" | "opaque" | "constant" => {
                scopes.record_body_indent(cmd_indent);
                let parent = scopes.current_namespace_parent();
                if kw != "def" {
                    modifiers.push(kw.to_owned());
                }
                if let Some((decl_name, name_span, after)) =
                    parse_hierarchical_name(text, tokens, j + 1)
                {
                    let init_span = ByteSpan::new(cmd_start, name_span.end);
                    let entity_idx = sink.push_entity(StructureEntity::new(
                        EntityKind::Function,
                        decl_name,
                        parent,
                        init_span,
                        name_span,
                        line_idx.line_span(init_span),
                        modifiers,
                    ))?;
                    active_decl = Some(entity_idx);
                    i = after;
                } else {
                    i = j + 1;
                }
            }
            _ => {
                // Non-emitting boundary command (`module`, `open`, `variable`, etc.).
                scopes.record_body_indent(cmd_indent);
                i = j + 1;
            }
        }
    }

    // Finalize trailing declaration and any unclosed namespaces at the last code token.
    if let Some(last_tok) = tokens.last() {
        let last_end = last_tok.span.end;
        close_active_decl(&mut active_decl, &mut sink.entities, line_idx, last_end);
        while let Some(frame) = scopes.pop() {
            close_namespace_frame(&frame, &mut sink.entities, line_idx, last_end);
        }
    }

    Ok((sink.entities, sink.relations))
}

#[cfg(test)]
mod tests {
    use super::LeanExtractor;
    use crate::structure::{
        EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineSpan, RelationKind,
        StructureExtractor, StructureLanguage,
    };

    fn extract_admitted(src: &str) -> FileStructure {
        let outcome = LeanExtractor.extract(
            StructureLanguage::Lean,
            src.as_bytes(),
            &ExtractionLimits::default(),
        );
        let FileOutcome::Admitted(fs) = outcome else {
            panic!("expected Admitted, got {outcome:?}");
        };
        fs
    }

    #[test]
    fn extracts_module_and_import_variants() {
        let src = "\
module

import Lean.Data.HashMap
import all Lean.Elab.Command
public import Mathlib.Algebra.Group.Defs
meta import Foo.Bar
public meta import all Baz.«Qux Mod»
";
        let fs = extract_admitted(src);
        assert_eq!(fs.entities, []);
        assert_eq!(fs.relations.len(), 5);

        let expected = [
            ("Lean.Data.HashMap", "import Lean.Data.HashMap"),
            ("Lean.Elab.Command", "import all Lean.Elab.Command"),
            ("Mathlib.Algebra.Group.Defs", "public import Mathlib.Algebra.Group.Defs"),
            ("Foo.Bar", "meta import Foo.Bar"),
            ("Baz.«Qux Mod»", "public meta import all Baz.«Qux Mod»"),
        ];
        for (rel, (target, slice)) in fs.relations.iter().zip(expected) {
            assert_eq!(rel.kind, RelationKind::Imports);
            assert_eq!(rel.source, None);
            assert_eq!(rel.target, target);
            assert_eq!(&src[rel.byte_span.start..rel.byte_span.end], slice);
        }
    }

    #[test]
    fn tracks_nested_namespaces_and_sections() {
        let src = "\
namespace Outer.Sub
section Helpers
def insideSection : Nat := 1
namespace Inner
noncomputable section
def deeplyNested : Nat := 2
end
def inInner : Nat := 3
end Inner
end Helpers
def backInOuter : Nat := 4
end Outer.Sub
def atTopLevel : Nat := 5
";
        let fs = extract_admitted(src);
        let names: Vec<(&str, EntityKind, Option<usize>)> =
            fs.entities.iter().map(|e| (e.name.as_str(), e.kind, e.parent)).collect();
        assert_eq!(
            names,
            vec![
                ("Outer.Sub", EntityKind::Namespace, None),
                ("insideSection", EntityKind::Function, Some(0)),
                ("Inner", EntityKind::Namespace, Some(0)),
                ("deeplyNested", EntityKind::Function, Some(2)),
                ("inInner", EntityKind::Function, Some(2)),
                ("backInOuter", EntityKind::Function, Some(0)),
                ("atTopLevel", EntityKind::Function, None),
            ]
        );
        // Verify enclosing namespace line spans cover through their matching `end`.
        assert_eq!(fs.entities[0].line_span, LineSpan::new(1, 12));
        assert_eq!(fs.entities[2].line_span, LineSpan::new(4, 9));
        assert_eq!(fs.entities[6].line_span, LineSpan::new(13, 13));
    }

    #[test]
    fn handles_indented_namespace_and_mutual_blocks() {
        let src = "\
namespace Math
  mutual
    def even : Nat → Bool
      | 0 => true
      | n + 1 => odd n
    def odd : Nat → Bool
      | 0 => false
      | n + 1 => even n
  end
  theorem sanity : even 0 = true := by
    rfl
end Math
";
        let fs = extract_admitted(src);
        let summary: Vec<(&str, EntityKind, Option<usize>)> =
            fs.entities.iter().map(|e| (e.name.as_str(), e.kind, e.parent)).collect();
        assert_eq!(
            summary,
            vec![
                ("Math", EntityKind::Namespace, None),
                ("even", EntityKind::Function, Some(0)),
                ("odd", EntityKind::Function, Some(0)),
                ("sanity", EntityKind::Function, Some(0)),
            ]
        );
        assert_eq!(fs.entities[3].modifiers, vec!["theorem"]);
    }

    #[test]
    fn extracts_structure_and_class_with_extends() {
        let src = "\
structure Point where
  x : Float
  y : Float
deriving Repr

structure Point3D (α : Type) extends Point, HasTag α where
  z : α

structure Sub extends toPoint : Point : Type where
  extra : Nat

class Ring (R : Type u)
    extends Semiring R, AddCommGroup R where
  one_ne_zero : True

class inductive MyDecidable (p : Prop) : Type
  | isFalse : MyDecidable p
";
        let fs = extract_admitted(src);
        let summary: Vec<(&str, EntityKind)> =
            fs.entities.iter().map(|e| (e.name.as_str(), e.kind)).collect();
        assert_eq!(
            summary,
            vec![
                ("Point", EntityKind::Struct),
                ("Point3D", EntityKind::Struct),
                ("Sub", EntityKind::Struct),
                ("Ring", EntityKind::Class),
                ("MyDecidable", EntityKind::Class),
            ]
        );
        assert_eq!(fs.entities[0].line_span, LineSpan::new(1, 4));
        assert_eq!(fs.entities[4].modifiers, vec!["inductive"]);

        let inherits: Vec<(Option<usize>, &str)> = fs
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Inherits)
            .map(|r| (r.source, r.target.as_str()))
            .collect();
        assert_eq!(
            inherits,
            vec![
                (Some(1), "Point"),
                (Some(1), "HasTag"),
                (Some(2), "Point"),
                (Some(3), "Semiring"),
                (Some(3), "AddCommGroup"),
            ]
        );
    }

    #[test]
    fn extracts_inductive_coinductive_instance_and_abbrev() {
        let src = "\
inductive Color
  | red
  | green

coinductive Stream (α : Type)
  | cons : α → Stream α → Stream α

abbrev MyNat := Nat

private abbrev SecretAlias := String

instance instReprColor : Repr Color where
  reprPrec _ _ := \"color\"

scoped instance [BEq α] : BEq (List α) where
  beq := List.beq

local instance (priority := high) instInhabited : Inhabited Color := ⟨.red⟩
";
        let fs = extract_admitted(src);
        let summary: Vec<(&str, EntityKind, Vec<&str>)> = fs
            .entities
            .iter()
            .map(|e| (e.name.as_str(), e.kind, e.modifiers.iter().map(String::as_str).collect()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("Color", EntityKind::Enum, vec![]),
                ("Stream", EntityKind::Enum, vec!["coinductive"]),
                ("MyNat", EntityKind::TypeAlias, vec!["abbrev"]),
                ("SecretAlias", EntityKind::TypeAlias, vec!["private", "abbrev"]),
                ("instReprColor", EntityKind::Impl, vec![]),
                ("BEq", EntityKind::Impl, vec!["scoped"]),
                ("instInhabited", EntityKind::Impl, vec!["local"]),
            ]
        );

        let impls: Vec<(Option<usize>, &str)> = fs
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Implements)
            .map(|r| (r.source, r.target.as_str()))
            .collect();
        assert_eq!(impls, vec![(Some(4), "Repr"), (Some(5), "BEq"), (Some(6), "Inhabited")]);
    }

    #[test]
    fn extracts_function_family_with_modifiers_and_attributes() {
        let src = "\
@[simp]
private noncomputable def helper (x : Nat) : Nat :=
  x + 1

@[simp [helper]]
protected theorem main_thm : True := by
  trivial

lemma aux_lemma : 1 = 1 := rfl

partial def loop (n : Nat) : Nat := loop n

axiom ext_ax : True

opaque hiddenVal : Nat

constant legacyVal : Nat
";
        let fs = extract_admitted(src);
        let summary: Vec<(&str, EntityKind, Vec<&str>)> = fs
            .entities
            .iter()
            .map(|e| (e.name.as_str(), e.kind, e.modifiers.iter().map(String::as_str).collect()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("helper", EntityKind::Function, vec!["private", "noncomputable"]),
                ("main_thm", EntityKind::Function, vec!["protected", "theorem"]),
                ("aux_lemma", EntityKind::Function, vec!["lemma"]),
                ("loop", EntityKind::Function, vec!["partial"]),
                ("ext_ax", EntityKind::Function, vec!["axiom"]),
                ("hiddenVal", EntityKind::Function, vec!["opaque"]),
                ("legacyVal", EntityKind::Function, vec!["constant"]),
            ]
        );
        // Verify exact name_span slices match authored names.
        for entity in &fs.entities {
            assert_eq!(&src[entity.name_span.start..entity.name_span.end], entity.name);
        }
        // Verify byte_span starts at `@[simp]` and trims trailing blank lines.
        let helper = &fs.entities[0];
        assert_eq!(
            &src[helper.byte_span.start..helper.byte_span.end],
            "@[simp]\nprivate noncomputable def helper (x : Nat) : Nat :=\n  x + 1"
        );
    }

    #[test]
    fn ignores_comments_strings_and_handles_primes_and_guillemets() {
        let src = r###"
-- def fakeLineComment := 0

/- outer comment
   /- nested comment
      def fakeNested := 1
   -/
   theorem fakeOuter : True := trivial
-/

/-- Doc comment with def fakeDoc := 2 -/
def foo' (x' : Nat) : Nat :=
  let s := "escaped \" quote
def fakeInString := 3
"
  let r1 := r#"
def fakeInRaw1 := 4
"#
  let r2 := r##" contains "#
def fakeInRaw2 := 5
"##
  let c1 := 'a'
  let c2 := '\n'
  let c3 := '\''
  x'

/-! Module doc with structure FakeDoc where -/
def «my name» : Nat := 42

def Foo.«bar baz».qux' : Nat := 7
"###;
        let fs = extract_admitted(src);
        let names: Vec<&str> = fs.entities.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["foo'", "«my name»", "Foo.«bar baz».qux'"]);
        for entity in &fs.entities {
            assert_eq!(&src[entity.name_span.start..entity.name_span.end], entity.name);
        }
    }

    #[test]
    fn ignores_indented_proof_and_where_bodies() {
        let src = "\
def outer (n : Nat) : Nat :=
  go n
where
  go : Nat → Nat
    | 0 => 0
    | k + 1 => go k

theorem proof_body : True := by
  have h : True := trivial
  exact h

#check outer
";
        let fs = extract_admitted(src);
        let names: Vec<&str> = fs.entities.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["outer", "proof_body"]);
        assert_eq!(fs.entities[0].line_span, LineSpan::new(1, 6));
        assert_eq!(fs.entities[1].line_span, LineSpan::new(8, 10));
    }

    #[test]
    fn rejects_non_utf8_as_unsupported() {
        let outcome = LeanExtractor.extract(
            StructureLanguage::Lean,
            &[0xFF, 0xFE, b'd', b'e', b'f'],
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Unsupported(_)));
    }

    #[test]
    fn rejects_unclosed_block_comment_as_parse_error() {
        for bad in ["/- unclosed", "/- outer /- inner -/", "/-- doc unclosed", "/-/"] {
            let outcome = LeanExtractor.extract(
                StructureLanguage::Lean,
                bad.as_bytes(),
                &ExtractionLimits::default(),
            );
            assert!(
                matches!(outcome, FileOutcome::ParseError(_)),
                "expected ParseError for {bad:?}, got {outcome:?}"
            );
        }
    }

    #[test]
    fn enforces_per_file_limits_as_capped() {
        let src = "\
import A
import B
def one := 1
def two := 2
";
        let entity_capped = LeanExtractor.extract(
            StructureLanguage::Lean,
            src.as_bytes(),
            &ExtractionLimits::default().with_per_file_limits(1, 10),
        );
        assert!(matches!(entity_capped, FileOutcome::Capped(_)));

        let relation_capped = LeanExtractor.extract(
            StructureLanguage::Lean,
            src.as_bytes(),
            &ExtractionLimits::default().with_per_file_limits(10, 1),
        );
        assert!(matches!(relation_capped, FileOutcome::Capped(_)));

        let size_capped = LeanExtractor.extract(
            StructureLanguage::Lean,
            src.as_bytes(),
            &ExtractionLimits::default().with_max_file_bytes(4),
        );
        assert!(matches!(size_capped, FileOutcome::Capped(_)));

        let wrong_lang = LeanExtractor.extract(
            StructureLanguage::Rust,
            b"def one := 1\n",
            &ExtractionLimits::default(),
        );
        assert_eq!(wrong_lang, FileOutcome::Inapplicable);
    }

    #[test]
    fn repeated_orphan_modifiers_and_attributes_scan_linearly() {
        let mut src = String::with_capacity(50_000 * 14);
        for _ in 0..25_000 {
            src.push_str("private\n");
            src.push_str("@[a]\n");
        }
        src.push_str("def after := 1\n");
        let fs = extract_admitted(&src);
        assert_eq!(fs.entities.len(), 1);
        assert_eq!(fs.entities[0].name, "after");
    }

    #[test]
    fn stray_modifier_before_end_still_closes_namespace() {
        let src = "\
namespace Outer
def inside := 1
private
end Outer
def outside := 2
";
        let fs = extract_admitted(src);
        assert_eq!(fs.entities.len(), 3);
        assert_eq!(fs.entities[0].name, "Outer");
        assert_eq!(fs.entities[1].name, "inside");
        assert_eq!(fs.entities[1].parent, Some(0));
        assert_eq!(fs.entities[2].name, "outside");
        assert_eq!(fs.entities[2].parent, None);
    }

    #[test]
    fn deep_unclosed_scopes_and_unclosed_instance_quantifiers_scan_linearly() {
        // 1. Deep section stack + unmatched `end` + dotted `end` + mutual scopes.
        let mut src = String::new();
        for _ in 0..10_000 {
            src.push_str("section A\n");
        }
        for _ in 0..5_000 {
            src.push_str("end Missing\n");
        }
        src.push_str("end B");
        for _ in 0..1_000 {
            src.push_str(".A");
        }
        src.push('\n');
        for _ in 0..10_000 {
            src.push_str("mutual\n");
        }
        src.push_str("def ok := 1\n");
        let fs = extract_admitted(&src);
        assert_eq!(fs.entities.len(), 1);
        assert_eq!(fs.entities[0].name, "ok");

        // 2. Repeated unclosed `instance : ∀ (` followed by many trailing tokens.
        let mut inst_src = String::new();
        for _ in 0..2_000 {
            inst_src.push_str("instance : ∀ (\n");
        }
        for _ in 0..20_000 {
            inst_src.push_str("  x\n");
        }
        let fs2 = extract_admitted(&inst_src);
        assert_eq!(fs2.entities.len(), 2_000);

        // 3. Long dotted namespace peeled one segment at a time (`end A` × 20,000).
        let mut ns_src = String::from("namespace ");
        for k in 0..20_000 {
            if k > 0 {
                ns_src.push('.');
            }
            ns_src.push('A');
        }
        ns_src.push('\n');
        for _ in 0..20_000 {
            ns_src.push_str("end A\n");
        }
        ns_src.push_str("def after_ns := 1\n");
        let fs3 = extract_admitted(&ns_src);
        assert_eq!(fs3.entities.len(), 2);
        assert_eq!(fs3.entities[1].name, "after_ns");
        assert_eq!(fs3.entities[1].parent, None);

        // 4. Strictly-increasing indent `instance : ∀` inside an indented `section`.
        let mut indented_inst = String::from("section\n");
        indented_inst.push_str(&" ".repeat(400));
        indented_inst.push_str("open X\n");
        for k in 0..400 {
            indented_inst.push_str(&" ".repeat(k));
            indented_inst.push_str("instance : ∀\n");
        }
        indented_inst.push_str(&" ".repeat(400));
        for _ in 0..50_000 {
            indented_inst.push(';');
        }
        indented_inst.push('\n');
        let fs4 = extract_admitted(&indented_inst);
        assert_eq!(fs4.entities.len(), 1);
    }

    #[test]
    fn extracts_anonymous_instance_after_implicit_and_class_binders() {
        let src = "\
instance : {α : Type} → [Bar α] → Foo α := by
  exact sorry

instance : [DecidableEq Nat] -> MyClass Nat where
  op := id
";
        let fs = extract_admitted(src);
        assert_eq!(fs.entities.len(), 2);
        assert_eq!(fs.entities[0].name, "Foo");
        assert_eq!(fs.entities[1].name, "MyClass");
        assert_eq!(fs.relations.len(), 2);
        assert_eq!(fs.relations[0].kind, RelationKind::Implements);
        assert_eq!(fs.relations[0].target, "Foo");
        assert_eq!(fs.relations[1].kind, RelationKind::Implements);
        assert_eq!(fs.relations[1].target, "MyClass");
    }
}
