//! Content-aware `.h` header disambiguation between C and C++.
//!
//! Runs a single O(N) pass over verified UTF-8 source bytes, ignoring comments, string and
//! character literals, raw string literals, preprocessor directives (including
//! backslash-continued multi-line `#define` bodies), and `#ifdef __cplusplus` blocks so C
//! headers with `extern "C"` linkage guards or optional C++ compatibility wrappers stay
//! classified as C while C++ `.h` headers (Google, Chromium, LLVM, `{fmt}` style) classify
//! accurately as C++.

use super::StructureLanguage;

/// Classify the contents of an ambiguous `.h` header as [`StructureLanguage::C`] or
/// [`StructureLanguage::Cpp`].
pub(crate) fn classify_c_or_cpp_header(source: &[u8]) -> StructureLanguage {
    let bytes = source.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(source);
    let len = bytes.len();
    let mut i = 0usize;
    let mut at_line_start = true;
    // Stack of conditional preprocessor blocks; `true` marks an active `#ifdef __cplusplus`
    // (or `#if defined(__cplusplus)` / `#if __cplusplus`) block whose contents are excluded
    // from C++ classification so dual-compatible C headers stay C.
    let mut cpp_guard_stack: Vec<bool> = Vec::new();
    let mut in_cpp_guard_count = 0usize;

    // Minimal look-behind state for multi-token C++ signals outside comments/strings/directives.
    let mut prev_was_close_paren = false;
    let mut prev_was_fn_qual_after_paren = false;
    let mut line_has_only_stmt_prefix = true;

    while i < len {
        let b = bytes[i];

        if b == b'\n' || b == b'\r' {
            i += 1 + usize::from(b == b'\r' && bytes.get(i + 1) == Some(&b'\n'));
            at_line_start = true;
            line_has_only_stmt_prefix = true;
            continue;
        }
        if b == b' ' || b == b'\t' || b == 0x0C || b == 0x0B {
            i += 1;
            continue;
        }

        // Backslash line splice outside directives.
        if b == b'\\' && matches!(bytes.get(i + 1), Some(b'\n' | b'\r')) {
            i += 2 + usize::from(
                bytes.get(i + 1) == Some(&b'\r') && bytes.get(i + 2) == Some(&b'\n'),
            );
            continue;
        }

        // Line comment `// ...` (honoring trailing `\` continuation).
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i = skip_line_comment(bytes, i + 2);
            continue;
        }
        // Block comment `/* ... */`.
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i = skip_block_comment(bytes, i + 2);
            continue;
        }

        // Preprocessor directive starting a physical line.
        if at_line_start && b == b'#' {
            let dir_start = i + 1;
            i = skip_logical_directive(bytes, dir_start);
            update_cplusplus_guard_stack(
                &bytes[dir_start..i],
                &mut cpp_guard_stack,
                &mut in_cpp_guard_count,
            );
            at_line_start = true;
            line_has_only_stmt_prefix = true;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            continue;
        }

        let was_line_start = at_line_start;
        at_line_start = false;

        // Raw string literal: R"delim(...)delim" or prefix + R"..."
        if let Some(after_raw) = try_skip_raw_string(bytes, i) {
            i = after_raw;
            line_has_only_stmt_prefix = false;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            continue;
        }

        // Normal or prefixed string literal.
        if b == b'"' {
            i = skip_quoted(bytes, i + 1, b'"');
            line_has_only_stmt_prefix = false;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            continue;
        }

        // Character literal.
        if b == b'\'' {
            i = skip_quoted(bytes, i + 1, b'\'');
            line_has_only_stmt_prefix = false;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            continue;
        }

        // Numeric literal (including C++14 digit separators like `1'000'000`).
        if b.is_ascii_digit() {
            i = skip_number(bytes, i);
            line_has_only_stmt_prefix = false;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            continue;
        }

        // Identifier / keyword token.
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let word = &bytes[start..i];

            // String/char literal prefixes (`L"..."`, `u8"..."`, `L'x'`).
            if matches!(word, b"L" | b"u" | b"U" | b"u8")
                && matches!(bytes.get(i), Some(b'"' | b'\''))
            {
                let q = bytes[i];
                i = skip_quoted(bytes, i + 1, q);
                line_has_only_stmt_prefix = false;
                prev_was_close_paren = false;
                prev_was_fn_qual_after_paren = false;
                continue;
            }

            if in_cpp_guard_count > 0 {
                line_has_only_stmt_prefix = false;
                prev_was_close_paren = false;
                prev_was_fn_qual_after_paren = false;
                continue;
            }

            // Whole-token unambiguous C++ keywords.
            if matches!(
                word,
                b"constexpr"
                    | b"consteval"
                    | b"constinit"
                    | b"noexcept"
                    | b"nullptr"
                    | b"static_cast"
                    | b"reinterpret_cast"
                    | b"dynamic_cast"
                    | b"const_cast"
            ) {
                return StructureLanguage::Cpp;
            }

            // `std::` scope qualification.
            if word == b"std" && next_non_ws_is(bytes, i, b"::") {
                return StructureLanguage::Cpp;
            }

            // `template <...>`
            if word == b"template" && next_non_ws_byte(bytes, i) == Some(b'<') {
                return StructureLanguage::Cpp;
            }

            // `enum class` / `enum struct`
            if word == b"enum" && matches!(peek_next_ident(bytes, i), Some(b"class" | b"struct")) {
                return StructureLanguage::Cpp;
            }

            // `using namespace ...` or `using Alias = ...`
            if word == b"using" && (was_line_start || line_has_only_stmt_prefix) {
                let after = skip_ws_and_comments(bytes, i);
                if let Some((next_word, after_word)) = read_ident_at(bytes, after)
                    && (next_word == b"namespace"
                        || next_non_ws_byte(bytes, after_word) == Some(b'='))
                {
                    return StructureLanguage::Cpp;
                }
            }

            // `concept Name = ...`
            if word == b"concept" && (was_line_start || line_has_only_stmt_prefix) {
                let after = skip_ws_and_comments(bytes, i);
                if let Some((_, after_name)) = read_ident_at(bytes, after)
                    && next_non_ws_byte(bytes, after_name) == Some(b'=')
                {
                    return StructureLanguage::Cpp;
                }
            }

            // `namespace ...` at statement start (optionally after `inline` or `export`).
            if word == b"namespace" && line_has_only_stmt_prefix {
                let after = skip_ws_and_comments(bytes, i);
                if bytes.get(after) == Some(&b'{')
                    || read_ident_at(bytes, after).is_some()
                    || bytes.get(after..after + 2) == Some(b"::")
                {
                    return StructureLanguage::Cpp;
                }
            }

            // `class Name {` / `class Name :` / `class Name;` / `class API_EXPORT Name {`
            if word == b"class" && line_has_only_stmt_prefix && looks_like_cpp_class_decl(bytes, i)
            {
                return StructureLanguage::Cpp;
            }

            // Line-leading access specifiers `public:` / `private:` / `protected:`.
            if was_line_start
                && matches!(word, b"public" | b"private" | b"protected")
                && next_non_ws_byte(bytes, i) == Some(b':')
                && !next_non_ws_is(bytes, i, b"::")
            {
                return StructureLanguage::Cpp;
            }

            // `) [const] [noexcept] override|final [; | { | =]`
            if prev_was_close_paren || prev_was_fn_qual_after_paren {
                if matches!(word, b"override" | b"final")
                    && matches!(next_non_ws_byte(bytes, i), Some(b';' | b'{' | b'=') | None)
                {
                    return StructureLanguage::Cpp;
                }
                if matches!(word, b"const" | b"volatile" | b"noexcept") {
                    prev_was_fn_qual_after_paren = true;
                    prev_was_close_paren = false;
                    line_has_only_stmt_prefix = false;
                    continue;
                }
            }

            // Statement-prefix keywords that may precede `namespace` or `class`.
            if line_has_only_stmt_prefix && matches!(word, b"inline" | b"export") {
                // Keep `line_has_only_stmt_prefix = true`.
            } else {
                line_has_only_stmt_prefix = false;
            }
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            continue;
        }

        // Punctuation.
        if b == b')' {
            prev_was_close_paren = true;
            prev_was_fn_qual_after_paren = false;
            line_has_only_stmt_prefix = false;
        } else if b == b'&' && (prev_was_close_paren || prev_was_fn_qual_after_paren) {
            // Ref-qualifier after `)` (e.g. `void f() const & override;`).
            prev_was_fn_qual_after_paren = true;
            prev_was_close_paren = false;
            line_has_only_stmt_prefix = false;
        } else {
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            line_has_only_stmt_prefix = matches!(b, b';' | b'{' | b'}');
        }
        i += 1;
    }

    StructureLanguage::C
}

