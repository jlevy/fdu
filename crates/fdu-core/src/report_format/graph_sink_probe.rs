//! Qualify record-boundary output against an actual retained index.
//!
//! The metadata fixture uses a detached copying baseline. The Python class corpus
//! supplies an already owned, report-joined capture.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use serde_json::Value;

use super::{
    emit_bool_field, emit_path_fields, emit_str_field, emit_u64_field, hex_bytes, raw_os_identity,
};
use crate::content::content_python_declarations::{
    ClassBaseBinding, PythonClassBase, PythonDeclarationKind, PythonObservation, PythonPreparation,
    PythonProducer,
};
use crate::emit::{Event, IoFmt, JsonSink, Scalar, Shape, Sink};
use crate::{Attrs, EntryId, EntryKind, Index, IndexHandle, Observation, Op, ScanConfig};

#[derive(Default, Debug)]
struct WalkStats {
    visited: u64,
    edges: u64,
}

struct RetainedClasses<'a> {
    prepared: &'a PythonPreparation,
    producer: PythonProducer,
    report_files: BTreeMap<String, usize>,
    selected: Option<CapturedClassGraph>,
    pending_targets: BTreeSet<String>,
}

#[derive(Debug)]
pub(crate) struct AuthoredBaseLink {
    pub(crate) span: (u32, u32),
    pub(crate) resolution: AuthoredBaseResolution,
}

#[derive(Debug)]
pub(crate) enum AuthoredBaseResolution {
    Target { file_key: String, class_start: u32 },
    Refused(&'static str),
}

pub(crate) type AuthoredBaseLinks = BTreeMap<String, BTreeMap<(u32, u32), AuthoredBaseLink>>;

pub(super) struct CapturedClassGraph {
    pub(super) files: BTreeSet<String>,
    pub(super) links: AuthoredBaseLinks,
}

impl RetainedClasses<'_> {
    fn has_classes(&self, file_key: &str) -> bool {
        self.selected.as_ref().is_none_or(|selected| selected.files.contains(file_key))
    }
}

const GRAPH_SCHEMA: &str = "fdu.graph/1";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GraphEncoding {
    JsonLines,
    Document,
}

#[derive(Clone, Copy)]
enum Record {
    Header,
    Node,
    Edge,
    Summary,
}

impl Record {
    const fn fields(self) -> (&'static str, &'static str) {
        match self {
            Self::Header => ("header", "inventory"),
            Self::Node => ("node", "node"),
            Self::Edge => ("edge", "edge"),
            Self::Summary => ("summary", "summary"),
        }
    }
}

// Each payload finishes its own JsonSink. Propagate its write error before the
// traversal starts another payload in either envelope.
struct GraphWriter<'a> {
    out: &'a mut dyn Write,
    encoding: GraphEncoding,
    array_has_item: bool,
}

impl<'a> GraphWriter<'a> {
    fn new(out: &'a mut dyn Write, encoding: GraphEncoding) -> Self {
        Self { out, encoding, array_has_item: false }
    }

