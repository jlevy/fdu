//! Shared record framing for graph documents and JSON Lines streams.

use std::io::{self, Write};

use crate::emit::{Event, JsonSink, Shape, Sink};
use crate::report_format::emit_str_field;

pub(crate) const GRAPH_SCHEMA: &str = "fdu.graph/1";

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
    #[cfg_attr(
        not(any(test, doc)),
        expect(
            dead_code,
            reason = "Language edge production follows the metadata layer (fdu-ijee)."
        )
    )]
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
    array_has_item: bool,
    sink: JsonSink<String>,
}

impl<'a> GraphWriter<'a> {
    pub(crate) fn new(out: &'a mut dyn Write, encoding: GraphEncoding) -> Self {
        Self { out, encoding, array_has_item: false, sink: JsonSink::line() }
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
                    self.sink.push_raw(GRAPH_SCHEMA);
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
                emit_str_field(&mut self.sink, "schema", GRAPH_SCHEMA);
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
