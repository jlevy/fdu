//! A bounded JSON frame protocol for the isolated parser experiments.
//!
//! A frame is a four-byte unsigned big-endian length and exactly that many UTF-8
//! JSON bytes. Only a clean EOF between requests shuts down normally.
//! Frame limits bound transport buffers. The supervisor owns parser process limits.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

/// Maximum serialized request payload, excluding the four-byte length prefix.
pub const MAX_REQUEST_BYTES: usize = 2 * 1024 * 1024;
/// Maximum serialized response payload, excluding the four-byte length prefix.
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_ERROR_MESSAGE_BYTES: usize = 1024;

/// One complete source held by the supervisor. `source_name` is a dialect label.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    /// The supervisor's correlation ID for this request.
    pub id: u32,
    /// Filename spelling used for dialect selection where applicable.
    pub source_name: String,
    /// Original, unnormalized UTF-8 source.
    pub source: String,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Reply<'a, T: ?Sized> {
    Complete { id: u32, payload: &'a T },
    Error { id: u32, error: ReplyError<'a> },
}

#[derive(Serialize)]
struct ReplyError<'a> {
    code: &'static str,
    message: &'a str,
}

/// Replies to exactly one request, including borrowed parser projections.
pub struct Response<'a> {
    id: u32,
    output: &'a mut dyn Write,
    sent: &'a mut bool,
}

impl Response<'_> {
    /// Send the chosen projection, or a correlated refusal if the frame is too large.
    pub fn complete(self, payload: &(impl Serialize + ?Sized)) -> io::Result<()> {
        let mut buffer = FrameBuffer::default();
        let reply = Reply::Complete { id: self.id, payload };
        match serde_json::to_writer(&mut buffer, &reply) {
            Ok(()) => self.send_frame(&buffer.bytes),
            Err(error) if error.io_error_kind() == Some(io::ErrorKind::FileTooLarge) => {
                drop(buffer);
                self.send_error("response_too_large", "projection exceeds the response frame limit")
            }
            Err(error) => Err(io::Error::other(error)),
        }
    }

    /// Refuse one source without losing the worker or any other request.
    pub fn refuse(self, message: &str) -> io::Result<()> {
        self.send_error("source_refused", message)
    }

    /// Refuse a recognized encoding outside the selected source projection.
    pub fn refuse_encoding(self, message: &str) -> io::Result<()> {
        self.send_error("unsupported_encoding", message)
    }

    fn send_error(self, code: &'static str, message: &str) -> io::Result<()> {
        let end = message.floor_char_boundary(MAX_ERROR_MESSAGE_BYTES.min(message.len()));
        let error = ReplyError { code, message: &message[..end] };
        let mut buffer = FrameBuffer::default();
        serde_json::to_writer(&mut buffer, &Reply::<()>::Error { id: self.id, error })
            .map_err(io::Error::other)?;
        self.send_frame(&buffer.bytes)
    }

    fn send_frame(self, payload: &[u8]) -> io::Result<()> {
        let length = u32::try_from(payload.len()).map_err(io::Error::other)?;
        self.output.write_all(&length.to_be_bytes())?;
        self.output.write_all(payload)?;
        self.output.flush()?;
        *self.sent = true;
        Ok(())
    }
}

#[derive(Default)]
struct FrameBuffer {
    bytes: Vec<u8>,
}

impl Write for FrameBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let next_len = self.bytes.len().checked_add(bytes.len());
        let Some(next_len) = next_len.filter(|&length| length <= MAX_RESPONSE_BYTES) else {
            return Err(io::Error::new(io::ErrorKind::FileTooLarge, "response frame is too large"));
        };
        let capacity = self.bytes.capacity();
        if next_len > capacity {
            let next_capacity = capacity.saturating_mul(2).max(next_len).min(MAX_RESPONSE_BYTES);
            self.bytes
                .try_reserve_exact(next_capacity - self.bytes.len())
                .map_err(io::Error::other)?;
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn read_request(input: &mut impl Read) -> io::Result<Option<Request>> {
    let mut prefix = [0u8; 4];
    match input.read_exact(&mut prefix[..1]) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    input.read_exact(&mut prefix[1..])?;
    let length = u32::from_be_bytes(prefix) as usize;
    if !(1..=MAX_REQUEST_BYTES).contains(&length) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid request frame length"));
    }
    let mut payload = Vec::new();
    payload.try_reserve_exact(length).map_err(io::Error::other)?;
    payload.resize(length, 0);
    input.read_exact(&mut payload)?;
    let request = serde_json::from_slice(&payload)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(Some(request))
}

