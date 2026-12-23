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
/// `fmt::Write` gives the string and stream-backed sinks one implementation. An internal
/// stack buffer batches the many tiny punctuation and token writes into 4 KiB blocks
/// before calling through the trait object. An I/O failure is remembered and surfaced at
/// the document boundary, after which writes are no-ops; the report walk itself stays
/// generic and branch-free.
pub(crate) struct IoFmt<'a> {
    writer: &'a mut dyn io::Write,
    buf: [u8; 4096],
    len: usize,
    error: Option<io::Error>,
}

impl<'a> IoFmt<'a> {
    pub(crate) fn new(writer: &'a mut dyn io::Write) -> Self {
        Self { writer, buf: [0u8; 4096], len: 0, error: None }
    }

    fn flush_buf(&mut self) {
        if self.error.is_none() && self.len > 0 {
            if let Err(error) = self.writer.write_all(&self.buf[..self.len]) {
                self.error = Some(error);
            }
            self.len = 0;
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
        if bytes.len() <= self.buf.len() - self.len {
            self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
            self.len += bytes.len();
            return Ok(());
        }
        self.flush_buf();
        if self.error.is_some() {
            return Ok(());
        }
        if bytes.len() < self.buf.len() {
            self.buf[..bytes.len()].copy_from_slice(bytes);
            self.len = bytes.len();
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
}
