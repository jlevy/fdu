//! Content-aware `.h` header disambiguation between C and C++.
//!
//! Runs a single strictly O(N) pass over verified UTF-8 source bytes, ignoring comments,
//! string and character literals (including CRLF line continuations), C++ raw string literals,
//! preprocessor directives (including quote-aware strings and backslash-continued multi-line
//! `#define` bodies), `#if 0` disabled branches, and `#ifdef __cplusplus` / inverted
//! `#ifndef __cplusplus` `#else` blocks so dual-compatible C headers stay classified as C
//! while C++ `.h` headers (Google, Chromium, LLVM, `{fmt}` style) classify accurately as C++.
//!
//! Inherently ambiguous headers (empty headers, plain C/C++-valid prototypes, or headers using
//! only C23-shared spellings such as `constexpr` and `nullptr` without unambiguous C++ syntax)
//! fall back to [`StructureLanguage::C`].

use super::StructureLanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderCondFrame {
    /// Normal `#if` / `#ifdef` / `#ifndef` neither `#if 0` nor `__cplusplus`-specific.
    Normal,
    /// Active C++-guarded arm (`#ifdef __cplusplus`, `#if defined(__cplusplus)`, or the `#else`
    /// branch of `#ifndef __cplusplus` / `#if !defined(__cplusplus)`): skip C++ signals.
    CppGuardActive,
    /// Negated `__cplusplus` arm (`#ifndef __cplusplus` / `#if !defined(__cplusplus)`): C branch
    /// active now; an `#else` flips it to [`Self::CppGuardActive`].
    NotCppGuard,
    /// Disabled `#if 0` / `#if (0)` arm: skip all signals until a live `#else` or `#elif`.
    IfZeroSkipping,
}

