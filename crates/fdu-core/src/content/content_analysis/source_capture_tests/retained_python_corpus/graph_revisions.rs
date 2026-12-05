//! Exercise the private authored-class graph across one retained index's revisions.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use crate::content::content_python_declarations::{PythonAdmissionLimits, PythonPreparation};
use crate::content::{AnalysisApplyOutcome, AnalysisCandidate};
use crate::report_format::shared_capture_probe::{
    AuthoredBaseLink, AuthoredBaseLinks, AuthoredBaseResolution, CapturedAuthoredBaseLinks,
    GraphEncoding, RetainedPythonReportJoin, assert_document_matches_records,
};
use crate::{Index, ScanConfig};

use super::super::REQUEST;
use super::super::verified_parser_client::{
    MAX_FACTS, REQUEST_BYTES, Worker, WorkerProjection, observe_retained_python,
    retained_worker_from,
};
use super::super::verified_source_replay::{
    Corpus, required_path, scan_corpus, source_candidates, source_name,
};
use super::{
    CycleLimits, DEPENDENCY_PRODUCER, ModuleProjection, ModuleRequest, capture_file,
    persist_capture, write_import_modules, write_line,
};

const INITIALIZER: &str = "src/pkg/__init__.py";
const BASE: &str = "src/pkg/base.py";
const CHILD: &str = "src/pkg/child.py";
const INITIALIZER_SOURCE: &[u8] = b"# package\n";
const BASE_SOURCE: &[u8] = b"class Base: pass\n";
const CHILD_SOURCE: &[u8] = b"from .base import Base\nclass Child(Base): pass\n";
const REPLACEMENT: &[u8] = b"class Replacement: pass\n";
const REVISION_LIMITS: PythonAdmissionLimits = PythonAdmissionLimits {
    source_bytes: REQUEST_BYTES,
    declarations: MAX_FACTS,
    retained_bytes: 4096,
    retained_files: 3,
    retained_declarations: 16,
};

fn revision_request(projection: ModuleProjection) -> ModuleRequest {
    ModuleRequest {
        root: PathBuf::from("src"),
        metadata_entries: 32,
        projection,
        cycle_limits: Some(CycleLimits {
            vertices: 32,
            occurrences: 128,
            edges: 64,
            key_bytes: 4096,
            traversal_words: 4096,
        }),
    }
}

fn read_pending(
    index: &mut Arc<Index>,
    prepared: &PythonPreparation,
    worker: &mut Worker,
) -> io::Result<Vec<String>> {
    let mut reads = Vec::new();
    for candidate in index.pending_analysis_candidates(REQUEST) {
        let (observation, bytes) = observe_retained_python(index, &candidate, prepared, worker);
        assert!(bytes > 0, "the nonempty fixture must be read");
        assert_eq!(observation.apply(Arc::make_mut(index)), AnalysisApplyOutcome::Applied);
        reads.push(source_name(&candidate.relative_path)?);
    }
    reads.sort_unstable();
    Ok(reads)
}

fn fresh_revision(
    root: &Path,
    worker: &mut Worker,
) -> io::Result<(Arc<Index>, PythonPreparation, Vec<String>)> {
    let Corpus { mut index, .. } = scan_corpus(root, &["py"])?;
    let prepared = index.prepare_python_declarations(DEPENDENCY_PRODUCER, REVISION_LIMITS);
    let mut index = Arc::new(index);
    let reads = read_pending(&mut index, &prepared, worker)?;
    Ok((index, prepared, reads))
}

fn reconcile_revision(index: &mut Arc<Index>) -> io::Result<()> {
    let config = ScanConfig { read_controls: false, ..ScanConfig::default() };
    let report = crate::scan::reconcile_subtree(
        Arc::make_mut(index),
        Path::new("src/pkg"),
        &config,
        &mut |_| {},
    )
    .map_err(io::Error::other)?;
    assert!(report.is_complete(), "{:?}", report.scan.errors);
    Ok(())
}

fn assert_retained_importer(
    frozen: &Index,
    current: &Index,
    prepared: &PythonPreparation,
) -> io::Result<()> {
    let original = source_candidates(frozen, &["py"])?;
    let retained = source_candidates(current, &["py"])?;
    for (path, source) in [(INITIALIZER, INITIALIZER_SOURCE), (CHILD, CHILD_SOURCE)] {
        let find = |candidates: &[(String, AnalysisCandidate)]| {
            let (_, row) = candidates.iter().find(|(name, _)| name == path).expect("source");
            (row.entry_id, row.revision)
        };
        assert_eq!(find(&original), find(&retained), "{path}: unrelated entry changed");
        let original = frozen
            .content()
            .expect("frozen content")
            .python_file(Path::new(path), prepared)
            .expect("frozen facts");
        let retained = current
            .content()
            .expect("current content")
            .python_file(Path::new(path), prepared)
            .expect("unaffected file must retain qualified Python facts without a reread");
        assert_eq!(retained.source(), source);
        assert_eq!(retained, original, "{path}: unrelated Python observation changed");
    }
    Ok(())
}

