//! Dependency-free machine-output sinks shared by reports, streams, and cache status.

mod emit_json;
mod emit_scalar;
mod emit_yaml;

use std::fmt;
use std::io;

pub(crate) use emit_json::JsonSink;
pub(crate) use emit_scalar::{
    write_i64, write_i128, write_indent, write_json_string, write_u64, write_yaml_scalar,
};
pub(crate) use emit_yaml::YamlSink;

/// The intended presentation of a collection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Shape {
    Block,
    Inline,
}

/// A scalar value accepted by every machine-output sink.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Scalar<'a> {
    Str(&'a str),
    U64(u64),
    I64(i64),
    I128(i128),
    Bool(bool),
    Null,
}

/// One structural event in a machine document.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event<'a> {
    BeginMap(Shape),
    EndMap,
    BeginSeq(Shape),
    EndSeq,
    Key(&'static str),
    Scalar(Scalar<'a>),
}

/// A serializer for the closed machine-output value vocabulary.
pub(crate) trait Sink {
    type Output;

    fn event(&mut self, event: Event<'_>);
    fn finish(self) -> Self::Output
    where
        Self: Sized;
}

/// Adapt an [`io::Write`] to the infallible event walk while retaining its first error.
///
/// `fmt::Write` gives the string and stream-backed sinks one implementation. A single
/// heap-backed 4 KiB buffer batches the many tiny punctuation and token writes without
/// growing the stack frame (critical for Windows's 64 KiB `deep-render` stack budget). An
/// I/O failure is remembered and surfaced at the document boundary, after which writes
/// are no-ops; the report walk itself stays generic and branch-free.
pub(crate) struct IoFmt<'a> {
    writer: &'a mut dyn io::Write,
    buf: Vec<u8>,
    error: Option<io::Error>,
}

const IO_FMT_BUFFER_BYTES: usize = 4096;

impl<'a> IoFmt<'a> {
    pub(crate) fn new(writer: &'a mut dyn io::Write) -> Self {
        Self { writer, buf: Vec::with_capacity(IO_FMT_BUFFER_BYTES), error: None }
    }

    fn flush_buf(&mut self) {
        if self.error.is_none() && !self.buf.is_empty() {
            if let Err(error) = self.writer.write_all(&self.buf) {
                self.error = Some(error);
            }
            self.buf.clear();
        }
    }

    pub(crate) fn finish(mut self) -> io::Result<()> {
        self.flush_buf();
        self.error.map_or(Ok(()), Err)
    }
}

impl fmt::Write for IoFmt<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.error.is_some() {
            return Ok(());
        }
        let bytes = text.as_bytes();
        if bytes.len() <= IO_FMT_BUFFER_BYTES - self.buf.len() {
            self.buf.extend_from_slice(bytes);
            return Ok(());
        }
        self.flush_buf();
        if self.error.is_some() {
            return Ok(());
        }
        if bytes.len() < IO_FMT_BUFFER_BYTES {
            self.buf.extend_from_slice(bytes);
        } else if let Err(error) = self.writer.write_all(bytes) {
            self.error = Some(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(mut sink: impl Sink<Output = String>) -> String {
        for event in [
            Event::BeginMap(Shape::Block),
            Event::Key("items"),
            Event::BeginSeq(Shape::Block),
            Event::BeginMap(Shape::Block),
            Event::Key("name"),
            Event::Scalar(Scalar::Str("a { b [ c")),
            Event::EndMap,
            Event::EndSeq,
            Event::Key("empty"),
            Event::BeginMap(Shape::Inline),
            Event::EndMap,
            Event::EndMap,
        ] {
            sink.event(event);
        }
        sink.finish()
    }

    #[test]
    fn line_json_preserves_braces_and_brackets_inside_strings() {
        assert_eq!(sample(JsonSink::line()), r#"{"items": [{"name": "a { b [ c"}], "empty": {}}"#);
    }

    #[test]
    fn yaml_uses_block_collections_and_inline_hints() {
        assert_eq!(sample(YamlSink::new()), "items:\n  -\n    name: \"a { b [ c\"\nempty: {}\n");
    }

    #[test]
    fn yaml_keeps_nested_collections_inside_a_flow_parent_in_flow_style() {
        let mut sink = YamlSink::new();
        for event in [
            Event::BeginMap(Shape::Inline),
            Event::Key("outer"),
            Event::BeginMap(Shape::Block),
            Event::Key("items"),
            Event::BeginSeq(Shape::Block),
            Event::Scalar(Scalar::Str("one")),
            Event::EndSeq,
            Event::EndMap,
            Event::EndMap,
        ] {
            sink.event(event);
        }
        assert_eq!(sink.finish(), "{outer: {items: [one]}}\n");
    }

    #[test]
    fn io_fmt_batches_handles_exact_boundaries_partial_writes_and_errors() {
        use std::fmt::Write as _;

        struct PartialWriter {
            out: Vec<u8>,
            max_step: usize,
            fail_after_writes: Option<usize>,
            writes: usize,
        }
        impl io::Write for PartialWriter {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                if let Some(limit) = self.fail_after_writes
                    && self.writes >= limit
                {
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "failed"));
                }
                self.writes += 1;
                let n = buf.len().min(self.max_step);
                self.out.extend_from_slice(&buf[..n]);
                Ok(n)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        // Exact 4096-byte fill + 4095 + 2 split flush + partial writer.
        let mut partial =
            PartialWriter { out: Vec::new(), max_step: 137, fail_after_writes: None, writes: 0 };
        let mut sink = IoFmt::new(&mut partial);
        let fill = "a".repeat(IO_FMT_BUFFER_BYTES);
        let nearly = "b".repeat(IO_FMT_BUFFER_BYTES - 1);
        sink.write_str(&fill).expect("exact fill");
        sink.write_str(&nearly).expect("4095 fill");
        sink.write_str("cd").expect("2-byte overflow triggers flush_buf");
        sink.finish().expect("finish flush");
        assert_eq!(partial.out.len(), IO_FMT_BUFFER_BYTES + IO_FMT_BUFFER_BYTES + 1);
        assert!(partial.out[..IO_FMT_BUFFER_BYTES].iter().all(|&b| b == b'a'));
        assert!(
            partial.out[IO_FMT_BUFFER_BYTES..IO_FMT_BUFFER_BYTES * 2 - 1]
                .iter()
                .all(|&b| b == b'b')
        );
        assert_eq!(&partial.out[IO_FMT_BUFFER_BYTES * 2 - 1..], b"cd");

        // Error during flush_buf() stops subsequent writes and surfaces at finish().
        let mut fail_flush = PartialWriter {
            out: Vec::new(),
            max_step: 4096,
            fail_after_writes: Some(0),
            writes: 0,
        };
        let mut sink = IoFmt::new(&mut fail_flush);
        sink.write_str(&nearly).expect("buffered");
        sink.write_str("cd").expect("triggers flush_buf error");
        sink.write_str("ignored").expect("no-op after error");
        let err = sink.finish().expect_err("flush_buf error propagates");
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);

        // Error during finish() on a <4096-byte buffered payload.
        let mut fail_finish = PartialWriter {
            out: Vec::new(),
            max_step: 4096,
            fail_after_writes: Some(0),
            writes: 0,
        };
        let mut sink = IoFmt::new(&mut fail_finish);
        sink.write_str("small").expect("buffered");
        let err = sink.finish().expect_err("finish error propagates");
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
    }
}
