//! Explicit caller-bound Python preparation, independent of metric stores.

use std::path::{Path, PathBuf};

use super::{
    CaptureToken, GraphInventory, InventoryEntry, PythonAdmissionLimits, PythonDeclaration,
    PythonProducer, PythonRefusal,
};
use crate::content::content_python_declarations::{
    PythonObservation, PythonPreparation, PythonUsage,
};
use crate::content::{CoverageReason, VerifiedSourceRefusal, read_verified_source};
use crate::{EntryId, EntryKind, Fingerprint, PreparedCapture};

/// Original verified Python source, borrowed only for one provider call.
#[derive(Debug)]
#[non_exhaustive]
pub struct PythonSource<'source> {
    /// The immutable metadata capture that qualified this read.
    pub snapshot: CaptureToken,
    /// Manifest root key; labels do not determine identity.
    pub root_key: &'source str,
    /// Exact native root-relative path.
    pub path: &'source Path,
    /// Generation-safe entry identity.
    pub entry: EntryId,
    /// Metadata revision qualified by the verified read.
    pub revision: u64,
    /// File fingerprint matched before and after reading.
    pub fingerprint: Fingerprint,
    /// Exact original UTF-8 bytes, including an original UTF-8 BOM.
    pub bytes: &'source [u8],
}

/// A trusted provider explicitly selected by the embedding caller.
///
/// The engine discovers no parser through PATH or environment variables. The provider
/// must keep its effective identity fixed for this preparation and bound its temporary
/// memory, response allocation, and work. The explicitly selected
/// [`super::PythonDeclarationWorker`] applies its own transport sizes and deadlines.
/// The engine enforces source, returned-row, and cumulative
/// admission bounds and validates spans; it cannot preempt arbitrary in-process code.
/// A provider's syntax accuracy is its separately qualified contract, not established by
/// these byte-span checks.
pub trait PythonSourceProvider {
    /// The fixed producer, dialect, version, and effective-option identity.
    fn identity(&self) -> PythonProducer;

    /// Produce declaration witnesses for these original verified bytes.
    ///
    /// Return no accepted prefix when a bound or unsupported dialect prevents the full
    /// requested result. The engine independently checks the returned declaration count.
    fn declarations(
        &mut self,
        source: PythonSource<'_>,
        limits: PythonAdmissionLimits,
    ) -> Result<Vec<PythonDeclaration>, PythonProviderRefusal>;
}

/// Typed provider failure for an otherwise applicable Python source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PythonProviderRefusal {
    /// This provider does not support the source's Python dialect or syntax.
    Unsupported,
    /// This provider recognizes an encoding outside its source projection.
    UnsupportedEncoding,
    /// A declaration count exceeded the admission bound.
    ///
    /// [`PreparedCapture::prepare_python_graph`] normalizes this refusal to
    /// [`PythonGraphRefusal::Admission`]`(`[`PythonRefusal::Declarations`]`)`.
    DeclarationLimit,
    /// The provider could not complete its bounded operation.
    Failed,
}

/// Why an applicable file has no admitted Python payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PythonGraphRefusal {
    /// Refused control evidence prevents deciding membership in a narrowed population.
    PopulationUnknown,
    /// The original-byte reader could not verify suitable source.
    Source(CoverageReason),
    /// Declaration witnesses or admission accounting refused the complete payload.
    Admission(PythonRefusal),
    /// The explicitly selected provider refused its operation.
    Provider(PythonProviderRefusal),
}

/// Owned verified source and admitted declarations, detached from the metric store.
#[derive(Debug)]
pub struct PythonFileFacts {
    observed: PythonObservation,
}

impl PythonFileFacts {
    /// Exact original source bytes that qualify every declaration offset.
    pub fn source(&self) -> &[u8] {
        self.observed.source()
    }

    pub(crate) fn source_str(&self) -> &str {
        self.observed.source_str()
    }

    /// Complete admitted declaration witnesses in source order.
    pub fn declarations(&self) -> &[PythonDeclaration] {
        self.observed.declarations()
    }
}

/// Applicability and readiness of one retained regular file.
#[derive(Debug)]
#[non_exhaustive]
pub enum PythonFileStatus {
    /// Metadata classification or the captured scope excludes this file from the producer population.
    Inapplicable,
    /// Applicable Python source with no complete admitted payload.
    Refused(PythonGraphRefusal),
    /// Complete admitted facts over original verified bytes.
    Prepared(PythonFileFacts),
}

