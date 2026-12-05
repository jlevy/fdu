//! Explicit Python declaration projection over a prepared capture's path graph.

use std::io::{self, Write};
use std::time::SystemTime;

use super::graph_export::{emit_entry, write_header};
use super::graph_writer::{GraphWriter, Record};
use super::{
    GraphEncoding, InventoryEntry, PythonAdmissionLimits, PythonDeclaration, PythonDeclarationKind,
    PythonFileOutcome, PythonFileStatus, PythonGraphRefusal, PythonPreparationReport,
    PythonProducer, PythonProviderRefusal, PythonRefusal, PythonSourceProvider,
};
use crate::content::CoverageReason;
use crate::emit::{Event, Scalar, Shape, Sink};
use crate::report_format::{emit_bool_field, emit_str_field, emit_u64_field};
use crate::{EntryKind, PreparedCapture};

const UNIT: &str = "python-declarations";

#[derive(Clone, Copy)]
pub(super) struct PythonProjection {
    producer: PythonProducer,
    limits: PythonAdmissionLimits,
}

impl PythonProjection {
    pub(super) fn emit_producer(self, sink: &mut impl Sink) {
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "id", self.producer.analyzer.0);
        emit_u64_field(sink, "version", u64::from(self.producer.version.0));
        emit_u64_field(sink, "options_fingerprint", self.producer.options.0);
        emit_str_field(sink, "dialect", "python");
        emit_str_field(sink, "contract", "class-def-async-def");
        sink.event(Event::Key("inputs"));
        emit_strings(sink, &["source-bytes"]);
        sink.event(Event::EndMap);
    }

    pub(super) fn emit_scope(self, sink: &mut impl Sink) {
        emit_str_field(sink, "offsets", "original-source-bytes");
        sink.event(Event::Key("declaration_kinds"));
        emit_strings(sink, &["class", "function", "method", "constructor"]);
        sink.event(Event::Key("links"));
        emit_strings(sink, &[]);
        sink.event(Event::Key("admission_limits"));
        sink.event(Event::BeginMap(Shape::Inline));
        for (field, value) in [
            ("source_bytes", self.limits.source_bytes),
            ("declarations", self.limits.declarations),
            ("retained_bytes", self.limits.retained_bytes),
            ("retained_files", self.limits.retained_files),
            ("retained_declarations", self.limits.retained_declarations),
        ] {
            emit_u64_field(sink, field, value as u64);
        }
        sink.event(Event::EndMap);
    }
}

impl PreparedCapture {
    /// Write the retained path graph and explicitly requested Python declarations.
    ///
    /// Source verification, provider selection, and whole-file admission follow
    /// [`Self::prepare_python_graph`]. Each retained file carries its typed unit outcome;
    /// only admitted files supply entities. Entity names and spans refer to original
    /// verified bytes, and `parent` records the provider's admitted lexical-owner witness.
    /// Classes, functions, direct class methods, and `__init__` constructors use the shared
    /// entity vocabulary; asynchronous functions and methods carry `async: true`.
    /// No imports, base links, cross-file targets, or other declaration kinds are requested.
    /// Completeness describes this explicit projection, not a complete Python analysis or
    /// qualification of the provider's accuracy.
    ///
    /// Directory nodes are emitted first in inventory order, then file nodes and their
    /// entities in preparation order. Traversal borrows immutable metadata without a live
    /// lock or a second graph. Only one admitted file payload is held during output, under
    /// the cumulative limits supplied by the caller. The capture and metric stores remain
    /// unchanged. The returned report accounts for preparation only; wire completeness
    /// additionally requires the captured inventory and control evidence to be complete.
    ///
    /// # Errors
    /// Returns the first output error, stopping traversal before another provider call.
    /// Per-file refusals produce partial coverage, not an output error. Success requires
    /// all writes and the final flush; a late failure can leave summary bytes in the sink.
    pub fn write_python_graph(
        &self,
        provider: &mut dyn PythonSourceProvider,
        limits: PythonAdmissionLimits,
        encoding: GraphEncoding,
        output: &mut dyn Write,
    ) -> io::Result<PythonPreparationReport> {
        write_capture(self, provider, limits, encoding, output, SystemTime::now())
    }
}