fn capture_projection(
    index: &Arc<Index>,
    prepared: &PythonPreparation,
    worker: &Worker,
    projection: ModuleProjection,
    output: &mut Vec<u8>,
) -> io::Result<()> {
    write_import_modules(
        index,
        prepared,
        &source_candidates(index, &["py"])?,
        &revision_request(projection),
        worker.starts(),
        output,
    )
}

fn records(bytes: &[u8]) -> io::Result<Vec<Value>> {
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    text.lines().map(|line| serde_json::from_str(line).map_err(io::Error::other)).collect()
}

struct RevisionGraph {
    jsonl: Vec<u8>,
    document: Vec<u8>,
    rows: Vec<Value>,
    outcome: String,
}

impl RevisionGraph {
    fn capture(
        index: &Arc<Index>,
        prepared: &PythonPreparation,
        worker: &Worker,
    ) -> io::Result<Self> {
        let mut jsonl = Vec::new();
        capture_projection(
            index,
            prepared,
            worker,
            ModuleProjection::AuthoredGraph(GraphEncoding::JsonLines),
            &mut jsonl,
        )?;
        let mut document = Vec::new();
        capture_projection(
            index,
            prepared,
            worker,
            ModuleProjection::AuthoredGraph(GraphEncoding::Document),
            &mut document,
        )?;
        let mut targets = Vec::new();
        capture_projection(
            index,
            prepared,
            worker,
            ModuleProjection::AuthoredTargets,
            &mut targets,
        )?;
        let rows = records(&jsonl)?;
        let targets = records(&targets)?;
        let proof = targets
            .iter()
            .find(|row| row["record"] == "authored_base_targets")
            .expect("authored target proof");
        let child = proof["files"]
            .as_array()
            .expect("source facts")
            .iter()
            .find(|row| row["file"] == CHILD)
            .expect("child proof");
        let bases = child["bases"].as_array().expect("authored bases");
        assert_eq!(bases.len(), 1);
        let outcome = bases[0]["outcome"].as_str().expect("base target outcome").to_owned();
        assert_document_matches_records(&document, &rows);
        Ok(Self { jsonl, document, rows, outcome })
    }

    fn edge(&self) -> &Value {
        let mut edges = self.rows.iter().filter(|row| row["record"] == "edge");
        let edge = &edges.next().expect("child inheritance edge")["edge"];
        assert!(edges.next().is_none(), "fixture has one base");
        assert_eq!(edge["kind"], "inherits");
        assert_eq!(edge["text"], "Base");
        edge
    }

    fn class(&self, name: &str) -> &Value {
        self.rows
            .iter()
            .map(|row| &row["node"])
            .find(|node| node["entity_kind"] == "class" && node["name"] == name)
            .expect("authored class")
    }

    fn assert_unresolved(&self, cold: &Self, outcome: &str) {
        assert_eq!(self.outcome, outcome);
        assert_eq!(self.class("Child"), cold.class("Child"));
        let edge = self.edge();
        for field in ["from", "start", "end", "base_ordinal"] {
            assert_eq!(edge[field], cold.edge()[field], "retained child base {field}");
        }
        assert_eq!(edge["resolution"], "unresolved");
        assert_eq!(edge["binding_outcome"], outcome);
        assert_eq!(edge["runtime_availability"], "unassessed");
        assert!(edge.get("to").is_none());
    }

    fn write_phase(
        &self,
        output: &mut dyn io::Write,
        phase: &str,
        reads: &[String],
        exports: &Path,
    ) -> io::Result<()> {
        for (extension, bytes) in [("json", &self.document), ("jsonl", &self.jsonl)] {
            let destination = exports.join(format!("{phase}.{extension}"));
            let mut temporary = capture_file(&destination)?;
            temporary.write_all(bytes)?;
            persist_capture(temporary, &destination)?;
        }
        write_line(
            output,
            &serde_json::json!({
                "phase": phase,
                "source_reads": reads,
                "authored_outcome": self.outcome,
                "graph": self.rows,
            }),
        )
    }
}

