//! Language-extensible code-structure extraction contract and registry.
//!
//! Every supported language implements [`StructureExtractor`] and emits the same
//! [`StructureEntity`] and [`StructureRelation`] vocabulary. Adding a new language
//! requires only implementing the trait and registering it in [`StructureRegistry`] — no
//! new CLI flags, schema variants, or Python bindings.
//!
//! Built-in pure-Rust extractors are gated behind the `structure` build feature so minimal
//! `fdu-core` embedders pay zero dependency cost while still retaining the trait,
//! registry, and metadata-only graph export.

use std::fmt;
use std::path::Path;

#[cfg(feature = "structure")]
mod structure_c_cpp;
mod structure_c_header;
mod structure_c_lex;
#[cfg(feature = "structure")]
mod structure_js_ts;
#[cfg(feature = "structure")]
mod structure_lean;
#[cfg(feature = "structure")]
mod structure_preflight;
#[cfg(feature = "structure")]
mod structure_python;
#[cfg(feature = "structure")]
mod structure_rust;

pub(crate) use structure_c_header::classify_c_or_cpp_header;
#[cfg(feature = "structure")]
pub(crate) use structure_preflight::check_recursion_preflight;

/// Source language or dialect recognized by the code-structure layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum StructureLanguage {
    /// Python (`.py`, `.pyi`).
    Python,
    /// JavaScript (`.js`, `.mjs`, `.cjs`).
    JavaScript,
    /// JavaScript with JSX (`.jsx`).
    Jsx,
    /// TypeScript (`.ts`, `.mts`, `.cts`).
    TypeScript,
    /// TypeScript with JSX (`.tsx`).
    Tsx,
    /// Rust (`.rs`).
    Rust,
    /// Lean 4 (`.lean`, `.hlean`).
    Lean,
    /// C (`.c`, and `.h` headers classified as C).
    C,
    /// C++ (`.cc`, `.cpp`, `.cxx`, `.hh`, `.hpp`, `.hxx`, `.ipp`, `.tpp`, `.ixx`, `.cppm`, `.c++`, `.h++`, and `.h` headers classified as C++).
    Cpp,
}