fn write_capture(
    capture: &PreparedCapture,
    provider: &mut dyn PythonSourceProvider,
    limits: PythonAdmissionLimits,
    encoding: GraphEncoding,
    output: &mut dyn Write,
    generated_at: SystemTime,
) -> io::Result<PythonPreparationReport> {
    let inventory = capture.graph_inventory();
    let projection = PythonProjection { producer: provider.identity(), limits };
    let mut writer = GraphWriter::new(output, encoding);
    let (inventory_complete, controls_complete) =
        write_header(capture, &inventory, &mut writer, generated_at, Some(projection))?;
    writer.begin_nodes()?;
    let mut nodes = 0;
    inventory.visit(|entry| {
        if entry.kind == EntryKind::Dir {
            writer.record(Record::Node, |sink| emit_entry(sink, &entry))?;
            nodes += 1;
        }
        Ok::<_, io::Error>(())
    })?;
    let mut coverage = [0_u64; 4];
    let report =
        capture.prepare_python_graph_for(provider, projection.producer, limits, |file| {
            let root = inventory
                .roots()
                .iter()
                .find(|root| root.report_position == file.report_position)
                .expect("preparation uses the same capture manifest");
            let outcome = outcome(&file.status);
            if let Some(index) = outcome.counter {
                coverage[index] += 1;
            }
            writer.record(Record::Node, |sink| {
                emit_entry(
                    sink,
                    &InventoryEntry {
                        root,
                        id: file.entry,
                        kind: EntryKind::File,
                        path: &file.path,
                        attrs: root.index().attrs_of(file.entry).expect("captured file"),
                    },
                );
                sink.event(Event::Key("coverage"));
                sink.event(Event::BeginSeq(Shape::Inline));
                sink.event(Event::BeginMap(Shape::Inline));
                emit_str_field(sink, "producer", file.producer.analyzer.0);
                emit_str_field(sink, "unit", UNIT);
                emit_str_field(sink, "outcome", outcome.label);
                if let Some((stage, reason)) = outcome.reason {
                    emit_str_field(sink, "stage", stage);
                    emit_str_field(sink, "reason", reason);
                }
                sink.event(Event::EndMap);
                sink.event(Event::EndSeq);
            })?;
            nodes += 1;
            write_declarations(&file, &mut writer, &mut nodes)
        })?;
    writer.begin_edges()?;
    writer.record(Record::Summary, |sink| {
        emit_bool_field(
            sink,
            "complete",
            inventory_complete && controls_complete && report.refused == 0,
        );
        emit_u64_field(sink, "nodes", nodes);
        emit_u64_field(sink, "edges", 0);
        sink.event(Event::Key("coverage"));
        sink.event(Event::BeginMap(Shape::Inline));
        for (field, count) in [
            ("unread_files", coverage[0]),
            ("unsupported_files", coverage[1]),
            ("truncated_files", 0),
            ("capped_files", coverage[2]),
            ("unreliable_files", coverage[3]),
        ] {
            emit_u64_field(sink, field, count);
        }
        emit_bool_field(sink, "inventory_complete", inventory_complete);
        emit_bool_field(sink, "controls_complete", controls_complete);
        sink.event(Event::Key("unseen_files"));
        sink.event(Event::Scalar(if inventory_complete { Scalar::U64(0) } else { Scalar::Null }));
        sink.event(Event::Key("units"));
        sink.event(Event::BeginSeq(Shape::Inline));
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "unit", UNIT);
        emit_str_field(sink, "producer", report.producer.analyzer.0);
        emit_bool_field(sink, "complete", report.refused == 0);
        for (field, count) in [
            ("files", report.files),
            ("prepared", report.prepared),
            ("inapplicable", report.inapplicable),
            ("refused", report.refused),
            ("bytes_read", report.bytes_read),
            ("admitted_bytes", report.admitted_bytes as u64),
            ("declarations", report.declarations as u64),
        ] {
            emit_u64_field(sink, field, count);
        }
        sink.event(Event::EndMap);
        sink.event(Event::EndSeq);
        sink.event(Event::Key("links"));
        emit_strings(sink, &[]);
        sink.event(Event::EndMap);
    })?;
    writer.finish()?;
    Ok(report)
}

fn entity_key(file: &str, start: u32) -> String {
    format!("e:{file}:{start}")
}

fn write_declarations(
    file: &PythonFileOutcome,
    writer: &mut GraphWriter<'_>,
    nodes: &mut u64,
) -> io::Result<()> {
    let PythonFileStatus::Prepared(facts) = &file.status else {
        return Ok(());
    };
    let key = file.key();
    let source = std::str::from_utf8(facts.source()).map_err(io::Error::other)?;
    for row in facts.declarations() {
        // Admission has checked these byte boundaries and every owner witness.
        let name = &source[row.name_start as usize..row.name_end as usize];
        let kind = entity_kind(row, name, facts.declarations());
        writer.record(Record::Node, |sink| {
            emit_str_field(sink, "key", &entity_key(&key, row.start));
            emit_str_field(sink, "kind", "entity");
            emit_str_field(sink, "file", &key);
            emit_str_field(
                sink,
                "parent",
                &row.owner.map_or_else(|| key.clone(), |owner| entity_key(&key, owner)),
            );
            emit_str_field(sink, "entity_kind", kind);
            emit_str_field(sink, "name", name);
            emit_str_field(sink, "producer", file.producer.analyzer.0);
            emit_bool_field(sink, "async", row.kind == PythonDeclarationKind::AsyncFunction);
            for (field, value) in [
                ("start", row.start),
                ("end", row.end),
                ("name_start", row.name_start),
                ("name_end", row.name_end),
                ("header_end", row.header_end),
            ] {
                emit_u64_field(sink, field, u64::from(value));
            }
        })?;
        *nodes += 1;
    }
    Ok(())
}