/// Serve requests in order until clean EOF. Invalid frames are protocol failures.
pub fn serve(
    mut input: impl Read,
    mut output: impl Write,
    mut handle: impl FnMut(&Request, Response<'_>) -> io::Result<()>,
) -> io::Result<()> {
    while let Some(request) = read_request(&mut input)? {
        let mut sent = false;
        handle(&request, Response { id: request.id, output: &mut output, sent: &mut sent })?;
        if !sent {
            return Err(io::Error::other("worker request handler did not send a response"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn frame(payload: &[u8]) -> Vec<u8> {
        let mut framed = u32::try_from(payload.len()).unwrap().to_be_bytes().to_vec();
        framed.extend(payload);
        framed
    }

    fn request(id: u32, source: &str) -> Vec<u8> {
        frame(
            &serde_json::to_vec(&json!({"id":id, "sourceName":"unused.ts", "source":source}))
                .unwrap(),
        )
    }

    fn replies(mut bytes: &[u8]) -> Vec<Value> {
        let mut result = Vec::new();
        while !bytes.is_empty() {
            let mut prefix = [0u8; 4];
            bytes.read_exact(&mut prefix).unwrap();
            let (message, rest) = bytes.split_at(u32::from_be_bytes(prefix) as usize);
            result.push(serde_json::from_slice(message).unwrap());
            bytes = rest;
        }
        result
    }

    #[test]
    fn handles_ordered_requests_and_correlates_refusal_without_ending_the_session() {
        let input =
            [request(7, "first\r\n🦀"), request(0, "bad"), request(u32::MAX, "last")].concat();
        let mut output = Vec::new();
        serve(input.as_slice(), &mut output, |request, response| {
            assert_eq!(request.source_name, "unused.ts");
            if request.source == "bad" {
                response.refuse("syntax error")
            } else {
                response.complete(&request.source)
            }
        })
        .unwrap();
        assert_eq!(
            replies(&output),
            [
                json!({"id":7,"status":"complete","payload":"first\r\n🦀"}),
                json!({"id":0,"status":"error","error":{"code":"source_refused","message":"syntax error"}}),
                json!({"id":u32::MAX,"status":"complete","payload":"last"}),
            ]
        );
    }

    #[test]
    fn rejects_incomplete_length_and_body_and_invalid_envelopes() {
        let oversize = u32::try_from(MAX_REQUEST_BYTES + 1).unwrap().to_be_bytes();
        let cases = [
            (vec![0, 0, 0], io::ErrorKind::UnexpectedEof),
            (vec![0, 0, 0, 3, b'{'], io::ErrorKind::UnexpectedEof),
            (vec![0, 0, 0, 0], io::ErrorKind::InvalidData),
            (oversize.to_vec(), io::ErrorKind::InvalidData),
            (frame(&[0xff]), io::ErrorKind::InvalidData),
            (frame(br#"{"id":-1,"sourceName":"test.js","source":""}"#), io::ErrorKind::InvalidData),
            (
                frame(br#"{"id":4294967296,"sourceName":"test.js","source":""}"#),
                io::ErrorKind::InvalidData,
            ),
            (frame(br#"{"id":1,"sourceName":"test.js"}"#), io::ErrorKind::InvalidData),
            (
                frame(br#"{"id":1,"sourceName":"test.js","source":""} {}"#),
                io::ErrorKind::InvalidData,
            ),
        ];
        for (input, kind) in cases {
            let mut output = Vec::new();
            let result = serve(input.as_slice(), &mut output, |_, _| {
                panic!("invalid frame reached handler")
            });
            assert_eq!(result.unwrap_err().kind(), kind);
            assert!(output.is_empty());
        }
    }

    #[test]
    fn rejects_trailing_partial_frame_after_a_complete_reply() {
        let input = [request(1, "good"), vec![0, 0]].concat();
        let mut output = Vec::new();
        let result =
            serve(input.as_slice(), &mut output, |_, response| response.complete(&"accepted"));
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(replies(&output), [json!({"id":1,"status":"complete","payload":"accepted"})]);
    }

    #[test]
    fn clean_eof_does_not_dispatch_and_a_silent_handler_fails() {
        let mut output = Vec::new();
        serve(&[][..], &mut output, |_, _| panic!("EOF reached handler")).unwrap();
        let input = request(4, "needs a reply");
        let result = serve(input.as_slice(), &mut output, |_, _| Ok(()));
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Other);
        assert!(output.is_empty());
    }

    #[test]
    fn discards_oversized_serialization_and_answers_the_following_request() {
        let large_when_escaped = "\0".repeat(MAX_RESPONSE_BYTES / 6 + 1);
        let input = [request(2, "large"), request(3, "next")].concat();
        let mut output = Vec::new();
        serve(input.as_slice(), &mut output, |request, response| {
            let payload = if request.id == 2 { &large_when_escaped } else { &request.source };
            response.complete(payload)
        })
        .unwrap();
        let messages = replies(&output);
        assert_eq!(messages[0]["id"], 2);
        assert_eq!(messages[0]["error"]["code"], "response_too_large");
        assert_eq!(messages[1], json!({"id":3,"status":"complete","payload":"next"}));
    }
}
