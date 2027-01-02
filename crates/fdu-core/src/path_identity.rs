//! Native and portable path identity shared by opened reads, report rendering, and graph
//! inventory.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

const HEX: &[u8; 16] = b"0123456789abcdef";
const UPPER_HEX: &[u8; 16] = b"0123456789ABCDEF";
const MAX_PORTABLE_PATH_DIAGNOSTIC_BYTES: usize = 256;

fn bound_portable_path_input(input: &str) -> String {
    if input.len() <= MAX_PORTABLE_PATH_DIAGNOSTIC_BYTES {
        return input.to_owned();
    }
    let mut end = MAX_PORTABLE_PATH_DIAGNOSTIC_BYTES;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}... ({} bytes)", &input[..end], input.len())
}

/// Check whether `part` is a single normal, NUL-free, prefix-free path component on this
/// platform.
///
/// Rejects embedded NUL bytes everywhere and standalone non-`Normal` components such as
/// Windows mid-path drive prefixes (`.\C:\Windows`, `dir\C:foo`) that Rust's
/// `Path::components()` only flags as `Component::Prefix` at offset 0.
pub(crate) fn is_valid_normal_component(part: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        if part.as_bytes().contains(&0) {
            return false;
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        if part.encode_wide().any(|unit| unit == 0) {
            return false;
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        if part.as_encoded_bytes().contains(&0) {
            return false;
        }
    }

    let mut components = Path::new(part).components();
    matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(normal)), None) if normal == part
    )
}

/// Lossless identity for a path that does not render as UTF-8.
///
/// `to_string_lossy` replaces undecodable bytes with U+FFFD, so a consumer reading only
/// `root` cannot tell two different names apart. Machine output therefore carries the
/// native bytes alongside, and only when they are actually needed.
pub(crate) fn raw_os_identity(value: &OsStr) -> Option<(&'static str, String)> {
    if value.to_str().is_some() {
        return None;
    }

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;

        Some(("unix-bytes", hex_bytes(value.as_bytes().iter().copied())))
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;

        Some(("windows-wtf16le", hex_bytes(value.encode_wide().flat_map(u16::to_le_bytes))))
    }

    #[cfg(not(any(unix, windows)))]
    {
        None
    }
}

/// Append a lossless native path identity (`<tag>:<hex>`) to `out`, reserving once for
/// both the caller's prefix and the encoded identity.
///
/// Tags match [`raw_os_identity`]: `u` for UTF-8, `b` for `unix-bytes`, and `w` for
/// `windows-wtf16le`.
pub(crate) fn push_tagged_os_identity(
    out: &mut String,
    value: &OsStr,
    prefix_len: usize,
    write_prefix: impl FnOnce(&mut String),
) {
    if let Some(text) = value.to_str() {
        out.reserve(prefix_len.saturating_add(2).saturating_add(text.len().saturating_mul(2)));
        write_prefix(out);
        out.push_str("u:");
        push_hex_bytes(out, text.bytes());
        return;
    }

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;

        let bytes = value.as_bytes();
        out.reserve(prefix_len.saturating_add(2).saturating_add(bytes.len().saturating_mul(2)));
        write_prefix(out);
        out.push_str("b:");
        push_hex_bytes(out, bytes.iter().copied());
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt as _;

        // WTF-8 represents ASCII bytes as 1 byte each, which expand to 2 UTF-16LE bytes
        // (4 hex digits) when encoded wide.
        out.reserve(prefix_len.saturating_add(2).saturating_add(value.len().saturating_mul(4)));
        write_prefix(out);
        out.push_str("w:");
        push_hex_bytes(out, value.encode_wide().flat_map(u16::to_le_bytes));
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = (out, prefix_len, write_prefix);
        let _ = value.to_str().expect("UTF-8 path");
    }
}

