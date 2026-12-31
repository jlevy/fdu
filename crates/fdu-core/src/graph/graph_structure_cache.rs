//! Versioned `ContentUnit::Structure` per-unit sidecar cache (`<key>.structure.analysis.bin`).
//!
//! Persists deterministic, per-file code-structure outcomes inside `fdu.cache/4`'s
//! per-unit sidecar layout so warm `write_graph` runs skip body reads and AST parses for
//! unchanged files while preserving verified-read safety, pre-allocation decode bounds,
//! safe filtered merges, owner-only atomic publication, and full cache clearing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::cache::CachePaths;
use crate::content::{
    AnalysisSet, ContentUnit, SIDECAR_FORMAT_VERSION, SIDECAR_MAGIC, SIDECAR_TRAILER,
    check_sidecar_integrity, decode_sidecar_os_string, put_sidecar_fingerprint,
    put_sidecar_identity, read_sidecar_fingerprint, read_sidecar_identity, read_sidecar_image,
    sidecar_path_stays_inside_root,
};
use crate::structure::{
    ByteSpan, EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineSpan, RelationKind,
    StructureEntity, StructureLanguage, StructureRelation,
};
use crate::{EntryKind, Error, Fingerprint, Index, Result};

/// Largest encoded structure sidecar read or written (matches `content_cache::MAX_CACHE_BYTES`).
const MAX_CACHE_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum number of per-file records stored in one structure sidecar.
const MAX_RECORDS: u64 = 1_000_000;
/// Maximum cumulative decoded in-memory bytes allocated while decoding one sidecar.
const MAX_DECODED_BYTES: usize = 512 * 1024 * 1024;
/// Maximum path bytes in one record.
const MAX_PATH_BYTES: usize = 1024 * 1024;
/// Maximum producer identifier bytes in one record.
const MAX_PRODUCER_ID_BYTES: usize = 128;
/// Maximum entity count allowed in one cached file record.
const MAX_ENTITIES_PER_FILE: usize = 100_000;
/// Maximum relation count allowed in one cached file record.
const MAX_RELATIONS_PER_FILE: usize = 100_000;
/// Maximum modifiers allowed on one cached entity.
const MAX_MODIFIERS_PER_ENTITY: usize = 64;
/// Maximum UTF-8 bytes of one entity name.
const MAX_NAME_BYTES: usize = 64 * 1024;
/// Maximum UTF-8 bytes of one modifier keyword.
const MAX_MODIFIER_BYTES: usize = 128;
/// Maximum UTF-8 bytes of one relation target string.
const MAX_TARGET_BYTES: usize = 64 * 1024;
/// Maximum cumulative relation target bytes in one cached file record.
const MAX_FILE_TARGET_BYTES: usize = 4 * 1024 * 1024;
/// Maximum UTF-8 bytes of one deterministic refusal/parse-error reason string.
const MAX_REASON_BYTES: usize = 1024;
/// Minimum encoded wire bytes for one structure record (path len + 40-byte fp + lang +
/// producer len + producer ver + 24-byte policy + outcome tag).
const MIN_RECORD_WIRE_BYTES: usize = 4 + 40 + 1 + 4 + 2 + 24 + 1;
/// Minimum encoded wire bytes for one entity (kind + parent + name len + 4*u64 spans + 2*u32 lines + mod count).
const MIN_ENTITY_WIRE_BYTES: usize = 1 + 4 + 4 + 32 + 8 + 2;
/// Minimum encoded wire bytes for one relation (kind + source + target len + 2*u64 span).
const MIN_RELATION_WIRE_BYTES: usize = 1 + 4 + 4 + 16;

/// Bounds governing decoding of untrusted structure sidecar bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DecodeLimits {
    pub(crate) cache_bytes: u64,
    pub(crate) records: u64,
    pub(crate) decoded_bytes: usize,
    pub(crate) entities_per_file: usize,
    pub(crate) relations_per_file: usize,
    pub(crate) modifiers_per_entity: usize,
    pub(crate) name_bytes: usize,
    pub(crate) target_bytes: usize,
    pub(crate) file_target_bytes: usize,
    pub(crate) reason_bytes: usize,
}

impl DecodeLimits {
    pub(crate) const SHIPPED: Self = Self {
        cache_bytes: MAX_CACHE_BYTES,
        records: MAX_RECORDS,
        decoded_bytes: MAX_DECODED_BYTES,
        entities_per_file: MAX_ENTITIES_PER_FILE,
        relations_per_file: MAX_RELATIONS_PER_FILE,
        modifiers_per_entity: MAX_MODIFIERS_PER_ENTITY,
        name_bytes: MAX_NAME_BYTES,
        target_bytes: MAX_TARGET_BYTES,
        file_target_bytes: MAX_FILE_TARGET_BYTES,
        reason_bytes: MAX_REASON_BYTES,
    };
}

/// Per-file extraction policy included in each record's cache key.
///
/// Cumulative run caps (`max_total_files`, `max_total_entities`, `max_total_relations`)
/// are deliberately excluded here and enforced at emission time identically across hits
/// and misses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StructurePerFilePolicy {
    pub(crate) file_bytes: u64,
    pub(crate) entities_per_file: u64,
    pub(crate) relations_per_file: u64,
}

