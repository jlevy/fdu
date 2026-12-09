//! Framed request/reply transport shared with the experimental parser replays.

use std::borrow::Cow;
use std::io::{self, Write};
#[cfg(test)]
use std::marker::PhantomData;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[cfg(test)]
use serde::Deserializer;
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
#[cfg(test)]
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
    pub(crate) fn spawn(
        command: &mut Command,
        hello: bool,
        reply_bytes: usize,
    ) -> io::Result<Self> {
        let child =
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (request_sender, requests) = mpsc::sync_channel::<Vec<u8>>(1);
        let (replies, responses) = mpsc::sync_channel(1);
        let mut process =
            Self { child, requests: Some(request_sender), responses, transport: None };
        let mut input =
            process.child.stdin.take().ok_or_else(|| io::Error::other("missing stdin"))?;
        let output =
            process.child.stdout.take().ok_or_else(|| io::Error::other("missing stdout"))?;
        let reader_capacity = reply_bytes.saturating_add(4).clamp(4096, 64 * 1024);
        let mut output = io::BufReader::with_capacity(reader_capacity, output);
        process.transport =
            Some(thread::Builder::new().name("fdu-parser-io".into()).spawn(move || {
                if hello && replies.send(read_frame(&mut output, HELLO_BYTES)).is_err() {
                    return;
                }
                while let Ok(frame) = requests.recv() {
                    let reply = input
                        .write_all(&frame)
                        .and_then(|()| input.flush())
                        .and_then(|()| read_frame(&mut output, reply_bytes));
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
    let limit = REQUEST_BYTES + 4;
    let initial = request
        .source
        .len()
        .saturating_add(request.source.len() / 8)
        .saturating_add(request.source_name.len())
        .saturating_add(128)
        .min(limit);
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(initial).map_err(io::Error::other)?;
    bytes.resize(4, 0);
    let mut frame = RequestFrame(bytes);
    serde_json::to_writer(&mut frame, request).map_err(|error| {
        io::Error::new(error.io_error_kind().unwrap_or(io::ErrorKind::InvalidData), error)
    })?;
    let length = u32::try_from(frame.0.len() - 4).map_err(invalid)?;
    frame.0[..4].copy_from_slice(&length.to_be_bytes());
    Ok(frame.0)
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

#[cfg(test)]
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

#[cfg(test)]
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
    UnsupportedEncoding,
    ResponseTooLarge,
}

#[cfg(test)]
pub(crate) enum ReplyPayload<'frame> {
    Complete(&'frame RawValue),
    Refused(Refusal),
}

#[cfg(test)]
pub(crate) fn reply_payload(
    frame: &[u8],
    request_id: u32,
    typed_encoding: bool,
) -> io::Result<ReplyPayload<'_>> {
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
            if !typed_encoding && matches!(error.code, RefusalCode::UnsupportedEncoding) {
                return Err(invalid("encoding refusal requires the typed worker mode"));
            }
            Ok(ReplyPayload::Refused(error))
        }
        _ => Err(invalid("unexpected probe reply envelope")),
    }
}

pub(super) enum DeclarationReply {
    Complete(Vec<PythonDeclaration>),
    DeclarationLimit,
    Refused(Refusal),
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "snake_case")]
enum ReplyField {
    Id,
    Status,
    Payload,
    Error,
}

#[derive(Deserialize)]
struct BorrowedPythonFact<'frame>(
    PythonKind,
    #[serde(borrow)] Cow<'frame, str>,
    Option<u32>,
    u32,
    u32,
    u32,
    u32,
    u32,
);

enum ParsedDeclarations {
    Rows(Vec<PythonDeclaration>),
    LimitExceeded,
}

struct DeclarationRowsSeed<'source> {
    source: &'source str,
    limit: usize,
}

impl<'de> DeserializeSeed<'de> for DeclarationRowsSeed<'_> {
    type Value = ParsedDeclarations;

    fn deserialize<D: serde::Deserializer<'de>>(self, decoder: D) -> Result<Self::Value, D::Error> {
        decoder.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for DeclarationRowsSeed<'_> {
    type Value = ParsedDeclarations;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a bounded list of Python declarations")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
        let mut rows = Vec::new();
        while rows.len() < self.limit {
            let Some(BorrowedPythonFact(
                kind,
                name,
                owner,
                start,
                end,
                name_start,
                name_end,
                header_end,
            )) = list.next_element()?
            else {
                return Ok(ParsedDeclarations::Rows(rows));
            };
            // The engine independently validates geometry, source prefixes, order and ownership.
            // The transport also checks the worker's explicit name, which the engine does not carry.
            if name.is_empty()
                || self.source.get(name_start as usize..name_end as usize) != Some(name.as_ref())
            {
                return Err(serde::de::Error::custom(
                    "Python declaration worker name differs from original bytes",
                ));
            }
            let kind = match kind {
                PythonKind::Class => PythonDeclarationKind::Class,
                PythonKind::Function => PythonDeclarationKind::Function,
                PythonKind::AsyncFunction => PythonDeclarationKind::AsyncFunction,
            };
            rows.push(PythonDeclaration::new(
                kind, owner, start, end, name_start, name_end, header_end,
            ));
        }
        if list.next_element::<IgnoredAny>()?.is_none() {
            return Ok(ParsedDeclarations::Rows(rows));
        }
        // Validate the rest of the JSON frame without allocating or admitting a prefix.
        while list.next_element::<IgnoredAny>()?.is_some() {}
        Ok(ParsedDeclarations::LimitExceeded)
    }
}

