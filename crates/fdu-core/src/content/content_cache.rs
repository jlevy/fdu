//! Versioned content sidecars, one per analyzer unit, independent of the metadata snapshot
//! format.
//!
//! Each analyzer unit a request names keeps its own record set in its own file beside the
//! snapshot ([`crate::cache::CachePaths::analysis`]), under that unit's own identity
//! ([`ContentTierIdentity::unit`]). A request reads the sets of the units it names, joins
//! their outcomes per file on path and fingerprint, reads a file only for the units whose
//! sets do not describe it, and writes back only the sets it changed. So a run of one unit
//! never evicts another unit's set, and a change to one unit's analyzers or options misses
//! that unit's set alone.

#[cfg(not(unix))]
use std::borrow::Cow;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
#[cfg(any(test, not(unix)))]
use std::path::Component;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::classify::{
    ClassificationFlags, ContentFamily, DetectionConfidence, DetectionSource, FileTypeId,
};
use crate::stored_state::{
    AnalyzerProvenance, ContentTierIdentity, ENTRY_TIER_BYTES, EntryTierIdentity, UnitAdmission,
};
use crate::{Error, Fingerprint, Index, Result};

use super::{
    AnalysisRequest, AnalysisSet, AnalyzerId, AnalyzerOutcome, AnalyzerVersion, BasicMetrics,
    CodeMetrics, ContentDetection, ContentUnit, ContentUnits, CoverageReason, FileAnalysis,
    HasRelativePath, LogicalWordStats, PathSlotMap, RestoreCandidate, RestoreCandidates,
    WordMetrics,
};

pub(crate) const MAGIC: &[u8; 8] = b"FDUCTNT\0";
pub(crate) const SIDECAR_TRAILER: &[u8; 8] = b"FDUCTEND";
const TRAILER: &[u8; 8] = SIDECAR_TRAILER;
/// On-disk format version. Bump on any layout change or any change to what a record means;
/// a sidecar of another version is a clean miss.
///
/// 9: one record set per analyzer unit, each in its own sidecar named for its unit and
/// written under that unit's identity; a lines record holds the bytes, the detection, and
/// the lines outcome, a code or words record holds that unit's outcome alone, and no record
/// carries an error, because a record of a failed read is never written. The single
/// sidecar of format 8 and earlier is reported stale and removed by the first save.
///
/// 7: coverage distinguishes recognized unsupported encodings from binary data.
///
/// 6: records store detection separately from name classification and one outcome block
/// per requested analyzer unit.
///
/// 5: the header records the engine fingerprint beside the version, at the offset a
/// snapshot's prologue gives it, and the content tier identity after the path encoding:
/// the entry tier the records were analyzed over, which holds their type rules, then the
/// analyzer set, the options fingerprint, and the analyzers.
pub(crate) const SIDECAR_FORMAT_VERSION: u32 = 9;
const FORMAT_VERSION: u32 = SIDECAR_FORMAT_VERSION;
/// The first format that names each sidecar for its unit. Every earlier one kept every
/// unit in one sidecar under the snapshot's unlabelled name, so a sidecar's version says
/// which of the two names it was written under.
const FIRST_UNIT_SET_FORMAT: u32 = 9;
const CHECKSUM_BYTES: usize = 4;
/// The largest sidecar of one unit that is written or read: each unit's set has its own.
const MAX_CACHE_BYTES: u64 = 512 * 1024 * 1024;
/// The most records one unit's sidecar holds: each unit's set has its own.
const MAX_RECORDS: u64 = 5_000_000;
const MAX_PATH_BYTES: usize = 1024 * 1024;
const MAX_TYPE_BYTES: usize = 256;
const MAX_ANALYZERS: usize = 16;
const MAX_ANALYZER_ID_BYTES: usize = 128;

/// Result of conditionally restoring the content sidecars of one request's units.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ContentCacheLoad {
    /// Whether the sidecar of every unit the request names was present, intact, and of
    /// that unit's identity.
    pub usable: bool,
    /// Records restored whole, every unit the request names joined from the unit sets,
    /// and accepted by the current metadata index.
    pub hits: u64,
    /// Apparent bytes represented by accepted records.
    pub bytes: u64,
    /// Accepted records with an expected non-analyzed coverage outcome.
    pub coverage_exclusions: u64,
    /// Records of the request's unit sets that no longer matched a live candidate, one per
    /// set that held one.
    pub stale: u64,
    /// Candidates this restore walked. Cache-only completeness compares `hits` to this
    /// instead of walking `analysis_candidates` again.
    pub(crate) candidates: u64,
    /// The units whose sets this load restored: present, intact, and of the unit's
    /// identity.
    pub(crate) restored: ContentUnits,
    /// Restored units whose sets hold a record no live file matches, which a write of
    /// the set drops.
    pub(crate) stale_units: ContentUnits,
}

impl ContentCacheLoad {
    /// The units of `set` whose sidecars a run that answers it must write even if its
    /// analysis produced nothing: those this load did not restore, and those holding a
    /// record no live file matches. A run adds the units it produced records for afresh.
    pub(crate) fn rewrite(&self, set: AnalysisSet) -> ContentUnits {
        ContentUnits::of(set).without(self.restored).union(self.stale_units)
    }
}

#[derive(Default)]
struct RestoreTimings {
    parse: Duration,
    apply: Duration,
}

impl RestoreTimings {
    fn add_parse(&mut self, started: Instant) {
        add_duration(&mut self.parse, started.elapsed());
    }

    fn add_apply(&mut self, started: Instant) {
        add_duration(&mut self.apply, started.elapsed());
    }

    fn publish(self) {
        crate::counters::bump(|counts| {
            counts.content_sidecar_parse_us =
                counts.content_sidecar_parse_us.saturating_add(duration_micros(self.parse));
            counts.content_sidecar_apply_us =
                counts.content_sidecar_apply_us.saturating_add(duration_micros(self.apply));
        });
    }
}

fn add_duration(total: &mut Duration, elapsed: Duration) {
    *total = total.saturating_add(elapsed);
}

fn duration_micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

/// Run `body` under the parse timer, when counters are on.
fn timed<T>(timings: &mut Option<RestoreTimings>, parse: bool, body: impl FnOnce() -> T) -> T {
    let started = timings.as_ref().map(|_| Instant::now());
    let value = body();
    if let (Some(timings), Some(started)) = (timings.as_mut(), started) {
        if parse { timings.add_parse(started) } else { timings.add_apply(started) }
    }
    value
}

/// The content sidecar holding `unit`'s record set beside a metadata snapshot path.
pub fn content_cache_path(snapshot_path: &Path, unit: ContentUnit) -> PathBuf {
    crate::cache::CachePaths::from_metadata(snapshot_path).analysis(unit)
}

/// The most one unit's sidecar may hold, so a test can reach the bounds.
#[derive(Clone, Copy, Debug)]
struct SetLimits {
    records: u64,
    bytes: u64,
}

impl SetLimits {
    const SHIPPED: Self = Self { records: MAX_RECORDS, bytes: MAX_CACHE_BYTES };
}

/// Persist every unit set of the content tier beside the snapshot at `snapshot_path`,
/// under the identity the tier holds.
///
/// The tier's own identity decides everything a request could have said: an index with no
/// prepared tier writes nothing, and a prepared tier names an enabled analyzer set. A
/// request argument could only disagree with it, and a sidecar labelled with the tier's set
/// after a caller asked for another is worse than no argument at all.
pub fn save_content_cache(index: &Index, snapshot_path: &Path) -> Result<()> {
    let units = index
        .content()
        .and_then(super::ContentIndex::profile)
        .map_or(ContentUnits::NONE, ContentUnits::of);
    save_content_units(index, snapshot_path, units)
}

/// Persist the sets of `units` the content tier holds, each in its own sidecar beside
/// the snapshot at `snapshot_path`, and leave every other unit's sidecar as it is.
///
/// A set over its record or byte bound is not written, and the error names each such
/// unit; every other set is still written. The single sidecar of format 8 and earlier is
/// removed once a set of this format is written in its place.
pub(crate) fn save_content_units(
    index: &Index,
    snapshot_path: &Path,
    units: ContentUnits,
) -> Result<()> {
    save_units_within(index, snapshot_path, units, SetLimits::SHIPPED)
}

fn save_units_within(
    index: &Index,
    snapshot_path: &Path,
    units: ContentUnits,
    limits: SetLimits,
) -> Result<()> {
    let Some(content) = index.content() else {
        return Ok(());
    };
    let Some(identity) = content.identity() else {
        return Ok(());
    };
    // The tier states its records' type rules once, in its entry tier, and a save writes it
    // only as the identity this index gives records of that set, so records produced under
    // any other, such as other type rules, never reach a sidecar under its label.
    let wanted = index.content_identity(identity.analysis);
    let content = content.admit(&wanted).ok_or_else(|| {
        Error::Snapshot(
            "content records were produced under another identity than their index".into(),
        )
    })?;
    let identity = content.identity();
    let units = ContentUnits::of(identity.analysis).iter().filter(|unit| units.contains(*unit));
    let units = units.collect::<Vec<_>>();
    if units.is_empty() {
        return Ok(());
    }
    // Every record the tier holds carries its identity, because the tier refuses any other,
    // so which records are written is decided per record: those this pass verified.
    let records = content
        .records()
        .filter(|(path, record)| crate::stored_state::content_record_writable(index, path, record))
        .collect::<Vec<_>>();
    let paths = crate::cache::CachePaths::from_metadata(snapshot_path);
    let mut first_failure = None;
    let mut saved_any = false;
    let mut over_bound = Vec::new();
    let mut lines_over_bound = false;
    let write_one = |unit: ContentUnit| {
        let encoded = encode_unit(index, &identity.unit(unit), unit, &records, limits);
        match encoded {
            Ok(Ok(image)) => match crate::snapshot::write_atomically(&paths.analysis(unit), &image)
            {
                Ok(()) => Ok(Ok(())),
                Err(error) => Err(error),
            },
            Ok(Err(bound)) => Ok(Err(bound)),
            Err(error) => Err(error),
        }
    };
    let outcomes: Vec<(ContentUnit, Result<std::result::Result<(), String>>)> = if units.len() > 1 {
        std::thread::scope(|scope| {
            let handles: Vec<_> = units
                .iter()
                .copied()
                .map(|unit| scope.spawn(move || (unit, write_one(unit))))
                .collect();
            handles
                .into_iter()
                .map(|handle| match handle.join() {
                    Ok(result) => result,
                    Err(panic) => std::panic::resume_unwind(panic),
                })
                .collect()
        })
    } else {
        units.into_iter().map(|unit| (unit, write_one(unit))).collect()
    };
    for (unit, outcome) in outcomes {
        match outcome {
            Ok(Ok(())) => saved_any = true,
            Ok(Err(bound)) => {
                lines_over_bound |= unit == ContentUnit::Lines;
                over_bound.push(format!("{} {bound}", unit.label()));
            }
            Err(error) => {
                first_failure.get_or_insert(error);
            }
        }
    }
    // Format 8 kept every unit in one file this build never reads; it goes with the first
    // write of this format, and only when fdu's magic and an earlier format's version say
    // the file is that one rather than another snapshot's set under the same name.
    let legacy = paths.legacy_analysis();
    if saved_any && first_failure.is_none() && paired_sidecar_bytes(&legacy, None)?.is_some() {
        match fs::remove_file(&legacy) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::io(&legacy, error)),
        }
    }
    if let Some(error) = first_failure {
        return Err(error);
    }
    // Every other unit's records are composed onto the lines set's, so without a new lines
    // set the files it would have held are read again for every unit, not one.
    let again = if lines_over_bound { "for every unit" } else { "for those units" };
    if over_bound.is_empty() {
        Ok(())
    } else {
        Err(Error::Snapshot(format!(
            "content sidecar not written, so the next run reads those files again {again}: {}",
            over_bound.join("; ")
        )))
    }
}

/// Encode one unit's set of `records` under `identity`, that unit's identity, or say which
/// of its bounds it exceeds.
fn encode_unit(
    index: &Index,
    identity: &ContentTierIdentity,
    unit: ContentUnit,
    records: &[(&Path, &FileAnalysis)],
    limits: SetLimits,
) -> Result<std::result::Result<Vec<u8>, String>> {
    let record_count = u64::try_from(records.len())
        .map_err(|_| Error::Snapshot("content sidecar record count overflow".into()))?;
    if record_count > limits.records {
        return Ok(Err(format!(
            "set holds {record_count} records, over its limit of {}",
            limits.records
        )));
    }
    let footer = u64::try_from(CHECKSUM_BYTES + TRAILER.len()).expect("a small footer");
    let over_bytes = || Ok(Err(format!("set exceeds its limit of {} bytes", limits.bytes)));
    let capacity = estimated_unit_bytes(index.root_path(), unit, records, limits);
    let mut buffer = Vec::with_capacity(capacity);
    buffer.extend_from_slice(MAGIC);
    buffer.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    buffer.extend_from_slice(&identity.entries.engine.to_le_bytes());
    buffer.push(crate::snapshot::path_encoding());
    put_identity(&mut buffer, identity)?;
    crate::snapshot::put_os_str(&mut buffer, index.root_path().as_os_str())?;
    buffer.extend_from_slice(&record_count.to_le_bytes());
    for (relative_path, record) in records {
        put_unit_record(&mut buffer, unit, relative_path, record)?;
        if u64::try_from(buffer.len()).unwrap_or(u64::MAX).saturating_add(footer) > limits.bytes {
            return over_bytes();
        }
    }
    if u64::try_from(buffer.len()).unwrap_or(u64::MAX).saturating_add(footer) > limits.bytes {
        return over_bytes();
    }
    let checksum = crate::snapshot::crc32c(&buffer);
    buffer.extend_from_slice(&checksum.to_le_bytes());
    buffer.extend_from_slice(TRAILER);
    Ok(Ok(buffer))
}

/// Estimate the encoded byte length of one unit's sidecar so [`encode_unit`] avoids
/// repeated buffer growth copies, bounded by `limits.bytes`.
fn estimated_unit_bytes(
    root: &Path,
    unit: ContentUnit,
    records: &[(&Path, &FileAnalysis)],
    limits: SetLimits,
) -> usize {
    // Fixed header/identity/root/footer envelope (~256 bytes plus root path bytes).
    let mut total: u64 = 256_u64.saturating_add(
        u64::try_from(crate::snapshot::encoded_os_str_len(root.as_os_str())).unwrap_or(0),
    );
    for (relative_path, record) in records {
        // 4-byte path length + path bytes + 40-byte fingerprint.
        let path_bytes =
            u64::try_from(crate::snapshot::encoded_os_str_len(relative_path.as_os_str()))
                .unwrap_or(0);
        let payload: u64 = match unit {
            ContentUnit::Lines => {
                // 8 bytes + 4 type len + type bytes + 4 metadata bytes + 1 outcome tag + 32 metrics
                let type_bytes =
                    u64::try_from(record.detection.file_type.as_str().len()).unwrap_or(0);
                let metrics = if record.lines.value().is_some() { 32 } else { 0 };
                17_u64.saturating_add(type_bytes).saturating_add(metrics)
            }
            ContentUnit::Code => {
                1_u64 + if record.code.and_then(AnalyzerOutcome::value).is_some() { 24 } else { 0 }
            }
            ContentUnit::Words => {
                1_u64 + if record.words.and_then(AnalyzerOutcome::value).is_some() { 64 } else { 0 }
            }
            ContentUnit::Structure => 0,
        };
        total = total.saturating_add(44).saturating_add(path_bytes).saturating_add(payload);
        if total >= limits.bytes {
            total = limits.bytes;
            break;
        }
    }
    usize::try_from(total.min(limits.bytes)).unwrap_or(usize::MAX)
}