/// One owned outcome qualified by a capture, exact path, and entry revision.
#[derive(Debug)]
#[non_exhaustive]
pub struct PythonFileOutcome {
    /// Explicit producer identity that applies to this outcome.
    pub producer: PythonProducer,
    /// The same immutable capture identity used by the report and metadata graph.
    pub snapshot: CaptureToken,
    /// Canonical manifest root key.
    pub root_key: String,
    /// Root position carried by ordinary report rows.
    pub report_position: usize,
    /// Exact native path relative to that root.
    pub path: PathBuf,
    /// Generation-safe entry identity in the captured root.
    pub entry: EntryId,
    /// Captured metadata revision; refusal outcomes carry this attempted revision too.
    pub revision: u64,
    /// Captured fingerprint qualified by a successful read, or attempted on refusal.
    pub fingerprint: Fingerprint,
    /// Typed applicability, refusal, or owned admitted facts.
    pub status: PythonFileStatus,
}

impl PythonFileOutcome {
    /// The same lossless file key used by the capture's metadata graph.
    pub fn key(&self) -> String {
        super::path_key(&self.root_key, EntryKind::File, &self.path)
    }
}

/// Accounting for one explicit preparation; structural coverage stays with the capture.
#[derive(Debug)]
#[non_exhaustive]
pub struct PythonPreparationReport {
    /// Immutable metadata capture used for every outcome.
    pub snapshot: CaptureToken,
    /// Explicitly selected fixed producer identity.
    pub producer: PythonProducer,
    /// Effective cumulative and per-source admission bounds.
    pub limits: PythonAdmissionLimits,
    /// Retained regular files considered, independently of report preview limits.
    pub files: u64,
    /// Files outside the Python producer population.
    pub inapplicable: u64,
    /// Applicable files with complete admitted payloads.
    pub prepared: u64,
    /// Applicable files with typed refusals.
    pub refused: u64,
    /// Bytes actually read, including verified-reader probes that were refused.
    pub bytes_read: u64,
    /// Cumulative admitted source, declaration storage, and relative-path bytes.
    pub admitted_bytes: usize,
    /// Cumulative admitted declaration witnesses.
    pub declarations: usize,
}

impl PreparedCapture {
    /// Prepare Python declaration facts with a caller-selected bounded source provider.
    ///
    /// Visits the full retained regular-file inventory in graph order, regardless of
    /// report selection or metric-cache hits. Each callback receives an owned typed
    /// outcome, including inapplicable and refused files. Admitted source and rows are
    /// bounded cumulatively by `limits`; outcome envelopes and caller-retained metadata
    /// are outside its byte accounting. Source, parser work, and output are held for one
    /// file at a time. The caller may keep admitted payloads or consume and release them.
    ///
    /// Reads use the existing before/after fingerprint and regular-file verification.
    /// No metric-store preparation, metric commit, index clone, language links, or graph
    /// sidecar write occurs. The capture remains immutable, and earlier outcomes keep
    /// their owned facts after this method or the capture is dropped.
    ///
    /// # Errors
    /// Stops immediately at the first callback error. Source, provider, and admission
    /// failures are typed per-file outcomes and do not suppress later files.
    pub fn prepare_python_graph<E>(
        &self,
        provider: &mut dyn PythonSourceProvider,
        limits: PythonAdmissionLimits,
        mut visitor: impl FnMut(PythonFileOutcome) -> Result<(), E>,
    ) -> Result<PythonPreparationReport, E> {
        let identity = provider.identity();
        self.prepare_python_graph_for(
            &self.graph_inventory(),
            provider,
            identity,
            limits,
            |_, outcome| visitor(outcome),
        )
    }