    fn record(
        &mut self,
        record: Record,
        emit: impl FnOnce(&mut JsonSink<IoFmt<'_>>),
    ) -> io::Result<()> {
        let (kind, field) = record.fields();
        let lines = matches!(self.encoding, GraphEncoding::JsonLines);
        if !lines {
            match record {
                Record::Header => {
                    write!(self.out, "{{\"schema\": \"{GRAPH_SCHEMA}\", \"inventory\": ")?;
                }
                Record::Node | Record::Edge => {
                    if self.array_has_item {
                        self.out.write_all(b", ")?;
                    }
                    self.array_has_item = true;
                }
                Record::Summary => self.out.write_all(b"], \"summary\": ")?,
            }
        }
        let mut sink = JsonSink::line_to(self.out);
        if lines {
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(&mut sink, "record", kind);
            if matches!(record, Record::Header) {
                emit_str_field(&mut sink, "schema", GRAPH_SCHEMA);
            }
            sink.event(Event::Key(field));
        }
        sink.event(Event::BeginMap(Shape::Inline));
        emit(&mut sink);
        sink.event(Event::EndMap);
        if lines {
            sink.event(Event::EndMap);
        }
        sink.finish().finish()?;
        if lines {
            self.out.write_all(b"\n")?;
        }
        Ok(())
    }

    fn begin_nodes(&mut self) -> io::Result<()> {
        if matches!(self.encoding, GraphEncoding::Document) {
            self.out.write_all(b", \"nodes\": [")?;
        }
        Ok(())
    }

    fn begin_edges(&mut self) -> io::Result<()> {
        if matches!(self.encoding, GraphEncoding::Document) {
            self.out.write_all(b"], \"edges\": [")?;
            self.array_has_item = false;
        }
        Ok(())
    }

    fn finish(self) -> io::Result<()> {
        if matches!(self.encoding, GraphEncoding::Document) {
            self.out.write_all(b"}\n")?;
        }
        self.out.flush()
    }
}

fn write_graph(index: &Index, out: &mut dyn Write, stats: &mut WalkStats) -> io::Result<()> {
    write_graph_scope(index, GraphWriter::new(out, GraphEncoding::JsonLines), stats, &mut None)
}

pub(super) fn write_retained_class_graph(
    index: &Index,
    prepared: &PythonPreparation,
    report_files: BTreeMap<String, usize>,
    selected: Option<CapturedClassGraph>,
    encoding: GraphEncoding,
    out: &mut dyn Write,
) -> io::Result<()> {
    let pending_targets = selected
        .iter()
        .flat_map(|capture| capture.links.values())
        .flat_map(|bases| bases.values())
        .filter_map(|base| match &base.resolution {
            AuthoredBaseResolution::Target { file_key, class_start } => {
                Some(class_key(file_key, *class_start))
            }
            AuthoredBaseResolution::Refused(_) => None,
        })
        .collect();
    let mut scope = Some(RetainedClasses {
        prepared,
        producer: prepared.producer(),
        report_files,
        selected,
        pending_targets,
    });
    write_graph_scope(index, GraphWriter::new(out, encoding), &mut WalkStats::default(), &mut scope)
}

fn write_graph_scope(
    index: &Index,
    mut out: GraphWriter<'_>,
    stats: &mut WalkStats,
    classes: &mut Option<RetainedClasses<'_>>,
) -> io::Result<()> {
    out.record(Record::Header, |sink| {
        sink.event(Event::Key("roots"));
        sink.event(Event::BeginSeq(Shape::Inline));
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "key", "r0");
        emit_str_field(sink, "label", if classes.is_some() { "python-corpus" } else { "fixture" });
        sink.event(Event::EndMap);
        sink.event(Event::EndSeq);
        emit_str_field(
            sink,
            "revision",
            if classes.is_some() { "retained-class-proof" } else { "sink-proof" },
        );
        sink.event(Event::Key("scope"));
        sink.event(Event::BeginMap(Shape::Inline));
        if classes.is_some() {
            emit_str_field(sink, "selection", "python-file-owned-classes-and-bases");
        }
        sink.event(Event::EndMap);
        sink.event(Event::Key("producers"));
        sink.event(Event::BeginSeq(Shape::Inline));
        if let Some(scope) = classes.as_ref() {
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(sink, "id", scope.producer.analyzer.0);
            emit_u64_field(sink, "version", u64::from(scope.producer.version.0));
            sink.event(Event::EndMap);
        }
        sink.event(Event::EndSeq);
    })?;
    out.begin_nodes()?;
    write_node(index, EntryId::ROOT, &mut out, stats, classes)?;
    if let Some(scope) = classes.as_ref() {
        if !scope.report_files.is_empty() {
            return Err(io::Error::other("report contains files with no retained graph coverage"));
        }
        if !scope.pending_targets.is_empty() {
            return Err(io::Error::other("authored graph target is missing its emitted class"));
        }
    }
    out.begin_edges()?;
    if let Some(scope) = classes.as_mut() {
        write_edges(index, EntryId::ROOT, &mut out, stats, scope)?;
        if scope
            .selected
            .as_ref()
            .is_some_and(|selected| selected.links.values().any(|rows| !rows.is_empty()))
        {
            return Err(io::Error::other("authored graph link is missing its emitted base"));
        }
    }
    out.record(Record::Summary, |sink| {
        emit_bool_field(sink, "complete", true);
        emit_u64_field(sink, "nodes", stats.visited);
        emit_u64_field(sink, "edges", stats.edges);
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
        sink.event(Event::EndMap);
    })?;
    out.finish()
}

