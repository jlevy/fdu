//! An explicit declaration worker over original verified Python source.

mod graph_python_worker_compiler;
pub(crate) mod graph_python_worker_wire;

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::{PythonAdmissionLimits, PythonDeclaration, PythonProducer, PythonProviderRefusal};
use super::{PythonSource, PythonSourceProvider};
use crate::content::{AnalyzerId, AnalyzerVersion, OptionsFingerprint};
use graph_python_worker_compiler::CompilerWorker;
use graph_python_worker_wire::{
    DeclarationReply, RESPONSE_BYTES, RefusalCode, Request, WorkerProcess,
    decode_declaration_reply, invalid, remaining_time, request_frame,
};

pub(crate) const SOURCE_BYTES: usize = 2 * 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(15);
const MAX_START_ATTEMPTS: usize = 3;
const MODE: &str = "--declaration-worker-v1";
const TYPED_ENCODING_OPTION: &str = "--typed-encoding";
const PROTOCOL: &str = "fdu.python-declarations-worker/1";
const TYPED_ENCODING_PROTOCOL: &str = "fdu.python-declarations-worker/1-typed-encoding";
const PRODUCER: PythonProducer = PythonProducer::new(
    AnalyzerId("ruff-python-parser-0.0.23/py312/declarations"),
    AnalyzerVersion(1),
    OptionsFingerprint(0),
);
const COMPILED_PRODUCER: PythonProducer = PythonProducer::new(
    AnalyzerId("ruff-python-parser-0.0.23/py312/declarations+cpython-3.12.13/compile"),
    AnalyzerVersion(1),
    OptionsFingerprint(0),
);

/// An explicitly selected, trusted Ruff Python 3.12 declaration worker.
///
/// Construct one per graph request. The first eligible source launches a child,
/// which serves one request at a time. A versioned handshake precedes every
/// child's first source. An incompatible handshake disables this worker instance.
/// Transport failures can start a new child on a following file, within three
/// total launch attempts. No executable is discovered through PATH or environment
/// variables, and the child receives only source bytes and a fixed dialect label.
///
/// Using this adapter entrusts the chosen executable with the source bytes. The
/// handshake checks its claimed identity and protocol. Install or select the
/// executable from a trusted source. The trusted worker owns no subprocesses and
/// must never pass on its pipe handles. On failure or drop the adapter kills and
/// reaps the direct child, then joins the pipe transport under that assumption.
/// The wall timeout bounds waits for the hello and each reply after the child
/// launches. It does not bound spawning, operating system cleanup, CPU, RSS,
/// descendant lifetime, or behavior after the parent process is killed.
///
/// Verified source bytes and the serialized request each have independent 2 MiB
/// limits. JSON escaping and the request envelope count toward the serialized
/// limit. Replies are capped at 4 MiB, and the caller's declaration cap applies
/// up to a transport ceiling of 32,768 declarations. A refusal carries no prefix.
pub struct PythonDeclarationWorker {
    executable: PathBuf,
    typed_encoding: bool,
    process: Option<WorkerProcess>,
    next_id: u32,
    attempts: usize,
    launched_once: bool,
    incompatible: bool,
    #[cfg(test)]
    starts: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    RawSourceLimit,
    EncodedRequestLimit,
    Encoding,
    InvalidSelection,
    Launch,
    LaunchLimit,
    RequestIdLimit,
    Deadline,
    Exchange,
    ReplyFrameLimit,
    MalformedReply,
    SourceRefused,
    UnsupportedEncoding,
    ReplyTooLarge,
    DeclarationLimit,
}

impl PythonDeclarationWorker {
    /// Select a trusted executable by absolute path, resolving its canonical file path.
    /// This checks the path without starting the executable.
    pub fn new(executable: &Path) -> io::Result<Self> {
        Self::with_mode(executable, false)
    }

