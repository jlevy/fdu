//! External qualification of the private producer slot, through one real Index.

use std::env;
use std::io::{self, BufWriter, Write as _};
use std::path::Path;

use serde::Serialize;

use crate::content::content_python_declarations::{
    PythonAdmissionLimits, PythonClassBase, PythonDeclaration, PythonDeclarationKind,
    PythonImportBase, PythonImportFacts, PythonProducer,
};
use crate::content::{AnalysisApplyOutcome, AnalyzerId, ContentIndex};
use crate::report_format::shared_capture_probe::RetainedPythonReportJoin;

use super::retained_python_tests::PRODUCER;
use super::verified_parser_client::{
    MAX_FACTS, REQUEST_BYTES, WorkerProjection, observe_retained_python, retained_worker_from,
};
use super::verified_source_replay::{Corpus, required_path, scan_corpus};

type Row<'a> = (&'static str, &'a str, Option<u32>, u32, u32, u32, u32, u32);

const GRAPH_PRODUCER: PythonProducer = PythonProducer {
    analyzer: AnalyzerId("ruff-python-parser-0.0.23/py312/class-graph"),
    ..PRODUCER
};

const IMPORT_GRAPH_PRODUCER: PythonProducer = PythonProducer {
    analyzer: AnalyzerId("ruff-python-parser-0.0.23/py312/import-graph-facts"),
    ..PRODUCER
};

#[derive(Serialize)]
struct CaptureRecord<'a> {
    record: &'static str,
    file: &'a str,
    file_key: &'a str,
    status: &'static str,
    bytes: usize,
    source: &'a str,
    declarations: Vec<Row<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    class_bases: Option<&'a [PythonClassBase]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    import_facts: Option<&'a PythonImportFacts>,
}

fn positive_limit(variable: &str) -> io::Result<usize> {
    env::var(variable)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| io::Error::other(format!("{variable} must be a positive integer")))
}

fn write_line(output: &mut dyn io::Write, record: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *output, record).map_err(io::Error::other)?;
    output.write_all(b"\n")
}

