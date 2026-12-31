//! Language-extensible code-structure graph export over a prepared capture.

use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::SystemTime;

use super::graph_export::{
    EntryKeyCache, MetricsCoverageAccumulator, V2FileFields, V2HeaderProjection, emit_entry,
    emit_entry_v2, write_header,
};
use super::graph_structure_cache::{
    CachedStructureOutcome, StructureCacheStore, StructurePerFilePolicy, StructureRecordKey,
};
use super::graph_writer::{GraphSchemaVersion, GraphWriter, Record};
use super::{GraphEncoding, GraphWriteStatus, InventoryEntry};
use crate::Attrs;
use crate::classify::TypeRegistry;
use crate::content::{
    AnalysisCandidate, AnalysisSet, CoverageReason, VerifiedSourceRefusal,
    read_verified_source_into, verify_source_identity,
};
use crate::emit::{Event, Scalar, Shape, Sink};
use crate::index::EntryId;
use crate::query::{CompiledFilter, Filter, FilterEvaluationMode, IgnoredEntries, NameIdentity};
use crate::report_format::{emit_bool_field, emit_str_field, emit_u64_field};
#[cfg(feature = "structure")]
use crate::structure::{BuiltinExtractor, JsTsWorker, RustParserWorker};
use crate::structure::{
    ByteSpan, ExtractionLimits, FileOutcome, FileStructure, RelationKind, StructureEntity,
    StructureExtractor, StructureLanguage, StructureRegistry, enforce_per_file_limits,
};
use crate::{CachePolicy, EntryKind, Fingerprint, PreparedCapture};

/// Upper bound on cumulative buffered edge target bytes held in memory during one export.
const MAX_TOTAL_EDGE_BYTES: usize = 64 * 1024 * 1024;

/// Maximum per-worker source buffer capacity retained across files.
const MAX_RETAINED_SOURCE_BUFFER_BYTES: usize = 256 * 1024;

/// Upper bound on buffered metadata entries within one parallel extraction window.
const MAX_WINDOW_METADATA_ITEMS: usize = 1024;

/// Most source files one parallel extraction window holds between dispatch and writing.
///
/// The window is the look-ahead that keeps workers busy while the file it must write next is
/// still being parsed. Small files cost it almost nothing, so this count only caps queue
/// bookkeeping; [`MAX_WINDOW_SOURCE_BYTES`] is the bound on what the window holds.
const MAX_WINDOW_FILES: usize = 128;

/// Most source bytes the files of one parallel extraction window may have between them.
///
/// Every file in the window is queued, being parsed, or holding its finished declarations
/// until the files before it are written, and those declarations grow with the source. A file
/// larger than this still enters an empty window, so any file the limits admit is extracted.
const MAX_WINDOW_SOURCE_BYTES: usize = 4 * 1024 * 1024;

/// Source bytes each extraction worker beyond the first adds to what the workers together
/// may have parsed at their largest, beyond the largest file any one of them has parsed.
///
/// Parsing a file takes memory in proportion to its size: for Rust about fifty times the
/// source, for the token tree and the syntax tree. Workers parsing large files at once hold
/// all of that together, and glibc keeps a thread's peak after its tree is freed: each thread
/// allocates from its own arena, which does not give freed memory back. So the workers keep
/// about the sum of the largest files each has parsed, where a serial extraction keeps only
/// its largest. See [`may_parse`].
///
/// The allowance is the smallest that still lets four and eight workers keep the speed they
/// have unbounded on this repository's source, where a few files hold a quarter of the bytes:
/// with less, every file over it waits for the one worker that may parse it. It, the file
/// count, and the byte window were measured on a virtualized four-processor Linux host with
/// glibc (`exp-252`, `exp-257`) and verified on M1 Pro macOS (`exp-260`, `exp-261`);
/// Windows inherits them unmeasured.
const PARSE_ALLOWANCE_PER_EXTRA_WORKER: usize = 256 * 1024;

/// Stack of one extraction worker.
///
/// The JS/TS, Python, and Lean parsers recurse on the worker's own stack, and the lexical
/// preflight admits nesting sized for the 8 MiB main thread they ran on before extraction
/// was parallel. Rust's 2 MiB default overflows on nesting the preflight admits, and a
/// stack overflow aborts the process: no panic guard can report it.
const EXTRACTION_WORKER_STACK_BYTES: usize = 8 * 1024 * 1024;

/// Configuration for [`PreparedCapture::write_graph`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GraphExportOptions {
    /// When true, extract declarations and source-declared relationships for supported
    /// languages; when false, emit metadata (directories and files) only.
    pub include_structure: bool,
    /// When true, emit per-file content metrics, classification, detected dialect, and
    /// extraction disposition on `fdu.graph/2` file nodes from the capture's content tier.
    pub include_metrics: bool,
    /// Optional explicit language/dialect filter. `None` enables every language in the
    /// active [`StructureRegistry`].
    pub languages: Option<Vec<StructureLanguage>>,
    /// Protective per-file and cumulative limits.
    pub limits: ExtractionLimits,
    /// Optional narrow-only export filter evaluated alongside the capture's bound filter.
    pub filter: Option<Filter>,
    /// Optional explicit wire schema revision; `None` auto-negotiates `fdu.graph/1` for
    /// unfiltered metadata/structure exports and `fdu.graph/2` for filtered or
    /// metric-enriched exports.
    pub schema_version: Option<GraphSchemaVersion>,
    /// When true (and the capture has a configured cache policy other than `Off`), read and
    /// update per-root `ContentUnit::Structure` sidecars (`<key>.structure.analysis.bin`)
    /// for cacheable extractors with verified-read checks on hits. Defaults to `false`.
    pub use_structure_cache: bool,
}

impl Default for GraphExportOptions {
    fn default() -> Self {
        Self::structure()
    }
}

impl GraphExportOptions {
    /// Export directory/file metadata plus code structure for all registered languages.
    pub fn structure() -> Self {
        Self {
            include_structure: true,
            include_metrics: false,
            languages: None,
            limits: ExtractionLimits::default(),
            filter: None,
            schema_version: None,
            use_structure_cache: false,
        }
    }

    /// Export retained directory and file metadata only, reading no file contents.
    pub fn metadata() -> Self {
        Self {
            include_structure: false,
            include_metrics: false,
            languages: None,
            limits: ExtractionLimits::default(),
            filter: None,
            schema_version: None,
            use_structure_cache: false,
        }
    }

    /// Restrict structure extraction to the specified languages/dialects.
    #[must_use]
    pub fn with_languages(mut self, languages: Vec<StructureLanguage>) -> Self {
        self.languages = Some(languages);
        self
    }

    /// Override protective extraction limits.
    #[must_use]
    pub const fn with_limits(mut self, limits: ExtractionLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Enable or disable single-pass per-file content metrics on `fdu.graph/2` file nodes.
    #[must_use]
    pub const fn with_metrics(mut self, include_metrics: bool) -> Self {
        self.include_metrics = include_metrics;
        self
    }

    /// Attach a narrow-only export [`Filter`] (automatically negotiates `fdu.graph/2`).
    #[must_use]
    pub fn with_filter(mut self, filter: Filter) -> Self {
        self.filter = Some(filter);
        self
    }

    /// Explicitly require a wire schema revision (`fdu.graph/1` or `fdu.graph/2`).
    #[must_use]
    pub const fn with_schema_version(mut self, version: GraphSchemaVersion) -> Self {
        self.schema_version = Some(version);
        self
    }

    /// Opt in to reading and persisting per-root `ContentUnit::Structure` sidecars.
    #[must_use]
    pub const fn with_structure_cache(mut self, enabled: bool) -> Self {
        self.use_structure_cache = enabled;
        self
    }

    /// Validate options against an active [`StructureRegistry`] before streaming.
    ///
    /// Rejects structure options attached to metadata-only exports, empty language
    /// filters, requests for languages without a registered extractor, invalid filter
    /// predicates, and explicit `fdu.graph/1` combined with filters or metrics so Rust,
    /// CLI, and Python callers enforce one contract.
    ///
    /// # Errors
    /// Returns a human-readable message describing the option refusal.
    pub fn validate(&self, registry: &StructureRegistry) -> Result<(), String> {
        if let Some(filter) = &self.filter {
            filter.validate().map_err(|e| e.to_string())?;
        }
        if self.schema_version == Some(GraphSchemaVersion::V1)
            && (self.filter.is_some() || self.include_metrics)
        {
            return Err("fdu.graph/1 does not support filtered or metric-enriched exports; \
                 omit schema_version or select fdu.graph/2"
                .to_owned());
        }
        if !self.include_structure {
            if self.languages.is_some()
                || self.limits != ExtractionLimits::default()
                || self.use_structure_cache
            {
                return Err(
                    "languages, limits, and structure cache cannot be set when include_structure is false"
                        .to_owned(),
                );
            }
            return Ok(());
        }
        let supported = registry.supported_languages();
        if supported.is_empty() {
            return Err(
                "structure extraction requires a registry with at least one registered extractor \
                 (enable the 'structure' build feature or use metadata-only export)"
                    .to_owned(),
            );
        }
        if let Some(langs) = &self.languages {
            if langs.is_empty() {
                return Err("languages filter must not be empty".to_owned());
            }
            for lang in langs {
                if !supported.contains(lang) {
                    let available: Vec<&str> = supported.iter().map(|l| l.as_str()).collect();
                    return Err(format!(
                        "language '{lang}' is not supported by the active registry; available: {}",
                        available.join(", ")
                    ));
                }
            }
        }
        Ok(())
    }

    /// Validate options against both `registry` and a specific [`PreparedCapture`],
    /// enforcing narrow-only export filter rules and content analysis availability for
    /// `include_metrics`.
    ///
    /// # Errors
    /// Returns a human-readable message describing the refusal.
    pub fn validate_for_capture(
        &self,
        capture: &PreparedCapture,
        registry: &StructureRegistry,
    ) -> Result<(), String> {
        resolve_capture_export(capture, self, registry).map(|_| ())
    }
}

/// Summary of structure extraction outcomes across one graph export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StructureCoverage {
    /// Selected directories directly admitted by the active filter.
    pub selected_dirs: u64,
    /// Structural-context ancestor directories emitted solely for parent-chain integrity.
    pub structural_context_dirs: u64,
    /// Selected regular files admitted by the active filter.
    pub selected_files: u64,
    /// Files parsed and admitted within limits.
    pub admitted_files: u64,
    /// Files outside the requested/supported language set.
    pub inapplicable_files: u64,
    /// Files with unsupported encoding or constructs.
    pub unsupported_files: u64,
    /// Files skipped because a per-file or cumulative limit was exceeded.
    pub capped_files: u64,
    /// Files that failed syntax parsing.
    pub parse_error_files: u64,
    /// Files whose verified source read failed.
    pub io_error_files: u64,
    /// Total declaration entity nodes emitted.
    pub entities: u64,
    /// Total source-declared relationship edges emitted.
    pub relations: u64,
}

impl StructureCoverage {
    /// True when every applicable file was admitted without errors, caps, or refusals.
    pub const fn is_complete(self) -> bool {
        self.unsupported_files == 0
            && self.capped_files == 0
            && self.parse_error_files == 0
            && self.io_error_files == 0
    }
}

/// Combined status and structure coverage returned by [`PreparedCapture::write_graph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GraphExportReport {
    /// Wire schema revision emitted (`fdu.graph/1` or `fdu.graph/2`).
    pub schema: GraphSchemaVersion,
    /// Wire completeness status matching the terminal summary.
    pub status: GraphWriteStatus,
    /// Detailed per-file structure extraction counts.
    pub coverage: StructureCoverage,
}

pub(super) struct StructureProjection<'a> {
    languages: Vec<StructureLanguage>,
    producers: Vec<(&'a dyn StructureExtractor, Vec<StructureLanguage>)>,
    limits: ExtractionLimits,
}

impl StructureProjection<'_> {
    pub(super) fn emit_producers(&self, sink: &mut impl Sink) {
        for (producer, langs) in &self.producers {
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(sink, "id", producer.id());
            emit_u64_field(sink, "version", u64::from(producer.version()));
            sink.event(Event::Key("languages"));
            sink.event(Event::BeginSeq(Shape::Inline));
            for lang in langs {
                sink.event(Event::Scalar(Scalar::Str(lang.as_str())));
            }
            sink.event(Event::EndSeq);
            sink.event(Event::EndMap);
        }
    }

    pub(super) fn emit_scope(&self, sink: &mut impl Sink) {
        emit_str_field(sink, "offsets", "original-source-bytes");
        sink.event(Event::Key("languages"));
        sink.event(Event::BeginSeq(Shape::Inline));
        for lang in &self.languages {
            sink.event(Event::Scalar(Scalar::Str(lang.as_str())));
        }
        sink.event(Event::EndSeq);
        sink.event(Event::Key("limits"));
        sink.event(Event::BeginMap(Shape::Inline));
        emit_u64_field(sink, "max_file_bytes", self.limits.max_file_bytes as u64);
        emit_u64_field(sink, "max_entities_per_file", self.limits.max_entities_per_file as u64);
        emit_u64_field(sink, "max_relations_per_file", self.limits.max_relations_per_file as u64);
        emit_u64_field(sink, "max_total_files", self.limits.max_total_files as u64);
        emit_u64_field(sink, "max_total_entities", self.limits.max_total_entities as u64);
        emit_u64_field(sink, "max_total_relations", self.limits.max_total_relations as u64);
        sink.event(Event::EndMap);
    }
}

struct PendingEdge {
    kind: RelationKind,
    file_key: Arc<str>,
    source_entity: Option<usize>,
    target: String,
    language: StructureLanguage,
    byte_span: ByteSpan,
}

struct ResolvedExport {
    schema: GraphSchemaVersion,
    filtered: bool,
    capture_filter: Filter,
    compiled_filters: Vec<CompiledFilter>,
    content_analysis: AnalysisSet,
}

fn validate_narrow_export_filter(
    capture_population: IgnoredEntries,
    capture_filter: &Filter,
    export_filter: &Filter,
    read_controls: bool,
) -> Result<(), String> {
    if export_filter.ignored != IgnoredEntries::Include && !read_controls {
        return Err(
            "export filter ignored mode requires .gitignore control observation (read_controls=true)"
                .to_owned(),
        );
    }
    if capture_population != IgnoredEntries::Include
        && export_filter.ignored != IgnoredEntries::Include
        && export_filter.ignored != capture_population
    {
        return Err(format!(
            "export filter ignored={} contradicts capture population={}",
            export_filter.ignored.label(),
            capture_population.label(),
        ));
    }
    if capture_filter.ignored != IgnoredEntries::Include
        && export_filter.ignored != IgnoredEntries::Include
        && export_filter.ignored != capture_filter.ignored
    {
        return Err(format!(
            "export filter ignored={} contradicts capture filter ignored={}",
            export_filter.ignored.label(),
            capture_filter.ignored.label(),
        ));
    }
    if let (Some(cap_sub), Some(exp_sub)) = (&capture_filter.subtree, &export_filter.subtree) {
        let cap_native = cap_sub.path.to_native_normalized().map_err(|e| e.to_string())?;
        let exp_native = exp_sub.path.to_native_normalized().map_err(|e| e.to_string())?;
        if !exp_native.starts_with(&cap_native) {
            return Err(format!(
                "export filter subtree '{}' cannot widen outside capture subtree '{}'",
                exp_native.display(),
                cap_native.display(),
            ));
        }
        if exp_native == cap_native && exp_sub.include_self && !cap_sub.include_self {
            return Err(
                "export filter subtree cannot widen include_self beyond capture subtree".to_owned()
            );
        }
    }
    if let (Some(cap_pfx), Some(exp_pfx)) =
        (&capture_filter.path_prefix, &export_filter.path_prefix)
        && !exp_pfx.as_str().starts_with(cap_pfx.as_str())
    {
        return Err(format!(
            "export filter path_prefix '{}' cannot widen outside capture path_prefix '{}'",
            exp_pfx.as_str(),
            cap_pfx.as_str(),
        ));
    }
    let cap_has_size = capture_filter.min_size.is_some() || capture_filter.max_size.is_some();
    let exp_has_size = export_filter.min_size.is_some() || export_filter.max_size.is_some();
    if cap_has_size && exp_has_size {
        if export_filter.size != capture_filter.size {
            return Err(format!(
                "export filter size metric '{}' contradicts capture filter size metric '{}'",
                export_filter.size.label(),
                capture_filter.size.label(),
            ));
        }
        if let (Some(cap_min), Some(exp_min)) = (capture_filter.min_size, export_filter.min_size)
            && exp_min < cap_min
        {
            return Err(format!(
                "export filter min_size ({exp_min}) cannot widen below capture min_size ({cap_min})"
            ));
        }
        if let (Some(cap_max), Some(exp_max)) = (capture_filter.max_size, export_filter.max_size)
            && exp_max > cap_max
        {
            return Err(format!(
                "export filter max_size ({exp_max}) cannot widen above capture max_size ({cap_max})"
            ));
        }
    }
    if !capture_filter.window.is_unbounded() && !export_filter.window.is_unbounded() {
        if export_filter.time != capture_filter.time {
            return Err(format!(
                "export filter time basis '{}' contradicts capture filter time basis '{}'",
                export_filter.time.label(),
                capture_filter.time.label(),
            ));
        }
        if let (Some(cap_since), Some(exp_since)) =
            (capture_filter.window.since, export_filter.window.since)
            && exp_since < cap_since
        {
            return Err(
                "export filter since cannot widen earlier than capture filter since".to_owned()
            );
        }
        if let (Some(cap_before), Some(exp_before)) =
            (capture_filter.window.before, export_filter.window.before)
            && exp_before > cap_before
        {
            return Err(
                "export filter before cannot widen later than capture filter before".to_owned()
            );
        }
    }
    if !capture_filter.kinds.is_empty()
        && !export_filter.kinds.is_empty()
        && export_filter.kinds.iter().any(|k| !capture_filter.kinds.contains(k))
    {
        return Err("export filter kinds cannot widen beyond capture filter kinds".to_owned());
    }
    Ok(())
}

