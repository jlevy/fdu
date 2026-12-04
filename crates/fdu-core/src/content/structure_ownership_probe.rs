//! Exercise extractor ownership and bounded admission before choosing a public API.

use std::collections::{BTreeMap, BTreeSet};

use crate::content::{AnalyzerId, AnalyzerVersion, OptionsFingerprint};
use crate::{AnalyzerProvenance, Fingerprint};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Dialect {
    Python,
    TypeScript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Relationship {
    Imports,
    References,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Claim {
    Declarations(Dialect),
    Relationships(Dialect, Relationship),
}

impl Claim {
    fn dialect(self) -> Dialect {
        match self {
            Self::Declarations(dialect) | Self::Relationships(dialect, _) => dialect,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DeclaredInput {
    TargetDeclarations,
    Configuration,
}

#[derive(Clone, Debug)]
struct Producer {
    provenance: AnalyzerProvenance,
    claims: BTreeSet<Claim>,
    inputs: BTreeSet<DeclaredInput>,
}

impl Producer {
    fn id(&self) -> AnalyzerId {
        self.provenance.analyzers[0].0
    }

    fn supports(&self, dialect: Dialect) -> bool {
        self.claims.iter().any(|claim| claim.dialect() == dialect)
    }
}

#[derive(Clone)]
struct Inputs {
    source: Fingerprint,
    target: (AnalyzerProvenance, u64),
    configuration: OptionsFingerprint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    provenance: AnalyzerProvenance,
    claims: BTreeSet<Claim>,
    source: Fingerprint,
    target: Option<(AnalyzerProvenance, u64)>,
    declaration_owner: Option<AnalyzerProvenance>,
    configuration: Option<OptionsFingerprint>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    DuplicateProducer,
    InvalidProducer,
    DuplicateClaim,
    MissingDeclarationOwner,
    IncompatibleAdmissionLimits,
    ForeignFile,
    ForeignDialect,
    ForeignProducer,
    StaleInputs,
    UnclaimedRecord,
    DuplicateOccurrence,
    InvalidSpan,
    ProtectiveLimit,
}

struct Registry {
    producers: BTreeMap<AnalyzerId, Producer>,
    owners: BTreeMap<Claim, AnalyzerId>,
}

impl Registry {
    fn new(required: &[Dialect], producers: Vec<Producer>) -> Result<Self, Refusal> {
        let mut registry = Self { producers: BTreeMap::new(), owners: BTreeMap::new() };
        for producer in producers {
            if producer.provenance.analyzers.len() != 1 || producer.claims.is_empty() {
                return Err(Refusal::InvalidProducer);
            }
            let id = producer.id();
            if registry.producers.contains_key(&id) {
                return Err(Refusal::DuplicateProducer);
            }
            for claim in &producer.claims {
                if registry.owners.insert(*claim, id).is_some() {
                    return Err(Refusal::DuplicateClaim);
                }
            }
            registry.producers.insert(id, producer);
        }
        if required
            .iter()
            .copied()
            .chain(registry.owners.keys().map(|claim| claim.dialect()))
            .any(|dialect| !registry.owners.contains_key(&Claim::Declarations(dialect)))
        {
            return Err(Refusal::MissingDeclarationOwner);
        }
        Ok(registry)
    }

    fn owner(&self, claim: Claim) -> Result<AnalyzerId, Refusal> {
        self.owners.get(&claim).copied().ok_or(Refusal::UnclaimedRecord)
    }

    fn stamp(&self, id: AnalyzerId, dialect: Dialect, inputs: &Inputs) -> Stamp {
        let producer = &self.producers[&id];
        let uses_targets = producer.inputs.contains(&DeclaredInput::TargetDeclarations);
        Stamp {
            provenance: producer.provenance.clone(),
            claims: producer
                .claims
                .iter()
                .filter(|claim| claim.dialect() == dialect)
                .copied()
                .collect(),
            source: inputs.source,
            target: uses_targets.then(|| inputs.target.clone()),
            declaration_owner: uses_targets.then(|| {
                let owner = self.owners[&Claim::Declarations(dialect)];
                self.producers[&owner].provenance.clone()
            }),
            configuration: producer
                .inputs
                .contains(&DeclaredInput::Configuration)
                .then_some(inputs.configuration),
        }
    }

    fn with_source<T>(
        required: &[Dialect],
        producers: Vec<Producer>,
        read: impl FnOnce(&Self) -> T,
    ) -> Result<T, Refusal> {
        let registry = Self::new(required, producers)?;
        Ok(read(&registry))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct FileKey(&'static str);

#[derive(Clone, Copy)]
struct Scope {
    file: FileKey,
    dialect: Dialect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Declaration,
    Relationship(Relationship),
}

impl Kind {
    fn claim(self, dialect: Dialect) -> Claim {
        match self {
            Self::Declaration => Claim::Declarations(dialect),
            Self::Relationship(kind) => Claim::Relationships(dialect, kind),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Record {
    file: FileKey,
    producer: AnalyzerId,
    kind: Kind,
    anchor: u32,
    ordinal: u16,
    end: u32,
}

impl Record {
    fn identity(self) -> (Kind, u32, u16) {
        (self.kind, self.anchor, self.ordinal)
    }

    fn order(self) -> (u32, u16, Kind) {
        (self.anchor, self.ordinal, self.kind)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AdmissionLimits {
    entities: usize,
    relationships: usize,
    observations: usize,
}

#[derive(Clone, Copy)]
struct ProjectionLimits {
    entities: usize,
    relationships: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    entities: u64,
    relationships: u64,
}

#[derive(Clone, Debug)]
struct Admitted {
    stamp: Stamp,
    admission: AdmissionLimits,
    total: Tally,
    retained: Vec<Record>,
}

struct Receipt<Records = std::vec::IntoIter<Record>> {
    file: FileKey,
    dialect: Dialect,
    stamp: Stamp,
    records: Records,
}

type SourceOrder = (u32, u16, Kind);

fn retain_lowest(retained: &mut BTreeMap<SourceOrder, Record>, record: Record, cap: usize) {
    if cap > 0
        && (retained.len() < cap
            || retained.last_key_value().is_some_and(|(last, _)| record.order() < *last))
    {
        if retained.len() == cap {
            retained.pop_last();
        }
        retained.insert(record.order(), record);
    }
}

fn admit(
    registry: &Registry,
    scope: Scope,
    producer: AnalyzerId,
    inputs: &Inputs,
    receipt: Receipt<impl IntoIterator<Item = Record>>,
    limits: AdmissionLimits,
) -> Result<Admitted, Refusal> {
    let Scope { file, dialect } = scope;
    let registered = registry.producers.get(&producer).ok_or(Refusal::ForeignProducer)?;
    if !registered.supports(dialect) {
        return Err(Refusal::UnclaimedRecord);
    }
    if receipt.file != file {
        return Err(Refusal::ForeignFile);
    }
    if receipt.dialect != dialect {
        return Err(Refusal::ForeignDialect);
    }
    if receipt.stamp != registry.stamp(producer, dialect, inputs) {
        return Err(Refusal::StaleInputs);
    }
    let mut seen = BTreeSet::new();
    let mut entities = BTreeMap::new();
    let mut relationships = BTreeMap::new();
    let mut total = Tally::default();
    for record in receipt.records {
        if record.file != file {
            return Err(Refusal::ForeignFile);
        }
        if record.producer != producer {
            return Err(Refusal::ForeignProducer);
        }
        if registry.owner(record.kind.claim(dialect))? != producer {
            return Err(Refusal::UnclaimedRecord);
        }
        if record.end < record.anchor || u64::from(record.end) > inputs.source.size {
            return Err(Refusal::InvalidSpan);
        }
        if seen.len() == limits.observations {
            return Err(Refusal::ProtectiveLimit);
        }
        if !seen.insert(record.identity()) {
            return Err(Refusal::DuplicateOccurrence);
        }
        match record.kind {
            Kind::Declaration => {
                total.entities += 1;
                retain_lowest(&mut entities, record, limits.entities);
            }
            Kind::Relationship(_) => {
                total.relationships += 1;
                retain_lowest(&mut relationships, record, limits.relationships);
            }
        }
        assert!(entities.len() <= limits.entities);
        assert!(relationships.len() <= limits.relationships);
    }
    let mut retained: Vec<_> = entities.into_values().chain(relationships.into_values()).collect();
    retained.sort_by_key(|record| record.order());
    Ok(Admitted { stamp: receipt.stamp, admission: limits, total, retained })
}

#[derive(Default)]
struct Store {
    slots: BTreeMap<(FileKey, Dialect, AnalyzerId), Result<Admitted, Refusal>>,
}

#[derive(Debug, PartialEq, Eq)]
struct Projection {
    total: Tally,
    retained: Vec<Record>,
    omitted: Tally,
    counts_exact: bool,
}

impl Store {
    fn install(
        &mut self,
        registry: &Registry,
        scope: Scope,
        producer: AnalyzerId,
        inputs: &Inputs,
        receipt: Receipt<impl IntoIterator<Item = Record>>,
        limits: AdmissionLimits,
    ) -> Result<(), Refusal> {
        if !registry.producers.contains_key(&producer) {
            return Err(Refusal::ForeignProducer);
        }
        let result = admit(registry, scope, producer, inputs, receipt, limits);
        let status = result.as_ref().map(|_| ()).map_err(|refusal| *refusal);
        // A refused new result replaces the old accepted result for this request.
        self.slots.insert((scope.file, scope.dialect, producer), result);
        status
    }

    fn project(
        &self,
        registry: &Registry,
        scope: Scope,
        inputs: &Inputs,
        admission: AdmissionLimits,
        projection: ProjectionLimits,
    ) -> Result<Projection, Refusal> {
        let Scope { file, dialect } = scope;
        registry
            .owner(Claim::Declarations(dialect))
            .map_err(|_| Refusal::MissingDeclarationOwner)?;
        let mut projected = Projection {
            total: Tally::default(),
            retained: Vec::new(),
            omitted: Tally::default(),
            counts_exact: true,
        };
        let mut kept = Tally::default();
        // Registry identity order fixes which producer spends a shared edge budget.
        for (id, producer) in &registry.producers {
            if !producer.supports(dialect) {
                continue;
            }
            let Some(Ok(admitted)) = self.slots.get(&(file, dialect, *id)) else {
                projected.counts_exact = false;
                continue;
            };
            if admitted.admission != admission {
                return Err(Refusal::IncompatibleAdmissionLimits);
            }
            if admitted.stamp != registry.stamp(*id, dialect, inputs) {
                projected.counts_exact = false;
                continue;
            }
            projected.total.entities += admitted.total.entities;
            projected.total.relationships += admitted.total.relationships;
            for record in &admitted.retained {
                let (count, cap) = match record.kind {
                    Kind::Declaration => (&mut kept.entities, projection.entities),
                    Kind::Relationship(_) => (&mut kept.relationships, projection.relationships),
                };
                if *count < u64::try_from(cap).expect("retention cap fits u64") {
                    projected.retained.push(*record);
                    *count += 1;
                }
            }
        }
        projected.omitted = Tally {
            entities: projected.total.entities - kept.entities,
            relationships: projected.total.relationships - kept.relationships,
        };
        Ok(projected)
    }
}

const FILE: FileKey = FileKey("file/source.ts");
const SCOPE: Scope = Scope { file: FILE, dialect: Dialect::TypeScript };
const DECL: AnalyzerId = AnalyzerId("structure-declarations-v1");
const IMPORTS: AnalyzerId = AnalyzerId("structure-imports-v1");
const REFERENCES: AnalyzerId = AnalyzerId("structure-references-v1");
const LIMITS: AdmissionLimits = AdmissionLimits { entities: 1, relationships: 1, observations: 16 };
const PROJECTION: ProjectionLimits = ProjectionLimits { entities: 1, relationships: 1 };

fn provenance(id: AnalyzerId, version: u16) -> AnalyzerProvenance {
    AnalyzerProvenance {
        analyzers: vec![(id, AnalyzerVersion(version))],
        options_fingerprint: OptionsFingerprint(0),
    }
}

fn producers() -> Vec<Producer> {
    vec![
        Producer {
            provenance: provenance(DECL, 1),
            claims: BTreeSet::from([
                Claim::Declarations(Dialect::TypeScript),
                Claim::Declarations(Dialect::Python),
            ]),
            inputs: BTreeSet::new(),
        },
        Producer {
            provenance: provenance(IMPORTS, 1),
            claims: BTreeSet::from([Claim::Relationships(
                Dialect::TypeScript,
                Relationship::Imports,
            )]),
            inputs: BTreeSet::from([
                DeclaredInput::TargetDeclarations,
                DeclaredInput::Configuration,
            ]),
        },
        Producer {
            provenance: provenance(REFERENCES, 1),
            claims: BTreeSet::from([Claim::Relationships(
                Dialect::TypeScript,
                Relationship::References,
            )]),
            inputs: BTreeSet::from([DeclaredInput::TargetDeclarations]),
        },
    ]
}

fn inputs() -> Inputs {
    Inputs {
        source: crate::Attrs { size: 128, ..crate::Attrs::default() }.fingerprint(),
        target: (provenance(DECL, 1), 1),
        configuration: OptionsFingerprint(1),
    }
}

fn row(producer: AnalyzerId, kind: Kind, anchor: u32, ordinal: u16, end: u32) -> Record {
    Record { file: FILE, producer, kind, anchor, ordinal, end }
}

fn result(registry: &Registry, id: AnalyzerId, inputs: &Inputs, records: Vec<Record>) -> Receipt {
    Receipt {
        file: FILE,
        dialect: Dialect::TypeScript,
        stamp: registry.stamp(id, Dialect::TypeScript, inputs),
        records: records.into_iter(),
    }
}

fn registry() -> Registry {
    Registry::new(&[Dialect::Python, Dialect::TypeScript], producers()).expect("valid ownership")
}

#[test]
fn conflicting_or_missing_claims_refuse_before_the_source_reader_runs() {
    use std::cell::Cell;
    let mut duplicate_declarations = producers();
    let mut other = duplicate_declarations[0].clone();
    other.provenance = provenance(AnalyzerId("other-declarations"), 1);
    duplicate_declarations.push(other);
    let mut duplicate_relationships = producers();
    let mut other = duplicate_relationships[1].clone();
    other.provenance = provenance(AnalyzerId("other-imports"), 1);
    duplicate_relationships.push(other);
    let mut duplicate_identity = producers();
    duplicate_identity.push(duplicate_identity[0].clone());
    let missing = producers().into_iter().skip(1).collect();
    let mut missing_identity = producers();
    missing_identity[0].provenance.analyzers.clear();
    let mut no_claims = producers();
    no_claims[0].claims.clear();
    for (registered, expected) in [
        (duplicate_declarations, Refusal::DuplicateClaim),
        (duplicate_relationships, Refusal::DuplicateClaim),
        (duplicate_identity, Refusal::DuplicateProducer),
        (missing, Refusal::MissingDeclarationOwner),
        (missing_identity, Refusal::InvalidProducer),
        (no_claims, Refusal::InvalidProducer),
    ] {
        let reads = Cell::new(0);
        let outcome = Registry::with_source(&[Dialect::TypeScript], registered, |_| {
            reads.set(reads.get() + 1);
        });
        assert_eq!(outcome, Err(expected));
        assert_eq!(reads.get(), 0);
    }
    let reads = Cell::new(0);
    Registry::with_source(&[Dialect::TypeScript], producers(), |_| reads.set(1))
        .expect("valid registry invokes reader");
    assert_eq!(reads.get(), 1);
}

#[test]
fn invalid_results_replace_the_old_slot_without_leaking_a_valid_prefix() {
    let registry = registry();
    let inputs = inputs();
    let valid = row(DECL, Kind::Declaration, 2, 0, 90);
    let mut foreign_file = valid;
    foreign_file.file = FileKey("another/file.ts");
    let mut foreign_producer = valid;
    foreign_producer.producer = IMPORTS;
    let mut foreign_claim = valid;
    foreign_claim.kind = Kind::Relationship(Relationship::Imports);
    let mut invalid_span = valid;
    invalid_span.anchor = 100;
    let mut past_eof = valid;
    past_eof.end = 129;
    for (suffix, expected) in [
        (foreign_file, Refusal::ForeignFile),
        (foreign_producer, Refusal::ForeignProducer),
        (foreign_claim, Refusal::UnclaimedRecord),
        (valid, Refusal::DuplicateOccurrence),
        (invalid_span, Refusal::InvalidSpan),
        (past_eof, Refusal::InvalidSpan),
    ] {
        let mut store = Store::default();
        store
            .install(
                &registry,
                SCOPE,
                DECL,
                &inputs,
                result(&registry, DECL, &inputs, vec![valid]),
                LIMITS,
            )
            .expect("seed old result");
        assert_eq!(
            store.install(
                &registry,
                SCOPE,
                DECL,
                &inputs,
                result(&registry, DECL, &inputs, vec![valid, suffix]),
                LIMITS
            ),
            Err(expected)
        );
        let projected = store
            .project(&registry, SCOPE, &inputs, LIMITS, PROJECTION)
            .expect("supported projection");
        assert_eq!(projected.total, Tally::default());
        assert_eq!(projected.retained, []);
        assert!(!projected.counts_exact);
    }
    let mut store = Store::default();
    store
        .install(
            &registry,
            SCOPE,
            DECL,
            &inputs,
            result(&registry, DECL, &inputs, vec![valid]),
            LIMITS,
        )
        .expect("TypeScript result");
    let python = Scope { dialect: Dialect::Python, ..SCOPE };
    let other = store
        .project(&registry, python, &inputs, LIMITS, PROJECTION)
        .expect("supported projection");
    assert_eq!(other.total, Tally::default());
    assert!(!other.counts_exact);
    assert_eq!(
        registry.owner(Claim::Relationships(Dialect::Python, Relationship::Imports)),
        Err(Refusal::UnclaimedRecord)
    );
}

#[test]
fn receipt_file_dialect_and_effective_identity_are_checked_before_admission() {
    let registry = registry();
    let inputs = inputs();
    for expected in [Refusal::ForeignFile, Refusal::ForeignDialect, Refusal::StaleInputs] {
        let mut receipt =
            result(&registry, DECL, &inputs, vec![row(DECL, Kind::Declaration, 0, 0, 1)]);
        match expected {
            Refusal::ForeignFile => receipt.file = FileKey("foreign.ts"),
            Refusal::ForeignDialect => receipt.dialect = Dialect::Python,
            Refusal::StaleInputs => receipt.stamp.provenance.analyzers[0].1 = AnalyzerVersion(2),
            _ => unreachable!("test cases"),
        }
        assert!(
            matches!(admit(&registry, SCOPE, DECL, &inputs, receipt, LIMITS), Err(error) if error == expected)
        );
    }
}

fn completed_records() -> [(AnalyzerId, Vec<Record>); 3] {
    [
        (
            DECL,
            vec![row(DECL, Kind::Declaration, 20, 0, 50), row(DECL, Kind::Declaration, 1, 0, 100)],
        ),
        (
            IMPORTS,
            vec![
                row(IMPORTS, Kind::Relationship(Relationship::Imports), 8, 1, 9),
                row(IMPORTS, Kind::Relationship(Relationship::Imports), 8, 0, 9),
            ],
        ),
        (REFERENCES, vec![row(REFERENCES, Kind::Relationship(Relationship::References), 3, 0, 4)]),
    ]
}

#[test]
fn caps_use_source_and_producer_order_under_every_completion_permutation() {
    let registry = registry();
    let inputs = inputs();
    let expected = Projection {
        total: Tally { entities: 2, relationships: 3 },
        retained: vec![
            row(DECL, Kind::Declaration, 1, 0, 100),
            row(IMPORTS, Kind::Relationship(Relationship::Imports), 8, 0, 9),
        ],
        omitted: Tally { entities: 1, relationships: 2 },
        counts_exact: true,
    };
    for completion in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        for reverse_records in [false, true] {
            let mut store = Store::default();
            for position in completion {
                let (id, mut records) = completed_records()[position].clone();
                if reverse_records {
                    records.reverse();
                }
                store
                    .install(
                        &registry,
                        SCOPE,
                        id,
                        &inputs,
                        result(&registry, id, &inputs, records),
                        LIMITS,
                    )
                    .expect("owned result");
                let pending: usize = store
                    .slots
                    .values()
                    .filter_map(|slot| slot.as_ref().ok())
                    .map(|admitted| admitted.retained.len())
                    .sum();
                let working_bound =
                    registry.producers.len() * (LIMITS.entities + LIMITS.relationships);
                assert!(pending <= working_bound, "staging remains bounded per registered owner");
                let partial = store
                    .project(&registry, SCOPE, &inputs, LIMITS, PROJECTION)
                    .expect("supported projection");
                assert!(partial.retained.len() <= LIMITS.entities + LIMITS.relationships);
            }
            assert_eq!(
                store
                    .project(&registry, SCOPE, &inputs, LIMITS, PROJECTION)
                    .expect("supported projection"),
                expected
            );
            let none = ProjectionLimits { entities: 0, relationships: 0 };
            let empty = store
                .project(&registry, SCOPE, &inputs, LIMITS, none)
                .expect("supported projection");
            assert_eq!(empty.total, expected.total);
            assert_eq!(empty.omitted, expected.total);
            assert_eq!(empty.retained, []);
            assert!(empty.counts_exact);
        }
    }
}

#[test]
fn warm_replay_replaces_one_result_and_protective_refusal_cannot_add_counts() {
    let registry = registry();
    let inputs = inputs();
    let mut store = Store::default();
    for _ in 0..2 {
        for (id, records) in completed_records() {
            store
                .install(
                    &registry,
                    SCOPE,
                    id,
                    &inputs,
                    result(&registry, id, &inputs, records),
                    LIMITS,
                )
                .expect("install or replay");
        }
    }
    let before =
        store.project(&registry, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(before.total, Tally { entities: 2, relationships: 3 });
    let replacement = row(DECL, Kind::Declaration, 60, 0, 70);
    store
        .install(
            &registry,
            SCOPE,
            DECL,
            &inputs,
            result(&registry, DECL, &inputs, vec![replacement]),
            LIMITS,
        )
        .expect("replace with one declaration");
    let replaced =
        store.project(&registry, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(replaced.total, Tally { entities: 1, relationships: 3 });
    assert_eq!(replaced.retained[0], replacement);
    let mut records = completed_records()[0].1.clone();
    records.push(row(DECL, Kind::Declaration, 101, 0, 102));
    let protective = AdmissionLimits { observations: 2, ..LIMITS };
    assert_eq!(
        store.install(
            &registry,
            SCOPE,
            DECL,
            &inputs,
            result(&registry, DECL, &inputs, records),
            protective
        ),
        Err(Refusal::ProtectiveLimit)
    );
    let after =
        store.project(&registry, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(after.total, Tally { entities: 0, relationships: 3 });
    assert!(!after.counts_exact);
}

#[test]
fn the_protective_limit_stops_a_lazy_result_with_bounded_identity_tracking() {
    use std::cell::Cell;
    let registry = registry();
    let inputs = inputs();
    let consumed = Cell::new(0);
    let receipt = Receipt {
        file: FILE,
        dialect: Dialect::TypeScript,
        stamp: registry.stamp(DECL, Dialect::TypeScript, &inputs),
        records: (0..1_000_000).map(|anchor| {
            consumed.set(consumed.get() + 1);
            row(DECL, Kind::Declaration, anchor, 0, anchor + 1)
        }),
    };
    let mut store = Store::default();
    assert_eq!(
        store.install(
            &registry,
            SCOPE,
            DECL,
            &inputs,
            receipt,
            AdmissionLimits { observations: 2, ..LIMITS }
        ),
        Err(Refusal::ProtectiveLimit)
    );
    assert_eq!(consumed.get(), 3, "only the bounded prefix and limit witness are consumed");
    let projected =
        store.project(&registry, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(projected.retained, []);
    assert_eq!(projected.total, Tally::default());
    assert!(!projected.counts_exact);
}

#[test]
fn relationship_occurrences_keep_discriminators_and_refuse_repetition() {
    let registry = registry();
    let inputs = inputs();
    let mut store = Store::default();
    let occurrence = row(IMPORTS, Kind::Relationship(Relationship::Imports), 8, 0, 9);
    let mut duplicate = occurrence;
    duplicate.end = 10;
    assert_eq!(
        store.install(
            &registry,
            SCOPE,
            IMPORTS,
            &inputs,
            result(&registry, IMPORTS, &inputs, vec![occurrence, duplicate]),
            LIMITS
        ),
        Err(Refusal::DuplicateOccurrence)
    );
    let refused =
        store.project(&registry, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(refused.total.relationships, 0);
    assert_eq!(refused.retained, []);
    assert!(!refused.counts_exact);
    let mut another = occurrence;
    another.ordinal = 1;
    store
        .install(
            &registry,
            SCOPE,
            IMPORTS,
            &inputs,
            result(&registry, IMPORTS, &inputs, vec![another, occurrence]),
            LIMITS,
        )
        .expect("two distinct occurrences at one anchor");
    let admitted =
        store.project(&registry, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(admitted.total.relationships, 2);
    assert_eq!(admitted.retained, [occurrence]);
    assert_eq!(admitted.omitted.relationships, 1);
}

#[test]
fn declared_input_changes_invalidate_only_their_producers_and_consumers() {
    let registry = registry();
    let original = inputs();
    let mut store = Store::default();
    for (id, records) in completed_records() {
        store
            .install(
                &registry,
                SCOPE,
                id,
                &original,
                result(&registry, id, &original, records),
                LIMITS,
            )
            .expect("original result");
    }
    let mut source = original.clone();
    source.source.size += 1;
    let after_source =
        store.project(&registry, SCOPE, &source, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(after_source.total, Tally::default());
    assert!(!after_source.counts_exact);
    let mut configuration = original.clone();
    configuration.configuration = OptionsFingerprint(2);
    let after_configuration = store
        .project(&registry, SCOPE, &configuration, LIMITS, PROJECTION)
        .expect("supported projection");
    assert_eq!(after_configuration.total, Tally { entities: 2, relationships: 1 });
    assert!(!after_configuration.counts_exact);
    let mut target = original.clone();
    target.target.1 = 2;
    let after_target =
        store.project(&registry, SCOPE, &target, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(after_target.total, Tally { entities: 2, relationships: 0 });
    assert!(!after_target.counts_exact);
    let mut changed = producers();
    changed[0].provenance = provenance(DECL, 2);
    let changed_registry =
        Registry::new(&[Dialect::TypeScript], changed).expect("new declaration owner version");
    let after_owner = store
        .project(&changed_registry, SCOPE, &original, LIMITS, PROJECTION)
        .expect("supported projection");
    assert_eq!(after_owner.total, Tally::default());
    assert!(!after_owner.counts_exact);
}

#[test]
fn changed_relationship_claims_miss_cached_counts_and_capped_payload() {
    let registered: Vec<_> = producers().into_iter().take(2).collect();
    let original =
        Registry::new(&[Dialect::TypeScript], registered.clone()).expect("original claims");
    let inputs = inputs();
    let mut store = Store::default();
    for (id, records) in completed_records().into_iter().take(2) {
        store
            .install(&original, SCOPE, id, &inputs, result(&original, id, &inputs, records), LIMITS)
            .expect("original result");
    }
    let before =
        store.project(&original, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(before.total, Tally { entities: 2, relationships: 2 });
    assert_eq!(before.omitted, Tally { entities: 1, relationships: 1 });
    assert!(before.counts_exact);
    let mut registered = registered;
    registered[1].claims =
        BTreeSet::from([Claim::Relationships(Dialect::TypeScript, Relationship::References)]);
    let changed = Registry::new(&[Dialect::TypeScript], registered).expect("changed claims");
    assert_eq!(original.producers[&IMPORTS].provenance, changed.producers[&IMPORTS].provenance);
    assert_eq!(original.producers[&IMPORTS].inputs, changed.producers[&IMPORTS].inputs);
    let missed =
        store.project(&changed, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(missed.total, Tally { entities: 2, relationships: 0 });
    assert_eq!(missed.retained, [row(DECL, Kind::Declaration, 1, 0, 100)]);
    assert!(!missed.counts_exact);
    assert_eq!(
        store.project(&original, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection"),
        before
    );
    let fresh = row(IMPORTS, Kind::Relationship(Relationship::References), 8, 0, 9);
    store
        .install(
            &changed,
            SCOPE,
            IMPORTS,
            &inputs,
            result(&changed, IMPORTS, &inputs, vec![fresh]),
            LIMITS,
        )
        .expect("re-extracted current claim");
    let restored =
        store.project(&changed, SCOPE, &inputs, LIMITS, PROJECTION).expect("supported projection");
    assert_eq!(restored.total, Tally { entities: 2, relationships: 1 });
    assert_eq!(restored.retained, [row(DECL, Kind::Declaration, 1, 0, 100), fresh]);
    assert!(restored.counts_exact);
}

#[test]
fn changed_claims_in_another_dialect_preserve_qualified_results() {
    let original = registry();
    let inputs = inputs();
    let mut store = Store::default();
    for (id, records) in completed_records() {
        store
            .install(&original, SCOPE, id, &inputs, result(&original, id, &inputs, records), LIMITS)
            .expect("original result");
    }
    let before = store
        .project(&original, SCOPE, &inputs, LIMITS, PROJECTION)
        .expect("supported original dialect");
    let mut registered = producers();
    registered[0].claims.remove(&Claim::Declarations(Dialect::Python));
    registered.push(Producer {
        provenance: provenance(AnalyzerId("python-declarations-v1"), 1),
        claims: BTreeSet::from([Claim::Declarations(Dialect::Python)]),
        inputs: BTreeSet::new(),
    });
    let changed = Registry::new(&[Dialect::Python, Dialect::TypeScript], registered)
        .expect("new owner for Python");
    assert_eq!(
        original.stamp(DECL, Dialect::TypeScript, &inputs),
        changed.stamp(DECL, Dialect::TypeScript, &inputs)
    );
    assert_eq!(
        store
            .project(&changed, SCOPE, &inputs, LIMITS, PROJECTION)
            .expect("unchanged qualified dialect"),
        before
    );
}

#[test]
fn an_absent_dialect_or_empty_registry_is_unavailable() {
    let inputs = inputs();
    let mut registered = producers();
    registered[0].claims.remove(&Claim::Declarations(Dialect::Python));
    let absent = Registry::new(&[Dialect::TypeScript], registered).expect("TypeScript registry");
    let empty = Registry::new(&[], Vec::new()).expect("no supported dialects");
    for (registry, scope) in [(absent, Scope { dialect: Dialect::Python, ..SCOPE }), (empty, SCOPE)]
    {
        assert_eq!(
            Store::default().project(&registry, scope, &inputs, LIMITS, PROJECTION),
            Err(Refusal::MissingDeclarationOwner)
        );
    }
    let registry = registry();
    let mut store = Store::default();
    for id in registry.producers.keys() {
        store
            .install(
                &registry,
                SCOPE,
                *id,
                &inputs,
                result(&registry, *id, &inputs, Vec::new()),
                LIMITS,
            )
            .expect("observed empty result");
    }
    let measured = store
        .project(&registry, SCOPE, &inputs, LIMITS, PROJECTION)
        .expect("supported empty dialect");
    assert_eq!(measured.total, Tally::default());
    assert_eq!(measured.retained, []);
    assert!(measured.counts_exact);
}

#[test]
fn changed_admission_caps_require_reextraction_before_a_larger_projection() {
    let declaration = producers().into_iter().next().expect("declaration producer");
    let registry = Registry::new(&[Dialect::TypeScript], vec![declaration]).expect("one owner");
    let inputs = inputs();
    let records = completed_records()[0].1.clone();
    let mut warm = Store::default();
    warm.install(
        &registry,
        SCOPE,
        DECL,
        &inputs,
        result(&registry, DECL, &inputs, records.clone()),
        LIMITS,
    )
    .expect("admission cap one");
    let expanded = AdmissionLimits { entities: 2, ..LIMITS };
    let wider = ProjectionLimits { entities: 2, ..PROJECTION };
    assert_eq!(
        warm.project(&registry, SCOPE, &inputs, expanded, wider),
        Err(Refusal::IncompatibleAdmissionLimits)
    );
    let same_admission = warm
        .project(&registry, SCOPE, &inputs, LIMITS, wider)
        .expect("a projection does not change admission identity");
    assert_eq!(same_admission.total.entities, 2);
    assert_eq!(same_admission.retained.len(), 1);
    assert_eq!(same_admission.omitted.entities, 1);
    let mut cold = Store::default();
    cold.install(
        &registry,
        SCOPE,
        DECL,
        &inputs,
        result(&registry, DECL, &inputs, records.clone()),
        expanded,
    )
    .expect("cold cap two");
    let expected = cold
        .project(&registry, SCOPE, &inputs, expanded, wider)
        .expect("qualified expanded result");
    assert_eq!(expected.total.entities, 2);
    assert_eq!(expected.retained.len(), 2);
    assert_eq!(expected.omitted.entities, 0);
    warm.install(
        &registry,
        SCOPE,
        DECL,
        &inputs,
        result(&registry, DECL, &inputs, records),
        expanded,
    )
    .expect("re-extracted expanded result");
    assert_eq!(
        warm.project(&registry, SCOPE, &inputs, expanded, wider).expect("warm expanded result"),
        expected
    );
    let hidden = warm
        .project(
            &registry,
            SCOPE,
            &inputs,
            expanded,
            ProjectionLimits { entities: 0, relationships: 0 },
        )
        .expect("display cap zero");
    assert_eq!(hidden.total, expected.total);
    assert_eq!(hidden.omitted, expected.total);
    assert_eq!(hidden.retained, []);
    assert!(hidden.counts_exact);
}

#[test]
fn changed_protective_limits_require_a_current_admission_result() {
    let declaration = producers().into_iter().next().expect("declaration producer");
    let registry = Registry::new(&[Dialect::TypeScript], vec![declaration]).expect("one owner");
    let inputs = inputs();
    let records = completed_records()[0].1.clone();
    let mut store = Store::default();
    store
        .install(
            &registry,
            SCOPE,
            DECL,
            &inputs,
            result(&registry, DECL, &inputs, records.clone()),
            LIMITS,
        )
        .expect("complete old admission");
    let protective = AdmissionLimits { observations: 1, ..LIMITS };
    assert_eq!(
        store.project(&registry, SCOPE, &inputs, protective, PROJECTION),
        Err(Refusal::IncompatibleAdmissionLimits)
    );
    assert_eq!(
        store.install(
            &registry,
            SCOPE,
            DECL,
            &inputs,
            result(&registry, DECL, &inputs, records),
            protective
        ),
        Err(Refusal::ProtectiveLimit)
    );
    let incomplete = store
        .project(&registry, SCOPE, &inputs, protective, PROJECTION)
        .expect("the owner outcome is recorded");
    assert_eq!(incomplete.total, Tally::default());
    assert!(!incomplete.counts_exact);
}

#[test]
fn unrelated_line_and_word_records_remain_reusable_after_graph_identity_changes() {
    use crate::content::{AnalysisRequest, AnalysisSet};
    use crate::{CachePolicy, OpenFixture, open_fixture};
    let root = tempfile::tempdir().expect("source root");
    let cache = tempfile::tempdir().expect("content cache");
    std::fs::write(root.path().join("source.py"), b"def example():\n    return 'known words'\n")
        .expect("source");
    let fixture = OpenFixture {
        cache_path: Some(cache.path().join("metadata.bin")),
        policy: CachePolicy::Auto,
        analysis: AnalysisRequest { profile: AnalysisSet::WORDS_ONLY, workers: 1 },
        ..OpenFixture::default()
    };
    let (first, _) = open_fixture(root.path(), &fixture).expect("first content open");
    let identity = first.content_identity(AnalysisSet::WORDS_ONLY);
    let records: Vec<_> = first
        .content()
        .expect("content")
        .records()
        .map(|(path, record)| (path.to_path_buf(), record.clone()))
        .collect();
    let old_graph = registry().stamp(IMPORTS, Dialect::TypeScript, &inputs());
    let mut changed = producers();
    changed[1].provenance = provenance(IMPORTS, 2);
    let changed_registry = Registry::new(&[Dialect::TypeScript], changed).expect("new owner");
    assert_ne!(old_graph, changed_registry.stamp(IMPORTS, Dialect::TypeScript, &inputs()));
    let (again, report) = open_fixture(root.path(), &fixture).expect("warm content open");
    assert_eq!(report.analysis.as_ref().expect("analysis report").candidates, 0);
    assert_eq!(report.content_cache.hits, 1);
    assert!(again.content_identity(AnalysisSet::WORDS_ONLY).admit(&identity).is_some());
    let replayed: Vec<_> = again
        .content()
        .expect("content")
        .records()
        .map(|(path, record)| (path.to_path_buf(), record.clone()))
        .collect();
    assert_eq!(records, replayed);
}