    pub(super) fn prepare_python_graph_for<E>(
        &self,
        inventory: &GraphInventory<'_>,
        provider: &mut dyn PythonSourceProvider,
        identity: PythonProducer,
        limits: PythonAdmissionLimits,
        mut visitor: impl FnMut(&InventoryEntry<'_>, PythonFileOutcome) -> Result<(), E>,
    ) -> Result<PythonPreparationReport, E> {
        let prepared = PythonPreparation::new(identity, limits);
        let mut usage = PythonUsage::default();
        let mut report = PythonPreparationReport {
            snapshot: *self.snapshot(),
            producer: identity,
            limits,
            files: 0,
            inapplicable: 0,
            prepared: 0,
            refused: 0,
            bytes_read: 0,
            admitted_bytes: 0,
            declarations: 0,
        };
        inventory.visit(|entry| {
            if entry.kind != EntryKind::File {
                return Ok(());
            }
            let index = entry.root.index();
            let candidate =
                index.graph_source_candidate(entry.id, entry.path).expect("captured regular file");
            let population = index.scope().population;
            let eligible = if population == crate::query::IgnoredEntries::Include {
                Some(true)
            } else {
                index
                    .ignored_classification_of(entry.path, entry.id)
                    .map(|ignored| population.admits(ignored))
            };
            let status = if candidate.classification.file_type.as_str() != "python"
                || eligible == Some(false)
            {
                report.inapplicable += 1;
                PythonFileStatus::Inapplicable
            } else {
                let (result, bytes_read) = if eligible.is_none() {
                    (Err(PythonGraphRefusal::PopulationUnknown), 0)
                } else if usage.files >= limits.retained_files {
                    (Err(PythonGraphRefusal::Admission(PythonRefusal::RetainedFiles)), 0)
                } else if provider.identity() != identity {
                    (Err(PythonGraphRefusal::Admission(PythonRefusal::Identity)), 0)
                } else {
                    let (result, bytes) = read_verified_source(
                        index.types(),
                        &candidate,
                        limits.source_bytes,
                        |source| {
                            let rows = provider
                                .declarations(
                                    PythonSource {
                                        snapshot: *self.snapshot(),
                                        root_key: &entry.root.key,
                                        path: entry.path,
                                        entry: entry.id,
                                        revision: candidate.revision,
                                        fingerprint: candidate.attrs.fingerprint(),
                                        bytes: source,
                                    },
                                    limits,
                                )
                                .map_err(|reason| match reason {
                                    PythonProviderRefusal::DeclarationLimit => {
                                        PythonGraphRefusal::Admission(PythonRefusal::Declarations)
                                    }
                                    reason => PythonGraphRefusal::Provider(reason),
                                })?;
                            if provider.identity() != identity {
                                return Err(PythonGraphRefusal::Admission(PythonRefusal::Identity));
                            }
                            PythonObservation::capture(prepared.clone(), &candidate, source, rows)
                                .map_err(PythonGraphRefusal::Admission)
                        },
                    );
                    let result = result
                        .map_err(|reason| match reason {
                            VerifiedSourceRefusal::ByteLimit => {
                                PythonGraphRefusal::Admission(PythonRefusal::SourceBytes)
                            }
                            VerifiedSourceRefusal::Allocation => {
                                PythonGraphRefusal::Admission(PythonRefusal::Allocation)
                            }
                            VerifiedSourceRefusal::Unavailable(reason) => {
                                PythonGraphRefusal::Source(reason)
                            }
                        })
                        .and_then(std::convert::identity);
                    (result, bytes)
                };
                report.bytes_read = report.bytes_read.saturating_add(bytes_read);
                let admitted = result.and_then(|observed| {
                    if !observed.validate_input(&candidate) {
                        return Err(PythonGraphRefusal::Admission(PythonRefusal::Input));
                    }
                    usage.admit(limits, &observed).map_err(PythonGraphRefusal::Admission)?;
                    Ok(observed)
                });
                match admitted {
                    Ok(observed) => {
                        report.prepared += 1;
                        PythonFileStatus::Prepared(PythonFileFacts { observed })
                    }
                    Err(reason) => {
                        report.refused += 1;
                        PythonFileStatus::Refused(reason)
                    }
                }
            };
            report.files += 1;
            let outcome = PythonFileOutcome {
                producer: identity,
                snapshot: *self.snapshot(),
                root_key: entry.root.key.clone(),
                report_position: entry.root.report_position,
                path: candidate.relative_path,
                entry: candidate.entry_id,
                revision: candidate.revision,
                fingerprint: candidate.attrs.fingerprint(),
                status,
            };
            visitor(&entry, outcome)
        })?;
        report.admitted_bytes = usage.bytes;
        report.declarations = usage.declarations;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::UNIX_EPOCH;

    use super::*;
    use crate::CachePolicy;
    use crate::content::{
        AnalysisRequest, AnalysisSet, AnalyzerId, AnalyzerVersion, OptionsFingerprint,
    };
    use crate::graph::PythonDeclarationKind;
    use crate::query::{
        Basis, Bound, Delivery, Query, Request, Roots, RootsRequest, Scope, Section, Selection,
        ViewSpec,
    };

    const SOURCE: &[u8] = b"def f(): pass\n";
    const PRODUCER: PythonProducer = PythonProducer::new(
        AnalyzerId("fixture-python-declarations"),
        AnalyzerVersion(1),
        OptionsFingerprint(0),
    );
    const LIMITS: PythonAdmissionLimits = PythonAdmissionLimits::new(4096, 16, 32_768, 8, 64);

    fn declaration() -> PythonDeclaration {
        PythonDeclaration::new(PythonDeclarationKind::Function, None, 0, 13, 4, 5, 8)
    }

    type ProviderCall = (CaptureToken, EntryId, u64, Fingerprint, Vec<u8>);

    struct Provider {
        identity: PythonProducer,
        reply: Result<Vec<PythonDeclaration>, PythonProviderRefusal>,
        calls: Vec<ProviderCall>,
        change_identity: bool,
    }

    impl Provider {
        fn new(rows: Vec<PythonDeclaration>) -> Self {
            Self { identity: PRODUCER, reply: Ok(rows), calls: Vec::new(), change_identity: false }
        }
    }

    impl PythonSourceProvider for Provider {
        fn identity(&self) -> PythonProducer {
            self.identity
        }

        fn declarations(
            &mut self,
            source: PythonSource<'_>,
            limits: PythonAdmissionLimits,
        ) -> Result<Vec<PythonDeclaration>, PythonProviderRefusal> {
            assert!(source.bytes.len() <= limits.source_bytes);
            self.calls.push((
                source.snapshot,
                source.entry,
                source.revision,
                source.fingerprint,
                source.bytes.to_vec(),
            ));
            if self.change_identity {
                self.identity.options = OptionsFingerprint(1);
            }
            self.reply.clone()
        }
    }

    fn prepare(root: &Path, profile: AnalysisSet, scope: Scope) -> PreparedCapture {
        let ignored = scope.population;
        let request = RootsRequest::new(
            Roots::resolve(&[root]).expect("root"),
            Request::new(
                Basis::new(root.to_path_buf(), scope, profile),
                Query {
                    views: vec![ViewSpec::Files],
                    selection: Selection {
                        ignored,
                        limit: Some(Bound::Limit(1)),
                        ..Selection::default()
                    },
                    ..Query::default()
                },
                UNIX_EPOCH,
            ),
        );
        let mut capture = crate::prepare_capture(
            &request,
            &Delivery { accept_partial: true, ..Delivery::new(CachePolicy::Off, None) },
        )
        .expect("capture");
        capture.take_pending_save().join().expect("no saves");
        capture
    }

    fn outcomes(
        capture: &PreparedCapture,
        provider: &mut Provider,
        limits: PythonAdmissionLimits,
    ) -> (PythonPreparationReport, Vec<PythonFileOutcome>) {
        let mut files = Vec::new();
        let report = capture
            .prepare_python_graph(provider, limits, |outcome| {
                files.push(outcome);
                Ok::<_, ()>(())
            })
            .expect("outcome visitor");
        (report, files)
    }

    #[test]
    fn explicit_preparation_reads_original_bytes_on_metric_hits_and_preserves_metric_answers() {
        let source = b"\xef\xbb\xbfdef f(): pass\r\n";
        let temp = tempfile::tempdir().expect("fixture");
        fs::write(temp.path().join("source.py"), source).expect("Python source");
        fs::write(temp.path().join("notes.txt"), b"notes\n").expect("inapplicable source");
        let capture = prepare(temp.path(), AnalysisSet::LINES_ONLY, Scope::default());
        let index = capture.indexes().next().expect("index");
        assert!(
            index
                .pending_analysis_candidates(AnalysisRequest {
                    profile: AnalysisSet::LINES_ONLY,
                    workers: 1
                })
                .is_empty(),
            "all metric work already has reusable outcomes"
        );
        let before = index
            .content()
            .expect("metric store")
            .file(Path::new("source.py"))
            .expect("metric result")
            .clone();
        let before_report = capture.report().expect("metric report");
        let mut provider = Provider::new(vec![PythonDeclaration::new(
            PythonDeclarationKind::Function,
            None,
            3,
            16,
            7,
            8,
            11,
        )]);
        let (report, mut files) = outcomes(&capture, &mut provider, LIMITS);
        assert_eq!(
            (report.files, report.prepared, report.inapplicable, report.refused),
            (2, 1, 1, 0)
        );
        assert_eq!(report.bytes_read, source.len() as u64);
        assert_eq!(provider.calls.len(), 1, "metric readiness does not suppress graph work");
        let source_outcome = files.remove(
            files
                .iter()
                .position(|file| file.path == Path::new("source.py"))
                .expect("source outcome"),
        );
        assert_eq!(source_outcome.snapshot, *capture.snapshot());
        assert_eq!(source_outcome.producer, PRODUCER);
        assert_eq!(report.limits, LIMITS);
        assert_eq!(source_outcome.key(), "f:r0:u:736f757263652e7079");
        let call = &provider.calls[0];
        assert_eq!(
            (call.0, call.1, call.2, call.3),
            (
                source_outcome.snapshot,
                source_outcome.entry,
                source_outcome.revision,
                source_outcome.fingerprint
            )
        );
        assert_eq!(call.4.as_slice(), source);
        assert!(matches!(files[0].status, PythonFileStatus::Inapplicable));
        assert_eq!(
            index.content().expect("same metric store").file(Path::new("source.py")),
            Some(&before)
        );
        let after_report = capture.report().expect("metric report after graph work");
        let (
            Section::Files { rows: before, total: before_total, .. },
            Section::Files { rows: after, total: after_total, .. },
        ) = (&before_report.sections[0], &after_report.sections[0])
        else {
            panic!("file reports")
        };
        assert_eq!(before_total, after_total);
        assert_eq!(format!("{before:?}"), format!("{after:?}"));
        let PythonFileStatus::Prepared(facts) = source_outcome.status else {
            panic!("admitted facts")
        };
        drop(capture);
        fs::remove_file(temp.path().join("source.py")).expect("remove live source");
        assert_eq!(facts.source(), source, "owned facts outlive capture and live source");
        assert_eq!(facts.declarations().len(), 1);
        assert_eq!(&facts.source()[7..8], b"f");
    }

    #[test]
    #[ignore = "requires explicitly selected CPython 3.12.13 and the pinned native declaration worker"]
    fn compiled_provider_qualifies_the_same_verified_bytes_before_graph_emission() {
        use crate::graph::{PythonCompilerDeclarationWorker, PythonDeclarationWorker};

        let runtime = std::env::var_os("FDU_QA_CPYTHON312").expect("select the pinned compiler");
        let declarations = std::env::var_os("FDU_QA_PYTHON_DECLARATIONS")
            .expect("select the pinned declaration worker");
        let declarations = Path::new(&declarations);
        let mut provider = PythonCompilerDeclarationWorker::new(declarations, Path::new(&runtime))
            .expect("select both absolute executable paths");
        let ordinary = PythonDeclarationWorker::new(declarations).expect("select Ruff worker");
        let identity = provider.identity();
        assert_ne!(identity, ordinary.identity());

        let dir = tempfile::tempdir().expect("fixture");
        let valid = b"\xef\xbb\xbfdef visible(): pass\r\n";
        let refused = b"def must_not_publish(): pass\nreturn\n";
        let zero = b"# No declarations.\n";
        let latin1 = b"#coding:latin1\r\n\r\n\r\n\r\n";
        for (path, bytes) in [
            ("a-encoding.py", latin1.as_slice()),
            ("a-refused.py", refused.as_slice()),
            ("b-valid.py", valid.as_slice()),
            ("c-zero.py", zero.as_slice()),
            ("d-nul.py", b"def ignored(): pass\0\n"),
            ("e-other.txt", b"ordinary text\n"),
        ] {
            fs::write(dir.path().join(path), bytes).expect("write original fixture");
        }
        let capture = prepare(dir.path(), AnalysisSet::LINES_ONLY, Scope::default());
        let before = capture.report().expect("metric report before graph preparation");
        let mut statuses = std::collections::BTreeMap::new();
        let report = capture
            .prepare_python_graph(&mut provider, LIMITS, |outcome| {
                assert_eq!(outcome.producer, identity);
                assert_eq!(outcome.snapshot, *capture.snapshot());
                statuses.insert(outcome.path, outcome.status);
                Ok::<_, ()>(())
            })
            .expect("complete file outcomes");
        assert_eq!(
            (
                report.files,
                report.prepared,
                report.refused,
                report.inapplicable,
                report.declarations
            ),
            (6, 2, 3, 1, 1),
        );
        assert_eq!(report.producer, identity);
        assert!(matches!(
            statuses.get(Path::new("a-encoding.py")),
            Some(PythonFileStatus::Refused(PythonGraphRefusal::Provider(
                PythonProviderRefusal::UnsupportedEncoding
            )))
        ));
        assert!(matches!(
            statuses.get(Path::new("a-refused.py")),
            Some(PythonFileStatus::Refused(PythonGraphRefusal::Provider(
                PythonProviderRefusal::Unsupported
            )))
        ));
        let Some(PythonFileStatus::Prepared(facts)) = statuses.get(Path::new("b-valid.py")) else {
            panic!("a valid file after a refusal still prepares facts");
        };
        assert_eq!(facts.source(), valid);
        assert_eq!(
            facts.declarations(),
            &[PythonDeclaration::new(PythonDeclarationKind::Function, None, 3, 22, 7, 14, 17)]
        );
        let Some(PythonFileStatus::Prepared(facts)) = statuses.get(Path::new("c-zero.py")) else {
            panic!("compiler admission preserves an accepted zero-declaration file");
        };
        assert_eq!(facts.source(), zero);
        assert_eq!(facts.declarations(), []);
        assert!(matches!(
            statuses.get(Path::new("d-nul.py")),
            Some(PythonFileStatus::Refused(PythonGraphRefusal::Source(_)))
        ));
        assert!(matches!(
            statuses.get(Path::new("e-other.txt")),
            Some(PythonFileStatus::Inapplicable)
        ));
        assert_composite_graph_encodings(&capture, &mut provider);
        let after = capture.report().expect("metric report after graph preparation");
        assert_eq!(format!("{:?}", before.sections), format!("{:?}", after.sections));
    }

    #[test]
    fn failed_compiler_prevents_declaration_dispatch() {
        use crate::graph::PythonCompilerDeclarationWorker;

        let directory = tempfile::tempdir().expect("fixture");
        fs::write(directory.path().join("valid.py"), b"def valid(): pass\n")
            .expect("write valid fixture");
        // The test executable exits on CPython's flags before sending a worker hello.
        let incompatible = std::env::current_exe().expect("absolute test executable");
        let mut provider = PythonCompilerDeclarationWorker::new(&incompatible, &incompatible)
            .expect("resolve paths without launching workers");
        let capture = prepare(directory.path(), AnalysisSet::LINES_ONLY, Scope::default());
        let report = capture
            .prepare_python_graph(&mut provider, LIMITS, |outcome| {
                assert_eq!(outcome.path, Path::new("valid.py"));
                assert!(matches!(
                    outcome.status,
                    PythonFileStatus::Refused(PythonGraphRefusal::Provider(
                        PythonProviderRefusal::Failed
                    ))
                ));
                Ok::<_, ()>(())
            })
            .expect("report the operational refusal");
        assert_eq!((report.prepared, report.refused, report.declarations), (0, 1, 0));
    }

    fn assert_composite_graph_encodings(
        capture: &PreparedCapture,
        provider: &mut dyn PythonSourceProvider,
    ) {
        use crate::graph::GraphEncoding;
        use serde_json::Value;

        let export = |provider: &mut dyn PythonSourceProvider, encoding| {
            let mut output = Vec::new();
            let (status, report) = capture
                .write_python_graph_with_status(provider, LIMITS, encoding, &mut output)
                .expect("write the full graph with typed file outcomes");
            assert_eq!((report.prepared, report.refused, report.declarations), (2, 3, 1));
            assert!(!status.units_complete);
            output
        };
        let document: Value = serde_json::from_slice(&export(provider, GraphEncoding::Document))
            .expect("graph document");
        let lines = export(provider, GraphEncoding::JsonLines);
        let records: Vec<Value> = lines
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).expect("graph stream record"))
            .collect();
        let header = records.first().expect("graph stream header");
        assert_eq!(header["schema"], "fdu.graph/1");
        assert_eq!(document["schema"], header["schema"]);
        for key in ["snapshot", "producers"] {
            assert_eq!(document["inventory"][key], header["inventory"][key]);
        }
        let nodes = document["nodes"].as_array().expect("graph document nodes");
        let streamed_nodes: Vec<_> = records
            .iter()
            .filter(|record| record["record"] == "node")
            .map(|record| record["node"].clone())
            .collect();
        assert_eq!(nodes, &streamed_nodes);
        let encoded_file = nodes
            .iter()
            .find(|node| node["path"] == "a-encoding.py")
            .expect("retain the original encoded file in the graph inventory");
        let encoding_coverage = &encoded_file["coverage"][0];
        assert_eq!(encoding_coverage["outcome"], "unsupported");
        assert_eq!(encoding_coverage["stage"], "source");
        assert_eq!(encoding_coverage["reason"], "unsupported_encoding");
        let entities: Vec<_> = nodes.iter().filter(|node| node["kind"] == "entity").collect();
        let [visible] = entities.as_slice() else {
            panic!("only the compiler-admitted function supplies an entity");
        };
        assert_eq!(visible["name"], "visible");
        assert_eq!(visible["name_start"], 7);
        assert_eq!(visible["name_end"], 14);
        assert_eq!(visible["producer"], provider.identity().analyzer.0);
        assert_eq!(document["summary"], records.last().expect("terminal summary")["summary"]);
    }