impl StructurePerFilePolicy {
    pub(crate) fn from_limits(limits: &ExtractionLimits) -> Self {
        Self {
            file_bytes: u64::try_from(limits.max_file_bytes).unwrap_or(u64::MAX),
            entities_per_file: u64::try_from(limits.max_entities_per_file).unwrap_or(u64::MAX),
            relations_per_file: u64::try_from(limits.max_relations_per_file).unwrap_or(u64::MAX),
        }
    }
}

/// Identity key for one deterministic per-file cached structure record.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StructureRecordKey {
    pub(crate) relative_path: PathBuf,
    pub(crate) language: StructureLanguage,
    pub(crate) producer_id: String,
    pub(crate) producer_version: u16,
    pub(crate) policy: StructurePerFilePolicy,
}

/// Deterministic per-file extraction outcome eligible for persistence.
///
/// Excludes transient I/O errors (`FileOutcome::IoError`), `Inapplicable`, and run-level
/// cumulative truncation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CachedStructureOutcome {
    Admitted(FileStructure),
    Unsupported(String),
    Capped(String),
    ParseError(String),
}

impl CachedStructureOutcome {
    /// Convert a per-file extraction outcome into a cacheable value, returning `None` for
    /// non-cacheable transient or inapplicable outcomes.
    pub(crate) fn from_file_outcome(outcome: &FileOutcome) -> Option<Self> {
        match outcome {
            FileOutcome::Admitted(structure) => Some(Self::Admitted(structure.clone())),
            FileOutcome::Unsupported(msg) => Some(Self::Unsupported(msg.clone())),
            FileOutcome::Capped(msg) => Some(Self::Capped(msg.clone())),
            FileOutcome::ParseError(msg) => Some(Self::ParseError(msg.clone())),
            FileOutcome::IoError(_) | FileOutcome::Inapplicable => None,
        }
    }

    pub(crate) fn to_file_outcome(&self) -> FileOutcome {
        match self {
            Self::Admitted(structure) => FileOutcome::Admitted(structure.clone()),
            Self::Unsupported(msg) => FileOutcome::Unsupported(msg.clone()),
            Self::Capped(msg) => FileOutcome::Capped(msg.clone()),
            Self::ParseError(msg) => FileOutcome::ParseError(msg.clone()),
        }
    }
}

/// One decoded record pairing its full 40-byte [`Fingerprint`] with its deterministic outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CachedStructureRecord {
    pub(crate) fingerprint: Fingerprint,
    pub(crate) outcome: CachedStructureOutcome,
}

/// Read-only in-memory view of one root's loaded `ContentUnit::Structure` sidecar.
#[derive(Debug, Default)]
pub(crate) struct StructureCacheStore {
    records: HashMap<StructureRecordKey, CachedStructureRecord>,
}

impl StructureCacheStore {
    /// Load and validate `<key>.structure.analysis.bin` beside `snapshot_path` for `index`.
    ///
    /// Fails closed on any absent, foreign, mismatched-identity, corrupt, or over-budget
    /// sidecar by returning an empty store.
    pub(crate) fn load(index: &Index, snapshot_path: &Path) -> Self {
        let sidecar = CachePaths::from_metadata(snapshot_path).analysis(ContentUnit::Structure);
        let Ok(Some(image)) = read_sidecar_image(&sidecar) else {
            return Self::default();
        };
        Self::decode_image(index, &image, DecodeLimits::SHIPPED).unwrap_or_default()
    }

    /// Decode an untrusted sidecar byte image under explicit bounds, failing closed on any
    /// corruption, invalid reference, invalid span, or budget breach before allocating.
    pub(crate) fn decode_image(index: &Index, image: &[u8], limits: DecodeLimits) -> Option<Self> {
        if u64::try_from(image.len()).unwrap_or(u64::MAX) > limits.cache_bytes {
            return None;
        }
        let payload = check_sidecar_integrity(image)?;
        let mut reader = SliceReader::new(payload.get(SIDECAR_MAGIC.len()..)?);
        if reader.u32()? != SIDECAR_FORMAT_VERSION {
            return None;
        }
        let engine = reader.u64()?;
        if reader.u8()? != crate::snapshot::path_encoding() {
            return None;
        }
        let stored_identity = read_sidecar_identity(&mut reader.remaining, engine)?;
        let wanted_identity = index.content_identity(AnalysisSet::STRUCTURE_ONLY);
        if stored_identity != wanted_identity {
            return None;
        }
        let root_bytes = reader.slice(MAX_PATH_BYTES)?;
        let root = PathBuf::from(decode_sidecar_os_string(root_bytes)?);
        if root.as_os_str() != index.root_path().as_os_str() {
            return None;
        }
        let record_count_u64 = reader.u64()?;
        if record_count_u64 > limits.records {
            return None;
        }
        let record_count = usize::try_from(record_count_u64).ok()?;
        let min_payload = record_count.checked_mul(MIN_RECORD_WIRE_BYTES)?;
        if min_payload > reader.remaining.len() {
            return None;
        }
        let mut budget = DecodeBudget::new(limits.decoded_bytes);
        let entry_overhead = std::mem::size_of::<(StructureRecordKey, CachedStructureRecord)>();
        budget.reserve(record_count.checked_mul(entry_overhead)?)?;

        let mut records = HashMap::with_capacity(record_count);
        for _ in 0..record_count {
            let (key, record) = decode_record(&mut reader, &mut budget, limits)?;
            records.insert(key, record);
        }
        if !reader.remaining.is_empty() {
            return None;
        }
        Some(Self { records })
    }

