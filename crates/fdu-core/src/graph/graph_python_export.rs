//! Explicit Python declaration projection over a prepared capture's path graph.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;
use std::time::SystemTime;

use super::graph_export::{EntryKeyCache, emit_entry, write_header};
use super::graph_writer::{GraphWriter, Record};
use super::{
    GraphEncoding, GraphWriteStatus, PythonAdmissionLimits, PythonDeclaration,
    PythonDeclarationKind, PythonFileOutcome, PythonFileStatus, PythonGraphRefusal,
    PythonPreparationReport, PythonProducer, PythonProviderRefusal, PythonRefusal,
    PythonSourceProvider,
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
        self.write_python_graph_with_status(provider, limits, encoding, output)
            .map(|(_, preparation)| preparation)
    }

    /// Write a Python declaration graph and return the coverage in its terminal summary.
    ///
    /// Uses the capture, provider, and sink behavior of [`Self::write_python_graph`].
    pub fn write_python_graph_with_status(
        &self,
        provider: &mut dyn PythonSourceProvider,
        limits: PythonAdmissionLimits,
        encoding: GraphEncoding,
        output: &mut dyn Write,
    ) -> io::Result<(GraphWriteStatus, PythonPreparationReport)> {
        write_capture(self, provider, limits, encoding, output, SystemTime::now())
    }

    /// Create a new graph file for the explicit Python declaration projection.
    ///
    /// Uses the publication rules of [`Self::create_metadata_graph_file`] and the
    /// same source verification and coverage as [`Self::write_python_graph`].
    /// A fully written file can describe partial source coverage.
    ///
    /// # Errors
    /// Returns an existing-destination, staging, serialization, sync or publication error.
    /// An existing destination detected before staging requires no provider calls.
    pub fn create_python_graph_file(
        &self,
        provider: &mut dyn PythonSourceProvider,
        limits: PythonAdmissionLimits,
        encoding: GraphEncoding,
        path: &Path,
    ) -> io::Result<PythonPreparationReport> {
        crate::snapshot::write_new_file_atomically(path, |output| {
            self.write_python_graph(provider, limits, encoding, output)
        })
    }
}

fn write_capture(
    capture: &PreparedCapture,
    provider: &mut dyn PythonSourceProvider,
    limits: PythonAdmissionLimits,
    encoding: GraphEncoding,
    output: &mut dyn Write,
    generated_at: SystemTime,
) -> io::Result<(GraphWriteStatus, PythonPreparationReport)> {
    let inventory = capture.graph_inventory();
    let projection = PythonProjection { producer: provider.identity(), limits };
    let mut writer = GraphWriter::new(output, encoding);
    let (inventory_complete, controls_complete) =
        write_header(capture, &inventory, &mut writer, generated_at, Some(projection))?;
    writer.begin_nodes()?;
    let mut nodes = 0;
    let mut keys = EntryKeyCache::default();
    inventory.visit(|entry| {
        if entry.kind == EntryKind::Dir {
            writer.record(Record::Node, |sink| emit_entry(sink, &entry, &mut keys))?;
            nodes += 1;
        }
        Ok::<_, io::Error>(())
    })?;
    let mut coverage = [0_u64; 4];
    let mut entity_key = String::new();
    let report = capture.prepare_python_graph_for(
        &inventory,
        provider,
        projection.producer,
        limits,
        |entry, file| {
            let outcome = outcome(&file.status);
            if let Some(index) = outcome.counter {
                coverage[index] += 1;
            }
            writer.record(Record::Node, |sink| {
                emit_entry(sink, entry, &mut keys);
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
            write_declarations(&file, keys.current_key(), &mut writer, &mut entity_key, &mut nodes)
        },
    )?;
    writer.begin_edges()?;
    let status = GraphWriteStatus {
        inventory_complete,
        controls_complete,
        units_complete: report.refused == 0,
    };
    writer.record(Record::Summary, |sink| {
        emit_bool_field(sink, "complete", status.is_complete());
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
    Ok((status, report))
}

#[cfg(test)]
fn entity_key(file: &str, start: u32) -> String {
    format!("e:{file}:{start}")
}

fn write_declarations(
    file: &PythonFileOutcome,
    file_key: &str,
    writer: &mut GraphWriter<'_>,
    entity_key: &mut String,
    nodes: &mut u64,
) -> io::Result<()> {
    let PythonFileStatus::Prepared(facts) = &file.status else {
        return Ok(());
    };
    let declarations = facts.declarations();
    if declarations.is_empty() {
        return Ok(());
    }
    let source = facts.source_str();
    entity_key.clear();
    entity_key.push_str("e:");
    entity_key.push_str(file_key);
    entity_key.push(':');
    let prefix_len = entity_key.len();
    for row in declarations {
        // Admission has checked these byte boundaries and every owner witness.
        let name = &source[row.name_start as usize..row.name_end as usize];
        let kind = entity_kind(row, name, declarations);
        writer.record(Record::Node, |sink| {
            entity_key.truncate(prefix_len);
            let _ = write!(entity_key, "{}", row.start);
            emit_str_field(sink, "key", entity_key);
            emit_str_field(sink, "kind", "entity");
            emit_str_field(sink, "file", file_key);
            let parent = match row.owner {
                Some(owner) => {
                    entity_key.truncate(prefix_len);
                    let _ = write!(entity_key, "{owner}");
                    entity_key.as_str()
                }
                None => file_key,
            };
            emit_str_field(sink, "parent", parent);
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
                PythonGraphRefusal::Provider(PythonProviderRefusal::UnsupportedEncoding) => {
                    ("unsupported", "source", CoverageReason::UnsupportedEncoding.as_str(), 1)
                }
                PythonGraphRefusal::Provider(PythonProviderRefusal::DeclarationLimit) => {
                    ("capped", "admission", "declarations", 2)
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
mod graph_python_export_tests;
