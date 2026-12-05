//! Whole-project qualification through the public caller-selected preparation API.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, BufWriter, Write as _};
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

use crate::content::{AnalysisRequest, AnalysisSet};
use crate::graph::graph_python_worker::SOURCE_BYTES;
use crate::graph::{
    GraphEncoding, PythonAdmissionLimits, PythonDeclarationKind, PythonDeclarationWorker,
    PythonFileOutcome, PythonFileStatus, PythonGraphRefusal, PythonPreparationReport,
};
use crate::query::{
    Basis, Bound, Delivery, Query, Request, Roots, RootsRequest, Scope, Selection, ViewSpec,
};
use crate::{CachePolicy, PreparedCapture};

use super::verified_parser_client::{MAX_FACTS, selected_python_provider_from_env};
use super::verified_source_replay::{required_path, source_name};

const SOURCE: &[u8] = b"def f(): pass\n";

fn limit(variable: &str) -> io::Result<usize> {
    env::var(variable)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| io::Error::other(format!("{variable} must be positive")))
}

fn limits() -> io::Result<PythonAdmissionLimits> {
    Ok(PythonAdmissionLimits::new(
        SOURCE_BYTES,
        MAX_FACTS,
        limit("FDU_EXPLICIT_PYTHON_BYTES")?,
        limit("FDU_EXPLICIT_PYTHON_FILES")?,
        limit("FDU_EXPLICIT_PYTHON_DECLARATIONS")?,
    ))
}

fn limits_json(limits: PythonAdmissionLimits) -> Value {
    json!({"source_bytes":limits.source_bytes,"declarations":limits.declarations,
        "retained_bytes":limits.retained_bytes,"retained_files":limits.retained_files,
        "retained_declarations":limits.retained_declarations})
}

fn prepare(root: &Path, profile: AnalysisSet, scope: Scope) -> io::Result<PreparedCapture> {
    let population = scope.population;
    let request = RootsRequest::new(
        Roots::resolve(&[root]).map_err(io::Error::other)?,
        Request::new(
            Basis::new(root.to_path_buf(), scope, profile),
            Query {
                views: vec![ViewSpec::Files],
                selection: Selection {
                    limit: Some(Bound::Limit(1)),
                    ignored: population,
                    ..Selection::default()
                },
                ..Query::default()
            },
            UNIX_EPOCH,
        ),
    );
    let mut capture = crate::prepare_capture(
        &request,
        &Delivery { accept_partial: true, ..Delivery::new(CachePolicy::Off, None) },
    )
    .map_err(io::Error::other)?;
    capture.take_pending_save().join().map_err(io::Error::other)?;
    Ok(capture)
}

fn metrics_ready(capture: &PreparedCapture) -> bool {
    capture.indexes().all(|index| {
        index
            .pending_analysis_candidates(AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 })
            .is_empty()
    })
}

fn line(output: &mut dyn io::Write, value: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *output, value).map_err(io::Error::other)?;
    output.write_all(b"\n")
}

fn write_proof_file<T>(
    destination: &Path,
    emit: impl FnOnce(&mut dyn io::Write) -> io::Result<T>,
) -> io::Result<T> {
    let parent = destination.parent().ok_or_else(|| io::Error::other("output parent missing"))?;
    let temporary = tempfile::NamedTempFile::new_in(parent)?;
    let mut output = BufWriter::new(temporary.as_file());
    let result = emit(&mut output)?;
    output.flush()?;
    drop(output);
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(destination)?;
    Ok(result)
}

fn outcome_record(
    outcome: &PythonFileOutcome,
    original: &[u8],
    pinned_sha: Option<&str>,
) -> io::Result<Value> {
    let fingerprint = outcome.fingerprint;
    let mut record = json!({"record":"file", "file":source_name(&outcome.path)?,
        "file_key":outcome.key(), "root":outcome.root_key, "report_position":outcome.report_position,
        "snapshot":outcome.snapshot.to_string(), "entry":format!("{:?}",outcome.entry),
        "revision":outcome.revision,
        "fingerprint":{"size":fingerprint.size,"mtime_ns":fingerprint.mtime_ns,"ctime_ns":fingerprint.ctime_ns,
            "inode":fingerprint.inode,"dev":fingerprint.dev},
        "producer":outcome.producer.analyzer.0,"version":outcome.producer.version.0,"options":outcome.producer.options.0,
        "expected_source_sha256":pinned_sha, "source_sha256":Value::Null,
        "source_matches_original":false, "declarations":[], "bytes":fingerprint.size});
    match &outcome.status {
        PythonFileStatus::Inapplicable => {
            record["status"] = json!("inapplicable");
        }
        PythonFileStatus::Refused(reason) => {
            record["status"] = json!("refused");
            record["refusal"] = match reason {
                PythonGraphRefusal::PopulationUnknown => {
                    json!({"category":"population","reason":"unknown"})
                }
                PythonGraphRefusal::Source(reason) => {
                    json!({"category":"source","reason":reason.as_str()})
                }
                PythonGraphRefusal::Admission(reason) => {
                    json!({"category":"admission","reason":format!("{reason:?}")})
                }
                PythonGraphRefusal::Provider(reason) => {
                    json!({"category":"provider","reason":format!("{reason:?}")})
                }
            };
        }
        PythonFileStatus::Prepared(facts) => {
            let source = std::str::from_utf8(facts.source()).map_err(io::Error::other)?;
            let same = facts.source() == original;
            record["status"] = json!("prepared");
            record["source_matches_original"] = json!(same);
            // The harness independently pins this staged original to its Git blob and
            // receipt SHA. Never label different admitted bytes with that source SHA.
            record["source_sha256"] = if same { json!(pinned_sha) } else { Value::Null };
            record["bytes"] = json!(facts.source().len());
            let rows: Vec<_> = facts
                .declarations()
                .iter()
                .map(|row| {
                    let kind = match row.kind {
                        PythonDeclarationKind::Class => "class",
                        PythonDeclarationKind::Function => "function",
                        PythonDeclarationKind::AsyncFunction => "async_function",
                    };
                    (
                        kind,
                        &source[row.name_start as usize..row.name_end as usize],
                        row.owner,
                        row.start,
                        row.end,
                        row.name_start,
                        row.name_end,
                        row.header_end,
                    )
                })
                .collect();
            record["declarations"] = serde_json::to_value(rows).map_err(io::Error::other)?;
        }
    }
    Ok(record)
}

