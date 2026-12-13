//! Language-aware O(N) lexical preflight guarding recursive-descent parsers
//! (`ruff_python_parser`, `oxc_parser`, `syn`) against stack-overflowing crafted inputs.

use super::{FileOutcome, StructureLanguage};

/// Maximum nested delimiter, angle-bracket, or JSX element depth admitted before invoking
/// recursive-descent parsers (`ruff_python_parser`, `oxc_parser`, `syn`).
pub(crate) const MAX_NESTING_DEPTH: usize = 256;

/// Maximum consecutive prefix/unary operator bytes (`!`, `~`, `-`, `+`, `*`, `&`)
/// admitted before invoking recursive-descent parsers.
pub(crate) const MAX_UNARY_RUN: usize = 256;

/// Maximum recursion-inducing keyword/ternary/closure chain length within one statement
/// or delimiter frame admitted before invoking recursive-descent parsers.
pub(crate) const MAX_CHAIN_DEPTH: usize = 256;

/// Maximum Python indentation depth admitted before invoking `ruff_python_parser`.
pub(crate) const MAX_PYTHON_INDENT_LEVELS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flavor {
    Python,
    JsTs { allow_jsx: bool },
    Rust,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveMode {
    PyFString { quote: u8, triple: bool },
    JsTemplate,
    CodeInInterpolation { close_at_depth: usize },
}

/// Fast O(N) language-aware lexical preflight guarding recursive-descent parsers against
/// stack overflows on crafted deeply nested inputs while avoiding false positives on
/// comments, strings, raw strings, and char literals.
pub(crate) fn check_recursion_preflight(
    source: &[u8],
    language: StructureLanguage,
) -> Result<(), FileOutcome> {
    let flavor = match language {
        StructureLanguage::Python => Flavor::Python,
        StructureLanguage::JavaScript | StructureLanguage::TypeScript => {
            Flavor::JsTs { allow_jsx: false }
        }
        StructureLanguage::Jsx | StructureLanguage::Tsx => Flavor::JsTs { allow_jsx: true },
        StructureLanguage::Rust => Flavor::Rust,
        StructureLanguage::Lean => return Ok(()),
    };
    scan_preflight(source, flavor)
}

#[allow(clippy::too_many_lines)]
fn scan_preflight(source: &[u8], flavor: Flavor) -> Result<(), FileOutcome> {
    let mut depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut jsx_depth: usize = 0;
    let mut unary_run: usize = 0;
    let mut chain_stack: Vec<usize> = vec![0];
    let mut indent_stack: Vec<usize> = if flavor == Flavor::Python { vec![0] } else { Vec::new() };
    let mut mode_stack: Vec<ActiveMode> = Vec::new();

    let mut i = 0usize;
    let mut at_line_start = true;
    let mut line_indent = 0usize;
    let mut prev_ident_or_close = false;
    let mut prev_line_backslash = false;

    while i < source.len() {
        // Handle active string-interpolation carrier modes (`PyFString` / `JsTemplate`).
        match mode_stack.last().copied() {
            Some(ActiveMode::PyFString { quote, triple }) => {
                let b = source[i];
                if b == b'\\' {
                    i = (i + 2).min(source.len());
                    continue;
                }
                if triple
                    && b == quote
                    && source.get(i + 1) == Some(&quote)
                    && source.get(i + 2) == Some(&quote)
                {
                    mode_stack.pop();
                    i += 3;
                    prev_ident_or_close = true;
                    continue;
                }
                if !triple && (b == quote || b == b'\n') {
                    mode_stack.pop();
                    if b == b'\n' {
                        at_line_start = true;
                        line_indent = 0;
                    }
                    i += 1;
                    prev_ident_or_close = b == quote;
                    continue;
                }
                if b == b'{' {
                    if source.get(i + 1) == Some(&b'{') {
                        i += 2;
                        continue;
                    }
                    let close_at_depth = depth;
                    depth += 1;
                    check_depth(depth)?;
                    chain_stack.push(0);
                    mode_stack.push(ActiveMode::CodeInInterpolation { close_at_depth });
                    unary_run = 0;
                    prev_ident_or_close = false;
                    i += 1;
                    continue;
                }
                if b == b'}' && source.get(i + 1) == Some(&b'}') {
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }
            Some(ActiveMode::JsTemplate) => {
                let b = source[i];
                if b == b'\\' {
                    i = (i + 2).min(source.len());
                    continue;
                }
                if b == b'`' {
                    mode_stack.pop();
                    i += 1;
                    prev_ident_or_close = true;
                    continue;
                }
                if b == b'$' && source.get(i + 1) == Some(&b'{') {
                    let close_at_depth = depth;
                    depth += 1;
                    check_depth(depth)?;
                    chain_stack.push(0);
                    mode_stack.push(ActiveMode::CodeInInterpolation { close_at_depth });
                    unary_run = 0;
                    prev_ident_or_close = false;
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }
            Some(ActiveMode::CodeInInterpolation { .. }) | None => {}
        }

        let b = source[i];
        if at_line_start {
            if b == b' ' {
                line_indent += 1;
                i += 1;
                continue;
            }
            if b == b'\t' {
                line_indent += 4;
                i += 1;
                continue;
            }
            if b == b'\n' || b == b'\r' {
                line_indent = 0;
                i += 1;
                continue;
            }
            at_line_start = false;
            if flavor == Flavor::Python && depth == 0 && b != b'#' {
                let top = indent_stack.last().copied().unwrap_or(0);
                if line_indent > top {
                    indent_stack.push(line_indent);
                    if indent_stack.len() > MAX_PYTHON_INDENT_LEVELS {
                        return Err(FileOutcome::Capped(format!(
                            "source indentation depth exceeded limit ({MAX_PYTHON_INDENT_LEVELS})"
                        )));
                    }
                } else {
                    while indent_stack.len() > 1
                        && indent_stack.last().copied().unwrap_or(0) > line_indent
                    {
                        indent_stack.pop();
                    }
                }
            }
        }

        // Language-specific comments.
        match flavor {
            Flavor::Python => {
                if b == b'#' {
                    i = skip_to_newline(source, i + 1);
                    continue;
                }
            }
            Flavor::JsTs { .. } => {
                if b == b'/' && source.get(i + 1) == Some(&b'/') {
                    i = skip_to_newline(source, i + 2);
                    continue;
                }
                if b == b'/' && source.get(i + 1) == Some(&b'*') {
                    i = skip_block_comment(source, i + 2, false);
                    continue;
                }
                if b == b'/'
                    && !prev_ident_or_close
                    && let Some(after_regex) = try_skip_js_regex(source, i)
                {
                    unary_run = 0;
                    prev_ident_or_close = true;
                    i = after_regex;
                    continue;
                }
            }
            Flavor::Rust => {
                if b == b'/' && source.get(i + 1) == Some(&b'/') {
                    i = skip_to_newline(source, i + 2);
                    continue;
                }
                if b == b'/' && source.get(i + 1) == Some(&b'*') {
                    i = skip_block_comment(source, i + 2, true);
                    continue;
                }
            }
        }

        // Newlines.
        if b == b'\n' {
            at_line_start = true;
            line_indent = 0;
            if flavor == Flavor::Python
                && depth == 0
                && !prev_line_backslash
                && let Some(top) = chain_stack.last_mut()
            {
                *top = 0;
            }
            prev_line_backslash = false;
            i += 1;
            continue;
        }

        // Language-specific string / char / template literals.
        match flavor {
            Flavor::Python => {
                if b == b'\'' || b == b'"' {
                    let triple = source.get(i + 1) == Some(&b) && source.get(i + 2) == Some(&b);
                    let quote_len = if triple { 3 } else { 1 };
                    unary_run = 0;
                    if is_python_fstring_prefix(source, i) {
                        depth += 1;
                        check_depth(depth)?;
                        // Nested f-string depth is bounded via `mode_stack` + `depth` pop below;
                        // subtract the temporary probe so `depth` counts open braces/delimiters.
                        depth -= 1;
                        if mode_stack.len() >= MAX_NESTING_DEPTH {
                            return Err(FileOutcome::Capped(format!(
                                "source nesting depth exceeded limit ({MAX_NESTING_DEPTH})"
                            )));
                        }
                        mode_stack.push(ActiveMode::PyFString { quote: b, triple });
                        i += quote_len;
                        continue;
                    }
                    i = if triple {
                        skip_python_triple_string(source, i + 3, b)
                    } else {
                        skip_single_line_quoted(source, i + 1, b)
                    };
                    prev_ident_or_close = true;
                    prev_line_backslash = false;
                    continue;
                }
            }
            Flavor::JsTs { .. } => {
                if b == b'\'' || b == b'"' {
                    unary_run = 0;
                    i = skip_single_line_quoted(source, i + 1, b);
                    prev_ident_or_close = true;
                    continue;
                }
                if b == b'`' {
                    unary_run = 0;
                    if mode_stack.len() >= MAX_NESTING_DEPTH {
                        return Err(FileOutcome::Capped(format!(
                            "source nesting depth exceeded limit ({MAX_NESTING_DEPTH})"
                        )));
                    }
                    mode_stack.push(ActiveMode::JsTemplate);
                    i += 1;
                    continue;
                }
            }
            Flavor::Rust => {
                if let Some(after_raw) = try_skip_rust_raw_string(source, i) {
                    unary_run = 0;
                    prev_ident_or_close = true;
                    i = after_raw;
                    continue;
                }
                if b == b'"' {
                    unary_run = 0;
                    i = skip_rust_string(source, i + 1);
                    prev_ident_or_close = true;
                    continue;
                }
                if b == b'\'' {
                    if let Some(after_char) = try_skip_rust_char_literal(source, i) {
                        unary_run = 0;
                        prev_ident_or_close = true;
                        i = after_char;
                        continue;
                    }
                    // Otherwise it's a Rust lifetime (`'a`, `'static`, `'_`); consume the `'`.
                    unary_run = 0;
                    prev_ident_or_close = false;
                    i += 1;
                    continue;
                }
            }
        }

        // Identifiers & recursion-inducing keywords.
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < source.len() && is_ident_continue(source[i]) {
                i += 1;
            }
            let word = &source[start..i];
            unary_run = 0;
            prev_line_backslash = false;
            if is_chain_keyword(flavor, word) {
                increment_chain(&mut chain_stack)?;
                prev_ident_or_close = false;
            } else {
                prev_ident_or_close = !is_jsx_prefix_keyword(flavor, word);
            }
            continue;
        }

        // Standard delimiters & punctuation.
        match b {
            b'(' | b'[' | b'{' => {
                depth += 1;
                check_depth(depth)?;
                chain_stack.push(0);
                unary_run = 0;
                prev_ident_or_close = false;
                prev_line_backslash = false;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                if chain_stack.len() > 1 {
                    chain_stack.pop();
                }
                if b == b'}' {
                    angle_depth = 0;
                    if let Some(ActiveMode::CodeInInterpolation { close_at_depth }) =
                        mode_stack.last().copied()
                        && depth == close_at_depth
                    {
                        mode_stack.pop();
                    }
                }
                unary_run = 0;
                prev_ident_or_close = true;
                prev_line_backslash = false;
                i += 1;
            }
            b';' => {
                if let Some(top) = chain_stack.last_mut() {
                    *top = 0;
                }
                angle_depth = 0;
                jsx_depth = 0;
                unary_run = 0;
                prev_ident_or_close = false;
                prev_line_backslash = false;
                i += 1;
            }
            b',' => {
                if let Some(top) = chain_stack.last_mut() {
                    *top = 0;
                }
                unary_run = 0;
                prev_ident_or_close = false;
                prev_line_backslash = false;
                i += 1;
            }
            b'<' if flavor != Flavor::Python => {
                unary_run = 0;
                prev_line_backslash = false;
                let next = source.get(i + 1).copied();
                if matches!(next, Some(b'=' | b'<')) {
                    prev_ident_or_close = false;
                    i += 2;
                } else if matches!(flavor, Flavor::JsTs { allow_jsx: true }) && next == Some(b'/') {
                    jsx_depth = jsx_depth.saturating_sub(1);
                    prev_ident_or_close = false;
                    i += 2;
                } else {
                    angle_depth += 1;
                    check_depth(angle_depth)?;
                    if matches!(flavor, Flavor::JsTs { allow_jsx: true })
                        && !prev_ident_or_close
                        && matches!(next, Some(b'>' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'$'))
                    {
                        jsx_depth += 1;
                        check_depth(jsx_depth)?;
                    }
                    prev_ident_or_close = false;
                    i += 1;
                }
            }
            b'>' if flavor != Flavor::Python => {
                unary_run = 0;
                prev_line_backslash = false;
                let prev = i.checked_sub(1).and_then(|p| source.get(p)).copied();
                let next = source.get(i + 1).copied();
                if matches!(prev, Some(b'-' | b'=')) || next == Some(b'=') {
                    prev_ident_or_close = false;
                } else {
                    angle_depth = angle_depth.saturating_sub(1);
                    if matches!(flavor, Flavor::JsTs { allow_jsx: true }) && prev == Some(b'/') {
                        jsx_depth = jsx_depth.saturating_sub(1);
                    }
                    prev_ident_or_close = false;
                }
                i += 1;
            }
            b'?' if matches!(flavor, Flavor::JsTs { .. }) => {
                unary_run = 0;
                prev_ident_or_close = false;
                let next = source.get(i + 1).copied();
                if matches!(next, Some(b'.' | b'?')) {
                    i += 2;
                } else {
                    increment_chain(&mut chain_stack)?;
                    i += 1;
                }
            }
            b'|' if flavor == Flavor::Rust => {
                unary_run = 0;
                prev_ident_or_close = false;
                if source.get(i + 1) == Some(&b'|') {
                    increment_chain(&mut chain_stack)?;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            b'!' | b'~' | b'-' | b'+' | b'*' | b'&' => {
                unary_run += 1;
                if unary_run > MAX_UNARY_RUN {
                    return Err(FileOutcome::Capped(format!(
                        "source unary-operator depth exceeded limit ({MAX_UNARY_RUN})"
                    )));
                }
                prev_ident_or_close = false;
                prev_line_backslash = false;
                i += 1;
            }
            b'\\' => {
                unary_run = 0;
                prev_ident_or_close = false;
                prev_line_backslash = true;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => {
                i += 1;
            }
            _ => {
                unary_run = 0;
                prev_ident_or_close = b.is_ascii_digit();
                prev_line_backslash = false;
                i += 1;
            }
        }
    }
    Ok(())
}

fn check_depth(depth: usize) -> Result<(), FileOutcome> {
    if depth > MAX_NESTING_DEPTH {
        return Err(FileOutcome::Capped(format!(
            "source nesting depth exceeded limit ({MAX_NESTING_DEPTH})"
        )));
    }
    Ok(())
}

fn increment_chain(chain_stack: &mut [usize]) -> Result<(), FileOutcome> {
    if let Some(top) = chain_stack.last_mut() {
        *top += 1;
        if *top > MAX_CHAIN_DEPTH {
            return Err(FileOutcome::Capped(format!(
                "source expression/statement chain depth exceeded limit ({MAX_CHAIN_DEPTH})"
            )));
        }
    }
    Ok(())
}

const fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

fn is_chain_keyword(flavor: Flavor, word: &[u8]) -> bool {
    match flavor {
        Flavor::Python => {
            matches!(word, b"not" | b"await" | b"lambda" | b"if" | b"else" | b"yield")
        }
        Flavor::JsTs { .. } => matches!(
            word,
            b"if"
                | b"else"
                | b"while"
                | b"for"
                | b"with"
                | b"typeof"
                | b"void"
                | b"delete"
                | b"await"
                | b"yield"
                | b"new"
        ),
        Flavor::Rust => matches!(
            word,
            b"if"
                | b"else"
                | b"while"
                | b"for"
                | b"loop"
                | b"return"
                | b"break"
                | b"yield"
                | b"box"
                | b"move"
                | b"async"
                | b"dyn"
                | b"impl"
                | b"mut"
                | b"const"
                | b"ref"
        ),
    }
}

fn is_jsx_prefix_keyword(flavor: Flavor, word: &[u8]) -> bool {
    matches!(flavor, Flavor::JsTs { allow_jsx: true })
        && matches!(word, b"return" | b"case" | b"default" | b"throw" | b"in" | b"of")
}

fn skip_to_newline(source: &[u8], mut i: usize) -> usize {
    while i < source.len() && source[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_block_comment(source: &[u8], mut i: usize, nested: bool) -> usize {
    let mut level = 1usize;
    while i < source.len() && level > 0 {
        if nested && source[i] == b'/' && source.get(i + 1) == Some(&b'*') {
            level += 1;
            i += 2;
        } else if source[i] == b'*' && source.get(i + 1) == Some(&b'/') {
            level -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    i
}

fn try_skip_js_regex(source: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    let mut in_class = false;
    while i < source.len() {
        let b = source[i];
        if b == b'\n' || b == b'\r' {
            return None;
        }
        if b == b'\\' {
            if i + 1 >= source.len() || matches!(source[i + 1], b'\n' | b'\r') {
                return None;
            }
            i += 2;
            continue;
        }
        if in_class {
            if b == b']' {
                in_class = false;
            }
            i += 1;
            continue;
        }
        if b == b'[' {
            in_class = true;
            i += 1;
            continue;
        }
        if b == b'/' {
            // Skip regex flags (ASCII letters).
            i += 1;
            while i < source.len() && source[i].is_ascii_alphabetic() {
                i += 1;
            }
            return Some(i);
        }
        i += 1;
    }
    None
}

fn skip_single_line_quoted(source: &[u8], mut i: usize, quote: u8) -> usize {
    while i < source.len() {
        let b = source[i];
        if b == b'\\' {
            i = (i + 2).min(source.len());
        } else if b == quote {
            return i + 1;
        } else if b == b'\n' {
            // Unescaped newline ends a single-line string (also prevents regexes like `/"/`
            // in JS/TS from inverting string state across lines).
            return i;
        } else {
            i += 1;
        }
    }
    i
}

fn skip_python_triple_string(source: &[u8], mut i: usize, quote: u8) -> usize {
    while i < source.len() {
        let b = source[i];
        if b == b'\\' {
            i = (i + 2).min(source.len());
        } else if b == quote
            && source.get(i + 1) == Some(&quote)
            && source.get(i + 2) == Some(&quote)
        {
            return i + 3;
        } else {
            i += 1;
        }
    }
    i
}

fn is_python_fstring_prefix(source: &[u8], quote_pos: usize) -> bool {
    let mut start = quote_pos;
    while start > 0 && source[start - 1].is_ascii_alphabetic() {
        start -= 1;
        if quote_pos - start > 2 {
            return false;
        }
    }
    if start == quote_pos {
        return false;
    }
    if start > 0 && is_ident_continue(source[start - 1]) {
        return false;
    }
    let prefix = &source[start..quote_pos];
    prefix.iter().any(|&c| c == b'f' || c == b'F')
        && prefix.iter().all(|&c| matches!(c, b'f' | b'F' | b'r' | b'R'))
}

fn skip_rust_string(source: &[u8], mut i: usize) -> usize {
    while i < source.len() {
        let b = source[i];
        if b == b'\\' {
            i = (i + 2).min(source.len());
        } else if b == b'"' {
            return i + 1;
        } else {
            i += 1;
        }
    }
    i
}

fn try_skip_rust_raw_string(source: &[u8], start: usize) -> Option<usize> {
    if start > 0 && is_ident_continue(source[start - 1]) {
        return None;
    }
    let mut i = start;
    if matches!(source.get(i), Some(b'b' | b'c')) && source.get(i + 1) == Some(&b'r') {
        i += 2;
    } else if source.get(i) == Some(&b'r') {
        i += 1;
    } else {
        return None;
    }
    let hash_start = i;
    while source.get(i) == Some(&b'#') {
        i += 1;
    }
    let hashes = i - hash_start;
    if source.get(i) != Some(&b'"') {
        return None;
    }
    i += 1;
    while i < source.len() {
        if source[i] == b'"' {
            let mut matched = 0usize;
            while matched < hashes && source.get(i + 1 + matched) == Some(&b'#') {
                matched += 1;
            }
            if matched == hashes {
                return Some(i + 1 + hashes);
            }
        }
        i += 1;
    }
    Some(source.len())
}

fn try_skip_rust_char_literal(source: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    let first = *source.get(i)?;
    if first == b'\n' || first == b'\r' || first == b'\'' {
        return None;
    }
    if first == b'\\' {
        // Escaped char: `'\''`, `'\\'`, `'\n'`, `'\x7f'`, `'\u{10ffff}'`.
        i += 2;
        let limit = (start + 16).min(source.len());
        while i < limit {
            let b = source[i];
            if b == b'\'' {
                return Some(i + 1);
            }
            if b == b'\n' || b == b'\r' {
                return None;
            }
            i += 1;
        }
        return None;
    }
    // Single UTF-8 scalar followed immediately by `'`.
    let ch_len = match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => return None,
    };
    if source.get(i + ch_len) == Some(&b'\'') { Some(i + ch_len + 1) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_comment_in_string_bypass_for_all_languages() {
        let parens = format!("{}{}", "(".repeat(400), ")".repeat(400));

        let py = format!("x = \"#\" + {parens}\n");
        assert!(matches!(
            check_recursion_preflight(py.as_bytes(), StructureLanguage::Python),
            Err(FileOutcome::Capped(_))
        ));

        let js = format!("const x = \"//\" + {parens};\n");
        assert!(matches!(
            check_recursion_preflight(js.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));

        let rs = format!("fn f() {{ let _ = (\"//\", {parens}); }}\n");
        assert!(matches!(
            check_recursion_preflight(rs.as_bytes(), StructureLanguage::Rust),
            Err(FileOutcome::Capped(_))
        ));
    }

    #[test]
    fn blocks_template_and_fstring_interpolation_nesting() {
        let parens = format!("{}{}", "(".repeat(400), ")".repeat(400));

        let py = format!("x = f\"{{{parens}}}\"\n");
        assert!(matches!(
            check_recursion_preflight(py.as_bytes(), StructureLanguage::Python),
            Err(FileOutcome::Capped(_))
        ));

        let js = format!("const x = `${{{parens}}}`;\n");
        assert!(matches!(
            check_recursion_preflight(js.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));

        // Nested brace inside template interpolation must not prematurely end interpolation.
        let js_nested_brace = format!("const x = `${{ {{a: 1}} + {parens} }}`;\n");
        assert!(matches!(
            check_recursion_preflight(js_nested_brace.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));

        // Regex containing `//` in a character class must not hide following nesting.
        let js_regex_bypass = format!("const r = /[//]/; const x = {parens};\n");
        assert!(matches!(
            check_recursion_preflight(js_regex_bypass.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));
    }

    #[test]
    fn blocks_angle_jsx_and_keyword_recursion_chains() {
        let generics = format!("type T = {}u8{};\n", "A<".repeat(300), ">".repeat(300));
        assert!(matches!(
            check_recursion_preflight(generics.as_bytes(), StructureLanguage::TypeScript),
            Err(FileOutcome::Capped(_))
        ));
        assert!(matches!(
            check_recursion_preflight(generics.as_bytes(), StructureLanguage::Rust),
            Err(FileOutcome::Capped(_))
        ));

        let jsx = format!("const x = {}{};\n", "<a>".repeat(300), "</a>".repeat(300));
        assert!(matches!(
            check_recursion_preflight(jsx.as_bytes(), StructureLanguage::Jsx),
            Err(FileOutcome::Capped(_))
        ));

        let js_if = format!("{}x();\n", "if (1) ".repeat(300));
        assert!(matches!(
            check_recursion_preflight(js_if.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));

        let js_if_comma = format!("{}x();\n", "if (1, 2) ".repeat(300));
        assert!(matches!(
            check_recursion_preflight(js_if_comma.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));

        let py_not = format!("x = {}True\n", "not ".repeat(300));
        assert!(matches!(
            check_recursion_preflight(py_not.as_bytes(), StructureLanguage::Python),
            Err(FileOutcome::Capped(_))
        ));

        let rs_mut = format!("type T = {}u8;\n", "&mut ".repeat(300));
        assert!(matches!(
            check_recursion_preflight(rs_mut.as_bytes(), StructureLanguage::Rust),
            Err(FileOutcome::Capped(_))
        ));

        let rs_closure = format!("fn f() {{ let _ = {}1; }}\n", "|| ".repeat(300));
        assert!(matches!(
            check_recursion_preflight(rs_closure.as_bytes(), StructureLanguage::Rust),
            Err(FileOutcome::Capped(_))
        ));
    }

    #[test]
    fn avoids_false_positives_on_banners_strings_generics_and_sibling_jsx() {
        // 300-dash block comment banner + 300 quoted `(` in Rust & JS.
        let banner = format!("/* {} */\n", "-".repeat(300));
        let quoted_parens = "\"(\", ".repeat(300);
        let rs_ok = format!(
            "{banner}fn f<'a>(x: &'a str) {{ let _ = [{quoted_parens}]; let _ = '('; let _ = r#\"{}\"#; }}\n",
            "(".repeat(300)
        );
        assert!(check_recursion_preflight(rs_ok.as_bytes(), StructureLanguage::Rust).is_ok());

        let js_ok = format!(
            "{banner}const re = /\"/;\nconst arr = [{quoted_parens}];\nconst news = [{}];\n",
            "new Foo(), ".repeat(300)
        );
        assert!(check_recursion_preflight(js_ok.as_bytes(), StructureLanguage::JavaScript).is_ok());

        let tsx_ok = format!(
            "const items = <ul>{}</ul>;\nconst types = [{}];\n",
            "<li>item</li>".repeat(300),
            "x as Array<string>, ".repeat(300)
        );
        assert!(check_recursion_preflight(tsx_ok.as_bytes(), StructureLanguage::Tsx).is_ok());

        // Python docstring with 300 dashes and 300 indented lines inside a list continuation.
        let mut py_ok = format!("\"\"\"{}\"\"\"\nxs = [\n", "-".repeat(300));
        for depth in 0..200 {
            py_ok.push_str(&" ".repeat(depth));
            py_ok.push_str("\"(\",\n");
        }
        py_ok.push_str("]\n");
        assert!(check_recursion_preflight(py_ok.as_bytes(), StructureLanguage::Python).is_ok());
    }
}