/// Append lowercase hex digits for `bytes` into `out`.
fn push_hex_bytes(out: &mut String, bytes: impl IntoIterator<Item = u8>) {
    let iter = bytes.into_iter();
    out.reserve(iter.size_hint().0.saturating_mul(2));
    for byte in iter {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
}

/// Hex-encode bytes for the raw identity field.
pub(crate) fn hex_bytes(bytes: impl IntoIterator<Item = u8>) -> String {
    let iter = bytes.into_iter();
    let mut out = String::with_capacity(iter.size_hint().0.saturating_mul(2));
    push_hex_bytes(&mut out, iter);
    out
}

/// Sort canonical roots by platform-tagged native bytes, even when valid UTF-8.
pub(crate) fn native_root_identity(path: &Path) -> (&'static str, Vec<u8>) {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        ("unix-bytes", path.as_os_str().as_bytes().to_owned())
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt as _;
        ("windows-wtf16le", path.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect())
    }
    #[cfg(not(any(unix, windows)))]
    {
        (std::env::consts::OS, path.as_os_str().as_encoded_bytes().to_owned())
    }
}

/// Borrow or derive the canonical POSIX-relative form of a native path without allocating
/// on the common Unix path.
///
/// Matches [`portable_path`] byte-for-byte on every input: on Unix, a valid UTF-8 relative
/// path containing no `%`, `\`, leading/trailing `/`, empty segments, or `.`/`..`
/// components is already in canonical portable spelling and is borrowed directly.
pub(crate) fn portable_path_cow(path: &Path) -> Cow<'_, str> {
    #[cfg(unix)]
    {
        if let Some(text) = path.as_os_str().to_str()
            && !text.contains(['%', '\\'])
            && !text.starts_with('/')
            && !text.ends_with('/')
            && !text.contains("//")
            && !text.split('/').any(|segment| segment == "." || segment == "..")
        {
            return Cow::Borrowed(text);
        }
    }
    Cow::Owned(portable_path(path).into_string())
}

/// Derive the canonical POSIX-relative form of a native path.
///
/// Total: every path has one. Components join with `/`, and three kinds of byte are
/// percent-escaped: bytes that are not valid UTF-8, `%` itself (`%25`), and a backslash
/// (`%5C`).
///
/// Escaping `%` everywhere makes the mapping injective: `caf%FF.txt` becomes
/// `caf%25FF.txt` while `caf<0xFF>.txt` becomes `caf%FF.txt`. Escaping a backslash as
/// `%5C` on every platform keeps every portable component separator-free on Windows as
/// well as POSIX, so a POSIX filename containing a backslash can be round-tripped and
/// named in filters without aliasing a path separator.
///
/// This is not URI encoding. The result is a JSON string, not a URL, so spaces, `#`, `?`
/// and every non-ASCII scalar pass through untouched: `café/naïve.txt` is unchanged.
pub(crate) fn portable_path(path: &Path) -> crate::PortablePath {
    // The native length is the escaped length unless a component needs escaping, so the
    // common path fills this without growing it.
    let mut portable = String::with_capacity(path.as_os_str().len());
    for component in path.components() {
        let Component::Normal(component) = component else {
            continue;
        };
        if !portable.is_empty() {
            portable.push('/');
        }
        push_component(&mut portable, component);
    }
    crate::PortablePath::new(portable)
}

/// The canonical form of one path component, escaped by the same rules.
///
/// A child-name map is keyed by this rather than by the native name, so a component whose
/// bytes are not UTF-8 still has a key and its directory can still be listed.
pub(crate) fn portable_component(component: &OsStr) -> String {
    let mut out = String::new();
    push_component(&mut out, component);
    out
}

/// Append one component's canonical form to `out`, as [`portable_path`] spells each.
pub(crate) fn push_component(out: &mut String, component: &OsStr) {
    match component.to_str() {
        Some(text) => push_text(out, text),
        None => push_unrepresentable(out, component),
    }
}

/// Append valid UTF-8, escaping `%` as `%25` and a backslash as `%5C`.
fn push_text(out: &mut String, text: &str) {
    if !text.contains(['%', '\\']) {
        out.push_str(text);
        return;
    }
    for character in text.chars() {
        match character {
            '%' => out.push_str("%25"),
            '\\' => out.push_str("%5C"),
            _ => out.push(character),
        }
    }
}

fn push_byte(out: &mut String, byte: u8) {
    out.push('%');
    out.push(char::from(UPPER_HEX[usize::from(byte >> 4)]));
    out.push(char::from(UPPER_HEX[usize::from(byte & 0x0f)]));
}

