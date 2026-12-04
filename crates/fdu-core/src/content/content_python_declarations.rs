//! Private retained Python declaration admission, dormant until explicitly prepared.
//!
//! The private test worker adapters prepare this slot. Admission and invalidation
//! run at the ordinary content commit boundary. The class graph adapter also
//! admits authored class-base facts under a separate producer identity.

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

/// Identifies a fixed Python projection. Declaration capture records class, def,
/// and async def facts. The test graph producer also records class bases and
/// finite same-file binding outcomes. Changes to either projection use that
/// producer's version policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PythonProducer {
    pub analyzer: AnalyzerId,
    pub version: AnalyzerVersion,
    pub options: OptionsFingerprint,
}

/// Admission limits are identity, not a view truncation. No accepted prefix or
/// omitted-count claim is produced on refusal. Bytes count source, row storage and
/// path spelling, not allocator metadata, temporary validation memory, or RSS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PythonAdmissionLimits {
    pub source_bytes: usize,
    pub declarations: usize,
    pub retained_bytes: usize,
    pub retained_files: usize,
    pub retained_declarations: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PythonPreparation {
    producer: PythonProducer,
    limits: PythonAdmissionLimits,
    // Keeps an old worker from publishing after re-preparation, even for the same
    // producer and caps. The allocation also separates unrelated index instances.
    lease: Arc<()>,
}

#[cfg(test)]
impl PythonPreparation {
    pub(crate) fn producer(&self) -> PythonProducer {
        self.producer
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PythonRefusal {
    NotPrepared,
    Identity,
    Input,
    SourceBytes,
    Declarations,
    RetainedBytes,
    RetainedFiles,
    RetainedDeclarations,
    InvalidDeclaration,
    #[cfg(test)]
    Allocation,
    #[cfg(test)]
    Producer,
    #[cfg(test)]
    InvalidClassBase,
    #[cfg(test)]
    InvalidImportFacts,
    #[cfg(test)]
    SourceUnavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PythonDeclarationKind {
    Class,
    Function,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PythonDeclaration {
    pub kind: PythonDeclarationKind,
    pub owner: Option<u32>,
    pub start: u32,
    pub end: u32,
    pub name_start: u32,
    pub name_end: u32,
    pub header_end: u32,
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
/// slice. The only constructor runs inside the verified-read callback in tests.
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
        let mut owners = BTreeMap::new();
        for row in &self.payload.declarations {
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
                || owners.last_key_value().is_some_and(|(previous, _)| previous >= &row.start)
                || row
                    .owner
                    .is_some_and(|owner| owners.get(&owner).is_none_or(|end| *end < row.end))
            {
                return Err(PythonRefusal::InvalidDeclaration);
            }
            owners.insert(row.start, row.end);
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

    fn bytes(&self, path: &Path) -> Option<usize> {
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

    #[cfg(test)]
    pub(crate) fn capture(
        prepared: PythonPreparation,
        candidate: &AnalysisCandidate,
        source: &[u8],
        declarations: Vec<PythonDeclaration>,
    ) -> Result<Self, PythonRefusal> {
        Self::capture_projection(prepared, candidate, source, declarations, None)
    }

    #[cfg(test)]
    pub(crate) fn capture_projection(
        prepared: PythonPreparation,
        candidate: &AnalysisCandidate,
        source: &[u8],
        declarations: Vec<PythonDeclaration>,
        class_facts: Option<PythonClassFacts>,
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
                class_facts: class_facts.map(Box::new),
            }),
        };
        observed.validate()?;
        Ok(observed)
    }

    #[cfg(test)]
    pub(crate) fn source(&self) -> &[u8] {
        &self.payload.source
    }

    #[cfg(test)]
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PythonDeclarations {
    prepared: PythonPreparation,
    files: BTreeMap<PathBuf, Box<PythonObservation>>,
    bytes: usize,
    declarations: usize,
}

impl PythonDeclarations {
    #[cfg(test)]
    pub(super) fn prepare(producer: PythonProducer, limits: PythonAdmissionLimits) -> Self {
        Self {
            prepared: PythonPreparation { producer, limits, lease: Arc::new(()) },
            files: BTreeMap::new(),
            bytes: 0,
            declarations: 0,
        }
    }

    #[cfg(test)]
    pub(super) fn preparation(&self) -> PythonPreparation {
        self.prepared.clone()
    }

    #[cfg(test)]
    pub(super) fn usage(&self) -> (usize, usize, usize) {
        (self.files.len(), self.declarations, self.bytes)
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
        let bytes = observation.bytes(&path).ok_or(PythonRefusal::RetainedBytes)?;
        let limits = self.prepared.limits;
        if self.files.len() >= limits.retained_files {
            return Err(PythonRefusal::RetainedFiles);
        }
        let bytes = self.bytes.checked_add(bytes).ok_or(PythonRefusal::RetainedBytes)?;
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
        // The metrics commit removes the previous record before this call. A
        // refusal leaves that file unavailable, never a stale result or a prefix.
        debug_assert!(!self.files.contains_key(&path));
        self.bytes = bytes;
        self.declarations = declarations;
        self.files.insert(path, observation);
        Ok(())
    }

    pub(super) fn invalidate(&mut self, path: &Path) {
        self.files.retain(|file, observation| {
            if file.starts_with(path) {
                self.bytes -= observation.bytes(file).expect("admitted byte count fits");
                self.declarations -= observation.payload.declarations.len();
                false
            } else {
                true
            }
        });
    }

    pub(super) fn remove_file(&mut self, path: &Path) {
        if let Some((stored_path, observation)) = self.files.remove_entry(path) {
            self.bytes -= observation.bytes(&stored_path).expect("admitted byte count fits");
            self.declarations -= observation.payload.declarations.len();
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