    fn with_mode(executable: &Path, typed_encoding: bool) -> io::Result<Self> {
        if !executable.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker path must be absolute",
            ));
        }
        let executable = executable.canonicalize()?;
        if !executable.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "worker path must be a file"));
        }
        Ok(Self {
            executable,
            typed_encoding,
            process: None,
            next_id: 1,
            attempts: 0,
            launched_once: false,
            incompatible: false,
            #[cfg(test)]
            starts: 0,
        })
    }

    /// Concise diagnostic if the worker never completed its startup handshake.
    #[must_use]
    pub fn startup_refusal(&self) -> Option<&'static str> {
        if self.launched_once || self.attempts == 0 {
            return None;
        }
        Some(if self.incompatible {
            "Python declaration worker failed protocol/identity handshake"
        } else {
            "Python declaration worker failed to start or complete handshake"
        })
    }

    #[cfg(test)]
    pub(crate) const fn starts(&self) -> usize {
        self.starts
    }

    fn launch(&mut self, started: Instant) -> Result<(), Failure> {
        if self.attempts == MAX_START_ATTEMPTS {
            return Err(Failure::LaunchLimit);
        }
        remaining(started)?;
        self.attempts += 1;
        let mut command = Command::new(&self.executable);
        command.arg(MODE).env_clear();
        if self.typed_encoding {
            command.arg(TYPED_ENCODING_OPTION);
        }
        let process = WorkerProcess::spawn(&mut command, true, RESPONSE_BYTES)
            .map_err(|_| Failure::Launch)?;
        #[cfg(test)]
        {
            self.starts += 1;
        }
        let hello = process.receive(remaining(started)?);
        match hello {
            Ok(bytes) if check_hello(&bytes, self.typed_encoding).is_ok() => {
                self.launched_once = true;
                self.process = Some(process);
            }
            Ok(_) => {
                self.incompatible = true;
                return Err(Failure::InvalidSelection);
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::FileTooLarge | io::ErrorKind::InvalidData
                ) =>
            {
                self.incompatible = true;
                return Err(Failure::InvalidSelection);
            }
            Err(error) => return Err(exchange_failure(&error)),
        }
        Ok(())
    }

    fn project(
        &mut self,
        bytes: &[u8],
        limits: PythonAdmissionLimits,
    ) -> Result<Vec<PythonDeclaration>, Failure> {
        let started = Instant::now();
        let (source, request) = self.prepare_request(bytes, limits.source_bytes)?;
        self.project_prepared(source, request, limits.declarations, started)
    }

    fn prepare_request<'source>(
        &self,
        bytes: &'source [u8],
        source_limit: usize,
    ) -> Result<(&'source str, Vec<u8>), Failure> {
        if self.incompatible {
            return Err(Failure::InvalidSelection);
        }
        declaration_request(self.next_id, bytes, source_limit)
    }

    fn project_prepared(
        &mut self,
        source: &str,
        request: Vec<u8>,
        declaration_limit: usize,
        started: Instant,
    ) -> Result<Vec<PythonDeclaration>, Failure> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(Failure::RequestIdLimit)?;
        if self.process.is_none() {
            self.launch(started)?;
        }
        let process = self.process.as_ref().expect("launched worker");
        let response = remaining(started)
            .and_then(|wait| process.exchange(request, wait).map_err(|err| exchange_failure(&err)))
            .and_then(|frame| {
                let parsed =
                    decode_declarations(&frame, id, source, declaration_limit, self.typed_encoding);
                remaining(started)?;
                parsed
            });
        if matches!(
            response,
            Err(Failure::Deadline
                | Failure::Exchange
                | Failure::MalformedReply
                | Failure::ReplyFrameLimit)
        ) {
            drop(self.process.take());
        }
        response
    }
}

impl PythonSourceProvider for PythonDeclarationWorker {
    fn identity(&self) -> PythonProducer {
        PRODUCER
    }

    fn declarations(
        &mut self,
        source: PythonSource<'_>,
        limits: PythonAdmissionLimits,
    ) -> Result<Vec<PythonDeclaration>, PythonProviderRefusal> {
        self.project(source.bytes, limits).map_err(provider_refusal)
    }
}

/// An explicitly selected Ruff declaration worker preceded by pinned `CPython` admission.
///
/// The caller supplies absolute paths to both trusted executables and a `CPython` 3.12.13
/// installation with its standard library. The engine launches the children lazily and
/// gives both workers the same verified source bytes. The compiler compiles those bytes
/// without executing the source. A compiler refusal withholds the entire file's facts.
/// The declaration executable must support the typed encoding refusal mode.
///
/// Both child exchanges share a per-file wait budget. Each direct child has its own
/// bounded frame sizes and restart budget. Process creation and cleanup are operating
/// system operations outside the wait bound. A caller can use the same capture with
/// either declaration provider, and their results carry distinct producer identities.
pub struct PythonCompilerDeclarationWorker {
    declaration: PythonDeclarationWorker,
    compiler: CompilerWorker,
}