fn resolve_capture_export(
    capture: &PreparedCapture,
    options: &GraphExportOptions,
    registry: &StructureRegistry,
) -> Result<ResolvedExport, String> {
    options.validate(registry)?;
    let req = capture.request().request();
    let content_analysis = req.basis.content;
    if options.include_metrics && !content_analysis.is_enabled() {
        return Err("include_metrics requires content analysis enabled on the prepared capture \
             (for example, analyze='code' or 'metrics')"
            .to_owned());
    }
    let read_controls = req.basis.scope.read_controls;
    let capture_population = req.basis.scope.population;
    let types = req.basis.scope.types.as_deref().unwrap_or_else(|| TypeRegistry::compiled());

    let mut capture_filter = req.query.selection.filter.clone();
    if capture_filter.ignored == IgnoredEntries::Include
        && capture_population != IgnoredEntries::Include
    {
        capture_filter.ignored = capture_population;
    }

    let capture_compiled = capture_filter
        .compile(FilterEvaluationMode::Report, read_controls, types, NameIdentity::Native)
        .map_err(|e| e.to_string())?;

    let mut compiled_filters = vec![capture_compiled];
    if let Some(export_filter) = &options.filter {
        validate_narrow_export_filter(
            capture_population,
            &capture_filter,
            export_filter,
            read_controls,
        )?;
        let export_compiled = export_filter
            .compile(FilterEvaluationMode::Report, read_controls, types, NameIdentity::Native)
            .map_err(|e| e.to_string())?;
        compiled_filters.push(export_compiled);
    }

    let filtered = !capture_filter.is_unfiltered()
        || capture_population != IgnoredEntries::Include
        || options.filter.as_ref().is_some_and(|f| !f.is_unfiltered());
    let requires_v2 = filtered || options.include_metrics;

    let schema = match options.schema_version {
        Some(GraphSchemaVersion::V1) if requires_v2 => {
            return Err("fdu.graph/1 cannot represent filtered or metric-enriched exports; \
                 omit schema_version or select fdu.graph/2"
                .to_owned());
        }
        Some(version) => version,
        None => {
            if requires_v2 {
                GraphSchemaVersion::V2
            } else {
                GraphSchemaVersion::V1
            }
        }
    };

    Ok(ResolvedExport { schema, filtered, capture_filter, compiled_filters, content_analysis })
}

impl PreparedCapture {
    /// Stream a graph export (`fdu.graph/1` when unfiltered without metrics, or negotiated
    /// `fdu.graph/2` when filtered or metric-enriched) using the compiled-in [`StructureRegistry`].
    ///
    /// When `options.include_structure` is true, extracts declarations and written
    /// relationships for every supported language (filtered by `options.languages` if set).
    /// When false, writes directory and file metadata (plus optional metrics on `fdu.graph/2`).
    pub fn write_graph(
        &self,
        options: &GraphExportOptions,
        encoding: GraphEncoding,
        output: &mut dyn Write,
    ) -> io::Result<GraphExportReport> {
        let registry = StructureRegistry::builtin();
        self.write_graph_with_registry(options, &registry, encoding, output)
    }

    /// Stream a graph export using a caller-supplied [`StructureRegistry`].
    ///
    /// # Errors
    /// Returns [`io::ErrorKind::InvalidInput`] if `options` fails
    /// [`GraphExportOptions::validate_for_capture`] against `self` and `registry`, or any
    /// I/O error from `output`.
    pub fn write_graph_with_registry(
        &self,
        options: &GraphExportOptions,
        registry: &StructureRegistry,
        encoding: GraphEncoding,
        output: &mut dyn Write,
    ) -> io::Result<GraphExportReport> {
        let resolved = resolve_capture_export(self, options, registry)
            .map_err(|msg| io::Error::new(io::ErrorKind::InvalidInput, msg))?;
        if resolved.schema == GraphSchemaVersion::V1 && !options.include_structure {
            let status = self.write_metadata_graph_with_status(encoding, output)?;
            return Ok(GraphExportReport {
                schema: GraphSchemaVersion::V1,
                status,
                coverage: StructureCoverage::default(),
            });
        }
        write_structure_capture_resolved(
            self,
            options,
            &resolved,
            registry,
            encoding,
            output,
            SystemTime::now(),
        )
    }

    /// Atomically create a new graph file using the compiled-in [`StructureRegistry`].
    pub fn create_graph_file(
        &self,
        options: &GraphExportOptions,
        encoding: GraphEncoding,
        path: &Path,
    ) -> io::Result<GraphExportReport> {
        let mut report = None;
        crate::snapshot::write_new_file_atomically(path, |output| {
            report = Some(self.write_graph(options, encoding, output)?);
            Ok(())
        })?;
        report.ok_or_else(|| io::Error::other("atomic graph write produced no report"))
    }
}

fn active_languages(
    options: &GraphExportOptions,
    registry: &StructureRegistry,
) -> Vec<StructureLanguage> {
    let supported: BTreeSet<StructureLanguage> =
        registry.supported_languages().into_iter().collect();
    match &options.languages {
        Some(filter) => {
            let requested: BTreeSet<StructureLanguage> = filter.iter().copied().collect();
            supported.intersection(&requested).copied().collect()
        }
        None => supported.into_iter().collect(),
    }
}

fn active_producers<'a>(
    languages: &[StructureLanguage],
    registry: &'a StructureRegistry,
) -> Vec<(&'a dyn StructureExtractor, Vec<StructureLanguage>)> {
    let mut producers: Vec<(&'a dyn StructureExtractor, Vec<StructureLanguage>)> = Vec::new();
    for &lang in languages {
        if let Some(ext) = registry.extractor_for(lang) {
            if let Some((_, langs)) = producers.iter_mut().find(|(p, _)| p.id() == ext.id()) {
                langs.push(lang);
            } else {
                producers.push((ext, vec![lang]));
            }
        }
    }
    producers
}

struct ExtractionTask<'a> {
    slot: usize,
    root_idx: usize,
    /// The file's size, as the parallel window and queue count it: zero when it exceeds
    /// `max_file_bytes` and is refused before it is read. The serial path does not use it.
    source_bytes: usize,
    types: &'a crate::classify::TypeRegistry,
    candidate: AnalysisCandidate,
    language: StructureLanguage,
}

type StructureCacheUpdate = (usize, StructureRecordKey, Fingerprint, CachedStructureOutcome);

enum WorkerResult {
    Done(usize, FileOutcome, Option<Box<StructureCacheUpdate>>),
    Panicked,
}

/// Unwind guard owned by a parallel worker while processing one task.
///
/// If a built-in or caller-supplied `StructureExtractor` panics, `Drop` signals `abort`
/// and pushes `WorkerResult::Panicked` onto the bounded result channel (which cannot block
/// because this in-flight task owns one reserved slot of [`MAX_WINDOW_FILES`]) so the
/// coordinator stops waiting immediately, closes the work queue, wakes idle sibling workers,
/// and allows `std::thread::scope` to propagate the panic without deadlocking.
struct WorkerPanicGuard<'a> {
    abort: &'a AtomicBool,
    tx: &'a mpsc::SyncSender<WorkerResult>,
    armed: bool,
}

impl Drop for WorkerPanicGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.abort.store(true, Ordering::Release);
            let _ = self.tx.send(WorkerResult::Panicked);
        }
    }
}

enum WindowAction {
    MetadataOnly,
    Inapplicable,
    Capped,
    IoError,
    Extracted { slot: usize, language: StructureLanguage, source_bytes: usize },
}

/// Extracted files dispatched to workers and not yet written, with their source bytes.
#[derive(Default)]
struct ExtractionWindow {
    files: usize,
    source_bytes: usize,
}

impl ExtractionWindow {
    /// Whether one more file of `source_bytes` fits: always into an empty window, otherwise
    /// within [`MAX_WINDOW_FILES`] and [`MAX_WINDOW_SOURCE_BYTES`].
    const fn admits(&self, source_bytes: usize) -> bool {
        self.files == 0
            || (self.files < MAX_WINDOW_FILES
                && self.source_bytes.saturating_add(source_bytes) <= MAX_WINDOW_SOURCE_BYTES)
    }
}

/// Extraction tasks waiting for a worker, shared by the coordinator and its workers.
struct ExtractionQueue<'a> {
    state: Mutex<QueueState<'a>>,
    ready: Condvar,
}

/// The waiting tasks and the largest source each worker has parsed.
struct QueueState<'a> {
    tasks: VecDeque<ExtractionTask<'a>>,
    largest_parsed: Vec<usize>,
    allowance: usize,
    closed: bool,
}

/// What the workers beyond the one that has parsed the most may keep between them.
const fn parse_allowance(workers: usize) -> usize {
    workers.saturating_sub(1).saturating_mul(PARSE_ALLOWANCE_PER_EXTRA_WORKER)
}

/// Whether `worker` may parse a file of `source_bytes`, given the largest source each worker
/// has parsed.
///
/// Any file no larger than one it has parsed already: its heap holds that much anyway. A
/// larger one only if, with this worker grown to it, the largest parses of all workers but
/// the one that has parsed the most still sum to at most `allowance`. Holding that sum after
/// every task bounds the parse memory the workers keep to what one worker alone keeps plus
/// the allowance. The worker that has parsed the most may parse any file, since growing it
/// moves none of that sum, so the oldest task always has a taker.
fn may_parse(
    largest_parsed: &[usize],
    allowance: usize,
    worker: usize,
    source_bytes: usize,
) -> bool {
    if source_bytes <= largest_parsed[worker] {
        return true;
    }
    let (mut total, mut largest) = (source_bytes, source_bytes);
    for (other, &parsed) in largest_parsed.iter().enumerate() {
        if other != worker {
            total = total.saturating_add(parsed);
            largest = largest.max(parsed);
        }
    }
    total - largest <= allowance
}

impl<'a> QueueState<'a> {
    fn may_take(&self, worker: usize, source_bytes: usize) -> bool {
        may_parse(&self.largest_parsed, self.allowance, worker, source_bytes)
    }

    /// Remove the oldest task `worker` may take, recording its size as parsed.
    fn take(&mut self, worker: usize) -> Option<ExtractionTask<'a>> {
        let index = self.tasks.iter().position(|task| self.may_take(worker, task.source_bytes))?;
        let task = self.tasks.remove(index)?;
        let parsed = &mut self.largest_parsed[worker];
        *parsed = (*parsed).max(task.source_bytes);
        Some(task)
    }
}