/// Append platform bytes that are not wholly valid UTF-8.
///
/// Valid runs are kept as text so a name that is mostly readable stays mostly readable;
/// only the bytes that cannot be decoded are escaped.
///
/// This is the byte-oriented platforms' path. Windows names are UTF-16 and never reach a
/// byte slice, so the function is genuinely absent there rather than merely unused: the
/// gate is the union of its two callers' gates, and `-D warnings` in the Windows CI job
/// is what proves it stayed that way.
#[cfg(not(windows))]
fn push_lossy_bytes(out: &mut String, mut bytes: &[u8]) {
    loop {
        match std::str::from_utf8(bytes) {
            Ok(text) => {
                push_text(out, text);
                return;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                if valid > 0 {
                    let text = std::str::from_utf8(&bytes[..valid])
                        .expect("the prefix utf8 validation just accepted");
                    push_text(out, text);
                }
                // `None` means the input ended mid-sequence, so the remainder is escaped.
                let invalid = error.error_len().unwrap_or(bytes.len() - valid);
                for byte in &bytes[valid..valid + invalid] {
                    push_byte(out, *byte);
                }
                bytes = &bytes[valid + invalid..];
            }
        }
    }
}

#[cfg(unix)]
fn push_unrepresentable(out: &mut String, component: &OsStr) {
    use std::os::unix::ffi::OsStrExt;

    push_lossy_bytes(out, component.as_bytes());
}

/// Windows names are UTF-16 that need not be well formed.
///
/// An unpaired surrogate has no UTF-8 encoding at all, so its two code-unit bytes are
/// escaped big-endian: `U+D800` becomes `%D8%00`, whose hex digits read in the same order
/// as the code unit they stand for. Note this is deliberately *not* the byte order of the
/// `windows-wtf16le` raw identity in `report_format`, which is little-endian because it
/// reports the native bytes as the platform stores them. This one reports a name a person
/// reads, so it is ordered for reading.
#[cfg(windows)]
fn push_unrepresentable(out: &mut String, component: &OsStr) {
    use std::os::windows::ffi::OsStrExt;

    for unit in char::decode_utf16(component.encode_wide()) {
        match unit {
            Ok('%') => out.push_str("%25"),
            Ok('\\') => out.push_str("%5C"),
            Ok(character) => out.push(character),
            Err(unpaired) => {
                for byte in unpaired.unpaired_surrogate().to_be_bytes() {
                    push_byte(out, byte);
                }
            }
        }
    }
}

#[cfg(not(any(unix, windows)))]
fn push_unrepresentable(out: &mut String, component: &OsStr) {
    push_lossy_bytes(out, component.as_encoded_bytes());
}

/// Validate a canonical portable path string and construct [`crate::PortablePath`].
///
/// Rejects raw backslashes, NUL bytes, leading or trailing `/`, empty segments, `.` or
/// `..` traversal segments, malformed or lowercase `%XX` escapes, non-canonical escapes
/// (such as escaping ASCII or valid UTF-8 scalars), and escapes that cannot represent a
/// valid single native filename component on this platform.
pub(crate) fn parse_portable_path(input: &str) -> crate::Result<crate::PortablePath> {
    decode_portable_str(input)?;
    Ok(crate::PortablePath::new(input.to_owned()))
}

/// Decode a [`crate::PortablePath`] back to its native relative [`PathBuf`] in one
/// panic-free pass without re-running full canonical validation.
///
/// Callers validating untrusted input must use [`parse_portable_path`]. Because
/// `FileRow.path` and `TreeNode.path` are public fields that a caller may mutate before
/// calling `.portable_path()`, decoding never panics even if a portable string holds
/// non-canonical bytes or a NUL byte.
pub(crate) fn decode_portable_path(portable: &crate::PortablePath) -> PathBuf {
    decode_portable_path_cow(portable).into_owned()
}

