//! Private, opt-in replay over an externally verified immutable-source pack.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};

use serde::Deserialize;
use serde_json::json;

use super::{CompilerWorker, Duration, Path, SOURCE_BYTES, Status};
use crate::graph::graph_python_worker::graph_python_worker_wire::read_frame;

const PACK_SCHEMA: &str = "fdu.python-compiler-supervisor-replay/1";
const MAX_CASES: u32 = 10_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    schema: String,
    cases: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    sequence: u32,
    source_bytes: usize,
    source_sha256: String,
    status: Status,
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Accepted => "accepted",
        Status::Refused => "refused",
        Status::Unavailable => "unavailable",
    }
}

/// The caller verifies Git blobs and pack bytes independently before and after replay.
/// Comparing the echoed digest is a QA receipt, not authentication of the child.
pub(super) fn run() {
    let runtime = std::env::var_os("FDU_QA_CPYTHON312").expect("select the pinned runtime");
    let input = std::env::var_os("FDU_QA_COMPILER_PACK").expect("select verified source pack");
    let output = std::env::var_os("FDU_QA_COMPILER_RECEIPTS").expect("select new receipt path");
    let output = Path::new(&output);
    assert!(output.is_absolute(), "receipt path must be absolute");
    assert!(!output.exists(), "preserve existing receipts");
    let mut source = BufReader::new(File::open(input).expect("open source pack"));
    let pack: Pack = serde_json::from_slice(&read_frame(&mut source, 512).expect("pack header"))
        .expect("typed pack header");
    assert_eq!(pack.schema, PACK_SCHEMA);
    assert!((1..=MAX_CASES).contains(&pack.cases), "bounded nonempty inventory");
    let mut worker = CompilerWorker::new(Path::new(&runtime)).expect("select absolute runtime");
    let mut receipt = tempfile::NamedTempFile::new_in(output.parent().expect("receipt parent"))
        .expect("create atomic receipt staging file");
    let mut mismatches = 0_u32;
    {
        let mut sink = BufWriter::new(receipt.as_file_mut());
        for sequence in 1..=pack.cases {
            let case: Case = serde_json::from_slice(
                &read_frame(&mut source, 512).expect("bounded case metadata"),
            )
            .expect("typed case metadata");
            assert_eq!(case.sequence, sequence);
            assert!(case.source_bytes <= SOURCE_BYTES, "bounded original source");
            assert!(matches!(case.status, Status::Accepted | Status::Refused));
            assert_eq!(case.source_sha256.len(), 64);
            assert!(
                case.source_sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            );
            let mut raw = vec![0; case.source_bytes];
            source.read_exact(&mut raw).expect("complete original source");
            let observation = worker.compile(&raw, Duration::from_secs(15));
            let (observed, digest, error) = match observation {
                Ok(value) => (Some(status_name(value.status)), Some(value.source_sha256), None),
                Err(error) => (None, None, Some(format!("{:?}", error.kind()))),
            };
            let status_matches = observed == Some(status_name(case.status));
            let digest_matches = digest.as_deref() == Some(case.source_sha256.as_str());
            if !status_matches || !digest_matches {
                mismatches += 1;
            }
            let row = json!({
                "sequence": sequence,
                "source_bytes": raw.len(),
                "expected_status": status_name(case.status),
                "expected_sha256": case.source_sha256,
                "observed_status": observed,
                "observed_sha256": digest,
                "error_kind": error,
                "status_matches": status_matches,
                "digest_matches": digest_matches,
            });
            serde_json::to_writer(&mut sink, &row).expect("serialize receipt");
            sink.write_all(b"\n").expect("terminate receipt row");
        }
        let mut extra = [0];
        assert_eq!(source.read(&mut extra).expect("read pack terminator"), 0);
        let row = json!({
            "schema": PACK_SCHEMA,
            "complete": true,
            "cases": pack.cases,
            "mismatches": mismatches,
            "launches": worker.attempts,
        });
        serde_json::to_writer(&mut sink, &row).expect("serialize completion receipt");
        sink.write_all(b"\n").expect("terminate completion receipt");
        sink.flush().expect("flush complete receipts");
    }
    // Retire the direct child before publishing a completion receipt.
    drop(worker);
    receipt.as_file().sync_all().expect("sync complete receipts");
    receipt.persist_noclobber(output).expect("publish receipts without replacing evidence");
    assert_eq!(mismatches, 0, "retained corpus outcomes or byte identities differ");
}
