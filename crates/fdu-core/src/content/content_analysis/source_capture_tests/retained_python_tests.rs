//! Real Index controls for the private producer slot; these fixture rows are not
//! parser-accuracy evidence. The separate native-worker control exercises that handoff.

use crate::content::content_python_declarations::{
    ClassBaseBinding, PythonAdmissionLimits, PythonCapture, PythonClassBase, PythonClassFacts,
    PythonDeclaration, PythonDeclarationKind, PythonImportFacts, PythonObservation,
    PythonPreparation, PythonProducer, PythonRefusal,
};
use crate::content::{AnalysisApplyOutcome, AnalyzerId, AnalyzerVersion, OptionsFingerprint};

use super::*;
use std::path::PathBuf;

pub(super) const PRODUCER: PythonProducer = PythonProducer {
    analyzer: AnalyzerId("ruff-python-parser-0.0.23/py312/declarations"),
    version: AnalyzerVersion(1),
    options: OptionsFingerprint(0),
};

pub(super) const LIMITS: PythonAdmissionLimits = PythonAdmissionLimits {
    source_bytes: 2 * 1024 * 1024,
    declarations: 32_768,
    retained_bytes: 4 * 1024 * 1024,
    retained_files: 8,
    retained_declarations: 65_536,
};

fn row() -> PythonDeclaration {
    PythonDeclaration {
        kind: PythonDeclarationKind::Function,
        owner: None,
        start: 0,
        end: 13,
        name_start: 4,
        name_end: 5,
        header_end: 8,
    }
}

#[derive(Clone)]
pub(super) struct CapturedPython {
    pub metrics: AnalysisObservation,
    pub producer: PythonCapture,
}

impl CapturedPython {
    pub(super) fn apply(self, index: &mut Index) -> AnalysisApplyOutcome {
        index.apply_python_analysis(self.metrics, self.producer)
    }
}

fn observe(fixture: &Fixture, prepared: &PythonPreparation) -> (CapturedPython, u64) {
    let mut staged = None;
    let (analysis, bytes) = analyze_open_file::<true, _>(
        fixture.index.types(),
        &fixture.candidate,
        REQUEST,
        AnalysisLimits::default(),
        SourceCapture {
            limit: LIMITS.source_bytes,
            cancelled: None,
            parse: |bytes: &[u8]| {
                PythonObservation::capture(prepared.clone(), &fixture.candidate, bytes, vec![row()])
            },
            staged: &mut staged,
        },
    );
    let python = staged.expect("verified callback ran").expect("source capture fits");
    (
        CapturedPython {
            metrics: AnalysisObservation {
                candidate: fixture.candidate.clone(),
                profile: REQUEST.profile,
                provenance: ContentProvenance::for_request(
                    REQUEST,
                    fixture.index.types().fingerprint(),
                ),
                analysis,
            },
            producer: python,
        },
        bytes,
    )
}

fn retained<'a>(fixture: &'a Fixture, prepared: &PythonPreparation) -> &'a PythonObservation {
    fixture
        .index
        .content()
        .expect("content")
        .python_file(&fixture.candidate.relative_path, prepared)
        .expect("retained declarations")
}