    #[test]
    fn metadata_only_capture_prepares_python_without_creating_a_metric_store() {
        let temp = tempfile::tempdir().expect("fixture");
        fs::write(temp.path().join("source.py"), SOURCE).expect("source");
        let capture = prepare(temp.path(), AnalysisSet::NONE, Scope::default());
        let mut provider = Provider::new(vec![declaration()]);
        let (report, files) = outcomes(&capture, &mut provider, LIMITS);
        assert_eq!(report.prepared, 1);
        assert!(matches!(files[0].status, PythonFileStatus::Prepared(_)));
        assert!(capture.indexes().next().expect("index").content().is_none());
        assert_eq!(capture.request().request().basis.content, AnalysisSet::NONE);
    }

    #[test]
    fn every_admission_bound_refuses_the_whole_payload_without_mutating_the_capture() {
        let temp = tempfile::tempdir().expect("fixture");
        fs::write(temp.path().join("source.py"), SOURCE).expect("source");
        let capture = prepare(temp.path(), AnalysisSet::NONE, Scope::default());
        for (limits, expected, parser_calls) in [
            (
                PythonAdmissionLimits { source_bytes: SOURCE.len() - 1, ..LIMITS },
                PythonRefusal::SourceBytes,
                0,
            ),
            (PythonAdmissionLimits { declarations: 0, ..LIMITS }, PythonRefusal::Declarations, 1),
            (
                PythonAdmissionLimits { retained_files: 0, ..LIMITS },
                PythonRefusal::RetainedFiles,
                0,
            ),
            (
                PythonAdmissionLimits { retained_bytes: 0, ..LIMITS },
                PythonRefusal::RetainedBytes,
                1,
            ),
            (
                PythonAdmissionLimits { retained_declarations: 0, ..LIMITS },
                PythonRefusal::RetainedDeclarations,
                1,
            ),
        ] {
            let mut provider = Provider::new(vec![declaration()]);
            let (report, files) = outcomes(&capture, &mut provider, limits);
            assert!(
                matches!(files[0].status, PythonFileStatus::Refused(PythonGraphRefusal::Admission(reason)) if reason == expected)
            );
            assert_eq!(provider.calls.len(), parser_calls);
            assert_eq!(
                (report.prepared, report.refused, report.admitted_bytes, report.declarations),
                (0, 1, 0, 0)
            );
            assert_eq!(files[0].snapshot, *capture.snapshot());
        }
        assert!(capture.indexes().next().expect("index").content().is_none());
    }

