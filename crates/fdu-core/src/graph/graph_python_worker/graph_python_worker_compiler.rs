//! Explicit compile-only admission for verified Python source bytes.

#[cfg(test)]
mod graph_python_worker_compiler_replay;
#[cfg(test)]
mod graph_python_worker_compiler_tests;

// Keep the corpus opt-in entry outside the hosted compiler smoke test filter.
#[cfg(test)]
pub(super) fn replay_verified_originals() {
    graph_python_worker_compiler_replay::run();
}

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer};

use super::graph_python_worker_wire::{WorkerProcess, invalid, remaining_time};
use super::{PythonProviderRefusal, SOURCE_BYTES};

const ENDPOINT: &str = include_str!("compiler_admission.py");
const PROTOCOL: &str = "fdu.python-compiler-worker/1";
const PROFILE: &str = "cpython-3.12.13-exec-flags0-opt0-noinherit/1";
const ID_BYTES: usize = size_of::<u32>();
const REQUEST_BYTES: usize = ID_BYTES + SOURCE_BYTES;
const REPLY_BYTES: usize = 512;
const STARTS: usize = 3;
const DIGIT_LIMIT: u32 = 4300;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Runtime {
    implementation: String,
    version: String,
    isolated: bool,
    no_site: bool,
    write_bytecode: bool,
    int_max_str_digits: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Limits {
    #[serde(rename = "sourceBytes")]
    source: usize,
    #[serde(rename = "requestBytes")]
    request: usize,
    #[serde(rename = "responseBytes")]
    response: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
    protocol: String,
    profile: String,
    status: String,
    runtime: Runtime,
    limits: Limits,
}

fn check_hello(payload: &[u8]) -> io::Result<()> {
    let hello: Hello = serde_json::from_slice(payload).map_err(invalid)?;
    let Runtime { implementation, version, isolated, no_site, write_bytecode, int_max_str_digits } =
        hello.runtime;
    let Limits { source: source_bytes, request: request_bytes, response: response_bytes } =
        hello.limits;
    if hello.protocol != PROTOCOL
        || hello.profile != PROFILE
        || hello.status != "ready"
        || implementation != "CPython"
        || version != "3.12.13"
        || !isolated
        || !no_site
        || write_bytecode
        || int_max_str_digits != DIGIT_LIMIT
        || source_bytes != SOURCE_BYTES
        || request_bytes != REQUEST_BYTES
        || response_bytes != REPLY_BYTES
    {
        return Err(invalid("compiler worker hello differs from the selected protocol"));
    }
    Ok(())
}

fn frame(id: u32, source: &[u8]) -> io::Result<Vec<u8>> {
    if source.len() > SOURCE_BYTES {
        return Err(io::Error::new(io::ErrorKind::FileTooLarge, "compiler source exceeds limit"));
    }
    let payload_len = ID_BYTES + source.len();
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size_of::<u32>() + payload_len).map_err(io::Error::other)?;
    bytes.extend(u32::try_from(payload_len).map_err(invalid)?.to_be_bytes());
    bytes.extend(id.to_be_bytes());
    bytes.extend_from_slice(source);
    Ok(bytes)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Accepted,
    Refused,
    Unavailable,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ErrorCode {
    SourceRefused,
    CompilerUnavailable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplyError {
    code: ErrorCode,
}

fn present_error<'de, D: Deserializer<'de>>(value: D) -> Result<Option<ReplyError>, D::Error> {
    ReplyError::deserialize(value).map(Some)
}

/// The digest is evidence returned by the worker, not executable authentication.
#[derive(Debug)]
struct Observation {
    status: Status,
    #[cfg(test)]
    source_sha256: String,
}

fn check_reply(payload: &[u8], id: u32, source_len: usize) -> io::Result<Observation> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Reply {
        id: u32,
        profile: String,
        source_bytes: usize,
        source_sha256: String,
        status: Status,
        #[serde(default, deserialize_with = "present_error")]
        error: Option<ReplyError>,
    }

    let reply: Reply = serde_json::from_slice(payload).map_err(invalid)?;
    let valid_outcome = matches!(
        (&reply.status, &reply.error),
        (Status::Accepted, None)
            | (Status::Refused, Some(ReplyError { code: ErrorCode::SourceRefused }))
            | (Status::Unavailable, Some(ReplyError { code: ErrorCode::CompilerUnavailable }))
    );
    if !valid_outcome
        || reply.id != id
        || reply.profile != PROFILE
        || reply.source_bytes != source_len
        || reply.source_sha256.len() != 64
        || !reply
            .source_sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(invalid("compiler worker reply is inconsistent"));
    }

    Ok(Observation {
        status: reply.status,
        #[cfg(test)]
        source_sha256: reply.source_sha256,
    })
}