fn looks_like_cpp_class_decl(bytes: &[u8], after_class: usize) -> bool {
    let mut pos = skip_ws_and_comments(bytes, after_class);
    // Allow optional `[[...]]` attribute or export-macro token before the class name.
    let mut ident_count = 0usize;
    while ident_count < 3 {
        if bytes.get(pos..pos + 2) == Some(b"[[") {
            pos += 2;
            while pos + 1 < bytes.len() && &bytes[pos..pos + 2] != b"]]" {
                pos += 1;
            }
            pos = (pos + 2).min(bytes.len());
            pos = skip_ws_and_comments(bytes, pos);
            continue;
        }
        let Some((_, after_id)) = read_ident_at(bytes, pos) else {
            break;
        };
        ident_count += 1;
        pos = skip_ws_and_comments(bytes, after_id);
        if matches!(bytes.get(pos), Some(b'{' | b':' | b';' | b'<')) {
            return true;
        }
        // Check `final` after class name.
        if let Some((w, after_w)) = read_ident_at(bytes, pos)
            && w == b"final"
            && matches!(next_non_ws_byte(bytes, after_w), Some(b'{' | b':'))
        {
            return true;
        }
    }
    false
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn skip_line_comment(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    while i < len {
        if bytes[i] == b'\\' && matches!(bytes.get(i + 1), Some(b'\n' | b'\r')) {
            i += 2 + usize::from(
                bytes.get(i + 1) == Some(&b'\r') && bytes.get(i + 2) == Some(&b'\n'),
            );
            continue;
        }
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            break;
        }
        i += 1;
    }
    i
}

