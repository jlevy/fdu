//! Shared record framing for graph documents and JSON Lines streams.

use std::io::{self, Write};

use crate::emit::{Event, IoFmt, JsonSink, Shape, Sink};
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

// Each payload finishes its own JsonSink. Propagate its write error before the
// traversal starts another payload in either envelope.
pub(crate) struct GraphWriter<'a> {
    out: &'a mut dyn Write,
    encoding: GraphEncoding,
    array_has_item: bool,
}

impl<'a> GraphWriter<'a> {
    pub(crate) fn new(out: &'a mut dyn Write, encoding: GraphEncoding) -> Self {
        Self { out, encoding, array_has_item: false }
    }

    pub(crate) fn record(
        &mut self,
        record: Record,
        emit: impl FnOnce(&mut JsonSink<IoFmt<'_>>),
    ) -> io::Result<()> {
        let (kind, field) = record.fields();
        let lines = matches!(self.encoding, GraphEncoding::JsonLines);
        if !lines {
            match record {
                Record::Header => {
                    write!(self.out, "{{\"schema\": \"{GRAPH_SCHEMA}\", \"inventory\": ")?;
                }
                Record::Node | Record::Edge => {
                    if self.array_has_item {
                        self.out.write_all(b", ")?;
                    }
                    self.array_has_item = true;
                }
                Record::Summary => self.out.write_all(b"], \"summary\": ")?,
            }
        }
        let mut sink = JsonSink::line_to(self.out);
        if lines {
            sink.event(Event::BeginMap(Shape::Inline));
            emit_str_field(&mut sink, "record", kind);
            if matches!(record, Record::Header) {
                emit_str_field(&mut sink, "schema", GRAPH_SCHEMA);
            }
            sink.event(Event::Key(field));
        }
        sink.event(Event::BeginMap(Shape::Inline));
        emit(&mut sink);
        sink.event(Event::EndMap);
        if lines {
            sink.event(Event::EndMap);
        }
        sink.finish().finish()?;
        if lines {
            self.out.write_all(b"\n")?;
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