impl StructureLanguage {
    /// All known language/dialect variants in canonical order.
    pub const ALL: &'static [Self] = &[
        Self::Python,
        Self::JavaScript,
        Self::Jsx,
        Self::TypeScript,
        Self::Tsx,
        Self::Rust,
        Self::Lean,
        Self::C,
        Self::Cpp,
    ];

    /// Canonical lowercase identifier used in wire output and CLI options.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::JavaScript => "javascript",
            Self::Jsx => "jsx",
            Self::TypeScript => "typescript",
            Self::Tsx => "tsx",
            Self::Rust => "rust",
            Self::Lean => "lean",
            Self::C => "c",
            Self::Cpp => "cpp",
        }
    }

    /// Parse a canonical name or common alias (`py`, `js`, `ts`, `rs`, `lean4`, `c++`, `cxx`, `cc`, `hpp`).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "python" | "py" => Some(Self::Python),
            "javascript" | "js" => Some(Self::JavaScript),
            "jsx" => Some(Self::Jsx),
            "typescript" | "ts" => Some(Self::TypeScript),
            "tsx" => Some(Self::Tsx),
            "rust" | "rs" => Some(Self::Rust),
            "lean" | "lean4" => Some(Self::Lean),
            "c" => Some(Self::C),
            "cpp" | "c++" | "cxx" | "cc" | "hpp" => Some(Self::Cpp),
            _ => None,
        }
    }

    /// True when `path` is a `.h` header whose dialect (C or C++) depends on source contents.
    pub(crate) fn is_ambiguous_c_header(path: &Path) -> bool {
        path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("h"))
    }

    /// Infer the structure dialect from the file extension alone without allocating or
    /// consulting the type registry. Returns `None` for extensionless or unrecognized paths.
    pub(crate) fn from_path_extension(path: &Path) -> Option<Self> {
        let ext = path.extension().and_then(|e| e.to_str())?;
        if ext.len() > 5 {
            return None;
        }
        if ext.eq_ignore_ascii_case("rs") {
            Some(Self::Rust)
        } else if ext.eq_ignore_ascii_case("py") || ext.eq_ignore_ascii_case("pyi") {
            Some(Self::Python)
        } else if ext.eq_ignore_ascii_case("js")
            || ext.eq_ignore_ascii_case("mjs")
            || ext.eq_ignore_ascii_case("cjs")
        {
            Some(Self::JavaScript)
        } else if ext.eq_ignore_ascii_case("jsx") {
            Some(Self::Jsx)
        } else if ext.eq_ignore_ascii_case("ts")
            || ext.eq_ignore_ascii_case("mts")
            || ext.eq_ignore_ascii_case("cts")
        {
            Some(Self::TypeScript)
        } else if ext.eq_ignore_ascii_case("tsx") {
            Some(Self::Tsx)
        } else if ext.eq_ignore_ascii_case("lean") || ext.eq_ignore_ascii_case("hlean") {
            Some(Self::Lean)
        } else if ext.eq_ignore_ascii_case("c") || ext.eq_ignore_ascii_case("h") {
            // Match `.c`/`.h` ASCII case-insensitively (aligning with `file-types.toml` so
            // case-insensitive macOS/Windows and case-sensitive Linux classify paths identically;
            // legacy Unix uppercase `.C` C++ files are intentionally not split from `.c`).
            Some(Self::C)
        } else if ext.eq_ignore_ascii_case("cc")
            || ext.eq_ignore_ascii_case("cpp")
            || ext.eq_ignore_ascii_case("cxx")
            || ext.eq_ignore_ascii_case("hh")
            || ext.eq_ignore_ascii_case("hpp")
            || ext.eq_ignore_ascii_case("hxx")
            || ext.eq_ignore_ascii_case("ipp")
            || ext.eq_ignore_ascii_case("tpp")
            || ext.eq_ignore_ascii_case("ixx")
            || ext.eq_ignore_ascii_case("cppm")
            || ext.eq_ignore_ascii_case("c++")
            || ext.eq_ignore_ascii_case("h++")
        {
            Some(Self::Cpp)
        } else {
            None
        }
    }

    /// Infer the structure dialect from a file path and its classified `file_type`.
    ///
    /// Uses the final extension first so dialect distinctions (`.jsx` vs `.js`, `.tsx` vs
    /// `.ts`, `.pyi` vs `.py`) are preserved faithfully, falling back to `file_type` for
    /// extensionless files such as shebang scripts.
    ///
    /// By extension alone, `.h` maps to [`StructureLanguage::C`]; prepared graph export
    /// (`PreparedCapture::write_graph`) disambiguates `.h` between [`StructureLanguage::C`]
    /// and [`StructureLanguage::Cpp`] from verified source bytes instead.
    pub fn from_path_and_type(path: &Path, file_type: &str) -> Option<Self> {
        if let Some(lang) = Self::from_path_extension(path) {
            return Some(lang);
        }
        match file_type {
            "python" => Some(Self::Python),
            "javascript" => Some(Self::JavaScript),
            "typescript" => Some(Self::TypeScript),
            "rust" => Some(Self::Rust),
            "lean" => Some(Self::Lean),
            "c" => Some(Self::C),
            "cpp" => Some(Self::Cpp),
            _ => None,
        }
    }
}

impl fmt::Display for StructureLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Shared declaration vocabulary across all languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EntityKind {
    /// Module or namespace block (`mod`, `namespace`, TypeScript `module`).
    Namespace,
    /// Class declaration or named class expression.
    Class,
    /// Interface declaration (TypeScript `interface`).
    Interface,
    /// Trait or concept declaration (Rust `trait`, C++20 `concept`).
    Trait,
    /// Struct or Lean `structure` declaration.
    Struct,
    /// Enum or Lean `inductive` declaration.
    Enum,
    /// Union declaration (Rust, C, and C++ `union`).
    Union,
    /// Type alias declaration (`type`, `abbrev`, PEP 695 `type`).
    TypeAlias,
    /// Implementation block or Lean `instance`.
    Impl,
    /// Top-level or nested function, Lean `def`/`theorem`/`lemma`/`axiom`.
    Function,
    /// Method belonging to a class, trait, interface, or impl block.
    Method,
    /// Class constructor (`__init__`, `constructor`).
    Constructor,
    /// Field, property, or enum variant belonging to a type.
    Field,
    /// Module-level constant or static binding (`const`, `static`).
    Constant,
}

