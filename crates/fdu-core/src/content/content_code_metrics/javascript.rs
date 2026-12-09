//! Source dialect identity for the shared JavaScript-family classifier.
//!
//! This is metadata for optional observers. Template interpolation, JSX and
//! TypeScript lexical goals still need shared classifier implementation and their
//! own count and scanner evidence before this identity can select those behaviors.

use std::path::Path;

/// Grammar selected by the final extension, independently of the file-type ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialect {
    /// JavaScript, with JSX allowed for all four JavaScript extensions.
    JavaScript,
    /// TypeScript without JSX; a prefix `<T>` can be a type assertion.
    TypeScript,
    /// TypeScript with JSX, where a prefix `<T>` is not a type assertion.
    Tsx,
}

impl Dialect {
    pub(super) fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        // Classification folds ASCII extension case too. Do not allocate a lowercased
        // path or use a parent component, logical compound extension, or lossy text.
        if ["js", "mjs", "cjs", "jsx"].iter().any(|known| extension.eq_ignore_ascii_case(known)) {
            Some(Self::JavaScript)
        } else if ["ts", "mts", "cts"].iter().any(|known| extension.eq_ignore_ascii_case(known)) {
            Some(Self::TypeScript)
        } else if extension.eq_ignore_ascii_case("tsx") {
            Some(Self::Tsx)
        } else {
            None
        }
    }
}