// Reconstruct a revision's checked edge with its original source anchor.
fn revision_link(
    index: &Arc<Index>,
    original: &RevisionGraph,
) -> io::Result<CapturedAuthoredBaseLinks> {
    let report = RetainedPythonReportJoin::from_snapshot(Arc::clone(index))?;
    let source_key = report.verify_file_key(Path::new(CHILD))?;
    let offset =
        |value: &Value| u32::try_from(value.as_u64().expect("offset")).expect("u32 offset");
    let edge = original.edge();
    let resolution = match original.outcome.as_str() {
        "linked" => AuthoredBaseResolution::Target {
            file_key: report.verify_file_key(Path::new(BASE))?,
            class_start: offset(&original.class("Base")["start"]),
        },
        "no_unique_source_class" => AuthoredBaseResolution::Refused("no_unique_source_class"),
        outcome => panic!("unexpected fixture proof: {outcome}"),
    };
    let mut links = AuthoredBaseLinks::new();
    links.entry(source_key).or_default().insert(
        (offset(&original.class("Child")["start"]), offset(&edge["base_ordinal"])),
        AuthoredBaseLink { span: (offset(&edge["start"]), offset(&edge["end"])), resolution },
    );
    Ok(report.capture_authored_links(links))
}

fn write_revision_link(
    original: &Arc<Index>,
    selected: &Arc<Index>,
    prepared: &PythonPreparation,
    graph: &RevisionGraph,
    encoding: GraphEncoding,
    output: &mut Vec<u8>,
) -> io::Result<()> {
    let candidates = source_candidates(selected, &["py"])?;
    RetainedPythonReportJoin::from_snapshot(Arc::clone(selected))?.write_captured_graph_as(
        prepared,
        candidates.iter().map(|(_, row)| &row.relative_path),
        Some(revision_link(original, graph)?),
        encoding,
        output,
    )
}

