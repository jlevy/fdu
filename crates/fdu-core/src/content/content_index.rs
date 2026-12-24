//! Sparse per-file content records and precomputed directory/group rollups.

use std::borrow::{Borrow, Cow};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, btree_map::Entry as BTreeEntry};
use std::path::{Path, PathBuf};

use crate::stored_state::ContentTierIdentity;
use crate::{Freshness, Source};

use super::content_model::{
    AnalysisSet, AnalyzerOutcome, BasicMetrics, CodeMetrics, ContentProvenance, CoverageReason,
    FileAnalysis, WordMetrics,
};

/// Additive metrics and coverage for one analyzer unit.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct AnalyzerTally<T> {
    /// Files for which this analyzer produced a value.
    pub analyzed_files: u64,
    /// Additive values from analyzed files.
    pub metrics: T,
    /// Outcomes for every file on which the analyzer was requested.
    pub coverage: BTreeMap<CoverageReason, u64>,
}

/// Additive tally across records of one content-tier identity.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct MetricTally {
    /// Files represented, including unavailable outcomes.
    pub files: u64,
    /// Apparent bytes represented.
    pub bytes: u64,
    /// Shared lines-unit results.
    pub lines: AnalyzerTally<BasicMetrics>,
    /// Code-unit results; empty when the tier did not request code.
    pub code: AnalyzerTally<CodeMetrics>,
    /// Words-unit results; empty when the tier did not request words.
    pub words: AnalyzerTally<WordMetrics>,
}

impl MetricTally {
    fn add(&mut self, analysis: &FileAnalysis) {
        self.files = self.files.saturating_add(1);
        self.bytes = self.bytes.saturating_add(analysis.bytes);
        add_basic(&mut self.lines, analysis.lines);
        if let Some(outcome) = analysis.code {
            add_code(&mut self.code, outcome);
        }
        if let Some(outcome) = analysis.words {
            add_words(&mut self.words, outcome);
        }
    }

    fn subtract(&mut self, analysis: &FileAnalysis) {
        self.files = self.files.saturating_sub(1);
        self.bytes = self.bytes.saturating_sub(analysis.bytes);
        sub_basic(&mut self.lines, analysis.lines);
        if let Some(outcome) = analysis.code {
            sub_code(&mut self.code, outcome);
        }
        if let Some(outcome) = analysis.words {
            sub_words(&mut self.words, outcome);
        }
    }
}

fn add_coverage<T>(tally: &mut AnalyzerTally<T>, outcome: &AnalyzerOutcome<T>) {
    *tally.coverage.entry(outcome.coverage()).or_default() += 1;
    if outcome.coverage() == CoverageReason::Analyzed {
        tally.analyzed_files = tally.analyzed_files.saturating_add(1);
    }
}

fn sub_coverage<T>(tally: &mut AnalyzerTally<T>, outcome: &AnalyzerOutcome<T>) {
    if let Some(count) = tally.coverage.get_mut(&outcome.coverage()) {
        *count = count.saturating_sub(1);
        if *count == 0 {
            tally.coverage.remove(&outcome.coverage());
        }
    }
    if outcome.coverage() == CoverageReason::Analyzed {
        tally.analyzed_files = tally.analyzed_files.saturating_sub(1);
    }
}

fn add_basic(tally: &mut AnalyzerTally<BasicMetrics>, outcome: AnalyzerOutcome<BasicMetrics>) {
    add_coverage(tally, &outcome);
    let Some(value) = outcome.value() else { return };
    tally.metrics.physical_lines =
        tally.metrics.physical_lines.saturating_add(value.physical_lines);
    tally.metrics.blank_lines = tally.metrics.blank_lines.saturating_add(value.blank_lines);
    tally.metrics.nonblank_lines =
        tally.metrics.nonblank_lines.saturating_add(value.nonblank_lines);
    tally.metrics.raw_words = tally.metrics.raw_words.saturating_add(value.raw_words);
}

fn sub_basic(tally: &mut AnalyzerTally<BasicMetrics>, outcome: AnalyzerOutcome<BasicMetrics>) {
    sub_coverage(tally, &outcome);
    let Some(value) = outcome.value() else { return };
    tally.metrics.physical_lines =
        tally.metrics.physical_lines.saturating_sub(value.physical_lines);
    tally.metrics.blank_lines = tally.metrics.blank_lines.saturating_sub(value.blank_lines);
    tally.metrics.nonblank_lines =
        tally.metrics.nonblank_lines.saturating_sub(value.nonblank_lines);
    tally.metrics.raw_words = tally.metrics.raw_words.saturating_sub(value.raw_words);
}

fn add_code(tally: &mut AnalyzerTally<CodeMetrics>, outcome: AnalyzerOutcome<CodeMetrics>) {
    add_coverage(tally, &outcome);
    let Some(value) = outcome.value() else { return };
    tally.metrics.code_lines = tally.metrics.code_lines.saturating_add(value.code_lines);
    tally.metrics.comment_lines = tally.metrics.comment_lines.saturating_add(value.comment_lines);
    tally.metrics.code_blank_lines =
        tally.metrics.code_blank_lines.saturating_add(value.code_blank_lines);
}

fn sub_code(tally: &mut AnalyzerTally<CodeMetrics>, outcome: AnalyzerOutcome<CodeMetrics>) {
    sub_coverage(tally, &outcome);
    let Some(value) = outcome.value() else { return };
    tally.metrics.code_lines = tally.metrics.code_lines.saturating_sub(value.code_lines);
    tally.metrics.comment_lines = tally.metrics.comment_lines.saturating_sub(value.comment_lines);
    tally.metrics.code_blank_lines =
        tally.metrics.code_blank_lines.saturating_sub(value.code_blank_lines);
}

fn add_words(tally: &mut AnalyzerTally<WordMetrics>, outcome: AnalyzerOutcome<WordMetrics>) {
    add_coverage(tally, &outcome);
    let Some(value) = outcome.value() else { return };
    tally.metrics.paragraphs = tally.metrics.paragraphs.saturating_add(value.paragraphs);
    tally.metrics.visible_words = tally.metrics.visible_words.saturating_add(value.visible_words);
    tally.metrics.logical_word_stats.add_assign(value.logical_word_stats);
    tally.metrics.visible_logical_word_stats.add_assign(value.visible_logical_word_stats);
}