impl<'a> ExtractionQueue<'a> {
    fn new(workers: usize) -> Self {
        Self {
            state: Mutex::new(QueueState {
                tasks: VecDeque::new(),
                largest_parsed: vec![0; workers],
                allowance: parse_allowance(workers),
                closed: false,
            }),
            ready: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, QueueState<'a>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queue a task and wake every waiting worker.
    ///
    /// Waking one is not enough, even for a task any worker may take as it is queued: before
    /// the woken worker runs, others can grow on older tasks until it may no longer take this
    /// one, and it would go back to waiting with the wakeup spent. The worker that has parsed
    /// the most may take any task, so it waits only while the queue is empty; waking every
    /// worker always reaches it, and no task is left with every worker waiting. There are at
    /// most eight.
    fn push(&self, task: ExtractionTask<'a>) {
        self.lock().tasks.push_back(task);
        self.ready.notify_all();
    }

    /// The next task for `worker`, waiting for one; `None` once aborted, or once closed with
    /// nothing left this worker may take (the worker that has parsed the most takes the rest).
    fn next(&self, worker: usize, abort: &AtomicBool) -> Option<ExtractionTask<'a>> {
        let mut state = self.lock();
        loop {
            if abort.load(Ordering::Acquire) {
                return None;
            }
            if let Some(task) = state.take(worker) {
                return Some(task);
            }
            if state.closed {
                return None;
            }
            state = self.ready.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn close(&self) {
        self.lock().closed = true;
        self.ready.notify_all();
    }
}

/// Closes an [`ExtractionQueue`] when dropped, so every way out of the coordinator, early
/// errors included, releases the workers waiting on it.
struct CloseOnDrop<'q, 'a>(&'q ExtractionQueue<'a>);

impl Drop for CloseOnDrop<'_, '_> {
    fn drop(&mut self) {
        self.0.close();
    }
}

struct WindowItem {
    root_idx: usize,
    id: EntryId,
    kind: EntryKind,
    path: PathBuf,
    attrs: Attrs,
    selected: bool,
    structural_context: bool,
    detected_language: Option<StructureLanguage>,
    action: WindowAction,
}

enum PreparedFileOutcome {
    Admitted(FileStructure),
    Disposition { disposition: &'static str, reason: Option<String> },
}

struct ExportEmitState {
    nodes: u64,
    coverage: StructureCoverage,
    pending_edges: Vec<PendingEdge>,
    pending_edge_bytes: usize,
    keys: EntryKeyCache,
    key_buf: String,
    parent_buf: String,
}

impl ExportEmitState {
    fn new() -> Self {
        Self {
            nodes: 0,
            coverage: StructureCoverage::default(),
            pending_edges: Vec::new(),
            pending_edge_bytes: 0,
            keys: EntryKeyCache::default(),
            key_buf: String::with_capacity(64),
            parent_buf: String::with_capacity(64),
        }
    }

    /// Evaluate per-file and cumulative limits on `outcome` and update coverage counters
    /// before emitting the file node (required for `fdu.graph/2` so the file node's
    /// `extraction.disposition` reconciles 100% with `summary.coverage`).
    fn evaluate_outcome(
        &mut self,
        outcome: FileOutcome,
        limits: &ExtractionLimits,
    ) -> PreparedFileOutcome {
        match outcome {
            FileOutcome::Admitted(structure) => {
                if let Err(FileOutcome::Capped(msg)) =
                    enforce_per_file_limits(&structure.entities, &structure.relations, limits)
                {
                    self.coverage.capped_files += 1;
                    return PreparedFileOutcome::Disposition {
                        disposition: "capped",
                        reason: Some(msg),
                    };
                }
                if structure
                    .entities
                    .iter()
                    .enumerate()
                    .any(|(idx, entity)| entity.parent.is_some_and(|parent| parent >= idx))
                    || structure
                        .relations
                        .iter()
                        .any(|rel| rel.source.is_some_and(|idx| idx >= structure.entities.len()))
                {
                    self.coverage.unsupported_files += 1;
                    return PreparedFileOutcome::Disposition {
                        disposition: "unsupported",
                        reason: Some(
                            "extractor emitted invalid entity or relation reference".to_owned(),
                        ),
                    };
                }
                let entity_count = structure.entities.len() as u64;
                let rel_count = structure.relations.len() as u64;
                let file_edge_bytes = structure
                    .relations
                    .iter()
                    .fold(0usize, |acc, rel| acc.saturating_add(rel.target.len()));
                if self.coverage.entities.saturating_add(entity_count)
                    > limits.max_total_entities as u64
                    || self.coverage.relations.saturating_add(rel_count)
                        > limits.max_total_relations as u64
                    || self.pending_edge_bytes.saturating_add(file_edge_bytes)
                        > MAX_TOTAL_EDGE_BYTES
                {
                    self.coverage.capped_files += 1;
                    return PreparedFileOutcome::Disposition {
                        disposition: "capped",
                        reason: Some("cumulative entity/relation limit exceeded".to_owned()),
                    };
                }
                self.pending_edge_bytes = self.pending_edge_bytes.saturating_add(file_edge_bytes);
                self.coverage.admitted_files += 1;
                self.coverage.entities += entity_count;
                self.coverage.relations += rel_count;
                PreparedFileOutcome::Admitted(structure)
            }
            FileOutcome::Inapplicable => {
                self.coverage.inapplicable_files += 1;
                PreparedFileOutcome::Disposition { disposition: "inapplicable", reason: None }
            }
            FileOutcome::Unsupported(msg) => {
                self.coverage.unsupported_files += 1;
                PreparedFileOutcome::Disposition { disposition: "unsupported", reason: Some(msg) }
            }
            FileOutcome::Capped(msg) => {
                self.coverage.capped_files += 1;
                PreparedFileOutcome::Disposition { disposition: "capped", reason: Some(msg) }
            }
            FileOutcome::ParseError(msg) => {
                self.coverage.parse_error_files += 1;
                PreparedFileOutcome::Disposition { disposition: "parse_error", reason: Some(msg) }
            }
            FileOutcome::IoError(msg) => {
                self.coverage.io_error_files += 1;
                PreparedFileOutcome::Disposition { disposition: "unread", reason: Some(msg) }
            }
        }
    }

    fn emit_admitted_structure(
        &mut self,
        writer: &mut GraphWriter<'_>,
        language: StructureLanguage,
        structure: FileStructure,
    ) -> io::Result<()> {
        let file_key = self.keys.current_key();
        for (idx, entity) in structure.entities.iter().enumerate() {
            writer.record(Record::Node, |sink| {
                emit_entity(
                    sink,
                    file_key,
                    idx,
                    language,
                    entity,
                    &mut self.key_buf,
                    &mut self.parent_buf,
                );
            })?;
            self.nodes += 1;
        }
        if !structure.relations.is_empty() {
            let shared_key: Arc<str> = Arc::from(file_key);
            for rel in structure.relations {
                let source_entity = rel.source.filter(|&idx| idx < structure.entities.len());
                self.pending_edges.push(PendingEdge {
                    kind: rel.kind,
                    file_key: Arc::clone(&shared_key),
                    source_entity,
                    target: rel.target,
                    language,
                    byte_span: rel.byte_span,
                });
            }
        }
        Ok(())
    }

    fn apply_outcome(
        &mut self,
        writer: &mut GraphWriter<'_>,
        language: StructureLanguage,
        outcome: FileOutcome,
        limits: &ExtractionLimits,
    ) -> io::Result<()> {
        if let PreparedFileOutcome::Admitted(structure) = self.evaluate_outcome(outcome, limits) {
            self.emit_admitted_structure(writer, language, structure)?;
        }
        Ok(())
    }
}

fn refusal_to_outcome(refusal: VerifiedSourceRefusal) -> FileOutcome {
    match refusal {
        VerifiedSourceRefusal::ByteLimit | VerifiedSourceRefusal::Allocation => {
            FileOutcome::Capped("file exceeded max_file_bytes".to_owned())
        }
        VerifiedSourceRefusal::Unavailable(
            reason @ (CoverageReason::InvalidUtf8
            | CoverageReason::UnsupportedEncoding
            | CoverageReason::Binary
            | CoverageReason::Unsupported),
        ) => FileOutcome::Unsupported(reason.as_str().to_owned()),
        VerifiedSourceRefusal::Unavailable(reason) => {
            FileOutcome::IoError(reason.as_str().to_owned())
        }
    }
}

fn extract_with_optional_cache(
    root_caches: &[Option<StructureCacheStore>],
    task: &ExtractionTask<'_>,
    registry: &StructureRegistry,
    limits: &ExtractionLimits,
    source_buf: &mut Vec<u8>,
    #[cfg(feature = "structure")] rust_worker: &mut RustParserWorker,
    #[cfg(feature = "structure")] js_ts_worker: &mut JsTsWorker,
) -> (FileOutcome, Option<StructureCacheUpdate>) {
    let root_cache = root_caches.get(task.root_idx).and_then(Option::as_ref);
    let cacheable_extractor = root_cache
        .and_then(|_| registry.extractor_for(task.language))
        .filter(|ext| ext.is_cacheable());
    if let (Some(store), Some(extractor)) = (root_cache, cacheable_extractor) {
        let key = StructureRecordKey {
            relative_path: task.candidate.relative_path.clone(),
            language: task.language,
            producer_id: extractor.id().to_owned(),
            producer_version: extractor.version(),
            policy: StructurePerFilePolicy::from_limits(limits),
        };
        let fp = task.candidate.attrs.fingerprint();
        if let Some(cached) = store.get(&key, fp) {
            return match verify_source_identity(&task.candidate, limits.max_file_bytes) {
                Ok(()) => (cached.to_file_outcome(), None),
                Err(refusal) => (refusal_to_outcome(refusal), None),
            };
        }
        let outcome = run_extraction_task(
            task,
            registry,
            limits,
            source_buf,
            #[cfg(feature = "structure")]
            rust_worker,
            #[cfg(feature = "structure")]
            js_ts_worker,
        );
        let update = CachedStructureOutcome::from_file_outcome(&outcome)
            .map(|cached| (task.root_idx, key, fp, cached));
        return (outcome, update);
    }
    let outcome = run_extraction_task(
        task,
        registry,
        limits,
        source_buf,
        #[cfg(feature = "structure")]
        rust_worker,
        #[cfg(feature = "structure")]
        js_ts_worker,
    );
    (outcome, None)
}

fn run_extraction_task(
    task: &ExtractionTask<'_>,
    registry: &StructureRegistry,
    limits: &ExtractionLimits,
    source_buf: &mut Vec<u8>,
    #[cfg(feature = "structure")] rust_worker: &mut RustParserWorker,
    #[cfg(feature = "structure")] js_ts_worker: &mut JsTsWorker,
) -> FileOutcome {
    let (read_result, _bytes_read) =
        read_verified_source_into(task.types, &task.candidate, limits.max_file_bytes, source_buf);
    let outcome = match read_result {
        Ok(()) => {
            #[cfg(feature = "structure")]
            {
                match registry.extractor_with_builtin_for(task.language) {
                    Some((_, Some(BuiltinExtractor::Rust))) => {
                        rust_worker.extract_owned(task.language, source_buf, limits)
                    }
                    Some((_, Some(BuiltinExtractor::JsTs))) => {
                        js_ts_worker.extract(task.language, source_buf, limits)
                    }
                    Some((extractor, None)) => extractor.extract(task.language, source_buf, limits),
                    None => FileOutcome::Inapplicable,
                }
            }
            #[cfg(not(feature = "structure"))]
            {
                match registry.extractor_for(task.language) {
                    Some(extractor) => extractor.extract(task.language, source_buf, limits),
                    None => FileOutcome::Inapplicable,
                }
            }
        }
        Err(refusal) => refusal_to_outcome(refusal),
    };
    source_buf.clear();
    if source_buf.capacity() > MAX_RETAINED_SOURCE_BUFFER_BYTES {
        *source_buf = Vec::new();
    }
    outcome
}

fn detect_file_language(index: &crate::Index, path: &Path) -> Option<StructureLanguage> {
    StructureLanguage::from_path_extension(path).or_else(|| {
        let classification = index.classify(path);
        StructureLanguage::from_path_and_type(path, classification.file_type.as_str())
    })
}

#[cfg(test)]
fn write_structure_capture(
    capture: &PreparedCapture,
    options: &GraphExportOptions,
    registry: &StructureRegistry,
    encoding: GraphEncoding,
    output: &mut dyn Write,
    generated_at: SystemTime,
) -> io::Result<GraphExportReport> {
    let resolved = resolve_capture_export(capture, options, registry)
        .map_err(|msg| io::Error::new(io::ErrorKind::InvalidInput, msg))?;
    write_structure_capture_resolved(
        capture,
        options,
        &resolved,
        registry,
        encoding,
        output,
        generated_at,
    )
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn write_structure_capture_resolved(
    capture: &PreparedCapture,
    options: &GraphExportOptions,
    resolved: &ResolvedExport,
    registry: &StructureRegistry,
    encoding: GraphEncoding,
    output: &mut dyn Write,
    generated_at: SystemTime,
) -> io::Result<GraphExportReport> {
    let inventory = capture.graph_inventory();
    let is_v2 = resolved.schema == GraphSchemaVersion::V2;
    let languages =
        if options.include_structure { active_languages(options, registry) } else { Vec::new() };
    let producers =
        if options.include_structure { active_producers(&languages, registry) } else { Vec::new() };
    let projection = options.include_structure.then(|| StructureProjection {
        languages: languages.clone(),
        producers,
        limits: options.limits,
    });
    let v2_header = is_v2.then_some(V2HeaderProjection {
        include_structure: options.include_structure,
        include_metrics: options.include_metrics,
        filtered: resolved.filtered,
        capture_filter: &resolved.capture_filter,
        export_filter: options.filter.as_ref(),
        content: resolved.content_analysis,
    });

    let mut writer = GraphWriter::new_with_schema(output, encoding, resolved.schema);
    let (inventory_complete, controls_complete) = write_header(
        capture,
        &inventory,
        &mut writer,
        generated_at,
        projection.as_ref(),
        v2_header.as_ref(),
    )?;

    writer.begin_nodes()?;
    let mut state = ExportEmitState::new();
    let mut metrics_acc = MetricsCoverageAccumulator::new(if options.include_metrics {
        resolved.content_analysis
    } else {
        AnalysisSet::NONE
    });
    let mut attempted_files = 0_u64;

    let workers = if !options.include_structure
        || languages.is_empty()
        || options.limits.max_total_files == 0
    {
        0
    } else {
        // Cap concurrent AST parsers at 8 (and never more than `max_total_files`) to bound
        // peak resident memory across high-core-count machines and avoid efficiency-core spill.
        std::thread::available_parallelism()
            .map_or(1, NonZeroUsize::get)
            .clamp(1, 8)
            .min(options.limits.max_total_files)
    };

    let include_structure = options.include_structure;
    let include_metrics = options.include_metrics;
    let content_analysis = resolved.content_analysis;

    let roots = inventory.roots();
    let cache_enabled = include_structure
        && options.use_structure_cache
        && capture.cache_policy() != CachePolicy::Off;
    let root_caches: Vec<Option<StructureCacheStore>> = roots
        .iter()
        .map(|root| {
            if !cache_enabled {
                return None;
            }
            let snap = capture.root_cache_path(root.report_position)?;
            Some(StructureCacheStore::load(root.index(), snap))
        })
        .collect();
    let mut root_updates: Vec<Vec<(StructureRecordKey, Fingerprint, CachedStructureOutcome)>> =
        (0..roots.len()).map(|_| Vec::new()).collect();

    if workers <= 1 {
        let mut source_buf = Vec::new();
        #[cfg(feature = "structure")]
        let mut rust_worker = RustParserWorker::default();
        #[cfg(feature = "structure")]
        let mut js_ts_worker = JsTsWorker::default();

        inventory.visit_with_filters(&resolved.compiled_filters, |filtered_entry| {
            let entry = filtered_entry.entry;
            if entry.kind != EntryKind::File {
                if filtered_entry.selected {
                    state.coverage.selected_dirs += 1;
                } else if filtered_entry.structural_context {
                    state.coverage.structural_context_dirs += 1;
                }
                writer.record(Record::Node, |sink| {
                    if is_v2 {
                        let fields = V2FileFields {
                            selected: filtered_entry.selected,
                            structural_context: filtered_entry.structural_context,
                            language: None,
                            extraction: None,
                            include_metrics: false,
                            content_analysis,
                        };
                        emit_entry_v2(sink, &entry, &mut state.keys, &fields);
                    } else {
                        emit_entry(sink, &entry, &mut state.keys);
                    }
                })?;
                state.nodes += 1;
                return Ok::<_, io::Error>(());
            }

            state.coverage.selected_files += 1;
            if include_metrics {
                metrics_acc.record_file(&entry);
            }
            let root_idx = roots
                .iter()
                .position(|r| std::ptr::eq(r, entry.root))
                .expect("inventory root present");
            let index = entry.root.index();
            let language = detect_file_language(index, entry.path);

            if !include_structure {
                writer.record(Record::Node, |sink| {
                    if is_v2 {
                        let fields = V2FileFields {
                            selected: filtered_entry.selected,
                            structural_context: filtered_entry.structural_context,
                            language,
                            extraction: None,
                            include_metrics,
                            content_analysis,
                        };
                        emit_entry_v2(sink, &entry, &mut state.keys, &fields);
                    } else {
                        emit_entry(sink, &entry, &mut state.keys);
                    }
                })?;
                state.nodes += 1;
                return Ok(());
            }

            if !is_v2 {
                writer.record(Record::Node, |sink| {
                    emit_entry(sink, &entry, &mut state.keys);
                })?;
                state.nodes += 1;
                let Some(language) = language else {
                    state.coverage.inapplicable_files += 1;
                    return Ok(());
                };
                if !languages.contains(&language) || registry.extractor_for(language).is_none() {
                    state.coverage.inapplicable_files += 1;
                    return Ok(());
                }
                if attempted_files >= options.limits.max_total_files as u64 {
                    state.coverage.capped_files += 1;
                    return Ok(());
                }
                let Some(candidate) = index.graph_source_candidate(entry.id, entry.path) else {
                    state.coverage.io_error_files += 1;
                    return Ok(());
                };
                attempted_files += 1;
                let task = ExtractionTask {
                    slot: 0,
                    root_idx,
                    source_bytes: 0,
                    types: index.types(),
                    candidate,
                    language,
                };
                let (outcome, update) = extract_with_optional_cache(
                    &root_caches,
                    &task,
                    registry,
                    &options.limits,
                    &mut source_buf,
                    #[cfg(feature = "structure")]
                    &mut rust_worker,
                    #[cfg(feature = "structure")]
                    &mut js_ts_worker,
                );
                if let Some((u_root, u_key, u_fp, u_out)) = update {
                    root_updates[u_root].push((u_key, u_fp, u_out));
                }
                return state.apply_outcome(&mut writer, language, outcome, &options.limits);
            }

            // `fdu.graph/2`: evaluate structure extraction before writing the file node so
            // `extraction.disposition` reconciles 100% with `summary.coverage`.
            let outcome = match language {
                Some(lang)
                    if languages.contains(&lang) && registry.extractor_for(lang).is_some() =>
                {
                    if attempted_files >= options.limits.max_total_files as u64 {
                        FileOutcome::Capped("max_total_files exceeded".to_owned())
                    } else if let Some(candidate) =
                        index.graph_source_candidate(entry.id, entry.path)
                    {
                        attempted_files += 1;
                        let task = ExtractionTask {
                            slot: 0,
                            root_idx,
                            source_bytes: 0,
                            types: index.types(),
                            candidate,
                            language: lang,
                        };
                        let (outcome, update) = extract_with_optional_cache(
                            &root_caches,
                            &task,
                            registry,
                            &options.limits,
                            &mut source_buf,
                            #[cfg(feature = "structure")]
                            &mut rust_worker,
                            #[cfg(feature = "structure")]
                            &mut js_ts_worker,
                        );
                        if let Some((u_root, u_key, u_fp, u_out)) = update {
                            root_updates[u_root].push((u_key, u_fp, u_out));
                        }
                        outcome
                    } else {
                        FileOutcome::IoError("file unavailable in retained index".to_owned())
                    }
                }
                _ => FileOutcome::Inapplicable,
            };
            let prepared = state.evaluate_outcome(outcome, &options.limits);
            let (disposition, reason, admitted) = match prepared {
                PreparedFileOutcome::Admitted(structure) => ("admitted", None, Some(structure)),
                PreparedFileOutcome::Disposition { disposition, reason } => {
                    (disposition, reason, None)
                }
            };
            writer.record(Record::Node, |sink| {
                let fields = V2FileFields {
                    selected: filtered_entry.selected,
                    structural_context: filtered_entry.structural_context,
                    language,
                    extraction: Some((disposition, reason.as_deref())),
                    include_metrics,
                    content_analysis,
                };
                emit_entry_v2(sink, &entry, &mut state.keys, &fields);
            })?;
            state.nodes += 1;
            if let (Some(lang), Some(structure)) = (language, admitted) {
                state.emit_admitted_structure(&mut writer, lang, structure)?;
            }
            Ok(())
        })?;
    } else {
        let queue = ExtractionQueue::new(workers);
        let (result_tx, result_rx) = mpsc::sync_channel::<WorkerResult>(MAX_WINDOW_FILES);
        let abort = AtomicBool::new(false);

        let limits = &options.limits;
        let root_caches_ref = &root_caches;
        let visit_result: io::Result<()> = std::thread::scope(|scope| {
            let queue_closer = CloseOnDrop(&queue);
            for worker in 0..workers {
                let queue = &queue;
                let tx = result_tx.clone();
                let abort = &abort;
                let extract = move || {
                    let _counter_guard = crate::counters::thread_flush_guard();
                    let mut source_buf = Vec::new();
                    #[cfg(feature = "structure")]
                    let mut rust_worker = RustParserWorker::default();
                    #[cfg(feature = "structure")]
                    let mut js_ts_worker = JsTsWorker::default();

                    while let Some(task) = queue.next(worker, abort) {
                        let mut guard = WorkerPanicGuard { abort, tx: &tx, armed: true };
                        let (outcome, update) = extract_with_optional_cache(
                            root_caches_ref,
                            &task,
                            registry,
                            limits,
                            &mut source_buf,
                            #[cfg(feature = "structure")]
                            &mut rust_worker,
                            #[cfg(feature = "structure")]
                            &mut js_ts_worker,
                        );
                        guard.armed = false;
                        if tx
                            .send(WorkerResult::Done(task.slot, outcome, update.map(Box::new)))
                            .is_err()
                        {
                            break;
                        }
                    }
                };
                let spawned = std::thread::Builder::new()
                    .name("fdu-graph-extract".to_owned())
                    .stack_size(EXTRACTION_WORKER_STACK_BYTES)
                    .spawn_scoped(scope, extract);
                match spawned {
                    Ok(_) => {}
                    // Fewer workers extract the same graph; none extract nothing.
                    Err(error) if worker == 0 => return Err(error),
                    Err(_) => break,
                }
            }
            drop(result_tx);

            let roots = inventory.roots();
            // Continuous bounded sliding window: `outcomes` is a ring of length
            // `MAX_WINDOW_FILES` with wrap-free slot stepping (`next_slot` advances modulo
            // `MAX_WINDOW_FILES`) and `window.files <= MAX_WINDOW_FILES` un-emitted
            // extractions. Ring slots never collide, the bounded result channel never blocks,
            // and slow outlier files never stall idle workers at a batch barrier.
            let mut pending: VecDeque<WindowItem> = VecDeque::with_capacity(MAX_WINDOW_FILES);
            let mut outcomes: Vec<Option<FileOutcome>> = vec![None; MAX_WINDOW_FILES];
            let mut next_slot: usize = 0;
            let mut window = ExtractionWindow::default();

            let drain_ready = |writer: &mut GraphWriter<'_>,
                               state: &mut ExportEmitState,
                               metrics_acc: &mut MetricsCoverageAccumulator,
                               pending: &mut VecDeque<WindowItem>,
                               outcomes: &mut [Option<FileOutcome>],
                               window: &mut ExtractionWindow,
                               root_updates: &mut [Vec<(
                StructureRecordKey,
                Fingerprint,
                CachedStructureOutcome,
            )>]|
             -> io::Result<()> {
                loop {
                    match result_rx.try_recv() {
                        Ok(WorkerResult::Done(slot, outcome, update)) => {
                            outcomes[slot] = Some(outcome);
                            if let Some(boxed) = update {
                                let (u_root, u_key, u_fp, u_out) = *boxed;
                                root_updates[u_root].push((u_key, u_fp, u_out));
                            }
                        }
                        Ok(WorkerResult::Panicked) => {
                            return Err(io::Error::other("structure extraction worker panicked"));
                        }
                        Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => break,
                    }
                }
                while let Some(front) = pending.front() {
                    if let WindowAction::Extracted { slot, .. } = front.action
                        && outcomes[slot].is_none()
                    {
                        break;
                    }
                    let item = pending.pop_front().expect("front exists");
                    let inv = InventoryEntry {
                        root: &roots[item.root_idx],
                        id: item.id,
                        kind: item.kind,
                        path: &item.path,
                        attrs: &item.attrs,
                    };
                    if item.kind != EntryKind::File {
                        if item.selected {
                            state.coverage.selected_dirs += 1;
                        } else if item.structural_context {
                            state.coverage.structural_context_dirs += 1;
                        }
                        writer.record(Record::Node, |sink| {
                            if is_v2 {
                                let fields = V2FileFields {
                                    selected: item.selected,
                                    structural_context: item.structural_context,
                                    language: None,
                                    extraction: None,
                                    include_metrics: false,
                                    content_analysis,
                                };
                                emit_entry_v2(sink, &inv, &mut state.keys, &fields);
                            } else {
                                emit_entry(sink, &inv, &mut state.keys);
                            }
                        })?;
                        state.nodes += 1;
                        continue;
                    }

                    state.coverage.selected_files += 1;
                    if include_metrics {
                        metrics_acc.record_file(&inv);
                    }

                    if !is_v2 {
                        writer.record(Record::Node, |sink| {
                            emit_entry(sink, &inv, &mut state.keys);
                        })?;
                        state.nodes += 1;
                        match item.action {
                            WindowAction::MetadataOnly => {}
                            WindowAction::Inapplicable => state.coverage.inapplicable_files += 1,
                            WindowAction::Capped => state.coverage.capped_files += 1,
                            WindowAction::IoError => state.coverage.io_error_files += 1,
                            WindowAction::Extracted { slot, language, source_bytes } => {
                                let outcome = outcomes[slot].take().expect("checked present");
                                window.files -= 1;
                                window.source_bytes -= source_bytes;
                                state.apply_outcome(writer, language, outcome, limits)?;
                            }
                        }
                        continue;
                    }

                    let (outcome_lang, outcome) = match item.action {
                        WindowAction::MetadataOnly | WindowAction::Inapplicable => {
                            (None, FileOutcome::Inapplicable)
                        }
                        WindowAction::Capped => {
                            (None, FileOutcome::Capped("max_total_files exceeded".to_owned()))
                        }
                        WindowAction::IoError => (
                            None,
                            FileOutcome::IoError("file unavailable in retained index".to_owned()),
                        ),
                        WindowAction::Extracted { slot, language, source_bytes } => {
                            let outcome = outcomes[slot].take().expect("checked present");
                            window.files -= 1;
                            window.source_bytes -= source_bytes;
                            (Some(language), outcome)
                        }
                    };
                    let prepared = state.evaluate_outcome(outcome, limits);
                    let (disposition, reason, admitted) = match prepared {
                        PreparedFileOutcome::Admitted(structure) => {
                            ("admitted", None, Some(structure))
                        }
                        PreparedFileOutcome::Disposition { disposition, reason } => {
                            (disposition, reason, None)
                        }
                    };
                    writer.record(Record::Node, |sink| {
                        let fields = V2FileFields {
                            selected: item.selected,
                            structural_context: item.structural_context,
                            language: item.detected_language,
                            extraction: Some((disposition, reason.as_deref())),
                            include_metrics,
                            content_analysis,
                        };
                        emit_entry_v2(sink, &inv, &mut state.keys, &fields);
                    })?;
                    state.nodes += 1;
                    if let (Some(lang), Some(structure)) = (outcome_lang, admitted) {
                        state.emit_admitted_structure(writer, lang, structure)?;
                    }
                }
                Ok(())
            };

            // Wait for results, writing what they release, until the window admits a file of
            // `source_bytes` (zero when none is being dispatched) and holds fewer than
            // `MAX_WINDOW_METADATA_ITEMS` entries.
            let make_room = |writer: &mut GraphWriter<'_>,
                             state: &mut ExportEmitState,
                             metrics_acc: &mut MetricsCoverageAccumulator,
                             pending: &mut VecDeque<WindowItem>,
                             outcomes: &mut [Option<FileOutcome>],
                             window: &mut ExtractionWindow,
                             root_updates: &mut [Vec<(
                StructureRecordKey,
                Fingerprint,
                CachedStructureOutcome,
            )>],
                             source_bytes: usize|
             -> io::Result<()> {
                drain_ready(writer, state, metrics_acc, pending, outcomes, window, root_updates)?;
                while !window.admits(source_bytes) || pending.len() >= MAX_WINDOW_METADATA_ITEMS {
                    match result_rx.recv() {
                        Ok(WorkerResult::Done(slot, outcome, update)) => {
                            outcomes[slot] = Some(outcome);
                            if let Some(boxed) = update {
                                let (u_root, u_key, u_fp, u_out) = *boxed;
                                root_updates[u_root].push((u_key, u_fp, u_out));
                            }
                        }
                        Ok(WorkerResult::Panicked) => {
                            return Err(io::Error::other("structure extraction worker panicked"));
                        }
                        Err(_) => {
                            return Err(io::Error::other(
                                "structure extraction worker terminated unexpectedly",
                            ));
                        }
                    }
                    drain_ready(
                        writer,
                        state,
                        metrics_acc,
                        pending,
                        outcomes,
                        window,
                        root_updates,
                    )?;
                }
                Ok(())
            };

            let status =
                inventory.visit_with_filters(&resolved.compiled_filters, |filtered_entry| {
                    let entry = filtered_entry.entry;
                    if !pending.is_empty() {
                        drain_ready(
                            &mut writer,
                            &mut state,
                            &mut metrics_acc,
                            &mut pending,
                            &mut outcomes,
                            &mut window,
                            &mut root_updates,
                        )?;
                    }
                    if entry.kind != EntryKind::File {
                        if pending.is_empty() {
                            if filtered_entry.selected {
                                state.coverage.selected_dirs += 1;
                            } else if filtered_entry.structural_context {
                                state.coverage.structural_context_dirs += 1;
                            }
                            writer.record(Record::Node, |sink| {
                                if is_v2 {
                                    let fields = V2FileFields {
                                        selected: filtered_entry.selected,
                                        structural_context: filtered_entry.structural_context,
                                        language: None,
                                        extraction: None,
                                        include_metrics: false,
                                        content_analysis,
                                    };
                                    emit_entry_v2(sink, &entry, &mut state.keys, &fields);
                                } else {
                                    emit_entry(sink, &entry, &mut state.keys);
                                }
                            })?;
                            state.nodes += 1;
                        } else {
                            let root_idx = roots
                                .iter()
                                .position(|r| std::ptr::eq(r, entry.root))
                                .expect("inventory root present");
                            pending.push_back(WindowItem {
                                root_idx,
                                id: entry.id,
                                kind: entry.kind,
                                path: entry.path.to_path_buf(),
                                attrs: *entry.attrs,
                                selected: filtered_entry.selected,
                                structural_context: filtered_entry.structural_context,
                                detected_language: None,
                                action: WindowAction::MetadataOnly,
                            });
                            if pending.len() >= MAX_WINDOW_METADATA_ITEMS {
                                make_room(
                                    &mut writer,
                                    &mut state,
                                    &mut metrics_acc,
                                    &mut pending,
                                    &mut outcomes,
                                    &mut window,
                                    &mut root_updates,
                                    0,
                                )?;
                            }
                        }
                        return Ok::<_, io::Error>(());
                    }

                    let root_idx = roots
                        .iter()
                        .position(|r| std::ptr::eq(r, entry.root))
                        .expect("inventory root present");
                    let index = roots[root_idx].index();
                    let language = detect_file_language(index, entry.path);
                    let action = match language {
                        Some(language)
                            if languages.contains(&language)
                                && registry.extractor_for(language).is_some() =>
                        {
                            if attempted_files >= limits.max_total_files as u64 {
                                WindowAction::Capped
                            } else if let Some(candidate) =
                                index.graph_source_candidate(entry.id, entry.path)
                            {
                                let source_bytes = usize::try_from(candidate.attrs.size)
                                    .ok()
                                    .filter(|&size| size <= limits.max_file_bytes)
                                    .unwrap_or(0);
                                if !window.admits(source_bytes) {
                                    make_room(
                                        &mut writer,
                                        &mut state,
                                        &mut metrics_acc,
                                        &mut pending,
                                        &mut outcomes,
                                        &mut window,
                                        &mut root_updates,
                                        source_bytes,
                                    )?;
                                }
                                attempted_files += 1;
                                let slot = next_slot;
                                next_slot = if next_slot + 1 == MAX_WINDOW_FILES {
                                    0
                                } else {
                                    next_slot + 1
                                };
                                window.files += 1;
                                window.source_bytes += source_bytes;
                                queue.push(ExtractionTask {
                                    slot,
                                    root_idx,
                                    source_bytes,
                                    types: index.types(),
                                    candidate,
                                    language,
                                });
                                WindowAction::Extracted { slot, language, source_bytes }
                            } else {
                                WindowAction::IoError
                            }
                        }
                        _ => WindowAction::Inapplicable,
                    };

                    if pending.is_empty() && !matches!(action, WindowAction::Extracted { .. }) {
                        state.coverage.selected_files += 1;
                        if include_metrics {
                            metrics_acc.record_file(&entry);
                        }
                        let (disposition, reason) = match action {
                            WindowAction::MetadataOnly | WindowAction::Inapplicable => {
                                state.coverage.inapplicable_files += 1;
                                ("inapplicable", None)
                            }
                            WindowAction::Capped => {
                                state.coverage.capped_files += 1;
                                ("capped", Some("max_total_files exceeded"))
                            }
                            WindowAction::IoError => {
                                state.coverage.io_error_files += 1;
                                ("unread", Some("file unavailable in retained index"))
                            }
                            WindowAction::Extracted { .. } => unreachable!(),
                        };
                        writer.record(Record::Node, |sink| {
                            if is_v2 {
                                let fields = V2FileFields {
                                    selected: filtered_entry.selected,
                                    structural_context: filtered_entry.structural_context,
                                    language,
                                    extraction: Some((disposition, reason)),
                                    include_metrics,
                                    content_analysis,
                                };
                                emit_entry_v2(sink, &entry, &mut state.keys, &fields);
                            } else {
                                emit_entry(sink, &entry, &mut state.keys);
                            }
                        })?;
                        state.nodes += 1;
                        return Ok(());
                    }

                    pending.push_back(WindowItem {
                        root_idx,
                        id: entry.id,
                        kind: entry.kind,
                        path: entry.path.to_path_buf(),
                        attrs: *entry.attrs,
                        selected: filtered_entry.selected,
                        structural_context: filtered_entry.structural_context,
                        detected_language: language,
                        action,
                    });
                    if pending.len() >= MAX_WINDOW_METADATA_ITEMS {
                        make_room(
                            &mut writer,
                            &mut state,
                            &mut metrics_acc,
                            &mut pending,
                            &mut outcomes,
                            &mut window,
                            &mut root_updates,
                            0,
                        )?;
                    }
                    Ok(())
                });

            // Close the work queue once every file has been dispatched so idle workers exit
            // rather than wait while the final window drains.
            queue.close();

            let mut final_status = status;
            if final_status.is_ok() {
                while !pending.is_empty() {
                    if let Err(err) = drain_ready(
                        &mut writer,
                        &mut state,
                        &mut metrics_acc,
                        &mut pending,
                        &mut outcomes,
                        &mut window,
                        &mut root_updates,
                    ) {
                        final_status = Err(err);
                        break;
                    }
                    if pending.is_empty() {
                        break;
                    }
                    match result_rx.recv() {
                        Ok(WorkerResult::Done(slot, outcome, update)) => {
                            outcomes[slot] = Some(outcome);
                            if let Some(boxed) = update {
                                let (u_root, u_key, u_fp, u_out) = *boxed;
                                root_updates[u_root].push((u_key, u_fp, u_out));
                            }
                        }
                        Ok(WorkerResult::Panicked) => {
                            final_status =
                                Err(io::Error::other("structure extraction worker panicked"));
                            break;
                        }
                        Err(_) => {
                            final_status = Err(io::Error::other(
                                "structure extraction worker terminated unexpectedly",
                            ));
                            break;
                        }
                    }
                }
            }
            if final_status.is_err() {
                abort.store(true, Ordering::Release);
            }
            drop(queue_closer);
            // Drop receiver so any worker attempting to send on early error or panic exits
            // immediately and joins cleanly before the scope returns (or re-raises panics).
            drop(result_rx);
            final_status
        });
        visit_result?;
    }

    let nodes = state.nodes;
    let coverage = state.coverage;
    let pending_edges = state.pending_edges;
    let mut edge_key_buf = state.key_buf;

    writer.begin_edges()?;
    let edges = pending_edges.len() as u64;
    for edge in &pending_edges {
        writer.record(Record::Edge, |sink| {
            emit_edge(sink, edge, &mut edge_key_buf);
        })?;
    }

    let units_complete = (!include_structure || coverage.is_complete())
        && (!include_metrics || metrics_acc.is_complete());
    let status = GraphWriteStatus { inventory_complete, controls_complete, units_complete };

    writer.record(Record::Summary, |sink| {
        emit_bool_field(sink, "complete", status.is_complete());
        emit_u64_field(sink, "nodes", nodes);
        emit_u64_field(sink, "edges", edges);
        sink.event(Event::Key("coverage"));
        sink.event(Event::BeginMap(Shape::Inline));
        if is_v2 {
            emit_u64_field(sink, "selected_dirs", coverage.selected_dirs);
            emit_u64_field(sink, "structural_context_dirs", coverage.structural_context_dirs);
            emit_u64_field(sink, "selected_files", coverage.selected_files);
        }
        emit_u64_field(sink, "admitted_files", coverage.admitted_files);
        emit_u64_field(sink, "inapplicable_files", coverage.inapplicable_files);
        emit_u64_field(sink, "unread_files", coverage.io_error_files);
        emit_u64_field(sink, "unsupported_files", coverage.unsupported_files);
        emit_u64_field(sink, "truncated_files", 0);
        emit_u64_field(sink, "capped_files", coverage.capped_files);
        emit_u64_field(sink, "unreliable_files", coverage.parse_error_files);
        emit_bool_field(sink, "inventory_complete", inventory_complete);
        emit_bool_field(sink, "controls_complete", controls_complete);
        sink.event(Event::Key("unseen_files"));
        sink.event(Event::Scalar(if inventory_complete { Scalar::U64(0) } else { Scalar::Null }));
        sink.event(Event::Key("units"));
        sink.event(Event::BeginSeq(Shape::Inline));
        if include_structure {
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(sink, "unit", "code-structure");
            emit_bool_field(sink, "complete", coverage.is_complete());
            emit_u64_field(sink, "admitted_files", coverage.admitted_files);
            emit_u64_field(sink, "entities", coverage.entities);
            emit_u64_field(sink, "relations", coverage.relations);
            sink.event(Event::EndMap);
        }
        if include_metrics {
            metrics_acc.emit_units(sink);
        }
        sink.event(Event::EndSeq);
        sink.event(Event::Key("links"));
        sink.event(Event::BeginSeq(Shape::Inline));
        sink.event(Event::EndSeq);
        sink.event(Event::EndMap);
    })?;
    writer.finish()?;

    if cache_enabled && !capture.stale_ok() {
        for (root_idx, updates) in root_updates.into_iter().enumerate() {
            if updates.is_empty() {
                continue;
            }
            if let (Some(store), Some(snap)) = (
                root_caches[root_idx].as_ref(),
                capture.root_cache_path(roots[root_idx].report_position),
            ) {
                let _ = store.save_merged(roots[root_idx].index(), snap, updates);
            }
        }
    }

    Ok(GraphExportReport { schema: resolved.schema, status, coverage })
}

fn write_entity_key(buf: &mut String, file_key: &str, index: usize) {
    buf.clear();
    let _ = write!(buf, "e:{file_key}:{index}");
}

fn emit_entity(
    sink: &mut impl Sink,
    file_key: &str,
    index: usize,
    language: StructureLanguage,
    entity: &StructureEntity,
    key_buf: &mut String,
    parent_buf: &mut String,
) {
    write_entity_key(key_buf, file_key, index);
    let parent: &str = match entity.parent {
        Some(parent_idx) => {
            write_entity_key(parent_buf, file_key, parent_idx);
            parent_buf.as_str()
        }
        None => file_key,
    };
    emit_str_field(sink, "key", key_buf);
    emit_str_field(sink, "kind", entity.kind.as_str());
    emit_u64_field(sink, "lsp_kind", u64::from(entity.kind.lsp_symbol_kind()));
    emit_str_field(sink, "name", &entity.name);
    emit_str_field(sink, "parent", parent);
    emit_str_field(sink, "file", file_key);
    emit_str_field(sink, "language", language.as_str());
    emit_span(sink, "byte_span", entity.byte_span.start as u64, entity.byte_span.end as u64);
    emit_span(sink, "name_span", entity.name_span.start as u64, entity.name_span.end as u64);
    emit_span(
        sink,
        "line_span",
        u64::from(entity.line_span.start),
        u64::from(entity.line_span.end),
    );
    sink.event(Event::Key("modifiers"));
    sink.event(Event::BeginSeq(Shape::Inline));
    for modifier in &entity.modifiers {
        sink.event(Event::Scalar(Scalar::Str(modifier)));
    }
    sink.event(Event::EndSeq);
}

fn emit_edge(sink: &mut impl Sink, edge: &PendingEdge, key_buf: &mut String) {
    emit_str_field(sink, "kind", edge.kind.as_str());
    if let Some(idx) = edge.source_entity {
        write_entity_key(key_buf, &edge.file_key, idx);
        emit_str_field(sink, "source", key_buf);
    } else {
        emit_str_field(sink, "source", &edge.file_key);
    }
    emit_str_field(sink, "target", &edge.target);
    emit_str_field(sink, "language", edge.language.as_str());
    emit_span(sink, "byte_span", edge.byte_span.start as u64, edge.byte_span.end as u64);
}

fn emit_span(sink: &mut impl Sink, key: &'static str, start: u64, end: u64) {
    sink.event(Event::Key(key));
    sink.event(Event::BeginSeq(Shape::Inline));
    sink.event(Event::Scalar(Scalar::U64(start)));
    sink.event(Event::Scalar(Scalar::U64(end)));
    sink.event(Event::EndSeq);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;
    use crate::structure::{EntityKind, FileStructure, LineSpan, StructureRelation};
    use crate::{CachePolicy, prepare_capture};

    struct MockExtractor;

    impl StructureExtractor for MockExtractor {
        fn id(&self) -> &'static str {
            "mock-polyglot"
        }

        fn version(&self) -> u16 {
            1
        }

        fn languages(&self) -> &'static [StructureLanguage] {
            &[StructureLanguage::Python, StructureLanguage::Rust]
        }

        fn extract(
            &self,
            language: StructureLanguage,
            source: &[u8],
            _limits: &ExtractionLimits,
        ) -> FileOutcome {
            let entity = StructureEntity::new(
                EntityKind::Function,
                format!("demo_{}", language.as_str()),
                None,
                ByteSpan::new(0, source.len()),
                ByteSpan::new(0, source.len().min(4)),
                LineSpan::new(1, 1),
                vec!["pub".to_owned()],
            );
            let rel = StructureRelation::new(
                RelationKind::Imports,
                None,
                "std::io",
                ByteSpan::new(0, source.len().min(7)),
            );
            FileOutcome::Admitted(FileStructure::new(language, vec![entity], vec![rel]))
        }
    }

    /// Records the thread and size of every extraction, and holds a file that starts with
    /// `# gate` until no other extraction has started for 50 ms.
    #[derive(Default)]
    struct Recording {
        /// Thread, source bytes, and whether the gate file was still being extracted.
        calls: Mutex<Vec<(std::thread::ThreadId, usize, bool)>>,
        gate_done: AtomicBool,
    }

    struct RecordingExtractor(Arc<Recording>);

    impl StructureExtractor for RecordingExtractor {
        fn id(&self) -> &'static str {
            "recording"
        }

        fn version(&self) -> u16 {
            1
        }

        fn languages(&self) -> &'static [StructureLanguage] {
            &[StructureLanguage::Python]
        }

        fn extract(
            &self,
            language: StructureLanguage,
            source: &[u8],
            _limits: &ExtractionLimits,
        ) -> FileOutcome {
            let calls = || self.0.calls.lock().unwrap_or_else(PoisonError::into_inner);
            let gate_open = !self.0.gate_done.load(Ordering::Acquire);
            calls().push((std::thread::current().id(), source.len(), gate_open));
            if source.starts_with(b"# gate") {
                let mut seen = 0;
                while calls().len() != seen {
                    seen = calls().len();
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                self.0.gate_done.store(true, Ordering::Release);
            }
            FileOutcome::Admitted(FileStructure::new(language, Vec::new(), Vec::new()))
        }
    }

    /// Uses about 4 MiB of its caller's stack, as an admitted deeply nested source does.
    struct DeepExtractor;

    impl StructureExtractor for DeepExtractor {
        fn id(&self) -> &'static str {
            "deep-recursion"
        }

        fn version(&self) -> u16 {
            1
        }

        fn languages(&self) -> &'static [StructureLanguage] {
            &[StructureLanguage::Python]
        }

        fn extract(
            &self,
            language: StructureLanguage,
            _source: &[u8],
            _limits: &ExtractionLimits,
        ) -> FileOutcome {
            // Measured by address, so a debug build's larger frames use no more stack.
            #[inline(never)]
            fn descend(top: usize) -> usize {
                let frame = std::hint::black_box([0_u8; 1024]);
                let used = top.abs_diff(std::ptr::from_ref(&frame).addr());
                if used >= 4 * 1024 * 1024 { used } else { descend(top) + usize::from(frame[0]) }
            }
            let top = 0_u8;
            let used = descend(std::ptr::from_ref(&top).addr());
            assert!(std::hint::black_box(used) >= 4 * 1024 * 1024);
            FileOutcome::Admitted(FileStructure::new(language, Vec::new(), Vec::new()))
        }
    }