/// Borrow or decode a [`crate::PortablePath`] as a native relative [`Path`] in one
/// panic-free pass.
///
/// On Unix, canonical portable paths without `%` escapes borrow the underlying string
/// directly with zero allocations.
pub(crate) fn decode_portable_path_cow(portable: &crate::PortablePath) -> Cow<'_, Path> {
    let text = portable.as_str();
    if text.is_empty() {
        return Cow::Borrowed(Path::new(""));
    }

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;

        if !text.contains('%') {
            return Cow::Borrowed(Path::new(text));
        }
        let bytes = text.as_bytes();
        let mut raw = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && let Some(value) = parse_hex_escape_opt(bytes, i)
            {
                raw.push(value);
                i += 3;
                continue;
            }
            raw.push(bytes[i]);
            i += 1;
        }
        Cow::Owned(PathBuf::from(OsString::from_vec(raw)))
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;

        if !text.contains('%') {
            return Cow::Owned(PathBuf::from(text.replace('/', "\\")));
        }
        let bytes = text.as_bytes();
        let mut wide = Vec::with_capacity(text.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'/' {
                wide.push(u16::from(b'\\'));
                i += 1;
            } else if bytes[i] == b'%'
                && let Some(first) = parse_hex_escape_opt(bytes, i)
            {
                if first == b'%' {
                    wide.push(u16::from(b'%'));
                    i += 3;
                } else if (0xD8..=0xDF).contains(&first)
                    && bytes.get(i + 3) == Some(&b'%')
                    && let Some(second) = parse_hex_escape_opt(bytes, i + 3)
                {
                    wide.push(u16::from_be_bytes([first, second]));
                    i += 6;
                } else {
                    wide.push(u16::from(b'%'));
                    i += 1;
                }
            } else {
                let ch = text[i..]
                    .chars()
                    .next()
                    .expect("index points to a valid UTF-8 character boundary");
                let mut buf = [0u16; 2];
                wide.extend_from_slice(ch.encode_utf16(&mut buf));
                i += ch.len_utf8();
            }
        }
        Cow::Owned(PathBuf::from(OsString::from_wide(&wide)))
    }

    #[cfg(not(any(unix, windows)))]
    {
        if !text.contains('%') {
            return Cow::Borrowed(Path::new(text));
        }
        let bytes = text.as_bytes();
        let mut raw = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && let Some(value) = parse_hex_escape_opt(bytes, i)
            {
                raw.push(value);
                i += 3;
                continue;
            }
            raw.push(bytes[i]);
            i += 1;
        }
        let decoded = match String::from_utf8(raw) {
            Ok(valid) => valid,
            Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
        };
        Cow::Owned(PathBuf::from(decoded))
    }
}

fn parse_hex_escape_opt(bytes: &[u8], pos: usize) -> Option<u8> {
    let hi = parse_upper_hex_nibble(*bytes.get(pos + 1)?)?;
    let lo = parse_upper_hex_nibble(*bytes.get(pos + 2)?)?;
    Some((hi << 4) | lo)
}

fn decode_portable_str(input: &str) -> crate::Result<PathBuf> {
    if input.is_empty() {
        return Ok(PathBuf::new());
    }
    let invalid = |reason: &'static str| crate::Error::InvalidPortablePath {
        input: bound_portable_path_input(input),
        reason,
    };
    if input.contains('\0') {
        return Err(invalid("portable path cannot contain a NUL byte"));
    }
    if input.contains('\\') {
        return Err(invalid("portable path cannot contain a raw backslash; escape it as %5C"));
    }
    if input.starts_with('/') || input.ends_with('/') {
        return Err(invalid("portable path cannot start or end with '/'"));
    }
    let mut native = PathBuf::new();
    for segment in input.split('/') {
        if segment.is_empty() {
            return Err(invalid("portable path cannot contain empty segments"));
        }
        if segment == "." || segment == ".." {
            return Err(invalid("portable path cannot contain '.' or '..' traversal segments"));
        }
        let component = decode_portable_component(segment, input)?;
        native.push(component);
    }
    Ok(native)
}