fn sub_words(tally: &mut AnalyzerTally<WordMetrics>, outcome: AnalyzerOutcome<WordMetrics>) {
    sub_coverage(tally, &outcome);
    let Some(value) = outcome.value() else { return };
    tally.metrics.paragraphs = tally.metrics.paragraphs.saturating_sub(value.paragraphs);
    tally.metrics.visible_words = tally.metrics.visible_words.saturating_sub(value.visible_words);
    sub_word_stats(&mut tally.metrics.logical_word_stats, value.logical_word_stats);
    sub_word_stats(&mut tally.metrics.visible_logical_word_stats, value.visible_logical_word_stats);
}

fn sub_word_stats(tally: &mut super::LogicalWordStats, value: super::LogicalWordStats) {
    tally.wide_chars = tally.wide_chars.saturating_sub(value.wide_chars);
    tally.nonwide_tokens = tally.nonwide_tokens.saturating_sub(value.nonwide_tokens);
    tally.nonwide_chars = tally.nonwide_chars.saturating_sub(value.nonwide_chars);
}

/// Content totals for one directory subtree.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct ContentRollUp {
    /// All sparse file records beneath this directory.
    pub total: MetricTally,
}

impl ContentRollUp {
    fn add(&mut self, analysis: &FileAnalysis) {
        self.total.add(analysis);
    }

    fn subtract(&mut self, analysis: &FileAnalysis) {
        self.total.subtract(analysis);
    }
}

/// A relative path ordered by its bytes rather than by its components.
///
/// `PathBuf`'s own ordering compares component by component, re-parsing both sides on
/// every comparison, and a `BTreeMap` keyed by it pays that on every descent: on a warm
/// content open over 52k files, `compare_components` and `Components::next` were a third
/// of the profile. Byte order is one `memcmp`, it is just as deterministic, and every
/// record beneath a directory is still contiguous -- they share the directory's bytes and
/// a separator as a prefix -- so the prefix range that invalidation relies on survives.
/// The sidecar is written in this order and read back by key, so the order is unobservable
/// outside this module.
///
/// `Path` equality ignores alternate separators, redundant separators, trailing separators,
/// and interior `.` components; raw bytes do not. Keys and lookups therefore pass through
/// [`normalized`], which borrows canonical paths without allocating and rebuilds from
/// `Path::components()` only when the spelling needs normalization.
#[derive(Clone, PartialEq, Eq, Debug)]
struct PathKey(PathBuf);

impl PathKey {
    fn new(path: PathBuf) -> Self {
        match normalized(&path) {
            Cow::Borrowed(_) => Self(path),
            Cow::Owned(rebuilt) => Self(rebuilt),
        }
    }

    fn bytes(&self) -> &[u8] {
        self.0.as_os_str().as_encoded_bytes()
    }
}

pub(super) fn needs_normalization(bytes: &[u8]) -> bool {
    let sep = std::path::MAIN_SEPARATOR as u8;
    if std::path::MAIN_SEPARATOR != '/' && std::path::is_separator('/') && bytes.contains(&b'/') {
        return true;
    }
    if bytes.len() > 1 && bytes[bytes.len() - 1] == sep {
        return true;
    }
    let mut rest = bytes;
    while let Some(pos) = rest.iter().position(|&b| b == sep) {
        let after = &rest[pos + 1..];
        if after.first().is_some_and(|&next| {
            next == sep || (next == b'.' && (after.len() == 1 || after[1] == sep))
        }) {
            return true;
        }
        rest = after;
    }
    false
}

/// `path` spelled the way [`PathKey`] spells it.
pub(super) fn normalized(path: &Path) -> Cow<'_, Path> {
    if needs_normalization(path_bytes(path)) {
        Cow::Owned(path.components().collect())
    } else {
        Cow::Borrowed(path)
    }
}

impl Ord for PathKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bytes().cmp(other.bytes())
    }
}

impl PartialOrd for PathKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// Lookups borrow the key as bytes, so `get` and `remove` take a `&Path` without
// allocating. The contract `Borrow` demands -- that the borrowed form orders the same
// way as the owned one -- holds by construction: `Ord` above *is* the byte order.
impl Borrow<[u8]> for PathKey {
    fn borrow(&self) -> &[u8] {
        self.bytes()
    }
}

pub(super) fn path_bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

/// Optional derived-data tier owned by an index only after analysis is enabled.
///
/// The tier holds records of exactly one [`ContentTierIdentity`]: preparing it for another
/// identity clears it, and a record of another identity is refused. So every record the
/// tier holds answers the request it was prepared for, and none answers any other.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ContentIndex {
    identity: Option<ContentTierIdentity>,
    state: Option<ContentTierState>,
    files: BTreeMap<PathKey, FileAnalysis>,
    rollups: HashMap<PathBuf, ContentRollUp>,
    /// Outcomes a sidecar restored for a file under its fingerprint from some but not all
    /// of the unit sets the tier's identity needs, each holding the lines unit: not
    /// records, and never read as an answer. The next analysis pass reads such a file
    /// for the units that missed alone and joins the rest from here
    /// ([`crate::content::AnalysisCandidate::cached`]), and empties this when it finishes.
    staged: HashMap<PathBuf, FileAnalysis>,
}

/// Operational provenance of the content tier, separate from its semantic identity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ContentTierState {
    pub source: Source,
    pub freshness: Freshness,
    pub observed_at_ns: Option<i64>,
}

