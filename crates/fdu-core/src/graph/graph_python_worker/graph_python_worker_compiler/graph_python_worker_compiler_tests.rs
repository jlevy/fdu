//! Independent identity, allocation-bound and lifecycle controls for the supervisor.

use serde_json::json;

use super::*;

fn hello() -> serde_json::Value {
    json!({
        "protocol": PROTOCOL, "profile": PROFILE, "status": "ready",
        "runtime": { "implementation": "CPython", "version": "3.12.13", "isolated": true,
            "noSite": true, "writeBytecode": false, "intMaxStrDigits": 4300 },
        "limits": { "sourceBytes": SOURCE_BYTES, "requestBytes": REQUEST_BYTES,
            "responseBytes": REPLY_BYTES }
    })
}

fn accepted(id: u32) -> serde_json::Value {
    json!({ "id": id, "profile": PROFILE, "sourceBytes": 0,
        "sourceSha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        "status": "accepted" })
}

#[test]
fn compiler_hello_requires_every_selected_runtime_and_limit_field() {
    let expected = hello();
    check_hello(&serde_json::to_vec(&expected).expect("encode hello")).expect("selected hello");
    let paths = [
        (vec!["protocol"], json!("other")),
        (vec!["profile"], json!("other")),
        (vec!["status"], json!("unavailable")),
        (vec!["runtime", "implementation"], json!("PyPy")),
        (vec!["runtime", "version"], json!("3.12.14")),
        (vec!["runtime", "isolated"], json!(false)),
        (vec!["runtime", "noSite"], json!(false)),
        (vec!["runtime", "writeBytecode"], json!(true)),
        (vec!["runtime", "intMaxStrDigits"], json!(0)),
        (vec!["runtime", "unknown"], json!(null)),
        (vec!["limits", "sourceBytes"], json!(SOURCE_BYTES + 1)),
        (vec!["limits", "requestBytes"], json!(REQUEST_BYTES + 1)),
        (vec!["limits", "responseBytes"], json!(REPLY_BYTES + 1)),
        (vec!["limits", "unknown"], json!(null)),
        (vec!["unknown"], json!(null)),
    ];
    for (path, value) in paths {
        let mut changed = expected.clone();
        let mut field = &mut changed;
        for name in &path {
            field = &mut field[name];
        }
        *field = value;
        assert!(
            check_hello(&serde_json::to_vec(&changed).expect("encode control")).is_err(),
            "{path:?}"
        );
    }
    let text = expected.to_string();
    let duplicate = format!(r#"{{"protocol":"{PROTOCOL}",{}"#, &text[1..]);
    assert!(check_hello(duplicate.as_bytes()).is_err());
    assert!(check_hello(b"{}").is_err());
}

#[test]
fn compiler_reply_rejects_incoherent_results_and_identity_fields() {
    let expected = accepted(1);
    for (field, value) in [
        ("id", json!(0)),
        ("id", json!(2)),
        ("id", json!(true)),
        ("profile", json!("other")),
        ("sourceBytes", json!(1)),
        ("sourceBytes", json!(-1)),
        ("sourceBytes", json!(0.0)),
        ("sourceSha256", json!("0".repeat(63))),
        ("sourceSha256", json!("g".repeat(64))),
        ("status", json!("complete")),
        ("error", json!(null)),
        ("error", json!({"code": "source_refused"})),
        ("unknown", json!(null)),
    ] {
        let mut changed = expected.clone();
        changed[field] = value;
        assert!(check_reply(changed.to_string().as_bytes(), 1, 0).is_err(), "{field}");
    }
    for status in ["refused", "unavailable"] {
        for error in [
            None,
            Some(json!(null)),
            Some(json!({"code": "unknown"})),
            Some(json!({"code": "source_refused", "extra": 1})),
        ] {
            let mut changed = expected.clone();
            changed["status"] = status.into();
            if let Some(value) = error {
                changed["error"] = value;
            }
            assert!(check_reply(changed.to_string().as_bytes(), 1, 0).is_err());
        }
    }
    let duplicate = format!(r#"{{"id":1,{}"#, &expected.to_string()[1..]);
    assert!(check_reply(duplicate.as_bytes(), 1, 0).is_err());
    assert!(check_reply(b"{}", 1, 0).is_err());
}

#[test]
fn compiler_transport_rejects_oversized_header_before_reading_payload() {
    use crate::graph::graph_python_worker::graph_python_worker_wire::{RESPONSE_BYTES, read_frame};
    let oversized = u32::try_from(REPLY_BYTES + 1).expect("small bound").to_be_bytes();
    assert_eq!(
        read_frame(&mut oversized.as_slice(), REPLY_BYTES).expect_err("reject header").kind(),
        io::ErrorKind::FileTooLarge
    );
    let mut wire = oversized.to_vec();
    wire.extend(vec![b' '; REPLY_BYTES + 1]);
    assert_eq!(
        read_frame(&mut wire.as_slice(), RESPONSE_BYTES).expect("declaration cap unchanged").len(),
        REPLY_BYTES + 1
    );
    assert!(read_frame(&mut [0, 0, 0, 0].as_slice(), REPLY_BYTES).is_err());
    assert!(read_frame(&mut [0, 0, 0, 2, b'{'].as_slice(), REPLY_BYTES).is_err());
}

#[cfg(unix)]
mod lifecycle {
    use super::*;
    use crate::graph::PythonSourceProvider as _;
    use crate::graph::graph_python_worker::{lock_fixture_lifecycle, write_executable_fixture};
    use std::fmt::Write as _;

    fn wire(payload: &[u8]) -> Vec<u8> {
        let mut bytes =
            u32::try_from(payload.len()).expect("fixture length").to_be_bytes().to_vec();
        bytes.extend_from_slice(payload);
        bytes
    }

    fn fixture(output: &[u8], wait: bool) -> (tempfile::TempDir, CompilerWorker) {
        let dir = tempfile::tempdir().expect("fixture directory");
        let executable = dir.path().join("worker");
        let mut escaped = String::new();
        for byte in output {
            write!(escaped, "\\{byte:03o}").expect("write fixture octal escape");
        }
        let ending = if wait { "while :; do :; done" } else { "exit 0" };
        let script = format!("#!/bin/sh\nprintf '{escaped}'\n{ending}\n");
        write_executable_fixture(&executable, &script);
        let worker = CompilerWorker::new(&executable).expect("explicit fixture path");
        (dir, worker)
    }

    fn with_hello(reply: &[u8]) -> Vec<u8> {
        let mut result = wire(hello().to_string().as_bytes());
        result.extend_from_slice(reply);
        result
    }

    fn source(bytes: &[u8]) -> crate::graph::PythonSource<'_> {
        crate::graph::PythonSource {
            snapshot: crate::graph::CaptureToken::new().expect("fixture capture token"),
            root_key: "r0",
            path: Path::new("source.py"),
            entry: crate::EntryId::ROOT,
            revision: 0,
            fingerprint: crate::Fingerprint::default(),
            bytes,
        }
    }

    #[test]
    fn composite_exhaustion_preserves_preflights_without_starting_the_compiler() {
        use crate::graph::graph_python_worker::{
            MAX_START_ATTEMPTS, PythonCompilerDeclarationWorker, PythonDeclarationWorker,
        };
        let _guard = lock_fixture_lifecycle();
        let limits = crate::graph::PythonAdmissionLimits::new(64, 4, 4096, 16, 64);
        for attempts in [MAX_START_ATTEMPTS, MAX_START_ATTEMPTS + 1] {
            let (_dir, compiler) = fixture(&[], false);
            let mut worker = PythonCompilerDeclarationWorker {
                declaration: PythonDeclarationWorker::new(&compiler.runtime)
                    .expect("fixture worker"),
                compiler,
            };
            worker.declaration.attempts = attempts;
            assert_eq!(
                worker.declarations(source(&[0xff]), limits),
                Err(PythonProviderRefusal::Unsupported),
            );
            assert_eq!(
                worker.declarations(source(&[0; 65]), limits),
                Err(PythonProviderRefusal::Failed),
            );
            for _ in 0..3 {
                assert_eq!(
                    worker.declarations(source(b""), limits),
                    Err(PythonProviderRefusal::Failed),
                );
                assert_eq!(
                    worker.compiler.attempts, 0,
                    "terminal failure must not launch a compiler"
                );
                assert_eq!(worker.compiler.next_id, Some(1));
                assert!(worker.compiler.process.is_none());
                assert_eq!(worker.declaration.starts(), 0);
                assert_eq!(worker.declaration.next_id, 1);
            }
        }
    }

    #[test]
    fn composite_last_worker_stays_usable_then_exhaustion_stops_compiler_dispatch() {
        use crate::graph::graph_python_worker::{
            MAX_START_ATTEMPTS, PythonCompilerDeclarationWorker,
        };
        let _guard = lock_fixture_lifecycle();

        let mut compiler_output = with_hello(&[]);
        for id in 1..=3 {
            compiler_output.extend(wire(accepted(id).to_string().as_bytes()));
        }
        let (_compiler_dir, compiler) = fixture(&compiler_output, true);
        let mut declarations = wire(
            serde_json::json!({
                "protocol": "fdu.python-declarations-worker/1-typed-encoding",
                "producer": "ruff-python-parser-0.0.23/py312/declarations",
                "version": 1,
                "options_fingerprint": 0,
            })
            .to_string()
            .as_bytes(),
        );
        for id in 1..=2 {
            declarations.extend(wire(
                serde_json::json!({
                    "id": id, "status": "complete", "payload": [],
                })
                .to_string()
                .as_bytes(),
            ));
        }
        let (_declaration_dir, declaration_fixture) = fixture(&declarations, true);
        let mut worker =
            PythonCompilerDeclarationWorker::new(&declaration_fixture.runtime, &compiler.runtime)
                .expect("explicit composite fixture");
        worker.declaration.attempts = MAX_START_ATTEMPTS - 1;
        let limits = crate::graph::PythonAdmissionLimits::new(64, 4, 4096, 16, 64);
        for _ in 0..2 {
            assert_eq!(worker.declarations(source(b""), limits), Ok(vec![]));
            assert_eq!(worker.declaration.attempts, MAX_START_ATTEMPTS);
            assert_eq!(worker.declaration.starts(), 1);
            assert!(worker.declaration.process.is_some());
        }
        assert_eq!(worker.compiler.attempts, 1);
        assert_eq!(worker.compiler.next_id, Some(3));
        drop(worker.declaration.process.take());
        assert_eq!(worker.declarations(source(b""), limits), Err(PythonProviderRefusal::Failed),);
        assert_eq!(worker.compiler.next_id, Some(3), "terminal failure must not dispatch source");
        assert!(worker.compiler.process.is_some());
        assert_eq!(worker.declaration.next_id, 3);
        assert_eq!(worker.startup_refusal(), None);
    }

    #[test]
    fn compiler_incompatible_hello_does_not_retry_or_consume_ids() {
        let _guard = lock_fixture_lifecycle();
        for output in [wire(b"{}"), 513_u32.to_be_bytes().to_vec()] {
            let (_dir, mut worker) = fixture(&output, true);
            assert_eq!(worker.startup_refusal(), None);
            for _ in 0..4 {
                assert!(worker.compile(b"", Duration::from_secs(2)).is_err());
            }
            assert!(worker.incompatible);
            assert!(worker.process.is_none());
            assert_eq!(worker.attempts, 1);
            assert_eq!(worker.next_id, Some(1));
            assert_eq!(
                worker.startup_refusal(),
                Some("Python compiler failed CPython 3.12.13 protocol handshake")
            );
        }
    }

    #[test]
    fn compiler_crash_timeout_and_incoherent_reply_retire_with_bounded_restarts() {
        let _guard = lock_fixture_lifecycle();
        let cases = [
            (Vec::new(), false, io::ErrorKind::UnexpectedEof, false),
            (Vec::new(), true, io::ErrorKind::TimedOut, false),
            (with_hello(&[]), true, io::ErrorKind::TimedOut, true),
            (with_hello(&[]), false, io::ErrorKind::UnexpectedEof, true),
            (with_hello(&513_u32.to_be_bytes()), true, io::ErrorKind::FileTooLarge, true),
            (with_hello(&wire(b"{}")), true, io::ErrorKind::InvalidData, true),
            (
                with_hello(&wire(accepted(7).to_string().as_bytes())),
                true,
                io::ErrorKind::InvalidData,
                true,
            ),
        ];
        for (output, wait, kind, consumed) in cases {
            let (_dir, mut worker) = fixture(&output, wait);
            let timeout = if kind == io::ErrorKind::TimedOut {
                Duration::from_millis(30)
            } else {
                Duration::from_secs(2)
            };
            for attempt in 1..=STARTS {
                if consumed {
                    worker
                        .launch(Instant::now(), Duration::from_secs(2))
                        .expect("complete handshake before testing request failure");
                }
                let observed =
                    worker.compile(b"", timeout).expect_err("fixture fails closed").kind();
                assert!(
                    observed == kind
                        || (consumed
                            && kind == io::ErrorKind::UnexpectedEof
                            && observed == io::ErrorKind::BrokenPipe),
                    "{observed:?} != {kind:?}"
                );
                assert!(worker.process.is_none());
                assert!(!worker.incompatible);
                assert_eq!(worker.attempts, attempt);
            }
            assert!(worker.compile(b"", timeout).is_err());
            assert_eq!(worker.attempts, STARTS);
            assert_eq!(worker.next_id, Some(if consumed { 4 } else { 1 }));
            assert_eq!(
                worker.startup_refusal(),
                if consumed {
                    None
                } else {
                    Some("Python compiler failed to start or did not match CPython 3.12.13")
                }
            );
        }
    }

    #[test]
    fn compiler_unavailability_and_transport_failure_allow_a_fresh_request() {
        let _guard = lock_fixture_lifecycle();
        let mut unavailable = accepted(1);
        unavailable["status"] = "unavailable".into();
        unavailable["error"] = json!({"code": "compiler_unavailable"});
        for (reply, operational) in
            [(wire(unavailable.to_string().as_bytes()), true), (wire(b"{}"), false)]
        {
            let (_bad_dir, mut worker) = fixture(&with_hello(&reply), true);
            let result = worker.compile(b"", Duration::from_secs(2));
            if operational {
                assert_eq!(result.expect("typed operational failure").status, Status::Unavailable);
            } else {
                assert_eq!(
                    result.expect_err("malformed result").kind(),
                    io::ErrorKind::InvalidData
                );
            }
            assert!(worker.process.is_none());
            assert_eq!(worker.next_id, Some(2));
            let (_good_dir, recovered) =
                fixture(&with_hello(&wire(accepted(2).to_string().as_bytes())), true);
            worker.runtime = recovered.runtime;
            assert_eq!(
                worker
                    .compile(b"", Duration::from_secs(2))
                    .expect("fresh process replies to second ID")
                    .status,
                Status::Accepted
            );
            assert_eq!(worker.attempts, 2);
        }
    }

    #[test]
    fn compiler_local_limits_and_exhausted_ids_never_start_a_child() {
        let _guard = lock_fixture_lifecycle();
        let (_dir, mut worker) = fixture(&[], true);
        assert_eq!(
            worker
                .compile(&vec![0; SOURCE_BYTES + 1], Duration::from_secs(1))
                .expect_err("source bound")
                .kind(),
            io::ErrorKind::FileTooLarge
        );
        assert_eq!(
            worker.compile(b"", Duration::ZERO).expect_err("expired deadline").kind(),
            io::ErrorKind::TimedOut
        );
        worker.next_id = None;
        assert!(worker.compile(b"", Duration::from_secs(1)).is_err());
        assert_eq!(worker.attempts, 0);
        assert!(worker.process.is_none());

        worker.next_id = Some(1);
        worker.incompatible = true;
        assert_eq!(
            worker
                .compile(&vec![0; SOURCE_BYTES + 1], Duration::from_secs(1))
                .expect_err("source limit precedes terminal unavailability")
                .kind(),
            io::ErrorKind::FileTooLarge
        );
        assert_eq!(
            worker.compile(b"", Duration::from_secs(1)).expect_err("terminal state").kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(worker.attempts, 0);
        assert_eq!(worker.next_id, Some(1));
    }

    #[test]
    fn compiler_expired_deadline_preserves_live_process_and_next_id() {
        let _guard = lock_fixture_lifecycle();
        let (_dir, mut worker) =
            fixture(&with_hello(&wire(accepted(1).to_string().as_bytes())), true);
        worker.launch(Instant::now(), Duration::from_secs(2)).expect("launch live child");
        assert!(worker.process.is_some());
        assert_eq!(worker.attempts, 1);
        assert_eq!(worker.next_id, Some(1));

        assert_eq!(
            worker
                .compile(b"", Duration::ZERO)
                .expect_err("already-expired deadline times out before exchange")
                .kind(),
            io::ErrorKind::TimedOut
        );
        assert!(worker.process.is_some(), "expired preflight must not drop healthy child");
        assert_eq!(worker.next_id, Some(1), "expired preflight must not burn next_id");
        assert_eq!(worker.attempts, 1);

        assert_eq!(
            worker
                .compile(b"", Duration::from_secs(2))
                .expect("live child still serves ID 1")
                .status,
            Status::Accepted
        );
        assert_eq!(worker.attempts, 1);
        assert_eq!(worker.next_id, Some(2));
        assert!(worker.process.is_some());
    }
}
