//! Framed request/reply transport shared with the experimental parser replays.

use std::io::{self, Write};
use std::marker::PhantomData;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::de::{IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;

use crate::graph::{PythonDeclaration, PythonDeclarationKind};

// The encoded UTF-8 JSON payload has its own limit, independent of input bytes.
pub(crate) const REQUEST_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const RESPONSE_BYTES: usize = 4 * 1024 * 1024;
pub(super) const HELLO_BYTES: usize = 512;
const MAX_ERROR_BYTES: usize = 1024;
pub(crate) const MAX_FACTS: usize = 32_768;

pub(crate) struct WorkerProcess {
    child: Child,
    requests: Option<SyncSender<Vec<u8>>>,
    responses: Receiver<io::Result<Vec<u8>>>,
    transport: Option<JoinHandle<()>>,
}

impl WorkerProcess {
    pub(crate) fn spawn(command: &mut Command, hello: bool) -> io::Result<Self> {
        let child =
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (request_sender, requests) = mpsc::sync_channel::<Vec<u8>>(1);
        let (replies, responses) = mpsc::sync_channel(1);
        let mut process =
            Self { child, requests: Some(request_sender), responses, transport: None };
        let mut input =
            process.child.stdin.take().ok_or_else(|| io::Error::other("missing stdin"))?;
        let mut output =
            process.child.stdout.take().ok_or_else(|| io::Error::other("missing stdout"))?;
        process.transport =
            Some(thread::Builder::new().name("fdu-parser-io".into()).spawn(move || {
                if hello && replies.send(read_frame(&mut output, HELLO_BYTES)).is_err() {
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

    pub(crate) fn exchange(&self, frame: Vec<u8>, timeout: Duration) -> io::Result<Vec<u8>> {
        let sender = self.requests.as_ref().ok_or_else(|| io::Error::other("probe closed"))?;
        sender.try_send(frame).map_err(|_| io::Error::other("probe request queue unavailable"))?;
        self.receive(timeout)
    }

    pub(crate) fn receive(&self, timeout: Duration) -> io::Result<Vec<u8>> {
        self.responses.recv_timeout(timeout).map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => deadline_expired(),
            mpsc::RecvTimeoutError::Disconnected => io::Error::other("probe transport closed"),
        })?
    }
}

impl Drop for WorkerProcess {
    fn drop(&mut self) {
        // This uses the trusted endpoint contract: no descendant holds a pipe.
        // Reaping that child lets the transport leave either blocking I/O operation.
        drop(self.requests.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(transport) = self.transport.take() {
            let _ = transport.join();
        }
    }
}

pub(crate) fn remaining_time(started: Instant, timeout: Duration) -> io::Result<Duration> {
    timeout
        .checked_sub(started.elapsed())
        .filter(|time| !time.is_zero())
        .ok_or_else(deadline_expired)
}

pub(crate) fn deadline_expired() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "probe deadline expired")
}

pub(crate) fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Request<'a> {
    pub(crate) id: u32,
    pub(crate) source_name: &'a str,
    pub(crate) source: &'a str,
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

pub(crate) fn request_frame(request: &Request<'_>) -> io::Result<Vec<u8>> {
    let mut frame = RequestFrame(vec![0; 4]);
    serde_json::to_writer(&mut frame, request).map_err(|error| {
        io::Error::new(error.io_error_kind().unwrap_or(io::ErrorKind::InvalidData), error)
    })?;
    let length = u32::try_from(frame.0.len() - 4).map_err(invalid)?;
    frame.0[..4].copy_from_slice(&length.to_be_bytes());
    Ok(frame.0)
}

pub(crate) fn read_response(input: &mut impl io::Read) -> io::Result<Vec<u8>> {
    read_frame(input, RESPONSE_BYTES)
}

pub(crate) fn read_frame(input: &mut impl io::Read, maximum: usize) -> io::Result<Vec<u8>> {
    let mut prefix = [0; 4];
    input.read_exact(&mut prefix)?;
    let length = usize::try_from(u32::from_be_bytes(prefix)).map_err(invalid)?;
    if length > maximum {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            "probe response frame exceeds limit",
        ));
    }
    if length == 0 {
        return Err(invalid("empty probe response frame"));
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
pub(crate) struct Refusal {
    pub(crate) code: RefusalCode,
    pub(crate) message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RefusalCode {
    SourceRefused,
    ResponseTooLarge,
}

pub(crate) enum ReplyPayload<'frame> {
    Complete(&'frame RawValue),
    Refused(Refusal),
}

pub(crate) fn reply_payload(frame: &[u8], request_id: u32) -> io::Result<ReplyPayload<'_>> {
    if frame.len() > RESPONSE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            "probe response frame exceeds limit",
        ));
    }
    let reply: Reply<'_> = serde_json::from_slice(frame).map_err(invalid)?;
    if reply.id != request_id {
        return Err(invalid("probe reply does not match the active request ID"));
    }
    match (reply.status, reply.payload, reply.error) {
        (ReplyStatus::Complete, Some(payload), None) => Ok(ReplyPayload::Complete(payload)),
        (ReplyStatus::Error, None, Some(error)) if error.message.len() <= MAX_ERROR_BYTES => {
            Ok(ReplyPayload::Refused(error))
        }
        _ => Err(invalid("unexpected probe reply envelope")),
    }
}