impl PythonCompilerDeclarationWorker {
    /// Resolve both explicitly trusted executable paths without starting either child.
    pub fn new(declaration_executable: &Path, cpython_executable: &Path) -> io::Result<Self> {
        Ok(Self {
            declaration: PythonDeclarationWorker::with_mode(declaration_executable, true)?,
            compiler: CompilerWorker::new(cpython_executable)?,
        })
    }

    /// Concise diagnostic if either the compiler or declaration worker never completed its
    /// startup handshake.
    #[must_use]
    pub fn startup_refusal(&self) -> Option<&'static str> {
        self.compiler.startup_refusal().or_else(|| self.declaration.startup_refusal())
    }
}

impl PythonSourceProvider for PythonCompilerDeclarationWorker {
    fn identity(&self) -> PythonProducer {
        COMPILED_PRODUCER
    }

    fn declarations(
        &mut self,
        source: PythonSource<'_>,
        limits: PythonAdmissionLimits,
    ) -> Result<Vec<PythonDeclaration>, PythonProviderRefusal> {
        let started = Instant::now();
        let (source, request) = self
            .declaration
            .prepare_request(source.bytes, limits.source_bytes)
            .map_err(provider_refusal)?;
        if self.declaration.process.is_none() && self.declaration.attempts >= MAX_START_ATTEMPTS {
            return Err(provider_refusal(Failure::LaunchLimit));
        }
        self.compiler.admit(source.as_bytes(), started, DEADLINE)?;
        self.declaration
            .project_prepared(source, request, limits.declarations, started)
            .map_err(provider_refusal)
    }
}

fn provider_refusal(failure: Failure) -> PythonProviderRefusal {
    match failure {
        Failure::Encoding => PythonProviderRefusal::Unsupported,
        Failure::UnsupportedEncoding => PythonProviderRefusal::UnsupportedEncoding,
        Failure::DeclarationLimit => PythonProviderRefusal::DeclarationLimit,
        _ => PythonProviderRefusal::Failed,
    }
}

fn remaining(started: Instant) -> Result<Duration, Failure> {
    remaining_time(started, DEADLINE).map_err(|_| Failure::Deadline)
}

fn exchange_failure(error: &io::Error) -> Failure {
    match error.kind() {
        io::ErrorKind::TimedOut => Failure::Deadline,
        io::ErrorKind::FileTooLarge => Failure::ReplyFrameLimit,
        io::ErrorKind::InvalidData => Failure::MalformedReply,
        _ => Failure::Exchange,
    }
}

fn declaration_request(id: u32, bytes: &[u8], maximum: usize) -> Result<(&str, Vec<u8>), Failure> {
    if bytes.len() > maximum.min(SOURCE_BYTES) {
        return Err(Failure::RawSourceLimit);
    }
    let source = std::str::from_utf8(bytes).map_err(|_| Failure::Encoding)?;
    let request = Request { id, source_name: "source.py", source };
    let frame = request_frame(&request).map_err(|error| match error.kind() {
        io::ErrorKind::FileTooLarge => Failure::EncodedRequestLimit,
        _ => Failure::Exchange,
    })?;
    Ok((source, frame))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello<'frame> {
    protocol: &'frame str,
    producer: &'frame str,
    version: u16,
    options_fingerprint: u64,
}

fn check_hello(frame: &[u8], typed_encoding: bool) -> io::Result<()> {
    let hello: Hello<'_> = serde_json::from_slice(frame).map_err(invalid)?;
    let expected = if typed_encoding { TYPED_ENCODING_PROTOCOL } else { PROTOCOL };
    if hello.protocol != expected
        || hello.producer != PRODUCER.analyzer.0
        || hello.version != PRODUCER.version.0
        || hello.options_fingerprint != PRODUCER.options.0
    {
        return Err(invalid("unexpected Python declaration worker identity"));
    }
    Ok(())
}

fn decode_declarations(
    frame: &[u8],
    request_id: u32,
    source: &str,
    maximum: usize,
    typed_encoding: bool,
) -> Result<Vec<PythonDeclaration>, Failure> {
    match decode_declaration_reply(frame, request_id, source, maximum, typed_encoding)
        .map_err(|error| exchange_failure(&error))?
    {
        DeclarationReply::Complete(rows) => Ok(rows),
        DeclarationReply::DeclarationLimit => Err(Failure::DeclarationLimit),
        DeclarationReply::Refused(refusal) => match refusal.code {
            RefusalCode::SourceRefused => Err(Failure::SourceRefused),
            RefusalCode::UnsupportedEncoding => Err(Failure::UnsupportedEncoding),
            RefusalCode::ResponseTooLarge => Err(Failure::ReplyTooLarge),
        },
    }
}