fn entity_kind(
    row: &PythonDeclaration,
    name: &str,
    declarations: &[PythonDeclaration],
) -> &'static str {
    if row.kind == PythonDeclarationKind::Class {
        "class"
    } else if row.owner.is_some_and(|owner| {
        declarations
            .binary_search_by_key(&owner, |row| row.start)
            .is_ok_and(|index| declarations[index].kind == PythonDeclarationKind::Class)
    }) {
        if name == "__init__" { "constructor" } else { "method" }
    } else {
        "function"
    }
}

struct Outcome {
    label: &'static str,
    reason: Option<(&'static str, &'static str)>,
    counter: Option<usize>,
}

fn outcome(status: &PythonFileStatus) -> Outcome {
    let (label, reason, counter) = match status {
        PythonFileStatus::Inapplicable => ("inapplicable", None, None),
        PythonFileStatus::Prepared(_) => ("complete", None, None),
        PythonFileStatus::Refused(reason) => {
            let (label, stage, reason, counter) = match reason {
                PythonGraphRefusal::PopulationUnknown => {
                    ("unreliable", "population", "population_unknown", 3)
                }
                PythonGraphRefusal::Provider(PythonProviderRefusal::Unsupported) => {
                    ("unsupported", "provider", "unsupported", 1)
                }
                PythonGraphRefusal::Provider(PythonProviderRefusal::Failed) => {
                    ("unreliable", "provider", "failed", 3)
                }
                PythonGraphRefusal::Source(reason) => {
                    let (label, counter) = match reason {
                        CoverageReason::IoError => ("unread", 0),
                        CoverageReason::Binary
                        | CoverageReason::InvalidUtf8
                        | CoverageReason::UnsupportedEncoding
                        | CoverageReason::Unsupported => ("unsupported", 1),
                        CoverageReason::ChangedDuringRead
                        | CoverageReason::Analyzed
                        | CoverageReason::TextOnly => ("unreliable", 3),
                    };
                    (label, "source", reason.as_str(), counter)
                }
                PythonGraphRefusal::Admission(reason) => {
                    let (label, reason, counter) = match reason {
                        PythonRefusal::NotPrepared => ("unreliable", "not_prepared", 3),
                        PythonRefusal::Identity => ("unreliable", "identity", 3),
                        PythonRefusal::Input => ("unreliable", "input", 3),
                        PythonRefusal::SourceBytes => ("capped", "source_bytes", 2),
                        PythonRefusal::Declarations => ("capped", "declarations", 2),
                        PythonRefusal::RetainedBytes => ("capped", "retained_bytes", 2),
                        PythonRefusal::RetainedFiles => ("capped", "retained_files", 2),
                        PythonRefusal::RetainedDeclarations => {
                            ("capped", "retained_declarations", 2)
                        }
                        PythonRefusal::InvalidDeclaration => {
                            ("unreliable", "invalid_declaration", 3)
                        }
                        PythonRefusal::Allocation => ("capped", "allocation", 2),
                        #[cfg(test)]
                        PythonRefusal::Producer => ("unreliable", "producer", 3),
                        #[cfg(test)]
                        PythonRefusal::InvalidClassBase => ("unreliable", "invalid_class_base", 3),
                        #[cfg(test)]
                        PythonRefusal::InvalidImportFacts => {
                            ("unreliable", "invalid_import_facts", 3)
                        }
                        #[cfg(test)]
                        PythonRefusal::SourceUnavailable => ("unread", "source_unavailable", 0),
                    };
                    (label, "admission", reason, counter)
                }
            };
            (label, Some((stage, reason)), Some(counter))
        }
    };
    Outcome { label, reason, counter }
}

fn emit_strings(sink: &mut impl Sink, values: &[&str]) {
    sink.event(Event::BeginSeq(Shape::Inline));
    for value in values {
        sink.event(Event::Scalar(Scalar::Str(value)));
    }
    sink.event(Event::EndSeq);
}

#[cfg(test)]
mod tests;