fn skip_block_comment(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    while i + 1 < len {
        if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            return i + 2;
        }
        i += 1;
    }
    len
}

fn skip_logical_directive(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    while i < len {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i = skip_line_comment(bytes, i + 2);
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i = skip_block_comment(bytes, i + 2);
            }
            b'\\' => {
                // Skip optional spaces/tabs before escaped newline (GCC/Clang tolerance).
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
                return i + 1 + usize::from(bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n'));
            }
            _ => i += 1,
        }
    }
    len
}

fn update_cplusplus_guard_stack(directive: &[u8], stack: &mut Vec<bool>, guard_count: &mut usize) {
    let pos = skip_ws_and_comments(directive, 0);
    let Some((kw, rest_start)) = read_ident_at(directive, pos) else {
        return;
    };
    let rest = &directive[rest_start..];
    match kw {
        b"ifdef" => {
            let is_cpp = peek_next_ident(rest, 0) == Some(b"__cplusplus");
            stack.push(is_cpp);
            if is_cpp {
                *guard_count += 1;
            }
        }
        b"ifndef" => {
            stack.push(false);
        }
        b"if" => {
            let is_cpp = condition_guards_cplusplus(rest);
            stack.push(is_cpp);
            if is_cpp {
                *guard_count += 1;
            }
        }
        b"elif" => {
            if let Some(top) = stack.last_mut() {
                if *top {
                    *guard_count = guard_count.saturating_sub(1);
                }
                let is_cpp = condition_guards_cplusplus(rest);
                *top = is_cpp;
                if is_cpp {
                    *guard_count += 1;
                }
            }
        }
        b"else" => {
            if let Some(top) = stack.last_mut()
                && *top
            {
                *top = false;
                *guard_count = guard_count.saturating_sub(1);
            }
        }
        b"endif" => {
            if let Some(was_cpp) = stack.pop()
                && was_cpp
            {
                *guard_count = guard_count.saturating_sub(1);
            }
        }
        _ => {}
    }
}

