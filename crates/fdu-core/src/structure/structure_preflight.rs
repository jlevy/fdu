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
    PyFormatSpec { close_at_depth: usize },
    JsTemplate,
    JsxOpenTag { after_name: bool, saw_const: bool, type_arg_angles: usize },
    JsxText,
    CodeInInterpolation { close_at_depth: usize, is_python_fstring: bool },
}

/// Fast O(N) language-aware lexical preflight guarding recursive-descent parsers against
/// stack overflows on crafted deeply nested inputs while avoiding false positives on
/// comments, strings, raw strings, char literals, format specs, and JSX text.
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
        StructureLanguage::Lean | StructureLanguage::C | StructureLanguage::Cpp => return Ok(()),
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
    // Parallel to open `(`: tracks whether the `(` belonged to `if`/`while`/`for`/`with`
    // in JS/TS so closing `)` permits a following `/regex/` literal.
    let mut paren_is_cond: Vec<bool> = Vec::new();

    let mut i = 0usize;
    let mut at_line_start = true;
    let mut line_indent = 0usize;
    let mut prev_ident_or_close = false;
    let mut prev_cond_keyword = false;
    let mut prev_line_backslash = false;
    let mut reset_chain_after_brace = false;

    while i < source.len() {
        // Handle non-code carrier modes (`PyFString`, `PyFormatSpec`, `JsTemplate`,
        // `JsxOpenTag`, `JsxText`).
        match mode_stack.last().copied() {
            Some(ActiveMode::PyFString { quote, triple }) => {
                let b = source[i];
                if b == b'\\' {
                    i = advance_escape(source, i);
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
                if !triple && (b == quote || b == b'\n' || b == b'\r') {
                    mode_stack.pop();
                    if b == b'\n' || b == b'\r' {
                        at_line_start = true;
                        line_indent = 0;
                        i += usize::from(b == b'\r' && source.get(i + 1) == Some(&b'\n')) + 1;
                    } else {
                        i += 1;
                    }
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
                    push_mode(
                        &mut mode_stack,
                        ActiveMode::CodeInInterpolation { close_at_depth, is_python_fstring: true },
                    )?;
                    unary_run = 0;
                    prev_ident_or_close = false;
                    prev_cond_keyword = false;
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
            Some(ActiveMode::PyFormatSpec { close_at_depth }) => {
                let b = source[i];
                if b == b'{' {
                    let inner_close = depth;
                    depth += 1;
                    check_depth(depth)?;
                    chain_stack.push(0);
                    push_mode(
                        &mut mode_stack,
                        ActiveMode::CodeInInterpolation {
                            close_at_depth: inner_close,
                            is_python_fstring: true,
                        },
                    )?;
                    unary_run = 0;
                    prev_ident_or_close = false;
                    prev_cond_keyword = false;
                    i += 1;
                    continue;
                }
                if b == b'}' {
                    depth = depth.saturating_sub(1);
                    if chain_stack.len() > 1 {
                        chain_stack.pop();
                    }
                    if depth == close_at_depth {
                        mode_stack.pop();
                    }
                    i += 1;
                    continue;
                }
                // Inside single-line f-strings, an unescaped newline ends the malformed
                // format spec; stay safe by popping back to PyFString so newline handling runs.
                if b == b'\n' || b == b'\r' {
                    if let Some(ActiveMode::PyFString { triple: false, .. }) =
                        mode_stack.len().checked_sub(2).and_then(|idx| mode_stack.get(idx)).copied()
                    {
                        depth = close_at_depth;
                        if chain_stack.len() > 1 {
                            chain_stack.pop();
                        }
                        mode_stack.pop();
                        continue;
                    }
                    i += 1;
                    continue;
                }
                i += 1;
                continue;
            }
            Some(ActiveMode::JsTemplate) => {
                let b = source[i];
                if b == b'\\' {
                    i = advance_escape(source, i);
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
                    push_mode(
                        &mut mode_stack,
                        ActiveMode::CodeInInterpolation {
                            close_at_depth,
                            is_python_fstring: false,
                        },
                    )?;
                    unary_run = 0;
                    prev_ident_or_close = false;
                    prev_cond_keyword = false;
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }
            Some(ActiveMode::JsxOpenTag { after_name, saw_const, type_arg_angles }) => {
                let b = source[i];
                if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                    i += 1;
                    continue;
                }
                // Comments inside a JSX opening tag.
                if b == b'/' && source.get(i + 1) == Some(&b'/') {
                    i = skip_to_line_break(source, i + 2, flavor);
                    continue;
                }
                if b == b'/' && source.get(i + 1) == Some(&b'*') {
                    i = skip_block_comment(source, i + 2, false);
                    continue;
                }
                // Balanced TSX type arguments on generic JSX components (`<Table<User> />`).
                if type_arg_angles > 0 {
                    if b == b'=' && source.get(i + 1) == Some(&b'>') {
                        i += 2;
                        continue;
                    }
                    if b == b'<' {
                        angle_depth += 1;
                        check_depth(angle_depth)?;
                        if let Some(top) = mode_stack.last_mut() {
                            *top = ActiveMode::JsxOpenTag {
                                after_name,
                                saw_const: false,
                                type_arg_angles: type_arg_angles + 1,
                            };
                        }
                        i += 1;
                        continue;
                    }
                    if b == b'>' {
                        let next_angles = type_arg_angles - 1;
                        angle_depth = angle_depth.saturating_sub(1);
                        if let Some(top) = mode_stack.last_mut() {
                            *top = ActiveMode::JsxOpenTag {
                                after_name: next_angles > 0,
                                saw_const: false,
                                type_arg_angles: next_angles,
                            };
                        }
                        i += 1;
                        continue;
                    }
                    if b == b'(' || b == b'[' {
                        depth += 1;
                        check_depth(depth)?;
                        i += 1;
                        continue;
                    }
                    if b == b')' || b == b']' {
                        depth = depth.saturating_sub(1);
                        i += 1;
                        continue;
                    }
                    if b == b'\'' || b == b'"' {
                        i = skip_single_line_quoted(source, i + 1, b);
                        continue;
                    }
                    if b == b'`' {
                        push_mode(&mut mode_stack, ActiveMode::JsTemplate)?;
                        i += 1;
                        continue;
                    }
                    if b == b'{' {
                        let close_at_depth = depth;
                        depth += 1;
                        check_depth(depth)?;
                        chain_stack.push(0);
                        push_mode(
                            &mut mode_stack,
                            ActiveMode::CodeInInterpolation {
                                close_at_depth,
                                is_python_fstring: false,
                            },
                        )?;
                        unary_run = 0;
                        prev_ident_or_close = false;
                        prev_cond_keyword = false;
                        i += 1;
                        continue;
                    }
                    if b == b';' {
                        mode_stack.pop();
                        angle_depth = angle_depth.saturating_sub(type_arg_angles + 1);
                        jsx_depth = jsx_depth.saturating_sub(1);
                        continue;
                    }
                    i += 1;
                    continue;
                }
                if after_name && b == b'<' {
                    angle_depth += 1;
                    check_depth(angle_depth)?;
                    if let Some(top) = mode_stack.last_mut() {
                        *top = ActiveMode::JsxOpenTag {
                            after_name: true,
                            saw_const: false,
                            type_arg_angles: 1,
                        };
                    }
                    i += 1;
                    continue;
                }
                // TS 5.0 `<const T,>` / `<const T extends Foo>` / `<const T = number>` generic arrows.
                if after_name && saw_const && is_ident_start(b) {
                    let mut end = i + 1;
                    while end < source.len() && is_ident_continue(source[end]) {
                        end += 1;
                    }
                    let mut peek = end;
                    while peek < source.len()
                        && matches!(source[peek], b' ' | b'\t' | b'\r' | b'\n')
                    {
                        peek += 1;
                    }
                    if matches!(source.get(peek), Some(b',' | b'='))
                        || (source.get(peek..peek + 7) == Some(b"extends")
                            && !source.get(peek + 7).copied().is_some_and(is_ident_continue))
                    {
                        mode_stack.pop();
                        jsx_depth = jsx_depth.saturating_sub(1);
                        i = end;
                        continue;
                    }
                    if let Some(top) = mode_stack.last_mut() {
                        *top = ActiveMode::JsxOpenTag {
                            after_name: false,
                            saw_const: false,
                            type_arg_angles: 0,
                        };
                    }
                    i = end;
                    continue;
                }
                // Disambiguate TypeScript generic arrow functions in `.tsx`:
                // `<T,>(x: T) => x`, `<T extends Foo>(x: T) => x`, `<T = number>(x: T) => x`.
                if after_name {
                    if b == b',' || b == b'=' {
                        mode_stack.pop();
                        jsx_depth = jsx_depth.saturating_sub(1);
                        continue;
                    }
                    if source.get(i..i + 7) == Some(b"extends")
                        && !source.get(i + 7).copied().is_some_and(is_ident_continue)
                    {
                        let mut peek = i + 7;
                        while peek < source.len()
                            && matches!(source[peek], b' ' | b'\t' | b'\r' | b'\n')
                        {
                            peek += 1;
                        }
                        if !matches!(source.get(peek), Some(b'=' | b'>' | b'/')) {
                            mode_stack.pop();
                            jsx_depth = jsx_depth.saturating_sub(1);
                            continue;
                        }
                    }
                }
                // Self-closing JSX tag `/>`.
                if b == b'/' && source.get(i + 1) == Some(&b'>') {
                    mode_stack.pop();
                    angle_depth = angle_depth.saturating_sub(1);
                    jsx_depth = jsx_depth.saturating_sub(1);
                    prev_ident_or_close = true;
                    i += 2;
                    continue;
                }
                // Closing `>` of a non-self-closing JSX open tag enters `JsxText`.
                if b == b'>' {
                    if let Some(top) = mode_stack.last_mut() {
                        *top = ActiveMode::JsxText;
                    }
                    angle_depth = angle_depth.saturating_sub(1);
                    prev_ident_or_close = false;
                    i += 1;
                    continue;
                }
                // Abort if we hit `;` or unquoted `<` before closing `>` (not a valid JSX tag).
                if b == b';' || b == b'<' {
                    mode_stack.pop();
                    jsx_depth = jsx_depth.saturating_sub(1);
                    continue;
                }
                // Quoted attribute value (`'...'` or `"..."`).
                if b == b'\'' || b == b'"' {
                    if let Some(top) = mode_stack.last_mut() {
                        *top = ActiveMode::JsxOpenTag {
                            after_name: false,
                            saw_const: false,
                            type_arg_angles: 0,
                        };
                    }
                    i = skip_jsx_attr_string(source, i + 1, b);
                    continue;
                }
                // Braced attribute expression `{...}`.
                if b == b'{' {
                    if let Some(top) = mode_stack.last_mut() {
                        *top = ActiveMode::JsxOpenTag {
                            after_name: false,
                            saw_const: false,
                            type_arg_angles: 0,
                        };
                    }
                    let close_at_depth = depth;
                    depth += 1;
                    check_depth(depth)?;
                    chain_stack.push(0);
                    push_mode(
                        &mut mode_stack,
                        ActiveMode::CodeInInterpolation {
                            close_at_depth,
                            is_python_fstring: false,
                        },
                    )?;
                    unary_run = 0;
                    prev_ident_or_close = false;
                    prev_cond_keyword = false;
                    i += 1;
                    continue;
                }
                // Any other attribute token clears `after_name`.
                if let Some(top) = mode_stack.last_mut() {
                    *top = ActiveMode::JsxOpenTag {
                        after_name: false,
                        saw_const: false,
                        type_arg_angles: 0,
                    };
                }
                i += 1;
                continue;
            }
            Some(ActiveMode::JsxText) => {
                let b = source[i];
                if b == b'{' {
                    let close_at_depth = depth;
                    depth += 1;
                    check_depth(depth)?;
                    chain_stack.push(0);
                    push_mode(
                        &mut mode_stack,
                        ActiveMode::CodeInInterpolation {
                            close_at_depth,
                            is_python_fstring: false,
                        },
                    )?;
                    unary_run = 0;
                    prev_ident_or_close = false;
                    prev_cond_keyword = false;
                    i += 1;
                    continue;
                }
                if b == b'<' {
                    let next = source.get(i + 1).copied();
                    if next == Some(b'/') {
                        // Closing JSX tag `</Tag>` or `</> `.
                        mode_stack.pop();
                        jsx_depth = jsx_depth.saturating_sub(1);
                        i = skip_jsx_close_tag(source, i + 2);
                        prev_ident_or_close = true;
                        continue;
                    }
                    if next == Some(b'>') {
                        // Nested JSX fragment `<>`.
                        jsx_depth += 1;
                        check_depth(jsx_depth)?;
                        push_mode(&mut mode_stack, ActiveMode::JsxText)?;
                        i += 2;
                        continue;
                    }
                    if matches!(next, Some(b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'$')) {
                        // Nested JSX opening tag `<Tag ...>`.
                        jsx_depth += 1;
                        check_depth(jsx_depth)?;
                        angle_depth += 1;
                        check_depth(angle_depth)?;
                        let name_end = skip_jsx_tag_name(source, i + 1);
                        let saw_const = &source[i + 1..name_end] == b"const";
                        push_mode(
                            &mut mode_stack,
                            ActiveMode::JsxOpenTag {
                                after_name: true,
                                saw_const,
                                type_arg_angles: 0,
                            },
                        )?;
                        i = name_end;
                        continue;
                    }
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
                    i = skip_to_line_break(source, i + 1, flavor);
                    continue;
                }
            }
            Flavor::JsTs { .. } => {
                if b == b'/' && source.get(i + 1) == Some(&b'/') {
                    i = skip_to_line_break(source, i + 2, flavor);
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
                    if reset_chain_after_brace {
                        reset_top_chain(&mut chain_stack);
                        reset_chain_after_brace = false;
                    }
                    unary_run = 0;
                    prev_ident_or_close = true;
                    prev_cond_keyword = false;
                    i = after_regex;
                    continue;
                }
            }
            Flavor::Rust => {
                if b == b'/' && source.get(i + 1) == Some(&b'/') {
                    i = skip_to_line_break(source, i + 2, flavor);
                    continue;
                }
                if b == b'/' && source.get(i + 1) == Some(&b'*') {
                    i = skip_block_comment(source, i + 2, true);
                    continue;
                }
            }
        }

        // Line terminators (`\n`, `\r`, and `\u{2028}`/`\u{2029}` in JS/TS).
        if let Some(lb_len) = line_break_len(source, i, flavor) {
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
            i += lb_len;
            continue;
        }

        // Horizontal whitespace does not consume `reset_chain_after_brace`.
        if b == b' ' || b == b'\t' {
            i += 1;
            continue;
        }

        // Python f-string/t-string format specifier (`:` at the interpolation's top brace level;
        // walrus `:=` must be parenthesized in interpolated strings, so `depth == close_at_depth + 1`
        // always starts a format spec, including `=`-aligned specs like `f"{1:=#x}"`).
        if flavor == Flavor::Python
            && b == b':'
            && let Some(ActiveMode::CodeInInterpolation { close_at_depth, is_python_fstring: true }) =
                mode_stack.last().copied()
            && depth == close_at_depth + 1
        {
            if let Some(top) = mode_stack.last_mut() {
                *top = ActiveMode::PyFormatSpec { close_at_depth };
            }
            i += 1;
            continue;
        }

        // Language-specific string / char / template literals.
        match flavor {
            Flavor::Python => {
                if b == b'\'' || b == b'"' {
                    if reset_chain_after_brace {
                        reset_top_chain(&mut chain_stack);
                        reset_chain_after_brace = false;
                    }
                    let triple = source.get(i + 1) == Some(&b) && source.get(i + 2) == Some(&b);
                    let quote_len = if triple { 3 } else { 1 };
                    unary_run = 0;
                    prev_cond_keyword = false;
                    if is_python_fstring_prefix(source, i) {
                        push_mode(&mut mode_stack, ActiveMode::PyFString { quote: b, triple })?;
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
                    if reset_chain_after_brace {
                        reset_top_chain(&mut chain_stack);
                        reset_chain_after_brace = false;
                    }
                    unary_run = 0;
                    prev_cond_keyword = false;
                    i = skip_single_line_quoted(source, i + 1, b);
                    prev_ident_or_close = true;
                    continue;
                }
                if b == b'`' {
                    if reset_chain_after_brace {
                        reset_top_chain(&mut chain_stack);
                        reset_chain_after_brace = false;
                    }
                    unary_run = 0;
                    prev_cond_keyword = false;
                    push_mode(&mut mode_stack, ActiveMode::JsTemplate)?;
                    i += 1;
                    continue;
                }
            }
            Flavor::Rust => {
                if let Some(after_raw) = try_skip_rust_raw_string(source, i) {
                    if reset_chain_after_brace {
                        reset_top_chain(&mut chain_stack);
                        reset_chain_after_brace = false;
                    }
                    unary_run = 0;
                    prev_ident_or_close = true;
                    prev_cond_keyword = false;
                    i = after_raw;
                    continue;
                }
                if b == b'"' {
                    if reset_chain_after_brace {
                        reset_top_chain(&mut chain_stack);
                        reset_chain_after_brace = false;
                    }
                    unary_run = 0;
                    prev_cond_keyword = false;
                    i = skip_rust_string(source, i + 1);
                    prev_ident_or_close = true;
                    continue;
                }
                if b == b'\'' {
                    if reset_chain_after_brace {
                        reset_top_chain(&mut chain_stack);
                        reset_chain_after_brace = false;
                    }
                    prev_cond_keyword = false;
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
            if reset_chain_after_brace {
                if word != b"else" {
                    reset_top_chain(&mut chain_stack);
                }
                reset_chain_after_brace = false;
            }
            unary_run = 0;
            prev_line_backslash = false;
            prev_cond_keyword = matches!(flavor, Flavor::JsTs { .. })
                && matches!(word, b"if" | b"while" | b"for" | b"with");
            if is_chain_keyword(flavor, word) {
                increment_chain(&mut chain_stack)?;
                prev_ident_or_close = false;
            } else {
                prev_ident_or_close = !is_js_prefix_keyword(flavor, word);
            }
            continue;
        }

        // Any non-whitespace/non-comment punctuation consumes `reset_chain_after_brace`.
        if reset_chain_after_brace {
            reset_top_chain(&mut chain_stack);
            reset_chain_after_brace = false;
        }

        // Standard delimiters & punctuation.
        match b {
            b'(' | b'[' | b'{' => {
                depth += 1;
                check_depth(depth)?;
                chain_stack.push(0);
                if b == b'(' && matches!(flavor, Flavor::JsTs { .. }) {
                    paren_is_cond.push(prev_cond_keyword);
                }
                unary_run = 0;
                prev_ident_or_close = false;
                prev_cond_keyword = false;
                prev_line_backslash = false;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                if chain_stack.len() > 1 {
                    chain_stack.pop();
                }
                let closed_cond_paren = if b == b')' && matches!(flavor, Flavor::JsTs { .. }) {
                    paren_is_cond.pop().unwrap_or(false)
                } else {
                    false
                };
                if b == b'}' {
                    angle_depth = 0;
                    reset_chain_after_brace = flavor != Flavor::Python;
                    if let Some(ActiveMode::CodeInInterpolation { close_at_depth, .. }) =
                        mode_stack.last().copied()
                        && depth == close_at_depth
                    {
                        mode_stack.pop();
                        reset_chain_after_brace = false;
                    }
                }
                unary_run = 0;
                // Closing a condition paren (`if (...)`) or statement block (`{ ... }`) in JS/TS
                // allows a following `/regex/` literal.
                prev_ident_or_close = match b {
                    b')' => !closed_cond_paren,
                    b'}' => !matches!(flavor, Flavor::JsTs { .. }),
                    _ => true,
                };
                prev_cond_keyword = false;
                prev_line_backslash = false;
                i += 1;
            }
            b';' => {
                reset_top_chain(&mut chain_stack);
                angle_depth = 0;
                jsx_depth = 0;
                unary_run = 0;
                prev_ident_or_close = false;
                prev_cond_keyword = false;
                prev_line_backslash = false;
                i += 1;
            }
            b',' => {
                reset_top_chain(&mut chain_stack);
                unary_run = 0;
                prev_ident_or_close = false;
                prev_cond_keyword = false;
                prev_line_backslash = false;
                i += 1;
            }
            b'<' if flavor != Flavor::Python => {
                unary_run = 0;
                prev_cond_keyword = false;
                prev_line_backslash = false;
                let next = source.get(i + 1).copied();
                if matches!(next, Some(b'=' | b'<')) {
                    prev_ident_or_close = false;
                    i += 2;
                } else if matches!(flavor, Flavor::JsTs { allow_jsx: true }) && next == Some(b'/') {
                    jsx_depth = jsx_depth.saturating_sub(1);
                    prev_ident_or_close = false;
                    i = skip_jsx_close_tag(source, i + 2);
                } else if matches!(flavor, Flavor::JsTs { allow_jsx: true })
                    && !prev_ident_or_close
                    && next == Some(b'>')
                {
                    // JSX fragment `<>`.
                    jsx_depth += 1;
                    check_depth(jsx_depth)?;
                    push_mode(&mut mode_stack, ActiveMode::JsxText)?;
                    prev_ident_or_close = false;
                    i += 2;
                } else if matches!(flavor, Flavor::JsTs { allow_jsx: true })
                    && !prev_ident_or_close
                    && matches!(next, Some(b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'$'))
                {
                    // Potential JSX opening tag `<Tag ...>` (disambiguated in `JsxOpenTag`).
                    angle_depth += 1;
                    check_depth(angle_depth)?;
                    jsx_depth += 1;
                    check_depth(jsx_depth)?;
                    let name_end = skip_jsx_tag_name(source, i + 1);
                    let saw_const = &source[i + 1..name_end] == b"const";
                    push_mode(
                        &mut mode_stack,
                        ActiveMode::JsxOpenTag { after_name: true, saw_const, type_arg_angles: 0 },
                    )?;
                    prev_ident_or_close = false;
                    i = name_end;
                } else {
                    angle_depth += 1;
                    check_depth(angle_depth)?;
                    prev_ident_or_close = false;
                    i += 1;
                }
            }
            b'>' if flavor != Flavor::Python => {
                unary_run = 0;
                prev_cond_keyword = false;
                prev_line_backslash = false;
                let prev = i.checked_sub(1).and_then(|p| source.get(p)).copied();
                let next = source.get(i + 1).copied();
                if matches!(prev, Some(b'-' | b'=')) || next == Some(b'=') {
                    prev_ident_or_close = false;
                } else {
                    angle_depth = angle_depth.saturating_sub(1);
                    prev_ident_or_close = false;
                }
                i += 1;
            }
            b'?' if matches!(flavor, Flavor::JsTs { .. }) => {
                unary_run = 0;
                prev_ident_or_close = false;
                prev_cond_keyword = false;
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
                prev_cond_keyword = false;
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
                prev_cond_keyword = false;
                prev_line_backslash = false;
                i += 1;
            }
            b'\\' => {
                unary_run = 0;
                prev_ident_or_close = false;
                prev_cond_keyword = false;
                prev_line_backslash = true;
                i += 1;
            }
            _ => {
                unary_run = 0;
                prev_ident_or_close = b.is_ascii_digit();
                prev_cond_keyword = false;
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

fn push_mode(mode_stack: &mut Vec<ActiveMode>, mode: ActiveMode) -> Result<(), FileOutcome> {
    if mode_stack.len() >= MAX_NESTING_DEPTH {
        return Err(FileOutcome::Capped(format!(
            "source nesting depth exceeded limit ({MAX_NESTING_DEPTH})"
        )));
    }
    mode_stack.push(mode);
    Ok(())
}

fn reset_top_chain(chain_stack: &mut [usize]) {
    if let Some(top) = chain_stack.last_mut() {
        *top = 0;
    }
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

/// Keywords after which `/` in JS/TS (or `<Tag>` in JSX/TSX) begins an expression
/// (regex literal or JSX element) rather than a binary operator.
fn is_js_prefix_keyword(flavor: Flavor, word: &[u8]) -> bool {
    matches!(flavor, Flavor::JsTs { .. })
        && matches!(
            word,
            b"return"
                | b"case"
                | b"default"
                | b"throw"
                | b"in"
                | b"of"
                | b"instanceof"
                | b"do"
                | b"export"
                | b"extends"
        )
}

fn line_break_len(source: &[u8], i: usize, flavor: Flavor) -> Option<usize> {
    let b = *source.get(i)?;
    if b == b'\n' {
        return Some(1);
    }
    if b == b'\r' {
        if source.get(i + 1) == Some(&b'\n') {
            return Some(2);
        }
        if flavor != Flavor::Rust {
            return Some(1);
        }
        return None;
    }
    // JS/TS also treat Unicode LS (`\u{2028}`) and PS (`\u{2029}`) as line terminators.
    if matches!(flavor, Flavor::JsTs { .. })
        && b == 0xE2
        && source.get(i + 1) == Some(&0x80)
        && matches!(source.get(i + 2), Some(0xA8 | 0xA9))
    {
        return Some(3);
    }
    None
}

fn advance_escape(source: &[u8], i: usize) -> usize {
    if source.get(i + 1) == Some(&b'\r') && source.get(i + 2) == Some(&b'\n') {
        (i + 3).min(source.len())
    } else {
        (i + 2).min(source.len())
    }
}

fn skip_to_line_break(source: &[u8], mut i: usize, flavor: Flavor) -> usize {
    while i < source.len() {
        if line_break_len(source, i, flavor).is_some() {
            return i;
        }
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

fn skip_jsx_tag_name(source: &[u8], mut i: usize) -> usize {
    while i < source.len()
        && (is_ident_continue(source[i]) || matches!(source[i], b'.' | b'-' | b':'))
    {
        i += 1;
    }
    i
}

fn skip_jsx_close_tag(source: &[u8], mut i: usize) -> usize {
    while i < source.len() {
        if source[i] == b'>' {
            return i + 1;
        }
        if source[i] == b';' || source[i] == b'<' {
            return i;
        }
        i += 1;
    }
    i
}

fn skip_jsx_attr_string(source: &[u8], mut i: usize, quote: u8) -> usize {
    while i < source.len() {
        if source[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    i
}

fn try_skip_js_regex(source: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    let mut in_class = false;
    while i < source.len() {
        let b = source[i];
        if line_break_len(source, i, Flavor::JsTs { allow_jsx: false }).is_some() {
            return None;
        }
        if b == b'\\' {
            if i + 1 >= source.len()
                || line_break_len(source, i + 1, Flavor::JsTs { allow_jsx: false }).is_some()
            {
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
            i = advance_escape(source, i);
        } else if b == quote {
            return i + 1;
        } else if b == b'\n' || b == b'\r' {
            // Unescaped line break ends a single-line string (also prevents quotes in
            // edge-case syntax from inverting string state across lines).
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
            i = advance_escape(source, i);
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
    let has_f = prefix.iter().any(|&c| c == b'f' || c == b'F');
    let has_t = prefix.iter().any(|&c| c == b't' || c == b'T');
    (has_f ^ has_t) && prefix.iter().all(|&c| matches!(c, b'f' | b'F' | b't' | b'T' | b'r' | b'R'))
}

fn skip_rust_string(source: &[u8], mut i: usize) -> usize {
    while i < source.len() {
        let b = source[i];
        if b == b'\\' {
            i = advance_escape(source, i);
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
    fn blocks_round3_bypasses_cr_ls_crlf_fstring_spec_regex_and_jsx_text() {
        let parens = format!("{}{}", "(".repeat(400), ")".repeat(400));

        // 1. Non-LF comment terminators (`\r`, `\u{2028}`, `\u{2029}`).
        let py_cr = format!("#\r{parens}\n");
        assert!(matches!(
            check_recursion_preflight(py_cr.as_bytes(), StructureLanguage::Python),
            Err(FileOutcome::Capped(_))
        ));
        for term in ["\r", "\u{2028}", "\u{2029}"] {
            let js_term = format!("//{term}{parens};\n");
            assert!(matches!(
                check_recursion_preflight(js_term.as_bytes(), StructureLanguage::JavaScript),
                Err(FileOutcome::Capped(_))
            ));
        }

        // 2. CRLF line continuation inside single-line strings.
        let py_crlf = format!("x = \"a\\\r\n#\" + {parens}\n");
        assert!(matches!(
            check_recursion_preflight(py_crlf.as_bytes(), StructureLanguage::Python),
            Err(FileOutcome::Capped(_))
        ));
        let js_crlf = format!("const x = \"a\\\r\n//\" + {parens};\n");
        assert!(matches!(
            check_recursion_preflight(js_crlf.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));

        // 3. Python f-string format spec containing `#`.
        let py_fspec = format!("x = f\"{{1:#x}}\" + {parens}\n");
        assert!(matches!(
            check_recursion_preflight(py_fspec.as_bytes(), StructureLanguage::Python),
            Err(FileOutcome::Capped(_))
        ));

        // 4. JS/TS regexes after `return`, `if (1)`, and `{ ... }`.
        let js_ret = format!("function f() {{ return /[//]/; const x = {parens}; }}\n");
        assert!(matches!(
            check_recursion_preflight(js_ret.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));
        let js_if = format!("if (1) /[//]/; {parens};\n");
        assert!(matches!(
            check_recursion_preflight(js_if.as_bytes(), StructureLanguage::JavaScript),
            Err(FileOutcome::Capped(_))
        ));
        let js_blk = format!("{{ a(); }} /[//]/; {parens};\n");
        assert!(matches!(
            check_recursion_preflight(js_blk.as_bytes(), StructureLanguage::TypeScript),
            Err(FileOutcome::Capped(_))
        ));

        // 5. JSX/TSX text children containing `//` or `/*`.
        let jsx_slash = format!("const x = <a>//</a>; {parens};\n");
        assert!(matches!(
            check_recursion_preflight(jsx_slash.as_bytes(), StructureLanguage::Jsx),
            Err(FileOutcome::Capped(_))
        ));
        let tsx_block = format!("const x = <a>/*</a>;\n{parens};\n");
        assert!(matches!(
            check_recursion_preflight(tsx_block.as_bytes(), StructureLanguage::Tsx),
            Err(FileOutcome::Capped(_))
        ));
        let tsx_generic_then_nest = format!("const id = <T,>(x: T) => x; const y = {parens};\n");
        assert!(matches!(
            check_recursion_preflight(tsx_generic_then_nest.as_bytes(), StructureLanguage::Tsx),
            Err(FileOutcome::Capped(_))
        ));

        // 6. TSX generic JSX components (`<Table<User> />`), TS 5.0 `<const T,>` arrows,
        // Python `=`-aligned format specs (`f"{1:=#x}"`), and PEP 750 t-strings (`t"{...}"`).
        let tsx_generic_jsx = format!("const x = <Table<User> />; const y = {parens};\n");
        assert!(matches!(
            check_recursion_preflight(tsx_generic_jsx.as_bytes(), StructureLanguage::Tsx),
            Err(FileOutcome::Capped(_))
        ));
        let tsx_generic_jsx_deep_arg = format!("const x = <Table<{parens}> />;\n");
        assert!(matches!(
            check_recursion_preflight(tsx_generic_jsx_deep_arg.as_bytes(), StructureLanguage::Tsx),
            Err(FileOutcome::Capped(_))
        ));
        let tsx_const_arrow = format!("const f = <const T,>(x: T) => x; const y = {parens};\n");
        assert!(matches!(
            check_recursion_preflight(tsx_const_arrow.as_bytes(), StructureLanguage::Tsx),
            Err(FileOutcome::Capped(_))
        ));
        let py_eq_fspec = format!("x = f\"{{1:=#x}}\" + {parens}\n");
        assert!(matches!(
            check_recursion_preflight(py_eq_fspec.as_bytes(), StructureLanguage::Python),
            Err(FileOutcome::Capped(_))
        ));
        let py_tstring = format!("x = t\"{{{parens}}}\"\n");
        assert!(matches!(
            check_recursion_preflight(py_tstring.as_bytes(), StructureLanguage::Python),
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

        let js_else_if = format!("if (1) {{}}{} else {{}}\n", " else if (1) {}".repeat(300));
        assert!(matches!(
            check_recursion_preflight(js_else_if.as_bytes(), StructureLanguage::JavaScript),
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
    fn avoids_false_positives_on_real_world_patterns() {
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

        // 260 sibling braced `if` blocks in Rust & JS, plus 260 top-level `impl A {}` in Rust.
        let rs_siblings = format!(
            "fn f(x: bool) {{\n{}}}\n{}",
            "    if x { work(); }\n".repeat(260),
            "impl A {}\n".repeat(260)
        );
        assert!(check_recursion_preflight(rs_siblings.as_bytes(), StructureLanguage::Rust).is_ok());

        let js_siblings = format!("function f(x) {{\n{}}}\n", "  if (x) { work(); }\n".repeat(260));
        assert!(
            check_recursion_preflight(js_siblings.as_bytes(), StructureLanguage::JavaScript)
                .is_ok()
        );

        // 260 JSX elements with URLs (`https://`), 300 sibling `<li>`, 300 `Array<string>`,
        // plus generic TSX arrow functions.
        let tsx_ok = format!(
            "const id = <T extends object>(x: T) => x;\nconst idc = <const T,>(x: T) => x;\nconst tables = <div>{}</div>;\nconst links = <div>{}</div>;\nconst items = <ul>{}</ul>;\nconst types = [{}];\n",
            "<Table<User> />\n".repeat(260),
            "<a href=\"https://example.com\">https://example.com</a>\n".repeat(260),
            "<li>item</li>".repeat(300),
            "x as Array<string>, ".repeat(300)
        );
        assert!(check_recursion_preflight(tsx_ok.as_bytes(), StructureLanguage::Tsx).is_ok());

        // Python docstring with 300 dashes, 130 `f"{x:#x}"` format specs, and 200-line list.
        let mut py_ok =
            format!("\"\"\"{}\"\"\"\n{}xs = [\n", "-".repeat(300), "s = f\"{x:#x}\"\n".repeat(130));
        for d in 0..200 {
            py_ok.push_str(&" ".repeat(d));
            py_ok.push_str("\"(\",\n");
        }
        py_ok.push_str("]\n");
        assert!(check_recursion_preflight(py_ok.as_bytes(), StructureLanguage::Python).is_ok());
    }
}