#[test]
fn retained_python_uses_verified_read_and_preserves_metrics() {
    let source = b"def f(): pass\n";
    let mut fixture = Fixture::new(source);
    assert!(!fixture.index.content().expect("content").has_python_store());
    let (ordinary, ordinary_bytes) = read_candidate(
        fixture.index.types(),
        &fixture.candidate,
        REQUEST,
        AnalysisLimits::default(),
    );
    let prepared = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    let (observation, read) = observe(&fixture, &prepared);
    assert_eq!(observation.metrics.analysis, ordinary);
    assert_eq!(read, ordinary_bytes, "source capture shares the metrics read");
    assert_eq!(observation.apply(&mut fixture.index), AnalysisApplyOutcome::Applied);
    assert_eq!(retained(&fixture, &prepared).source(), source);
    assert_eq!(retained(&fixture, &prepared).declarations(), &[row()]);
    assert_eq!(
        fixture.index.content().expect("prepared content").file(&fixture.candidate.relative_path),
        Some(&ordinary)
    );
    let clone = fixture.index.clone();
    assert!(
        std::ptr::eq(
            clone
                .content()
                .expect("prepared content")
                .python_file(&fixture.candidate.relative_path, &prepared)
                .expect("admitted declarations")
                .source(),
            retained(&fixture, &prepared).source(),
        ),
        "cloning the Index shares immutable payload bytes"
    );

    let (ordinary_observation, _) = observe(&fixture, &prepared);
    assert_eq!(
        fixture.index.apply_analysis(ordinary_observation.metrics),
        AnalysisApplyOutcome::Applied
    );
    assert!(
        fixture
            .index
            .content()
            .expect("prepared content")
            .python_file(&fixture.candidate.relative_path, &prepared)
            .is_err(),
        "a metrics-only replacement cannot keep a witness for unbound bytes"
    );
}

#[test]
fn retained_python_refuses_caps_without_losing_metrics_or_publishing_a_prefix() {
    for (limits, reason) in [
        (PythonAdmissionLimits { source_bytes: 13, ..LIMITS }, PythonRefusal::SourceBytes),
        (PythonAdmissionLimits { declarations: 0, ..LIMITS }, PythonRefusal::Declarations),
        (PythonAdmissionLimits { retained_bytes: 0, ..LIMITS }, PythonRefusal::RetainedBytes),
        (PythonAdmissionLimits { retained_files: 0, ..LIMITS }, PythonRefusal::RetainedFiles),
        (
            PythonAdmissionLimits { retained_declarations: 0, ..LIMITS },
            PythonRefusal::RetainedDeclarations,
        ),
    ] {
        let mut fixture = Fixture::new(b"def f(): pass\n");
        let prepared = fixture.index.prepare_python_declarations(PRODUCER, limits);
        let (observation, _) = observe(&fixture, &prepared);
        let metrics = observation.metrics.analysis.clone();
        assert_eq!(
            observation.apply(&mut fixture.index),
            AnalysisApplyOutcome::AppliedWithoutDeclarations(reason)
        );
        let content = fixture.index.content().expect("prepared content");
        assert_eq!(content.file(&fixture.candidate.relative_path), Some(&metrics));
        assert!(content.python_file(&fixture.candidate.relative_path, &prepared).is_err());
    }
}

#[test]
fn retained_python_old_revision_cannot_replace_current_or_renamed_facts() {
    let mut fixture = Fixture::new(b"def f(): pass\n");
    let prepared = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    let (old, _) = observe(&fixture, &prepared);
    assert_eq!(old.clone().apply(&mut fixture.index), AnalysisApplyOutcome::Applied);
    let mut attrs = fixture.candidate.attrs;
    attrs.allocated += 1;
    fixture
        .index
        .apply(&Observation::new(vec![Op::Upsert {
            path: fixture.candidate.relative_path.clone(),
            kind: crate::EntryKind::File,
            attrs,
        }]))
        .expect("fixture mutation succeeds");
    assert!(
        fixture
            .index
            .content()
            .expect("prepared content")
            .python_file(&fixture.candidate.relative_path, &prepared)
            .is_err()
    );
    let current =
        fixture.index.analysis_candidates(REQUEST.profile).pop().expect("indexed source candidate");
    assert_eq!(current.entry_id, old.metrics.candidate.entry_id);
    assert_eq!(current.attrs.fingerprint(), old.metrics.candidate.attrs.fingerprint());
    assert_ne!(current.revision, old.metrics.candidate.revision);
    fixture.candidate = current;
    let (fresh, _) = observe(&fixture, &prepared);
    assert_eq!(fresh.clone().apply(&mut fixture.index), AnalysisApplyOutcome::Applied);
    assert_eq!(old.apply(&mut fixture.index), AnalysisApplyOutcome::Stale);
    assert_eq!(retained(&fixture, &prepared).declarations(), &[row()]);

    let renamed = PathBuf::from("renamed.py");
    fs::rename(
        &fixture.candidate.absolute_path,
        fixture.candidate.absolute_path.with_file_name(&renamed),
    )
    .expect("fixture mutation succeeds");
    let path = fixture.candidate.absolute_path.with_file_name(&renamed);
    let attrs =
        crate::scan::attrs_from(&path, &fs::metadata(&path).expect("renamed file metadata"))
            .expect("fixture mutation succeeds");
    fixture
        .index
        .apply(&Observation::new(vec![
            Op::Remove { path: fixture.candidate.relative_path.clone() },
            Op::Upsert { path: renamed, kind: crate::EntryKind::File, attrs },
        ]))
        .expect("fixture mutation succeeds");
    fixture.candidate =
        fixture.index.analysis_candidates(REQUEST.profile).pop().expect("indexed source candidate");
    assert_ne!(fixture.candidate.entry_id, fresh.metrics.candidate.entry_id);
    let (renamed, _) = observe(&fixture, &prepared);
    assert_eq!(renamed.apply(&mut fixture.index), AnalysisApplyOutcome::Applied);
    assert_eq!(fresh.apply(&mut fixture.index), AnalysisApplyOutcome::Stale);
    assert_eq!(retained(&fixture, &prepared).declarations(), &[row()]);
}