    /// Look up a cached deterministic outcome matching exact native path, full 40-byte
    /// [`Fingerprint`], dialect, producer `(id, version)`, and per-file policy.
    pub(crate) fn get(
        &self,
        key: &StructureRecordKey,
        fingerprint: Fingerprint,
    ) -> Option<&CachedStructureOutcome> {
        self.records
            .get(key)
            .filter(|entry| entry.fingerprint == fingerprint)
            .map(|entry| &entry.outcome)
    }

    /// Number of valid records held by this store.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.records.len()
    }

    /// Safely merge `updates` into existing valid records on disk for `index`, preserving
    /// unrelated valid records untouched by filtered or language-narrowed exports, pruning
    /// provably stale records whose file changed or disappeared in `index`, and publishing
    /// `<key>.structure.analysis.bin` atomically with owner-only permissions.
    pub(crate) fn save_merged(
        &self,
        index: &Index,
        snapshot_path: &Path,
        updates: Vec<(StructureRecordKey, Fingerprint, CachedStructureOutcome)>,
    ) -> Result<()> {
        if updates.is_empty() {
            return Ok(());
        }
        // Start from the freshest valid on-disk store if one exists, falling back to what
        // this capture loaded, so concurrent or filtered runs preserve unrelated records.
        let on_disk = Self::load(index, snapshot_path);
        let mut merged =
            if on_disk.records.is_empty() { self.records.clone() } else { on_disk.records };

        // Keep only records whose file still exists as a regular file in `index` with the
        // exact same 40-byte fingerprint (pruning deleted or modified files while keeping
        // all unrelated valid files untouched by a filtered or language-narrowed export).
        merged.retain(|key, entry| {
            let Some(id) = index.lookup(&key.relative_path) else {
                return false;
            };
            index.kind_of(id) == Some(EntryKind::File)
                && index.attrs_of(id).is_some_and(|attrs| attrs.fingerprint() == entry.fingerprint)
        });

        for (key, fingerprint, outcome) in updates {
            merged.insert(key, CachedStructureRecord { fingerprint, outcome });
        }

        let Some(image) = encode_store(index, &merged, DecodeLimits::SHIPPED)? else {
            // Over size/record bound: leave any existing valid sidecar untouched.
            return Ok(());
        };
        let paths = CachePaths::from_metadata(snapshot_path);
        crate::snapshot::write_atomically(&paths.analysis(ContentUnit::Structure), &image)?;
        // Pair with the root's metadata snapshot when absent so cache_status and clear_cache
        // report the sidecar as Current rather than OrphanedContent.
        if !snapshot_path.exists() {
            crate::snapshot::save(index, snapshot_path)?;
        }
        Ok(())
    }
}

/// Byte budget enforced strictly before allocations while decoding untrusted sidecar images.
struct DecodeBudget {
    remaining: usize,
}

impl DecodeBudget {
    const fn new(limit: usize) -> Self {
        Self { remaining: limit }
    }

    fn reserve(&mut self, bytes: usize) -> Option<()> {
        self.remaining = self.remaining.checked_sub(bytes)?;
        Some(())
    }
}

struct SliceReader<'a> {
    remaining: &'a [u8],
}

impl<'a> SliceReader<'a> {
    const fn new(remaining: &'a [u8]) -> Self {
        Self { remaining }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.remaining.split_at_checked(count)?;
        self.remaining = tail;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn slice(&mut self, max: usize) -> Option<&'a [u8]> {
        let len = usize::try_from(self.u32()?).ok()?;
        if len > max {
            return None;
        }
        self.take(len)
    }

    fn utf8_string(&mut self, max: usize, budget: &mut DecodeBudget) -> Option<String> {
        let bytes = self.slice(max)?;
        let text = std::str::from_utf8(bytes).ok()?;
        budget.reserve(text.len())?;
        Some(text.to_owned())
    }
}