pub(super) struct CompilerWorker {
    runtime: PathBuf,
    process: Option<WorkerProcess>,
    next_id: Option<u32>,
    attempts: usize,
    launched_once: bool,
    incompatible: bool,
}

impl CompilerWorker {
    pub(super) fn new(runtime: &Path) -> io::Result<Self> {
        if !runtime.is_absolute() {
            return Err(invalid("CPython executable path must be absolute"));
        }
        let runtime = runtime.canonicalize()?;
        if !runtime.is_file() {
            return Err(invalid("CPython executable path must be a file"));
        }
        Ok(Self {
            runtime,
            process: None,
            next_id: Some(1),
            attempts: 0,
            launched_once: false,
            incompatible: false,
        })
    }

    pub(super) fn startup_refusal(&self) -> Option<&'static str> {
        if self.launched_once || self.attempts == 0 {
            return None;
        }
        Some(if self.incompatible {
            "Python compiler failed CPython 3.12.13 protocol handshake"
        } else {
            "Python compiler failed to start or did not match CPython 3.12.13"
        })
    }

    fn launch(&mut self, started: Instant, timeout: Duration) -> io::Result<()> {
        if self.incompatible || self.attempts >= STARTS {
            return Err(invalid("compiler worker runtime is unavailable"));
        }
        remaining_time(started, timeout)?;
        self.attempts += 1;
        let process = WorkerProcess::spawn(
            Command::new(&self.runtime).args(["-I", "-B", "-S", "-c", ENDPOINT]).env_clear(),
            true,
            REPLY_BYTES,
        )?;
        let result = process
            .receive(remaining_time(started, timeout)?)
            .and_then(|hello| check_hello(&hello));
        if let Err(error) = result {
            self.incompatible =
                matches!(error.kind(), io::ErrorKind::InvalidData | io::ErrorKind::FileTooLarge);
            return Err(error);
        }
        self.launched_once = true;
        self.process = Some(process);
        Ok(())
    }

    pub(super) fn admit(
        &mut self,
        source: &[u8],
        started: Instant,
        timeout: Duration,
    ) -> Result<(), PythonProviderRefusal> {
        let observation = self
            .compile_started(source, started, timeout)
            .map_err(|_| PythonProviderRefusal::Failed)?;
        match observation.status {
            Status::Accepted => Ok(()),
            Status::Refused => Err(PythonProviderRefusal::Unsupported),
            Status::Unavailable => Err(PythonProviderRefusal::Failed),
        }
    }

    #[cfg(test)]
    fn compile(&mut self, source: &[u8], timeout: Duration) -> io::Result<Observation> {
        self.compile_started(source, Instant::now(), timeout)
    }

    fn compile_started(
        &mut self,
        source: &[u8],
        started: Instant,
        timeout: Duration,
    ) -> io::Result<Observation> {
        let id = self.next_id.ok_or_else(|| invalid("compiler request IDs exhausted"))?;
        if source.len() > SOURCE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "compiler source exceeds limit",
            ));
        }
        if self.process.is_none() && (self.incompatible || self.attempts >= STARTS) {
            return Err(invalid("compiler worker runtime is unavailable"));
        }
        remaining_time(started, timeout)?;
        if self.process.is_none() {
            self.launch(started, timeout)?;
        }
        let wire = frame(id, source)?;
        let process = self.process.as_ref().expect("compiler worker launched");
        self.next_id = id.checked_add(1);
        let result = remaining_time(started, timeout)
            .and_then(|wait| process.exchange(wire, wait))
            .and_then(|reply| {
                let observed = check_reply(&reply, id, source.len())?;
                remaining_time(started, timeout)?;
                Ok(observed)
            });
        if !matches!(&result, Ok(reply) if reply.status != Status::Unavailable) {
            self.process = None;
        }
        result
    }
}