impl EntityKind {
    /// Canonical lowercase wire name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Namespace => "namespace",
            Self::Class => "class",
            Self::Interface => "interface",
            Self::Trait => "trait",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Union => "union",
            Self::TypeAlias => "type_alias",
            Self::Impl => "impl",
            Self::Function => "function",
            Self::Method => "method",
            Self::Constructor => "constructor",
            Self::Field => "field",
            Self::Constant => "constant",
        }
    }

    /// Corresponding Language Server Protocol `SymbolKind` integer.
    pub const fn lsp_symbol_kind(self) -> u16 {
        match self {
            Self::Namespace => 3,
            Self::Class => 5,
            Self::Method => 6,
            Self::Field => 8,
            Self::Constructor => 9,
            Self::Enum => 10,
            Self::Interface | Self::Trait => 11,
            Self::Function => 12,
            Self::Constant => 14,
            Self::Impl => 19,
            Self::Struct | Self::Union => 23,
            Self::TypeAlias => 26,
        }
    }
}

impl fmt::Display for EntityKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Source-declared relationship kind between a file/entity and a written target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RelationKind {
    /// Module or header import (`import`, `from ... import`, `use`, `#include`).
    Imports,
    /// Class, struct, or interface inheritance (`extends`, Python/C++ base classes).
    Inherits,
    /// Trait or interface implementation (`implements`, `impl Trait for Type`).
    Implements,
    /// Written type reference (aliases, heritage, annotations).
    TypeRef,
}

impl RelationKind {
    /// Canonical lowercase wire name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Imports => "imports",
            Self::Inherits => "inherits",
            Self::Implements => "implements",
            Self::TypeRef => "type_ref",
        }
    }
}

impl fmt::Display for RelationKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Half-open 0-based byte range `[start, end)` in original source bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ByteSpan {
    /// Inclusive starting byte offset.
    pub start: usize,
    /// Exclusive ending byte offset.
    pub end: usize,
}

impl ByteSpan {
    /// Construct a byte span, clamping `end >= start`.
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end: if end < start { start } else { end } }
    }
}

/// Inclusive 1-based line range `[start, end]` in original source lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineSpan {
    /// 1-based starting line number.
    pub start: u32,
    /// 1-based inclusive ending line number.
    pub end: u32,
}

impl LineSpan {
    /// Construct a 1-based inclusive line span, clamping `end >= start >= 1`.
    pub const fn new(start: u32, end: u32) -> Self {
        let s = if start == 0 { 1 } else { start };
        let e = if end < s { s } else { end };
        Self { start: s, end: e }
    }
}

/// One named declaration extracted from a single source file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StructureEntity {
    /// Declaration kind in the shared vocabulary.
    pub kind: EntityKind,
    /// Authored declaration name as written.
    pub name: String,
    /// Optional 0-based index of the enclosing lexical parent entity in the same file.
    /// `None` indicates a direct child of the file node.
    pub parent: Option<usize>,
    /// Full declaration byte span in original source bytes.
    pub byte_span: ByteSpan,
    /// Name identifier byte span in original source bytes.
    pub name_span: ByteSpan,
    /// 1-based inclusive line span of the declaration.
    pub line_span: LineSpan,
    /// Sorted or source-ordered modifier keywords (e.g. `"async"`, `"pub"`, `"export"`).
    pub modifiers: Vec<String>,
}

impl StructureEntity {
    /// Create a new declaration entity.
    pub fn new(
        kind: EntityKind,
        name: impl Into<String>,
        parent: Option<usize>,
        byte_span: ByteSpan,
        name_span: ByteSpan,
        line_span: LineSpan,
        modifiers: Vec<String>,
    ) -> Self {
        Self { kind, name: name.into(), parent, byte_span, name_span, line_span, modifiers }
    }
}

/// One source-declared relationship emitted from a file or entity.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StructureRelation {
    /// Relationship kind.
    pub kind: RelationKind,
    /// Enclosing entity index in the same file, or `None` for a file-level relation.
    pub source: Option<usize>,
    /// Written target specifier or symbol text.
    pub target: String,
    /// Source byte span of the clause or specifier.
    pub byte_span: ByteSpan,
}

impl StructureRelation {
    /// Create a new relationship record.
    pub fn new(
        kind: RelationKind,
        source: Option<usize>,
        target: impl Into<String>,
        byte_span: ByteSpan,
    ) -> Self {
        Self { kind, source, target: target.into(), byte_span }
    }
}

/// Complete extracted structure of one admitted source file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FileStructure {
    /// Dialect used to parse the file.
    pub language: StructureLanguage,
    /// Ordered declarations in the file.
    pub entities: Vec<StructureEntity>,
    /// Ordered written relationships in the file.
    pub relations: Vec<StructureRelation>,
}