fn parse_upper_hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn parse_hex_escape(bytes: &[u8], pos: usize, full_input: &str) -> crate::Result<u8> {
    let invalid = |reason: &'static str| crate::Error::InvalidPortablePath {
        input: bound_portable_path_input(full_input),
        reason,
    };
    let Some(&hi) = bytes.get(pos + 1) else {
        return Err(invalid("incomplete percent-escape; expected two uppercase hex digits"));
    };
    let Some(&lo) = bytes.get(pos + 2) else {
        return Err(invalid("incomplete percent-escape; expected two uppercase hex digits"));
    };
    let (Some(hi), Some(lo)) = (parse_upper_hex_nibble(hi), parse_upper_hex_nibble(lo)) else {
        return Err(invalid("percent-escape must use two uppercase hex digits (0-9, A-F)"));
    };
    Ok((hi << 4) | lo)
}

#[cfg(unix)]
fn decode_portable_component(segment: &str, full_input: &str) -> crate::Result<OsString> {
    use std::os::unix::ffi::OsStringExt;

    let invalid = |reason: &'static str| crate::Error::InvalidPortablePath {
        input: bound_portable_path_input(full_input),
        reason,
    };
    let bytes = segment.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let value = parse_hex_escape(bytes, i, full_input)?;
            if value == 0 {
                return Err(invalid("portable path cannot contain an escaped NUL byte (%00)"));
            }
            if value == b'/' {
                return Err(invalid(
                    "portable path component cannot contain an escaped slash (%2F)",
                ));
            }
            raw.push(value);
            i += 3;
        } else {
            raw.push(bytes[i]);
            i += 1;
        }
    }
    let component = OsString::from_vec(raw);
    verify_single_normal_component(&component, segment, full_input)?;
    Ok(component)
}

#[cfg(windows)]
fn decode_portable_component(segment: &str, full_input: &str) -> crate::Result<OsString> {
    use std::os::windows::ffi::OsStringExt;

    let invalid = |reason: &'static str| crate::Error::InvalidPortablePath {
        input: bound_portable_path_input(full_input),
        reason,
    };
    let bytes = segment.as_bytes();
    let mut wide = Vec::with_capacity(segment.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let first = parse_hex_escape(bytes, i, full_input)?;
            i += 3;
            if first == b'%' {
                wide.push(u16::from(b'%'));
            } else if (0xD8..=0xDF).contains(&first) {
                if bytes.get(i) != Some(&b'%') {
                    return Err(invalid(
                        "Windows unpaired surrogate escape must be two consecutive %XX bytes",
                    ));
                }
                let second = parse_hex_escape(bytes, i, full_input)?;
                i += 3;
                wide.push(u16::from_be_bytes([first, second]));
            } else {
                return Err(invalid(
                    "escape is not representable as a canonical Windows filename component",
                ));
            }
        } else {
            let ch = segment[i..]
                .chars()
                .next()
                .expect("index points to a valid UTF-8 character boundary");
            let mut buf = [0u16; 2];
            wide.extend_from_slice(ch.encode_utf16(&mut buf));
            i += ch.len_utf8();
        }
    }
    let component = OsString::from_wide(&wide);
    verify_single_normal_component(&component, segment, full_input)?;
    Ok(component)
}

#[cfg(not(any(unix, windows)))]
fn decode_portable_component(segment: &str, full_input: &str) -> crate::Result<OsString> {
    let invalid = |reason: &'static str| crate::Error::InvalidPortablePath {
        input: bound_portable_path_input(full_input),
        reason,
    };
    let bytes = segment.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let value = parse_hex_escape(bytes, i, full_input)?;
            if value == 0 {
                return Err(invalid("portable path cannot contain an escaped NUL byte (%00)"));
            }
            if value == b'/' {
                return Err(invalid(
                    "portable path component cannot contain an escaped slash (%2F)",
                ));
            }
            raw.push(value);
            i += 3;
        } else {
            raw.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(raw)
        .map_err(|_| invalid("non-UTF-8 byte escapes are not supported on this platform"))?;
    let component = OsString::from(text);
    verify_single_normal_component(&component, segment, full_input)?;
    Ok(component)
}