    /// An extraction worker has the stack the preflight's nesting limits were sized for.
    /// Without it this overflows a 2 MiB default stack, which aborts the test process.
    #[test]
    fn extraction_workers_have_stack_for_admitted_nesting() {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["a.py", "b.py", "c.py"] {
            fs::write(dir.path().join(name), "x = 1\n").expect("write py");
        }
        let root = dir.path().to_path_buf();
        // With one CPU, extraction runs on the caller's thread, so give that one room too.
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let spec = crate::query::RequestSpec::new(&root);
                let request = crate::query::Request::build(
                    &spec,
                    SystemTime::now(),
                    &crate::query::AxisNames::FLAGS,
                )
                .expect("build request");
                let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
                let roots = crate::query::RootsRequest::resolve(&[root], request, &delivery)
                    .expect("resolve roots");
                let capture = prepare_capture(&roots, &delivery).expect("capture");
                let mut registry = StructureRegistry::new();
                registry.register(Box::new(DeepExtractor));
                let report = capture
                    .write_graph_with_registry(
                        &GraphExportOptions::structure(),
                        &registry,
                        GraphEncoding::Document,
                        &mut Vec::new(),
                    )
                    .expect("write graph");
                assert_eq!(report.coverage.admitted_files, 3);
            })
            .expect("spawn")
            .join()
            .expect("extraction completes");
    }

    /// Whichever worker asks takes the oldest task it may: what the workers beyond the one
    /// that has parsed the most have parsed at their largest stays within the allowance, and
    /// that one may always take the oldest task, so none is stranded.
    #[test]
    fn workers_beyond_the_largest_parse_stay_within_the_allowance() {
        let mut seed = 0x9e37_79b9_u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize
        };
        for workers in [2_usize, 3, 4, 8] {
            let allowance = parse_allowance(workers);
            let mut largest_parsed = vec![0_usize; workers];
            let mut queue = VecDeque::new();
            for step in 0..4000 {
                // Mostly small files, one in four up to 1 MiB, as in real trees.
                let limit = if random() % 4 == 0 { 1 << 20 } else { 64 << 10 };
                queue.push_back(random() % limit);
                let most = (0..workers).max_by_key(|&w| largest_parsed[w]).expect("workers");
                assert!(may_parse(&largest_parsed, allowance, most, queue[0]), "step {step}");
                let worker = random() % workers;
                if let Some(index) = queue
                    .iter()
                    .position(|&size| may_parse(&largest_parsed, allowance, worker, size))
                {
                    let size = queue.remove(index).expect("position is in range");
                    largest_parsed[worker] = largest_parsed[worker].max(size);
                }
                let total: usize = largest_parsed.iter().sum();
                let largest = largest_parsed.iter().max().copied().unwrap_or(0);
                assert!(
                    total - largest <= allowance,
                    "{workers} workers, step {step}: {largest_parsed:?} exceeds {allowance}"
                );
            }
        }
    }

    /// Every queued task is taken, whatever order the woken workers run in.
    ///
    /// A worker that could take a task when it was queued may no longer be able to once it
    /// runs, because the others grew on older tasks meanwhile: here either 384 KiB task
    /// leaves room for one more of its size, not for the 400 KiB one after them. Only the
    /// worker that has parsed the most can take that one, so a push has to wake it too.
    #[test]
    fn a_task_the_woken_worker_can_no_longer_take_reaches_one_that_can() {
        const KIB: usize = 1024;
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("a.py"), "x = 1\n").expect("write");
        let (index, _) = crate::scan::scan_into_index(dir.path(), &crate::ScanConfig::default())
            .expect("scan fixture");
        let id = index.lookup(Path::new("a.py")).expect("scanned file");
        let task = |source_bytes| ExtractionTask {
            slot: 0,
            root_idx: 0,
            source_bytes,
            types: index.types(),
            candidate: index.graph_source_candidate(id, Path::new("a.py")).expect("candidate"),
            language: StructureLanguage::Python,
        };
        let sizes = [384 * KIB, 384 * KIB, 400 * KIB];
        for round in 0..20 {
            let queue = ExtractionQueue::new(4);
            queue.lock().largest_parsed[3] = 2000 * KIB;
            let abort = AtomicBool::new(false);
            let (taken_tx, taken) = mpsc::channel();
            let tasks = sizes.map(task);
            let left = std::thread::scope(|scope| {
                // The worker that may take anything waits last, so single wakeups would go to
                // the others.
                for worker in 0..4 {
                    if worker == 3 {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    let (queue, abort, taken_tx) = (&queue, &abort, taken_tx.clone());
                    scope.spawn(move || {
                        while let Some(task) = queue.next(worker, abort) {
                            taken_tx.send(task.source_bytes).expect("receiver outlives workers");
                        }
                    });
                }
                // Let every worker find the queue empty and wait.
                std::thread::sleep(std::time::Duration::from_millis(5));
                // Made beforehand, so that the pushes outrun the workers they wake.
                for task in tasks {
                    queue.push(task);
                }
                // A stranded task is never taken, so the wait only bounds a failure.
                let mut left = sizes.len();
                while left > 0 && taken.recv_timeout(std::time::Duration::from_secs(10)).is_ok() {
                    left -= 1;
                }
                queue.close();
                left
            });
            assert_eq!(left, 0, "round {round}: tasks left with every worker waiting");
        }
    }

    #[test]
    fn extraction_window_admits_by_file_count_and_source_bytes() {
        let mut window = ExtractionWindow::default();
        assert!(window.admits(2 * MAX_WINDOW_SOURCE_BYTES), "an empty window admits any file");
        window.files = 1;
        window.source_bytes = MAX_WINDOW_SOURCE_BYTES - 10;
        assert!(window.admits(10));
        assert!(!window.admits(11));
        window.files = MAX_WINDOW_FILES;
        window.source_bytes = 0;
        assert!(!window.admits(0));
    }

    /// While the first file is extracted, nothing is written, so every file the other workers
    /// start meanwhile is in the window with it. Both bounds hold on the real pipeline; with
    /// one CPU, extraction is serial and they hold trivially.
    #[test]
    fn parallel_export_bounds_window_bytes_and_parse_sizes_across_workers() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("a_gate.py"), "# gate\n").expect("write gate");
        for i in 0..16 {
            let lines = if i % 2 == 0 { 100_000 } else { 16_000 };
            fs::write(dir.path().join(format!("f_{i:02}.py")), "x = 1\n".repeat(lines))
                .expect("write py");
        }
        let spec = crate::query::RequestSpec::new(dir.path());
        let request =
            crate::query::Request::build(&spec, SystemTime::now(), &crate::query::AxisNames::FLAGS)
                .expect("build request");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let roots =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir.path())], request, &delivery)
                .expect("resolve roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");
        let recording = Arc::new(Recording::default());
        let mut registry = StructureRegistry::new();
        registry.register(Box::new(RecordingExtractor(Arc::clone(&recording))));
        let report = capture
            .write_graph_with_registry(
                &GraphExportOptions::structure(),
                &registry,
                GraphEncoding::Document,
                &mut Vec::new(),
            )
            .expect("write graph");
        assert_eq!(report.coverage.admitted_files, 17);

        let calls = recording.calls.lock().expect("calls");
        let with_gate: usize = calls.iter().filter(|call| call.2).map(|call| call.1).sum();
        assert!(
            with_gate <= MAX_WINDOW_SOURCE_BYTES,
            "{with_gate} source bytes were in the window with the first file"
        );
        let mut largest = std::collections::HashMap::new();
        for &(thread, bytes, _) in calls.iter() {
            let parsed = largest.entry(thread).or_insert(0_usize);
            *parsed = (*parsed).max(bytes);
        }
        let workers = std::thread::available_parallelism().map_or(1, NonZeroUsize::get).min(8);
        let total: usize = largest.values().sum();
        let most = largest.values().max().copied().unwrap_or(0);
        assert!(
            total - most <= parse_allowance(workers),
            "largest parse per worker {largest:?} exceeds the allowance for {workers} workers"
        );
    }

    #[test]
    fn custom_registry_streams_entities_and_edges_for_multiple_languages() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("app.py"), "def demo(): pass\n").expect("write py");
        fs::write(dir.path().join("lib.rs"), "pub fn demo() {}\n").expect("write rs");
        fs::write(dir.path().join("notes.txt"), "hello\n").expect("write txt");

        let spec = crate::query::RequestSpec::new(dir.path());
        let request =
            crate::query::Request::build(&spec, SystemTime::now(), &crate::query::AxisNames::FLAGS)
                .expect("build request");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let roots =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir.path())], request, &delivery)
                .expect("resolve roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");

        let mut registry = StructureRegistry::new();
        registry.register(Box::new(MockExtractor));

        let mut buf = Vec::new();
        let report = capture
            .write_graph_with_registry(
                &GraphExportOptions::structure(),
                &registry,
                GraphEncoding::Document,
                &mut buf,
            )
            .expect("write graph");

        assert!(report.status.is_complete());
        assert_eq!(report.coverage.admitted_files, 2);
        assert_eq!(report.coverage.inapplicable_files, 1);
        assert_eq!(report.coverage.entities, 2);
        assert_eq!(report.coverage.relations, 2);

        let doc: Value = serde_json::from_slice(&buf).expect("valid json");
        assert_eq!(doc["schema"], "fdu.graph/1");
        assert_eq!(doc["inventory"]["producers"][0]["id"], "mock-polyglot");
        assert_eq!(doc["edges"].as_array().map(Vec::len), Some(2));
        assert_eq!(doc["summary"]["complete"], Value::Bool(true));
    }

    #[test]
    fn classifies_non_utf8_bom_and_binary_sources_as_unsupported_not_io_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("bad_utf8.py"), [0xff, 0xfe, b'x']).expect("write invalid utf8");
        fs::write(dir.path().join("utf16.rs"), [0xff, 0xfe, b'f', 0, b'n', 0]).expect("write bom");
        fs::write(dir.path().join("binary.py"), b"def a():\x00pass\n").expect("write nul");

        let spec = crate::query::RequestSpec::new(dir.path());
        let request =
            crate::query::Request::build(&spec, SystemTime::now(), &crate::query::AxisNames::FLAGS)
                .expect("build request");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let roots =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir.path())], request, &delivery)
                .expect("resolve roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");

        let mut registry = StructureRegistry::new();
        registry.register(Box::new(MockExtractor));

        let mut buf = Vec::new();
        let report = capture
            .write_graph_with_registry(
                &GraphExportOptions::structure(),
                &registry,
                GraphEncoding::Document,
                &mut buf,
            )
            .expect("write graph");

        assert!(!report.status.is_complete());
        assert_eq!(report.coverage.unsupported_files, 3);
        assert_eq!(report.coverage.io_error_files, 0);

        let doc: Value = serde_json::from_slice(&buf).expect("valid json");
        assert_eq!(doc["summary"]["coverage"]["unsupported_files"], Value::from(3));
        assert_eq!(doc["summary"]["coverage"]["unread_files"], Value::from(0));
    }

    struct BadCustomExtractor;

    impl StructureExtractor for BadCustomExtractor {
        fn id(&self) -> &'static str {
            "bad-custom"
        }

        fn version(&self) -> u16 {
            1
        }

        fn languages(&self) -> &'static [StructureLanguage] {
            &[StructureLanguage::Python, StructureLanguage::Rust]
        }

        fn extract(
            &self,
            language: StructureLanguage,
            _source: &[u8],
            _limits: &ExtractionLimits,
        ) -> FileOutcome {
            if language == StructureLanguage::Python {
                // Violates parent < idx (self-cycle).
                let bad = StructureEntity::new(
                    EntityKind::Function,
                    "cycle",
                    Some(0),
                    ByteSpan::new(0, 1),
                    ByteSpan::new(0, 1),
                    LineSpan::new(1, 1),
                    Vec::new(),
                );
                FileOutcome::Admitted(FileStructure::new(language, vec![bad], Vec::new()))
            } else {
                // Violates per-file entity limit (caller sets max_entities_per_file = 1).
                let e1 = StructureEntity::new(
                    EntityKind::Function,
                    "a",
                    None,
                    ByteSpan::new(0, 1),
                    ByteSpan::new(0, 1),
                    LineSpan::new(1, 1),
                    Vec::new(),
                );
                let e2 = StructureEntity::new(
                    EntityKind::Function,
                    "b",
                    None,
                    ByteSpan::new(0, 1),
                    ByteSpan::new(0, 1),
                    LineSpan::new(1, 1),
                    Vec::new(),
                );
                FileOutcome::Admitted(FileStructure::new(language, vec![e1, e2], Vec::new()))
            }
        }
    }

    #[test]
    fn enforces_per_file_limits_and_parent_bounds_for_custom_extractors() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("cycle.py"), "def cycle(): pass\n").expect("write py");
        fs::write(dir.path().join("many.rs"), "fn a() {} fn b() {}\n").expect("write rs");

        let spec = crate::query::RequestSpec::new(dir.path());
        let request =
            crate::query::Request::build(&spec, SystemTime::now(), &crate::query::AxisNames::FLAGS)
                .expect("build request");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let roots =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir.path())], request, &delivery)
                .expect("resolve roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");

        let mut registry = StructureRegistry::new();
        registry.register(Box::new(BadCustomExtractor));

        let options = GraphExportOptions::structure()
            .with_limits(ExtractionLimits::default().with_per_file_limits(1, 10));
        let mut buf = Vec::new();
        let report = capture
            .write_graph_with_registry(&options, &registry, GraphEncoding::Document, &mut buf)
            .expect("write graph");

        assert!(!report.status.is_complete());
        assert_eq!(report.coverage.admitted_files, 0);
        assert_eq!(report.coverage.unsupported_files, 1);
        assert_eq!(report.coverage.capped_files, 1);
        assert_eq!(report.coverage.entities, 0);
    }

    struct BadRelExtractor;

    impl StructureExtractor for BadRelExtractor {
        fn id(&self) -> &'static str {
            "bad-rel"
        }
        fn version(&self) -> u16 {
            1
        }
        fn languages(&self) -> &'static [StructureLanguage] {
            &[StructureLanguage::Python]
        }
        fn extract(
            &self,
            language: StructureLanguage,
            _source: &[u8],
            _limits: &ExtractionLimits,
        ) -> FileOutcome {
            let rel =
                StructureRelation::new(RelationKind::Imports, Some(99), "os", ByteSpan::new(0, 1));
            FileOutcome::Admitted(FileStructure::new(language, Vec::new(), vec![rel]))
        }
    }

    #[test]
    fn validates_options_counts_attempted_files_and_rejects_bad_relation_source() {
        let empty = StructureRegistry::new();
        assert!(GraphExportOptions::structure().validate(&empty).is_err());
        assert!(GraphExportOptions::metadata().validate(&empty).is_ok());
        assert!(
            GraphExportOptions::metadata()
                .with_languages(vec![StructureLanguage::Rust])
                .validate(&empty)
                .is_err()
        );

        let mut reg = StructureRegistry::new();
        reg.register(Box::new(MockExtractor));
        assert!(GraphExportOptions::structure().with_languages(Vec::new()).validate(&reg).is_err());
        assert!(
            GraphExportOptions::structure()
                .with_languages(vec![StructureLanguage::Lean])
                .validate(&reg)
                .is_err()
        );

        // `max_total_files` bounds attempted files even when none are admitted.
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("a.py"), [0xff, 0xfe, b'a']).expect("write bad 1");
        fs::write(dir.path().join("b.py"), [0xff, 0xfe, b'b']).expect("write bad 2");
        fs::write(dir.path().join("c.py"), [0xff, 0xfe, b'c']).expect("write bad 3");

        let spec = crate::query::RequestSpec::new(dir.path());
        let request =
            crate::query::Request::build(&spec, SystemTime::now(), &crate::query::AxisNames::FLAGS)
                .expect("build request");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let roots =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir.path())], request, &delivery)
                .expect("resolve roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");

        let options = GraphExportOptions::structure()
            .with_limits(ExtractionLimits::default().with_total_limits(1, 100, 100));
        let mut buf = Vec::new();
        let report = capture
            .write_graph_with_registry(&options, &reg, GraphEncoding::Document, &mut buf)
            .expect("write graph");
        assert_eq!(report.coverage.unsupported_files, 1);
        assert_eq!(report.coverage.capped_files, 2);

        // Out-of-bounds relation source fails closed as unsupported.
        let dir2 = tempfile::tempdir().expect("tempdir2");
        fs::write(dir2.path().join("ok.py"), "import os\n").expect("write ok");
        let spec2 = crate::query::RequestSpec::new(dir2.path());
        let req2 = crate::query::Request::build(
            &spec2,
            SystemTime::now(),
            &crate::query::AxisNames::FLAGS,
        )
        .expect("req2");
        let roots2 =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir2.path())], req2, &delivery)
                .expect("roots2");
        let capture2 = prepare_capture(&roots2, &delivery).expect("cap2");
        let mut bad_reg = StructureRegistry::new();
        bad_reg.register(Box::new(BadRelExtractor));
        let mut buf2 = Vec::new();
        let bad_rel_report = capture2
            .write_graph_with_registry(
                &GraphExportOptions::structure(),
                &bad_reg,
                GraphEncoding::Document,
                &mut buf2,
            )
            .expect("write2");
        assert_eq!(bad_rel_report.coverage.admitted_files, 0);
        assert_eq!(bad_rel_report.coverage.unsupported_files, 1);
    }

    #[test]
    fn parallel_windowed_export_is_deterministic_across_windows_and_respects_caps_and_overrides() {
        let dir = tempfile::tempdir().expect("tempdir");
        // Write 96 files (> max window size of 32) spanning multiple languages,
        // inapplicable files, and an invalid UTF-8 file to exercise multi-window batching.
        for i in 0..80 {
            let name = format!("mod_{i:03}.rs");
            let src = format!("use std::fmt;\npub fn func_{i}() -> usize {{ {i} }}\n");
            fs::write(dir.path().join(name), src).expect("write rs");
        }
        for i in 0..8 {
            let name = format!("script_{i:02}.py");
            let src = format!("import os\ndef py_func_{i}():\n    return {i}\n");
            fs::write(dir.path().join(name), src).expect("write py");
        }
        for i in 0..6 {
            let name = format!("note_{i:02}.txt");
            fs::write(dir.path().join(name), "plain text\n").expect("write txt");
        }
        fs::write(dir.path().join("z_bad.py"), [0xff, 0xfe, b'x']).expect("write bad utf8");
        fs::write(dir.path().join("z_nul.rs"), b"fn x() {\x00}\n").expect("write nul");

        let spec = crate::query::RequestSpec::new(dir.path());
        let request =
            crate::query::Request::build(&spec, SystemTime::now(), &crate::query::AxisNames::FLAGS)
                .expect("build request");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let roots =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir.path())], request, &delivery)
                .expect("resolve roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");

        // 1. Custom registry override on `StructureRegistry::builtin()` must take precedence
        //    over built-in fast-path workers.
        let mut custom = StructureRegistry::builtin();
        custom.register(Box::new(MockExtractor));
        let fixed_time = SystemTime::UNIX_EPOCH;
        let opts = GraphExportOptions::structure()
            .with_languages(vec![StructureLanguage::Python, StructureLanguage::Rust]);

        let mut run1 = Vec::new();
        let rep1 = write_structure_capture(
            &capture,
            &opts,
            &custom,
            GraphEncoding::Document,
            &mut run1,
            fixed_time,
        )
        .expect("run1");
        let mut run2 = Vec::new();
        let rep2 = write_structure_capture(
            &capture,
            &opts,
            &custom,
            GraphEncoding::Document,
            &mut run2,
            fixed_time,
        )
        .expect("run2");
        assert_eq!(run1, run2, "parallel multi-window graph export must be byte-deterministic");
        assert_eq!(rep1.coverage, rep2.coverage);
        assert_eq!(rep1.coverage.admitted_files, 88);
        assert_eq!(rep1.coverage.unsupported_files, 2);
        assert_eq!(rep1.coverage.inapplicable_files, 6);
        let doc: Value = serde_json::from_slice(&run1).expect("json");
        assert_eq!(doc["inventory"]["producers"][0]["id"], "mock-polyglot");

        // 2. `max_total_files` cap mid-window must admit the exact deterministic prefix.
        let capped_opts = opts
            .clone()
            .with_limits(ExtractionLimits::default().with_total_limits(25, 10_000, 10_000));
        let mut cap1 = Vec::new();
        let cap_rep1 = write_structure_capture(
            &capture,
            &capped_opts,
            &custom,
            GraphEncoding::Document,
            &mut cap1,
            fixed_time,
        )
        .expect("cap1");
        let mut cap2 = Vec::new();
        let cap_rep2 = write_structure_capture(
            &capture,
            &capped_opts,
            &custom,
            GraphEncoding::Document,
            &mut cap2,
            fixed_time,
        )
        .expect("cap2");
        assert_eq!(cap1, cap2);
        assert_eq!(cap_rep1.coverage, cap_rep2.coverage);
        assert_eq!(cap_rep1.coverage.admitted_files, 25);
        assert_eq!(cap_rep1.coverage.capped_files, 65);
    }

    #[cfg(feature = "structure")]
    #[test]
    fn builtin_parallel_export_covers_all_five_languages_deterministically() {
        let dir = tempfile::tempdir().expect("tempdir");
        for i in 0..20 {
            fs::write(
                dir.path().join(format!("a_{i:02}.rs")),
                format!("use std::io;\npub struct S{i};\npub fn f{i}() {{}}\n"),
            )
            .expect("write rs");
            fs::write(
                dir.path().join(format!("b_{i:02}.ts")),
                format!(
                    "import {{ x }} from './m';\nexport function g{i}(): number {{ return {i}; }}\n"
                ),
            )
            .expect("write ts");
            fs::write(
                dir.path().join(format!("c_{i:02}.py")),
                format!("import sys\ndef h{i}():\n    return {i}\n"),
            )
            .expect("write py");
            fs::write(
                dir.path().join(format!("d_{i:02}.lean")),
                format!(
                    "import Init\n-- line comment\n/- block comment -/\ndef l{i} : Nat := {i}\n"
                ),
            )
            .expect("write lean");
        }

        let spec = crate::query::RequestSpec::new(dir.path());
        let request =
            crate::query::Request::build(&spec, SystemTime::now(), &crate::query::AxisNames::FLAGS)
                .expect("build request");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let roots =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir.path())], request, &delivery)
                .expect("resolve roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");
        let registry = StructureRegistry::builtin();
        let fixed_time = SystemTime::UNIX_EPOCH;

        let mut out1 = Vec::new();
        let rep1 = write_structure_capture(
            &capture,
            &GraphExportOptions::structure(),
            &registry,
            GraphEncoding::Document,
            &mut out1,
            fixed_time,
        )
        .expect("out1");
        let mut out2 = Vec::new();
        let rep2 = write_structure_capture(
            &capture,
            &GraphExportOptions::structure(),
            &registry,
            GraphEncoding::Document,
            &mut out2,
            fixed_time,
        )
        .expect("out2");
        assert_eq!(out1, out2);
        assert_eq!(rep1.coverage, rep2.coverage);
        assert!(rep1.status.is_complete());
        assert_eq!(rep1.coverage.admitted_files, 80);
        assert_eq!(rep1.coverage.entities, 100);
        assert_eq!(rep1.coverage.relations, 80);
    }

    struct PanickingExtractor;

    impl StructureExtractor for PanickingExtractor {
        fn id(&self) -> &'static str {
            "panicking-extractor"
        }
        fn version(&self) -> u16 {
            1
        }
        fn languages(&self) -> &'static [StructureLanguage] {
            &[StructureLanguage::Python]
        }
        fn extract(
            &self,
            _language: StructureLanguage,
            source: &[u8],
            _limits: &ExtractionLimits,
        ) -> FileOutcome {
            assert!(!source.starts_with(b"# BOOM"), "simulated custom extractor panic");
            FileOutcome::Admitted(FileStructure::new(
                StructureLanguage::Python,
                Vec::new(),
                Vec::new(),
            ))
        }
    }

    struct FailAfterBytes {
        remaining: usize,
    }

    impl Write for FailAfterBytes {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "simulated write failure"));
            }
            let take = buf.len().min(self.remaining);
            self.remaining -= take;
            Ok(take)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn parallel_pipeline_propagates_worker_panic_and_early_write_errors_without_deadlock() {
        let dir = tempfile::tempdir().expect("tempdir");
        for i in 0..40 {
            let content = if i == 5 { "# BOOM\n" } else { "def ok(): pass\n" };
            fs::write(dir.path().join(format!("p_{i:02}.py")), content).expect("write py");
        }

        let spec = crate::query::RequestSpec::new(dir.path());
        let request =
            crate::query::Request::build(&spec, SystemTime::now(), &crate::query::AxisNames::FLAGS)
                .expect("build request");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let roots =
            crate::query::RootsRequest::resolve(&[PathBuf::from(dir.path())], request, &delivery)
                .expect("resolve roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");

        // 1. Worker panic must terminate promptly and propagate via thread::scope (never hang).
        let mut panic_reg = StructureRegistry::new();
        panic_reg.register(Box::new(PanickingExtractor));
        let panic_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut buf = Vec::new();
            let _ = capture.write_graph_with_registry(
                &GraphExportOptions::structure(),
                &panic_reg,
                GraphEncoding::Document,
                &mut buf,
            );
        }));
        assert!(panic_result.is_err(), "worker panic must propagate cleanly without deadlocking");

        // 2. Early write failure mid-window must return BrokenPipe promptly without hanging.
        let mut ok_reg = StructureRegistry::new();
        ok_reg.register(Box::new(MockExtractor));
        let mut failing = FailAfterBytes { remaining: 512 };
        let err = capture
            .write_graph_with_registry(
                &GraphExportOptions::structure(),
                &ok_reg,
                GraphEncoding::JsonLines,
                &mut failing,
            )
            .expect_err("truncated writer must return error");
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);

        // 3. `max_total_files == 0` exercises zero-worker path and marks every matching file capped.
        let zero_opts = GraphExportOptions::structure()
            .with_limits(ExtractionLimits::default().with_total_limits(0, 100, 100));
        let mut out = Vec::new();
        let zero_rep = capture
            .write_graph_with_registry(&zero_opts, &ok_reg, GraphEncoding::Document, &mut out)
            .expect("zero limit export");
        assert_eq!(zero_rep.coverage.admitted_files, 0);
        assert_eq!(zero_rep.coverage.capped_files, 40);
    }

    struct CountingExtractor {
        calls: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl StructureExtractor for CountingExtractor {
        fn id(&self) -> &'static str {
            "counting-extractor"
        }
        fn version(&self) -> u16 {
            1
        }
        fn languages(&self) -> &'static [StructureLanguage] {
            &[StructureLanguage::Python, StructureLanguage::Rust, StructureLanguage::Lean]
        }
        fn extract(
            &self,
            language: StructureLanguage,
            source: &[u8],
            _limits: &ExtractionLimits,
        ) -> FileOutcome {
            self.calls.fetch_add(1, Ordering::Relaxed);
            if source.starts_with(b"SYNTAX_ERR") {
                return FileOutcome::ParseError("synthetic parse error".to_owned());
            }
            let entity = StructureEntity::new(
                EntityKind::Function,
                format!("fn_{}", language.as_str()),
                None,
                ByteSpan::new(0, source.len()),
                ByteSpan::new(0, source.len().min(4)),
                LineSpan::new(1, 1),
                Vec::new(),
            );
            FileOutcome::Admitted(FileStructure::new(language, vec![entity], Vec::new()))
        }
    }

    fn verify_complete_envelope(bytes: &[u8], encoding: GraphEncoding) -> Result<Value, String> {
        if bytes.is_empty() {
            return Err("empty stream".to_owned());
        }
        let doc: Value = match encoding {
            GraphEncoding::Document => {
                serde_json::from_slice(bytes).map_err(|e| format!("invalid JSON document: {e}"))?
            }
            GraphEncoding::JsonLines => {
                let text = std::str::from_utf8(bytes).map_err(|e| format!("invalid UTF-8: {e}"))?;
                let mut header: Option<Value> = None;
                let mut summary: Option<Value> = None;
                let mut nodes = Vec::new();
                let mut edges = Vec::new();
                for (lineno, line) in text.lines().enumerate() {
                    let row: Value = serde_json::from_str(line)
                        .map_err(|e| format!("malformed JSONL line {}: {e}", lineno + 1))?;
                    match row.get("record").and_then(Value::as_str) {
                        Some("header") => {
                            if header.is_some() {
                                return Err("duplicate header record".to_owned());
                            }
                            header = Some(row);
                        }
                        Some("node") => {
                            if header.is_none() || summary.is_some() {
                                return Err("node out of order".to_owned());
                            }
                            nodes.push(row["node"].clone());
                        }
                        Some("edge") => {
                            if header.is_none() || summary.is_some() {
                                return Err("edge out of order".to_owned());
                            }
                            edges.push(row["edge"].clone());
                        }
                        Some("summary") => {
                            if summary.is_some() {
                                return Err("duplicate summary record".to_owned());
                            }
                            summary = Some(row["summary"].clone());
                        }
                        other => return Err(format!("unexpected record kind: {other:?}")),
                    }
                }
                let header = header.ok_or_else(|| "missing header record".to_owned())?;
                let summary =
                    summary.ok_or_else(|| "missing terminal summary record".to_owned())?;
                serde_json::json!({
                    "schema": header["schema"],
                    "inventory": header["inventory"],
                    "nodes": nodes,
                    "edges": edges,
                    "summary": summary,
                })
            }
        };
        let schema = doc["schema"].as_str().ok_or_else(|| "missing schema".to_owned())?;
        if schema != crate::graph::GRAPH_SCHEMA && schema != crate::graph::GRAPH_SCHEMA_V2 {
            return Err(format!("unsupported schema: {schema}"));
        }
        let nodes = doc["nodes"].as_array().ok_or_else(|| "missing nodes array".to_owned())?;
        let edges = doc["edges"].as_array().ok_or_else(|| "missing edges array".to_owned())?;
        let summary = doc.get("summary").ok_or_else(|| "missing summary".to_owned())?;
        if summary["nodes"].as_u64() != Some(nodes.len() as u64) {
            return Err(format!(
                "node count mismatch: summary={}, actual={}",
                summary["nodes"],
                nodes.len()
            ));
        }
        if summary["edges"].as_u64() != Some(edges.len() as u64) {
            return Err(format!(
                "edge count mismatch: summary={}, actual={}",
                summary["edges"],
                edges.len()
            ));
        }
        let mut seen = BTreeSet::new();
        for node in nodes {
            let key = node["key"].as_str().ok_or_else(|| "node missing key".to_owned())?;
            if let Some(parent) = node.get("parent").and_then(Value::as_str)
                && !seen.contains(parent)
            {
                return Err(format!("node '{key}' references unseen parent '{parent}'"));
            }
            if !seen.insert(key.to_owned()) {
                return Err(format!("duplicate node key '{key}'"));
            }
        }
        for edge in edges {
            let source = edge["source"].as_str().ok_or_else(|| "edge missing source".to_owned())?;
            if !seen.contains(source) {
                return Err(format!("edge references unseen source '{source}'"));
            }
        }
        Ok(doc)
    }

    #[test]
    fn filtered_graph_v2_all_ignore_modes_prune_and_count_actual_parses() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(".gitignore"), "ignored_dir/\n*.tmp.py\n").expect("gitignore");
        fs::create_dir_all(dir.path().join("src/sub")).expect("src/sub");
        fs::create_dir_all(dir.path().join("ignored_dir")).expect("ignored_dir");
        fs::write(dir.path().join("src/app.py"), "def app(): pass\n").expect("app");
        fs::write(dir.path().join("src/sub/util.py"), "def util(): pass\n").expect("util");
        fs::write(dir.path().join("ignored_dir/gen.py"), "def gen(): pass\n").expect("gen");
        fs::write(dir.path().join("notes.tmp.py"), "def tmp(): pass\n").expect("tmp");

        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let run = |ignored: Option<&str>| {
            let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let mut reg = StructureRegistry::new();
            reg.register(Box::new(CountingExtractor { calls: Arc::clone(&calls) }));
            let mut spec = crate::query::RequestSpec::new(dir.path());
            spec.read.ignored = ignored;
            let request = crate::query::Request::build(
                &spec,
                SystemTime::UNIX_EPOCH,
                &crate::query::AxisNames::FLAGS,
            )
            .expect("build");
            let roots = crate::query::RootsRequest::resolve(
                &[dir.path().to_path_buf()],
                request,
                &delivery,
            )
            .expect("roots");
            let capture = prepare_capture(&roots, &delivery).expect("capture");
            let mut doc_bytes = Vec::new();
            let rep = capture
                .write_graph_with_registry(
                    &GraphExportOptions::structure(),
                    &reg,
                    GraphEncoding::Document,
                    &mut doc_bytes,
                )
                .expect("write json");
            let json_calls = calls.load(Ordering::Relaxed);
            let mut stream_bytes = Vec::new();
            let _ = capture
                .write_graph_with_registry(
                    &GraphExportOptions::structure(),
                    &reg,
                    GraphEncoding::JsonLines,
                    &mut stream_bytes,
                )
                .expect("write jsonl");
            assert_eq!(calls.load(Ordering::Relaxed), json_calls * 2);
            let doc =
                verify_complete_envelope(&doc_bytes, GraphEncoding::Document).expect("valid json");
            let doc_l = verify_complete_envelope(&stream_bytes, GraphEncoding::JsonLines)
                .expect("valid jsonl");
            assert_eq!(doc["nodes"], doc_l["nodes"]);
            assert_eq!(doc["edges"], doc_l["edges"]);
            assert_eq!(doc["summary"], doc_l["summary"]);
            (rep, doc, json_calls)
        };

        // 1. Default include -> fdu.graph/1 byte-compatible, parses all 4 .py files.
        let (rep_inc, doc_inc, calls_inc) = run(None);
        assert_eq!(rep_inc.schema, GraphSchemaVersion::V1);
        assert_eq!(doc_inc["schema"], "fdu.graph/1");
        assert_eq!(calls_inc, 4);
        assert_eq!(rep_inc.coverage.admitted_files, 4);

        // 2. --ignored=exclude -> fdu.graph/2, prunes ignored_dir/ & notes.tmp.py, parses ONLY 2 files!
        let (rep_exc, doc_exc, calls_exc) = run(Some("exclude"));
        assert_eq!(rep_exc.schema, GraphSchemaVersion::V2);
        assert_eq!(doc_exc["schema"], "fdu.graph/2");
        assert_eq!(calls_exc, 2, "must never open or parse ignored files");
        assert_eq!(rep_exc.coverage.admitted_files, 2);
        assert_eq!(doc_exc["inventory"]["scope"]["population"], "exclude");
        assert_eq!(doc_exc["inventory"]["scope"]["selection"], "filtered");
        let file_paths: Vec<&str> = doc_exc["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|n| n["kind"] == "file")
            .map(|n| n["portable_path"].as_str().expect("portable_path"))
            .collect();
        assert_eq!(file_paths, vec![".gitignore", "src/app.py", "src/sub/util.py"]);

        // 3. --ignored=only -> fdu.graph/2, parses ONLY the 2 ignored .py files; root is structural_context!
        let (rep_only, doc_only, calls_only) = run(Some("only"));
        assert_eq!(rep_only.schema, GraphSchemaVersion::V2);
        assert_eq!(doc_only["schema"], "fdu.graph/2");
        assert_eq!(calls_only, 2, "must parse only ignored files");
        assert_eq!(rep_only.coverage.admitted_files, 2);
        let root_node = doc_only["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .find(|n| n["key"] == "d:r0:u:")
            .expect("root ancestor emitted");
        assert_eq!(root_node["selected"], false);
        assert_eq!(root_node["structural_context"], true);
        let only_files: Vec<&str> = doc_only["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|n| n["kind"] == "file")
            .map(|n| n["portable_path"].as_str().expect("portable_path"))
            .collect();
        assert_eq!(only_files, vec!["ignored_dir/gen.py", "notes.tmp.py"]);
    }

    #[test]
    fn filtered_graph_v2_refused_controls_include_globs_stale_capture_and_metadata_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(".gitignore"), "skip/\n").expect("gitignore");
        fs::create_dir_all(dir.path().join("pkg/sub")).expect("pkg/sub");
        fs::create_dir_all(dir.path().join("docs")).expect("docs");
        fs::write(dir.path().join("pkg/sub/mod.py"), "def m(): pass\n").expect("mod");
        fs::write(dir.path().join("pkg/sub/Spec.hlean"), "def h := 1\n").expect("hlean");
        fs::write(dir.path().join("docs/readme.md"), "# docs\n").expect("md");

        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);

        // 1. Include glob under non-matching ancestor directories -> lazy structural_context dirs,
        //    zero docs/ nodes emitted, metadata-only filtered export detects `.hlean` -> `lean`.
        let spec = crate::query::RequestSpec::new(dir.path());
        let request = crate::query::Request::build(
            &spec,
            SystemTime::UNIX_EPOCH,
            &crate::query::AxisNames::FLAGS,
        )
        .expect("build");
        let roots =
            crate::query::RootsRequest::resolve(&[dir.path().to_path_buf()], request, &delivery)
                .expect("roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");

        let mut include_filter = Filter::default();
        include_filter.include.push(crate::query::Pattern::parse("*.py").expect("py glob"));
        include_filter.include.push(crate::query::Pattern::parse("*.hlean").expect("hlean glob"));

        let mut meta_bytes = Vec::new();
        let meta_rep = capture
            .write_graph(
                &GraphExportOptions::metadata().with_filter(include_filter.clone()),
                GraphEncoding::Document,
                &mut meta_bytes,
            )
            .expect("filtered metadata graph");
        assert_eq!(meta_rep.schema, GraphSchemaVersion::V2);
        let meta_doc =
            verify_complete_envelope(&meta_bytes, GraphEncoding::Document).expect("valid v2");
        let nodes = meta_doc["nodes"].as_array().expect("nodes");
        assert!(!nodes.iter().any(|n| n["portable_path"] == "docs"), "unmatched dir omitted");
        let pkg_node =
            nodes.iter().find(|n| n["portable_path"] == "pkg").expect("structural ancestor");
        assert_eq!(pkg_node["selected"], false);
        assert_eq!(pkg_node["structural_context"], true);
        let hlean_node =
            nodes.iter().find(|n| n["portable_path"] == "pkg/sub/Spec.hlean").expect("hlean");
        assert_eq!(hlean_node["selected"], true);
        assert_eq!(hlean_node["language"], "lean");
        assert_eq!(hlean_node["extraction"], Value::Null);
        assert_eq!(meta_doc["summary"]["coverage"]["structural_context_dirs"], 3); // "", "pkg", "pkg/sub"
        assert_eq!(meta_doc["summary"]["coverage"]["selected_files"], 2);

        // 2. Refused controls (`budget = 0`) under `--ignored=exclude`: controls_complete is false
        //    and files whose ignore status is unknown are never falsely admitted.
        let mut refused_spec = crate::query::RequestSpec::new(dir.path());
        refused_spec.control_budget = Some("0");
        refused_spec.read.ignored = Some("exclude");
        let refused_req = crate::query::Request::build(
            &refused_spec,
            SystemTime::UNIX_EPOCH,
            &crate::query::AxisNames::FLAGS,
        )
        .expect("build refused");
        let refused_roots = crate::query::RootsRequest::resolve(
            &[dir.path().to_path_buf()],
            refused_req,
            &delivery,
        )
        .expect("roots");
        let refused_cap = prepare_capture(&refused_roots, &delivery).expect("capture");
        let mut refused_bytes = Vec::new();
        let refused_export = refused_cap
            .write_graph(
                &GraphExportOptions::metadata(),
                GraphEncoding::Document,
                &mut refused_bytes,
            )
            .expect("write refused");
        assert!(!refused_export.status.controls_complete);
        assert!(!refused_export.status.is_complete());
        let refused_doc =
            verify_complete_envelope(&refused_bytes, GraphEncoding::Document).expect("valid");
        assert_eq!(refused_doc["summary"]["complete"], false);
        assert_eq!(refused_doc["summary"]["coverage"]["selected_files"], 0);

        // 3. Stale cached capture with filtered export preserves cache_only/stale provenance.
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let mut warm_delivery = crate::query::Delivery::new(CachePolicy::On, None);
        warm_delivery.cache_dir = Some(cache_dir.path().to_path_buf());
        let warm_req = crate::query::Request::build(
            &crate::query::RequestSpec::new(dir.path()),
            SystemTime::UNIX_EPOCH,
            &crate::query::AxisNames::FLAGS,
        )
        .expect("warm req");
        let warm_roots = crate::query::RootsRequest::resolve(
            &[dir.path().to_path_buf()],
            warm_req.clone(),
            &warm_delivery,
        )
        .expect("warm roots");
        let mut warm_cap = prepare_capture(&warm_roots, &warm_delivery).expect("warm cap");
        warm_cap.take_pending_save().join().expect("save cache");

        let mut stale_delivery = crate::query::Delivery::new(CachePolicy::Auto, None);
        stale_delivery.cache_dir = Some(cache_dir.path().to_path_buf());
        stale_delivery.stale_ok = true;
        let stale_roots = crate::query::RootsRequest::resolve(
            &[dir.path().to_path_buf()],
            warm_req,
            &stale_delivery,
        )
        .expect("stale roots");
        let stale_cap = prepare_capture(&stale_roots, &stale_delivery).expect("stale cap");
        let mut stale_bytes = Vec::new();
        stale_cap
            .write_graph(
                &GraphExportOptions::metadata().with_filter(include_filter),
                GraphEncoding::Document,
                &mut stale_bytes,
            )
            .expect("stale filtered graph");
        let stale_doc =
            verify_complete_envelope(&stale_bytes, GraphEncoding::Document).expect("valid stale");
        assert_eq!(stale_doc["inventory"]["roots"][0]["provenance"]["source"], "cache_only");
        assert_eq!(stale_doc["inventory"]["roots"][0]["provenance"]["freshness"], "stale");
    }

    #[test]
    fn narrow_only_export_filter_rejects_widening_and_contradictory_options() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("src/nested")).expect("src/nested");
        fs::create_dir_all(dir.path().join("docs")).expect("docs");
        fs::write(dir.path().join("src/nested/a.py"), "x = 1\n").expect("a.py");

        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let reg = StructureRegistry::new();

        // Capture with `ignored=exclude`, `subtree=src`, `min_size=10`, `kinds=file`.
        let mut spec = crate::query::RequestSpec::new(dir.path());
        spec.read.ignored = Some("exclude");
        spec.read.subtree = Some("src");
        spec.read.min_size = Some("10");
        spec.read.kinds = Some("file");
        let req = crate::query::Request::build(
            &spec,
            SystemTime::UNIX_EPOCH,
            &crate::query::AxisNames::FLAGS,
        )
        .expect("req");
        let roots =
            crate::query::RootsRequest::resolve(&[dir.path().to_path_buf()], req, &delivery)
                .expect("roots");
        let cap = prepare_capture(&roots, &delivery).expect("cap");

        // Contradictory ignored mode.
        let bad_ign = Filter { ignored: IgnoredEntries::Only, ..Filter::default() };
        assert!(
            GraphExportOptions::metadata()
                .with_filter(bad_ign)
                .validate_for_capture(&cap, &reg)
                .is_err()
        );

        // Widening subtree outside capture subtree.
        let bad_sub = Filter {
            subtree: Some(crate::query::SubtreeScope::new(crate::EntryPath::native("docs"))),
            ..Filter::default()
        };
        assert!(
            GraphExportOptions::metadata()
                .with_filter(bad_sub)
                .validate_for_capture(&cap, &reg)
                .is_err()
        );

        // Widening min_size below capture min_size.
        let bad_size = Filter { min_size: Some(5), ..Filter::default() };
        assert!(
            GraphExportOptions::metadata()
                .with_filter(bad_size)
                .validate_for_capture(&cap, &reg)
                .is_err()
        );

        // Widening kinds beyond capture kinds.
        let bad_kind = Filter { kinds: vec![EntryKind::Dir], ..Filter::default() };
        assert!(
            GraphExportOptions::metadata()
                .with_filter(bad_kind)
                .validate_for_capture(&cap, &reg)
                .is_err()
        );

        // Explicit V1 on filtered capture is refused.
        assert!(
            GraphExportOptions::metadata()
                .with_schema_version(GraphSchemaVersion::V1)
                .validate_for_capture(&cap, &reg)
                .is_err()
        );

        // include_metrics without content analysis enabled is refused.
        assert!(
            GraphExportOptions::metadata()
                .with_metrics(true)
                .validate_for_capture(&cap, &reg)
                .is_err()
        );

        // Valid narrowing inside capture subtree & min_size succeeds!
        let narrow = Filter {
            subtree: Some(crate::query::SubtreeScope::new(crate::EntryPath::native("src/nested"))),
            min_size: Some(20),
            kinds: vec![EntryKind::File],
            ..Filter::default()
        };
        assert!(
            GraphExportOptions::metadata()
                .with_filter(narrow)
                .validate_for_capture(&cap, &reg)
                .is_ok()
        );

        // Capture with `read_controls = false` refuses export `ignored = Exclude`.
        let mut nocontrols = crate::query::RequestSpec::new(dir.path());
        nocontrols.read_controls = Some(false);
        let nc_req = crate::query::Request::build(
            &nocontrols,
            SystemTime::UNIX_EPOCH,
            &crate::query::AxisNames::FLAGS,
        )
        .expect("nc req");
        let nc_roots =
            crate::query::RootsRequest::resolve(&[dir.path().to_path_buf()], nc_req, &delivery)
                .expect("nc roots");
        let nc_cap = prepare_capture(&nc_roots, &delivery).expect("nc cap");
        let want_exclude = Filter { ignored: IgnoredEntries::Exclude, ..Filter::default() };
        assert!(
            GraphExportOptions::metadata()
                .with_filter(want_exclude)
                .validate_for_capture(&nc_cap, &reg)
                .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn graph_v2_portable_path_collisions_and_reversed_multi_root_join() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root_src = dir.path().join("src");
        let root_aaa = dir.path().join("aaa");
        fs::create_dir_all(root_src.join("a")).expect("src/a");
        fs::create_dir_all(&root_aaa).expect("aaa");

        // Distinct colliding POSIX filenames under `src`: `a/b.py`, `a\b.py`, `a%5Cb.py`, `a%25b.py`.
        fs::write(root_src.join("a/b.py"), "def one(): pass\n").expect("a/b.py");
        fs::write(root_src.join("a\\b.py"), "def two(): pass\n").expect("a\\b.py");
        fs::write(root_src.join("a%5Cb.py"), "def three(): pass\n").expect("a%5Cb.py");
        fs::write(root_src.join("a%25b.py"), "def four(): pass\n").expect("a%25b.py");
        fs::write(root_aaa.join("first.py"), "def first(): pass\n").expect("first.py");

        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let mut spec = crate::query::RequestSpec::new(&root_src);
        spec.read.views = Some("files");
        spec.read.limit = Some("all");
        spec.read.kinds = Some("file");
        let req = crate::query::Request::build(
            &spec,
            SystemTime::UNIX_EPOCH,
            &crate::query::AxisNames::FLAGS,
        )
        .expect("req");
        // Reversed argument order: `src` at report_position 0, `aaa` at report_position 1!
        let roots = crate::query::RootsRequest::resolve(
            &[root_src.clone(), root_aaa.clone()],
            req,
            &delivery,
        )
        .expect("roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");
        let report = capture.report().expect("report");

        let mut bytes = Vec::new();
        let exp_rep = capture
            .write_graph(
                &GraphExportOptions::metadata().with_schema_version(GraphSchemaVersion::V2),
                GraphEncoding::Document,
                &mut bytes,
            )
            .expect("write v2");
        assert_eq!(exp_rep.schema, GraphSchemaVersion::V2);
        let doc = verify_complete_envelope(&bytes, GraphEncoding::Document).expect("valid");
        assert_eq!(doc["inventory"]["snapshot"], capture.snapshot().to_string());

        // Manifest is sorted canonically: r0 = aaa (report_position 1), r1 = src (report_position 0).
        let inv_roots = doc["inventory"]["roots"].as_array().expect("roots");
        assert_eq!(inv_roots[0]["key"], "r0");
        assert_eq!(inv_roots[0]["report_position"], 1);
        assert_eq!(inv_roots[1]["key"], "r1");
        assert_eq!(inv_roots[1]["report_position"], 0);

        let key_to_pos: BTreeMap<&str, usize> = inv_roots
            .iter()
            .map(|r| {
                (
                    r["key"].as_str().expect("key"),
                    usize::try_from(r["report_position"].as_u64().expect("pos")).expect("usize"),
                )
            })
            .collect();

        let graph_pairs: BTreeSet<(usize, String)> = doc["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|n| n["kind"] == "file")
            .map(|n| {
                let rk = n["root"].as_str().expect("root");
                let pp = n["portable_path"].as_str().expect("portable_path").to_owned();
                assert!(!pp.starts_with('/'), "must remain root-relative, never absolute: {pp}");
                (key_to_pos[rk], pp)
            })
            .collect();

        let crate::query::Section::Files { rows, .. } = &report.sections[0] else {
            panic!("files section");
        };
        let report_pairs: BTreeSet<(usize, String)> =
            rows.iter().map(|r| (r.root, r.portable_path().into_string())).collect();

        assert_eq!(graph_pairs.len(), 5, "all colliding names must remain distinct");
        assert_eq!(
            graph_pairs, report_pairs,
            "graph portable_path must match report FileRow 1-to-1"
        );
    }

    #[test]
    fn single_pass_graph_v2_with_metrics_dialects_dispositions_and_reconciliation() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("a_good.py"), "def ok():\n    return 1\n").expect("good py");
        fs::write(dir.path().join("b_lean.hlean"), "-- comment\ndef h := 1\n").expect("hlean");
        fs::write(dir.path().join("c_bad.py"), "SYNTAX_ERR\n").expect("bad py");
        fs::write(dir.path().join("d_mutated.py"), "def orig(): pass\n").expect("mutated py");
        fs::write(dir.path().join("e_notes.txt"), "plain text line\n").expect("txt");
        fs::write(dir.path().join("z_capped.rs"), "pub fn capped() {}\n").expect("capped rs");

        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut reg = StructureRegistry::new();
        reg.register(Box::new(CountingExtractor { calls }));

        let mut spec = crate::query::RequestSpec::new(dir.path());
        spec.analyze = Some("metrics");
        let req = crate::query::Request::build(
            &spec,
            SystemTime::UNIX_EPOCH,
            &crate::query::AxisNames::FLAGS,
        )
        .expect("req");
        let roots =
            crate::query::RootsRequest::resolve(&[dir.path().to_path_buf()], req, &delivery)
                .expect("roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");
        fs::write(
            dir.path().join("d_mutated.py"),
            "def mutated_after_capture_with_longer_body(): return 99\n",
        )
        .expect("mutate");

        // Cap `max_total_entities = 2`: `a_good.py` (1) + `b_lean.hlean` (2) admitted; `z_capped.rs` capped!
        let opts = GraphExportOptions::structure()
            .with_metrics(true)
            .with_limits(ExtractionLimits::default().with_total_limits(100, 2, 100));

        let mut doc_bytes = Vec::new();
        let rep = capture
            .write_graph_with_registry(&opts, &reg, GraphEncoding::Document, &mut doc_bytes)
            .expect("json");
        let mut stream_bytes = Vec::new();
        let _ = capture
            .write_graph_with_registry(&opts, &reg, GraphEncoding::JsonLines, &mut stream_bytes)
            .expect("jsonl");

        assert_eq!(rep.schema, GraphSchemaVersion::V2);
        let doc =
            verify_complete_envelope(&doc_bytes, GraphEncoding::Document).expect("valid json");
        let doc_l =
            verify_complete_envelope(&stream_bytes, GraphEncoding::JsonLines).expect("valid jsonl");
        assert_eq!(doc["nodes"], doc_l["nodes"]);
        assert_eq!(doc["edges"], doc_l["edges"]);
        assert_eq!(doc["summary"], doc_l["summary"]);

        let files: BTreeMap<&str, &Value> = doc["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|n| n["kind"] == "file")
            .map(|n| (n["portable_path"].as_str().expect("pp"), n))
            .collect();

        assert_eq!(files["a_good.py"]["language"], "python");
        assert_eq!(files["a_good.py"]["extraction"]["disposition"], "admitted");
        assert_eq!(files["a_good.py"]["metrics"]["status"], "present");
        assert_eq!(files["a_good.py"]["metrics"]["lines"]["physical_lines"], 2);
        assert_eq!(files["a_good.py"]["metrics"]["code"]["code_lines"], 2);

        assert_eq!(files["b_lean.hlean"]["language"], "lean");
        assert_eq!(files["b_lean.hlean"]["extraction"]["disposition"], "admitted");
        assert_eq!(files["b_lean.hlean"]["metrics"]["status"], "present");
        assert_eq!(files["b_lean.hlean"]["metrics"]["lines"]["physical_lines"], 2);

        assert_eq!(files["c_bad.py"]["extraction"]["disposition"], "parse_error");
        assert_eq!(files["d_mutated.py"]["extraction"]["disposition"], "unread");
        assert_eq!(files["e_notes.txt"]["language"], Value::Null);
        assert_eq!(files["e_notes.txt"]["extraction"]["disposition"], "inapplicable");
        assert_eq!(files["z_capped.rs"]["language"], "rust");
        assert_eq!(files["z_capped.rs"]["extraction"]["disposition"], "capped");

        // Exact reconciliation invariant across all 6 selected files!
        let cov = &doc["summary"]["coverage"];
        let selected = cov["selected_files"].as_u64().expect("selected_files");
        let sum = cov["admitted_files"].as_u64().expect("admitted_files")
            + cov["inapplicable_files"].as_u64().expect("inapplicable_files")
            + cov["unread_files"].as_u64().expect("unread_files")
            + cov["unsupported_files"].as_u64().expect("unsupported_files")
            + cov["capped_files"].as_u64().expect("capped_files")
            + cov["unreliable_files"].as_u64().expect("unreliable_files");
        assert_eq!(selected, 6);
        assert_eq!(sum, selected, "every selected file must reconcile to exactly one disposition");

        let unit_names: Vec<&str> = cov["units"]
            .as_array()
            .expect("units")
            .iter()
            .map(|u| u["unit"].as_str().expect("unit"))
            .collect();
        assert_eq!(unit_names, vec!["code-structure", "lines", "code", "words"]);
    }

    #[test]
    fn complete_envelope_stream_validation_catches_truncation_missing_summary_and_bad_counts() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("a.py"), "def a(): pass\n").expect("a.py");
        let delivery = crate::query::Delivery::new(CachePolicy::Off, None);
        let req = crate::query::Request::build(
            &crate::query::RequestSpec::new(dir.path()),
            SystemTime::UNIX_EPOCH,
            &crate::query::AxisNames::FLAGS,
        )
        .expect("req");
        let roots =
            crate::query::RootsRequest::resolve(&[dir.path().to_path_buf()], req, &delivery)
                .expect("roots");
        let capture = prepare_capture(&roots, &delivery).expect("capture");
        let mut jsonl = Vec::new();
        capture
            .write_graph(
                &GraphExportOptions::metadata().with_schema_version(GraphSchemaVersion::V2),
                GraphEncoding::JsonLines,
                &mut jsonl,
            )
            .expect("jsonl");

        // Valid baseline passes.
        assert!(verify_complete_envelope(&jsonl, GraphEncoding::JsonLines).is_ok());

        // Empty stream (e.g. exit 2 before header) is rejected.
        assert!(verify_complete_envelope(b"", GraphEncoding::JsonLines).is_err());
        assert!(verify_complete_envelope(b"", GraphEncoding::Document).is_err());

        // Missing terminal summary (truncated before last line) is rejected.
        let text = std::str::from_utf8(&jsonl).expect("utf8");
        let line_count = text.lines().count();
        let mut without_summary = String::new();
        for line in text.lines().take(line_count - 1) {
            without_summary.push_str(line);
            without_summary.push('\n');
        }
        assert!(
            verify_complete_envelope(without_summary.as_bytes(), GraphEncoding::JsonLines).is_err()
        );

        // Malformed JSONL line is rejected.
        let mut malformed = without_summary.clone();
        malformed.push_str("{broken\n");
        assert!(verify_complete_envelope(malformed.as_bytes(), GraphEncoding::JsonLines).is_err());

        // Tampered node count in summary is rejected.
        let tampered = text.replacen("\"nodes\": 2", "\"nodes\": 99", 1);
        assert!(verify_complete_envelope(tampered.as_bytes(), GraphEncoding::JsonLines).is_err());
    }

    struct CacheableCountingExtractor {
        calls: Arc<std::sync::atomic::AtomicUsize>,
        cacheable: bool,
    }

    impl StructureExtractor for CacheableCountingExtractor {
        fn id(&self) -> &'static str {
            if self.cacheable { "cacheable-counter" } else { "uncacheable-counter" }
        }

        fn version(&self) -> u16 {
            1
        }

        fn languages(&self) -> &'static [StructureLanguage] {
            &[StructureLanguage::Python, StructureLanguage::Rust]
        }

        fn is_cacheable(&self) -> bool {
            self.cacheable
        }

        fn extract(
            &self,
            language: StructureLanguage,
            source: &[u8],
            limits: &ExtractionLimits,
        ) -> FileOutcome {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let name = if source.starts_with(b"def v2") { "sym_v2" } else { "sym_v1" };
            let entity = StructureEntity::new(
                EntityKind::Function,
                name,
                None,
                ByteSpan::new(0, source.len()),
                ByteSpan::new(0, source.len().min(4)),
                LineSpan::new(1, 1),
                vec![],
            );
            let entities = vec![entity];
            if let Err(capped) = enforce_per_file_limits(&entities, &[], limits) {
                return capped;
            }
            FileOutcome::Admitted(FileStructure::new(language, entities, vec![]))
        }
    }

    #[test]
    fn structure_cache_warm_hits_verified_read_refusals_safe_merge_and_non_interference() {
        let dir = tempfile::tempdir().expect("dir");
        let cache_dir = tempfile::tempdir().expect("cache_dir");
        fs::write(dir.path().join("a.py"), "def v1():\n    return 1\n").expect("a.py");
        fs::write(dir.path().join("b.rs"), "pub fn v1() -> i32 { 1 }\n").expect("b.rs");

        let make_capture = |policy: CachePolicy, analyze: Option<&str>| {
            let mut spec = crate::query::RequestSpec::new(dir.path());
            spec.analyze = analyze;
            let req = crate::query::Request::build(
                &spec,
                SystemTime::UNIX_EPOCH,
                &crate::query::AxisNames::FLAGS,
            )
            .expect("req");
            let mut delivery = crate::query::Delivery::new(policy, None);
            delivery.cache_dir = Some(cache_dir.path().to_path_buf());
            let roots =
                crate::query::RootsRequest::resolve(&[dir.path().to_path_buf()], req, &delivery)
                    .expect("roots");
            let mut cap = prepare_capture(&roots, &delivery).expect("capture");
            cap.take_pending_save().join().expect("save");
            cap
        };

        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut reg = StructureRegistry::new();
        reg.register(Box::new(CacheableCountingExtractor {
            calls: Arc::clone(&calls),
            cacheable: true,
        }));

        // 1. Cold run with `use_structure_cache = true` parses both files and persists sidecar.
        let cap1 = make_capture(CachePolicy::On, None);
        let opts = GraphExportOptions::structure().with_structure_cache(true);
        let mut out1 = Vec::new();
        let rep1 = cap1
            .write_graph_with_registry(&opts, &reg, GraphEncoding::Document, &mut out1)
            .expect("cold write");
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert_eq!(rep1.coverage.admitted_files, 2);

        // 2. Warm run on unchanged tree makes ZERO extractor calls and matches output!
        let cap2 = make_capture(CachePolicy::Auto, None);
        let mut out2 = Vec::new();
        let rep2 = cap2
            .write_graph_with_registry(&opts, &reg, GraphEncoding::Document, &mut out2)
            .expect("warm write");
        assert_eq!(calls.load(Ordering::Relaxed), 2, "warm hits must skip parsing");
        assert_eq!(rep2.coverage.admitted_files, 2);
        let doc1 = verify_complete_envelope(&out1, GraphEncoding::Document).expect("doc1");
        let doc2 = verify_complete_envelope(&out2, GraphEncoding::Document).expect("doc2");
        assert_eq!(doc1["nodes"], doc2["nodes"]);
        assert_eq!(doc1["edges"], doc2["edges"]);

        // 3. Changed cumulative caps reuse cached per-file records and apply new run cap!
        let capped_opts =
            opts.clone().with_limits(ExtractionLimits::default().with_total_limits(100, 1, 100));
        let mut out_cap = Vec::new();
        let rep_cap = cap2
            .write_graph_with_registry(&capped_opts, &reg, GraphEncoding::Document, &mut out_cap)
            .expect("capped warm write");
        assert_eq!(calls.load(Ordering::Relaxed), 2, "cumulative cap change still hits cache");
        assert_eq!(rep_cap.coverage.admitted_files, 1);
        assert_eq!(rep_cap.coverage.capped_files, 1);

        // 4. Changed per-file policy misses cache and re-extracts!
        let per_file_opts =
            opts.clone().with_limits(ExtractionLimits::default().with_per_file_limits(50, 50));
        let mut out_pf = Vec::new();
        let _ = cap2
            .write_graph_with_registry(&per_file_opts, &reg, GraphEncoding::Document, &mut out_pf)
            .expect("per-file policy miss");
        assert_eq!(calls.load(Ordering::Relaxed), 4, "per-file policy is part of cache key");

        // 5. Verified-read preservation on hit: editing a.py between prepare_capture and
        //    write_graph MUST fail verification and NEVER serve stale cached declarations!
        let cap_mid = make_capture(CachePolicy::Auto, None);
        fs::write(dir.path().join("a.py"), "def v2_changed_after_capture(): return 99\n")
            .expect("edit after capture");
        let mut out_mid = Vec::new();
        let rep_mid = cap_mid
            .write_graph_with_registry(&opts, &reg, GraphEncoding::Document, &mut out_mid)
            .expect("mid-edit write");
        assert_eq!(rep_mid.coverage.io_error_files, 1, "edited file must fail verified read");
        assert_eq!(rep_mid.coverage.admitted_files, 1, "unchanged b.rs still served from cache");
        assert_eq!(calls.load(Ordering::Relaxed), 4, "neither file was blindly re-parsed");

        // 6. Mixed run on new capture re-parses ONLY modified a.py, hitting cache for b.rs,
        //    and filtered export (`*.py`) safely preserves cached b.rs!
        let cap_mixed = make_capture(CachePolicy::Auto, None);
        let py_only_filter = Filter {
            include: vec![crate::query::Pattern::parse("*.py").expect("glob")],
            ..Filter::default()
        };
        let mut filtered_py_buf = Vec::new();
        let rep_py = cap_mixed
            .write_graph_with_registry(
                &opts.clone().with_filter(py_only_filter),
                &reg,
                GraphEncoding::Document,
                &mut filtered_py_buf,
            )
            .expect("filtered py write");
        assert_eq!(calls.load(Ordering::Relaxed), 5, "only edited a.py parsed");
        assert_eq!(rep_py.coverage.admitted_files, 1);

        // Now export full tree again: BOTH updated a.py AND preserved b.rs must hit cache!
        let mut out_full = Vec::new();
        let rep_full = cap_mixed
            .write_graph_with_registry(&opts, &reg, GraphEncoding::Document, &mut out_full)
            .expect("full after filtered merge");
        assert_eq!(
            calls.load(Ordering::Relaxed),
            5,
            "filtered save must preserve unrelated valid cached b.rs"
        );
        assert_eq!(rep_full.coverage.admitted_files, 2);
        let doc_full = verify_complete_envelope(&out_full, GraphEncoding::Document).expect("full");
        assert!(
            doc_full["nodes"].as_array().expect("nodes").iter().any(|n| n["name"] == "sym_v2"),
            "updated a.py declaration persisted"
        );

        // 7. Revoked permissions between prepare_capture and write_graph fail verified read!
        #[cfg(unix)]
        if std::env::var_os("FDU_TEST_ALLOW_NO_PERMISSION_BITS").is_none() {
            use std::os::unix::fs::PermissionsExt;
            let cap_perm = make_capture(CachePolicy::Auto, None);
            let b_path = dir.path().join("b.rs");
            fs::set_permissions(&b_path, fs::Permissions::from_mode(0o000)).expect("chmod 000");
            let mut out_perm = Vec::new();
            let rep_perm = cap_perm
                .write_graph_with_registry(&opts, &reg, GraphEncoding::Document, &mut out_perm)
                .expect("perm write");
            fs::set_permissions(&b_path, fs::Permissions::from_mode(0o644)).expect("restore perm");
            assert_eq!(
                rep_perm.coverage.io_error_files, 1,
                "revoked permissions must never serve stale cached declarations"
            );
        }

        // 8. Non-cacheable custom extractor (`is_cacheable() == false`) never hits cache!
        let nc_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut nc_reg = StructureRegistry::new();
        nc_reg.register(Box::new(CacheableCountingExtractor {
            calls: Arc::clone(&nc_calls),
            cacheable: false,
        }));
        let cap_nc = make_capture(CachePolicy::Auto, None);
        let mut buf_a = Vec::new();
        let mut buf_b = Vec::new();
        let _ = cap_nc
            .write_graph_with_registry(&opts, &nc_reg, GraphEncoding::Document, &mut buf_a)
            .expect("nc1");
        let _ = cap_nc
            .write_graph_with_registry(&opts, &nc_reg, GraphEncoding::Document, &mut buf_b)
            .expect("nc2");
        assert_eq!(nc_calls.load(Ordering::Relaxed), 4, "non-cacheable extractor runs every time");

        // 9. CachePolicy::Off never reads cached records even when use_structure_cache is true!
        let cap_off = make_capture(CachePolicy::Off, None);
        let before_off = calls.load(Ordering::Relaxed);
        let mut buf_off = Vec::new();
        let _ = cap_off
            .write_graph_with_registry(&opts, &reg, GraphEncoding::Document, &mut buf_off)
            .expect("off");
        assert_eq!(
            calls.load(Ordering::Relaxed),
            before_off + 2,
            "CachePolicy::Off bypasses cache"
        );

        // 10. --analyze=metrics remains completely independent of ContentUnit::Structure!
        let cap_metrics = make_capture(CachePolicy::Auto, Some("metrics"));
        let snap_path = cap_metrics.root_cache_path(0).expect("snap");
        let status = crate::cache::cache_status(snap_path).expect("status");
        let unit_labels: Vec<&str> = status
            .content
            .iter()
            .filter_map(|c| c.unit.as_ref().map(crate::cache::SidecarUnit::label))
            .collect();
        assert_eq!(unit_labels, vec!["lines", "code", "words", "structure"]);
    }
}