impl HeaderCondFrame {
    const fn skips_signals(self) -> bool {
        matches!(self, Self::CppGuardActive | Self::IfZeroSkipping)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BraceScope<'a> {
    /// Inside a `struct` or `union` definition body (with optional tag name for ctor matching).
    Record(Option<&'a [u8]>),
    /// Any other `{ ... }` block (function body, initializer, enum, extern "C", etc.).
    Other,
}

/// Classify the contents of an ambiguous `.h` header as [`StructureLanguage::C`] or
/// [`StructureLanguage::Cpp`].
pub(crate) fn classify_c_or_cpp_header(source: &[u8]) -> StructureLanguage {
    classify_c_or_cpp_header_inner(source).0
}

/// Internal entry point that also reports lookahead bytes visited for O(N) complexity tests.
fn classify_c_or_cpp_header_inner(source: &[u8]) -> (StructureLanguage, usize) {
    let bytes = source.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(source);
    let len = bytes.len();
    let mut i = 0usize;
    let mut at_line_start = true;
    let mut cond_stack: Vec<HeaderCondFrame> = Vec::new();
    let mut skip_depth = 0usize;

    // Monotonic high-water marks so failed lookaheads (e.g. repeated `class [[` without `]]`,
    // unclosed raw strings, or `struct a :` without `{`) never rescan bytes quadratically.
    let mut no_double_rbracket_from: Option<usize> = None;
    let mut raw_scan_budget = len;
    let mut extra_lookahead_bytes = 0usize;

    // Brace stack for detecting C++ member functions / ctors / dtors inside `struct` bodies.
    let mut brace_stack: Vec<BraceScope<'_>> = Vec::new();
    let mut pending_record_tag: Option<Option<&[u8]>> = None;

    // Statement-level tracking inside the top-level of a `struct` body to detect member
    // functions (`void f();`), constructors (`S();`), and destructors (`~S();`) without
    // false-positiving on C fields, function-pointer fields (`int (*cb)(int);`), or macros.
    let mut rec_stmt_idents: usize = 0;
    let mut rec_stmt_first_ident: Option<&[u8]> = None;
    let mut rec_stmt_last_ident: Option<&[u8]> = None;
    let mut rec_stmt_saw_tilde = false;
    let mut rec_stmt_saw_paren_star = false;
    let mut rec_stmt_prev_was_ident = false;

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

        // Line comment `// ...` or block comment `/* ... */` (honoring line splice after `/`).
        if b == b'/' {
            let next = skip_line_splice(bytes, i + 1);
            if bytes.get(next) == Some(&b'/') {
                i = skip_line_comment(bytes, next + 1);
                continue;
            }
            if bytes.get(next) == Some(&b'*') {
                i = skip_block_comment(bytes, next + 1);
                continue;
            }
        }

        // Preprocessor directive starting a physical line.
        if at_line_start && b == b'#' {
            let dir_start = i + 1;
            i = skip_logical_directive(bytes, dir_start);
            update_cond_stack(&bytes[dir_start..i], &mut cond_stack, &mut skip_depth);
            at_line_start = true;
            line_has_only_stmt_prefix = true;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            continue;
        }

        let was_line_start = at_line_start;
        at_line_start = false;

        // Raw string literal: R"delim(...)delim" or prefix + R"..."
        // Only consumes if a matching `)delim"` exists within the O(N) raw-scan budget so
        // C macro string concatenation like `R"(abc"` cannot swallow the rest of the file.
        if let Some(after_raw) =
            try_skip_raw_string(bytes, i, &mut raw_scan_budget, &mut extra_lookahead_bytes)
        {
            i = after_raw;
            line_has_only_stmt_prefix = false;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            rec_stmt_prev_was_ident = false;
            continue;
        }

        // Normal string literal.
        if b == b'"' {
            i = skip_quoted(bytes, i + 1, b'"');
            line_has_only_stmt_prefix = false;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            rec_stmt_prev_was_ident = false;
            continue;
        }

        // Character literal.
        if b == b'\'' {
            i = skip_quoted(bytes, i + 1, b'\'');
            line_has_only_stmt_prefix = false;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            rec_stmt_prev_was_ident = false;
            continue;
        }

        // Numeric literal (including C++14 digit separators like `1'000'000`).
        if b.is_ascii_digit() {
            i = skip_number(bytes, i);
            line_has_only_stmt_prefix = false;
            prev_was_close_paren = false;
            prev_was_fn_qual_after_paren = false;
            rec_stmt_prev_was_ident = false;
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
                rec_stmt_prev_was_ident = false;
                continue;
            }

            if skip_depth > 0 {
                line_has_only_stmt_prefix = false;
                prev_was_close_paren = false;
                prev_was_fn_qual_after_paren = false;
                rec_stmt_prev_was_ident = false;
                continue;
            }

            // Whole-token unambiguous C++-only keywords (deliberately excluding C23-shared
            // `constexpr` and `nullptr`, and gating `noexcept` to post-`)` exception specs).
            if matches!(word, b"consteval" | b"constinit") {
                return (StructureLanguage::Cpp, extra_lookahead_bytes);
            }
            if matches!(
                word,
                b"static_cast" | b"reinterpret_cast" | b"dynamic_cast" | b"const_cast"
            ) && next_non_ws_byte(bytes, i) == Some(b'<')
            {
                return (StructureLanguage::Cpp, extra_lookahead_bytes);
            }

            // `std::` scope qualification.
            if word == b"std" && next_non_ws_is(bytes, i, b"::") {
                return (StructureLanguage::Cpp, extra_lookahead_bytes);
            }

            // `template <...>` at statement start (avoids C expressions like `return template < 10;`).
            if word == b"template"
                && line_has_only_stmt_prefix
                && next_non_ws_byte(bytes, i) == Some(b'<')
            {
                return (StructureLanguage::Cpp, extra_lookahead_bytes);
            }

            // `enum class Name` / `enum struct Name` (requires a tag identifier before `{`/`:`/`;`
            // so valid C `enum class { A };` stays C).
            if word == b"enum" {
                let after = skip_ws_and_comments(bytes, i);
                if let Some((kw2, after_kw2)) = read_ident_at(bytes, after)
                    && matches!(kw2, b"class" | b"struct")
                {
                    let after_kw2_ws = skip_ws_and_comments(bytes, after_kw2);
                    if let Some((_, after_tag)) = read_ident_at(bytes, after_kw2_ws)
                        && matches!(next_non_ws_byte(bytes, after_tag), Some(b'{' | b':' | b';'))
                    {
                        return (StructureLanguage::Cpp, extra_lookahead_bytes);
                    }
                }
            }

            // `using namespace ...` or `using Alias = ...`
            if word == b"using" && (was_line_start || line_has_only_stmt_prefix) {
                let after = skip_ws_and_comments(bytes, i);
                if let Some((next_word, after_word)) = read_ident_at(bytes, after)
                    && (next_word == b"namespace"
                        || next_non_ws_byte(bytes, after_word) == Some(b'='))
                {
                    return (StructureLanguage::Cpp, extra_lookahead_bytes);
                }
            }

            // `concept Name = ...`
            if word == b"concept" && (was_line_start || line_has_only_stmt_prefix) {
                let after = skip_ws_and_comments(bytes, i);
                if let Some((_, after_name)) = read_ident_at(bytes, after)
                    && next_non_ws_byte(bytes, after_name) == Some(b'=')
                {
                    return (StructureLanguage::Cpp, extra_lookahead_bytes);
                }
            }

            // `namespace ...` at statement start (optionally after `inline` or `export`).
            if word == b"namespace" && line_has_only_stmt_prefix {
                let after = skip_ws_and_comments(bytes, i);
                if bytes.get(after) == Some(&b'{')
                    || read_ident_at(bytes, after).is_some()
                    || bytes.get(after..after + 2) == Some(b"::")
                {
                    return (StructureLanguage::Cpp, extra_lookahead_bytes);
                }
            }

            // `class Name {` / `class Name :` / `class Name;` / `class API_EXPORT Name {`
            if word == b"class"
                && line_has_only_stmt_prefix
                && looks_like_cpp_class_decl(
                    bytes,
                    i,
                    &mut no_double_rbracket_from,
                    &mut extra_lookahead_bytes,
                )
            {
                return (StructureLanguage::Cpp, extra_lookahead_bytes);
            }

            // `struct` / `union`: check for C++ base-class clause (`struct D : [public] Base {`),
            // and remember the tag name so opening `{` enters `BraceScope::Record(tag)`.
            if matches!(word, b"struct" | b"union") {
                match inspect_record_head(
                    bytes,
                    i,
                    &mut no_double_rbracket_from,
                    &mut extra_lookahead_bytes,
                ) {
                    RecordHead::CppWithBases => {
                        return (StructureLanguage::Cpp, extra_lookahead_bytes);
                    }
                    RecordHead::OpensBody(tag) => {
                        pending_record_tag = Some(tag);
                    }
                    RecordHead::Other => {}
                }
            }

            // `operator` followed by an operator symbol or conversion type and `(` (avoids
            // C identifiers such as `int operator;` or `int operator(void);`).
            if word == b"operator"
                && looks_like_cpp_operator_decl(bytes, i, &mut extra_lookahead_bytes)
            {
                return (StructureLanguage::Cpp, extra_lookahead_bytes);
            }

            // Line-leading access specifiers `public:` / `private:` / `protected:`.
            if was_line_start
                && matches!(word, b"public" | b"private" | b"protected")
                && next_non_ws_byte(bytes, i) == Some(b':')
                && !next_non_ws_is(bytes, i, b"::")
            {
                return (StructureLanguage::Cpp, extra_lookahead_bytes);
            }

            // `) [const] [volatile] [noexcept[(...)]] [&|&&] [override|final]`
            if prev_was_close_paren || prev_was_fn_qual_after_paren {
                if word == b"noexcept"
                    && matches!(
                        next_non_ws_byte(bytes, i),
                        Some(b';' | b'{' | b'=' | b'(' | b'-') | None
                    )
                {
                    return (StructureLanguage::Cpp, extra_lookahead_bytes);
                }
                if matches!(word, b"override" | b"final")
                    && matches!(next_non_ws_byte(bytes, i), Some(b';' | b'{' | b'=') | None)
                {
                    return (StructureLanguage::Cpp, extra_lookahead_bytes);
                }
                if matches!(word, b"const" | b"volatile") {
                    prev_was_fn_qual_after_paren = true;
                    prev_was_close_paren = false;
                    line_has_only_stmt_prefix = false;
                    rec_stmt_prev_was_ident = false;
                    continue;
                }
            }

            // Track statement identifiers inside a `struct`/`union` body for member function /
            // constructor / destructor detection.
            if matches!(brace_stack.last(), Some(BraceScope::Record(_))) {
                if rec_stmt_idents == 0 {
                    rec_stmt_first_ident = Some(word);
                }
                rec_stmt_idents += 1;
                rec_stmt_last_ident = Some(word);
                rec_stmt_prev_was_ident = true;
            }

            // Statement-prefix keywords that may precede `namespace`, `class`, or `template`.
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
        if skip_depth == 0 {
            if b == b'{' {
                let scope = if let Some(tag) = pending_record_tag.take() {
                    BraceScope::Record(tag)
                } else {
                    BraceScope::Other
                };
                brace_stack.push(scope);
                reset_rec_stmt(
                    &mut rec_stmt_idents,
                    &mut rec_stmt_first_ident,
                    &mut rec_stmt_last_ident,
                    &mut rec_stmt_saw_tilde,
                    &mut rec_stmt_saw_paren_star,
                    &mut rec_stmt_prev_was_ident,
                );
            } else if b == b'}' {
                brace_stack.pop();
                pending_record_tag = None;
                reset_rec_stmt(
                    &mut rec_stmt_idents,
                    &mut rec_stmt_first_ident,
                    &mut rec_stmt_last_ident,
                    &mut rec_stmt_saw_tilde,
                    &mut rec_stmt_saw_paren_star,
                    &mut rec_stmt_prev_was_ident,
                );
            } else if b == b';' {
                pending_record_tag = None;
                reset_rec_stmt(
                    &mut rec_stmt_idents,
                    &mut rec_stmt_first_ident,
                    &mut rec_stmt_last_ident,
                    &mut rec_stmt_saw_tilde,
                    &mut rec_stmt_saw_paren_star,
                    &mut rec_stmt_prev_was_ident,
                );
            } else if let Some(BraceScope::Record(record_tag)) = brace_stack.last().copied() {
                if b == b'~' && rec_stmt_idents == 0 {
                    rec_stmt_saw_tilde = true;
                } else if b == b'(' && rec_stmt_prev_was_ident && !rec_stmt_saw_paren_star {
                    // Check if `(...)` inside a `struct` body is a C++ destructor `~S()`,
                    // constructor `S(...)`, or member function `Ret f(...)` (vs C function
                    // pointer `int (*cb)(int);` or macro wrapper `ALIGN_DEF(8, T) x;`).
                    let after_lparen = skip_ws_and_comments(bytes, i + 1);
                    if bytes.get(after_lparen) == Some(&b'*') {
                        rec_stmt_saw_paren_star = true;
                    } else if let Some(after_rparen) =
                        skip_balanced_parens_bounded(bytes, i, &mut extra_lookahead_bytes)
                    {
                        let last = rec_stmt_last_ident.unwrap_or(b"");
                        let is_c_attr_or_macro = is_c_paren_keyword_or_attr(last)
                            || is_all_caps_macro(last)
                            || rec_stmt_first_ident
                                .is_some_and(|first| matches!(first, b"typedef" | b"enum"));
                        let after_ws = skip_ws_and_comments(bytes, after_rparen);
                        let followed_by_fn_tail = looks_like_member_fn_tail(bytes, after_ws);

                        if followed_by_fn_tail && !is_c_attr_or_macro {
                            // Destructor: `~S()`
                            if rec_stmt_saw_tilde && rec_stmt_idents == 1 {
                                return (StructureLanguage::Cpp, extra_lookahead_bytes);
                            }
                            // Constructor: `S(...)` matching enclosing struct tag
                            if rec_stmt_idents == 1 && record_tag.is_some_and(|tag| tag == last) {
                                return (StructureLanguage::Cpp, extra_lookahead_bytes);
                            }
                            // Member function: at least return-type + function name (`void f();`)
                            if rec_stmt_idents >= 2 {
                                return (StructureLanguage::Cpp, extra_lookahead_bytes);
                            }
                        }
                    }
                    rec_stmt_prev_was_ident = false;
                } else if b == b'(' {
                    let after_lparen = skip_ws_and_comments(bytes, i + 1);
                    if bytes.get(after_lparen) == Some(&b'*') {
                        rec_stmt_saw_paren_star = true;
                    }
                    rec_stmt_prev_was_ident = false;
                } else if !matches!(b, b'*' | b'&' | b':') {
                    rec_stmt_prev_was_ident = false;
                }
            }
        }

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

    (StructureLanguage::C, extra_lookahead_bytes)
}

fn reset_rec_stmt(
    idents: &mut usize,
    first: &mut Option<&[u8]>,
    last: &mut Option<&[u8]>,
    tilde: &mut bool,
    paren_star: &mut bool,
    prev_was_ident: &mut bool,
) {
    *idents = 0;
    *first = None;
    *last = None;
    *tilde = false;
    *paren_star = false;
    *prev_was_ident = false;
}

fn is_c_paren_keyword_or_attr(word: &[u8]) -> bool {
    matches!(
        word,
        b"__attribute__"
            | b"__attribute"
            | b"__declspec"
            | b"alignas"
            | b"_Alignas"
            | b"_Atomic"
            | b"sizeof"
            | b"typeof"
            | b"__typeof__"
            | b"static_assert"
            | b"_Static_assert"
            | b"decltype"
    )
}

fn is_all_caps_macro(word: &[u8]) -> bool {
    word.len() >= 2
        && word.iter().any(u8::is_ascii_uppercase)
        && !word.iter().any(u8::is_ascii_lowercase)
}

fn skip_balanced_parens_bounded(
    bytes: &[u8],
    open_pos: usize,
    lookahead_bytes: &mut usize,
) -> Option<usize> {
    if bytes.get(open_pos) != Some(&b'(') {
        return None;
    }
    let max_end = (open_pos + 256).min(bytes.len());
    let mut pos = open_pos + 1;
    let mut depth = 1usize;
    while pos < max_end {
        *lookahead_bytes += 1;
        match bytes[pos] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(pos + 1);
                }
            }
            b';' | b'{' | b'}' => return None,
            b'"' | b'\'' => {
                pos = skip_quoted(bytes, pos + 1, bytes[pos]);
                continue;
            }
            _ => {}
        }
        pos += 1;
    }
    None
}

