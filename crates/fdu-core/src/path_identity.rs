//! Native path identity shared by report rendering and graph inventory.

use std::path::Path;

const HEX: &[u8; 16] = b"0123456789abcdef";

/// Lossless identity for a path that does not render as UTF-8.
///
/// `to_string_lossy` replaces undecodable bytes with U+FFFD, so a consumer reading only
/// `root` cannot tell two different names apart. Machine output therefore carries the
/// native bytes alongside, and only when they are actually needed.
pub(crate) fn raw_os_identity(value: &std::ffi::OsStr) -> Option<(&'static str, String)> {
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
    value: &std::ffi::OsStr,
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
