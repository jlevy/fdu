//! A test-only handoff from the verified content reader to a disposable native probe.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::io::{self, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::de::{DeserializeOwned, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;

use crate::Index;
use crate::content::content_python_declarations::{
    DependencyAlias, DependencyKind, PythonClassBase, PythonClassFacts, PythonDeclaration,
    PythonDeclarationKind, PythonDependency, PythonImportBase, PythonImportFacts,
    PythonObservation, PythonPreparation, PythonRefusal,
};
use crate::content::{
    AnalysisApplyOutcome, AnalysisCandidate, AnalysisObservation, ContentProvenance,
};

use super::super::{AnalysisLimits, SourceCapture, analyze_open_file};
use super::retained_python_tests::{CapturedPython, LIMITS as RETAINED_LIMITS, PRODUCER};
use super::{Fixture, REQUEST};

// These limits mirror the bound in the standalone native-worker experiment.
pub(super) const REQUEST_BYTES: usize = 2 * 1024 * 1024;
const RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const HELLO_BYTES: usize = 512;
const DECLARATION_PROTOCOL: &str = "fdu.python-declarations-worker/1";
const MAX_ERROR_BYTES: usize = 1024;
pub(super) const MAX_FACTS: usize = 32_768;
const DEADLINE: Duration = Duration::from_secs(15);

#[derive(Clone, Copy)]
pub(super) enum WorkerProjection {
    Declarations,
    IdentifiedDeclarations,
    ClassGraph,
    ImportGraph,
    ImportDependencies,
}

impl WorkerProjection {
    fn argument(self) -> &'static str {
        match self {
            Self::Declarations => "--worker",
            Self::IdentifiedDeclarations => "--declaration-worker-v1",
            Self::ClassGraph => "--class-graph-worker",
            Self::ImportGraph => "--import-graph-worker",
            Self::ImportDependencies => "--import-dependency-worker",
        }
    }
}

pub(super) struct Worker {
    probe: PathBuf,
    projection: WorkerProjection,
    running: Option<Process>,
    next_id: u32,
    starts: usize,
}

struct Process {
    child: Child,
    requests: Option<SyncSender<Vec<u8>>>,
    responses: Receiver<io::Result<Vec<u8>>>,
    transport: Option<JoinHandle<()>>,
}

impl Process {
    fn spawn(probe: &Path, projection: WorkerProjection) -> io::Result<Self> {
        let child = Command::new(probe)
            .arg(projection.argument())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (request_sender, requests) = mpsc::sync_channel::<Vec<u8>>(1);
        let (replies, responses) = mpsc::sync_channel(1);
        let mut process =
            Self { child, requests: Some(request_sender), responses, transport: None };
        let mut input =
            process.child.stdin.take().ok_or_else(|| io::Error::other("missing stdin"))?;
        let mut output =
            process.child.stdout.take().ok_or_else(|| io::Error::other("missing stdout"))?;
        process.transport =
            Some(thread::Builder::new().name("parser-probe-io".into()).spawn(move || {
                if matches!(projection, WorkerProjection::IdentifiedDeclarations)
                    && replies.send(read_frame(&mut output, HELLO_BYTES)).is_err()
                {
                    return;
                }
                while let Ok(frame) = requests.recv() {
                    let reply = input
                        .write_all(&frame)
                        .and_then(|()| input.flush())
                        .and_then(|()| read_response(&mut output));
                    let failed = reply.is_err();
                    if replies.send(reply).is_err() || failed {
                        break;
                    }
                }
            })?);
        Ok(process)
    }

    fn exchange(&self, frame: Vec<u8>, timeout: Duration) -> io::Result<Vec<u8>> {
        let sender = self.requests.as_ref().ok_or_else(|| io::Error::other("probe closed"))?;
        sender.try_send(frame).map_err(|_| io::Error::other("probe request queue unavailable"))?;
        self.receive(timeout)
    }

    fn receive(&self, timeout: Duration) -> io::Result<Vec<u8>> {
        self.responses.recv_timeout(timeout).map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => deadline_expired(),
            mpsc::RecvTimeoutError::Disconnected => io::Error::other("probe transport closed"),
        })?
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // The supplied probe owns no subprocesses. Killing it closes its pipe
        // ends, so the transport can leave either blocking I/O operation.
        drop(self.requests.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(transport) = self.transport.take() {
            let _ = transport.join();
        }
    }
}

impl Worker {
    pub(super) const fn starts(&self) -> usize {
        self.starts
    }