pub(super) fn path_key(root: &str, kind: EntryKind, path: &Path) -> String {
    let (encoding, hex) = raw_os_identity(path.as_os_str())
        .unwrap_or_else(|| ("utf8", hex_bytes(path.to_str().expect("UTF-8 path").bytes())));
    key_from_identity(root, kind, encoding, &hex)
}

pub(super) fn key_from_identity(root: &str, kind: EntryKind, encoding: &str, hex: &str) -> String {
    let kind = match kind {
        EntryKind::Dir => "d",
        EntryKind::File => "f",
        _ => panic!("graph inventory key requires a file or directory"),
    };
    let tag = match encoding {
        "utf8" => "u",
        "unix-bytes" => "b",
        "windows-wtf16le" => "w",
        _ => panic!("unexpected report path encoding {encoding}"),
    };
    format!("{kind}:{root}:{tag}:{hex}")
}

fn write_node(
    index: &Index,
    id: EntryId,
    out: &mut GraphWriter<'_>,
    stats: &mut WalkStats,
    classes: &mut Option<RetainedClasses<'_>>,
) -> io::Result<()> {
    let path = index.path_of(id).expect("retained path");
    let kind = index.kind(&path).expect("retained kind");
    assert!(matches!(kind, EntryKind::File | EntryKind::Dir));
    let node_key = path_key("r0", kind, &path);
    let parent = path.parent().map(|parent| path_key("r0", EntryKind::Dir, parent));
    let file_classes = if let Some(scope) = classes.as_mut().filter(|_| kind == EntryKind::File) {
        if scope.report_files.remove(&node_key) != Some(0) {
            return Err(io::Error::other(format!("graph file {path:?} has no unique report row")));
        }
        if scope.has_classes(&node_key) {
            let retained = retained_graph_file(index, &path, scope)?;
            Some((scope.producer, retained, &mut scope.pending_targets))
        } else {
            None
        }
    } else {
        None
    };
    stats.visited += 1;
    out.record(Record::Node, |sink| {
        emit_str_field(sink, "key", &node_key);
        emit_str_field(sink, "kind", if kind == EntryKind::Dir { "dir" } else { "file" });
        emit_str_field(sink, "root", "r0");
        emit_path_fields(sink, &path);
        sink.event(Event::Key("parent"));
        sink.event(Event::Scalar(parent.as_deref().map_or(Scalar::Null, Scalar::Str)));
        if let Some((producer, _, _)) = &file_classes {
            sink.event(Event::Key("coverage"));
            sink.event(Event::BeginSeq(Shape::Inline));
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(sink, "producer", producer.analyzer.0);
            emit_str_field(sink, "outcome", "complete");
            sink.event(Event::EndMap);
            sink.event(Event::EndSeq);
        }
    })?;
    if let Some((producer, retained, pending_targets)) = file_classes {
        write_file_classes(retained, &node_key, producer, pending_targets, out, stats)?;
    }
    for (_, child) in index.children_of(id).expect("retained children") {
        write_node(index, child, out, stats, classes)?;
    }
    Ok(())
}

fn retained_graph_file<'index>(
    index: &'index Index,
    path: &Path,
    scope: &RetainedClasses<'_>,
) -> io::Result<&'index PythonObservation> {
    let retained = index
        .content()
        .ok_or_else(|| io::Error::other("missing retained content"))?
        .python_file(path, scope.prepared)
        .map_err(|reason| {
            io::Error::other(format!("{path:?}: retained graph refused: {reason:?}"))
        })?;
    if retained.class_bases().is_none() {
        return Err(io::Error::other(format!("{path:?}: class bases were never admitted")));
    }
    Ok(retained)
}

fn class_key(file_key: &str, start: u32) -> String {
    format!("e:{file_key}:{start}")
}