/// Restore the records of `wanted` from the sidecars of its units beside the snapshot at
/// `snapshot_path`, each admitted when its identity equals that unit's
/// ([`ContentTierIdentity::unit`]); an absent, corrupt, or foreign sidecar, or one
/// of any other identity, is a miss for its unit alone.
///
/// A file every unit's set describes under its live fingerprint is restored as a record.
/// A file only some sets describe, the lines set among them, is staged for the next
/// analysis pass, which reads it for the units that missed alone. Equality per unit, not
/// containment: a set produced under other analyzer versions, options, type rules,
/// entries, or engine counts differently, and an identity this index cannot hold, because
/// it names another entry tier or type rules, restores nothing into it.
///
/// No sidecar that fails to parse, early or late, changes `index`: every set is decoded
/// before the tier is touched, and a set that fails anywhere is a miss for its unit. When
/// no unit's set is usable, the tier is left as it was.
pub fn load_content_cache(
    index: &mut Index,
    wanted: &ContentTierIdentity,
    snapshot_path: &Path,
) -> Result<ContentCacheLoad> {
    let current = index.content_identity(wanted.analysis);
    let Some(admission) = current.admit(wanted).filter(|_| wanted.analysis.is_enabled()) else {
        return Ok(ContentCacheLoad::default());
    };
    let wanted = admission.identity();
    let paths = crate::cache::CachePaths::from_metadata(snapshot_path);
    let mut timings = crate::counters::enabled().then(RestoreTimings::default);
    let root = index.root_path().to_path_buf();
    let mut loaded = ContentCacheLoad::default();
    let mut join: Option<Join> = None;
    let mut admitted = Vec::new();
    // One set at a time: each image is read, parsed, joined, and dropped before the next
    // is read, so a load holds the bytes of one set at most rather than of every set the
    // request names. What a set restored outlives its image in the slots, which own it.
    let mut remaining_units = wanted.analysis.units().count();
    for unit in wanted.analysis.units() {
        remaining_units -= 1;
        let read_started = crate::counters::enabled().then(Instant::now);
        let image = read_unit_image(&paths.analysis(unit))?;
        crate::counters::add_elapsed(read_started, |counts, elapsed| {
            counts.content_sidecar_read_us = counts.content_sidecar_read_us.saturating_add(elapsed);
        });
        let Some(image) = image else { continue };
        let Some(mut stream) =
            timed(&mut timings, true, || parse_header(&image, &root, wanted, unit))
        else {
            continue;
        };
        // Built at the first set whose header admits it, so a request whose sets are all
        // absent or foreign walks no candidates.
        let join = join.get_or_insert_with(|| {
            // Keyed by hash rather than by order. This map is only ever drained or looked
            // up -- nothing iterates it in an order anyone observes -- and ordering a
            // `PathBuf` costs more than it looks: `Ord` walks components, so building a
            // tree pays about log2(n) comparisons per insert and each one walks the paths
            // again.
            //
            // Worth about 3%, not more. A flat callgrind profile of a warm 14,542-file
            // open shows `compare_components` at 34% of instructions and it is tempting to
            // read that as this map; the caller tree says this map's sort is about 0.9%,
            // and the measured change was −3.03% [−4.62%, −1.62%]. The 34% was mostly
            // `classify::classify_path_with_prefix`. Cache-only restore now walks file
            // identities without classifying (`restore_analysis_candidates`); the sidecar
            // already stores the classification that would have replaced the live result.
            let candidates_started = crate::counters::enabled().then(Instant::now);
            let RestoreCandidates { slots, by_path, visited } =
                index.restore_analysis_candidates(wanted.analysis, Slot::new);
            crate::counters::add_elapsed(candidates_started, |counts, elapsed| {
                counts.content_sidecar_candidates_us =
                    counts.content_sidecar_candidates_us.saturating_add(elapsed);
            });
            // Completeness is files visited, not unique `PathBuf` keys. Trailing-separator
            // aliases collapse in the map and would otherwise shrink the denominator.
            loaded.candidates = visited;
            Join { slots, by_path, first: Vec::new() }
        });
        if let Some(stale) = restore_unit(&mut stream, join, remaining_units > 0, &mut timings) {
            loaded.restored = loaded.restored.with(unit);
            if stale > 0 {
                loaded.stale = loaded.stale.saturating_add(stale);
                loaded.stale_units = loaded.stale_units.with(unit);
            }
            admitted.push(stream.admission);
        } else {
            // A set that fails anywhere describes nothing, not the prefix before the
            // failure.
            for slot in &mut join.slots {
                slot.forget(unit);
            }
        }
    }
    loaded.usable = loaded.restored == ContentUnits::of(wanted.analysis);
    let Some(Join { slots, by_path, first }) = join.filter(|_| !loaded.restored.is_empty()) else {
        // Every set failed past its header: a miss, which leaves the tier as it was.
        if let Some(timings) = timings {
            timings.publish();
        }
        return Ok(ContentCacheLoad::default());
    };
    // Release the path join map and position table before populating the index tier and
    // rebuilding directory rollups so peak RSS does not hold both structures at once.
    drop(by_path);
    drop(first);
    index.prepare_content_analysis(AnalysisRequest {
        profile: wanted.analysis,
        ..AnalysisRequest::default()
    });
    timed(&mut timings, false, || {
        let mut batch: Vec<(PathBuf, crate::stored_state::AdmittedRecord<'_>)> =
            Vec::with_capacity(if loaded.usable { slots.len() } else { 0 });
        for slot in slots {
            let Some((candidate, record)) = slot.into_record() else { continue };
            if !record.matches_profile(wanted.analysis) {
                // Some units' sets describe the file and some do not: the read joins the
                // ones that do.
                let _ = index.stage_restored_analysis(candidate, record);
                continue;
            }
            let coverage_exclusion = analysis_outcomes(&record).any(|outcome| {
                !matches!(outcome, CoverageReason::Analyzed | CoverageReason::Binary)
            });
            let record_bytes = record.bytes;
            let Some(record) = UnitAdmission::compose(&admitted, record) else { continue };
            if index.can_commit_restored_candidate(&candidate, &record) {
                batch.push((candidate.relative_path, record));
                loaded.hits = loaded.hits.saturating_add(1);
                loaded.bytes = loaded.bytes.saturating_add(record_bytes);
                loaded.coverage_exclusions =
                    loaded.coverage_exclusions.saturating_add(u64::from(coverage_exclusion));
            } else {
                loaded.stale = loaded.stale.saturating_add(1);
            }
        }
        index.commit_restored_batch_and_rebuild(batch);
    });
    if let Some(timings) = timings {
        timings.publish();
    }
    // The sidecar's mtime names the container write, not the content observation.
    index.set_content_tier_state(crate::Source::Cached, crate::Freshness::Stale, None);
    Ok(loaded)
}

/// The bytes of one unit's sidecar, or `None` when there is none, it exceeds the bound no
/// writer crosses, or nothing there is a file this process may read: a directory or other
/// special file, or a file it is not permitted to read.
///
/// Each of those is a miss for this unit alone, as a corrupt set is, rather than a failed
/// request: the run analyzes the unit's files instead and owes its set, and that write
/// replaces a file it could not read, or fails and says so where it cannot replace what
/// is there. Only a regular file is read, so a FIFO at the name never blocks the load.
fn read_unit_image(path: &Path) -> Result<Option<Vec<u8>>> {
    let no_set = |error: &io::Error| {
        matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied | io::ErrorKind::IsADirectory
        )
    };
    let (mut file, metadata) = match crate::snapshot::open_regular_file(path) {
        Ok(Some(opened)) => opened,
        Ok(None) => return Ok(None),
        Err(error) if no_set(&error) => return Ok(None),
        Err(error) => return Err(Error::io(path, error)),
    };
    match read_unit_bytes(&mut file, metadata.len(), MAX_CACHE_BYTES) {
        Ok(image) => Ok(image),
        Err(error) if no_set(&error) => Ok(None),
        Err(error) => Err(Error::io(path, error)),
    }
}

/// Fixed leading bytes shared by every unit sidecar this build can read: magic, format
/// version, engine fingerprint, and platform path encoding.
const UNIT_PROLOGUE_BYTES: usize = MAGIC.len() + 4 + 8 + 1;

fn is_expected_unit_prologue(prologue: &[u8; UNIT_PROLOGUE_BYTES]) -> bool {
    let version_start = MAGIC.len();
    let engine_start = version_start + 4;
    let encoding_at = engine_start + 8;
    &prologue[..version_start] == MAGIC
        && u32::from_le_bytes(prologue[version_start..engine_start].try_into().expect("four bytes"))
            == FORMAT_VERSION
        && u64::from_le_bytes(prologue[engine_start..encoding_at].try_into().expect("eight bytes"))
            == crate::snapshot::engine_fingerprint()
        && prologue[encoding_at] == crate::snapshot::path_encoding()
}

/// Read from the checked handle, validating the fixed prologue before allocating the full
/// buffer and bounding growth after the length observation as well.
fn read_unit_bytes(file: &mut fs::File, length: u64, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let prologue_len = u64::try_from(UNIT_PROLOGUE_BYTES).expect("prologue fits u64");
    if length > limit || limit < prologue_len {
        return Ok(None);
    }
    let mut prologue = [0u8; UNIT_PROLOGUE_BYTES];
    match file.read_exact(&mut prologue) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    if !is_expected_unit_prologue(&prologue) {
        return Ok(None);
    }
    let capacity = usize::try_from(length.min(MAX_CACHE_BYTES))
        .unwrap_or(0)
        .max(UNIT_PROLOGUE_BYTES)
        .saturating_add(1);
    let mut image = Vec::with_capacity(capacity);
    image.extend_from_slice(&prologue);
    let remaining_limit = limit.saturating_sub(prologue_len);
    file.take(remaining_limit.saturating_add(1)).read_to_end(&mut image)?;
    Ok((u64::try_from(image.len()).unwrap_or(u64::MAX) <= limit).then_some(image))
}

/// Every record needs at least a path length, a fingerprint and an outcome tag.
const MIN_UNIT_RECORD_BYTES: usize = 4 + 40 + 1;

/// Both status and restore can reject impossible counts without decoding any records.
fn record_count_fits(count: u64, payload_bytes: usize) -> bool {
    count <= MAX_RECORDS
        && usize::try_from(count).is_ok_and(|n| n <= payload_bytes / MIN_UNIT_RECORD_BYTES)
}

/// Decode every record of one unit's set into the slots of the files it describes, and
/// return how many records described no live file, or `None` when the set fails to
/// decode anywhere.
///
/// A record whose path no candidate holds, whose fingerprint is not the file's, whose
/// outcome is an operational failure, or that repeats a path is stale: it describes no
/// file of this tree as it is. A record whose path leaves the root fails the set.
fn restore_unit(
    stream: &mut UnitStream<'_, '_>,
    join: &mut Join,
    record_positions: bool,
    timings: &mut Option<RestoreTimings>,
) -> Option<u64> {
    let unit = stream.admission.unit();
    let count = usize::try_from(stream.remaining).ok()?;
    if !record_count_fits(stream.remaining, stream.reader.len()) {
        return None;
    }
    let recording = record_positions && join.first.is_empty();
    if recording {
        join.first.try_reserve(count).ok()?;
    }
    let mut stale = 0_u64;
    for position in 0..count {
        let (bytes, fingerprint, part) = timed(timings, true, || read_unit_record(stream))?;
        let named = join.first.get(position).copied().flatten().filter(|&at| {
            join.slots.get(at).is_some_and(|slot| encodes(bytes, &slot.candidate.relative_path))
        });
        let slot = if named.is_some() {
            named
        } else {
            let slot = match lookup_slot(bytes, join, timings) {
                SlotLookup::Found(idx) => Some(idx),
                SlotLookup::Missing => None,
                SlotLookup::InvalidPath => return None,
            };
            if recording {
                join.first.push(slot);
            }
            slot
        };
        // Apply includes the lookup and fingerprint compare so the restore timers cover
        // the whole load. Decode stays in parse. exp-109's apply 63.3% wrapped the whole
        // loop; exp-120 used the narrower apply-only bucket that arrived with e667b739,
        // which left the remove and fingerprint compare between decode and apply.
        // "post-H112" named the wrong change: H112 is exp-109, the measurement with the
        // wide bucket.
        // Failed analysis is never a reusable cache hit; leave it pending for retry.
        let described =
            timed(timings, false, || match slot.and_then(|at| join.slots.get_mut(at)) {
                Some(slot)
                    if slot.candidate.attrs.fingerprint() == fingerprint
                        && part.is_reusable()
                        && !slot.holds(unit) =>
                {
                    slot.fill(part);
                    true
                }
                Some(_) | None => false,
            });
        stale = stale.saturating_add(u64::from(!described));
    }
    stream.reader.is_empty().then_some(stale)
}

/// The live files the unit sets restore into, and how each set's records find them.
struct Join {
    /// Each live file, with the outcomes the sets restored for it so far.
    slots: Vec<Slot>,
    /// The position in `slots` of the file at each relative path.
    by_path: PathSlotMap,
    /// The position in `slots` of the file each record of the first set restored named,
    /// in the set's order, or `None` where a record named no live file.
    ///
    /// One save writes every unit's set from one list of records, so the sets it wrote
    /// hold the same paths at the same positions. A later set's record whose path bytes
    /// encode the path of the slot the first set named at that position names that slot
    /// too: the bytes decode to exactly that path, which the first set's record already
    /// checked stays inside the root and already looked up, since the slot holds the path
    /// the lookup found. A record that differs -- a set another save wrote, or one past
    /// where the first set failed -- is decoded, checked, and looked up itself.
    ///
    /// Compared against the slot's path rather than the first set's bytes, so nothing here
    /// borrows from an image and each set's goes before the next set's is read.
    first: Vec<Option<usize>>,
}

/// One unit's outcome for one file, as its set stores it.
enum UnitPart {
    /// The lines unit, with what every unit shares: the apparent bytes and the detection.
    Lines {
        bytes: u64,
        detection: ContentDetection,
        outcome: AnalyzerOutcome<BasicMetrics>,
    },
    Code(AnalyzerOutcome<CodeMetrics>),
    Words(AnalyzerOutcome<WordMetrics>),
}

impl UnitPart {
    const fn is_reusable(&self) -> bool {
        match self {
            Self::Lines { outcome, .. } => outcome.is_reusable(),
            Self::Code(outcome) => outcome.is_reusable(),
            Self::Words(outcome) => outcome.is_reusable(),
        }
    }
}

/// One live file, with the outcomes the unit sets restored for it so far.
struct Slot {
    candidate: RestoreCandidate,
    lines: Option<(u64, ContentDetection, AnalyzerOutcome<BasicMetrics>)>,
    code: Option<AnalyzerOutcome<CodeMetrics>>,
    words: Option<AnalyzerOutcome<WordMetrics>>,
}

impl HasRelativePath for Slot {
    fn relative_path(&self) -> &Path {
        &self.candidate.relative_path
    }
}

impl Slot {
    const fn new(candidate: RestoreCandidate) -> Self {
        Self { candidate, lines: None, code: None, words: None }
    }

    const fn holds(&self, unit: ContentUnit) -> bool {
        match unit {
            ContentUnit::Lines => self.lines.is_some(),
            ContentUnit::Code => self.code.is_some(),
            ContentUnit::Words => self.words.is_some(),
            ContentUnit::Structure => false,
        }
    }

    fn fill(&mut self, part: UnitPart) {
        match part {
            UnitPart::Lines { bytes, detection, outcome } => {
                self.lines = Some((bytes, detection, outcome));
            }
            UnitPart::Code(outcome) => self.code = Some(outcome),
            UnitPart::Words(outcome) => self.words = Some(outcome),
        }
    }

    fn forget(&mut self, unit: ContentUnit) {
        match unit {
            ContentUnit::Lines => self.lines = None,
            ContentUnit::Code => self.code = None,
            ContentUnit::Words => self.words = None,
            ContentUnit::Structure => {}
        }
    }

    /// The record these outcomes make, or `None` without the lines unit, which holds what
    /// every unit's outcome is read against.
    fn into_record(self) -> Option<(RestoreCandidate, FileAnalysis)> {
        let (bytes, detection, lines) = self.lines?;
        let record = FileAnalysis {
            fingerprint: self.candidate.attrs.fingerprint(),
            bytes,
            detection,
            lines,
            code: self.code,
            words: self.words,
            error: None,
        };
        Some((self.candidate, record))
    }
}

/// The size of the content sidecar at `path` when a snapshot pairs with it under the name
/// of `unit`'s set ([`paired_sidecar`]).
pub(crate) fn paired_sidecar_bytes(
    path: &Path,
    unit: Option<&crate::cache::SidecarUnit>,
) -> Result<Option<u64>> {
    Ok(match paired_sidecar(path, unit)? {
        Some(SidecarPrologue::Sidecar { bytes, .. }) => Some(bytes),
        Some(SidecarPrologue::Denied) | None => None,
    })
}

/// The content sidecar at `path` when a snapshot pairs with it under the name of `unit`'s
/// set: any of fdu's sidecars at a unit this build knows, only one of format 9 or later at
/// a unit it does not know, and only one of format 8 or earlier at the unlabelled name
/// (`None`). A file there that this process may not read pairs as one whose format nothing
/// can tell ([`SidecarPrologue::Denied`]), so a caller neither reads nor removes it.
///
/// Format 8 and earlier wrote only unlabelled names and every later format only labelled
/// ones, and two snapshots' names can meet. The unlabelled name of one metadata path can be
/// a unit's sidecar of another: that of `foo.lines` is the lines set of `foo`, so a sidecar
/// there of a later format is the other snapshot's set. And the name a unit this build
/// does not know would give another snapshot's set can be an unlabelled one: that of
/// `tree.backup` is the unit `backup` of `tree`, so a sidecar there of an earlier format is
/// the other snapshot's, since a later build's unit is never an earlier format. The status,
/// save, and clear of this snapshot leave either alone. A file that ends before its version
/// is fdu's and serves no one, so it is claimed either way.
fn unit_pairs_with_version(unit: Option<&crate::cache::SidecarUnit>, version: u32) -> bool {
    use crate::cache::SidecarUnit;

    match unit {
        Some(SidecarUnit::Known(_)) => true,
        Some(SidecarUnit::Unknown(_)) => version >= FIRST_UNIT_SET_FORMAT,
        None => version < FIRST_UNIT_SET_FORMAT,
    }
}

pub(crate) fn paired_sidecar(
    path: &Path,
    unit: Option<&crate::cache::SidecarUnit>,
) -> Result<Option<SidecarPrologue>> {
    Ok(sidecar_prologue(path)?.filter(|prologue| match prologue {
        SidecarPrologue::Denied | SidecarPrologue::Sidecar { version: None, .. } => true,
        SidecarPrologue::Sidecar { version: Some(version), .. } => {
            unit_pairs_with_version(unit, *version)
        }
    }))
}

/// What a regular file under a content sidecar's name is, as far as its first bytes tell.
pub(crate) enum SidecarPrologue {
    /// One of fdu's sidecars: its size, and its format version, `None` when the file ends
    /// before it.
    Sidecar { bytes: u64, version: Option<u32> },
    /// A regular file that this process may not read, so whose it is and what it holds
    /// cannot be told.
    Denied,
}

/// What a verified regular file's leading bytes say about whether it is an fdu content
/// sidecar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SidecarMatch {
    /// Begins with the content-sidecar magic; `version` is `None` when the file ends
    /// before its version field.
    Sidecar { version: Option<u32> },
    /// Does not begin with the content-sidecar magic.
    Foreign,
    /// A regular file this process may not read, so its magic cannot be verified.
    Denied,
}

/// Observe the file at `path` in one non-following open, preserving whether nothing was
/// there, a non-regular entry was refused, or a verified regular file was classified
/// alongside that exact handle's byte length.
pub(crate) fn sidecar_prologue_observed(
    path: &Path,
) -> Result<crate::snapshot::ObservedFile<SidecarMatch>> {
    use crate::snapshot::ObservedFile;

    let (mut file, metadata) = match crate::snapshot::open_regular_file(path) {
        Ok(Some(opened)) => opened,
        Ok(None) => return Ok(ObservedFile::NonRegular),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(ObservedFile::Absent),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            return match crate::snapshot::observed_regular_bytes(path)
                .map_err(|meta_error| Error::io(path, meta_error))?
            {
                ObservedFile::Regular { bytes, .. } => {
                    Ok(ObservedFile::Regular { bytes, value: SidecarMatch::Denied })
                }
                ObservedFile::Absent => Ok(ObservedFile::Absent),
                ObservedFile::NonRegular => Ok(ObservedFile::NonRegular),
            };
        }
        Err(error) => return Err(Error::io(path, error)),
    };
    let bytes = metadata.len();
    let mut magic = [0u8; MAGIC.len()];
    match file.read_exact(&mut magic) {
        Ok(()) if &magic == MAGIC => {}
        Ok(()) => return Ok(ObservedFile::Regular { bytes, value: SidecarMatch::Foreign }),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
            return Ok(ObservedFile::Regular { bytes, value: SidecarMatch::Foreign });
        }
        Err(error) => return Err(Error::io(path, error)),
    }
    let mut version_bytes = [0u8; 4];
    let version = match file.read_exact(&mut version_bytes) {
        Ok(()) => Some(u32::from_le_bytes(version_bytes)),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => None,
        Err(error) => return Err(Error::io(path, error)),
    };
    Ok(ObservedFile::Regular { bytes, value: SidecarMatch::Sidecar { version } })
}

