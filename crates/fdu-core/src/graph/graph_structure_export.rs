//! Language-extensible code-structure graph export over a prepared capture.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use super::graph_export::{EntryKeyCache, emit_entry, write_header};
use super::graph_writer::{GraphWriter, Record};
use super::{GraphEncoding, GraphWriteStatus};
use crate::content::{CoverageReason, VerifiedSourceRefusal, read_verified_source};
use crate::emit::{Event, Scalar, Shape, Sink};
use crate::report_format::{emit_bool_field, emit_str_field, emit_u64_field};
use crate::structure::{
    ByteSpan, ExtractionLimits, FileOutcome, RelationKind, StructureEntity, StructureExtractor,
    StructureLanguage, StructureRegistry, enforce_per_file_limits,
};
use crate::{EntryKind, PreparedCapture};

/// Upper bound on cumulative buffered edge target bytes held in memory during one export.
const MAX_TOTAL_EDGE_BYTES: usize = 64 * 1024 * 1024;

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
    let mut nodes = 0_u64;
    let mut attempted_files = 0_u64;
    let mut coverage = StructureCoverage::default();
    let mut pending_edges: Vec<PendingEdge> = Vec::new();
    let mut pending_edge_bytes = 0_usize;
    let mut keys = EntryKeyCache::default();

    inventory.visit(|entry| {
        writer.record(Record::Node, |sink| {
            emit_entry(sink, &entry, &mut keys);
        })?;
        nodes += 1;

        if entry.kind != EntryKind::File {
            return Ok::<_, io::Error>(());
        }

        let index = entry.root.index();
        let Some(candidate) = index.graph_source_candidate(entry.id, entry.path) else {
            coverage.io_error_files += 1;
            return Ok(());
        };
        let Some(language) = StructureLanguage::from_path_and_type(
            entry.path,
            candidate.classification.file_type.as_str(),
        ) else {
            coverage.inapplicable_files += 1;
            return Ok(());
        };
        if !languages.contains(&language) {
            coverage.inapplicable_files += 1;
            return Ok(());
        }
        let Some(extractor) = registry.extractor_for(language) else {
            coverage.inapplicable_files += 1;
            return Ok(());
        };

        if attempted_files >= options.limits.max_total_files as u64 {
            coverage.capped_files += 1;
            return Ok(());
        }
        attempted_files += 1;

        let (read_result, _bytes_read) = read_verified_source(
            index.types(),
            &candidate,
            options.limits.max_file_bytes,
            |bytes| extractor.extract(language, bytes, &options.limits),
        );

        let outcome = match read_result {
            Ok(outcome) => outcome,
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

        match outcome {
            FileOutcome::Admitted(structure) => {
                if enforce_per_file_limits(
                    &structure.entities,
                    &structure.relations,
                    &options.limits,
                )
                .is_err()
                {
                    coverage.capped_files += 1;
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
                    coverage.unsupported_files += 1;
                    return Ok(());
                }
                let entity_count = structure.entities.len() as u64;
                let rel_count = structure.relations.len() as u64;
                let file_edge_bytes = structure
                    .relations
                    .iter()
                    .fold(0usize, |acc, rel| acc.saturating_add(rel.target.len()));
                if coverage.entities.saturating_add(entity_count)
                    > options.limits.max_total_entities as u64
                    || coverage.relations.saturating_add(rel_count)
                        > options.limits.max_total_relations as u64
                    || pending_edge_bytes.saturating_add(file_edge_bytes) > MAX_TOTAL_EDGE_BYTES
                {
                    coverage.capped_files += 1;
                    return Ok(());
                }

                let file_key: Arc<str> = Arc::from(keys.current_key());
                for (idx, entity) in structure.entities.iter().enumerate() {
                    writer.record(Record::Node, |sink| {
                        emit_entity(sink, &file_key, idx, language, entity);
                    })?;
                    nodes += 1;
                }
                for rel in structure.relations {
                    let source_entity = rel.source.filter(|&idx| idx < structure.entities.len());
                    pending_edges.push(PendingEdge {
                        kind: rel.kind,
                        file_key: Arc::clone(&file_key),
                        source_entity,
                        target: rel.target,
                        language,
                        byte_span: rel.byte_span,
                    });
                }
                pending_edge_bytes = pending_edge_bytes.saturating_add(file_edge_bytes);
                coverage.admitted_files += 1;
                coverage.entities += entity_count;
                coverage.relations += rel_count;
            }
            FileOutcome::Inapplicable => coverage.inapplicable_files += 1,
            FileOutcome::Unsupported(_) => coverage.unsupported_files += 1,
            FileOutcome::Capped(_) => coverage.capped_files += 1,
            FileOutcome::ParseError(_) => coverage.parse_error_files += 1,
            FileOutcome::IoError(_) => coverage.io_error_files += 1,
        }
        Ok(())
    })?;

    writer.begin_edges()?;
    let edges = pending_edges.len() as u64;
    for edge in &pending_edges {
        writer.record(Record::Edge, |sink| {
            emit_edge(sink, edge);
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

fn entity_key(file_key: &str, index: usize) -> String {
    format!("e:{file_key}:{index}")
}

fn emit_entity(
    sink: &mut impl Sink,
    file_key: &str,
    index: usize,
    language: StructureLanguage,
    entity: &StructureEntity,
) {
    let key = entity_key(file_key, index);
    let parent = match entity.parent {
        Some(parent_idx) => entity_key(file_key, parent_idx),
        None => file_key.to_owned(),
    };
    emit_str_field(sink, "key", &key);
    emit_str_field(sink, "kind", entity.kind.as_str());
    emit_u64_field(sink, "lsp_kind", u64::from(entity.kind.lsp_symbol_kind()));
    emit_str_field(sink, "name", &entity.name);
    emit_str_field(sink, "parent", &parent);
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

fn emit_edge(sink: &mut impl Sink, edge: &PendingEdge) {
    emit_str_field(sink, "kind", edge.kind.as_str());
    if let Some(idx) = edge.source_entity {
        let source = entity_key(&edge.file_key, idx);
        emit_str_field(sink, "source", &source);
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
}