impl FileStructure {
    /// Create a file structure record.
    pub fn new(
        language: StructureLanguage,
        entities: Vec<StructureEntity>,
        relations: Vec<StructureRelation>,
    ) -> Self {
        Self { language, entities, relations }
    }
}

/// Protective admission limits for structure extraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExtractionLimits {
    /// Maximum source file size in bytes (default: 4 MiB).
    pub max_file_bytes: usize,
    /// Maximum entities admitted from a single file (default: 10,000).
    pub max_entities_per_file: usize,
    /// Maximum relations admitted from a single file (default: 10,000).
    pub max_relations_per_file: usize,
    /// Maximum candidate source files attempted in one export (default: 100,000).
    ///
    /// Counts candidate read attempts, including ambiguous `.h` headers read for C-versus-C++
    /// dialect classification that are subsequently marked `inapplicable` under a single-dialect
    /// filter.
    pub max_total_files: usize,
    /// Maximum cumulative entities across one export (default: 2,000,000).
    pub max_total_entities: usize,
    /// Maximum cumulative relations across one export (default: 2,000,000).
    pub max_total_relations: usize,
}

impl Default for ExtractionLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 4 * 1024 * 1024,
            max_entities_per_file: 10_000,
            max_relations_per_file: 10_000,
            max_total_files: 100_000,
            max_total_entities: 2_000_000,
            max_total_relations: 2_000_000,
        }
    }
}

impl ExtractionLimits {
    /// Override the maximum source file size in bytes.
    #[must_use]
    pub const fn with_max_file_bytes(mut self, max_file_bytes: usize) -> Self {
        self.max_file_bytes = max_file_bytes;
        self
    }

    /// Override per-file entity and relation limits.
    #[must_use]
    pub const fn with_per_file_limits(
        mut self,
        max_entities_per_file: usize,
        max_relations_per_file: usize,
    ) -> Self {
        self.max_entities_per_file = max_entities_per_file;
        self.max_relations_per_file = max_relations_per_file;
        self
    }

    /// Override cumulative export limits.
    #[must_use]
    pub const fn with_total_limits(
        mut self,
        max_total_files: usize,
        max_total_entities: usize,
        max_total_relations: usize,
    ) -> Self {
        self.max_total_files = max_total_files;
        self.max_total_entities = max_total_entities;
        self.max_total_relations = max_total_relations;
        self
    }
}

/// Typed outcome of attempting structure extraction on one retained file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileOutcome {
    /// File was parsed and admitted within limits.
    Admitted(FileStructure),
    /// File type or dialect is outside the requested language set.
    Inapplicable,
    /// File uses an unsupported encoding or construct (for example, non-UTF-8).
    Unsupported(String),
    /// File exceeded a configured admission limit (`max_file_bytes`, entity/relation cap).
    Capped(String),
    /// Source could not be parsed cleanly.
    ParseError(String),
    /// Verified source read failed (disappeared, permission denied, changed mid-read).
    IoError(String),
}

/// Language-agnostic interface implemented by every code-structure extractor.
pub trait StructureExtractor: Send + Sync {
    /// Stable producer identifier recorded in the graph header (e.g. `"oxc-js-ts"`).
    fn id(&self) -> &'static str;

    /// Monotonic producer schema/logic version.
    fn version(&self) -> u16;

    /// Languages and dialects handled by this extractor.
    fn languages(&self) -> &'static [StructureLanguage];

    /// Extract declarations and written relationships from verified source bytes.
    fn extract(
        &self,
        language: StructureLanguage,
        source: &[u8],
        limits: &ExtractionLimits,
    ) -> FileOutcome;
}

/// Identifies built-in extractors that can reuse worker-local parser state (a long-lived
/// 8 MiB Rust parser thread or a resettable `oxc` arena) while still honoring any custom
/// extractor registered later for the same language.
#[cfg(feature = "structure")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuiltinExtractor {
    Rust,
    JsTs,
}

#[cfg(feature = "structure")]
pub(crate) use structure_js_ts::JsTsWorker;
#[cfg(feature = "structure")]
pub(crate) use structure_rust::RustParserWorker;

/// Registry mapping [`StructureLanguage`] values to their active [`StructureExtractor`].
#[derive(Default)]
pub struct StructureRegistry {
    extractors: Vec<Box<dyn StructureExtractor>>,
    #[cfg(feature = "structure")]
    builtin_kinds: Vec<Option<BuiltinExtractor>>,
}

