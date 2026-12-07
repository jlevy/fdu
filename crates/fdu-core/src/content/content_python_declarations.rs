//! Explicit Python declaration admission over verified original source bytes.
//!
//! Production graph preparation owns its admitted facts independently of metrics.
//! The retained metric-slot proofs share the same validation and admission budget.
//! Class-base and import projections remain private test-only qualifications.

use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use super::content_index::{normalized, path_bytes};
use super::{
    AnalysisCandidate, AnalyzerId, AnalyzerVersion, CoverageReason, FileAnalysis,
    OptionsFingerprint,
};
use crate::{EntryId, Fingerprint};

#[cfg(test)]
mod dependencies;
#[cfg(test)]
mod imports;
#[cfg(test)]
pub(crate) use dependencies::{DependencyAlias, DependencyKind, PythonDependency};
#[cfg(test)]
pub(crate) use imports::{
    ImportBaseBinding, PythonImportBase, PythonImportFacts, python_name_component,
};

/// Identifies a fixed declaration projection over class, def, and async def facts.
/// The caller binds the parser/dialect, contract version, and effective options;
/// changing any part requires a distinct identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PythonProducer {
    /// Caller-selected producer and dialect identity.
    pub analyzer: AnalyzerId,
    /// Version of that producer's declaration contract.
    pub version: AnalyzerVersion,
    /// Identity of its effective parsing options.
    pub options: OptionsFingerprint,
}

impl PythonProducer {
    /// Bind an explicitly selected provider to its effective identity.
    pub const fn new(
        analyzer: AnalyzerId,
        version: AnalyzerVersion,
        options: OptionsFingerprint,
    ) -> Self {
        Self { analyzer, version, options }
    }
}

/// Admission limits are identity, not a view truncation. No accepted prefix or
/// omitted-count claim is produced on refusal. Bytes count source, row storage and
/// path spelling, not allocator metadata, temporary validation memory, or RSS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PythonAdmissionLimits {
    /// Maximum original source bytes for one provider call.
    pub source_bytes: usize,
    /// Maximum declarations returned for one source.
    pub declarations: usize,
    /// Maximum cumulative admitted source, row storage, and relative-path bytes.
    pub retained_bytes: usize,
    /// Maximum cumulative admitted file payloads.
    pub retained_files: usize,
    /// Maximum cumulative admitted declarations across those files.
    pub retained_declarations: usize,
}

impl PythonAdmissionLimits {
    /// Set every bound explicitly; no unmeasured resource default is selected.
    pub const fn new(
        source_bytes: usize,
        declarations: usize,
        retained_bytes: usize,
        retained_files: usize,
        retained_declarations: usize,
    ) -> Self {
        Self { source_bytes, declarations, retained_bytes, retained_files, retained_declarations }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PythonPreparation {
    producer: PythonProducer,
    limits: PythonAdmissionLimits,
    // Keeps an old worker from publishing after re-preparation, even for the same
    // producer and caps. The allocation also separates unrelated index instances.
    lease: Arc<()>,
}

impl PythonPreparation {
    pub(crate) fn new(producer: PythonProducer, limits: PythonAdmissionLimits) -> Self {
        Self { producer, limits, lease: Arc::new(()) }
    }

    #[cfg(test)]
    pub(crate) fn producer(&self) -> PythonProducer {
        self.producer
    }
}

/// Why a declaration payload could not be admitted in full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PythonRefusal {
    /// No explicit preparation owns this observation.
    NotPrepared,
    /// The provider, options, limits, or preparation lease changed.
    Identity,
    /// The source identity no longer matches the captured entry.
    Input,
    /// Source bytes exceeded the per-file bound.
    SourceBytes,
    /// Declaration count exceeded the per-file bound.
    Declarations,
    /// Cumulative admitted bytes exceeded the preparation bound.
    RetainedBytes,
    /// Cumulative admitted files exceeded the preparation bound.
    RetainedFiles,
    /// Cumulative admitted declarations exceeded the preparation bound.
    RetainedDeclarations,
    /// A declaration's span, prefix, order, or ownership witness was invalid.
    InvalidDeclaration,
    /// The source payload could not reserve its bounded allocation.
    Allocation,
    /// The private parser qualification failed.
    #[cfg(test)]
    Producer,
    /// A private class-base witness was invalid.
    #[cfg(test)]
    InvalidClassBase,
    /// A private import witness was invalid.
    #[cfg(test)]
    InvalidImportFacts,
    /// The private worker received no verified source.
    #[cfg(test)]
    SourceUnavailable,
}

/// Python declaration represented by a verified original-byte span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PythonDeclarationKind {
    /// Class definition.
    Class,
    /// Synchronous function definition.
    Function,
    /// Asynchronous function definition.
    AsyncFunction,
}