fn write_file_classes(
    retained: &PythonObservation,
    file_key: &str,
    producer: PythonProducer,
    pending_targets: &mut BTreeSet<String>,
    out: &mut GraphWriter<'_>,
    stats: &mut WalkStats,
) -> io::Result<()> {
    let source = std::str::from_utf8(retained.source()).map_err(io::Error::other)?;
    for row in retained
        .declarations()
        .iter()
        .filter(|row| row.owner.is_none() && row.kind == PythonDeclarationKind::Class)
    {
        let name = source
            .get(row.name_start as usize..row.name_end as usize)
            .ok_or_else(|| io::Error::other("retained class name is outside original bytes"))?;
        let entity_key = class_key(file_key, row.start);
        out.record(Record::Node, |sink| {
            emit_str_field(sink, "key", &entity_key);
            emit_str_field(sink, "kind", "entity");
            emit_str_field(sink, "file", file_key);
            emit_str_field(sink, "parent", file_key);
            emit_str_field(sink, "entity_kind", "class");
            emit_str_field(sink, "name", name);
            emit_str_field(sink, "producer", producer.analyzer.0);
            for (field, offset) in [
                ("start", row.start),
                ("end", row.end),
                ("name_start", row.name_start),
                ("name_end", row.name_end),
                ("header_end", row.header_end),
            ] {
                emit_u64_field(sink, field, u64::from(offset));
            }
        })?;
        pending_targets.remove(&entity_key);
        stats.visited += 1;
    }
    Ok(())
}

fn write_edges(
    index: &Index,
    id: EntryId,
    out: &mut GraphWriter<'_>,
    stats: &mut WalkStats,
    scope: &mut RetainedClasses<'_>,
) -> io::Result<()> {
    let path = index.path_of(id).expect("retained path");
    if index.kind(&path) == Some(EntryKind::File) {
        let file_key = path_key("r0", EntryKind::File, &path);
        if !scope.has_classes(&file_key) {
            return Ok(());
        }
        let payload = retained_graph_file(index, &path, scope)?;
        let mut linked =
            scope.selected.as_mut().and_then(|selected| selected.links.remove(&file_key));
        let declarations = payload.declarations();
        let source = std::str::from_utf8(payload.source()).map_err(io::Error::other)?;
        for base in payload.class_bases().expect("verified graph payload") {
            let declaration = declarations
                .binary_search_by_key(&base.class_start, |row| row.start)
                .map_err(|_| io::Error::other("class base does not name a retained class"))?;
            if declarations[declaration].owner.is_none() {
                let imported = linked
                    .as_mut()
                    .and_then(|rows| rows.remove(&(base.class_start, base.base_ordinal)));
                write_class_base(base, source, &file_key, scope.producer, imported, out)?;
                stats.edges += 1;
            }
        }
        if linked.is_some_and(|rows| !rows.is_empty()) {
            return Err(io::Error::other("authored graph link is missing its emitted base"));
        }
    }
    for (_, child) in index.children_of(id).expect("retained children") {
        write_edges(index, child, out, stats, scope)?;
    }
    Ok(())
}