#[allow(clippy::missing_fields_in_debug)] // builtin_kinds mirrors extractors for fast dispatch
impl fmt::Debug for StructureRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids: Vec<&str> = self.extractors.iter().map(|e| e.id()).collect();
        f.debug_struct("StructureRegistry").field("extractors", &ids).finish()
    }
}

impl StructureRegistry {
    /// Create an empty registry with no extractors.
    pub fn new() -> Self {
        Self {
            extractors: Vec::new(),
            #[cfg(feature = "structure")]
            builtin_kinds: Vec::new(),
        }
    }

    /// Create a registry populated with all compiled-in extractors.
    ///
    /// With the `structure` build feature enabled, registers Python, JavaScript/JSX,
    /// TypeScript/TSX, Rust, Lean 4, C, and C++ extractors. Without it, returns an empty
    /// registry.
    pub fn builtin() -> Self {
        #[cfg_attr(not(feature = "structure"), allow(unused_mut))]
        let mut registry = Self::new();
        #[cfg(feature = "structure")]
        {
            registry.register_internal(Box::new(structure_python::PythonExtractor), None);
            registry.register_internal(
                Box::new(structure_js_ts::JsTsExtractor),
                Some(BuiltinExtractor::JsTs),
            );
            registry.register_internal(
                Box::new(structure_rust::RustExtractor),
                Some(BuiltinExtractor::Rust),
            );
            registry.register_internal(Box::new(structure_lean::LeanExtractor), None);
            registry.register_internal(Box::new(structure_c_cpp::CCppExtractor), None);
        }
        registry
    }

    #[cfg(feature = "structure")]
    fn register_internal(
        &mut self,
        extractor: Box<dyn StructureExtractor>,
        builtin: Option<BuiltinExtractor>,
    ) {
        self.extractors.push(extractor);
        self.builtin_kinds.push(builtin);
    }

    /// Register a structure extractor. Later registrations override earlier ones for
    /// overlapping languages.
    pub fn register(&mut self, extractor: Box<dyn StructureExtractor>) {
        self.extractors.push(extractor);
        #[cfg(feature = "structure")]
        self.builtin_kinds.push(None);
    }

    /// Look up the extractor registered for `language`.
    pub fn extractor_for(&self, language: StructureLanguage) -> Option<&dyn StructureExtractor> {
        self.extractors
            .iter()
            .rev()
            .find(|ext| ext.languages().contains(&language))
            .map(AsRef::as_ref)
    }

    /// Look up both the active extractor and whether it is a built-in extractor that can
    /// reuse worker-local parser state. Any custom override registered later returns `None`.
    #[cfg(feature = "structure")]
    pub(crate) fn extractor_with_builtin_for(
        &self,
        language: StructureLanguage,
    ) -> Option<(&dyn StructureExtractor, Option<BuiltinExtractor>)> {
        self.extractors
            .iter()
            .zip(self.builtin_kinds.iter().copied())
            .rev()
            .find(|(ext, _)| ext.languages().contains(&language))
            .map(|(ext, kind)| (ext.as_ref(), kind))
    }

    /// Return all unique languages supported by registered extractors in canonical order.
    pub fn supported_languages(&self) -> Vec<StructureLanguage> {
        StructureLanguage::ALL
            .iter()
            .copied()
            .filter(|lang| self.extractor_for(*lang).is_some())
            .collect()
    }

    /// Return all registered extractors.
    pub fn extractors(&self) -> &[Box<dyn StructureExtractor>] {
        &self.extractors
    }
}

/// Fast byte-offset to 1-based line-number index shared by all extractors.
#[derive(Clone, Debug)]
pub struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    /// Build a line index over raw source bytes (handles LF, CRLF, and lone CR).
    pub fn new(source: &[u8]) -> Self {
        let mut line_starts = Vec::with_capacity((source.len() / 32).max(16));
        line_starts.push(0);
        let mut offset = 0usize;
        while let Some(rel) = crate::content::find_line_break(&source[offset..]) {
            let pos = offset + rel;
            if source[pos] == b'\r' && source.get(pos + 1) == Some(&b'\n') {
                offset = pos + 2;
            } else {
                offset = pos + 1;
            }
            line_starts.push(offset);
        }
        Self { line_starts }
    }

    /// Return the 1-based line number containing `byte_offset`.
    pub fn line_of(&self, byte_offset: usize) -> u32 {
        let idx = self.line_starts.partition_point(|&start| start <= byte_offset);
        u32::try_from(idx.max(1)).unwrap_or(u32::MAX)
    }

    /// Convert a half-open byte span into a 1-based inclusive [`LineSpan`].
    pub fn line_span(&self, span: ByteSpan) -> LineSpan {
        let start = self.line_of(span.start);
        let end_offset = if span.end > span.start { span.end - 1 } else { span.start };
        let end = self.line_of(end_offset);
        LineSpan::new(start, end)
    }
}