#[cfg(all(test, unix))]
fn write_executable_fixture(executable: &Path, script: &str) {
    use std::process::Stdio;

    // Write and mark the fixture executable in a short-lived child process so
    // the parent test binary never holds a writable file descriptor on the
    // script's inode. Otherwise, a concurrent `Command::spawn` on another test
    // thread can fork while the writable descriptor is open and cause Linux
    // `execve` to fail with `ETXTBSY` even when written via rename.
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"umask 077 && printf '%s' "$2" > "$1" && chmod 700 "$1""#)
        .arg("fdu-test-fixture")
        .arg(executable)
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .status()
        .expect("spawn fixture writer");
    assert!(status.success(), "fixture writer exited with {status}");
}

#[cfg(all(test, unix))]
fn lock_fixture_lifecycle() -> std::sync::MutexGuard<'static, ()> {
    static LIFECYCLE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LIFECYCLE_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::PythonDeclarationKind;
    use graph_python_worker_wire::{HELLO_BYTES, REQUEST_BYTES, RESPONSE_BYTES, read_frame};
    use serde_json::{Value, json};

    fn decode_declarations(
        frame: &[u8],
        request_id: u32,
        source: &str,
        maximum: usize,
    ) -> Result<Vec<PythonDeclaration>, Failure> {
        super::decode_declarations(frame, request_id, source, maximum, false)
    }

    #[test]
    fn unsupported_encoding_requires_the_selected_mode() {
        let reply = br#"{"id":1,"status":"error","error":{"code":"unsupported_encoding","message":"refused"}}"#;
        assert_eq!(
            super::decode_declarations(reply, 1, SOURCE, 1, true),
            Err(Failure::UnsupportedEncoding),
        );
        assert_eq!(decode_declarations(reply, 1, SOURCE, 1), Err(Failure::MalformedReply));
    }

    #[test]
    fn provider_refusal_preserves_typed_worker_refusals() {
        assert_eq!(
            provider_refusal(Failure::DeclarationLimit),
            PythonProviderRefusal::DeclarationLimit,
        );
        assert_eq!(
            provider_refusal(Failure::UnsupportedEncoding),
            PythonProviderRefusal::UnsupportedEncoding,
        );
        assert_eq!(provider_refusal(Failure::Encoding), PythonProviderRefusal::Unsupported);
        assert_eq!(provider_refusal(Failure::SourceRefused), PythonProviderRefusal::Failed);
        assert_eq!(provider_refusal(Failure::MalformedReply), PythonProviderRefusal::Failed);
    }

    const SOURCE: &str = "def f(): pass";
    const COMPLETE: &[u8] =
        br#"{"id":1,"status":"complete","payload":[["function","f",null,0,13,4,5,8]]}"#;

    #[test]
    fn raw_and_encoded_request_limits_are_independent() {
        let original = "\u{feff}# quote=\" path=\\target 🦀\r\ndef f(): pass\r\n";
        let (selected, frame) =
            declaration_request(8, original.as_bytes(), original.len()).expect("source fits");
        assert_eq!(selected, original);
        let payload_len =
            u32::from_be_bytes(frame[..4].try_into().expect("length prefix")) as usize;
        assert_eq!(payload_len, frame.len() - 4);
        assert_eq!(
            serde_json::from_slice::<Value>(&frame[4..]).expect("encoded request"),
            json!({"id": 8, "sourceName": "source.py", "source": original}),
        );
        assert_eq!(
            declaration_request(8, original.as_bytes(), original.len() - 1),
            Err(Failure::RawSourceLimit),
        );
        let escaping = vec![0; REQUEST_BYTES / 2];
        assert_eq!(
            declaration_request(8, &escaping, SOURCE_BYTES),
            Err(Failure::EncodedRequestLimit)
        );
        assert_eq!(declaration_request(8, &[0xff], SOURCE_BYTES), Err(Failure::Encoding));

        let sized = "x".repeat(4096);
        let (_, preallocated) =
            declaration_request(9, sized.as_bytes(), SOURCE_BYTES).expect("sized request");
        assert!(preallocated.capacity() >= sized.len() + 128);

        let multiline =
            "def helper(name: str = \"default\") -> str:\n    return \"ok\\n\"\n".repeat(120);
        let (_, framed) =
            declaration_request(10, multiline.as_bytes(), SOURCE_BYTES).expect("multiline request");
        let expected_initial = multiline
            .len()
            .saturating_add(multiline.len() / 8)
            .saturating_add("source.py".len())
            .saturating_add(128);
        assert!(framed.len() > multiline.len() + 128, "escapes exceed fixed 128-byte envelope");
        assert_eq!(
            framed.capacity(),
            expected_initial,
            "multi-line quoted Python source should frame in a single allocation"
        );
    }

    #[test]
    fn malformed_duplicate_truncated_mismatched_and_overlong_replies_fail_closed() {
        for reply in [
            br#"{"id":1,"id":1,"status":"complete","payload":[]}"#.as_slice(),
            br#"{"id":1,"status":"complete","status":"complete","payload":[]}"#,
            br#"{"id":1,"status":"complete","payload":[],"payload":[]}"#,
            br#"{"id":1,"status":"complete","payload":[],"error":null}"#,
            br#"{"id":1,"status":"complete","payload":[["function","f""#,
            br#"{"id":1,"status":"complete","payload":[["function","f",null,0,13,4,5]]}"#,
            br#"{"id":1,"status":"complete","payload":[["function","f",null,0,13,4,5,8,0]]}"#,
            br#"{"id":1,"status":"complete","payload":[["function","g",null,0,13,4,5,8]]}"#,
            br#"{"id":1,"status":"complete","payload":[],"unexpected":1}"#,
            br#"{"status":"complete","payload":[]}"#,
            br#"{"id":2,"status":"complete","payload":[]}"#,
            br#"{"id":1,"status":"error","error":{"code":"source_refused","code":"response_too_large","message":"duplicate"}}"#,
        ] {
            assert_eq!(
                decode_declarations(reply, 1, SOURCE, 1),
                Err(Failure::MalformedReply),
                "{reply:?}"
            );
        }
        assert_eq!(
            decode_declarations(&vec![0; RESPONSE_BYTES + 1], 1, SOURCE, 1),
            Err(Failure::ReplyFrameLimit),
        );
        let size = u32::try_from(HELLO_BYTES + 1).expect("bounded hello length").to_be_bytes();
        assert_eq!(
            read_frame(&mut size.as_slice(), HELLO_BYTES)
                .expect_err("no oversized allocation")
                .kind(),
            io::ErrorKind::FileTooLarge,
        );
    }

    #[test]
    fn declarations_and_refusals_preserve_limits_without_an_accepted_prefix() {
        let declaration =
            PythonDeclaration::new(PythonDeclarationKind::Function, None, 0, 13, 4, 5, 8);
        assert_eq!(decode_declarations(COMPLETE, 1, SOURCE, 1), Ok(vec![declaration.clone()]));
        assert_eq!(decode_declarations(COMPLETE, 1, SOURCE, 0), Err(Failure::DeclarationLimit));
        assert_eq!(
            decode_declarations(br#"{"id":1,"status":"complete","payload":[]}"#, 1, SOURCE, 0),
            Ok(vec![]),
        );
        assert_eq!(
            decode_declarations(
                br#"{"id":1,"status":"complete","payload":[["function","f",null,0,13,4,5,8],["function","g",null,14,27,18,19,22]]}"#,
                1,
                SOURCE,
                1,
            ),
            Err(Failure::DeclarationLimit),
        );
        // An over-limit reply whose admitted prefix has a mismatched name must fail closed
        // as MalformedReply (retiring the worker) rather than DeclarationLimit.
        assert_eq!(
            decode_declarations(
                br#"{"id":1,"status":"complete","payload":[["function","g",null,0,13,4,5,8],["function","h",null,14,27,18,19,22]]}"#,
                1,
                SOURCE,
                1,
            ),
            Err(Failure::MalformedReply),
        );
        for (code, error) in [
            ("source_refused", Failure::SourceRefused),
            ("response_too_large", Failure::ReplyTooLarge),
        ] {
            let frame = json!({"id":1,"status":"error","error":{"code":code,"message":"refused"}});
            assert_eq!(decode_declarations(frame.to_string().as_bytes(), 1, SOURCE, 1), Err(error));
        }
        // Single-pass decoder accepts out-of-order envelope keys and escaped Unicode names,
        // while still rejecting trailing bytes after the JSON object.
        let reordered =
            br#"{"payload":[["function","f",null,0,13,4,5,8]],"status":"complete","id":1}"#;
        assert_eq!(decode_declarations(reordered, 1, SOURCE, 1), Ok(vec![declaration]));
        let trailing = br#"{"id":1,"status":"complete","payload":[]} trailing"#;
        assert_eq!(decode_declarations(trailing, 1, SOURCE, 1), Err(Failure::MalformedReply));
        let unicode_source = "def café(): pass";
        let escaped =
            br#"{"id":1,"status":"complete","payload":[["function","caf\u00e9",null,0,17,4,9,12]]}"#;
        assert_eq!(
            decode_declarations(escaped, 1, unicode_source, 1),
            Ok(vec![PythonDeclaration::new(
                PythonDeclarationKind::Function,
                None,
                0,
                17,
                4,
                9,
                12
            )]),
        );
    }

    #[test]
    fn handshake_requires_one_exact_identity() {
        let expected = json!({
            "protocol": PROTOCOL,
            "producer": PRODUCER.analyzer.0,
            "version": PRODUCER.version.0,
            "options_fingerprint": PRODUCER.options.0,
        });
        check_hello(expected.to_string().as_bytes(), false).expect("selected identity");
        assert!(check_hello(expected.to_string().as_bytes(), true).is_err());
        let mut typed = expected.clone();
        typed["protocol"] = json!(TYPED_ENCODING_PROTOCOL);
        assert!(check_hello(typed.to_string().as_bytes(), true).is_ok());
        assert!(check_hello(typed.to_string().as_bytes(), false).is_err());
        for (key, value) in [
            ("protocol", json!("fdu.python-declarations-worker/2")),
            ("producer", json!("another executable")),
            ("version", json!(true)),
            ("options_fingerprint", json!(1)),
            ("unexpected", json!(null)),
        ] {
            let mut hello = expected.clone();
            hello[key] = value;
            assert!(check_hello(hello.to_string().as_bytes(), false).is_err(), "{key}");
        }
        let duplicate = format!(r#"{{"protocol":"{PROTOCOL}",{}"#, &expected.to_string()[1..]);
        assert!(check_hello(duplicate.as_bytes(), false).is_err());
        assert!(check_hello(b"{}", false).is_err());
    }

    #[test]
    fn executable_selection_rejects_path_discovery_and_directories() {
        assert_eq!(
            PythonDeclarationWorker::new(Path::new("python-probe"))
                .err()
                .expect("relative selection refused")
                .kind(),
            io::ErrorKind::InvalidInput,
        );
        let dir = tempfile::tempdir().expect("test directory");
        assert_eq!(
            PythonDeclarationWorker::new(dir.path()).err().expect("directory refused").kind(),
            io::ErrorKind::InvalidInput,
        );
    }

    #[cfg(unix)]
    fn wire_frame(payload: &[u8]) -> Vec<u8> {
        let mut bytes =
            u32::try_from(payload.len()).expect("fixture length").to_be_bytes().to_vec();
        bytes.extend_from_slice(payload);
        bytes
    }

    #[cfg(unix)]
    fn octal_escape(bytes: &[u8]) -> String {
        use std::fmt::Write as _;

        let mut escaped = String::new();
        for byte in bytes {
            write!(escaped, "\\{byte:03o}").expect("write fixture octal escape");
        }
        escaped
    }

    #[cfg(unix)]
    fn shell_quote(path: &Path) -> String {
        let text = path.to_str().expect("UTF-8 fixture path");
        format!("'{}'", text.replace('\'', "'\\''"))
    }

    #[cfg(unix)]
    fn hello_frame(protocol: &str) -> Vec<u8> {
        wire_frame(
            json!({
                "protocol": protocol,
                "producer": PRODUCER.analyzer.0,
                "version": PRODUCER.version.0,
                "options_fingerprint": PRODUCER.options.0,
            })
            .to_string()
            .as_bytes(),
        )
    }

    #[cfg(unix)]
    fn fixture_worker(script: &str) -> (tempfile::TempDir, PythonDeclarationWorker) {
        let directory = tempfile::tempdir().expect("test worker directory");
        let executable = directory.path().join("worker");
        write_executable_fixture(&executable, script);
        let provider = PythonDeclarationWorker::new(&executable).expect("absolute worker");
        (directory, provider)
    }

    #[cfg(unix)]
    #[test]
    fn typed_encoding_mode_passes_flag_rejects_legacy_hello_before_source_and_poisons_worker() {
        let _guard = lock_fixture_lifecycle();
        let directory = tempfile::tempdir().expect("test worker directory");
        let executable = directory.path().join("worker");
        let argv_path = directory.path().join("argv.txt");
        let stdin_path = directory.path().join("stdin.txt");
        let hello = octal_escape(&hello_frame(PROTOCOL));
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$#\" \"$@\" > {argv}\nprintf '{hello}'\nline=''\nIFS= read -r line\nif [ -n \"$line\" ]; then\n  printf 'received\\n' > {stdin}\nfi\n",
            argv = shell_quote(&argv_path),
            stdin = shell_quote(&stdin_path),
        );
        write_executable_fixture(&executable, &script);

        let mut worker =
            PythonDeclarationWorker::with_mode(&executable, true).expect("typed-encoding worker");
        let limits = PythonAdmissionLimits::new(64, 4, 4096, 16, 64);
        for _ in 0..2 {
            assert_eq!(worker.project(SOURCE.as_bytes(), limits), Err(Failure::InvalidSelection));
        }
        assert_eq!(worker.starts(), 1);
        assert!(worker.incompatible);
        assert!(worker.process.is_none());
        assert_eq!(
            std::fs::read_to_string(&argv_path).expect("recorded worker argv"),
            format!("2\n{MODE}\n{TYPED_ENCODING_OPTION}\n"),
        );
        assert!(
            !stdin_path.exists(),
            "legacy v1 hello must be rejected before sending any source bytes"
        );
    }

    #[cfg(unix)]
    #[test]
    fn ordinary_worker_rejects_unexpected_unsupported_encoding_reply_and_retires_process() {
        let _guard = lock_fixture_lifecycle();
        let directory = tempfile::tempdir().expect("test worker directory");
        let executable = directory.path().join("worker");
        let argv_path = directory.path().join("argv.txt");
        let reply = wire_frame(
            br#"{"id":1,"status":"error","error":{"code":"unsupported_encoding","message":"refused"}}"#,
        );
        let mut output = hello_frame(PROTOCOL);
        output.extend_from_slice(&reply);
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$#\" \"$@\" > {argv}\nprintf '{bytes}'\nwhile :; do :; done\n",
            argv = shell_quote(&argv_path),
            bytes = octal_escape(&output),
        );
        write_executable_fixture(&executable, &script);

        let mut worker = PythonDeclarationWorker::new(&executable).expect("ordinary worker");
        let limits = PythonAdmissionLimits::new(64, 4, 4096, 16, 64);
        assert_eq!(worker.project(SOURCE.as_bytes(), limits), Err(Failure::MalformedReply));
        assert!(worker.process.is_none());
        assert_eq!(worker.starts(), 1);
        assert!(!worker.incompatible);
        assert_eq!(
            std::fs::read_to_string(&argv_path).expect("recorded ordinary argv"),
            format!("1\n{MODE}\n"),
        );

        let typed_executable = directory.path().join("typed-worker");
        let mut typed_output = hello_frame(TYPED_ENCODING_PROTOCOL);
        typed_output.extend_from_slice(&reply);
        let typed_script = format!(
            "#!/bin/sh\nprintf '{bytes}'\nwhile :; do :; done\n",
            bytes = octal_escape(&typed_output),
        );
        write_executable_fixture(&typed_executable, &typed_script);
        let mut typed_worker = PythonDeclarationWorker::with_mode(&typed_executable, true)
            .expect("typed-encoding worker");
        assert_eq!(
            typed_worker.project(SOURCE.as_bytes(), limits),
            Err(Failure::UnsupportedEncoding),
        );
        assert!(typed_worker.process.is_some());
        assert_eq!(typed_worker.starts(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn incompatible_worker_is_poisoned_without_launching_for_following_files() {
        let _guard = lock_fixture_lifecycle();
        let (_dir, mut worker) = fixture_worker("#!/bin/sh\nprintf '\\000\\000\\000\\002{}'\n");
        let limits = PythonAdmissionLimits::new(64, 4, 4096, 16, 64);
        assert_eq!(worker.starts(), 0);
        assert_eq!(worker.startup_refusal(), None);
        assert_eq!(worker.project(&[0; 65], limits), Err(Failure::RawSourceLimit));
        assert_eq!(worker.starts(), 0);
        assert_eq!(worker.startup_refusal(), None);
        for _ in 0..3 {
            assert_eq!(worker.project(SOURCE.as_bytes(), limits), Err(Failure::InvalidSelection));
        }
        assert_eq!(worker.starts(), 1);
        assert!(worker.process.is_none());
        assert_eq!(
            worker.startup_refusal(),
            Some("Python declaration worker failed protocol/identity handshake")
        );
    }

    #[cfg(unix)]
    #[test]
    fn timed_out_hello_unblocks_the_direct_child_transport_on_drop() {
        let _guard = lock_fixture_lifecycle();
        let (_dir, worker) = fixture_worker("#!/bin/sh\nwhile :; do :; done\n");
        let process = WorkerProcess::spawn(
            Command::new(worker.executable).arg(MODE).env_clear(),
            true,
            RESPONSE_BYTES,
        )
        .expect("spawn test worker");
        assert_eq!(
            process
                .receive(Duration::from_millis(30))
                .expect_err("silent worker reached deadline")
                .kind(),
            io::ErrorKind::TimedOut,
        );
        drop(process);
    }

    #[cfg(unix)]
    #[test]
    fn transient_transport_failure_restarts_only_within_launch_budget() {
        let _guard = lock_fixture_lifecycle();
        let (_dir, mut worker) = fixture_worker("#!/bin/sh\nexit 1\n");
        let limits = PythonAdmissionLimits::new(64, 4, 4096, 16, 64);
        for _ in 0..MAX_START_ATTEMPTS {
            assert_eq!(worker.project(SOURCE.as_bytes(), limits), Err(Failure::Exchange));
            assert!(worker.process.is_none());
        }
        assert_eq!(worker.project(SOURCE.as_bytes(), limits), Err(Failure::LaunchLimit));
        assert_eq!(worker.starts(), MAX_START_ATTEMPTS);
        assert_eq!(
            worker.startup_refusal(),
            Some("Python declaration worker failed to start or complete handshake")
        );
    }

    #[cfg(unix)]
    #[test]
    fn mid_run_restart_exhaustion_after_successful_handshake_emits_no_startup_refusal() {
        let _guard = lock_fixture_lifecycle();
        let directory = tempfile::tempdir().expect("temp dir");
        let marker = directory.path().join("started");
        let executable = directory.path().join("worker");
        let limits = PythonAdmissionLimits::new(64, 4, 4096, 16, 64);
        let request_len = declaration_request(1, SOURCE.as_bytes(), limits.source_bytes)
            .expect("request 1")
            .1
            .len();
        let hello = hello_frame(PROTOCOL);
        let reply = wire_frame(br#"{"id":1,"status":"complete","payload":[]}"#);
        // First invocation prints hello, drains request 1 before replying so the parent
        // never races EPIPE on write_all, then exits; subsequent restarts fail immediately.
        let script = format!(
            "#!/bin/sh\nif [ ! -f '{marker}' ]; then\n  : > '{marker}'\n  printf '{hello}'\n  dd bs=1 count={request_len} >/dev/null 2>&1\n  printf '{reply}'\n  exit 0\nfi\nexit 1\n",
            marker = marker.display(),
            hello = octal_escape(&hello),
            reply = octal_escape(&reply),
        );
        write_executable_fixture(&executable, &script);
        let mut worker = PythonDeclarationWorker::new(&executable).expect("fixture worker");

        assert_eq!(worker.project(SOURCE.as_bytes(), limits), Ok(vec![]));
        assert_eq!(worker.starts(), 1);
        assert_eq!(worker.startup_refusal(), None);

        // Request 2 sees EOF/EPIPE on the exited child (retires process), then retries up to
        // MAX_START_ATTEMPTS before hitting Failure::LaunchLimit.
        for _ in 0..MAX_START_ATTEMPTS {
            assert_eq!(worker.project(SOURCE.as_bytes(), limits), Err(Failure::Exchange));
            assert_eq!(worker.startup_refusal(), None);
        }
        assert_eq!(worker.project(SOURCE.as_bytes(), limits), Err(Failure::LaunchLimit));
        assert_eq!(worker.starts(), MAX_START_ATTEMPTS);
        assert_eq!(worker.startup_refusal(), None);
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a pinned runtime, verified source pack and new receipt output path"]
fn replay_compiler_verified_originals() {
    graph_python_worker_compiler::replay_verified_originals();
}