fn write_class_base(
    base: &PythonClassBase,
    source: &str,
    file_key: &str,
    producer: PythonProducer,
    imported: Option<AuthoredBaseLink>,
    out: &mut GraphWriter<'_>,
) -> io::Result<()> {
    let from = class_key(file_key, base.class_start);
    let (start, end) = base.span;
    let text = source
        .get(start as usize..end as usize)
        .ok_or_else(|| io::Error::other("base text is outside original bytes"))?;
    let checked = imported.is_some();
    let (outcome, resolution, target) = if let Some(link) = imported {
        if link.span != base.span || base.binding != ClassBaseBinding::NoPriorClass {
            return Err(io::Error::other("authored graph link does not match the retained base"));
        }
        match link.resolution {
            AuthoredBaseResolution::Target { file_key: target_file, class_start }
                if target_file != file_key =>
            {
                ("authored_imported_class", "resolved", Some(class_key(&target_file, class_start)))
            }
            AuthoredBaseResolution::Target { .. } => {
                return Err(io::Error::other(
                    "authored graph link does not match the retained base",
                ));
            }
            // A failed module search can explain the authored lookup, but cannot
            // establish the class target or its runtime availability.
            AuthoredBaseResolution::Refused(reason) => (reason, "unresolved", None),
        }
    } else {
        match base.binding {
            ClassBaseBinding::AuthoredClass { target_class_start } => {
                ("authored_class", "resolved", Some(class_key(file_key, target_class_start)))
            }
            ClassBaseBinding::MultipleWrites => ("multiple_writes", "ambiguous", None),
            ClassBaseBinding::OutsideScope => ("outside_scope", "unresolved", None),
            ClassBaseBinding::OpaqueModuleBinding => ("opaque_module_binding", "unresolved", None),
            ClassBaseBinding::NoPriorClass => ("no_prior_class", "unresolved", None),
        }
    };
    out.record(Record::Edge, |sink| {
        emit_str_field(sink, "from", &from);
        if let Some(target) = &target {
            emit_str_field(sink, "to", target);
        }
        emit_str_field(sink, "kind", "inherits");
        emit_str_field(sink, "text", text);
        emit_str_field(sink, "resolution", resolution);
        emit_str_field(sink, "binding_outcome", outcome);
        if checked {
            emit_str_field(sink, "runtime_availability", "unassessed");
        }
        emit_str_field(sink, "producer", producer.analyzer.0);
        emit_u64_field(sink, "base_ordinal", u64::from(base.base_ordinal));
        emit_u64_field(sink, "start", u64::from(start));
        emit_u64_field(sink, "end", u64::from(end));
    })
}

#[test]
fn imported_base_edge_requires_the_original_span_and_unbound_same_file_base() {
    use crate::content::AnalyzerId;

    let producer = PythonProducer {
        analyzer: AnalyzerId("test-graph"),
        version: crate::content::AnalyzerVersion(1),
        options: crate::content::OptionsFingerprint(0),
    };
    let source_file = "f:r0:u:612e7079";
    let target_file = "f:r0:u:622e7079";
    let link = |span, file: &str| AuthoredBaseLink {
        span,
        resolution: AuthoredBaseResolution::Target { file_key: file.to_owned(), class_start: 20 },
    };
    let base = PythonClassBase {
        class_start: 5,
        base_ordinal: 0,
        span: (0, 4),
        binding: ClassBaseBinding::NoPriorClass,
    };
    let mut output = Vec::new();
    let refusal = |span| AuthoredBaseLink {
        span,
        resolution: AuthoredBaseResolution::Refused("missing_local"),
    };
    for (base, link) in [
        (base, link((1, 4), target_file)),
        (base, refusal((1, 4))),
        (PythonClassBase { binding: ClassBaseBinding::MultipleWrites, ..base }, refusal(base.span)),
        (base, link(base.span, source_file)),
        (
            PythonClassBase { binding: ClassBaseBinding::MultipleWrites, ..base },
            link(base.span, target_file),
        ),
    ] {
        assert!(
            write_class_base(
                &base,
                "Base",
                source_file,
                producer,
                Some(link),
                &mut GraphWriter::new(&mut output, GraphEncoding::JsonLines),
            )
            .is_err()
        );
        assert_eq!(output, [] as [u8; 0]);
    }
    write_class_base(
        &base,
        "Base",
        source_file,
        producer,
        Some(link(base.span, target_file)),
        &mut GraphWriter::new(&mut output, GraphEncoding::JsonLines),
    )
    .expect("matching authored base");
    let rows = records(&output);
    assert_eq!(rows[0]["edge"]["to"], class_key(target_file, 20));
    assert_eq!(rows[0]["edge"]["runtime_availability"], "unassessed");

    output.clear();
    for imported in [None, Some(refusal(base.span))] {
        write_class_base(
            &base,
            "Base",
            source_file,
            producer,
            imported,
            &mut GraphWriter::new(&mut output, GraphEncoding::JsonLines),
        )
        .expect("unresolved authored base");
    }
    let rows = records(&output);
    let raw = &rows[0]["edge"];
    let checked = &rows[1]["edge"];
    assert_eq!(raw["binding_outcome"], "no_prior_class");
    assert!(raw.get("runtime_availability").is_none());
    assert_eq!(checked["binding_outcome"], "missing_local");
    assert_eq!(checked["runtime_availability"], "unassessed");
    assert_eq!(checked["resolution"], "unresolved");
    assert!(checked.get("to").is_none());
    for field in ["from", "base_ordinal", "start", "end", "text"] {
        assert_eq!(checked[field], raw[field]);
    }
}