impl ContentIndex {
    /// Project this record set to the requested identity before reading its values.
    pub(crate) fn admit(
        &self,
        wanted: &ContentTierIdentity,
    ) -> Option<crate::stored_state::ContentProjection<'_>> {
        wanted.admit(self.identity()?)?.project(self)
    }

    /// Number of sparse file records.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether no analysis records are present.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The identity every record in this tier was produced under, even when the tree is
    /// empty.
    pub fn identity(&self) -> Option<&ContentTierIdentity> {
        self.identity.as_ref()
    }

    /// Analyzer set this derived tier holds records for, even when the tree is empty.
    pub fn profile(&self) -> Option<AnalysisSet> {
        self.identity.as_ref().map(|identity| identity.analysis)
    }

    /// Analyzer, rule, and option identity every record in this derived tier carries.
    pub fn provenance(&self) -> Option<ContentProvenance> {
        self.identity.as_ref().map(ContentTierIdentity::record_provenance)
    }

    pub(crate) const fn state(&self) -> Option<ContentTierState> {
        self.state
    }

    pub(crate) fn set_state(&mut self, state: ContentTierState) {
        self.state = Some(state);
    }

    /// Borrow one file's analysis.
    pub fn file(&self, path: &Path) -> Option<&FileAnalysis> {
        self.files.get(path_bytes(&normalized(path)))
    }

    /// Borrow a directory's precomputed subtree rollup.
    pub fn rollup(&self, path: &Path) -> Option<&ContentRollUp> {
        self.rollups.get(path)
    }

    pub(crate) fn records(&self) -> impl Iterator<Item = (&Path, &FileAnalysis)> {
        self.files.iter().map(|(key, analysis)| (key.0.as_path(), analysis))
    }

    /// Stage the outcomes some of the tier's unit sets hold for the file at `path`, for
    /// the next analysis pass to complete. Only a partial record that holds the lines
    /// unit is staged; a record of every unit is restored as a record instead.
    pub(crate) fn stage(&mut self, path: PathBuf, partial: FileAnalysis) {
        self.staged.insert(path, partial);
    }

    /// The partial outcomes staged for the file at `path`.
    pub(crate) fn staged(&self, path: &Path) -> Option<&FileAnalysis> {
        self.staged.get(path)
    }

    /// Forget every staged partial record: an analysis pass has used them, or the request
    /// they were staged for is over.
    pub(crate) fn clear_staged(&mut self) {
        self.staged = HashMap::new();
    }

    /// Commit one record, or refuse it when it was produced under another identity than
    /// the one this tier was prepared for.
    ///
    /// A refusal changes nothing. Adopting the record's identity instead would clear
    /// every record of the prepared one, and keeping both would leave a tier whose totals
    /// match neither request.
    #[must_use = "a refused record was not committed"]
    pub(crate) fn commit(
        &mut self,
        path: PathBuf,
        profile: AnalysisSet,
        provenance: &ContentProvenance,
        analysis: FileAnalysis,
    ) -> bool {
        let Some(analysis) = self
            .identity
            .as_ref()
            .and_then(|identity| identity.admit_record(profile, provenance))
            .and_then(|admission| admission.record(analysis))
            .map(crate::stored_state::AdmittedRecord::into_record)
        else {
            return false;
        };
        self.insert_record(path, analysis, true);
        true
    }

    /// Restore only records carrying the admission proved by the sidecar header.
    #[cfg(test)]
    #[must_use = "a refused record was not committed"]
    pub(crate) fn commit_without_rollup(
        &mut self,
        path: PathBuf,
        analysis: crate::stored_state::AdmittedRecord<'_>,
    ) -> bool {
        let Some(identity) = self.identity.as_ref() else {
            return false;
        };
        let Some(analysis) = analysis.for_tier(identity) else {
            return false;
        };
        self.insert_record(path, analysis, false);
        true
    }

    /// Bulk-restore admitted sidecar records into the prepared content tier, enforcing
    /// tier-identity admission inside [`ContentIndex`] and preserving deterministic
    /// last-in-input-order semantics on normalized path aliases.
    pub(crate) fn commit_restored_batch(
        &mut self,
        mut records: Vec<(PathBuf, crate::stored_state::AdmittedRecord<'_>)>,
    ) -> usize {
        let Some(identity) = self.identity.as_ref() else {
            return 0;
        };
        if self.files.is_empty() {
            records.retain_mut(|(path, record)| {
                if !record.is_admitted_for(identity) {
                    return false;
                }
                if let Cow::Owned(rebuilt) = normalized(path) {
                    *path = rebuilt;
                }
                true
            });
            // Stable sort preserves input order across equal normalized keys so the
            // adjacent-dedup pass below is deterministic last-wins, matching `insert`.
            records.sort_by(|left, right| path_bytes(&left.0).cmp(path_bytes(&right.0)));
            if records.windows(2).any(|pair| path_bytes(&pair[0].0) == path_bytes(&pair[1].0)) {
                let mut write = 0;
                for read in 0..records.len() {
                    if read + 1 < records.len()
                        && path_bytes(&records[read].0) == path_bytes(&records[read + 1].0)
                    {
                        continue;
                    }
                    if write != read {
                        records.swap(write, read);
                    }
                    write += 1;
                }
                records.truncate(write);
            }
            let committed = records.len();
            self.files = records
                .into_iter()
                .filter_map(|(path, record)| {
                    record.for_tier(identity).map(|analysis| (PathKey(path), analysis))
                })
                .collect();
            committed
        } else {
            let mut committed = 0;
            for (path, record) in records {
                if let Some(analysis) = record.for_tier(identity) {
                    self.files.insert(PathKey::new(path), analysis);
                    committed += 1;
                }
            }
            committed
        }
    }

    fn insert_record(&mut self, path: PathBuf, analysis: FileAnalysis, update_rollups: bool) {
        let key = PathKey::new(path);
        if !update_rollups {
            self.files.insert(key, analysis);
            return;
        }
        match self.files.entry(key) {
            BTreeEntry::Occupied(mut occupied) => {
                let previous = occupied.insert(analysis);
                merge_ancestors(&mut self.rollups, &occupied.key().0, &previous, false);
                merge_ancestors(&mut self.rollups, &occupied.key().0, occupied.get(), true);
            }
            BTreeEntry::Vacant(vacant) => {
                merge_ancestors(&mut self.rollups, &vacant.key().0, &analysis, true);
                vacant.insert(analysis);
            }
        }
    }

    pub(crate) fn invalidate(&mut self, path: &Path) {
        // The record at `path` itself, if it is a file, plus everything beneath it if it
        // is a directory: in byte order those are `path` and then the contiguous run of
        // keys that begin with `path` and the separator keys are spelled with. The root
        // (an empty path) has no separator form and owns every record.
        let path = normalized(path);
        let mut removed: Vec<(PathBuf, FileAnalysis)> = Vec::new();
        if let Some((key, analysis)) = self.files.get_key_value(path_bytes(&path)) {
            removed.push((key.0.clone(), analysis.clone()));
        }
        let prefix: Vec<u8> = if path.as_os_str().is_empty() {
            Vec::new()
        } else {
            let mut prefix = path_bytes(&path).to_vec();
            prefix.push(std::path::MAIN_SEPARATOR as u8);
            prefix
        };
        removed.extend(
            self.files
                .range::<[u8], _>((
                    std::ops::Bound::Included(prefix.as_slice()),
                    std::ops::Bound::Unbounded,
                ))
                .take_while(|(key, _)| key.bytes().starts_with(&prefix))
                .filter(|(key, _)| key.0 != *path)
                .map(|(key, analysis)| (key.0.clone(), analysis.clone())),
        );
        for (candidate, analysis) in removed {
            self.files.remove(path_bytes(&candidate));
            merge_ancestors(&mut self.rollups, &candidate, &analysis, false);
        }
    }

    /// Hold records of `identity` from here on.
    ///
    /// Equality, not containment: records of any other identity answer another request,
    /// so a tier prepared for a different one is cleared, whether the stored analyzer set
    /// is wider, narrower, or produced under other rules, versions, options, or entries.
    pub(crate) fn prepare(&mut self, identity: ContentTierIdentity) {
        if self.admit(&identity).is_some() {
            return;
        }
        self.files.clear();
        self.rollups.clear();
        self.staged.clear();
        self.state = None;
        self.identity = Some(identity);
    }

    /// Rebuild every directory roll-up from the files now held.
    ///
    /// Accumulates per-directory totals into stack-allocated coverage arrays (eliminating
    /// per-file `BTreeMap` lookups and intermediate directory `BTreeMap` churn), exploits
    /// byte-sorted sibling adjacency in `self.files` to avoid repeated parent hash lookups,
    /// indexes each directory's parent once (guaranteeing `parent_idx < idx`), and merges
    /// bottom-up in reverse index order before materializing `self.rollups` in one pass.
    pub(crate) fn rebuild_rollups(&mut self) {
        self.rollups.clear();
        if self.files.is_empty() {
            return;
        }

        let estimated_dirs = (self.files.len() / 4).max(16);
        // Every key in `self.files` is already normalized by `PathKey::new`, so every
        // `parent()` slice is normalized and can be hashed directly by raw path bytes.
        let mut dir_index: HashMap<&[u8], usize> = HashMap::with_capacity(estimated_dirs);
        let mut nodes: Vec<DirNode<'_>> = Vec::with_capacity(estimated_dirs);

        let mut last_parent: Option<(&[u8], usize)> = None;
        for (key, analysis) in &self.files {
            let Some(parent) = key.0.parent() else {
                continue;
            };
            let parent_raw = path_bytes(parent);
            let idx = if let Some((cached_bytes, cached_idx)) = last_parent
                && cached_bytes == parent_raw
            {
                cached_idx
            } else {
                let idx = intern_rollup_dir(parent, &mut dir_index, &mut nodes);
                last_parent = Some((parent_raw, idx));
                idx
            };
            nodes[idx].rollup.add(analysis);
        }

        // `intern_rollup_dir` always inserts a directory's parent before the directory itself
        // (`parent_idx < idx`), so walking `nodes` in reverse index order is an exact O(D)
        // bottom-up topological pass with zero sorting and zero struct copies.
        for idx in (0..nodes.len()).rev() {
            if let Some(parent_idx) = nodes[idx].parent_idx {
                let (parents, rest) = nodes.split_at_mut(idx);
                parents[parent_idx].rollup.merge(&rest[0].rollup);
            }
        }

        self.rollups.reserve(nodes.len());
        for node in nodes {
            self.rollups
                .insert(node.path.to_path_buf(), ContentRollUp { total: node.rollup.into_tally() });
        }
    }
}

