//! Explicit Python declaration admission over verified original source bytes.
//!
//! Production graph preparation owns its admitted facts independently of metrics.
//! The retained metric-slot proofs share the same validation and admission budget.
//! Class-base and import projections remain private test-only qualifications.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{AnalysisCandidate, AnalyzerId, AnalyzerVersion, OptionsFingerprint};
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

impl PythonDeclarationKind {
    fn from_prefix(prefix: &str) -> Option<Self> {
        // A syntax witness supplied by the qualified parser, not a replacement
        // parser. Whitespace may include a backslash-newline between keywords.
        if prefix.starts_with("class") {
            Some(Self::Class)
        } else if prefix.starts_with("async") {
            Some(Self::AsyncFunction)
        } else if prefix.starts_with("def") {
            Some(Self::Function)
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

#[derive(Debug, PartialEq, Eq)]
struct PythonPayload {
    source: Box<[u8]>,
    declarations: Box<[PythonDeclaration]>,
    #[cfg(test)]
    class_facts: Option<Box<PythonClassFacts>>,
}

/// Exact original bytes are retained with their offset witnesses for this bounded
/// slice. Constructors run inside the verified-read callback.
/// Sharing the immutable payload also avoids copying source on `Index::clone`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PythonObservation {
    prepared: PythonPreparation,
    entry: EntryId,
    revision: u64,
    fingerprint: Fingerprint,
    path: PathBuf,
    payload: Arc<PythonPayload>,
}

pub(crate) type PythonCapture = Result<PythonObservation, PythonRefusal>;

impl PythonObservation {
    pub(crate) fn validate_input(&self, candidate: &AnalysisCandidate) -> bool {
        candidate.classification.file_type.as_str() == "python"
            && self.entry == candidate.entry_id
            && self.revision == candidate.revision
            && self.fingerprint == candidate.attrs.fingerprint()
            && self.path == candidate.relative_path
            && u64::try_from(self.payload.source.len()).ok() == Some(candidate.attrs.size)
    }

    fn validate(&self) -> Result<(), PythonRefusal> {
        let limits = self.prepared.limits;
        if self.payload.source.len() > limits.source_bytes {
            return Err(PythonRefusal::SourceBytes);
        }
        if self.payload.declarations.len() > limits.declarations {
            return Err(PythonRefusal::Declarations);
        }
        let source = std::str::from_utf8(&self.payload.source)
            .map_err(|_| PythonRefusal::InvalidDeclaration)?;
        let mut previous_start = None;
        let mut enclosing: Vec<&PythonDeclaration> = Vec::new();
        for row in &self.payload.declarations {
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
                || parent.is_some_and(|parent| row.end > parent.end)
            {
                return Err(PythonRefusal::InvalidDeclaration);
            }
            previous_start = Some(row.start);
            enclosing.push(row);
        }
        #[cfg(test)]
        if let Some(facts) = &self.payload.class_facts {
            self.validate_class_bases(source, &facts.bases)?;
            if let Some(imports) = &facts.imports {
                imports.validate(
                    source,
                    &self.payload.declarations,
                    &facts.bases,
                    limits.declarations,
                )?;
            }
        }
        Ok(())
    }

    #[cfg(test)]
    fn validate_class_bases(
        &self,
        source: &str,
        bases: &[PythonClassBase],
    ) -> Result<(), PythonRefusal> {
        if bases.len() > self.prepared.limits.declarations {
            return Err(PythonRefusal::Declarations);
        }
        let classes: BTreeMap<_, _> = self
            .payload
            .declarations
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
                || previous.is_some_and(|prior| {
                    prior.class_start > base.class_start || prior.span.1 > start
                })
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

    pub(crate) fn bytes(&self, path: &Path) -> Option<usize> {
        let bytes = self
            .payload
            .declarations
            .len()
            .checked_mul(std::mem::size_of::<PythonDeclaration>())?
            .checked_add(self.payload.source.len())?
            .checked_add(self.path.as_os_str().as_encoded_bytes().len())?
            .checked_add(path.as_os_str().as_encoded_bytes().len())?;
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
        let mut original = Vec::new();
        original.try_reserve_exact(source.len()).map_err(|_| PythonRefusal::Allocation)?;
        original.extend_from_slice(source);
        let observed = Self {
            prepared,
            entry: candidate.entry_id,
            revision: candidate.revision,
            fingerprint: candidate.attrs.fingerprint(),
            path: candidate.relative_path.clone(),
            payload: Arc::new(PythonPayload {
                source: original.into_boxed_slice(),
                declarations: declarations.into_boxed_slice(),
                #[cfg(test)]
                class_facts: None,
            }),
        };
        observed.validate()?;
        Ok(observed)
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
        Arc::get_mut(&mut observed.payload)
            .expect("new observation is exclusively owned")
            .class_facts = class_facts.map(Box::new);
        observed.validate()?;
        Ok(observed)
    }

    pub(crate) fn source(&self) -> &[u8] {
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
        path: &Path,
    ) -> Result<(), PythonRefusal> {
        if self.files >= limits.retained_files {
            return Err(PythonRefusal::RetainedFiles);
        }
        let bytes = observation
            .bytes(path)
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PythonDeclarations {
    prepared: PythonPreparation,
    files: BTreeMap<PathBuf, Box<PythonObservation>>,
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
        path: PathBuf,
        observation: Box<PythonObservation>,
    ) -> Result<(), PythonRefusal> {
        if self.prepared.producer != observation.prepared.producer
            || self.prepared.limits != observation.prepared.limits
            || !Arc::ptr_eq(&self.prepared.lease, &observation.prepared.lease)
        {
            return Err(PythonRefusal::Identity);
        }
        observation.validate()?;
        self.usage.admit(self.prepared.limits, &observation, &path)?;
        // The metrics commit removes the previous record before this call. A
        // refusal leaves that file unavailable, never a stale result or a prefix.
        debug_assert!(!self.files.contains_key(&path));
        self.files.insert(path, observation);
        Ok(())
    }

    pub(super) fn invalidate(&mut self, path: &Path) {
        self.files.retain(|file, observation| {
            if file.starts_with(path) {
                self.usage.files -= 1;
                self.usage.bytes -= observation.bytes(file).expect("admitted byte count fits");
                self.usage.declarations -= observation.payload.declarations.len();
                false
            } else {
                true
            }
        });
    }

    pub(super) fn remove_file(&mut self, path: &Path) {
        if let Some((stored_path, observation)) = self.files.remove_entry(path) {
            self.usage.files -= 1;
            self.usage.bytes -= observation.bytes(&stored_path).expect("admitted byte count fits");
            self.usage.declarations -= observation.payload.declarations.len();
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
        self.files.get(path).map(Box::as_ref).ok_or(PythonRefusal::Input)
    }
}