fn fixture() -> (tempfile::TempDir, IndexHandle) {
    let root = tempfile::tempdir().expect("fixture root");
    std::fs::create_dir(root.path().join("nested")).expect("fixture directory");
    std::fs::write(root.path().join("a.rs"), b"fn a() {}\n").expect("fixture source");
    std::fs::write(root.path().join("nested/b.py"), b"pass\n").expect("fixture source");
    let (index, scan) = crate::scan::scan_into_index(root.path(), &ScanConfig::default())
        .expect("scan actual fixture");
    assert!(scan.is_complete(), "fixture inventory is complete");
    assert_eq!(index.total().files, 2);
    (root, IndexHandle::new(index))
}

pub(super) fn records(bytes: &[u8]) -> Vec<Value> {
    std::str::from_utf8(bytes)
        .expect("UTF-8 stream")
        .lines()
        .map(|line| serde_json::from_str(line).expect("complete JSON record"))
        .collect()
}

pub(crate) fn assert_document_matches_records(document: &[u8], rows: &[Value]) {
    let document: Value = serde_json::from_slice(document).expect("complete graph document");
    let header = &rows[0];
    let summary = rows.last().expect("terminal summary");
    assert_eq!(header["record"], "header");
    assert_eq!(summary["record"], "summary");
    let values = |kind| {
        rows.iter().filter(|row| row["record"] == kind).map(|row| &row[kind]).collect::<Vec<_>>()
    };
    assert_eq!(
        document,
        serde_json::json!({
            "schema": header["schema"],
            "inventory": header["inventory"],
            "nodes": values("node"),
            "edges": values("edge"),
            "summary": summary["summary"],
        }),
    );
}

fn assert_complete(bytes: &[u8], nodes: u64) {
    assert_complete_records(&records(bytes), nodes);
}

pub(super) fn assert_complete_records(rows: &[Value], nodes: u64) {
    assert_eq!(rows[0]["record"], "header");
    assert_eq!(rows[0]["schema"], "fdu.graph/1");
    assert_eq!(rows.len(), usize::try_from(nodes).expect("node count") + 2);
    assert!(rows[1..rows.len() - 1].iter().all(|row| row["record"] == "node"));
    let summary = rows.last().expect("terminal record");
    assert_eq!(summary["record"], "summary");
    assert_eq!(summary["summary"]["nodes"], nodes);
    assert_eq!(summary["summary"]["edges"], 0);
    assert_eq!(summary["summary"]["complete"], true);
}

struct GatedSink {
    bytes: Vec<u8>,
    reached: Option<mpsc::Sender<()>>,
    release: mpsc::Receiver<()>,
}