    #[test]
    fn cumulative_bounds_and_callback_errors_stop_future_source_work() {
        let temp = tempfile::tempdir().expect("fixture");
        for name in ["a.py", "b.py", "c.py"] {
            fs::write(temp.path().join(name), SOURCE).expect("source");
        }
        let capture = prepare(temp.path(), AnalysisSet::NONE, Scope::default());
        let mut provider = Provider::new(vec![declaration()]);
        let (report, files) = outcomes(
            &capture,
            &mut provider,
            PythonAdmissionLimits { retained_files: 1, ..LIMITS },
        );
        assert_eq!((report.prepared, report.refused), (1, 2));
        assert_eq!(provider.calls.len(), 1, "exhausted file admission skips later source reads");
        assert_eq!(
            files.iter().map(|file| file.path.as_path()).collect::<Vec<_>>(),
            [Path::new("a.py"), Path::new("b.py"), Path::new("c.py")]
        );
        let mut provider = Provider::new(vec![declaration()]);
        let failure =
            capture.prepare_python_graph(&mut provider, LIMITS, |_| Err("visitor failed"));
        assert_eq!(failure.expect_err("first callback error"), "visitor failed");
        assert_eq!(provider.calls.len(), 1);
    }

    #[test]
    fn provider_identity_invalid_witnesses_and_unsupported_dialects_are_typed_refusals() {
        let temp = tempfile::tempdir().expect("fixture");
        fs::write(temp.path().join("source.py"), SOURCE).expect("source");
        let capture = prepare(temp.path(), AnalysisSet::NONE, Scope::default());
        let mut invalid = declaration();
        invalid.name_end = 100;
        let mut provider = Provider::new(vec![invalid]);
        let (_, files) = outcomes(&capture, &mut provider, LIMITS);
        assert!(matches!(
            files[0].status,
            PythonFileStatus::Refused(PythonGraphRefusal::Admission(
                PythonRefusal::InvalidDeclaration
            ))
        ));
        let mut provider = Provider::new(vec![declaration()]);
        provider.change_identity = true;
        let (_, files) = outcomes(&capture, &mut provider, LIMITS);
        assert!(matches!(
            files[0].status,
            PythonFileStatus::Refused(PythonGraphRefusal::Admission(PythonRefusal::Identity))
        ));
        for (reason, expected) in [
            (
                PythonProviderRefusal::Unsupported,
                PythonGraphRefusal::Provider(PythonProviderRefusal::Unsupported),
            ),
            (
                PythonProviderRefusal::UnsupportedEncoding,
                PythonGraphRefusal::Provider(PythonProviderRefusal::UnsupportedEncoding),
            ),
            (
                PythonProviderRefusal::DeclarationLimit,
                PythonGraphRefusal::Admission(PythonRefusal::Declarations),
            ),
            (
                PythonProviderRefusal::Failed,
                PythonGraphRefusal::Provider(PythonProviderRefusal::Failed),
            ),
        ] {
            let mut provider = Provider::new(Vec::new());
            provider.reply = Err(reason);
            let (report, files) = outcomes(&capture, &mut provider, LIMITS);
            assert_eq!(
                (report.prepared, report.refused, report.inapplicable, report.declarations),
                (0, 1, 0, 0)
            );
            assert!(
                matches!(files[0].status, PythonFileStatus::Refused(value) if value == expected)
            );
        }
    }

