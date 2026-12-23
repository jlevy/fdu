//! Language-extensible code-structure graph export over a prepared capture.

use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::SystemTime;

use super::graph_export::{EntryKeyCache, emit_entry, write_header};
use super::graph_writer::{GraphWriter, Record};
use super::{GraphEncoding, GraphWriteStatus, InventoryEntry};
use crate::Attrs;
use crate::content::{
    AnalysisCandidate, CoverageReason, VerifiedSourceRefusal, read_verified_source_into,
};
use crate::emit::{Event, Scalar, Shape, Sink};
use crate::index::EntryId;
use crate::report_format::{emit_bool_field, emit_str_field, emit_u64_field};
#[cfg(feature = "structure")]
use crate::structure::{BuiltinExtractor, JsTsWorker, RustParserWorker};
use crate::structure::{
    ByteSpan, ExtractionLimits, FileOutcome, RelationKind, StructureEntity, StructureExtractor,
    StructureLanguage, StructureRegistry, enforce_per_file_limits,
};
use crate::{EntryKind, PreparedCapture};

/// Upper bound on cumulative buffered edge target bytes held in memory during one export.
const MAX_TOTAL_EDGE_BYTES: usize = 64 * 1024 * 1024;

/// Maximum per-worker source buffer capacity retained across files.
const MAX_RETAINED_SOURCE_BUFFER_BYTES: usize = 256 * 1024;

/// Upper bound on buffered metadata entries within one parallel extraction window.
const MAX_WINDOW_METADATA_ITEMS: usize = 1024;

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
    /// Optional explicit language/dialect filter. `None` enables every language in the
    /// active [`StructureRegistry`].
    pub languages: Option<Vec<StructureLanguage>>,
    /// Protective per-file and cumulative limits.
    pub limits: ExtractionLimits,
}

impl Default for GraphExportOptions {
    fn default() -> Self {
        Self::structure()
    }
}

impl GraphExportOptions {
    /// Export directory/file metadata plus code structure for all registered languages.
    pub fn structure() -> Self {
        Self { include_structure: true, languages: None, limits: ExtractionLimits::default() }
    }