pub(super) fn check() -> io::Result<()> {
    let destination = required_path("FDU_VERIFIED_SOURCE_OUTPUT")?;
    let exports = required_path("FDU_VERIFIED_GRAPH_EXPORTS")?;
    if !exports.is_dir() {
        return Err(io::Error::other(
            "FDU_VERIFIED_GRAPH_EXPORTS must be an existing output directory",
        ));
    }
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    std::fs::create_dir_all(root.join("src/pkg"))?;
    for (path, source) in
        [(INITIALIZER, INITIALIZER_SOURCE), (BASE, BASE_SOURCE), (CHILD, CHILD_SOURCE)]
    {
        crate::snapshot::write_atomically(&root.join(path), source).map_err(io::Error::other)?;
    }
    let mut worker =
        retained_worker_from("FDU_VERIFIED_PYTHON_PROBE", WorkerProjection::ImportDependencies)?;
    let (mut index, prepared, cold_reads) = fresh_revision(root, &mut worker)?;
    assert_eq!(cold_reads, [INITIALIZER, BASE, CHILD]);
    let frozen_index = Arc::clone(&index);
    let cold = RevisionGraph::capture(&index, &prepared, &worker)?;
    assert_eq!(cold.outcome, "linked");
    assert_eq!(cold.edge()["resolution"], "resolved");
    assert_eq!(cold.edge()["binding_outcome"], "authored_imported_class");
    assert_eq!(cold.edge()["to"], cold.class("Base")["key"]);
    let warm_reads = read_pending(&mut index, &prepared, &mut worker)?;
    assert_eq!(warm_reads, [] as [String; 0]);
    assert!(Arc::ptr_eq(&frozen_index, &index));
    let warm = RevisionGraph::capture(&index, &prepared, &worker)?;
    assert_eq!(warm.jsonl, cold.jsonl);
    assert_eq!(warm.document, cold.document);
    assert_eq!(warm.outcome, cold.outcome);
    let mut replay = Vec::new();
    write_revision_link(
        &frozen_index,
        &index,
        &prepared,
        &cold,
        GraphEncoding::JsonLines,
        &mut replay,
    )?;
    assert_eq!(replay, cold.jsonl, "the cold control proof reproduces the accepted edge");
    let mut document = Vec::new();
    write_revision_link(
        &frozen_index,
        &index,
        &prepared,
        &cold,
        GraphEncoding::Document,
        &mut document,
    )?;
    assert_eq!(document, cold.document);

    crate::snapshot::write_atomically(&root.join(BASE), REPLACEMENT).map_err(io::Error::other)?;
    reconcile_revision(&mut index)?;
    assert_retained_importer(&frozen_index, &index, &prepared)?;
    let mut refused = Vec::new();
    for encoding in [GraphEncoding::JsonLines, GraphEncoding::Document] {
        assert!(
            capture_projection(
                &index,
                &prepared,
                &worker,
                ModuleProjection::AuthoredGraph(encoding),
                &mut refused,
            )
            .is_err()
        );
        assert!(refused.is_empty(), "incomplete capture must not emit a graph prefix");
    }
    let edited_reads = read_pending(&mut index, &prepared, &mut worker)?;
    assert_eq!(edited_reads, [BASE]);
    let edited = RevisionGraph::capture(&index, &prepared, &worker)?;
    edited.assert_unresolved(&cold, "no_unique_source_class");
    assert_eq!(edited.class("Replacement")["key"], cold.class("Base")["key"]);
    for (encoding, bytes) in
        [(GraphEncoding::JsonLines, &edited.jsonl), (GraphEncoding::Document, &edited.document)]
    {
        let error =
            write_revision_link(&frozen_index, &index, &prepared, &cold, encoding, &mut refused)
                .expect_err(
                    "links cannot cross captured revisions even when their anchors still match",
                );
        assert_eq!(
            error.to_string(),
            "authored graph links belong to a different retained capture"
        );
        assert!(refused.is_empty(), "stale proof must not emit a graph prefix");

        let mut replay = Vec::new();
        write_revision_link(&index, &index, &prepared, &edited, encoding, &mut replay)?;
        assert_eq!(&replay, bytes, "the edited control proof reproduces the failed lookup");
    }
    let (fresh, fresh_prepared, fresh_reads) = fresh_revision(root, &mut worker)?;
    assert_eq!(fresh_reads, [INITIALIZER, BASE, CHILD]);
    let fresh = RevisionGraph::capture(&fresh, &fresh_prepared, &worker)?;
    assert_eq!(fresh.jsonl, edited.jsonl);
    assert_eq!(fresh.document, edited.document);
    assert_eq!(fresh.outcome, edited.outcome);

    let edited_index = Arc::clone(&index);
    std::fs::remove_file(root.join(BASE))?;
    reconcile_revision(&mut index)?;
    assert_retained_importer(&frozen_index, &index, &prepared)?;
    let deleted_reads = read_pending(&mut index, &prepared, &mut worker)?;
    assert_eq!(deleted_reads, [] as [String; 0]);
    let deleted = RevisionGraph::capture(&index, &prepared, &worker)?;
    deleted.assert_unresolved(&cold, "missing_local");
    for encoding in [GraphEncoding::JsonLines, GraphEncoding::Document] {
        let error =
            write_revision_link(&edited_index, &index, &prepared, &edited, encoding, &mut refused)
                .expect_err("a checked refusal cannot cross captured revisions");
        assert_eq!(
            error.to_string(),
            "authored graph links belong to a different retained capture"
        );
        assert!(refused.is_empty(), "stale refusal must not emit a graph prefix");
    }
    let (fresh, fresh_prepared, fresh_reads) = fresh_revision(root, &mut worker)?;
    assert_eq!(fresh_reads, [INITIALIZER, CHILD]);
    let fresh = RevisionGraph::capture(&fresh, &fresh_prepared, &worker)?;
    assert_eq!(fresh.jsonl, deleted.jsonl);
    assert_eq!(fresh.document, deleted.document);
    assert_eq!(fresh.outcome, deleted.outcome);

    let frozen_reads = read_pending(&mut Arc::clone(&frozen_index), &prepared, &mut worker)?;
    assert_eq!(frozen_reads, [] as [String; 0]);
    let frozen = RevisionGraph::capture(&frozen_index, &prepared, &worker)?;
    assert_eq!(frozen.jsonl, cold.jsonl);
    assert_eq!(frozen.document, cold.document);
    assert_eq!(frozen.outcome, cold.outcome);
    let mut frozen_document = Vec::new();
    write_revision_link(
        &frozen_index,
        &frozen_index,
        &prepared,
        &cold,
        GraphEncoding::Document,
        &mut frozen_document,
    )?;
    assert_eq!(frozen_document, document);
    assert_eq!(worker.starts(), 1, "all analysis uses the same pinned worker process");

    let mut output = Vec::new();
    cold.write_phase(&mut output, "cold", &cold_reads, &exports)?;
    warm.write_phase(&mut output, "warm", &warm_reads, &exports)?;
    edited.write_phase(&mut output, "edited", &edited_reads, &exports)?;
    deleted.write_phase(&mut output, "deleted", &deleted_reads, &exports)?;
    frozen.write_phase(&mut output, "frozen", &frozen_reads, &exports)?;
    let mut temporary = capture_file(&destination)?;
    temporary.write_all(&output)?;
    persist_capture(temporary, &destination)
}