#[test]
fn retained_python_preparation_and_input_are_not_interchangeable() {
    let mut fixture = Fixture::new(b"def f(): pass\n");
    let first = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    let (old, _) = observe(&fixture, &first);
    let second = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    assert_eq!(
        old.apply(&mut fixture.index),
        AnalysisApplyOutcome::AppliedWithoutDeclarations(PythonRefusal::Identity)
    );
    let (mut forged, _) = observe(&fixture, &second);
    forged.producer = observe(&Fixture::new(b"def g(): pass\n"), &second).0.producer;
    assert_eq!(
        forged.apply(&mut fixture.index),
        AnalysisApplyOutcome::AppliedWithoutDeclarations(PythonRefusal::Input)
    );

    let (old, _) = observe(&fixture, &second);
    fixture
        .index
        .prepare_content_analysis(AnalysisRequest { profile: AnalysisSet::LINES_ONLY, workers: 1 });
    assert_eq!(old.apply(&mut fixture.index), AnalysisApplyOutcome::Stale);
    assert!(!fixture.index.content().expect("prepared content").has_python_store());
    crate::content::analyze_index(
        &mut fixture.index,
        AnalysisRequest { profile: AnalysisSet::LINES_ONLY, workers: 1 },
    );
    let content = fixture.index.content().expect("prepared content");
    let metrics = content.file(&fixture.candidate.relative_path).expect("committed metrics");
    assert!(metrics.code.is_none() && metrics.words.is_none());
    assert!(!content.has_python_store(), "ordinary line analysis does not prepare a producer");
}

#[test]
fn retained_python_refuses_a_non_python_classification() {
    let mut fixture = Fixture::new(b"def f(): pass\n");
    let renamed = PathBuf::from("source.txt");
    let path = fixture.candidate.absolute_path.with_file_name(&renamed);
    fs::rename(&fixture.candidate.absolute_path, &path).expect("fixture mutation succeeds");
    let attrs =
        crate::scan::attrs_from(&path, &fs::metadata(&path).expect("renamed file metadata"))
            .expect("fixture mutation succeeds");
    fixture
        .index
        .apply(&Observation::new(vec![
            Op::Remove { path: fixture.candidate.relative_path.clone() },
            Op::Upsert { path: renamed, kind: crate::EntryKind::File, attrs },
        ]))
        .expect("fixture mutation succeeds");
    fixture.candidate =
        fixture.index.analysis_candidates(REQUEST.profile).pop().expect("indexed source candidate");
    let prepared = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    let (observation, _) = observe(&fixture, &prepared);
    assert_eq!(
        observation.apply(&mut fixture.index),
        AnalysisApplyOutcome::AppliedWithoutDeclarations(PythonRefusal::Input)
    );
    assert!(
        fixture
            .index
            .content()
            .expect("prepared content")
            .python_file(&fixture.candidate.relative_path, &prepared)
            .is_err()
    );
}