#[test]
#[ignore = "requires original Python corpus, trusted worker, explicit caps, and fresh output"]
fn retained_python_corpus() -> io::Result<()> {
    let root = required_path("FDU_VERIFIED_SOURCE_ROOT")?;
    let destination = required_path("FDU_VERIFIED_SOURCE_OUTPUT")?;
    let (projection, producer) = match env::var("FDU_RETAINED_PYTHON_FORMAT").as_deref() {
        Ok("graph-jsonl") => (WorkerProjection::ClassGraph, GRAPH_PRODUCER),
        Ok("import-facts") => (WorkerProjection::ImportGraph, IMPORT_GRAPH_PRODUCER),
        Ok("capture") | Err(env::VarError::NotPresent) => {
            (WorkerProjection::Declarations, PRODUCER)
        }
        _ => return Err(io::Error::other("expected capture, graph-jsonl, or import-facts")),
    };
    let limits = PythonAdmissionLimits {
        source_bytes: REQUEST_BYTES,
        declarations: MAX_FACTS,
        retained_bytes: positive_limit("FDU_RETAINED_PYTHON_BYTES")?,
        retained_files: positive_limit("FDU_RETAINED_PYTHON_FILES")?,
        retained_declarations: positive_limit("FDU_RETAINED_PYTHON_DECLARATIONS")?,
    };
    let Corpus { mut index, candidates } = scan_corpus(&root, &["py"])?;
    let prepared = index.prepare_python_declarations(producer, limits);
    let mut worker = retained_worker_from("FDU_VERIFIED_PYTHON_PROBE", projection)?;
    let imports = matches!(projection, WorkerProjection::ImportGraph);
    let mut bytes = 0_u64;
    // Finish the whole request before exporting any rows. Reading the store below
    // therefore proves that earlier files survived subsequent content commits.
    for (file, candidate) in &candidates {
        let (observation, read) =
            observe_retained_python(&index, candidate, &prepared, &mut worker);
        let metrics = observation.metrics.analysis.clone();
        let outcome = observation.apply(&mut index);
        if outcome != AnalysisApplyOutcome::Applied {
            return Err(io::Error::other(format!(
                "{file}: retained admission refused: {outcome:?}"
            )));
        }
        if index.content().and_then(|content| content.file(&candidate.relative_path))
            != Some(&metrics)
        {
            return Err(io::Error::other(format!("{file}: producer changed the metrics result")));
        }
        bytes = bytes.checked_add(read).ok_or_else(|| io::Error::other("read byte overflow"))?;
    }
    if worker.starts() != 1 {
        return Err(io::Error::other("corpus worker did not remain in one process"));
    }
    let mut join = RetainedPythonReportJoin::new(index)?;
    let (files, declarations, retained_bytes) = join
        .index()
        .content()
        .and_then(ContentIndex::python_usage)
        .ok_or_else(|| io::Error::other("producer store disappeared"))?;
    if files != candidates.len() {
        return Err(io::Error::other("producer store lost a file"));
    }
    let parent = destination.parent().filter(|path| !path.as_os_str().is_empty());
    let mut temporary = tempfile::NamedTempFile::new_in(parent.unwrap_or_else(|| Path::new(".")))?;
    let mut output = BufWriter::new(temporary.as_file_mut());
    if matches!(projection, WorkerProjection::ClassGraph) {
        join.write_class_graph(&prepared, &mut output)?;
    } else {
        for (file, candidate) in &candidates {
            let file_key = join.take_file_key(&candidate.relative_path)?;
            let content =
                join.index().content().ok_or_else(|| io::Error::other("content disappeared"))?;
            let retained =
                content.python_file(&candidate.relative_path, &prepared).map_err(|reason| {
                    io::Error::other(format!("{file}: no retained result: {reason:?}"))
                })?;
            let source = std::str::from_utf8(retained.source()).map_err(io::Error::other)?;
            let (class_bases, import_facts) = if imports {
                let bases = retained
                    .class_bases()
                    .ok_or_else(|| io::Error::other("retained class bases missing"))?;
                let facts = retained
                    .import_facts()
                    .ok_or_else(|| io::Error::other("retained import facts missing"))?;
                (Some(bases), Some(facts))
            } else {
                (None, None)
            };
            let rows = retained
                .declarations()
                .iter()
                .map(|row| {
                    let kind = match row.kind {
                        PythonDeclarationKind::Class => "class",
                        PythonDeclarationKind::Function => "function",
                        PythonDeclarationKind::AsyncFunction => "async_function",
                    };
                    // Admission checked these UTF-8 boundaries against this exact source.
                    let name = &source[row.name_start as usize..row.name_end as usize];
                    (
                        kind,
                        name,
                        row.owner,
                        row.start,
                        row.end,
                        row.name_start,
                        row.name_end,
                        row.header_end,
                    )
                })
                .collect();
            write_line(
                &mut output,
                &CaptureRecord {
                    record: "source",
                    file,
                    file_key: &file_key,
                    status: "committed",
                    bytes: source.len(),
                    source,
                    declarations: rows,
                    class_bases,
                    import_facts,
                },
            )?;
        }
        join.finish()?;
        let mut summary = serde_json::json!({
            "record": "summary", "files": files, "bytes": bytes,
            "declarations": declarations, "retained_bytes": retained_bytes,
            "row_bytes": std::mem::size_of::<PythonDeclaration>(),
            "worker_starts": worker.starts(), "metrics_preserved": true,
            "producer": producer.analyzer.0, "version": producer.version.0,
            "options": producer.options.0,
            "limits": {"source_bytes": limits.source_bytes,
                "declarations": limits.declarations, "retained_bytes": limits.retained_bytes,
                "retained_files": limits.retained_files, "retained_declarations": limits.retained_declarations},
        });
        if imports {
            summary["relationship_row_bytes"] = serde_json::json!({
                "class_base": std::mem::size_of::<PythonClassBase>(),
                "class_export": std::mem::size_of::<(Box<str>, u32)>(),
                "import_base": std::mem::size_of::<PythonImportBase>(),
            });
        }
        write_line(&mut output, &summary)?;
    }
    output.flush()?;
    drop(output);
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(destination)?;
    Ok(())
}