fn strip_python_gap(mut rest: &str) -> Option<&str> {
    let start_len = rest.len();
    loop {
        if let Some(next) = rest.strip_prefix([' ', '\t', '\x0c']) {
            rest = next;
        } else if let Some(next) = rest
            .strip_prefix("\\\r\n")
            .or_else(|| rest.strip_prefix("\\\n"))
            .or_else(|| rest.strip_prefix("\\\r"))
        {
            rest = next;
        } else {
            break;
        }
    }
    (rest.len() < start_len).then_some(rest)
}

impl PythonDeclarationKind {
    fn from_prefix(prefix: &str) -> Option<Self> {
        // A syntax witness supplied by the qualified parser, not a replacement
        // parser. Whitespace may include a backslash-newline between keywords.
        if let Some(rest) = prefix.strip_prefix("class") {
            strip_python_gap(rest).filter(|rest| rest.is_empty()).map(|_| Self::Class)
        } else if let Some(rest) = prefix.strip_prefix("def") {
            strip_python_gap(rest).filter(|rest| rest.is_empty()).map(|_| Self::Function)
        } else if let Some(rest) = prefix.strip_prefix("async") {
            let after_async = strip_python_gap(rest)?;
            let after_def = after_async.strip_prefix("def")?;
            strip_python_gap(after_def).filter(|rest| rest.is_empty()).map(|_| Self::AsyncFunction)
        } else {
            None
        }
    }
}

/// A provider's declaration witnesses, all offsets in original source bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PythonDeclaration {
    /// Declaration syntax.
    pub kind: PythonDeclarationKind,
    /// Start offset of the owning declaration, if any.
    pub owner: Option<u32>,
    /// Inclusive start of the declaration's keyword.
    pub start: u32,
    /// Exclusive end of the declaration.
    pub end: u32,
    /// Inclusive start of its written name.
    pub name_start: u32,
    /// Exclusive end of its written name.
    pub name_end: u32,
    /// Exclusive end of its header, including the colon.
    pub header_end: u32,
}

