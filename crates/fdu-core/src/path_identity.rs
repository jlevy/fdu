//! Native path identity shared by report rendering and graph inventory.

use std::fmt::Write as _;
use std::path::Path;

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

/// Hex-encode bytes for the raw identity field.
pub(crate) fn hex_bytes(bytes: impl IntoIterator<Item = u8>) -> String {
    let mut out = String::new();
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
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
