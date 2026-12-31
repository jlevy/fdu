//! Shared record framing for graph documents and JSON Lines streams.

use std::io::{self, Write};

use crate::emit::{Event, JsonSink, Shape, Sink};
use crate::report_format::emit_str_field;

/// Schema identifier emitted in every `fdu.graph/1` JSON document and JSON Lines header.
pub const GRAPH_SCHEMA: &str = "fdu.graph/1";

/// Schema identifier emitted in negotiated `fdu.graph/2` filtered or metric-enriched
/// JSON documents and JSON Lines headers.
pub const GRAPH_SCHEMA_V2: &str = "fdu.graph/2";

/// Wire schema revision negotiated for a graph export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GraphSchemaVersion {
    /// Original unfiltered metadata/structure graph contract (`fdu.graph/1`).
    V1,
    /// Filtered, canonical-portable-path, and optional per-file metric contract (`fdu.graph/2`).
    V2,
}

impl GraphSchemaVersion {
    /// Canonical wire schema identifier (`"fdu.graph/1"` or `"fdu.graph/2"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V1 => GRAPH_SCHEMA,
            Self::V2 => GRAPH_SCHEMA_V2,
        }
    }

    /// Parse a wire schema identifier (`"fdu.graph/1"`, `"fdu.graph/2"`, `"1"`, `"2"`).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "fdu.graph/1" | "1" | "v1" => Some(Self::V1),
            "fdu.graph/2" | "2" | "v2" => Some(Self::V2),
            _ => None,
        }
    }
}

/// Framing of a metadata graph written from an immutable capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GraphEncoding {
    /// One header, then nodes and edges, then a terminal summary.
    JsonLines,
    /// One JSON document with inventory, node and edge arrays, and summary.
    Document,
}

/// Coverage reported in a successfully flushed graph's terminal summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GraphWriteStatus {
    /// The captured inventory accounts for all entries in the requested scope.
    pub inventory_complete: bool,
    /// All applicable control evidence is complete.
    pub controls_complete: bool,
    /// Every requested graph unit completed across the captured files.
    pub units_complete: bool,
}

impl GraphWriteStatus {
    /// Whether the terminal summary declares complete coverage.
    pub const fn is_complete(self) -> bool {
        self.inventory_complete && self.controls_complete && self.units_complete
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Record {
    Header,
    Node,
    Edge,
    Summary,
}

impl Record {
    const fn fields(self) -> (&'static str, &'static str) {
        match self {
            Self::Header => ("header", "inventory"),
            Self::Node => ("node", "node"),
            Self::Edge => ("edge", "edge"),
            Self::Summary => ("summary", "summary"),
        }
    }
}

const MAX_RETAINED_RECORD_CAPACITY: usize = 64 * 1024;
const SHRINK_RECORD_CAPACITY: usize = 4 * 1024;

// Format each complete record into a reusable per-record buffer and write it
// with one write_all call. Propagate the first write error before traversal
// starts another payload in either envelope.
pub(crate) struct GraphWriter<'a> {
    out: &'a mut dyn Write,
    encoding: GraphEncoding,
    schema: &'static str,
    array_has_item: bool,
    sink: JsonSink<String>,
}

impl<'a> GraphWriter<'a> {
    pub(crate) fn new(out: &'a mut dyn Write, encoding: GraphEncoding) -> Self {
        Self::new_with_schema(out, encoding, GraphSchemaVersion::V1)
    }

    pub(crate) fn new_with_schema(
        out: &'a mut dyn Write,
        encoding: GraphEncoding,
        schema: GraphSchemaVersion,
    ) -> Self {
        Self {
            out,
            encoding,
            schema: schema.as_str(),
            array_has_item: false,
            sink: JsonSink::line(),
        }
    }

    pub(crate) fn record(
        &mut self,
        record: Record,
        emit: impl FnOnce(&mut JsonSink<String>),
    ) -> io::Result<()> {
        let (kind, field) = record.fields();
        let lines = matches!(self.encoding, GraphEncoding::JsonLines);
        self.sink.clear();
        if !lines {
            match record {
                Record::Header => {
                    self.sink.push_raw("{\"schema\": \"");
                    self.sink.push_raw(self.schema);
                    self.sink.push_raw("\", \"inventory\": ");
                }
                Record::Node | Record::Edge => {
                    if self.array_has_item {
                        self.sink.push_raw(", ");
                    }
                }
                Record::Summary => self.sink.push_raw("], \"summary\": "),
            }
        }
        if lines {
            self.sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(&mut self.sink, "record", kind);
            if matches!(record, Record::Header) {
                emit_str_field(&mut self.sink, "schema", self.schema);
            }
            self.sink.event(Event::Key(field));
        }
        self.sink.event(Event::BeginMap(Shape::Inline));
        emit(&mut self.sink);
        self.sink.event(Event::EndMap);
        if lines {
            self.sink.event(Event::EndMap);
            self.sink.push_raw("\n");
        }
        let write_result = self.out.write_all(self.sink.as_bytes());
        self.sink.clear();
        self.sink.shrink_if_over(MAX_RETAINED_RECORD_CAPACITY, SHRINK_RECORD_CAPACITY);
        write_result?;
        if !lines && matches!(record, Record::Node | Record::Edge) {
            self.array_has_item = true;
        }
        Ok(())
    }

    pub(crate) fn begin_nodes(&mut self) -> io::Result<()> {
        if matches!(self.encoding, GraphEncoding::Document) {
            self.out.write_all(b", \"nodes\": [")?;
        }
        Ok(())
    }

    pub(crate) fn begin_edges(&mut self) -> io::Result<()> {
        if matches!(self.encoding, GraphEncoding::Document) {
            self.out.write_all(b"], \"edges\": [")?;
            self.array_has_item = false;
        }
        Ok(())
    }

    pub(crate) fn finish(self) -> io::Result<()> {
        if matches!(self.encoding, GraphEncoding::Document) {
            self.out.write_all(b"}\n")?;
        }
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_writer_shrinks_retained_buffer_after_outlier_record() {
        let mut out = Vec::new();
        let mut writer = GraphWriter::new(&mut out, GraphEncoding::JsonLines);
        let large = "x".repeat(MAX_RETAINED_RECORD_CAPACITY + 1024);
        writer
            .record(Record::Node, |sink| emit_str_field(sink, "payload", &large))
            .expect("write outlier record");
        assert!(
            writer.sink.capacity() <= MAX_RETAINED_RECORD_CAPACITY,
            "retained capacity {} should shrink after outlier record",
            writer.sink.capacity()
        );
        writer.finish().expect("finish");
        assert!(out.len() > large.len());
    }
}