fn condition_guards_cplusplus(cond: &[u8]) -> bool {
    let mut i = 0usize;
    let mut negated = false;
    while i < cond.len() {
        i = skip_ws_and_comments(cond, i);
        if i >= cond.len() {
            break;
        }
        if cond[i] == b'!' {
            negated = !negated;
            i += 1;
            continue;
        }
        if cond[i] == b'(' {
            i += 1;
            continue;
        }
        if let Some((word, next)) = read_ident_at(cond, i) {
            if word == b"defined" {
                i = next;
                continue;
            }
            if word == b"__cplusplus" {
                return !negated;
            }
            negated = false;
            i = next;
            continue;
        }
        negated = false;
        i += 1;
    }
    false
}

fn try_skip_raw_string(bytes: &[u8], i: usize) -> Option<usize> {
    let r_pos = if bytes.get(i) == Some(&b'R') {
        i
    } else if matches!(bytes.get(i), Some(b'L' | b'u' | b'U')) && bytes.get(i + 1) == Some(&b'R') {
        i + 1
    } else if bytes.get(i..i + 3) == Some(b"u8R") {
        i + 2
    } else {
        return None;
    };
    if bytes.get(r_pos + 1) != Some(&b'"') {
        return None;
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
                    return Some(k + 2 + delim.len());
                }
                k += 1;
            }
            return Some(bytes.len());
        }
        if matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b')' | b'\\') {
            return None;
        }
        j += 1;
    }
    None
}

fn skip_quoted(bytes: &[u8], mut i: usize, quote: u8) -> usize {
    let len = bytes.len();
    while i < len {
        let b = bytes[i];
        if b == b'\\' {
            i += 2;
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

fn skip_number(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    i += 1;
    while i < len {
        let b = bytes[i];
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' {
            i += 1;
        } else if b == b'\''
            && bytes.get(i + 1).is_some_and(|&n| n.is_ascii_alphanumeric() || n == b'_')
        {
            i += 2;
        } else {
            break;
        }
    }
    i
}

fn skip_ws_and_comments(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    while i < len {
        match bytes[i] {
            b' ' | b'\t' | b'\n' | b'\r' | 0x0C | 0x0B => i += 1,
            b'/' if bytes.get(i + 1) == Some(&b'/') => i = skip_line_comment(bytes, i + 2),
            b'/' if bytes.get(i + 1) == Some(&b'*') => i = skip_block_comment(bytes, i + 2),
            b'\\' if matches!(bytes.get(i + 1), Some(b'\n' | b'\r')) => {
                i += 2 + usize::from(
                    bytes.get(i + 1) == Some(&b'\r') && bytes.get(i + 2) == Some(&b'\n'),
                );
            }
            _ => break,
        }
    }
    i
}

fn read_ident_at(bytes: &[u8], i: usize) -> Option<(&[u8], usize)> {
    let &first = bytes.get(i)?;
    if !is_ident_start(first) {
        return None;
    }
    let mut j = i + 1;
    while j < bytes.len() && is_ident_continue(bytes[j]) {
        j += 1;
    }
    Some((&bytes[i..j], j))
}

fn peek_next_ident(bytes: &[u8], i: usize) -> Option<&[u8]> {
    let pos = skip_ws_and_comments(bytes, i);
    read_ident_at(bytes, pos).map(|(w, _)| w)
}

fn next_non_ws_byte(bytes: &[u8], i: usize) -> Option<u8> {
    bytes.get(skip_ws_and_comments(bytes, i)).copied()
}

fn next_non_ws_is(bytes: &[u8], i: usize, pat: &[u8]) -> bool {
    let pos = skip_ws_and_comments(bytes, i);
    bytes.get(pos..pos + pat.len()) == Some(pat)
}