#[test]
fn compiler_request_preserves_every_original_byte_at_the_payload_limit() {
    let source = vec![b'\\'; SOURCE_BYTES];
    let result = frame(u32::MAX, &source).expect("frame maximum source");
    assert_eq!(result.len(), REQUEST_BYTES + size_of::<u32>());
    assert_eq!(
        &result[..4],
        &u32::try_from(REQUEST_BYTES).expect("bounded request length").to_be_bytes()
    );
    assert_eq!(&result[4..8], &u32::MAX.to_be_bytes());
    assert_eq!(&result[8..], source);
    assert_eq!(frame(1, &[]).expect("frame empty source"), [0, 0, 0, 4, 0, 0, 0, 1]);
    let oversized = vec![b'x'; SOURCE_BYTES + 1];
    assert_eq!(
        frame(1, &oversized).expect_err("reject oversized source").kind(),
        io::ErrorKind::FileTooLarge
    );
}

#[test]
fn compiler_reply_checks_request_identity_and_typed_result() {
    let digest = "2".repeat(64);
    let mut reply = serde_json::json!({
        "id": 9, "profile": PROFILE, "sourceBytes": 0, "sourceSha256": digest, "status": "accepted"
    });
    let check = |reply: &serde_json::Value| {
        check_reply(&serde_json::to_vec(reply).expect("serialize fixture reply"), 9, 0)
    };
    assert_eq!(check(&reply).expect("decode accepted reply").status, Status::Accepted);
    reply["error"] = serde_json::Value::Null;
    assert!(check(&reply).is_err());
    reply.as_object_mut().expect("reply fixture object").remove("error");
    reply["status"] = "unavailable".into();
    assert!(check(&reply).is_err());
    reply["error"] = serde_json::json!({"code": "compiler_unavailable"});
    assert_eq!(check(&reply).expect("decode unavailable reply").status, Status::Unavailable);
    reply["id"] = 10.into();
    assert!(check(&reply).is_err());
    reply["id"] = 9.into();
    reply["sourceSha256"] = "A".repeat(64).into();
    assert!(check(&reply).is_err());
}

#[test]
#[ignore = "uses an explicitly selected trusted CPython 3.12.13 executable"]
fn compiler_supervisor_exercises_the_pinned_runtime() {
    let runtime = std::env::var_os("FDU_QA_CPYTHON312").expect("select the pinned runtime");
    let mut worker = CompilerWorker::new(Path::new(&runtime)).expect("select absolute runtime");
    let timeout = Duration::from_secs(10);
    let raw = b"# coding: latin1\r\nlabel = '\xe9'\r\n";
    let accepted = worker.compile(raw, timeout).expect("compile original encoding-cookie bytes");
    assert_eq!(accepted.status, Status::Accepted);
    assert_eq!(
        accepted.source_sha256,
        "fd5f3d7519476e1977d2c046a8134a4a2fa13848150d8369a9a40a852a1b70c9"
    );
    assert_eq!(
        worker.compile(b"return\n", timeout).expect("receive compiler refusal").status,
        Status::Refused
    );
    assert_eq!(
        worker.compile(b"", timeout).expect("compile empty source in same worker").status,
        Status::Accepted
    );
    assert_eq!(worker.attempts, 1);
    let before = worker.next_id;
    assert_eq!(
        worker
            .compile(&vec![b'a'; SOURCE_BYTES + 1], timeout)
            .expect_err("reject before assigning a request ID")
            .kind(),
        io::ErrorKind::FileTooLarge
    );
    assert_eq!(worker.next_id, before);
}