/// What the regular file at `path` is, or `None` when there is none or it is not fdu's
/// sidecar.
fn sidecar_prologue(path: &Path) -> Result<Option<SidecarPrologue>> {
    use crate::snapshot::ObservedFile;

    Ok(match sidecar_prologue_observed(path)? {
        ObservedFile::Regular { bytes, value: SidecarMatch::Sidecar { version } } => {
            Some(SidecarPrologue::Sidecar { bytes, version })
        }
        ObservedFile::Regular { value: SidecarMatch::Denied, .. } => Some(SidecarPrologue::Denied),
        ObservedFile::Regular { value: SidecarMatch::Foreign, .. }
        | ObservedFile::Absent
        | ObservedFile::NonRegular => None,
    })
}

/// Identify the content sidecar at `path`, which holds `unit`'s set or, for `None`, every
/// unit's in the single sidecar of format 8 and earlier, by its contents; or return `None`
/// when no sidecar fdu wrote is there, or the one there is not of that kind.
///
/// Mirrors [`crate::snapshot::identify`]. The magic decides whether the file is fdu's
/// sidecar and its version whether it is the kind its name pairs with, as
/// [`paired_sidecar`] decides both for clearing; the rest of the header decides
/// whether this build can serve it. Every sidecar format puts its version after the magic,
/// and format 5 put the engine fingerprint after the version, so a sidecar from another
/// release is recognized as stale rather than mistaken for a foreign file. A unit this
/// build does not know is stale whatever its header says, since this build never reads its
/// set, and so is a file under the name that this process may not read, whose header
/// nothing can read: status reports what is there rather than failing on it. Only the
/// bounded header and trailer are read. The shared cache opener checks the leaf
/// before opening and verifies the same handle used for the size and contents.
pub(crate) fn identify_sidecar(
    path: &Path,
    unit: Option<crate::cache::SidecarUnit>,
) -> Result<Option<crate::cache::ContentStatus>> {
    use crate::cache::{ContentState, ContentStatus, SidecarUnit, StaleReason};

    let denied = |unit, bytes| {
        Ok(Some(ContentStatus { unit, bytes, state: ContentState::Stale(StaleReason::Unreadable) }))
    };
    let (mut file, metadata) = match crate::snapshot::open_regular_file(path) {
        Ok(Some(opened)) => opened,
        Ok(None) => return Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let bytes = match crate::snapshot::observed_regular_bytes(path)
                .map_err(|meta_error| Error::io(path, meta_error))?
            {
                crate::snapshot::ObservedFile::Regular { bytes, .. } => bytes,
                crate::snapshot::ObservedFile::Absent
                | crate::snapshot::ObservedFile::NonRegular => return Ok(None),
            };
            return denied(unit, bytes);
        }
        Err(error) => return Err(Error::io(path, error)),
    };
    let bytes = metadata.len();
    let state = identify_sidecar_contents(&mut file, bytes, unit.as_ref())
        .map_err(|error| Error::io(path, error))?;
    let state = state.map(|state| match (&unit, state) {
        (Some(SidecarUnit::Unknown(_)), ContentState::Current(_)) => {
            ContentState::Stale(StaleReason::Unreadable)
        }
        (_, state) => state,
    });
    Ok(state.map(|state| ContentStatus { unit, bytes, state }))
}

/// Classify a sidecar from its header and trailer in a single open, or `None` when it
/// lacks the sidecar magic or does not pair with `unit`. Only an I/O failure is an error;
/// every malformed byte is an answer.
fn identify_sidecar_contents(
    file: &mut fs::File,
    bytes: u64,
    unit: Option<&crate::cache::SidecarUnit>,
) -> io::Result<Option<crate::cache::ContentState>> {
    use crate::cache::{ContentInfo, ContentState, StaleReason};

    let stale = |reason| Ok(Some(ContentState::Stale(reason)));
    let mut header = Vec::new();
    if !read_more(file, &mut header, MAGIC.len())? || header != MAGIC {
        return Ok(None);
    }
    if !read_more(file, &mut header, 4)? {
        return stale(StaleReason::Unreadable);
    }
    let version = u32::from_le_bytes(header[MAGIC.len()..].try_into().expect("four bytes"));
    if !unit_pairs_with_version(unit, version) {
        return Ok(None);
    }
    match version.cmp(&FORMAT_VERSION) {
        std::cmp::Ordering::Less => return stale(StaleReason::OlderFormat { version }),
        std::cmp::Ordering::Greater => return stale(StaleReason::NewerFormat { version }),
        std::cmp::Ordering::Equal => {}
    }
    if !read_more(file, &mut header, 8)? {
        return stale(StaleReason::Unreadable);
    }
    let engine = u64::from_le_bytes(header[MAGIC.len() + 4..].try_into().expect("eight bytes"));
    if engine != crate::snapshot::engine_fingerprint() {
        return stale(StaleReason::OtherEngine);
    }
    // Truncation removes the tail and leaves the header readable, so a header-only check
    // would call a half-written sidecar current.
    if bytes > MAX_CACHE_BYTES
        || !read_sidecar_header(file, &mut header)?
        || !sidecar_trailer_intact(file, bytes)?
    {
        return stale(StaleReason::Unreadable);
    }
    let parsed = (|| {
        let mut reader = Reader::new(header.get(MAGIC.len() + 4 + 8..)?);
        if reader.u8()? != crate::snapshot::path_encoding() {
            return None;
        }
        let identity = read_identity(&mut reader, engine)?;
        reader.os_string()?;
        let records = reader.u64()?;
        let payload_bytes = usize::try_from(bytes)
            .ok()?
            .checked_sub(header.len())?
            .checked_sub(CHECKSUM_BYTES + TRAILER.len())?;
        (reader.is_empty() && record_count_fits(records, payload_bytes))
            .then_some(ContentInfo { identity, records })
    })();
    Ok(Some(parsed.map_or(ContentState::Stale(StaleReason::Unreadable), ContentState::Current)))
}

/// Read the header fields after a format-5 prologue into `header`: each field's length is
/// bounded before it is read. `false` when the file ends first or a bound is exceeded.
fn read_sidecar_header(file: &mut fs::File, header: &mut Vec<u8>) -> io::Result<bool> {
    // The path encoding, the entry tier (which holds the type rules), the analyzer set, the
    // options fingerprint, and the analyzer count.
    if !read_more(file, header, 1 + ENTRY_TIER_BYTES + 1 + 8 + 1)? {
        return Ok(false);
    }
    let analyzers = usize::from(*header.last().expect("the analyzer count"));
    if analyzers > MAX_ANALYZERS {
        return Ok(false);
    }
    for _ in 0..analyzers {
        let Some(length) = read_length(file, header, MAX_ANALYZER_ID_BYTES)? else {
            return Ok(false);
        };
        if !read_more(file, header, length + 2)? {
            return Ok(false);
        }
    }
    let Some(root) = read_length(file, header, MAX_PATH_BYTES)? else { return Ok(false) };
    Ok(read_more(file, header, root)? && read_more(file, header, 8)?)
}

/// Read a four-byte length into `header` and return it, when the file holds it and it is at
/// most `max`.
fn read_length(file: &mut fs::File, header: &mut Vec<u8>, max: usize) -> io::Result<Option<usize>> {
    if !read_more(file, header, 4)? {
        return Ok(None);
    }
    let bytes = header[header.len() - 4..].try_into().expect("four bytes");
    Ok(usize::try_from(u32::from_le_bytes(bytes)).ok().filter(|length| *length <= max))
}

/// Append exactly `count` more bytes of `file` to `buffer`, or return `false` when it ends
/// first.
fn read_more(file: &mut fs::File, buffer: &mut Vec<u8>, count: usize) -> io::Result<bool> {
    let start = buffer.len();
    buffer.resize(start + count, 0);
    match file.read_exact(&mut buffer[start..]) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
            buffer.truncate(start);
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// Whether a file ends with the sidecar trailer, which is what a truncated write destroys.
fn sidecar_trailer_intact(file: &mut fs::File, bytes: u64) -> io::Result<bool> {
    let footer = u64::try_from(CHECKSUM_BYTES + TRAILER.len()).expect("a small footer");
    if bytes < footer {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-i64::try_from(TRAILER.len()).expect("a small trailer")))?;
    let mut trailer = [0u8; TRAILER.len()];
    match file.read_exact(&mut trailer) {
        Ok(()) => Ok(&trailer == TRAILER),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
    }
}