fn looks_like_member_fn_tail(bytes: &[u8], pos: usize) -> bool {
    match bytes.get(pos) {
        Some(b';' | b'{' | b'=' | b'&' | b':') => true,
        Some(b'-') => bytes.get(pos + 1) == Some(&b'>'),
        Some(&b) if is_ident_start(b) => {
            if let Some((w, _)) = read_ident_at(bytes, pos) {
                matches!(
                    w,
                    b"const" | b"volatile" | b"noexcept" | b"override" | b"final" | b"requires"
                )
            } else {
                false
            }
        }
        _ => false,
    }
}

/// Skip a `[[ ... ]]` attribute with strictly O(N) amortized cost across the entire file.
/// Stops immediately on `;`, `{`, `}`, `\n`, `\r`, or another `[[`, and records failed scans
/// up to a monotonic high-water mark so no byte is rescanned across repeated `class [[`.
fn skip_double_bracket_attr(
    bytes: &[u8],
    pos: usize,
    no_double_rbracket_from: &mut Option<usize>,
    lookahead_bytes: &mut usize,
) -> Option<usize> {
    if bytes.get(pos..pos + 2) != Some(b"[[") {
        return None;
    }
    if no_double_rbracket_from.is_some_and(|floor| pos >= floor) {
        return None;
    }
    let mut p = pos + 2;
    while p + 1 < bytes.len() {
        *lookahead_bytes += 1;
        if &bytes[p..p + 2] == b"]]" {
            return Some(p + 2);
        }
        if &bytes[p..p + 2] == b"[[" || matches!(bytes[p], b';' | b'{' | b'}' | b'\n' | b'\r') {
            return None;
        }
        if bytes[p] == b'"' {
            p = skip_quoted(bytes, p + 1, b'"');
            continue;
        }
        p += 1;
    }
    *no_double_rbracket_from = Some(match *no_double_rbracket_from {
        Some(prev) => prev.min(pos),
        None => pos,
    });
    None
}