fn encode_store(
    index: &Index,
    records: &HashMap<StructureRecordKey, CachedStructureRecord>,
    limits: DecodeLimits,
) -> Result<Option<Vec<u8>>> {
    let record_count = u64::try_from(records.len())
        .map_err(|_| Error::Snapshot("structure sidecar record count overflow".into()))?;
    if record_count > limits.records {
        return Ok(None);
    }
    let footer = u64::try_from(4 + SIDECAR_TRAILER.len()).expect("small footer");
    let identity = index.content_identity(AnalysisSet::STRUCTURE_ONLY);

    let mut buffer = Vec::new();
    buffer.extend_from_slice(SIDECAR_MAGIC);
    buffer.extend_from_slice(&SIDECAR_FORMAT_VERSION.to_le_bytes());
    buffer.extend_from_slice(&identity.entries.engine.to_le_bytes());
    buffer.push(crate::snapshot::path_encoding());
    put_sidecar_identity(&mut buffer, &identity)?;
    crate::snapshot::put_os_str(&mut buffer, index.root_path().as_os_str())?;
    buffer.extend_from_slice(&record_count.to_le_bytes());

    // Emit records in deterministic order by native path + dialect + producer + policy so
    // identical inputs produce identical sidecar bytes.
    let mut ordered: Vec<(&StructureRecordKey, &CachedStructureRecord)> = records.iter().collect();
    ordered.sort_by(|(a, _), (b, _)| {
        a.relative_path
            .as_os_str()
            .as_encoded_bytes()
            .cmp(b.relative_path.as_os_str().as_encoded_bytes())
            .then_with(|| a.language.cmp(&b.language))
            .then_with(|| a.producer_id.cmp(&b.producer_id))
            .then_with(|| a.producer_version.cmp(&b.producer_version))
            .then_with(|| a.policy.file_bytes.cmp(&b.policy.file_bytes))
            .then_with(|| a.policy.entities_per_file.cmp(&b.policy.entities_per_file))
            .then_with(|| a.policy.relations_per_file.cmp(&b.policy.relations_per_file))
    });

    for (key, record) in ordered {
        if !encode_record(&mut buffer, key, record, limits)? {
            return Ok(None);
        }
        if u64::try_from(buffer.len()).unwrap_or(u64::MAX).saturating_add(footer)
            > limits.cache_bytes
        {
            return Ok(None);
        }
    }

    let checksum = crate::snapshot::crc32c(&buffer);
    buffer.extend_from_slice(&checksum.to_le_bytes());
    buffer.extend_from_slice(SIDECAR_TRAILER);
    Ok(Some(buffer))
}

fn encode_record(
    buffer: &mut Vec<u8>,
    key: &StructureRecordKey,
    record: &CachedStructureRecord,
    limits: DecodeLimits,
) -> Result<bool> {
    if key.producer_id.len() > MAX_PRODUCER_ID_BYTES {
        return Ok(false);
    }
    crate::snapshot::put_os_str(buffer, key.relative_path.as_os_str())?;
    put_sidecar_fingerprint(buffer, record.fingerprint);
    buffer.push(language_code(key.language));
    put_str(buffer, &key.producer_id)?;
    buffer.extend_from_slice(&key.producer_version.to_le_bytes());
    buffer.extend_from_slice(&key.policy.file_bytes.to_le_bytes());
    buffer.extend_from_slice(&key.policy.entities_per_file.to_le_bytes());
    buffer.extend_from_slice(&key.policy.relations_per_file.to_le_bytes());

    match &record.outcome {
        CachedStructureOutcome::Admitted(structure) => {
            if structure.entities.len() > limits.entities_per_file
                || structure.relations.len() > limits.relations_per_file
            {
                return Ok(false);
            }
            buffer.push(0);
            let entity_count = u32::try_from(structure.entities.len())
                .map_err(|_| Error::Snapshot("entity count overflow".into()))?;
            buffer.extend_from_slice(&entity_count.to_le_bytes());
            for entity in &structure.entities {
                if entity.name.len() > limits.name_bytes
                    || entity.modifiers.len() > limits.modifiers_per_entity
                {
                    return Ok(false);
                }
                buffer.push(entity_kind_code(entity.kind));
                let parent_code = match entity.parent {
                    None => u32::MAX,
                    Some(idx) => {
                        let code = u32::try_from(idx)
                            .map_err(|_| Error::Snapshot("entity parent overflow".into()))?;
                        if code == u32::MAX {
                            return Ok(false);
                        }
                        code
                    }
                };
                buffer.extend_from_slice(&parent_code.to_le_bytes());
                put_str(buffer, &entity.name)?;
                put_byte_span(buffer, entity.byte_span);
                put_byte_span(buffer, entity.name_span);
                buffer.extend_from_slice(&entity.line_span.start.to_le_bytes());
                buffer.extend_from_slice(&entity.line_span.end.to_le_bytes());
                let mod_count = u16::try_from(entity.modifiers.len())
                    .map_err(|_| Error::Snapshot("modifier count overflow".into()))?;
                buffer.extend_from_slice(&mod_count.to_le_bytes());
                for modifier in &entity.modifiers {
                    if modifier.len() > MAX_MODIFIER_BYTES {
                        return Ok(false);
                    }
                    put_str(buffer, modifier)?;
                }
            }
            let rel_count = u32::try_from(structure.relations.len())
                .map_err(|_| Error::Snapshot("relation count overflow".into()))?;
            buffer.extend_from_slice(&rel_count.to_le_bytes());
            let mut file_target_bytes = 0usize;
            for rel in &structure.relations {
                file_target_bytes = file_target_bytes.saturating_add(rel.target.len());
                if rel.target.len() > limits.target_bytes
                    || file_target_bytes > limits.file_target_bytes
                {
                    return Ok(false);
                }
                buffer.push(relation_kind_code(rel.kind));
                let source_code = match rel.source {
                    None => u32::MAX,
                    Some(idx) => {
                        let code = u32::try_from(idx)
                            .map_err(|_| Error::Snapshot("relation source overflow".into()))?;
                        if code == u32::MAX {
                            return Ok(false);
                        }
                        code
                    }
                };
                buffer.extend_from_slice(&source_code.to_le_bytes());
                put_str(buffer, &rel.target)?;
                put_byte_span(buffer, rel.byte_span);
            }
        }
        CachedStructureOutcome::Unsupported(msg) => {
            buffer.push(1);
            put_truncated_str(buffer, msg, limits.reason_bytes)?;
        }
        CachedStructureOutcome::Capped(msg) => {
            buffer.push(2);
            put_truncated_str(buffer, msg, limits.reason_bytes)?;
        }
        CachedStructureOutcome::ParseError(msg) => {
            buffer.push(3);
            put_truncated_str(buffer, msg, limits.reason_bytes)?;
        }
    }
    Ok(true)
}