#[test]
fn retained_python_aggregate_caps_reclaim_replaced_and_removed_records() {
    for (limits, refused) in [
        (PythonAdmissionLimits { retained_files: 1, ..LIMITS }, PythonRefusal::RetainedFiles),
        (
            PythonAdmissionLimits { retained_declarations: 1, ..LIMITS },
            PythonRefusal::RetainedDeclarations,
        ),
        (
            PythonAdmissionLimits {
                retained_bytes: 14
                    + std::mem::size_of::<PythonDeclaration>()
                    + 2 * "source.py".len(),
                ..LIMITS
            },
            PythonRefusal::RetainedBytes,
        ),
    ] {
        let mut fixture = Fixture::new(b"def f(): pass\n");
        let prepared = fixture.index.prepare_python_declarations(PRODUCER, limits);
        let first = fixture.candidate.clone();
        for _ in 0..2 {
            let (observation, _) = observe(&fixture, &prepared);
            assert_eq!(
                observation.apply(&mut fixture.index),
                AnalysisApplyOutcome::Applied,
                "replacing a file does not accumulate its previous retention charge"
            );
        }
        let second = fixture.candidate.absolute_path.with_file_name("second.py");
        crate::snapshot::write_atomically(&second, b"def g(): pass\n")
            .expect("fixture mutation succeeds");
        let attrs =
            crate::scan::attrs_from(&second, &fs::metadata(&second).expect("second file metadata"))
                .expect("fixture mutation succeeds");
        fixture
            .index
            .apply(&Observation::new(vec![Op::Upsert {
                path: PathBuf::from("second.py"),
                kind: crate::EntryKind::File,
                attrs,
            }]))
            .expect("fixture mutation succeeds");
        fixture.candidate = fixture
            .index
            .analysis_candidates(REQUEST.profile)
            .into_iter()
            .find(|candidate| candidate.relative_path == Path::new("second.py"))
            .expect("fixture mutation succeeds");
        let (observation, _) = observe(&fixture, &prepared);
        assert_eq!(
            observation.apply(&mut fixture.index),
            AnalysisApplyOutcome::AppliedWithoutDeclarations(refused)
        );
        assert_eq!(
            fixture
                .index
                .content()
                .expect("prepared content")
                .python_file(&first.relative_path, &prepared)
                .expect("admitted declarations")
                .source(),
            b"def f(): pass\n"
        );
        fixture
            .index
            .apply(&Observation::new(vec![Op::Remove { path: first.relative_path }]))
            .expect("fixture mutation succeeds");
        let (observation, _) = observe(&fixture, &prepared);
        assert_eq!(
            observation.apply(&mut fixture.index),
            AnalysisApplyOutcome::Applied,
            "removing a file frees its complete retention charge"
        );
        assert_eq!(retained(&fixture, &prepared).source(), b"def g(): pass\n");
    }
}

#[test]
fn retained_python_duplicate_and_foreign_owners_are_refused_as_whole_payloads() {
    let mut fixture = Fixture::new(b"def f(): pass\n");
    let prepared = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    let mut foreign = row();
    foreign.owner = Some(1);
    for rows in [vec![row(), row()], vec![foreign]] {
        let (seed, _) = observe(&fixture, &prepared);
        assert_eq!(seed.apply(&mut fixture.index), AnalysisApplyOutcome::Applied);
        let mut staged = None;
        let (analysis, _) = analyze_open_file::<true, _>(
            fixture.index.types(),
            &fixture.candidate,
            REQUEST,
            AnalysisLimits::default(),
            SourceCapture {
                limit: LIMITS.source_bytes,
                cancelled: None,
                parse: |bytes: &[u8]| {
                    PythonObservation::capture(
                        prepared.clone(),
                        &fixture.candidate,
                        bytes,
                        rows.clone(),
                    )
                },
                staged: &mut staged,
            },
        );
        let python = staged.expect("verified callback ran").expect("capture fits");
        assert_eq!(python, Err(PythonRefusal::InvalidDeclaration));
        let observation = CapturedPython {
            metrics: AnalysisObservation {
                candidate: fixture.candidate.clone(),
                profile: REQUEST.profile,
                provenance: ContentProvenance::for_request(
                    REQUEST,
                    fixture.index.types().fingerprint(),
                ),
                analysis,
            },
            producer: python,
        };
        assert_eq!(
            observation.apply(&mut fixture.index),
            AnalysisApplyOutcome::AppliedWithoutDeclarations(PythonRefusal::InvalidDeclaration)
        );
        assert!(
            fixture
                .index
                .content()
                .expect("prepared content")
                .python_file(&fixture.candidate.relative_path, &prepared)
                .is_err()
        );
    }
}