impl Write for GatedSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        if bytes == b"\n"
            && let Some(reached) = self.reached.take()
        {
            reached.send(()).map_err(io::Error::other)?;
            self.release.recv().map_err(io::Error::other)?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_stalled_stream_allows_a_commit_and_retains_its_original_inventory() {
    let (_root, handle) = fixture();
    // snapshot() clones under the owner's read boundary, then releases the guard.
    let captured = Arc::new(handle.snapshot().expect("detached copying baseline"));
    let (reached_tx, reached_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let writer = std::thread::spawn(move || {
        let mut out =
            GatedSink { bytes: Vec::new(), reached: Some(reached_tx), release: release_rx };
        let mut stats = WalkStats::default();
        let result = write_graph(&captured, &mut out, &mut stats);
        (result, out.bytes, stats)
    });
    let reached = reached_rx.recv_timeout(Duration::from_secs(10));
    let (commit_tx, commit_rx) = mpsc::channel();
    let owner = handle.clone();
    let committer = std::thread::spawn(move || {
        let result = owner.apply(&Observation::new(vec![Op::Upsert {
            path: "later.ts".into(),
            kind: EntryKind::File,
            attrs: Attrs { size: 7, allocated: 7, ..Attrs::default() },
        }]));
        let _ = commit_tx.send(result);
    });
    let committed_while_blocked = commit_rx.recv_timeout(Duration::from_secs(10));
    // Release and join before any assertion, including the timeout assertions.
    let released = release_tx.send(());
    let written = writer.join();
    let joined = committer.join();
    reached.expect("writer reached the header boundary");
    released.expect("release blocked writer");
    joined.expect("commit thread");
    committed_while_blocked.expect("commit completed while output was blocked").expect("commit");
    let (result, bytes, stats) = written.expect("writer thread");
    result.expect("stream completed");
    assert_eq!(stats.visited, 4);
    assert_complete(&bytes, 4);
    assert!(records(&bytes).iter().all(|row| row["node"]["path"] != "later.ts"));
    assert_eq!(handle.kind(Path::new("later.ts")).expect("live kind"), Some(EntryKind::File));
    assert_eq!(handle.snapshot().expect("new live snapshot").total().files, 3);
}

struct ScriptedSink {
    bytes: Vec<u8>,
    fail_after: Option<usize>,
    fail_flush: bool,
    short_writes: bool,
    interrupt_next: bool,
    flushes: usize,
}

impl ScriptedSink {
    fn new(fail_after: Option<usize>) -> Self {
        Self {
            bytes: Vec::new(),
            fail_after,
            fail_flush: false,
            short_writes: false,
            interrupt_next: false,
            flushes: 0,
        }
    }
}

impl Write for ScriptedSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.interrupt_next {
            self.interrupt_next = false;
            return Err(io::Error::new(io::ErrorKind::Interrupted, "retry this write"));
        }
        let remaining = self.fail_after.map_or(usize::MAX, |limit| limit - self.bytes.len());
        if remaining == 0 {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "scripted write failure"));
        }
        let accepted =
            bytes.len().min(remaining).min(if self.short_writes { 2 } else { usize::MAX });
        self.bytes.extend_from_slice(&bytes[..accepted]);
        self.interrupt_next = self.short_writes;
        Ok(accepted)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.fail_flush { Err(io::Error::other("scripted flush failure")) } else { Ok(()) }
    }
}

#[test]
fn early_failure_stops_before_another_node_or_terminal_summary() {
    let (_root, handle) = fixture();
    let index = handle.snapshot().expect("snapshot");
    let mut complete = Vec::new();
    write_graph(&index, &mut complete, &mut WalkStats::default()).expect("baseline");
    let header_end = complete.iter().position(|byte| *byte == b'\n').expect("header") + 1;
    let mut sink = ScriptedSink::new(Some(header_end + 2));
    let mut stats = WalkStats::default();
    let error = write_graph(&index, &mut sink, &mut stats).expect_err("early write failure");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(stats.visited, 1, "no subsequent node was traversed");
    assert_eq!(sink.flushes, 0);
    assert!(!String::from_utf8_lossy(&sink.bytes).contains("summary"));
}

#[test]
fn a_final_write_failure_can_leave_a_parseable_summary_and_still_fail() {
    let (_root, handle) = fixture();
    let index = handle.snapshot().expect("snapshot");
    let mut complete = Vec::new();
    write_graph(&index, &mut complete, &mut WalkStats::default()).expect("baseline");
    let mut sink = ScriptedSink::new(Some(complete.len() - 1));
    let error = write_graph(&index, &mut sink, &mut WalkStats::default())
        .expect_err("terminal newline write failed");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_complete(&sink.bytes, 4);
    assert_eq!(sink.flushes, 0);
}

#[test]
fn flush_failure_reports_failure_after_a_complete_stream() {
    let (_root, handle) = fixture();
    let mut sink = ScriptedSink::new(None);
    sink.fail_flush = true;
    let error =
        write_graph(&handle.snapshot().expect("snapshot"), &mut sink, &mut WalkStats::default())
            .expect_err("flush failed");
    assert_eq!(error.kind(), io::ErrorKind::Other);
    assert_eq!(sink.flushes, 1);
    assert_complete(&sink.bytes, 4);
}