impl PythonDeclaration {
    /// State a complete declaration witness for validation against verified bytes.
    pub const fn new(
        kind: PythonDeclarationKind,
        owner: Option<u32>,
        start: u32,
        end: u32,
        name_start: u32,
        name_end: u32,
        header_end: u32,
    ) -> Self {
        Self { kind, owner, start, end, name_start, name_end, header_end }
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub(crate) enum ClassBaseBinding {
    AuthoredClass { target_class_start: u32 },
    OutsideScope,
    OpaqueModuleBinding,
    MultipleWrites,
    NoPriorClass,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(crate) struct PythonClassBase {
    pub class_start: u32,
    pub base_ordinal: u32,
    pub span: (u32, u32),
    #[serde(flatten)]
    pub binding: ClassBaseBinding,
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PythonClassFacts {
    pub bases: Box<[PythonClassBase]>,
    pub imports: Option<PythonImportFacts>,
}

/// Normalized relative path ordered by encoded bytes, shared between an
/// observation and its `PythonDeclarations` map key without duplicating bytes.
#[derive(Clone, Debug)]
struct SharedPathKey(Arc<Path>);

impl SharedPathKey {
    fn from_path(path: &Path) -> Self {
        Self(Arc::from(normalized(path).as_ref()))
    }

    fn bytes(&self) -> &[u8] {
        path_bytes(&self.0)
    }
}

impl PartialEq for SharedPathKey {
    fn eq(&self, other: &Self) -> bool {
        self.bytes() == other.bytes()
    }
}

impl Eq for SharedPathKey {}

impl Ord for SharedPathKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bytes().cmp(other.bytes())
    }
}

impl PartialOrd for SharedPathKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Borrow<[u8]> for SharedPathKey {
    fn borrow(&self) -> &[u8] {
        self.bytes()
    }
}

#[derive(Debug, PartialEq, Eq)]
struct PythonPayload {
    source: Box<str>,
    declarations: Box<[PythonDeclaration]>,
    #[cfg(test)]
    class_facts: Option<Box<PythonClassFacts>>,
}

/// Exact original UTF-8 bytes are retained with their offset witnesses for this
/// bounded slice. Constructors validate UTF-8 and declaration invariants once
/// inside the verified-read callback so `PythonDeclarations::commit` never
/// re-runs full UTF-8 or span validation on the commit thread.
/// Sharing the immutable payload also avoids copying source on `Index::clone`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PythonObservation {
    prepared: PythonPreparation,
    entry: EntryId,
    revision: u64,
    fingerprint: Fingerprint,
    path: SharedPathKey,
    payload: Arc<PythonPayload>,
}

#[cfg(test)]
pub(crate) type PythonCapture = Result<PythonObservation, PythonRefusal>;

fn validate_declarations(
    source: &str,
    declarations: &[PythonDeclaration],
) -> Result<(), PythonRefusal> {
    let mut previous_start = None;
    let mut enclosing: Vec<&PythonDeclaration> = Vec::new();
    for row in declarations {
        while enclosing.last().is_some_and(|parent| parent.end <= row.start) {
            enclosing.pop();
        }
        let parent = enclosing.last();
        let span = |start: u32, end: u32| {
            source.get(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
        };
        if !(row.start < row.name_start
            && row.name_start < row.name_end
            && row.name_end < row.header_end
            && row.header_end <= row.end)
            || span(row.start, row.end).is_none()
            || span(row.name_start, row.name_end).is_none()
            || span(row.header_end, row.header_end).is_none()
            || span(row.start, row.name_start).and_then(PythonDeclarationKind::from_prefix)
                != Some(row.kind)
            || previous_start.is_some_and(|previous| previous >= row.start)
            || row.owner != parent.map(|parent| parent.start)
            || parent.is_some_and(|parent| row.start < parent.header_end || row.end > parent.end)
        {
            return Err(PythonRefusal::InvalidDeclaration);
        }
        previous_start = Some(row.start);
        enclosing.push(row);
    }
    Ok(())
}

#[cfg(test)]
fn validate_class_bases(
    source: &str,
    declarations: &[PythonDeclaration],
    bases: &[PythonClassBase],
    limit: usize,
) -> Result<(), PythonRefusal> {
    if bases.len() > limit {
        return Err(PythonRefusal::Declarations);
    }
    let classes: BTreeMap<_, _> = declarations
        .iter()
        .filter(|row| row.kind == PythonDeclarationKind::Class)
        .map(|row| (row.start, row))
        .collect();
    let mut previous: Option<&PythonClassBase> = None;
    for base in bases {
        let owner = classes.get(&base.class_start).ok_or(PythonRefusal::InvalidClassBase)?;
        let ordinal = previous
            .filter(|prior| prior.class_start == base.class_start)
            .map_or(Some(0), |prior| prior.base_ordinal.checked_add(1));
        let (start, end) = base.span;
        if !(owner.name_end < start && start < end && end < owner.header_end)
            || source.get(start as usize..end as usize).is_none()
            || previous
                .is_some_and(|prior| prior.class_start > base.class_start || prior.span.1 > start)
            || ordinal != Some(base.base_ordinal)
        {
            return Err(PythonRefusal::InvalidClassBase);
        }
        if let ClassBaseBinding::AuthoredClass { target_class_start } = base.binding
            && (owner.owner.is_some()
                || target_class_start >= base.class_start
                || classes.get(&target_class_start).is_none_or(|target| target.owner.is_some()))
        {
            return Err(PythonRefusal::InvalidClassBase);
        }
        previous = Some(base);
    }
    Ok(())
}

impl PythonObservation {
    fn validate_candidate_identity(&self, candidate: &AnalysisCandidate) -> bool {
        self.entry == candidate.entry_id
            && self.revision == candidate.revision
            && self.fingerprint == candidate.attrs.fingerprint()
            && self.path.bytes() == path_bytes(&normalized(&candidate.relative_path))
            && u64::try_from(self.payload.source.len()).ok() == Some(candidate.attrs.size)
    }

    pub(crate) fn validate_input(&self, candidate: &AnalysisCandidate) -> bool {
        candidate.classification.file_type.as_str() == "python"
            && self.validate_candidate_identity(candidate)
    }

    pub(crate) fn validate_analysis(
        &self,
        candidate: &AnalysisCandidate,
        analysis: &FileAnalysis,
    ) -> bool {
        analysis.detection.file_type.as_str() == "python"
            && analysis.fingerprint == candidate.attrs.fingerprint()
            && analysis.bytes == candidate.attrs.size
            && analysis.error.is_none()
            && analysis.lines.coverage() == CoverageReason::Analyzed
            && self.validate_candidate_identity(candidate)
    }

    pub(crate) fn bytes(&self) -> Option<usize> {
        let bytes = self
            .payload
            .declarations
            .len()
            .checked_mul(std::mem::size_of::<PythonDeclaration>())?
            .checked_add(self.payload.source.len())?
            .checked_add(self.path.bytes().len())?;
        #[cfg(test)]
        let bytes = if let Some(facts) = &self.payload.class_facts {
            let base_bytes =
                facts.bases.len().checked_mul(std::mem::size_of::<PythonClassBase>())?;
            let import_bytes = match &facts.imports {
                Some(imports) => imports.bytes()?,
                None => 0,
            };
            bytes.checked_add(base_bytes)?.checked_add(import_bytes)?
        } else {
            bytes
        };
        Some(bytes)
    }

    pub(crate) fn capture(
        prepared: PythonPreparation,
        candidate: &AnalysisCandidate,
        source: &[u8],
        declarations: Vec<PythonDeclaration>,
    ) -> Result<Self, PythonRefusal> {
        if source.len() > prepared.limits.source_bytes {
            return Err(PythonRefusal::SourceBytes);
        }
        if declarations.len() > prepared.limits.declarations {
            return Err(PythonRefusal::Declarations);
        }
        let source_str =
            std::str::from_utf8(source).map_err(|_| PythonRefusal::InvalidDeclaration)?;
        validate_declarations(source_str, &declarations)?;
        let mut original = String::new();
        original.try_reserve_exact(source_str.len()).map_err(|_| PythonRefusal::Allocation)?;
        original.push_str(source_str);
        Ok(Self {
            prepared,
            entry: candidate.entry_id,
            revision: candidate.revision,
            fingerprint: candidate.attrs.fingerprint(),
            path: SharedPathKey::from_path(&candidate.relative_path),
            payload: Arc::new(PythonPayload {
                source: original.into_boxed_str(),
                declarations: declarations.into_boxed_slice(),
                #[cfg(test)]
                class_facts: None,
            }),
        })
    }

    #[cfg(test)]
    pub(crate) fn capture_projection(
        prepared: PythonPreparation,
        candidate: &AnalysisCandidate,
        source: &[u8],
        declarations: Vec<PythonDeclaration>,
        class_facts: Option<PythonClassFacts>,
    ) -> Result<Self, PythonRefusal> {
        let mut observed = Self::capture(prepared, candidate, source, declarations)?;
        if let Some(facts) = class_facts {
            validate_class_bases(
                &observed.payload.source,
                &observed.payload.declarations,
                &facts.bases,
                observed.prepared.limits.declarations,
            )?;
            if let Some(imports) = &facts.imports {
                imports.validate(
                    &observed.payload.source,
                    &observed.payload.declarations,
                    &facts.bases,
                    observed.prepared.limits.declarations,
                )?;
            }
            Arc::get_mut(&mut observed.payload)
                .expect("new observation is exclusively owned")
                .class_facts = Some(Box::new(facts));
        }
        Ok(observed)
    }

    pub(crate) fn source(&self) -> &[u8] {
        self.payload.source.as_bytes()
    }

    pub(crate) fn source_str(&self) -> &str {
        &self.payload.source
    }

    pub(crate) fn declarations(&self) -> &[PythonDeclaration] {
        &self.payload.declarations
    }

    #[cfg(test)]
    pub(crate) fn class_bases(&self) -> Option<&[PythonClassBase]> {
        self.payload.class_facts.as_ref().map(|facts| facts.bases.as_ref())
    }

    #[cfg(test)]
    pub(crate) fn import_facts(&self) -> Option<&PythonImportFacts> {
        self.payload.class_facts.as_ref()?.imports.as_ref()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PythonUsage {
    pub(crate) files: usize,
    pub(crate) bytes: usize,
    pub(crate) declarations: usize,
}

impl PythonUsage {
    pub(crate) fn admit(
        &mut self,
        limits: PythonAdmissionLimits,
        observation: &PythonObservation,
    ) -> Result<(), PythonRefusal> {
        if self.files >= limits.retained_files {
            return Err(PythonRefusal::RetainedFiles);
        }
        let bytes = observation
            .bytes()
            .and_then(|bytes| self.bytes.checked_add(bytes))
            .ok_or(PythonRefusal::RetainedBytes)?;
        if bytes > limits.retained_bytes {
            return Err(PythonRefusal::RetainedBytes);
        }
        let declarations = self
            .declarations
            .checked_add(observation.payload.declarations.len())
            .ok_or(PythonRefusal::RetainedDeclarations)?;
        if declarations > limits.retained_declarations {
            return Err(PythonRefusal::RetainedDeclarations);
        }
        self.files += 1;
        self.bytes = bytes;
        self.declarations = declarations;
        Ok(())
    }

    fn subtract(&mut self, observation: &PythonObservation) {
        self.files -= 1;
        self.bytes -= observation.bytes().expect("admitted byte count fits");
        self.declarations -= observation.payload.declarations.len();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PythonDeclarations {
    prepared: PythonPreparation,
    files: BTreeMap<SharedPathKey, Box<PythonObservation>>,
    usage: PythonUsage,
}

impl PythonDeclarations {
    #[cfg(test)]
    pub(super) fn prepare(producer: PythonProducer, limits: PythonAdmissionLimits) -> Self {
        Self {
            prepared: PythonPreparation::new(producer, limits),
            files: BTreeMap::new(),
            usage: PythonUsage::default(),
        }
    }

    #[cfg(test)]
    pub(super) fn preparation(&self) -> PythonPreparation {
        self.prepared.clone()
    }

    #[cfg(test)]
    pub(super) fn usage(&self) -> (usize, usize, usize) {
        (self.usage.files, self.usage.declarations, self.usage.bytes)
    }

    pub(super) fn commit(
        &mut self,
        mut observation: Box<PythonObservation>,
    ) -> Result<(), PythonRefusal> {
        if self.prepared.producer != observation.prepared.producer
            || self.prepared.limits != observation.prepared.limits
            || !Arc::ptr_eq(&self.prepared.lease, &observation.prepared.lease)
        {
            return Err(PythonRefusal::Identity);
        }
        let key = observation.path.clone();
        match self.files.entry(key) {
            std::collections::btree_map::Entry::Occupied(mut occupied) => {
                let mut next_usage = self.usage;
                next_usage.subtract(occupied.get());
                next_usage.admit(self.prepared.limits, &observation)?;
                self.usage = next_usage;
                observation.path = occupied.key().clone();
                occupied.insert(observation);
            }
            std::collections::btree_map::Entry::Vacant(vacant) => {
                let mut next_usage = self.usage;
                next_usage.admit(self.prepared.limits, &observation)?;
                self.usage = next_usage;
                vacant.insert(observation);
            }
        }
        Ok(())
    }

    /// Invalidate `exact` (a normalized relative path in [`PathKey`] byte spelling) and any
    /// retained entries beneath it.
    pub(super) fn invalidate_normalized_bytes(&mut self, exact: &[u8]) {
        if self.files.is_empty() {
            return;
        }
        let sep = std::path::MAIN_SEPARATOR as u8;
        debug_assert!(
            !exact.starts_with(&[sep]),
            "PythonDeclarations keys are root-relative paths"
        );
        if exact.is_empty() {
            self.files.clear();
            self.usage = PythonUsage::default();
            return;
        }
        self.remove_file_bytes(exact);
        let mut stack_buf = [0u8; 256];
        let heap_buf;
        let prefix: &[u8] = if exact.len() < stack_buf.len() {
            stack_buf[..exact.len()].copy_from_slice(exact);
            stack_buf[exact.len()] = sep;
            &stack_buf[..=exact.len()]
        } else {
            let mut owned = Vec::with_capacity(exact.len() + 1);
            owned.extend_from_slice(exact);
            owned.push(sep);
            heap_buf = owned;
            &heap_buf
        };
        let mut children = self
            .files
            .range::<[u8], _>((std::ops::Bound::Included(prefix), std::ops::Bound::Unbounded))
            .take_while(|(key, _)| key.bytes().starts_with(prefix))
            .peekable();
        if children.peek().is_none() {
            return;
        }
        let removed_keys: Vec<SharedPathKey> = children.map(|(key, _)| key.clone()).collect();
        for key in removed_keys {
            self.remove_file_bytes(key.bytes());
        }
    }

    pub(super) fn remove_file_bytes(&mut self, key_bytes: &[u8]) {
        if let Some((_, observation)) = self.files.remove_entry(key_bytes) {
            self.usage.subtract(&observation);
        }
    }

    #[cfg(test)]
    pub(super) fn file(
        &self,
        path: &Path,
        prepared: &PythonPreparation,
    ) -> Result<&PythonObservation, PythonRefusal> {
        if self.prepared.producer != prepared.producer
            || self.prepared.limits != prepared.limits
            || !Arc::ptr_eq(&self.prepared.lease, &prepared.lease)
        {
            return Err(PythonRefusal::Identity);
        }
        self.files.get(path_bytes(&normalized(path))).map(Box::as_ref).ok_or(PythonRefusal::Input)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use super::{
        AnalysisCandidate, AnalyzerId, AnalyzerVersion, EntryId, OptionsFingerprint,
        PythonAdmissionLimits, PythonDeclaration, PythonDeclarationKind, PythonDeclarations,
        PythonObservation, PythonProducer,
    };
    use crate::Attrs;

    #[test]
    fn commit_overwrite_shares_existing_map_key_allocation_with_replacement_observation() {
        let producer = PythonProducer::new(
            AnalyzerId("python-declarations-test"),
            AnalyzerVersion(1),
            OptionsFingerprint(1),
        );
        let limits = PythonAdmissionLimits::new(1024, 16, 4096, 8, 64);
        let mut store = PythonDeclarations::prepare(producer, limits);
        let prepared = store.preparation();

        let make_candidate = |rel: &str, revision: u64, size: u64| AnalysisCandidate {
            entry_id: EntryId::ROOT,
            revision,
            relative_path: PathBuf::from(rel),
            absolute_path: PathBuf::from("/root").join(rel),
            attrs: Attrs { size, ..Attrs::default() },
            classification: crate::classify::classify_path(Path::new(rel)),
            cached: None,
        };

        let first_source = b"def alpha():\n    pass\n";
        let first_decl =
            PythonDeclaration::new(PythonDeclarationKind::Function, None, 0, 22, 4, 9, 12);
        let first = PythonObservation::capture(
            prepared.clone(),
            &make_candidate("pkg/mod.py", 1, first_source.len() as u64),
            first_source,
            vec![first_decl],
        )
        .expect("capture first");
        store.commit(Box::new(first)).expect("commit first");

        let (initial_key, initial_obs) = store.files.iter().next().expect("stored entry");
        let initial_key_arc = Arc::clone(&initial_key.0);
        assert!(Arc::ptr_eq(&initial_key.0, &initial_obs.path.0));

        let second_source = b"def beta_longer():\n    return 1\n";
        let second_decl =
            PythonDeclaration::new(PythonDeclarationKind::Function, None, 0, 32, 4, 15, 18);
        let second = PythonObservation::capture(
            prepared.clone(),
            &make_candidate("pkg//mod.py", 2, second_source.len() as u64),
            second_source,
            vec![second_decl],
        )
        .expect("capture second");
        assert!(
            !Arc::ptr_eq(&initial_key_arc, &second.path.0),
            "fresh capture allocates its own path before commit"
        );
        store.commit(Box::new(second)).expect("commit replacement");

        assert_eq!(store.files.len(), 1);
        let (key, replaced) = store.files.iter().next().expect("replaced entry");
        assert!(
            Arc::ptr_eq(&key.0, &replaced.path.0),
            "map key and replacement observation share one Arc<Path>"
        );
        assert!(
            Arc::ptr_eq(&initial_key_arc, &key.0),
            "occupied map key allocation is retained on overwrite"
        );
        assert_eq!(replaced.source(), second_source);
        assert_eq!(replaced.revision, 2);
        assert_eq!(
            store.usage(),
            (
                1,
                1,
                second_source.len() + std::mem::size_of::<PythonDeclaration>() + "pkg/mod.py".len()
            )
        );
    }
}