fn looks_like_cpp_class_decl(
    bytes: &[u8],
    after_class: usize,
    no_double_rbracket_from: &mut Option<usize>,
    lookahead_bytes: &mut usize,
) -> bool {
    let mut pos = skip_ws_and_comments(bytes, after_class);
    let mut ident_count = 0usize;
    let mut attr_count = 0usize;
    while ident_count < 3 && attr_count < 4 {
        if bytes.get(pos..pos + 2) == Some(b"[[") {
            let Some(after_attr) =
                skip_double_bracket_attr(bytes, pos, no_double_rbracket_from, lookahead_bytes)
            else {
                return false;
            };
            attr_count += 1;
            pos = skip_ws_and_comments(bytes, after_attr);
            continue;
        }
        let Some((word, after_id)) = read_ident_at(bytes, pos) else {
            break;
        };
        *lookahead_bytes += after_id - pos;
        pos = skip_ws_and_comments(bytes, after_id);
        // Skip function-like visibility macro like `class FMT_SO_VISIBILITY("default") Name {`.
        if is_all_caps_macro(word) && bytes.get(pos) == Some(&b'(') {
            let Some(after_p) = skip_balanced_parens_bounded(bytes, pos, lookahead_bytes) else {
                return false;
            };
            attr_count += 1;
            pos = skip_ws_and_comments(bytes, after_p);
            continue;
        }
        ident_count += 1;
        if matches!(bytes.get(pos), Some(b'{' | b':' | b';' | b'<')) {
            return true;
        }
        if let Some((w, after_w)) = read_ident_at(bytes, pos)
            && w == b"final"
            && matches!(next_non_ws_byte(bytes, after_w), Some(b'{' | b':'))
        {
            return true;
        }
    }
    false
}