#[test]
fn short_writes_and_interruptions_preserve_every_record() {
    let (_root, handle) = fixture();
    let index = handle.snapshot().expect("snapshot");
    let mut expected = Vec::new();
    write_graph(&index, &mut expected, &mut WalkStats::default()).expect("baseline");
    let mut sink = ScriptedSink::new(None);
    sink.short_writes = true;
    sink.interrupt_next = true;
    write_graph(&index, &mut sink, &mut WalkStats::default()).expect("retry and finish");
    assert_eq!(sink.bytes, expected);
    assert_eq!(sink.flushes, 1);
    assert_complete(&sink.bytes, 4);
}

#[test]
fn document_preserves_record_boundary_write_and_flush_errors() {
    let (_root, handle) = fixture();
    let index = handle.snapshot().expect("snapshot");
    let write_document = |out: &mut dyn Write, stats: &mut WalkStats| {
        write_graph_scope(&index, GraphWriter::new(out, GraphEncoding::Document), stats, &mut None)
    };
    let mut document = Vec::new();
    write_document(&mut document, &mut WalkStats::default()).expect("baseline document");
    let mut lines = Vec::new();
    write_graph(&index, &mut lines, &mut WalkStats::default()).expect("baseline stream");
    assert_document_matches_records(&document, &records(&lines));

    let before_root = std::str::from_utf8(&document)
        .expect("JSON text")
        .find("\"nodes\": [")
        .expect("node array")
        + "\"nodes\": [".len();
    let mut early = ScriptedSink::new(Some(before_root + 2));
    let mut stats = WalkStats::default();
    let error = write_document(&mut early, &mut stats).expect_err("first node write failure");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(stats.visited, 1);
    assert_eq!(early.flushes, 0);
    assert!(!String::from_utf8_lossy(&early.bytes).contains("summary"));

    let mut late = ScriptedSink::new(Some(document.len() - 1));
    let error = write_document(&mut late, &mut WalkStats::default())
        .expect_err("terminal newline write failure");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(late.flushes, 0);
    assert_document_matches_records(&late.bytes, &records(&lines));

    let mut flush = ScriptedSink::new(None);
    flush.fail_flush = true;
    flush.short_writes = true;
    flush.interrupt_next = true;
    let error = write_document(&mut flush, &mut WalkStats::default()).expect_err("flush failure");
    assert_eq!(error.kind(), io::ErrorKind::Other);
    assert_eq!(flush.flushes, 1);
    assert_eq!(flush.bytes, document);
}

#[cfg(unix)]
const EXPECTED_METADATA_GRAPH: &str = r#"{"record":"header","schema":"fdu.graph/1","inventory":{"roots":[{"key":"r0","label":"fixture"}],"revision":"sink-proof","scope":{},"producers":[]}}
{"record":"node","node":{"key":"d:r0:u:","kind":"dir","root":"r0","path":"","parent":null}}
{"record":"node","node":{"key":"f:r0:u:612e7273","kind":"file","root":"r0","path":"a.rs","parent":"d:r0:u:"}}
{"record":"node","node":{"key":"d:r0:u:6e6573746564","kind":"dir","root":"r0","path":"nested","parent":"d:r0:u:"}}
{"record":"node","node":{"key":"f:r0:u:6e65737465642f622e7079","kind":"file","root":"r0","path":"nested/b.py","parent":"d:r0:u:6e6573746564"}}
{"record":"summary","summary":{"complete":true,"nodes":4,"edges":0,"coverage":{"unread_files":0,"unsupported_files":0,"truncated_files":0,"capped_files":0,"unreliable_files":0}}}
"#;

#[cfg(unix)]
#[test]
fn completed_metadata_stream_matches_the_pinned_graph_fixture() {
    let (_root, handle) = fixture();
    let mut output = Vec::new();
    write_graph(&handle.snapshot().expect("snapshot"), &mut output, &mut WalkStats::default())
        .expect("complete fixture");
    assert_eq!(records(&output), records(EXPECTED_METADATA_GRAPH.as_bytes()));
}