fn decode_record(
    reader: &mut SliceReader<'_>,
    budget: &mut DecodeBudget,
    limits: DecodeLimits,
) -> Option<(StructureRecordKey, CachedStructureRecord)> {
    let path_bytes = reader.slice(MAX_PATH_BYTES)?;
    budget.reserve(path_bytes.len())?;
    let relative_path = PathBuf::from(decode_sidecar_os_string(path_bytes)?);
    if relative_path.as_os_str().is_empty() || !sidecar_path_stays_inside_root(&relative_path) {
        return None;
    }
    let fingerprint = read_sidecar_fingerprint(&mut reader.remaining)?;
    let language = decode_language(reader.u8()?)?;
    let producer_id = reader.utf8_string(MAX_PRODUCER_ID_BYTES, budget)?;
    if producer_id.is_empty() {
        return None;
    }
    let producer_version = reader.u16()?;
    let policy = StructurePerFilePolicy {
        file_bytes: reader.u64()?,
        entities_per_file: reader.u64()?,
        relations_per_file: reader.u64()?,
    };
    let outcome = decode_outcome(reader, budget, limits, language, fingerprint, policy)?;
    let key = StructureRecordKey { relative_path, language, producer_id, producer_version, policy };
    Some((key, CachedStructureRecord { fingerprint, outcome }))
}

fn decode_outcome(
    reader: &mut SliceReader<'_>,
    budget: &mut DecodeBudget,
    limits: DecodeLimits,
    language: StructureLanguage,
    fingerprint: Fingerprint,
    policy: StructurePerFilePolicy,
) -> Option<CachedStructureOutcome> {
    match reader.u8()? {
        0 => {
            let entity_count = usize::try_from(reader.u32()?).ok()?;
            if entity_count > limits.entities_per_file
                || u64::try_from(entity_count).unwrap_or(u64::MAX) > policy.entities_per_file
            {
                return None;
            }
            if entity_count.checked_mul(MIN_ENTITY_WIRE_BYTES)? > reader.remaining.len() {
                return None;
            }
            budget.reserve(entity_count.checked_mul(std::mem::size_of::<StructureEntity>())?)?;
            let mut entities = Vec::with_capacity(entity_count);
            for idx in 0..entity_count {
                let kind = decode_entity_kind(reader.u8()?)?;
                let parent_raw = reader.u32()?;
                let parent = if parent_raw == u32::MAX {
                    None
                } else {
                    let parent_idx = usize::try_from(parent_raw).ok()?;
                    if parent_idx >= idx {
                        return None;
                    }
                    Some(parent_idx)
                };
                let name = reader.utf8_string(limits.name_bytes, budget)?;
                let byte_span = decode_byte_span(reader, fingerprint.size)?;
                let name_span = decode_byte_span(reader, fingerprint.size)?;
                let line_start = reader.u32()?;
                let line_end = reader.u32()?;
                if line_start == 0 || line_start > line_end {
                    return None;
                }
                let mod_count = usize::from(reader.u16()?);
                if mod_count > limits.modifiers_per_entity
                    || mod_count.checked_mul(4)? > reader.remaining.len()
                {
                    return None;
                }
                budget.reserve(mod_count.checked_mul(std::mem::size_of::<String>())?)?;
                let mut modifiers = Vec::with_capacity(mod_count);
                for _ in 0..mod_count {
                    modifiers.push(reader.utf8_string(MAX_MODIFIER_BYTES, budget)?);
                }
                entities.push(StructureEntity::new(
                    kind,
                    name,
                    parent,
                    byte_span,
                    name_span,
                    LineSpan::new(line_start, line_end),
                    modifiers,
                ));
            }

            let rel_count = usize::try_from(reader.u32()?).ok()?;
            if rel_count > limits.relations_per_file
                || u64::try_from(rel_count).unwrap_or(u64::MAX) > policy.relations_per_file
            {
                return None;
            }
            if rel_count.checked_mul(MIN_RELATION_WIRE_BYTES)? > reader.remaining.len() {
                return None;
            }
            budget.reserve(rel_count.checked_mul(std::mem::size_of::<StructureRelation>())?)?;
            let mut relations = Vec::with_capacity(rel_count);
            let mut file_target_bytes = 0usize;
            for _ in 0..rel_count {
                let kind = decode_relation_kind(reader.u8()?)?;
                let source_raw = reader.u32()?;
                let source = if source_raw == u32::MAX {
                    None
                } else {
                    let source_idx = usize::try_from(source_raw).ok()?;
                    if source_idx >= entity_count {
                        return None;
                    }
                    Some(source_idx)
                };
                let target = reader.utf8_string(limits.target_bytes, budget)?;
                file_target_bytes = file_target_bytes.checked_add(target.len())?;
                if file_target_bytes > limits.file_target_bytes {
                    return None;
                }
                let byte_span = decode_byte_span(reader, fingerprint.size)?;
                relations.push(StructureRelation::new(kind, source, target, byte_span));
            }
            Some(CachedStructureOutcome::Admitted(FileStructure::new(
                language, entities, relations,
            )))
        }
        1 => Some(CachedStructureOutcome::Unsupported(
            reader.utf8_string(limits.reason_bytes, budget)?,
        )),
        2 => Some(CachedStructureOutcome::Capped(reader.utf8_string(limits.reason_bytes, budget)?)),
        3 => Some(CachedStructureOutcome::ParseError(
            reader.utf8_string(limits.reason_bytes, budget)?,
        )),
        _ => None,
    }
}

