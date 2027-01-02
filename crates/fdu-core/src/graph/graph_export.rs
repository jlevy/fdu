//! Metadata graph export over a borrowed immutable capture.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;
use std::time::SystemTime;

use super::graph_structure_export::{GraphExportOptions, StructureProjection};
use super::graph_writer::{GraphWriter, Record};
use super::{GraphEncoding, GraphInventory, GraphWriteStatus, InventoryEntry, push_path_key};
use crate::content::{
    AnalysisSet, AnalyzerOutcome, BasicMetrics, CodeMetrics, ContentDetection, ContentUnit,
    CoverageReason, FileAnalysis, WordMetrics,
};
use crate::emit::{Event, Scalar, Shape, Sink};
use crate::path_identity::portable_path;
use crate::query::{
    Basis, Filter, IgnoredEntries, NamePredicate, Query, ReportProvenance, Request, TreeStatus,
};
use crate::report_format::{
    emit_bool_field, emit_classification, emit_control_coverage, emit_i64_field, emit_path_fields,
    emit_raw_identity, emit_report_provenance, emit_str_field, emit_tree_status, emit_u64_field,
};
use crate::stored_state::ContentProjection;
use crate::structure::StructureLanguage;
use crate::{ControlCoverage, EntryKind, PreparedCapture};

impl PreparedCapture {
    /// Write the full retained directory and regular-file graph as JSON or JSON Lines.
    ///
    /// The graph uses this capture's path keys and snapshot token, independently of the
    /// report's selection and display bounds. Scope and the metadata-only projection are
    /// stated in the header. No source content is read and no language unit is requested;
    /// the producer, unit, and link lists are empty even if this capture also holds content.
    /// Root status, provenance, and ignore-control evidence come from the same immutable
    /// indexes as report reads. Partial evidence is preserved in a complete envelope.
    ///
    /// Output borrows the capture with no live index lock, second graph, or row buffer.
    /// The existing inventory visitor bounds traversal state by directory depth. Required
    /// writes and the final flush must succeed before this operation returns success.
    /// A failed last write or flush may leave a readable terminal summary in the sink.
    ///
    /// # Errors
    /// Returns the first sink error and stops before emitting another record.
    pub fn write_metadata_graph(
        &self,
        encoding: GraphEncoding,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        self.write_metadata_graph_with_status(encoding, output).map(|_| ())
    }

    /// Write a metadata graph and return the coverage in its terminal summary.
    ///
    /// Routes through [`Self::write_graph`] with [`GraphExportOptions::metadata`] so
    /// unfiltered captures emit byte-identical `fdu.graph/1` while captures prepared with a
    /// filter or narrowed ignored population honor that capture filter and negotiate
    /// `fdu.graph/2` (`A3`).
    pub fn write_metadata_graph_with_status(
        &self,
        encoding: GraphEncoding,
        output: &mut dyn Write,
    ) -> io::Result<GraphWriteStatus> {
        self.write_graph(&GraphExportOptions::metadata(), encoding, output)
            .map(|report| report.status)
    }

    /// Create a new metadata graph file with the same projection as the stream writer.
    ///
    /// Relative paths are resolved before staging. The existing parent directory must
    /// support hard links. Readers of the destination see the synced, complete serialization
    /// as one file. An existing file or link is preserved, even if it appears during
    /// serialization. If cleanup fails, a private staging file can remain in the parent.
    /// Use [`Self::write_metadata_graph`] when the caller owns the output writer.
    ///
    /// # Errors
    /// Returns an existing-destination, staging, serialization, sync or publication error.
    pub fn create_metadata_graph_file(
        &self,
        encoding: GraphEncoding,
        path: &Path,
    ) -> io::Result<()> {
        crate::snapshot::write_new_file_atomically(path, |output| {
            self.write_metadata_graph(encoding, output)
        })
    }
}

/// Fast path for unfiltered `fdu.graph/1` metadata-only exports; returns
/// `(status, selected_dirs, selected_files)` so [`GraphExportReport::coverage`] stays
/// accurate across V1 and V2 (`A5`).
pub(super) fn write_v1_metadata_capture(
    capture: &PreparedCapture,
    encoding: GraphEncoding,
    output: &mut dyn Write,
    generated_at: SystemTime,
) -> io::Result<(GraphWriteStatus, u64, u64)> {
    let inventory = capture.graph_inventory();
    let mut writer = GraphWriter::new(output, encoding);
    let (inventory_complete, controls_complete, _) =
        write_header(capture, &inventory, &mut writer, generated_at, None, None)?;
    writer.begin_nodes()?;
    let mut nodes = 0_u64;
    let mut selected_dirs = 0_u64;
    let mut selected_files = 0_u64;
    let mut keys = EntryKeyCache::default();
    inventory.visit(|entry| {
        if entry.kind == EntryKind::File {
            selected_files += 1;
        } else {
            selected_dirs += 1;
        }
        writer.record(Record::Node, |sink| {
            emit_entry(sink, &entry, &mut keys, None);
        })?;
        nodes += 1;
        Ok::<_, io::Error>(())
    })?;
    writer.begin_edges()?;
    let status = GraphWriteStatus { inventory_complete, controls_complete, units_complete: true };
    writer.record(Record::Summary, |sink| {
        emit_bool_field(sink, "complete", status.is_complete());
        emit_u64_field(sink, "nodes", nodes);
        emit_u64_field(sink, "edges", 0);
        sink.event(Event::Key("coverage"));
        sink.event(Event::BeginMap(Shape::Inline));
        for name in [
            "unread_files",
            "unsupported_files",
            "truncated_files",
            "capped_files",
            "unreliable_files",
        ] {
            emit_u64_field(sink, name, 0);
        }
        emit_bool_field(sink, "inventory_complete", inventory_complete);
        emit_bool_field(sink, "controls_complete", controls_complete);
        sink.event(Event::Key("unseen_files"));
        sink.event(Event::Scalar(if inventory_complete { Scalar::U64(0) } else { Scalar::Null }));
        for field in ["units", "links"] {
            sink.event(Event::Key(field));
            sink.event(Event::BeginSeq(Shape::Inline));
            sink.event(Event::EndSeq);
        }
        sink.event(Event::EndMap);
    })?;
    writer.finish()?;
    Ok((status, selected_dirs, selected_files))
}

#[cfg(test)]
fn write_capture(
    capture: &PreparedCapture,
    encoding: GraphEncoding,
    output: &mut dyn Write,
    generated_at: SystemTime,
) -> io::Result<GraphWriteStatus> {
    write_v1_metadata_capture(capture, encoding, output, generated_at).map(|(status, _, _)| status)
}

pub(super) struct V2HeaderProjection<'a> {
    pub(super) include_structure: bool,
    pub(super) include_metrics: bool,
    pub(super) filtered: bool,
    pub(super) capture_filter: &'a Filter,
    pub(super) export_filter: Option<&'a Filter>,
    pub(super) content: AnalysisSet,
}