enum RecordHead<'a> {
    CppWithBases,
    OpensBody(Option<&'a [u8]>),
    Other,
}

fn inspect_record_head<'a>(
    bytes: &'a [u8],
    after_kw: usize,
    no_double_rbracket_from: &mut Option<usize>,
    lookahead_bytes: &mut usize,
) -> RecordHead<'a> {
    let mut pos = skip_ws_and_comments(bytes, after_kw);
    // Optional `[[...]]` attribute or export macro.
    let mut attr_count = 0usize;
    let mut tag: Option<&'a [u8]> = None;
    let mut ident_count = 0usize;
    while ident_count < 2 && attr_count < 3 {
        if bytes.get(pos..pos + 2) == Some(b"[[") {
            let Some(after_attr) =
                skip_double_bracket_attr(bytes, pos, no_double_rbracket_from, lookahead_bytes)
            else {
                return RecordHead::Other;
            };
            attr_count += 1;
            pos = skip_ws_and_comments(bytes, after_attr);
            continue;
        }
        if bytes.get(pos) == Some(&b'{') {
            return RecordHead::OpensBody(tag);
        }
        let Some((word, after_id)) = read_ident_at(bytes, pos) else {
            break;
        };
        *lookahead_bytes += after_id - pos;
        let next_pos = skip_ws_and_comments(bytes, after_id);
        if is_all_caps_macro(word) && bytes.get(next_pos) == Some(&b'(') {
            let Some(after_p) = skip_balanced_parens_bounded(bytes, next_pos, lookahead_bytes)
            else {
                return RecordHead::Other;
            };
            attr_count += 1;
            pos = skip_ws_and_comments(bytes, after_p);
            continue;
        }
        if word == b"final" && tag.is_some() {
            pos = next_pos;
            break;
        }
        // Only allow a second identifier if the first was an export macro.
        if ident_count == 1 && !tag.is_some_and(is_all_caps_macro) {
            return RecordHead::Other;
        }
        tag = Some(word);
        ident_count += 1;
        pos = next_pos;
        if bytes.get(pos) == Some(&b'{') {
            return RecordHead::OpensBody(tag);
        }
        if bytes.get(pos) == Some(&b':') && bytes.get(pos + 1) != Some(&b':') {
            break;
        }
    }

    if bytes.get(pos) == Some(&b'{') {
        return RecordHead::OpensBody(tag);
    }

    // Check C++ base-class clause: `struct Derived : [public|protected|private|virtual] Base {`
    if tag.is_some() && bytes.get(pos) == Some(&b':') && bytes.get(pos + 1) != Some(&b':') {
        let mut p = skip_ws_and_comments(bytes, pos + 1);
        // Must start with an identifier or `::` (never a bitfield integer literal).
        if bytes.get(p).is_some_and(|&b| is_ident_start(b) || b == b':') {
            let limit = (p + 256).min(bytes.len());
            while p < limit {
                *lookahead_bytes += 1;
                match bytes[p] {
                    b'{' => return RecordHead::CppWithBases,
                    b';' | b'}' => return RecordHead::Other,
                    _ => p += 1,
                }
            }
        }
    }
    RecordHead::Other
}