fn put_str(buffer: &mut Vec<u8>, text: &str) -> Result<()> {
    let len = u32::try_from(text.len())
        .map_err(|_| Error::Snapshot("structure sidecar string length overflow".into()))?;
    buffer.extend_from_slice(&len.to_le_bytes());
    buffer.extend_from_slice(text.as_bytes());
    Ok(())
}

fn put_truncated_str(buffer: &mut Vec<u8>, text: &str, max_bytes: usize) -> Result<()> {
    if text.len() <= max_bytes {
        return put_str(buffer, text);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    put_str(buffer, &text[..end])
}

fn put_byte_span(buffer: &mut Vec<u8>, span: ByteSpan) {
    let start = u64::try_from(span.start).unwrap_or(u64::MAX);
    let end = u64::try_from(span.end).unwrap_or(u64::MAX);
    buffer.extend_from_slice(&start.to_le_bytes());
    buffer.extend_from_slice(&end.to_le_bytes());
}

fn decode_byte_span(reader: &mut SliceReader<'_>, file_size: u64) -> Option<ByteSpan> {
    let start = reader.u64()?;
    let end = reader.u64()?;
    if start > end || end > file_size {
        return None;
    }
    let start = usize::try_from(start).ok()?;
    let end = usize::try_from(end).ok()?;
    Some(ByteSpan::new(start, end))
}

const fn language_code(language: StructureLanguage) -> u8 {
    match language {
        StructureLanguage::Python => 0,
        StructureLanguage::JavaScript => 1,
        StructureLanguage::Jsx => 2,
        StructureLanguage::TypeScript => 3,
        StructureLanguage::Tsx => 4,
        StructureLanguage::Rust => 5,
        StructureLanguage::Lean => 6,
    }
}

const fn decode_language(code: u8) -> Option<StructureLanguage> {
    match code {
        0 => Some(StructureLanguage::Python),
        1 => Some(StructureLanguage::JavaScript),
        2 => Some(StructureLanguage::Jsx),
        3 => Some(StructureLanguage::TypeScript),
        4 => Some(StructureLanguage::Tsx),
        5 => Some(StructureLanguage::Rust),
        6 => Some(StructureLanguage::Lean),
        _ => None,
    }
}

const fn entity_kind_code(kind: EntityKind) -> u8 {
    match kind {
        EntityKind::Namespace => 0,
        EntityKind::Class => 1,
        EntityKind::Interface => 2,
        EntityKind::Trait => 3,
        EntityKind::Struct => 4,
        EntityKind::Enum => 5,
        EntityKind::Union => 6,
        EntityKind::TypeAlias => 7,
        EntityKind::Impl => 8,
        EntityKind::Function => 9,
        EntityKind::Method => 10,
        EntityKind::Constructor => 11,
        EntityKind::Field => 12,
        EntityKind::Constant => 13,
    }
}

const fn decode_entity_kind(code: u8) -> Option<EntityKind> {
    match code {
        0 => Some(EntityKind::Namespace),
        1 => Some(EntityKind::Class),
        2 => Some(EntityKind::Interface),
        3 => Some(EntityKind::Trait),
        4 => Some(EntityKind::Struct),
        5 => Some(EntityKind::Enum),
        6 => Some(EntityKind::Union),
        7 => Some(EntityKind::TypeAlias),
        8 => Some(EntityKind::Impl),
        9 => Some(EntityKind::Function),
        10 => Some(EntityKind::Method),
        11 => Some(EntityKind::Constructor),
        12 => Some(EntityKind::Field),
        13 => Some(EntityKind::Constant),
        _ => None,
    }
}

const fn relation_kind_code(kind: RelationKind) -> u8 {
    match kind {
        RelationKind::Imports => 0,
        RelationKind::Inherits => 1,
        RelationKind::Implements => 2,
        RelationKind::TypeRef => 3,
    }
}

const fn decode_relation_kind(code: u8) -> Option<RelationKind> {
    match code {
        0 => Some(RelationKind::Imports),
        1 => Some(RelationKind::Inherits),
        2 => Some(RelationKind::Implements),
        3 => Some(RelationKind::TypeRef),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::SystemTime;

    use super::*;
    use crate::cache::{CacheState, ContentState, SidecarUnit, cache_status, clear_cache};
    use crate::query::{AxisNames, Delivery, Request, RequestSpec, RootsRequest};
    use crate::{CachePolicy, prepare_capture};

    fn test_capture(root: &Path, cache_dir: &Path) -> crate::PreparedCapture {
        let spec = RequestSpec::new(root);
        let req = Request::build(&spec, SystemTime::UNIX_EPOCH, &AxisNames::FLAGS).expect("req");
        let mut delivery = Delivery::new(CachePolicy::On, None);
        delivery.cache_dir = Some(cache_dir.to_path_buf());
        let roots = RootsRequest::resolve(&[root.to_path_buf()], req, &delivery).expect("roots");
        let mut cap = prepare_capture(&roots, &delivery).expect("capture");
        cap.take_pending_save().join().expect("save");
        cap
    }

    #[test]
    fn structure_sidecar_round_trip_status_and_clearing() {
        let dir = tempfile::tempdir().expect("dir");
        let cache = tempfile::tempdir().expect("cache");
        fs::write(dir.path().join("app.py"), "def hello():\n    return 1\n").expect("write");

        let cap = test_capture(dir.path(), cache.path());
        let index = cap.indexes().next().expect("index");
        let snap = cap.root_cache_path(0).expect("snapshot path");
        let id = index.lookup(Path::new("app.py")).expect("id");
        let fp = index.attrs_of(id).expect("attrs").fingerprint();

        let policy = StructurePerFilePolicy::from_limits(&ExtractionLimits::default());
        let key = StructureRecordKey {
            relative_path: PathBuf::from("app.py"),
            language: StructureLanguage::Python,
            producer_id: "ruff-python".to_owned(),
            producer_version: 1,
            policy,
        };
        let structure = FileStructure::new(
            StructureLanguage::Python,
            vec![StructureEntity::new(
                EntityKind::Function,
                "secret_symbol_name",
                None,
                ByteSpan::new(0, 12),
                ByteSpan::new(4, 9),
                LineSpan::new(1, 2),
                vec!["async".to_owned()],
            )],
            vec![StructureRelation::new(
                RelationKind::Imports,
                None,
                "private.internal.mod",
                ByteSpan::new(0, 5),
            )],
        );
        let outcome = CachedStructureOutcome::Admitted(structure);

        let store = StructureCacheStore::default();
        store
            .save_merged(index, snap, vec![(key.clone(), fp, outcome.clone())])
            .expect("save structure sidecar");

        let sidecar_path = CachePaths::from_metadata(snap).analysis(ContentUnit::Structure);
        assert!(sidecar_path.exists());

        // Owner-only permissions (0600) on Unix.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&sidecar_path).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "structure sidecar must be owner-only private storage");
        }

        // fdu.cache/4 cache_status recognizes `<key>.structure.analysis.bin` as Current!
        let status = cache_status(snap).expect("cache_status");
        assert!(matches!(status.state, CacheState::Current(_)));
        let found = status
            .content
            .iter()
            .find(|c| c.unit == Some(SidecarUnit::Known(ContentUnit::Structure)))
            .expect("structure unit listed in cache_status");
        let ContentState::Current(info) = &found.state else {
            panic!("expected Current structure sidecar, got {:?}", found.state);
        };
        assert_eq!(info.records, 1);

        // Reloads and matches exact full Fingerprint including dev!
        let reloaded = StructureCacheStore::load(index, snap);
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded.get(&key, fp), Some(&outcome));

        // Changing `dev` alone misses!
        let different_dev = Fingerprint { dev: fp.dev.wrapping_add(1), ..fp };
        assert_eq!(reloaded.get(&key, different_dev), None);

        // Changing `inode`, `size`, `mtime_ns`, or `ctime_ns` alone misses!
        assert_eq!(reloaded.get(&key, Fingerprint { inode: fp.inode.wrapping_add(1), ..fp }), None);
        assert_eq!(reloaded.get(&key, Fingerprint { size: fp.size + 1, ..fp }), None);
        assert_eq!(reloaded.get(&key, Fingerprint { mtime_ns: fp.mtime_ns + 1, ..fp }), None);
        assert_eq!(reloaded.get(&key, Fingerprint { ctime_ns: fp.ctime_ns + 1, ..fp }), None);

        // Clearing removes `<key>.structure.analysis.bin` (symbols and import targets gone!).
        assert!(clear_cache(snap).expect("clear"));
        assert!(!sidecar_path.exists());
    }

    #[test]
    fn corrupt_oversized_and_invalid_reference_images_fail_closed_before_allocating() {
        let dir = tempfile::tempdir().expect("dir");
        let cache = tempfile::tempdir().expect("cache");
        fs::write(dir.path().join("a.py"), "def a(): pass\n").expect("write");

        let cap = test_capture(dir.path(), cache.path());
        let index = cap.indexes().next().expect("index");
        let id = index.lookup(Path::new("a.py")).expect("id");
        let fp = index.attrs_of(id).expect("attrs").fingerprint();

        let policy = StructurePerFilePolicy::from_limits(&ExtractionLimits::default());
        let key = StructureRecordKey {
            relative_path: PathBuf::from("a.py"),
            language: StructureLanguage::Python,
            producer_id: "ruff-python".to_owned(),
            producer_version: 1,
            policy,
        };
        let valid_outcome = CachedStructureOutcome::Admitted(FileStructure::new(
            StructureLanguage::Python,
            vec![StructureEntity::new(
                EntityKind::Function,
                "a",
                None,
                ByteSpan::new(0, 10),
                ByteSpan::new(4, 5),
                LineSpan::new(1, 1),
                vec![],
            )],
            vec![StructureRelation::new(RelationKind::Imports, Some(0), "os", ByteSpan::new(0, 2))],
        ));
        let mut records = HashMap::new();
        records
            .insert(key.clone(), CachedStructureRecord { fingerprint: fp, outcome: valid_outcome });

        let good_image =
            encode_store(index, &records, DecodeLimits::SHIPPED).expect("encode").expect("fits");
        assert!(
            StructureCacheStore::decode_image(index, &good_image, DecodeLimits::SHIPPED).is_some()
        );

        // 1. Tight decoded byte budget refuses cleanly BEFORE allocating.
        let tiny_budget = DecodeLimits { decoded_bytes: 16, ..DecodeLimits::SHIPPED };
        assert!(StructureCacheStore::decode_image(index, &good_image, tiny_budget).is_none());

        // 2. Checksum corruption fails closed.
        let mut bad_crc = good_image.clone();
        let flip_idx = bad_crc.len() - SIDECAR_TRAILER.len() - 5;
        bad_crc[flip_idx] ^= 0xff;
        assert!(
            StructureCacheStore::decode_image(index, &bad_crc, DecodeLimits::SHIPPED).is_none()
        );

        // 3. Invalid entity parent index (self-parent / forward-parent) fails closed even with valid CRC!
        let bad_parent_outcome = CachedStructureOutcome::Admitted(FileStructure::new(
            StructureLanguage::Python,
            vec![StructureEntity::new(
                EntityKind::Function,
                "bad",
                Some(0), // parent >= idx!
                ByteSpan::new(0, 5),
                ByteSpan::new(0, 3),
                LineSpan::new(1, 1),
                vec![],
            )],
            vec![],
        ));
        let mut bad_parent_map = HashMap::new();
        bad_parent_map.insert(
            key.clone(),
            CachedStructureRecord { fingerprint: fp, outcome: bad_parent_outcome },
        );
        let bad_parent_img = encode_store(index, &bad_parent_map, DecodeLimits::SHIPPED)
            .expect("encode")
            .expect("fits");
        assert!(
            StructureCacheStore::decode_image(index, &bad_parent_img, DecodeLimits::SHIPPED)
                .is_none()
        );

        // 4. Out-of-bounds relation source index fails closed!
        let bad_rel_outcome = CachedStructureOutcome::Admitted(FileStructure::new(
            StructureLanguage::Python,
            vec![],
            vec![StructureRelation::new(
                RelationKind::Imports,
                Some(0), // entity_count == 0!
                "os",
                ByteSpan::new(0, 2),
            )],
        ));
        let mut bad_rel_map = HashMap::new();
        bad_rel_map.insert(
            key.clone(),
            CachedStructureRecord { fingerprint: fp, outcome: bad_rel_outcome },
        );
        let bad_rel_img = encode_store(index, &bad_rel_map, DecodeLimits::SHIPPED)
            .expect("encode")
            .expect("fits");
        assert!(
            StructureCacheStore::decode_image(index, &bad_rel_img, DecodeLimits::SHIPPED).is_none()
        );

        // 5. Span extending past file size fails closed!
        let bad_span_outcome = CachedStructureOutcome::Admitted(FileStructure::new(
            StructureLanguage::Python,
            vec![StructureEntity::new(
                EntityKind::Function,
                "span_overflow",
                None,
                ByteSpan::new(0, usize::try_from(fp.size).expect("usize") + 10),
                ByteSpan::new(0, 3),
                LineSpan::new(1, 1),
                vec![],
            )],
            vec![],
        ));
        let mut bad_span_map = HashMap::new();
        bad_span_map
            .insert(key, CachedStructureRecord { fingerprint: fp, outcome: bad_span_outcome });
        let bad_span_img = encode_store(index, &bad_span_map, DecodeLimits::SHIPPED)
            .expect("encode")
            .expect("fits");
        assert!(
            StructureCacheStore::decode_image(index, &bad_span_img, DecodeLimits::SHIPPED)
                .is_none()
        );

        // 6. Ascending path (`../escape.py`) fails closed!
        let escape_key = StructureRecordKey {
            relative_path: PathBuf::from("../escape.py"),
            language: StructureLanguage::Python,
            producer_id: "ruff-python".to_owned(),
            producer_version: 1,
            policy,
        };
        let mut escape_map = HashMap::new();
        escape_map.insert(
            escape_key,
            CachedStructureRecord {
                fingerprint: fp,
                outcome: CachedStructureOutcome::ParseError("bad".to_owned()),
            },
        );
        let escape_img =
            encode_store(index, &escape_map, DecodeLimits::SHIPPED).expect("encode").expect("fits");
        assert!(
            StructureCacheStore::decode_image(index, &escape_img, DecodeLimits::SHIPPED).is_none()
        );
    }
}