pub(super) struct V2FileFields<'a> {
    pub(super) selected: bool,
    pub(super) structural_context: bool,
    pub(super) language: Option<StructureLanguage>,
    pub(super) extraction: Option<(&'static str, Option<&'a str>)>,
    pub(super) include_metrics: bool,
    pub(super) content_analysis: AnalysisSet,
    pub(super) file_analysis: Option<&'a FileAnalysis>,
}

/// Admit `index.content()` against `analysis` once per root (`A7`).
pub(super) fn admit_root_content(
    index: &crate::Index,
    analysis: AnalysisSet,
) -> Option<ContentProjection<'_>> {
    if !analysis.is_enabled() {
        return None;
    }
    let wanted = index.content_identity(analysis);
    index.content().and_then(|content| content.admit(&wanted))
}

#[derive(Default)]
pub(super) struct UnitMetricsSummary {
    pub(super) analyzed_files: u64,
    pub(super) missing_records: u64,
    pub(super) outcomes: BTreeMap<CoverageReason, u64>,
    pub(super) operational_failures: u64,
}

impl UnitMetricsSummary {
    pub(super) fn record_outcome<T>(&mut self, outcome: &AnalyzerOutcome<T>) {
        let reason = outcome.coverage();
        *self.outcomes.entry(reason).or_default() += 1;
        if matches!(reason, CoverageReason::Analyzed | CoverageReason::TextOnly) {
            self.analyzed_files += 1;
        }
        if matches!(reason, CoverageReason::IoError | CoverageReason::ChangedDuringRead) {
            self.operational_failures += 1;
        }
    }

    pub(super) fn record_missing(&mut self) {
        self.missing_records += 1;
        self.operational_failures += 1;
    }

    pub(super) const fn is_complete(&self) -> bool {
        self.operational_failures == 0
    }
}

#[derive(Default)]
pub(super) struct MetricsCoverageAccumulator {
    pub(super) analysis: AnalysisSet,
    pub(super) lines: UnitMetricsSummary,
    pub(super) code: UnitMetricsSummary,
    pub(super) words: UnitMetricsSummary,
}

impl MetricsCoverageAccumulator {
    pub(super) fn new(analysis: AnalysisSet) -> Self {
        Self { analysis, ..Self::default() }
    }

    pub(super) fn record_analysis(&mut self, record: Option<&FileAnalysis>) {
        if !self.analysis.is_enabled() {
            return;
        }
        if let Some(file) = record {
            self.lines.record_outcome(&file.lines);
            if self.analysis.includes_code() {
                if let Some(code) = &file.code {
                    self.code.record_outcome(code);
                } else {
                    self.code.record_missing();
                }
            }
            if self.analysis.includes_words() {
                if let Some(words) = &file.words {
                    self.words.record_outcome(words);
                } else {
                    self.words.record_missing();
                }
            }
        } else {
            self.lines.record_missing();
            if self.analysis.includes_code() {
                self.code.record_missing();
            }
            if self.analysis.includes_words() {
                self.words.record_missing();
            }
        }
    }

    pub(super) fn is_complete(&self) -> bool {
        if !self.analysis.is_enabled() {
            return true;
        }
        self.lines.is_complete()
            && (!self.analysis.includes_code() || self.code.is_complete())
            && (!self.analysis.includes_words() || self.words.is_complete())
    }

    pub(super) fn emit_units(&self, sink: &mut impl Sink) {
        if !self.analysis.is_enabled() {
            return;
        }
        emit_metrics_unit(sink, ContentUnit::Lines.label(), &self.lines);
        if self.analysis.includes_code() {
            emit_metrics_unit(sink, ContentUnit::Code.label(), &self.code);
        }
        if self.analysis.includes_words() {
            emit_metrics_unit(sink, ContentUnit::Words.label(), &self.words);
        }
    }
}

fn emit_metrics_unit(sink: &mut impl Sink, unit: &'static str, summary: &UnitMetricsSummary) {
    sink.event(Event::BeginMap(Shape::Inline));
    emit_str_field(sink, "unit", unit);
    emit_bool_field(sink, "complete", summary.is_complete());
    emit_u64_field(sink, "analyzed_files", summary.analyzed_files);
    emit_u64_field(sink, "missing_records", summary.missing_records);
    sink.event(Event::Key("outcomes"));
    sink.event(Event::BeginMap(Shape::Inline));
    for (reason, &count) in &summary.outcomes {
        emit_u64_field(sink, reason.as_str(), count);
    }
    sink.event(Event::EndMap);
    sink.event(Event::EndMap);
}

pub(super) fn write_header(
    capture: &PreparedCapture,
    inventory: &GraphInventory<'_>,
    writer: &mut GraphWriter<'_>,
    generated_at: SystemTime,
    structure: Option<&StructureProjection<'_>>,
    v2: Option<&V2HeaderProjection<'_>>,
) -> io::Result<(bool, bool, bool)> {
    let mut inventory_complete = true;
    let mut controls_complete = true;
    let mut content_tier_complete = true;
    let provenance_content =
        v2.filter(|proj| proj.include_metrics).map_or(AnalysisSet::NONE, |proj| proj.content);
    let effective_ignored = v2.map_or(IgnoredEntries::Include, |proj| {
        if let Some(exp) = proj.export_filter
            && exp.ignored != IgnoredEntries::Include
        {
            exp.ignored
        } else {
            proj.capture_filter.ignored
        }
    });
    writer.record(Record::Header, |sink| {
        sink.event(Event::Key("roots"));
        sink.event(Event::BeginSeq(Shape::Inline));
        for root in inventory.roots() {
            let index = root.index();
            let mut status_query = Query::default();
            if v2.is_some() {
                status_query.selection.filter.ignored = effective_ignored;
            }
            let now = capture.request().request().now;
            // Evaluate entry/population completeness separately from content-body read
            // failures (`A1`, `B1`): refused controls fail `inventory_complete`/`unseen_files`
            // under narrowed populations, while content-tier I/O failures fail `roots[].status`
            // and `content_tier_complete` (`units_complete`/`summary.complete`) without
            // fabricating unseen files.
            let mut entry_basis = Basis::held_by(index);
            entry_basis.content = AnalysisSet::NONE;
            let entry_request = Request::new(entry_basis, status_query.clone(), now);
            let entry_status = TreeStatus::of(index, &entry_request);

            let full_status = if provenance_content.is_enabled() {
                let mut full_basis = Basis::held_by(index);
                full_basis.content = provenance_content;
                let full_request = Request::new(full_basis, status_query, now);
                TreeStatus::of(index, &full_request)
            } else {
                entry_status.clone()
            };
            let provenance = ReportProvenance::of(index, provenance_content, generated_at);
            let controls = index.control_coverage();
            inventory_complete &= entry_status.complete;
            content_tier_complete &= full_status.complete;
            controls_complete &= match &controls {
                ControlCoverage::NotObserved => true,
                ControlCoverage::Observed(observed) => observed.is_complete(),
            };
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(sink, "key", &root.key);
            emit_str_field(sink, "label", &root.named.label.to_string_lossy());
            emit_raw_identity(sink, "label_raw", &root.named.label);
            emit_path_fields(sink, &root.named.path);
            emit_u64_field(sink, "report_position", root.report_position as u64);
            sink.event(Event::Key("status"));
            emit_tree_status(sink, &full_status, |sink, _| emit_str_field(sink, "root", &root.key));
            sink.event(Event::Key("provenance"));
            emit_report_provenance(sink, &provenance);
            sink.event(Event::Key("ignore_rules"));
            emit_control_coverage(sink, &controls, |sink, _| {
                emit_str_field(sink, "root", &root.key);
            });
            sink.event(Event::EndMap);
        }
        sink.event(Event::EndSeq);
        let snapshot = capture.snapshot().to_string();
        // revision is required by the existing draft schema. Both fields name this
        // immutable preparation, never an independently advancing metadata clock.
        emit_str_field(sink, "revision", &snapshot);
        emit_str_field(sink, "snapshot", &snapshot);
        sink.event(Event::Key("scope"));
        emit_scope(sink, capture, inventory, structure, v2);
        sink.event(Event::Key("producers"));
        sink.event(Event::BeginSeq(Shape::Inline));
        if let Some(structure) = structure {
            structure.emit_producers(sink);
        }
        sink.event(Event::EndSeq);
    })?;
    Ok((inventory_complete, controls_complete, content_tier_complete))
}