fn summary(report: &PythonPreparationReport, provider: &PythonDeclarationWorker) -> Value {
    json!({"record":"summary","snapshot":report.snapshot.to_string(), "files":report.files,
        "prepared":report.prepared,"refused":report.refused,"inapplicable":report.inapplicable,
        "bytes_read":report.bytes_read,"retained_bytes":report.admitted_bytes,"declarations":report.declarations,
        "row_bytes":std::mem::size_of::<crate::graph::PythonDeclaration>(),"worker_starts":provider.starts(),
        "producer":report.producer.analyzer.0,"version":report.producer.version.0,"options":report.producer.options.0,
        "limits":limits_json(report.limits)})
}

fn corpus(root: &Path, mode: &str, pin: &Value, output: &mut dyn io::Write) -> io::Result<()> {
    let profile = if mode == "metric-ready" { AnalysisSet::ALL } else { AnalysisSet::NONE };
    let capture = prepare(root, profile, Scope { read_controls: false, ..Scope::default() })?;
    let ready_before = profile.is_enabled() && metrics_ready(&capture);
    let baseline = capture.report().map_err(io::Error::other)?;
    let baseline = format!("{:?} {:?}", baseline.sections, baseline.analysis);
    let pins: BTreeMap<_, _> = pin["files"]
        .as_array()
        .ok_or_else(|| io::Error::other("pin files missing"))?
        .iter()
        .map(|row| (row["path"].as_str().expect("pinned path"), row))
        .collect();
    let limits = limits()?;
    line(
        output,
        &json!({"record":"header","schema":"fdu.explicit-python-preparation-proof/1", "mode":mode,
        "snapshot":capture.snapshot().to_string(),"metric_cache_ready":ready_before,
        "source_manifest_sha256":pin["source_manifest_sha256"],"limits":limits_json(limits)}),
    )?;
    let mut provider = selected_python_provider_from_env("FDU_VERIFIED_PYTHON_PROBE")?;
    let mut original_matches = true;
    let report = capture.prepare_python_graph(&mut provider, limits, |outcome| {
        let name = source_name(&outcome.path)?;
        let original = fs::read(root.join(&outcome.path))?;
        let record = outcome_record(
            &outcome,
            &original,
            pins.get(name.as_str()).and_then(|row| row["sha256"].as_str()),
        )?;
        original_matches &=
            record["status"] != "prepared" || record["source_matches_original"] == true;
        line(output, &record)
    })?;
    let after = capture.report().map_err(io::Error::other)?;
    let after = format!("{:?} {:?}", after.sections, after.analysis);
    let mut end = summary(&report, &provider);
    end["all_source_bytes_match"] = json!(original_matches);
    end["metric_report_preserved"] = json!(baseline == after);
    end["metric_cache_ready_before"] = json!(ready_before);
    end["metric_cache_ready_after"] = json!(profile.is_enabled() && metrics_ready(&capture));
    end["metadata_store_absent"] = json!(capture.indexes().all(|index| index.content().is_none()));
    line(output, &end)
}