    /// Export retained directory and file metadata only, reading no file contents.
    pub fn metadata() -> Self {
        Self { include_structure: false, languages: None, limits: ExtractionLimits::default() }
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

    /// Validate options against an active [`StructureRegistry`] before streaming.
    ///
    /// Rejects structure options attached to metadata-only exports, empty language
    /// filters, and requests for languages without a registered extractor so Rust,
    /// CLI, and Python callers enforce one contract.
    ///
    /// # Errors
    /// Returns a human-readable message describing the option refusal.
    pub fn validate(&self, registry: &StructureRegistry) -> Result<(), String> {
        if !self.include_structure {
            if self.languages.is_some() || self.limits != ExtractionLimits::default() {
                return Err(
                    "languages and limits cannot be set when include_structure is false".to_owned()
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
}

/// Summary of structure extraction outcomes across one graph export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StructureCoverage {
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

impl PreparedCapture {
    /// Stream a graph export (`fdu.graph/1`) using the compiled-in [`StructureRegistry`].
    ///
    /// When `options.include_structure` is true, extracts declarations and written
    /// relationships for every supported language (filtered by `options.languages` if set).
    /// When false, writes directory and file metadata only.
    pub fn write_graph(
        &self,
        options: &GraphExportOptions,
        encoding: GraphEncoding,
        output: &mut dyn Write,
    ) -> io::Result<GraphExportReport> {
        let registry = StructureRegistry::builtin();
        self.write_graph_with_registry(options, &registry, encoding, output)
    }

    /// Stream a graph export (`fdu.graph/1`) using a caller-supplied [`StructureRegistry`].
    ///
    /// # Errors
    /// Returns [`io::ErrorKind::InvalidInput`] if `options` fails [`GraphExportOptions::validate`]
    /// against `registry`, or any I/O error from `output`.
    pub fn write_graph_with_registry(
        &self,
        options: &GraphExportOptions,
        registry: &StructureRegistry,
        encoding: GraphEncoding,
        output: &mut dyn Write,
    ) -> io::Result<GraphExportReport> {
        options
            .validate(registry)
            .map_err(|msg| io::Error::new(io::ErrorKind::InvalidInput, msg))?;
        if !options.include_structure {
            let status = self.write_metadata_graph_with_status(encoding, output)?;
            return Ok(GraphExportReport { status, coverage: StructureCoverage::default() });
        }
        write_structure_capture(self, options, registry, encoding, output, SystemTime::now())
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
    types: &'a crate::classify::TypeRegistry,
    candidate: AnalysisCandidate,
    language: StructureLanguage,
}

enum WorkerResult {
    Done(usize, FileOutcome),
    Panicked,
}

/// Unwind guard owned by a parallel worker while processing one task.
///
/// If a built-in or caller-supplied `StructureExtractor` panics, `Drop` signals `abort`
/// and pushes `WorkerResult::Panicked` onto the bounded result channel (which cannot block
/// because this in-flight task owns one reserved slot of `window_files`) so the coordinator
/// stops waiting immediately, drops `work_tx`, wakes idle sibling workers, and allows
/// `std::thread::scope` to propagate the panic without deadlocking.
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
    Extracted { slot: usize, language: StructureLanguage },
}

struct WindowItem {
    root_idx: usize,
    id: EntryId,
    kind: EntryKind,
    path: PathBuf,
    attrs: Attrs,
    action: WindowAction,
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

    fn apply_outcome(
        &mut self,
        writer: &mut GraphWriter<'_>,
        language: StructureLanguage,
        outcome: FileOutcome,
        limits: &ExtractionLimits,
    ) -> io::Result<()> {
        match outcome {
            FileOutcome::Admitted(structure) => {
                if enforce_per_file_limits(&structure.entities, &structure.relations, limits)
                    .is_err()
                {
                    self.coverage.capped_files += 1;
                    return Ok(());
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
                    return Ok(());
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
                    return Ok(());
                }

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
                        let source_entity =
                            rel.source.filter(|&idx| idx < structure.entities.len());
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
                self.pending_edge_bytes = self.pending_edge_bytes.saturating_add(file_edge_bytes);
                self.coverage.admitted_files += 1;
                self.coverage.entities += entity_count;
                self.coverage.relations += rel_count;
            }
            FileOutcome::Inapplicable => self.coverage.inapplicable_files += 1,
            FileOutcome::Unsupported(_) => self.coverage.unsupported_files += 1,
            FileOutcome::Capped(_) => self.coverage.capped_files += 1,
            FileOutcome::ParseError(_) => self.coverage.parse_error_files += 1,
            FileOutcome::IoError(_) => self.coverage.io_error_files += 1,
        }
        Ok(())
    }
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
        Err(VerifiedSourceRefusal::ByteLimit | VerifiedSourceRefusal::Allocation) => {
            FileOutcome::Capped("file exceeded max_file_bytes".to_owned())
        }
        Err(VerifiedSourceRefusal::Unavailable(
            reason @ (CoverageReason::InvalidUtf8
            | CoverageReason::UnsupportedEncoding
            | CoverageReason::Binary
            | CoverageReason::Unsupported),
        )) => FileOutcome::Unsupported(reason.as_str().to_owned()),
        Err(VerifiedSourceRefusal::Unavailable(reason)) => {
            FileOutcome::IoError(reason.as_str().to_owned())
        }
    };
    source_buf.clear();
    if source_buf.capacity() > MAX_RETAINED_SOURCE_BUFFER_BYTES {
        *source_buf = Vec::new();
    }
    outcome
}

fn write_structure_capture(
    capture: &PreparedCapture,
    options: &GraphExportOptions,
    registry: &StructureRegistry,
    encoding: GraphEncoding,
    output: &mut dyn Write,
    generated_at: SystemTime,
) -> io::Result<GraphExportReport> {
    let inventory = capture.graph_inventory();
    let languages = active_languages(options, registry);
    let producers = active_producers(&languages, registry);
    let projection =
        StructureProjection { languages: languages.clone(), producers, limits: options.limits };

    let mut writer = GraphWriter::new(output, encoding);
    let (inventory_complete, controls_complete) =
        write_header(capture, &inventory, &mut writer, generated_at, Some(&projection))?;

    writer.begin_nodes()?;
    let mut state = ExportEmitState::new();
    let mut attempted_files = 0_u64;

    let workers = if languages.is_empty() || options.limits.max_total_files == 0 {
        0
    } else {
        // Cap concurrent AST parsers at 8 (and never more than `max_total_files`) to bound
        // peak resident memory across high-core-count machines and avoid efficiency-core spill.
        std::thread::available_parallelism()
            .map_or(1, NonZeroUsize::get)
            .clamp(1, 8)
            .min(options.limits.max_total_files)
    };
    let window_files = workers.saturating_mul(4).clamp(16, 48);

    if workers <= 1 {
        let mut source_buf = Vec::new();
        #[cfg(feature = "structure")]
        let mut rust_worker = RustParserWorker::default();
        #[cfg(feature = "structure")]
        let mut js_ts_worker = JsTsWorker::default();

        inventory.visit(|entry| {
            writer.record(Record::Node, |sink| {
                emit_entry(sink, &entry, &mut state.keys);
            })?;
            state.nodes += 1;

            if entry.kind != EntryKind::File {
                return Ok::<_, io::Error>(());
            }
            let index = entry.root.index();
            let language = StructureLanguage::from_path_extension(entry.path).or_else(|| {
                let classification = index.classify(entry.path);
                StructureLanguage::from_path_and_type(entry.path, classification.file_type.as_str())
            });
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
            let task = ExtractionTask { slot: 0, types: index.types(), candidate, language };
            let outcome = run_extraction_task(
                &task,
                registry,
                &options.limits,
                &mut source_buf,
                #[cfg(feature = "structure")]
                &mut rust_worker,
                #[cfg(feature = "structure")]
                &mut js_ts_worker,
            );
            state.apply_outcome(&mut writer, language, outcome, &options.limits)
        })?;
    } else {
        let (work_tx, work_rx) = mpsc::sync_channel::<ExtractionTask<'_>>(window_files);
        let work_rx = Mutex::new(work_rx);
        let (result_tx, result_rx) = mpsc::sync_channel::<WorkerResult>(window_files);
        let abort = AtomicBool::new(false);

        let limits = &options.limits;
        let visit_result: io::Result<()> = std::thread::scope(|scope| {
            for worker in 0..workers {
                let work_rx = &work_rx;
                let tx = result_tx.clone();
                let abort = &abort;
                let extract = move || {
                    let _counter_guard = crate::counters::thread_flush_guard();
                    let mut source_buf = Vec::new();
                    #[cfg(feature = "structure")]
                    let mut rust_worker = RustParserWorker::default();
                    #[cfg(feature = "structure")]
                    let mut js_ts_worker = JsTsWorker::default();

                    loop {
                        if abort.load(Ordering::Acquire) {
                            break;
                        }
                        let next = work_rx
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .recv();
                        let Ok(task) = next else { break };
                        if abort.load(Ordering::Acquire) {
                            break;
                        }
                        let mut guard = WorkerPanicGuard { abort, tx: &tx, armed: true };
                        let outcome = run_extraction_task(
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
                        if tx.send(WorkerResult::Done(task.slot, outcome)).is_err() {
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
            // Continuous bounded sliding window: `outcomes` is a ring of length `window_files`
            // with wrap-free slot stepping (`next_slot` advances modulo `window_files`) and
            // `in_flight <= window_files` un-emitted extractions. Ring slots never collide,
            // both bounded channels never block, and slow outlier files never stall idle
            // workers at a batch barrier.
            let mut pending: VecDeque<WindowItem> = VecDeque::with_capacity(window_files * 2);
            let mut outcomes: Vec<Option<FileOutcome>> = vec![None; window_files];
            let mut next_slot: usize = 0;
            let mut in_flight: usize = 0;

            let drain_ready = |writer: &mut GraphWriter<'_>,
                               state: &mut ExportEmitState,
                               pending: &mut VecDeque<WindowItem>,
                               outcomes: &mut [Option<FileOutcome>],
                               in_flight: &mut usize|
             -> io::Result<()> {
                loop {
                    match result_rx.try_recv() {
                        Ok(WorkerResult::Done(slot, outcome)) => outcomes[slot] = Some(outcome),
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
                    writer.record(Record::Node, |sink| {
                        emit_entry(sink, &inv, &mut state.keys);
                    })?;
                    state.nodes += 1;
                    match item.action {
                        WindowAction::MetadataOnly => {}
                        WindowAction::Inapplicable => state.coverage.inapplicable_files += 1,
                        WindowAction::Capped => state.coverage.capped_files += 1,
                        WindowAction::IoError => state.coverage.io_error_files += 1,
                        WindowAction::Extracted { slot, language } => {
                            let outcome = outcomes[slot].take().expect("checked present");
                            *in_flight -= 1;
                            state.apply_outcome(writer, language, outcome, limits)?;
                        }
                    }
                }
                Ok(())
            };

            let make_room = |writer: &mut GraphWriter<'_>,
                             state: &mut ExportEmitState,
                             pending: &mut VecDeque<WindowItem>,
                             outcomes: &mut [Option<FileOutcome>],
                             in_flight: &mut usize|
             -> io::Result<()> {
                drain_ready(writer, state, pending, outcomes, in_flight)?;
                while *in_flight >= window_files || pending.len() >= MAX_WINDOW_METADATA_ITEMS {
                    match result_rx.recv() {
                        Ok(WorkerResult::Done(slot, outcome)) => outcomes[slot] = Some(outcome),
                        Ok(WorkerResult::Panicked) => {
                            return Err(io::Error::other("structure extraction worker panicked"));
                        }
                        Err(_) => {
                            return Err(io::Error::other(
                                "structure extraction worker terminated unexpectedly",
                            ));
                        }
                    }
                    drain_ready(writer, state, pending, outcomes, in_flight)?;
                }
                Ok(())
            };

            let status = inventory.visit(|entry| {
                if !pending.is_empty() {
                    drain_ready(
                        &mut writer,
                        &mut state,
                        &mut pending,
                        &mut outcomes,
                        &mut in_flight,
                    )?;
                }
                if entry.kind != EntryKind::File {
                    if pending.is_empty() {
                        writer.record(Record::Node, |sink| {
                            emit_entry(sink, &entry, &mut state.keys);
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
                            action: WindowAction::MetadataOnly,
                        });
                        if pending.len() >= MAX_WINDOW_METADATA_ITEMS {
                            make_room(
                                &mut writer,
                                &mut state,
                                &mut pending,
                                &mut outcomes,
                                &mut in_flight,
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
                let language = StructureLanguage::from_path_extension(entry.path).or_else(|| {
                    let classification = index.classify(entry.path);
                    StructureLanguage::from_path_and_type(
                        entry.path,
                        classification.file_type.as_str(),
                    )
                });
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
                            if in_flight >= window_files {
                                make_room(
                                    &mut writer,
                                    &mut state,
                                    &mut pending,
                                    &mut outcomes,
                                    &mut in_flight,
                                )?;
                            }
                            attempted_files += 1;
                            let slot = next_slot;
                            next_slot =
                                if next_slot + 1 == window_files { 0 } else { next_slot + 1 };
                            in_flight += 1;
                            work_tx
                                .send(ExtractionTask {
                                    slot,
                                    types: index.types(),
                                    candidate,
                                    language,
                                })
                                .map_err(|_| {
                                    io::Error::other("structure extraction workers stopped")
                                })?;
                            WindowAction::Extracted { slot, language }
                        } else {
                            WindowAction::IoError
                        }
                    }
                    _ => WindowAction::Inapplicable,
                };

                if pending.is_empty() && !matches!(action, WindowAction::Extracted { .. }) {
                    writer.record(Record::Node, |sink| {
                        emit_entry(sink, &entry, &mut state.keys);
                    })?;
                    state.nodes += 1;
                    match action {
                        WindowAction::MetadataOnly => {}
                        WindowAction::Inapplicable => state.coverage.inapplicable_files += 1,
                        WindowAction::Capped => state.coverage.capped_files += 1,
                        WindowAction::IoError => state.coverage.io_error_files += 1,
                        WindowAction::Extracted { .. } => unreachable!(),
                    }
                    return Ok(());
                }

                pending.push_back(WindowItem {
                    root_idx,
                    id: entry.id,
                    kind: entry.kind,
                    path: entry.path.to_path_buf(),
                    attrs: *entry.attrs,
                    action,
                });
                if pending.len() >= MAX_WINDOW_METADATA_ITEMS {
                    make_room(
                        &mut writer,
                        &mut state,
                        &mut pending,
                        &mut outcomes,
                        &mut in_flight,
                    )?;
                }
                Ok(())
            });

            // Close work queue immediately once every file has been dispatched so idle workers
            // exit cleanly rather than blocking while the final window drains.
            drop(work_tx);

            let mut final_status = status;
            if final_status.is_ok() {
                while !pending.is_empty() {
                    if let Err(err) = drain_ready(
                        &mut writer,
                        &mut state,
                        &mut pending,
                        &mut outcomes,
                        &mut in_flight,
                    ) {
                        final_status = Err(err);
                        break;
                    }
                    if pending.is_empty() {
                        break;
                    }
                    match result_rx.recv() {
                        Ok(WorkerResult::Done(slot, outcome)) => outcomes[slot] = Some(outcome),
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

    let status = GraphWriteStatus {
        inventory_complete,
        controls_complete,
        units_complete: coverage.is_complete(),
    };

    writer.record(Record::Summary, |sink| {
        emit_bool_field(sink, "complete", status.is_complete());
        emit_u64_field(sink, "nodes", nodes);
        emit_u64_field(sink, "edges", edges);
        sink.event(Event::Key("coverage"));
        sink.event(Event::BeginMap(Shape::Inline));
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
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "unit", "code-structure");
        emit_bool_field(sink, "complete", coverage.is_complete());
        emit_u64_field(sink, "admitted_files", coverage.admitted_files);
        emit_u64_field(sink, "entities", coverage.entities);
        emit_u64_field(sink, "relations", coverage.relations);
        sink.event(Event::EndMap);
        sink.event(Event::EndSeq);
        sink.event(Event::Key("links"));
        sink.event(Event::BeginSeq(Shape::Inline));
        sink.event(Event::EndSeq);
        sink.event(Event::EndMap);
    })?;
    writer.finish()?;

    Ok(GraphExportReport { status, coverage })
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
}