#[derive(Default)]
pub(super) struct EntryKeyCache {
    root: String,
    parent_path: OsString,
    parent_key: String,
    has_parent: bool,
    key_buf: String,
}

impl EntryKeyCache {
    pub(super) fn entry_key(&mut self, entry: &InventoryEntry<'_>) -> &str {
        self.key_buf.clear();
        push_path_key(&mut self.key_buf, &entry.root.key, entry.kind, entry.path);
        &self.key_buf
    }

    /// Returns the key computed by the immediately preceding [`Self::entry_key`] call.
    pub(super) fn current_key(&self) -> &str {
        debug_assert!(!self.key_buf.is_empty(), "current_key requires a preceding entry_key call");
        &self.key_buf
    }

    pub(super) fn parent_key(&mut self, entry: &InventoryEntry<'_>) -> Option<&str> {
        let parent = entry.path.parent()?;
        if !self.has_parent
            || self.root != entry.root.key
            || self.parent_path.as_os_str() != parent.as_os_str()
        {
            self.root.clear();
            self.root.push_str(&entry.root.key);
            self.parent_path.clear();
            self.parent_path.push(parent.as_os_str());
            self.parent_key.clear();
            push_path_key(&mut self.parent_key, &entry.root.key, EntryKind::Dir, parent);
            self.has_parent = true;
        }
        Some(&self.parent_key)
    }
}

pub(super) fn emit_entry(
    sink: &mut impl Sink,
    entry: &InventoryEntry<'_>,
    keys: &mut EntryKeyCache,
    v2: Option<&V2FileFields<'_>>,
) {
    emit_str_field(sink, "key", keys.entry_key(entry));
    emit_str_field(sink, "kind", if entry.kind == EntryKind::Dir { "dir" } else { "file" });
    emit_str_field(sink, "root", &entry.root.key);
    emit_path_fields(sink, entry.path);
    if v2.is_some() {
        let portable = portable_path(entry.path);
        emit_str_field(sink, "portable_path", portable.as_str());
    }
    let parent = keys.parent_key(entry);
    sink.event(Event::Key("parent"));
    sink.event(Event::Scalar(parent.map_or(Scalar::Null, Scalar::Str)));
    sink.event(Event::Key("attrs"));
    sink.event(Event::BeginMap(Shape::Inline));
    emit_u64_field(sink, "size", entry.attrs.size);
    emit_u64_field(sink, "allocated", entry.attrs.allocated);
    emit_i64_field(sink, "mtime_ns", entry.attrs.mtime_ns);
    sink.event(Event::Key("changed_ns"));
    sink.event(Event::Scalar(entry.attrs.change_time_ns().map_or(Scalar::Null, Scalar::I64)));
    sink.event(Event::EndMap);

    let Some(fields) = v2 else {
        return;
    };
    emit_bool_field(sink, "selected", fields.selected);
    emit_bool_field(sink, "structural_context", fields.structural_context);

    if entry.kind == EntryKind::File {
        sink.event(Event::Key("language"));
        sink.event(Event::Scalar(
            fields.language.map_or(Scalar::Null, |lang| Scalar::Str(lang.as_str())),
        ));
        sink.event(Event::Key("extraction"));
        match fields.extraction {
            Some((disposition, reason)) => {
                sink.event(Event::BeginMap(Shape::Inline));
                emit_str_field(sink, "disposition", disposition);
                sink.event(Event::Key("reason"));
                sink.event(Event::Scalar(reason.map_or(Scalar::Null, Scalar::Str)));
                sink.event(Event::EndMap);
            }
            None => sink.event(Event::Scalar(Scalar::Null)),
        }
        if fields.include_metrics {
            if let Some(record) = fields.file_analysis {
                emit_classification(sink, Some(&record.detection));
            } else {
                let fallback = ContentDetection::from(entry.root.index().classify(entry.path));
                emit_classification(sink, Some(&fallback));
            }
            sink.event(Event::Key("metrics"));
            emit_file_metrics(sink, fields.file_analysis, fields.content_analysis);
        }
    }
}

fn emit_file_metrics(
    sink: &mut impl Sink,
    record: Option<&crate::content::FileAnalysis>,
    analysis: AnalysisSet,
) {
    sink.event(Event::BeginMap(Shape::Inline));
    let Some(record) = record else {
        emit_str_field(sink, "status", "missing");
        sink.event(Event::EndMap);
        return;
    };
    emit_str_field(sink, "status", "present");
    sink.event(Event::Key("lines"));
    emit_lines_outcome(sink, record.lines);
    if analysis.includes_code() {
        sink.event(Event::Key("code"));
        if let Some(code) = record.code {
            emit_code_outcome(sink, code);
        } else {
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(sink, "status", "missing");
            sink.event(Event::EndMap);
        }
    }
    if analysis.includes_words() {
        sink.event(Event::Key("words"));
        if let Some(words) = record.words {
            emit_words_outcome(sink, words);
        } else {
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(sink, "status", "missing");
            sink.event(Event::EndMap);
        }
    }
    sink.event(Event::EndMap);
}

fn emit_lines_outcome(sink: &mut impl Sink, outcome: AnalyzerOutcome<BasicMetrics>) {
    sink.event(Event::BeginMap(Shape::Inline));
    emit_str_field(sink, "coverage", outcome.coverage().as_str());
    if let Some(m) = outcome.value() {
        emit_u64_field(sink, "physical_lines", m.physical_lines);
        emit_u64_field(sink, "blank_lines", m.blank_lines);
        emit_u64_field(sink, "nonblank_lines", m.nonblank_lines);
        emit_u64_field(sink, "raw_words", m.raw_words);
    }
    sink.event(Event::EndMap);
}