    fn new(probe: &Path) -> io::Result<Self> {
        if !probe.is_absolute() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "probe path must be absolute"));
        }
        let probe = probe.canonicalize()?;
        if !probe.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "probe must be an executable file",
            ));
        }
        Ok(Self {
            probe,
            projection: WorkerProjection::Declarations,
            running: None,
            next_id: 1,
            starts: 0,
        })
    }

    fn exchange(&mut self, frame: Vec<u8>, timeout: Duration) -> io::Result<Vec<u8>> {
        if frame.len() > REQUEST_BYTES + 4 {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "probe request frame exceeds limit",
            ));
        }
        let started = Instant::now();
        if self.running.is_none() {
            let process = Process::spawn(&self.probe, self.projection)?;
            self.starts += 1;
            if matches!(self.projection, WorkerProjection::IdentifiedDeclarations) {
                let hello = process.receive(remaining_time(started, timeout)?)?;
                check_declaration_hello(&hello)?;
            }
            self.running = Some(process);
        }
        let result = remaining_time(started, timeout)
            .and_then(|remaining| {
                self.running.as_ref().expect("running probe").exchange(frame, remaining)
            })
            .and_then(|reply| {
                if started.elapsed() < timeout { Ok(reply) } else { Err(deadline_expired()) }
            });
        if result.is_err() {
            drop(self.running.take());
        }
        result
    }

    fn project<P: Projection>(&mut self, source_name: &str, source: &[u8]) -> io::Result<P> {
        let source = std::str::from_utf8(source).map_err(invalid)?;
        let id = self.next_id;
        self.next_id =
            id.checked_add(1).ok_or_else(|| io::Error::other("probe request IDs exhausted"))?;
        let frame = request_frame(&Request { id, source_name, source })?;
        let response = self.exchange(frame, DEADLINE)?;
        let reply = decode_reply::<P>(&response, id, source);
        if reply.is_err() {
            drop(self.running.take());
        }
        reply?.map_err(|refusal| {
            let kind = match refusal.code {
                RefusalCode::SourceRefused => io::ErrorKind::InvalidData,
                RefusalCode::ResponseTooLarge => io::ErrorKind::FileTooLarge,
            };
            io::Error::new(kind, refusal.message)
        })
    }
}

fn remaining_time(started: Instant, timeout: Duration) -> io::Result<Duration> {
    timeout
        .checked_sub(started.elapsed())
        .filter(|time| !time.is_zero())
        .ok_or_else(deadline_expired)
}

fn deadline_expired() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "probe deadline expired")
}

fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Request<'a> {
    id: u32,
    source_name: &'a str,
    source: &'a str,
}

struct RequestFrame(Vec<u8>);

impl Write for RequestFrame {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let limit = REQUEST_BYTES + 4;
        let size = self.0.len().checked_add(bytes.len()).filter(|&size| size <= limit).ok_or_else(
            || io::Error::new(io::ErrorKind::FileTooLarge, "probe request frame exceeds limit"),
        )?;
        if size > self.0.capacity() {
            let capacity = self.0.capacity().saturating_mul(2).max(size).min(limit);
            self.0.try_reserve_exact(capacity - self.0.len()).map_err(io::Error::other)?;
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn request_frame(request: &Request<'_>) -> io::Result<Vec<u8>> {
    if request.source.len() > REQUEST_BYTES {
        return Err(io::Error::new(io::ErrorKind::FileTooLarge, "probe source exceeds limit"));
    }
    let mut frame = RequestFrame(vec![0; 4]);
    serde_json::to_writer(&mut frame, request).map_err(|error| {
        io::Error::new(error.io_error_kind().unwrap_or(io::ErrorKind::InvalidData), error)
    })?;
    let length = u32::try_from(frame.0.len() - 4).map_err(invalid)?;
    frame.0[..4].copy_from_slice(&length.to_be_bytes());
    Ok(frame.0)
}

fn read_response(input: &mut impl io::Read) -> io::Result<Vec<u8>> {
    read_frame(input, RESPONSE_BYTES)
}

fn read_frame(input: &mut impl io::Read, maximum: usize) -> io::Result<Vec<u8>> {
    let mut prefix = [0; 4];
    input.read_exact(&mut prefix)?;
    let length = usize::try_from(u32::from_be_bytes(prefix)).map_err(invalid)?;
    if !(1..=maximum).contains(&length) {
        return Err(invalid("probe response frame exceeds limit"));
    }
    let mut payload = Vec::new();
    payload.try_reserve_exact(length).map_err(io::Error::other)?;
    payload.resize(length, 0);
    input.read_exact(&mut payload)?;
    Ok(payload)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply<'frame> {
    id: u32,
    status: ReplyStatus,
    #[serde(default, borrow, deserialize_with = "present_field")]
    payload: Option<&'frame RawValue>,
    #[serde(default, deserialize_with = "present_field")]
    error: Option<Refusal>,
}

fn present_field<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    decoder: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(decoder).map(Some)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReplyStatus {
    Complete,
    Error,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Refusal {
    code: RefusalCode,
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RefusalCode {
    SourceRefused,
    ResponseTooLarge,
}

fn decode_reply<P: Projection>(
    frame: &[u8],
    id: u32,
    source: &str,
) -> io::Result<Result<P, Refusal>> {
    if frame.len() > RESPONSE_BYTES {
        return Err(invalid("probe response frame exceeds limit"));
    }
    let reply: Reply<'_> = serde_json::from_slice(frame).map_err(invalid)?;
    if reply.id != id {
        return Err(invalid("probe reply does not match the active request ID"));
    }
    match (reply.status, reply.payload, reply.error) {
        (ReplyStatus::Complete, Some(payload), None) => {
            let payload: P = serde_json::from_str(payload.get()).map_err(invalid)?;
            payload.validate(source)?;
            Ok(Ok(payload))
        }
        (ReplyStatus::Error, None, Some(error)) if error.message.len() <= MAX_ERROR_BYTES => {
            Ok(Err(error))
        }
        _ => Err(invalid("unexpected probe reply envelope")),
    }
}

fn bounded_rows<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    decoder: D,
) -> Result<Vec<T>, D::Error> {
    struct Rows<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Rows<T> {
        type Value = Vec<T>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a bounded list of parser facts")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Vec<T>, A::Error> {
            let mut rows = Vec::new();
            while rows.len() < MAX_FACTS {
                let Some(row) = list.next_element()? else { return Ok(rows) };
                rows.push(row);
            }
            if list.next_element::<IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("probe fact limit exceeded"));
            }
            Ok(rows)
        }
    }