fn looks_like_cpp_operator_decl(
    bytes: &[u8],
    after_operator: usize,
    lookahead_bytes: &mut usize,
) -> bool {
    let pos = skip_ws_and_comments(bytes, after_operator);
    let Some(&first) = bytes.get(pos) else {
        return false;
    };
    // `int operator(void);` in C has `(` directly followed by parameters, NOT `()(`.
    if first == b'(' {
        let close = skip_ws_and_comments(bytes, pos + 1);
        if bytes.get(close) == Some(&b')') && next_non_ws_byte(bytes, close + 1) == Some(b'(') {
            return true;
        }
        return false;
    }
    if first == b'[' {
        let close = skip_ws_and_comments(bytes, pos + 1);
        if bytes.get(close) == Some(&b']') && next_non_ws_byte(bytes, close + 1) == Some(b'(') {
            return true;
        }
        return false;
    }
    // Symbolic operators: `operator==`, `operator+`, `operator->`, `operator<=>`, `operator,`, etc.
    if matches!(
        first,
        b'+' | b'-'
            | b'*'
            | b'/'
            | b'%'
            | b'^'
            | b'&'
            | b'|'
            | b'~'
            | b'!'
            | b'='
            | b'<'
            | b'>'
            | b','
    ) {
        let mut p = pos + 1;
        let limit = (pos + 4).min(bytes.len());
        while p < limit && matches!(bytes[p], b'+' | b'-' | b'*' | b'=' | b'<' | b'>' | b'&' | b'|')
        {
            *lookahead_bytes += 1;
            p += 1;
        }
        return next_non_ws_byte(bytes, p) == Some(b'(');
    }
    // Conversion operator (`operator bool() const;`, `operator const char*()`) or
    // `operator new(` / `operator delete(`.
    if is_ident_start(first) {
        let mut p = pos;
        let limit = (pos + 64).min(bytes.len());
        while p < limit {
            *lookahead_bytes += 1;
            match bytes[p] {
                b'(' => return true,
                b';' | b'{' | b'}' | b'=' | b',' | b'\n' | b'\r' => return false,
                _ => p += 1,
            }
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
    while i < len {
        if bytes[i] == b'*' {
            let next = skip_line_splice(bytes, i + 1);
            if bytes.get(next) == Some(&b'/') {
                return next + 1;
            }
        }
        i += 1;
    }
    len
}

fn skip_logical_directive(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    // Avoid treating apostrophes inside `#error` / `#warning` messages as char literals.
    let kw_pos = skip_inline_dir_ws(bytes, i);
    let is_message_dir =
        read_ident_at(bytes, kw_pos).is_some_and(|(kw, _)| matches!(kw, b"error" | b"warning"));

    while i < len {
        match bytes[i] {
            b'/' if bytes.get(skip_line_splice(bytes, i + 1)) == Some(&b'/') => {
                let next = skip_line_splice(bytes, i + 1);
                i = skip_line_comment(bytes, next + 1);
            }
            b'/' if bytes.get(skip_line_splice(bytes, i + 1)) == Some(&b'*') => {
                let next = skip_line_splice(bytes, i + 1);
                i = skip_block_comment(bytes, next + 1);
            }
            b'"' if !is_message_dir => {
                i = skip_quoted(bytes, i + 1, b'"');
            }
            b'\'' if !is_message_dir => {
                i = skip_quoted_if_closed_on_line(bytes, i + 1, b'\'');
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

fn skip_inline_dir_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | 0x0C | 0x0B) {
        i += 1;
    }
    i
}

fn skip_quoted_if_closed_on_line(bytes: &[u8], i: usize, quote: u8) -> usize {
    let mut j = i;
    while j < bytes.len() {
        let b = bytes[j];
        if b == b'\\' {
            if bytes.get(j + 1) == Some(&b'\r') && bytes.get(j + 2) == Some(&b'\n') {
                return i;
            }
            if matches!(bytes.get(j + 1), Some(b'\n' | b'\r') | None) {
                return i;
            }
            j += 2;
            continue;
        }
        if b == quote {
            return j + 1;
        }
        if b == b'\n' || b == b'\r' {
            return i;
        }
        j += 1;
    }
    i
}

fn update_cond_stack(directive: &[u8], stack: &mut Vec<HeaderCondFrame>, skip_depth: &mut usize) {
    let pos = skip_ws_and_comments(directive, 0);
    let Some((kw, rest_start)) = read_ident_at(directive, pos) else {
        return;
    };
    let rest = &directive[rest_start..];
    match kw {
        b"ifdef" => {
            let frame = if peek_next_ident(rest, 0) == Some(b"__cplusplus") {
                HeaderCondFrame::CppGuardActive
            } else {
                HeaderCondFrame::Normal
            };
            if frame.skips_signals() {
                *skip_depth += 1;
            }
            stack.push(frame);
        }
        b"ifndef" => {
            let frame = if peek_next_ident(rest, 0) == Some(b"__cplusplus") {
                HeaderCondFrame::NotCppGuard
            } else {
                HeaderCondFrame::Normal
            };
            stack.push(frame);
        }
        b"if" => {
            let frame = classify_if_condition(rest);
            if frame.skips_signals() {
                *skip_depth += 1;
            }
            stack.push(frame);
        }
        b"elif" => {
            if let Some(top) = stack.last_mut() {
                if top.skips_signals() {
                    *skip_depth = skip_depth.saturating_sub(1);
                }
                let next = classify_if_condition(rest);
                if next.skips_signals() {
                    *skip_depth += 1;
                }
                *top = next;
            }
        }
        b"elifdef" => {
            if let Some(top) = stack.last_mut() {
                if top.skips_signals() {
                    *skip_depth = skip_depth.saturating_sub(1);
                }
                let next = if peek_next_ident(rest, 0) == Some(b"__cplusplus") {
                    HeaderCondFrame::CppGuardActive
                } else {
                    HeaderCondFrame::Normal
                };
                if next.skips_signals() {
                    *skip_depth += 1;
                }
                *top = next;
            }
        }
        b"elifndef" => {
            if let Some(top) = stack.last_mut() {
                if top.skips_signals() {
                    *skip_depth = skip_depth.saturating_sub(1);
                }
                *top = if peek_next_ident(rest, 0) == Some(b"__cplusplus") {
                    HeaderCondFrame::NotCppGuard
                } else {
                    HeaderCondFrame::Normal
                };
            }
        }
        b"else" => {
            if let Some(top) = stack.last_mut() {
                let next = match *top {
                    HeaderCondFrame::CppGuardActive | HeaderCondFrame::IfZeroSkipping => {
                        *skip_depth = skip_depth.saturating_sub(1);
                        HeaderCondFrame::Normal
                    }
                    HeaderCondFrame::NotCppGuard => {
                        *skip_depth += 1;
                        HeaderCondFrame::CppGuardActive
                    }
                    HeaderCondFrame::Normal => HeaderCondFrame::Normal,
                };
                *top = next;
            }
        }
        b"endif" => {
            if let Some(popped) = stack.pop()
                && popped.skips_signals()
            {
                *skip_depth = skip_depth.saturating_sub(1);
            }
        }
        _ => {}
    }
}

fn classify_if_condition(cond: &[u8]) -> HeaderCondFrame {
    if is_zero_condition_bytes(cond) {
        return HeaderCondFrame::IfZeroSkipping;
    }
    match condition_cplusplus_polarity(cond) {
        Some(true) => HeaderCondFrame::CppGuardActive,
        Some(false) => HeaderCondFrame::NotCppGuard,
        None => HeaderCondFrame::Normal,
    }
}

fn is_zero_condition_bytes(cond: &[u8]) -> bool {
    let mut cleaned = [0u8; 4];
    let mut n = 0usize;
    let mut i = 0usize;
    while i < cond.len() {
        i = skip_ws_and_comments(cond, i);
        if i >= cond.len() {
            break;
        }
        if n >= cleaned.len() {
            return false;
        }
        cleaned[n] = cond[i];
        n += 1;
        i += 1;
    }
    matches!(&cleaned[..n], b"0" | b"(0)")
}

/// Returns `Some(true)` for `#if defined(__cplusplus)` / `#if __cplusplus`, `Some(false)` for
/// `#if !defined(__cplusplus)` / `#if !__cplusplus`, and `None` otherwise.
fn condition_cplusplus_polarity(cond: &[u8]) -> Option<bool> {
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
                return Some(!negated);
            }
            negated = false;
            i = next;
            continue;
        }
        negated = false;
        i += 1;
    }
    None
}

fn try_skip_raw_string(
    bytes: &[u8],
    i: usize,
    raw_scan_budget: &mut usize,
    lookahead_bytes: &mut usize,
) -> Option<usize> {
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
            if *raw_scan_budget == 0 {
                return None;
            }
            let delim = &bytes[delim_start..j];
            let mut k = j + 1;
            while k < bytes.len() && *raw_scan_budget > 0 {
                *raw_scan_budget -= 1;
                *lookahead_bytes += 1;
                if bytes[k] == b')'
                    && bytes.get(k + 1..k + 1 + delim.len()) == Some(delim)
                    && bytes.get(k + 1 + delim.len()) == Some(&b'"')
                {
                    return Some(k + 2 + delim.len());
                }
                k += 1;
            }
            // No closing `)delim"` found: do not swallow the rest of a C file (e.g. macro concat
            // `R"(abc"`).
            return None;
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
            b'/' if bytes.get(skip_line_splice(bytes, i + 1)) == Some(&b'/') => {
                let next = skip_line_splice(bytes, i + 1);
                i = skip_line_comment(bytes, next + 1);
            }
            b'/' if bytes.get(skip_line_splice(bytes, i + 1)) == Some(&b'*') => {
                let next = skip_line_splice(bytes, i + 1);
                i = skip_block_comment(bytes, next + 1);
            }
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
    }

    #[test]
    fn c_struct_with_fn_pointer_fields_and_macros_stays_c() {
        let src = br"
struct ops {
    PyObject_HEAD
    _Py_ALIGNED_DEF(8, uintptr_t) ob_tid;
    int (*cb)(int x, void *ctx);
    void (*const fn)(void);
    int flags __attribute__((aligned(8)));
    unsigned bits : 3;
};
";
        assert_eq!(classify_c_or_cpp_header(src), StructureLanguage::C);
    }

    #[test]
    fn guards_directives_if_zero_and_crlf_strings_behave_accurately() {
        // `#if 0` skips disabled C++ tokens.
        assert_eq!(
            classify_c_or_cpp_header(b"#if 0\nnamespace dead {}\n#endif\nint live(void);\n"),
            StructureLanguage::C
        );
        // Inverted `#ifndef __cplusplus ... #else <C++> #endif` keeps dual C header C.
        assert_eq!(
            classify_c_or_cpp_header(
                b"#ifndef __cplusplus\ntypedef int b;\n#else\nnamespace compat { void g(); }\n#endif\nint live(void);\n"
            ),
            StructureLanguage::C
        );
        // `#define OPEN "/*"` must not swallow the following C++ namespace as a block comment.
        assert_eq!(
            classify_c_or_cpp_header(b"#define OPEN \"/*\"\nnamespace real { class X {}; }\n"),
            StructureLanguage::Cpp
        );
        // CRLF multi-line string containing `namespace` stays C.
        assert_eq!(
            classify_c_or_cpp_header(b"const char *s = \"hello\\\r\nnamespace foo;\";\n"),
            StructureLanguage::C
        );
        // Unclosed C macro concat `R"(abc"` must not swallow following `namespace`.
        assert_eq!(
            classify_c_or_cpp_header(
                b"#define R \"p\"\nconst char *s = R\"(abc\";\nnamespace real {}\n"
            ),
            StructureLanguage::Cpp
        );
    }

    #[test]
    fn repeated_unclosed_class_attributes_stay_strictly_linear() {
        let small = "class [[\n".repeat(256);
        let large = "class [[\n".repeat(2048);
        let (lang_small, visited_small) = classify_c_or_cpp_header_inner(small.as_bytes());
        let (lang_large, visited_large) = classify_c_or_cpp_header_inner(large.as_bytes());
        assert_eq!(lang_small, StructureLanguage::C);
        assert_eq!(lang_large, StructureLanguage::C);
        // Strictly linear: doubling 8x must stay within O(N) bytes (never O(N^2)).
        assert!(
            visited_large <= large.len() * 2,
            "lookahead scanned {visited_large} bytes for {} byte input",
            large.len()
        );
        assert!(
            visited_large <= visited_small.max(1) * 10 + 64,
            "lookahead grew super-linearly: small={visited_small}, large={visited_large}"
        );

        // Single-line repeated `class [[ class [[ ...` without newlines also stays O(N).
        let line_large = "class [[ ".repeat(2048);
        let (lang_line, visited_line) = classify_c_or_cpp_header_inner(line_large.as_bytes());
        assert_eq!(lang_line, StructureLanguage::C);
        assert!(
            visited_line <= line_large.len() * 2,
            "single-line lookahead scanned {visited_line} bytes for {} byte input",
            line_large.len()
        );
    }
}