struct Rows<T> {
    limit: usize,
    element: PhantomData<T>,
}

impl<'de, T: Deserialize<'de>> Visitor<'de> for Rows<T> {
    type Value = Option<Vec<T>>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a bounded list of parser facts")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
        let mut rows = Vec::new();
        while rows.len() < self.limit {
            let Some(row) = list.next_element()? else { return Ok(Some(rows)) };
            rows.push(row);
        }
        if list.next_element::<IgnoredAny>()?.is_none() {
            return Ok(Some(rows));
        }
        // Validate the rest of the JSON frame without allocating or admitting a prefix.
        while list.next_element::<IgnoredAny>()?.is_some() {}
        Ok(None)
    }
}

#[cfg(test)]
pub(crate) fn bounded_rows<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    decoder: D,
) -> Result<Vec<T>, D::Error> {
    decoder
        .deserialize_seq(Rows { limit: MAX_FACTS, element: PhantomData })?
        .ok_or_else(|| serde::de::Error::custom("probe fact limit exceeded"))
}

#[cfg(test)]
impl PythonFacts {
    pub(crate) fn into_declarations(self) -> Vec<PythonDeclaration> {
        self.0.into_iter().map(PythonFact::into_declaration).collect()
    }
}

impl PythonFact {
    fn into_declaration(self) -> PythonDeclaration {
        let Self(kind, _, owner, start, end, name_start, name_end, header_end) = self;
        let kind = match kind {
            PythonKind::Class => PythonDeclarationKind::Class,
            PythonKind::Function => PythonDeclarationKind::Function,
            PythonKind::AsyncFunction => PythonDeclarationKind::AsyncFunction,
        };
        PythonDeclaration::new(kind, owner, start, end, name_start, name_end, header_end)
    }
}

pub(super) fn declaration_rows(
    body: &RawValue,
    source: &str,
    limit: usize,
) -> io::Result<Option<Vec<PythonDeclaration>>> {
    let mut decoder = serde_json::Deserializer::from_str(body.get());
    let parsed = decoder
        .deserialize_seq(Rows::<PythonFact> { limit: limit.min(MAX_FACTS), element: PhantomData })
        .map_err(invalid)?;
    decoder.end().map_err(invalid)?;
    let Some(rows) = parsed else { return Ok(None) };
    // The engine independently validates geometry, source prefixes, order and ownership.
    // The transport also checks the worker's explicit name, which the engine does not carry.
    for PythonFact(_, name, _, _, _, name_start, name_end, _) in &rows {
        if name.is_empty()
            || source.get(*name_start as usize..*name_end as usize) != Some(name.as_str())
        {
            return Err(invalid("Python declaration worker name differs from original bytes"));
        }
    }
    Ok(Some(rows.into_iter().map(PythonFact::into_declaration).collect()))
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PythonKind {
    Class,
    Function,
    AsyncFunction,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct PythonFact(
    pub(crate) PythonKind,
    pub(crate) String,
    pub(crate) Option<u32>,
    pub(crate) u32,
    pub(crate) u32,
    pub(crate) u32,
    pub(crate) u32,
    pub(crate) u32,
);

#[cfg(test)]
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub(crate) struct PythonFacts(
    #[serde(deserialize_with = "bounded_rows")] pub(crate) Vec<PythonFact>,
);