    decoder.deserialize_seq(Rows(PhantomData))
}

trait Projection: DeserializeOwned {
    fn validate(&self, source: &str) -> io::Result<()>;
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum PythonKind {
    Class,
    Function,
    AsyncFunction,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct PythonFact(PythonKind, String, Option<u32>, u32, u32, u32, u32, u32);

#[derive(Debug, Deserialize)]
#[serde(transparent)]
struct PythonFacts(#[serde(deserialize_with = "bounded_rows")] Vec<PythonFact>);

impl PythonFacts {
    fn into_declarations(self) -> Vec<PythonDeclaration> {
        self.0
            .into_iter()
            .map(|fact| {
                let PythonFact(kind, _, owner, start, end, name_start, name_end, header_end) = fact;
                PythonDeclaration {
                    kind: match kind {
                        PythonKind::Class => PythonDeclarationKind::Class,
                        PythonKind::Function => PythonDeclarationKind::Function,
                        PythonKind::AsyncFunction => PythonDeclarationKind::AsyncFunction,
                    },
                    owner,
                    start,
                    end,
                    name_start,
                    name_end,
                    header_end,
                }
            })
            .collect()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PythonGraphFacts {
    declarations: PythonFacts,
    #[serde(deserialize_with = "bounded_rows")]
    bases: Vec<PythonClassBase>,
}

impl Projection for PythonGraphFacts {
    fn validate(&self, source: &str) -> io::Result<()> {
        self.declarations.validate(source)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PythonImportGraphFacts {
    declarations: PythonFacts,
    #[serde(deserialize_with = "bounded_rows")]
    bases: Vec<PythonClassBase>,
    imports: ImportProjection,
    #[serde(default, deserialize_with = "optional_dependencies")]
    dependencies: Option<Vec<WireDependency>>,
}

#[derive(Deserialize)]
struct WireDependency(
    DependencyKind,
    Option<Box<str>>,
    u32,
    Option<u32>,
    u32,
    u32,
    #[serde(deserialize_with = "bounded_rows")] Vec<DependencyAlias>,
);

fn optional_dependencies<'de, D: Deserializer<'de>>(
    decoder: D,
) -> Result<Option<Vec<WireDependency>>, D::Error> {
    bounded_rows(decoder).map(Some)
}

impl From<WireDependency> for PythonDependency {
    fn from(
        WireDependency(kind, module, level, parent, start, end, aliases): WireDependency,
    ) -> Self {
        Self(kind, module, level, parent, start, end, aliases.into_boxed_slice())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportProjection {
    #[serde(deserialize_with = "bounded_rows")]
    classes: Vec<(Box<str>, u32)>,
    #[serde(deserialize_with = "bounded_rows")]
    bases: Vec<PythonImportBase>,
}

impl Projection for PythonImportGraphFacts {
    fn validate(&self, source: &str) -> io::Result<()> {
        self.declarations.validate(source)
    }
}

impl Projection for PythonFacts {
    fn validate(&self, source: &str) -> io::Result<()> {
        let mut declarations = std::collections::BTreeMap::new();
        for PythonFact(_, name, parent, start, end, name_start, name_end, header_end) in &self.0 {
            if !(start < name_start
                && name_start < name_end
                && name_end < header_end
                && header_end <= end)
                || byte_span(source, *start, *end).is_none()
                || !source.is_char_boundary(*header_end as usize)
                || byte_span(source, *name_start, *name_end) != Some(name.as_str())
                || declarations.last_key_value().is_some_and(|(previous, _)| previous >= start)
                || parent.is_some_and(|owner| {
                    declarations.get(&owner).is_none_or(|owner_end| owner_end < end)
                })
            {
                return Err(invalid("invalid source span, order, or owner in Python declaration"));
            }
            declarations.insert(*start, *end);
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum EntityKind {
    Function,
    Class,
    Interface,
    TypeAlias,
    Enum,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entity {
    kind: EntityKind,
    name: String,
    start: u32,
    end: u32,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    owner: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EntityFacts {
    #[serde(deserialize_with = "bounded_rows")]
    entities: Vec<Entity>,
}

impl Projection for EntityFacts {
    fn validate(&self, source: &str) -> io::Result<()> {
        let mut owners = BTreeMap::new();
        for fact in &self.entities {
            let written = byte_span(source, fact.start, fact.end);
            if fact.name.is_empty()
                || written.is_none_or(|written| !matches_js_name(written, &fact.name))
                || owners.last_key_value().is_some_and(|(&previous, _)| previous >= fact.start)
            {
                return Err(invalid("invalid source span or order in JS/TS entity"));
            }
            owners.insert(fact.start, fact.owner);
        }

        // A declaration in a decorator can precede its owning class's name.
        let mut checked = BTreeSet::new();
        for &start in owners.keys() {
            let mut chain = BTreeSet::new();
            let mut next = Some(start);
            while let Some(anchor) = next {
                if checked.contains(&anchor) {
                    break;
                }
                if !chain.insert(anchor) {
                    return Err(invalid("cyclic owner chain in JS/TS entity"));
                }
                next = *owners.get(&anchor).ok_or_else(|| invalid("unknown JS/TS owner"))?;
            }
            checked.extend(chain);
        }
        Ok(())
    }
}

fn matches_js_name(mut written: &str, name: &str) -> bool {
    if !written.contains('\\') {
        return written == name;
    }
    for expected in name.chars() {
        if let Some(escape) = written.strip_prefix("\\u") {
            let (hex, tail) = if let Some(braced) = escape.strip_prefix('{') {
                let Some(parts) = braced.split_once('}') else { return false };
                parts
            } else {
                if !escape.is_char_boundary(4) {
                    return false;
                }
                escape.split_at(4)
            };
            if !hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                || u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) != Some(expected)
            {
                return false;
            }
            written = tail;
        } else if expected == '\\' {
            return false;
        } else if let Some(tail) = written.strip_prefix(expected) {
            written = tail;
        } else {
            return false;
        }
    }
    written.is_empty()
}

fn byte_span(source: &str, start: u32, end: u32) -> Option<&str> {
    source.get(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
}

struct Observed<P> {
    observation: AnalysisObservation,
    facts: P,
}

impl<P> Observed<P> {
    fn admit(self, index: &mut Index) -> io::Result<P> {
        if index.apply_analysis(self.observation) != AnalysisApplyOutcome::Applied {
            return Err(io::Error::other("index refused parser observation"));
        }
        Ok(self.facts)
    }
}

fn observe<P: Projection>(
    index: &Index,
    candidate: AnalysisCandidate,
    worker: &mut Worker,
) -> io::Result<Observed<P>> {
    let source_name = candidate
        .relative_path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| invalid("probe source name must be UTF-8"))?;
    let mut staged = None;
    let (analysis, _) = analyze_open_file::<true, _>(
        index.types(),
        &candidate,
        REQUEST,
        AnalysisLimits::default(),
        SourceCapture {
            limit: REQUEST_BYTES,
            cancelled: None,
            parse: |bytes: &[u8]| worker.project::<P>(source_name, bytes),
            staged: &mut staged,
        },
    );
    let facts = staged
        .ok_or_else(|| {
            invalid(format!("source capture failed ({})", analysis.lines.coverage().as_str()))
        })?
        .map_err(|reason| io::Error::other(format!("source capture refused ({reason:?})")))??;
    let provenance = ContentProvenance::for_request(REQUEST, index.types().fingerprint());
    let observation =
        AnalysisObservation { candidate, profile: REQUEST.profile, provenance, analysis };
    Ok(Observed { observation, facts })
}

pub(super) fn worker_from(variable: &str) -> io::Result<Worker> {
    let probe = env::var_os(variable).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{variable} must name an absolute test probe executable"),
        )
    })?;
    Worker::new(Path::new(&probe))
}

pub(super) fn retained_worker_from(
    variable: &str,
    projection: WorkerProjection,
) -> io::Result<Worker> {
    let mut worker = worker_from(variable)?;
    worker.projection = projection;
    Ok(worker)
}

/// The producer constructor runs only inside the real verified source callback.
/// Refusals carry the metrics result back to the same index commit; no second read.
pub(super) fn observe_retained_python(
    index: &Index,
    candidate: &AnalysisCandidate,
    prepared: &PythonPreparation,
    worker: &mut Worker,
) -> (CapturedPython, u64) {
    let mut staged = None;
    let (analysis, read) = analyze_open_file::<true, _>(
        index.types(),
        candidate,
        REQUEST,
        AnalysisLimits::default(),
        SourceCapture {
            limit: REQUEST_BYTES,
            cancelled: None,
            parse: |bytes: &[u8]| {
                let (facts, class_facts) = match worker.projection {
                    WorkerProjection::Declarations | WorkerProjection::IdentifiedDeclarations => {
                        let facts = worker
                            .project::<PythonFacts>("source.py", bytes)
                            .map_err(|_| PythonRefusal::Producer)?;
                        (facts, None)
                    }
                    WorkerProjection::ClassGraph => {
                        let graph = worker
                            .project::<PythonGraphFacts>("source.py", bytes)
                            .map_err(|_| PythonRefusal::Producer)?;
                        (
                            graph.declarations,
                            Some(PythonClassFacts {
                                bases: graph.bases.into_boxed_slice(),
                                imports: None,
                            }),
                        )
                    }
                    WorkerProjection::ImportGraph | WorkerProjection::ImportDependencies => {
                        let graph = worker
                            .project::<PythonImportGraphFacts>("source.py", bytes)
                            .map_err(|_| PythonRefusal::Producer)?;
                        if graph.dependencies.is_some()
                            != matches!(worker.projection, WorkerProjection::ImportDependencies)
                        {
                            return Err(PythonRefusal::Producer);
                        }
                        (
                            graph.declarations,
                            Some(PythonClassFacts {
                                bases: graph.bases.into_boxed_slice(),
                                imports: Some(PythonImportFacts {
                                    classes: graph.imports.classes.into_boxed_slice(),
                                    bases: graph.imports.bases.into_boxed_slice(),
                                    dependencies: graph.dependencies.map(|rows| {
                                        rows.into_iter().map(PythonDependency::from).collect()
                                    }),
                                }),
                            }),
                        )
                    }
                };
                PythonObservation::capture_projection(
                    prepared.clone(),
                    candidate,
                    bytes,
                    facts.into_declarations(),
                    class_facts,
                )
            },
            staged: &mut staged,
        },
    );
    let python = match staged {
        Some(Ok(result)) => result,
        Some(Err(super::CaptureUnavailable::ByteLimit)) => Err(PythonRefusal::SourceBytes),
        Some(Err(super::CaptureUnavailable::AllocationFailed)) => Err(PythonRefusal::Allocation),
        None => Err(PythonRefusal::SourceUnavailable),
    };
    (
        CapturedPython {
            metrics: AnalysisObservation {
                candidate: candidate.clone(),
                profile: REQUEST.profile,
                provenance: ContentProvenance::for_request(REQUEST, index.types().fingerprint()),
                analysis,
            },
            producer: python,
        },
        read,
    )
}

#[test]
#[ignore = "requires FDU_VERIFIED_PYTHON_PROBE pointing to a built native worker probe"]
fn retained_python_native_worker_preserves_original_bytes_and_survives_refusal() -> io::Result<()> {
    let mut worker = worker_from("FDU_VERIFIED_PYTHON_PROBE")?;
    let source = "\u{feff}# coding: UTF-8\r\ndef \u{212a}(): pass\r\n".as_bytes();
    let mut fixture = Fixture::new(source);
    let prepared = fixture.index.prepare_python_declarations(PRODUCER, RETAINED_LIMITS);
    let (observation, read) =
        observe_retained_python(&fixture.index, &fixture.candidate, &prepared, &mut worker);
    assert_eq!(read, source.len() as u64);
    let metrics = observation.metrics.analysis.clone();
    assert_eq!(observation.apply(&mut fixture.index), AnalysisApplyOutcome::Applied);
    let retained = fixture
        .index
        .content()
        .expect("prepared content")
        .python_file(&fixture.candidate.relative_path, &prepared)
        .expect("admitted declarations");
    assert_eq!(retained.source(), source);
    assert_eq!(
        retained.declarations(),
        &[PythonDeclaration {
            kind: PythonDeclarationKind::Function,
            owner: None,
            start: 20,
            end: 35,
            name_start: 24,
            name_end: 27,
            header_end: 30,
        }]
    );

    let nested =
        b"class C:\n    async def m(self):\n        def inner(): pass\n        return inner\n";
    let mut nested_fixture = Fixture::new(nested);
    let nested_prepared =
        nested_fixture.index.prepare_python_declarations(PRODUCER, RETAINED_LIMITS);
    let (nested_observation, _) = observe_retained_python(
        &nested_fixture.index,
        &nested_fixture.candidate,
        &nested_prepared,
        &mut worker,
    );
    assert_eq!(nested_observation.apply(&mut nested_fixture.index), AnalysisApplyOutcome::Applied);
    let nested_result = nested_fixture
        .index
        .content()
        .expect("prepared content")
        .python_file(&nested_fixture.candidate.relative_path, &nested_prepared)
        .expect("nested declarations");
    let rows = nested_result.declarations();
    assert_eq!(
        rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
        [
            PythonDeclarationKind::Class,
            PythonDeclarationKind::AsyncFunction,
            PythonDeclarationKind::Function,
        ]
    );
    let nested_text = std::str::from_utf8(nested_result.source()).expect("original UTF-8 source");
    assert_eq!(
        rows.iter()
            .map(|row| byte_span(nested_text, row.name_start, row.name_end).expect("name span"))
            .collect::<Vec<_>>(),
        ["C", "m", "inner"]
    );
    assert_eq!(
        rows.iter().map(|row| row.owner).collect::<Vec<_>>(),
        [None, Some(rows[0].start), Some(rows[1].start)]
    );

    let mut empty = Fixture::new(b"# no declarations\n");
    let empty_prepared = empty.index.prepare_python_declarations(PRODUCER, RETAINED_LIMITS);
    let (empty_observation, _) =
        observe_retained_python(&empty.index, &empty.candidate, &empty_prepared, &mut worker);
    assert_eq!(empty_observation.apply(&mut empty.index), AnalysisApplyOutcome::Applied);
    assert_eq!(
        empty
            .index
            .content()
            .expect("prepared content")
            .python_file(&empty.candidate.relative_path, &empty_prepared)
            .expect("qualified empty source")
            .declarations(),
        []
    );

    let mut bad = Fixture::new(b"def incomplete(");
    let bad_prepared = bad.index.prepare_python_declarations(PRODUCER, RETAINED_LIMITS);
    let (observation, _) =
        observe_retained_python(&bad.index, &bad.candidate, &bad_prepared, &mut worker);
    let bad_metrics = observation.metrics.analysis.clone();
    assert_eq!(
        observation.apply(&mut bad.index),
        AnalysisApplyOutcome::AppliedWithoutDeclarations(PythonRefusal::Producer)
    );
    assert_eq!(
        bad.index.content().expect("prepared content").file(&bad.candidate.relative_path),
        Some(&bad_metrics)
    );
    assert!(
        bad.index
            .content()
            .expect("prepared content")
            .python_file(&bad.candidate.relative_path, &bad_prepared)
            .is_err()
    );

    assert!(worker.exchange(b"\0\0\0\x01{".to_vec(), DEADLINE).is_err());
    let (old, _) =
        observe_retained_python(&fixture.index, &fixture.candidate, &prepared, &mut worker);
    assert_eq!(worker.starts, 2, "a failed worker restarts without replacing retained facts");
    let mut attrs = fixture.candidate.attrs;
    attrs.allocated += 1;
    fixture
        .index
        .apply(&crate::Observation::new(vec![crate::Op::Upsert {
            path: fixture.candidate.relative_path.clone(),
            kind: crate::EntryKind::File,
            attrs,
        }]))
        .map_err(io::Error::other)?;
    fixture.candidate =
        fixture.index.analysis_candidates(REQUEST.profile).pop().expect("indexed source candidate");
    let (fresh, _) =
        observe_retained_python(&fixture.index, &fixture.candidate, &prepared, &mut worker);
    assert_eq!(fresh.apply(&mut fixture.index), AnalysisApplyOutcome::Applied);
    assert_eq!(old.apply(&mut fixture.index), AnalysisApplyOutcome::Stale);
    assert_eq!(
        fixture.index.content().expect("prepared content").file(&fixture.candidate.relative_path),
        Some(&metrics)
    );
    assert_eq!(
        fixture
            .index
            .content()
            .expect("prepared content")
            .python_file(&fixture.candidate.relative_path, &prepared)
            .expect("admitted declarations")
            .source(),
        source
    );
    Ok(())
}

#[test]
fn frames_refuse_bad_lengths_and_json_amplification() {
    let source = "\r".repeat(REQUEST_BYTES);
    let frame = request_frame(&Request { id: 1, source_name: "source.py", source: &source });
    assert_eq!(
        frame.expect_err("escaped frame is larger than its input").kind(),
        io::ErrorKind::FileTooLarge
    );
    assert!(read_response(&mut [0; 4].as_slice()).is_err());
    let size = u32::try_from(RESPONSE_BYTES + 1).expect("test limit fits u32");
    assert!(read_response(&mut size.to_be_bytes().as_slice()).is_err());
    assert!(read_response(&mut b"\0\0\0\x08{\"id\":".as_slice()).is_err());
}

#[test]
fn typed_replies_refuse_mismatched_ids_envelopes_and_facts() {
    let source = "def f(): pass\n";
    for frame in [
        r#"{"id":2,"status":"complete","payload":[]}"#,
        r#"{"id":1,"id":1,"status":"complete","payload":[]}"#,
        r#"{"id":1,"status":"error","error":{"code":"source_refused","message":"bad"},"payload":[]}"#,
        r#"{"id":1,"status":"error","error":{"code":"source_refused","message":"bad"},"payload":null}"#,
        r#"{"id":1,"status":"complete","payload":[],"error":null}"#,
        r#"{"id":1,"status":"complete","payload":[["function","f",6,0,13,4,5,8]]}"#,
        r#"{"id":1,"status":"complete","payload":[["function","wrong",null,0,13,4,5,8]]}"#,
        r#"{"id":1,"status":"complete","payload":[["function","f",null,0,13,4,5,99]]}"#,
    ] {
        assert!(decode_reply::<PythonFacts>(frame.as_bytes(), 1, source).is_err(), "{frame}");
    }
    let record = r#"["function","f",null,0,13,4,5,8],"#;
    let mut payload =
        format!(r#"{{"id":1,"status":"complete","payload":[{}"#, record.repeat(MAX_FACTS + 1));
    payload.pop();
    payload.push_str("]}");
    let error = decode_reply::<PythonFacts>(payload.as_bytes(), 1, source)
        .err()
        .expect("typed row bound takes effect");
    assert!(error.to_string().contains("fact limit exceeded"));
}

#[test]
#[ignore = "requires FDU_VERIFIED_PYTHON_PROBE pointing to a built native worker probe"]
fn verified_python_parser_recovers_and_rejects_stale_observations() -> io::Result<()> {
    let mut worker = worker_from("FDU_VERIFIED_PYTHON_PROBE")?;
    let mut fixture =
        Fixture::new("\u{feff}# coding: UTF-8\r\ndef \u{212a}(): pass\r\n".as_bytes());
    let expected = PythonFact(PythonKind::Function, "\u{212a}".into(), None, 20, 35, 24, 27, 30);
    let admit = |fixture: &mut Fixture, worker: &mut Worker| -> io::Result<PythonFacts> {
        observe::<PythonFacts>(&fixture.index, fixture.candidate.clone(), worker)?
            .admit(&mut fixture.index)
    };
    assert_eq!(admit(&mut fixture, &mut worker)?.0.as_slice(), std::slice::from_ref(&expected));
    assert_eq!(admit(&mut fixture, &mut worker)?.0.as_slice(), std::slice::from_ref(&expected));
    assert_eq!(worker.starts, 1, "successful requests reuse one worker");

    let refused = Fixture::new(b"def incomplete(");
    let failure = observe::<PythonFacts>(&refused.index, refused.candidate, &mut worker)
        .err()
        .expect("invalid source cannot stage a parser witness");
    assert_eq!(failure.kind(), io::ErrorKind::InvalidData);
    assert_eq!(admit(&mut fixture, &mut worker)?.0.as_slice(), std::slice::from_ref(&expected));
    assert_eq!(worker.starts, 1, "a valid source refusal keeps the worker");

    assert!(worker.exchange(b"\0\0\0\x01{".to_vec(), DEADLINE).is_err());
    assert!(worker.running.is_none(), "a broken exchange has been terminated and reaped");
    assert_eq!(admit(&mut fixture, &mut worker)?.0.as_slice(), std::slice::from_ref(&expected));
    assert_eq!(worker.starts, 2);

    // A complete prefix with no payload leaves the real probe blocked reading stdin.
    let timeout = worker
        .exchange(10_u32.to_be_bytes().to_vec(), Duration::from_millis(250))
        .expect_err("unanswered frame times out");
    assert_eq!(timeout.kind(), io::ErrorKind::TimedOut);
    assert!(worker.running.is_none(), "a timed-out probe has been terminated and reaped");
    assert_eq!(admit(&mut fixture, &mut worker)?.0.as_slice(), std::slice::from_ref(&expected));
    assert_eq!(worker.starts, 3);

    let staged = observe::<PythonFacts>(&fixture.index, fixture.candidate.clone(), &mut worker)?;
    // A change to allocated bytes advances the entry revision without changing
    // its identity or content fingerprint. This isolates the revision check.
    let mut attrs = fixture.candidate.attrs;
    attrs.allocated += 1;
    fixture
        .index
        .apply(&crate::Observation::new(vec![crate::Op::Upsert {
            path: fixture.candidate.relative_path.clone(),
            kind: crate::EntryKind::File,
            attrs,
        }]))
        .map_err(io::Error::other)?;
    let current = fixture.index.analysis_candidates(REQUEST.profile).pop().expect("revised source");
    assert_eq!(current.entry_id, fixture.candidate.entry_id);
    assert_eq!(current.attrs.fingerprint(), fixture.candidate.attrs.fingerprint());
    assert_ne!(current.revision, fixture.candidate.revision);
    assert!(staged.admit(&mut fixture.index).is_err());
    Ok(())
}

#[test]
fn js_entities_bind_escaped_names_and_validate_forward_owners() {
    assert!(matches_js_name(r"\u0066\u{6f}o", "foo"));
    assert!(matches_js_name(r"\u{1d49c}", "𝒜"));
    for (written, name) in [
        (r"\u0066", "wrong"),
        (r"\u{+66}", "f"),
        (r"\x66", "f"),
        (r"\uééé", "f"),
        (r"\u{d800}", "f"),
        (r"\u0066f", "f"),
    ] {
        assert!(!matches_js_name(written, name), "{written} matched {name}");
    }

    let mut facts = EntityFacts {
        entities: vec![
            Entity {
                kind: EntityKind::Function,
                name: "a".into(),
                start: 0,
                end: 1,
                owner: Some(2),
            },
            Entity { kind: EntityKind::Class, name: "b".into(), start: 2, end: 3, owner: None },
        ],
    };
    assert!(facts.validate("a b").is_ok());
    for bad_owner in [0, 2, 4] {
        facts.entities[1].owner = Some(bad_owner);
        assert!(facts.validate("a b").is_err());
    }
}

#[test]
#[ignore = "requires FDU_VERIFIED_JS_PROBE pointing to a built native worker probe"]
fn verified_typescript_parser_returns_admitted_entity_witness() -> io::Result<()> {
    let mut worker = worker_from("FDU_VERIFIED_JS_PROBE")?;
    let root = tempfile::tempdir()?;
    let source = "@decorator(() => { function \\u0066() {} })\nclass Owner {}\n";
    crate::snapshot::write_atomically(&root.path().join("source.ts"), source.as_bytes())
        .map_err(io::Error::other)?;
    let (mut index, _) = crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default())
        .map_err(io::Error::other)?;
    index.prepare_content_analysis(REQUEST);
    let candidate = index.pending_analysis_candidates(REQUEST).pop().expect("indexed source");
    let facts = observe::<EntityFacts>(&index, candidate, &mut worker)?.admit(&mut index)?;
    let child = u32::try_from(source.find(r"\u0066").expect("escaped identifier in fixture"))
        .expect("child offset fits u32");
    let owner = u32::try_from(source.find("Owner").expect("owning class in fixture"))
        .expect("owner offset fits u32");
    assert_eq!(
        facts.entities,
        [
            Entity {
                kind: EntityKind::Function,
                name: "f".into(),
                start: child,
                end: child + 6,
                owner: Some(owner)
            },
            Entity {
                kind: EntityKind::Class,
                name: "Owner".into(),
                start: owner,
                end: owner + 5,
                owner: None
            },
        ]
    );
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclarationHello<'a> {
    protocol: &'a str,
    producer: &'a str,
    version: u16,
    options_fingerprint: u64,
}

fn check_declaration_hello(hello: &[u8]) -> io::Result<()> {
    let hello: DeclarationHello<'_> = serde_json::from_slice(hello).map_err(invalid)?;
    if hello.protocol != DECLARATION_PROTOCOL
        || hello.producer != PRODUCER.analyzer.0
        || hello.version != PRODUCER.version.0
        || hello.options_fingerprint != PRODUCER.options.0
    {
        return Err(invalid("unexpected Python declaration worker identity"));
    }
    Ok(())
}

pub(super) struct SelectedPythonProvider(Worker);

impl SelectedPythonProvider {
    pub(super) fn from_env(variable: &str) -> io::Result<Self> {
        retained_worker_from(variable, WorkerProjection::IdentifiedDeclarations).map(Self)
    }

    pub(super) const fn starts(&self) -> usize {
        self.0.starts()
    }
}

impl crate::graph::PythonSourceProvider for SelectedPythonProvider {
    fn identity(&self) -> crate::graph::PythonProducer {
        PRODUCER
    }

    fn declarations(
        &mut self,
        source: crate::graph::PythonSource<'_>,
        limits: crate::graph::PythonAdmissionLimits,
    ) -> Result<Vec<PythonDeclaration>, crate::graph::PythonProviderRefusal> {
        let rows = self
            .0
            .project::<PythonFacts>("source.py", source.bytes)
            .map_err(|_| crate::graph::PythonProviderRefusal::Failed)?
            .into_declarations();
        if rows.len() > limits.declarations {
            return Err(crate::graph::PythonProviderRefusal::Failed);
        }
        Ok(rows)
    }
}

#[test]
fn startup_hello_requires_exact_python_worker_identity_with_a_small_frame() {
    let good = serde_json::json!({
        "protocol": DECLARATION_PROTOCOL,
        "producer": PRODUCER.analyzer.0,
        "version": PRODUCER.version.0,
        "options_fingerprint": PRODUCER.options.0,
    });
    check_declaration_hello(good.to_string().as_bytes()).expect("registered worker");
    let bad = [
        ("protocol", serde_json::json!("fdu.python-declarations-worker/2")),
        ("producer", serde_json::json!("unselected")),
        ("version", serde_json::json!(true)),
        ("options_fingerprint", serde_json::json!(1)),
        ("unexpected", serde_json::json!(null)),
    ];
    for (field, value) in bad {
        let mut hello = good.clone();
        hello[field] = value;
        assert!(check_declaration_hello(hello.to_string().as_bytes()).is_err(), "{field}");
    }
    assert!(check_declaration_hello(b"{}").is_err());
    let oversize = u32::try_from(HELLO_BYTES + 1).expect("small hello limit").to_be_bytes();
    assert!(read_frame(&mut oversize.as_slice(), HELLO_BYTES).is_err());
}

/// Qualify the production explicit-provider route using the existing bounded real-parser
/// worker. Environment selection belongs only to this ignored test adapter.
#[test]
#[ignore = "requires FDU_VERIFIED_PYTHON_PROBE; production preparation boundary qualification (fdu-ovdc)"]
fn explicit_python_graph_preparation_uses_the_selected_real_parser_on_metric_hits() -> io::Result<()>
{
    use crate::graph::PythonFileStatus;
    use crate::query::{NamedRoot, Query, Roots, RootsRequest};
    use std::sync::Arc;

    let source = "\u{feff}# coding: UTF-8\r\ndef \u{212a}(): pass\r\n".as_bytes();
    let mut fixture = Fixture::new(source);
    crate::content::analyze_index(&mut fixture.index, REQUEST);
    assert!(
        fixture.index.pending_analysis_candidates(REQUEST).is_empty(),
        "metrics are already ready"
    );
    let metric = fixture
        .index
        .content()
        .expect("metric store")
        .file(&fixture.candidate.relative_path)
        .expect("metric result")
        .clone();
    let root = fixture.index.root_path().to_path_buf();
    let request = RootsRequest::new(
        Roots::named(vec![NamedRoot { label: root.clone(), path: root }]),
        crate::test_support::read_of(&fixture.index, Query::default()),
    );
    let capture =
        crate::PreparedCapture::from_retained_fixture(request, vec![Arc::new(fixture.index)]);
    let mut selected = SelectedPythonProvider::from_env("FDU_VERIFIED_PYTHON_PROBE")?;
    let mut outcomes = Vec::new();
    let report = capture.prepare_python_graph(&mut selected, RETAINED_LIMITS, |outcome| {
        outcomes.push(outcome);
        Ok::<_, io::Error>(())
    })?;
    assert_eq!((report.prepared, report.refused, report.bytes_read), (1, 0, source.len() as u64));
    assert_eq!(outcomes[0].snapshot, *capture.snapshot());
    let PythonFileStatus::Prepared(facts) = &outcomes[0].status else {
        panic!("real-parser declarations")
    };
    assert_eq!(facts.source(), source);
    assert_eq!(
        facts.declarations(),
        &[PythonDeclaration::new(PythonDeclarationKind::Function, None, 20, 35, 24, 27, 30)]
    );
    assert_eq!(
        capture
            .indexes()
            .next()
            .expect("index")
            .content()
            .expect("unchanged metric store")
            .file(Path::new("source.py")),
        Some(&metric)
    );
    Ok(())
}