/// Validate source bytes as UTF-8 for parsers that require UTF-8 text.
pub fn decode_utf8(source: &[u8]) -> Result<&str, FileOutcome> {
    std::str::from_utf8(source).map_err(|err| {
        FileOutcome::Unsupported(format!("non-UTF-8 source at byte {}", err.valid_up_to()))
    })
}

/// Upper bound on cumulative expanded relation target bytes admitted from one file.
///
/// Prevents multiplicative expansion (for example, deeply nested Rust `use` groups or
/// long Python `from ... import ...` prefixes) from allocating unbounded memory even when
/// the file itself is within `max_file_bytes` and `max_relations_per_file`.
#[cfg(feature = "structure")]
pub(crate) const MAX_FILE_RELATION_TARGET_BYTES: usize = 4 * 1024 * 1024;

/// Enforce per-file entity and relation limits uniformly across extractors.
pub fn enforce_per_file_limits(
    entities: &[StructureEntity],
    relations: &[StructureRelation],
    limits: &ExtractionLimits,
) -> Result<(), FileOutcome> {
    if entities.len() > limits.max_entities_per_file {
        return Err(FileOutcome::Capped(format!(
            "file has {} entities, exceeding max_entities_per_file ({})",
            entities.len(),
            limits.max_entities_per_file
        )));
    }
    if relations.len() > limits.max_relations_per_file {
        return Err(FileOutcome::Capped(format!(
            "file has {} relations, exceeding max_relations_per_file ({})",
            relations.len(),
            limits.max_relations_per_file
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_index_handles_lf_crlf_and_cr() {
        let src = b"a\nb\r\nc\rd";
        let idx = LineIndex::new(src);
        assert_eq!(idx.line_of(0), 1); // 'a'
        assert_eq!(idx.line_of(2), 2); // 'b'
        assert_eq!(idx.line_of(5), 3); // 'c'
        assert_eq!(idx.line_of(7), 4); // 'd'
        assert_eq!(idx.line_span(ByteSpan::new(0, 2)), LineSpan::new(1, 1));
        assert_eq!(idx.line_span(ByteSpan::new(0, 3)), LineSpan::new(1, 2));
    }

    #[test]
    fn language_inference_preserves_dialects() {
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("a.tsx"), "typescript"),
            Some(StructureLanguage::Tsx)
        );
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("a.jsx"), "javascript"),
            Some(StructureLanguage::Jsx)
        );
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("a.pyi"), "python"),
            Some(StructureLanguage::Python)
        );
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("a.rs"), "rust"),
            Some(StructureLanguage::Rust)
        );
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("Main.lean"), "lean"),
            Some(StructureLanguage::Lean)
        );
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("kernel.c"), "c"),
            Some(StructureLanguage::C)
        );
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("widget.hpp"), "cpp"),
            Some(StructureLanguage::Cpp)
        );
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("mod.cppm"), "unknown"),
            Some(StructureLanguage::Cpp)
        );
        assert_eq!(StructureLanguage::from_name("c++"), Some(StructureLanguage::Cpp));
        assert_eq!(StructureLanguage::from_name("cxx"), Some(StructureLanguage::Cpp));
        assert_eq!(StructureLanguage::from_name("c"), Some(StructureLanguage::C));
        assert_eq!(
            StructureLanguage::from_path_and_type(Path::new("script"), "python"),
            Some(StructureLanguage::Python)
        );
    }

    #[test]
    fn builtin_registry_matches_feature_gate() {
        let reg = StructureRegistry::builtin();
        #[cfg(feature = "structure")]
        {
            assert_eq!(reg.supported_languages(), StructureLanguage::ALL);
        }
        #[cfg(not(feature = "structure"))]
        {
            assert_eq!(reg.supported_languages(), [] as [StructureLanguage; 0]);
        }
    }
}