fn emit_code_outcome(sink: &mut impl Sink, outcome: AnalyzerOutcome<CodeMetrics>) {
    sink.event(Event::BeginMap(Shape::Inline));
    emit_str_field(sink, "coverage", outcome.coverage().as_str());
    if let Some(m) = outcome.value() {
        emit_u64_field(sink, "code_lines", m.code_lines);
        emit_u64_field(sink, "comment_lines", m.comment_lines);
        emit_u64_field(sink, "code_blank_lines", m.code_blank_lines);
    }
    sink.event(Event::EndMap);
}

fn emit_words_outcome(sink: &mut impl Sink, outcome: AnalyzerOutcome<WordMetrics>) {
    sink.event(Event::BeginMap(Shape::Inline));
    emit_str_field(sink, "coverage", outcome.coverage().as_str());
    if let Some(m) = outcome.value() {
        emit_u64_field(sink, "paragraphs", m.paragraphs);
        emit_u64_field(sink, "visible_words", m.visible_words);
        emit_u64_field(sink, "logical_words", m.logical_word_stats.logical_words());
        emit_u64_field(sink, "visible_logical_words", m.visible_logical_word_stats.logical_words());
    }
    sink.event(Event::EndMap);
}

fn emit_scope(
    sink: &mut impl Sink,
    capture: &PreparedCapture,
    inventory: &GraphInventory<'_>,
    structure: Option<&StructureProjection<'_>>,
    v2: Option<&V2HeaderProjection<'_>>,
) {
    let scope = capture.request().request().basis.scope.scope();
    sink.event(Event::BeginMap(Shape::Inline));
    let projection = match v2 {
        None => {
            if structure.is_some() {
                "retained-directories-and-regular-files-with-code-structure"
            } else {
                "retained-directories-and-regular-files"
            }
        }
        Some(v2) => match (v2.include_structure, v2.include_metrics, v2.filtered) {
            (true, true, true) => {
                "filtered-directories-and-regular-files-with-code-structure-and-metrics"
            }
            (true, true, false) => {
                "retained-directories-and-regular-files-with-code-structure-and-metrics"
            }
            (true, false, true) => "filtered-directories-and-regular-files-with-code-structure",
            (true, false, false) => "retained-directories-and-regular-files-with-code-structure",
            (false, true, true) => "filtered-directories-and-regular-files-with-metrics",
            (false, true, false) => "retained-directories-and-regular-files-with-metrics",
            (false, false, true) => "filtered-directories-and-regular-files",
            (false, false, false) => "retained-directories-and-regular-files",
        },
    };
    emit_str_field(sink, "projection", projection);
    if let Some(v2) = v2 {
        emit_bool_field(sink, "include_structure", v2.include_structure);
        emit_bool_field(sink, "include_metrics", v2.include_metrics);
        emit_bool_field(sink, "filtered", v2.filtered);
    }
    sink.event(Event::Key("max_depth"));
    sink.event(Event::Scalar(
        scope.max_depth.map_or(Scalar::Null, |depth| Scalar::U64(depth as u64)),
    ));
    emit_bool_field(sink, "follow_symlinks", scope.follow_symlinks);
    emit_bool_field(sink, "one_filesystem", scope.one_filesystem);
    emit_bool_field(sink, "exclude_special", scope.exclude_special);
    emit_bool_field(sink, "read_controls", scope.observes_controls());
    emit_str_field(sink, "population", scope.population.label());
    emit_u64_field(sink, "hidden_fingerprint", scope.hidden_fingerprint);
    emit_u64_field(sink, "ignore_rules_fingerprint", scope.ignore_rules_fingerprint);
    emit_u64_field(sink, "type_rules_fingerprint", scope.type_rules_fingerprint);
    emit_u64_field(sink, "reducers_fingerprint", scope.reducers_fingerprint);
    sink.event(Event::Key("age_reference_ns"));
    sink.event(Event::Scalar(
        crate::query::system_time_to_nanos(capture.request().request().now)
            .map_or(Scalar::Null, Scalar::I64),
    ));
    match v2 {
        None => {
            // The graph enumerates retained entries. Report selection is deliberately not
            // presented as a population filter that this writer has applied.
            emit_str_field(sink, "selection", "all-retained");
        }
        Some(v2) => {
            emit_str_field(
                sink,
                "selection",
                if v2.filtered { "filtered" } else { "all-retained" },
            );
            sink.event(Event::Key("filter"));
            emit_effective_filter(sink, v2.capture_filter, v2.export_filter);
        }
    }
    sink.event(Event::Key("analyze"));
    sink.event(Event::BeginSeq(Shape::Inline));
    if structure.is_some() {
        sink.event(Event::Scalar(Scalar::Str("code-structure")));
    }
    if let Some(v2) = v2
        && v2.include_metrics
    {
        for label in v2.content.labels() {
            sink.event(Event::Scalar(Scalar::Str(label)));
        }
    }
    sink.event(Event::EndSeq);
    emit_u64_field(sink, "roots", inventory.roots().len() as u64);
    if let Some(structure) = structure {
        structure.emit_scope(sink);
    }
    sink.event(Event::EndMap);
}

fn emit_effective_filter(sink: &mut impl Sink, capture: &Filter, export: Option<&Filter>) {
    sink.event(Event::BeginMap(Shape::Inline));
    sink.event(Event::Key("capture"));
    emit_filter_object(sink, capture);
    sink.event(Event::Key("export"));
    match export {
        Some(filter) => emit_filter_object(sink, filter),
        None => sink.event(Event::Scalar(Scalar::Null)),
    }
    sink.event(Event::EndMap);
}