struct DirNode<'a> {
    path: &'a Path,
    parent_idx: Option<usize>,
    rollup: FastMetricTally,
}

fn intern_rollup_dir<'a>(
    path: &'a Path,
    dir_index: &mut HashMap<&'a [u8], usize>,
    nodes: &mut Vec<DirNode<'a>>,
) -> usize {
    let raw = path_bytes(path);
    if let Some(&idx) = dir_index.get(raw) {
        return idx;
    }
    let parent_idx = path.parent().map(|parent| intern_rollup_dir(parent, dir_index, nodes));
    let idx = nodes.len();
    nodes.push(DirNode { path, parent_idx, rollup: FastMetricTally::default() });
    dir_index.insert(raw, idx);
    idx
}

const COVERAGE_VARIANT_COUNT: usize = 8;

const ALL_COVERAGE_REASONS: [CoverageReason; COVERAGE_VARIANT_COUNT] = [
    CoverageReason::Analyzed,
    CoverageReason::Binary,
    CoverageReason::InvalidUtf8,
    CoverageReason::UnsupportedEncoding,
    CoverageReason::Unsupported,
    CoverageReason::IoError,
    CoverageReason::ChangedDuringRead,
    CoverageReason::TextOnly,
];

const fn coverage_slot(reason: CoverageReason) -> usize {
    match reason {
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

#[derive(Clone, Copy, Default)]
struct FastAnalyzerTally<T> {
    analyzed_files: u64,
    metrics: T,
    coverage: [u64; COVERAGE_VARIANT_COUNT],
}

impl<T> FastAnalyzerTally<T> {
    fn add_coverage(&mut self, reason: CoverageReason) {
        let slot = &mut self.coverage[coverage_slot(reason)];
        *slot = slot.saturating_add(1);
        if reason == CoverageReason::Analyzed {
            self.analyzed_files = self.analyzed_files.saturating_add(1);
        }
    }

    fn merge_coverage(&mut self, other: &Self) {
        self.analyzed_files = self.analyzed_files.saturating_add(other.analyzed_files);
        for (dst, src) in self.coverage.iter_mut().zip(other.coverage) {
            *dst = dst.saturating_add(src);
        }
    }

    fn into_tally(self) -> AnalyzerTally<T> {
        let mut coverage = BTreeMap::new();
        for (reason, count) in ALL_COVERAGE_REASONS.into_iter().zip(self.coverage) {
            if count != 0 {
                coverage.insert(reason, count);
            }
        }
        AnalyzerTally { analyzed_files: self.analyzed_files, metrics: self.metrics, coverage }
    }
}

#[derive(Clone, Copy, Default)]
struct FastMetricTally {
    files: u64,
    bytes: u64,
    lines: FastAnalyzerTally<BasicMetrics>,
    code: FastAnalyzerTally<CodeMetrics>,
    words: FastAnalyzerTally<WordMetrics>,
}

impl FastMetricTally {
    fn add(&mut self, analysis: &FileAnalysis) {
        self.files = self.files.saturating_add(1);
        self.bytes = self.bytes.saturating_add(analysis.bytes);
        self.lines.add_coverage(analysis.lines.coverage());
        if let Some(value) = analysis.lines.value() {
            self.lines.metrics.physical_lines =
                self.lines.metrics.physical_lines.saturating_add(value.physical_lines);
            self.lines.metrics.blank_lines =
                self.lines.metrics.blank_lines.saturating_add(value.blank_lines);
            self.lines.metrics.nonblank_lines =
                self.lines.metrics.nonblank_lines.saturating_add(value.nonblank_lines);
            self.lines.metrics.raw_words =
                self.lines.metrics.raw_words.saturating_add(value.raw_words);
        }
        if let Some(outcome) = analysis.code {
            self.code.add_coverage(outcome.coverage());
            if let Some(value) = outcome.value() {
                self.code.metrics.code_lines =
                    self.code.metrics.code_lines.saturating_add(value.code_lines);
                self.code.metrics.comment_lines =
                    self.code.metrics.comment_lines.saturating_add(value.comment_lines);
                self.code.metrics.code_blank_lines =
                    self.code.metrics.code_blank_lines.saturating_add(value.code_blank_lines);
            }
        }
        if let Some(outcome) = analysis.words {
            self.words.add_coverage(outcome.coverage());
            if let Some(value) = outcome.value() {
                self.words.metrics.paragraphs =
                    self.words.metrics.paragraphs.saturating_add(value.paragraphs);
                self.words.metrics.visible_words =
                    self.words.metrics.visible_words.saturating_add(value.visible_words);
                self.words.metrics.logical_word_stats.add_assign(value.logical_word_stats);
                self.words
                    .metrics
                    .visible_logical_word_stats
                    .add_assign(value.visible_logical_word_stats);
            }
        }
    }

    fn merge(&mut self, other: &Self) {
        self.files = self.files.saturating_add(other.files);
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.lines.merge_coverage(&other.lines);
        self.lines.metrics.physical_lines =
            self.lines.metrics.physical_lines.saturating_add(other.lines.metrics.physical_lines);
        self.lines.metrics.blank_lines =
            self.lines.metrics.blank_lines.saturating_add(other.lines.metrics.blank_lines);
        self.lines.metrics.nonblank_lines =
            self.lines.metrics.nonblank_lines.saturating_add(other.lines.metrics.nonblank_lines);
        self.lines.metrics.raw_words =
            self.lines.metrics.raw_words.saturating_add(other.lines.metrics.raw_words);
        self.code.merge_coverage(&other.code);
        self.code.metrics.code_lines =
            self.code.metrics.code_lines.saturating_add(other.code.metrics.code_lines);
        self.code.metrics.comment_lines =
            self.code.metrics.comment_lines.saturating_add(other.code.metrics.comment_lines);
        self.code.metrics.code_blank_lines =
            self.code.metrics.code_blank_lines.saturating_add(other.code.metrics.code_blank_lines);
        self.words.merge_coverage(&other.words);
        self.words.metrics.paragraphs =
            self.words.metrics.paragraphs.saturating_add(other.words.metrics.paragraphs);
        self.words.metrics.visible_words =
            self.words.metrics.visible_words.saturating_add(other.words.metrics.visible_words);
        self.words.metrics.logical_word_stats.add_assign(other.words.metrics.logical_word_stats);
        self.words
            .metrics
            .visible_logical_word_stats
            .add_assign(other.words.metrics.visible_logical_word_stats);
    }

    fn into_tally(self) -> MetricTally {
        MetricTally {
            files: self.files,
            bytes: self.bytes,
            lines: self.lines.into_tally(),
            code: self.code.into_tally(),
            words: self.words.into_tally(),
        }
    }
}

fn merge_ancestors(
    rollups: &mut HashMap<PathBuf, ContentRollUp>,
    file: &Path,
    analysis: &FileAnalysis,
    add: bool,
) {
    let mut directory = file.parent();
    while let Some(path) = directory {
        if add {
            // `get_mut` before `insert`, not `entry`: `entry` needs an owned key, so
            // it allocates a `PathBuf` for every ancestor of every file even when
            // the roll-up is already there, which is the overwhelmingly common case.
            if let Some(rollup) = rollups.get_mut(path) {
                rollup.add(analysis);
            } else {
                rollups.entry(path.to_path_buf()).or_default().add(analysis);
            }
        } else if let Some(rollup) = rollups.get_mut(path) {
            rollup.subtract(analysis);
            if rollup.total.files == 0 {
                rollups.remove(path);
            }
        }
        directory = path.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::classify_path;
    use crate::content::{AnalysisSet, AnalyzerOutcome, BasicMetrics, FileAnalysis};
    use crate::{AnalyzerProvenance, EntryTierIdentity, Fingerprint, ScanConfig};

    fn lines() -> AnalysisSet {
        AnalysisSet::NONE.with_lines()
    }

    fn identity_for(analysis: AnalysisSet) -> ContentTierIdentity {
        ContentTierIdentity::for_request(
            ScanConfig::default().snapshot_identity().entries,
            analysis,
        )
    }

    /// A tier prepared for the `lines` identity every [`analysis`] record carries.
    fn prepared() -> ContentIndex {
        let mut index = ContentIndex::default();
        index.prepare(identity_for(lines()));
        index
    }

    fn analysis(path: &str, lines: u64) -> FileAnalysis {
        FileAnalysis {
            fingerprint: Fingerprint::default(),
            bytes: 10,
            detection: classify_path(Path::new(path)).into(),
            lines: AnalyzerOutcome::analyzed(BasicMetrics {
                physical_lines: lines,
                nonblank_lines: lines,
                ..BasicMetrics::default()
            }),
            code: None,
            words: None,
            error: None,
        }
    }

    fn try_commit(index: &mut ContentIndex, path: PathBuf, record: FileAnalysis) -> bool {
        let identity = identity_for(lines());
        index.commit(path, identity.analysis, &identity.record_provenance(), record)
    }

    fn restore(index: &mut ContentIndex, path: PathBuf, record: FileAnalysis) -> bool {
        let identity = identity_for(lines());
        let admitted = identity
            .admit(&identity)
            .expect("same identity")
            .record(record)
            .expect("matching record");
        index.commit_without_rollup(path, admitted)
    }

    /// Commit a record the test expects the tier to accept.
    fn commit(index: &mut ContentIndex, path: &str, record: FileAnalysis) {
        assert!(try_commit(index, PathBuf::from(path), record), "{path} must commit");
    }

    #[test]
    fn prepare_clears_on_any_identity_change() {
        let base = identity_for(lines());
        let mut other_version = base.clone();
        other_version.provenance.analyzers[0].1 = crate::content::AnalyzerVersion(2);
        let changes = [
            ("a wider analyzer set", identity_for(AnalysisSet::ALL)),
            ("another analyzer set", identity_for(AnalysisSet::NONE.with_code())),
            (
                "another entry tier",
                ContentTierIdentity {
                    entries: EntryTierIdentity { engine: base.entries.engine ^ 1, ..base.entries },
                    ..base.clone()
                },
            ),
            (
                "other type rules",
                ContentTierIdentity {
                    entries: EntryTierIdentity {
                        type_rules_fingerprint: base.entries.type_rules_fingerprint ^ 1,
                        ..base.entries
                    },
                    ..base.clone()
                },
            ),
            (
                "other options",
                ContentTierIdentity {
                    provenance: AnalyzerProvenance {
                        options_fingerprint: crate::content::OptionsFingerprint(
                            base.provenance.options_fingerprint.0 ^ 1,
                        ),
                        ..base.provenance.clone()
                    },
                    ..base.clone()
                },
            ),
            ("another analyzer version", other_version),
        ];
        for (name, identity) in changes {
            let mut index = prepared();
            commit(&mut index, "src/lib.rs", analysis("src/lib.rs", 2));
            index.prepare(base.clone());
            assert_eq!(index.len(), 1, "the same identity keeps its records");

            index.prepare(identity.clone());
            assert!(index.is_empty(), "{name} clears the records");
            assert!(index.rollup(Path::new("")).is_none(), "{name} clears the roll-ups");
            assert_eq!(index.identity(), Some(&identity), "{name} is the tier's identity now");
        }
    }

    #[test]
    fn commit_refuses_a_record_when_the_tier_is_unprepared() {
        let mut unprepared = ContentIndex::default();
        assert!(
            !try_commit(&mut unprepared, PathBuf::from("a.rs"), analysis("a.rs", 1)),
            "a tier prepared for nothing holds no record"
        );
        assert_eq!(unprepared, ContentIndex::default());
    }

    #[test]
    fn commit_refuses_records_whose_unit_slots_do_not_match_the_prepared_profile() {
        let mut index = ContentIndex::default();
        index.prepare(identity_for(AnalysisSet::ALL));

        let record = analysis("a.rs", 1);
        assert!(
            !index.commit(
                PathBuf::from("a.rs"),
                AnalysisSet::ALL,
                &identity_for(AnalysisSet::ALL).record_provenance(),
                record
            ),
            "an all-unit tier must not admit a lines-only record"
        );
        assert!(index.is_empty());

        let mut index = prepared();
        let mut record = analysis("a.rs", 1);
        record.code = Some(AnalyzerOutcome::unavailable(CoverageReason::Unsupported));
        assert!(
            !try_commit(&mut index, PathBuf::from("a.rs"), record),
            "a lines-only tier must not admit an unrequested code slot"
        );
        assert!(index.is_empty());
    }

    #[test]
    fn admitted_records_cannot_cross_tiers_and_projection_refuses_other_provenance() {
        let wanted = identity_for(lines());
        let record = || analysis("a.rs", 1);
        let proof = wanted.admit(&wanted).expect("exact identity");
        let mut other = ContentIndex::default();
        let other_identity = identity_for(AnalysisSet::ALL);
        other.prepare(other_identity);
        assert!(!other.commit_without_rollup(
            PathBuf::from("a.rs"),
            proof.record(record()).expect("matching record")
        ));
        assert!(other.is_empty());

        let mut exact = prepared();
        assert!(exact.commit_without_rollup(
            PathBuf::from("a.rs"),
            proof.record(record()).expect("matching record")
        ));
        let projected = exact.admit(&wanted).expect("same request projects");
        assert_eq!(projected.file(Path::new("a.rs")), Some(&record()));
        let mut foreign = wanted.clone();
        foreign.provenance.options_fingerprint.0 ^= 1;
        assert!(exact.admit(&foreign).is_none());
        assert!(!exact.commit(
            PathBuf::from("b.rs"),
            foreign.analysis,
            &foreign.record_provenance(),
            record()
        ));
        assert_eq!(exact.len(), 1, "foreign provenance changes nothing");
    }

    #[test]
    fn replacement_and_subtree_invalidation_update_every_rollup() {
        let mut index = prepared();
        commit(&mut index, "src/lib.rs", analysis("src/lib.rs", 2));
        commit(&mut index, "src/main.rs", analysis("src/main.rs", 3));
        assert_eq!(
            index.rollup(Path::new("")).expect("root").total.lines.metrics.physical_lines,
            5
        );
        assert_eq!(index.rollup(Path::new("src")).expect("src").total.files, 2);

        commit(&mut index, "src/lib.rs", analysis("src/lib.rs", 7));
        assert_eq!(
            index.rollup(Path::new("")).expect("root").total.lines.metrics.physical_lines,
            10
        );

        index.invalidate(Path::new("src"));
        assert!(index.is_empty());
        assert!(index.rollup(Path::new("")).is_none());
    }

    #[test]
    fn invalidation_by_byte_prefix_stops_at_the_separator() {
        // In byte order `src-extra/a.rs` sorts before `src/a.rs` and `src2/b.rs` after
        // it; neither is beneath `src`, and the separator in the prefix is what keeps
        // them out. The root invalidates everything, and a file path invalidates only
        // its own record.
        let mut index = prepared();
        for path in ["src/a.rs", "src/deep/b.rs", "src-extra/a.rs", "src2/b.rs", "srcfile"] {
            commit(&mut index, path, analysis(path, 1));
        }
        assert_eq!(index.len(), 5);

        // A path spelled with the other separator is the same path wherever `Path` says
        // so -- Windows -- and a different file named `src\\c.rs` at the root everywhere
        // else. Either way the map agrees with `Path::starts_with` and `Path::eq`.
        let other = PathBuf::from("src\\c.rs");
        assert!(try_commit(&mut index, other.clone(), analysis("src/c.rs", 1)));
        let beneath = other.starts_with("src");
        assert_eq!(index.file(Path::new("src/c.rs")).is_some(), beneath);
        assert!(index.file(&other).is_some());

        index.invalidate(Path::new("src"));
        assert_eq!(index.len(), if beneath { 3 } else { 4 });
        assert_eq!(index.file(&other).is_none(), beneath);
        assert!(index.file(Path::new("src/a.rs")).is_none());
        assert!(index.file(Path::new("src/deep/b.rs")).is_none());
        assert!(index.file(Path::new("src-extra/a.rs")).is_some());
        assert!(index.file(Path::new("src2/b.rs")).is_some());
        assert!(index.file(Path::new("srcfile")).is_some());
        assert_eq!(
            index.rollup(Path::new("")).expect("root").total.files,
            if beneath { 3 } else { 4 }
        );
        assert!(index.rollup(Path::new("src")).is_none());

        index.invalidate(Path::new("srcfile"));
        assert_eq!(index.len(), if beneath { 2 } else { 3 });
        assert!(index.file(Path::new("srcfile")).is_none());

        index.invalidate(Path::new(""));
        assert!(index.is_empty());
        assert!(index.rollup(Path::new("")).is_none());
    }

    #[test]
    fn records_are_ordered_deterministically_by_bytes() {
        let mut index = prepared();
        for path in ["b/x.rs", "a/z.rs", "a/y.rs", "a-b/q.rs"] {
            commit(&mut index, path, analysis(path, 1));
        }
        let order: Vec<&Path> = index.records().map(|(path, _)| path).collect();
        assert_eq!(
            order,
            vec![
                Path::new("a-b/q.rs"),
                Path::new("a/y.rs"),
                Path::new("a/z.rs"),
                Path::new("b/x.rs")
            ]
        );
    }

    #[test]
    fn bottom_up_rebuild_matches_incremental_nested_rollups() {
        let paths = ["README.md", "a/keep.rs", "a/b/nested.rs", "a/b/c/deep.rs", "a/b/c/other.py"];
        let mut binary = analysis("a/b/c/image.png", 0);
        binary.lines = AnalyzerOutcome::unavailable(CoverageReason::Binary);
        let mut incremental = prepared();
        for path in paths {
            commit(&mut incremental, path, analysis(path, 3));
        }
        commit(&mut incremental, "a/b/c/image.png", binary.clone());

        let mut rebuilt = prepared();
        for path in paths {
            assert!(
                restore(&mut rebuilt, PathBuf::from(path), analysis(path, 3)),
                "{path} must commit"
            );
        }
        assert!(
            restore(&mut rebuilt, PathBuf::from("a/b/c/image.png"), binary),
            "binary coverage must commit"
        );
        assert!(rebuilt.rollup(Path::new("")).is_none(), "deferred inserts leave roll-ups empty");
        rebuilt.rebuild_rollups();

        for dir in ["", "a", "a/b", "a/b/c"] {
            assert_eq!(
                rebuilt.rollup(Path::new(dir)),
                incremental.rollup(Path::new(dir)),
                "{dir:?} roll-up"
            );
        }
        assert_eq!(rebuilt, incremental);
    }

    #[test]
    fn commit_restored_batch_enforces_tier_admission_and_deterministic_alias_order() {
        let wanted = identity_for(lines());
        let proof = wanted.admit(&wanted).expect("exact identity");
        let foreign_id = identity_for(AnalysisSet::ALL);
        let foreign_proof = foreign_id.admit(&foreign_id).expect("exact foreign identity");

        // Unprepared tier refuses everything.
        let mut unprepared = ContentIndex::default();
        assert_eq!(
            unprepared.commit_restored_batch(vec![(
                PathBuf::from("a.rs"),
                proof.record(analysis("a.rs", 1)).expect("record"),
            )]),
            0
        );
        assert!(unprepared.is_empty());

        // Empty tier: foreign records are skipped, normalized aliases deterministically keep last.
        let mut batch_index = prepared();
        let mut all_rec = analysis("foreign.rs", 99);
        all_rec.code = Some(AnalyzerOutcome::unavailable(CoverageReason::Unsupported));
        all_rec.words = Some(AnalyzerOutcome::unavailable(CoverageReason::Unsupported));
        let committed = batch_index.commit_restored_batch(vec![
            (PathBuf::from("b/z.rs"), proof.record(analysis("b/z.rs", 1)).expect("rec")),
            (PathBuf::from("a/dup.rs"), proof.record(analysis("a/dup.rs", 2)).expect("rec")),
            (PathBuf::from("a//dup.rs"), proof.record(analysis("a/dup.rs", 5)).expect("rec")),
            (PathBuf::from("a/./dup.rs"), proof.record(analysis("a/dup.rs", 7)).expect("rec")),
            (PathBuf::from("foreign.rs"), foreign_proof.record(all_rec).expect("foreign")),
        ]);
        assert_eq!(committed, 2);
        batch_index.rebuild_rollups();
        assert_eq!(batch_index.len(), 2);
        assert!(batch_index.file(Path::new("foreign.rs")).is_none());
        assert_eq!(
            batch_index
                .file(Path::new("a/dup.rs"))
                .expect("last alias wins")
                .lines
                .value()
                .expect("analyzed lines")
                .physical_lines,
            7
        );

        // Non-empty tier path also preserves last-wins and merges cleanly.
        let committed2 = batch_index.commit_restored_batch(vec![
            (PathBuf::from("a/dup.rs"), proof.record(analysis("a/dup.rs", 11)).expect("rec")),
            (PathBuf::from("c.rs"), proof.record(analysis("c.rs", 3)).expect("rec")),
        ]);
        assert_eq!(committed2, 2);
        batch_index.rebuild_rollups();
        assert_eq!(batch_index.len(), 3);
        assert_eq!(
            batch_index.rollup(Path::new("")).expect("root").total.lines.metrics.physical_lines,
            15
        );
    }

    #[test]
    fn fast_metric_tally_matches_incremental_across_all_units_and_coverage_reasons() {
        use crate::content::{CodeMetrics, LogicalWordStats, WordMetrics};

        // Verify exact slot bijection for every CoverageReason variant.
        for (idx, &reason) in ALL_COVERAGE_REASONS.iter().enumerate() {
            assert_eq!(coverage_slot(reason), idx, "{reason:?} slot mismatch");
        }

        let all_id = identity_for(AnalysisSet::ALL);
        let proof = all_id.admit(&all_id).expect("exact all identity");
        let mut incremental = ContentIndex::default();
        incremental.prepare(all_id.clone());
        let mut rebuilt = ContentIndex::default();
        rebuilt.prepare(all_id.clone());

        let cases = [
            (
                "src/lib.rs",
                FileAnalysis {
                    fingerprint: Fingerprint::default(),
                    bytes: 100,
                    detection: classify_path(Path::new("src/lib.rs")).into(),
                    lines: AnalyzerOutcome::analyzed(BasicMetrics {
                        physical_lines: 10,
                        blank_lines: 2,
                        nonblank_lines: 8,
                        raw_words: 40,
                    }),
                    code: Some(AnalyzerOutcome::analyzed(CodeMetrics {
                        code_lines: 6,
                        comment_lines: 2,
                        code_blank_lines: 2,
                    })),
                    words: Some(AnalyzerOutcome::analyzed(WordMetrics {
                        paragraphs: 3,
                        visible_words: 0,
                        logical_word_stats: LogicalWordStats {
                            wide_chars: 2,
                            nonwide_tokens: 10,
                            nonwide_chars: 50,
                        },
                        visible_logical_word_stats: LogicalWordStats::default(),
                    })),
                    error: None,
                },
            ),
            (
                "docs/huge.md",
                FileAnalysis {
                    fingerprint: Fingerprint::default(),
                    bytes: 500,
                    detection: classify_path(Path::new("docs/huge.md")).into(),
                    lines: AnalyzerOutcome::analyzed(BasicMetrics {
                        physical_lines: 20,
                        blank_lines: 4,
                        nonblank_lines: 16,
                        raw_words: 80,
                    }),
                    code: Some(AnalyzerOutcome::unavailable(CoverageReason::Unsupported)),
                    words: Some(AnalyzerOutcome::text_only(WordMetrics {
                        paragraphs: 5,
                        visible_words: 75,
                        logical_word_stats: LogicalWordStats {
                            wide_chars: 4,
                            nonwide_tokens: 20,
                            nonwide_chars: 100,
                        },
                        visible_logical_word_stats: LogicalWordStats {
                            wide_chars: 4,
                            nonwide_tokens: 18,
                            nonwide_chars: 90,
                        },
                    })),
                    error: None,
                },
            ),
        ];

        let mut batch = Vec::new();
        for (path, rec) in cases {
            assert!(incremental.commit(
                PathBuf::from(path),
                all_id.analysis,
                &all_id.record_provenance(),
                rec.clone()
            ));
            batch.push((PathBuf::from(path), proof.record(rec).expect("admitted")));
        }

        // Cover the remaining unavailable CoverageReason variants too.
        for (i, reason) in [
            CoverageReason::Binary,
            CoverageReason::InvalidUtf8,
            CoverageReason::UnsupportedEncoding,
            CoverageReason::IoError,
            CoverageReason::ChangedDuringRead,
        ]
        .into_iter()
        .enumerate()
        {
            let path = format!("src/sub/var_{i}.dat");
            let rec = FileAnalysis {
                fingerprint: Fingerprint::default(),
                bytes: 17,
                detection: classify_path(Path::new(&path)).into(),
                lines: AnalyzerOutcome::unavailable(reason),
                code: Some(AnalyzerOutcome::unavailable(reason)),
                words: Some(AnalyzerOutcome::unavailable(reason)),
                error: None,
            };
            assert!(incremental.commit(
                PathBuf::from(&path),
                all_id.analysis,
                &all_id.record_provenance(),
                rec.clone()
            ));
            batch.push((PathBuf::from(path), proof.record(rec).expect("admitted")));
        }

        rebuilt.commit_restored_batch(batch);
        rebuilt.rebuild_rollups();

        for dir in ["", "src", "src/sub", "docs"] {
            assert_eq!(
                rebuilt.rollup(Path::new(dir)),
                incremental.rollup(Path::new(dir)),
                "{dir:?} rollup mismatch across units and coverage variants"
            );
        }
        assert_eq!(rebuilt, incremental);
    }
}