struct ParsedDeclarationReply {
    id: u32,
    status: ReplyStatus,
    payload: Option<ParsedDeclarations>,
    error: Option<Refusal>,
}

struct DeclarationReplySeed<'source> {
    source: &'source str,
    limit: usize,
}

impl<'de> DeserializeSeed<'de> for DeclarationReplySeed<'_> {
    type Value = ParsedDeclarationReply;

    fn deserialize<D: serde::Deserializer<'de>>(self, decoder: D) -> Result<Self::Value, D::Error> {
        decoder.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for DeclarationReplySeed<'_> {
    type Value = ParsedDeclarationReply;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a Python declaration worker reply object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut id = None;
        let mut status = None;
        let mut payload = None;
        let mut error = None;
        while let Some(field) = map.next_key::<ReplyField>()? {
            match field {
                ReplyField::Id => {
                    if id.is_some() {
                        return Err(serde::de::Error::duplicate_field("id"));
                    }
                    id = Some(map.next_value()?);
                }
                ReplyField::Status => {
                    if status.is_some() {
                        return Err(serde::de::Error::duplicate_field("status"));
                    }
                    status = Some(map.next_value()?);
                }
                ReplyField::Payload => {
                    if payload.is_some() {
                        return Err(serde::de::Error::duplicate_field("payload"));
                    }
                    payload = Some(map.next_value_seed(DeclarationRowsSeed {
                        source: self.source,
                        limit: self.limit,
                    })?);
                }
                ReplyField::Error => {
                    if error.is_some() {
                        return Err(serde::de::Error::duplicate_field("error"));
                    }
                    error = Some(map.next_value()?);
                }
            }
        }
        let id = id.ok_or_else(|| serde::de::Error::missing_field("id"))?;
        let status = status.ok_or_else(|| serde::de::Error::missing_field("status"))?;
        Ok(ParsedDeclarationReply { id, status, payload, error })
    }
}

pub(super) fn decode_declaration_reply(
    frame: &[u8],
    request_id: u32,
    source: &str,
    limit: usize,
    typed_encoding: bool,
) -> io::Result<DeclarationReply> {
    if frame.len() > RESPONSE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            "probe response frame exceeds limit",
        ));
    }
    let mut decoder = serde_json::Deserializer::from_slice(frame);
    let reply = DeclarationReplySeed { source, limit: limit.min(MAX_FACTS) }
        .deserialize(&mut decoder)
        .map_err(invalid)?;
    decoder.end().map_err(invalid)?;
    if reply.id != request_id {
        return Err(invalid("probe reply does not match the active request ID"));
    }
    match (reply.status, reply.payload, reply.error) {
        (ReplyStatus::Complete, Some(ParsedDeclarations::Rows(rows)), None) => {
            Ok(DeclarationReply::Complete(rows))
        }
        (ReplyStatus::Complete, Some(ParsedDeclarations::LimitExceeded), None) => {
            Ok(DeclarationReply::DeclarationLimit)
        }
        (ReplyStatus::Error, None, Some(error)) if error.message.len() <= MAX_ERROR_BYTES => {
            if !typed_encoding && matches!(error.code, RefusalCode::UnsupportedEncoding) {
                return Err(invalid("encoding refusal requires the selected worker mode"));
            }
            Ok(DeclarationReply::Refused(error))
        }
        _ => Err(invalid("unexpected probe reply envelope")),
    }
}

#[cfg(test)]
struct Rows<T> {
    limit: usize,
    element: PhantomData<T>,
}

#[cfg(test)]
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

#[cfg(test)]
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

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PythonKind {
    Class,
    Function,
    AsyncFunction,
}

#[cfg(test)]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrowed_python_fact_borrows_unescaped_names_and_owns_escaped_names() {
        let plain: BorrowedPythonFact<'_> =
            serde_json::from_slice(br#"["function","helper",null,0,16,4,10,12]"#)
                .expect("plain fact");
        assert!(matches!(plain.1, Cow::Borrowed("helper")));

        let escaped: BorrowedPythonFact<'_> =
            serde_json::from_slice(br#"["function","caf\u00e9",null,0,17,4,9,12]"#)
                .expect("escaped fact");
        assert!(matches!(escaped.1, Cow::Owned(ref value) if value == "café"));
    }
}