/// Write one record of `unit`'s set: the path and fingerprint every set keys a file by,
/// then what the unit owns. The lines unit owns what every unit shares as well, the
/// apparent bytes and the detection.
fn put_unit_record(
    buffer: &mut Vec<u8>,
    unit: ContentUnit,
    path: &Path,
    record: &FileAnalysis,
) -> Result<()> {
    crate::snapshot::put_os_str(buffer, path.as_os_str())?;
    put_fingerprint(buffer, record.fingerprint);
    let missing = || Error::Snapshot(format!("a content record lacks its {} unit", unit.label()));
    match unit {
        ContentUnit::Lines => {
            buffer.extend_from_slice(&record.bytes.to_le_bytes());
            put_bounded_bytes(
                buffer,
                record.detection.file_type.as_str().as_bytes(),
                MAX_TYPE_BYTES,
            )?;
            buffer.push(family_code(record.detection.family));
            buffer.push(source_code(record.detection.source));
            buffer.push(confidence_code(record.detection.confidence));
            buffer.push(flags_code(record.detection.flags));
            put_outcome(buffer, record.lines, put_basic_metrics);
        }
        ContentUnit::Code => {
            put_outcome(buffer, record.code.ok_or_else(missing)?, put_code_metrics);
        }
        ContentUnit::Words => {
            put_outcome(buffer, record.words.ok_or_else(missing)?, put_word_metrics);
        }
        ContentUnit::Structure => {
            return Err(Error::Snapshot(
                "structure unit records are persisted by the structure sidecar writer".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn put_sidecar_identity(
    buffer: &mut Vec<u8>,
    identity: &ContentTierIdentity,
) -> Result<()> {
    put_identity(buffer, identity)
}

pub(crate) fn read_sidecar_identity(
    remaining: &mut &[u8],
    engine: u64,
) -> Option<ContentTierIdentity> {
    let mut reader = Reader::new(remaining);
    let identity = read_identity(&mut reader, engine)?;
    *remaining = reader.remaining;
    Some(identity)
}

pub(crate) fn put_sidecar_fingerprint(buffer: &mut Vec<u8>, value: Fingerprint) {
    put_fingerprint(buffer, value);
}

pub(crate) fn read_sidecar_fingerprint(remaining: &mut &[u8]) -> Option<Fingerprint> {
    let mut reader = Reader::new(remaining);
    let fp = read_fingerprint(&mut reader)?;
    *remaining = reader.remaining;
    Some(fp)
}

pub(crate) fn check_sidecar_integrity(image: &[u8]) -> Option<&[u8]> {
    integrity_payload(image)
}

pub(crate) fn read_sidecar_image(path: &Path) -> Result<Option<Vec<u8>>> {
    read_unit_image(path)
}

pub(crate) fn sidecar_path_stays_inside_root(path: &Path) -> bool {
    path.components().all(|component| {
        matches!(component, std::path::Component::Normal(_) | std::path::Component::CurDir)
    })
}

/// Write the content tier identity after the prologue and path encoding: the entry tier's
/// fixed-width fields, which hold the type rules, then the analyzer set, the options
/// fingerprint, and the analyzers.
fn put_identity(buffer: &mut Vec<u8>, identity: &ContentTierIdentity) -> Result<()> {
    buffer.extend_from_slice(&identity.entries.encode());
    put_profile(buffer, identity.analysis);
    buffer.extend_from_slice(&identity.provenance.options_fingerprint.0.to_le_bytes());
    put_analyzers(buffer, &identity.provenance.analyzers)
}

/// Read what [`put_identity`] wrote, under the prologue's `engine` fingerprint.
fn read_identity(reader: &mut Reader<'_>, engine: u64) -> Option<ContentTierIdentity> {
    let entries =
        EntryTierIdentity::decode(engine, reader.take(ENTRY_TIER_BYTES)?.try_into().ok()?)?;
    Some(ContentTierIdentity {
        entries,
        analysis: read_profile(reader.u8()?)?,
        provenance: AnalyzerProvenance {
            options_fingerprint: super::OptionsFingerprint(reader.u64()?),
            analyzers: read_analyzers(reader)?,
        },
    })
}

/// Header-only parse of one unit's sidecar. Records are decoded one at a time by
/// [`read_unit_record`].
struct UnitStream<'a, 'identity> {
    reader: Reader<'a>,
    remaining: u64,
    admission: UnitAdmission<'identity>,
}

/// Parse the sidecar of `unit` for `root`, whose identity must be that unit's identity of
/// `wanted` ([`ContentTierIdentity::admit_unit`]).
fn parse_header<'a, 'identity>(
    image: &'a [u8],
    root: &Path,
    wanted: &'identity ContentTierIdentity,
    unit: ContentUnit,
) -> Option<UnitStream<'a, 'identity>> {
    let payload = integrity_payload(image)?;
    let mut reader = Reader::new(payload.get(MAGIC.len()..)?);
    if reader.u32()? != FORMAT_VERSION {
        return None;
    }
    let engine = reader.u64()?;
    if reader.u8()? != crate::snapshot::path_encoding() {
        return None;
    }
    // A set of any other identity answers another request: a miss, whether it came from
    // another engine or entry tier, which holds its type rules, or another unit, analyzer
    // version, or option.
    let identity = read_identity(&mut reader, engine)?;
    let admission = wanted.admit_unit(unit, &identity)?;
    if reader.os_string()?.as_os_str() != root.as_os_str() {
        return None;
    }
    let count = reader.u64()?;
    if !record_count_fits(count, reader.len()) {
        return None;
    }
    Some(UnitStream { reader, remaining: count, admission })
}

/// Decode the next record of a unit's set: its path's encoded bytes (validated and looked
/// up by `lookup_slot` on Unix or `record_path` elsewhere), its fingerprint, and the unit's
/// outcome.
fn read_unit_record<'a>(
    stream: &mut UnitStream<'a, '_>,
) -> Option<(&'a [u8], Fingerprint, UnitPart)> {
    let relative_path = stream.reader.slice(MAX_PATH_BYTES)?;
    let fingerprint = read_fingerprint(&mut stream.reader)?;
    let reader = &mut stream.reader;
    let part = match stream.admission.unit() {
        ContentUnit::Lines => {
            let bytes = reader.u64()?;
            let raw_type = reader.slice(MAX_TYPE_BYTES)?;
            let file_type = std::str::from_utf8(raw_type).ok()?;
            if file_type.is_empty() {
                return None;
            }
            let detection = ContentDetection {
                file_type: FileTypeId::from_cache_str(file_type),
                family: read_family(reader.u8()?)?,
                source: read_source(reader.u8()?)?,
                confidence: read_confidence(reader.u8()?)?,
                flags: read_flags(reader.u8()?)?,
            };
            UnitPart::Lines { bytes, detection, outcome: read_outcome(reader, read_basic_metrics)? }
        }
        ContentUnit::Code => UnitPart::Code(read_outcome(reader, read_code_metrics)?),
        ContentUnit::Words => UnitPart::Words(read_outcome(reader, read_word_metrics)?),
        ContentUnit::Structure => return None,
    };
    stream.remaining = stream.remaining.saturating_sub(1);
    Some((relative_path, fingerprint, part))
}

enum SlotLookup {
    Found(usize),
    Missing,
    InvalidPath,
}

/// Validate that a sidecar record's encoded path bytes stay inside the root and look up
/// its slot in `join`.
///
/// On Unix, validates relative non-ascending path bytes directly (`!starts_with(b'/')` and
/// no `..` path component, which is identical to `Path::components()` admitting only
/// `Normal` and `CurDir`) and probes [`PathSlotMap`] by raw normalized bytes without
/// walking `Path::components()` or cloning `PathBuf`.
#[cfg(unix)]
fn lookup_slot(bytes: &[u8], join: &Join, timings: &mut Option<RestoreTimings>) -> SlotLookup {
    let valid = timed(timings, true, || unix_path_bytes_stay_inside_root(bytes));
    if !valid {
        return SlotLookup::InvalidPath;
    }
    match timed(timings, false, || join.by_path.get_unix_bytes(&join.slots, bytes)) {
        Some(idx) => SlotLookup::Found(idx),
        None => SlotLookup::Missing,
    }
}

#[cfg(unix)]
fn unix_path_bytes_stay_inside_root(bytes: &[u8]) -> bool {
    if bytes.first() == Some(&b'/') {
        return false;
    }
    // Check whether any slash-delimited segment equals `..`. Only paths containing `..`
    // can have a `Component::ParentDir`; checking the raw slice avoids constructing a
    // `Components` iterator on every record.
    for segment in bytes.split(|&b| b == b'/') {
        if segment == b".." {
            return false;
        }
    }
    true
}

#[cfg(not(unix))]
fn lookup_slot(bytes: &[u8], join: &Join, timings: &mut Option<RestoreTimings>) -> SlotLookup {
    let Some(path) = timed(timings, true, || record_path(bytes)) else {
        return SlotLookup::InvalidPath;
    };
    match timed(timings, false, || join.by_path.get_path(&join.slots, path.as_ref())) {
        Some(idx) => SlotLookup::Found(idx),
        None => SlotLookup::Missing,
    }
}

/// The relative path a record's encoded path bytes name, or `None` when they do not
/// decode on this platform or name a path outside the root
/// ([`record_path_stays_inside_root`]). Borrowed where the encoding is the platform's
/// own bytes, as on Unix.
#[cfg(not(unix))]
fn record_path(bytes: &[u8]) -> Option<Cow<'_, Path>> {
    let path = PathBuf::from(decode_os_string(bytes)?);
    record_path_stays_inside_root(&path).then_some(Cow::Owned(path))
}

/// Whether a record's encoded path bytes are `path` as this platform's sidecar encodes it
/// ([`crate::snapshot::put_os_str`]), so they decode to exactly that path.
#[cfg(unix)]
fn encodes(bytes: &[u8], path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    bytes == path.as_os_str().as_bytes()
}

#[cfg(windows)]
fn encodes(bytes: &[u8], path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let (units, []) = bytes.as_chunks::<2>() else {
        return false;
    };
    units.iter().map(|&unit| u16::from_le_bytes(unit)).eq(path.as_os_str().encode_wide())
}

#[cfg(not(any(unix, windows)))]
fn encodes(bytes: &[u8], path: &Path) -> bool {
    path.as_os_str().to_str().is_some_and(|text| text.as_bytes() == bytes)
}

/// Whether a sidecar record's path is relative and never ascends, so it names an entry
/// under the root the sidecar claims.
///
/// The sidecar is untrusted input: anything on disk can have written it. So the question
/// is asked of components, where every one must be `Normal` or `CurDir`, rather than of
/// `is_absolute`, which answers it wrongly. `..` is not absolute on any platform, and on
/// Windows neither is a rooted path with no drive (`\x`) nor a drive-relative one
/// (`C:x`), yet each names a path outside the root.
///
/// Private and stated here rather than borrowed from the index, whose own path
/// validation is free to change shape: this guard's contract is the untrusted image.
#[cfg(any(test, not(unix)))]
fn record_path_stays_inside_root(path: &Path) -> bool {
    path.components().all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

fn integrity_payload(image: &[u8]) -> Option<&[u8]> {
    let footer = CHECKSUM_BYTES.checked_add(TRAILER.len())?;
    if image.len() < MAGIC.len() + footer || image.get(..MAGIC.len())? != MAGIC {
        return None;
    }
    let payload_len = image.len().checked_sub(footer)?;
    if image.get(payload_len + CHECKSUM_BYTES..)? != TRAILER {
        return None;
    }
    let expected_checksum =
        u32::from_le_bytes(image.get(payload_len..payload_len + CHECKSUM_BYTES)?.try_into().ok()?);
    let payload = image.get(..payload_len)?;
    (crate::snapshot::crc32c(payload) == expected_checksum).then_some(payload)
}

fn put_fingerprint(buffer: &mut Vec<u8>, value: Fingerprint) {
    buffer.extend_from_slice(&value.size.to_le_bytes());
    buffer.extend_from_slice(&value.mtime_ns.to_le_bytes());
    buffer.extend_from_slice(&value.ctime_ns.to_le_bytes());
    buffer.extend_from_slice(&value.inode.to_le_bytes());
    buffer.extend_from_slice(&value.dev.to_le_bytes());
}

fn read_fingerprint(reader: &mut Reader<'_>) -> Option<Fingerprint> {
    Some(Fingerprint {
        size: reader.u64()?,
        mtime_ns: reader.i64()?,
        ctime_ns: reader.i64()?,
        inode: reader.u64()?,
        dev: reader.u64()?,
    })
}

fn put_basic_metrics(buffer: &mut Vec<u8>, value: BasicMetrics) {
    for metric in [value.physical_lines, value.blank_lines, value.nonblank_lines, value.raw_words] {
        buffer.extend_from_slice(&metric.to_le_bytes());
    }
}

fn read_basic_metrics(reader: &mut Reader<'_>) -> Option<BasicMetrics> {
    Some(BasicMetrics {
        physical_lines: reader.u64()?,
        blank_lines: reader.u64()?,
        nonblank_lines: reader.u64()?,
        raw_words: reader.u64()?,
    })
}

fn put_code_metrics(buffer: &mut Vec<u8>, value: CodeMetrics) {
    for metric in [value.code_lines, value.comment_lines, value.code_blank_lines] {
        buffer.extend_from_slice(&metric.to_le_bytes());
    }
}

fn read_code_metrics(reader: &mut Reader<'_>) -> Option<CodeMetrics> {
    Some(CodeMetrics {
        code_lines: reader.u64()?,
        comment_lines: reader.u64()?,
        code_blank_lines: reader.u64()?,
    })
}

fn put_word_metrics(buffer: &mut Vec<u8>, value: WordMetrics) {
    for metric in [
        value.paragraphs,
        value.visible_words,
        value.logical_word_stats.wide_chars,
        value.logical_word_stats.nonwide_tokens,
        value.logical_word_stats.nonwide_chars,
        value.visible_logical_word_stats.wide_chars,
        value.visible_logical_word_stats.nonwide_tokens,
        value.visible_logical_word_stats.nonwide_chars,
    ] {
        buffer.extend_from_slice(&metric.to_le_bytes());
    }
}

fn read_word_metrics(reader: &mut Reader<'_>) -> Option<WordMetrics> {
    Some(WordMetrics {
        paragraphs: reader.u64()?,
        visible_words: reader.u64()?,
        logical_word_stats: LogicalWordStats {
            wide_chars: reader.u64()?,
            nonwide_tokens: reader.u64()?,
            nonwide_chars: reader.u64()?,
        },
        visible_logical_word_stats: LogicalWordStats {
            wide_chars: reader.u64()?,
            nonwide_tokens: reader.u64()?,
            nonwide_chars: reader.u64()?,
        },
    })
}

fn put_outcome<T: Copy>(
    buffer: &mut Vec<u8>,
    outcome: AnalyzerOutcome<T>,
    put_value: fn(&mut Vec<u8>, T),
) {
    buffer.push(coverage_code(outcome.coverage()));
    if let Some(value) = outcome.value() {
        put_value(buffer, value);
    }
}

fn read_outcome<T>(
    reader: &mut Reader<'_>,
    read_value: fn(&mut Reader<'_>) -> Option<T>,
) -> Option<AnalyzerOutcome<T>> {
    let coverage = read_coverage(reader.u8()?)?;
    let value = if matches!(coverage, CoverageReason::Analyzed | CoverageReason::TextOnly) {
        Some(read_value(reader)?)
    } else {
        None
    };
    AnalyzerOutcome::from_parts(coverage, value)
}

fn analysis_outcomes(analysis: &FileAnalysis) -> impl Iterator<Item = CoverageReason> + '_ {
    std::iter::once(analysis.lines.coverage())
        .chain(analysis.code.map(|outcome| outcome.coverage()))
        .chain(analysis.words.map(|outcome| outcome.coverage()))
}

fn put_analyzers(buffer: &mut Vec<u8>, analyzers: &[(AnalyzerId, AnalyzerVersion)]) -> Result<()> {
    let count = u8::try_from(analyzers.len())
        .map_err(|_| Error::Snapshot("too many content analyzers".into()))?;
    buffer.push(count);
    for (id, version) in analyzers {
        put_bounded_bytes(buffer, id.0.as_bytes(), MAX_ANALYZER_ID_BYTES)?;
        buffer.extend_from_slice(&version.0.to_le_bytes());
    }
    Ok(())
}

fn read_analyzers(reader: &mut Reader<'_>) -> Option<Vec<(AnalyzerId, AnalyzerVersion)>> {
    let count = usize::from(reader.u8()?);
    if count > MAX_ANALYZERS {
        return None;
    }
    let mut analyzers = Vec::with_capacity(count);
    for _ in 0..count {
        let id = String::from_utf8(reader.bytes(MAX_ANALYZER_ID_BYTES)?).ok()?;
        let known = match id.as_str() {
            "content-basic-v1" => super::CONTENT_BASIC,
            "code-sloc-v1" => super::CODE_SLOC,
            "text-logical-v1" => super::TEXT_LOGICAL,
            "markdown-prose-v1" => super::MARKDOWN_PROSE,
            "code-structure-v1" => super::CODE_STRUCTURE,
            _ => return None,
        };
        analyzers.push((known, AnalyzerVersion(reader.u16()?)));
    }
    Some(analyzers)
}

fn put_bounded_bytes(buffer: &mut Vec<u8>, bytes: &[u8], max: usize) -> Result<()> {
    if bytes.len() > max {
        return Err(Error::Snapshot("content sidecar string exceeds limit".into()));
    }
    let length = u32::try_from(bytes.len())
        .map_err(|_| Error::Snapshot("content sidecar string length overflow".into()))?;
    buffer.extend_from_slice(&length.to_le_bytes());
    buffer.extend_from_slice(bytes);
    Ok(())
}

fn put_profile(buffer: &mut Vec<u8>, profile: AnalysisSet) {
    buffer.push(profile.bits());
}

fn read_profile(code: u8) -> Option<AnalysisSet> {
    AnalysisSet::from_bits(code)
}

fn family_code(value: ContentFamily) -> u8 {
    match value {
        ContentFamily::Code => 0,
        ContentFamily::Prose => 1,
        ContentFamily::Markup => 2,
        ContentFamily::Data => 3,
        ContentFamily::Binary => 4,
        ContentFamily::Unknown => 5,
    }
}

fn read_family(code: u8) -> Option<ContentFamily> {
    match code {
        0 => Some(ContentFamily::Code),
        1 => Some(ContentFamily::Prose),
        2 => Some(ContentFamily::Markup),
        3 => Some(ContentFamily::Data),
        4 => Some(ContentFamily::Binary),
        5 => Some(ContentFamily::Unknown),
        _ => None,
    }
}

fn source_code(value: DetectionSource) -> u8 {
    match value {
        DetectionSource::ExactFilename => 0,
        DetectionSource::CompoundExtension => 1,
        DetectionSource::Extension => 2,
        DetectionSource::Shebang => 3,
        DetectionSource::ContentProbe => 4,
        DetectionSource::Unknown => 5,
        DetectionSource::Modeline => 6,
        DetectionSource::AmbiguousContent => 7,
        DetectionSource::FormatSignature => 8,
    }
}

fn read_source(code: u8) -> Option<DetectionSource> {
    match code {
        0 => Some(DetectionSource::ExactFilename),
        1 => Some(DetectionSource::CompoundExtension),
        2 => Some(DetectionSource::Extension),
        3 => Some(DetectionSource::Shebang),
        4 => Some(DetectionSource::ContentProbe),
        5 => Some(DetectionSource::Unknown),
        6 => Some(DetectionSource::Modeline),
        7 => Some(DetectionSource::AmbiguousContent),
        8 => Some(DetectionSource::FormatSignature),
        _ => None,
    }
}

fn flags_code(value: ClassificationFlags) -> u8 {
    u8::from(value.generated)
        | (u8::from(value.vendored) << 1)
        | (u8::from(value.documentation) << 2)
}

fn read_flags(code: u8) -> Option<ClassificationFlags> {
    (code & !0b111 == 0).then_some(ClassificationFlags {
        generated: code & 0b001 != 0,
        vendored: code & 0b010 != 0,
        documentation: code & 0b100 != 0,
    })
}

fn confidence_code(value: DetectionConfidence) -> u8 {
    match value {
        DetectionConfidence::Certain => 0,
        DetectionConfidence::High => 1,
        DetectionConfidence::Heuristic => 2,
    }
}

fn read_confidence(code: u8) -> Option<DetectionConfidence> {
    match code {
        0 => Some(DetectionConfidence::Certain),
        1 => Some(DetectionConfidence::High),
        2 => Some(DetectionConfidence::Heuristic),
        _ => None,
    }
}

fn coverage_code(value: CoverageReason) -> u8 {
    match value {
        CoverageReason::Analyzed => 0,
        CoverageReason::Binary => 1,
        CoverageReason::InvalidUtf8 => 2,
        CoverageReason::UnsupportedEncoding => 3,
        CoverageReason::Unsupported => 4,
        CoverageReason::IoError => 5,
        CoverageReason::ChangedDuringRead => 6,
        CoverageReason::TextOnly => 7,
    }
}

fn read_coverage(code: u8) -> Option<CoverageReason> {
    match code {
        0 => Some(CoverageReason::Analyzed),
        1 => Some(CoverageReason::Binary),
        2 => Some(CoverageReason::InvalidUtf8),
        3 => Some(CoverageReason::UnsupportedEncoding),
        4 => Some(CoverageReason::Unsupported),
        5 => Some(CoverageReason::IoError),
        6 => Some(CoverageReason::ChangedDuringRead),
        7 => Some(CoverageReason::TextOnly),
        _ => None,
    }
}

struct Reader<'a> {
    remaining: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(remaining: &'a [u8]) -> Self {
        Self { remaining }
    }

    fn len(&self) -> usize {
        self.remaining.len()
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (value, rest) = self.remaining.split_at_checked(count)?;
        self.remaining = rest;
        Some(value)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|value| value[0])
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

    fn i64(&mut self) -> Option<i64> {
        Some(i64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    /// The next length-prefixed run of bytes, borrowed from the image, when its length is
    /// at most `max`.
    fn slice(&mut self, max: usize) -> Option<&'a [u8]> {
        let length = usize::try_from(self.u32()?).ok()?;
        (length <= max).then(|| self.take(length)).flatten()
    }

    fn bytes(&mut self, max: usize) -> Option<Vec<u8>> {
        self.slice(max).map(<[u8]>::to_vec)
    }

    fn os_string(&mut self) -> Option<OsString> {
        let bytes = self.slice(MAX_PATH_BYTES)?;
        #[cfg(unix)]
        {
            Some(decode_os_string(bytes))
        }
        #[cfg(not(unix))]
        {
            decode_os_string(bytes)
        }
    }

    fn is_empty(&self) -> bool {
        self.remaining.is_empty()
    }
}

#[cfg_attr(unix, allow(clippy::unnecessary_wraps))]
pub(crate) fn decode_sidecar_os_string(bytes: &[u8]) -> Option<OsString> {
    #[cfg(unix)]
    {
        Some(decode_os_string(bytes))
    }
    #[cfg(not(unix))]
    {
        decode_os_string(bytes)
    }
}

#[cfg(unix)]
fn decode_os_string(bytes: &[u8]) -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(bytes.to_vec())
}

#[cfg(windows)]
fn decode_os_string(bytes: &[u8]) -> Option<OsString> {
    use std::os::windows::ffi::OsStringExt;
    let (units, []) = bytes.as_chunks::<2>() else {
        return None;
    };
    let units = units.iter().map(|&unit| u16::from_le_bytes(unit)).collect::<Vec<_>>();
    Some(OsString::from_wide(&units))
}

#[cfg(not(any(unix, windows)))]
fn decode_os_string(bytes: &[u8]) -> Option<OsString> {
    String::from_utf8(bytes.to_vec()).ok().map(OsString::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::SystemTime;

    use crate::scan::ScanConfig;

    const LINES: ContentUnit = ContentUnit::Lines;
    const CODE: ContentUnit = ContentUnit::Code;
    const WORDS: ContentUnit = ContentUnit::Words;

    fn analyzed_index() -> (tempfile::TempDir, Index, AnalysisRequest) {
        let root = tempfile::tempdir().expect("root");
        fs::write(root.path().join("notes.md"), "<!-- @generated -->\none two\n").expect("write");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        let request = AnalysisRequest {
            profile: AnalysisSet::NONE.with_lines(),
            ..AnalysisRequest::default()
        };
        super::super::analyze_index(&mut index, request);
        (root, index, request)
    }

    /// A prose file and a code file, so a `code`-only request is genuinely narrower than
    /// `all` rather than accidentally equivalent on this fixture.
    ///
    /// The sidecars live outside the scanned tree: writing them inside would make the cache
    /// files themselves unanalyzed candidates and quietly defeat any "opened no file"
    /// claim.
    fn containment_fixture(profile: AnalysisSet) -> (tempfile::TempDir, tempfile::TempDir, Index) {
        let root = tempfile::tempdir().expect("root");
        let cache_dir = tempfile::tempdir().expect("cache dir");
        fs::write(root.path().join("notes.md"), "<!-- @generated -->\none two\n").expect("write");
        fs::write(root.path().join("main.rs"), "fn main() {\n    // hi\n}\n").expect("write");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        super::super::analyze_index(&mut index, request_for(profile));
        (root, cache_dir, index)
    }

    fn request_for(profile: AnalysisSet) -> AnalysisRequest {
        AnalysisRequest { profile, ..AnalysisRequest::default() }
    }

    fn scanned(root: &Path) -> Index {
        crate::scan::scan_into_index(root, &ScanConfig::default()).expect("scan").0
    }

    /// The sidecar of `unit` beside the snapshot path `cache`.
    fn sidecar(cache: &Path, unit: ContentUnit) -> PathBuf {
        content_cache_path(cache, unit)
    }

    /// Load the sidecars beside `cache` for `request`'s identity in `index`.
    fn load(index: &mut Index, request: AnalysisRequest, cache: &Path) -> ContentCacheLoad {
        let wanted = index.content_identity(request.profile);
        load_content_cache(index, &wanted, cache).expect("load")
    }

    /// Every record and roll-up a content tier answers with.
    fn records(index: &Index) -> Vec<(PathBuf, FileAnalysis)> {
        let content = index.content().expect("a content tier");
        content.records().map(|(path, record)| (path.to_path_buf(), record.clone())).collect()
    }

    /// The records a cold run of `profile` over `root` gives.
    fn cold(root: &Path, profile: AnalysisSet) -> Vec<(PathBuf, FileAnalysis)> {
        let mut index = scanned(root);
        super::super::analyze_index(&mut index, request_for(profile));
        records(&index)
    }

    /// Write `unit`'s set of `index`'s tier with `edit` applied to each record first, as a
    /// writer would have written records holding those outcomes.
    fn write_edited_set(
        index: &Index,
        cache: &Path,
        unit: ContentUnit,
        edit: impl Fn(&Path, &mut FileAnalysis),
    ) {
        let content = index.content().expect("a content tier");
        let identity = content.identity().expect("an identity").unit(unit);
        let edited = content
            .records()
            .map(|(path, record)| {
                let mut record = record.clone();
                edit(path, &mut record);
                (path, record)
            })
            .collect::<Vec<_>>();
        let records = edited.iter().map(|(path, record)| (*path, record)).collect::<Vec<_>>();
        let image = encode_unit(index, &identity, unit, &records, SetLimits::SHIPPED)
            .expect("encode")
            .expect("within its bounds");
        fs::write(sidecar(cache, unit), image).expect("write the set");
    }

    #[test]
    fn fractional_record_durations_are_converted_after_accumulation() {
        let mut total = Duration::ZERO;
        for _ in 0..1_000 {
            add_duration(&mut total, Duration::from_nanos(900));
        }

        assert_eq!(duration_micros(total), 900);
        assert_eq!(duration_micros(Duration::from_nanos(900)), 0);
    }

    #[test]
    fn restored_sidecar_does_not_claim_its_container_mtime_as_observation_time() {
        let (root, analyzed, request) = analyzed_index();
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&analyzed, &cache).expect("save");
        let mut restored = scanned(root.path());

        let loaded = load(&mut restored, request, &cache);

        assert!(loaded.usable && loaded.hits == 1, "{loaded:?}");
        let state =
            restored.content().and_then(super::super::ContentIndex::state).expect("tier state");
        assert_eq!(state.source, crate::Source::Cached);
        assert_eq!(state.observed_at_ns, None, "the sidecar stores no observation instant");
    }

    /// Restore rebuilds nested directory roll-ups, not only the root.
    ///
    /// The probe content digest hashes the root roll-up; the `ContentIndex` unit test is
    /// the in-memory H115 check. This is the sidecar-boundary half of that claim.
    #[test]
    fn sidecar_restore_rebuilds_nested_directory_rollups() {
        let root = tempfile::tempdir().expect("root");
        let cache_dir = tempfile::tempdir().expect("cache dir");
        fs::create_dir_all(root.path().join("a/b")).expect("dirs");
        fs::write(root.path().join("notes.md"), "one two\n").expect("write");
        fs::write(root.path().join("a/keep.rs"), "fn keep() {}\n").expect("write");
        fs::write(root.path().join("a/b/nested.rs"), "fn nested() {}\n").expect("write");
        let request = request_for(AnalysisSet::NONE.with_lines());
        let mut analyzed = scanned(root.path());
        super::super::analyze_index(&mut analyzed, request);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&analyzed, &cache).expect("save");

        let mut restored = scanned(root.path());
        let loaded = load(&mut restored, request, &cache);
        assert!(loaded.usable && loaded.hits == 3, "{loaded:?}");
        for dir in ["", "a", "a/b"] {
            assert_eq!(
                restored.content_rollup(Path::new(dir)),
                analyzed.content_rollup(Path::new(dir)),
                "{dir:?} roll-up"
            );
        }
    }

    #[test]
    fn operational_failure_in_a_valid_sidecar_is_not_reused() {
        let (root, analyzed, request) = analyzed_index();
        let store = tempfile::tempdir().expect("cache dir");
        let cache = store.path().join("content.cache");

        // Build a checksummed sidecar directly: the ordinary writer correctly excludes
        // this record, while the reader must still distrust an image another process can
        // create or modify.
        write_edited_set(&analyzed, &cache, LINES, |_, record| {
            record.lines = AnalyzerOutcome::unavailable(CoverageReason::IoError);
        });

        let mut restored = scanned(root.path());
        let loaded = load(&mut restored, request, &cache);
        assert!(loaded.usable, "the sidecar identity itself remains usable");
        assert_eq!((loaded.hits, loaded.stale), (0, 1));
        assert!(
            restored
                .content()
                .expect("prepared content tier")
                .file(Path::new("notes.md"))
                .is_none()
        );
        assert_eq!(restored.pending_analysis_candidates(request).len(), 1);
        assert_eq!(loaded.rewrite(request.profile), ContentUnits::of(request.profile));
    }

    #[test]
    fn unsupported_encoding_outcomes_round_trip_through_the_sidecar() {
        let root = tempfile::tempdir().expect("root");
        let store = tempfile::tempdir().expect("cache dir");
        fs::write(root.path().join("wide.rs"), [0xff, 0xfe, b'f', 0, b'n', 0])
            .expect("UTF-16 fixture");
        let request = request_for(AnalysisSet::ALL);
        let mut analyzed = scanned(root.path());
        super::super::analyze_index(&mut analyzed, request);
        let expected = analyzed
            .content()
            .and_then(|content| content.file(Path::new("wide.rs")))
            .cloned()
            .expect("analyzed record");
        let cache = store.path().join("content.cache");
        save_content_cache(&analyzed, &cache).expect("save");

        let mut restored = scanned(root.path());
        let loaded = load(&mut restored, request, &cache);
        assert!(loaded.usable && loaded.hits == 1, "{loaded:?}");
        let actual = restored
            .content()
            .and_then(|content| content.file(Path::new("wide.rs")))
            .expect("restored record");
        assert_eq!(actual, &expected);
        assert_eq!(actual.lines.coverage(), CoverageReason::UnsupportedEncoding);
        assert_eq!(
            actual.code.expect("code outcome").coverage(),
            CoverageReason::UnsupportedEncoding
        );
        assert_eq!(
            actual.words.expect("word outcome").coverage(),
            CoverageReason::UnsupportedEncoding
        );
    }

    /// A request is served by the sets of the units it names, whichever run wrote them: a
    /// `code` request after an `all` run reads the lines and code sets and no file, and
    /// answers what a cold `code` run answers in every displayed metric and per-unit
    /// outcome, with no trace of the words set it did not read.
    #[test]
    fn a_narrower_request_is_served_by_a_wider_runs_unit_sets() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");

        let narrower = request_for(AnalysisSet::NONE.with_code());
        let mut restored = scanned(root.path());
        let loaded = load(&mut restored, narrower, &cache);

        assert!(loaded.usable && loaded.hits == 2, "{loaded:?}");
        assert_eq!(loaded.restored, ContentUnits::of(narrower.profile));
        assert!(restored.pending_analysis_candidates(narrower).is_empty(), "no file is read");
        assert_eq!(loaded.rewrite(narrower.profile), ContentUnits::NONE, "and none is written");

        // Counts alone would not show a residue of the wider run, so compare every
        // displayed metric and per-unit outcome in each row and the total with a fresh
        // index that has never seen the cache.
        let mut cold = scanned(root.path());
        super::super::analyze_index(&mut cold, narrower);
        super::super::analyze_index(&mut restored, narrower);
        let values = |index: &Index| {
            let query = crate::query::Query {
                views: vec![crate::query::ViewSpec::Types],
                ..crate::query::Query::default()
            };
            let report = crate::query::report(
                index,
                &crate::test_support::read_of(index, query),
                std::time::UNIX_EPOCH,
                None,
            )
            .expect("metric report");
            let crate::query::Section::Metrics { summary, .. } = &report.sections[0] else {
                panic!("expected type metrics");
            };
            std::iter::once(&summary.total)
                .chain(&summary.rows)
                .map(|row| {
                    (
                        row.id.clone(),
                        (
                            row.analysis,
                            row.metrics,
                            row.lines_coverage.clone(),
                            row.code_coverage.clone(),
                            row.words_coverage.clone(),
                        ),
                    )
                })
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        assert_eq!(values(&restored), values(&cold), "wider cache history changes no row value");
        assert_eq!(records(&restored), records(&cold));
    }

    /// A request whose units only some sets hold restores no record, stages what the sets
    /// it has hold, and reads every file once for the units it lacks alone: the pass
    /// reports those units, and only those, as produced afresh. Its answer is a cold
    /// run's.
    #[test]
    fn a_unit_no_set_holds_is_read_for_alone() {
        let code = AnalysisSet::NONE.with_code();
        let words = AnalysisSet::NONE.with_words();
        for (stored, wanted) in [(code, AnalysisSet::ALL), (code, words), (words, code)] {
            let (root, cache_dir, index) = containment_fixture(stored);
            let cache = cache_dir.path().join("content.cache");
            save_content_cache(&index, &cache).expect("save");

            let mut restored = scanned(root.path());
            let loaded = load(&mut restored, request_for(wanted), &cache);
            let held = ContentUnits::of(stored);
            let shared = ContentUnits::of(wanted).iter().filter(|unit| held.contains(*unit));
            let shared = shared.fold(ContentUnits::NONE, ContentUnits::with);
            assert!(!loaded.usable && loaded.hits == 0, "{stored:?} for {wanted:?}: {loaded:?}");
            assert_eq!(loaded.restored, shared, "{stored:?} for {wanted:?}");
            assert_eq!(restored.pending_analysis_candidates(request_for(wanted)).len(), 2);

            let (report, fresh) =
                super::super::analyze_index_observed(&mut restored, request_for(wanted), None);
            assert_eq!(report.applied, 2, "{stored:?} for {wanted:?}: every file is read once");
            assert_eq!(fresh, ContentUnits::of(wanted).without(shared), "only the missed units");
            assert_eq!(records(&restored), cold(root.path(), wanted), "{stored:?} for {wanted:?}");

            let mut same = scanned(root.path());
            let hit = load(&mut same, request_for(stored), &cache);
            assert!(hit.usable && hit.hits == 2, "its own sets still restore: {hit:?}");
        }
    }

    /// The units a set holds are joined, not run again: a code set whose record says 999
    /// code lines, which no read of the file gives, is what an `all` request reports after
    /// reading the file for words alone.
    #[test]
    fn a_staged_unit_is_joined_rather_than_run_again() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::NONE.with_code());
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        write_edited_set(&index, &cache, CODE, |path, record| {
            if path == Path::new("main.rs") {
                record.code = Some(AnalyzerOutcome::analyzed(CodeMetrics {
                    code_lines: 999,
                    ..record.code.and_then(AnalyzerOutcome::value).expect("code metrics")
                }));
            }
        });

        let all = request_for(AnalysisSet::ALL);
        let mut restored = scanned(root.path());
        load(&mut restored, all, &cache);
        let (_, fresh) = super::super::analyze_index_observed(&mut restored, all, None);
        assert_eq!(fresh, ContentUnits::NONE.with(WORDS));
        let joined = restored
            .content()
            .and_then(|content| content.file(Path::new("main.rs")))
            .and_then(|record| record.code)
            .and_then(AnalyzerOutcome::value)
            .expect("code metrics");
        assert_eq!(joined.code_lines, 999, "the code unit was joined from its set, not re-run");
    }

    /// A lines record that does not describe the file's bytes, though its fingerprint
    /// matches, is caught by the read every partial file gets: the file is read again for
    /// every unit, and its record is a cold run's.
    #[test]
    fn a_lines_record_the_read_contradicts_is_read_again_for_every_unit() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::NONE.with_code());
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        write_edited_set(&index, &cache, LINES, |path, record| {
            if path == Path::new("main.rs") {
                record.lines = AnalyzerOutcome::analyzed(BasicMetrics {
                    physical_lines: 999,
                    ..record.lines.value().expect("line metrics")
                });
            }
        });

        let all = request_for(AnalysisSet::ALL);
        let mut restored = scanned(root.path());
        load(&mut restored, all, &cache);
        let (_, fresh) = super::super::analyze_index_observed(&mut restored, all, None);
        assert_eq!(fresh, ContentUnits::of(AnalysisSet::ALL), "main.rs was read for every unit");
        assert_eq!(records(&restored), cold(root.path(), AnalysisSet::ALL));
    }

    /// The join compares the read's bytes and detection with the cached lines record's as
    /// well as its line counts: a record whose detection the read contradicts, as a change
    /// of the bytes the content probe reads can leave the counts equal, or whose byte count
    /// it contradicts, is read again for every unit.
    #[test]
    fn a_lines_record_whose_detection_or_bytes_the_read_contradicts_is_read_again() {
        type Edit = fn(&mut FileAnalysis);
        let edits: [(&str, Edit); 2] = [
            ("detection", |record| {
                record.detection.file_type = FileTypeId::from_cache_str("python");
            }),
            ("bytes", |record| record.bytes += 1),
        ];
        for (name, edit) in edits {
            let (root, cache_dir, index) = containment_fixture(AnalysisSet::NONE.with_code());
            let cache = cache_dir.path().join("content.cache");
            save_content_cache(&index, &cache).expect("save");
            write_edited_set(&index, &cache, LINES, |path, record| {
                if path == Path::new("main.rs") {
                    edit(record);
                }
            });

            let all = request_for(AnalysisSet::ALL);
            let mut restored = scanned(root.path());
            let loaded = load(&mut restored, all, &cache);
            assert_eq!(
                loaded.restored,
                ContentUnits::of(AnalysisSet::NONE.with_code()),
                "{name}: the edited lines set still restores, so only the join can catch it"
            );
            let (_, fresh) = super::super::analyze_index_observed(&mut restored, all, None);
            assert_eq!(fresh, ContentUnits::of(AnalysisSet::ALL), "{name}: read for every unit");
            assert_eq!(records(&restored), cold(root.path(), AnalysisSet::ALL), "{name}");
        }
    }

    /// Each unit's set is its own file, so answering another analyzer set evicts nothing:
    /// a `code` run after an `all` run leaves the words set in place, and `all` still
    /// restores whole.
    #[test]
    fn another_analyzer_set_evicts_no_unit_set() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let words = fs::read(sidecar(&cache, WORDS)).expect("the words set");

        let narrower = request_for(AnalysisSet::NONE.with_code());
        let mut restored = scanned(root.path());
        load(&mut restored, narrower, &cache);
        super::super::analyze_index(&mut restored, narrower);
        save_content_cache(&restored, &cache).expect("resave every unit the code tier holds");
        assert_eq!(fs::read(sidecar(&cache, WORDS)).expect("kept"), words, "words untouched");

        let mut wide = scanned(root.path());
        let hit = load(&mut wide, request_for(AnalysisSet::ALL), &cache);
        assert!(hit.usable && hit.hits == 2, "all still restores whole: {hit:?}");
    }

    /// Byte offset of the engine fingerprint: after the magic and the format version, where
    /// a snapshot's prologue puts it.
    const ENGINE_OFFSET: usize = MAGIC.len() + 4;

    /// Byte offset of the path encoding, which follows the engine fingerprint.
    const PATH_ENCODING_OFFSET: usize = ENGINE_OFFSET + 8;

    /// Byte offset of the options fingerprint: after the path encoding, the entry tier,
    /// which holds the type rules, and the analyzer set.
    const OPTIONS_OFFSET: usize = PATH_ENCODING_OFFSET + 1 + ENTRY_TIER_BYTES + 1;

    /// Recompute a rewritten image's checksum, so the rewrite is the only thing wrong with it.
    fn reseal(image: &mut [u8]) {
        let payload_len = image.len() - CHECKSUM_BYTES - TRAILER.len();
        let checksum = crate::snapshot::crc32c(&image[..payload_len]);
        image[payload_len..payload_len + CHECKSUM_BYTES].copy_from_slice(&checksum.to_le_bytes());
    }

    /// Where `analyzer`'s version is in a set's header: after its length-prefixed id.
    fn version_offset(image: &[u8], analyzer: AnalyzerId) -> usize {
        let id = analyzer.0.as_bytes();
        let at = image.windows(id.len()).position(|window| window == id).expect("the analyzer");
        at + id.len()
    }

    #[test]
    fn corruption_is_a_clean_miss() {
        let (root, index, request) = analyzed_index();
        let cache = root.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let mut bytes = fs::read(sidecar(&cache, LINES)).expect("read");
        assert_eq!(bytes[PATH_ENCODING_OFFSET], crate::snapshot::path_encoding());
        // A header byte flipped without resealing: the checksum no longer matches.
        bytes[PATH_ENCODING_OFFSET] ^= 0xff;
        fs::write(sidecar(&cache, LINES), bytes).expect("corrupt");
        let mut restored = scanned(root.path());
        assert_eq!(load(&mut restored, request, &cache), ContentCacheLoad::default());
    }

    /// A sidecar's records answer only the engine and entry tier they were analyzed under.
    /// Another engine's sidecar, one of another format, and one analyzed over another scope
    /// are clean misses even though every record's path and fingerprint still match; one
    /// analyzed with `.gitignore` observation off answers a request with it on, because no
    /// metric depends on observation.
    #[test]
    fn a_sidecar_from_another_engine_or_scope_is_a_clean_miss() {
        let (root, index, request) = analyzed_index();
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let lines = sidecar(&cache, LINES);
        let saved = fs::read(&lines).expect("read");
        let load_into = |config: &ScanConfig| {
            let (mut restored, _) =
                crate::scan::scan_into_index(root.path(), config).expect("scan");
            load(&mut restored, request, &cache)
        };
        let hit = load_into(&ScanConfig::default());
        assert!(hit.usable && hit.hits == 1, "the saved sidecar restores: {hit:?}");

        let mut other_engine = saved.clone();
        for byte in &mut other_engine[ENGINE_OFFSET..ENGINE_OFFSET + 8] {
            *byte = !*byte;
        }
        reseal(&mut other_engine);
        let mut older_format = saved.clone();
        older_format[MAGIC.len()..ENGINE_OFFSET].copy_from_slice(&8_u32.to_le_bytes());
        reseal(&mut older_format);
        for (name, image) in [("another engine", other_engine), ("format 8", older_format)] {
            fs::write(&lines, image).expect("rewrite");
            assert_eq!(load_into(&ScanConfig::default()), ContentCacheLoad::default(), "{name}");
        }

        fs::write(&lines, &saved).expect("restore");
        for config in [
            ScanConfig { max_depth: Some(4), ..ScanConfig::default() },
            ScanConfig { exclude_special: true, ..ScanConfig::default() },
        ] {
            assert_eq!(load_into(&config), ContentCacheLoad::default(), "{:?}", config.scope());
        }
        let blind = ScanConfig { read_controls: false, ..ScanConfig::default() };
        assert_eq!(load_into(&blind), hit, "observation is not part of the content identity");
    }

    /// The sidecar reads its entry tier through the shared codec, so a sealed image whose
    /// entry tier holds a byte no encoder writes is a clean miss rather than an identity
    /// that happens to compare unequal.
    #[test]
    fn a_sidecar_entry_tier_no_encoder_writes_is_a_clean_miss() {
        let (root, index, request) = analyzed_index();
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let saved = fs::read(sidecar(&cache, LINES)).expect("read");
        let reload = || load(&mut scanned(root.path()), request, &cache);
        assert!(reload().usable, "the saved sidecar restores");

        // The entry tier follows the path encoding; its scope flags follow the depth bound.
        let flags_at = PATH_ENCODING_OFFSET + 1 + crate::stored_state::BOUND_BYTES;
        let mut unknown_flag = saved;
        assert_eq!(unknown_flag[flags_at], 0, "the default scope sets no flag");
        unknown_flag[flags_at] |= 1 << 7;
        reseal(&mut unknown_flag);
        fs::write(sidecar(&cache, LINES), unknown_flag).expect("rewrite");
        assert_eq!(reload(), ContentCacheLoad::default());
    }

    /// Records answer only the analyzer versions and options they were counted under. A
    /// sidecar whose analyzers are another version, or whose options differ, is a clean
    /// miss even though its analyzer set, entries, and every record's fingerprint match.
    #[test]
    fn an_analyzer_version_change_invalidates_records() {
        let (root, index, request) = analyzed_index();
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let lines = sidecar(&cache, LINES);
        let saved = fs::read(&lines).expect("read");
        let reload = || load(&mut scanned(root.path()), request, &cache);
        let hit = reload();
        assert!(hit.usable && hit.hits == 1, "the saved sidecar restores: {hit:?}");

        // After the options fingerprint: the analyzer count, then the one analyzer's
        // length-prefixed id and its version.
        let count_at = OPTIONS_OFFSET + 8;
        let version_at = version_offset(&saved, super::super::CONTENT_BASIC);
        assert_eq!(saved[count_at], 1, "a lines request runs one analyzer");
        assert_eq!(&saved[count_at + 5..version_at], super::super::CONTENT_BASIC.0.as_bytes());
        assert_eq!(saved[version_at..version_at + 2], 1_u16.to_le_bytes());

        let mut other_version = saved.clone();
        other_version[version_at..version_at + 2].copy_from_slice(&2_u16.to_le_bytes());
        reseal(&mut other_version);
        let mut other_options = saved.clone();
        other_options[OPTIONS_OFFSET] ^= 1;
        reseal(&mut other_options);
        for (name, image) in [("another version", other_version), ("other options", other_options)]
        {
            fs::write(&lines, image).expect("rewrite");
            assert_eq!(reload(), ContentCacheLoad::default(), "{name}");
        }
        fs::write(&lines, &saved).expect("restore");
        assert_eq!(reload(), hit, "the unchanged image still restores");
    }

    /// A version or option change to one unit's analyzers misses that unit's set alone:
    /// an `all` request restores the lines and words sets, stages every file, reads it for
    /// code alone, and writes back the code set and no other.
    #[test]
    fn a_version_or_option_change_misses_only_its_units_set() {
        let all = request_for(AnalysisSet::ALL);
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let code = sidecar(&cache, CODE);
        let saved = fs::read(&code).expect("the code set");

        let version_at = version_offset(&saved, super::super::CODE_SLOC);
        let mut other_version = saved.clone();
        other_version[version_at] ^= 0x40;
        reseal(&mut other_version);
        let mut other_options = saved.clone();
        other_options[OPTIONS_OFFSET] ^= 1;
        reseal(&mut other_options);
        for (name, image) in [("another version", other_version), ("other options", other_options)]
        {
            fs::write(&code, image).expect("rewrite the code set");
            let untouched = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
            for unit in [LINES, WORDS] {
                let file = fs::File::options().write(true).open(sidecar(&cache, unit));
                file.expect("open").set_modified(untouched).expect("age the set");
            }

            let mut restored = scanned(root.path());
            let loaded = load(&mut restored, all, &cache);
            let kept = ContentUnits::NONE.with(LINES).with(WORDS);
            assert_eq!((loaded.usable, loaded.restored), (false, kept), "{name}: {loaded:?}");
            let (report, fresh) = super::super::analyze_index_observed(&mut restored, all, None);
            assert_eq!(report.applied, 2, "{name}: each file is read once");
            assert_eq!(fresh, ContentUnits::NONE.with(CODE), "{name}: for code alone");
            assert_eq!(records(&restored), cold(root.path(), AnalysisSet::ALL), "{name}");

            save_content_units(&restored, &cache, loaded.rewrite(all.profile).union(fresh))
                .expect("save the changed sets");
            assert_eq!(fs::read(&code).expect("rewritten"), saved, "{name}: code rewritten");
            for unit in [LINES, WORDS] {
                let modified = fs::metadata(sidecar(&cache, unit)).and_then(|meta| meta.modified());
                assert_eq!(modified.expect("mtime"), untouched, "{name}: {unit:?} not rewritten");
            }
        }
    }

    /// A save writes a record only for a file this pass verified. Records restored beside
    /// a snapshot over a subtree whose verification was withdrawn, here by a pass that
    /// began over `sub` and has not finished, describe retained facts nobody re-checked,
    /// so they stay out of the sidecar while records for the verified rest of the tree
    /// are written.
    #[test]
    fn records_under_an_unverified_subtree_are_not_written() {
        let root = tempfile::tempdir().expect("root");
        let store = tempfile::tempdir().expect("cache dir");
        fs::write(root.path().join("top.md"), "one two\n").expect("write");
        fs::create_dir(root.path().join("sub")).expect("mkdir");
        fs::write(root.path().join("sub").join("inner.md"), "three\n").expect("write");
        let config = ScanConfig::default();
        let lines = request_for(AnalysisSet::NONE.with_lines());
        let (snapshot_path, cache) = (store.path().join("tree.fdu"), store.path().join("first"));

        let (mut scanned, _) = crate::scan::scan_into_index(root.path(), &config).expect("scan");
        super::super::analyze_index(&mut scanned, lines);
        crate::snapshot::save(&scanned, &snapshot_path).expect("save snapshot");
        save_content_cache(&scanned, &cache).expect("save sidecar");

        let mut restored = crate::snapshot::load_with_types(&snapshot_path, config.types_shared())
            .expect("load")
            .expect("a usable snapshot");
        assert_eq!(load(&mut restored, lines, &cache).hits, 2);
        crate::scan::reconcile(&mut restored, &config, &mut |_| {}).expect("reconcile");
        restored.begin_reconcile(Path::new("sub")).expect("withdraw trust over sub");

        let content = restored.content().expect("content");
        let writable = |path: &str| {
            let record = content.file(Path::new(path)).expect("a restored record");
            crate::stored_state::content_record_writable(&restored, Path::new(path), record)
        };
        assert!(writable("top.md"), "a verified file's record is written");
        assert!(!writable("sub/inner.md"), "a record under an unverified subtree is not");

        let rewritten = store.path().join("second");
        save_content_cache(&restored, &rewritten).expect("resave");
        let (mut fresh, _) = crate::scan::scan_into_index(root.path(), &config).expect("scan");
        let loaded = load(&mut fresh, lines, &rewritten);
        assert!(loaded.usable && loaded.hits == 1, "only the verified record: {loaded:?}");
        let fresh_content = fresh.content().expect("content");
        assert!(fresh_content.file(Path::new("top.md")).is_some());
        assert!(fresh_content.file(Path::new("sub/inner.md")).is_none());
    }

    /// A set over its record or byte bound is not written, and the error names each such
    /// unit and its bound; every other unit's set is still written.
    #[test]
    fn a_set_over_its_bound_is_not_written_and_its_unit_is_named() {
        let (_root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        let every = ContentUnits::of(AnalysisSet::ALL);

        let over_records = SetLimits { records: 1, ..SetLimits::SHIPPED };
        let error = save_units_within(&index, &cache, every, over_records).expect_err("bounded");
        // Without a lines set, no other unit's record can be composed, so the warning says
        // the files are read again for every unit.
        assert!(error.to_string().contains("again for every unit"), "{error}");
        let metrics_units: Vec<ContentUnit> = AnalysisSet::ALL.units().collect();
        for &unit in &metrics_units {
            assert!(!sidecar(&cache, unit).exists(), "{unit:?} is not written");
            let named = format!("{} set holds 2 records, over its limit of 1", unit.label());
            assert!(error.to_string().contains(&named), "{named} in {error}");
        }
        let code_only = ContentUnits::of(AnalysisSet::NONE.with_code())
            .without(ContentUnits::of(AnalysisSet::NONE.with_lines()));
        let error = save_units_within(&index, &cache, code_only, over_records).expect_err("over");
        assert!(error.to_string().contains("again for those units"), "{error}");

        save_content_cache(&index, &cache).expect("within the shipped bounds");
        let size = |unit| fs::metadata(sidecar(&cache, unit)).expect("written").len();
        let smallest = metrics_units.iter().copied().min_by_key(|unit| size(*unit)).expect("one");
        let bound = SetLimits { bytes: size(smallest), ..SetLimits::SHIPPED };
        for &unit in &metrics_units {
            fs::remove_file(sidecar(&cache, unit)).expect("start over");
        }
        let error = save_units_within(&index, &cache, every, bound).expect_err("bounded");
        assert!(sidecar(&cache, smallest).exists(), "the set within its bound is written");
        for unit in metrics_units.iter().copied().filter(|unit| *unit != smallest) {
            assert!(!sidecar(&cache, unit).exists(), "{unit:?} is not written");
            let named = format!("{} set exceeds its limit of {} bytes", unit.label(), bound.bytes);
            assert!(error.to_string().contains(&named), "{named} in {error}");
        }
        assert!(!error.to_string().contains(&format!("{} set", smallest.label())), "{error}");
    }

    /// The single sidecar of format 8 and earlier is never read, is reported stale with no
    /// unit, and goes with the first save of this format, which writes every unit's set.
    #[test]
    fn a_format_8_sidecar_is_reported_stale_and_removed_by_the_first_save() {
        let (_root, cache_dir, index) = containment_fixture(AnalysisSet::NONE.with_code());
        let snapshot = cache_dir.path().join("0123456789abcdef.metadata.bin");
        let legacy = crate::cache::CachePaths::from_metadata(&snapshot).legacy_analysis();
        let mut image = MAGIC.to_vec();
        image.extend_from_slice(&8_u32.to_le_bytes());
        fs::write(&legacy, &image).expect("a format 8 sidecar");
        let status = identify_sidecar(&legacy, None).expect("identify").expect("fdu's sidecar");
        assert_eq!(status.unit, None);
        assert_eq!(
            status.state,
            crate::cache::ContentState::Stale(crate::cache::StaleReason::OlderFormat {
                version: 8
            })
        );

        let no_records = SetLimits { records: 0, ..SetLimits::SHIPPED };
        let units = ContentUnits::of(AnalysisSet::NONE.with_code());
        save_units_within(&index, &snapshot, units, no_records).expect_err("all sets over bound");
        assert_eq!(fs::read(&legacy).expect("legacy survives an unsuccessful save"), image);

        save_content_cache(&index, &snapshot).expect("save");
        assert!(!legacy.exists(), "the first save of this format removes it");
        for unit in [LINES, CODE] {
            let status = identify_sidecar(
                &content_cache_path(&snapshot, unit),
                Some(crate::cache::SidecarUnit::Known(unit)),
            )
            .expect("identify")
            .expect("written");
            assert_eq!(status.unit, Some(crate::cache::SidecarUnit::Known(unit)));
            assert!(matches!(status.state, crate::cache::ContentState::Current(_)), "{status:?}");
        }
    }

    /// Which formats each kind of name pairs with: a known unit's name any, an unknown
    /// unit's only format 9 or later, the unlabelled name only format 8 or earlier, and
    /// each a file that ends before its version.
    #[test]
    fn each_name_pairs_with_the_formats_that_write_it() {
        use crate::cache::SidecarUnit;

        let cache = tempfile::tempdir().expect("cache");
        let path = cache.path().join("sidecar");
        let known = SidecarUnit::Known(LINES);
        let unknown = SidecarUnit::Unknown("structure".into());
        for (version, paired) in [
            (Some(8), [true, false, true]),
            (Some(FIRST_UNIT_SET_FORMAT), [true, true, false]),
            (Some(FIRST_UNIT_SET_FORMAT + 1), [true, true, false]),
            (None, [true, true, true]),
        ] {
            let mut image = MAGIC.to_vec();
            image.extend(version.map(u32::to_le_bytes).into_iter().flatten());
            fs::write(&path, &image).expect("a sidecar");
            let found = [Some(&known), Some(&unknown), None]
                .map(|unit| paired_sidecar_bytes(&path, unit).expect("read").is_some());
            assert_eq!(found, paired, "format {version:?}: known, unknown, unlabelled");
        }
    }

    /// The unlabelled name of one metadata path can be a unit's sidecar of another: that of
    /// `foo.lines` is the lines set of `foo`, and that of `x.lines.metadata.bin` the lines
    /// set of `x.metadata.bin`. A set of this format there is the other snapshot's, so the
    /// status, save, and clear of the first leave it alone.
    #[test]
    fn a_legacy_name_holding_another_snapshots_set_is_left_alone() {
        let profile = AnalysisSet::NONE.with_code();
        let (root, cache_dir, index) = containment_fixture(profile);
        for (owner, colliding) in [("foo", "foo.lines"), ("x.metadata.bin", "x.lines.metadata.bin")]
        {
            let owner = cache_dir.path().join(owner);
            let colliding = cache_dir.path().join(colliding);
            let legacy = crate::cache::CachePaths::from_metadata(&colliding).legacy_analysis();
            assert_eq!(legacy, sidecar(&owner, LINES), "the two names meet");
            crate::snapshot::save(&index, &owner).expect("the owner's snapshot");
            save_content_cache(&index, &owner).expect("the owner's sets");
            let lines_set = fs::read(sidecar(&owner, LINES)).expect("the owner's lines set");

            crate::snapshot::save(&index, &colliding).expect("the other snapshot");
            let status = crate::cache::cache_status(&colliding).expect("status");
            assert!(
                status.content.iter().all(|content| content.unit.is_some()),
                "the owner's set is not the other snapshot's legacy sidecar: {status:?}"
            );
            save_content_cache(&index, &colliding).expect("the other snapshot's sets");
            assert_eq!(fs::read(sidecar(&owner, LINES)).expect("kept by a save"), lines_set);
            assert!(crate::cache::clear_cache(&colliding).expect("clear"));
            assert_eq!(fs::read(sidecar(&owner, LINES)).expect("kept by a clear"), lines_set);

            let hit = load(&mut scanned(root.path()), request_for(profile), &owner);
            assert!(hit.usable && hit.hits == 2, "the owner's sets still restore: {hit:?}");
        }
    }

    /// Re-address the sidecar's one record, leaving the image otherwise valid.
    ///
    /// The path is swapped in its stored encoding and the checksum recomputed, so the only
    /// thing wrong with the result is where the record claims to live.
    fn readdress_record(image: &[u8], from: &Path, to: &Path) -> Vec<u8> {
        let encode = |path: &Path| {
            let mut bytes = Vec::new();
            crate::snapshot::put_os_str(&mut bytes, path.as_os_str()).expect("encode");
            bytes
        };
        let (from, to) = (encode(from), encode(to));
        let payload = integrity_payload(image).expect("a valid sidecar");
        let at = payload.windows(from.len()).position(|window| window == from).expect("the path");
        assert_eq!(
            payload.windows(from.len()).rposition(|window| window == from),
            Some(at),
            "the record's path must appear once, or the rewrite is ambiguous"
        );
        let mut rewritten = [&payload[..at], to.as_slice(), &payload[at + from.len()..]].concat();
        let checksum = crate::snapshot::crc32c(&rewritten);
        rewritten.extend_from_slice(&checksum.to_le_bytes());
        rewritten.extend_from_slice(TRAILER);
        rewritten
    }

    fn two_record_sidecar() -> (tempfile::TempDir, tempfile::TempDir, AnalysisRequest, PathBuf) {
        let root = tempfile::tempdir().expect("root");
        let cache_dir = tempfile::tempdir().expect("cache dir");
        fs::write(root.path().join("a.md"), "one\n").expect("write first");
        fs::write(root.path().join("z.md"), "two\n").expect("write second");
        let request = request_for(AnalysisSet::NONE.with_lines());
        let mut index = scanned(root.path());
        super::super::analyze_index(&mut index, request);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        (root, cache_dir, request, cache)
    }

    fn assert_late_stream_miss_recovers(
        root: &tempfile::TempDir,
        request: AnalysisRequest,
        cache: &Path,
    ) {
        let mut restored = scanned(root.path());
        assert_eq!(load(&mut restored, request, cache), ContentCacheLoad::default());
        assert!(restored.content().is_none(), "a late miss exposes no accepted prefix");
        assert!(
            restored.content_rollup(Path::new("")).is_none(),
            "a late miss exposes no roll-up from the accepted prefix"
        );

        let analyzed = super::super::analyze_index(&mut restored, request);
        assert_eq!(analyzed.applied, 2, "both files are reanalyzed after the miss");
        assert_eq!(restored.content().expect("reanalyzed content").len(), 2);
        assert_eq!(
            restored.content_rollup(Path::new("")).expect("rebuilt root roll-up").total.files,
            2
        );
    }

    #[test]
    fn malformed_second_record_rolls_back_the_valid_prefix() {
        let (root, _cache_dir, request, cache) = two_record_sidecar();
        let image = fs::read(sidecar(&cache, LINES)).expect("read");
        let malformed = readdress_record(&image, Path::new("z.md"), Path::new("../outside.md"));
        fs::write(sidecar(&cache, LINES), malformed).expect("rewrite");

        assert_late_stream_miss_recovers(&root, request, &cache);
    }

    #[test]
    fn checksummed_trailing_bytes_roll_back_all_records() {
        let (root, _cache_dir, request, cache) = two_record_sidecar();
        let image = fs::read(sidecar(&cache, LINES)).expect("read");
        let mut payload = integrity_payload(&image).expect("valid sidecar").to_vec();
        payload.extend_from_slice(b"trailing");
        let checksum = crate::snapshot::crc32c(&payload);
        payload.extend_from_slice(&checksum.to_le_bytes());
        payload.extend_from_slice(TRAILER);
        fs::write(sidecar(&cache, LINES), payload).expect("rewrite");

        assert_late_stream_miss_recovers(&root, request, &cache);
    }

    /// A unit set that fails late is a miss for its unit alone: the code set's malformed
    /// second record costs a `code` request the code unit, and the lines set still stages
    /// both files for a read of code alone.
    #[test]
    fn a_late_failure_misses_only_its_units_set() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::NONE.with_code());
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let image = fs::read(sidecar(&cache, CODE)).expect("read");
        let malformed = readdress_record(&image, Path::new("notes.md"), Path::new("../out.md"));
        fs::write(sidecar(&cache, CODE), malformed).expect("rewrite");

        let code = request_for(AnalysisSet::NONE.with_code());
        let mut restored = scanned(root.path());
        let loaded = load(&mut restored, code, &cache);
        assert_eq!((loaded.restored, loaded.hits), (ContentUnits::NONE.with(LINES), 0));
        let (_, fresh) = super::super::analyze_index_observed(&mut restored, code, None);
        assert_eq!(fresh, ContentUnits::NONE.with(CODE));
        assert_eq!(records(&restored), cold(root.path(), code.profile));
    }

    /// A sidecar is untrusted, and each record names a path under the root it claims.
    ///
    /// The guard used to ask `is_absolute`, which is the wrong question for "does this stay
    /// inside". `..` is not absolute on any platform, and on Windows neither is a rooted
    /// path with no drive (`\rooted`) or a drive-relative one (`C:relative`). A record that
    /// leaves the root now makes the whole sidecar a clean miss, like any other malformed
    /// image, while an ordinary relative record still restores.
    #[test]
    fn a_record_that_leaves_the_root_is_a_clean_miss() {
        // (record path, whether the sidecar restores)
        let mut cases =
            vec![("notes.md", true), ("../escape.md", false), ("nested/../../escape.md", false)];
        #[cfg(unix)]
        cases.push(("/absolute.md", false));
        #[cfg(windows)]
        cases.extend([
            (r"C:\absolute.md", false),
            (r"\rooted-without-drive.md", false),
            ("C:drive-relative.md", false),
        ]);

        for (record_path, restores) in cases {
            // The rule the parser asks, on the bare path: every component must be normal.
            assert_eq!(
                record_path_stays_inside_root(Path::new(record_path)),
                restores,
                "{record_path:?}"
            );

            let (root, index, request) = analyzed_index();
            let cache = root.path().join("content.cache");
            save_content_cache(&index, &cache).expect("save");
            let image = fs::read(sidecar(&cache, LINES)).expect("read");
            let rewritten = readdress_record(&image, Path::new("notes.md"), Path::new(record_path));
            fs::write(sidecar(&cache, LINES), rewritten).expect("re-address");

            let mut restored = scanned(root.path());
            let loaded = load(&mut restored, request, &cache);
            if restores {
                assert!(loaded.usable, "{record_path:?} must restore: {loaded:?}");
                assert_eq!(loaded.hits, 1, "{record_path:?} must restore: {loaded:?}");
            } else {
                assert_eq!(
                    loaded,
                    ContentCacheLoad::default(),
                    "{record_path:?} leaves the root, so the sidecar must be a clean miss"
                );
            }
        }
    }

    /// Write `unit`'s set of `index`'s tier with its records in reverse order, as a save
    /// that listed the files in another order would have written it.
    fn write_reversed_set(index: &Index, cache: &Path, unit: ContentUnit) {
        let content = index.content().expect("a content tier");
        let identity = content.identity().expect("an identity").unit(unit);
        let mut records = content.records().collect::<Vec<_>>();
        records.reverse();
        let image = encode_unit(index, &identity, unit, &records, SetLimits::SHIPPED)
            .expect("encode")
            .expect("within its bounds");
        fs::write(sidecar(cache, unit), image).expect("write the set");
    }

    /// Load carries each path from the first set it reads to the next by position, since
    /// one save lists every set's files in one order. A set that lists them in another
    /// order still restores each file's outcome to that file: the carried path is taken
    /// only where the bytes are the same.
    #[test]
    fn a_set_listing_its_files_in_another_order_still_joins_by_path() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        write_reversed_set(&index, &cache, CODE);

        let all = request_for(AnalysisSet::ALL);
        let mut restored = scanned(root.path());
        let loaded = load(&mut restored, all, &cache);
        assert!(loaded.usable, "{loaded:?}");
        assert_eq!((loaded.hits, loaded.stale), (2, 0), "{loaded:?}");
        assert_eq!(records(&restored), cold(root.path(), all.profile));
    }

    /// Hard links share one fingerprint, so only the path bytes the join compares can tell
    /// a record of one link from the other's. With `x.md` and `x.rs` one inode, every unit
    /// saved, then a file that sorts first and only the lines set rewritten, the code and
    /// words sets sit one position behind the lines set, and a warm `all` still joins each
    /// record to its own path (review D, probe P-C7, on #241).
    #[test]
    fn hard_links_at_shifted_positions_join_by_path() {
        let tree = tempfile::tempdir().expect("tree");
        let cache_dir = tempfile::tempdir().expect("cache");
        let cache = cache_dir.path().join("content.cache");
        fs::write(tree.path().join("x.rs"), b"fn a() {\n    let b = 1; // c\n}\n// d\n")
            .expect("x.rs");
        fs::hard_link(tree.path().join("x.rs"), tree.path().join("x.md")).expect("hard link");
        let mut first = scanned(tree.path());
        super::super::analyze_index(&mut first, request_for(AnalysisSet::ALL));
        save_content_cache(&first, &cache).expect("save all");

        fs::write(tree.path().join("a0.txt"), b"first by name\n").expect("a0");
        let mut lines = scanned(tree.path());
        super::super::analyze_index(&mut lines, request_for(AnalysisSet::LINES_ONLY));
        save_content_cache(&lines, &cache).expect("save lines");

        let all = request_for(AnalysisSet::ALL);
        let mut warm = scanned(tree.path());
        let loaded = load(&mut warm, all, &cache);
        assert_eq!(loaded.stale, 0, "every record rejoins its own path: {loaded:?}");
        super::super::analyze_index(&mut warm, all);
        let cold = cold(tree.path(), all.profile);
        assert_eq!(records(&warm), cold);
        let record = |name| {
            let found = cold.iter().find(|(path, _)| path == Path::new(name));
            found.map(|(_, record)| record).expect("a record of each link")
        };
        let (md, rs) = (record("x.md"), record("x.rs"));
        assert!(
            md.code != rs.code || md.words != rs.words,
            "only links whose code or words outcomes differ test the join: {md:?} {rs:?}"
        );
    }

    /// A set read after one that failed part way finds its files by path past the failure
    /// as well as before it, where the failed set carried no path.
    #[test]
    fn a_set_read_after_one_that_failed_part_way_joins_every_record() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::NONE.with_code());
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        // The lines set lists main.rs, then notes.md, which now leaves the root.
        let image = fs::read(sidecar(&cache, LINES)).expect("read");
        let malformed = readdress_record(&image, Path::new("notes.md"), Path::new("../out.md"));
        fs::write(sidecar(&cache, LINES), malformed).expect("rewrite");

        let code = request_for(AnalysisSet::NONE.with_code());
        let mut restored = scanned(root.path());
        let loaded = load(&mut restored, code, &cache);
        assert_eq!(
            (loaded.restored, loaded.stale),
            (ContentUnits::NONE.with(CODE), 0),
            "the code set describes both files: {loaded:?}"
        );
    }

    /// A unit's set this process may not read is a miss for that unit alone, not a failed
    /// request, and the write of the unit it then owes replaces the file it could not read.
    #[cfg(unix)]
    #[test]
    fn a_set_this_process_may_not_read_is_a_miss_for_its_unit_alone() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let denied = sidecar(&cache, CODE);
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("chmod");

        let all = request_for(AnalysisSet::ALL);
        let mut restored = scanned(root.path());
        let wanted = restored.content_identity(all.profile);
        let loaded = load_content_cache(&mut restored, &wanted, &cache)
            .expect("an unreadable set is a miss, not an error");
        assert_eq!(loaded.restored, ContentUnits::NONE.with(LINES).with(WORDS), "{loaded:?}");
        assert!(!loaded.usable, "{loaded:?}");

        super::super::analyze_index(&mut restored, all);
        assert_eq!(records(&restored), cold(root.path(), all.profile));
        save_content_units(&restored, &cache, loaded.rewrite(all.profile)).expect("rewrite");
        let mut again = scanned(root.path());
        let reloaded = load(&mut again, all, &cache);
        assert!(reloaded.usable && reloaded.hits == 2, "the rewrite replaced it: {reloaded:?}");
    }

    /// Anything but a regular file at a unit's sidecar name, here a directory, is a miss
    /// for that unit alone; the write the unit then owes says it could not replace it.
    #[test]
    fn a_directory_at_a_sets_name_is_a_miss_for_its_unit_alone() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let occupied = sidecar(&cache, CODE);
        fs::remove_file(&occupied).expect("remove the code set");
        fs::create_dir(&occupied).expect("a directory in its place");
        fs::write(occupied.join("inside"), b"kept").expect("a file inside");

        let all = request_for(AnalysisSet::ALL);
        let mut restored = scanned(root.path());
        let wanted = restored.content_identity(all.profile);
        let loaded = load_content_cache(&mut restored, &wanted, &cache)
            .expect("a directory at a set's name is a miss, not an error");
        assert_eq!(loaded.restored, ContentUnits::NONE.with(LINES).with(WORDS), "{loaded:?}");

        super::super::analyze_index(&mut restored, all);
        assert_eq!(records(&restored), cold(root.path(), all.profile));
        let saved = save_content_units(&restored, &cache, loaded.rewrite(all.profile));
        let message = saved.expect_err("a directory cannot be replaced").to_string();
        assert!(message.contains(&*occupied.to_string_lossy()), "{message}");
        assert!(occupied.join("inside").is_file(), "the directory is left as it was");
    }

    /// Reading a FIFO at one unit's name misses only that unit. The rewrite after fresh
    /// analysis replaces the FIFO instead of waiting for a writer during comparison.
    #[cfg(unix)]
    #[test]
    fn a_fifo_at_a_sets_name_is_replaced_after_a_unit_miss() {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        use std::sync::mpsc;

        let (root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let occupied = sidecar(&cache, CODE);
        fs::remove_file(&occupied).expect("remove code set");
        assert!(
            std::process::Command::new("mkfifo").arg(&occupied).status().expect("mkfifo").success()
        );
        let (send, receive) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let all = request_for(AnalysisSet::ALL);
            let mut restored = scanned(root.path());
            let loaded = load(&mut restored, all, &cache);
            assert_eq!(loaded.restored, ContentUnits::NONE.with(LINES).with(WORDS), "{loaded:?}");
            super::super::analyze_index(&mut restored, all);
            assert_eq!(records(&restored), cold(root.path(), all.profile));
            save_content_units(&restored, &cache, loaded.rewrite(all.profile)).expect("rewrite");
            let mut again = scanned(root.path());
            let reloaded = load(&mut again, all, &cache);
            assert!(reloaded.usable && reloaded.hits == 2, "{reloaded:?}");
            send.send(()).expect("send completion");
        });
        let completion = receive.recv_timeout(Duration::from_secs(5));
        let release = completion.is_err().then(|| {
            let mut file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&occupied)
                .expect("release FIFO");
            file.write_all(b"different").expect("release a blocked read");
            file
        });
        worker.join().expect("writeback worker");
        drop(release);
        assert!(completion.is_ok(), "unit rewrite waited for a FIFO peer: {completion:?}");
        assert!(occupied.is_file(), "the FIFO was replaced by the unit set");
    }

    /// Reading a symlink or symlink loop at one unit's name misses only that unit without
    /// following the link, and writeback replaces the symlink without touching its target.
    #[cfg(unix)]
    #[test]
    fn a_symlink_at_a_sets_name_is_a_miss_and_replaced_without_touching_target() {
        let (root, cache_dir, index) = containment_fixture(AnalysisSet::ALL);
        let cache = cache_dir.path().join("content.cache");
        save_content_cache(&index, &cache).expect("save");
        let outside = tempfile::tempdir().expect("outside");
        let external = outside.path().join("external.code.analysis.bin");
        let occupied = sidecar(&cache, CODE);
        let original_bytes = fs::read(&occupied).expect("read original code sidecar");
        fs::write(&external, &original_bytes).expect("write external copy");
        let old_time = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        fs::OpenOptions::new()
            .write(true)
            .open(&external)
            .expect("open external")
            .set_modified(old_time)
            .expect("backdate external");
        let external_mtime =
            fs::metadata(&external).expect("external metadata").modified().expect("mtime");

        fs::remove_file(&occupied).expect("remove code set");
        std::os::unix::fs::symlink(&external, &occupied).expect("symlink to external");

        let all = request_for(AnalysisSet::ALL);
        let mut restored = scanned(root.path());
        let wanted = restored.content_identity(all.profile);
        let loaded = load_content_cache(&mut restored, &wanted, &cache)
            .expect("a symlink at a set's name is a unit miss, not an error");
        assert_eq!(loaded.restored, ContentUnits::NONE.with(LINES).with(WORDS), "{loaded:?}");
        assert!(!loaded.usable, "{loaded:?}");

        // A symlink loop at a unit's sidecar path is also a clean unit miss.
        let loop_other = cache_dir.path().join("loop.other");
        fs::remove_file(&occupied).expect("remove symlink");
        std::os::unix::fs::symlink(&loop_other, &occupied).expect("loop link 1");
        std::os::unix::fs::symlink(&occupied, &loop_other).expect("loop link 2");
        let mut looped = scanned(root.path());
        let loop_loaded = load_content_cache(&mut looped, &wanted, &cache)
            .expect("a symlink loop at a set's name is a unit miss, not an error");
        assert_eq!(loop_loaded.restored, ContentUnits::NONE.with(LINES).with(WORDS));

        // Restore the symlink to external and verify writeback replaces the symlink
        // atomically without mutating the external file.
        fs::remove_file(&occupied).expect("remove loop link 1");
        fs::remove_file(&loop_other).expect("remove loop link 2");
        std::os::unix::fs::symlink(&external, &occupied).expect("symlink to external again");
        super::super::analyze_index(&mut restored, all);
        assert_eq!(records(&restored), cold(root.path(), all.profile));
        save_content_units(&restored, &cache, loaded.rewrite(all.profile))
            .expect("replace symlink");
        assert!(
            fs::symlink_metadata(&occupied).expect("replaced metadata").file_type().is_file(),
            "writeback must replace the symlink with a regular file"
        );
        assert_eq!(
            fs::metadata(&external).expect("external metadata").modified().expect("mtime"),
            external_mtime,
            "writeback over a symlink must not touch the external file"
        );
        assert_eq!(fs::read(&external).expect("external bytes"), original_bytes);
    }

    fn valid_unit_prologue() -> [u8; UNIT_PROLOGUE_BYTES] {
        let mut prologue = [0u8; UNIT_PROLOGUE_BYTES];
        let version_start = MAGIC.len();
        let engine_start = version_start + 4;
        let encoding_at = engine_start + 8;
        prologue[..version_start].copy_from_slice(MAGIC);
        prologue[version_start..engine_start].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        prologue[engine_start..encoding_at]
            .copy_from_slice(&crate::snapshot::engine_fingerprint().to_le_bytes());
        prologue[encoding_at] = crate::snapshot::path_encoding();
        prologue
    }

    #[test]
    fn a_sidecar_that_grows_after_stat_is_read_only_to_the_limit_and_refused() {
        let cache = tempfile::tempdir().expect("cache");
        let path = cache.path().join("growing.analysis.bin");
        let prologue = valid_unit_prologue();
        let limit = u64::try_from(UNIT_PROLOGUE_BYTES + 8).expect("small limit");
        fs::write(&path, b"seed").expect("seed");
        let mut file = fs::File::open(&path).expect("open");
        let length = file.metadata().expect("observed metadata").len();
        let mut grown = prologue.to_vec();
        grown.extend_from_slice(&[b'x'; 32]);
        fs::write(&path, &grown).expect("grow the opened file after stat");

        assert!(read_unit_bytes(&mut file, length, limit).expect("bounded read").is_none());
        assert_eq!(file.stream_position().expect("position"), limit + 1, "one byte beyond limit");
        file.rewind().expect("rewind");
        assert!(read_unit_bytes(&mut file, limit + 16, limit).expect("oversized stat").is_none());
        assert_eq!(file.stream_position().expect("position"), 0, "no read when already oversized");

        let mut at_limit = prologue.to_vec();
        at_limit.extend_from_slice(b"boundary");
        fs::write(&path, &at_limit).expect("exact limit bytes");
        assert_eq!(read_unit_bytes(&mut file, limit, limit).expect("at limit"), Some(at_limit));
    }

    #[test]
    fn read_unit_bytes_rejects_invalid_prologue_and_short_files_without_reading_payload() {
        let cache = tempfile::tempdir().expect("cache");
        let prologue_len = u64::try_from(UNIT_PROLOGUE_BYTES).expect("prologue fits u64");

        // Short and empty files return None cleanly.
        for short_len in [0usize, 1, MAGIC.len() - 1, MAGIC.len(), UNIT_PROLOGUE_BYTES - 1] {
            let path = cache.path().join(format!("short-{short_len}.analysis.bin"));
            let prologue = valid_unit_prologue();
            fs::write(&path, &prologue[..short_len]).expect("write short");
            let mut file = fs::File::open(&path).expect("open short");
            let length = file.metadata().expect("metadata").len();
            assert!(
                read_unit_bytes(&mut file, length, MAX_CACHE_BYTES).expect("short read").is_none(),
                "short file of {short_len} bytes must be a miss"
            );
        }

        // Large bogus files with bad magic, version, engine fingerprint, or path encoding
        // fail after reading only the fixed prologue, without allocating or reading 512 MiB.
        let mut bad_magic = valid_unit_prologue();
        bad_magic[0] ^= 0xff;
        let mut bad_version = valid_unit_prologue();
        bad_version[MAGIC.len()..MAGIC.len() + 4]
            .copy_from_slice(&(FORMAT_VERSION - 1).to_le_bytes());
        let mut bad_engine = valid_unit_prologue();
        bad_engine[MAGIC.len() + 4] ^= 0xff;
        let mut bad_encoding = valid_unit_prologue();
        bad_encoding[UNIT_PROLOGUE_BYTES - 1] =
            bad_encoding[UNIT_PROLOGUE_BYTES - 1].wrapping_add(1);

        let padding = vec![0u8; 64 * 1024];
        for (label, header) in [
            ("bad-magic", bad_magic),
            ("bad-version", bad_version),
            ("bad-engine", bad_engine),
            ("bad-encoding", bad_encoding),
        ] {
            let path = cache.path().join(format!("{label}.analysis.bin"));
            {
                let mut file = fs::File::create(&path).expect("create bogus file");
                std::io::Write::write_all(&mut file, &header).expect("write bogus header");
                std::io::Write::write_all(&mut file, &padding).expect("write bogus payload");
            }
            let mut file = fs::File::open(&path).expect("open bogus file");
            let actual_length = file.metadata().expect("metadata").len();
            assert!(
                read_unit_bytes(&mut file, actual_length, MAX_CACHE_BYTES)
                    .expect("read bogus")
                    .is_none(),
                "{label} must be rejected"
            );
            assert_eq!(
                file.stream_position().expect("position"),
                prologue_len,
                "{label} must stop after validating the fixed prologue"
            );
            file.rewind().expect("rewind");
            // Even if stat reported MAX_CACHE_BYTES (512 MiB), validation must reject
            // before allocating or reading beyond the fixed prologue.
            assert!(
                read_unit_bytes(&mut file, MAX_CACHE_BYTES, MAX_CACHE_BYTES)
                    .expect("read claimed 512 MiB bogus")
                    .is_none(),
                "{label} with claimed MAX_CACHE_BYTES must be rejected"
            );
            assert_eq!(
                file.stream_position().expect("position"),
                prologue_len,
                "{label} must stop after validating the fixed prologue even for large stat length"
            );
        }

        // `u64::MAX` limit must not overflow when computing the read bound.
        let valid_path = cache.path().join("valid-u64-max.analysis.bin");
        let mut small_valid = valid_unit_prologue().to_vec();
        small_valid.extend_from_slice(b"tail");
        fs::write(&valid_path, &small_valid).expect("write valid");
        let mut file = fs::File::open(&valid_path).expect("open valid");
        let length = file.metadata().expect("metadata").len();
        assert_eq!(
            read_unit_bytes(&mut file, length, u64::MAX).expect("u64::MAX limit"),
            Some(small_valid)
        );
    }

    /// Two files, one of each family, that a test then edits between scan and read.
    fn mixed_tree() -> tempfile::TempDir {
        let tree = tempfile::tempdir().expect("tree");
        fs::write(tree.path().join("a.rs"), b"fn a() {}\n// c\n").expect("a");
        fs::write(tree.path().join("b.md"), b"# B\n\nwords here\n").expect("b");
        tree
    }

    /// Change `a.rs` so a read after the scan finds it other than the scan did.
    fn edit_after_scan(tree: &Path) {
        fs::write(tree.join("a.rs"), b"fn a() {}\n// c\n// longer now\n").expect("edit");
    }

    /// A staged file whose read for its missing units fails, here because it changed
    /// between the scan and the read, gives the record and roll-up a cold pass gives under
    /// the same failure, whichever units were stored and which are wanted.
    #[test]
    fn a_staged_file_whose_read_fails_answers_as_a_cold_read_does() {
        for (stored, wanted) in [
            (AnalysisSet::CODE_ONLY, AnalysisSet::ALL),
            (AnalysisSet::LINES_ONLY, AnalysisSet::CODE_ONLY),
            (AnalysisSet::WORDS_ONLY, AnalysisSet::ALL),
            (AnalysisSet::LINES_ONLY, AnalysisSet::ALL),
        ] {
            let tree = mixed_tree();
            let cache_dir = tempfile::tempdir().expect("cache");
            let cache = cache_dir.path().join("content.cache");
            let mut first = scanned(tree.path());
            super::super::analyze_index(&mut first, request_for(stored));
            save_content_cache(&first, &cache).expect("save");

            let mut warm = scanned(tree.path());
            let loaded = load(&mut warm, request_for(wanted), &cache);
            assert_eq!(loaded.hits, 0, "{stored:?}->{wanted:?}: every file is staged: {loaded:?}");
            let mut cold = scanned(tree.path());
            edit_after_scan(tree.path());
            super::super::analyze_index(&mut warm, request_for(wanted));
            super::super::analyze_index(&mut cold, request_for(wanted));
            assert_eq!(records(&warm), records(&cold), "{stored:?}->{wanted:?}");
            assert_eq!(
                warm.content_rollup(Path::new("")),
                cold.content_rollup(Path::new("")),
                "{stored:?}->{wanted:?}"
            );
            let changed = records(&warm).into_iter().find(|(path, _)| path == Path::new("a.rs"));
            let (_, changed) = changed.expect("a record of a.rs");
            assert!(!changed.is_reusable(), "the failed read is not a hit: {changed:?}");
        }
    }

    /// After a staged read fails and the run writes its sets, every request of every unit
    /// answers as a cold run does: the failure is in no set the run wrote, and a set it did
    /// not name keeps its own record.
    #[test]
    fn after_a_staged_read_fails_every_request_answers_as_a_cold_run() {
        let tree = mixed_tree();
        let cache_dir = tempfile::tempdir().expect("cache");
        let cache = cache_dir.path().join("content.cache");
        let mut first = scanned(tree.path());
        super::super::analyze_index(&mut first, request_for(AnalysisSet::ALL));
        save_content_cache(&first, &cache).expect("save all");
        // Without its set, a code request stages every file.
        fs::remove_file(sidecar(&cache, CODE)).expect("drop the code set");

        let code = request_for(AnalysisSet::CODE_ONLY);
        let mut warm = scanned(tree.path());
        load(&mut warm, code, &cache);
        edit_after_scan(tree.path());
        super::super::analyze_index(&mut warm, code);
        save_content_cache(&warm, &cache).expect("save code");

        for profile in [
            AnalysisSet::LINES_ONLY,
            AnalysisSet::CODE_ONLY,
            AnalysisSet::WORDS_ONLY,
            AnalysisSet::ALL,
        ] {
            let mut next = scanned(tree.path());
            load(&mut next, request_for(profile), &cache);
            super::super::analyze_index(&mut next, request_for(profile));
            assert_eq!(records(&next), cold(tree.path(), profile), "{profile:?}");
        }
    }

    #[test]
    fn sidecar_names_pair_with_the_metadata_snapshot_name() {
        for (unit, name) in [
            (LINES, "0123456789abcdef.lines.analysis.bin"),
            (CODE, "0123456789abcdef.code.analysis.bin"),
            (WORDS, "0123456789abcdef.words.analysis.bin"),
        ] {
            assert_eq!(
                content_cache_path(Path::new("0123456789abcdef.metadata.bin"), unit),
                PathBuf::from(name)
            );
        }
    }

    #[test]
    fn encode_unit_presizes_buffer_within_limits_and_matches_exact_bytes() {
        let tree = mixed_tree();
        let mut index = scanned(tree.path());
        super::super::analyze_index(&mut index, request_for(AnalysisSet::ALL));
        let owned = records(&index);
        let refs: Vec<(&Path, &FileAnalysis)> =
            owned.iter().map(|(path, record)| (path.as_path(), record)).collect();
        let identity = index.content_identity(AnalysisSet::ALL);

        for unit in [LINES, CODE, WORDS] {
            let estimate = estimated_unit_bytes(index.root_path(), unit, &refs, SetLimits::SHIPPED);
            let encoded =
                encode_unit(&index, &identity.unit(unit), unit, &refs, SetLimits::SHIPPED)
                    .expect("encode")
                    .expect("fits");
            assert!(
                estimate >= encoded.len(),
                "{unit:?}: estimate {estimate} should cover encoded length {}",
                encoded.len()
            );

            let tight = SetLimits { records: SetLimits::SHIPPED.records, bytes: 64 };
            assert_eq!(estimated_unit_bytes(index.root_path(), unit, &refs, tight), 64);
            assert!(
                encode_unit(&index, &identity.unit(unit), unit, &refs, tight)
                    .expect("encode")
                    .is_err()
            );
        }
    }

    #[test]
    fn restore_unit_skips_position_recording_when_no_later_unit_follows() {
        let tree = mixed_tree();
        let mut index = scanned(tree.path());
        super::super::analyze_index(&mut index, request_for(AnalysisSet::LINES_ONLY));
        let owned = records(&index);
        let refs: Vec<(&Path, &FileAnalysis)> =
            owned.iter().map(|(path, record)| (path.as_path(), record)).collect();
        let wanted = index.content_identity(AnalysisSet::LINES_ONLY);
        let image = encode_unit(&index, &wanted.unit(LINES), LINES, &refs, SetLimits::SHIPPED)
            .expect("encode")
            .expect("fits");

        let fresh = scanned(tree.path());
        let RestoreCandidates { slots, by_path, .. } =
            fresh.restore_analysis_candidates(wanted.analysis, Slot::new);
        let mut join = Join { slots, by_path, first: Vec::new() };
        let mut stream =
            parse_header(&image, fresh.root_path(), &wanted, LINES).expect("valid header");
        let stale = restore_unit(&mut stream, &mut join, false, &mut None).expect("restored");
        assert_eq!(stale, 0);
        assert_eq!(join.first.capacity(), 0, "single-unit restore must not allocate join.first");

        let RestoreCandidates { slots, by_path, .. } =
            fresh.restore_analysis_candidates(wanted.analysis, Slot::new);
        let mut multi_join = Join { slots, by_path, first: Vec::new() };
        let mut stream =
            parse_header(&image, fresh.root_path(), &wanted, LINES).expect("valid header");
        let stale = restore_unit(&mut stream, &mut multi_join, true, &mut None).expect("restored");
        assert_eq!(stale, 0);
        assert_eq!(multi_join.first.len(), refs.len());
    }

    #[test]
    fn single_pass_identify_sidecar_enforces_unit_version_pairing_and_truncation() {
        use crate::cache::{ContentState, SidecarUnit, StaleReason};

        let dir = tempfile::tempdir().expect("dir");
        let foreign = dir.path().join("foreign.analysis.bin");
        fs::write(&foreign, b"not-an-fdu-sidecar").expect("foreign");
        assert!(identify_sidecar(&foreign, None).expect("foreign legacy").is_none());
        assert!(
            identify_sidecar(&foreign, Some(SidecarUnit::Known(LINES)))
                .expect("foreign known")
                .is_none()
        );

        // Version 9 (unit-set format) must pair with Unknown/Known, NOT legacy None.
        let mut v9 = Vec::new();
        v9.extend_from_slice(MAGIC);
        v9.extend_from_slice(&FIRST_UNIT_SET_FORMAT.to_le_bytes());
        let v9_path = dir.path().join("v9.analysis.bin");
        fs::write(&v9_path, &v9).expect("v9");
        assert!(identify_sidecar(&v9_path, None).expect("v9 legacy").is_none());
        let unknown = identify_sidecar(&v9_path, Some(SidecarUnit::Unknown("future".into())))
            .expect("v9 unknown")
            .expect("paired");
        assert_eq!(unknown.state, ContentState::Stale(StaleReason::Unreadable));

        // Version 8 (legacy format) must pair with legacy None and Known, NOT Unknown.
        let mut v8 = Vec::new();
        v8.extend_from_slice(MAGIC);
        v8.extend_from_slice(&(FIRST_UNIT_SET_FORMAT - 1).to_le_bytes());
        let v8_path = dir.path().join("v8.analysis.bin");
        fs::write(&v8_path, &v8).expect("v8");
        assert!(
            identify_sidecar(&v8_path, Some(SidecarUnit::Unknown("future".into())))
                .expect("v8 unknown")
                .is_none()
        );
        let legacy = identify_sidecar(&v8_path, None).expect("v8 legacy").expect("paired");
        assert_eq!(
            legacy.state,
            ContentState::Stale(StaleReason::OlderFormat { version: FIRST_UNIT_SET_FORMAT - 1 })
        );

        // Truncated right after MAGIC (no version bytes) still claims the sidecar as unreadable.
        let short_path = dir.path().join("short.analysis.bin");
        fs::write(&short_path, MAGIC).expect("short");
        for unit in [None, Some(SidecarUnit::Known(LINES)), Some(SidecarUnit::Unknown("x".into()))]
        {
            let status = identify_sidecar(&short_path, unit).expect("short").expect("claimed");
            assert_eq!(status.state, ContentState::Stale(StaleReason::Unreadable));
        }
    }

    #[test]
    fn crafted_sidecar_claiming_max_records_with_short_payload_is_rejected_without_allocation() {
        let tree = mixed_tree();
        let index = scanned(tree.path());
        let wanted = index.content_identity(AnalysisSet::ALL);
        let unit_identity = wanted.unit(LINES);

        let mut crafted = Vec::new();
        crafted.extend_from_slice(MAGIC);
        crafted.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        crafted.extend_from_slice(&unit_identity.entries.engine.to_le_bytes());
        crafted.push(crate::snapshot::path_encoding());
        put_identity(&mut crafted, &unit_identity).expect("identity");
        crate::snapshot::put_os_str(&mut crafted, index.root_path().as_os_str()).expect("root");
        crafted.extend_from_slice(&MAX_RECORDS.to_le_bytes());
        let checksum = crate::snapshot::crc32c(&crafted);
        crafted.extend_from_slice(&checksum.to_le_bytes());
        crafted.extend_from_slice(TRAILER);

        assert!(
            parse_header(&crafted, index.root_path(), &wanted, LINES).is_none(),
            "parse_header must reject record counts impossible for the remaining payload bytes"
        );

        let path = tree.path().join("invalid-count.analysis.bin");
        fs::write(&path, &crafted).expect("write count fixture");
        let status = identify_sidecar(&path, Some(crate::cache::SidecarUnit::Known(LINES)))
            .expect("status")
            .expect("recognized sidecar");
        assert_eq!(
            status.state,
            crate::cache::ContentState::Stale(crate::cache::StaleReason::Unreadable)
        );

        // Even if `restore_unit` is handed a stream whose remaining count exceeds the
        // payload byte bound directly, it must return `None` without reserving `join.first`.
        let admission = wanted.admit_unit(LINES, &unit_identity).expect("admit");
        let mut stream = UnitStream { reader: Reader::new(&[]), remaining: MAX_RECORDS, admission };
        let RestoreCandidates { slots, by_path, .. } =
            index.restore_analysis_candidates(wanted.analysis, Slot::new);
        let mut join = Join { slots, by_path, first: Vec::new() };
        assert!(restore_unit(&mut stream, &mut join, true, &mut None).is_none());
        assert_eq!(
            join.first.capacity(),
            0,
            "restore_unit must not allocate join.first for impossible record counts"
        );
    }

    #[test]
    fn sidecar_prologue_observed_distinguishes_absent_nonregular_and_handle_bytes() {
        use crate::snapshot::ObservedFile;

        let dir = tempfile::tempdir().expect("dir");
        assert!(matches!(
            sidecar_prologue_observed(&dir.path().join("missing.analysis.bin")).expect("absent"),
            ObservedFile::Absent
        ));

        let nested_dir = dir.path().join("dir.analysis.bin");
        fs::create_dir(&nested_dir).expect("mkdir");
        assert!(matches!(
            sidecar_prologue_observed(&nested_dir).expect("dir"),
            ObservedFile::NonRegular
        ));

        let foreign = dir.path().join("foreign.analysis.bin");
        fs::write(&foreign, b"not-a-sidecar").expect("write foreign");
        assert!(matches!(
            sidecar_prologue_observed(&foreign).expect("foreign"),
            ObservedFile::Regular { bytes: 13, value: SidecarMatch::Foreign }
        ));

        let sidecar = dir.path().join("valid.analysis.bin");
        let mut payload = MAGIC.to_vec();
        payload.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        payload.extend_from_slice(b"body");
        fs::write(&sidecar, &payload).expect("write sidecar");
        assert!(matches!(
            sidecar_prologue_observed(&sidecar).expect("sidecar"),
            ObservedFile::Regular {
                bytes,
                value: SidecarMatch::Sidecar { version: Some(FORMAT_VERSION) },
            } if bytes == u64::try_from(payload.len()).expect("len fits u64")
        ));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;

            let link = dir.path().join("link.analysis.bin");
            std::os::unix::fs::symlink(&sidecar, &link).expect("symlink");
            let dangling = dir.path().join("dangling.analysis.bin");
            std::os::unix::fs::symlink(dir.path().join("nope"), &dangling).expect("dangling");
            let fifo = dir.path().join("fifo.analysis.bin");
            assert!(
                std::process::Command::new("mkfifo").arg(&fifo).status().expect("mkfifo").success()
            );
            for non_regular in [&link, &dangling, &fifo] {
                assert!(
                    matches!(
                        sidecar_prologue_observed(non_regular).expect("non-regular"),
                        ObservedFile::NonRegular
                    ),
                    "expected NonRegular for {}",
                    non_regular.display()
                );
            }

            if crate::test_support::require_permission_bits() {
                let denied = dir.path().join("denied.analysis.bin");
                fs::write(&denied, &payload).expect("write denied");
                fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("chmod 000");
                let observed = sidecar_prologue_observed(&denied);
                fs::set_permissions(&denied, fs::Permissions::from_mode(0o600))
                    .expect("restore perm");
                assert!(matches!(
                    observed.expect("denied"),
                    ObservedFile::Regular { bytes, value: SidecarMatch::Denied }
                        if bytes == u64::try_from(payload.len()).expect("len fits u64")
                ));
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn unix_byte_root_containment_matches_path_components_reference() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt as _;

        let samples: &[&[u8]] = &[
            b"",
            b".",
            b"..",
            b"/",
            b"/a",
            b"/a/b",
            b"a",
            b"a/",
            b"a/b",
            b"a//b",
            b"a/./b",
            b"./a/b",
            b"a/.",
            b"../a",
            b"a/..",
            b"a/../b",
            b"a/..b",
            b"a/b..",
            b"a/.../b",
            b"..hidden/file.rs",
            b"src/nested/file..rs",
            b"a/\xff/b",
            b"a/\xff/../b",
            b"a\0b",
            b"a/\0/../b",
        ];
        for &raw in samples {
            let path = Path::new(OsStr::from_bytes(raw));
            assert_eq!(
                unix_path_bytes_stay_inside_root(raw),
                record_path_stays_inside_root(path),
                "mismatch for {:?}",
                String::from_utf8_lossy(raw)
            );
        }
    }
}