#[test]
fn retained_python_declarations_require_the_nearest_lexical_owner() {
    let source =
        b"class Outer:\n    class Inner:\n        def f(): pass\n    def sibling(): pass\ndef detached(): pass\n";
    let mut fixture = Fixture::new(source);
    let prepared = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    let rows = vec![
        PythonDeclaration::new(PythonDeclarationKind::Class, None, 0, 75, 6, 11, 12),
        PythonDeclaration::new(PythonDeclarationKind::Class, Some(0), 17, 51, 23, 28, 29),
        PythonDeclaration::new(PythonDeclarationKind::Function, Some(17), 38, 51, 42, 43, 46),
        PythonDeclaration::new(PythonDeclarationKind::Function, Some(0), 56, 75, 60, 67, 70),
        PythonDeclaration::new(PythonDeclarationKind::Function, None, 76, 96, 80, 88, 91),
    ];
    let observe =
        |rows| PythonObservation::capture(prepared.clone(), &fixture.candidate, source, rows);
    assert_eq!(observe(rows.clone()).expect("lexical declarations").declarations(), rows);
    for (item, owner, end) in
        [(2, None, 51), (2, Some(0), 51), (2, Some(17), 52), (3, Some(17), 75)]
    {
        let mut malformed = rows.clone();
        malformed[item].owner = owner;
        malformed[item].end = end;
        assert_eq!(observe(malformed), Err(PythonRefusal::InvalidDeclaration));
    }
}

#[test]
fn retained_python_class_bases_require_original_spans_and_earlier_file_owned_targets() {
    let source = "class A: pass\nclass B(A, Éx): pass\n".as_bytes();
    let mut fixture = Fixture::new(source);
    let prepared = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    let declarations = vec![
        PythonDeclaration {
            kind: PythonDeclarationKind::Class,
            owner: None,
            start: 0,
            end: 13,
            name_start: 6,
            name_end: 7,
            header_end: 8,
        },
        PythonDeclaration {
            kind: PythonDeclarationKind::Class,
            owner: None,
            start: 14,
            end: 35,
            name_start: 20,
            name_end: 21,
            header_end: 30,
        },
    ];
    let linked = PythonClassBase {
        class_start: 14,
        base_ordinal: 0,
        span: (22, 23),
        binding: ClassBaseBinding::AuthoredClass { target_class_start: 0 },
    };
    let unlinked = PythonClassBase {
        class_start: 14,
        base_ordinal: 1,
        span: (25, 28),
        binding: ClassBaseBinding::NoPriorClass,
    };
    let capture = |bases| {
        PythonObservation::capture_projection(
            prepared.clone(),
            &fixture.candidate,
            source,
            declarations.clone(),
            Some(PythonClassFacts { bases: Vec::into_boxed_slice(bases), imports: None }),
        )
    };
    assert_eq!(
        capture(vec![linked, unlinked]).expect("valid original base spans").class_bases(),
        Some(&[linked, unlinked][..]),
    );
    for invalid in [
        vec![unlinked, linked],
        vec![linked, PythonClassBase { span: (26, 28), ..unlinked }],
        vec![linked, PythonClassBase { base_ordinal: 2, ..unlinked }],
        vec![PythonClassBase { class_start: 1, ..linked }],
        vec![PythonClassBase {
            binding: ClassBaseBinding::AuthoredClass { target_class_start: 14 },
            ..linked
        }],
    ] {
        assert_eq!(capture(invalid), Err(PythonRefusal::InvalidClassBase));
    }
}