fn emit_filter_object(sink: &mut impl Sink, filter: &Filter) {
    sink.event(Event::BeginMap(Shape::Inline));
    emit_str_field(sink, "ignored", filter.ignored.label());
    sink.event(Event::Key("min_size"));
    sink.event(Event::Scalar(filter.min_size.map_or(Scalar::Null, Scalar::U64)));
    sink.event(Event::Key("max_size"));
    sink.event(Event::Scalar(filter.max_size.map_or(Scalar::Null, Scalar::U64)));
    emit_str_field(sink, "size", filter.size.label());
    sink.event(Event::Key("kinds"));
    sink.event(Event::BeginSeq(Shape::Inline));
    for kind in &filter.kinds {
        let label = match kind {
            EntryKind::File => "file",
            EntryKind::Dir => "dir",
            EntryKind::Symlink => "symlink",
            EntryKind::Other => "other",
        };
        sink.event(Event::Scalar(Scalar::Str(label)));
    }
    sink.event(Event::EndSeq);
    sink.event(Event::Key("since_ns"));
    sink.event(Event::Scalar(filter.window.since.map_or(Scalar::Null, Scalar::I64)));
    sink.event(Event::Key("before_ns"));
    sink.event(Event::Scalar(filter.window.before.map_or(Scalar::Null, Scalar::I64)));
    emit_str_field(sink, "time", filter.time.label());
    sink.event(Event::Key("include"));
    sink.event(Event::BeginSeq(Shape::Inline));
    for pattern in &filter.include {
        sink.event(Event::Scalar(Scalar::Str(pattern.source())));
    }
    sink.event(Event::EndSeq);
    sink.event(Event::Key("exclude"));
    sink.event(Event::BeginSeq(Shape::Inline));
    for pattern in &filter.exclude {
        sink.event(Event::Scalar(Scalar::Str(pattern.source())));
    }
    sink.event(Event::EndSeq);
    sink.event(Event::Key("subtree"));
    match &filter.subtree {
        Some(sub) => {
            sink.event(Event::BeginMap(Shape::Inline));
            let portable =
                sub.path.to_native_normalized().map_or_default(|p| portable_path(&p).into_string());
            emit_str_field(sink, "portable_path", &portable);
            emit_bool_field(sink, "include_self", sub.include_self);
            sink.event(Event::EndMap);
        }
        None => sink.event(Event::Scalar(Scalar::Null)),
    }
    emit_owned_str_seq(sink, "ancestor_names", &filter.ancestor_names);
    sink.event(Event::Key("names"));
    sink.event(Event::BeginSeq(Shape::Inline));
    for pred in &filter.names {
        sink.event(Event::BeginMap(Shape::Inline));
        let (kind, value) = match pred {
            NamePredicate::LogicalExtension(v) => ("logical_extension", v.as_str()),
            NamePredicate::TerminalSuffix(v) => ("terminal_suffix", v.as_str()),
            NamePredicate::ExactName(v) => ("exact_name", v.as_str()),
        };
        emit_str_field(sink, "kind", kind);
        emit_str_field(sink, "value", value);
        sink.event(Event::EndMap);
    }
    sink.event(Event::EndSeq);
    emit_owned_str_seq(sink, "kind_ids", &filter.kind_ids);
    emit_owned_str_seq(sink, "family_ids", &filter.family_ids);
    emit_owned_str_seq(sink, "group_ids", &filter.group_ids);
    emit_str_field(sink, "directory_metrics", filter.directory_metrics.label());
    sink.event(Event::EndMap);
}