#[cfg(test)]
fn controls(pin: &Value, output: &mut dyn io::Write) -> io::Result<()> {
    line(
        output,
        &json!({"record":"header","schema":"fdu.explicit-python-preparation-controls/1"}),
    )?;
    let cases = [
        "empty",
        "syntax-refused",
        "source-byte-limit",
        "retained-byte-limit",
        "changed-source",
        "unknown-population",
        "non-python",
    ];
    for case in cases {
        let root = tempfile::tempdir()?;
        let bytes = match case {
            "empty" => b"".as_slice(),
            "syntax-refused" => b"def incomplete(",
            "non-python" => b"notes\n",
            _ => SOURCE,
        };
        let path = if case == "non-python" { "notes.txt" } else { "source.py" };
        fs::write(root.path().join(path), bytes)?;
        let mut scope = Scope { read_controls: false, ..Scope::default() };
        if case == "unknown-population" {
            fs::write(root.path().join(".gitignore"), b"*.py\n")?;
            scope.read_controls = true;
            scope.population = crate::query::IgnoredEntries::Exclude;
            scope.control_limits.budget = Some(0);
        }
        let capture = prepare(root.path(), AnalysisSet::NONE, scope)?;
        if case == "changed-source" {
            fs::write(root.path().join(path), b"changed after capture")?;
        }
        let mut limits =
            PythonAdmissionLimits::new(SOURCE_BYTES, MAX_FACTS, 8 * 1024 * 1024, 8, MAX_FACTS);
        if case == "source-byte-limit" {
            limits.source_bytes = bytes.len() - 1;
        }
        if case == "retained-byte-limit" {
            limits.retained_bytes = 1;
        }
        let mut provider = selected_python_provider_from_env("FDU_VERIFIED_PYTHON_PROBE")?;
        let report = capture.prepare_python_graph(&mut provider, limits, |outcome| {
            let mut record = outcome_record(
                &outcome,
                bytes,
                if outcome.path == Path::new(path) {
                    pin["controls"][case]["sha256"].as_str()
                } else {
                    None
                },
            )?;
            record["case"] = json!(case);
            line(output, &record)
        })?;
        let mut end = summary(&report, &provider);
        end["record"] = json!("case-summary");
        end["case"] = json!(case);
        line(output, &end)?;
    }
    line(output, &json!({"record":"summary","cases":cases.len()}))
}

#[test]
#[ignore = "requires pinned originals, explicit real Ruff probe and fresh output; whole-project production preparation qualification (fdu-ps9m)"]
fn explicit_python_corpus() -> io::Result<()> {
    let destination = required_path("FDU_EXPLICIT_PYTHON_OUTPUT")?;
    let pin: Value = serde_json::from_slice(&fs::read(required_path("FDU_EXPLICIT_PYTHON_PIN")?)?)
        .map_err(io::Error::other)?;
    let mode = env::var("FDU_EXPLICIT_PYTHON_MODE").map_err(io::Error::other)?;
    write_proof_file(&destination, |output| match mode.as_str() {
        "metadata" | "metric-ready" => {
            corpus(&required_path("FDU_EXPLICIT_PYTHON_ROOT")?, &mode, &pin, output)
        }
        "controls" => controls(&pin, output),
        _ => Err(io::Error::other("unknown explicit Python proof mode")),
    })
}

#[test]
#[ignore = "requires pinned originals, a real Ruff worker and a fresh wire output directory"]
fn explicit_python_wire_corpus() -> io::Result<()> {
    let destination = required_path("FDU_EXPLICIT_PYTHON_OUTPUT")?;
    let root = required_path("FDU_EXPLICIT_PYTHON_ROOT")?;
    let mode = env::var("FDU_EXPLICIT_PYTHON_MODE").map_err(io::Error::other)?;
    let source_limit = match mode.as_str() {
        "metadata" | "metric-ready" => SOURCE_BYTES,
        "source-capped" => 4096,
        _ => return Err(io::Error::other("unknown explicit Python wire proof mode")),
    };
    let limits = PythonAdmissionLimits { source_bytes: source_limit, ..limits()? };
    let profile = if mode == "metric-ready" { AnalysisSet::ALL } else { AnalysisSet::NONE };
    let capture = prepare(&root, profile, Scope { read_controls: false, ..Scope::default() })?;
    let metric_cache_ready_before = profile.is_enabled() && metrics_ready(&capture);
    let baseline = capture.report().map_err(io::Error::other)?;
    let baseline = format!("{:?} {:?}", baseline.sections, baseline.analysis);

    fs::create_dir(&destination)?;
    write_proof_file(&destination.join("metadata.json"), |output| {
        capture.write_metadata_graph(GraphEncoding::Document, output)
    })?;
    let mut reports = Vec::new();
    for (filename, encoding) in
        [("graph.json", GraphEncoding::Document), ("graph.jsonl", GraphEncoding::JsonLines)]
    {
        let mut provider = selected_python_provider_from_env("FDU_VERIFIED_PYTHON_PROBE")?;
        let report = write_proof_file(&destination.join(filename), |output| {
            capture.write_python_graph(&mut provider, limits, encoding, output)
        })?;
        reports.push(summary(&report, &provider));
    }
    let after = capture.report().map_err(io::Error::other)?;
    let after = format!("{:?} {:?}", after.sections, after.analysis);
    write_proof_file(&destination.join("writer.json"), |output| {
        line(
            output,
            &json!({"schema":1, "mode":mode, "snapshot":capture.snapshot().to_string(),
                "metric_report_preserved":baseline == after,
                "metric_cache_ready_before":metric_cache_ready_before,
                "metric_cache_ready_after":profile.is_enabled() && metrics_ready(&capture),
                "metadata_store_absent":capture.indexes().all(|index| index.content().is_none()),
                "encodings":reports}),
        )
    })
}