fn verify_single_normal_component(
    component: &OsStr,
    expected_portable: &str,
    full_input: &str,
) -> crate::Result<()> {
    let invalid = |reason: &'static str| crate::Error::InvalidPortablePath {
        input: bound_portable_path_input(full_input),
        reason,
    };
    if !is_valid_normal_component(component) {
        return Err(invalid("decoded segment is not a single normal relative path component"));
    }
    if portable_component(component) != expected_portable {
        return Err(invalid("portable path is not in canonical escaped spelling"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_path_escapes_percent_and_round_trips_distinctly() {
        let with_percent = Path::new("dir/a%b.py");
        let with_literal_25 = Path::new("dir/a%25b.py");

        let p1 = portable_path(with_percent);
        let p2 = portable_path(with_literal_25);
        assert_eq!(p1.as_str(), "dir/a%25b.py");
        assert_eq!(p2.as_str(), "dir/a%2525b.py");
        assert_ne!(p1, p2);

        assert_eq!(parse_portable_path(p1.as_str()).expect("parse p1"), p1);
        assert_eq!(parse_portable_path(p2.as_str()).expect("parse p2"), p2);
        assert_eq!(decode_portable_path(&p1), with_percent);
        assert_eq!(decode_portable_path(&p2), with_literal_25);
    }

    #[test]
    fn portable_path_accepts_root_and_preserves_unicode_and_glob_metacharacters() {
        let root = parse_portable_path("").expect("empty root");
        assert_eq!(root.as_str(), "");
        assert_eq!(decode_portable_path(&root), PathBuf::new());

        // NFC vs NFD stay distinct and untouched, and glob metacharacters stay literal.
        for raw in [
            "caf\u{00e9}/na\u{00ef}ve.txt",
            "cafe\u{0301}/nai\u{0308}ve.txt",
            "src/file.rs",
            "src-old/file.rs",
            "glob/[a-z]*?.txt",
        ] {
            let parsed = parse_portable_path(raw).expect("valid portable");
            assert_eq!(parsed.as_str(), raw);
            let native = decode_portable_path(&parsed);
            assert_eq!(portable_path(&native), parsed);
        }
        assert_ne!(
            parse_portable_path("caf\u{00e9}").expect("nfc"),
            parse_portable_path("cafe\u{0301}").expect("nfd")
        );
    }

    #[test]
    fn portable_path_rejects_non_canonical_and_unsafe_spellings() {
        for bad in [
            "/", "/a", "a/", "a//b", ".", "..", "./a", "a/./b", "a/../b", "a\\b.py", "a\0b.py",
            "a%b.py", "a%2",
        ] {
            assert!(
                parse_portable_path(bad).is_err(),
                "expected invalid portable path for {bad:?}"
            );
        }
        for non_canonical in
            ["a%2f.txt", "a%2F.txt", "a%00.txt", "a%41.txt", "a%5c.txt", "caf%C3%A9.txt"]
        {
            assert!(
                parse_portable_path(non_canonical).is_err(),
                "expected non-canonical rejection for {non_canonical:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn unix_portable_path_escapes_backslash_and_non_utf8_injectively() {
        use std::os::unix::ffi::OsStrExt;

        let backslash = Path::new("dir/a\\b.py");
        let literal_5c = Path::new("dir/a%5Cb.py");
        let p_bs = portable_path(backslash);
        let p_lit = portable_path(literal_5c);
        assert_eq!(p_bs.as_str(), "dir/a%5Cb.py");
        assert_eq!(p_lit.as_str(), "dir/a%255Cb.py");
        assert_eq!(
            decode_portable_path(&parse_portable_path("dir/a%5Cb.py").expect("parse backslash")),
            backslash
        );
        assert_eq!(
            decode_portable_path(&parse_portable_path("dir/a%255Cb.py").expect("parse literal 5C")),
            literal_5c
        );

        let non_utf8 = Path::new(OsStr::from_bytes(b"caf\xff.txt"));
        let literal_ff = Path::new("caf%FF.txt");
        let p_raw = portable_path(non_utf8);
        let p_esc = portable_path(literal_ff);
        assert_eq!(p_raw.as_str(), "caf%FF.txt");
        assert_eq!(p_esc.as_str(), "caf%25FF.txt");
        assert_eq!(
            decode_portable_path(&parse_portable_path("caf%FF.txt").expect("parse non-utf8")),
            non_utf8
        );
        assert_eq!(
            decode_portable_path(&parse_portable_path("caf%25FF.txt").expect("parse literal FF")),
            literal_ff
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_portable_path_round_trips_unpaired_surrogates_and_rejects_invalid_escapes() {
        use std::os::windows::ffi::OsStringExt;

        let wide = [
            u16::from(b'c'),
            u16::from(b'a'),
            u16::from(b'f'),
            0xD800,
            u16::from(b'.'),
            u16::from(b't'),
        ];
        let surrogate_name = PathBuf::from(OsString::from_wide(&wide));
        let p_surr = portable_path(&surrogate_name);
        assert_eq!(p_surr.as_str(), "caf%D8%00.t");
        assert_eq!(
            decode_portable_path(&parse_portable_path("caf%D8%00.t").expect("parse surrogate")),
            surrogate_name
        );

        let literal = PathBuf::from("caf%D8%00.t");
        let p_lit = portable_path(&literal);
        assert_eq!(p_lit.as_str(), "caf%25D8%2500.t");
        assert_eq!(
            decode_portable_path(
                &parse_portable_path("caf%25D8%2500.t").expect("parse literal surrogate text")
            ),
            literal
        );

        // Paired surrogate sequence is valid Unicode and therefore non-canonical when escaped.
        assert!(parse_portable_path("caf%D8%00%DC%00.t").is_err());
        // Raw byte escapes and POSIX backslashes are not valid Windows filename components.
        assert!(parse_portable_path("caf%FF.t").is_err());
        assert!(parse_portable_path("a%5Cb.t").is_err());
        assert!(parse_portable_path("C:/foo").is_err());

        // Mid-path Windows drive prefixes must be rejected by component validation so
        // `normalize_subtree` and `canonical_relative_path` cannot produce a `Prefix::Disk`
        // path that clears a verbatim `\\?\` root in `root.join(...)`.
        for bad in [r".\C:\Windows", "./C:/Users", r".\D:", r".\C:..\outside", r"dir\C:foo", "a\0b"]
        {
            assert!(
                crate::scan::normalize_subtree(Path::new(bad)).is_err(),
                "expected normalize_subtree to reject {bad:?}"
            );
        }
    }

    #[test]
    fn decode_is_panic_free_on_nul_and_errors_bound_untrusted_input() {
        // Mutated or NUL-bearing native paths never panic when round-tripped through
        // `portable_path` + `to_native_path()`, while `normalize_subtree` rejects them.
        let nul = PathBuf::from("a\0b");
        let portable = portable_path(&nul);
        assert_eq!(decode_portable_path(&portable), nul);
        assert!(crate::scan::normalize_subtree(&nul).is_err());

        // `FromStr` and `AsRef<str>` ergonomics on `PortablePath`.
        let parsed: crate::PortablePath = "dir/a%25b.py".parse().expect("FromStr parse");
        let as_str: &str = parsed.as_ref();
        assert_eq!(as_str, "dir/a%25b.py");

        // `portable_path_cow` matches `portable_path` byte-for-byte and borrows on the
        // fast Unix path without allocating.
        for sample in [
            "",
            "src/lib.rs",
            "dir/a%b.py",
            "dir/a\\b.py",
            "a/./b",
            "/abs/path",
            "trailing/",
            "double//slash",
        ] {
            let path = Path::new(sample);
            assert_eq!(
                portable_path_cow(path).as_ref(),
                portable_path(path).as_str(),
                "{sample:?}"
            );
        }
        #[cfg(unix)]
        {
            assert!(matches!(portable_path_cow(Path::new("")), Cow::Borrowed("")));
            assert!(matches!(
                portable_path_cow(Path::new("src/lib.rs")),
                Cow::Borrowed("src/lib.rs")
            ));
        }

        // Oversized untrusted inputs are bounded in `Error::InvalidPortablePath`.
        let huge = format!("{}\0", "\x01".repeat(100_000));
        let err = parse_portable_path(&huge).expect_err("reject NUL");
        let rendered = err.to_string();
        assert!(
            rendered.len() < 2_048,
            "diagnostic should be bounded; got {} bytes",
            rendered.len()
        );
        assert!(rendered.contains("100001 bytes"), "got {rendered}");
    }
}