fn emit_owned_str_seq(sink: &mut impl Sink, key: &'static str, values: &[String]) {
    sink.event(Event::Key(key));
    sink.event(Event::BeginSeq(Shape::Inline));
    for value in values {
        sink.event(Event::Scalar(Scalar::Str(value)));
    }
    sink.event(Event::EndSeq);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::UNIX_EPOCH;

    use serde_json::Value;

    use super::*;
    use crate::CachePolicy;
    use crate::query::{Bound, Delivery, Roots, RootsRequest, Scope, Selection, ViewSpec};

    fn request(paths: &[PathBuf], scope: Scope) -> RootsRequest {
        let roots = Roots::resolve(paths).expect("fixture roots");
        RootsRequest::new(
            roots,
            Request::new(
                Basis::new(paths[0].clone(), scope, AnalysisSet::NONE),
                Query {
                    views: vec![ViewSpec::Files],
                    selection: Selection { limit: Some(Bound::Limit(1)), ..Selection::default() },
                    ..Query::default()
                },
                UNIX_EPOCH,
            ),
        )
    }

    fn prepare(request: &RootsRequest, delivery: &Delivery) -> PreparedCapture {
        let mut capture = crate::prepare_capture(request, delivery).expect("capture");
        capture.take_pending_save().join().expect("pending saves");
        capture
    }

    fn capture(path: &Path) -> PreparedCapture {
        prepare(
            &request(&[path.to_path_buf()], Scope::default()),
            &Delivery::new(CachePolicy::Off, None),
        )
    }

    fn write(capture: &PreparedCapture, encoding: GraphEncoding) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_capture(capture, encoding, &mut bytes, UNIX_EPOCH).expect("write graph");
        bytes
    }

    fn records(bytes: &[u8]) -> Vec<Value> {
        std::str::from_utf8(bytes)
            .expect("UTF-8 graph")
            .lines()
            .map(|line| serde_json::from_str(line).expect("JSON record"))
            .collect()
    }

    fn equivalent_document(capture: &PreparedCapture) -> Value {
        let document: Value =
            serde_json::from_slice(&write(capture, GraphEncoding::Document)).expect("document");
        let records = records(&write(capture, GraphEncoding::JsonLines));
        assert_eq!(records[0]["record"], "header");
        assert_eq!(records.last().expect("summary")["record"], "summary");
        assert_eq!(
            document,
            serde_json::json!({
                "schema": records[0]["schema"],
                "inventory": records[0]["inventory"],
                "nodes": records.iter().filter(|row| row["record"] == "node").map(|row| &row["node"]).collect::<Vec<_>>(),
                "edges": records.iter().filter(|row| row["record"] == "edge").map(|row| &row["edge"]).collect::<Vec<_>>(),
                "summary": records.last().expect("summary")["summary"],
            })
        );
        document
    }

    #[test]
    fn empty_metadata_export_preserves_document_shape_and_has_no_language_producer() {
        let temp = tempfile::tempdir().expect("fixture");
        let capture = capture(temp.path());
        let document = equivalent_document(&capture);
        assert_eq!(document["schema"], "fdu.graph/1");
        assert!(document.get("record").is_none(), "document is not a stream record");
        assert_eq!(document["nodes"].as_array().expect("nodes").len(), 1);
        assert_eq!(document["nodes"][0]["key"], "d:r0:u:");
        assert_eq!(document["nodes"][0]["parent"], Value::Null);
        assert_eq!(document["edges"], serde_json::json!([]));
        assert_eq!(document["inventory"]["producers"], serde_json::json!([]));
        assert_eq!(document["inventory"]["scope"]["analyze"], serde_json::json!([]));
        assert_eq!(document["summary"]["coverage"]["units"], serde_json::json!([]));
        assert_eq!(document["summary"]["coverage"]["links"], serde_json::json!([]));
        assert_eq!(document["summary"]["nodes"], 1);
        assert_eq!(document["summary"]["complete"], true);
        assert_eq!(document["inventory"]["snapshot"], capture.snapshot().to_string());
        assert_eq!(document["inventory"]["revision"], document["inventory"]["snapshot"]);
        let mut public_stream = Vec::new();
        capture
            .write_metadata_graph(GraphEncoding::JsonLines, &mut public_stream)
            .expect("public metadata writer");
        assert_eq!(
            records(&public_stream)[0]["inventory"]["snapshot"],
            capture.snapshot().to_string()
        );
        assert_eq!(
            document["inventory"]["roots"][0]["provenance"]["tiers"]["content"],
            Value::Null
        );
    }

    #[test]
    fn exports_borrow_frozen_facts_and_keep_snapshot_identity_separate_from_root_keys() {
        let temp = tempfile::tempdir().expect("fixture");
        let paths = ["alpha", "beta"].map(|name| temp.path().join(name));
        for path in &paths {
            fs::create_dir(path).expect("root");
            fs::write(path.join("same.txt"), b"held").expect("source");
        }
        let request = request(&[paths[1].clone(), paths[0].clone()], Scope::default());
        let delivery = Delivery::new(CachePolicy::Off, None);
        let held = prepare(&request, &delivery);
        let independent = prepare(&request, &delivery);
        assert_eq!(
            held.indexes().next().expect("root").clock(),
            independent.indexes().next().expect("root").clock()
        );
        assert_ne!(held.snapshot(), independent.snapshot());
        let before = equivalent_document(&held);
        fs::remove_file(paths[0].join("same.txt")).expect("remove source");
        fs::write(paths[1].join("same.txt"), b"different size").expect("replace source");
        fs::write(paths[0].join("new.txt"), b"new").expect("add source");
        assert_eq!(before, equivalent_document(&held));
        assert_eq!(
            before["nodes"].as_array().expect("nodes").len(),
            4,
            "report preview does not bound graph output"
        );
        assert_eq!(before["inventory"]["roots"][0]["key"], "r0");
        assert_eq!(before["inventory"]["roots"][0]["report_position"], 1);
        assert_eq!(before["inventory"]["roots"][1]["report_position"], 0);
        let files: Vec<_> = before["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|node| node["kind"] == "file")
            .collect();
        assert_eq!(files.len(), 2);
        assert_ne!(files[0]["key"], files[1]["key"]);
        assert!(files.iter().all(|file| file["attrs"]["size"] == 4));
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn native_root_labels_and_file_paths_keep_distinct_lossless_wire_identities() {
        use crate::query::NamedRoot;
        use crate::{Attrs, Index, Observation, Op};
        use std::sync::Arc;

        #[cfg(unix)]
        let (root_names, file_names, encoding, root_hex, file_suffixes) = {
            use std::os::unix::ffi::OsStringExt as _;
            let native = |bytes: &[u8]| std::ffi::OsString::from_vec(bytes.to_vec());
            (
                [native(b"x\xfe"), native(b"x\xff")],
                [native(b"a\xfe"), native(b"a\xff")],
                "unix-bytes",
                ["78fe", "78ff"],
                ["b:61fe", "b:61ff"],
            )
        };
        #[cfg(windows)]
        let (root_names, file_names, encoding, root_hex, file_suffixes) = {
            use std::os::windows::ffi::OsStringExt as _;
            let native = |units: &[u16]| std::ffi::OsString::from_wide(units);
            (
                [native(&[0x78, 0xd800]), native(&[0x78, 0xd801])],
                [native(&[0x61, 0xd800]), native(&[0x61, 0xd801])],
                "windows-wtf16le",
                ["780000d8", "780001d8"],
                ["w:610000d8", "w:610001d8"],
            )
        };
        let temp = tempfile::tempdir().expect("fixture");
        let base = temp.path().canonicalize().expect("canonical fixture prefix");
        // APFS cannot create arbitrary invalid UTF-8 names. State native entry facts in
        // retained fixtures instead of requiring this host to create every platform name.
        let mut named = Vec::new();
        let mut indexes = Vec::new();
        for name in root_names {
            let path = base.join(name);
            named.push(NamedRoot { label: path.clone(), path: path.clone() });
            let mut index = Index::new(path);
            index.apply_ok(&Observation::new(
                file_names
                    .iter()
                    .map(|name| Op::Upsert {
                        path: PathBuf::from(name.as_os_str()),
                        kind: EntryKind::File,
                        attrs: Attrs { size: 4, allocated: 4, ..Attrs::default() },
                    })
                    .collect(),
            ));
            index.set_initial_freshness(true);
            indexes.push(Arc::new(index));
        }
        named.reverse();
        indexes.reverse();
        let request = RootsRequest::new(
            Roots::named(named),
            Request::new(Basis::held_by(&indexes[0]), Query::default(), UNIX_EPOCH),
        );
        let held = PreparedCapture::from_retained_fixture(request, indexes);
        let document = equivalent_document(&held);
        let roots = document["inventory"]["roots"].as_array().expect("roots");
        assert_eq!(roots[0]["label"], roots[1]["label"], "lossy labels collide");
        assert_ne!(roots[0]["label_raw"], roots[1]["label_raw"]);
        assert_eq!(roots[0]["label_raw"]["encoding"], encoding);
        assert!(
            roots[0]["label_raw"]["hex"].as_str().expect("native label").ends_with(root_hex[0])
        );
        assert!(
            roots[1]["label_raw"]["hex"].as_str().expect("native label").ends_with(root_hex[1])
        );
        assert_eq!(roots[0]["report_position"], 1);
        let nodes = document["nodes"].as_array().expect("nodes");
        for root in ["r0", "r1"] {
            for suffix in file_suffixes {
                let key = format!("f:{root}:{suffix}");
                let node = nodes.iter().find(|node| node["key"] == key).expect("lossless node");
                assert_eq!(node["parent"], format!("d:{root}:u:"));
                assert_eq!(node["path_raw"]["encoding"], encoding);
            }
        }
        #[cfg(unix)]
        {
            fs::write(temp.path().join("x\\y"), b"held").expect("literal POSIX backslash");
            let actual = equivalent_document(&capture(temp.path()));
            let file = actual["nodes"]
                .as_array()
                .expect("nodes")
                .iter()
                .find(|node| node["kind"] == "file")
                .expect("real file");
            assert_eq!(file["path"], "x\\y");
            assert_eq!(file["key"], "f:r0:u:785c79");
            assert!(file.get("path_raw").is_none());
        }
    }

    #[test]
    fn refused_observed_controls_make_metadata_evidence_partial_without_inventing_file_failures() {
        let temp = tempfile::tempdir().expect("fixture");
        fs::write(temp.path().join(".gitignore"), b"ignored/\n").expect("control");
        fs::write(temp.path().join("source.txt"), b"held").expect("source");
        let mut scope = Scope::default();
        scope.control_limits.budget = Some(0);
        let capture = prepare(
            &request(&[temp.path().to_path_buf()], scope),
            &Delivery::new(CachePolicy::Off, None),
        );
        let document = equivalent_document(&capture);
        let root = &document["inventory"]["roots"][0];
        assert_eq!(root["status"]["complete"], true, "metadata inventory itself is complete");
        assert_eq!(root["ignore_rules"]["refused"], 1);
        assert_eq!(root["ignore_rules"]["refusals"][0]["root"], "r0");
        assert_eq!(root["ignore_rules"]["refusals"][0]["path"], ".gitignore");
        assert_eq!(document["summary"]["complete"], false);
        assert_eq!(document["summary"]["coverage"]["controls_complete"], false);
        assert_eq!(document["summary"]["coverage"]["inventory_complete"], true);
        assert_eq!(document["summary"]["coverage"]["unread_files"], 0);
        assert_eq!(document["summary"]["coverage"]["unseen_files"], 0);

        let unobserved = prepare(
            &request(
                &[temp.path().to_path_buf()],
                Scope { read_controls: false, ..Scope::default() },
            ),
            &Delivery::new(CachePolicy::Off, None),
        );
        let document = equivalent_document(&unobserved);
        assert_eq!(document["inventory"]["scope"]["read_controls"], false);
        assert_eq!(document["inventory"]["roots"][0]["ignore_rules"], Value::Null);
        assert_eq!(
            document["summary"]["complete"], true,
            "unrequested control evidence is not missing requested evidence"
        );
    }

    #[cfg(unix)]
    #[test]
    fn inaccessible_inventory_preserves_unknown_unseen_files_and_manifest_error_roots() {
        use std::os::unix::fs::PermissionsExt as _;
        if !crate::test_support::require_permission_bits() {
            return;
        }
        let temp = tempfile::tempdir().expect("fixture");
        let hidden = temp.path().join("blocked");
        fs::create_dir(&hidden).expect("directory");
        fs::write(hidden.join("unknown.txt"), b"held").expect("unseen source");
        let original = fs::metadata(&hidden).expect("permissions").permissions();
        fs::set_permissions(&hidden, fs::Permissions::from_mode(0o000)).expect("deny listing");
        let capture = crate::prepare_capture(
            &request(&[temp.path().to_path_buf()], Scope::default()),
            &Delivery { accept_partial: true, ..Delivery::new(CachePolicy::Off, None) },
        );
        fs::set_permissions(&hidden, original).expect("restore permissions");
        let mut capture = capture.expect("capture partial evidence");
        capture.take_pending_save().join().expect("no saves");
        let document = equivalent_document(&capture);
        let root = &document["inventory"]["roots"][0];
        assert_eq!(root["status"]["complete"], false);
        assert_eq!(root["status"]["coverage"]["kind"], "partial");
        let errors = root["status"]["errors"].as_array().expect("errors");
        assert_ne!(errors.as_slice(), &[] as &[Value]);
        assert!(errors.iter().all(|issue| issue["root"] == "r0"));
        assert_eq!(document["summary"]["complete"], false);
        assert_eq!(document["summary"]["coverage"]["unseen_files"], Value::Null);
        assert_eq!(
            document["summary"]["coverage"]["unread_files"], 0,
            "no source content unit was requested"
        );
    }

    #[test]
    fn stale_complete_metadata_keeps_cache_provenance_and_complete_evidence() {
        let temp = tempfile::tempdir().expect("fixture");
        let root = temp.path().join("root");
        fs::create_dir(&root).expect("root");
        fs::write(root.join("held.txt"), b"held").expect("source");
        let request = request(std::slice::from_ref(&root), Scope::default());
        let cached = Delivery::new(CachePolicy::On, Some(temp.path().join("snapshot.fdu")));
        let first = prepare(&request, &cached);
        fs::remove_file(root.join("held.txt")).expect("remove live source");
        let stale =
            prepare(&request, &Delivery { stale_ok: true, cache: CachePolicy::Auto, ..cached });
        assert_ne!(first.snapshot(), stale.snapshot());
        let document = equivalent_document(&stale);
        let provenance = &document["inventory"]["roots"][0]["provenance"];
        assert_eq!(provenance["source"], "cache_only");
        assert_eq!(provenance["freshness"], "stale");
        assert_eq!(provenance["tiers"]["entries"]["freshness"], "stale");
        assert_eq!(document["summary"]["complete"], true);
        assert!(
            document["nodes"]
                .as_array()
                .expect("nodes")
                .iter()
                .any(|node| node["path"] == "held.txt")
        );
    }

    #[test]
    #[ignore = "preserves native public graph outputs for independent hosted QA"]
    fn emit_prepared_metadata_graph_qa() {
        let destination = std::env::var_os("FDU_PREPARED_GRAPH_QA")
            .map(PathBuf::from)
            .expect("set FDU_PREPARED_GRAPH_QA");
        let temp = tempfile::tempdir().expect("fixture");
        let alpha = temp.path().join("alpha");
        let beta = temp.path().join("beta");
        fs::create_dir_all(alpha.join("docs")).expect("nested root");
        fs::create_dir(&beta).expect("second root");
        for (file, raw) in [
            (alpha.join("docs/readme.txt"), b"notes".as_slice()),
            (alpha.join("same.txt"), b"alpha"),
            (beta.join("same.txt"), b"beta"),
            (beta.join("extra.txt"), b"other"),
        ] {
            fs::write(file, raw).expect("fixture source");
        }

        let partial = temp.path().join("partial");
        fs::create_dir(&partial).expect("partial root");
        fs::write(partial.join(".gitignore"), b"ignored/\n").expect("control");
        fs::write(partial.join("source.txt"), b"held").expect("source");
        let mut refused_controls = Scope::default();
        refused_controls.control_limits.budget = Some(0);

        for (name, paths, scope) in [
            ("complete", vec![beta, alpha], Scope::default()),
            ("refused-controls", vec![partial], refused_controls),
        ] {
            let roots = Roots::resolve(&paths).expect("QA roots");
            let request = Request::new(
                Basis::new(paths[0].clone(), scope, AnalysisSet::NONE),
                Query {
                    views: vec![ViewSpec::Files],
                    selection: Selection {
                        filter: crate::query::Filter {
                            kinds: vec![EntryKind::File],
                            ..crate::query::Filter::default()
                        },
                        limit: Some(Bound::All),
                        ..Selection::default()
                    },
                    ..Query::default()
                },
                UNIX_EPOCH,
            );
            let capture =
                prepare(&RootsRequest::new(roots, request), &Delivery::new(CachePolicy::Off, None));
            let output = destination.join(name);
            fs::create_dir_all(&output).expect("QA output directory");
            for (filename, encoding) in
                [("graph.json", GraphEncoding::Document), ("graph.jsonl", GraphEncoding::JsonLines)]
            {
                let mut file = fs::File::create(output.join(filename)).expect("QA graph output");
                capture.write_metadata_graph(encoding, &mut file).expect("public graph output");
            }
            let report = capture.report().expect("report from the exported capture");
            let document =
                crate::report_format::render(&report, crate::report_format::Format::Json, false)
                    .expect("report JSON");
            fs::write(output.join("report.json"), document).expect("QA report output");
        }
    }

    struct FailingSink {
        bytes: Vec<u8>,
        limit: Option<usize>,
        fail_flush: bool,
        failed: bool,
        writes_after_failure: usize,
        flushes: usize,
    }

    impl FailingSink {
        fn new(limit: Option<usize>, fail_flush: bool) -> Self {
            Self {
                bytes: Vec::new(),
                limit,
                fail_flush,
                failed: false,
                writes_after_failure: 0,
                flushes: 0,
            }
        }
    }

    impl Write for FailingSink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.failed {
                self.writes_after_failure += 1;
            }
            let remaining =
                self.limit.map_or(usize::MAX, |limit| limit.saturating_sub(self.bytes.len()));
            if remaining == 0 {
                self.failed = true;
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "first write failure"));
            }
            let accepted = remaining.min(bytes.len());
            self.bytes.extend_from_slice(&bytes[..accepted]);
            Ok(accepted)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flushes += 1;
            if self.fail_flush { Err(io::Error::other("flush failure")) } else { Ok(()) }
        }
    }

    #[test]
    fn both_encodings_stop_at_first_write_failure_and_return_late_write_or_flush_errors() {
        let temp = tempfile::tempdir().expect("fixture");
        fs::write(temp.path().join("file.txt"), b"held").expect("source");
        let capture = capture(temp.path());
        for encoding in [GraphEncoding::JsonLines, GraphEncoding::Document] {
            let baseline = write(&capture, encoding);
            for limit in [0, baseline.len() - 1] {
                let mut sink = FailingSink::new(Some(limit), false);
                let failure = write_capture(&capture, encoding, &mut sink, UNIX_EPOCH)
                    .expect_err("write failure");
                assert_eq!(failure.kind(), io::ErrorKind::BrokenPipe);
                assert_eq!(failure.to_string(), "first write failure");
                assert_eq!(sink.writes_after_failure, 0);
                assert_eq!(sink.flushes, 0);
                if limit == 0 {
                    assert!(sink.bytes.is_empty(), "no terminal summary after an early failure");
                } else if encoding == GraphEncoding::JsonLines {
                    assert_eq!(records(&sink.bytes).last().expect("summary")["record"], "summary");
                } else {
                    assert!(
                        serde_json::from_slice::<Value>(&sink.bytes).is_ok(),
                        "a final newline failure can leave a valid document"
                    );
                }
            }
            let mut sink = FailingSink::new(None, true);
            let failure = write_capture(&capture, encoding, &mut sink, UNIX_EPOCH)
                .expect_err("flush failure");
            assert_eq!(failure.to_string(), "flush failure");
            assert_eq!(sink.bytes, baseline, "all framing may be visible before flush fails");
            assert_eq!(sink.flushes, 1);
        }
        let baseline = write(&capture, GraphEncoding::JsonLines);
        let header_end = baseline.iter().position(|byte| *byte == b'\n').expect("header") + 1;
        let mut sink = FailingSink::new(Some(header_end + 2), false);
        write_capture(&capture, GraphEncoding::JsonLines, &mut sink, UNIX_EPOCH)
            .expect_err("first node failure");
        assert_eq!(sink.writes_after_failure, 0);
        assert_eq!(sink.flushes, 0);
        assert!(!String::from_utf8_lossy(&sink.bytes).contains("\"record\":\"summary\""));
    }

    #[test]
    fn graph_writer_batches_each_record_into_a_single_write_call() {
        struct CountingSink {
            bytes: Vec<u8>,
            writes: usize,
        }

        impl Write for CountingSink {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.writes += 1;
                self.bytes.extend_from_slice(buf);
                Ok(buf.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let temp = tempfile::tempdir().expect("fixture");
        fs::create_dir(temp.path().join("dir")).expect("dir");
        for name in ["a.txt", "b.txt", "dir/c.txt", "dir/d.txt"] {
            fs::write(temp.path().join(name), b"held").expect("source");
        }
        let capture = capture(temp.path());
        // 1 root dir + 1 subdir + 4 files = 6 nodes; plus 1 header + 1 summary = 8 records.
        let mut lines = CountingSink { bytes: Vec::new(), writes: 0 };
        write_capture(&capture, GraphEncoding::JsonLines, &mut lines, UNIX_EPOCH)
            .expect("write jsonl");
        assert_eq!(lines.writes, 8, "one write call per JSON Lines record");
        assert_eq!(lines.bytes, write(&capture, GraphEncoding::JsonLines));

        // Document: 8 records + begin_nodes + begin_edges + finish("}\n") = 11 write calls.
        let mut doc = CountingSink { bytes: Vec::new(), writes: 0 };
        write_capture(&capture, GraphEncoding::Document, &mut doc, UNIX_EPOCH)
            .expect("write document");
        assert_eq!(doc.writes, 11, "one write call per Document record plus three framing markers");
        assert_eq!(doc.bytes, write(&capture, GraphEncoding::Document));
    }

    #[test]
    fn entry_key_cache_handles_multi_root_siblings_and_unnormalized_raw_parents() {
        let temp = tempfile::tempdir().expect("fixture");
        let paths = ["alpha", "beta"].map(|name| temp.path().join(name));
        for path in &paths {
            fs::create_dir(path).expect("fixture root");
        }
        let capture =
            prepare(&request(&paths, Scope::default()), &Delivery::new(CachePolicy::Off, None));
        let inventory = capture.graph_inventory();
        let r0 = &inventory.roots()[0];
        let r1 = &inventory.roots()[1];
        let attrs = crate::Attrs::default();
        let make_entry = |root, kind, path| InventoryEntry {
            root,
            id: crate::EntryId::ROOT,
            kind,
            path,
            attrs: &attrs,
        };

        let mut cache = EntryKeyCache::default();

        // Root entries have no parent; multi-root empty-parent files must not collide across roots.
        let r0_root = make_entry(r0, EntryKind::Dir, Path::new(""));
        assert_eq!(cache.entry_key(&r0_root), "d:r0:u:");
        assert_eq!(cache.current_key(), "d:r0:u:");
        assert_eq!(cache.parent_key(&r0_root), None);

        let r0_top = make_entry(r0, EntryKind::File, Path::new("top.txt"));
        assert_eq!(cache.entry_key(&r0_top), r0_top.key());
        assert_eq!(cache.current_key(), r0_top.key());
        assert_eq!(cache.parent_key(&r0_top), Some("d:r0:u:"));

        let r1_top = make_entry(r1, EntryKind::File, Path::new("top.txt"));
        assert_eq!(cache.entry_key(&r1_top), r1_top.key());
        assert_eq!(cache.current_key(), r1_top.key());
        assert_eq!(cache.parent_key(&r1_top), Some("d:r1:u:"));

        // Sibling hit under the same root and parent.
        let sib_one = make_entry(r0, EntryKind::File, Path::new("a/b/one.txt"));
        let sib_two = make_entry(r0, EntryKind::File, Path::new("a/b/two.txt"));
        let expected_ab = sib_one.parent_key();
        assert_eq!(cache.parent_key(&sib_one), expected_ab.as_deref());
        assert_eq!(cache.parent_key(&sib_two), expected_ab.as_deref());

        // Distinct raw OsStr bytes whose normalized Path components compare equal must miss.
        let double_sep = make_entry(r0, EntryKind::File, Path::new("a//b/two.txt"));
        let dot_seg = make_entry(r0, EntryKind::File, Path::new("a/./b/three.txt"));
        let p_norm = sib_one.path.parent().expect("a/b");
        let p_double = double_sep.path.parent().expect("a//b");
        let p_dot = dot_seg.path.parent().expect("a/./b");
        assert_eq!(p_norm, p_double);
        assert_eq!(p_norm, p_dot);
        assert_ne!(p_norm.as_os_str(), p_double.as_os_str());
        assert_ne!(p_norm.as_os_str(), p_dot.as_os_str());

        let expected_double = double_sep.parent_key();
        let expected_dot = dot_seg.parent_key();
        assert_ne!(expected_ab, expected_double);
        assert_ne!(expected_ab, expected_dot);
        assert_eq!(cache.parent_key(&double_sep), expected_double.as_deref());
        assert_eq!(cache.parent_key(&dot_seg), expected_dot.as_deref());
        assert_eq!(cache.parent_key(&sib_one), expected_ab.as_deref());
    }
}