    #[test]
    fn unsuitable_or_replaced_sources_never_reach_the_provider() {
        for (source, expected) in [
            (b"\xff".as_slice(), CoverageReason::InvalidUtf8),
            (b"\xff\xfea\0".as_slice(), CoverageReason::UnsupportedEncoding),
            (b"a\0b".as_slice(), CoverageReason::Binary),
        ] {
            let temp = tempfile::tempdir().expect("fixture");
            fs::write(temp.path().join("source.py"), source).expect("source");
            let capture = prepare(temp.path(), AnalysisSet::NONE, Scope::default());
            let mut provider = Provider::new(Vec::new());
            let (_, files) = outcomes(&capture, &mut provider, LIMITS);
            assert!(
                matches!(files[0].status, PythonFileStatus::Refused(PythonGraphRefusal::Source(reason)) if reason == expected)
            );
            assert_eq!(provider.calls.as_slice(), &[] as &[ProviderCall]);
        }
        let temp = tempfile::tempdir().expect("fixture");
        fs::write(temp.path().join("source.py"), SOURCE).expect("source");
        let capture = prepare(temp.path(), AnalysisSet::NONE, Scope::default());
        fs::write(temp.path().join("source.py"), b"different bytes and size")
            .expect("replace source");
        let mut provider = Provider::new(Vec::new());
        let (_, files) = outcomes(&capture, &mut provider, LIMITS);
        assert!(matches!(
            files[0].status,
            PythonFileStatus::Refused(PythonGraphRefusal::Source(
                CoverageReason::ChangedDuringRead
            ))
        ));
        assert_eq!(provider.calls.as_slice(), &[] as &[ProviderCall]);
    }

    #[test]
    fn unknown_narrowed_population_is_refused_before_reading_python_content() {
        let temp = tempfile::tempdir().expect("fixture");
        fs::write(temp.path().join("source.py"), SOURCE).expect("source");
        fs::write(temp.path().join(".gitignore"), b"*.py\n").expect("control");
        let scope = Scope {
            population: crate::query::IgnoredEntries::Exclude,
            control_limits: crate::control::ControlLimits { budget: Some(0), ..Default::default() },
            ..Scope::default()
        };
        let capture = prepare(temp.path(), AnalysisSet::NONE, scope);
        let mut provider = Provider::new(vec![declaration()]);
        let (report, files) = outcomes(&capture, &mut provider, LIMITS);
        let python = files
            .iter()
            .find(|file| file.path == Path::new("source.py"))
            .expect("retained unknown source");
        assert!(matches!(
            python.status,
            PythonFileStatus::Refused(PythonGraphRefusal::PopulationUnknown)
        ));
        assert_eq!(report.bytes_read, 0);
        assert_eq!(provider.calls.as_slice(), &[] as &[ProviderCall]);
    }
}