#[test]
fn retained_import_facts_reject_forged_bindings_and_anchors() {
    let source = b"from pkg import Base as Parent\nclass Child(Parent): pass\n";
    let mut fixture = Fixture::new(source);
    let prepared = fixture.index.prepare_python_declarations(PRODUCER, LIMITS);
    let declarations = vec![PythonDeclaration {
        kind: PythonDeclarationKind::Class,
        owner: None,
        start: 31,
        end: 56,
        name_start: 37,
        name_end: 42,
        header_end: 51,
    }];
    let bases = [PythonClassBase {
        class_start: 31,
        base_ordinal: 0,
        span: (43, 49),
        binding: ClassBaseBinding::NoPriorClass,
    }];
    let base = serde_json::json!({
        "outcome": "import", "binding": "Parent", "member": "Base", "module": "pkg",
        "level": 0, "import_span": [16, 30], "class_start": 31, "base_ordinal": 0,
        "span": [43, 49],
    });
    let capture = |name: &str, start, witness: serde_json::Value| {
        let facts = PythonImportFacts {
            classes: Box::new([(name.into(), start)]),
            bases: Box::new([serde_json::from_value(witness).expect("syntactically valid frame")]),
            dependencies: None,
        };
        PythonObservation::capture_projection(
            prepared.clone(),
            &fixture.candidate,
            source,
            declarations.clone(),
            Some(PythonClassFacts { bases: Box::new(bases), imports: Some(facts) }),
        )
    };
    assert!(capture("Child", 31, base.clone()).is_ok());
    assert_eq!(capture("Child", 32, base.clone()), Err(PythonRefusal::InvalidImportFacts));
    assert_eq!(capture("Wrong", 31, base.clone()), Err(PythonRefusal::InvalidImportFacts));
    for (field, value) in [
        ("base_ordinal", 1.into()),
        ("binding", "Wrong".into()),
        ("module", "pkg/other".into()),
        ("import_span", serde_json::json!([16, 33])),
    ] {
        let mut bad = base.clone();
        bad[field] = value;
        assert_eq!(capture("Child", 31, bad), Err(PythonRefusal::InvalidImportFacts));
    }
}

#[test]
fn retained_python_leaves_the_ordinary_worker_observation_layout_unchanged() {
    // The previous observation's exact field set, to measure this target's layout
    // rather than infer overhead from the large payload's inline representation.
    struct MetricsObservation {
        candidate: AnalysisCandidate,
        profile: AnalysisSet,
        provenance: ContentProvenance,
        analysis: FileAnalysis,
    }
    let fixture = Fixture::new(b"def f(): pass\n");
    let metrics = MetricsObservation {
        candidate: fixture.candidate.clone(),
        profile: REQUEST.profile,
        provenance: ContentProvenance::for_request(REQUEST, fixture.index.types().fingerprint()),
        analysis: read_candidate(
            fixture.index.types(),
            &fixture.candidate,
            REQUEST,
            AnalysisLimits::default(),
        )
        .0,
    };
    let MetricsObservation { candidate, profile, provenance, analysis } = metrics;
    let observation = AnalysisObservation { candidate, profile, provenance, analysis };
    let previous = std::mem::size_of::<MetricsObservation>();
    let current = std::mem::size_of_val(&observation);
    let pointer = std::mem::size_of::<
        Option<Box<crate::content::content_python_declarations::PythonCapture>>,
    >();
    assert_eq!(pointer, std::mem::size_of::<usize>());
    assert_eq!(current, previous, "producer attachment is a separate commit argument");
    println!(
        "retained Python layout: old observation={previous}, current={current}, separate optional argument={pointer}, ContentIndex={}, Index={}, declaration={}",
        std::mem::size_of::<crate::content::ContentIndex>(),
        std::mem::size_of::<Index>(),
        std::mem::size_of::<PythonDeclaration>()
    );
}
