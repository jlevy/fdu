//! The in-memory hierarchical index.
//!
//! The index is a parent-pointer tree in a flat arena. Entries store their **name only**
//! and paths are reconstructed by walking parents, so a path like
//! `srv/data/project/src/lib/utils.rs` costs six name strings across six entries with no
//! duplication — the fsearch/ncdu layout, deliberately not dut's full-path-per-entry.
//!
//! Every directory carries pre-computed roll-up state for its whole subtree, so a query
//! reads a field and never traverses. Applying an [`Observation`] re-merges that state up the
//! ancestor chain only. Producers submit observations; only effective, arbitrated fact
//! or state changes become exact clocked commits.
//!
//! Reducers split into two classes and the split is visible in the code, because it
//! decides the cost of an update:
//!
//! - **Invertible** (counts, byte sums, per-extension tallies) apply differentially in
//!   O(depth): add the new contribution, subtract the old one.
//! - **Non-invertible** ([`RollUp::newest_mtime_ns`], and the newest activity of any kind
//!   that a tree row's age reads) absorb *additions* in O(depth) by taking a max, but a
//!   *removal* may need the directory's value rebuilt from its direct children — standard
//!   incremental-view-maintenance behaviour. A batch rebuilds each such directory once,
//!   after its last operation, however many removals it held. Metabrowser's
//!   per-parent newest-mtime heaps are exactly this workaround, hand-written for one
//!   metric.
//!
//! # Concurrency
//!
//! This type is a single-writer structure. The intended deployment is one writer
//! applying commits behind a `RwLock` with readers taking the read side: writes are short
//! (O(depth) applies) and reads are field lookups rather than queries that walk. The
//! delta contract being the only mutation path means escalating later to epoch or
//! arc-swap snapshots stays contained rather than becoming a rewrite.

use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};

mod index_arena;

#[cfg(test)]
pub(crate) use index_arena::PinStats;
use index_arena::{
    Arena, CHUNK_SIZE, PinCoordinator, PinLease, Tracked, TrackedCow, TransitiveBytes, WritePermit,
};
pub(crate) use index_arena::{PinCancelled, PinPolicy};

use crate::content::{
    AnalysisApplyOutcome, AnalysisCandidate, AnalysisObservation, AnalysisSet, ContentIndex,
    ContentRollUp, RestoreCandidate, RestoreCandidates,
};
use crate::engine_contract::{
    Attrs, ChangeDetail, Clock, Commit, Coverage, CoverageReason, DiscoveryProgress,
    EffectiveChange, EntryIdentity, EntryKind, Expectation, Freshness, Impact, ImpactDomain,
    IndexState, InvalidateReason, Issue, IssueKind, LifecyclePhase, MAX_ANCESTOR_PATHS,
    MAX_CHANGED_PATHS, MAX_REMOVED_SUBTREES, MAX_RETAINED_ISSUES, Observation, ObservationOp,
    ObservationState, Op, PathExpectation, PathState, PortablePath, Provenance, ScanScope, Source,
    StateTransition, Status, Times, Work, insert_collapsed_removed_subtree,
    prune_covered_by_prefix,
};

/// Verification intervals kept before the oldest are dropped.
///
/// Bounds the memory a long-lived session can accumulate through repeated scoped
/// reconciliation. Dropping an interval only ever moves a path back to reporting
/// `Cached`, so the bound costs precision, never correctness.
const MAX_VERIFIED_INTERVALS: usize = 256;

/// Path components [`Index::path_of`] gathers on the stack before spilling to the heap.
///
/// 512 bytes of references. A deeper path is still built, at the cost of one more
/// allocation, so this bounds nothing but where the names wait while the path is sized.
const PATH_OF_INLINE_DEPTH: usize = 32;

fn same_issue_cause(left: &Issue, right: &Issue) -> bool {
    left.kind == right.kind && left.path == right.path && (right.path.is_some() || left == right)
}

fn compare_issues(left: &Issue, right: &Issue) -> std::cmp::Ordering {
    left.path
        .cmp(&right.path)
        .then_with(|| issue_kind_rank(left.kind).cmp(&issue_kind_rank(right.kind)))
        .then_with(|| left.message.cmp(&right.message))
        .then_with(|| left.os_error.cmp(&right.os_error))
}

const fn issue_kind_rank(kind: crate::IssueKind) -> u8 {
    match kind {
        crate::IssueKind::Permission => 0,
        crate::IssueKind::Disappeared => 1,
        crate::IssueKind::InvalidMetadata => 2,
        crate::IssueKind::ResourceBudget => 3,
        crate::IssueKind::ObservationGap => 4,
        crate::IssueKind::ProviderFailure => 5,
    }
}

#[cfg(test)]
std::thread_local! {
    /// Entries the control reclassification walk has visited on this thread.
    ///
    /// The walk changes nothing when no bit moves, so a test cannot see it through the
    /// index. Per thread, because tests run in parallel and a load runs on its caller's.
    pub(crate) static RECLASSIFY_VISITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };

    /// Control tables copied to project a batch, on this thread.
    ///
    /// A projection that changes nothing is indistinguishable from one that was never
    /// made, through the index; this is how a test sees which one happened.
    pub(crate) static CONTROL_PROJECTION_CLONES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };

    /// Children a batched analysis walk has stepped over on this thread, resumed or not.
    ///
    /// Every batch walks the same files either way, so only this tells a walk that
    /// resumes where it stopped from one that steps over the listing again.
    pub(crate) static ANALYSIS_CHILD_STEPS: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
}

/// Approximate bytes the exact commit history used by [`Index::since`] may retain.
///
/// Bounded on purpose: an unbounded journal is a memory leak in a long-lived server. A
/// consumer that falls further behind than this is told so ([`Since::truncated`]) and is
/// expected to re-read state rather than silently miss changes. The bound is stated in
/// bytes, as [`Commit::retained_cost`] estimates them, because the question it answers is
/// how much memory history may hold, and a budget counted in items would let long paths
/// hold many times as much. An opened root lifts it through `journal_capacity_bytes`;
/// there is no unbounded setting, since truncation is always announced and a journal that
/// never truncates would grow for the life of the session.
pub const DEFAULT_JOURNAL_CAPACITY_BYTES: usize = 8 * 1024 * 1024;

/// Identifier for an entry within an [`Index`] arena.
///
/// Eight bytes, and so is an `Option<EntryId>`: the slot is stored complemented in a
/// `NonZeroU32`, so the one slot number no arena reaches, `u32::MAX`, is the value that
/// spells `None`, and every entry's parent link costs no tag. Ids order by slot, then
/// generation.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct EntryId {
    /// `!slot`, never zero.
    slot: std::num::NonZeroU32,
    /// How many times the slot had been freed when this entry took it
    /// (`Index::free` retires a slot rather than wrap this).
    generation: u32,
}

impl EntryId {
    /// The root entry. Always present, never removed.
    pub const ROOT: EntryId = EntryId::new(0, 0);

    /// The id of the entry in arena slot `slot` at `generation`.
    ///
    /// # Panics
    ///
    /// For `u32::MAX`, the one slot number an id cannot name. An arena that long would
    /// hold four billion entries.
    const fn new(slot: u32, generation: u32) -> Self {
        let Some(slot) = std::num::NonZeroU32::new(!slot) else {
            panic!("index arena exceeded u32 capacity");
        };
        Self { slot, generation }
    }

    /// The id of the entry at an arena position, as [`Self::new`].
    fn at(slot: usize, generation: u32) -> Self {
        Self::new(u32::try_from(slot).expect("index arena exceeded u32 capacity"), generation)
    }

    /// The arena slot as a number.
    #[inline]
    const fn slot_number(self) -> u32 {
        !self.slot.get()
    }

    #[inline]
    const fn idx(self) -> usize {
        self.slot_number() as usize
    }

    /// The arena slot this id names, for a reader that keeps one value per entry in a
    /// dense table of [`Index::slots`] rows rather than a map keyed by id.
    ///
    /// A slot outlives the entry in it and is reused, so a table is valid only for the
    /// index state it was built from, and only for ids that are live in that state.
    #[inline]
    pub(crate) const fn slot(self) -> usize {
        self.idx()
    }
}

impl PartialOrd for EntryId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EntryId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.slot_number(), self.generation).cmp(&(other.slot_number(), other.generation))
    }
}

impl std::fmt::Debug for EntryId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EntryId")
            .field("slot", &self.slot_number())
            .field("generation", &self.generation)
            .finish()
    }
}

/// Index-private extension identity.
type ExtId = u32;

/// An optional [`ExtId`] in four bytes rather than eight, as each entry stores it: the id
/// is stored complemented, so the one id the interner never issues, `u32::MAX`, spells
/// `None`.
#[derive(Clone, Copy, Debug)]
struct PackedExtId(Option<std::num::NonZeroU32>);

impl PackedExtId {
    fn new(id: Option<ExtId>) -> Self {
        Self(id.map(|id| {
            std::num::NonZeroU32::new(!id).expect("the extension interner never issues u32::MAX")
        }))
    }

    fn get(self) -> Option<ExtId> {
        self.0.map(|id| !id.get())
    }
}

/// Per-extension tally within a roll-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ExtTally {
    /// Files with this extension.
    pub files: u64,
    /// Apparent bytes across those files.
    pub bytes: u64,
    /// Allocated bytes across those files.
    ///
    /// Carried alongside `bytes` so a per-type report can answer in either metric. A
    /// tally that tracked only apparent size would force a report asked for allocated
    /// bytes to either switch metrics silently or drop the breakdown.
    pub allocated: u64,
}

/// Pre-computed aggregate state for one directory's entire subtree.
///
/// # What is counted
///
/// `bytes` and `allocated` sum **files only**. Directories contribute their own subtree
/// plus one to `dirs`, but their own inode block usage is not added — unlike `du`, which
/// counts directory blocks. The difference is small and constant per directory, and
/// making it configurable is deferred rather than guessed at.
///
/// `newest_mtime_ns` and `newest_changed_ns` are the newest modification time and the
/// newest change time among descendant **files**. Directories' own times are excluded
/// because they change on every child add or remove, which makes "what changed recently"
/// answer with directories instead of the edits a user actually made.
///
/// A tree row's age asks the other question, the newest activity of any kind beneath a
/// directory, directories' own times included. The index maintains that beside this
/// roll-up for the tree to read per row, and keeps it out of this public type, which every
/// caller reads: its one reader is the report, which already carries it as each tree row's
/// `time`.
///
/// Non-exhaustive, so a later count from the same ancestor merge, such as a leaf or
/// incomplete-directory count, is an additive change: code outside the engine reads its
/// fields, and builds one only from [`Default`], then by field, as a test oracle does.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct RollUp {
    /// Descendant files.
    pub files: u64,
    /// Descendant directories, not counting the directory that owns this roll-up.
    pub dirs: u64,
    /// Descendant symbolic links.
    pub symlinks: u64,
    /// Descendant filesystem objects other than regular files, directories, and symlinks.
    pub others: u64,
    /// Descendant directories whose in-scope child listing is not complete, excluding the
    /// directory that owns this roll-up.
    pub incomplete_dirs: u64,
    /// Apparent bytes across descendant files.
    pub bytes: u64,
    /// Allocated bytes across descendant files.
    pub allocated: u64,
    /// Newest mtime among descendant files, or 0 when there are none.
    pub newest_mtime_ns: i64,
    /// Newest change time among descendant files ([`Attrs::times`]), or 0 when there are
    /// none.
    pub newest_changed_ns: i64,
    /// Per-extension file and byte tallies across the subtree.
    pub by_ext: BTreeMap<String, ExtTally>,
}

/// The two fixed aggregate partitions maintained for inventory reads.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PartitionRollUp {
    /// Every retained descendant.
    pub all: RollUp,
    /// Retained descendants outside the effective ignored partition.
    pub unignored: RollUp,
}

/// Constant-size directory totals suitable for bounded interactive rows.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// its fields, and builds one only from [`Default`], then by field.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct RollUpSummary {
    /// Descendant regular files.
    pub files: u64,
    /// Descendant directories, excluding the directory that owns this summary.
    pub dirs: u64,
    /// Descendant symbolic links.
    pub symlinks: u64,
    /// Descendant filesystem objects other than regular files, directories, and symlinks.
    pub others: u64,
    /// Descendant directories whose in-scope child listing is not complete, excluding the
    /// directory that owns this summary.
    pub incomplete_dirs: u64,
    /// Apparent bytes across descendant regular files.
    pub bytes: u64,
    /// Allocated bytes across descendant regular files.
    pub allocated: u64,
    /// Newest descendant-file modification time, or `None` for an empty subtree.
    pub newest_mtime_ns: Option<i64>,
    /// Newest descendant-file change time ([`Attrs::times`]), or `None` for an empty
    /// subtree.
    pub newest_changed_ns: Option<i64>,
}

/// Constant-size totals for the fixed all and unignored partitions.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PartitionRollUpSummary {
    /// Every retained descendant.
    pub all: RollUpSummary,
    /// Retained descendants outside the effective ignored partition.
    pub unignored: RollUpSummary,
}

/// Sorted contiguous `(ExtId, ExtTally)` table replacing `BTreeMap<ExtId, ExtTally>` in
/// [`InternedRollUp`]. Preserves deterministic ascending `ExtId` ordering without
/// per-directory B-tree heap nodes (32 bytes for a single extension vs ~192–384 bytes for
/// a B-tree leaf node).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct ExtTallyMap(Vec<(ExtId, ExtTally)>);

impl ExtTallyMap {
    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn iter(&self) -> std::slice::Iter<'_, (ExtId, ExtTally)> {
        self.0.iter()
    }

    fn add_one(&mut self, ext: ExtId, size: u64, allocated: u64) {
        self.add_tally(ext, ExtTally { files: 1, bytes: size, allocated });
    }

    fn add_tally(&mut self, ext: ExtId, tally: ExtTally) {
        match self.0.binary_search_by_key(&ext, |&(id, _)| id) {
            Ok(idx) => {
                let slot = &mut self.0[idx].1;
                slot.files += tally.files;
                slot.bytes += tally.bytes;
                slot.allocated += tally.allocated;
            }
            Err(idx) => {
                self.0.insert(idx, (ext, tally));
            }
        }
    }

    fn sub_one(&mut self, ext: ExtId, size: u64, allocated: u64) {
        self.sub_tally(ext, ExtTally { files: 1, bytes: size, allocated });
    }

    fn sub_tally(&mut self, ext: ExtId, tally: ExtTally) {
        if let Ok(idx) = self.0.binary_search_by_key(&ext, |&(id, _)| id) {
            let slot = &mut self.0[idx].1;
            slot.files = slot.files.saturating_sub(tally.files);
            slot.bytes = slot.bytes.saturating_sub(tally.bytes);
            slot.allocated = slot.allocated.saturating_sub(tally.allocated);
            if slot.files == 0 && slot.bytes == 0 && slot.allocated == 0 {
                self.0.remove(idx);
            }
        }
    }

    fn merge(&mut self, other: &Self) {
        if other.0.is_empty() {
            return;
        }
        if self.0.is_empty() {
            self.0.extend_from_slice(&other.0);
            return;
        }
        if other.0.len() <= 4 {
            for &(ext, tally) in &other.0 {
                self.add_tally(ext, tally);
            }
            return;
        }
        let mut merged = Vec::with_capacity(self.0.len().max(other.0.len()));
        let mut i = 0;
        let mut j = 0;
        while i < self.0.len() && j < other.0.len() {
            let (left_id, left_tally) = self.0[i];
            let (right_id, right_tally) = other.0[j];
            match left_id.cmp(&right_id) {
                std::cmp::Ordering::Less => {
                    merged.push((left_id, left_tally));
                    i += 1;
                }
                std::cmp::Ordering::Greater => {
                    merged.push((right_id, right_tally));
                    j += 1;
                }
                std::cmp::Ordering::Equal => {
                    merged.push((
                        left_id,
                        ExtTally {
                            files: left_tally.files + right_tally.files,
                            bytes: left_tally.bytes + right_tally.bytes,
                            allocated: left_tally.allocated + right_tally.allocated,
                        },
                    ));
                    i += 1;
                    j += 1;
                }
            }
        }
        if i < self.0.len() {
            merged.extend_from_slice(&self.0[i..]);
        }
        if j < other.0.len() {
            merged.extend_from_slice(&other.0[j..]);
        }
        self.0 = merged;
    }

    fn unmerge(&mut self, other: &Self) {
        if other.0.is_empty() || self.0.is_empty() {
            return;
        }
        if other.0.len() <= 4 {
            for &(ext, tally) in &other.0 {
                self.sub_tally(ext, tally);
            }
            return;
        }
        let mut j = 0;
        let mut write = 0;
        for i in 0..self.0.len() {
            let (left_id, mut tally) = self.0[i];
            while j < other.0.len() && other.0[j].0 < left_id {
                j += 1;
            }
            if j < other.0.len() && other.0[j].0 == left_id {
                let removed = other.0[j].1;
                tally.files = tally.files.saturating_sub(removed.files);
                tally.bytes = tally.bytes.saturating_sub(removed.bytes);
                tally.allocated = tally.allocated.saturating_sub(removed.allocated);
                j += 1;
            }
            if tally.files != 0 || tally.bytes != 0 || tally.allocated != 0 {
                self.0[write] = (left_id, tally);
                write += 1;
            }
        }
        self.0.truncate(write);
    }
}

/// Hot-path aggregate state owned by one index.
///
/// Integer extension keys make ancestor merges cheap, but they are meaningful only
/// while held by the index that issued them. Public query methods convert this into a
/// self-describing [`RollUp`] so a retained result cannot be relabelled when an interner
/// slot is reused.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct InternedRollUp {
    files: u64,
    dirs: u64,
    symlinks: u64,
    others: u64,
    incomplete_dirs: u64,
    bytes: u64,
    allocated: u64,
    newest_mtime_ns: i64,
    newest_changed_ns: i64,
    by_ext: ExtTallyMap,
}

/// Hot-path form of the fixed `all` and `unignored` partitions.
///
/// Dereferencing yields `all`, keeping existing unrestricted query code direct while
/// mutation helpers update both partitions explicitly. `unignored` is stored lazily as
/// `Option<Box<InternedRollUp>>` (`None` means identical to `all`), so directories with
/// no ignored descendants allocate no second extension map and pay no duplicate merge.
#[derive(Clone, Debug)]
struct InternedPartitionRollUp {
    all: InternedRollUp,
    unignored: Option<Box<InternedRollUp>>,
    /// The newest time on each clock among every entry beneath the directory, of any kind:
    /// files, including those a folded index counted without keeping, symlinks, other
    /// entries, and directories by their own time. [`NO_ACTIVITY`] when nothing lies
    /// beneath it. As a contribution, what an entry adds to each ancestor: its own time,
    /// and for a directory the newest beneath it too.
    ///
    /// Times with a sentinel below every time rather than an `Option`, so merging is a
    /// branch-free maximum and each directory grows by 16 bytes rather than 32 (review C12
    /// on #191). [`Index::newest_activity_below`] turns the sentinel back into `None`.
    /// Both clocks are kept so a report reads its own basis from the same field.
    ///
    /// This is a tree row's activity ([`Index::newest_activity_below`]) kept per directory
    /// so an unfiltered tree over a retained index reads it per row instead of a pass over
    /// every entry per report. Unlike `newest_mtime_ns` it counts directories and
    /// non-files, because a tree row's age counts every entry it holds.
    ///
    /// It belongs to the `all` partition alone. Only an unfiltered tree reads it, and an
    /// unfiltered selection admits ignored entries ([`crate::query::Selection::is_unfiltered`]);
    /// a selection that leaves them out or isolates them is filtered and folds its activity
    /// in the walk. An `unignored` copy would have no reader, and would have to be rebuilt
    /// with the rest of that partition whenever a control change reclassifies entries.
    ///
    /// A maximum, so it absorbs additions on merge and is left stale on unmerge, repaired
    /// by [`Index::repair_stale_maxima`] exactly as `newest_mtime_ns` is.
    newest_activity: Times,
}

impl PartialEq for InternedPartitionRollUp {
    fn eq(&self, other: &Self) -> bool {
        self.all == other.all
            && self.unignored_ref() == other.unignored_ref()
            && self.newest_activity == other.newest_activity
    }
}

impl Eq for InternedPartitionRollUp {}

/// [`InternedPartitionRollUp::newest_activity`] of a directory with nothing beneath it.
///
/// Below every time, so a maximum absorbs it. It is also the value a time before 1677
/// saturates to, so a subtree whose every entry carries that time reads as holding no
/// activity, as `measure` in the query layer already reads it; every later time is kept.
const NO_ACTIVITY: Times = Times::NONE;

impl Default for InternedPartitionRollUp {
    fn default() -> Self {
        Self { all: InternedRollUp::default(), unignored: None, newest_activity: NO_ACTIVITY }
    }
}

impl std::ops::Deref for InternedPartitionRollUp {
    type Target = InternedRollUp;

    fn deref(&self) -> &Self::Target {
        &self.all
    }
}

impl std::ops::DerefMut for InternedPartitionRollUp {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.all
    }
}

impl InternedPartitionRollUp {
    fn unignored_ref(&self) -> &InternedRollUp {
        self.unignored.as_deref().unwrap_or(&self.all)
    }

    fn merge(&mut self, other: &Self) {
        match (&mut self.unignored, &other.unignored) {
            (None, None) => {
                self.all.merge(&other.all);
            }
            (Some(unignored), None) => {
                self.all.merge(&other.all);
                unignored.merge(&other.all);
            }
            (None, Some(other_unignored)) => {
                let mut unignored = Box::new(self.all.clone());
                self.all.merge(&other.all);
                unignored.merge(other_unignored);
                self.unignored = Some(unignored);
            }
            (Some(unignored), Some(other_unignored)) => {
                self.all.merge(&other.all);
                unignored.merge(other_unignored);
            }
        }
        self.newest_activity = self.newest_activity.max(other.newest_activity);
    }

    /// Remove another contribution's invertible reducers; `newest_activity` is left
    /// stale for [`Index::repair_stale_maxima`], as `newest_mtime_ns` is.
    fn unmerge(&mut self, other: &Self) {
        match (&mut self.unignored, &other.unignored) {
            (None, None) => {
                self.all.unmerge(&other.all);
            }
            (Some(unignored), None) => {
                self.all.unmerge(&other.all);
                unignored.unmerge(&other.all);
            }
            (None, Some(other_unignored)) => {
                let mut unignored = Box::new(self.all.clone());
                self.all.unmerge(&other.all);
                unignored.unmerge(other_unignored);
                self.unignored = Some(unignored);
            }
            (Some(unignored), Some(other_unignored)) => {
                self.all.unmerge(&other.all);
                unignored.unmerge(other_unignored);
            }
        }
    }

    /// Fold one regular file directly into both partitions without constructing a
    /// temporary `InternedRollUp` or extension map.
    fn add_file_direct(&mut self, attrs: &Attrs, ignored: bool) {
        self.add_file_entry(attrs, None, ignored);
    }

    /// Fold one regular file (with optional interned extension) directly into both
    /// partitions with zero temporary allocations.
    fn add_file_entry(&mut self, attrs: &Attrs, ext_id: Option<ExtId>, ignored: bool) {
        if ignored {
            let _ = self.unignored.get_or_insert_with(|| Box::new(self.all.clone()));
            self.all.add_file_entry(attrs, ext_id);
        } else {
            self.all.add_file_entry(attrs, ext_id);
            if let Some(unignored) = self.unignored.as_deref_mut() {
                unignored.add_file_entry(attrs, ext_id);
            }
        }
        self.newest_activity = self.newest_activity.max(attrs.times());
    }

    /// Remove one regular file's invertible contribution from both partitions directly.
    fn sub_file_entry(&mut self, attrs: &Attrs, ext_id: Option<ExtId>, ignored: bool) {
        if ignored {
            let _ = self.unignored.get_or_insert_with(|| Box::new(self.all.clone()));
            self.all.sub_file_entry(attrs, ext_id);
        } else {
            self.all.sub_file_entry(attrs, ext_id);
            if let Some(unignored) = self.unignored.as_deref_mut() {
                unignored.sub_file_entry(attrs, ext_id);
            }
        }
    }

    /// Fold one newly created empty directory's own contribution (`dirs += 1`, optional
    /// `incomplete_dirs += 1`, activity).
    fn add_dir_own(&mut self, attrs: &Attrs, ignored: bool, children_complete: bool) {
        let incomplete = u64::from(!children_complete);
        if ignored {
            let _ = self.unignored.get_or_insert_with(|| Box::new(self.all.clone()));
            self.all.dirs += 1;
            self.all.incomplete_dirs += incomplete;
        } else {
            self.all.dirs += 1;
            self.all.incomplete_dirs += incomplete;
            if let Some(unignored) = self.unignored.as_deref_mut() {
                unignored.dirs += 1;
                unignored.incomplete_dirs += incomplete;
            }
        }
        self.newest_activity = self.newest_activity.max(attrs.times());
    }

    /// Fold one symlink or special entry's own contribution (leaf count and activity).
    fn add_nonfile_own(&mut self, kind: EntryKind, attrs: &Attrs, ignored: bool) {
        let (symlinks, others) = match kind {
            EntryKind::Symlink => (1_u64, 0_u64),
            EntryKind::Other => (0_u64, 1_u64),
            EntryKind::File | EntryKind::Dir => (0_u64, 0_u64),
        };
        if ignored {
            let _ = self.unignored.get_or_insert_with(|| Box::new(self.all.clone()));
            self.all.symlinks += symlinks;
            self.all.others += others;
        } else {
            self.all.symlinks += symlinks;
            self.all.others += others;
            if let Some(unignored) = self.unignored.as_deref_mut() {
                unignored.symlinks += symlinks;
                unignored.others += others;
            }
        }
        self.newest_activity = self.newest_activity.max(attrs.times());
    }

    /// Adjust descendant `incomplete_dirs` when one descendant directory flips its
    /// `children_complete` state.
    fn adjust_incomplete_dirs(&mut self, complete_now: bool, ignored: bool) {
        let apply = |rollup: &mut InternedRollUp| {
            if complete_now {
                rollup.incomplete_dirs = rollup.incomplete_dirs.saturating_sub(1);
            } else {
                rollup.incomplete_dirs += 1;
            }
        };
        if ignored {
            let _ = self.unignored.get_or_insert_with(|| Box::new(self.all.clone()));
            apply(&mut self.all);
        } else {
            apply(&mut self.all);
            if let Some(unignored) = self.unignored.as_deref_mut() {
                apply(unignored);
            }
        }
    }
}

fn rollup_summary(rollup: &InternedRollUp) -> RollUpSummary {
    RollUpSummary {
        files: rollup.files,
        dirs: rollup.dirs,
        symlinks: rollup.symlinks,
        others: rollup.others,
        incomplete_dirs: rollup.incomplete_dirs,
        bytes: rollup.bytes,
        allocated: rollup.allocated,
        newest_mtime_ns: (rollup.files > 0).then_some(rollup.newest_mtime_ns),
        newest_changed_ns: (rollup.files > 0).then_some(rollup.newest_changed_ns),
    }
}

fn partition_summary(rollup: &InternedPartitionRollUp) -> PartitionRollUpSummary {
    PartitionRollUpSummary {
        all: rollup_summary(&rollup.all),
        unignored: rollup_summary(rollup.unignored_ref()),
    }
}

/// Map-free roll-up fields for internal reports that do not need extension names.
///
/// Keeping this view separate avoids cloning every extension string for summary and
/// tree queries while the public [`RollUp`] remains safe to retain independently.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct RollUpScalars {
    pub(crate) files: u64,
    pub(crate) dirs: u64,
    pub(crate) symlinks: u64,
    pub(crate) others: u64,
    pub(crate) incomplete_dirs: u64,
    pub(crate) bytes: u64,
    pub(crate) allocated: u64,
    pub(crate) newest_mtime_ns: i64,
    pub(crate) newest_changed_ns: i64,
}

impl From<&InternedRollUp> for RollUpScalars {
    fn from(rollup: &InternedRollUp) -> Self {
        Self {
            files: rollup.files,
            dirs: rollup.dirs,
            symlinks: rollup.symlinks,
            others: rollup.others,
            incomplete_dirs: rollup.incomplete_dirs,
            bytes: rollup.bytes,
            allocated: rollup.allocated,
            newest_mtime_ns: rollup.newest_mtime_ns,
            newest_changed_ns: rollup.newest_changed_ns,
        }
    }
}

impl RollUpScalars {
    /// What one entry adds to each of its ancestors' roll-ups on its own: a file's count
    /// and bytes, a directory's count, or a symlink/other leaf's count.
    fn leaf(kind: EntryKind, attrs: &Attrs) -> Self {
        match kind {
            EntryKind::File => {
                Self { files: 1, bytes: attrs.size, allocated: attrs.allocated, ..Self::default() }
            }
            EntryKind::Dir => Self { dirs: 1, ..Self::default() },
            EntryKind::Symlink => Self { symlinks: 1, ..Self::default() },
            EntryKind::Other => Self { others: 1, ..Self::default() },
        }
    }

    /// The sum, or the name of the first counter a `u64` cannot hold it in.
    fn checked_add(self, other: &Self) -> Result<Self, &'static str> {
        Ok(Self {
            files: self.files.checked_add(other.files).ok_or("files")?,
            dirs: self.dirs.checked_add(other.dirs).ok_or("directories")?,
            symlinks: self.symlinks.checked_add(other.symlinks).ok_or("symlinks")?,
            others: self.others.checked_add(other.others).ok_or("other entries")?,
            incomplete_dirs: self.incomplete_dirs.saturating_add(other.incomplete_dirs),
            bytes: self.bytes.checked_add(other.bytes).ok_or("bytes")?,
            allocated: self.allocated.checked_add(other.allocated).ok_or("allocated bytes")?,
            newest_mtime_ns: self.newest_mtime_ns,
            newest_changed_ns: self.newest_changed_ns,
        })
    }

    /// The difference, saturating at zero as [`InternedRollUp::unmerge`] does.
    fn saturating_sub(self, other: &Self) -> Self {
        Self {
            files: self.files.saturating_sub(other.files),
            dirs: self.dirs.saturating_sub(other.dirs),
            symlinks: self.symlinks.saturating_sub(other.symlinks),
            others: self.others.saturating_sub(other.others),
            incomplete_dirs: self.incomplete_dirs.saturating_sub(other.incomplete_dirs),
            bytes: self.bytes.saturating_sub(other.bytes),
            allocated: self.allocated.saturating_sub(other.allocated),
            newest_mtime_ns: self.newest_mtime_ns,
            newest_changed_ns: self.newest_changed_ns,
        }
    }
}

/// Add one file's sizes to a whole-tree running total, or refuse the file whose sizes no
/// `u64` can hold the sum of ([`crate::Error::UnrepresentableTotal`]), leaving the total
/// as it was.
///
/// The routes that count a tree without committing observations keep this total where
/// the apply lane runs [`Index::preflight_totals`]: the summary fold and the detached
/// builder, full or folded. One total at the root is enough, for the reason the preflight
/// gives: every directory's roll-up, extension tally, `unignored` partition, and folded
/// tally is a sub-sum of the root's, so none of them can overflow once the root's fits,
/// and the merges that build them add plainly. Only the two byte totals are checked: a
/// count of files or directories cannot reach `u64::MAX`, since each one is an entry a
/// walk visited. The byte totals can: a sparse file on tmpfs claims up to 8 EiB apparent
/// and allocates nothing, so three of them carry the sum past `u64::MAX`, and they are
/// refused alike on every route.
#[inline]
pub(crate) fn add_file_sizes(
    bytes: &mut u64,
    allocated: &mut u64,
    attrs: &Attrs,
    path: impl FnOnce() -> PathBuf,
) -> crate::Result<()> {
    match (bytes.checked_add(attrs.size), allocated.checked_add(attrs.allocated)) {
        (Some(next_bytes), Some(next_allocated)) => {
            *bytes = next_bytes;
            *allocated = next_allocated;
            Ok(())
        }
        (None, _) => Err(unrepresentable_file(path(), "bytes")),
        (Some(_), None) => Err(unrepresentable_file(path(), "allocated bytes")),
    }
}

#[cold]
#[inline(never)]
fn unrepresentable_file(path: PathBuf, counter: &'static str) -> crate::Error {
    crate::Error::UnrepresentableTotal { path, counter }
}

/// What a batch has done to the tree so far, for [`Index::replay_totals`]: which of the
/// index's subtrees it has cut away and which entries it has put in their place.
///
/// The index is not touched; this is the projection a preflight reads instead. A cut is
/// an index subtree the batch removed or replaced, recorded with what it contributed to
/// every ancestor, and no cut lies beneath another. A live entry is one the batch
/// inserted, recorded with what it contributes on its own; a directory the batch
/// inserted has children only among the live entries beneath it.
#[derive(Default)]
struct TotalsOverlay {
    cuts: BTreeMap<PathBuf, RollUpScalars>,
    live: BTreeMap<PathBuf, (EntryKind, RollUpScalars)>,
}

impl TotalsOverlay {
    /// The index's entry at `path`, if it still counts: it exists and no cut covers it.
    fn index_alive(&self, index: &Index, path: &Path) -> Option<EntryId> {
        let id = index.lookup(path)?;
        let mut ancestor = Some(path);
        while let Some(current) = ancestor {
            if self.cuts.contains_key(current) {
                return None;
            }
            ancestor = current.parent();
        }
        Some(id)
    }

    /// The kind the tree holds at `path` right now, if anything.
    fn kind_at(&self, index: &Index, path: &Path) -> Option<EntryKind> {
        if let Some((kind, _)) = self.live.get(path) {
            return Some(*kind);
        }
        self.index_alive(index, path).map(|id| index.entry(id).kind)
    }

    /// The entries of `map` strictly beneath `path`. Paths order by component, so a
    /// path's descendants follow it contiguously.
    fn beneath<'a, V>(
        map: &'a BTreeMap<PathBuf, V>,
        path: &'a Path,
    ) -> impl Iterator<Item = (&'a PathBuf, &'a V)> {
        map.range::<Path, _>((std::ops::Bound::Excluded(path), std::ops::Bound::Unbounded))
            .take_while(move |(candidate, _)| candidate.starts_with(path))
    }

    /// What the tree holds at and beneath `path` right now: the index's subtree there
    /// less the cuts inside it, plus the batch's entries there. Every part of it is
    /// already inside the running total, so the sum cannot leave `u64`.
    fn subtree_at(&self, index: &Index, path: &Path) -> RollUpScalars {
        let mut total = RollUpScalars::default();
        if let Some(id) = self.index_alive(index, path) {
            total = index.subtree_scalars(id);
            for (_, cut) in Self::beneath(&self.cuts, path) {
                total = total.saturating_sub(cut);
            }
        }
        let live = self
            .live
            .range::<Path, _>((std::ops::Bound::Included(path), std::ops::Bound::Unbounded))
            .take_while(|(candidate, _)| candidate.starts_with(path));
        for (_, (_, own)) in live {
            total = total.checked_add(own).unwrap_or_else(|_| {
                unreachable!("a subtree the tree holds is within its representable total")
            });
        }
        total
    }

    /// The batch has removed whatever the tree held at `path`, subtree and all.
    fn cut(&mut self, index: &Index, path: &Path) {
        if let Some(id) = self.index_alive(index, path) {
            let covered: Vec<PathBuf> =
                Self::beneath(&self.cuts, path).map(|(cut, _)| cut.clone()).collect();
            for cut in covered {
                self.cuts.remove(&cut);
            }
            self.cuts.insert(path.to_path_buf(), index.subtree_scalars(id));
        }
        let gone: Vec<PathBuf> = self
            .live
            .range::<Path, _>((std::ops::Bound::Included(path), std::ops::Bound::Unbounded))
            .take_while(|(candidate, _)| candidate.starts_with(path))
            .map(|(live, _)| live.clone())
            .collect();
        for live in gone {
            self.live.remove(&live);
        }
    }

    /// The batch has put an entry of `kind` at `path` in place of whatever was there.
    fn replace(&mut self, index: &Index, path: &Path, kind: EntryKind, own: RollUpScalars) {
        self.cut(index, path);
        self.live.insert(path.to_path_buf(), (kind, own));
    }
}

/// Where a batched walk of the files an analysis may read has got to
/// ([`Index::next_analysis_candidates`]): the directories still to list, each with its
/// path, and the listing in progress with where it stopped ([`ListingResume`]).
///
/// Resuming a listing where it stopped is sound because nothing moves the tree between
/// two batches of one walk: an analysis pass holds the index exclusively, and applying a
/// result moves its content tier only.
#[derive(Debug)]
pub(crate) struct AnalysisWalk {
    pending: Vec<(EntryId, PathBuf)>,
    listing: Option<(EntryId, PathBuf, ListingResume)>,
}

impl AnalysisWalk {
    /// A walk that has visited nothing.
    pub(crate) fn start() -> Self {
        Self { pending: vec![(EntryId::ROOT, PathBuf::new())], listing: None }
    }
}

/// Where a batched walk stopped in one directory's listing: how many children it has
/// visited, and the name of the last.
///
/// Sorted storage resumes at the position and map storage after the name, each without
/// stepping over what the walk already visited (R164-6). Stepping over them cost a
/// directory of N files about N²/(2·batch) child visits, each loading an entry, which is
/// 10^8 for one directory of a million files.
#[derive(Debug)]
struct ListingResume {
    position: usize,
    last: OsString,
}

/// A directory's children in name order from where a batched walk stopped
/// ([`Index::resumed_children`]).
enum ResumedChildren<'a> {
    Empty,
    Sorted { index: &'a Index, ids: std::slice::Iter<'a, EntryId> },
    Mutable(std::collections::btree_map::Range<'a, OsString, EntryId>),
}

impl<'a> Iterator for ResumedChildren<'a> {
    type Item = (&'a OsStr, EntryId);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Empty => None,
            Self::Sorted { index, ids } => {
                let id = *ids.next()?;
                Some((index.entry(id).name(), id))
            }
            Self::Mutable(children) => children.next().map(|(name, id)| (name.as_os_str(), *id)),
        }
    }
}

/// The regular files a folded index counted directly in one directory without keeping
/// them as entries ([`crate::execution::RetainedState::Tree`]).
///
/// They are in the directory's roll-ups like any other file. This tally is the rest of
/// what a tree needs of them: they are rows its share threshold omits, and an omission
/// states exactly the entries, files, and sizes it stands for, with their ignored part,
/// which is what [`Index::folded_children`] supplies for them. Each is a single file, so
/// the entries omitted are the files counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FoldedFiles {
    /// Files folded.
    pub(crate) files: u64,
    /// Their apparent bytes.
    pub(crate) bytes: u64,
    /// Their allocated bytes.
    pub(crate) allocated: u64,
    /// The apparent and allocated bytes of those `.gitignore` rules ignore, whether or
    /// not a report may state them: a row's own classification is withheld where its
    /// governing rules are unknown, and so is this ([`Index::children_classification_known`]).
    pub(crate) ignored: crate::query::IgnoredSize,
}

impl FoldedFiles {
    fn add(&mut self, attrs: &Attrs, ignored: bool) {
        self.files += 1;
        self.bytes += attrs.size;
        self.allocated += attrs.allocated;
        if ignored {
            self.ignored.bytes += attrs.size;
            self.ignored.allocated += attrs.allocated;
        }
    }
}

impl InternedRollUp {
    /// Fold one regular file's scalar attributes and optional interned extension directly
    /// into this roll-up without constructing a temporary `InternedRollUp`.
    fn add_file_entry(&mut self, attrs: &Attrs, ext_id: Option<ExtId>) {
        let had_files = self.files > 0;
        let times = attrs.times();
        self.files += 1;
        self.bytes += attrs.size;
        self.allocated += attrs.allocated;
        if had_files {
            self.newest_mtime_ns = self.newest_mtime_ns.max(times.modified);
            self.newest_changed_ns = self.newest_changed_ns.max(times.changed);
        } else {
            self.newest_mtime_ns = times.modified;
            self.newest_changed_ns = times.changed;
        }
        if let Some(ext_id) = ext_id {
            self.by_ext.add_one(ext_id, attrs.size, attrs.allocated);
        }
    }

    /// Remove one regular file's invertible contribution from this roll-up directly.
    fn sub_file_entry(&mut self, attrs: &Attrs, ext_id: Option<ExtId>) {
        self.files = self.files.saturating_sub(1);
        self.bytes = self.bytes.saturating_sub(attrs.size);
        self.allocated = self.allocated.saturating_sub(attrs.allocated);
        if let Some(ext_id) = ext_id {
            self.by_ext.sub_one(ext_id, attrs.size, attrs.allocated);
        }
    }

    /// Fold another roll-up into this one. Commutative and associative, which is what
    /// lets the walk merge subtrees in whatever order threads finish them.
    ///
    /// The additions are plain because every sum they form is a sub-sum of a root total
    /// already proved representable: by [`Index::preflight_totals`] on the apply lane, by
    /// the running total [`add_file_sizes`] keeps in the detached builder, and by the sum
    /// check a snapshot load makes.
    fn merge(&mut self, other: &InternedRollUp) {
        let had_files = self.files > 0;
        self.files += other.files;
        self.dirs += other.dirs;
        self.symlinks += other.symlinks;
        self.others += other.others;
        self.incomplete_dirs += other.incomplete_dirs;
        self.bytes += other.bytes;
        self.allocated += other.allocated;
        if other.files > 0 {
            (self.newest_mtime_ns, self.newest_changed_ns) = if had_files {
                (
                    self.newest_mtime_ns.max(other.newest_mtime_ns),
                    self.newest_changed_ns.max(other.newest_changed_ns),
                )
            } else {
                (other.newest_mtime_ns, other.newest_changed_ns)
            };
        }
        self.by_ext.merge(&other.by_ext);
    }

    /// Remove another roll-up's contribution from this one.
    ///
    /// Only the invertible reducers are corrected here. The newest file times are left stale
    /// on purpose and repaired by [`Index::repair_stale_maxima`], because a max
    /// cannot be un-merged without knowing what else contributed it.
    fn unmerge(&mut self, other: &InternedRollUp) {
        self.files = self.files.saturating_sub(other.files);
        self.dirs = self.dirs.saturating_sub(other.dirs);
        self.symlinks = self.symlinks.saturating_sub(other.symlinks);
        self.others = self.others.saturating_sub(other.others);
        self.incomplete_dirs = self.incomplete_dirs.saturating_sub(other.incomplete_dirs);
        self.bytes = self.bytes.saturating_sub(other.bytes);
        self.allocated = self.allocated.saturating_sub(other.allocated);
        self.by_ext.unmerge(&other.by_ext);
    }
}

#[derive(Clone, Debug)]
enum DirectoryChildren {
    /// Name order without a second copy of each retained name.
    Sorted(Vec<EntryId>),
    /// Incrementally mutable topology for opened and arbitrary public indexes.
    Mutable(BTreeMap<OsString, EntryId>),
}

impl DirectoryChildren {
    #[cfg(test)]
    fn is_sorted(&self) -> bool {
        matches!(self, Self::Sorted(_))
    }

    #[cfg(test)]
    fn is_mutable(&self) -> bool {
        matches!(self, Self::Mutable(_))
    }

    fn ids(&self) -> ChildIds<'_> {
        match self {
            Self::Sorted(ids) => ChildIds::Sorted(ids.iter()),
            Self::Mutable(children) => ChildIds::Mutable(children.values()),
        }
    }
}

#[derive(Clone, Debug)]
struct DirectoryEntry {
    children: DirectoryChildren,
    rollup: InternedPartitionRollUp,
    children_revision: u64,
    children_complete: bool,
}

impl DirectoryEntry {
    fn new(children_complete: bool) -> Self {
        Self {
            children: DirectoryChildren::Mutable(BTreeMap::new()),
            rollup: InternedPartitionRollUp::default(),
            children_revision: 0,
            children_complete,
        }
    }
}

/// One retained entry: the whole of an occupied arena slot.
///
/// Every field is sized for the slot, which every entry of every index pays for
/// (`reusable_entry_keeps_directory_state_out_of_line` holds the budget): the parent link
/// takes eight bytes and the extension takes four bytes of tag-free optional, the name is a
/// boxed slice without a spare capacity word, and the generation and revision are `u32`s
/// that never repeat a value (`Index::free`, `Index::bump_revision`).
#[derive(Clone, Debug)]
struct Entry {
    parent: Option<EntryId>,
    name: Box<OsStr>,
    /// The slot's generation while this entry holds it: the second half of its
    /// [`EntryId`], kept here so the slot needs no word beside the entry for it.
    generation: u32,
    /// Changes on direct metadata updates. Together with the generation this detects
    /// present-state ABA races. A guard reads it through `Index::revision_stamp`, never
    /// directly, because the index's revision epoch completes it.
    revision: u32,
    /// Interned extension, computed once at insert. Files only; `None` elsewhere and
    /// for files without an extension. Precomputing it here is what lets
    /// `contribution` run without a string allocation or an interner borrow.
    ext_id: PackedExtId,
    /// Effective fixed-control classification, including an ignored ancestor.
    ignored: bool,
    /// Where this entry's metadata came from.
    ///
    /// One byte, not a `Provenance` struct: the timestamps that complete the picture
    /// are shared by nearly every entry in a tree, so they live once on the index
    /// while only the source genuinely varies per entry. See `Index::provenance`.
    source: Source,
    kind: EntryKind,
    attrs: Attrs,
    /// Child topology, subtree roll-ups, and discovery state exist only for directories.
    /// Keeping them behind one pointer prevents every file from paying for two roll-up
    /// planes and an empty child map.
    directory: Option<Box<DirectoryEntry>>,
}

struct NewEntry {
    parent: Option<EntryId>,
    name: OsString,
    ext_id: Option<ExtId>,
    ignored: bool,
    source: Source,
    kind: EntryKind,
    attrs: Attrs,
}

impl Entry {
    fn new(entry: NewEntry, children_complete: bool) -> Self {
        let NewEntry { parent, name, ext_id, ignored, source, kind, attrs } = entry;
        Self {
            parent,
            name: name.into_boxed_os_str(),
            // `Index::alloc` sets the generation of the slot it places this entry in.
            generation: 0,
            revision: 0,
            ext_id: PackedExtId::new(ext_id),
            ignored,
            source,
            kind,
            attrs,
            directory: kind.is_dir().then(|| Box::new(DirectoryEntry::new(children_complete))),
        }
    }

    fn ext_id(&self) -> Option<ExtId> {
        self.ext_id.get()
    }

    fn name(&self) -> &OsStr {
        &self.name
    }

    fn new_detached(new_entry: NewEntry, children_complete: bool) -> Self {
        let mut entry = Self::new(new_entry, children_complete);
        if let Some(directory) = entry.directory.as_deref_mut() {
            directory.children = DirectoryChildren::Sorted(Vec::new());
        }
        entry
    }

    fn directory(&self) -> &DirectoryEntry {
        self.directory.as_deref().expect("directory entry must retain directory state")
    }

    fn directory_mut(&mut self) -> &mut DirectoryEntry {
        self.directory.as_deref_mut().expect("directory entry must retain directory state")
    }

    fn rollup(&self) -> &InternedPartitionRollUp {
        &self.directory().rollup
    }

    fn rollup_mut(&mut self) -> &mut InternedPartitionRollUp {
        &mut self.directory_mut().rollup
    }
}

/// Portable direct children retained in the order interactive tree pages emit them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct PortableChildren {
    pub(crate) directories: BTreeMap<String, EntryId>,
    pub(crate) nondirectories: BTreeMap<String, EntryId>,
}

/// Commit-maintained orders and diagnostics used only while serving an opened root.
///
/// A detached [`Index`] is the storage and one-shot execution shape used by the CLI,
/// snapshots, and ordinary library callers. Keeping these maps behind one optional
/// allocation makes interactive reads additive without charging those paths one copied
/// portable string and child-map node per entry.
///
/// Per `plan-2026-11-30-fdu-core-efficiency-and-concurrency.md` (Q13 / `fdu-6wo3`), the
/// write-only `recent_files` and `exact_name_by_directory` structures are retired because
/// no projection reads them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct ServingIndexes {
    portable_children: BTreeMap<PathBuf, PortableChildren>,
    portable_entries: BTreeMap<crate::PortablePath, EntryId>,
    semantic_names: Vec<Option<String>>,
    semantic_ids: BTreeMap<String, u32>,
    semantic_refcounts: Vec<u64>,
    free_semantic_ids: Vec<u32>,
    semantic_by_directory: BTreeMap<EntryId, InternedSemanticPartitions>,
}

/// Per-directory semantic tallies with lazy `unignored` storage (`None` = identical to `all`).
#[derive(Clone, Debug, Default)]
struct InternedSemanticPartitions {
    all: BTreeMap<u32, ExtTally>,
    unignored: Option<BTreeMap<u32, ExtTally>>,
}

impl PartialEq for InternedSemanticPartitions {
    fn eq(&self, other: &Self) -> bool {
        self.all == other.all && self.unignored_ref() == other.unignored_ref()
    }
}

impl Eq for InternedSemanticPartitions {}

impl InternedSemanticPartitions {
    fn unignored_ref(&self) -> &BTreeMap<u32, ExtTally> {
        self.unignored.as_ref().unwrap_or(&self.all)
    }

    fn is_empty(&self) -> bool {
        self.all.is_empty() && self.unignored.as_ref().is_none_or(BTreeMap::is_empty)
    }

    fn merge_file(&mut self, semantic: u32, attrs: Attrs, ignored: bool) {
        if ignored {
            let _ = self.unignored.get_or_insert_with(|| self.all.clone());
            merge_semantic(&mut self.all, semantic, attrs);
        } else {
            merge_semantic(&mut self.all, semantic, attrs);
            if let Some(unignored) = self.unignored.as_mut() {
                merge_semantic(unignored, semantic, attrs);
            }
        }
    }

    fn unmerge_file(&mut self, semantic: u32, attrs: Attrs, ignored: bool) {
        if ignored {
            let _ = self.unignored.get_or_insert_with(|| self.all.clone());
            unmerge_semantic(&mut self.all, semantic, attrs);
        } else {
            unmerge_semantic(&mut self.all, semantic, attrs);
            if let Some(unignored) = self.unignored.as_mut() {
                unmerge_semantic(unignored, semantic, attrs);
            }
        }
    }

    fn unmerge_subtree(&mut self, other: &Self) {
        match (&mut self.unignored, &other.unignored) {
            (None, None) => {
                unmerge_semantic_map(&mut self.all, &other.all);
            }
            (Some(unignored), None) => {
                unmerge_semantic_map(&mut self.all, &other.all);
                unmerge_semantic_map(unignored, &other.all);
            }
            (None, Some(other_unignored)) => {
                let mut unignored = self.all.clone();
                unmerge_semantic_map(&mut self.all, &other.all);
                unmerge_semantic_map(&mut unignored, other_unignored);
                self.unignored = Some(unignored);
            }
            (Some(unignored), Some(other_unignored)) => {
                unmerge_semantic_map(&mut self.all, &other.all);
                unmerge_semantic_map(unignored, other_unignored);
            }
        }
    }

    fn move_partition(&mut self, semantic: u32, attrs: Attrs, current_ignored: bool) {
        let unignored = self.unignored.get_or_insert_with(|| self.all.clone());
        if current_ignored {
            unmerge_semantic(unignored, semantic, attrs);
        } else {
            merge_semantic(unignored, semantic, attrs);
        }
    }
}

impl ServingIndexes {
    fn intern_semantic(&mut self, name: &str) -> u32 {
        if let Some(id) = self.semantic_ids.get(name).copied() {
            let refcount = self
                .semantic_refcounts
                .get_mut(id as usize)
                .expect("a live semantic id has a refcount");
            *refcount = refcount.checked_add(1).expect("semantic refcount exhausted");
            return id;
        }
        let id = if let Some(id) = self.free_semantic_ids.pop() {
            self.semantic_names[id as usize] = Some(name.to_string());
            self.semantic_refcounts[id as usize] = 1;
            id
        } else {
            let id = u32::try_from(self.semantic_names.len())
                .expect("fewer than four billion semantic types are live");
            self.semantic_names.push(Some(name.to_string()));
            self.semantic_refcounts.push(1);
            id
        };
        self.semantic_ids.insert(name.to_string(), id);
        id
    }

    fn release_semantic(&mut self, id: u32, count: u64) {
        let slot = self
            .semantic_refcounts
            .get_mut(id as usize)
            .expect("a live semantic id has a refcount");
        *slot = slot.checked_sub(count).expect("semantic reference released twice");
        if *slot != 0 {
            return;
        }
        let name =
            self.semantic_names[id as usize].take().expect("a referenced semantic id has a name");
        let removed = self.semantic_ids.remove(&name);
        debug_assert_eq!(removed, Some(id), "the semantic interner's two maps disagreed");
        self.free_semantic_ids.push(id);
    }
}

fn merge_semantic(map: &mut BTreeMap<u32, ExtTally>, id: u32, attrs: Attrs) {
    let tally = map.entry(id).or_default();
    tally.files = tally.files.saturating_add(1);
    tally.bytes = tally.bytes.saturating_add(attrs.size);
    tally.allocated = tally.allocated.saturating_add(attrs.allocated);
}

fn unmerge_semantic(map: &mut BTreeMap<u32, ExtTally>, id: u32, attrs: Attrs) {
    let tally = map.get_mut(&id).expect("a semantic contribution must exist before removal");
    tally.files = tally.files.saturating_sub(1);
    tally.bytes = tally.bytes.saturating_sub(attrs.size);
    tally.allocated = tally.allocated.saturating_sub(attrs.allocated);
    if tally.files == 0 && tally.bytes == 0 && tally.allocated == 0 {
        map.remove(&id);
    }
}

fn unmerge_semantic_map(
    destination: &mut BTreeMap<u32, ExtTally>,
    contribution: &BTreeMap<u32, ExtTally>,
) {
    for (id, removed) in contribution {
        let tally = destination
            .get_mut(id)
            .expect("a semantic subtree contribution must exist before removal");
        tally.files = tally.files.saturating_sub(removed.files);
        tally.bytes = tally.bytes.saturating_sub(removed.bytes);
        tally.allocated = tally.allocated.saturating_sub(removed.allocated);
        if tally.files == 0 && tally.bytes == 0 && tally.allocated == 0 {
            destination.remove(id);
        }
    }
}

/// One arena position. An occupied slot is exactly its entry, which carries the slot's
/// generation; a free one keeps the generation its next entry takes. A slot whose
/// generation is spent is free and on no free list (`Index::free`).
#[derive(Clone, Debug)]
enum Slot {
    Occupied(Entry),
    Free { generation: u32, next_free: Option<u32> },
}

impl ExtTallyMap {
    fn heap_bytes(&self) -> usize {
        self.0.capacity().saturating_mul(std::mem::size_of::<(ExtId, ExtTally)>())
    }
}

impl InternedRollUp {
    fn heap_bytes(&self) -> usize {
        self.by_ext.heap_bytes()
    }
}

impl InternedPartitionRollUp {
    fn heap_bytes(&self) -> usize {
        let unignored = self.unignored.as_deref().map_or(0, |rollup| {
            std::mem::size_of::<InternedRollUp>().saturating_add(rollup.heap_bytes())
        });
        self.all.heap_bytes().saturating_add(unignored)
    }
}

impl DirectoryChildren {
    fn heap_bytes(&self) -> usize {
        match self {
            Self::Sorted(ids) => ids.capacity().saturating_mul(std::mem::size_of::<EntryId>()),
            Self::Mutable(children) => children
                .keys()
                .map(|name| {
                    name.capacity().saturating_add(std::mem::size_of::<(OsString, EntryId)>() + 48)
                })
                .sum(),
        }
    }
}

impl DirectoryEntry {
    fn heap_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            .saturating_add(self.children.heap_bytes())
            .saturating_add(self.rollup.heap_bytes())
    }
}

impl TransitiveBytes for Slot {
    /// Extra heap bytes owned by this slot beyond its inline `size_of::<Slot>()` storage
    /// (which `Vec<Slot>::transitive_bytes` already counts via `capacity * size_of::<Slot>()`).
    fn transitive_bytes(&self) -> usize {
        match self {
            Self::Free { .. } => 0,
            Self::Occupied(entry) => {
                let name_bytes = entry.name.len();
                let dir_bytes = entry.directory.as_deref().map_or(0, DirectoryEntry::heap_bytes);
                name_bytes.saturating_add(dir_bytes)
            }
        }
    }
}

/// The spare slots an arena keeps once bulk construction ends, as a fraction of its
/// length: `len / ARENA_HEADROOM_DIVISOR`.
///
/// A walk, a discovery, or a snapshot load inserts entries one at a time, and the arena
/// doubles as they arrive, so when the growth stops up to half its capacity holds nothing.
/// At 301,105 entries it had reserved 524,288 slots: 223,183 empty ones, each the full
/// size of an entry, held as address space and commit charge for as long as the index
/// lives. Each producer fits the arena where its growth ends
/// ([`DetachedIndexBuilder::finish`], the transition that ends an opened root's discovery)
/// or reserves it once where it knows the count up front (a snapshot load).
///
/// The headroom is for the changes that follow. Removing an entry frees a slot that the
/// next insert reuses first, so only net growth consumes the headroom, and growth past it
/// doubles the arena again. A thirty-second keeps the spare under about 3% of the arena,
/// while a settled tree can still gain about 3% more entries (9,400 at 300,000) before
/// that doubling.
const ARENA_HEADROOM_DIVISOR: usize = 32;

/// The capacity an arena of `len` entries keeps once bulk construction ends.
const fn fitted_arena_capacity(len: usize) -> usize {
    len.saturating_add(len / ARENA_HEADROOM_DIVISOR)
}

fn retained_parent(arena: &Arena<Slot>, id: EntryId) -> Option<EntryId> {
    match arena.get(id.idx()) {
        Some(Slot::Occupied(entry)) if entry.generation == id.generation => entry.parent,
        Some(Slot::Occupied(_) | Slot::Free { .. }) | None => {
            panic!("internal entry handle must be live: {id:?}")
        }
    }
}

/// Result of [`Index::since`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[must_use]
pub struct Since {
    /// Exact commits applied strictly after the requested clock, oldest first.
    pub commits: Vec<Commit>,
    /// Terminal clock captured under the same read boundary as `commits`.
    pub clock: Clock,
    /// Complete public state at `clock`.
    pub state: IndexState,
    /// True when the requested clock is older than the retained journal, meaning the
    /// caller has missed commits and must re-read state rather than trust either view.
    pub truncated: bool,
}

/// Summary of what one [`Index::apply`] call did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ApplyStats {
    /// Entries created.
    pub inserted: u64,
    /// Entries whose attributes changed.
    pub updated: u64,
    /// Entries removed, including cascaded descendants.
    pub removed: u64,
    /// Operations whose complete observed state already matched, so nothing changed.
    pub unchanged: u64,
    /// Subtrees escalated for re-scan.
    pub invalidated: u64,
    /// Exact control sources inserted, replaced, or removed.
    pub controls: u64,
    /// Retained entries moved between ignored and unignored partitions.
    pub reclassified: u64,
    /// Conditional observations rejected because the indexed state changed after the
    /// producer captured its baseline.
    pub stale: u64,
    /// File upserts refused because their exact effect would exceed an opened-root
    /// resource budget.
    pub resource_refused: u64,
}

impl ApplyStats {
    /// True when any operation changed indexed state.
    pub const fn mutated(&self) -> bool {
        self.inserted > 0
            || self.updated > 0
            || self.removed > 0
            || self.invalidated > 0
            || self.controls > 0
            || self.reclassified > 0
    }
}

/// Result of arbitrating and applying one producer observation.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ApplyOutcome {
    /// Per-operation arbitration and mutation counts.
    pub stats: ApplyStats,
    /// Present only when at least one exact fact or state transition was committed.
    pub commit: Option<Commit>,
}

/// One direct child captured from a shared index at a single read boundary.
///
/// Every field is owned so retaining this value never retains an index lock. The
/// optional roll-up is present for directories; non-directories carry only `attrs`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChildSnapshot {
    /// Generation-safe arena identity at the capture boundary.
    pub id: EntryId,
    /// Entry name relative to its direct parent.
    pub name: OsString,
    /// Filesystem entry kind.
    pub kind: EntryKind,
    /// Last observed metadata.
    pub attrs: Attrs,
    /// Effective fixed-control classification, or `None` when the index did not observe
    /// control state ([`Index::observes_controls`]).
    ///
    /// Such an index read no rule, so `Some(false)` would claim the child is not ignored
    /// when nobody looked.
    pub ignored: Option<bool>,
    /// Pre-computed subtree totals for a directory.
    pub rollup: Option<RollUp>,
    /// Both maintained aggregate partitions for a directory, or `None` for a
    /// non-directory and for any child of an index that did not observe control state,
    /// whose unignored partition would only repeat `rollup` as if no rule applied.
    pub partitions: Option<PartitionRollUp>,
}

impl std::ops::Deref for ApplyOutcome {
    type Target = ApplyStats;

    fn deref(&self) -> &Self::Target {
        &self.stats
    }
}

impl ApplyOutcome {
    fn from_commit(stats: ApplyStats, commit: Option<Commit>) -> Self {
        Self { stats, commit }
    }
}

#[derive(Clone, Copy)]
enum BatchProvenance {
    Baseline,
    Opened,
    Public,
}

fn record_batch(provenance: BatchProvenance, observed: usize, stats: ApplyStats) {
    let observed = u64::try_from(observed).unwrap_or(u64::MAX);
    let accepted = observed.saturating_sub(stats.stale);
    crate::counters::bump(|counts| match provenance {
        BatchProvenance::Baseline => {
            counts.baseline_batches = counts.baseline_batches.saturating_add(1);
            counts.baseline_accepted_ops = counts.baseline_accepted_ops.saturating_add(accepted);
        }
        BatchProvenance::Opened => {
            counts.opened_batches = counts.opened_batches.saturating_add(1);
            counts.opened_accepted_ops = counts.opened_accepted_ops.saturating_add(accepted);
        }
        BatchProvenance::Public => {
            counts.public_batches = counts.public_batches.saturating_add(1);
            counts.public_accepted_ops = counts.public_accepted_ops.saturating_add(accepted);
        }
    });
}

fn elapsed_micros(started: std::time::Instant) -> u64 {
    u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX)
}

/// Validated, canonical producer input ready for arbitration under the write guard.
#[derive(Clone, Debug)]
struct PreparedObservation {
    ops: Vec<ObservationOp>,
    ancestry: PreparedAncestry,
    #[cfg(test)]
    reject_before_apply: bool,
}

#[derive(Clone, Debug)]
enum PreparedAncestry {
    General,
    Scanner { parents: Vec<ResolvedParent>, has_batch_parents: bool },
}

/// Parent identity proved for one operation in a private scanner batch.
#[derive(Clone, Copy, Debug)]
enum ResolvedParent {
    /// The parent is already live in the index at the preparation boundary.
    Existing(EntryId),
    /// The parent is the directory produced by this earlier operation in the batch.
    Earlier(usize),
}

#[derive(Default)]
struct ExactConsequences {
    changes: Vec<EffectiveChange>,
    state: Vec<StateTransition>,
}

impl ExactConsequences {
    fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.state.is_empty()
    }
}

#[derive(Default)]
struct NoConsequences;

/// Batch-selected destination for facts that escape the shared reducer.
///
/// The closure is intentional: `NoConsequences` never evaluates it, so path copies and
/// effect construction compile out of detached baseline application rather than hiding
/// behind a branch in the per-entry loop.
trait ConsequenceSink {
    fn change(&mut self, change: impl FnOnce() -> EffectiveChange);
    fn state(&mut self, transition: impl FnOnce() -> StateTransition);
}

impl ConsequenceSink for ExactConsequences {
    #[inline]
    fn change(&mut self, change: impl FnOnce() -> EffectiveChange) {
        self.changes.push(change());
    }

    #[inline]
    fn state(&mut self, transition: impl FnOnce() -> StateTransition) {
        self.state.push(transition());
    }
}

impl ConsequenceSink for NoConsequences {
    #[inline]
    fn change(&mut self, _change: impl FnOnce() -> EffectiveChange) {}

    #[inline]
    fn state(&mut self, _transition: impl FnOnce() -> StateTransition) {}
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct JournalEntry {
    commit: Commit,
    state_after: IndexState,
}

/// Borrowed-journal cut assembled under the index read guard without cloning unselected
/// commits or commit bodies on [`ChangeDetail::Impact`].
pub(crate) struct JournalPoll {
    pub(crate) head_clock: Clock,
    pub(crate) head_state: IndexState,
    pub(crate) cut_clock: Clock,
    pub(crate) cut_state: IndexState,
    pub(crate) outcome: JournalPollOutcome,
    pub(crate) commits_visited: u64,
    pub(crate) commits_returned: u64,
}

pub(crate) enum JournalPollOutcome {
    Truncated,
    Idle,
    Changes { commits: Vec<Commit>, impact: Impact },
    ImpactOnly { first_clock: Clock, last_clock: Clock, commit_count: u64, impact: Impact },
}

/// The in-memory hierarchical index.
#[derive(Clone, Debug)]
pub struct Index {
    root_path: PathBuf,
    scope: ScanScope,
    arena: Arena<Slot>,
    free_head: Option<u32>,
    live: u64,
    /// The high half of every revision stamp (`Self::revision_stamp`): how many times an
    /// entry's `u32` revision has wrapped.
    revision_epoch: u32,
    clock: Clock,
    journal: VecDeque<JournalEntry>,
    journal_cost: usize,
    journal_capacity_bytes: usize,
    /// Oldest clock still represented in `journal`.
    journal_floor: Clock,
    pending_invalidations: Vec<(PathBuf, InvalidateReason)>,
    /// Directories whose maxima this batch's removals or earlier times may have left
    /// stale, each rebuilt with every ancestor once its last operation has applied
    /// ([`Self::repair_stale_maxima`]). Empty at every batch boundary.
    stale_maxima: BTreeSet<EntryId>,
    /// Source recorded on entries that incoming deltas create or update.
    ///
    /// Producers do not carry provenance in the delta itself — an observation says
    /// what it saw, not how much to trust it — so the consumer stamps it, and a
    /// caller loading a snapshot sets this to `Cached` for the duration.
    applying_source: Source,
    /// When this session observed the filesystem, in nanoseconds since the epoch.
    scanned_at_ns: i64,
    /// When the snapshot this index was loaded from captured the tree. Zero when the
    /// index was never loaded from one.
    captured_at_ns: i64,
    /// The start of the pass a snapshot of this index records as the one that last wrote
    /// its image: construction for an index built by a walk, which precedes the walk, and
    /// the stamp a loaded snapshot carried for one loaded from a snapshot.
    ///
    /// A lower bound on when the facts were last verified, never later than the truth. A
    /// later pass that verifies the same facts keeps the image on disk and its stamp, and a
    /// reconciliation that verifies a loaded index again leaves this at the snapshot's
    /// stamp, so the value can predate many verifying passes until P1.4.4 stamps completed
    /// passes.
    writing_pass_started_at_ns: i64,
    /// Whether this index holds facts no completed metadata write has recorded.
    ///
    /// True from construction, because a walked index has been written nowhere; cleared
    /// when the index is loaded from a snapshot or a metadata write of it completes; set
    /// again by a pass that mutated the entry tier. A partial pass mutates without being
    /// writable, so this is what carries its verified facts to the next complete write
    /// rather than keying that write to the one pass that happened to change nothing.
    persistence_owed: bool,
    /// Wall-clock starts of in-flight full-root passes, keyed by their freshness epoch.
    active_root_reconciles: BTreeMap<u64, i64>,
    /// Scopes and newer verification evidence for filesystem passes still in flight.
    active_reconciles: BTreeMap<u64, ActiveReconcile>,
    /// Subtrees a completed reconciliation has verified, with when it finished.
    ///
    /// Kept as intervals rather than per-entry flags because a sweep verifies
    /// everything beneath a path at once, including entries the producer elided as
    /// no-ops, and because one record per sweep costs nothing against millions of
    /// entries. Nested and repeated sweeps collapse: a new record replaces any it
    /// covers.
    verified: TrackedCow<Vec<(PathBuf, i64)>>,
    /// Interner storage: id → live name. Ids are indexes into this vector, and a
    /// vacant slot holds `None` until it is reissued.
    ext_names: TrackedCow<Vec<Option<String>>>,
    /// Interner lookup: name → id.
    ext_ids: BTreeMap<String, ExtId>,
    /// Live file entries holding each extension id, parallel to `ext_names`.
    ///
    /// Interning without a matching release is a leak in the case this engine is built
    /// for: a watched tree that churns through editor temporaries, build outputs, and
    /// content-hashed asset names keeps minting extensions the tree no longer contains,
    /// and both maps grow for the life of the process.
    ext_refcounts: Vec<u64>,
    /// Slots whose last referencing file went away, available for reissue.
    free_ext_ids: Vec<ExtId>,
    /// Sparse derived-data tier, allocated only after analysis is enabled.
    content: Option<Arc<ContentIndex>>,
    /// File-type rules this index classifies against.
    ///
    /// Held rather than reached for globally, because a caller may run two indexes under
    /// different taxonomies in one process. It must agree with `scope`'s type-rule
    /// fingerprint: an index that classified under one set of rules while claiming
    /// another would serve a snapshot that is wrong in a way nothing checks.
    types: std::sync::Arc<crate::classify::TypeRegistry>,
    /// Exact fixed control sources and their derived matchers.
    controls: TrackedCow<crate::control::ControlTable>,
    /// Control files whose text could not be read in the latest owning pass.
    /// Their governing descendants have unknown ignore classification.
    unreadable_control_paths: TrackedCow<BTreeSet<PathBuf>>,
    freshness_epoch: u64,
    freshness_marks: TrackedCow<BTreeMap<PathBuf, FreshnessMark>>,
    /// Scopes the observer could not register a watch for
    /// ([`InvalidateReason::WatchRegistrationFailed`]).
    ///
    /// Nothing inside one produces an event, so a reconciliation that reads it verifies what
    /// it holds then and does not keep it current. Each reads `Stale` through any
    /// reconciliation, and keeps the observation gap that says why, until the observer
    /// reports it watched ([`InvalidateReason::WatchSetupRace`] at or above it) or it is
    /// removed. Freshness marks cannot carry this: a reconciliation of a scope clears them.
    unobserved: TrackedCow<BTreeSet<PathBuf>>,
    /// Coherent opened-root state. Detached indexes retain the settled default and do
    /// not acquire live identity or worker ownership by carrying this value.
    state: IndexState,
    /// Bounded diagnostic details summarized by `state.issues`.
    issues: TrackedCow<Vec<Issue>>,
    /// The freshness epoch at which each retained issue was last observed, in step with
    /// `issues`. A reconciliation only disproves an issue observed before it began.
    issue_epochs: Vec<u64>,
    /// Omitted issue counts grouped by the active reconciliation boundary that owns them.
    /// At most one group exists before/between each active boundary, so this is bounded by
    /// concurrent passes rather than by the number of failures.
    omitted_issue_epochs: BTreeMap<u64, u64>,
    /// Optional commit-maintained state for interactive opened-root projections.
    ///
    /// Detached indexes deliberately carry `None`, including the standalone CLI's
    /// one-shot scan. Only [`crate::OpenedIndex`] enables this allocation.
    serving: Option<Box<ServingIndexes>>,
    /// The files a folded index counted in each directory without keeping them, by the
    /// directory's arena slot, or `None` for an index that keeps every file.
    ///
    /// Only the transient tree tier builds a folded index, and it answers that one report
    /// from it and frees it: such an index is never returned, persisted, or mutated
    /// ([`Self::is_folded`]), so its slots never change hands.
    folded: Option<Arc<Vec<FoldedFiles>>>,
}

#[derive(Clone, Copy)]
pub(crate) struct ReconcileErrors<'a> {
    pub(crate) errors: &'a [crate::Error],
    pub(crate) terminal: Option<&'a crate::Error>,
    pub(crate) disproves_old: bool,
}

#[derive(Clone, Debug)]
struct ActiveReconcile {
    path: PathBuf,
    // Whether this pass marked its scope reconciling, at its start or once its walk found a
    // directory (`Index::announce_reconcile`).
    announced: bool,
    // One scope per entry present when this pass began. This bounds concurrent
    // verification history by retained state, including on a root-only index.
    scope_budget: usize,
    evidence: ReconcileEvidence,
}

#[derive(Clone, Debug)]
enum ReconcileEvidence {
    Scopes(BTreeSet<PathBuf>),
    Retry,
}

impl ActiveReconcile {
    fn supersede(&mut self, path: &Path) {
        if self.path.starts_with(path) {
            self.evidence = ReconcileEvidence::Scopes(BTreeSet::from([path.to_path_buf()]));
            return;
        }
        let ReconcileEvidence::Scopes(scopes) = &mut self.evidence else {
            return;
        };
        if scopes.iter().any(|newer| path.starts_with(newer)) {
            return;
        }
        scopes.retain(|newer| !newer.starts_with(path));
        if scopes.len() == self.scope_budget {
            // Discard proof, never widen it: the caller must retry this pass.
            self.evidence = ReconcileEvidence::Retry;
        } else {
            scopes.insert(path.to_path_buf());
        }
    }

    fn refuses(&self, observation: &Observation, index: &Index) -> bool {
        match &self.evidence {
            ReconcileEvidence::Retry => true,
            ReconcileEvidence::Scopes(scopes) => observation.ops.iter().any(|op| {
                scopes
                    .iter()
                    .any(|path| op.op.path().starts_with(path) || path.starts_with(op.op.path()))
                    && !index.holds_target(&op.op, index.path_state(op.op.path()))
            }),
        }
    }
}

pub(crate) struct ReconcileFinish {
    pub(crate) commit: Option<Commit>,
    pub(crate) retry: bool,
}

/// Which reconciliations [`Index::begin_reconciles`] announces as in progress.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReconcileAnnouncement {
    /// Mark every pass's scope reconciling.
    Always,
    /// Mark only a pass over the root or a retained directory, whose walk re-verifies
    /// retained descendants and can commit what it finds in several steps.
    RetainedDirectories,
}

/// One pass for [`Index::finish_reconciles`] to close, with what its walk found.
#[derive(Clone, Copy)]
pub(crate) struct ReconcileClose<'a> {
    pub(crate) path: &'a Path,
    pub(crate) started_at: u64,
    pub(crate) complete: bool,
    pub(crate) listed_incomplete: &'a [PathBuf],
    pub(crate) failed_paths: &'a [PathBuf],
    pub(crate) errors: ReconcileErrors<'a>,
}

enum ChildIds<'a> {
    Sorted(std::slice::Iter<'a, EntryId>),
    Mutable(std::collections::btree_map::Values<'a, OsString, EntryId>),
}

impl Iterator for ChildIds<'_> {
    type Item = EntryId;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Sorted(ids) => ids.next().copied(),
            Self::Mutable(ids) => ids.next().copied(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl DoubleEndedIterator for ChildIds<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        match self {
            Self::Sorted(ids) => ids.next_back().copied(),
            Self::Mutable(ids) => ids.next_back().copied(),
        }
    }
}

impl ExactSizeIterator for ChildIds<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Sorted(ids) => ids.len(),
            Self::Mutable(ids) => ids.len(),
        }
    }
}

enum IndexChildren<'a> {
    Empty,
    Sorted { arena: &'a Arena<Slot>, ids: std::slice::Iter<'a, EntryId> },
    Mutable(std::collections::btree_map::Iter<'a, OsString, EntryId>),
}

impl<'a> IndexChildren<'a> {
    fn new(arena: &'a Arena<Slot>, entry: &'a Entry) -> Self {
        match entry.directory.as_deref().map(|directory| &directory.children) {
            None => Self::Empty,
            Some(DirectoryChildren::Sorted(ids)) => Self::Sorted { arena, ids: ids.iter() },
            Some(DirectoryChildren::Mutable(children)) => Self::Mutable(children.iter()),
        }
    }
}

impl<'a> Iterator for IndexChildren<'a> {
    type Item = (&'a OsStr, EntryId);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Empty => None,
            Self::Sorted { arena, ids } => {
                let id = *ids.next()?;
                let name = match arena.get(id.idx()) {
                    Some(Slot::Occupied(entry)) if entry.generation == id.generation => {
                        entry.name()
                    }
                    _ => panic!("internal entry handle must be live: {id:?}"),
                };
                Some((name, id))
            }
            Self::Mutable(children) => children.next().map(|(name, id)| (name.as_os_str(), *id)),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl DoubleEndedIterator for IndexChildren<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        match self {
            Self::Empty => None,
            Self::Sorted { arena, ids } => {
                let id = *ids.next_back()?;
                let name = match arena.get(id.idx()) {
                    Some(Slot::Occupied(entry)) if entry.generation == id.generation => {
                        entry.name()
                    }
                    _ => panic!("internal entry handle must be live: {id:?}"),
                };
                Some((name, id))
            }
            Self::Mutable(children) => {
                children.next_back().map(|(name, id)| (name.as_os_str(), *id))
            }
        }
    }
}

impl ExactSizeIterator for IndexChildren<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Sorted { ids, .. } => ids.len(),
            Self::Mutable(children) => children.len(),
        }
    }
}

/// Structurally shared read-only snapshot of one coherent [`Index`] version for off-lock
/// report walks and `volumes` capacity observation (`fdu-p7q1`, `fdu-5ao5`).
///
/// Built by exhaustive destructuring of [`Index`] so serving orders (`serving`), commit
/// history (`journal`), and mutation-only structures are excluded by construction.
///
/// Field drop order invariant: every `Arc<Tracked<...>>` allocation is declared BEFORE
/// `_lease` so historical copy-on-write bytes are released back to [`PinCoordinator`]
/// *before* `active_pins` decrements and wakes waiting writers.
#[derive(Debug)]
pub(crate) struct PinnedIndex {
    root_path: PathBuf,
    scope: ScanScope,
    arena: Arena<Slot>,
    live: u64,
    #[allow(dead_code)]
    clock: Clock,
    #[allow(dead_code)]
    scanned_at_ns: i64,
    #[allow(dead_code)]
    captured_at_ns: i64,
    writing_pass_started_at_ns: i64,
    #[allow(dead_code)]
    verified: Arc<Tracked<Vec<(PathBuf, i64)>>>,
    ext_names: Arc<Tracked<Vec<Option<String>>>>,
    content: Option<Arc<ContentIndex>>,
    types: Arc<crate::classify::TypeRegistry>,
    controls: Arc<Tracked<crate::control::ControlTable>>,
    unreadable_control_paths: Arc<Tracked<BTreeSet<PathBuf>>>,
    #[allow(dead_code)]
    freshness_marks: Arc<Tracked<BTreeMap<PathBuf, FreshnessMark>>>,
    #[allow(dead_code)]
    unobserved: Arc<Tracked<BTreeSet<PathBuf>>>,
    state: IndexState,
    issues: Arc<Tracked<Vec<Issue>>>,
    folded: Option<Arc<Vec<FoldedFiles>>>,
    /// Dropped LAST after all pinned `Arc<Tracked<...>>` chunks release their bytes.
    _lease: Option<PinLease>,
}

/// Borrowed read-only view shared by both owned [`Index`] and off-lock [`PinnedIndex`].
///
/// One concrete `Copy` struct keeps the query layer (`query_report`, `query_subtrees`,
/// `query_volumes`, `query_request`) single-instantiated with zero dynamic dispatch while
/// guaranteeing bit-identical answers over live and pinned versions.
#[derive(Clone, Copy)]
pub(crate) struct IndexView<'a> {
    root_path: &'a Path,
    scope: ScanScope,
    arena: &'a Arena<Slot>,
    live: u64,
    writing_pass_started_at_ns: i64,
    ext_names: &'a [Option<String>],
    content: Option<&'a ContentIndex>,
    types: &'a Arc<crate::classify::TypeRegistry>,
    controls: &'a crate::control::ControlTable,
    unreadable_control_paths: &'a BTreeSet<PathBuf>,
    state: IndexState,
    issues: &'a [Issue],
    folded: Option<&'a [FoldedFiles]>,
}

impl PinnedIndex {
    pub(crate) fn view(&self) -> IndexView<'_> {
        IndexView {
            root_path: &self.root_path,
            scope: self.scope,
            arena: &self.arena,
            live: self.live,
            writing_pass_started_at_ns: self.writing_pass_started_at_ns,
            ext_names: &self.ext_names,
            content: self.content.as_deref(),
            types: &self.types,
            controls: &self.controls,
            unreadable_control_paths: &self.unreadable_control_paths,
            state: self.state,
            issues: &self.issues,
            folded: self.folded.as_deref().map(Vec::as_slice),
        }
    }

    #[cfg(test)]
    pub(crate) const fn clock(&self) -> Clock {
        self.clock
    }
}

impl<'a> IndexView<'a> {
    fn try_entry(self, id: EntryId) -> Option<&'a Entry> {
        match self.arena.get(id.idx())? {
            Slot::Occupied(entry) if entry.generation == id.generation => Some(entry),
            Slot::Occupied(_) | Slot::Free { .. } => None,
        }
    }

    fn entry(self, id: EntryId) -> &'a Entry {
        self.try_entry(id).expect("internal entry handle must be live")
    }

    fn child(self, parent: EntryId, name: &OsStr) -> Option<EntryId> {
        let children = &self.entry(parent).directory.as_deref()?.children;
        match children {
            DirectoryChildren::Sorted(ids) => ids
                .binary_search_by(|id| self.entry(*id).name().cmp(name))
                .ok()
                .map(|position| ids[position]),
            DirectoryChildren::Mutable(children) => children.get(name).copied(),
        }
    }

    pub(crate) fn root_path(self) -> &'a Path {
        self.root_path
    }

    pub(crate) const fn scope(self) -> ScanScope {
        self.scope
    }

    pub(crate) const fn len(self) -> u64 {
        self.live
    }

    pub(crate) fn slots(self) -> usize {
        self.arena.len()
    }

    pub(crate) const fn state(self) -> IndexState {
        self.state
    }

    pub(crate) const fn writing_pass_started_at_ns(self) -> i64 {
        self.writing_pass_started_at_ns
    }

    pub(crate) fn issues(self) -> &'a [Issue] {
        self.issues
    }

    pub(crate) fn control_table(self) -> &'a crate::control::ControlTable {
        self.controls
    }

    pub(crate) fn content_has_pending(self, profile: AnalysisSet) -> bool {
        if !profile.is_enabled() {
            return false;
        }
        let wanted = self.content_identity(profile);
        let Some(content) = self.content.and_then(|content| content.admit(&wanted)) else {
            return true;
        };
        if self.scope.population == crate::query::IgnoredEntries::Include {
            return u64::try_from(content.len()).unwrap_or(u64::MAX)
                < self.entry(EntryId::ROOT).rollup().files;
        }
        let mut stack = vec![(EntryId::ROOT, PathBuf::new())];
        while let Some((dir_id, dir_path)) = stack.pop() {
            let Some(children) = self.children_of(dir_id) else {
                continue;
            };
            for (name, child) in children {
                let entry = self.entry(child);
                let path = dir_path.join(name);
                match entry.kind {
                    EntryKind::Dir => stack.push((child, path)),
                    EntryKind::File => {
                        if !crate::control::is_control_file(&path)
                            && self
                                .ignored_classification_of(&path, child)
                                .is_some_and(|ignored| self.scope.population.admits(ignored))
                            && content.file(&path).is_none_or(|record| {
                                record.fingerprint != entry.attrs.fingerprint()
                            })
                        {
                            return true;
                        }
                    }
                    EntryKind::Symlink | EntryKind::Other => {}
                }
            }
        }
        false
    }

    pub(crate) const fn observes_controls(self) -> bool {
        self.scope.observes_controls()
    }

    pub(crate) fn types(self) -> &'a crate::classify::TypeRegistry {
        self.types.as_ref()
    }

    pub(crate) fn types_shared(self) -> Arc<crate::classify::TypeRegistry> {
        Arc::clone(self.types)
    }

    pub(crate) fn root_device(self) -> Option<u64> {
        self.try_entry(EntryId::ROOT).map(|root| root.attrs.dev).filter(|device| *device != 0)
    }

    pub(crate) fn control_identity(self) -> crate::ControlTierIdentity {
        if self.observes_controls() {
            crate::ControlTierIdentity::Observed { limits: self.controls.limits() }
        } else {
            crate::ControlTierIdentity::NotObserved
        }
    }

    pub(crate) fn control_coverage(self) -> crate::control::ControlCoverage {
        if self.observes_controls() {
            crate::control::ControlCoverage::Observed(self.controls.observation())
        } else {
            crate::control::ControlCoverage::NotObserved
        }
    }

    pub(crate) fn content(self) -> Option<&'a ContentIndex> {
        self.content
    }

    pub(crate) fn content_set(self) -> AnalysisSet {
        self.content.and_then(ContentIndex::profile).unwrap_or(AnalysisSet::NONE)
    }

    pub(crate) fn content_identity(self, analysis: AnalysisSet) -> crate::ContentTierIdentity {
        crate::ContentTierIdentity::for_request(
            crate::EntryTierIdentity::of_scope(self.scope),
            analysis,
        )
    }

    pub(crate) fn classify(self, relative_path: &Path) -> crate::classify::Classification {
        crate::classify::classify_with(self.types, relative_path, None)
    }

    pub(crate) fn classify_name_type_and_family(
        self,
        name: &OsStr,
    ) -> (crate::classify::FileTypeId, crate::classify::ContentFamily) {
        self.types.classify_type_and_family(name)
    }

    pub(crate) fn lookup(self, path: &Path) -> Option<EntryId> {
        let mut current = EntryId::ROOT;
        for part in normalize(path)? {
            current = self.child(current, part)?;
        }
        Some(current)
    }

    pub(crate) fn path_of(self, id: EntryId) -> Option<PathBuf> {
        let mut inline = [OsStr::new(""); PATH_OF_INLINE_DEPTH];
        let mut spilled: Vec<&OsStr> = Vec::new();
        let (mut depth, mut bytes) = (0_usize, 0_usize);
        let mut current = Some(id);
        while let Some(node) = current {
            let entry = self.try_entry(node)?;
            if entry.parent.is_some() {
                let name = entry.name();
                if let Some(slot) = inline.get_mut(depth) {
                    *slot = name;
                } else {
                    if spilled.is_empty() {
                        spilled.extend_from_slice(&inline);
                    }
                    spilled.push(name);
                }
                depth += 1;
                bytes += name.len();
            }
            current = entry.parent;
        }
        let names = if spilled.is_empty() { &inline[..depth] } else { spilled.as_slice() };
        let mut path = PathBuf::with_capacity(bytes + depth.saturating_sub(1));
        for name in names.iter().rev() {
            path.push(name);
        }
        Some(path)
    }

    pub(crate) fn attrs_of(self, id: EntryId) -> Option<&'a Attrs> {
        Some(&self.try_entry(id)?.attrs)
    }

    pub(crate) fn kind_of(self, id: EntryId) -> Option<EntryKind> {
        Some(self.try_entry(id)?.kind)
    }

    pub(crate) fn name_of(self, id: EntryId) -> Option<&'a OsStr> {
        Some(self.try_entry(id)?.name())
    }

    pub(crate) fn parent_of(self, id: EntryId) -> Option<EntryId> {
        self.try_entry(id)?.parent
    }

    pub(crate) fn entry_measure_fields(self, id: EntryId) -> Option<(EntryKind, u64, u64, bool)> {
        let entry = self.try_entry(id)?;
        Some((entry.kind, entry.attrs.size, entry.attrs.allocated, entry.ignored))
    }

    pub(crate) fn directory_complete_of(self, id: EntryId) -> Option<bool> {
        let entry = self.try_entry(id)?;
        (entry.kind == EntryKind::Dir).then(|| entry.directory().children_complete)
    }

    pub(crate) fn children_of(
        self,
        id: EntryId,
    ) -> Option<impl DoubleEndedIterator<Item = (&'a OsStr, EntryId)> + ExactSizeIterator + 'a>
    {
        Some(IndexChildren::new(self.arena, self.try_entry(id)?))
    }

    pub(crate) fn is_folded(self) -> bool {
        self.folded.is_some()
    }

    pub(crate) fn folded_children(self, id: EntryId) -> Option<FoldedFiles> {
        let folded = self.folded?;
        self.try_entry(id)?;
        folded.get(id.idx()).copied().filter(|folded| folded.files > 0)
    }

    pub(crate) fn partition_scalars_of(
        self,
        id: EntryId,
    ) -> Option<(RollUpScalars, RollUpScalars)> {
        let entry = self.try_entry(id)?;
        entry.kind.is_dir().then(|| {
            let rollup = entry.rollup();
            (RollUpScalars::from(&rollup.all), RollUpScalars::from(rollup.unignored_ref()))
        })
    }

    pub(crate) fn newest_file_of(self, id: EntryId) -> Option<Times> {
        let entry = self.try_entry(id)?;
        if !entry.kind.is_dir() {
            return None;
        }
        let rollup = &entry.rollup().all;
        (rollup.files > 0).then_some(Times {
            modified: rollup.newest_mtime_ns,
            changed: rollup.newest_changed_ns,
        })
    }

    pub(crate) fn newest_activity_below(self, id: EntryId) -> Option<Times> {
        let entry = self.try_entry(id)?;
        entry
            .kind
            .is_dir()
            .then(|| entry.rollup().newest_activity)
            .filter(|&newest| newest != NO_ACTIVITY)
    }

    pub(crate) fn entry_ignored(self, id: EntryId) -> Option<bool> {
        self.try_entry(id).map(|entry| entry.ignored)
    }

    pub(crate) fn ext_bucket_of(self, id: EntryId) -> Option<&'a str> {
        let ext_id = self.try_entry(id)?.ext_id()?;
        self.ext_names.get(ext_id as usize)?.as_deref()
    }

    fn controls_known_in(self, directory: &Path) -> bool {
        self.controls.children_classification_known(directory)
            && (self.unreadable_control_paths.is_empty()
                || !directory.ancestors().any(|ancestor| {
                    self.unreadable_control_paths
                        .iter()
                        .any(|control| control.parent() == Some(ancestor))
                }))
    }

    pub(crate) fn control_classification_known(self, path: &Path) -> bool {
        path.parent().is_none_or(|directory| self.controls_known_in(directory))
    }

    pub(crate) fn children_classification_known(self, directory: &Path) -> bool {
        self.observes_controls() && self.controls_known_in(directory)
    }

    pub(crate) fn all_controls_known(self) -> bool {
        self.observes_controls()
            && self.controls.refused_len() == 0
            && self.unreadable_control_paths.is_empty()
    }

    pub(crate) fn ignored_classification_of(self, path: &Path, id: EntryId) -> Option<bool> {
        if !self.observes_controls() || !self.control_classification_known(path) {
            return None;
        }
        self.try_entry(id).map(|entry| entry.ignored)
    }

    pub(crate) fn ignored_classification(self, path: &Path) -> Option<bool> {
        let id = self.lookup(path)?;
        self.ignored_classification_of(path, id)
    }

    pub(crate) fn ignored_classification_complete_below(self, path: &Path) -> bool {
        self.observes_controls()
            && self.controls.classification_known(path)
            && !self.unreadable_control_paths.iter().any(|control| {
                control.starts_with(path)
                    || path
                        .parent()
                        .into_iter()
                        .flat_map(Path::ancestors)
                        .any(|directory| control.parent() == Some(directory))
            })
            && !self.controls.refusals().any(|refusal| {
                refusal.path.starts_with(path)
                    || path
                        .parent()
                        .into_iter()
                        .flat_map(Path::ancestors)
                        .any(|directory| refusal.path.parent() == Some(directory))
            })
    }

    pub(crate) fn ignored_from_of(self, id: EntryId) -> crate::IgnoredFrom {
        if !self.observes_controls() {
            return crate::IgnoredFrom::Unknown;
        }
        if id == EntryId::ROOT {
            return crate::IgnoredFrom::NotIgnored;
        }
        let mut chain = Vec::new();
        let mut current = Some(id);
        while let Some(node) = current {
            if node == EntryId::ROOT {
                break;
            }
            chain.push(node);
            current = self.entry(node).parent;
        }
        chain.reverse();
        if self.controls.refused_len() == 0 {
            for (depth, &node) in chain.iter().enumerate() {
                if self.entry(node).ignored {
                    return crate::IgnoredFrom::Depth(u32::try_from(depth).unwrap_or(u32::MAX));
                }
            }
            return crate::IgnoredFrom::NotIgnored;
        }
        let mut parent_path = PathBuf::new();
        for (depth, &node) in chain.iter().enumerate() {
            if self.controls.has_refusal_at(&parent_path) {
                return crate::IgnoredFrom::Unknown;
            }
            let entry = self.entry(node);
            if entry.ignored {
                return crate::IgnoredFrom::Depth(u32::try_from(depth).unwrap_or(u32::MAX));
            }
            parent_path.push(entry.name());
        }
        crate::IgnoredFrom::NotIgnored
    }

    fn named_rollup(self, rollup: &InternedRollUp) -> RollUp {
        let by_ext = rollup
            .by_ext
            .iter()
            .map(|(id, tally)| {
                let name = self.ext_names[*id as usize]
                    .as_ref()
                    .expect("every live extension id in a roll-up has an interned name")
                    .clone();
                (name, *tally)
            })
            .collect();
        RollUp {
            files: rollup.files,
            dirs: rollup.dirs,
            symlinks: rollup.symlinks,
            others: rollup.others,
            incomplete_dirs: rollup.incomplete_dirs,
            bytes: rollup.bytes,
            allocated: rollup.allocated,
            newest_mtime_ns: rollup.newest_mtime_ns,
            newest_changed_ns: rollup.newest_changed_ns,
            by_ext,
        }
    }

    pub(crate) fn total(self) -> RollUp {
        self.named_rollup(&self.entry(EntryId::ROOT).rollup().all)
    }

    pub(crate) fn partition_total(self) -> crate::Result<PartitionRollUp> {
        if !self.observes_controls() {
            return Err(crate::Error::ControlStateNotObserved);
        }
        let rollup = self.entry(EntryId::ROOT).rollup();
        Ok(PartitionRollUp {
            all: self.named_rollup(&rollup.all),
            unignored: self.named_rollup(rollup.unignored_ref()),
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct FreshnessMark {
    state: Freshness,
    epoch: u64,
}

/// Shareable owner for serving readers while reconciliation applies short writes.
#[derive(Clone, Debug)]
pub struct IndexHandle {
    inner: Arc<RwLock<Index>>,
    pin_coordinator: Option<Arc<PinCoordinator>>,
}

/// Write guard holding the index write lock paired with a pre-acquired [`WritePermit`].
///
/// Field drop order invariant: `guard` (`RwLockWriteGuard`) drops BEFORE `_permit`
/// (`WritePermit`), so the write lock is always released before an exclusive budget
/// permit clears and admits waiting readers.
struct WriteGuard<'a> {
    guard: std::sync::RwLockWriteGuard<'a, Index>,
    _permit: Option<WritePermit>,
}

impl std::ops::Deref for WriteGuard<'_> {
    type Target = Index;

    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

impl std::ops::DerefMut for WriteGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.guard
    }
}

/// Index-owned part of one progressive discovery commit.
///
/// The producer may combine one of these with entry observations; the opened commit
/// policy updates exact file progress and publishes one atomic fact-and-state commit.
#[derive(Clone, Debug, Default)]
pub(crate) struct DiscoveryCommit {
    pub(crate) directory_complete: Option<PathBuf>,
    pub(crate) transition: Option<DiscoveryTransition>,
}

/// Single-pass root-to-leaf lookup outcome (`C4`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LookupOutcome {
    Present(EntryId),
    KnownAbsent,
    Unknown,
}

#[derive(Clone, Debug)]
pub(crate) enum DiscoveryTransition {
    Begin,
    #[cfg_attr(not(feature = "watch"), allow(dead_code))]
    BeginWithObservation(ObservationState),
    Finish,
    BudgetRefused(Issue),
    Inaccessible {
        issues: Vec<Issue>,
        omitted: u64,
    },
    Cancelled,
    Failed(Issue),
}

/// Index-owned lifecycle transitions for the optional observation producer.
#[derive(Clone, Debug)]
#[cfg_attr(not(feature = "watch"), allow(dead_code))]
pub(crate) enum ObservationTransition {
    /// Baseline discovery finished and the observer is closing its registration gap.
    Reconciling,
    /// The observer is active and its baseline handoff has been verified.
    ///
    /// Persistent inaccessible boundaries do not prevent observation of the readable
    /// scope, but they keep coverage partial and their causes remain inspectable.
    Watching { issues: Vec<Issue>, omitted: u64 },
    /// A reconciliation while watching could not read part of the scope.
    ///
    /// The subtree it covered is already partial and is not retried on every later event,
    /// so its causes are retained here, where partial freshness can be explained. Both
    /// watch drivers publish it: the opened root's observer and `Watcher::apply_next`.
    Unreadable { issues: Vec<Issue>, omitted: u64 },
    /// Recoverable watch/observer loss: degrades observation durably to
    /// [`ObservationState::Unavailable`] while keeping retained data readable and manual
    /// refreshes working.
    Unavailable(Issue),
    /// Non-recoverable observation provider failure that ends useful work.
    Failed(Issue),
}

impl IndexHandle {
    /// Wrap an owned index in the shared single-writer owner.
    pub fn new(index: Index) -> Self {
        let pin_coordinator = index.arena.coordinator().cloned();
        Self { inner: Arc::new(RwLock::new(index)), pin_coordinator }
    }

    fn read_index(&self) -> crate::Result<std::sync::RwLockReadGuard<'_, Index>> {
        self.inner.read().map_err(|_| crate::Error::IndexLockPoisoned)
    }

    fn write_index(&self) -> crate::Result<std::sync::RwLockWriteGuard<'_, Index>> {
        self.inner.write().map_err(|_| crate::Error::IndexLockPoisoned)
    }

    /// Estimate the minimum copy-on-write fork footprint of a commit carrying `op_count`
    /// mutations for pre-lock budget reservation (`A4`).
    const fn write_fork_estimate(op_count: usize) -> usize {
        if op_count == 0 {
            return 0;
        }
        let chunks = if op_count > 8 { 8 } else { op_count };
        chunks.saturating_mul(CHUNK_SIZE.saturating_mul(std::mem::size_of::<Slot>()))
    }

    /// Acquire a pre-lock copy-budget permit and then the index write guard.
    ///
    /// Never waits while holding `RwLock::write`; the returned [`WriteGuard`] releases
    /// `RwLock::write` before dropping its permit.
    fn write_index_budgeted(&self, op_count: usize) -> crate::Result<WriteGuard<'_>> {
        let estimate = Self::write_fork_estimate(op_count);
        let permit = self
            .pin_coordinator
            .as_ref()
            .map(|coordinator| coordinator.acquire_write_permit(estimate));
        let guard = self.write_index()?;
        Ok(WriteGuard { guard, _permit: permit })
    }

    /// Admit one pinned read before acquiring the index read guard.
    pub(crate) fn acquire_pin(&self) -> std::result::Result<Option<PinLease>, PinCancelled> {
        self.pin_coordinator.as_ref().map(PinCoordinator::acquire_pin).transpose()
    }

    /// Wake any readers or writers waiting on pin concurrency or copy-budget pressure.
    pub(crate) fn cancel_pin_waits(&self) {
        if let Some(coordinator) = &self.pin_coordinator {
            coordinator.cancel();
        }
    }

    #[cfg(test)]
    pub(crate) fn pin_stats(&self) -> Option<PinStats> {
        self.pin_coordinator.as_ref().map(|coordinator| coordinator.stats())
    }

    /// Evaluate one owned result while holding exactly one coherent read boundary.
    pub(crate) fn read_with<T>(&self, read: impl FnOnce(&Index) -> T) -> crate::Result<T> {
        let index = self.read_index()?;
        Ok(read(&index))
    }

    #[cfg(test)]
    pub(crate) fn poison_for_test(&self) {
        let handle = self.clone();
        std::thread::spawn(move || handle.panic_holding_the_write_lock_for_test())
            .join()
            .expect_err("injected index panic");
    }

    /// Panic on this thread while holding the write lock, as a commit that panics does,
    /// leaving the lock poisoned.
    #[cfg(test)]
    pub(crate) fn panic_holding_the_write_lock_for_test(&self) -> ! {
        let _guard = self.inner.write().expect("test index write lock");
        panic!("inject index poison");
    }

    /// Arbitrate and apply one observation under the single-writer lock.
    pub fn apply(&self, observation: &Observation) -> crate::Result<ApplyOutcome> {
        let prepared = prepare_observation(observation)?;
        let outcome =
            self.write_index_budgeted(observation.len())?.commit_prepared(prepared, true)?;
        record_batch(BatchProvenance::Public, observation.len(), outcome.stats);
        Ok(outcome)
    }

    pub(crate) fn apply_discovery(
        &self,
        observation: &Observation,
        discovery: DiscoveryCommit,
    ) -> crate::Result<ApplyOutcome> {
        let prepared = prepare_observation(observation)?;
        let op_count =
            observation.len().saturating_add(usize::from(discovery.directory_complete.is_some()));
        let outcome = self.write_index_budgeted(op_count)?.commit_prepared_with(
            prepared,
            true,
            Some(discovery),
            None,
            None,
            true,
        )?;
        record_batch(BatchProvenance::Opened, observation.len(), outcome.stats);
        Ok(outcome)
    }

    #[cfg(all(feature = "watch", test))]
    pub(crate) fn set_initial_observation(
        &self,
        observation: ObservationState,
    ) -> crate::Result<()> {
        self.write_index()?.set_initial_observation(observation);
        Ok(())
    }

    #[cfg(feature = "watch")]
    pub(crate) fn apply_opened(
        &self,
        observation: &Observation,
        max_files: Option<u64>,
    ) -> crate::Result<ApplyOutcome> {
        let prepared = prepare_observation(observation)?;
        let outcome = self
            .write_index_budgeted(observation.len())?
            .commit_prepared_with(prepared, true, None, None, max_files, true)?;
        record_batch(BatchProvenance::Opened, observation.len(), outcome.stats);
        Ok(outcome)
    }

    pub(crate) fn apply_scanner_discovery_bounded(
        &self,
        batch: crate::scan::ScannerBatch,
        discovery: DiscoveryCommit,
        max_files: Option<u64>,
    ) -> crate::Result<ApplyOutcome> {
        let observed = batch.len();
        let mut index = self.write_index_budgeted(observed)?;
        let prepared = index.prepare_scanner_batch(batch)?;
        let outcome =
            index.commit_prepared_with(prepared, true, Some(discovery), None, max_files, true)?;
        record_batch(BatchProvenance::Opened, observed, outcome.stats);
        Ok(outcome)
    }

    pub(crate) fn transition_discovery(
        &self,
        transition: DiscoveryTransition,
    ) -> crate::Result<ApplyOutcome> {
        self.apply_discovery(
            &Observation::new(Vec::new()),
            DiscoveryCommit { directory_complete: None, transition: Some(transition) },
        )
    }

    #[cfg(feature = "watch")]
    pub(crate) fn transition_observation(
        &self,
        transition: ObservationTransition,
    ) -> crate::Result<ApplyOutcome> {
        let prepared = prepare_observation(&Observation::default())?;
        let outcome = self.write_index_budgeted(0)?.commit_prepared_with(
            prepared,
            true,
            None,
            Some(transition),
            None,
            true,
        )?;
        record_batch(BatchProvenance::Opened, 0, outcome.stats);
        Ok(outcome)
    }

    /// Absolute filesystem root, copied without retaining the read lock.
    pub fn root_path(&self) -> crate::Result<PathBuf> {
        Ok(self.read_index()?.root_path().to_path_buf())
    }

    /// Semantic scan scope represented by the shared index.
    pub fn scope(&self) -> crate::Result<ScanScope> {
        Ok(self.read_index()?.scope())
    }

    /// Trust state for the whole index.
    pub fn freshness(&self) -> crate::Result<Freshness> {
        Ok(self.read_index()?.freshness())
    }

    /// Trust state for one subtree.
    pub fn freshness_at(&self, path: &Path) -> crate::Result<Freshness> {
        Ok(self.read_index()?.freshness_at(path))
    }

    /// Clock of the most recently committed delta.
    pub fn clock(&self) -> crate::Result<Clock> {
        Ok(self.read_index()?.clock())
    }

    /// Number of live entries, including the root.
    pub fn len(&self) -> crate::Result<u64> {
        Ok(self.read_index()?.len())
    }

    /// Whether the index contains only its root.
    pub fn is_empty(&self) -> crate::Result<bool> {
        Ok(self.read_index()?.is_empty())
    }

    /// Owned roll-up totals for the whole tree.
    pub fn total(&self) -> crate::Result<RollUp> {
        Ok(self.read_index()?.total())
    }

    /// Coherent opened-root state at the returned clock.
    pub(crate) fn state(&self) -> crate::Result<IndexState> {
        Ok(self.read_index()?.state())
    }

    #[allow(dead_code)] // Consumed by the opened-root coherent read checkpoint.
    pub(crate) fn issues(&self) -> crate::Result<Vec<Issue>> {
        Ok(self.read_index()?.issues().to_vec())
    }

    /// Whether a known directory has an authoritative in-scope child set.
    #[allow(dead_code)] // Consumed by the opened-root coherent read checkpoint.
    pub(crate) fn directory_complete(&self, path: &Path) -> crate::Result<Option<bool>> {
        Ok(self.read_index()?.directory_complete(path))
    }

    /// Owned roll-up state for a relative directory path.
    pub fn rollup(&self, path: &Path) -> crate::Result<Option<RollUp>> {
        Ok(self.read_index()?.rollup(path))
    }

    /// Owned metadata for a relative path.
    pub fn attrs(&self, path: &Path) -> crate::Result<Option<Attrs>> {
        Ok(self.read_index()?.attrs(path).copied())
    }

    /// Entry kind for a relative path.
    pub fn kind(&self, path: &Path) -> crate::Result<Option<EntryKind>> {
        Ok(self.read_index()?.kind(path))
    }

    /// Current visible state for a relative path.
    pub fn path_state(&self, path: &Path) -> crate::Result<PathState> {
        Ok(self.read_index()?.path_state(path))
    }

    /// Conditional baseline for a producer operating on a shared index.
    pub fn expectation(&self, path: &Path) -> crate::Result<PathExpectation> {
        Ok(self.read_index()?.expectation(path))
    }

    /// Owned exact commits after `clock`.
    pub fn since(&self, clock: Clock) -> crate::Result<Since> {
        Ok(self.read_index()?.since(clock))
    }

    /// Direct children captured coherently at one read boundary.
    ///
    /// On an index that did not observe control state each child's
    /// [`ChildSnapshot::ignored`] and [`ChildSnapshot::partitions`] are `None`, the way
    /// [`Index::is_ignored`] refuses; the names, metadata, and roll-ups still answer.
    pub fn children(&self, path: &Path) -> crate::Result<Option<Vec<ChildSnapshot>>> {
        let index = self.read_index()?;
        let Some(children) = index.children(path) else {
            return Ok(None);
        };
        let observed = index.observes_controls();
        Ok(Some(
            children
                .map(|(name, id)| {
                    let entry = index.entry(id);
                    ChildSnapshot {
                        id,
                        name: name.to_os_string(),
                        kind: entry.kind,
                        attrs: entry.attrs,
                        ignored: observed.then_some(entry.ignored),
                        rollup: entry
                            .kind
                            .is_dir()
                            .then(|| index.named_rollup(&entry.rollup().all)),
                        partitions: (observed && entry.kind.is_dir())
                            .then(|| index.named_partitions(entry.rollup())),
                    }
                })
                .collect(),
        ))
    }

    /// Capture one coherent owned index image, releasing the lock before callers do
    /// serialization, filesystem I/O, conversion, or other potentially blocking work.
    pub fn snapshot(&self) -> crate::Result<Index> {
        let mut snapshot = self.read_index()?.clone();
        snapshot.serving = None;
        Ok(snapshot)
    }

    pub(crate) fn child_states(
        &self,
        path: &Path,
    ) -> crate::Result<BTreeMap<OsString, PathExpectation>> {
        let index = self.read_index()?;
        Ok(collect_child_expectations(&index, path))
    }

    /// Child baselines for one opened-root listing, with whether the index does not yet
    /// hold that directory's child set as complete, read at one boundary.
    pub(crate) fn listing_baseline(
        &self,
        path: &Path,
    ) -> crate::Result<(BTreeMap<OsString, PathExpectation>, bool)> {
        let index = self.read_index()?;
        Ok((collect_child_expectations(&index, path), index.directory_complete(path) != Some(true)))
    }

    pub(crate) fn has_control(&self, path: &Path) -> crate::Result<bool> {
        Ok(self.read_index()?.control_table().contains(path))
    }

    pub(crate) fn take_pending_invalidations(
        &self,
    ) -> crate::Result<Vec<(PathBuf, InvalidateReason)>> {
        Ok(self.write_index()?.take_pending_invalidations())
    }

    pub(crate) fn restore_pending_invalidations(
        &self,
        invalidations: Vec<(PathBuf, InvalidateReason)>,
    ) -> crate::Result<()> {
        self.write_index()?.restore_pending_invalidations(invalidations);
        Ok(())
    }

    pub(crate) fn begin_reconcile(&self, path: &Path) -> crate::Result<(u64, Option<Commit>)> {
        self.write_index_budgeted(0)?.begin_reconcile(path)
    }

    pub(crate) fn begin_reconciles(
        &self,
        paths: &[PathBuf],
        announce: ReconcileAnnouncement,
    ) -> crate::Result<(Vec<u64>, Option<Commit>)> {
        self.write_index_budgeted(0)?.begin_reconciles(paths, announce)
    }

    pub(crate) fn finish_reconciles(
        &self,
        closes: &[ReconcileClose<'_>],
    ) -> crate::Result<ReconcileFinish> {
        self.write_index_budgeted(0)?.finish_reconciles(closes)
    }

    pub(crate) fn announce_reconcile(&self, started_at: u64) -> crate::Result<Option<Commit>> {
        self.write_index_budgeted(0)?.announce_reconcile(started_at)
    }

    pub(crate) fn finish_reconcile(
        &self,
        path: &Path,
        started_at: u64,
        complete: bool,
        listed_incomplete: &[PathBuf],
        failed_paths: &[PathBuf],
        errors: ReconcileErrors<'_>,
    ) -> crate::Result<ReconcileFinish> {
        self.write_index_budgeted(0)?.finish_reconcile(
            path,
            started_at,
            complete,
            listed_incomplete,
            failed_paths,
            errors,
        )
    }

    pub(crate) fn apply_reconcile(
        &self,
        started_at: u64,
        observation: &Observation,
    ) -> crate::Result<ApplyOutcome> {
        self.apply_reconcile_with(started_at, observation, None, BatchProvenance::Public)
    }

    pub(crate) fn apply_opened_reconcile(
        &self,
        started_at: u64,
        observation: &Observation,
        max_files: Option<u64>,
    ) -> crate::Result<ApplyOutcome> {
        self.apply_reconcile_with(started_at, observation, max_files, BatchProvenance::Opened)
    }

    fn apply_reconcile_with(
        &self,
        started_at: u64,
        observation: &Observation,
        max_files: Option<u64>,
        provenance: BatchProvenance,
    ) -> crate::Result<ApplyOutcome> {
        let prepared = prepare_observation(observation)?;
        let mut index = self.write_index_budgeted(observation.len())?;
        if index
            .active_reconciles
            .get(&started_at)
            .is_some_and(|active| active.refuses(observation, &index))
        {
            let stats = ApplyStats {
                stale: u64::try_from(observation.len()).unwrap_or(u64::MAX),
                ..ApplyStats::default()
            };
            record_batch(provenance, observation.len(), stats);
            return Ok(ApplyOutcome { stats, commit: None });
        }
        let outcome = index.commit_prepared_with(
            prepared,
            true,
            None,
            None,
            max_files,
            matches!(provenance, BatchProvenance::Opened),
        )?;
        record_batch(provenance, observation.len(), outcome.stats);
        Ok(outcome)
    }

    #[cfg(feature = "watch")]
    pub(crate) fn apply_if_clock(
        &self,
        clock: Clock,
        observation: &Observation,
    ) -> crate::Result<Option<ApplyOutcome>> {
        let prepared = prepare_observation(observation)?;
        let mut index = self.write_index_budgeted(observation.len())?;
        if index.clock() != clock {
            return Ok(None);
        }
        index.commit_prepared(prepared, true).map(Some)
    }

    #[cfg(feature = "watch")]
    pub(crate) fn apply_opened_if_clock(
        &self,
        clock: Clock,
        observation: &Observation,
        max_files: Option<u64>,
    ) -> crate::Result<Option<ApplyOutcome>> {
        let prepared = prepare_observation(observation)?;
        let mut index = self.write_index_budgeted(observation.len())?;
        if index.clock() != clock {
            return Ok(None);
        }
        index.commit_prepared_with(prepared, true, None, None, max_files, true).map(Some)
    }

    #[cfg(feature = "watch")]
    pub(crate) fn unknown_ancestry(
        &self,
        observation: &Observation,
    ) -> crate::Result<Vec<(PathBuf, PathBuf)>> {
        let prepared = prepare_observation(observation)?;
        let index = self.read_index()?;
        let accepted = index.accepted_operations(&prepared.ops);
        Ok(index.unknown_ancestry(&prepared.ops, &accepted))
    }

    #[cfg(feature = "watch")]
    pub(crate) fn watch_boundary(&self) -> crate::Result<(PathBuf, ScanScope, Clock)> {
        let index = self.read_index()?;
        Ok((index.root_path().to_path_buf(), index.scope(), index.clock()))
    }

    #[cfg(feature = "watch")]
    pub(crate) fn invalidate_root(&self, reason: InvalidateReason) -> crate::Result<ApplyOutcome> {
        self.apply(&Observation::new(vec![Op::InvalidateSubtree { path: PathBuf::new(), reason }]))
    }
}

/// Private parent-first builder for a cold index that is not yet externally visible.
///
/// Directory groups arrive while filesystem workers are still running. Applying each
/// group here overlaps structural construction with the walk without turning the cold
/// path back into public observations or manufacturing one full path per file.
pub(crate) struct DetachedIndexBuilder {
    index: Index,
    /// Each directory listed but not yet itself consumed, with the controls governing its
    /// parent's children: its own chain is that one plus its own control, if its listing
    /// brings one (H175).
    directory_ids: HashMap<PathBuf, (EntryId, Arc<crate::control::ControlChain>)>,
    /// Directories whose name one listing repeated. The walker lists each of them, and
    /// everything below it, once per observation.
    repeated_directories: Vec<PathBuf>,
    inserted: u64,
    /// The root's apparent and allocated bytes so far, which [`add_file_sizes`] refuses
    /// to carry past `u64::MAX` before any roll-up merges a file.
    total_bytes: u64,
    total_allocated: u64,
    /// What a folded index has kept and folded so far, when this builds one.
    tree: Option<TreeFold>,
}

/// A folded index in construction ([`DetachedIndexBuilder::folding`]).
///
/// Every regular file is counted in its directory's roll-ups as it arrives, and offered
/// to a bounded heap of the largest by the retention's size metric. A file the heap turns
/// away, or later displaces, is counted in its directory's folded tally instead. The heap
/// is final only when the walk is, so the files it holds become entries in
/// [`DetachedIndexBuilder::finish`].
struct TreeFold {
    retention: crate::execution::TreeRetention,
    /// The largest files offered so far, the smallest on top.
    largest: std::collections::BinaryHeap<std::cmp::Reverse<KeptFile>>,
    /// Each directory's folded files, by arena slot.
    folded: Vec<FoldedFiles>,
}

/// A file a folded index keeps while it stays among the largest, ordered by its size in
/// the retention's metric alone. Which of several equal files is kept cannot change an
/// answer: the smallest kept is never shown ([`crate::query::ShareThreshold`]'s bound).
struct KeptFile {
    value: u64,
    parent: EntryId,
    name: OsString,
    attrs: Attrs,
    ignored: bool,
}

impl PartialEq for KeptFile {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl Eq for KeptFile {}

impl PartialOrd for KeptFile {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for KeptFile {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl TreeFold {
    /// Count one file of `parent` that is not kept.
    fn fold(folded: &mut Vec<FoldedFiles>, parent: EntryId, attrs: &Attrs, ignored: bool) {
        let slot = parent.idx();
        if folded.len() <= slot {
            folded.resize(slot + 1, FoldedFiles::default());
        }
        folded[slot].add(attrs, ignored);
    }

    /// Offer one file of `parent` for keeping. Its name is taken from the listing only
    /// if it is kept, so a file folded at once leaves its name for the walker that
    /// allocated it to free (H159).
    fn offer(&mut self, parent: EntryId, name: &mut OsString, attrs: Attrs, ignored: bool) {
        let value = self.retention.size.of(&attrs);
        let capacity = usize::try_from(self.retention.largest_files).unwrap_or(usize::MAX);
        if self.largest.len() < capacity {
            let name = std::mem::take(name);
            self.largest.push(std::cmp::Reverse(KeptFile { value, parent, name, attrs, ignored }));
            return;
        }
        match self.largest.peek_mut() {
            Some(mut smallest) if value > smallest.0.value => {
                let name = std::mem::take(name);
                let displaced = std::mem::replace(
                    &mut smallest.0,
                    KeptFile { value, parent, name, attrs, ignored },
                );
                drop(smallest);
                Self::fold(&mut self.folded, displaced.parent, &displaced.attrs, displaced.ignored);
            }
            _ => Self::fold(&mut self.folded, parent, &attrs, ignored),
        }
    }
}

impl DetachedIndexBuilder {
    pub(crate) fn new(
        root_path: impl Into<PathBuf>,
        scope: ScanScope,
        types: std::sync::Arc<crate::classify::TypeRegistry>,
    ) -> Self {
        let mut index = Index::new_with_scope_and_types(root_path, scope, types);
        index.entry_mut(EntryId::ROOT).directory_mut().children =
            DirectoryChildren::Sorted(Vec::new());
        Self {
            index,
            directory_ids: HashMap::from([(PathBuf::new(), (EntryId::ROOT, Arc::default()))]),
            repeated_directories: Vec::new(),
            inserted: 0,
            total_bytes: 0,
            total_allocated: 0,
            tree: None,
        }
    }

    /// Refuse control sources past either of `limits` while building.
    pub(crate) fn with_control_limits(mut self, limits: crate::control::ControlLimits) -> Self {
        self.index.set_control_limits(limits);
        self
    }

    /// Record `device` as the one the walk read its root on ([`Index::root_device`]).
    pub(crate) fn with_root_device(mut self, device: u64) -> Self {
        self.index.record_root_device(device);
        self
    }

    /// Build a folded index ([`crate::execution::RetainedState::Tree`]): every directory,
    /// symlink, and other entry, but only the largest regular files `retention` names,
    /// and no extension tallies, which no tree reads (H176).
    pub(crate) fn folding(mut self, retention: crate::execution::TreeRetention) -> Self {
        self.tree = Some(TreeFold {
            retention,
            largest: std::collections::BinaryHeap::new(),
            folded: Vec::new(),
        });
        self
    }

    /// Consume one listing after its parent listing has already been consumed.
    ///
    /// An enumerator can repeat a name while its directory is modified, which the
    /// streaming reducer absorbs as a re-upsert. Here a listing keeps the last observation
    /// of each name. A directory observed twice is also listed twice, and so is everything
    /// below it: the first listing to arrive for each such directory builds it, and a
    /// repeat is accepted without being applied again. A filesystem race must not fail
    /// the scan.
    ///
    /// The listing is drained, not consumed: an applied listing is left with its path
    /// and an empty child buffer, so the caller can hand both back to the worker that
    /// allocated them (H159). A listing that is not applied keeps its children, and one a
    /// folded index applied keeps the names of the files it folded, for that worker to
    /// free as well.
    ///
    /// A file that would carry the tree's apparent or allocated bytes past `u64::MAX` is
    /// refused with [`crate::Error::UnrepresentableTotal`], and the build with it, as the
    /// apply lane refuses the batch that holds it ([`add_file_sizes`]).
    pub(crate) fn push_directory(
        &mut self,
        directory: &mut crate::scan::DetachedDirectory,
    ) -> crate::Result<()> {
        let crate::scan::DetachedDirectory { path, children, control } = directory;
        // No descendant can become claimable until its parent's listing has been sent,
        // so the first listing of a directory finds its lookup entry. Retire the entry
        // now instead of retaining every walked directory path until the end of the scan.
        let Some((parent, above)) = self.directory_ids.remove(path.as_path()) else {
            if self.repeated_directories.iter().any(|repeated| path.starts_with(repeated)) {
                return Ok(());
            }
            return Err(crate::Error::UnknownAncestry {
                path: path.clone(),
                reconcile_from: PathBuf::new(),
            });
        };

        // The worker publishes this listing before descendants become claimable. Apply
        // its complete fixed-control state before classifying any sibling, and every
        // later child listing will therefore inherit all governing controls without a
        // post-build subtree reclassification pass.
        let listed_control = control.is_some();
        if let Some(control) = control.take() {
            debug_assert!(
                matches!(&control, Op::ControlUpsert { path: control_path, .. }
                    | Op::ControlRemove { path: control_path }
                    if control_path.parent() == Some(path.as_path())),
                "a listing carries only its own directory's control"
            );
            match control {
                Op::ControlUpsert { path, source } => {
                    self.index.controls.make_mut().upsert(&path, source)?;
                }
                Op::ControlRemove { path } => {
                    self.index.controls.make_mut().remove(&path)?;
                }
                _ => unreachable!("detached directory retains only fixed-control operations"),
            }
            self.inserted = self.inserted.saturating_add(1);
        }

        // Allocate in name order, the order the directory retains its children in, keeping
        // the last observation of a repeated name. The sort is unstable so that it needs
        // no scratch allocation; the enumeration position is what keeps "last" exact.
        children.sort_unstable_by(|left, right| {
            left.name.cmp(&right.name).then(left.position.cmp(&right.position))
        });
        let repeated_directories = &mut self.repeated_directories;
        children.dedup_by(|later, kept| {
            if later.name != kept.name {
                return false;
            }
            if later.kind.is_dir() || kept.kind.is_dir() {
                let repeated = path.join(&kept.name);
                if repeated_directories.last() != Some(&repeated) {
                    repeated_directories.push(repeated);
                }
            }
            std::mem::swap(later, kept);
            true
        });

        let parent_ignored = self.index.entry(parent).ignored;
        // Every child shares this directory's governing controls, so they are resolved
        // once here rather than looked up per child (H163), and the directory's path is
        // split once for all of them rather than again for each child (H171). Nor are
        // they resolved from the table: they are the parent's, plus this directory's own
        // control when its listing brought one, the only control that can have changed
        // since the parent's listing (H175). Every other listing shares its parent's.
        let chain =
            if listed_control { self.index.controls.chain_below(&above, path) } else { above };
        debug_assert!(
            chain.same_as(&self.index.controls.chain_for(path)),
            "a derived control chain is the one the table resolves for {}",
            path.display()
        );
        let classifying = !parent_ignored && !chain.is_empty();
        let entries = match self.tree {
            None => children.len(),
            // Files are kept, if at all, only once the walk is over.
            Some(_) => children.iter().filter(|child| child.kind != EntryKind::File).count(),
        };
        self.index.reserve_detached_children(parent, entries);
        let path: &Path = path;
        let mut classify_children = |directory: &[&[u8]]| -> crate::Result<()> {
            for child in children.iter_mut() {
                let &mut crate::scan::DetachedChild { ref mut name, kind, attrs, .. } = child;
                crate::counters::bump(|counts| counts.upserts += 1);
                if kind == EntryKind::File {
                    add_file_sizes(
                        &mut self.total_bytes,
                        &mut self.total_allocated,
                        &attrs,
                        || path.join(&*name),
                    )?;
                }
                let ext_id = (kind == EntryKind::File && self.tree.is_none()).then(|| {
                    crate::classify::ext_bucket_with(name, |bucket| self.index.intern_ext(bucket))
                });
                let ignored = if classifying {
                    chain.is_ignored_within(directory, name.as_encoded_bytes(), kind.is_dir())
                } else {
                    parent_ignored
                };
                if let (EntryKind::File, Some(tree)) = (kind, &mut self.tree) {
                    // Counted in its directory whether or not it is kept, as the file it is.
                    crate::counters::bump(|counts| counts.rollup_merges += 1);
                    self.index.entry_mut(parent).rollup_mut().add_file_direct(&attrs, ignored);
                    tree.offer(parent, name, attrs, ignored);
                    self.inserted = self.inserted.saturating_add(1);
                    continue;
                }
                let name = std::mem::take(name);
                let child_path = kind.is_dir().then(|| path.join(&name));
                // Listed in full unless the walk reports otherwise, which only a failure
                // does (`Index::set_initial_detached_scan_freshness`).
                let child_id = self.index.alloc(Entry::new_detached(
                    NewEntry {
                        parent: Some(parent),
                        name,
                        ext_id,
                        ignored,
                        source: Source::Scanned,
                        kind,
                        attrs,
                    },
                    true,
                ));
                self.index.push_detached_child(parent, child_id);
                // Fold the child's own direct contribution while filesystem work is still
                // in flight, without allocating a temporary `InternedPartitionRollUp`.
                // Files are now complete; directories will add only their descendant
                // roll-up in the short bottom-up finish pass.
                crate::counters::bump(|counts| counts.rollup_merges += 1);
                let parent_rollup = self.index.entry_mut(parent).rollup_mut();
                match kind {
                    EntryKind::File => parent_rollup.add_file_entry(&attrs, ext_id, ignored),
                    EntryKind::Dir => parent_rollup.add_dir_own(&attrs, ignored, true),
                    EntryKind::Symlink | EntryKind::Other => {
                        parent_rollup.add_nonfile_own(kind, &attrs, ignored);
                    }
                }
                if let Some(child_path) = child_path {
                    self.directory_ids.insert(child_path, (child_id, Arc::clone(&chain)));
                }
                self.inserted = self.inserted.saturating_add(1);
            }
            Ok(())
        };
        if classifying {
            crate::control::with_directory_components(path, classify_children)?;
        } else {
            classify_children(&[])?;
        }
        // Every name an entry kept has been taken. Only a folded index leaves any behind.
        if self.tree.is_none() {
            children.clear();
        }
        Ok(())
    }

    /// Allocate the files a folded index kept, now that the walk is over and the heap of
    /// the largest is final, and hand the index what it folded.
    ///
    /// Each kept file was already counted in its directory's roll-ups when it arrived, so
    /// this only makes it an entry: it joins its directory's children, and the directories
    /// that gained one are put back in name order, the order a listing allocates in.
    fn keep_largest_files(&mut self, tree: TreeFold) {
        let TreeFold { largest, folded, .. } = tree;
        let mut gained = Vec::with_capacity(largest.len());
        for std::cmp::Reverse(file) in largest {
            let KeptFile { parent, name, attrs, ignored, .. } = file;
            let id = self.index.alloc(Entry::new_detached(
                NewEntry {
                    parent: Some(parent),
                    name,
                    ext_id: None,
                    ignored,
                    source: Source::Scanned,
                    kind: EntryKind::File,
                    attrs,
                },
                true,
            ));
            self.index.push_detached_child(parent, id);
            gained.push(parent.idx());
        }
        gained.sort_unstable();
        gained.dedup();
        for slot in gained {
            let parent = EntryId::at(slot, 0);
            self.index.sort_detached_children(parent);
        }
        self.index.folded = Some(Arc::new(folded));
    }

    /// Complete the private baseline after every directory listing has arrived.
    pub(crate) fn finish(mut self) -> Index {
        if let Some(tree) = self.tree.take() {
            self.keep_largest_files(tree);
        }
        // Parents are allocated before descendants, so reverse arena order is a valid
        // bottom-up traversal. Direct contributions were merged during the pipelined
        // build; only completed directory descendants remain to propagate here.
        for slot in (1..self.index.arena.len()).rev() {
            let id = EntryId::at(slot, 0);
            if !self.index.entry(id).kind.is_dir() {
                continue;
            }
            let parent = self.index.entry(id).parent.expect("every non-root entry has a parent");
            // The directory's own count was merged when its parent listing arrived.
            crate::counters::bump(|counts| counts.rollup_merges += 1);
            self.index.merge_detached_descendants(parent, id);
        }

        crate::counters::bump(|counts| {
            counts.baseline_batches = counts.baseline_batches.saturating_add(1);
            counts.baseline_accepted_ops =
                counts.baseline_accepted_ops.saturating_add(self.inserted);
        });
        self.index.establish_baseline();
        self.index.fit_storage();
        self.index
    }
}

impl Index {
    /// Create an empty index rooted at `root_path`, under [`ScanScope::default`].
    ///
    /// That is the scope of [`ScanConfig::default`](crate::ScanConfig), which observes
    /// control state, so this index answers [`Self::is_ignored`], [`Self::controls`], and
    /// the partition accessors ([`Self::partition_total`], [`Self::partition_rollup`], and
    /// [`Self::partition_rollup_summary`]), and it accepts control input. Build any other
    /// scope, including one that turns control observation off, with
    /// [`Self::new_with_scope`].
    pub fn new(root_path: impl Into<PathBuf>) -> Self {
        Self::new_with_scope(root_path, ScanScope::default())
    }

    /// Create an empty index with an explicit semantic scan scope.
    ///
    /// Its control table applies the default
    /// [`ControlLimits`](crate::control::ControlLimits), whatever limits the scope was
    /// taken under, so a snapshot of it saves only when those agree. Build an index for any
    /// other limits with [`Self::new_with_config`].
    pub fn new_with_scope(root_path: impl Into<PathBuf>, scope: ScanScope) -> Self {
        Self::new_with_scope_and_types(
            root_path,
            scope,
            crate::classify::TypeRegistry::compiled_shared(),
        )
    }

    /// Create an empty index with the scope, file-type rules, and control limits of
    /// `config`, as the scans behind [`crate::open`] and [`crate::OpenedIndex`] do.
    ///
    /// The scope and the control table come from one configuration, so the table enforces
    /// exactly the limits the scope's ignore-rules identity claims.
    pub fn new_with_config(root_path: impl Into<PathBuf>, config: &crate::ScanConfig) -> Self {
        let mut index =
            Self::new_with_scope_and_types(root_path, config.scope(), config.types_shared());
        index.set_control_limits(config.control_limits);
        index
    }

    /// Create an index whose registry is part of its validated semantic scope.
    pub(crate) fn new_with_scope_and_types(
        root_path: impl Into<PathBuf>,
        scope: ScanScope,
        types: std::sync::Arc<crate::classify::TypeRegistry>,
    ) -> Self {
        Self::new_with_scope_types_and_journal_capacity_bytes(
            root_path,
            scope,
            types,
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        )
    }

    pub(crate) fn new_with_scope_types_and_journal_capacity_bytes(
        root_path: impl Into<PathBuf>,
        scope: ScanScope,
        types: std::sync::Arc<crate::classify::TypeRegistry>,
        journal_capacity_bytes: usize,
    ) -> Self {
        assert_eq!(
            scope.type_rules_fingerprint,
            types.fingerprint(),
            "an index's registry must match its semantic scope"
        );
        Self::new_with_journal_capacity_bytes(
            root_path,
            scope,
            journal_capacity_bytes,
            types,
            None,
            None,
        )
    }

    /// Create the retained index behind an opened root, including its serving orders and
    /// shared copy-on-write chunked arena.
    #[cfg(test)]
    pub(crate) fn new_opened_with_scope_types_and_journal_capacity_bytes(
        root_path: impl Into<PathBuf>,
        scope: ScanScope,
        types: std::sync::Arc<crate::classify::TypeRegistry>,
        journal_capacity_bytes: usize,
    ) -> Self {
        Self::new_opened_with_scope_types_journal_and_pin_policy(
            root_path,
            scope,
            types,
            journal_capacity_bytes,
            PinPolicy::default(),
        )
    }

    pub(crate) fn new_opened_with_scope_types_journal_and_pin_policy(
        root_path: impl Into<PathBuf>,
        scope: ScanScope,
        types: std::sync::Arc<crate::classify::TypeRegistry>,
        journal_capacity_bytes: usize,
        pin_policy: PinPolicy,
    ) -> Self {
        assert_eq!(
            scope.type_rules_fingerprint,
            types.fingerprint(),
            "an index's registry must match its semantic scope"
        );
        let serving = ServingIndexes::default();
        let coordinator = PinCoordinator::new(pin_policy);
        Self::new_with_journal_capacity_bytes(
            root_path,
            scope,
            journal_capacity_bytes,
            types,
            Some(Box::new(serving)),
            Some(coordinator),
        )
    }

    fn new_with_journal_capacity_bytes(
        root_path: impl Into<PathBuf>,
        scope: ScanScope,
        journal_capacity_bytes: usize,
        types: std::sync::Arc<crate::classify::TypeRegistry>,
        serving: Option<Box<ServingIndexes>>,
        pin_coordinator: Option<Arc<PinCoordinator>>,
    ) -> Self {
        let root = Entry::new(
            NewEntry {
                parent: None,
                name: OsString::new(),
                ext_id: None,
                ignored: false,
                source: Source::Scanned,
                kind: EntryKind::Dir,
                attrs: Attrs::default(),
            },
            true,
        );
        let constructed_at_ns = Self::now_unix_nanos();
        let mut arena = match &pin_coordinator {
            Some(coordinator) => Arena::new_shared(Some(Arc::clone(coordinator))),
            None => Arena::new_owned(),
        };
        arena.push(Slot::Occupied(root));
        Self {
            root_path: root_path.into(),
            scope,
            arena,
            free_head: None,
            revision_epoch: 0,
            live: 1,
            clock: Clock::ZERO,
            journal: VecDeque::new(),
            journal_cost: 0,
            journal_capacity_bytes,
            journal_floor: Clock::ZERO,
            pending_invalidations: Vec::new(),
            stale_maxima: BTreeSet::new(),
            freshness_epoch: 0,
            freshness_marks: TrackedCow::new(BTreeMap::new(), pin_coordinator.clone()),
            unobserved: TrackedCow::new(BTreeSet::new(), pin_coordinator.clone()),
            state: IndexState::default(),
            issues: TrackedCow::new(Vec::new(), pin_coordinator.clone()),
            issue_epochs: Vec::new(),
            omitted_issue_epochs: BTreeMap::new(),
            serving,
            applying_source: Source::Scanned,
            scanned_at_ns: constructed_at_ns,
            captured_at_ns: 0,
            writing_pass_started_at_ns: constructed_at_ns,
            persistence_owed: true,
            active_root_reconciles: BTreeMap::new(),
            active_reconciles: BTreeMap::new(),
            verified: TrackedCow::new(Vec::new(), pin_coordinator.clone()),
            ext_names: TrackedCow::new(Vec::new(), pin_coordinator.clone()),
            ext_ids: BTreeMap::new(),
            ext_refcounts: Vec::new(),
            free_ext_ids: Vec::new(),
            content: None,
            types,
            controls: TrackedCow::new(
                crate::control::ControlTable::default(),
                pin_coordinator.clone(),
            ),
            unreadable_control_paths: TrackedCow::new(BTreeSet::new(), pin_coordinator),
            folded: None,
        }
    }

    /// Shared read-only query view over this index.
    pub(crate) fn view(&self) -> IndexView<'_> {
        IndexView {
            root_path: &self.root_path,
            scope: self.scope,
            arena: &self.arena,
            live: self.live,
            writing_pass_started_at_ns: self.writing_pass_started_at_ns,
            ext_names: &self.ext_names,
            content: self.content.as_deref(),
            types: &self.types,
            controls: &self.controls,
            unreadable_control_paths: &self.unreadable_control_paths,
            state: self.state,
            issues: &self.issues,
            folded: self.folded.as_deref().map(Vec::as_slice),
        }
    }

    /// Pin one coherent read-only version of this index by exhaustive destructuring.
    ///
    /// Excludes serving orders (`serving`), commit history (`journal`), and mutation-only
    /// tables by construction. On an opened root (`Arena::Shared`), costs only
    /// `O(len / CHUNK_SIZE)` atomic reference-count bumps.
    pub(crate) fn pin_with_lease(&self, lease: Option<PinLease>) -> PinnedIndex {
        let Self {
            root_path,
            scope,
            arena,
            free_head: _,
            live,
            revision_epoch: _,
            clock,
            journal: _,
            journal_cost: _,
            journal_capacity_bytes: _,
            journal_floor: _,
            pending_invalidations: _,
            stale_maxima: _,
            applying_source: _,
            scanned_at_ns,
            captured_at_ns,
            writing_pass_started_at_ns,
            persistence_owed: _,
            active_root_reconciles: _,
            active_reconciles: _,
            verified,
            ext_names,
            ext_ids: _,
            ext_refcounts: _,
            free_ext_ids: _,
            content,
            types,
            controls,
            unreadable_control_paths,
            freshness_epoch: _,
            freshness_marks,
            unobserved,
            state,
            issues,
            issue_epochs: _,
            omitted_issue_epochs: _,
            serving: _,
            folded,
        } = self;
        PinnedIndex {
            root_path: root_path.clone(),
            scope: *scope,
            arena: arena.pin(),
            live: *live,
            clock: *clock,
            scanned_at_ns: *scanned_at_ns,
            captured_at_ns: *captured_at_ns,
            writing_pass_started_at_ns: *writing_pass_started_at_ns,
            verified: verified.pin(),
            ext_names: ext_names.pin(),
            content: content.as_ref().map(Arc::clone),
            types: Arc::clone(types),
            controls: controls.pin(),
            unreadable_control_paths: unreadable_control_paths.pin(),
            freshness_marks: freshness_marks.pin(),
            unobserved: unobserved.pin(),
            state: *state,
            issues: issues.pin(),
            folded: folded.as_ref().map(Arc::clone),
            _lease: lease,
        }
    }

    #[cfg(test)]
    pub(crate) fn pin(&self) -> PinnedIndex {
        self.pin_with_lease(None)
    }

    #[cfg(test)]
    pub(crate) const fn uses_shared_arena(&self) -> bool {
        self.arena.is_shared()
    }

    /// The file-type rules this index classifies against.
    pub fn types(&self) -> &crate::classify::TypeRegistry {
        self.types.as_ref()
    }

    /// Exact fixed control state retained by this detached index.
    ///
    /// # Errors
    ///
    /// [`crate::Error::ControlStateNotObserved`] when the index was built without
    /// observing control state ([`ScanScope::observes_controls`]). Its table is empty
    /// because nothing was read, and returning it would claim the tree has no control
    /// files.
    pub fn controls(&self) -> crate::Result<&crate::control::ControlTable> {
        self.require_observed_controls()?;
        Ok(&self.controls)
    }

    /// Whether this index observed `.gitignore` control state, and so can answer
    /// [`Self::is_ignored`] and [`Self::controls`].
    pub const fn observes_controls(&self) -> bool {
        self.scope.observes_controls()
    }

    /// Whether this index observed `.gitignore` control state, and under which limits.
    pub fn control_identity(&self) -> crate::ControlTierIdentity {
        if self.observes_controls() {
            crate::ControlTierIdentity::Observed { limits: self.controls.limits() }
        } else {
            crate::ControlTierIdentity::NotObserved
        }
    }

    /// The identity of every tier a snapshot of this index holds.
    pub fn snapshot_identity(&self) -> crate::SnapshotIdentity {
        crate::SnapshotIdentity {
            entries: crate::EntryTierIdentity::of_scope(self.scope),
            controls: self.control_identity(),
        }
    }

    fn require_observed_controls(&self) -> crate::Result<()> {
        if self.observes_controls() { Ok(()) } else { Err(crate::Error::ControlStateNotObserved) }
    }

    /// Whether a batch carries control input this index must refuse because its scope
    /// observes no control state.
    ///
    /// Accepted, such input installed a table and reclassified entries under a scope that
    /// says no rule was read: `is_ignored` refused over classification the index held, and
    /// a snapshot saved from it loaded into an open that turned observation off as an exact
    /// scope match (`fdu-agb6`). Every operation counts, accepted or stale, so the refusal
    /// does not depend on the index's state.
    fn carries_unobserved_control_input(&self, ops: &[ObservationOp]) -> bool {
        !self.observes_controls()
            && ops.iter().any(|observed| {
                matches!(observed.op, Op::ControlUpsert { .. } | Op::ControlRemove { .. })
            })
    }

    /// The retained control table whatever the scope: empty when nothing was observed.
    ///
    /// For the engine's own maintenance, which compares what it retains against what it
    /// reads and so needs no claim about coverage.
    pub(crate) fn control_table(&self) -> &crate::control::ControlTable {
        &self.controls
    }

    /// Whether this index's ignore classification applies every control file in scope.
    ///
    /// [`crate::control::ControlCoverage::NotObserved`] when the index read no control
    /// file. Otherwise the limits, the applied and refused counts, and the first refused
    /// files. Sizes and counts are exact either way; only the ignored and unignored split
    /// below a refused file is not.
    pub fn control_coverage(&self) -> crate::control::ControlCoverage {
        if self.observes_controls() {
            crate::control::ControlCoverage::Observed(self.controls.observation())
        } else {
            crate::control::ControlCoverage::NotObserved
        }
    }

    /// Refuse control sources past either of `limits`, as the scan configuration that
    /// builds this index asks. Set once, before any control input arrives: a table's
    /// refusals are only meaningful under the limits that made them.
    pub(crate) fn set_control_limits(&mut self, limits: crate::control::ControlLimits) {
        debug_assert!(self.controls.is_vacant(), "the control limits are set before any control");
        self.controls.replace(crate::control::ControlTable::with_limits(limits));
    }

    /// Refuse `limits` unless they are the ones this index's scope was taken under.
    ///
    /// A scope that observes control state names its limits in its ignore-rules identity,
    /// and an index's scope and its table must never disagree: a table refusing under other
    /// limits would be served, and saved, as if it applied the scope's. A scope that
    /// observes nothing retains no table, so its limits decide nothing.
    ///
    /// The guard is for [`crate::snapshot::save`], whose index may have been built with a
    /// scope and a table set apart (as [`Self::new_with_scope`] does), and for callers of
    /// [`Self::install_controls`] other than the loader. On the load path it cannot fail,
    /// because the loader builds the scope and the table from the same header limits.
    pub(crate) fn require_control_limits_in_scope(
        &self,
        limits: crate::control::ControlLimits,
    ) -> crate::Result<()> {
        if self.scope.observes_controls()
            && (crate::ControlTierIdentity::Observed { limits }).ignore_rules_fingerprint()
                != self.scope.ignore_rules_fingerprint
        {
            return Err(crate::Error::ControlLimitsOutsideScope { limits });
        }
        Ok(())
    }

    /// Install a complete control table while restoring a detached snapshot.
    pub(crate) fn install_controls(
        &mut self,
        controls: crate::control::ControlTable,
    ) -> crate::Result<()> {
        self.require_control_limits_in_scope(controls.limits())?;
        // Every source a table retains was admitted under its own budget, and the charge
        // does not depend on admission order, so a larger total was not written by one.
        if controls.limits().budget.is_some_and(|budget| controls.retained_cost() > budget) {
            return Err(crate::Error::Snapshot(
                "a snapshot's control table exceeds its own control budget".into(),
            ));
        }
        // A scope that observed no control state retains no table and refuses nothing; a
        // snapshot carrying either under such a scope was not written by a scan that
        // honoured it.
        if !controls.is_vacant() {
            self.require_observed_controls()?;
        }
        // Every entry's ignored bit agrees with the table it replaces, so when neither table
        // governs anything no bit can move. Walking the tree to confirm it allocated a path
        // per entry on every snapshot load, including the common load with no controls.
        let unchanged = controls.is_empty() && self.controls.is_empty();
        self.controls.replace(controls);
        if unchanged {
            return Ok(());
        }
        let mut stats = ApplyStats::default();
        let mut effects = NoConsequences;
        self.reclassify_controlled_subtrees(&[PathBuf::new()], &mut stats, &mut effects);
        Ok(())
    }

    /// Share the registry with background analysis workers.
    pub(crate) fn types_shared(&self) -> std::sync::Arc<crate::classify::TypeRegistry> {
        std::sync::Arc::clone(&self.types)
    }

    /// Classify one relative path under this index's rules, without opening the file.
    pub fn classify(&self, relative_path: &Path) -> crate::classify::Classification {
        crate::classify::classify_with(&self.types, relative_path, None)
    }

    #[cfg(test)]
    fn with_journal_capacity_bytes(
        root_path: impl Into<PathBuf>,
        journal_capacity_bytes: usize,
    ) -> Self {
        Self::new_with_journal_capacity_bytes(
            root_path,
            ScanScope::default(),
            journal_capacity_bytes,
            crate::classify::TypeRegistry::compiled_shared(),
            None,
            None,
        )
    }

    /// The absolute path this index is rooted at.
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// The device the walk that built this index read its root on, or `None` where none was
    /// recorded: an index built from observations by hand, and not by a walk.
    ///
    /// Every walk records it as its root entry's attributes (`Index::root_attrs`), from the
    /// descriptor it lists the root through (`scan::root_device`), and a snapshot keeps it,
    /// so a report read later keys the root's filesystem by the number the walk counted it
    /// on, however the host has numbered it since (review H2 on #209).
    pub fn root_device(&self) -> Option<u64> {
        self.try_entry(EntryId::ROOT).map(|root| root.attrs.dev).filter(|device| *device != 0)
    }

    /// The attributes a walk records for its root: the device it is on, and nothing else.
    ///
    /// The root's own times count toward no row, and are never read ([`Self::root_device`]
    /// is what a report needs), so recording them would make every walk's root entry
    /// differ from the last one's for a child created or removed, with nothing to show.
    pub(crate) fn root_attrs(device: u64) -> Attrs {
        Attrs { dev: device, ..Attrs::default() }
    }

    /// Record `device` as the one a walk read the root on, in an index under construction,
    /// which no reader holds yet and no commit has published: a detached builder's, or an
    /// opened root's before its discovery starts. Every later change of it is an
    /// observation of the root, committed as any other.
    pub(crate) fn record_root_device(&mut self, device: u64) {
        self.entry_mut(EntryId::ROOT).attrs = Self::root_attrs(device);
    }

    /// Semantic scope represented by this index and any snapshot written from it.
    pub const fn scope(&self) -> ScanScope {
        self.scope
    }

    /// Trust state for the whole index.
    pub fn freshness(&self) -> Freshness {
        self.freshness_at(Path::new(""))
    }

    /// The freshness the coherent [`IndexState`] publishes for the root.
    ///
    /// Subtree marks decide it, with one exception: while the observation handoff owns the
    /// root -- the `Reconciling` phase -- the root does not become `Fresh` until `Watching`
    /// says the handoff verified it. The handoff's own full pass clears the root's mark
    /// before the hints captured behind it are drained, and `Fresh` beside `Reconciling`
    /// promised a verified root the handoff had not delivered yet. Stale and partial marks
    /// still show through, since they say something the handoff has not yet disproved.
    fn published_freshness(&self) -> Freshness {
        let derived = self.freshness();
        if self.state.phase == LifecyclePhase::Reconciling && derived == Freshness::Fresh {
            Freshness::Reconciling
        } else {
            derived
        }
    }

    /// Coherent state at the current clock.
    pub(crate) const fn state(&self) -> IndexState {
        self.state
    }

    #[allow(dead_code)] // Consumed through `IndexHandle` by the next vertical slice.
    pub(crate) fn issues(&self) -> &[Issue] {
        &self.issues
    }

    /// Whether the complete in-scope child set of a known directory is authoritative.
    #[allow(dead_code)] // Consumed through `IndexHandle` by the next vertical slice.
    pub(crate) fn directory_complete(&self, path: &Path) -> Option<bool> {
        let id = self.lookup(path)?;
        let entry = self.entry(id);
        (entry.kind == EntryKind::Dir).then(|| entry.directory().children_complete)
    }

    /// Trust state for one subtree, including any stale descendant it contains.
    ///
    /// A scope the observer cannot watch is `Stale` at least, whatever its marks say.
    pub fn freshness_at(&self, path: &Path) -> Freshness {
        let unobserved = self
            .unobserved
            .iter()
            .any(|scope| path.starts_with(scope) || scope.starts_with(path))
            .then_some(Freshness::Stale);
        self.freshness_marks
            .iter()
            .filter(|(marked, _)| path.starts_with(marked) || marked.starts_with(path))
            .map(|(_, mark)| mark.state)
            .chain(unobserved)
            .max_by_key(|state| state.rank())
            .unwrap_or(Freshness::Fresh)
    }

    /// The clock of the most recently applied commit.
    pub fn clock(&self) -> Clock {
        self.clock
    }

    /// Number of live entries, including the root.
    pub fn len(&self) -> u64 {
        self.live
    }

    /// True when the index holds nothing but its root.
    pub fn is_empty(&self) -> bool {
        self.live <= 1
    }

    /// Arena slots, live and free: the length of a dense per-entry table indexed by
    /// [`EntryId::slot`].
    #[cfg(test)]
    pub(crate) fn slots(&self) -> usize {
        self.arena.len()
    }

    /// Owned, self-describing roll-up state for the whole tree.
    pub fn total(&self) -> RollUp {
        self.named_rollup(&self.entry(EntryId::ROOT).rollup().all)
    }

    /// Both fixed aggregate partitions for the complete tree.
    ///
    /// # Errors
    ///
    /// [`crate::Error::ControlStateNotObserved`] when the index did not observe control
    /// state: its unignored partition equals `all` only because no rule was read.
    /// [`Self::total`] answers the `all` partition for any index.
    pub fn partition_total(&self) -> crate::Result<PartitionRollUp> {
        self.require_observed_controls()?;
        Ok(self.named_partitions(self.entry(EntryId::ROOT).rollup()))
    }

    /// Map-free whole-tree totals for in-crate reporting paths.
    pub(crate) fn total_scalars(&self) -> RollUpScalars {
        RollUpScalars::from(&self.entry(EntryId::ROOT).rollup().all)
    }

    /// Arbitrate a producer observation and commit its effective mutations.
    ///
    /// Conditional operations are accepted only while their baseline still matches.
    /// No-ops and stale operations do not advance the clock or enter the journal.
    ///
    /// A control operation on an index that does not observe control state
    /// ([`Self::observes_controls`]) fails the whole batch with
    /// [`crate::Error::ControlStateNotObserved`], whatever its baseline.
    pub fn apply(&mut self, observation: &Observation) -> crate::Result<ApplyOutcome> {
        let prepared = prepare_observation(observation)?;
        let outcome = self.commit_prepared(prepared, true)?;
        record_batch(BatchProvenance::Public, observation.len(), outcome.stats);
        Ok(outcome)
    }

    /// Arbitrate and atomically apply normalized producer input.
    fn commit_prepared(
        &mut self,
        prepared: PreparedObservation,
        journal: bool,
    ) -> crate::Result<ApplyOutcome> {
        self.commit_prepared_with(prepared, journal, None, None, None, false)
    }

    fn commit_prepared_with(
        &mut self,
        prepared: PreparedObservation,
        journal: bool,
        discovery: Option<DiscoveryCommit>,
        observation: Option<ObservationTransition>,
        max_files: Option<u64>,
        track_file_progress: bool,
    ) -> crate::Result<ApplyOutcome> {
        debug_assert!(!self.is_folded(), "a folded index answers one report and is never mutated");
        if prepared.ops.is_empty()
            && discovery.as_ref().is_none_or(|discovery| {
                discovery.directory_complete.is_none() && discovery.transition.is_none()
            })
            && observation.is_none()
        {
            return Ok(ApplyOutcome::default());
        }

        // A stopped or failed root is terminal for discovery. A listing that lands after
        // the stop -- a refresh can trip the shared budget while discovery is mid-walk --
        // may neither expand the retained set nor carry a transition that reopens the
        // phase: `Finish` would declare the root `Ready`, and an inaccessible boundary
        // would relabel why its coverage is partial.
        if discovery.is_some()
            && matches!(self.state.phase, LifecyclePhase::Stopped | LifecyclePhase::Failed)
        {
            return Err(crate::Error::OpenedIndexStopped);
        }

        let mut discovery = discovery;
        if let Some(path) =
            discovery.as_mut().and_then(|discovery| discovery.directory_complete.as_mut())
        {
            // The transition this commit publishes carries the canonical relative path,
            // not the producer's spelling: a `DirectoryComplete` was only ever canonical
            // because discovery happened to build it that way.
            let canonical = canonical_relative_path(path)?;
            let Some(id) = self.lookup(&canonical) else {
                return Err(crate::Error::InvalidDirectoryCompletion(canonical));
            };
            if self.entry(id).kind != EntryKind::Dir {
                return Err(crate::Error::InvalidDirectoryCompletion(canonical));
            }
            *path = canonical;
        }

        #[cfg(test)]
        if prepared.reject_before_apply {
            return Err(crate::Error::CommitRejected("injected reducer preflight"));
        }

        let Some(next_clock) = self.clock.checked_next() else {
            // At the terminal clock, an all-no-op or all-stale batch is still a valid
            // observation. Probe on a detached clone to distinguish it from a real
            // change without touching the original index.
            let mut probe = self.clone();
            probe.clock = Clock(self.clock.0 - 1);
            let outcome = probe.commit_prepared_with(
                prepared,
                false,
                discovery,
                observation,
                max_files,
                track_file_progress,
            )?;
            return if outcome.commit.is_some() {
                Err(crate::Error::ClockExhausted)
            } else {
                Ok(outcome)
            };
        };

        let observed = u64::try_from(prepared.ops.len()).unwrap_or(u64::MAX);
        let mut effects = ExactConsequences::default();
        let stats = self.reduce_prepared(
            &prepared,
            discovery,
            observation,
            max_files,
            track_file_progress,
            &mut effects,
        )?;

        if effects.is_empty() {
            return Ok(ApplyOutcome::from_commit(stats, None));
        }

        let commit =
            self.publish_effects(next_clock, effects, commit_work(observed, stats), journal);
        Ok(ApplyOutcome::from_commit(stats, Some(commit)))
    }

    /// Apply one prepared batch through the shared fact and roll-up reducer.
    ///
    /// `C` is selected once by the caller. The exact instantiation retains closures as
    /// commits; the detached instantiation erases them, including their path copies.
    fn reduce_prepared<C: ConsequenceSink>(
        &mut self,
        prepared: &PreparedObservation,
        discovery: Option<DiscoveryCommit>,
        observation: Option<ObservationTransition>,
        max_files: Option<u64>,
        track_file_progress: bool,
        effects: &mut C,
    ) -> crate::Result<ApplyStats> {
        if self.carries_unobserved_control_input(&prepared.ops) {
            return Err(crate::Error::ControlStateNotObserved);
        }
        if matches!(prepared.ancestry, PreparedAncestry::Scanner { .. }) {
            debug_assert!(observation.is_none());
            return self.reduce_scanner_prepared(
                prepared,
                discovery,
                max_files,
                track_file_progress,
                effects,
            );
        }
        let mut stats = ApplyStats::default();
        let mut parent_memo = ParentMemo::default();
        let accepted = self.accepted_operations(&prepared.ops);
        stats.stale = u64::try_from(accepted.iter().filter(|accepted| !**accepted).count())
            .unwrap_or(u64::MAX);
        self.validate_known_ancestry(&prepared.ops, &accepted)?;
        let projected_controls = self.projected_controls(&prepared.ops, &accepted)?;
        self.preflight_totals(&prepared.ops, Some(&accepted), max_files)?;

        for (observed, accepted) in prepared.ops.iter().zip(accepted) {
            if !accepted {
                continue;
            }
            let op = &observed.op;
            if let (Some(max_files), Op::Upsert { path, kind, .. }) = (max_files, op)
                && self.files_after_upsert(path, *kind) > max_files
            {
                stats.resource_refused = stats.resource_refused.saturating_add(1);
                continue;
            }
            match op {
                Op::Upsert { path, kind, attrs } => {
                    self.apply_upsert(path, *kind, *attrs, &mut stats, effects, &mut parent_memo);
                }
                Op::Remove { path } => {
                    // A removal takes a subtree with it, so a remembered id inside that
                    // subtree would dangle. Both of the non-upsert arms drop the memo
                    // rather than reason about whether this particular path could be an
                    // ancestor of it: the memo is refilled by the next upsert, so the
                    // cost of being conservative is one path resolution.
                    parent_memo.clear();
                    self.apply_remove(path, &mut stats, effects);
                }
                Op::ControlUpsert { .. } | Op::ControlRemove { .. } => {
                    // The complete table was already prepared above. It is installed
                    // once, after ordinary structural mutations, so classification and
                    // both reducer partitions become visible atomically.
                    parent_memo.clear();
                }
                Op::InvalidateSubtree { path, reason } => {
                    parent_memo.clear();
                    let previous_index_state = self.state;
                    let previous = self.freshness_at(path);
                    self.pending_invalidations.push((path.clone(), *reason));
                    match reason {
                        InvalidateReason::WatchRegistrationFailed => {
                            self.unobserved.make_mut().insert(path.clone());
                        }
                        // Watched now, so what is below is observed from here on; the
                        // reconciliation this requests retires the gaps that said not.
                        InvalidateReason::WatchSetupRace => {
                            self.unobserved.make_mut().retain(|scope| !scope.starts_with(path));
                        }
                        _ => {}
                    }
                    self.mark_unfresh(path, Freshness::Stale);
                    let current = self.freshness_at(path);
                    self.state.freshness = self.published_freshness();
                    if matches!(
                        reason,
                        InvalidateReason::WatchOverflow
                            | InvalidateReason::UnpairedRename
                            | InvalidateReason::WatchSetupRace
                            | InvalidateReason::WatchRegistrationFailed
                            | InvalidateReason::VerificationFailed
                            | InvalidateReason::UnknownAncestry
                            | InvalidateReason::WatchContention
                    ) {
                        self.retain_issue(Issue::observation_gap(path, *reason));
                    }
                    stats.invalidated += 1;
                    effects.change(|| EffectiveChange::Invalidated {
                        path: path.clone(),
                        reason: *reason,
                    });
                    if previous != current {
                        effects.state(|| StateTransition::Freshness {
                            path: path.clone(),
                            previous,
                            current,
                        });
                    }
                    if previous_index_state != self.state {
                        effects.state(|| StateTransition::IndexState {
                            previous: previous_index_state,
                            current: self.state,
                        });
                    }
                }
            }
        }

        self.finish_reduction(
            projected_controls,
            &mut stats,
            discovery,
            observation,
            max_files,
            track_file_progress,
            effects,
        );

        Ok(stats)
    }

    /// Apply one scanner batch using only the parent identities proved above.
    fn reduce_scanner_prepared<C: ConsequenceSink>(
        &mut self,
        prepared: &PreparedObservation,
        discovery: Option<DiscoveryCommit>,
        max_files: Option<u64>,
        track_file_progress: bool,
        effects: &mut C,
    ) -> crate::Result<ApplyStats> {
        let PreparedAncestry::Scanner { parents, has_batch_parents } = &prepared.ancestry else {
            unreachable!("scanner reduction requires scanner ancestry");
        };
        debug_assert_eq!(prepared.ops.len(), parents.len());
        let projection_started = crate::counters::enabled().then(std::time::Instant::now);
        let projected_controls =
            self.projected_controls_from(prepared.ops.iter().map(|observed| &observed.op))?;
        if let Some(started) = projection_started {
            let elapsed = elapsed_micros(started);
            crate::counters::bump(|counts| {
                counts.scanner_control_projection_us =
                    counts.scanner_control_projection_us.saturating_add(elapsed);
            });
        }
        self.preflight_totals(&prepared.ops, None, max_files)?;
        let mut stats = ApplyStats::default();
        let mut applied_ids = has_batch_parents.then(|| vec![None; prepared.ops.len()]);

        for (op_index, (observed, parent)) in prepared.ops.iter().zip(parents.iter()).enumerate() {
            match &observed.op {
                Op::Upsert { path, kind, attrs } => {
                    if let Some(max_files) = max_files
                        && self.files_after_upsert(path, *kind) > max_files
                    {
                        stats.resource_refused = stats.resource_refused.saturating_add(1);
                        continue;
                    }
                    let parent = match parent {
                        ResolvedParent::Existing(parent) => *parent,
                        ResolvedParent::Earlier(parent_op) => applied_ids
                            .as_ref()
                            .and_then(|ids| ids.get(*parent_op))
                            .copied()
                            .flatten()
                            .expect("a proved parent directory was applied earlier"),
                    };
                    let name = path.file_name().expect("scanner upserts are not root mutations");
                    crate::counters::bump(|counts| counts.upserts += 1);
                    self.upsert_beneath(parent, name, path, *kind, *attrs, &mut stats, effects);
                    if kind.is_dir()
                        && let Some(ids) = &mut applied_ids
                    {
                        ids[op_index] = self.child(parent, name);
                    }
                }
                Op::ControlUpsert { .. } | Op::ControlRemove { .. } => {}
                Op::Remove { .. } | Op::InvalidateSubtree { .. } => {
                    unreachable!("scanner preparation rejects non-discovery operations");
                }
            }
        }

        self.finish_reduction(
            projected_controls,
            &mut stats,
            discovery,
            None,
            max_files,
            track_file_progress,
            effects,
        );

        Ok(stats)
    }

    #[allow(clippy::too_many_arguments)] // One shared tail keeps both reducer lanes identical.
    fn finish_reduction<C: ConsequenceSink>(
        &mut self,
        projected_controls: Option<crate::control::ControlTable>,
        stats: &mut ApplyStats,
        discovery: Option<DiscoveryCommit>,
        observation: Option<ObservationTransition>,
        max_files: Option<u64>,
        track_file_progress: bool,
        effects: &mut C,
    ) {
        // First, so that nothing after the operations reads a stale maximum and no reader,
        // who takes the guard this batch holds, ever can.
        self.repair_stale_maxima();
        self.apply_control_transition(projected_controls, stats, effects);
        let mut discovery = discovery;
        if stats.resource_refused > 0 {
            let max_files = max_files.expect("resource refusal requires a file limit");
            let discovery = discovery.get_or_insert_with(DiscoveryCommit::default);
            discovery.directory_complete = None;
            discovery.transition =
                Some(DiscoveryTransition::BudgetRefused(Issue::resource_budget(max_files)));
        }
        self.apply_opened_state(discovery, observation, track_file_progress, effects);
    }

    fn apply_opened_state<C: ConsequenceSink>(
        &mut self,
        discovery: Option<DiscoveryCommit>,
        observation: Option<ObservationTransition>,
        track_file_progress: bool,
        effects: &mut C,
    ) {
        if discovery.is_none() && observation.is_none() && !track_file_progress {
            return;
        }
        let previous = self.state;
        if track_file_progress {
            self.state.progress.files_retained = self.total_scalars().files;
        }

        if let Some(discovery) = discovery {
            if let Some(path) = discovery.directory_complete {
                let id = self.lookup(&path).expect("discovery completion was preflighted");
                if self.set_directory_complete(id, true) {
                    self.state.progress.directories_complete =
                        self.state.progress.directories_complete.saturating_add(1);
                    effects.state(|| StateTransition::DirectoryComplete { path });
                }
            }

            if let Some(transition) = discovery.transition {
                // Every transition but these two ends discovery's bulk growth.
                let ends_discovery = !matches!(
                    transition,
                    DiscoveryTransition::Begin
                        | DiscoveryTransition::BeginWithObservation(_)
                        | DiscoveryTransition::Inaccessible { .. }
                );
                match transition {
                    DiscoveryTransition::Begin | DiscoveryTransition::BeginWithObservation(_) => {
                        let observation = match transition {
                            DiscoveryTransition::BeginWithObservation(obs) => obs,
                            _ => self.state.observation,
                        };
                        self.arena.for_each_mut(|slot| {
                            if let Slot::Occupied(entry) = slot
                                && entry.kind == EntryKind::Dir
                            {
                                entry.directory_mut().children_complete = false;
                            }
                        });
                        self.recompute_incomplete_dirs();
                        self.state = IndexState {
                            phase: LifecyclePhase::Discovering,
                            coverage: Coverage::Partial(CoverageReason::Building),
                            freshness: Freshness::Fresh,
                            source: Source::Scanned,
                            observation,
                            progress: DiscoveryProgress::default(),
                            issues: crate::IssueSummary::default(),
                        };
                        self.issues.make_mut().clear();
                        self.issue_epochs.clear();
                        self.omitted_issue_epochs.clear();
                    }
                    DiscoveryTransition::Finish => {
                        self.state.phase = LifecyclePhase::Ready;
                        if self.state.coverage == Coverage::Partial(CoverageReason::Building) {
                            self.state.coverage = Coverage::Complete;
                        }
                        self.state.freshness = if self.state.coverage == Coverage::Complete {
                            if matches!(
                                self.state.observation,
                                ObservationState::Unavailable { .. }
                            ) {
                                self.mark_root_at_least_stale();
                                Freshness::Stale
                            } else {
                                Freshness::Fresh
                            }
                        } else {
                            Freshness::Partial
                        };
                    }
                    DiscoveryTransition::BudgetRefused(issue) => {
                        let already_stopped_for_budget = self.state.phase
                            == LifecyclePhase::Stopped
                            && self.state.coverage == Coverage::Partial(CoverageReason::Budget);
                        self.state.phase = LifecyclePhase::Stopped;
                        self.state.coverage = Coverage::Partial(CoverageReason::Budget);
                        self.state.freshness = Freshness::Fresh;
                        if matches!(
                            self.state.observation,
                            ObservationState::Starting | ObservationState::Active
                        ) {
                            self.state.observation =
                                ObservationState::Unavailable { reason: IssueKind::ResourceBudget };
                        }
                        if !already_stopped_for_budget {
                            self.retain_issue(issue);
                        }
                    }
                    DiscoveryTransition::Inaccessible { issues, omitted } => {
                        if self.state.coverage != Coverage::Partial(CoverageReason::Budget) {
                            self.state.coverage = Coverage::Partial(CoverageReason::Inaccessible);
                            self.state.freshness = Freshness::Partial;
                        }
                        for issue in issues {
                            self.retain_issue(issue);
                        }
                        self.retain_omitted(omitted);
                    }
                    DiscoveryTransition::Cancelled => {
                        self.state.phase = LifecyclePhase::Stopped;
                        if self.state.coverage != Coverage::Complete {
                            self.state.coverage = Coverage::Partial(CoverageReason::Cancelled);
                        }
                        if matches!(
                            self.state.observation,
                            ObservationState::Starting | ObservationState::Active
                        ) {
                            self.state.observation =
                                ObservationState::Unavailable { reason: IssueKind::ObservationGap };
                        }
                    }
                    DiscoveryTransition::Failed(issue) => {
                        self.state.phase = LifecyclePhase::Failed;
                        self.state.coverage = Coverage::Partial(CoverageReason::Failed);
                        self.state.freshness = Freshness::Partial;
                        if self.state.observation == ObservationState::Starting {
                            self.state.observation =
                                ObservationState::Unavailable { reason: issue.kind };
                        }
                        self.retain_issue(issue);
                    }
                }
                if ends_discovery {
                    self.fit_storage();
                }
            }
        }

        if let Some(observation) = observation {
            match observation {
                ObservationTransition::Reconciling => {
                    if self.state.phase == LifecyclePhase::Ready {
                        self.state.phase = LifecyclePhase::Reconciling;
                        self.state.freshness = Freshness::Reconciling;
                        if self.state.observation == ObservationState::Disabled {
                            self.state.observation = ObservationState::Starting;
                        }
                    }
                }
                ObservationTransition::Watching { issues, omitted } => {
                    if self.state.phase == LifecyclePhase::Reconciling {
                        self.state.phase = LifecyclePhase::Watching;
                        self.state.observation = ObservationState::Active;
                        if !issues.is_empty() || omitted > 0 {
                            self.state.coverage = Coverage::Partial(CoverageReason::Inaccessible);
                            for issue in issues {
                                self.retain_issue(issue);
                            }
                            self.retain_omitted(omitted);
                        } else if self.state.coverage
                            == Coverage::Partial(CoverageReason::Inaccessible)
                        {
                            // The handoff has just read the whole root without one error, so
                            // a boundary discovery could not read no longer exists. Coverage
                            // says what can be known now. That complete pass has already
                            // dropped the issues it disproved and recorded completeness for
                            // every directory it listed, so nothing below contradicts it.
                            self.state.coverage = Coverage::Complete;
                        }
                        self.state.freshness = self.freshness();
                        if self.state.coverage != Coverage::Complete {
                            self.state.freshness = Freshness::Partial;
                        }
                    }
                }
                ObservationTransition::Unreadable { issues, omitted } => {
                    // `Ready` is a shared index watched without an opened-root lifecycle,
                    // which never leaves that phase; a stopped or failed root keeps nothing.
                    if matches!(self.state.phase, LifecyclePhase::Watching | LifecyclePhase::Ready)
                    {
                        for issue in issues {
                            self.retain_issue(issue);
                        }
                        self.retain_omitted(omitted);
                    }
                }
                ObservationTransition::Unavailable(issue) => {
                    if matches!(self.state.phase, LifecyclePhase::Stopped | LifecyclePhase::Failed)
                    {
                        // Terminal roots keep their terminal ObservationState reason,
                        // Freshness, and issue set immutable against late watch exits (`B5`).
                    } else {
                        if matches!(
                            self.state.phase,
                            LifecyclePhase::Watching | LifecyclePhase::Reconciling
                        ) {
                            self.state.phase = LifecyclePhase::Ready;
                        }
                        self.state.observation =
                            ObservationState::Unavailable { reason: issue.kind };
                        // Clear per-subtree watcher registration gaps so subsequent manual
                        // full refreshes can reach `Freshness::Fresh` while durable
                        // `ObservationState::Unavailable` keeps lost observation visible (`B4`).
                        self.unobserved.clear();
                        self.mark_root_at_least_stale();
                        if self.state.coverage == Coverage::Partial(CoverageReason::Inaccessible)
                            || self.state.freshness == Freshness::Partial
                            || self.freshness() == Freshness::Partial
                        {
                            self.state.freshness = Freshness::Partial;
                        } else {
                            self.state.freshness = Freshness::Stale;
                        }
                        self.retain_issue(issue);
                    }
                }
                ObservationTransition::Failed(issue) => {
                    if self.state.phase != LifecyclePhase::Stopped {
                        self.state.phase = LifecyclePhase::Failed;
                        self.state.freshness = Freshness::Partial;
                        self.state.observation =
                            ObservationState::Unavailable { reason: issue.kind };
                        self.unobserved.clear();
                        self.retain_issue(issue);
                    }
                }
            }
        }

        if previous != self.state {
            effects.state(|| StateTransition::IndexState { previous, current: self.state });
        }
    }

    /// What `id` and everything beneath it contribute to each ancestor's roll-up.
    fn subtree_scalars(&self, id: EntryId) -> RollUpScalars {
        let entry = self.entry(id);
        match entry.kind {
            EntryKind::Dir => {
                let mut scalars = RollUpScalars::from(&entry.rollup().all);
                scalars.dirs = scalars.dirs.saturating_add(1);
                if !entry.directory().children_complete {
                    scalars.incomplete_dirs = scalars.incomplete_dirs.saturating_add(1);
                }
                scalars
            }
            EntryKind::File => RollUpScalars::leaf(EntryKind::File, &entry.attrs),
            EntryKind::Symlink => RollUpScalars::leaf(EntryKind::Symlink, &entry.attrs),
            EntryKind::Other => RollUpScalars::leaf(EntryKind::Other, &entry.attrs),
        }
    }

    /// Refuse a batch that would leave a whole-tree total no `u64` can hold, before it
    /// moves anything ([`crate::Error::UnrepresentableTotal`]).
    ///
    /// The root's `all` roll-up bounds every other: each directory's is a sub-sum of it,
    /// `unignored` is a part of `all`, an extension tally is a part of its directory's,
    /// and a folded file's tally is a part of the roll-up that counted it. So the batch is
    /// safe when the root's four counters stay representable after each accepted
    /// operation, applied in order, which is exactly what the reducer computes.
    ///
    /// Two passes, because this runs for every scanner batch. The first adds what each
    /// accepted upsert would contribute as a new entry and subtracts nothing, so it bounds
    /// every intermediate total from above at four checked additions per upsert; when it
    /// fits, nothing else is computed. Only a batch that fails that bound is replayed
    /// exactly, which is where an exact-fit replacement or a removal that makes room is
    /// told apart from an overflow.
    fn preflight_totals(
        &self,
        ops: &[ObservationOp],
        accepted: Option<&[bool]>,
        max_files: Option<u64>,
    ) -> crate::Result<()> {
        let mut bound = self.total_scalars();
        for (index, observed) in ops.iter().enumerate() {
            if accepted.is_some_and(|accepted| !accepted[index]) {
                continue;
            }
            if let Op::Upsert { kind, attrs, .. } = &observed.op {
                match bound.checked_add(&RollUpScalars::leaf(*kind, attrs)) {
                    Ok(next) => bound = next,
                    Err(_) => return self.replay_totals(ops, accepted, max_files),
                }
            }
        }
        Ok(())
    }

    /// The exact pass of [`Self::preflight_totals`]: the root's totals after each
    /// accepted operation, with replacements, kind changes, and removals netted in order
    /// against a projection of the tree ([`TotalsOverlay`]) rather than the tree itself.
    fn replay_totals(
        &self,
        ops: &[ObservationOp],
        accepted: Option<&[bool]>,
        max_files: Option<u64>,
    ) -> crate::Result<()> {
        let mut total = self.total_scalars();
        let mut overlay = TotalsOverlay::default();
        for (index, observed) in ops.iter().enumerate() {
            if accepted.is_some_and(|accepted| !accepted[index]) {
                continue;
            }
            match &observed.op {
                Op::Upsert { path, kind, attrs } => {
                    // The root only ever changes its own attributes, and so does any
                    // entry re-observed with its kind unless it is a file: only a file's
                    // attributes reach its ancestors' roll-ups.
                    if path.as_os_str().is_empty()
                        || (overlay.kind_at(self, path) == Some(*kind) && *kind != EntryKind::File)
                    {
                        continue;
                    }
                    let old = overlay.subtree_at(self, path);
                    let new = RollUpScalars::leaf(*kind, attrs);
                    let after =
                        total.saturating_sub(&old).checked_add(&new).map_err(|counter| {
                            crate::Error::UnrepresentableTotal { path: path.clone(), counter }
                        })?;
                    if max_files.is_some_and(|max_files| after.files > max_files) {
                        // The reducer refuses this upsert for its file budget and moves on.
                        continue;
                    }
                    overlay.replace(self, path, *kind, new);
                    total = after;
                }
                Op::Remove { path } => {
                    if path.as_os_str().is_empty() {
                        continue;
                    }
                    let old = overlay.subtree_at(self, path);
                    overlay.cut(self, path);
                    total = total.saturating_sub(&old);
                }
                Op::ControlUpsert { .. }
                | Op::ControlRemove { .. }
                | Op::InvalidateSubtree { .. } => {}
            }
        }
        Ok(())
    }

    /// Exact regular-file total that would remain after one upsert at the current
    /// commit boundary.
    fn files_after_upsert(&self, path: &Path, kind: EntryKind) -> u64 {
        let current_total = self.total_scalars().files;
        let Some(id) = self.lookup(path) else {
            return current_total.saturating_add(u64::from(kind == EntryKind::File));
        };
        let current = self.entry(id);
        if current.kind == kind {
            return current_total;
        }
        let removed = match current.kind {
            EntryKind::File => 1,
            EntryKind::Dir => current.rollup().all.files,
            _ => 0,
        };
        current_total.saturating_sub(removed).saturating_add(u64::from(kind == EntryKind::File))
    }

    /// Retain one issue, once per cause.
    ///
    /// A cause is its kind and path: a boundary a producer meets again on every re-walk --
    /// an unreadable directory, a gap the observer keeps reporting at one place -- is one
    /// issue. Without a key, routine repeats filled the bounded list and every later
    /// distinct issue was omitted with no text. A repeat only records that the cause was
    /// seen again, which a later reconciliation needs; the retained text stays as it was,
    /// since changing what a read returns without a commit would let one version answer two
    /// ways. An issue without a path has nothing to key on, so only an identical one counts
    /// as a repeat.
    fn retain_issue(&mut self, issue: Issue) {
        self.retain_issue_at(issue, self.freshness_epoch);
    }

    fn retain_issue_at(&mut self, issue: Issue, epoch: u64) {
        let repeat = self.issues.iter().position(|retained| same_issue_cause(retained, &issue));
        if let Some(position) = repeat {
            self.issue_epochs[position] = epoch;
        } else {
            let position = self
                .issues
                .binary_search_by(|retained| compare_issues(retained, &issue))
                .unwrap_or_else(|position| position);
            if position < MAX_RETAINED_ISSUES {
                let issues = self.issues.make_mut();
                issues.insert(position, issue);
                self.issue_epochs.insert(position, epoch);
                if issues.len() > MAX_RETAINED_ISSUES {
                    issues.pop();
                    let omitted_epoch =
                        self.issue_epochs.pop().expect("issue epochs stay parallel");
                    self.retain_omitted_at(1, omitted_epoch);
                }
            } else {
                self.retain_omitted_at(1, epoch);
            }
            self.state.issues.retained = u64::try_from(self.issues.len()).unwrap_or(u64::MAX);
        }
    }

    fn retain_omitted(&mut self, count: u64) {
        if count == 0 {
            return;
        }
        let epoch =
            self.active_reconciles.keys().next_back().copied().unwrap_or(self.freshness_epoch);
        self.retain_omitted_at(count, epoch);
    }

    fn retain_omitted_at(&mut self, count: u64, epoch: u64) {
        let retained = self.omitted_issue_epochs.entry(epoch).or_default();
        *retained = retained.saturating_add(count);
        self.state.issues.omitted = self.state.issues.omitted.saturating_add(count);
    }

    fn drop_disproven_omitted(&mut self, started_at: u64) {
        self.omitted_issue_epochs.retain(|epoch, _| *epoch >= started_at);
        self.state.issues.omitted =
            self.omitted_issue_epochs.values().fold(0_u64, |sum, count| sum.saturating_add(*count));
    }

    fn compact_omitted_epochs(&mut self) {
        let mut compact = BTreeMap::new();
        for (epoch, count) in std::mem::take(&mut self.omitted_issue_epochs) {
            let owner =
                self.active_reconciles.range(..=epoch).next_back().map_or(0, |(epoch, _)| *epoch);
            let retained = compact.entry(owner).or_insert(0_u64);
            *retained = retained.saturating_add(count);
        }
        self.omitted_issue_epochs = compact;
    }

    /// Drop retained issues a reconciliation that visited `path` has disproved.
    ///
    /// An issue about a path at or below `path`, published before the pass began, described
    /// something the pass has just read without an error: a directory that could not be
    /// listed, an entry whose metadata could not be read, a control the index refused. It is
    /// no longer true, and keeping it would explain a state the root is not in.
    ///
    /// An observation gap is one of them. It says the observer lost precision there, so
    /// facts below it may be stale until that subtree is read again, and this pass is that
    /// read: what the gap qualified is now verified. Kept, it outlived the relist that closed
    /// it and the directory it named, so a watched answer reported an error a cold run of the
    /// same tree does not, and routine gaps (one per directory created under observation)
    /// filled the issue bound ahead of the issues that explain a partial answer. That the
    /// gap happened stays in the change history, as the `Invalidated` change that opened it.
    ///
    /// Three kinds of issue survive. An issue without a path cannot be placed under the
    /// pass. An issue published at or after `started_at` came from a pass that closed while
    /// this one ran, or a gap opened while it ran, which this pass did not read past: the
    /// issue is stamped with the same epoch as that pass's mark so the two survive together.
    /// And the gap of a scope the observer could not register a watch for (see
    /// [`Self::unobserved`]) says that nothing there will report a change, which a read does
    /// not make untrue: it stays until the observer reports the scope watched or the scope
    /// is removed, and a pass after that retires it. The omitted count stays: what it
    /// counted was never retained.
    fn drop_disproven_issues(&mut self, path: &Path, started_at: u64) {
        let mut position = 0;
        while position < self.issues.len() {
            let issue = &self.issues[position];
            let disproven = issue.path.as_deref().is_some_and(|issue_path| {
                issue_path.starts_with(path)
                    && !(issue.kind == crate::IssueKind::ObservationGap
                        && self.unobserved.contains(issue_path))
            }) && self.issue_epochs[position] < started_at;
            if disproven {
                self.issues.make_mut().remove(position);
                self.issue_epochs.remove(position);
            } else {
                position += 1;
            }
        }
        self.state.issues.retained = u64::try_from(self.issues.len()).unwrap_or(u64::MAX);
    }

    /// Mint and optionally retain one fully evaluated transition.
    ///
    /// Every fact-only, state-only, or combined mutation reaches this function after
    /// its fallible validation and preflight work is complete.
    fn publish_effects(
        &mut self,
        next_clock: Clock,
        effects: ExactConsequences,
        work: Work,
        journal: bool,
    ) -> Commit {
        debug_assert!(!effects.is_empty());
        if crate::counters::enabled() {
            let effect_paths = u64::try_from(effects.changes.len()).unwrap_or(u64::MAX);
            let effect_path_bytes = effects.changes.iter().fold(0_u64, |total, change| {
                total.saturating_add(
                    u64::try_from(change.path().as_os_str().as_encoded_bytes().len())
                        .unwrap_or(u64::MAX),
                )
            });
            crate::counters::bump(|counts| {
                counts.effect_paths = counts.effect_paths.saturating_add(effect_paths);
                counts.effect_path_bytes =
                    counts.effect_path_bytes.saturating_add(effect_path_bytes);
            });
        }
        let commit = Commit {
            clock: next_clock,
            impact: derive_impact(&effects.changes, &effects.state),
            changes: effects.changes,
            state: effects.state,
            work,
        };
        self.clock = next_clock;
        if journal {
            self.retain_commit(&commit);
        }
        commit
    }

    fn retain_commit(&mut self, commit: &Commit) {
        let cost = commit.retained_cost();
        if cost > self.journal_capacity_bytes {
            let dropped = u64::try_from(self.journal.len()).unwrap_or(u64::MAX);
            crate::counters::bump(|counts| {
                counts.journal_oversized_commits =
                    counts.journal_oversized_commits.saturating_add(1);
                counts.journal_dropped_commits =
                    counts.journal_dropped_commits.saturating_add(dropped);
            });
            self.journal.clear();
            self.journal_cost = 0;
            self.journal_floor = commit.clock;
            return;
        }

        while self.journal_cost + cost > self.journal_capacity_bytes {
            if let Some(dropped) = self.journal.pop_front() {
                crate::counters::bump(|counts| {
                    counts.journal_dropped_commits =
                        counts.journal_dropped_commits.saturating_add(1);
                });
                self.journal_cost -= dropped.commit.retained_cost();
                self.journal_floor = dropped.commit.clock;
            }
        }
        self.journal_cost += cost;
        self.journal.push_back(JournalEntry { commit: commit.clone(), state_after: self.state });
        crate::counters::bump(|counts| {
            counts.journal_cloned_commits = counts.journal_cloned_commits.saturating_add(1);
            counts.journal_retained_commits = counts.journal_retained_commits.saturating_add(1);
        });
    }

    /// Apply trusted bootstrap data without exposing it as live change history.
    pub(crate) fn apply_baseline(
        &mut self,
        observation: &Observation,
    ) -> crate::Result<ApplyStats> {
        let prepared = prepare_observation(observation)?;
        #[cfg(test)]
        if prepared.reject_before_apply {
            return Err(crate::Error::CommitRejected("injected reducer preflight"));
        }
        let mut effects = NoConsequences;
        let stats = self.reduce_prepared(&prepared, None, None, None, false, &mut effects)?;
        record_batch(BatchProvenance::Baseline, observation.len(), stats);
        self.establish_baseline();
        Ok(stats)
    }

    /// Apply one owned filesystem-walker batch without constructing public history.
    pub(crate) fn apply_scanner_baseline(
        &mut self,
        batch: crate::scan::ScannerBatch,
    ) -> crate::Result<ApplyStats> {
        let observed = batch.len();
        let prepare_started = crate::counters::enabled().then(std::time::Instant::now);
        let prepared = self.prepare_scanner_batch(batch)?;
        if let Some(started) = prepare_started {
            let elapsed = elapsed_micros(started);
            crate::counters::bump(|counts| {
                counts.scanner_prepare_us = counts.scanner_prepare_us.saturating_add(elapsed);
            });
        }
        let mut effects = NoConsequences;
        let reduce_started = crate::counters::enabled().then(std::time::Instant::now);
        // Dispatch on the prepared lane: a batch that replaces a kind is general.
        let stats = self.reduce_prepared(&prepared, None, None, None, false, &mut effects)?;
        if let Some(started) = reduce_started {
            let elapsed = elapsed_micros(started);
            crate::counters::bump(|counts| {
                counts.scanner_reduce_us = counts.scanner_reduce_us.saturating_add(elapsed);
            });
        }
        record_batch(BatchProvenance::Baseline, observed, stats);
        self.establish_baseline();
        Ok(stats)
    }

    #[cfg(test)]
    pub(crate) fn apply_ok(&mut self, observation: &Observation) -> ApplyOutcome {
        self.apply(observation).expect("test observation must be valid")
    }

    #[cfg(test)]
    pub(crate) fn apply_baseline_ok(&mut self, observation: &Observation) -> ApplyStats {
        self.apply_baseline(observation).expect("test baseline must be valid")
    }

    /// Mark the current tree as the process baseline.
    pub(crate) fn establish_baseline(&mut self) {
        self.clock = Clock::ZERO;
        self.journal.clear();
        self.journal_cost = 0;
        self.journal_floor = Clock::ZERO;
        self.pending_invalidations.clear();
    }

    /// Mark the whole index as not verified against the filesystem.
    ///
    /// Used by the cache-only open path: a snapshot records the freshness it had when it
    /// was written, and replaying that verbatim would let an unverified answer claim
    /// currency it has not earned.
    pub(crate) fn mark_unverified(&mut self) {
        self.freshness_marks.make_mut().clear();
        self.mark_unfresh(Path::new(""), Freshness::Stale);
        self.state.source = Source::Cached;
        self.state.freshness = Freshness::Stale;
    }

    pub(crate) fn set_initial_freshness(&mut self, complete: bool) {
        if complete {
            self.arena.for_each_mut(|slot| {
                if let Slot::Occupied(entry) = slot
                    && entry.kind == EntryKind::Dir
                {
                    let dir = entry.directory_mut();
                    dir.children_complete = true;
                    dir.rollup.all.incomplete_dirs = 0;
                    if let Some(unignored) = dir.rollup.unignored.as_deref_mut() {
                        unignored.incomplete_dirs = 0;
                    }
                }
            });
        }
        self.set_initial_state(complete);
    }

    /// Finish a detached cold walk ([`DetachedIndexBuilder`]) as
    /// [`Self::set_initial_scan_freshness`] does.
    ///
    /// The builder allocates every directory as listed in full, so a walk without failures
    /// leaves each one as it is rather than marking the whole arena complete a second time
    /// (F6e), and a walk with failures withdraws completeness exactly as any cold walk's
    /// does.
    pub(crate) fn set_initial_detached_scan_freshness(&mut self, errors: &[crate::Error]) {
        if !errors.is_empty() {
            self.set_initial_scan_freshness(errors);
            return;
        }
        debug_assert!(
            self.arena.iter().all(|slot| match slot {
                Slot::Occupied(entry) if entry.kind.is_dir() => {
                    entry.directory().children_complete
                }
                Slot::Occupied(_) | Slot::Free { .. } => true,
            }),
            "a detached builder allocates every directory as listed in full"
        );
        self.set_initial_state(true);
    }

    /// The index-wide lifecycle state a first pass leaves, whatever it records of each
    /// directory's own listing.
    fn set_initial_state(&mut self, complete: bool) {
        self.freshness_marks.make_mut().clear();
        if complete {
            self.state.phase = LifecyclePhase::Ready;
            self.state.coverage = Coverage::Complete;
            self.state.freshness = Freshness::Fresh;
        } else {
            self.mark_unfresh(Path::new(""), Freshness::Partial);
            self.state.phase = LifecyclePhase::Ready;
            self.state.coverage = Coverage::Partial(CoverageReason::Inaccessible);
            self.state.freshness = Freshness::Partial;
        }
    }

    /// Finish a cold walk using all of its failures, before diagnostic retention bounds
    /// discard any paths. A scoped failure withdraws its unverified listing boundary;
    /// ancestors still have their own listings, and readers fold eligible descendants.
    /// An unscoped failure cannot establish completeness anywhere in the walk.
    pub(crate) fn set_initial_scan_freshness(&mut self, errors: &[crate::Error]) {
        self.set_initial_freshness(errors.is_empty());
        if errors.is_empty() {
            return;
        }
        self.arena.for_each_mut(|slot| {
            if let Slot::Occupied(entry) = slot
                && entry.kind.is_dir()
            {
                entry.directory_mut().children_complete = false;
            }
        });
        let mut failed = Vec::with_capacity(errors.len());
        for error in errors {
            let Some(path) = Issue::from_error_under(&self.root_path, error).path else {
                self.recompute_incomplete_dirs();
                return;
            };
            if path.is_absolute() || path.as_os_str().is_empty() {
                self.recompute_incomplete_dirs();
                return;
            }
            failed.push(path);
        }
        failed.sort();
        failed.dedup();
        let listings: Vec<_> =
            failed.iter().map(|path| self.failed_listing_boundary(path)).collect();
        self.freshness_marks.make_mut().clear();
        for path in &failed {
            self.mark_unfresh(path, Freshness::Partial);
        }
        // The walk has terminated and each failure is scoped above. Every retained
        // directory outside those boundaries therefore has its complete in-scope
        // listing. In particular, never promote descendants of a failed listing.
        for slot in 0..self.arena.len() {
            let Slot::Occupied(entry) = &self.arena[slot] else {
                continue;
            };
            if !entry.kind.is_dir() {
                continue;
            }
            let id = EntryId::at(slot, entry.generation);
            let Some(path) = self.path_of(id) else {
                continue;
            };
            self.entry_mut(id).directory_mut().children_complete =
                !listings.iter().zip(&failed).any(|(boundary, failure)| {
                    path == *boundary || (boundary == failure && path.starts_with(boundary))
                });
        }
        self.recompute_incomplete_dirs();
    }

    /// A retained failed directory has an unknown child set. If the failed entry was
    /// omitted (for example after a metadata failure), its nearest retained directory
    /// cannot claim a complete listing either.
    fn failed_listing_boundary(&self, failed: &Path) -> PathBuf {
        let mut boundary = failed.to_path_buf();
        loop {
            if self.lookup(&boundary).is_some_and(|id| self.entry(id).kind.is_dir()) {
                return boundary;
            }
            if !boundary.pop() {
                return PathBuf::new();
            }
        }
    }

    pub(crate) fn record_walk_errors(&mut self, errors: &mut Vec<crate::Error>) {
        self.issues.make_mut().clear();
        self.issue_epochs.clear();
        self.omitted_issue_epochs.clear();
        self.state.issues = crate::IssueSummary::default();
        let root = self.root_path.clone();
        crate::scan::normalize_walk_errors(&root, errors);
        self.unreadable_control_paths.make_mut().clear();
        for error in errors {
            if let Some(path) = crate::control::unreadable_control(&root, error) {
                self.unreadable_control_paths.make_mut().insert(path);
            }
            self.retain_issue(Issue::from_error_under(&root, error));
        }
    }

    pub(crate) fn begin_reconcile(&mut self, path: &Path) -> crate::Result<(u64, Option<Commit>)> {
        let (epochs, commit) =
            self.begin_reconciles(&[path.to_path_buf()], ReconcileAnnouncement::Always)?;
        Ok((epochs[0], commit))
    }

    /// Open one reconciliation per path, announcing them together in at most one commit.
    ///
    /// Each pass gets its own epoch, as [`Self::begin_reconcile`] gives one, so passes
    /// arbitrate exactly as if opened one at a time. What `announce` decides is which
    /// passes mark their scope [`Freshness::Reconciling`]: the mark says retained facts
    /// beneath a path are being re-verified, which matters only while a walk can commit
    /// what it finds in several steps. Under [`ReconcileAnnouncement::RetainedDirectories`]
    /// a pass over a path the index holds as anything but a directory -- a file, a symlink,
    /// a path it does not hold -- has no retained descendant to re-verify, so it is opened
    /// unannounced and costs no commit. If its walk then finds a directory there, the walk
    /// lists it in several commits, and [`Self::announce_reconcile`] marks the scope before
    /// the first. The returned epochs are in `paths` order.
    pub(crate) fn begin_reconciles(
        &mut self,
        paths: &[PathBuf],
        announce: ReconcileAnnouncement,
    ) -> crate::Result<(Vec<u64>, Option<Commit>)> {
        let paths = paths
            .iter()
            .map(|path| canonical_relative_path(path))
            .collect::<crate::Result<Vec<_>>>()?;
        let next_clock = self.clock.checked_next().ok_or(crate::Error::ClockExhausted)?;
        let previous_index_state = self.state;
        let mut state = Vec::new();
        let mut epochs = Vec::with_capacity(paths.len());
        for path in paths {
            let announced = match announce {
                ReconcileAnnouncement::Always => true,
                ReconcileAnnouncement::RetainedDirectories => {
                    path.as_os_str().is_empty()
                        || self.lookup(&path).is_some_and(|id| self.entry(id).kind.is_dir())
                }
            };
            let previous = self.freshness_at(&path);
            let epoch = if announced {
                self.mark_unfresh(&path, Freshness::Reconciling)
            } else {
                self.next_freshness_epoch()
            };
            self.active_reconciles.insert(
                epoch,
                ActiveReconcile {
                    path: path.clone(),
                    announced,
                    scope_budget: usize::try_from(self.len()).unwrap_or(usize::MAX),
                    evidence: ReconcileEvidence::Scopes(BTreeSet::new()),
                },
            );
            if path.as_os_str().is_empty() {
                self.active_root_reconciles.insert(epoch, Self::now_unix_nanos());
            }
            let current = self.freshness_at(&path);
            if previous != current {
                state.push(StateTransition::Freshness { path, previous, current });
            }
            epochs.push(epoch);
        }
        self.state.freshness = self.published_freshness();
        if previous_index_state != self.state {
            state.push(StateTransition::IndexState {
                previous: previous_index_state,
                current: self.state,
            });
        }
        let commit = (!state.is_empty()).then(|| {
            let effects = ExactConsequences { state, ..ExactConsequences::default() };
            self.publish_effects(next_clock, effects, Work::default(), true)
        });
        Ok((epochs, commit))
    }

    /// Announce a pass [`Self::begin_reconciles`] opened unannounced, once its walk finds a
    /// directory at its path: a new directory, or one that replaced a file.
    ///
    /// The walk lists that directory and commits what it finds in several steps, so its
    /// scope reads [`Freshness::Reconciling`] until the pass closes, as every directory walk
    /// does, and discovery and the observer agree on what a walk in progress looks like. The
    /// mark takes the pass's own epoch rather than a new one, so the pass's close retires it
    /// as it retires a mark made at the start, and it never replaces a newer mark at the
    /// path. A pass already announced, or closed, commits nothing. Neither does a pass
    /// that must be retried or that a newer verification of its path or an ancestor has
    /// superseded: every op its walk finds is refused, so the mark would only move the
    /// version and read a verified path as reconciling until the close took it back.
    pub(crate) fn announce_reconcile(&mut self, started_at: u64) -> crate::Result<Option<Commit>> {
        let Some(active) = self.active_reconciles.get(&started_at) else {
            return Ok(None);
        };
        if active.announced {
            return Ok(None);
        }
        let path = active.path.clone();
        // The predicate `close_reconcile` reads as `fully_superseded`, or a retry.
        let refused = match &active.evidence {
            ReconcileEvidence::Retry => true,
            ReconcileEvidence::Scopes(scopes) => scopes.iter().any(|newer| path.starts_with(newer)),
        };
        let next_clock = self.clock.checked_next().ok_or(crate::Error::ClockExhausted)?;
        if let Some(active) = self.active_reconciles.get_mut(&started_at) {
            active.announced = true;
        }
        if refused || self.freshness_marks.get(&path).is_some_and(|mark| mark.epoch > started_at) {
            return Ok(None);
        }
        let previous_index_state = self.state;
        let previous = self.freshness_at(&path);
        self.freshness_marks.make_mut().insert(
            path.clone(),
            FreshnessMark { state: Freshness::Reconciling, epoch: started_at },
        );
        let current = self.freshness_at(&path);
        self.state.freshness = self.published_freshness();
        let mut state = Vec::new();
        if previous != current {
            state.push(StateTransition::Freshness { path, previous, current });
        }
        if previous_index_state != self.state {
            state.push(StateTransition::IndexState {
                previous: previous_index_state,
                current: self.state,
            });
        }
        Ok((!state.is_empty()).then(|| {
            let effects = ExactConsequences { state, ..ExactConsequences::default() };
            self.publish_effects(next_clock, effects, Work::default(), true)
        }))
    }

    /// Close one reconciliation opened by [`Self::begin_reconcile`].
    ///
    /// `listed_incomplete` names the directories the pass listed in full, with no error
    /// inside them, that the index did not hold as complete when it listed them. Each is
    /// recorded as complete in this commit whether or not the whole pass completed, exactly
    /// as discovery's listing commit records the directories it lists, unless a producer
    /// invalidated or began verifying it after this pass started: that producer's own pass
    /// owns its listing now. A caller passes none when a conditional commit lost a race.
    pub(crate) fn finish_reconcile(
        &mut self,
        path: &Path,
        started_at: u64,
        complete: bool,
        listed_incomplete: &[PathBuf],
        failed_paths: &[PathBuf],
        errors: ReconcileErrors<'_>,
    ) -> crate::Result<ReconcileFinish> {
        self.finish_reconciles(&[ReconcileClose {
            path,
            started_at,
            complete,
            listed_incomplete,
            failed_paths,
            errors,
        }])
    }

    /// Close several reconciliations in one commit, each as [`Self::finish_reconcile`]
    /// closes one, in order.
    ///
    /// A refresh closes every pass it opened together, so a refresh that found nothing
    /// changed publishes its verification once rather than once per path. The commit's
    /// transitions are each pass's in turn, then one [`StateTransition::IndexState`] from
    /// the state before the first to the state after the last. `retry` is set when any pass
    /// must be retried.
    pub(crate) fn finish_reconciles(
        &mut self,
        closes: &[ReconcileClose<'_>],
    ) -> crate::Result<ReconcileFinish> {
        // Everything that can fail is checked before any pass is closed, so no state moves
        // without the commit that publishes it.
        let paths = closes
            .iter()
            .map(|close| canonical_relative_path(close.path))
            .collect::<crate::Result<Vec<_>>>()?;
        let next_clock = self.clock.checked_next().ok_or(crate::Error::ClockExhausted)?;
        let previous_index_state = self.state;
        let mut state = Vec::new();
        let mut retry = false;
        for (close, path) in closes.iter().zip(paths) {
            retry |= self.close_reconcile(path, close, &mut state);
        }
        if previous_index_state != self.state {
            state.push(StateTransition::IndexState {
                previous: previous_index_state,
                current: self.state,
            });
        }
        let commit = (!state.is_empty()).then(|| {
            let effects = ExactConsequences { state, ..ExactConsequences::default() };
            self.publish_effects(next_clock, effects, Work::default(), true)
        });
        Ok(ReconcileFinish { commit, retry })
    }

    /// Close one pass, appending its transitions, except the index state, to `state`.
    ///
    /// Returns whether the pass must be retried.
    fn close_reconcile(
        &mut self,
        path: PathBuf,
        close: &ReconcileClose<'_>,
        state: &mut Vec<StateTransition>,
    ) -> bool {
        let ReconcileClose {
            started_at, complete, listed_incomplete, failed_paths, errors, ..
        } = *close;
        let previous = self.freshness_at(&path);
        // Retired evidence is needed only until every older overlapping pass closes.
        let evidence = self.active_reconciles.get(&started_at).map_or_else(
            || ReconcileEvidence::Scopes(BTreeSet::new()),
            |active| active.evidence.clone(),
        );
        let superseded = match evidence {
            ReconcileEvidence::Scopes(scopes) => scopes,
            ReconcileEvidence::Retry => {
                self.active_root_reconciles.remove(&started_at);
                self.active_reconciles.remove(&started_at);
                self.compact_omitted_epochs();
                self.mark_unfresh(&path, Freshness::Partial);
                if self.state.coverage == Coverage::Complete {
                    self.state.coverage = Coverage::Partial(CoverageReason::Inaccessible);
                }
                self.state.freshness = self.published_freshness();
                self.retain_issue(Issue::provider_failure(
                    Some(&path),
                    "reconciliation interrupted by newer verification; retry this scope"
                        .to_string(),
                ));
                let current = self.freshness_at(&path);
                if previous != current {
                    state.push(StateTransition::Freshness { path, previous, current });
                }
                return true;
            }
        };
        let fully_superseded = superseded.iter().any(|newer| path.starts_with(newer));
        if errors.disproves_old && !fully_superseded {
            for (epoch, active) in &mut self.active_reconciles {
                if *epoch < started_at
                    && (active.path.starts_with(&path) || path.starts_with(&active.path))
                {
                    active.supersede(&path);
                }
            }
        }
        self.freshness_marks
            .make_mut()
            .retain(|marked, mark| !marked.starts_with(&path) || mark.epoch > started_at);
        if fully_superseded {
            self.active_root_reconciles.remove(&started_at);
            self.active_reconciles.remove(&started_at);
            self.compact_omitted_epochs();
            let current = self.freshness_at(&path);
            self.state.freshness = self.published_freshness();
            if self.state.coverage == Coverage::Partial(CoverageReason::Inaccessible) {
                self.state.freshness = Freshness::Partial;
            }
            if previous != current {
                state.push(StateTransition::Freshness { path, previous, current });
            }
            return false;
        }
        let still_owned =
            |candidate: &Path| !superseded.iter().any(|newer| candidate.starts_with(newer));
        // A pass over one spelling of a directory's control file, `.GITIGNORE` included,
        // verified that directory's control, which is recorded under its canonical path.
        let verified_control = crate::control::governing_control(&path);
        let in_scope = |control: &Path| {
            control.starts_with(&path) || verified_control.as_deref() == Some(control)
        };
        if errors.disproves_old {
            self.unreadable_control_paths
                .make_mut()
                .retain(|control| !in_scope(control) || !still_owned(control));
        }
        for error in errors.errors.iter().chain(errors.terminal) {
            if let Some(control) = crate::control::unreadable_control(&self.root_path, error)
                && in_scope(&control)
                && still_owned(&control)
            {
                self.unreadable_control_paths.make_mut().insert(control);
            }
        }
        // Each listed directory is recorded on its own listing, complete pass or not: the
        // walk names only those it listed in full with no error inside them, as discovery
        // decides per directory, and the caller passes none when a commit lost a race. A
        // directory another producer invalidated or began verifying after this pass
        // started is left to that producer's pass, so decide here, before this pass's own
        // partial mark below would read as such a newer claim.
        let recordable: Vec<&PathBuf> = listed_incomplete
            .iter()
            .filter(|directory| {
                directory.starts_with(&path)
                    && still_owned(directory)
                    && !self.freshness_marks.iter().any(|(marked, mark)| {
                        mark.epoch > started_at && directory.starts_with(marked)
                    })
            })
            .collect();
        let scoped_failures: Vec<&PathBuf> = failed_paths
            .iter()
            .filter(|failed| failed.starts_with(&path) && still_owned(failed))
            .collect();
        // If every failure in this scope was subsequently verified, the older
        // pass's remaining evidence is complete. Arbitration/resource refusals do
        // not qualify: their caller cannot disprove prior state.
        let complete = complete
            || (errors.disproves_old
                && failed_paths.iter().any(|failed| failed.starts_with(&path))
                && scoped_failures.is_empty()
                && errors.errors.iter().chain(errors.terminal).all(|error| {
                    Issue::from_error_under(&self.root_path, error)
                        .path
                        .is_some_and(|failed| !failed.starts_with(&path) || !still_owned(&failed))
                }));
        if errors.disproves_old && self.state.phase != LifecyclePhase::Failed {
            self.drop_disproven_issues(&path, started_at);
        }
        if errors.disproves_old
            && self.state.phase != LifecyclePhase::Failed
            && path.as_os_str().is_empty()
        {
            self.drop_disproven_omitted(started_at);
        }
        // Completeness describes this directory's own listing, not its descendants.
        // Withdraw old listing evidence at failures before publishing the partial pass.
        // Do not touch successful ancestors: readers compose only eligible descendants,
        // and an excluded failed child must not poison an otherwise complete subtree.
        if !complete && (!errors.errors.is_empty() || errors.terminal.is_some()) {
            let boundaries: Vec<_> = if scoped_failures.is_empty() {
                vec![(path.clone(), true)]
            } else {
                scoped_failures
                    .iter()
                    .map(|failed| {
                        let boundary = self.failed_listing_boundary(failed);
                        let subtree = boundary == **failed;
                        (boundary, subtree)
                    })
                    .collect()
            };
            for slot in 0..self.arena.len() {
                let Slot::Occupied(entry) = &self.arena[slot] else {
                    continue;
                };
                if !entry.kind.is_dir() || !entry.directory().children_complete {
                    continue;
                }
                let id = EntryId::at(slot, entry.generation);
                let Some(directory) = self.path_of(id) else {
                    continue;
                };
                if boundaries.iter().any(|(boundary, subtree)| {
                    directory == *boundary || (*subtree && directory.starts_with(boundary))
                }) && still_owned(&directory)
                    && !self.freshness_marks.iter().any(|(marked, mark)| {
                        mark.epoch > started_at && directory.starts_with(marked)
                    })
                {
                    self.set_directory_complete(id, false);
                    state.push(StateTransition::DirectoryIncomplete { path: directory });
                }
            }
        }
        // A complete older walk plus successful newer child verification still proves
        // the entire scope. A newer failed child must keep its own evidence and mark.
        let verified_scope = superseded.is_empty()
            || (complete
                && superseded.iter().all(|newer| self.freshness_at(newer) == Freshness::Fresh));
        if verified_scope && (complete || !scoped_failures.is_empty()) {
            // A sweep stat'd every entry beneath `path` except the precise failure paths,
            // which carry stronger `Partial` marks below. Record the successful interval
            // once rather than manufacturing millions of unchanged entry updates.
            let now = Self::now_unix_nanos();
            let verified = self.verified.make_mut();
            verified.retain(|(verified_path, _)| !verified_path.starts_with(&path));
            verified.push((path.clone(), now));
            if verified.len() > MAX_VERIFIED_INTERVALS {
                let excess = verified.len() - MAX_VERIFIED_INTERVALS;
                verified.sort_by_key(|(_, at)| *at);
                verified.drain(..excess);
            }
            state.push(StateTransition::Verified { path: path.clone() });
        }
        if complete {
            if path.as_os_str().is_empty() {
                if let Some(started) = self.active_root_reconciles.remove(&started_at) {
                    self.writing_pass_started_at_ns = started;
                }
                self.state.source = self.applying_source;
            }
        } else {
            if scoped_failures.is_empty() {
                self.mark_unfresh(&path, Freshness::Partial);
            } else {
                for failed in scoped_failures {
                    self.mark_unfresh(failed, Freshness::Partial);
                }
            }
            if !errors.errors.is_empty() || errors.terminal.is_some() {
                self.state.coverage = Coverage::Partial(CoverageReason::Inaccessible);
            }
            if path.as_os_str().is_empty() {
                if let Some(started) = self.active_root_reconciles.remove(&started_at) {
                    self.writing_pass_started_at_ns = started;
                }
                self.state.source = self.applying_source;
            }
        }
        // Retain this pass's failures at the epoch its `Partial` marks were just minted at,
        // not at `started_at`: a pass that began after this one and closes clean later
        // keeps the marks (minted after it began) and must keep the issues that explain
        // them, or a partial subtree would have no cause until the next root pass.
        // `started_at` is only this pass's own disproof threshold, applied above.
        for error in errors.errors.iter().chain(errors.terminal) {
            let issue = Issue::from_error_under(&self.root_path, error);
            if issue
                .path
                .as_deref()
                .is_none_or(|issue_path| issue_path.starts_with(&path) && still_owned(issue_path))
            {
                self.retain_issue(issue);
            }
        }
        for directory in recordable {
            let Some(id) = self.lookup(directory) else {
                continue;
            };
            if !self.set_directory_complete(id, true) {
                continue;
            }
            self.state.progress.directories_complete =
                self.state.progress.directories_complete.saturating_add(1);
            state.push(StateTransition::DirectoryComplete { path: directory.clone() });
        }

        // An observation gap still open says facts below it may be stale, which freshness
        // carries; it says nothing about which directories were listed, so it does not
        // hold coverage partial.
        if complete
            && self.state.coverage == Coverage::Partial(CoverageReason::Inaccessible)
            && !self.issues.iter().any(|issue| issue.kind != crate::IssueKind::ObservationGap)
            && self.state.issues.omitted == 0
            && self.arena.iter().all(|slot| {
                let Slot::Occupied(entry) = slot else {
                    return true;
                };
                entry.kind != EntryKind::Dir || entry.directory().children_complete
            })
        {
            self.state.coverage = Coverage::Complete;
        }

        let current = self.freshness_at(&path);
        self.state.freshness = self.published_freshness();
        if self.state.coverage == Coverage::Partial(CoverageReason::Inaccessible) {
            self.state.freshness = Freshness::Partial;
        }
        self.active_reconciles.remove(&started_at);
        self.compact_omitted_epochs();
        if previous != current {
            state.push(StateTransition::Freshness { path, previous, current });
        }
        false
    }

    /// When a completed reconciliation last covered this path, if one did.
    fn verified_at(&self, path: &Path) -> Option<i64> {
        self.verified
            .iter()
            .filter(|(covered, _)| path.starts_with(covered))
            .map(|(_, at)| *at)
            .max()
    }

    fn mark_unfresh(&mut self, path: &Path, state: Freshness) -> u64 {
        let epoch = self.next_freshness_epoch();
        self.freshness_marks.make_mut().insert(path.to_path_buf(), FreshnessMark { state, epoch });
        epoch
    }

    /// Mark the root at least `Stale` without downgrading an existing `Partial` mark (`A5`, `B6`).
    fn mark_root_at_least_stale(&mut self) {
        if self
            .freshness_marks
            .get(Path::new(""))
            .is_none_or(|mark| mark.state.rank() < Freshness::Stale.rank())
        {
            self.mark_unfresh(Path::new(""), Freshness::Stale);
        }
    }

    /// Mint the next freshness epoch, which orders passes and marks against each other.
    fn next_freshness_epoch(&mut self) -> u64 {
        self.freshness_epoch =
            self.freshness_epoch.checked_add(1).expect("freshness epoch exhausted");
        self.freshness_epoch
    }

    /// Current user-visible state for one path.
    ///
    /// Conditional producers should capture [`Self::expectation`] so ABA and structural
    /// races cannot return to the same visible state unnoticed.
    pub fn path_state(&self, path: &Path) -> PathState {
        let Some(id) = self.lookup(path) else {
            return PathState::Absent;
        };
        let entry = self.entry(id);
        PathState::Present { kind: entry.kind, attrs: entry.attrs }
    }

    /// Conditional baseline with target and nearest-ancestor ABA protection.
    pub fn expectation(&self, path: &Path) -> PathExpectation {
        let entry = self.entry_identity(path);
        PathExpectation::new(
            self.path_state(path),
            entry,
            entry.is_none().then(|| self.absence_guard_identity(path)).flatten(),
        )
    }

    pub(crate) fn relaxed_expectation(&self, path: &Path) -> PathExpectation {
        PathExpectation::new(self.path_state(path), self.entry_identity(path), None)
    }

    /// Set the initial observation state on a freshly constructed opened root when
    /// test-only `discovery_disabled` bypasses `DiscoveryTransition::Begin`.
    #[cfg(all(feature = "watch", test))]
    pub(crate) fn set_initial_observation(&mut self, observation: ObservationState) {
        self.state.observation = observation;
    }

    /// Exact commits applied since `clock`, oldest first.
    pub fn since(&self, clock: Clock) -> Since {
        let start = self.journal.partition_point(|entry| entry.commit.clock <= clock);
        let commits: Vec<Commit> =
            self.journal.range(start..).map(|entry| entry.commit.clone()).collect();
        Since {
            commits,
            clock: self.clock,
            state: self.state,
            truncated: clock < self.journal_floor,
        }
    }

    /// Borrowed-journal cut after `after`, capped at `max_commits`, with exact
    /// `(cut_clock, cut_state)` at the last included commit and zero tail cloning.
    pub(crate) fn poll_journal(
        &self,
        after: Clock,
        max_commits: Option<std::num::NonZeroU32>,
        detail: ChangeDetail,
    ) -> JournalPoll {
        if after < self.journal_floor {
            return JournalPoll {
                head_clock: self.clock,
                head_state: self.state,
                cut_clock: self.clock,
                cut_state: self.state,
                outcome: JournalPollOutcome::Truncated,
                commits_visited: 0,
                commits_returned: 0,
            };
        }
        let start = self.journal.partition_point(|entry| entry.commit.clock <= after);
        if start >= self.journal.len() {
            return JournalPoll {
                head_clock: self.clock,
                head_state: self.state,
                cut_clock: self.clock,
                cut_state: self.state,
                outcome: JournalPollOutcome::Idle,
                commits_visited: 0,
                commits_returned: 0,
            };
        }
        let available = self.journal.len() - start;
        let take = match max_commits {
            Some(limit) => available.min(usize::try_from(limit.get()).unwrap_or(usize::MAX)),
            None => available,
        };
        let end = start + take;
        let first = &self.journal[start];
        let last = &self.journal[end - 1];
        let count = u64::try_from(take).unwrap_or(u64::MAX);
        let impact = if take == 1 {
            first.commit.impact.clone()
        } else {
            let mut accumulator = crate::engine_contract::ImpactAccumulator::default();
            for entry in self.journal.range(start..end) {
                accumulator.fold(&entry.commit.impact);
            }
            accumulator.finish()
        };
        match detail {
            ChangeDetail::Commits => {
                let commits =
                    self.journal.range(start..end).map(|entry| entry.commit.clone()).collect();
                JournalPoll {
                    head_clock: self.clock,
                    head_state: self.state,
                    cut_clock: last.commit.clock,
                    cut_state: last.state_after,
                    outcome: JournalPollOutcome::Changes { commits, impact },
                    commits_visited: count,
                    commits_returned: count,
                }
            }
            ChangeDetail::Impact => JournalPoll {
                head_clock: self.clock,
                head_state: self.state,
                cut_clock: last.commit.clock,
                cut_state: last.state_after,
                outcome: JournalPollOutcome::ImpactOnly {
                    first_clock: first.commit.clock,
                    last_clock: last.commit.clock,
                    commit_count: count,
                    impact,
                },
                commits_visited: count,
                commits_returned: 0,
            },
        }
    }

    /// Fold the bounded [`Impact`] across `(after, self.clock]` without cloning commits.
    pub(crate) fn impact_since(&self, after: Clock) -> Impact {
        if after < self.journal_floor {
            return Impact::full_reset();
        }
        let start = self.journal.partition_point(|entry| entry.commit.clock <= after);
        let remaining = self.journal.len().saturating_sub(start);
        if remaining == 0 {
            return Impact::default();
        }
        if remaining == 1 {
            return self.journal[start].commit.impact.clone();
        }
        let mut accumulator = crate::engine_contract::ImpactAccumulator::default();
        for entry in self.journal.range(start..) {
            accumulator.fold(&entry.commit.impact);
        }
        accumulator.finish()
    }

    /// Take the subtrees that producers escalated for re-scan.
    ///
    /// The caller is expected to hand these to the scan layer, which turns them back
    /// into precise commits. Escalation is closed-loop: draining this list without
    /// re-scanning is what makes an index silently diverge.
    pub fn take_pending_invalidations(&mut self) -> Vec<(PathBuf, InvalidateReason)> {
        std::mem::take(&mut self.pending_invalidations)
    }

    /// Put unresolved invalidations back without minting a second public change.
    pub(crate) fn restore_pending_invalidations(
        &mut self,
        invalidations: Vec<(PathBuf, InvalidateReason)>,
    ) {
        self.pending_invalidations.extend(invalidations);
    }

    /// Look up an entry id by path relative to the root.
    pub fn lookup(&self, path: &Path) -> Option<EntryId> {
        let mut current = EntryId::ROOT;
        for part in normalize(path)? {
            current = self.child(current, part)?;
        }
        Some(current)
    }

    /// Resolve `path` in a single zero-allocation root-to-leaf walk, classifying a missing
    /// path as [`LookupOutcome::KnownAbsent`] whenever a complete parent directory omits the
    /// next component or an intermediate ancestor is not a directory (`C4`).
    pub(crate) fn lookup_or_known_absent(&self, path: &Path) -> LookupOutcome {
        let mut current = EntryId::ROOT;
        for component in path.components() {
            let part = match component {
                Component::Normal(part) => part,
                Component::CurDir => continue,
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return LookupOutcome::Unknown;
                }
            };
            let entry = self.entry(current);
            if entry.kind != EntryKind::Dir {
                return LookupOutcome::KnownAbsent;
            }
            let Some(next) = self.child(current, part) else {
                return if entry.directory().children_complete {
                    LookupOutcome::KnownAbsent
                } else {
                    LookupOutcome::Unknown
                };
            };
            current = next;
        }
        LookupOutcome::Present(current)
    }

    /// Direct child lookup from an already-resolved parent [`EntryId`].
    pub(crate) fn child_of(&self, parent: EntryId, name: &OsStr) -> Option<EntryId> {
        self.child(parent, name)
    }

    /// Owned, self-describing roll-up state for a directory by relative path.
    /// The empty path is the root.
    pub fn rollup(&self, path: &Path) -> Option<RollUp> {
        let id = self.lookup(path)?;
        let entry = self.entry(id);
        entry.kind.is_dir().then(|| self.named_rollup(&entry.rollup().all))
    }

    /// Both fixed aggregate partitions for a directory by relative path.
    ///
    /// `Ok(None)` when the path is absent or not a directory.
    ///
    /// # Errors
    ///
    /// [`crate::Error::ControlStateNotObserved`] when the index did not observe control
    /// state, whatever the path, as [`Self::partition_total`] refuses.
    pub fn partition_rollup(&self, path: &Path) -> crate::Result<Option<PartitionRollUp>> {
        self.require_observed_controls()?;
        Ok(self
            .lookup(path)
            .map(|id| self.entry(id))
            .filter(|entry| entry.kind.is_dir())
            .map(|entry| self.named_partitions(entry.rollup())))
    }

    /// Both constant-size aggregate partitions for a directory.
    ///
    /// `Ok(None)` when the path is absent or not a directory.
    ///
    /// # Errors
    ///
    /// [`crate::Error::ControlStateNotObserved`] when the index did not observe control
    /// state, whatever the path, as [`Self::partition_total`] refuses.
    pub fn partition_rollup_summary(
        &self,
        path: &Path,
    ) -> crate::Result<Option<PartitionRollUpSummary>> {
        self.require_observed_controls()?;
        Ok(self
            .lookup(path)
            .map(|id| self.entry(id))
            .filter(|entry| entry.kind.is_dir())
            .map(|entry| partition_summary(entry.rollup())))
    }

    /// Whether a live entry is ignored, for the opened-root tree projection, without the
    /// observation check [`Self::is_ignored`] makes.
    ///
    /// An opened root always observes control state, so the retained bit is the exact
    /// classification; the assertion checks that invariant where it is cheap to.
    pub(crate) fn opened_is_ignored(&self, id: EntryId) -> bool {
        debug_assert!(self.observes_controls(), "an opened root observes control state");
        self.entry(id).ignored
    }

    /// What an opened-root selection reads about one live entry besides its path: its
    /// kind, attributes, and ignored state, without building its row.
    pub(crate) fn selection_facts_of(&self, id: EntryId) -> (EntryKind, &Attrs, bool) {
        let entry = self.entry(id);
        (entry.kind, &entry.attrs, entry.ignored)
    }

    /// Capture one retained entry, optionally computing 0-based `ignored_from` provenance.
    #[cfg(test)]
    pub(crate) fn entry_value_with_ignored_from(
        &self,
        path: &Path,
        include_ignored_from: bool,
    ) -> Option<crate::EntryValue> {
        let id = self.lookup(path)?;
        Some(self.entry_value_at_with_ignored_from(
            id,
            path.to_path_buf(),
            crate::opened::read::portable_path(path),
            include_ignored_from,
        ))
    }

    #[cfg(test)]
    pub(crate) fn entry_value(&self, path: &Path) -> Option<crate::EntryValue> {
        self.entry_value_with_ignored_from(path, false)
    }

    /// One retained entry's row, from the native path and portable spelling the caller
    /// already holds, so neither is copied or derived again.
    pub(crate) fn entry_value_at_with_ignored_from(
        &self,
        id: EntryId,
        path: PathBuf,
        portable_path: crate::PortablePath,
        include_ignored_from: bool,
    ) -> crate::EntryValue {
        let entry = self.entry(id);
        let ignored_from = include_ignored_from.then(|| self.ignored_from_of(id));
        crate::EntryValue {
            classification: (entry.kind == EntryKind::File)
                .then(|| self.types.classify_name(path.file_name().unwrap_or_default())),
            path,
            portable_path,
            kind: entry.kind,
            attrs: entry.attrs,
            ignored: entry.ignored,
            ignored_from,
            rollup: entry.kind.is_dir().then(|| partition_summary(entry.rollup())),
            children_complete: entry.kind.is_dir().then(|| entry.directory().children_complete),
        }
    }

    /// Compute opt-in 0-based `ignored_from` provenance for retained entry `id`.
    ///
    /// On the fast path (all governing `.gitignore` files read and admitted), walks upward
    /// along retained parent pointers with zero heap allocations and returns the 0-based
    /// index of the first effectively ignored component (including the entry itself). When
    /// governing rules were not observed or an earlier directory had a refused or
    /// unreadable `.gitignore` before any ignored component was reached, returns
    /// [`crate::IgnoredFrom::Unknown`].
    pub(crate) fn ignored_from_of(&self, id: EntryId) -> crate::IgnoredFrom {
        if !self.observes_controls() {
            return crate::IgnoredFrom::Unknown;
        }
        if id == EntryId::ROOT {
            return crate::IgnoredFrom::NotIgnored;
        }
        if self.all_controls_known() {
            let mut depth = 0_u32;
            let mut shallowest_from_leaf: Option<u32> = None;
            let mut current = Some(id);
            while let Some(node) = current {
                if node == EntryId::ROOT {
                    break;
                }
                let entry = self.entry(node);
                if entry.ignored {
                    shallowest_from_leaf = Some(depth);
                }
                depth = depth.saturating_add(1);
                current = entry.parent;
            }
            return match shallowest_from_leaf {
                Some(from_leaf) => crate::IgnoredFrom::Depth(depth - 1 - from_leaf),
                None => crate::IgnoredFrom::NotIgnored,
            };
        }
        let mut chain = Vec::new();
        let mut current = Some(id);
        while let Some(node) = current {
            if node == EntryId::ROOT {
                break;
            }
            chain.push(node);
            current = self.entry(node).parent;
        }
        chain.reverse();
        let mut parent_path = PathBuf::new();
        for (depth, &node) in chain.iter().enumerate() {
            if !self.controls_known_in(&parent_path) {
                return crate::IgnoredFrom::Unknown;
            }
            let entry = self.entry(node);
            if entry.ignored {
                return crate::IgnoredFrom::Depth(u32::try_from(depth).unwrap_or(u32::MAX));
            }
            parent_path.push(entry.name());
        }
        crate::IgnoredFrom::NotIgnored
    }

    pub(crate) fn portable_children(&self, path: &Path) -> Option<&PortableChildren> {
        self.serving.as_ref()?.portable_children.get(path)
    }

    pub(crate) fn portable_entries(&self) -> &BTreeMap<crate::PortablePath, EntryId> {
        &self.serving.as_ref().expect("opened-root reads require serving indexes").portable_entries
    }

    #[cfg(test)]
    pub(crate) const fn serving_indexes_enabled(&self) -> bool {
        self.serving.is_some()
    }

    fn insert_serving_entry(&mut self, path: &Path, kind: EntryKind, attrs: Attrs, id: EntryId) {
        if path.as_os_str().is_empty() || self.serving.is_none() {
            return;
        }
        let file = (kind == EntryKind::File).then(|| {
            (self.classify(path).file_type, self.entry(id).ignored, self.entry(id).parent)
        });
        let arena = &self.arena;
        let Some(serving) = self.serving.as_mut() else {
            return;
        };
        if let Some((file_type, ignored, parent)) = file {
            let semantic = serving.intern_semantic(file_type.as_str());
            let mut ancestor = parent;
            while let Some(directory) = ancestor {
                serving
                    .semantic_by_directory
                    .entry(directory)
                    .or_default()
                    .merge_file(semantic, attrs, ignored);
                ancestor = retained_parent(arena, directory);
            }
        }
        let portable = crate::opened::read::portable_path(path);
        serving.portable_entries.insert(portable, id);
        let parent = path.parent().unwrap_or_else(|| Path::new(""));
        let Some(name) = path.file_name().map(crate::opened::read::portable_component) else {
            return;
        };
        // Avoid allocating a `PathBuf` per file when the parent directory is already keyed.
        let children = if let Some(children) = serving.portable_children.get_mut(parent) {
            children
        } else {
            serving.portable_children.entry(parent.to_path_buf()).or_default()
        };
        if kind.is_dir() {
            children.directories.insert(name, id);
        } else {
            children.nondirectories.insert(name, id);
        }
    }

    fn remove_serving_entry(&mut self, path: &Path, kind: EntryKind) {
        if path.as_os_str().is_empty() {
            return;
        }
        let Some(serving) = self.serving.as_mut() else {
            return;
        };
        let portable = crate::opened::read::portable_path(path);
        serving.portable_entries.remove(&portable);
        let parent = path.parent().unwrap_or_else(|| Path::new(""));
        let remove_parent = if let Some(children) = serving.portable_children.get_mut(parent) {
            if let Some(name) = path.file_name().map(crate::opened::read::portable_component) {
                if kind.is_dir() {
                    children.directories.remove(&name);
                } else {
                    children.nondirectories.remove(&name);
                }
            }
            children.directories.is_empty() && children.nondirectories.is_empty()
        } else {
            false
        };
        if remove_parent {
            serving.portable_children.remove(parent);
        }
        if kind.is_dir() {
            serving.portable_children.remove(path);
        }
    }

    fn remove_serving_file_semantics(&mut self, path: &Path, id: EntryId, attrs: Attrs) {
        // Only a regular file is interned and tallied (`insert_serving_entry`). A symlink
        // or special entry of the same classification would otherwise find a real file's
        // type and subtract from its tally, or find none and panic under the write guard.
        if self.serving.is_none() || self.entry(id).kind != EntryKind::File {
            return;
        }
        let file_type = self.classify(path).file_type;
        let ignored = self.entry(id).ignored;
        let parent = self.entry(id).parent;
        let arena = &self.arena;
        let serving = self.serving.as_mut().expect("checked above");
        let semantic = *serving
            .semantic_ids
            .get(file_type.as_str())
            .expect("every served file has an interned semantic type");
        let mut empty = Vec::new();
        let mut ancestor = parent;
        while let Some(directory) = ancestor {
            let partition = serving
                .semantic_by_directory
                .get_mut(&directory)
                .expect("every served file contributes to every ancestor");
            partition.unmerge_file(semantic, attrs, ignored);
            if partition.is_empty() {
                empty.push(directory);
            }
            ancestor = retained_parent(arena, directory);
        }
        for ancestor in empty {
            serving.semantic_by_directory.remove(&ancestor);
        }
        serving.release_semantic(semantic, 1);
    }

    fn remove_serving_subtree_semantics(&mut self, root: EntryId, path: &Path) {
        if self.serving.is_none() {
            return;
        }
        match self.entry(root).kind {
            EntryKind::File => {
                let attrs = self.entry(root).attrs;
                self.remove_serving_file_semantics(path, root, attrs);
            }
            EntryKind::Dir => {
                let parent = self.entry(root).parent;
                let mut stack = vec![root];
                let mut directories = Vec::new();
                while let Some(id) = stack.pop() {
                    let entry = self.entry(id);
                    if !entry.kind.is_dir() {
                        continue;
                    }
                    directories.push(id);
                    stack.extend(self.child_ids(id));
                }
                let arena = &self.arena;
                let serving = self.serving.as_mut().expect("checked above");
                let contribution =
                    serving.semantic_by_directory.get(&root).cloned().unwrap_or_default();
                let mut empty = Vec::new();
                if !contribution.is_empty() {
                    let mut ancestor = parent;
                    while let Some(directory) = ancestor {
                        let partition = serving
                            .semantic_by_directory
                            .get_mut(&directory)
                            .expect("a semantic subtree contributes to every ancestor");
                        partition.unmerge_subtree(&contribution);
                        if partition.is_empty() {
                            empty.push(directory);
                        }
                        ancestor = retained_parent(arena, directory);
                    }
                }
                for ancestor in empty {
                    serving.semantic_by_directory.remove(&ancestor);
                }
                for directory in directories {
                    serving.semantic_by_directory.remove(&directory);
                }
                for (semantic, tally) in contribution.all {
                    serving.release_semantic(semantic, tally.files);
                }
            }
            EntryKind::Symlink | EntryKind::Other => {}
        }
    }

    fn move_serving_file_partition(
        &mut self,
        path: &Path,
        id: EntryId,
        previous_ignored: bool,
        current_ignored: bool,
    ) {
        if previous_ignored == current_ignored
            || self.serving.is_none()
            || self.entry(id).kind != EntryKind::File
        {
            return;
        }
        let file_type = self.classify(path).file_type;
        let attrs = self.entry(id).attrs;
        let parent = self.entry(id).parent;
        let arena = &self.arena;
        let serving = self.serving.as_mut().expect("checked above");
        let semantic = *serving
            .semantic_ids
            .get(file_type.as_str())
            .expect("every served file has an interned semantic type");
        let mut ancestor = parent;
        while let Some(directory) = ancestor {
            let partition = serving
                .semantic_by_directory
                .get_mut(&directory)
                .expect("every served file contributes to every ancestor");
            partition.move_partition(semantic, attrs, current_ignored);
            ancestor = retained_parent(arena, directory);
        }
    }

    /// Attributes for any entry, by relative path.
    pub fn attrs(&self, path: &Path) -> Option<&Attrs> {
        Some(&self.entry(self.lookup(path)?).attrs)
    }

    /// Kind of an entry, by relative path.
    pub fn kind(&self, path: &Path) -> Option<EntryKind> {
        Some(self.entry(self.lookup(path)?).kind)
    }

    /// Effective fixed-control classification for one retained entry.
    ///
    /// `Ok(Some(ignored))` when a retained entry's governing controls are known;
    /// `Ok(None)` for a missing entry or one below a refused control source.
    ///
    /// # Errors
    ///
    /// [`crate::Error::ControlStateNotObserved`] when the index was built without
    /// observing control state, whatever the path. Every entry of such an index carries
    /// "not ignored" only because no rule was read, so that answer would be silently
    /// wrong for a tree that has a `.gitignore`.
    pub fn is_ignored(&self, path: &Path) -> crate::Result<Option<bool>> {
        self.require_observed_controls()?;
        Ok(self.ignored_classification(path))
    }

    /// Known ignore classification of a retained path, or `None` when unavailable.
    ///
    /// A refusal may hide an ignore or a negation. Its descendants cannot be counted
    /// as known members of either population.
    pub fn ignored_classification(&self, path: &Path) -> Option<bool> {
        let id = self.lookup(path)?;
        self.ignored_classification_of(path, id)
    }

    /// Classification for a retained entry whose handle the caller already has.
    pub(crate) fn ignored_classification_of(&self, path: &Path, id: EntryId) -> Option<bool> {
        if !self.observes_controls() || !self.control_classification_known(path) {
            return None;
        }
        self.try_entry(id).map(|entry| entry.ignored)
    }

    pub(crate) fn control_classification_known(&self, path: &Path) -> bool {
        path.parent().is_none_or(|directory| self.controls_known_in(directory))
    }

    /// Whether the entries directly in `directory` have a known ignore classification, as
    /// [`Self::ignored_classification_of`] decides it for each of them: it depends on
    /// their parent alone, so it is also what a folded tally of them may state
    /// ([`FoldedFiles::ignored`]).
    #[cfg(test)]
    pub(crate) fn children_classification_known(&self, directory: &Path) -> bool {
        self.observes_controls() && self.controls_known_in(directory)
    }

    /// Whether every control file in this index was admitted and read, so every directory
    /// has a known child ignore classification without per-directory ancestor checks.
    #[cfg(test)]
    pub(crate) fn all_controls_known(&self) -> bool {
        self.observes_controls()
            && self.controls.refused_len() == 0
            && self.unreadable_control_paths.is_empty()
    }

    /// Whether every control file that governs the entries in `directory` was admitted
    /// and read: none was refused, and none could not be read.
    fn controls_known_in(&self, directory: &Path) -> bool {
        self.controls.children_classification_known(directory)
            && (self.unreadable_control_paths.is_empty()
                || !directory.ancestors().any(|ancestor| {
                    self.unreadable_control_paths
                        .iter()
                        .any(|control| control.parent() == Some(ancestor))
                }))
    }

    /// Whether ignored classification is known throughout this retained subtree.
    pub fn ignored_classification_complete_below(&self, path: &Path) -> bool {
        self.observes_controls()
            && self.controls.classification_known(path)
            && !self.unreadable_control_paths.iter().any(|control| {
                control.starts_with(path)
                    || path
                        .parent()
                        .into_iter()
                        .flat_map(Path::ancestors)
                        .any(|directory| control.parent() == Some(directory))
            })
            && !self.controls.refusals().any(|refusal| {
                refusal.path.starts_with(path)
                    || path
                        .parent()
                        .into_iter()
                        .flat_map(Path::ancestors)
                        .any(|directory| refusal.path.parent() == Some(directory))
            })
    }

    /// Borrow direct children of a directory as `(name, id)` pairs in name order.
    ///
    /// The iterator borrows this owned index and allocates nothing.
    pub fn children(
        &self,
        path: &Path,
    ) -> Option<impl DoubleEndedIterator<Item = (&OsStr, EntryId)> + ExactSizeIterator + '_> {
        let id = self.lookup(path)?;
        let entry = self.entry(id);
        entry.kind.is_dir().then(|| IndexChildren::new(&self.arena, entry))
    }

    /// Borrow direct children of an entry id as `(name, id)` pairs in name order.
    ///
    /// Returns `None` for a stale handle. A live non-directory returns an empty iterator.
    pub fn children_of(
        &self,
        id: EntryId,
    ) -> Option<impl DoubleEndedIterator<Item = (&OsStr, EntryId)> + ExactSizeIterator + '_> {
        Some(IndexChildren::new(&self.arena, self.try_entry(id)?))
    }

    /// Reconstruct an entry's path relative to the root by walking parent pointers.
    ///
    /// One allocation, the path itself, sized before it is filled: the names are gathered
    /// leaf to root on the stack, which holds `PATH_OF_INLINE_DEPTH` of them before a
    /// deeper path spills to the heap. Collecting them into a vector and the path into a
    /// growing buffer cost three to five allocations a row on every opened read.
    pub fn path_of(&self, id: EntryId) -> Option<PathBuf> {
        let mut inline = [OsStr::new(""); PATH_OF_INLINE_DEPTH];
        let mut spilled: Vec<&OsStr> = Vec::new();
        let (mut depth, mut bytes) = (0_usize, 0_usize);
        let mut current = Some(id);
        while let Some(node) = current {
            let entry = self.try_entry(node)?;
            if entry.parent.is_some() {
                let name = entry.name();
                if let Some(slot) = inline.get_mut(depth) {
                    *slot = name;
                } else {
                    if spilled.is_empty() {
                        spilled.extend_from_slice(&inline);
                    }
                    spilled.push(name);
                }
                depth += 1;
                bytes += name.len();
            }
            current = entry.parent;
        }
        let names = if spilled.is_empty() { &inline[..depth] } else { spilled.as_slice() };
        // One separator between each pair of names.
        let mut path = PathBuf::with_capacity(bytes + depth.saturating_sub(1));
        for name in names.iter().rev() {
            path.push(name);
        }
        Some(path)
    }

    /// Owned, self-describing roll-up state for an entry id, if it is a directory.
    pub fn rollup_of(&self, id: EntryId) -> Option<RollUp> {
        let entry = self.try_entry(id)?;
        entry.kind.is_dir().then(|| self.named_rollup(&entry.rollup().all))
    }

    /// The newest modification time among a live directory's descendant regular files,
    /// or `None` when it has none or `id` is not a live directory.
    ///
    /// The roll-up's files-only recency without copying the rest of the roll-up. In a
    /// folded index it covers the files the walk counted without keeping as entries, which
    /// is why a reader of activity takes it rather than only the files it can list.
    #[cfg(test)]
    pub(crate) fn newest_file_of(&self, id: EntryId) -> Option<Times> {
        let entry = self.try_entry(id)?;
        if !entry.kind.is_dir() {
            return None;
        }
        let rollup = &entry.rollup().all;
        (rollup.files > 0).then_some(Times {
            modified: rollup.newest_mtime_ns,
            changed: rollup.newest_changed_ns,
        })
    }

    /// The newest time on each clock among every entry beneath a live directory, of any
    /// kind, or `None` when nothing lies beneath it or `id` is not a live directory.
    ///
    /// Maintained with the roll-up, so it costs a field read. It counts directories by
    /// their own time, symlinks and other entries, and in a folded index the files the
    /// walk counted without keeping. The directory's own time is not part of it: whether
    /// that counts is the reader's rule, since a report root's never does.
    pub(crate) fn newest_activity_below(&self, id: EntryId) -> Option<Times> {
        let entry = self.try_entry(id)?;
        entry
            .kind
            .is_dir()
            .then(|| entry.rollup().newest_activity)
            .filter(|&newest| newest != NO_ACTIVITY)
    }

    /// The directory below the root, least by path, that this index entered and whose
    /// device and inode `wanted` accepts, with what `wanted` returned for it.
    ///
    /// Entered: something beneath it was counted, so its newest activity is known. A
    /// directory the walk listed and did not descend into, at the scan depth or across a
    /// filesystem boundary, has nothing counted beneath it and is never returned. A report
    /// over several roots asks this of each root's index, for a directory that is another
    /// root reached through an alias ([`crate::query::Roots::resolve`]); an index without
    /// device and inode numbers, as off Unix, holds none to accept.
    pub(crate) fn entered_directory_with<T>(
        &self,
        wanted: impl Fn((u64, u64)) -> Option<T>,
    ) -> Option<(T, PathBuf)> {
        self.entered_directory_where(wanted, |_, _| true)
    }

    /// [`Self::entered_directory_with`], keeping only a directory `confirmed` accepts, given
    /// what `wanted` returned for it and its path under the root.
    ///
    /// `confirmed` is asked only of a directory that would be the least so far, so a caller
    /// that checks each against the filesystem pays for few.
    pub(crate) fn entered_directory_where<T>(
        &self,
        wanted: impl Fn((u64, u64)) -> Option<T>,
        confirmed: impl Fn(&T, &Path) -> bool,
    ) -> Option<(T, PathBuf)> {
        let mut least: Option<(T, PathBuf)> = None;
        for (slot, cell) in self.arena.iter().enumerate() {
            let Slot::Occupied(entry) = cell else { continue };
            if entry.kind != EntryKind::Dir || entry.parent.is_none() {
                continue;
            }
            let identity = (entry.attrs.dev, entry.attrs.inode);
            if identity == (0, 0) {
                continue;
            }
            let Some(found) = wanted(identity) else { continue };
            let id = EntryId::at(slot, entry.generation);
            if self.newest_activity_below(id).is_none() {
                continue;
            }
            let Some(path) = self.path_of(id) else { continue };
            if least.as_ref().is_none_or(|(_, held)| path < *held) && confirmed(&found, &path) {
                least = Some((found, path));
            }
        }
        least
    }

    /// Whether this index was built by the transient tree tier and keeps only some of the
    /// files it walked ([`Self::folded_children`]).
    ///
    /// Such an index answers the one tree report its plan made it for, and nothing else:
    /// a flat inventory, extension tallies, or a snapshot of it would omit the files it
    /// folded. It is unreachable from every route that returns, persists, or mutates an
    /// index, which assert as much. Subtree measurements over it (a tree of an incomplete
    /// walk takes them) are exact only in which subtrees are complete, the one part a tree
    /// reads: completeness is a property of directories, all of which it keeps.
    pub(crate) const fn is_folded(&self) -> bool {
        self.folded.is_some()
    }

    /// The files a folded index counted directly in directory `id` without keeping them,
    /// or `None` where it kept every one, which is always in an index that keeps every
    /// file. The one reader of that tally: a tree states them as rows its share threshold
    /// omits.
    #[cfg(test)]
    pub(crate) fn folded_children(&self, id: EntryId) -> Option<FoldedFiles> {
        let folded = self.folded.as_ref()?;
        self.try_entry(id)?;
        folded.get(id.idx()).copied().filter(|folded| folded.files > 0)
    }

    /// Attributes for an entry id, or `None` when the handle is stale.
    pub fn attrs_of(&self, id: EntryId) -> Option<&Attrs> {
        Some(&self.try_entry(id)?.attrs)
    }

    /// Kind for an entry id, or `None` when the handle is stale.
    pub fn kind_of(&self, id: EntryId) -> Option<EntryKind> {
        Some(self.try_entry(id)?.kind)
    }

    /// Name for an entry id. The root's name is empty; stale handles return `None`.
    pub fn name_of(&self, id: EntryId) -> Option<&OsStr> {
        Some(&self.try_entry(id)?.name)
    }

    /// Sparse content tier, when analysis has been enabled.
    pub fn content(&self) -> Option<&ContentIndex> {
        self.content.as_deref()
    }

    /// Precomputed content rollup for one relative directory.
    pub fn content_rollup(&self, path: &Path) -> Option<&ContentRollUp> {
        self.content()?.rollup(path)
    }

    /// The analyzer set this index's content tier holds records for, or
    /// [`AnalysisSet::NONE`] when it holds no content tier.
    pub fn content_set(&self) -> AnalysisSet {
        self.content().and_then(ContentIndex::profile).unwrap_or(AnalysisSet::NONE)
    }

    /// Whether the retained content tier lacks a record for any admitted regular file.
    ///
    /// Every requested analyzer records a coverage outcome, including binary, invalid
    /// UTF-8, and unsupported files. A count mismatch therefore means analysis is still
    /// pending, while deleting a file removes both its entry and its content record.
    #[cfg(test)]
    pub(crate) fn content_has_pending(&self, profile: AnalysisSet) -> bool {
        if !profile.is_enabled() {
            return false;
        }
        let wanted = self.content_identity(profile);
        let Some(content) = self.content().and_then(|content| content.admit(&wanted)) else {
            return true;
        };
        if self.scope.population == crate::query::IgnoredEntries::Include {
            return u64::try_from(content.len()).unwrap_or(u64::MAX)
                < self.entry(EntryId::ROOT).rollup().files;
        }
        // Narrow populations retain control files for reconciliation and unknown
        // files until their governing rules can be verified. Neither is an analysis
        // candidate, so comparing against all retained regular files would make a
        // complete analysis look perpetually partial.
        let mut pending = false;
        self.for_each_analysis_file(profile, |_, _, attrs, path| {
            pending |=
                content.file(&path).is_none_or(|record| record.fingerprint != attrs.fingerprint());
        });
        pending
    }

    /// The content tier identity this index gives records of `analysis`: its own entry tier,
    /// which holds its type rules, the analyzer set, and the analyzers' versions and options.
    pub fn content_identity(&self, analysis: AnalysisSet) -> crate::ContentTierIdentity {
        crate::ContentTierIdentity::for_request(
            crate::EntryTierIdentity::of_scope(self.scope),
            analysis,
        )
    }

    /// Prepare the content tier to hold records of `request`'s identity, clearing it when
    /// it holds any other.
    pub(crate) fn prepare_content_analysis(&mut self, request: crate::content::AnalysisRequest) {
        if !request.profile.is_enabled() {
            return;
        }
        let identity = self.content_identity(request.profile);
        Arc::make_mut(self.content.get_or_insert_with(|| Arc::new(ContentIndex::default())))
            .prepare(identity);
    }

    pub(crate) fn set_content_tier_state(
        &mut self,
        source: Source,
        freshness: Freshness,
        observed_at_ns: Option<i64>,
    ) {
        if let Some(content) = self.content.as_mut() {
            Arc::make_mut(content).set_state(crate::content::ContentTierState {
                source,
                freshness,
                observed_at_ns,
            });
        }
    }

    /// Capture every regular-file analysis candidate without retaining a lock or entry
    /// borrow across filesystem I/O.
    ///
    /// Crate-private until the request model (P1.3) decides whether an out-of-crate
    /// analyzer is a supported surface (`fdu-5upj`). A caller outside the crate cannot
    /// prepare the content tier, so every result it produced would commit as
    /// [`AnalysisApplyOutcome::Stale`]; [`analyze_index`] is the entry that works.
    ///
    /// [`analyze_index`]: crate::content::analyze_index
    #[cfg(test)]
    pub(crate) fn analysis_candidates(&self, profile: AnalysisSet) -> Vec<AnalysisCandidate> {
        let root_files = self.entry(EntryId::ROOT).rollup().files;
        let mut candidates = Vec::with_capacity(usize::try_from(root_files).unwrap_or(0));
        self.walk_analysis_files(
            profile,
            &mut AnalysisWalk::start(),
            |id, revision, attrs, relative_path| {
                candidates.push(self.analysis_candidate(id, revision, attrs, relative_path));
                true
            },
        );
        candidates
    }

    fn analysis_candidate(
        &self,
        entry_id: EntryId,
        revision: u64,
        attrs: Attrs,
        relative_path: PathBuf,
    ) -> AnalysisCandidate {
        // Only outcomes of this very file revision are joined to the read: a staged record
        // of another fingerprint describes other bytes.
        let cached = self
            .content()
            .and_then(|content| content.staged(&relative_path))
            .filter(|partial| partial.fingerprint == attrs.fingerprint())
            .cloned();
        AnalysisCandidate {
            entry_id,
            revision,
            absolute_path: self.root_path.join(&relative_path),
            classification: self.classify(&relative_path),
            relative_path,
            attrs,
            cached,
        }
    }

    /// Capture a regular-file identity for an explicit graph read. Metric outcomes
    /// neither suppress this candidate nor become inputs to its verified source read.
    pub(crate) fn graph_source_candidate(
        &self,
        id: EntryId,
        relative_path: &Path,
    ) -> Option<AnalysisCandidate> {
        let entry = self.try_entry(id)?;
        if entry.kind != EntryKind::File {
            return None;
        }
        Some(AnalysisCandidate {
            entry_id: id,
            revision: self.revision_stamp(entry),
            absolute_path: self.root_path.join(relative_path),
            classification: self.classify(relative_path),
            relative_path: relative_path.to_path_buf(),
            attrs: entry.attrs,
            cached: None,
        })
    }

    /// File identities restore matches against sidecar records, without classifying.
    ///
    /// Each file's `slot` sits at a position, and the map from relative path to position
    /// is how load finds the file a decoded record names. Positions rather than values in
    /// the map, so load can carry a position from one unit's set to the next without
    /// hashing the path again, and keep beside each candidate the outcomes every unit's
    /// set restores for it. Classification is omitted: cache-only restore commits the
    /// sidecar's stored classification, and the apply-path self-check cannot change that
    /// answer.
    pub(crate) fn restore_analysis_candidates<T: crate::content::HasRelativePath>(
        &self,
        profile: AnalysisSet,
        mut slot: impl FnMut(RestoreCandidate) -> T,
    ) -> RestoreCandidates<T> {
        let root_files = usize::try_from(self.entry(EntryId::ROOT).rollup().files).unwrap_or(0);
        let mut slots = Vec::with_capacity(root_files);
        let mut by_path = crate::content::PathSlotMap::with_capacity(root_files);
        let mut visited = 0_u64;
        self.for_each_analysis_file(profile, |id, revision, attrs, relative_path| {
            visited = visited.saturating_add(1);
            let slot_idx = slots.len();
            slots.push(slot(RestoreCandidate { entry_id: id, revision, relative_path, attrs }));
            by_path.insert(&slots, slot_idx);
        });
        RestoreCandidates { slots, by_path, visited }
    }

    fn for_each_analysis_file(
        &self,
        profile: AnalysisSet,
        mut visit: impl FnMut(EntryId, u64, Attrs, PathBuf),
    ) {
        self.walk_analysis_files(
            profile,
            &mut AnalysisWalk::start(),
            |id, revision, attrs, path| {
                visit(id, revision, attrs, path);
                true
            },
        );
    }

    /// Visit the files an analysis under `profile` may read, from where `walk` left off,
    /// until `visit` answers `false`; the walk then resumes at the next file.
    ///
    /// Depth first, directories in listing order, so every call over one walk visits
    /// each file once and in the order [`Self::for_each_analysis_file`] does. The parent
    /// path the walk already holds is joined for each file; `path_of` would walk
    /// ancestors per file for the same bytes.
    fn walk_analysis_files(
        &self,
        profile: AnalysisSet,
        walk: &mut AnalysisWalk,
        mut visit: impl FnMut(EntryId, u64, Attrs, PathBuf) -> bool,
    ) {
        if !profile.is_enabled() {
            return;
        }
        loop {
            let (parent, parent_path, resume) = match walk.listing.take() {
                Some((parent, parent_path, resume)) => (parent, parent_path, Some(resume)),
                None => match walk.pending.pop() {
                    Some((parent, parent_path)) => (parent, parent_path, None),
                    None => return,
                },
            };
            let visited = resume.as_ref().map_or(0, |resume| resume.position);
            let children = self.resumed_children(parent, resume.as_ref());
            #[cfg(test)]
            let children = children.inspect(|_| {
                ANALYSIS_CHILD_STEPS.with(|steps| steps.set(steps.get() + 1));
            });
            // Each child's position counts it as visited, so a walk that stops at it
            // resumes after it.
            for (position, (name, id)) in (visited + 1..).zip(children) {
                let entry = self.entry(id);
                if entry.kind == EntryKind::Dir {
                    walk.pending.push((id, parent_path.join(name)));
                    continue;
                }
                if entry.kind != EntryKind::File {
                    continue;
                }
                let relative_path = parent_path.join(name);
                if !self.scope.population.admits(entry.ignored)
                    || (self.scope.population != crate::query::IgnoredEntries::Include
                        && !self.control_classification_known(&relative_path))
                {
                    continue;
                }
                if !visit(id, self.revision_stamp(entry), entry.attrs, relative_path) {
                    let resume = ListingResume { position, last: name.to_os_string() };
                    walk.listing = Some((parent, parent_path, resume));
                    return;
                }
            }
        }
    }

    /// The children of `parent` in name order, from after where `resume` says a walk
    /// stopped, or all of them; none for a stale handle or a non-directory, as
    /// [`Self::children_of`] gives.
    fn resumed_children(
        &self,
        parent: EntryId,
        resume: Option<&ListingResume>,
    ) -> ResumedChildren<'_> {
        use std::ops::Bound::{Excluded, Unbounded};

        let Some(entry) = self.try_entry(parent) else { return ResumedChildren::Empty };
        match entry.directory.as_deref().map(|directory| &directory.children) {
            None => ResumedChildren::Empty,
            Some(DirectoryChildren::Sorted(ids)) => {
                let from = resume.map_or(0, |resume| resume.position).min(ids.len());
                ResumedChildren::Sorted { index: self, ids: ids[from..].iter() }
            }
            Some(DirectoryChildren::Mutable(children)) => ResumedChildren::Mutable(match resume {
                Some(resume) => {
                    children.range::<OsStr, _>((Excluded(resume.last.as_os_str()), Unbounded))
                }
                None => children.range::<OsStr, _>(..),
            }),
        }
    }

    /// The candidates `request` still has to read: every one, unless the content tier
    /// holds exactly `request`'s identity, and then those without a record whose
    /// fingerprint matches.
    ///
    /// Every candidate at once. An analysis pass takes them in bounded batches through
    /// [`Self::next_analysis_candidates`] instead, so this is for a caller that wants the
    /// whole set, such as a test.
    #[cfg(test)]
    pub(crate) fn pending_analysis_candidates(
        &self,
        request: crate::content::AnalysisRequest,
    ) -> Vec<AnalysisCandidate> {
        self.next_analysis_candidates(request, &mut AnalysisWalk::start(), usize::MAX)
    }

    /// Whether `request` still has to read the file at `relative_path` with `attrs`,
    /// given what the content tier holds for `request`'s identity.
    fn pending_analysis(
        held: Option<crate::stored_state::ContentProjection<'_>>,
        relative_path: &Path,
        attrs: &Attrs,
    ) -> bool {
        held.and_then(|content| content.file(relative_path))
            .is_none_or(|record| record.fingerprint != attrs.fingerprint() || !record.is_reusable())
    }

    /// The next batch of at most `limit` candidates `request` still has to read, from
    /// where `walk` left off; empty once the walk is over.
    ///
    /// A candidate holds two paths and a classification, so materializing every one of a
    /// million-file tree before the first read cost hundreds of megabytes that the bounded
    /// worker channel then drained one at a time (fdu-xjfk). Handing them out in batches
    /// keeps the scheduling memory at the batch, and each candidate still carries the
    /// revision and fingerprint its result is conditionally applied under.
    pub(crate) fn next_analysis_candidates(
        &self,
        request: crate::content::AnalysisRequest,
        walk: &mut AnalysisWalk,
        limit: usize,
    ) -> Vec<AnalysisCandidate> {
        let wanted = self.content_identity(request.profile);
        // The tier refuses a record of any identity but its own, so one comparison here
        // decides for every record it holds.
        let held = self.content().and_then(|content| content.admit(&wanted));
        let root_files = usize::try_from(self.entry(EntryId::ROOT).rollup().files).unwrap_or(0);
        let mut candidates = Vec::with_capacity(limit.min(root_files));
        self.walk_analysis_files(request.profile, walk, |id, revision, attrs, relative_path| {
            if Self::pending_analysis(held, &relative_path, &attrs) {
                candidates.push(self.analysis_candidate(id, revision, attrs, relative_path));
            }
            candidates.len() < limit
        });
        candidates
    }

    /// How many candidates `request` still has to read: what
    /// [`Self::next_analysis_candidates`] hands out over a whole walk, counted without
    /// building any of them, so an analysis knows its denominator before its first read.
    pub(crate) fn count_pending_analysis_candidates(
        &self,
        request: crate::content::AnalysisRequest,
    ) -> u64 {
        self.pending_analysis_load(request).0
    }

    /// The files `request` still has to read, and their apparent bytes.
    pub(crate) fn pending_analysis_load(
        &self,
        request: crate::content::AnalysisRequest,
    ) -> (u64, u64) {
        let wanted = self.content_identity(request.profile);
        let held = self.content().and_then(|content| content.admit(&wanted));
        let (mut count, mut bytes) = (0_u64, 0_u64);
        self.walk_analysis_files(
            request.profile,
            &mut AnalysisWalk::start(),
            |_, _, attrs, path| {
                if Self::pending_analysis(held, &path, &attrs) {
                    count += 1;
                    bytes = bytes.saturating_add(attrs.size);
                }
                true
            },
        );
        (count, bytes)
    }

    /// Conditionally commit a worker result if its entry and metadata expectation still
    /// match, and the content tier was prepared for the identity the result was produced
    /// under.
    ///
    /// A result of another identity is [`AnalysisApplyOutcome::Stale`]: it answers another
    /// request than the one the tier holds, so committing it would mix records of two
    /// identities in one tier.
    ///
    /// Crate-private with [`Index::analysis_candidates`], and for the same reason.
    pub(crate) fn apply_analysis(
        &mut self,
        observation: AnalysisObservation,
    ) -> AnalysisApplyOutcome {
        self.apply_analysis_record(observation)
    }

    /// Check whether a restore candidate still refers to the same live file entry and its
    /// admitted record matches the prepared content tier's identity.
    pub(crate) fn can_commit_restored_candidate(
        &self,
        candidate: &RestoreCandidate,
        record: &crate::stored_state::AdmittedRecord<'_>,
    ) -> bool {
        let Some(entry) = self.try_entry(candidate.entry_id) else {
            return false;
        };
        if entry.kind != EntryKind::File
            || self.revision_stamp(entry) != candidate.revision
            || entry.attrs.fingerprint() != candidate.attrs.fingerprint()
        {
            return false;
        }
        self.content
            .as_deref()
            .and_then(ContentIndex::identity)
            .is_some_and(|identity| record.is_admitted_for(identity))
    }

    /// Bulk-commit admitted restored records into the prepared content tier (re-checking
    /// tier admission inside [`ContentIndex`]) and rebuild directory rollups in one linear pass.
    pub(crate) fn commit_restored_batch_and_rebuild(
        &mut self,
        records: Vec<(PathBuf, crate::stored_state::AdmittedRecord<'_>)>,
    ) {
        if let Some(content) = self.content.as_mut() {
            let content = Arc::make_mut(content);
            let _ = content.commit_restored_batch(records);
            content.rebuild_rollups();
        }
    }

    /// Reserve the arena for `count` entries in all, plus the settled headroom, so a
    /// producer that knows its count before inserting never regrows it geometrically.
    ///
    /// Uses fallible `try_reserve_exact` so a corrupt sparse snapshot whose validated count
    /// still cannot be allocated fails closed instead of aborting.
    pub(crate) fn try_reserve_entries(&mut self, count: usize) -> std::result::Result<(), ()> {
        let additional = fitted_arena_capacity(count).saturating_sub(self.arena.len());
        self.arena.try_reserve_exact(additional)
    }

    /// Stage the outcomes some unit sets restored for `candidate`'s file, for the next
    /// analysis pass to complete with a read of the units that missed. Nothing is staged
    /// for an entry that is no longer the file `candidate` captured.
    pub(crate) fn stage_restored_analysis(
        &mut self,
        candidate: RestoreCandidate,
        partial: crate::content::FileAnalysis,
    ) -> bool {
        let Some(entry) = self.try_entry(candidate.entry_id) else { return false };
        if entry.kind != EntryKind::File
            || self.revision_stamp(entry) != candidate.revision
            || entry.attrs.fingerprint() != partial.fingerprint
        {
            return false;
        }
        let Some(content) = self.content.as_mut() else { return false };
        Arc::make_mut(content).stage(candidate.relative_path, partial);
        true
    }

    /// Forget every staged partial record ([`Self::stage_restored_analysis`]).
    pub(crate) fn clear_staged_content(&mut self) {
        if let Some(content) = self.content.as_mut() {
            Arc::make_mut(content).clear_staged();
        }
    }

    fn apply_analysis_record(&mut self, observation: AnalysisObservation) -> AnalysisApplyOutcome {
        if !self.analysis_candidate_is_current(&observation.candidate) {
            return AnalysisApplyOutcome::Stale;
        }
        let Some(content) = self.content.as_mut() else {
            return AnalysisApplyOutcome::Stale;
        };
        if Arc::make_mut(content).commit(
            observation.candidate.relative_path,
            observation.profile,
            &observation.provenance,
            observation.analysis,
        ) {
            AnalysisApplyOutcome::Applied
        } else {
            AnalysisApplyOutcome::Stale
        }
    }

    /// One live entry check for metadata and classification currency.
    fn analysis_candidate_is_current(&self, candidate: &AnalysisCandidate) -> bool {
        self.try_entry(candidate.entry_id).is_some_and(|entry| {
            entry.kind == EntryKind::File
                && self.revision_stamp(entry) == candidate.revision
                && entry.attrs.fingerprint() == candidate.attrs.fingerprint()
                && self.classify(&candidate.relative_path) == candidate.classification
        })
    }

    /// Drop all derived content while preserving metadata and snapshot compatibility.
    pub fn clear_content(&mut self) {
        self.content = None;
    }

    // ---- internals ----

    fn try_entry(&self, id: EntryId) -> Option<&Entry> {
        match self.arena.get(id.idx())? {
            Slot::Occupied(entry) if entry.generation == id.generation => Some(entry),
            Slot::Occupied(_) | Slot::Free { .. } => None,
        }
    }

    fn expectation_matches(&self, op: &Op, expected: PathExpectation) -> bool {
        let current = self.path_state(op.path());
        // An operation whose target the index already holds changes nothing, whatever
        // happened to its baseline: another producer verified the same fact first and
        // there is no older state left to overwrite. Refusing it as stale cost the
        // observation handoff a full-root walk per convergent refresh, and three in a
        // row failed the root, for commits that would have applied as unchanged.
        if self.holds_target(op, current) {
            return true;
        }
        if current != expected.state {
            return false;
        }

        let require_structure = match (op, expected.state) {
            (Op::Remove { .. }, _) => true,
            (Op::Upsert { kind, .. }, PathState::Present { kind: baseline, .. }) => {
                *kind != baseline
            }
            (
                Op::Upsert { .. }
                | Op::ControlUpsert { .. }
                | Op::ControlRemove { .. }
                | Op::InvalidateSubtree { .. },
                _,
            ) => false,
        };
        if !same_target(self.entry_identity(op.path()), expected.entry(), require_structure) {
            return false;
        }

        match expected.absence_guard() {
            Some(expected) => self
                .absence_guard_identity(op.path())
                .is_some_and(|current| current.same_absence_guard(expected)),
            None => true,
        }
    }

    /// Whether the index already holds what `op` would leave behind at `current`, the state
    /// of its path.
    ///
    /// An entry operation's target is a path state. A control operation's is the table:
    /// exactly its source retained at its path, or nothing retained there. The walk pushes
    /// a control file's entry and rules on one baseline, so both must converge together or
    /// the pair is refused for the rules alone. An invalidation always commits a change, so
    /// it is arbitrated on its baseline.
    fn holds_target(&self, op: &Op, current: PathState) -> bool {
        match op {
            Op::Upsert { kind, attrs, .. } => {
                current == PathState::Present { kind: *kind, attrs: *attrs }
            }
            Op::Remove { .. } => current == PathState::Absent,
            Op::ControlUpsert { path, source } => self.controls.source_is(path, source),
            Op::ControlRemove { path } => !self.controls.contains(path),
            Op::InvalidateSubtree { .. } => false,
        }
    }

    fn absence_guard_identity(&self, path: &Path) -> Option<EntryIdentity> {
        let parts = normalize(path)?;
        let (_, ancestors) = parts.split_last()?;
        let mut current = EntryId::ROOT;
        for part in ancestors {
            let Some(child) = self.child(current, part) else {
                break;
            };
            current = child;
        }
        Some(self.identity(current))
    }

    /// Prove that every accepted live upsert has a verified parent chain.
    ///
    /// The overlay follows batch order without touching the real index. That admits
    /// parent-first discovery batches and rejects a child whose missing or non-directory
    /// ancestry would otherwise be filled with guessed metadata.
    fn validate_known_ancestry(
        &self,
        ops: &[ObservationOp],
        accepted: &[bool],
    ) -> crate::Result<()> {
        if let Some((path, reconcile_from)) =
            self.unknown_ancestry(ops, accepted).into_iter().next()
        {
            return Err(crate::Error::UnknownAncestry { path, reconcile_from });
        }
        Ok(())
    }

    fn accepted_operations(&self, ops: &[ObservationOp]) -> Vec<bool> {
        ops.iter()
            .map(|observed| match observed.expectation {
                Expectation::Any => true,
                Expectation::State(expected) => self.expectation_matches(&observed.op, expected),
            })
            .collect()
    }

    /// Consume a walker-owned batch and prove every parent before mutation begins.
    ///
    /// Scanner batches contain only unconditional discoveries. The walker publishes a
    /// directory before any worker may enumerate it, so almost every parent resolves to
    /// an existing id. Serial batches may still contain a parent-first directory and its
    /// children together; those children retain the earlier operation index instead.
    /// The proof owns no duplicate paths and application performs no second path-tree
    /// search.
    ///
    /// A discovery can also find an entry whose kind the index no longer agrees with: a
    /// concurrent refresh may have replaced it after its directory was listed. Replacing a
    /// kind drops a subtree, so the parent ids proved here would not survive the batch.
    /// That rare batch is prepared for the general lane instead, which proves ancestry in
    /// operation order and replaces the entry as it would for any verified observation;
    /// the next observation of the path repairs a stale one.
    fn prepare_scanner_batch(
        &self,
        batch: crate::scan::ScannerBatch,
    ) -> crate::Result<PreparedObservation> {
        let ops = batch.into_ops();
        let mut parents = Vec::with_capacity(ops.len());
        let mut last_parent: Option<(&Path, ResolvedParent)> = None;
        let mut has_batch_parents = false;
        let mut path_comparisons = 0_u64;
        let mut replaces_kind = false;

        for (op_index, observed) in ops.iter().enumerate() {
            if !matches!(observed.expectation, Expectation::Any) {
                return Err(crate::Error::UnsupportedScanConfig(
                    "scanner batches contain unconditional discoveries only",
                ));
            }
            let op = &observed.op;
            let path = op.path();
            if path.as_os_str().is_empty() {
                // A walk's first batch records the device it read its root on
                // (`scan::root_device_op`). The root has no parent to prove, so that one
                // batch takes the general lane, which applies a root upsert.
                if matches!(op, Op::Upsert { kind: EntryKind::Dir, .. }) {
                    replaces_kind = true;
                    continue;
                }
                return Err(crate::Error::UnsupportedScanConfig(
                    "scanner batches cannot mutate the index root",
                ));
            }
            for component in path.components() {
                match component {
                    Component::Normal(_) => {}
                    Component::CurDir => {
                        return Err(crate::Error::UnsupportedScanConfig(
                            "scanner batches require canonical relative paths",
                        ));
                    }
                    Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                        return Err(crate::Error::PathEscapesRoot(path.to_path_buf()));
                    }
                }
            }
            match op {
                Op::Upsert { .. } => {}
                Op::ControlUpsert { .. } | Op::ControlRemove { .. }
                    if crate::control::is_control_file(path) => {}
                Op::ControlUpsert { .. } | Op::ControlRemove { .. } => {
                    return Err(crate::Error::InvalidControlPath(path.to_path_buf()));
                }
                Op::Remove { .. } | Op::InvalidateSubtree { .. } => {
                    return Err(crate::Error::UnsupportedScanConfig(
                        "scanner batches contain discoveries only",
                    ));
                }
            }
            if replaces_kind {
                // The general lane proves every remaining parent. Only the scanner input
                // contract above still applies to the rest of the batch.
                continue;
            }

            let parent_path = path.parent().expect("a non-root relative path has a parent");
            if last_parent.is_some() {
                path_comparisons = path_comparisons.saturating_add(1);
            }
            let same_parent = last_parent
                .filter(|(previous, _)| *previous == parent_path)
                .map(|(_, parent)| parent);
            let parent = if let Some(parent) = same_parent {
                parent
            } else {
                self.lookup(parent_path)
                    .filter(|id| self.entry(*id).kind.is_dir())
                    .map(ResolvedParent::Existing)
                    .or_else(|| Self::earlier_scanner_parent(&ops, op_index, parent_path))
                    .ok_or_else(|| crate::Error::UnknownAncestry {
                        path: path.to_path_buf(),
                        reconcile_from: PathBuf::new(),
                    })?
            };
            if let (Op::Upsert { kind, .. }, ResolvedParent::Existing(parent)) = (op, parent)
                && path.file_name().is_some_and(|name| {
                    self.child(parent, name).is_some_and(|child| self.entry(child).kind != *kind)
                })
            {
                replaces_kind = true;
                continue;
            }
            has_batch_parents |= matches!(parent, ResolvedParent::Earlier(_));
            parents.push(parent);
            last_parent = Some((parent_path, parent));
        }

        if replaces_kind {
            // A kind replacement, or the root's own record.
            return prepare_observation(&Observation::from_ops(ops));
        }

        crate::counters::bump(|counts| {
            counts.ancestry_path_comparisons =
                counts.ancestry_path_comparisons.saturating_add(path_comparisons);
            counts.ancestry_parent_proofs = counts
                .ancestry_parent_proofs
                .saturating_add(u64::try_from(ops.len()).unwrap_or(u64::MAX));
        });
        Ok(PreparedObservation {
            ops,
            ancestry: PreparedAncestry::Scanner { parents, has_batch_parents },
            #[cfg(test)]
            reject_before_apply: false,
        })
    }

    /// Resolve a parent produced earlier in the same scanner batch.
    fn earlier_scanner_parent(
        ops: &[ObservationOp],
        before: usize,
        parent_path: &Path,
    ) -> Option<ResolvedParent> {
        let (op_index, op) = ops[..before].iter().enumerate().rev().find(
            |(_, observed)| matches!(&observed.op, Op::Upsert { path, .. } if path == parent_path),
        )?;
        let Op::Upsert { kind, .. } = &op.op else {
            unreachable!("the search selected an upsert");
        };
        kind.is_dir().then_some(ResolvedParent::Earlier(op_index))
    }

    /// Evaluate the complete resulting control table before any fact or reducer moves.
    ///
    /// Only a malformed control path fails here; a source the bounds cannot admit is
    /// refused inside the projection. Building the whole table first keeps a failing
    /// observation fault-atomic even when the same batch also moves ordinary entries.
    fn projected_controls(
        &self,
        ops: &[ObservationOp],
        accepted: &[bool],
    ) -> crate::Result<Option<crate::control::ControlTable>> {
        self.projected_controls_from(
            ops.iter()
                .zip(accepted)
                .filter_map(|(observed, accepted)| accepted.then_some(&observed.op)),
        )
    }

    /// The table this batch would leave behind, or `None` when it leaves the current one.
    fn projected_controls_from<'a>(
        &self,
        ops: impl Iterator<Item = &'a Op> + Clone,
    ) -> crate::Result<Option<crate::control::ControlTable>> {
        if self.controls_unchanged_by(ops.clone()) {
            return Ok(None);
        }
        let mut projected = (*self.controls).clone();
        #[cfg(test)]
        CONTROL_PROJECTION_CLONES.with(|clones| clones.set(clones.get() + 1));
        let mut structure = StructuralOverlay::default();
        for op in ops {
            match op {
                Op::Upsert { path, kind, .. } => {
                    if crate::control::is_control_file(path) && *kind != EntryKind::File {
                        projected.remove(path)?;
                    }
                    if structure.kind(self, path) == Some(EntryKind::Dir) && !kind.is_dir() {
                        projected.remove_subtree(path);
                    }
                    structure.upsert(self, path, *kind);
                }
                Op::Remove { path } => {
                    if crate::control::is_control_file(path) {
                        projected.remove(path)?;
                    }
                    projected.remove_subtree(path);
                    structure.remove(self, path);
                }
                Op::ControlUpsert { path, source } => {
                    projected.upsert(path, source.clone())?;
                }
                Op::ControlRemove { path } => {
                    projected.remove(path)?;
                }
                Op::InvalidateSubtree { .. } => {}
            }
        }
        Ok(Some(projected))
    }

    /// Whether no operation in the batch can change the retained control table.
    ///
    /// Only control ops write the table, and only a structural removal prunes it, so a
    /// batch whose control ops are all inert against this table and whose structural ops
    /// touch nothing it records leaves it exactly as it is. Each op is decided against the
    /// current table rather than against the projection, which is the same thing: an inert
    /// op leaves the state the next one is decided against unchanged.
    ///
    /// This is what keeps a warm revalidate of a tree past its budget from cloning the
    /// whole table for every batch of re-read refusals (fdu-hzm5), and a cold scan of a
    /// tree with no control files from projecting an empty table onto an empty one
    /// (fdu-pro1). A malformed control path is never inert, so the projection still
    /// reports it.
    fn controls_unchanged_by<'a>(&self, ops: impl Iterator<Item = &'a Op>) -> bool {
        // A vacant table decides every op from its kind alone, which is what the cold
        // no-controls lane costs per entry: there is nothing for a structural op to drop or
        // prune, and no source is inert against it, since `Unchanged` needs a retained
        // source and `Refuse` a matching refusal. A removal still asks, so a malformed
        // control path stays non-inert and the projection reports it.
        if self.controls.is_vacant() {
            return ops.into_iter().all(|op| match op {
                Op::ControlUpsert { .. } => false,
                Op::ControlRemove { path } => self.controls.remove_is_inert(path),
                Op::Upsert { .. } | Op::Remove { .. } | Op::InvalidateSubtree { .. } => true,
            });
        }

        ops.into_iter().all(|op| match op {
            Op::ControlUpsert { path, source } => self.controls.upsert_is_inert(path, source),
            Op::ControlRemove { path } => self.controls.remove_is_inert(path),
            Op::Upsert { path, kind, .. } => {
                // The kind first: it is one discriminant test, where naming a control file
                // parses the path's last component.
                let drops_control = *kind != EntryKind::File
                    && crate::control::is_control_file(path)
                    && self.controls.contains(path);
                let prunes_subtree = !kind.is_dir() && self.controls.has_record_at_or_below(path);
                !drops_control && !prunes_subtree
            }
            Op::Remove { path } => {
                let drops_control =
                    crate::control::is_control_file(path) && self.controls.contains(path);
                !drops_control && !self.controls.has_record_at_or_below(path)
            }
            Op::InvalidateSubtree { .. } => true,
        })
    }

    fn apply_control_transition<C: ConsequenceSink>(
        &mut self,
        projected: Option<crate::control::ControlTable>,
        stats: &mut ApplyStats,
        effects: &mut C,
    ) {
        let Some(projected) = projected else {
            return;
        };
        let changes = projected.changes_from(&self.controls);
        let refusals = projected.refusal_changes_from(&self.controls);
        if changes.is_empty() && refusals.is_empty() {
            return;
        }
        let affected: Vec<PathBuf> = changes
            .iter()
            .filter_map(|(path, _, _)| crate::control::ControlTable::affected_subtree(path).ok())
            .collect();
        self.controls.replace(projected);
        stats.controls = u64::try_from(changes.len() + refusals.len()).unwrap_or(u64::MAX);
        for (path, previous, current) in changes {
            effects.change(|| EffectiveChange::ControlUpdated { path, previous, current });
        }
        // A refusal changes what classification covers, not what it says, so it moves no
        // entry by itself; the source it may have dropped arrived as a change above.
        for (path, previous, current) in refusals {
            effects.change(|| EffectiveChange::ControlRefusalUpdated { path, previous, current });
        }
        self.reclassify_controlled_subtrees(&affected, stats, effects);
    }

    /// Re-evaluate only subtrees governed by changed controls, then rebuild the fixed
    /// unignored reducer from the resulting facts.
    fn reclassify_controlled_subtrees<C: ConsequenceSink>(
        &mut self,
        affected: &[PathBuf],
        stats: &mut ApplyStats,
        effects: &mut C,
    ) {
        let mut roots: Vec<PathBuf> = affected.to_vec();
        roots.sort();
        roots.dedup();
        let mut collapsed = Vec::new();
        for root in roots {
            if collapsed.iter().any(|ancestor: &PathBuf| root.starts_with(ancestor)) {
                continue;
            }
            collapsed.push(root);
        }

        let mut moved = false;
        let mut children: Vec<EntryId> = Vec::new();
        for root in collapsed {
            let Some(root_id) = self.lookup(&root) else {
                continue;
            };
            // Directory by directory, breadth-first, which visits entries in the order a
            // queue of entries did: a directory's children are classified together against
            // the controls that govern them, resolved once for the directory and derived
            // from its parent's (H163, H175), with the directory's path split once for all
            // of them (H171), as the detached builder classifies a listing. A child's path
            // is built only for a directory, whose children it governs, or for an entry
            // whose classification moves.
            let chain = Arc::new(self.controls.chain_for(&root));
            let mut queue = VecDeque::from([(root, root_id, chain)]);
            while let Some((directory, id, chain)) = queue.pop_front() {
                let parent_ignored = self.entry(id).ignored;
                children.clear();
                children.extend(
                    self.children_of(id)
                        .expect("controlled subtree entry is live")
                        .map(|(_, child)| child),
                );
                crate::control::with_directory_components(&directory, |components| {
                    for &child in &children {
                        #[cfg(test)]
                        RECLASSIFY_VISITS.with(|visits| visits.set(visits.get() + 1));
                        let entry = self.entry(child);
                        let is_dir = entry.kind.is_dir();
                        let current = entry.ignored;
                        let next = parent_ignored
                            || chain.is_ignored_within(
                                components,
                                entry.name().as_encoded_bytes(),
                                is_dir,
                            );
                        let path =
                            (is_dir || current != next).then(|| directory.join(entry.name()));
                        if current != next {
                            let path = path.as_deref().expect("built for a moved entry");
                            self.move_serving_file_partition(path, child, current, next);
                            self.entry_mut(child).ignored = next;
                            stats.reclassified += 1;
                            effects.change(|| EffectiveChange::Reclassified {
                                path: path.to_path_buf(),
                                previous_ignored: current,
                                current_ignored: next,
                            });
                            moved = true;
                        }
                        if let Some(path) = path.filter(|_| is_dir) {
                            let below = self.controls.chain_below(&chain, &path);
                            debug_assert!(
                                below.same_as(&self.controls.chain_for(&path)),
                                "a derived control chain is the one the table resolves for {}",
                                path.display()
                            );
                            queue.push_back((path, child, below));
                        }
                    }
                });
            }
        }
        if moved {
            self.rebuild_unignored_rollups();
        }
    }

    fn rebuild_unignored_rollups(&mut self) {
        let mut order = Vec::with_capacity(usize::try_from(self.live).unwrap_or(0));
        let mut stack = vec![EntryId::ROOT];
        while let Some(id) = stack.pop() {
            order.push(id);
            if self.entry(id).kind.is_dir() {
                stack.extend(self.child_ids(id));
            }
        }
        // Bottom-up: every child directory is finalized before its parent.
        // A directory stays `unignored: None` (`SameAsAll`) iff none of its direct
        // children is ignored and every direct child directory also has `unignored: None`.
        for id in order.into_iter().rev() {
            if !self.entry(id).kind.is_dir() {
                continue;
            }
            let mut diverged = false;
            for child in self.child_ids(id) {
                let child_entry = self.entry(child);
                if child_entry.ignored
                    || (child_entry.kind.is_dir() && child_entry.rollup().unignored.is_some())
                {
                    diverged = true;
                    break;
                }
            }
            if !diverged {
                self.entry_mut(id).rollup_mut().unignored = None;
                continue;
            }
            let mut unignored = InternedRollUp::default();
            for child in self.child_ids(id) {
                let child_entry = self.entry(child);
                if child_entry.ignored {
                    continue;
                }
                match child_entry.kind {
                    EntryKind::Dir => {
                        unignored.merge(child_entry.rollup().unignored_ref());
                        unignored.dirs += 1;
                        if !child_entry.directory().children_complete {
                            unignored.incomplete_dirs += 1;
                        }
                    }
                    EntryKind::File => {
                        unignored.add_file_entry(&child_entry.attrs, child_entry.ext_id());
                    }
                    EntryKind::Symlink => {
                        unignored.symlinks += 1;
                    }
                    EntryKind::Other => {
                        unignored.others += 1;
                    }
                }
            }
            self.entry_mut(id).rollup_mut().unignored = Some(Box::new(unignored));
        }
    }

    fn unknown_ancestry(
        &self,
        ops: &[ObservationOp],
        accepted: &[bool],
    ) -> Vec<(PathBuf, PathBuf)> {
        let mut structure = StructuralOverlay::default();
        let mut unknown = Vec::new();
        let mut overlay_inserts = 0_u64;
        let mut path_comparisons = 0_u64;
        let mut parent_proofs = 0_u64;
        let count_preflight = crate::counters::enabled();
        // The last directory this pass proved, with every ancestor of it. A producer
        // emits a directory's children together, so consecutive ops overwhelmingly
        // share a parent, and re-proving the same chain per op was the largest single
        // allocation cost of a cold scan (fdu-pro1): one component vector plus one
        // ancestor path rebuilt push-by-push, per entry, for an answer that had not
        // changed since the previous entry. The memo is invalidated wherever this loop
        // learns something that could change an answer -- a non-directory upsert or a
        // removal -- exactly like `ParentMemo` in the apply loop below.
        let mut proven_dir: Option<PathBuf> = None;
        let mut ancestor = PathBuf::new();
        for (observed, accepted) in ops.iter().zip(accepted) {
            if !accepted {
                continue;
            }
            match &observed.op {
                Op::Upsert { path, .. } | Op::ControlUpsert { path, .. }
                    if !path.as_os_str().is_empty() =>
                {
                    if count_preflight && proven_dir.is_some() {
                        path_comparisons = path_comparisons.saturating_add(1);
                    }
                    let same_proven_parent = matches!(
                        (path.parent(), proven_dir.as_deref()),
                        (Some(parent), Some(proven)) if parent == proven
                    );
                    if same_proven_parent {
                        if count_preflight {
                            parent_proofs = parent_proofs.saturating_add(1);
                        }
                    } else {
                        let mut reconcile_from = PathBuf::new();
                        let mut ancestry_known = true;
                        let parts = normalize(path).expect("prepared paths are canonical");
                        let (_, ancestors) = parts.split_last().expect("non-root path has a name");
                        ancestor.clear();
                        for part in ancestors {
                            ancestor.push(part);
                            if structure.kind(self, &ancestor) != Some(EntryKind::Dir) {
                                unknown.push((path.clone(), reconcile_from));
                                ancestry_known = false;
                                break;
                            }
                            reconcile_from.clone_from(&ancestor);
                        }
                        if !ancestry_known {
                            proven_dir = None;
                            continue;
                        }
                        if count_preflight {
                            parent_proofs = parent_proofs.saturating_add(1);
                        }
                        match &mut proven_dir {
                            Some(proven) => {
                                proven.clear();
                                path.parent().unwrap_or(Path::new("")).clone_into(proven);
                            }
                            None => {
                                proven_dir =
                                    Some(path.parent().unwrap_or(Path::new("")).to_path_buf());
                            }
                        }
                    }
                    if let Op::Upsert { kind, .. } = &observed.op {
                        structure.upsert(self, path, *kind);
                        if count_preflight {
                            overlay_inserts = overlay_inserts.saturating_add(1);
                        }
                        if !kind.is_dir() {
                            // This path may itself have been somebody's proven ancestor
                            // only if it was a directory before; the overlay knows, but
                            // the memo does not, so it forgets rather than reasons.
                            if proven_dir.as_deref().is_some_and(|proven| proven.starts_with(path))
                            {
                                proven_dir = None;
                            }
                        }
                    }
                }
                Op::Remove { path } if !path.as_os_str().is_empty() => {
                    structure.remove(self, path);
                    if proven_dir.as_deref().is_some_and(|proven| proven.starts_with(path)) {
                        proven_dir = None;
                    }
                }
                Op::Upsert { .. }
                | Op::Remove { .. }
                | Op::ControlUpsert { .. }
                | Op::ControlRemove { .. }
                | Op::InvalidateSubtree { .. } => {}
            }
        }
        if count_preflight {
            crate::counters::bump(|counts| {
                counts.ancestry_overlay_inserts =
                    counts.ancestry_overlay_inserts.saturating_add(overlay_inserts);
                counts.ancestry_path_comparisons =
                    counts.ancestry_path_comparisons.saturating_add(path_comparisons);
                counts.ancestry_parent_proofs =
                    counts.ancestry_parent_proofs.saturating_add(parent_proofs);
            });
        }
        unknown
    }

    fn entry_identity(&self, path: &Path) -> Option<EntryIdentity> {
        Some(self.identity(self.lookup(path)?))
    }

    fn identity(&self, id: EntryId) -> EntryIdentity {
        let entry = self.entry(id);
        EntryIdentity::new(
            id.slot_number(),
            u64::from(id.generation),
            self.revision_stamp(entry),
            entry.directory.as_deref().map_or(0, |directory| directory.children_revision),
            entry.kind.is_dir(),
        )
    }

    /// The revision a guard captures and compares for one entry: the index's revision
    /// epoch above the entry's own `u32` revision.
    ///
    /// No two states of one entry share a stamp. Within an epoch an entry's revision only
    /// rises; the update that would wrap any entry's revision starts the next epoch
    /// instead ([`Self::bump_revision`]), which moves every stamp at once, so a guard
    /// captured before it fails afterwards even for an entry that did not change, and the
    /// producer re-observes, as after any race. A stamp could repeat only after 2^32
    /// epochs, each of them four billion updates of one entry.
    fn revision_stamp(&self, entry: &Entry) -> u64 {
        (u64::from(self.revision_epoch) << 32) | u64::from(entry.revision)
    }

    /// Record one direct metadata update of `id` for its guards.
    fn bump_revision(&mut self, id: EntryId) {
        let entry = self.entry_mut(id);
        if let Some(revision) = entry.revision.checked_add(1) {
            entry.revision = revision;
        } else {
            entry.revision = 0;
            self.revision_epoch =
                self.revision_epoch.checked_add(1).expect("entry revision epoch exhausted");
        }
    }

    fn bump_children_revision(entry: &mut Entry) {
        let directory = entry.directory_mut();
        directory.children_revision =
            directory.children_revision.checked_add(1).expect("entry children revision exhausted");
    }

    fn child(&self, parent: EntryId, name: &OsStr) -> Option<EntryId> {
        let children = &self.entry(parent).directory.as_deref()?.children;
        match children {
            DirectoryChildren::Sorted(ids) => ids
                .binary_search_by(|id| self.entry(*id).name().cmp(name))
                .ok()
                .map(|position| ids[position]),
            DirectoryChildren::Mutable(children) => children.get(name).copied(),
        }
    }

    fn child_ids(&self, parent: EntryId) -> ChildIds<'_> {
        self.entry(parent).directory().children.ids()
    }

    /// Promote one compact, completed directory when its first mutation arrives.
    ///
    /// Detached indexes keep each name only on its child entry. Arbitrary public
    /// mutation needs keyed insertion and removal, so the touched parent pays the
    /// name clones once; untouched one-shot topology stays compact.
    fn promote_children(&mut self, parent: EntryId) {
        let ids = match &mut self.entry_mut(parent).directory_mut().children {
            DirectoryChildren::Sorted(ids) => std::mem::take(ids),
            DirectoryChildren::Mutable(_) => return,
        };
        let expected = ids.len();
        let children = ids
            .into_iter()
            .map(|id| (self.entry(id).name.to_os_string(), id))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            children.len(),
            expected,
            "compact child names must remain unique before promotion"
        );
        self.entry_mut(parent).directory_mut().children = DirectoryChildren::Mutable(children);
    }

    fn insert_child(&mut self, parent: EntryId, name: OsString, child: EntryId) {
        self.promote_children(parent);
        let entry = self.entry_mut(parent);
        let DirectoryChildren::Mutable(children) = &mut entry.directory_mut().children else {
            unreachable!("child promotion produces mutable storage")
        };
        children.insert(name, child);
        Self::bump_children_revision(entry);
    }

    fn reserve_detached_children(&mut self, parent: EntryId, additional: usize) {
        let entry = self.entry_mut(parent);
        let DirectoryChildren::Sorted(children) = &mut entry.directory_mut().children else {
            unreachable!("detached directories retain sorted child storage")
        };
        children.reserve(additional);
    }

    fn push_detached_child(&mut self, parent: EntryId, child: EntryId) {
        let entry = self.entry_mut(parent);
        let DirectoryChildren::Sorted(children) = &mut entry.directory_mut().children else {
            unreachable!("detached directories retain sorted child storage")
        };
        children.push(child);
        Self::bump_children_revision(entry);
    }

    /// Put a detached directory's children back in name order after entries were
    /// appended to it out of order.
    fn sort_detached_children(&mut self, parent: EntryId) {
        let DirectoryChildren::Sorted(ids) = &mut self.entry_mut(parent).directory_mut().children
        else {
            unreachable!("detached directories retain sorted child storage")
        };
        let mut ids = std::mem::take(ids);
        ids.sort_unstable_by(|left, right| self.entry(*left).name.cmp(&self.entry(*right).name));
        self.entry_mut(parent).directory_mut().children = DirectoryChildren::Sorted(ids);
    }

    /// Merge a completed detached directory without cloning its retained roll-up.
    fn merge_detached_descendants(&mut self, parent: EntryId, child: EntryId) {
        debug_assert!(parent.idx() < child.idx(), "cold parents must precede descendants");
        let (parents, children) = self.arena.split_at_mut_detached(child.idx());
        let child_rollup = match &children[0] {
            Slot::Occupied(entry) if entry.generation == child.generation => entry.rollup(),
            Slot::Occupied(_) | Slot::Free { .. } => {
                panic!("detached child handle must be live: {child:?}")
            }
        };
        let parent_entry = match &mut parents[parent.idx()] {
            Slot::Occupied(entry) if entry.generation == parent.generation => entry,
            Slot::Occupied(_) | Slot::Free { .. } => {
                panic!("detached parent handle must be live: {parent:?}")
            }
        };
        parent_entry.rollup_mut().merge(child_rollup);
    }

    fn remove_child(&mut self, parent: EntryId, name: &OsStr) {
        self.promote_children(parent);
        let entry = self.entry_mut(parent);
        let DirectoryChildren::Mutable(children) = &mut entry.directory_mut().children else {
            unreachable!("child promotion produces mutable storage")
        };
        if children.remove(name).is_some() {
            Self::bump_children_revision(entry);
        }
    }

    fn entry(&self, id: EntryId) -> &Entry {
        self.try_entry(id).expect("internal entry handle must be live")
    }

    fn entry_mut(&mut self, id: EntryId) -> &mut Entry {
        match self.arena.get_mut(id.idx()) {
            Some(Slot::Occupied(entry)) if entry.generation == id.generation => entry,
            Some(Slot::Occupied(_) | Slot::Free { .. }) | None => {
                panic!("internal entry handle must be live: {id:?}")
            }
        }
    }

    /// Release the arena capacity bulk construction over-reserved, keeping the settled
    /// headroom. A no-op when the arena already holds no more than that.
    fn fit_storage(&mut self) {
        let fitted = fitted_arena_capacity(self.arena.len());
        self.arena.shrink_to_fitted(fitted);
    }

    #[cfg(test)]
    pub(crate) fn arena_is_fitted(&self) -> bool {
        let limit = match self.arena {
            Arena::Owned(_) => fitted_arena_capacity(self.arena.len()),
            Arena::Shared(_) => fitted_arena_capacity(self.arena.len()).saturating_add(CHUNK_SIZE),
        };
        self.arena.capacity() <= limit
    }

    fn alloc(&mut self, mut entry: Entry) -> EntryId {
        crate::counters::bump(|c| c.entries_allocated += 1);
        self.live += 1;
        if let Some(free_slot) = self.free_head {
            let free_idx = free_slot as usize;
            let (generation, next) = match &self.arena[free_idx] {
                Slot::Free { generation, next_free } => (*generation, *next_free),
                Slot::Occupied(_) => unreachable!("free list pointed at a live slot"),
            };
            self.free_head = next;
            entry.generation = generation;
            self.arena[free_idx] = Slot::Occupied(entry);
            return EntryId::new(free_slot, generation);
        }
        let id = EntryId::at(self.arena.len(), 0);
        entry.generation = 0;
        self.arena.push(Slot::Occupied(entry));
        id
    }

    /// Free a live entry's slot for reuse under the next generation.
    ///
    /// A slot whose generation is already `u32::MAX` is retired instead: it stays free and
    /// joins no free list, so no later entry can take an id that an earlier one held. That
    /// costs one empty slot for each four billion entries a single slot has held, where
    /// wrapping the generation would let a stale id name a live entry.
    fn free(&mut self, id: EntryId) {
        let next_generation = match &self.arena[id.idx()] {
            Slot::Occupied(entry) if entry.generation == id.generation => {
                entry.generation.checked_add(1)
            }
            Slot::Occupied(_) | Slot::Free { .. } => {
                panic!("internal entry handle must be live: {id:?}")
            }
        };
        self.arena[id.idx()] = match next_generation {
            Some(generation) => {
                let next_free = self.free_head.replace(id.slot_number());
                Slot::Free { generation, next_free }
            }
            None => Slot::Free { generation: id.generation, next_free: None },
        };
        self.live -= 1;
    }

    /// Wall-clock now, in nanoseconds since the epoch, or zero if the clock is before
    /// it. Provenance timestamps are for display, so a nonsensical clock reads as
    /// "unknown" rather than propagating an error through every constructor.
    fn now_unix_nanos() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_nanos()).ok())
            .unwrap_or(0)
    }

    /// Provenance of one path: where its value came from, when, and how settled.
    ///
    /// Built on demand from the entry's stored source and the index's timestamps
    /// rather than read from a field, because the timestamps are shared by nearly
    /// every entry and storing them per entry would cost far more than the
    /// information is worth.
    ///
    /// # Two limitations, both tracked
    ///
    /// **This reports the entry's own provenance, not its subtree's.** A directory
    /// whose descendants are less trustworthy than itself will still report its own
    /// source, so a `Complete`/`Revalidated` directory can contain `Cached` children.
    /// Composition belongs in the roll-up, where it costs one merge rather than an
    /// O(subtree) walk per query, and it is not implemented yet (`fdu-fka6`,
    /// `fdu-b1ts`). Do not read a directory's provenance as a subtree guarantee.
    ///
    /// A completed reconciliation records one clocked [`StateTransition::Verified`]
    /// for its subtree, including when every entry was unchanged. Consumers of exact
    /// commits therefore observe the same provenance movement as readers of this view.
    pub fn provenance(&self, path: &Path) -> Option<Provenance> {
        let id = self.lookup(path)?;
        Some(self.provenance_of(id))
    }

    fn provenance_of(&self, id: EntryId) -> Provenance {
        let entry = self.entry(id);
        let status = self.status_of(id);
        // A completed sweep over an ancestor verified this entry even if no delta ever
        // named it, so an interval beats the entry's own stamp.
        //
        // Only while the index still considers the path fresh, though. An
        // `InvalidateSubtree` marks paths `Stale` and a running sweep marks them
        // `Reconciling`; in both cases trust has been withdrawn since the interval was
        // recorded, and promoting anyway would produce the self-contradicting answer
        // "partial, and verified".
        //
        // This applies to entries a delta *did* name, too, not only the ones it
        // skipped. Those were stamped `Revalidated` by the sweep, but their timestamp
        // would otherwise come from `observed_at`, which dates `Revalidated` to when
        // the index was constructed. One sweep would then report two different "as of"
        // times for equally verified paths — the elided siblings dated correctly to the
        // sweep, the touched entries dated to construction — and a consumer comparing
        // two rows could not tell which discipline it was reading.
        //
        // `Scanned` is excluded because it is *stronger* than `Revalidated`: a path
        // walked fresh this session is not improved by a sweep having covered it, and
        // its own scan time is already the right answer.
        if entry.source >= Source::Revalidated
            && let Some(path) = self.path_of(id)
            && self.freshness_at(&path) == Freshness::Fresh
            && let Some(verified_at) = self.verified_at(&path)
        {
            return Provenance { source: Source::Revalidated, observed_at_ns: verified_at, status };
        }
        Provenance { source: entry.source, observed_at_ns: self.observed_at(entry.source), status }
    }

    /// Whether this path's totals account for everything beneath it.
    ///
    /// Derived from the freshness marks rather than stored, and answering the coverage
    /// question only. `Reconciling` and `Stale` describe values whose *trust* is in
    /// doubt while their coverage is not: a cached subtree still accounts for every
    /// entry it knows about, and saying otherwise would report a complete cached
    /// baseline as if it were half-built. That distinction is [`Source`]'s job, and
    /// collapsing the two axes is what let a value that may shrink advertise itself as
    /// a lower bound that can only grow.
    ///
    /// Only [`Freshness::Partial`] — reconciliation errors left some of the subtree
    /// unread — is genuinely missing coverage.
    fn status_of(&self, id: EntryId) -> Status {
        let Some(path) = self.path_of(id) else {
            return Status::Complete;
        };
        match self.freshness_at(&path) {
            Freshness::Fresh | Freshness::Reconciling | Freshness::Stale => Status::Complete,
            Freshness::Partial => Status::Partial,
        }
    }

    /// When an entry with this source was observed.
    const fn observed_at(&self, source: Source) -> i64 {
        match source {
            Source::Cached | Source::JournalScoped => self.captured_at_ns,
            Source::Scanned | Source::Revalidated => self.scanned_at_ns,
        }
    }

    /// The start of the pass a snapshot of this index records as the one that wrote its
    /// image.
    pub(crate) const fn writing_pass_started_at_ns(&self) -> i64 {
        self.writing_pass_started_at_ns
    }

    /// Record the pass start a loaded snapshot carried for the facts it restored.
    pub(crate) fn set_writing_pass_started_at_ns(&mut self, writing_pass_started_at_ns: i64) {
        self.writing_pass_started_at_ns = writing_pass_started_at_ns;
    }

    /// Whether this index holds entry-tier facts no completed metadata write has recorded.
    pub(crate) const fn persistence_owed(&self) -> bool {
        self.persistence_owed
    }

    /// Record that a metadata write of this index completed, or that a pass mutated it
    /// since the last one did.
    pub(crate) fn set_persistence_owed(&mut self, owed: bool) {
        self.persistence_owed = owed;
    }

    /// Stamp deltas applied from here on with `source`, restoring the previous value
    /// when the returned guard value is passed back.
    ///
    /// Used by snapshot loading, which is replaying observations that describe a tree
    /// as it was, not as this process has seen it.
    pub(crate) fn set_applying_source(&mut self, source: Source, captured_at_ns: i64) -> Source {
        let previous = self.applying_source;
        self.applying_source = source;
        if source == Source::Cached {
            self.state.source = Source::Cached;
        }
        if captured_at_ns != 0 {
            self.captured_at_ns = captured_at_ns;
        }
        previous
    }

    /// Intern an extension name and retain one file's reference to it.
    ///
    /// Every call must be matched by a [`Self::release_ext`] when that file leaves the
    /// index, which is what keeps the interner proportional to the extensions the tree
    /// currently holds rather than to every extension it has ever held.
    fn intern_ext(&mut self, name: &str) -> ExtId {
        if let Some(&id) = self.ext_ids.get(name) {
            let refcount =
                self.ext_refcounts.get_mut(id as usize).expect("a live id has a refcount");
            *refcount = refcount.checked_add(1).expect("extension refcount exhausted");
            return id;
        }
        let id = if let Some(id) = self.free_ext_ids.pop() {
            let slot = id as usize;
            self.ext_names.make_mut()[slot] = Some(name.to_string());
            self.ext_refcounts[slot] = 1;
            id
        } else {
            // `ExtId::MAX` is never issued: `PackedExtId` spells `None` with it.
            let id = ExtId::try_from(self.ext_names.len())
                .ok()
                .filter(|id| *id != ExtId::MAX)
                .expect("extension interner exhausted");
            self.ext_names.make_mut().push(Some(name.to_string()));
            self.ext_refcounts.push(1);
            id
        };
        self.ext_ids.insert(name.to_string(), id);
        id
    }

    /// Drop one file's reference, freeing the id and its name after the last one.
    fn release_ext(&mut self, id: ExtId) {
        let slot = id as usize;
        let refcount = self.ext_refcounts.get_mut(slot).expect("a live id has a refcount");
        debug_assert!(*refcount > 0, "extension reference released twice");
        *refcount -= 1;
        if *refcount != 0 {
            return;
        }
        let name = self.ext_names.make_mut()[slot].take().expect("a live id has a name");
        let removed = self.ext_ids.remove(&name);
        debug_assert_eq!(removed, Some(id), "the interner's two maps disagreed");
        self.free_ext_ids.push(id);
    }

    /// Resolve hot-path integer keys exactly once at a public query boundary.
    fn named_rollup(&self, rollup: &InternedRollUp) -> RollUp {
        let by_ext = rollup
            .by_ext
            .iter()
            .map(|(id, tally)| {
                let name = self
                    .ext_names
                    .get(*id as usize)
                    .and_then(Option::as_ref)
                    .expect("a live roll-up's extension id has a name");
                (name.clone(), *tally)
            })
            .collect();
        RollUp {
            files: rollup.files,
            dirs: rollup.dirs,
            symlinks: rollup.symlinks,
            others: rollup.others,
            incomplete_dirs: rollup.incomplete_dirs,
            bytes: rollup.bytes,
            allocated: rollup.allocated,
            newest_mtime_ns: rollup.newest_mtime_ns,
            newest_changed_ns: rollup.newest_changed_ns,
            by_ext,
        }
    }

    fn named_partitions(&self, rollup: &InternedPartitionRollUp) -> PartitionRollUp {
        PartitionRollUp {
            all: self.named_rollup(&rollup.all),
            unignored: self.named_rollup(rollup.unignored_ref()),
        }
    }

    /// Flip one directory's `children_complete` bit and propagate the delta to every
    /// ancestor's `incomplete_dirs` counters. Returns `true` when the bit changed.
    fn set_directory_complete(&mut self, id: EntryId, complete: bool) -> bool {
        let entry = self.entry(id);
        if entry.kind != EntryKind::Dir || entry.directory().children_complete == complete {
            return false;
        }
        let parent = entry.parent;
        let ignored = entry.ignored;
        self.entry_mut(id).directory_mut().children_complete = complete;
        let mut current = parent;
        while let Some(ancestor) = current {
            let entry = self.entry_mut(ancestor);
            entry.rollup_mut().adjust_incomplete_dirs(complete, ignored);
            current = entry.parent;
        }
        true
    }

    /// Recompute `incomplete_dirs` across every retained directory in one O(N) bottom-up
    /// traversal after a bulk `children_complete` reset.
    fn recompute_incomplete_dirs(&mut self) {
        let mut order = Vec::new();
        let mut stack = vec![EntryId::ROOT];
        while let Some(id) = stack.pop() {
            if !self.entry(id).kind.is_dir() {
                continue;
            }
            order.push(id);
            for child in self.child_ids(id) {
                if self.entry(child).kind.is_dir() {
                    stack.push(child);
                }
            }
        }
        for id in order.into_iter().rev() {
            let mut all_inc = 0_u64;
            let mut unignored_inc = 0_u64;
            for child in self.child_ids(id) {
                let child_entry = self.entry(child);
                if !child_entry.kind.is_dir() {
                    continue;
                }
                let child_own_inc = u64::from(!child_entry.directory().children_complete);
                all_inc += child_entry.rollup().all.incomplete_dirs + child_own_inc;
                if !child_entry.ignored {
                    unignored_inc +=
                        child_entry.rollup().unignored_ref().incomplete_dirs + child_own_inc;
                }
            }
            let rollup = self.entry_mut(id).rollup_mut();
            rollup.all.incomplete_dirs = all_inc;
            if let Some(unignored) = rollup.unignored.as_deref_mut() {
                unignored.incomplete_dirs = unignored_inc;
            } else if all_inc != unignored_inc {
                let mut unignored = Box::new(rollup.all.clone());
                unignored.incomplete_dirs = unignored_inc;
                rollup.unignored = Some(unignored);
            }
        }
    }

    /// What an entry contributes to each of its ancestors.
    fn contribution(&self, id: EntryId) -> InternedPartitionRollUp {
        let entry = self.entry(id);
        match entry.kind {
            EntryKind::Dir => {
                let rollup = entry.rollup();
                let own_incomplete = u64::from(!entry.directory().children_complete);
                let mut all = rollup.all.clone();
                all.dirs += 1;
                all.incomplete_dirs += own_incomplete;
                let unignored = if entry.ignored {
                    Some(Box::new(InternedRollUp::default()))
                } else {
                    rollup.unignored.as_deref().map(|u| {
                        let mut u = u.clone();
                        u.dirs += 1;
                        u.incomplete_dirs += own_incomplete;
                        Box::new(u)
                    })
                };
                let newest_activity = entry.attrs.times().max(rollup.newest_activity);
                InternedPartitionRollUp { all, unignored, newest_activity }
            }
            EntryKind::File => Self::file_contribution(&entry.attrs, entry.ext_id(), entry.ignored),
            EntryKind::Symlink | EntryKind::Other => {
                let all = InternedRollUp {
                    symlinks: u64::from(entry.kind == EntryKind::Symlink),
                    others: u64::from(entry.kind == EntryKind::Other),
                    ..InternedRollUp::default()
                };
                let unignored =
                    if entry.ignored { Some(Box::new(InternedRollUp::default())) } else { None };
                InternedPartitionRollUp { all, unignored, newest_activity: entry.attrs.times() }
            }
        }
    }

    /// What a retained regular file contributes to each of its ancestors. Hot insertion
    /// and update paths fold files directly via [`InternedPartitionRollUp::add_file_entry`]
    /// without constructing an intermediate `InternedPartitionRollUp`.
    fn file_contribution(
        attrs: &Attrs,
        ext_id: Option<ExtId>,
        ignored: bool,
    ) -> InternedPartitionRollUp {
        let mut all = InternedRollUp {
            files: 1,
            dirs: 0,
            symlinks: 0,
            others: 0,
            incomplete_dirs: 0,
            bytes: attrs.size,
            allocated: attrs.allocated,
            newest_mtime_ns: attrs.mtime_ns,
            newest_changed_ns: attrs.times().changed,
            by_ext: ExtTallyMap::default(),
        };
        if let Some(ext_id) = ext_id {
            all.by_ext.add_one(ext_id, attrs.size, attrs.allocated);
        }
        let unignored = if ignored { Some(Box::new(InternedRollUp::default())) } else { None };
        InternedPartitionRollUp { all, unignored, newest_activity: attrs.times() }
    }

    fn merge_upward(
        &mut self,
        from_parent: Option<EntryId>,
        contribution: &InternedPartitionRollUp,
    ) {
        let mut current = from_parent;
        while let Some(id) = current {
            // Counted per level rather than per call: the O(depth) shape is the thing
            // worth seeing, and it is what S4's bottom-up pass would collapse.
            crate::counters::bump(|c| c.rollup_merges += 1);
            let entry = self.entry_mut(id);
            entry.rollup_mut().merge(contribution);
            current = entry.parent;
        }
    }

    fn merge_new_entry_upward(
        &mut self,
        from_parent: Option<EntryId>,
        kind: EntryKind,
        attrs: &Attrs,
        ext_id: Option<ExtId>,
        ignored: bool,
        children_complete: bool,
    ) {
        let mut current = from_parent;
        while let Some(id) = current {
            crate::counters::bump(|c| c.rollup_merges += 1);
            let entry = self.entry_mut(id);
            let rollup = entry.rollup_mut();
            match kind {
                EntryKind::File => rollup.add_file_entry(attrs, ext_id, ignored),
                EntryKind::Dir => rollup.add_dir_own(attrs, ignored, children_complete),
                EntryKind::Symlink | EntryKind::Other => {
                    rollup.add_nonfile_own(kind, attrs, ignored);
                }
            }
            current = entry.parent;
        }
    }

    fn unmerge_file_upward(
        &mut self,
        from_parent: Option<EntryId>,
        attrs: &Attrs,
        ext_id: Option<ExtId>,
        ignored: bool,
    ) {
        let mut current = from_parent;
        while let Some(id) = current {
            let entry = self.entry_mut(id);
            entry.rollup_mut().sub_file_entry(attrs, ext_id, ignored);
            current = entry.parent;
        }
    }

    fn file_may_hold_maximum(&self, parent: EntryId, attrs: &Attrs, ignored: bool) -> bool {
        let held = self.entry(parent).rollup();
        let times = attrs.times();
        times.modified >= held.newest_activity.modified
            || times.changed >= held.newest_activity.changed
            || times.modified >= held.all.newest_mtime_ns
            || times.changed >= held.all.newest_changed_ns
            || (!ignored
                && (times.modified >= held.unignored_ref().newest_mtime_ns
                    || times.changed >= held.unignored_ref().newest_changed_ns))
    }

    fn unmerge_upward(
        &mut self,
        from_parent: Option<EntryId>,
        contribution: &InternedPartitionRollUp,
    ) {
        let mut current = from_parent;
        while let Some(id) = current {
            let entry = self.entry_mut(id);
            entry.rollup_mut().unmerge(contribution);
            current = entry.parent;
        }
    }

    /// Absorb a later activity time into every ancestor from `from_parent` up.
    ///
    /// Stops at the first ancestor that already holds it or later: each directory's
    /// activity is at least each child directory's, so nothing above that one can be
    /// earlier. Only a directory's own time changes this way; every other entry's moves
    /// through its contribution. Within a batch the ancestor that stops it may hold a
    /// stale value; then it and every ancestor above it are rebuilt before the batch ends
    /// ([`Self::may_hold_maximum`]).
    fn raise_activity_upward(&mut self, from_parent: Option<EntryId>, times: Times) {
        let mut current = from_parent;
        while let Some(id) = current {
            let entry = self.entry_mut(id);
            let rollup = entry.rollup_mut();
            let raised = rollup.newest_activity.max(times);
            if raised == rollup.newest_activity {
                return;
            }
            rollup.newest_activity = raised;
            current = entry.parent;
        }
    }

    /// Whether taking `old`, one child's contribution, out of `parent` may leave one of the
    /// maxima `parent` and its ancestors hold stale: only when `old` held one, so that no
    /// other entry beneath `parent` is newer in that maximum. Read before `old` is
    /// unmerged; where it holds, the caller queues `parent` in [`Self::stale_maxima`].
    ///
    /// The maxima are exact at every batch boundary, which is the only one a reader sees,
    /// since a reader takes the guard a batch holds. Within a batch a maximum is stale only
    /// in a queued directory or an ancestor of one, and never below the exact value, since
    /// an unmerge leaves a maximum where it was. Outside those, the values read here are
    /// exact and each ancestor's is at least its child directory's, so a parent already
    /// newer than `old` in all three (activity, and the newest file in each partition) took
    /// none of them from it, and neither did any ancestor. Inside them, a stale value can
    /// only answer no where the parent is rebuilt anyway; a queued directory that the batch
    /// then removes hands its queue place to its parent ([`Self::remove_entry`]).
    ///
    /// A no skips the repair, which reads every child of every directory it rebuilds; a
    /// `tar -x` or `rsync -a` into a watched tree queues only where an older time replaced
    /// a maximum (review C13 on #191). A tie queues, since another entry of the same time
    /// cannot be told from `old`.
    fn may_hold_maximum(&self, parent: EntryId, old: &InternedPartitionRollUp) -> bool {
        let held = self.entry(parent).rollup();
        let newest_file = |old: &InternedRollUp, held: &InternedRollUp| {
            old.files > 0
                && (old.newest_mtime_ns >= held.newest_mtime_ns
                    || old.newest_changed_ns >= held.newest_changed_ns)
        };
        old.newest_activity.modified >= held.newest_activity.modified
            || old.newest_activity.changed >= held.newest_activity.changed
            || newest_file(&old.all, &held.all)
            || newest_file(old.unignored_ref(), held.unignored_ref())
    }

    /// Rebuild every directory in [`Self::stale_maxima`] and every ancestor of each from
    /// its direct children, each once and deepest first, so that every directory is rebuilt
    /// from children that are already exact.
    ///
    /// Every ancestor is rebuilt even when the nearest directory is already correct.
    /// Differential unmerge/re-merge can repair a single-child directory as it goes while
    /// leaving an ancestor with other contributors holding the removed maximum, and a
    /// stale value the batch's checks could not see lives in an ancestor. Stopping at the
    /// first unchanged directory therefore strands a stale value higher in the tree.
    ///
    /// Once per batch rather than once per operation, because a rebuild reads every child:
    /// repaired per removal, removing k files from one directory newest first on either
    /// clock read it k times under the write guard, which is quadratic in a wide directory
    /// (review K2 on #209). Batched, it is read once per batch, as is each ancestor.
    fn repair_stale_maxima(&mut self) {
        if self.stale_maxima.is_empty() {
            return;
        }
        let mut queued = std::mem::take(&mut self.stale_maxima);
        let mut deepest_first: BinaryHeap<(usize, EntryId)> =
            queued.iter().map(|&id| (self.depth_of(id), id)).collect();
        // A parent is one level shallower than its child, so every directory deeper than
        // it, its queued descendants included, is rebuilt before it is popped.
        while let Some((depth, id)) = deepest_first.pop() {
            self.rebuild_maxima(id);
            if let Some(parent) = self.entry(id).parent
                && queued.insert(parent)
            {
                deepest_first.push((depth - 1, parent));
            }
        }
    }

    /// How many ancestors a live entry has: zero for the root.
    fn depth_of(&self, id: EntryId) -> usize {
        let mut depth = 0;
        let mut current = self.entry(id).parent;
        while let Some(parent) = current {
            depth += 1;
            current = self.entry(parent).parent;
        }
        depth
    }

    /// Rebuild one directory's newest file time in each partition and its newest activity
    /// from its direct children, in one pass over them, whose own values must already be
    /// exact.
    ///
    /// Direct children are enough because only an index that keeps every file is ever
    /// mutated: a folded index's roll-ups also count files it holds no entry for, and it
    /// answers one report and is dropped ([`Self::is_folded`]).
    fn rebuild_maxima(&mut self, id: EntryId) {
        let file_times = |rollup: &InternedRollUp| {
            (rollup.files > 0).then_some(Times {
                modified: rollup.newest_mtime_ns,
                changed: rollup.newest_changed_ns,
            })
        };
        let newer = |newest: Option<Times>, candidate: Option<Times>| match (newest, candidate) {
            (Some(newest), Some(candidate)) => Some(newest.max(candidate)),
            (newest, candidate) => newest.or(candidate),
        };
        let mut newest: Option<Times> = None;
        let mut newest_unignored: Option<Times> = None;
        let mut activity = NO_ACTIVITY;
        let mut reads = 0_u64;
        for child in self.child_ids(id) {
            reads += 1;
            let child_entry = self.entry(child);
            let own = child_entry.attrs.times();
            let (candidate, unignored, active) = match child_entry.kind {
                EntryKind::Dir => {
                    let rollup = child_entry.rollup();
                    (
                        file_times(&rollup.all),
                        file_times(rollup.unignored_ref()),
                        own.max(rollup.newest_activity),
                    )
                }
                EntryKind::File => (Some(own), Some(own), own),
                EntryKind::Symlink | EntryKind::Other => (None, None, own),
            };
            newest = newer(newest, candidate);
            if !child_entry.ignored {
                newest_unignored = newer(newest_unignored, unignored);
            }
            activity = activity.max(active);
        }
        crate::counters::bump(|c| {
            c.maximum_repairs += 1;
            c.maximum_repair_reads += reads;
        });
        let none = Times { modified: 0, changed: 0 };
        let (newest, newest_unignored) = (newest.unwrap_or(none), newest_unignored.unwrap_or(none));
        let rollup = self.entry_mut(id).rollup_mut();
        rollup.all.newest_mtime_ns = newest.modified;
        rollup.all.newest_changed_ns = newest.changed;
        if let Some(unignored) = rollup.unignored.as_deref_mut() {
            unignored.newest_mtime_ns = newest_unignored.modified;
            unignored.newest_changed_ns = newest_unignored.changed;
        } else {
            debug_assert_eq!(newest_unignored, newest);
        }
        rollup.newest_activity = activity;
    }

    /// Resolve a parent chain already proved by [`Self::validate_known_ancestry`].
    fn resolve_dir_chain(&self, parts: &[&OsStr]) -> EntryId {
        let mut current = EntryId::ROOT;
        for part in parts {
            current = self
                .child(current, part)
                .expect("validated ancestry remains present under the writer lock");
            debug_assert!(self.entry(current).kind.is_dir());
        }
        current
    }

    fn apply_upsert<C: ConsequenceSink>(
        &mut self,
        path: &Path,
        kind: EntryKind,
        attrs: Attrs,
        stats: &mut ApplyStats,
        effects: &mut C,
        parent_memo: &mut ParentMemo,
    ) -> bool {
        // A walker reports a directory's children consecutively, because that is the
        // order one `getdents64` batch hands them over, so the parent resolved for the
        // previous entry is almost always the parent of this one. Checking that first
        // turns the common case into a single path comparison and skips both the
        // component vector and the descent below.
        crate::counters::bump(|c| c.upserts += 1);
        if let (Some(dir), Some(name)) = (path.parent(), path.file_name())
            && let Some(parent) = parent_memo.get(dir)
        {
            crate::counters::bump(|c| c.parent_memo_hits += 1);
            return self.upsert_beneath(parent, name, path, kind, attrs, stats, effects);
        }
        crate::counters::bump(|c| c.parent_resolutions += 1);

        let Some(parts) = normalize(path) else {
            return false;
        };
        let source = self.applying_source;

        let Some((name, ancestors)) = parts.split_last() else {
            // The root itself: only its own attributes can change. Its source is
            // stamped on both paths for the same reason every other entry's is — a
            // producer just looked at it — and the root is the entry where getting this
            // wrong costs the most, because the whole-tree totals hang off it and a
            // consumer reads its provenance to label the headline number.
            if self.entry(EntryId::ROOT).attrs == attrs {
                self.entry_mut(EntryId::ROOT).source = source;
                stats.unchanged += 1;
                return false;
            }
            let root = self.entry_mut(EntryId::ROOT);
            let previous = root.attrs;
            root.attrs = attrs;
            root.source = source;
            self.bump_revision(EntryId::ROOT);
            stats.updated += 1;
            effects.change(|| EffectiveChange::Updated {
                path: PathBuf::new(),
                kind: EntryKind::Dir,
                previous,
                current: attrs,
            });
            return true;
        };
        let parent = self.resolve_dir_chain(ancestors);
        if let Some(dir) = path.parent() {
            parent_memo.set(dir, parent);
        }
        self.upsert_beneath(parent, name, path, kind, attrs, stats, effects)
    }

    /// Apply one upsert beneath a parent whose id is already resolved.
    ///
    /// This is the whole of [`apply_upsert`] except for finding the parent, split out so
    /// that the memoized and the resolved paths share one body rather than two copies of
    /// the arbitration rules.  Every guard the delta contract requires still runs here:
    /// the caller has supplied a parent, not a decision.
    #[allow(clippy::too_many_arguments)]
    fn upsert_beneath<C: ConsequenceSink>(
        &mut self,
        parent: EntryId,
        name: &OsStr,
        path: &Path,
        kind: EntryKind,
        attrs: Attrs,
        stats: &mut ApplyStats,
        effects: &mut C,
    ) -> bool {
        let source = self.applying_source;
        let existing = self.child(parent, name);

        if let Some(id) = existing {
            let entry = self.entry(id);
            if entry.kind == kind {
                if entry.attrs == attrs {
                    // Nothing about the value changed, but a producer just looked at
                    // it, and that is exactly what provenance records. Without this an
                    // entry verified by a revalidation sweep keeps reporting the source
                    // it was loaded with, and a consumer could never clear a
                    // stale-value indicator no matter how much checking happened.
                    self.entry_mut(id).source = source;
                    stats.unchanged += 1;
                    return false;
                }
                if kind.is_dir() {
                    // A directory's own attributes reach its ancestors' roll-ups only as
                    // activity, so its subtree's sums need no re-merge: a later time
                    // raises its ancestors' activity, and an earlier one may have been
                    // their maximum and is repaired as a removed file's would be.
                    let entry = self.entry_mut(id);
                    let previous = entry.attrs;
                    entry.attrs = attrs;
                    entry.source = source;
                    self.bump_revision(id);
                    // Each clock moves on its own: a later time raises the ancestors'
                    // activity, and only an earlier time that was the parent's maximum can
                    // have left one stale ([`Self::may_hold_maximum`]), which queues the
                    // parent for the batch's repair.
                    let (now, before) = (attrs.times(), previous.times());
                    let held = self.entry(parent).rollup().newest_activity;
                    let stale = (now.modified < before.modified
                        && before.modified >= held.modified)
                        || (now.changed < before.changed && before.changed >= held.changed);
                    if now.modified > before.modified || now.changed > before.changed {
                        self.raise_activity_upward(Some(parent), now);
                    }
                    if stale {
                        self.stale_maxima.insert(parent);
                    }
                    stats.updated += 1;
                    effects.change(|| EffectiveChange::Updated {
                        path: path.to_path_buf(),
                        kind,
                        previous,
                        current: attrs,
                    });
                    return true;
                }
                let previous_attrs = entry.attrs;
                let entry_ext_id = entry.ext_id();
                let entry_ignored = entry.ignored;
                self.invalidate_content(path);
                if kind == EntryKind::File {
                    self.remove_serving_file_semantics(path, id, previous_attrs);
                }
                self.remove_serving_entry(path, kind);
                let (held_maximum, lowered) = if kind == EntryKind::File {
                    let held = self.file_may_hold_maximum(parent, &previous_attrs, entry_ignored);
                    self.unmerge_file_upward(
                        Some(parent),
                        &previous_attrs,
                        entry_ext_id,
                        entry_ignored,
                    );
                    let entry = self.entry_mut(id);
                    entry.attrs = attrs;
                    entry.source = source;
                    self.bump_revision(id);
                    self.merge_new_entry_upward(
                        Some(parent),
                        EntryKind::File,
                        &attrs,
                        entry_ext_id,
                        entry_ignored,
                        false,
                    );
                    let old_t = previous_attrs.times();
                    let new_t = attrs.times();
                    (held, new_t.modified < old_t.modified || new_t.changed < old_t.changed)
                } else {
                    let old = self.contribution(id);
                    let held = self.may_hold_maximum(parent, &old);
                    self.unmerge_upward(Some(parent), &old);
                    let entry = self.entry_mut(id);
                    entry.attrs = attrs;
                    entry.source = source;
                    self.bump_revision(id);
                    let new = self.contribution(id);
                    self.merge_upward(Some(parent), &new);
                    (
                        held,
                        new.newest_mtime_ns < old.newest_mtime_ns
                            || new.newest_changed_ns < old.newest_changed_ns
                            || new.newest_activity.modified < old.newest_activity.modified
                            || new.newest_activity.changed < old.newest_activity.changed,
                    )
                };
                self.insert_serving_entry(path, kind, attrs, id);
                // A file's two maxima move together; a symlink's or other object's time
                // is activity alone.
                if held_maximum && lowered {
                    self.stale_maxima.insert(parent);
                }
                stats.updated += 1;
                effects.change(|| EffectiveChange::Updated {
                    path: path.to_path_buf(),
                    kind,
                    previous: previous_attrs,
                    current: attrs,
                });
                return true;
            }
            // The kind changed (a file became a directory, say). Remove and re-insert
            // rather than trying to mutate one shape into the other.
            //
            // This drops a subtree but cannot invalidate the memo: the memo holds this
            // entry's *parent*, and the subtree removed is rooted at the entry itself.
            // Clearing here would be untestable defensive code, which reads as a hazard
            // that does not exist.
            self.remove_entry(id, stats, effects);
        }

        let ext_id = (kind == EntryKind::File)
            .then(|| crate::classify::ext_bucket_with(name, |bucket| self.intern_ext(bucket)));
        let ignored =
            self.entry(parent).ignored || self.controls.matcher_for(path).is_ignored(kind.is_dir());
        let id = self.alloc(Entry::new(
            NewEntry {
                parent: Some(parent),
                name: name.to_os_string(),
                ext_id,
                ignored,
                source,
                kind,
                attrs,
            },
            false,
        ));
        self.insert_child(parent, name.to_os_string(), id);
        self.merge_new_entry_upward(Some(parent), kind, &attrs, ext_id, ignored, false);
        stats.inserted += 1;
        effects.change(|| EffectiveChange::Inserted { path: path.to_path_buf(), kind, attrs });
        self.insert_serving_entry(path, kind, attrs, id);
        true
    }

    /// Prepare a fresh index for bulk snapshot deserialization: fallibly reserve the fitted
    /// arena capacity and switch the root directory to compact sorted child storage.
    pub(crate) fn prepare_for_snapshot_load(
        &mut self,
        expected_entries: usize,
    ) -> std::result::Result<(), ()> {
        debug_assert_eq!(self.arena.len(), 1, "snapshot load runs on a fresh index");
        debug_assert!(self.serving.is_none(), "snapshot load runs on a non-serving index");
        self.try_reserve_entries(expected_entries)?;
        self.entry_mut(EntryId::ROOT).directory_mut().children =
            DirectoryChildren::Sorted(Vec::new());
        Ok(())
    }

    /// Bulk-insert one snapshot record beneath a parent whose id the caller already holds,
    /// keeping compact sorted child storage (zero `name.clone()` when serialized in name
    /// order) and folding only the direct contribution into `parent` until
    /// [`Self::finish_snapshot_load`] propagates directory descendants bottom-up.
    ///
    /// Fails closed (returns `None`) when `parent` is not a live directory or already holds
    /// a child named `name`, and automatically promotes `parent` to mutable storage if a
    /// valid snapshot presents children out of sorted name order.
    pub(crate) fn insert_loaded_child_bulk(
        &mut self,
        parent: EntryId,
        name: OsString,
        kind: EntryKind,
        attrs: Attrs,
    ) -> Option<EntryId> {
        debug_assert!(self.serving.is_none(), "bulk snapshot load runs on a non-serving index");
        let parent_entry = self.try_entry(parent)?;
        if parent_entry.kind != EntryKind::Dir {
            return None;
        }
        let push_sorted = match &parent_entry.directory().children {
            DirectoryChildren::Sorted(ids) => match ids.last() {
                None => true,
                Some(&prev) => match self.entry(prev).name().cmp(name.as_os_str()) {
                    std::cmp::Ordering::Less => true,
                    std::cmp::Ordering::Equal => return None,
                    std::cmp::Ordering::Greater => {
                        if self.child(parent, &name).is_some() {
                            return None;
                        }
                        false
                    }
                },
            },
            DirectoryChildren::Mutable(children) => {
                if children.contains_key(name.as_os_str()) {
                    return None;
                }
                false
            }
        };
        let source = self.applying_source;
        let ext_id = (kind == EntryKind::File)
            .then(|| crate::classify::ext_bucket_with(&name, |bucket| self.intern_ext(bucket)));
        let id = if push_sorted {
            let id = self.alloc(Entry::new_detached(
                NewEntry {
                    parent: Some(parent),
                    name,
                    ext_id,
                    ignored: false,
                    source,
                    kind,
                    attrs,
                },
                true,
            ));
            self.push_detached_child(parent, id);
            id
        } else {
            let id = self.alloc(Entry::new_detached(
                NewEntry {
                    parent: Some(parent),
                    name: name.clone(),
                    ext_id,
                    ignored: false,
                    source,
                    kind,
                    attrs,
                },
                true,
            ));
            self.insert_child(parent, name, id);
            id
        };
        crate::counters::bump(|c| c.rollup_merges += 1);
        let parent_rollup = self.entry_mut(parent).rollup_mut();
        match kind {
            EntryKind::File => parent_rollup.add_file_entry(&attrs, ext_id, false),
            EntryKind::Dir => parent_rollup.add_dir_own(&attrs, false, true),
            EntryKind::Symlink | EntryKind::Other => {
                parent_rollup.add_nonfile_own(kind, &attrs, false);
            }
        }
        Some(id)
    }

    /// Complete a bulk snapshot load by propagating every directory's descendant roll-up
    /// to its parent in one reverse-arena bottom-up pass (`parent.idx() < child.idx()` is
    /// guaranteed because snapshot records serialize parents before their children into a
    /// fresh arena).
    pub(crate) fn finish_snapshot_load(&mut self) {
        debug_assert!(self.free_head.is_none(), "snapshot load arena has no free slots");
        for slot in (1..self.arena.len()).rev() {
            let id = EntryId::at(slot, 0);
            if !self.entry(id).kind.is_dir() {
                continue;
            }
            let parent = self.entry(id).parent.expect("every non-root entry has a parent");
            crate::counters::bump(|c| c.rollup_merges += 1);
            self.merge_detached_descendants(parent, id);
        }
    }

    /// Insert one snapshot record beneath a parent whose id the caller already holds,
    /// maintaining eager roll-ups immediately (used by direct unit tests).
    #[cfg(test)]
    pub(crate) fn insert_loaded_child(
        &mut self,
        parent: EntryId,
        name: OsString,
        kind: EntryKind,
        attrs: Attrs,
    ) -> Option<EntryId> {
        let parent_entry = self.try_entry(parent)?;
        if parent_entry.kind != EntryKind::Dir || self.child(parent, &name).is_some() {
            return None;
        }
        let source = self.applying_source;
        let ext_id = (kind == EntryKind::File)
            .then(|| crate::classify::ext_bucket_with(&name, |bucket| self.intern_ext(bucket)));
        let id = self.alloc(Entry::new(
            NewEntry {
                parent: Some(parent),
                name: name.clone(),
                ext_id,
                ignored: false,
                source,
                kind,
                attrs,
            },
            true,
        ));
        self.insert_child(parent, name, id);
        self.merge_new_entry_upward(Some(parent), kind, &attrs, ext_id, false, true);
        if self.serving.is_some() {
            let path = self.path_of(id).expect("a newly loaded entry has a path");
            self.insert_serving_entry(&path, kind, attrs, id);
        }
        Some(id)
    }

    fn apply_remove<C: ConsequenceSink>(
        &mut self,
        path: &Path,
        stats: &mut ApplyStats,
        effects: &mut C,
    ) -> bool {
        let Some(id) = self.lookup(path) else {
            stats.unchanged += 1;
            return false;
        };
        if id == EntryId::ROOT {
            stats.unchanged += 1;
            return false;
        }
        self.remove_entry(id, stats, effects);
        true
    }

    /// Drop the unobserved scopes at or below `path`, which is gone: nothing there is left
    /// to observe, and a directory made there again is registered as it arrives.
    fn forget_unobserved<C: ConsequenceSink>(&mut self, path: &Path, effects: &mut C) {
        if !self.unobserved.iter().any(|scope| scope.starts_with(path)) {
            return;
        }
        let previous_index_state = self.state;
        let previous = self.freshness_at(path);
        self.unobserved.make_mut().retain(|scope| !scope.starts_with(path));
        let current = self.freshness_at(path);
        self.state.freshness = self.published_freshness();
        if previous != current {
            effects.state(|| StateTransition::Freshness {
                path: path.to_path_buf(),
                previous,
                current,
            });
        }
        if previous_index_state != self.state {
            effects.state(|| StateTransition::IndexState {
                previous: previous_index_state,
                current: self.state,
            });
        }
    }

    fn remove_entry<C: ConsequenceSink>(
        &mut self,
        id: EntryId,
        stats: &mut ApplyStats,
        effects: &mut C,
    ) {
        let removed_root = self.path_of(id).expect("a live entry has a path");
        self.forget_unobserved(&removed_root, effects);
        self.invalidate_content(&removed_root);
        self.remove_serving_subtree_semantics(id, &removed_root);
        let parent = self.entry(id).parent;
        let name = self.entry(id).name.clone();
        let contribution = self.contribution(id);
        let mut held_maximum =
            parent.is_some_and(|parent| self.may_hold_maximum(parent, &contribution));

        self.unmerge_upward(parent, &contribution);
        if let Some(parent) = parent {
            self.remove_child(parent, &name);
        }

        // Free the subtree iteratively; a recursive drop would blow the stack on deep
        // trees, which is exactly the shape this engine is built for.
        let mut queue = VecDeque::from([(id, removed_root)]);
        while let Some((node, path)) = queue.pop_front() {
            let entry = self.entry(node);
            let kind = entry.kind;
            let attrs = entry.attrs;
            let children: Vec<(OsString, EntryId)> = self
                .children_of(node)
                .expect("removed subtree entry is live")
                .map(|(name, child)| (name.to_os_string(), child))
                .collect();
            let ext_id = entry.ext_id();
            for (name, child) in children {
                queue.push_back((child, path.join(name)));
            }
            self.remove_serving_entry(&path, kind);
            effects.change(|| EffectiveChange::Removed { path, kind, attrs });
            // Give the extension back before the entry itself goes, so the interner
            // holds only what the tree still contains.
            if let Some(ext_id) = ext_id {
                self.release_ext(ext_id);
            }
            // A directory this batch queued for repair goes with the subtree, and with it
            // the queue's hold on every ancestor above it, which may still carry a value
            // only it was keeping honest; the parent takes its place. The check above
            // cannot stand in: a stale value it reads can answer no (`may_hold_maximum`).
            if kind.is_dir() && self.stale_maxima.remove(&node) {
                held_maximum = true;
            }
            self.free(node);
            stats.removed += 1;
        }

        // The max may have lived in what was just removed.
        if let Some(parent) = parent.filter(|_| held_maximum) {
            self.stale_maxima.insert(parent);
        }
    }

    fn invalidate_content(&mut self, path: &Path) {
        if let Some(content) = self.content.as_mut() {
            Arc::make_mut(content).invalidate(path);
        }
    }
}

/// Capture every child's expectation directly off its live entry, with no path work.
///
/// Both reconcile targets use this. The exclusive path once had a twin in `scan.rs`
/// that re-derived each expectation by joining a `PathBuf` and descending from the
/// root — two full descents and ~13 allocations per child to recover an `EntryId`
/// the iterator already held. The equivalence test below is what lets the twin stay
/// deleted.
pub(crate) fn collect_child_expectations(
    index: &Index,
    path: &Path,
) -> BTreeMap<OsString, PathExpectation> {
    index.children(path).map_or_else(BTreeMap::new, |children| {
        children
            .map(|(name, id)| {
                let entry = index.entry(id);
                let expectation = PathExpectation::new(
                    PathState::Present { kind: entry.kind, attrs: entry.attrs },
                    Some(index.identity(id)),
                    None,
                );
                (name.to_os_string(), expectation)
            })
            .collect()
    })
}

/// Split a relative path into its normal components, rejecting anything that escapes.
///
/// Returns `None` for paths containing `..`, a root, or a prefix — an index keyed by
/// relative path has no way to represent those, and silently normalizing them away would
/// let a delta write outside the tree it claims to describe.
/// The components are borrowed from `path`, not copied out of it.
///
/// Owning them cost an allocation per component, and this runs twice for every
/// operation in every batch — once to validate the path and once to apply it. On a
/// tree averaging eight levels deep that was on the order of eighteen allocations per
/// entry, all of them holding bytes that the caller's `PathBuf` already owned and
/// outlives. Only the returned `Vec` allocates now, and only where a slice is
/// genuinely needed.
/// The parent directory resolved for the previous upsert in a batch.
///
/// A walker reports a directory's children consecutively, so resolving the parent path
/// once per directory rather than once per entry removes the dominant cost of applying a
/// cold scan: a callgrind profile attributed about 25 path-component comparisons per
/// entry to the descent, and the component vector `normalize` builds is an allocation
/// per entry on top of that.
///
/// It is a single slot rather than a map on purpose.  A map would keep entries alive
/// across structural changes and turn every miss into a hash, where consecutive runs are
/// what the walker actually produces; one slot captures those and costs a path
/// comparison when it misses.  The slot holds an id, so it must be cleared whenever a
/// removal could unmake it — [`Index::apply_remove`], an invalidation, and the
/// kind-change removal inside an upsert all do.
#[derive(Default)]
struct ParentMemo {
    entry: Option<(PathBuf, EntryId)>,
}

impl ParentMemo {
    /// The id remembered for `dir`, if the last resolved parent was that directory.
    fn get(&self, dir: &Path) -> Option<EntryId> {
        self.entry.as_ref().filter(|(cached, _)| cached == dir).map(|&(_, id)| id)
    }

    fn set(&mut self, dir: &Path, id: EntryId) {
        match &mut self.entry {
            // Overwriting in place keeps this to one allocation per directory rather
            // than one per run, which matters because a wide tree alternates often.
            Some((cached, cached_id)) => {
                cached.clear();
                cached.push(dir);
                *cached_id = id;
            }
            slot => *slot = Some((dir.to_path_buf(), id)),
        }
    }

    fn clear(&mut self) {
        self.entry = None;
    }
}

/// Structural effects of accepted operations evaluated before the real mutation.
#[derive(Default)]
struct StructuralOverlay {
    // Only point lookup and subtree retention use these keys; no iteration order is
    // observed. Ordering every path on lookup and insert dominated public preflight.
    entries: HashMap<PathBuf, EntryKind>,
    removed_roots: Vec<PathBuf>,
}

impl StructuralOverlay {
    fn kind(&self, index: &Index, path: &Path) -> Option<EntryKind> {
        self.entries.get(path).copied().or_else(|| {
            (!self.removed_roots.iter().any(|removed| path.starts_with(removed)))
                .then(|| index.kind(path))
                .flatten()
        })
    }

    fn upsert(&mut self, index: &Index, path: &Path, kind: EntryKind) {
        if self.kind(index, path).is_some_and(|current| current != kind) {
            self.remove(index, path);
        }
        self.entries.insert(path.to_path_buf(), kind);
    }

    fn remove(&mut self, index: &Index, path: &Path) {
        if self.kind(index, path).is_none() {
            return;
        }
        self.entries.retain(|candidate, _| !candidate.starts_with(path));
        self.removed_roots.retain(|candidate| !candidate.starts_with(path));
        if !self.removed_roots.iter().any(|removed| path.starts_with(removed)) {
            self.removed_roots.push(path.to_path_buf());
        }
    }
}

fn normalize(path: &Path) -> Option<Vec<&OsStr>> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts)
}

fn prepare_observation(observation: &Observation) -> crate::Result<PreparedObservation> {
    let mut ops = Vec::with_capacity(observation.len());
    for observed in &observation.ops {
        let path = canonical_relative_path(observed.op.path())?;
        let op = match &observed.op {
            Op::Upsert { kind, attrs, .. } => Op::Upsert { path, kind: *kind, attrs: *attrs },
            Op::Remove { .. } => Op::Remove { path },
            Op::ControlUpsert { source, .. } => {
                if !crate::control::is_control_file(&path) {
                    return Err(crate::Error::InvalidControlPath(path));
                }
                Op::ControlUpsert { path, source: source.clone() }
            }
            Op::ControlRemove { .. } => {
                if !crate::control::is_control_file(&path) {
                    return Err(crate::Error::InvalidControlPath(path));
                }
                Op::ControlRemove { path }
            }
            Op::InvalidateSubtree { reason, .. } => Op::InvalidateSubtree { path, reason: *reason },
        };
        ops.push(ObservationOp { op, expectation: observed.expectation });
    }
    Ok(PreparedObservation {
        ops,
        ancestry: PreparedAncestry::General,
        #[cfg(test)]
        reject_before_apply: false,
    })
}

fn canonical_relative_path(path: &Path) -> crate::Result<PathBuf> {
    let mut canonical = PathBuf::with_capacity(path.as_os_str().as_encoded_bytes().len());
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                if !crate::path_identity::is_valid_normal_component(part) {
                    return Err(crate::Error::PathEscapesRoot(path.to_path_buf()));
                }
                canonical.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(crate::Error::PathEscapesRoot(path.to_path_buf()));
            }
        }
    }
    if canonical.has_root()
        || !canonical.components().all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(crate::Error::PathEscapesRoot(path.to_path_buf()));
    }
    Ok(canonical)
}

fn derive_impact(changes: &[EffectiveChange], state: &[StateTransition]) -> Impact {
    let mut domains_mask = 0_u8;
    let mut removed_subtrees = BTreeSet::new();
    let mut changed_paths = BTreeSet::new();
    let mut ancestor_paths = BTreeSet::new();
    let mut invalidated_indices = Vec::new();
    let mut all_dirty = false;
    let mut ancestor_visits = 0_u64;
    let count_impact = crate::counters::enabled();

    let escalate = |removed: &mut BTreeSet<PortablePath>,
                    changed: &mut BTreeSet<PortablePath>,
                    ancestors: &mut BTreeSet<PortablePath>,
                    all_dirty: &mut bool| {
        removed.clear();
        changed.clear();
        ancestors.clear();
        *all_dirty = true;
    };

    // Only a later directory removal can collapse earlier `removed_subtrees`, and only a
    // later removal of any kind can prune earlier `changed_paths`. Computing these two
    // indices once lets unrelated multi-thousand-file commits escalate immediately at 257
    // while child-before-parent removals still collapse before overflow (`A4`, `B7`).
    let last_dir_remove_idx = changes.iter().rposition(|change| {
        matches!(change, EffectiveChange::Removed { kind: EntryKind::Dir, .. })
    });
    let last_remove_idx =
        changes.iter().rposition(|change| matches!(change, EffectiveChange::Removed { .. }));
    let mut last_removed_native: Option<&Path> = None;

    for (idx, change) in changes.iter().enumerate() {
        match change {
            EffectiveChange::Inserted { .. } | EffectiveChange::Removed { .. } => {
                domains_mask |= crate::engine_contract::impact_domain_bit(ImpactDomain::Topology)
                    | crate::engine_contract::impact_domain_bit(ImpactDomain::Metadata)
                    | crate::engine_contract::impact_domain_bit(ImpactDomain::Classification)
                    | crate::engine_contract::impact_domain_bit(ImpactDomain::Aggregates)
                    | crate::engine_contract::impact_domain_bit(ImpactDomain::Content);
            }
            EffectiveChange::Updated { .. } => {
                domains_mask |= crate::engine_contract::impact_domain_bit(ImpactDomain::Metadata)
                    | crate::engine_contract::impact_domain_bit(ImpactDomain::Aggregates)
                    | crate::engine_contract::impact_domain_bit(ImpactDomain::Content);
            }
            EffectiveChange::ControlUpdated { .. } | EffectiveChange::Reclassified { .. } => {
                domains_mask |=
                    crate::engine_contract::impact_domain_bit(ImpactDomain::Classification)
                        | crate::engine_contract::impact_domain_bit(ImpactDomain::Aggregates);
            }
            EffectiveChange::ControlRefusalUpdated { .. } => {
                domains_mask |=
                    crate::engine_contract::impact_domain_bit(ImpactDomain::Classification);
            }
            EffectiveChange::Invalidated { .. } => {
                domains_mask |= crate::engine_contract::impact_domain_bit(ImpactDomain::State);
            }
        }
        if all_dirty {
            continue;
        }
        match change {
            EffectiveChange::Removed { path, .. } => {
                // Contiguous descendants emitted by `remove_subtree` are already covered
                // by their removed subtree root, avoiding portable encoding and set churn (`C2`).
                if last_removed_native.is_some_and(|prefix| path.starts_with(prefix)) {
                    continue;
                }
                let portable = crate::path_identity::portable_path(path);
                let inserted = insert_collapsed_removed_subtree(&mut removed_subtrees, &portable);
                if inserted {
                    last_removed_native = Some(path.as_path());
                }
                if !changed_paths.is_empty() {
                    prune_covered_by_prefix(&mut changed_paths, &portable);
                }
                if last_dir_remove_idx.is_none_or(|last| idx >= last)
                    && removed_subtrees.len() > MAX_REMOVED_SUBTREES
                {
                    escalate(
                        &mut removed_subtrees,
                        &mut changed_paths,
                        &mut ancestor_paths,
                        &mut all_dirty,
                    );
                }
            }
            EffectiveChange::Inserted { path, .. }
            | EffectiveChange::Updated { path, .. }
            | EffectiveChange::Reclassified { path, .. }
            | EffectiveChange::ControlUpdated { path, .. }
            | EffectiveChange::ControlRefusalUpdated { path, .. } => {
                last_removed_native = None;
                let portable = crate::path_identity::portable_path(path);
                changed_paths.insert(portable);
                if last_remove_idx.is_none_or(|last| idx >= last)
                    && changed_paths.len() > MAX_CHANGED_PATHS
                {
                    escalate(
                        &mut removed_subtrees,
                        &mut changed_paths,
                        &mut ancestor_paths,
                        &mut all_dirty,
                    );
                }
            }
            EffectiveChange::Invalidated { .. } => {
                last_removed_native = None;
                invalidated_indices.push(idx);
            }
        }
    }
    if !all_dirty
        && (removed_subtrees.len() > MAX_REMOVED_SUBTREES
            || changed_paths.len() > MAX_CHANGED_PATHS)
    {
        escalate(&mut removed_subtrees, &mut changed_paths, &mut ancestor_paths, &mut all_dirty);
    }

    // Insert strict ancestors only after all removals have collapsed so dead subdirectories
    // beneath a later parent removal never overflow `ancestor_paths` (`B7`, `C2`).
    if !all_dirty {
        for removed in &removed_subtrees {
            if !insert_strict_ancestors(
                removed,
                &changed_paths,
                Some(&removed_subtrees),
                &mut ancestor_paths,
                count_impact,
                &mut ancestor_visits,
            ) {
                escalate(
                    &mut removed_subtrees,
                    &mut changed_paths,
                    &mut ancestor_paths,
                    &mut all_dirty,
                );
                break;
            }
        }
    }
    if !all_dirty {
        for changed in &changed_paths {
            if !insert_strict_ancestors(
                changed,
                &changed_paths,
                None,
                &mut ancestor_paths,
                count_impact,
                &mut ancestor_visits,
            ) {
                escalate(
                    &mut removed_subtrees,
                    &mut changed_paths,
                    &mut ancestor_paths,
                    &mut all_dirty,
                );
                break;
            }
        }
    }
    if !all_dirty {
        for idx in invalidated_indices {
            let portable = crate::path_identity::portable_path(changes[idx].path());
            if !insert_self_and_ancestors(
                &portable,
                &changed_paths,
                &removed_subtrees,
                &mut ancestor_paths,
                count_impact,
                &mut ancestor_visits,
            ) {
                escalate(
                    &mut removed_subtrees,
                    &mut changed_paths,
                    &mut ancestor_paths,
                    &mut all_dirty,
                );
                break;
            }
        }
    }
    for transition in state {
        domains_mask |= crate::engine_contract::impact_domain_bit(ImpactDomain::State);
        if all_dirty {
            continue;
        }
        let portable = crate::path_identity::portable_path(transition.path());
        if !insert_self_and_ancestors(
            &portable,
            &changed_paths,
            &removed_subtrees,
            &mut ancestor_paths,
            count_impact,
            &mut ancestor_visits,
        ) {
            escalate(
                &mut removed_subtrees,
                &mut changed_paths,
                &mut ancestor_paths,
                &mut all_dirty,
            );
        }
    }

    if count_impact {
        let candidates =
            u64::try_from(changes.len().saturating_add(state.len())).unwrap_or(u64::MAX);
        let retained_dirty_paths = u64::try_from(
            removed_subtrees
                .len()
                .saturating_add(changed_paths.len())
                .saturating_add(ancestor_paths.len()),
        )
        .unwrap_or(u64::MAX);
        crate::counters::bump(|counts| {
            counts.impact_candidates = counts.impact_candidates.saturating_add(candidates);
            counts.impact_ancestor_visits =
                counts.impact_ancestor_visits.saturating_add(ancestor_visits);
            counts.impact_retained_dirty_paths =
                counts.impact_retained_dirty_paths.saturating_add(retained_dirty_paths);
            counts.impact_all_dirty = counts.impact_all_dirty.saturating_add(u64::from(all_dirty));
        });
    }

    Impact {
        domains: crate::engine_contract::impact_domains_from_mask(domains_mask),
        removed_subtrees: if all_dirty {
            Vec::new()
        } else {
            removed_subtrees.into_iter().collect()
        },
        changed_paths: if all_dirty { Vec::new() } else { changed_paths.into_iter().collect() },
        ancestor_paths: if all_dirty { Vec::new() } else { ancestor_paths.into_iter().collect() },
        all_dirty,
    }
}

fn commit_work(observations: u64, stats: ApplyStats) -> Work {
    Work {
        observations,
        unchanged: stats.unchanged,
        stale: stats.stale,
        resource_refused: stats.resource_refused,
        ..Work::default()
    }
}

fn insert_strict_ancestors(
    portable: &PortablePath,
    changed: &BTreeSet<PortablePath>,
    skip_removed: Option<&BTreeSet<PortablePath>>,
    ancestors: &mut BTreeSet<PortablePath>,
    count_impact: bool,
    ancestor_visits: &mut u64,
) -> bool {
    let text = portable.as_str();
    if text.is_empty() {
        return true;
    }
    // Single top-down O(d) walk: stop immediately upon hitting a removed prefix (`C2`).
    if count_impact {
        *ancestor_visits = ancestor_visits.saturating_add(1);
    }
    if skip_removed.is_some_and(|removed| removed.contains("")) {
        return true;
    }
    if !changed.contains("") && !ancestors.contains("") {
        ancestors.insert(PortablePath::new(String::new()));
        if ancestors.len() > MAX_ANCESTOR_PATHS {
            return false;
        }
    }
    for (slash_idx, _) in text.match_indices('/') {
        let parent = &text[..slash_idx];
        if count_impact {
            *ancestor_visits = ancestor_visits.saturating_add(1);
        }
        if skip_removed.is_some_and(|removed| removed.contains(parent)) {
            return true;
        }
        if !changed.contains(parent) && !ancestors.contains(parent) {
            ancestors.insert(PortablePath::new(parent.to_owned()));
            if ancestors.len() > MAX_ANCESTOR_PATHS {
                return false;
            }
        }
    }
    true
}

fn insert_self_and_ancestors(
    portable: &PortablePath,
    changed: &BTreeSet<PortablePath>,
    removed: &BTreeSet<PortablePath>,
    ancestors: &mut BTreeSet<PortablePath>,
    count_impact: bool,
    ancestor_visits: &mut u64,
) -> bool {
    let text = portable.as_str();
    if count_impact {
        *ancestor_visits = ancestor_visits.saturating_add(1);
    }
    if removed.contains("") {
        return true;
    }
    if !changed.contains("") && !ancestors.contains("") {
        ancestors.insert(PortablePath::new(String::new()));
        if ancestors.len() > MAX_ANCESTOR_PATHS {
            return false;
        }
    }
    if text.is_empty() {
        return true;
    }
    for (slash_idx, _) in text.match_indices('/') {
        let parent = &text[..slash_idx];
        if count_impact {
            *ancestor_visits = ancestor_visits.saturating_add(1);
        }
        if removed.contains(parent) {
            return true;
        }
        if !changed.contains(parent) && !ancestors.contains(parent) {
            ancestors.insert(PortablePath::new(parent.to_owned()));
            if ancestors.len() > MAX_ANCESTOR_PATHS {
                return false;
            }
        }
    }
    if count_impact {
        *ancestor_visits = ancestor_visits.saturating_add(1);
    }
    if removed.contains(text) {
        return true;
    }
    if !changed.contains(portable) && !ancestors.contains(portable) {
        ancestors.insert(portable.clone());
        if ancestors.len() > MAX_ANCESTOR_PATHS {
            return false;
        }
    }
    true
}

fn same_target(
    current: Option<EntryIdentity>,
    expected: Option<EntryIdentity>,
    require_structure: bool,
) -> bool {
    match (current, expected) {
        (Some(current), Some(expected)) => current.same_target(expected, require_structure),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_contract::ObservationOp;
    use std::sync::{Arc, Barrier};

    /// Every entry of every index pays for one arena slot, so the slot is exactly its entry
    /// and the entry holds nothing every file does not need: directory state sits behind
    /// one pointer, a parent link needs no tag, and the generation lives in the entry.
    ///
    /// The budget is the slot diet's (performance-frontier research, finding 6 and H22):
    /// the public 48-byte `Attrs`, a boxed name, the directory pointer, and the parent
    /// link, generation, revision, extension, and three one-byte facts at their narrowest.
    #[test]
    fn reusable_entry_keeps_directory_state_out_of_line() {
        let entry_bytes = std::mem::size_of::<Entry>();
        assert_eq!(
            std::mem::size_of::<Option<EntryId>>(),
            std::mem::size_of::<EntryId>(),
            "a parent link needs no tag"
        );
        assert_eq!(std::mem::size_of::<Slot>(), entry_bytes, "an occupied slot is its entry");
        #[cfg(target_pointer_width = "64")]
        assert!(entry_bytes <= 96, "an entry fits the slot budget: {entry_bytes} bytes");
    }

    /// The maintained activity costs each directory one `i64` per clock, not an
    /// `Option<Times>`'s 24 bytes (review C12 on #191).
    #[test]
    fn maintained_activity_adds_sixteen_bytes_per_directory() {
        assert_eq!(std::mem::size_of::<Times>(), 2 * std::mem::size_of::<i64>());
        assert_eq!(
            std::mem::size_of::<InternedPartitionRollUp>(),
            std::mem::size_of::<InternedRollUp>()
                + std::mem::size_of::<Option<Box<InternedRollUp>>>()
                + std::mem::size_of::<Times>()
        );
    }

    #[test]
    fn detached_children_store_each_name_once_and_promote_on_mutation() {
        let mut builder = DetachedIndexBuilder::new(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
        );
        builder
            .push_directory(&mut crate::scan::DetachedDirectory {
                path: PathBuf::new(),
                children: vec![
                    crate::scan::DetachedChild {
                        name: OsString::from("dir"),
                        kind: EntryKind::Dir,
                        attrs: Attrs::default(),
                        position: 0,
                    },
                    crate::scan::DetachedChild {
                        name: OsString::from("z.txt"),
                        kind: EntryKind::File,
                        attrs: file_attrs(1, 1),
                        position: 1,
                    },
                ],
                control: None,
            })
            .expect("detached root listing");
        builder
            .push_directory(&mut crate::scan::DetachedDirectory {
                path: PathBuf::from("dir"),
                children: vec![
                    crate::scan::DetachedChild {
                        name: OsString::from("z.txt"),
                        kind: EntryKind::File,
                        attrs: file_attrs(2, 2),
                        position: 0,
                    },
                    crate::scan::DetachedChild {
                        name: OsString::from("a.txt"),
                        kind: EntryKind::File,
                        attrs: file_attrs(3, 3),
                        position: 1,
                    },
                ],
                control: None,
            })
            .expect("detached child listing");
        let mut index = builder.finish();
        let directory = index.lookup(Path::new("dir")).expect("detached directory");

        assert!(index.entry(EntryId::ROOT).directory().children.is_sorted());
        assert!(index.entry(directory).directory().children.is_sorted());
        assert_eq!(
            index
                .children(Path::new("dir"))
                .expect("directory children")
                .map(|(name, _)| name.to_os_string())
                .collect::<Vec<_>>(),
            [OsString::from("a.txt"), OsString::from("z.txt")]
        );

        index.apply_ok(&Observation::new(vec![upsert(
            "dir/m.txt",
            EntryKind::File,
            file_attrs(4, 4),
        )]));

        assert!(index.entry(EntryId::ROOT).directory().children.is_sorted());
        assert!(index.entry(directory).directory().children.is_mutable());
        assert_eq!(
            index
                .children(Path::new("dir"))
                .expect("directory children")
                .map(|(name, _)| name.to_os_string())
                .collect::<Vec<_>>(),
            [OsString::from("a.txt"), OsString::from("m.txt"), OsString::from("z.txt")]
        );
    }

    /// A folded builder keeps the largest files as entries, counts every file in the
    /// roll-ups, tallies the rest in their directory, keeps the last observation of a
    /// repeated name as the full builder does, keeps no extension tallies, and leaves the
    /// names of the files it folded at once in the listing, for the walker to free.
    #[test]
    fn a_folded_builder_keeps_the_largest_files_and_leaves_folded_names_to_the_walker() {
        let child = |name: &str, kind, size, position| crate::scan::DetachedChild {
            name: OsString::from(name),
            kind,
            attrs: file_attrs(size, 1),
            position,
        };
        let mut builder = DetachedIndexBuilder::new(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
        )
        .folding(crate::execution::TreeRetention {
            largest_files: 2,
            size: crate::query::SizeMetric::Apparent,
        });
        let mut root = crate::scan::DetachedDirectory {
            path: PathBuf::new(),
            children: vec![
                child("small.log", EntryKind::File, 1, 0),
                child("dir", EntryKind::Dir, 0, 1),
                child("big.bin", EntryKind::File, 50, 2),
                child("twice.txt", EntryKind::File, 3, 3),
                child("twice.txt", EntryKind::File, 40, 4),
                child("mid.rs", EntryKind::File, 5, 5),
            ],
            control: Some(Op::ControlUpsert {
                path: PathBuf::from(".gitignore"),
                source: b"*.log\n".to_vec(),
            }),
        };
        builder.push_directory(&mut root).expect("root listing");
        // `big.bin` and `mid.rs` filled the heap; `small.log` was turned away at once, so
        // its name is still in the listing; `twice.txt` then displaced `mid.rs`, whose name
        // the heap already held.
        let left: Vec<_> =
            root.children.iter().filter(|child| !child.name.is_empty()).map(|c| &c.name).collect();
        assert_eq!(left, [&OsString::from("small.log")]);

        let index = builder.finish();
        assert!(index.is_folded());
        assert_eq!(index.len(), 4, "the root, the directory, and the two largest files");
        assert_eq!(
            index
                .children(Path::new(""))
                .expect("root children")
                .map(|(name, _)| name.to_os_string())
                .collect::<Vec<_>>(),
            [OsString::from("big.bin"), OsString::from("dir"), OsString::from("twice.txt")],
            "kept files join their directory in name order"
        );
        assert_eq!(index.attrs(Path::new("twice.txt")), Some(&file_attrs(40, 1)));
        let total = index.total();
        assert_eq!((total.files, total.dirs, total.bytes), (4, 1, 96));
        assert!(total.by_ext.is_empty(), "a folded index keeps no extension tallies");
        assert_eq!(
            index.partition_total().expect("observed").unignored.bytes,
            95,
            "the folded ignored file left the unignored partition"
        );
        assert_eq!(
            index.folded_children(EntryId::ROOT),
            Some(FoldedFiles {
                files: 2,
                bytes: 6,
                allocated: 1_024,
                ignored: crate::query::IgnoredSize { bytes: 1, allocated: 512 },
            })
        );
        assert!(index.children_classification_known(Path::new("")));
        let dir = index.lookup(Path::new("dir")).expect("the directory");
        assert_eq!(index.folded_children(dir), None, "nothing was folded there");
    }

    /// A file the heap displaces folds into its own directory, not into the directory of
    /// the file that displaced it, which is listed later and elsewhere.
    #[test]
    fn a_displaced_file_folds_into_its_own_directory() {
        let child = |name: &str, kind, size, position| crate::scan::DetachedChild {
            name: OsString::from(name),
            kind,
            attrs: file_attrs(size, 1),
            position,
        };
        let listing = |path: &str, children| crate::scan::DetachedDirectory {
            path: PathBuf::from(path),
            children,
            control: None,
        };
        let mut builder = DetachedIndexBuilder::new(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
        )
        .folding(crate::execution::TreeRetention {
            largest_files: 1,
            size: crate::query::SizeMetric::Apparent,
        });
        builder
            .push_directory(&mut listing(
                "",
                vec![child("first", EntryKind::File, 10, 0), child("dir", EntryKind::Dir, 0, 1)],
            ))
            .expect("root listing");
        builder
            .push_directory(&mut listing("dir", vec![child("larger", EntryKind::File, 20, 0)]))
            .expect("nested listing");
        let index = builder.finish();
        assert_eq!(
            index.folded_children(EntryId::ROOT),
            Some(FoldedFiles { files: 1, bytes: 10, allocated: 512, ..FoldedFiles::default() })
        );
        let dir = index.lookup(Path::new("dir")).expect("the directory");
        assert_eq!(index.folded_children(dir), None);
        assert_eq!(index.kind(Path::new("dir/larger")), Some(EntryKind::File));
        assert_eq!(index.kind(Path::new("first")), None);
        assert_eq!(index.total().bytes, 30, "both files count in the totals");
    }

    #[test]
    fn detached_builder_tolerates_a_duplicate_readdir_name() {
        let mut builder = DetachedIndexBuilder::new(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
        );
        let twice = |position, mtime_ns| crate::scan::DetachedChild {
            name: OsString::from("twice.txt"),
            kind: EntryKind::File,
            attrs: file_attrs(1, mtime_ns),
            position,
        };
        let result = builder.push_directory(&mut crate::scan::DetachedDirectory {
            path: PathBuf::new(),
            children: vec![twice(0, 1), twice(1, 2)],
            control: None,
        });
        assert!(result.is_ok(), "a duplicate listing name must not fail the scan: {result:?}");
        let detached = builder.finish();
        assert_eq!(detached.total().files, 1);
        assert_eq!(detached.attrs(Path::new("twice.txt")), Some(&file_attrs(1, 2)));

        // The streaming reducer tolerates the same input, and keeps the same observation.
        let mut streaming = Index::new("/root");
        streaming
            .apply_scanner_baseline(crate::scan::ScannerBatch::from_ops(vec![
                upsert("twice.txt", EntryKind::File, file_attrs(1, 1)),
                upsert("twice.txt", EntryKind::File, file_attrs(1, 2)),
            ]))
            .expect("streaming tolerates a re-upsert");
        assert_eq!(streaming.total(), detached.total());
        assert_eq!(streaming.attrs(Path::new("twice.txt")), detached.attrs(Path::new("twice.txt")));
    }

    #[test]
    fn detached_builder_accepts_the_repeated_walk_of_a_duplicated_directory() {
        let child = |name: &str, kind, attrs, position| crate::scan::DetachedChild {
            name: OsString::from(name),
            kind,
            attrs,
            position,
        };
        let listing = |path: &str, children| crate::scan::DetachedDirectory {
            path: PathBuf::from(path),
            children,
            control: None,
        };
        let mut builder = DetachedIndexBuilder::new(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
        );
        // The enumerator returned `dir` twice, and `swapped` first as a directory and then
        // as the file that replaced it.
        builder
            .push_directory(&mut listing(
                "",
                vec![
                    child("dir", EntryKind::Dir, file_attrs(0, 1), 0),
                    child("swapped", EntryKind::Dir, file_attrs(0, 1), 1),
                    child("dir", EntryKind::Dir, file_attrs(0, 2), 2),
                    child("swapped", EntryKind::File, file_attrs(5, 2), 3),
                ],
            ))
            .expect("root listing with repeated names");
        // The walker lists `dir`, and everything below it, once per observation.
        for _ in 0..2 {
            builder
                .push_directory(&mut listing(
                    "dir",
                    vec![child("nested", EntryKind::Dir, file_attrs(0, 3), 0)],
                ))
                .expect("each walk of the repeated directory");
            builder
                .push_directory(&mut listing(
                    "dir/nested",
                    vec![child("file.txt", EntryKind::File, file_attrs(4, 4), 0)],
                ))
                .expect("each walk below the repeated directory");
        }
        // It also lists the directory observation that the file superseded.
        builder
            .push_directory(&mut listing(
                "swapped",
                vec![child("stale.txt", EntryKind::File, file_attrs(6, 5), 0)],
            ))
            .expect("the superseded directory's walk");
        // A listing that no repeated name explains is still an ancestry failure.
        let error = builder
            .push_directory(&mut listing("elsewhere", Vec::new()))
            .expect_err("a listing whose parent was never listed");
        assert!(matches!(
            error,
            crate::Error::UnknownAncestry { path, .. } if path == Path::new("elsewhere")
        ));

        let index = builder.finish();
        assert_eq!(index.attrs(Path::new("dir")), Some(&file_attrs(0, 2)));
        assert_eq!(index.kind(Path::new("swapped")), Some(EntryKind::File));
        assert!(index.lookup(Path::new("swapped/stale.txt")).is_none());
        let total = index.total();
        assert_eq!((total.files, total.dirs, total.bytes), (2, 2, 9));
    }

    #[test]
    fn detached_builder_drains_an_applied_listing_for_its_worker() {
        // H159: the scan hands each listing back to the worker that allocated it, so the
        // builder must leave an applied listing's buffers in place and empty.
        let child = |name: &str, kind, position| crate::scan::DetachedChild {
            name: OsString::from(name),
            kind,
            attrs: file_attrs(1, 1),
            position,
        };
        let mut builder = DetachedIndexBuilder::new(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
        );
        let mut root = crate::scan::DetachedDirectory {
            path: PathBuf::new(),
            children: vec![child("z.txt", EntryKind::File, 0), child("dir", EntryKind::Dir, 1)],
            control: Some(Op::ControlUpsert {
                path: PathBuf::from(".gitignore"),
                source: b"*.log\n".to_vec(),
            }),
        };
        let (buffer, capacity) = (root.children.as_ptr(), root.children.capacity());
        builder.push_directory(&mut root).expect("root listing");
        assert_eq!(root.path, PathBuf::new());
        assert!(root.children.is_empty());
        assert_eq!((root.children.as_ptr(), root.children.capacity()), (buffer, capacity));
        assert!(root.control.is_none(), "the control is applied, not left to be applied twice");

        // A listing the builder does not apply keeps its children for the worker to drop.
        let mut orphan = crate::scan::DetachedDirectory {
            path: PathBuf::from("elsewhere"),
            children: vec![child("kept.txt", EntryKind::File, 0)],
            control: None,
        };
        builder.push_directory(&mut orphan).expect_err("a listing whose parent was never listed");
        assert_eq!(orphan.children.len(), 1);

        let index = builder.finish();
        assert_eq!(index.kind(Path::new("dir")), Some(EntryKind::Dir));
        assert_eq!(index.kind(Path::new("z.txt")), Some(EntryKind::File));
        assert_eq!(index.total().files, 1);
    }

    fn file_attrs(size: u64, mtime_ns: i64) -> Attrs {
        Attrs {
            size,
            allocated: size.div_ceil(512) * 512,
            mtime_ns,
            ctime_ns: mtime_ns,
            inode: size.wrapping_mul(31).wrapping_add(mtime_ns.unsigned_abs()),
            dev: 1,
        }
    }

    fn upsert(path: &str, kind: EntryKind, attrs: Attrs) -> Op {
        Op::Upsert { path: PathBuf::from(path), kind, attrs }
    }

    fn assert_serving_indexes(index: &Index) {
        let serving = index.serving.as_ref().expect("test index has serving state");
        let mut entries = BTreeMap::new();
        let mut children = BTreeMap::<PathBuf, PortableChildren>::new();
        let mut semantic_by_directory =
            BTreeMap::<EntryId, (BTreeMap<String, ExtTally>, BTreeMap<String, ExtTally>)>::new();
        let mut semantic_refcounts = BTreeMap::<String, u64>::new();
        let mut pending = vec![(EntryId::ROOT, PathBuf::new(), vec![EntryId::ROOT])];
        while let Some((parent_id, parent_path, ancestors)) = pending.pop() {
            let facts: Vec<_> = index
                .children_of(parent_id)
                .expect("live directory")
                .map(|(name, id)| (name.to_os_string(), id))
                .collect();
            for (name, id) in facts {
                let path = parent_path.join(&name);
                let kind = index.kind_of(id).expect("live child");
                let portable = crate::opened::read::portable_path(&path);
                entries.insert(portable, id);
                if kind == EntryKind::File {
                    let semantic = index.classify(&path).file_type.as_str().to_string();
                    *semantic_refcounts.entry(semantic.clone()).or_default() += 1;
                    let attrs = *index.attrs(&path).expect("live child has attributes");
                    let ignored = index.entry(id).ignored;
                    for ancestor in &ancestors {
                        let partition = semantic_by_directory.entry(*ancestor).or_default();
                        let all = partition.0.entry(semantic.clone()).or_default();
                        all.files += 1;
                        all.bytes += attrs.size;
                        all.allocated += attrs.allocated;
                        if !ignored {
                            let unignored = partition.1.entry(semantic.clone()).or_default();
                            unignored.files += 1;
                            unignored.bytes += attrs.size;
                            unignored.allocated += attrs.allocated;
                        }
                    }
                }
                let partition = children.entry(parent_path.clone()).or_default();
                let portable_name = crate::opened::read::portable_component(&name);
                if kind.is_dir() {
                    partition.directories.insert(portable_name, id);
                } else {
                    partition.nondirectories.insert(portable_name, id);
                }
                if kind.is_dir() {
                    let mut child_ancestors = ancestors.clone();
                    child_ancestors.insert(0, id);
                    pending.push((id, path, child_ancestors));
                }
            }
        }

        assert_eq!(serving.portable_entries, entries);
        let actual_semantics: BTreeMap<_, _> = serving
            .semantic_by_directory
            .iter()
            .map(|(directory, partitions)| {
                let named = |source: &BTreeMap<u32, ExtTally>| {
                    source
                        .iter()
                        .map(|(semantic, tally)| {
                            let name = serving.semantic_names[*semantic as usize]
                                .as_ref()
                                .expect("live semantic has a name")
                                .clone();
                            (name, *tally)
                        })
                        .collect()
                };
                (*directory, (named(&partitions.all), named(partitions.unignored_ref())))
            })
            .collect();
        assert_eq!(actual_semantics, semantic_by_directory);
        let actual_refcounts: BTreeMap<_, _> = serving
            .semantic_ids
            .iter()
            .map(|(name, semantic)| (name.clone(), serving.semantic_refcounts[*semantic as usize]))
            .collect();
        assert_eq!(actual_refcounts, semantic_refcounts);
        assert_eq!(serving.portable_children, children);

        // Every retained entry has a portable name, and the names are unique. The second
        // half is what the escaping has to earn: `%` is escaped in every name precisely so
        // a file called `x%FF` and one whose bytes are `x\xff` cannot collide here.
        assert_eq!(
            u64::try_from(serving.portable_entries.len()).expect("entry count fits u64"),
            index.len().saturating_sub(1),
            "every retained non-root entry has exactly one portable name"
        );
    }

    #[test]
    fn portable_indexes_conserve_insert_kind_change_and_subtree_removal() {
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![
            upsert("dir", EntryKind::Dir, Attrs::default()),
            upsert("dir/a", EntryKind::File, file_attrs(1, 1)),
            upsert("replace", EntryKind::File, file_attrs(2, 2)),
        ]));
        assert_serving_indexes(&index);

        index.apply_ok(&Observation::new(vec![
            upsert("replace", EntryKind::Dir, Attrs::default()),
            upsert("replace/child", EntryKind::File, file_attrs(3, 3)),
        ]));
        assert_serving_indexes(&index);

        index.apply_ok(&Observation::new(vec![upsert("dir/a", EntryKind::File, file_attrs(4, 9))]));
        assert_serving_indexes(&index);

        // Same-kind attribute updates of entries that hold no semantic tally: a symlink
        // re-created in place (`ln -sfn`) and a special entry replaced by another. Every
        // file here is extensionless, so each non-file shares its classification with a
        // real file, and a non-file update that touched semantics would move that file's
        // tally rather than fail loudly.
        index.apply_ok(&Observation::new(vec![
            upsert("dir/current", EntryKind::Symlink, file_attrs(5, 5)),
            upsert("dir/pipe", EntryKind::Other, file_attrs(6, 6)),
        ]));
        assert_serving_indexes(&index);
        index.apply_ok(&Observation::new(vec![
            upsert("dir/current", EntryKind::Symlink, file_attrs(7, 7)),
            upsert("dir/pipe", EntryKind::Other, file_attrs(8, 8)),
        ]));
        assert_serving_indexes(&index);

        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("replace") }]));
        assert_serving_indexes(&index);
        assert_eq!(
            index.portable_entries().keys().map(crate::PortablePath::as_str).collect::<Vec<_>>(),
            vec!["dir", "dir/a", "dir/current", "dir/pipe"]
        );
    }

    /// A symlink or special entry holds no semantic tally, so updating one must neither
    /// panic looking for a tally it never had nor subtract from a real file's.
    ///
    /// Both failures were reachable from ordinary filesystem churn on an opened root. With
    /// no file of the same classification, the update panicked inside the commit while the
    /// index write guard was held, poisoning the root. With one, it silently subtracted the
    /// link's attributes from that file's tally and released the file's interned type, so
    /// the file's own later removal panicked instead.
    #[test]
    fn non_file_attrs_updates_leave_file_semantics_untouched() {
        for kind in [EntryKind::Symlink, EntryKind::Other] {
            let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
                "/root",
                ScanScope::default(),
                crate::classify::TypeRegistry::compiled_shared(),
                DEFAULT_JOURNAL_CAPACITY_BYTES,
            );
            index.apply_ok(&Observation::new(vec![upsert("current", kind, file_attrs(1, 1))]));
            assert_serving_indexes(&index);
            index.apply_ok(&Observation::new(vec![upsert("current", kind, file_attrs(1, 2))]));
            assert_serving_indexes(&index);

            index.apply_ok(&Observation::new(vec![upsert(
                "notes",
                EntryKind::File,
                file_attrs(5, 3),
            )]));
            assert_serving_indexes(&index);
            index.apply_ok(&Observation::new(vec![upsert("current", kind, file_attrs(4, 4))]));
            assert_serving_indexes(&index);

            index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("notes") }]));
            assert_serving_indexes(&index);
        }
    }

    /// Escaping touches exactly three things and leaves everything else byte-identical.
    ///
    /// The rule is narrow on purpose: a byte that is not valid UTF-8, `%` itself (`%25`),
    /// and a backslash (`%5C`). Everything else — spaces, non-ASCII scalars, punctuation —
    /// passes through, because this produces a JSON string rather than a URL and mangling
    /// readable names would be a cost with no benefit.
    #[test]
    fn escaping_touches_only_invalid_bytes_percent_and_backslash() {
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![
            upsert("dir", EntryKind::Dir, Attrs::default()),
            upsert("dir/plain.txt", EntryKind::File, file_attrs(1, 1)),
            upsert("café", EntryKind::Dir, Attrs::default()),
            upsert("café/naïve.txt", EntryKind::File, file_attrs(2, 2)),
            upsert("日本語.md", EntryKind::File, file_attrs(3, 3)),
            upsert("a b", EntryKind::Dir, Attrs::default()),
            upsert("a b/c d.txt", EntryKind::File, file_attrs(5, 5)),
            upsert("100%.txt", EntryKind::File, file_attrs(4, 4)),
        ]));

        let names: Vec<_> =
            index.portable_entries().keys().map(crate::PortablePath::as_str).collect();
        assert_eq!(
            names,
            vec![
                "100%25.txt",
                "a b",
                "a b/c d.txt",
                "café",
                "café/naïve.txt",
                "dir",
                "dir/plain.txt",
                "日本語.md",
            ],
            "only invalid bytes, literal percent, and backslashes are rewritten"
        );

        // On Unix, a literal backslash escapes to %5C (0x25) and sorts before bytes in
        // 0x26..=0x5B such as `-` (0x2D) and `Z` (0x5A).
        #[cfg(unix)]
        {
            index.apply_ok(&Observation::new(vec![
                upsert("a\\b", EntryKind::Dir, Attrs::default()),
                upsert("a\\b/inner.txt", EntryKind::File, file_attrs(6, 6)),
                upsert("a\\b.txt", EntryKind::File, file_attrs(7, 7)),
                upsert("a-b.txt", EntryKind::File, file_attrs(8, 8)),
                upsert("aZb.txt", EntryKind::File, file_attrs(9, 9)),
            ]));
            let ordered: Vec<_> = index
                .portable_entries()
                .keys()
                .map(crate::PortablePath::as_str)
                .filter(|name| name.starts_with('a'))
                .collect();
            assert_eq!(
                ordered,
                vec![
                    "a b",
                    "a b/c d.txt",
                    "a%5Cb",
                    "a%5Cb.txt",
                    "a%5Cb/inner.txt",
                    "a-b.txt",
                    "aZb.txt",
                ]
            );
        }
    }

    #[test]
    fn declared_exact_names_roll_up_under_semantic_type_by_ancestor_and_partition() {
        let types = Arc::new(
            crate::classify::TypeRegistry::from_manifest(
                "[[kind]]\nid = \"make\"\nfamily = \"code\"\nfilenames = [\"Makefile\"]\n",
            )
            .expect("custom registry"),
        );
        let scope =
            ScanScope { type_rules_fingerprint: types.fingerprint(), ..ScanScope::default() };
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            scope,
            types,
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![
            upsert("Makefile", EntryKind::File, file_attrs(2, 1)),
            upsert("dir", EntryKind::Dir, Attrs::default()),
            upsert("dir/Makefile", EntryKind::File, file_attrs(3, 2)),
            upsert("dir/notes", EntryKind::File, file_attrs(5, 3)),
        ]));

        let serving = index.serving.as_ref().expect("opened test index");
        let make = serving.semantic_ids["make"];
        let root = &serving.semantic_by_directory[&EntryId::ROOT];
        assert_eq!(root.all[&make], ExtTally { files: 2, bytes: 5, allocated: 1_024 });
        assert_eq!(root.unignored_ref(), &root.all);
        assert!(root.unignored.is_none(), "clean subtree keeps lazy unignored None");

        let directory = index.lookup(Path::new("dir")).expect("directory");
        let nested = &serving.semantic_by_directory[&directory];
        assert_eq!(nested.all[&make], ExtTally { files: 1, bytes: 3, allocated: 512 });
        assert_eq!(nested.unignored_ref(), &nested.all);
        assert!(nested.unignored.is_none());
    }

    #[test]
    #[ignore = "manual opened-root commit-cost evidence"]
    fn measure_opened_serving_commit_cost() {
        const DIRECTORY_COUNT: usize = 100;
        const FILES_PER_DIRECTORY: usize = 100;
        const SAMPLE_COUNT: usize = 7;

        let mut operations = Vec::with_capacity(
            DIRECTORY_COUNT.saturating_mul(FILES_PER_DIRECTORY.saturating_add(1)),
        );
        for directory in 0..DIRECTORY_COUNT {
            let parent = format!("d{directory:03}");
            operations.push(upsert(&parent, EntryKind::Dir, Attrs::default()));
            for file in 0..FILES_PER_DIRECTORY {
                let size = u64::try_from(file).expect("the probe file count fits u64") + 1;
                let mtime = i64::try_from(file).expect("the probe file count fits i64");
                let name = if file == 0 {
                    format!("{parent}/Makefile")
                } else {
                    format!("{parent}/f{file:03}.rs")
                };
                operations.push(upsert(&name, EntryKind::File, file_attrs(size, mtime)));
            }
        }
        let observation = Observation::new(operations);
        let types = crate::classify::TypeRegistry::compiled_shared();
        let scope =
            ScanScope { type_rules_fingerprint: types.fingerprint(), ..ScanScope::default() };
        let measure = |opened: bool| {
            let mut index = if opened {
                Index::new_opened_with_scope_types_and_journal_capacity_bytes(
                    "/root",
                    scope,
                    Arc::clone(&types),
                    DEFAULT_JOURNAL_CAPACITY_BYTES,
                )
            } else {
                Index::new_with_scope_types_and_journal_capacity_bytes(
                    "/root",
                    scope,
                    Arc::clone(&types),
                    DEFAULT_JOURNAL_CAPACITY_BYTES,
                )
            };
            let started = std::time::Instant::now();
            index.apply_ok(&observation);
            let elapsed = started.elapsed();
            std::hint::black_box(index.len());
            (elapsed, index)
        };

        let _ = measure(false);
        let _ = measure(true);
        let mut detached = Vec::with_capacity(SAMPLE_COUNT);
        let mut opened = Vec::with_capacity(SAMPLE_COUNT);
        let mut last_opened = None;
        for sample in 0..SAMPLE_COUNT {
            if sample % 2 == 0 {
                detached.push(measure(false).0);
                let (duration, index) = measure(true);
                opened.push(duration);
                last_opened = Some(index);
            } else {
                let (duration, index) = measure(true);
                opened.push(duration);
                last_opened = Some(index);
                detached.push(measure(false).0);
            }
        }
        detached.sort_unstable();
        opened.sort_unstable();
        let detached_median = detached[SAMPLE_COUNT / 2];
        let opened_median = opened[SAMPLE_COUNT / 2];
        let ratio = opened_median.as_secs_f64() / detached_median.as_secs_f64();

        let index = last_opened.expect("an opened sample ran");
        let serving = index.serving.as_ref().expect("opened sample has serving indexes");
        let semantic_rows: usize = serving
            .semantic_by_directory
            .values()
            .map(|partitions| {
                partitions.all.len() + partitions.unignored.as_ref().map_or(0, BTreeMap::len)
            })
            .sum();
        eprintln!(
            "entries={} detached_median_us={} opened_median_us={} ratio={ratio:.3} \
             portable_rows={} child_rows={} semantic_rows={}",
            index.len(),
            detached_median.as_micros(),
            opened_median.as_micros(),
            serving.portable_entries.len(),
            serving
                .portable_children
                .values()
                .map(|children| children.directories.len() + children.nondirectories.len())
                .sum::<usize>(),
            semantic_rows,
        );
    }

    #[test]
    fn detached_indexes_never_allocate_or_populate_serving_state() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("dir", EntryKind::Dir, Attrs::default()),
            upsert("dir/a", EntryKind::File, file_attrs(1, 1)),
        ]));

        assert!(index.serving.is_none());
        assert!(index.portable_children(Path::new("dir")).is_none());
    }

    #[test]
    fn insert_loaded_child_skips_serving_path_when_serving_is_off() {
        let mut index = Index::new("/root");
        let id = index
            .insert_loaded_child(
                EntryId::ROOT,
                OsString::from("a.rs"),
                EntryKind::File,
                file_attrs(4, 1),
            )
            .expect("parent is a live directory");
        assert!(!index.serving_indexes_enabled());
        assert_eq!(index.path_of(id), Some(PathBuf::from("a.rs")));
        assert_eq!(index.lookup(Path::new("a.rs")), Some(id));
        assert_eq!(index.total().files, 1);
    }

    #[test]
    fn insert_loaded_child_fills_serving_when_enabled() {
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        let id = index
            .insert_loaded_child(
                EntryId::ROOT,
                OsString::from("a.rs"),
                EntryKind::File,
                file_attrs(4, 1),
            )
            .expect("parent is a live directory");
        assert!(index.serving_indexes_enabled());
        assert_eq!(index.path_of(id), Some(PathBuf::from("a.rs")));
        let serving = index.serving.as_ref().expect("opened test index");
        assert!(serving.portable_entries.keys().any(|path| path.as_str() == "a.rs"));
    }

    #[test]
    fn opened_entry_values_project_name_identity_without_retaining_it_on_detached_entries() {
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![upsert(
            "bundle.umd.min.js",
            EntryKind::File,
            file_attrs(7, 1),
        )]));

        let row = index.entry_value(Path::new("bundle.umd.min.js")).expect("entry value");
        let identity = row.classification.expect("regular files carry name identity");
        assert_eq!(identity.logical_extension(), Some(".min.js"));
        assert_eq!(identity.canonical_extension(), Some(".js"));
        assert_eq!(identity.kind_id(), Some("javascript"));
        assert_eq!(identity.content_family(), crate::classify::ContentFamily::Code);
    }

    #[test]
    fn a_shared_snapshot_drops_opened_root_serving_state() {
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![upsert("a.txt", EntryKind::File, file_attrs(1, 1))]));
        assert!(index.serving_indexes_enabled());

        let snapshot = IndexHandle::new(index).snapshot().expect("detached snapshot");

        assert!(!snapshot.serving_indexes_enabled());
        assert_eq!(snapshot.total().files, 1);
    }

    #[test]
    #[should_panic(expected = "an index's registry must match its semantic scope")]
    fn an_index_cannot_claim_a_registry_different_from_its_scope() {
        let types = Arc::new(
            crate::classify::TypeRegistry::from_manifest(
                "[[kind]]\nid = \"notes\"\nfamily = \"prose\"\nextensions = [\"rs\"]\n",
            )
            .expect("custom registry"),
        );

        let _ = Index::new_with_scope_and_types("/root", ScanScope::default(), types);
    }

    /// The parent memo skips resolving a path when consecutive upserts share a parent,
    /// so every test below puts the op that could invalidate it *between* two upserts
    /// into the same directory — the arrangement where a stale hit would be believed.
    /// A memo that never cleared would still pass an ordinary scan-shaped workload,
    /// which is why these are written as batches rather than as separate applies: one
    /// `apply_validated` call is the memo's whole lifetime.
    #[test]
    fn parent_memo_does_not_survive_removing_the_directory_it_remembers() {
        let mut index = Index::new(PathBuf::from("/root"));
        index.apply_ok(&Observation::new(vec![
            upsert("dir", EntryKind::Dir, file_attrs(0, 1)),
            upsert("dir/a.txt", EntryKind::File, file_attrs(10, 1)),
        ]));

        // Rebuild the directory explicitly after the removal. The following child
        // must resolve through that new entry rather than a memoized id for the entry
        // that was just removed.
        index.apply_ok(&Observation::new(vec![
            upsert("dir/b.txt", EntryKind::File, file_attrs(20, 1)),
            Op::Remove { path: PathBuf::from("dir") },
            upsert("dir", EntryKind::Dir, file_attrs(0, 2)),
            upsert("dir/c.txt", EntryKind::File, file_attrs(30, 2)),
        ]));

        let children = index.children(Path::new("dir")).expect("dir survives");
        let names: Vec<_> = children.map(|(name, _)| name.to_os_string()).collect();
        assert_eq!(names, vec![OsString::from("c.txt")], "only the re-added child remains");
        assert_eq!(index.total().bytes, 30, "totals match the surviving child");
    }

    #[test]
    fn a_kind_change_mid_batch_leaves_the_memo_usable_for_the_next_sibling() {
        let mut index = Index::new(PathBuf::from("/root"));
        index.apply_ok(&Observation::new(vec![
            upsert("swap", EntryKind::Dir, file_attrs(0, 1)),
            upsert("swap/inner", EntryKind::Dir, file_attrs(0, 1)),
            upsert("swap/inner/deep.txt", EntryKind::File, file_attrs(40, 1)),
        ]));

        // A kind change drops a subtree, which looks like it should invalidate the memo
        // and does not: the memo holds the changed entry's parent, and the subtree
        // removed is rooted at the entry itself. This pins that reasoning, so that if
        // the removal ever widens to touch the parent the failure lands here rather
        // than as a dangling id in a scan.
        index.apply_ok(&Observation::new(vec![
            upsert("swap/inner/other.txt", EntryKind::File, file_attrs(50, 1)),
            upsert("swap/inner", EntryKind::File, file_attrs(60, 2)),
            upsert("swap/sibling.txt", EntryKind::File, file_attrs(70, 2)),
        ]));

        let children = index.children(Path::new("swap")).expect("swap survives");
        let names: Vec<_> = children.map(|(name, _)| name.to_os_string()).collect();
        assert_eq!(names, vec![OsString::from("inner"), OsString::from("sibling.txt")]);
        assert_eq!(index.total().files, 2, "inner counts once, as a file");
        assert_eq!(index.total().bytes, 130, "the dropped subtree's bytes are gone");
    }

    #[test]
    fn parent_memo_distinguishes_directories_that_share_a_name_prefix() {
        let mut index = Index::new(PathBuf::from("/root"));
        // `src` and `src2` differ only after the memo's stored bytes end, which is the
        // comparison a prefix check rather than an equality check would get wrong.
        index.apply_ok(&Observation::new(vec![
            upsert("src", EntryKind::Dir, file_attrs(0, 1)),
            upsert("src2", EntryKind::Dir, file_attrs(0, 1)),
            upsert("src/one.txt", EntryKind::File, file_attrs(11, 1)),
            upsert("src2/two.txt", EntryKind::File, file_attrs(22, 1)),
            upsert("src/three.txt", EntryKind::File, file_attrs(33, 1)),
        ]));

        let in_src: Vec<_> = index
            .children(Path::new("src"))
            .expect("src")
            .map(|(name, _)| name.to_os_string())
            .collect();
        let in_src2: Vec<_> = index
            .children(Path::new("src2"))
            .expect("src2")
            .map(|(name, _)| name.to_os_string())
            .collect();
        assert_eq!(in_src, vec![OsString::from("one.txt"), OsString::from("three.txt")]);
        assert_eq!(in_src2, vec![OsString::from("two.txt")]);
    }

    #[test]
    fn parent_memo_leaves_root_level_entries_alone() {
        // A root-level path has `Some("")` as its parent, which must not be confused
        // with the root entry itself or with a sibling's empty-parent lookup.
        let mut index = Index::new(PathBuf::from("/root"));
        index.apply_ok(&Observation::new(vec![
            upsert("a.txt", EntryKind::File, file_attrs(5, 1)),
            upsert("b.txt", EntryKind::File, file_attrs(6, 1)),
            upsert("dir", EntryKind::Dir, file_attrs(0, 1)),
            upsert("dir/c.txt", EntryKind::File, file_attrs(7, 1)),
            upsert("d.txt", EntryKind::File, file_attrs(8, 1)),
        ]));

        let top: Vec<_> = index
            .children(Path::new(""))
            .expect("root children")
            .map(|(name, _)| name.to_os_string())
            .collect();
        assert_eq!(
            top,
            vec![
                OsString::from("a.txt"),
                OsString::from("b.txt"),
                OsString::from("d.txt"),
                OsString::from("dir"),
            ]
        );
        assert_eq!(index.total().files, 4);
        assert_eq!(index.total().bytes, 26);
    }

    #[test]
    fn shared_queries_return_owned_values_and_release_the_lock() {
        let handle = IndexHandle::new(index_with_sample_tree());
        let retained_total = handle.total().expect("total");
        let retained_history = handle.since(Clock::ZERO).expect("history");
        let retained_children = handle.children(Path::new("src")).expect("children");
        let retained_snapshot = handle.snapshot().expect("snapshot");

        let writer = handle.clone();
        let (done_tx, done_rx) = std::sync::mpsc::sync_channel(1);
        let thread = std::thread::spawn(move || {
            let result = writer.apply(&Observation::new(vec![upsert(
                "concurrent.txt",
                EntryKind::File,
                file_attrs(7, 30),
            )]));
            done_tx.send(result).expect("report writer result");
        });

        let outcome = done_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("owned query results must not retain the read lock")
            .expect("writer apply");
        thread.join().expect("writer thread");

        assert_eq!(outcome.inserted, 1);
        assert_eq!(retained_total.files, 3);
        assert_ne!(retained_history.commits, Vec::<crate::Commit>::new());
        assert_eq!(retained_children.expect("src directory").len(), 2);
        assert!(retained_snapshot.lookup(Path::new("concurrent.txt")).is_none());
        assert!(handle.kind(Path::new("concurrent.txt")).expect("query").is_some());
    }

    #[test]
    fn cloned_indexes_are_independent_detached_images() {
        let original = index_with_sample_tree();
        let original_clock = original.clock();
        let mut detached = original.clone();

        detached.apply_ok(&Observation::new(vec![upsert(
            "detached-only.txt",
            EntryKind::File,
            file_attrs(7, 30),
        )]));

        assert_eq!(original.clock(), original_clock);
        assert!(original.lookup(Path::new("detached-only.txt")).is_none());
        assert!(detached.lookup(Path::new("detached-only.txt")).is_some());
        assert_eq!(detached.total().files, original.total().files + 1);
    }

    #[test]
    fn captured_child_expectations_match_individual_path_lookups() {
        let index = index_with_sample_tree();
        let captured = collect_child_expectations(&index, Path::new("src"));

        assert!(!captured.is_empty());
        for (name, expectation) in captured {
            assert_eq!(expectation, index.expectation(&Path::new("src").join(name)));
        }
    }

    #[test]
    fn index_and_shared_handle_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}

        assert_send_sync::<Index>();
        assert_send_sync::<IndexHandle>();
    }

    #[test]
    fn simultaneous_writers_commit_unique_contiguous_clocks_in_journal_order() {
        let writer_count: usize = 8;
        let handle: IndexHandle = IndexHandle::new(Index::new("/root"));
        let barrier: Arc<Barrier> = Arc::new(Barrier::new(writer_count));
        let (result_tx, result_rx) = std::sync::mpsc::sync_channel(writer_count);

        std::thread::scope(|scope| {
            for worker_id in 0..writer_count {
                let worker: IndexHandle = handle.clone();
                let start: Arc<Barrier> = Arc::clone(&barrier);
                let results = result_tx.clone();
                scope.spawn(move || {
                    let ordinal: u64 = u64::try_from(worker_id + 1).expect("small worker count");
                    let path: String = format!("writer-{ordinal}.txt");
                    start.wait();
                    let outcome: crate::Result<ApplyOutcome> =
                        worker.apply(&Observation::new(vec![upsert(
                            &path,
                            EntryKind::File,
                            file_attrs(ordinal, i64::try_from(ordinal).expect("small ordinal")),
                        )]));
                    results.send((path, outcome)).expect("report writer result");
                });
            }
        });
        drop(result_tx);

        let mut committed_clocks: Vec<u64> = Vec::with_capacity(writer_count);
        for (path, outcome) in result_rx {
            let commit = outcome.expect("writer apply").commit.expect("unique upsert must commit");
            committed_clocks.push(commit.clock.0);
            assert!(handle.kind(Path::new(&path)).expect("query committed path").is_some());
        }
        committed_clocks.sort_unstable();

        let last_clock: u64 = u64::try_from(writer_count).expect("small writer count");
        let expected_clocks: Vec<u64> = (1..=last_clock).collect();
        assert_eq!(committed_clocks, expected_clocks);
        assert_eq!(handle.clock().expect("clock"), Clock(last_clock));

        let journal_clocks: Vec<u64> = handle
            .since(Clock::ZERO)
            .expect("journal")
            .commits
            .iter()
            .map(|commit| commit.clock.0)
            .collect();
        assert_eq!(journal_clocks, expected_clocks);
    }

    #[test]
    fn readers_observe_only_complete_states_around_a_large_batch() {
        let file_count: u64 = 2_048;
        let expected_bytes: u64 = file_count * (file_count + 1) / 2;
        let operations: Vec<Op> =
            std::iter::once(upsert("batch", EntryKind::Dir, file_attrs(0, 1)))
                .chain((1..=file_count).map(|ordinal| {
                    upsert(
                        &format!("batch/file-{ordinal}.bin"),
                        EntryKind::File,
                        file_attrs(ordinal, i64::try_from(ordinal).expect("small ordinal")),
                    )
                }))
                .collect();
        let observation: Observation = Observation::new(operations);
        let handle: IndexHandle = IndexHandle::new(Index::new("/root"));
        let before: Index = handle.snapshot().expect("before snapshot");
        assert_eq!(before.total().files, 0);

        let barrier: Arc<Barrier> = Arc::new(Barrier::new(2));
        let (done_tx, done_rx) = std::sync::mpsc::sync_channel(1);
        std::thread::scope(|scope| {
            let writer: IndexHandle = handle.clone();
            let writer_start: Arc<Barrier> = Arc::clone(&barrier);
            scope.spawn(move || {
                writer_start.wait();
                let result: crate::Result<ApplyOutcome> = writer.apply(&observation);
                done_tx.send(result).expect("report batch result");
            });

            let reader: IndexHandle = handle.clone();
            let reader_start: Arc<Barrier> = Arc::clone(&barrier);
            scope.spawn(move || {
                reader_start.wait();
                let deadline: std::time::Instant =
                    std::time::Instant::now() + std::time::Duration::from_secs(10);
                loop {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "reader did not observe batch completion before the deadline"
                    );
                    let image: Index = reader.snapshot().expect("coherent reader snapshot");
                    let total = image.total();
                    match total.files {
                        0 => {
                            assert_eq!(total.bytes, 0);
                            assert_eq!(image.len(), 1);
                        }
                        count if count == file_count => {
                            assert_eq!(total.bytes, expected_bytes);
                            assert_eq!(total.dirs, 1);
                            assert_eq!(image.len(), file_count + 2);
                        }
                        partial => panic!("reader observed partial batch with {partial} files"),
                    }

                    match done_rx.try_recv() {
                        Ok(result) => {
                            assert_eq!(result.expect("batch apply").inserted, file_count + 1);
                            break;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            panic!("batch writer disconnected")
                        }
                    }
                }
            });
        });

        let after: Index = handle.snapshot().expect("after snapshot");
        assert_eq!(after.total().files, file_count);
        assert_eq!(after.total().bytes, expected_bytes);
        assert_eq!(after.len(), file_count + 2);
    }

    #[test]
    fn poisoned_shared_lock_returns_typed_errors() {
        let handle: IndexHandle = IndexHandle::new(Index::new("/root"));
        let poisoner: IndexHandle = handle.clone();
        let panic_result: std::thread::Result<()> = std::thread::spawn(move || {
            let _poison_guard = poisoner.write_index().expect("initial write lock");
            panic!("intentional lock poison");
        })
        .join();
        assert!(panic_result.is_err());

        assert!(matches!(handle.total(), Err(crate::Error::IndexLockPoisoned)));
        assert!(matches!(
            handle.apply(&Observation::new(vec![upsert(
                "never-applied.txt",
                EntryKind::File,
                file_attrs(1, 1),
            )])),
            Err(crate::Error::IndexLockPoisoned)
        ));
    }

    #[test]
    fn clock_exhaustion_rejects_before_any_mutation() {
        let mut index = index_with_sample_tree();
        index.clock = Clock(u64::MAX);
        let before_total = index.total();
        let before_len = index.len();

        let error = index
            .apply(&Observation::new(vec![upsert(
                "too-late.txt",
                EntryKind::File,
                file_attrs(1, 1),
            )]))
            .expect_err("clock exhaustion must be typed");

        assert!(matches!(error, crate::Error::ClockExhausted));
        assert_eq!(index.clock(), Clock(u64::MAX));
        assert_eq!(index.len(), before_len);
        assert_eq!(index.total(), before_total);
        assert!(index.lookup(Path::new("too-late.txt")).is_none());
    }

    #[test]
    fn terminal_clock_still_accepts_no_op_and_stale_observations() {
        let mut index = index_with_sample_tree();
        let current = *index.attrs(Path::new("src/main.rs")).expect("sample attributes");
        let stale_baseline = index.expectation(Path::new("src/main.rs"));
        index.apply_ok(&Observation::new(vec![upsert(
            "src/main.rs",
            EntryKind::File,
            file_attrs(99, 99),
        )]));
        index.clock = Clock(u64::MAX);
        let before_total = index.total();
        let before_len = index.len();
        let before_journal = index.journal.clone();

        let no_op = index
            .apply(&Observation::new(vec![upsert(
                "src/main.rs",
                EntryKind::File,
                file_attrs(99, 99),
            )]))
            .expect("a no-op needs no new clock");
        let stale = index
            .apply(&Observation::from_ops(vec![ObservationOp::if_state(
                upsert("src/main.rs", EntryKind::File, current),
                stale_baseline,
            )]))
            .expect("a rejected stale observation needs no new clock");

        assert_eq!(no_op.unchanged, 1);
        assert!(no_op.commit.is_none());
        assert_eq!(stale.stale, 1);
        assert!(stale.commit.is_none());
        assert_eq!(index.clock(), Clock(u64::MAX));
        assert_eq!(index.len(), before_len);
        assert_eq!(index.total(), before_total);
        assert_eq!(index.journal, before_journal);
    }

    #[test]
    fn delayed_conditional_observation_cannot_overwrite_newer_state() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(10, 1),
        )]));

        let baseline = index.expectation(Path::new("file.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("file.txt", EntryKind::File, file_attrs(20, 2)),
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(30, 3),
        )]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 1);
        assert!(outcome.commit.is_none());
        assert_eq!(index.attrs(Path::new("file.txt")).expect("file").size, 30);
    }

    #[test]
    fn delayed_absent_child_cannot_replace_a_newer_parent_file() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert("parent", EntryKind::Dir, file_attrs(0, 1))]));
        let child_baseline = index.expectation(Path::new("parent/child.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("parent/child.txt", EntryKind::File, file_attrs(10, 2)),
            child_baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "parent",
            EntryKind::File,
            file_attrs(20, 3),
        )]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 1);
        assert!(outcome.commit.is_none());
        assert_eq!(index.kind(Path::new("parent")), Some(EntryKind::File));
        assert!(index.lookup(Path::new("parent/child.txt")).is_none());
    }

    #[test]
    fn conditional_observation_rejects_present_state_aba() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(10, 1),
        )]));
        let baseline = index.expectation(Path::new("file.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("file.txt", EntryKind::File, file_attrs(20, 2)),
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(30, 3),
        )]));
        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(10, 1),
        )]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 1);
        assert!(outcome.commit.is_none());
        assert_eq!(index.attrs(Path::new("file.txt")).expect("file").size, 10);
    }

    #[test]
    fn conditional_observation_rejects_absent_state_aba() {
        let mut index = Index::new("/root");
        let baseline = index.expectation(Path::new("file.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("file.txt", EntryKind::File, file_attrs(20, 2)),
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(30, 3),
        )]));
        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("file.txt") }]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 1);
        assert!(outcome.commit.is_none());
        assert!(index.lookup(Path::new("file.txt")).is_none());
    }

    /// An entry's `u32` revision may come back to a value a guard captured, after four
    /// billion updates, and the guard must still fail: the update that wrapped it started a
    /// new revision epoch, so no two states of one entry share a stamp.
    #[test]
    fn a_wrapped_revision_never_matches_a_guard_from_before_the_wrap() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(10, 1),
        )]));
        let id = index.lookup(Path::new("file.txt")).expect("file");
        index.entry_mut(id).revision = u32::MAX;
        let baseline = index.expectation(Path::new("file.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("file.txt", EntryKind::File, file_attrs(20, 2)),
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(30, 3),
        )]));
        assert_eq!(index.entry(id).revision, 0, "this update wrapped the revision");
        // Stands in for the four billion updates that bring the revision back to where the
        // guard saw it, the last of them restoring the attributes it saw too.
        index.entry_mut(id).revision = u32::MAX - 1;
        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(10, 1),
        )]));
        assert_eq!(index.entry(id).revision, u32::MAX);
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 1);
        assert!(outcome.commit.is_none());
        assert_eq!(index.attrs(Path::new("file.txt")).expect("file").size, 10);
    }

    /// A slot whose generation is spent is retired rather than wrapped: freeing it puts it
    /// on no free list, so no later entry takes an id that an earlier one held.
    #[test]
    fn a_spent_generation_retires_its_slot() {
        let mut index = Index::new("/root");
        let floating = |index: &mut Index| {
            index.alloc(Entry::new(
                NewEntry {
                    parent: Some(EntryId::ROOT),
                    name: OsString::from("floating"),
                    ext_id: None,
                    ignored: false,
                    source: Source::Scanned,
                    kind: EntryKind::File,
                    attrs: file_attrs(1, 1),
                },
                true,
            ))
        };
        let first = floating(&mut index);
        index.free(first);
        let reused = floating(&mut index);
        assert_eq!(
            (reused.slot_number(), reused.generation),
            (first.slot_number(), first.generation + 1),
            "a freed slot is reused at its next generation"
        );

        index.entry_mut(reused).generation = u32::MAX;
        let spent = EntryId::new(reused.slot_number(), u32::MAX);
        index.free(spent);
        let fresh = floating(&mut index);

        assert_ne!(fresh.slot_number(), spent.slot_number(), "a spent slot is never reissued");
        assert!(index.try_entry(spent).is_none());
        index.free(fresh);
        assert_eq!(index.len(), 1);
    }

    /// A delayed conditional upsert whose baseline moved to exactly its target is no
    /// conflict: the other producer verified the same fact first. It applies as unchanged,
    /// not stale, so a refresh that converges with the observation handoff does not send
    /// the handoff back for another full-root walk.
    #[test]
    fn convergent_conditional_upsert_applies_as_unchanged_not_stale() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(10, 1),
        )]));
        let baseline = index.expectation(Path::new("file.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("file.txt", EntryKind::File, file_attrs(20, 2)),
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "file.txt",
            EntryKind::File,
            file_attrs(20, 2),
        )]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 0);
        assert_eq!(outcome.stats.unchanged, 1);
        assert!(outcome.commit.is_none());
        assert_eq!(index.attrs(Path::new("file.txt")).expect("file").size, 20);
    }

    #[test]
    fn convergent_conditional_remove_applies_as_unchanged_not_stale() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("dir", EntryKind::Dir, file_attrs(0, 1)),
            upsert("dir/file.txt", EntryKind::File, file_attrs(10, 1)),
        ]));
        let baseline = index.expectation(Path::new("dir/file.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            Op::Remove { path: PathBuf::from("dir/file.txt") },
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("dir/file.txt") }]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 0);
        assert_eq!(outcome.stats.unchanged, 1);
        assert!(outcome.commit.is_none());
        assert!(index.lookup(Path::new("dir/file.txt")).is_none());
    }

    /// A control file's entry and rules are pushed on one baseline, so a refresh that
    /// verified both first leaves nothing for either to change. Both apply as unchanged; a
    /// control op whose rules the table does not hold is still refused on the moved
    /// baseline.
    #[test]
    fn convergent_conditional_control_ops_apply_as_unchanged_not_stale() {
        let path = PathBuf::from(".gitignore");
        let rules =
            |source: &[u8]| Op::ControlUpsert { path: path.clone(), source: source.to_vec() };
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, file_attrs(6, 1)),
            rules(b"before"),
        ]));
        let baseline = index.expectation(&path);
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, file_attrs(7, 2)),
            rules(b"changed"),
        ]));

        let outcome = index.apply_ok(&Observation::from_ops(vec![
            ObservationOp::if_state(
                upsert(".gitignore", EntryKind::File, file_attrs(7, 2)),
                baseline,
            ),
            ObservationOp::if_state(rules(b"changed"), baseline),
        ]));
        assert_eq!(outcome.stats.stale, 0);
        assert!(outcome.commit.is_none());
        let diverged = index.apply_ok(&Observation::from_ops(vec![ObservationOp::if_state(
            rules(b"other"),
            baseline,
        )]));
        assert_eq!(diverged.stats.stale, 1);
        assert!(index.controls().expect("control state observed").source_is(&path, b"changed"));

        let baseline = index.expectation(&path);
        index.apply_ok(&Observation::new(vec![Op::Remove { path: path.clone() }]));
        let outcome = index.apply_ok(&Observation::from_ops(vec![
            ObservationOp::if_state(Op::Remove { path: path.clone() }, baseline),
            ObservationOp::if_state(Op::ControlRemove { path: path.clone() }, baseline),
        ]));
        assert_eq!(outcome.stats.stale, 0);
        assert!(outcome.commit.is_none());
        assert!(!index.controls().expect("control state observed").contains(&path));
    }

    #[test]
    fn unrelated_mutation_does_not_stale_an_absent_path() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert("dir", EntryKind::Dir, file_attrs(0, 1))]));
        let baseline = index.expectation(Path::new("dir/new.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("dir/new.txt", EntryKind::File, file_attrs(20, 2)),
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "other.txt",
            EntryKind::File,
            file_attrs(30, 3),
        )]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 0);
        assert_eq!(outcome.stats.inserted, 1);
        assert_eq!(index.attrs(Path::new("dir/new.txt")).expect("file").size, 20);
    }

    #[test]
    fn directory_metadata_change_does_not_stale_an_absent_child() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert("dir", EntryKind::Dir, file_attrs(0, 1))]));
        let baseline = index.expectation(Path::new("dir/new.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("dir/new.txt", EntryKind::File, file_attrs(20, 2)),
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert("dir", EntryKind::Dir, file_attrs(0, 3))]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 0);
        assert_eq!(outcome.stats.inserted, 1);
    }

    #[test]
    fn file_parent_metadata_change_stales_an_absent_child() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert(
            "parent",
            EntryKind::File,
            file_attrs(10, 1),
        )]));
        let baseline = index.expectation(Path::new("parent/child.txt"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            upsert("parent/child.txt", EntryKind::File, file_attrs(20, 2)),
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "parent",
            EntryKind::File,
            file_attrs(30, 3),
        )]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 1);
        assert_eq!(index.kind(Path::new("parent")), Some(EntryKind::File));
        assert!(index.lookup(Path::new("parent/child.txt")).is_none());
    }

    #[test]
    fn delayed_directory_remove_cannot_delete_a_newer_child() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert("dir", EntryKind::Dir, file_attrs(0, 1))]));
        let baseline = index.expectation(Path::new("dir"));
        let delayed = Observation::from_ops(vec![ObservationOp::if_state(
            Op::Remove { path: PathBuf::from("dir") },
            baseline,
        )]);

        index.apply_ok(&Observation::new(vec![upsert(
            "dir/new.txt",
            EntryKind::File,
            file_attrs(20, 2),
        )]));
        let outcome = index.apply_ok(&delayed);

        assert_eq!(outcome.stats.stale, 1);
        assert!(index.lookup(Path::new("dir/new.txt")).is_some());
    }

    #[test]
    fn conditional_batch_is_validated_at_one_boundary() {
        let mut index = Index::new("/root");
        let first = index.expectation(Path::new("first.txt"));
        let second = index.expectation(Path::new("second.txt"));

        let outcome = index.apply_ok(&Observation::from_ops(vec![
            ObservationOp::if_state(upsert("first.txt", EntryKind::File, file_attrs(10, 1)), first),
            ObservationOp::if_state(
                upsert("second.txt", EntryKind::File, file_attrs(20, 2)),
                second,
            ),
        ]));

        assert_eq!(outcome.stats.inserted, 2);
        assert_eq!(outcome.stats.stale, 0);
    }

    #[test]
    fn public_observation_outputs_use_canonical_encoded_paths() {
        let separator = std::path::MAIN_SEPARATOR;
        let dotted = PathBuf::from(format!("dotted{separator}.{separator}file.txt"));
        let dotted_canonical = PathBuf::from(format!("dotted{separator}file.txt"));
        let repeated = PathBuf::from(format!("repeated{separator}{separator}file.txt"));
        let repeated_canonical = PathBuf::from(format!("repeated{separator}file.txt"));
        let mut index = Index::new("/root");

        let outcome = index.apply_ok(&Observation::new(vec![
            upsert("dotted", EntryKind::Dir, file_attrs(0, 1)),
            Op::Upsert { path: dotted, kind: EntryKind::File, attrs: file_attrs(10, 2) },
            upsert("repeated", EntryKind::Dir, file_attrs(0, 3)),
            Op::Upsert { path: repeated, kind: EntryKind::File, attrs: file_attrs(20, 4) },
        ]));
        let commit = outcome.commit.as_ref().expect("one exact commit");

        for (actual, canonical) in [
            (commit.changes[1].path(), dotted_canonical.as_path()),
            (commit.changes[3].path(), repeated_canonical.as_path()),
        ] {
            assert_eq!(
                actual.as_os_str().as_encoded_bytes(),
                canonical.as_os_str().as_encoded_bytes()
            );
        }

        for canonical in [&dotted_canonical, &repeated_canonical] {
            let expected = crate::path_identity::portable_path(canonical);
            assert!(
                commit.impact.changed_paths.contains(&expected),
                "changed path is listed canonically in impact.changed_paths: {expected:?}"
            );
        }
    }

    /// The trailing spellings `Path::components` hides reach public values canonically.
    ///
    /// `a/b/` and `a/b/.` compare equal to `a/b` component by component, so lookups never
    /// notice a preserved spelling; only a value that carries the bytes out does. The
    /// reproduction this pins is an unknown-ancestry error that named `a/b/` (PR #51
    /// review COMMIT-4).
    #[test]
    fn trailing_path_spellings_leave_errors_and_changes_canonical() {
        let separator = std::path::MAIN_SEPARATOR;
        let canonical = format!("a{separator}b");
        for spelling in [format!("a{separator}b{separator}"), format!("a{separator}b{separator}.")]
        {
            let file = |mtime_ns| Op::Upsert {
                path: PathBuf::from(&spelling),
                kind: EntryKind::File,
                attrs: file_attrs(1, mtime_ns),
            };
            let mut index = Index::new("/root");

            let error = index
                .apply(&Observation::new(vec![file(1)]))
                .expect_err("a child of an unknown directory is refused");
            let crate::Error::UnknownAncestry { path, .. } = error else {
                panic!("expected unknown ancestry for {spelling:?}, got {error}");
            };
            assert_eq!(path.as_os_str().as_encoded_bytes(), canonical.as_bytes(), "{spelling:?}");

            let outcome = index.apply_ok(&Observation::new(vec![
                upsert("a", EntryKind::Dir, file_attrs(0, 1)),
                file(2),
            ]));
            let commit = outcome.commit.as_ref().expect("one exact commit");
            assert_eq!(
                commit.changes[1].path().as_os_str().as_encoded_bytes(),
                canonical.as_bytes(),
                "{spelling:?}"
            );
        }
    }

    #[test]
    fn malformed_batch_is_rejected_before_any_index_mutation() {
        let invalid_paths = [
            PathBuf::from("../escape"),
            PathBuf::from(format!("{}absolute", std::path::MAIN_SEPARATOR)),
        ];

        for invalid_path in invalid_paths {
            for invalid_first in [false, true] {
                let mut index = index_with_sample_tree();
                let before_clock = index.clock;
                let before_live = index.live;
                let before_total = index.total();
                let before_journal = index.journal.clone();
                let before_journal_cost = index.journal_cost;
                let before_journal_floor = index.journal_floor;
                let before_invalidations = index.pending_invalidations.clone();
                let before_freshness_epoch = index.freshness_epoch;
                let before_freshness = index.freshness();
                let valid = upsert("new.txt", EntryKind::File, file_attrs(99, 99));
                let invalid = Op::InvalidateSubtree {
                    path: invalid_path.clone(),
                    reason: InvalidateReason::Requested,
                };
                let ops = if invalid_first { vec![invalid, valid] } else { vec![valid, invalid] };

                let error = index.apply(&Observation::new(ops)).expect_err("malformed batch");

                assert!(
                    matches!(error, crate::Error::PathEscapesRoot(path) if path == invalid_path)
                );
                assert_eq!(index.clock, before_clock);
                assert_eq!(index.live, before_live);
                assert_eq!(index.total(), before_total);
                assert_eq!(index.journal, before_journal);
                assert_eq!(index.journal_cost, before_journal_cost);
                assert_eq!(index.journal_floor, before_journal_floor);
                assert_eq!(index.pending_invalidations, before_invalidations);
                assert_eq!(index.freshness_epoch, before_freshness_epoch);
                assert_eq!(index.freshness(), before_freshness);
                assert!(index.lookup(Path::new("new.txt")).is_none());
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_prefix_is_rejected_before_mutation() {
        let mut index = index_with_sample_tree();
        let before_clock = index.clock();

        let error = index
            .apply(&Observation::new(vec![Op::Remove { path: PathBuf::from(r"C:\escape") }]))
            .expect_err("prefixed path");

        assert!(
            matches!(error, crate::Error::PathEscapesRoot(path) if path == Path::new(r"C:\escape"))
        );
        assert_eq!(index.clock(), before_clock);
    }

    fn index_with_sample_tree() -> Index {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("src", EntryKind::Dir, Attrs::default()),
            upsert("src/main.rs", EntryKind::File, file_attrs(100, 10)),
            upsert("src/lib.rs", EntryKind::File, file_attrs(200, 20)),
            upsert("docs", EntryKind::Dir, Attrs::default()),
            upsert("docs/guide.md", EntryKind::File, file_attrs(300, 30)),
        ]));
        index
    }

    #[test]
    fn the_extension_interner_reclaims_ids_after_churn() {
        // The long-lived case: a watched tree that keeps creating and deleting files
        // with distinct extensions. Without reclamation both interner maps grow for the
        // life of the process, which for `fdu --watch` means forever.
        let mut index = Index::new("/root");
        for sequence in 0..128 {
            let path = PathBuf::from(format!("build.out-{sequence}"));
            index.apply_ok(&Observation::new(vec![Op::Upsert {
                path: path.clone(),
                kind: EntryKind::File,
                attrs: file_attrs(1, sequence),
            }]));
            index.apply_ok(&Observation::new(vec![Op::Remove { path }]));
        }

        assert!(index.ext_ids.is_empty(), "no extension survives the file that named it");
        assert_eq!(index.ext_names.len(), 1, "128 dead extensions reuse one interner slot");
        assert!(index.total().by_ext.is_empty());
    }

    #[test]
    fn a_reclaimed_extension_id_does_not_alias_a_live_tally() {
        // Reissuing a slot is only safe if nothing still points at it. Keep one file on
        // the recycled extension while another one comes and goes.
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("keep.rs", EntryKind::File, file_attrs(10, 1)),
            upsert("drop.tmp", EntryKind::File, file_attrs(20, 2)),
        ]));
        let retained = index.total();
        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("drop.tmp") }]));
        index.apply_ok(&Observation::new(vec![upsert(
            "next.bak",
            EntryKind::File,
            file_attrs(30, 3),
        )]));

        let tallies = index.total().by_ext;
        assert_eq!(tallies[".rs"], ExtTally { files: 1, bytes: 10, allocated: 512 });
        assert_eq!(tallies[".bak"], ExtTally { files: 1, bytes: 30, allocated: 512 });
        assert!(!tallies.contains_key(".tmp"), "the removed extension is gone");
        assert_eq!(
            retained.by_ext[".tmp"],
            ExtTally { files: 1, bytes: 20, allocated: 512 },
            "an owned roll-up stays self-describing after its interner slot is reused"
        );
        assert!(!retained.by_ext.contains_key(".bak"));
    }

    #[test]
    fn rollups_aggregate_up_the_tree() {
        let index = index_with_sample_tree();

        let total = index.total();
        assert_eq!(total.files, 3);
        assert_eq!(total.dirs, 2);
        assert_eq!(total.bytes, 600);
        assert_eq!(total.newest_mtime_ns, 30);

        let src = index.rollup(Path::new("src")).expect("src is a directory");
        assert_eq!(src.files, 2);
        assert_eq!(src.dirs, 0);
        assert_eq!(src.bytes, 300);
        assert_eq!(src.newest_mtime_ns, 20);
    }

    #[test]
    fn rollups_conserve_hand_counted_populations_through_updates_and_subtree_replacement() {
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        let attrs =
            |size, allocated, inode| Attrs { size, allocated, inode, dev: 1, ..Attrs::default() };
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, attrs(6, 512, 1)),
            upsert("a", EntryKind::Dir, Attrs::default()),
            upsert("a/keep.rs", EntryKind::File, attrs(7, 512, 99)),
            upsert("a/drop.log", EntryKind::File, attrs(11, 1_024, 3)),
            upsert("z.rs", EntryKind::File, attrs(5, 4_096, 99)),
            Op::ControlUpsert { path: PathBuf::from(".gitignore"), source: b"*.log\n".to_vec() },
        ]));

        let total = index.partition_total().expect("control state observed");
        assert_eq!(
            (total.all.files, total.all.dirs, total.all.bytes, total.all.allocated),
            (4, 1, 29, 6_144)
        );
        assert_eq!(
            (total.unignored.files, total.unignored.bytes, total.unignored.allocated),
            (3, 18, 5_120)
        );
        assert_eq!(index.rollup(Path::new("a")).expect("directory").bytes, 18);
        assert_eq!(
            total.all.by_ext[".rs"].files, 2,
            "two paths with one inode each contribute a file"
        );

        index.apply_ok(&Observation::new(vec![upsert(
            "a/drop.log",
            EntryKind::File,
            attrs(13, 1_536, 3),
        )]));
        let total = index.partition_total().expect("control state observed");
        assert_eq!((total.all.files, total.all.bytes, total.all.allocated), (4, 31, 6_656));
        assert_eq!(
            (total.unignored.files, total.unignored.bytes, total.unignored.allocated),
            (3, 18, 5_120)
        );

        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("a") }]));
        let total = index.partition_total().expect("control state observed");
        assert_eq!(
            (total.all.files, total.all.dirs, total.all.bytes, total.all.allocated),
            (2, 0, 11, 4_608)
        );
        assert_eq!(total.all, total.unignored);

        index.apply_ok(&Observation::new(vec![
            upsert("a", EntryKind::Dir, Attrs::default()),
            upsert("a/final.log", EntryKind::File, attrs(17, 4_096, 4)),
        ]));
        let total = index.partition_total().expect("control state observed");
        assert_eq!(
            (total.all.files, total.all.dirs, total.all.bytes, total.all.allocated),
            (3, 1, 28, 8_704)
        );
        assert_eq!(
            (
                total.unignored.files,
                total.unignored.dirs,
                total.unignored.bytes,
                total.unignored.allocated
            ),
            (2, 1, 11, 4_608)
        );
        assert_eq!(index.rollup(Path::new("a")).expect("directory").bytes, 17);
    }

    #[test]
    fn symlinks_and_special_nodes_do_not_contribute_regular_file_tallies() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("regular.txt", EntryKind::File, file_attrs(10, 10)),
            upsert("link.rs", EntryKind::Symlink, file_attrs(99, 99)),
            upsert("socket.md", EntryKind::Other, file_attrs(88, 88)),
        ]));

        let total = index.total();
        assert_eq!(total.files, 1);
        assert_eq!(total.bytes, 10);
        assert_eq!(total.allocated, 512);
        assert_eq!(total.newest_mtime_ns, 10);
        assert_eq!(total.by_ext[".txt"], ExtTally { files: 1, bytes: 10, allocated: 512 });
        assert!(!total.by_ext.contains_key(".rs"));
        assert!(!total.by_ext.contains_key(".md"));

        index.apply_ok(&Observation::new(vec![upsert(
            "link.rs",
            EntryKind::File,
            file_attrs(99, 99),
        )]));
        assert_eq!(index.total().files, 2);
        assert_eq!(index.total().bytes, 109);

        index.apply_ok(&Observation::new(vec![upsert(
            "link.rs",
            EntryKind::Symlink,
            file_attrs(99, 99),
        )]));
        assert_eq!(index.total().files, 1);
        assert_eq!(index.total().bytes, 10);
    }

    #[test]
    fn per_extension_tallies_roll_up_hierarchically() {
        let index = index_with_sample_tree();

        let total = index.total();
        assert_eq!(total.by_ext[".rs"], ExtTally { files: 2, bytes: 300, allocated: 1024 });
        assert_eq!(total.by_ext[".md"], ExtTally { files: 1, bytes: 300, allocated: 512 });

        // Per-directory breakdown, which no surveyed tool provides.
        let src = index.rollup(Path::new("src")).expect("src is a directory");
        assert_eq!(src.by_ext[".rs"], ExtTally { files: 2, bytes: 300, allocated: 1024 });
        assert!(!src.by_ext.contains_key(".md"));
    }

    #[test]
    fn per_extension_allocated_tracks_apparent_bytes_separately() {
        // Both size metrics ride in the same tally, so a report asked for allocated bytes
        // keeps its per-type breakdown instead of silently answering in apparent bytes.
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            // Two small files: apparent bytes are tiny, allocation rounds each to a block.
            upsert("a.rs", EntryKind::File, file_attrs(1, 10)),
            upsert("b.rs", EntryKind::File, file_attrs(2, 20)),
        ]));

        let rs = index.total().by_ext[".rs"];
        assert_eq!((rs.files, rs.bytes), (2, 3));
        assert_eq!(rs.allocated, 1024, "each file occupies one 512-byte block");

        // Removing one file withdraws its allocation from the tally, not just its bytes.
        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("b.rs") }]));
        let rs = index.total().by_ext[".rs"];
        assert_eq!((rs.files, rs.bytes, rs.allocated), (1, 1, 512));
    }

    #[test]
    fn upsert_with_matching_fingerprint_is_a_no_op() {
        let mut index = index_with_sample_tree();
        let before = index.total();
        let mark = index.clock();

        let stats = index.apply_ok(&Observation::new(vec![upsert(
            "src/main.rs",
            EntryKind::File,
            file_attrs(100, 10),
        )]));

        assert_eq!(stats.unchanged, 1);
        assert_eq!(stats.updated, 0);
        assert_eq!(index.total(), before);
        assert_eq!(index.clock(), mark);
        assert_eq!(index.since(mark).commits, Vec::<crate::Commit>::new());
    }

    #[test]
    fn commit_contains_only_effective_mutations() {
        let mut index = index_with_sample_tree();
        let outcome = index.apply_ok(&Observation::new(vec![
            upsert("src/main.rs", EntryKind::File, file_attrs(100, 10)),
            upsert("new.txt", EntryKind::File, file_attrs(4, 4)),
            Op::Remove { path: PathBuf::from("missing.txt") },
        ]));

        assert_eq!(outcome.stats.unchanged, 2);
        let commit = outcome.commit.expect("one effective insert");
        assert_eq!(commit.changes.len(), 1);
        assert_eq!(commit.changes[0].path(), Path::new("new.txt"));
    }

    #[test]
    fn mutation_counters_match_exact_batch_and_consequence_totals() {
        struct DisableCounters;

        impl Drop for DisableCounters {
            fn drop(&mut self) {
                crate::counters::enable(false);
                crate::counters::test_thread_reset();
            }
        }

        let _serial = crate::counters::test_serial();
        crate::counters::enable(true);
        let _disable = DisableCounters;
        let observation = Observation::new(vec![
            upsert("a", EntryKind::Dir, Attrs::default()),
            upsert("a/f1", EntryKind::File, file_attrs(1, 1)),
            upsert("a/f2", EntryKind::File, file_attrs(2, 2)),
        ]);

        crate::counters::test_thread_reset();
        let mut baseline = Index::new("/root");
        baseline.apply_baseline_ok(&observation);
        let counts = crate::counters::test_thread_snapshot();
        assert_eq!(counts.baseline_batches, 1);
        assert_eq!(counts.baseline_accepted_ops, 3);
        assert_eq!(counts.opened_batches, 0);
        assert_eq!(counts.public_batches, 0);
        assert_eq!(counts.ancestry_overlay_inserts, 3);
        assert_eq!(counts.ancestry_path_comparisons, 2);
        assert_eq!(counts.ancestry_parent_proofs, 3);
        assert_eq!(counts.effect_paths, 0);
        assert_eq!(counts.effect_path_bytes, 0);
        assert_eq!(counts.impact_candidates, 0);
        assert_eq!(counts.impact_ancestor_visits, 0);
        assert_eq!(counts.impact_retained_dirty_paths, 0);
        assert_eq!(counts.impact_all_dirty, 0);
        assert_eq!(counts.journal_cloned_commits, 0);
        assert_eq!(counts.journal_retained_commits, 0);

        crate::counters::test_thread_reset();
        let mut public = Index::new("/root");
        public.apply_ok(&observation);
        let counts = crate::counters::test_thread_snapshot();
        assert_eq!(counts.baseline_batches, 0);
        assert_eq!(counts.opened_batches, 0);
        assert_eq!(counts.public_batches, 1);
        assert_eq!(counts.public_accepted_ops, 3);
        assert_eq!(counts.effect_paths, 3);
        assert_eq!(counts.journal_cloned_commits, 1);
        assert_eq!(counts.journal_retained_commits, 1);
        assert_eq!(counts.journal_oversized_commits, 0);
        assert_eq!(counts.journal_dropped_commits, 0);

        crate::counters::test_thread_reset();
        let opened = IndexHandle::new(Index::new("/root"));
        opened
            .apply_discovery(&observation, DiscoveryCommit::default())
            .expect("opened discovery batch");
        let counts = crate::counters::test_thread_snapshot();
        assert_eq!(counts.baseline_batches, 0);
        assert_eq!(counts.opened_batches, 1);
        assert_eq!(counts.opened_accepted_ops, 3);
        assert_eq!(counts.public_batches, 0);

        crate::counters::test_thread_reset();
        let mut scanner = Index::new("/root");
        scanner
            .apply_scanner_baseline(crate::scan::ScannerBatch::from_ops(vec![
                upsert("a", EntryKind::Dir, Attrs::default()),
                upsert("a/f1", EntryKind::File, file_attrs(1, 1)),
                upsert("a/f2", EntryKind::File, file_attrs(2, 2)),
            ]))
            .expect("private scanner batch");
        let counts = crate::counters::test_thread_snapshot();
        assert_eq!(counts.baseline_batches, 1);
        assert_eq!(counts.baseline_accepted_ops, 3);
        assert_eq!(counts.ancestry_overlay_inserts, 0);
        assert_eq!(counts.ancestry_path_comparisons, 2);
        assert_eq!(counts.ancestry_parent_proofs, 3);
        assert_eq!(counts.parent_resolutions, 0);
        assert_eq!(counts.parent_memo_hits, 0);
        assert_eq!(scanner.total().dirs, 1);
        assert_eq!(scanner.total().files, 2);

        crate::counters::test_thread_reset();
        let opened_scanner = IndexHandle::new(Index::new("/root"));
        opened_scanner
            .apply_scanner_discovery_bounded(
                crate::scan::ScannerBatch::from_ops(vec![
                    upsert("a", EntryKind::Dir, Attrs::default()),
                    upsert("a/f1", EntryKind::File, file_attrs(1, 1)),
                    upsert("a/f2", EntryKind::File, file_attrs(2, 2)),
                ]),
                DiscoveryCommit::default(),
                None,
            )
            .expect("opened scanner batch");
        let counts = crate::counters::test_thread_snapshot();
        assert_eq!(counts.opened_batches, 1);
        assert_eq!(counts.opened_accepted_ops, 3);
        assert_eq!(counts.ancestry_overlay_inserts, 0);
        assert_eq!(counts.effect_paths, 3);
        assert_eq!(counts.journal_retained_commits, 1);

        // Room for exactly two one-file commits; measured before the counters reset so the
        // probe's own journal work is not counted.
        let two_commits = 2 * commit_cost(vec![upsert("one", EntryKind::File, file_attrs(1, 1))]);
        crate::counters::test_thread_reset();
        let mut bounded = Index::new("/root");
        bounded.journal_capacity_bytes = two_commits;
        bounded.apply_ok(&Observation::new(vec![upsert("one", EntryKind::File, file_attrs(1, 1))]));
        bounded.apply_ok(&Observation::new(vec![upsert("two", EntryKind::File, file_attrs(2, 2))]));
        bounded.journal_capacity_bytes = 1;
        bounded.apply_ok(&Observation::new(vec![upsert(
            "three",
            EntryKind::File,
            file_attrs(3, 3),
        )]));
        let counts = crate::counters::test_thread_snapshot();
        assert_eq!(counts.journal_cloned_commits, 2);
        assert_eq!(counts.journal_retained_commits, 2);
        assert_eq!(counts.journal_oversized_commits, 1);
        assert_eq!(counts.journal_dropped_commits, 2);
    }

    #[test]
    fn detached_and_exact_reducers_produce_the_same_facts_and_stats() {
        fn fact_image(index: &Index) -> Vec<(PathBuf, EntryKind, Attrs, bool, Source, bool)> {
            let mut image = Vec::new();
            let mut frontier = VecDeque::from([EntryId::ROOT]);
            while let Some(id) = frontier.pop_front() {
                let entry = index.entry(id);
                if entry.kind.is_dir() {
                    frontier.extend(index.child_ids(id));
                }
                image.push((
                    index.path_of(id).expect("live entry path"),
                    entry.kind,
                    entry.attrs,
                    entry.ignored,
                    entry.source,
                    entry.directory.as_deref().is_none_or(|directory| directory.children_complete),
                ));
            }
            image.sort_by(|left, right| left.0.cmp(&right.0));
            image
        }

        fn assert_same_facts(detached: &Index, exact: &Index) {
            assert_eq!(fact_image(detached), fact_image(exact));
            assert_eq!(detached.total(), exact.total());
            let partitions =
                |index: &Index| index.named_partitions(index.entry(EntryId::ROOT).rollup());
            assert_eq!(partitions(detached), partitions(exact));
            let controls = |index: &Index| {
                index
                    .controls
                    .sources()
                    .map(|(path, source)| (path, source.to_vec()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(controls(detached), controls(exact));
            assert_eq!(detached.state, exact.state);
            assert_eq!(detached.issues, exact.issues);
            let freshness = |index: &Index| {
                index
                    .freshness_marks
                    .iter()
                    .map(|(path, mark)| (path.clone(), mark.state, mark.epoch))
                    .collect::<Vec<_>>()
            };
            assert_eq!(freshness(detached), freshness(exact));
            assert_eq!(detached.verified, exact.verified);
            assert_eq!(detached.pending_invalidations, exact.pending_invalidations);
        }

        let mut detached = Index::new("/root");
        let mut exact = detached.clone();
        let batches = [
            Observation::new(vec![
                upsert("a", EntryKind::Dir, file_attrs(0, 1)),
                upsert("a/one.rs", EntryKind::File, file_attrs(10, 2)),
                upsert("a/two.txt", EntryKind::File, file_attrs(20, 3)),
            ]),
            Observation::new(vec![
                upsert("a/one.rs", EntryKind::File, file_attrs(30, 4)),
                Op::Remove { path: PathBuf::from("a/two.txt") },
                Op::InvalidateSubtree {
                    path: PathBuf::from("a"),
                    reason: InvalidateReason::VerificationFailed,
                },
            ]),
        ];

        for batch in batches {
            let detached_stats = detached.apply_baseline(&batch).expect("detached batch");
            let exact_outcome = exact.apply(&batch).expect("exact batch");
            assert_eq!(detached_stats, exact_outcome.stats);
            exact.establish_baseline();
            assert_same_facts(&detached, &exact);
        }
    }

    #[test]
    fn exact_commit_records_verified_ancestry_and_kind_replacement() {
        let mut index = Index::new("/root");
        let inserted = index.apply_ok(&Observation::new(vec![
            upsert("unknown", EntryKind::Dir, file_attrs(0, 1)),
            upsert("unknown/deep", EntryKind::Dir, file_attrs(0, 2)),
            upsert("unknown/deep/file.txt", EntryKind::File, file_attrs(10, 3)),
        ]));
        let inserted = inserted.commit.expect("ancestry commit");
        assert_eq!(
            inserted.changes.iter().map(EffectiveChange::path).collect::<Vec<_>>(),
            [Path::new("unknown"), Path::new("unknown/deep"), Path::new("unknown/deep/file.txt")]
        );
        assert!(
            inserted
                .changes
                .iter()
                .all(|change| matches!(change, EffectiveChange::Inserted { .. }))
        );

        let replaced = index.apply_ok(&Observation::new(vec![upsert(
            "unknown",
            EntryKind::File,
            file_attrs(20, 2),
        )]));
        let replaced = replaced.commit.expect("replacement commit");
        assert_eq!(
            replaced.changes,
            vec![
                EffectiveChange::Removed {
                    path: "unknown".into(),
                    kind: EntryKind::Dir,
                    attrs: file_attrs(0, 1),
                },
                EffectiveChange::Removed {
                    path: "unknown/deep".into(),
                    kind: EntryKind::Dir,
                    attrs: file_attrs(0, 2),
                },
                EffectiveChange::Removed {
                    path: "unknown/deep/file.txt".into(),
                    kind: EntryKind::File,
                    attrs: file_attrs(10, 3),
                },
                EffectiveChange::Inserted {
                    path: "unknown".into(),
                    kind: EntryKind::File,
                    attrs: file_attrs(20, 2),
                },
            ]
        );
        assert_eq!(
            replaced.impact.domains,
            vec![
                ImpactDomain::Topology,
                ImpactDomain::Metadata,
                ImpactDomain::Classification,
                ImpactDomain::Aggregates,
                ImpactDomain::Content,
            ]
        );
        assert_eq!(
            replaced.impact.removed_subtrees,
            vec![PortablePath::parse("unknown").expect("portable")]
        );
        assert_eq!(
            replaced.impact.changed_paths,
            vec![PortablePath::parse("unknown").expect("portable")]
        );
        assert_eq!(
            replaced.impact.ancestor_paths,
            vec![PortablePath::parse("").expect("portable")]
        );
    }

    #[test]
    fn rejected_prepared_commit_is_fault_atomic() {
        let mut index = index_with_sample_tree();
        let before_clock = index.clock();
        let before_total = index.total();
        let before_len = index.len();
        let before_history = index.since(Clock::ZERO);
        let mut prepared = prepare_observation(&Observation::new(vec![upsert(
            "new/deep.txt",
            EntryKind::File,
            file_attrs(99, 99),
        )]))
        .expect("valid preparation");
        prepared.reject_before_apply = true;

        let error = index.commit_prepared(prepared, true).expect_err("injected preflight");

        assert!(matches!(error, crate::Error::CommitRejected("injected reducer preflight")));
        assert_eq!(index.clock(), before_clock);
        assert_eq!(index.total(), before_total);
        assert_eq!(index.len(), before_len);
        assert_eq!(index.since(Clock::ZERO), before_history);
        assert!(index.lookup(Path::new("new")).is_none());
    }

    #[test]
    fn reconciliation_state_moves_through_exact_commits() {
        let mut index = Index::new("/root");
        let (started, start) = index.begin_reconcile(Path::new("src")).expect("begin");
        let start = start.expect("start commit");
        assert_eq!(start.changes, Vec::<crate::EffectiveChange>::new());
        assert_eq!(
            start.state,
            vec![
                StateTransition::Freshness {
                    path: "src".into(),
                    previous: Freshness::Fresh,
                    current: Freshness::Reconciling,
                },
                StateTransition::IndexState {
                    previous: IndexState::default(),
                    current: IndexState {
                        freshness: Freshness::Reconciling,
                        ..IndexState::default()
                    },
                },
            ]
        );

        let finish = index
            .finish_reconcile(
                Path::new("src"),
                started,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("finish")
            .commit
            .expect("finish commit");
        assert_eq!(finish.changes, Vec::<crate::EffectiveChange>::new());
        assert_eq!(
            finish.state,
            vec![
                StateTransition::Verified { path: "src".into() },
                StateTransition::Freshness {
                    path: "src".into(),
                    previous: Freshness::Reconciling,
                    current: Freshness::Fresh,
                },
                StateTransition::IndexState {
                    previous: IndexState {
                        freshness: Freshness::Reconciling,
                        ..IndexState::default()
                    },
                    current: IndexState::default(),
                },
            ]
        );
    }

    /// Close `path`'s pass at `started_at` complete, as a walk that disproved what it held.
    fn close_complete(index: &mut Index, path: &str, started_at: u64) -> ReconcileFinish {
        index
            .finish_reconcile(
                Path::new(path),
                started_at,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("close")
    }

    /// An announcement never replaces a hint that arrived after its pass began.
    ///
    /// A refresh opens its pass over `n`, which the index does not hold, unannounced. An
    /// observer's invalidation then marks `n` stale at a newer epoch, and only after that
    /// does the walk find a directory and announce. Taking the mark over at the pass's older
    /// epoch would let the pass's close retire it, and `n` would read fresh although the
    /// change the hint reported was never verified.
    #[test]
    fn an_announcement_never_replaces_a_newer_hint() {
        let mut index = Index::new("/root");
        let (epochs, begun) = index
            .begin_reconciles(&[PathBuf::from("n")], ReconcileAnnouncement::RetainedDirectories)
            .expect("begin");
        assert!(begun.is_none(), "a path the index does not hold opens unannounced");
        index.apply_ok(&Observation::new(vec![Op::InvalidateSubtree {
            path: PathBuf::from("n"),
            reason: InvalidateReason::UnpairedRename,
        }]));
        assert_eq!(index.freshness_at(Path::new("n")), Freshness::Stale);

        let clock = index.clock();
        assert!(index.announce_reconcile(epochs[0]).expect("announce").is_none());
        assert_eq!(index.clock(), clock, "the announcement committed nothing");
        assert_eq!(index.freshness_at(Path::new("n")), Freshness::Stale);

        close_complete(&mut index, "n", epochs[0]);
        assert_eq!(
            index.freshness_at(Path::new("n")),
            Freshness::Stale,
            "the pass's close retired a hint that arrived after it began"
        );
    }

    /// An older pass's announcement never replaces a newer pass's mark.
    ///
    /// Two refreshes open unannounced passes over `n`, and the newer walk finds the
    /// directory and announces first. If the older one's announcement took the mark over at
    /// its own epoch, the older pass's close would retire it and return `n` to fresh while
    /// the newer walk was still committing what it lists.
    #[test]
    fn an_older_announcement_never_replaces_a_newer_walks_mark() {
        let mut index = Index::new("/root");
        let n = PathBuf::from("n");
        let (older, _) = index
            .begin_reconciles(std::slice::from_ref(&n), ReconcileAnnouncement::RetainedDirectories)
            .expect("begin older");
        let (newer, _) = index
            .begin_reconciles(std::slice::from_ref(&n), ReconcileAnnouncement::RetainedDirectories)
            .expect("begin newer");
        let (older, newer) = (older[0], newer[0]);
        assert!(index.announce_reconcile(newer).expect("announce newer").is_some());
        assert_eq!(index.freshness_at(&n), Freshness::Reconciling);

        let clock = index.clock();
        assert!(index.announce_reconcile(older).expect("announce older").is_none());
        assert_eq!(index.clock(), clock, "the state was already reconciling");

        close_complete(&mut index, "n", older);
        assert_eq!(
            index.freshness_at(&n),
            Freshness::Reconciling,
            "the older pass's close ended the newer walk's mark"
        );
        close_complete(&mut index, "n", newer);
        assert_eq!(index.freshness_at(&n), Freshness::Fresh);
        assert_eq!(index.state().freshness, Freshness::Fresh);
    }

    /// A pass a newer verification already superseded announces nothing.
    ///
    /// An unannounced refresh pass is open over `n` when a newer pass over `n` opens and
    /// closes complete, so `n` reads fresh and the older pass can commit nothing its walk
    /// finds. Its walk then finds a directory. Announcing it marked `n` reconciling again
    /// and its close took the mark back: two commits that moved the version, and every
    /// version-keyed cache with it, for a walk that could change nothing.
    #[test]
    fn a_superseded_pass_announces_nothing() {
        let mut index = Index::new("/root");
        let n = PathBuf::from("n");
        let (older, _) = index
            .begin_reconciles(std::slice::from_ref(&n), ReconcileAnnouncement::RetainedDirectories)
            .expect("begin older");
        let (newer, _) = index.begin_reconcile(&n).expect("begin newer");
        close_complete(&mut index, "n", newer);
        assert_eq!(index.freshness_at(&n), Freshness::Fresh);

        let clock = index.clock();
        assert!(index.announce_reconcile(older[0]).expect("announce").is_none());
        assert_eq!(index.freshness_at(&n), Freshness::Fresh);
        let closed = close_complete(&mut index, "n", older[0]);
        assert!(closed.commit.is_none(), "the close of a superseded pass committed");
        assert!(!closed.retry);
        assert_eq!(index.clock(), clock, "a superseded walk moved the version");
        assert_eq!(index.state().freshness, Freshness::Fresh);
    }

    /// A pass that must be retried announces nothing either: its walk's ops are refused,
    /// and its close reports the scope partial and asks for the retry, which announces
    /// itself.
    #[test]
    fn a_pass_that_must_be_retried_announces_nothing() {
        let mut index = Index::new("/root");
        let n = PathBuf::from("n");
        let (older, _) = index
            .begin_reconciles(std::slice::from_ref(&n), ReconcileAnnouncement::RetainedDirectories)
            .expect("begin older");
        let older = older[0];
        // Newer verifications below `n` until the older pass's evidence overflows its scope
        // budget, which discards its proof rather than widening it.
        for child in ["n/a", "n/b", "n/c"] {
            let (newer, _) = index.begin_reconcile(Path::new(child)).expect("begin newer");
            close_complete(&mut index, child, newer);
            if matches!(index.active_reconciles[&older].evidence, ReconcileEvidence::Retry) {
                break;
            }
        }
        assert!(matches!(index.active_reconciles[&older].evidence, ReconcileEvidence::Retry));

        let clock = index.clock();
        let previous = index.freshness_at(&n);
        assert!(index.announce_reconcile(older).expect("announce").is_none());
        assert_eq!(index.clock(), clock, "a pass that must be retried moved the version");
        assert_eq!(index.freshness_at(&n), previous);
        assert!(close_complete(&mut index, "n", older).retry);
    }

    #[cfg(feature = "watch")]
    #[test]
    fn observation_failure_cannot_overwrite_a_terminal_resource_stop() {
        let handle = IndexHandle::new(Index::new("/root"));
        handle
            .transition_discovery(DiscoveryTransition::BudgetRefused(Issue::resource_budget(0)))
            .expect("stop for budget");
        let stopped = handle.state().expect("stopped state");
        let clock = handle.clock().expect("stopped clock");

        let outcome = handle
            .transition_observation(ObservationTransition::Failed(Issue::from_error(
                &crate::Error::WatchStopped,
            )))
            .expect("late observer failure is ignored");

        assert_eq!(outcome.commit, None);
        assert_eq!(handle.state().expect("terminal state"), stopped);
        assert_eq!(handle.clock().expect("terminal clock"), clock);
    }

    /// Once a root has stopped or failed, discovery can neither expand it nor reopen it.
    #[test]
    fn a_terminal_root_refuses_every_discovery_commit() {
        let terminals = [
            DiscoveryTransition::BudgetRefused(Issue::resource_budget(1)),
            DiscoveryTransition::Failed(Issue::from_error(&crate::Error::OpenedIndexClosed)),
        ];
        for terminal in terminals {
            let handle = IndexHandle::new(Index::new("/root"));
            handle.transition_discovery(DiscoveryTransition::Begin).expect("begin");
            handle
                .apply_discovery(
                    &Observation::new(vec![upsert("dir", EntryKind::Dir, Attrs::default())]),
                    DiscoveryCommit::default(),
                )
                .expect("listing before the stop");
            handle.transition_discovery(terminal.clone()).expect("terminal transition");
            let state = handle.state().expect("terminal state");
            let clock = handle.clock().expect("terminal clock");

            let late = [
                (
                    vec![upsert("dir/late.txt", EntryKind::File, file_attrs(1, 1))],
                    DiscoveryCommit {
                        directory_complete: Some(PathBuf::from("dir")),
                        transition: None,
                    },
                ),
                (
                    Vec::new(),
                    DiscoveryCommit {
                        directory_complete: None,
                        transition: Some(DiscoveryTransition::Finish),
                    },
                ),
                (
                    Vec::new(),
                    DiscoveryCommit {
                        directory_complete: None,
                        transition: Some(DiscoveryTransition::Inaccessible {
                            issues: vec![Issue::resource_budget(2)],
                            omitted: 0,
                        }),
                    },
                ),
            ];
            for (ops, discovery) in late {
                assert!(
                    matches!(
                        handle.apply_discovery(&Observation::new(ops), discovery.clone()),
                        Err(crate::Error::OpenedIndexStopped)
                    ),
                    "after {terminal:?}, {discovery:?} was accepted"
                );
            }
            assert_eq!(handle.state().expect("state"), state, "after {terminal:?}");
            assert_eq!(handle.clock().expect("clock"), clock, "after {terminal:?}");
            assert_eq!(handle.kind(Path::new("dir/late.txt")).expect("lookup"), None);
        }
    }

    #[test]
    fn replaying_the_same_delta_twice_changes_nothing() {
        let mut index = Index::new("/root");
        let delta = Observation::new(vec![
            upsert("a", EntryKind::Dir, Attrs::default()),
            upsert("a/f.txt", EntryKind::File, file_attrs(10, 1)),
        ]);
        index.apply_ok(&delta);
        let after_first = index.total();
        let stats = index.apply_ok(&delta);

        assert_eq!(stats.unchanged, 2);
        assert_eq!(index.total(), after_first);
        assert_eq!(index.len(), 3);
    }

    #[test]
    fn changed_size_updates_every_ancestor() {
        let mut index = index_with_sample_tree();
        index.apply_ok(&Observation::new(vec![upsert(
            "src/main.rs",
            EntryKind::File,
            file_attrs(150, 11),
        )]));

        assert_eq!(index.rollup(Path::new("src")).expect("dir").bytes, 350);
        assert_eq!(index.total().bytes, 650);
        assert_eq!(index.total().by_ext[".rs"], ExtTally { files: 2, bytes: 350, allocated: 1024 });
    }

    #[test]
    fn allocated_size_change_updates_rollups_even_when_fingerprint_matches() {
        let mut index = Index::new("/root");
        let original = Attrs { allocated: 512, ..file_attrs(100, 10) };
        index.apply_ok(&Observation::new(vec![upsert("file.bin", EntryKind::File, original)]));

        let repacked = Attrs { allocated: 4096, ..original };
        let outcome =
            index.apply_ok(&Observation::new(vec![upsert("file.bin", EntryKind::File, repacked)]));

        assert_eq!(outcome.stats.updated, 1);
        assert_eq!(outcome.stats.unchanged, 0);
        assert_eq!(index.total().allocated, 4096);
        assert_eq!(index.attrs(Path::new("file.bin")), Some(&repacked));
    }

    #[test]
    fn newest_mtime_preserves_pre_epoch_values_through_updates_and_removals() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("newer.txt", EntryKind::File, file_attrs(10, -10)),
            upsert("older.txt", EntryKind::File, file_attrs(20, -20)),
        ]));

        assert_eq!(index.total().newest_mtime_ns, -10);

        index.apply_ok(&Observation::new(vec![upsert(
            "newer.txt",
            EntryKind::File,
            file_attrs(10, -30),
        )]));
        assert_eq!(index.total().newest_mtime_ns, -20);

        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("older.txt") }]));
        assert_eq!(index.total().newest_mtime_ns, -30);
    }

    #[test]
    fn removing_a_file_corrects_sums_and_rebuilds_the_max() {
        let mut index = index_with_sample_tree();
        // guide.md holds the newest mtime for the whole tree.
        let stats = index
            .apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("docs/guide.md") }]));

        assert_eq!(stats.removed, 1);
        let total = index.total();
        assert_eq!(total.files, 2);
        assert_eq!(total.bytes, 300);
        assert_eq!(total.newest_mtime_ns, 20, "max must fall back to src/lib.rs");
        assert!(!total.by_ext.contains_key(".md"), "emptied tallies are dropped");
    }

    /// The index keeps every maximum on both clocks and repairs each on its own. A copy
    /// that kept an old modification time holds its ancestors' newest change time while
    /// another file holds their newest modification time, so neither clock's maximum is
    /// one entry's pair; a symlink's change counts as activity only, and a directory's own
    /// time only above it. Replacing the copy with one whose change time is older leaves
    /// the held change-time maxima stale until [`Index::repair_stale_maxima`] rebuilds
    /// them, and a directory's own change time raised and lowered back moves its
    /// ancestors' change clock alone. At every step the roll-ups agree with a pass over
    /// the entries ([`crate::query::assert_maintained_activity`]), and a tree reads both
    /// clocks from them, aging each row on the one its request names.
    #[test]
    fn the_index_maintains_and_repairs_both_clocks() {
        use crate::query::{Query, Section, TimeBasis, ViewSpec};
        fn step(index: &mut Index, label: &str, ops: Vec<Op>) {
            index.apply_ok(&Observation::new(ops));
            crate::query::assert_maintained_activity(index, label);
        }
        let stamped = |size, mtime_ns, ctime_ns| Attrs { ctime_ns, ..file_attrs(size, mtime_ns) };
        let at = |modified, changed| Some(Times { modified, changed });
        let mut index = Index::new("/root");
        index.set_initial_freshness(true);
        step(
            &mut index,
            "initial",
            vec![
                upsert("src", EntryKind::Dir, stamped(0, 2, 3)),
                upsert("src/copy.bin", EntryKind::File, stamped(10, 5, 90)),
                upsert("src/edit.rs", EntryKind::File, stamped(10, 40, 40)),
                upsert("src/link", EntryKind::Symlink, stamped(0, 1, 60)),
                upsert("docs", EntryKind::Dir, stamped(0, 1, 1)),
                upsert("docs/guide.md", EntryKind::File, stamped(10, 30, 30)),
            ],
        );
        let src = index.lookup(Path::new("src")).expect("src");
        let clocks = |index: &Index| {
            let total = index.total();
            (
                index.newest_file_of(src),
                index.newest_activity_below(src),
                index.newest_activity_below(EntryId::ROOT),
                (total.newest_mtime_ns, total.newest_changed_ns),
            )
        };
        assert_eq!(
            clocks(&index),
            (at(40, 90), at(40, 90), at(40, 90), (40, 90)),
            "the copy's change time and the edit's modification time, on their own clocks"
        );

        // A tree row carries both clocks and ages on the request's.
        let tree = |index: &Index, time| {
            let mut query = Query { views: vec![ViewSpec::Tree], ..Query::default() };
            query.selection.filter.time = time;
            let mut request = crate::test_support::read_of(index, query);
            request.now = std::time::UNIX_EPOCH + std::time::Duration::from_nanos(100);
            let report = crate::query::report(index, &request, request.now, None).expect("tree");
            match report.sections.into_iter().next() {
                Some(Section::Tree { root: Some(root), .. }) => *root,
                other => panic!("expected a tree, got {other:?}"),
            }
        };
        for (time, age) in [(TimeBasis::Changed, 10), (TimeBasis::Modified, 60)] {
            let root = tree(&index, time);
            assert_eq!(
                (root.time, root.newest_file, root.age_ns),
                (at(40, 90), at(40, 90), Some(age))
            );
            let row = root.children.iter().find(|row| row.name == "src").expect("src row");
            assert_eq!((row.time, row.newest_file), (at(40, 90), at(40, 90)), "{time:?}");
        }

        // The copy is replaced by one that changed before the edit: every change-time
        // maximum it held is stale, and each falls back to the newest left on that clock,
        // the symlink's for activity and the edit's for files.
        step(
            &mut index,
            "copy older",
            vec![upsert("src/copy.bin", EntryKind::File, stamped(10, 5, 8))],
        );
        assert_eq!(clocks(&index), (at(40, 40), at(40, 60), at(40, 60), (40, 40)));
        let root = tree(&index, TimeBasis::Changed);
        assert_eq!((root.time, root.newest_file), (at(40, 60), at(40, 40)));

        // A directory's own change time raises its ancestors' change clock alone, and
        // lowered back it is repaired, while its own subtree's below it never counted it.
        step(
            &mut index,
            "directory raised",
            vec![upsert("src", EntryKind::Dir, stamped(0, 2, 95))],
        );
        assert_eq!(clocks(&index), (at(40, 40), at(40, 60), at(40, 95), (40, 40)));
        step(
            &mut index,
            "directory lowered",
            vec![upsert("src", EntryKind::Dir, stamped(0, 2, 3))],
        );
        assert_eq!(clocks(&index), (at(40, 40), at(40, 60), at(40, 60), (40, 40)));

        // Removing the newest modification leaves each clock its own next newest.
        step(&mut index, "edit removed", vec![Op::Remove { path: PathBuf::from("src/edit.rs") }]);
        assert_eq!(clocks(&index), (at(5, 8), at(5, 60), at(30, 60), (30, 30)));
    }

    /// Hold every live directory's maxima to a recomputation from the entries alone: the
    /// newest file on both clocks in each partition, and the newest activity.
    ///
    /// [`crate::query::assert_maintained_activity`] checks activity against the query
    /// layer's pass; this adds the files-only maxima of both partitions, which a summary
    /// and a directory's recency read.
    fn assert_exact_maxima(index: &Index, label: &str) {
        fn newer(left: Option<Times>, right: Option<Times>) -> Option<Times> {
            match (left, right) {
                (Some(left), Some(right)) => Some(left.max(right)),
                (left, right) => left.or(right),
            }
        }
        fn held_files(rollup: &InternedRollUp) -> Option<Times> {
            (rollup.files > 0).then_some(Times {
                modified: rollup.newest_mtime_ns,
                changed: rollup.newest_changed_ns,
            })
        }
        // The newest file, the newest unignored file, and the newest activity beneath `id`.
        fn walk(
            index: &Index,
            id: EntryId,
            path: &Path,
            label: &str,
        ) -> (Option<Times>, Option<Times>, Times) {
            let (mut all, mut unignored, mut activity) = (None, None, NO_ACTIVITY);
            for (name, child) in index.children_of(id).expect("a live directory") {
                let entry = index.entry(child);
                let own = entry.attrs.times();
                let (files, unignored_files, below) = match entry.kind {
                    EntryKind::Dir => walk(index, child, &path.join(name), label),
                    EntryKind::File => (Some(own), Some(own), NO_ACTIVITY),
                    EntryKind::Symlink | EntryKind::Other => (None, None, NO_ACTIVITY),
                };
                all = newer(all, files);
                if !entry.ignored {
                    unignored = newer(unignored, unignored_files);
                }
                activity = activity.max(own).max(below);
            }
            let held = index.entry(id).rollup();
            assert_eq!(
                (held_files(&held.all), held_files(held.unignored_ref()), held.newest_activity),
                (all, unignored, activity),
                "{label}: maintained and recomputed maxima at {:?}",
                path.display()
            );
            (all, unignored, activity)
        }
        assert!(index.stale_maxima.is_empty(), "{label}: a batch left its repair queued");
        walk(index, EntryId::ROOT, Path::new(""), label);
    }

    /// Counts index work on this test's thread while it lives, serialized against every
    /// other test that turns counting on.
    struct CountingOnThisThread {
        _serial: std::sync::MutexGuard<'static, ()>,
    }

    impl CountingOnThisThread {
        fn start() -> Self {
            let serial = crate::counters::test_serial();
            crate::counters::enable(true);
            crate::counters::test_thread_reset();
            Self { _serial: serial }
        }
    }

    impl Drop for CountingOnThisThread {
        fn drop(&mut self) {
            crate::counters::enable(false);
            crate::counters::test_thread_reset();
        }
    }

    /// Remove `paths` through [`Index::apply`] in batches of `batch`, holding every
    /// maximum to a recomputation after each, and return the repair work counted: the
    /// directories rebuilt, and the children those rebuilds read.
    fn remove_in_batches(
        index: &mut Index,
        paths: &[PathBuf],
        batch: usize,
        label: &str,
    ) -> (u64, u64) {
        let before = crate::counters::test_thread_snapshot();
        for chunk in paths.chunks(batch) {
            let ops = chunk.iter().map(|path| Op::Remove { path: path.clone() }).collect();
            index.apply_ok(&Observation::new(ops));
            assert_exact_maxima(index, label);
        }
        let after = crate::counters::test_thread_snapshot();
        (
            after.maximum_repairs - before.maximum_repairs,
            after.maximum_repair_reads - before.maximum_repair_reads,
        )
    }

    /// The files of one wide directory three levels down, `a/b/d/f00000` on, each timed
    /// by `times(i)` as (modification, change), every third one a `.log`, returned in
    /// name order.
    fn wide_directory(
        index: &mut Index,
        files: i64,
        times: impl Fn(i64) -> (i64, i64),
    ) -> Vec<PathBuf> {
        let mut ops = vec![
            upsert("a", EntryKind::Dir, file_attrs(0, 1)),
            upsert("a/b", EntryKind::Dir, file_attrs(0, 1)),
            upsert("a/b/d", EntryKind::Dir, file_attrs(0, 1)),
        ];
        let mut paths = Vec::new();
        for i in 0..files {
            let (modified, changed) = times(i);
            let name =
                if i % 3 == 0 { format!("a/b/d/f{i:05}.log") } else { format!("a/b/d/f{i:05}.rs") };
            let path = PathBuf::from(name);
            ops.push(Op::Upsert {
                path: path.clone(),
                kind: EntryKind::File,
                attrs: Attrs { ctime_ns: changed, ..file_attrs(10, modified) },
            });
            paths.push(path);
        }
        index.apply_ok(&Observation::new(ops));
        paths
    }

    /// Removing every file of one wide directory rebuilds each stale maximum once per
    /// batch, whatever order the two clocks put the files in.
    ///
    /// Repaired per removal, the directory was read in full once for each file removed
    /// newest first on either clock. An extracted or `cp -p` tree, whose change times run
    /// in arrival order, deleted newest arrival first as `rm -rf` deletes on tmpfs, cost
    /// the square of its size under the write guard (review K2 on #209). Batched, each
    /// batch rebuilds the directory and its three ancestors once, reading what is left of
    /// the directory and one child of each ancestor.
    #[test]
    fn removing_a_wide_directory_repairs_each_maximum_once_per_batch() {
        // A label, and each file's (modification, change) time by its place in name order.
        type Order = (&'static str, fn(i64) -> (i64, i64));
        const FILES: i64 = 2_000;
        const BATCH: usize = 256;
        let _counting = CountingOnThisThread::start();
        let orders: [Order; 4] = [
            ("both clocks ascending", |i| (1_000 + i, 1_000 + i)),
            ("both clocks descending", |i| (1_000 + FILES - i, 1_000 + FILES - i)),
            ("modified ascending, changed descending", |i| (1_000 + i, 10_000_000 + FILES - i)),
            ("modified scattered, changed descending", |i| {
                (1_000 + (i * 7_919) % FILES, 10_000_000 + FILES - i)
            }),
        ];
        for (label, times) in orders {
            let mut index = Index::new("/root");
            let paths = wide_directory(&mut index, FILES, times);
            assert_exact_maxima(&index, label);
            let (repairs, reads) = remove_in_batches(&mut index, &paths, BATCH, label);
            let batches = u64::try_from(paths.len().div_ceil(BATCH)).expect("small");
            let files = u64::try_from(FILES).expect("small");
            assert!(repairs <= 4 * batches, "{label}: {repairs} repairs over {batches} batches");
            assert!(
                reads <= batches * (files + 3),
                "{label}: {reads} children read over {batches} batches"
            );
            assert_eq!(index.total().files, 0, "{label}");
        }
    }

    /// The adverse order at the size review K2 measured, with every third file ignored and
    /// a file beside the directory at each level above it, so each partition's maximum on
    /// each clock falls back to a different file as the batches go: after every batch,
    /// every maximum agrees with a recomputation from the entries, and the work stays one
    /// pass over each rebuilt directory per batch.
    #[test]
    fn twenty_thousand_removals_newest_change_first_keep_every_maximum_exact() {
        const FILES: i64 = 20_000;
        const BATCH: usize = 256;
        let _counting = CountingOnThisThread::start();
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, file_attrs(6, 1)),
            Op::ControlUpsert { path: PathBuf::from(".gitignore"), source: b"*.log\n".to_vec() },
        ]));
        let paths = wide_directory(&mut index, FILES, |i| (1_000 + i, 10_000_000 + FILES - i));
        let stamped = |modified, changed| Attrs { ctime_ns: changed, ..file_attrs(10, modified) };
        index.apply_ok(&Observation::new(vec![
            // Newer than half the directory on the change clock, so `b`'s falls back to it
            // midway, and older than all of it on the modification clock.
            upsert("a/b/keep.rs", EntryKind::File, stamped(10, 10_000_000 + FILES / 2)),
            // Ignored, and the newest modification above the directory, so `a`'s and the
            // root's `all` and `unignored` maxima differ on that clock.
            upsert("a/old.log", EntryKind::File, stamped(5_000_000, 5_000_000)),
        ]));
        assert_exact_maxima(&index, "initial");
        crate::query::assert_maintained_activity(&index, "initial");

        let (repairs, reads) = remove_in_batches(&mut index, &paths, BATCH, "adverse order");
        let batches = u64::try_from(paths.len().div_ceil(BATCH)).expect("small");
        let files = u64::try_from(FILES).expect("small");
        assert!(repairs <= 4 * batches, "{repairs} repairs over {batches} batches");
        // What is left of `d`, and `b`, `a`, and the root hold two children each.
        assert!(reads <= batches * (files + 6), "{reads} children read over {batches} batches");
        crate::query::assert_maintained_activity(&index, "emptied");
        let partitions = index.partition_total().expect("control state observed");
        assert_eq!(partitions.all.files, 3);
        assert_eq!(partitions.all.newest_mtime_ns, 5_000_000, "the ignored file");
        assert_eq!(partitions.unignored.newest_mtime_ns, 10, "the kept file");
        assert_eq!(partitions.unignored.newest_changed_ns, 10_000_000 + FILES / 2);
    }

    /// A directory a batch has queued for repair can leave in the same batch, taking the
    /// queue's only hold on the ancestors above it. Here `p/r` is queued when its newest
    /// file goes, holds a far older one when it is removed, and so takes nothing from
    /// `p` by its own contribution, whose activity the symlink holds; `p` still holds
    /// the removed file's time as its newest file and must be rebuilt.
    #[test]
    fn a_batch_repairs_the_ancestors_of_a_queued_directory_it_removes() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("p", EntryKind::Dir, file_attrs(0, 1)),
            upsert("p/r", EntryKind::Dir, file_attrs(0, 1)),
            upsert("p/r/f", EntryKind::File, file_attrs(1, 100)),
            upsert("p/h", EntryKind::File, file_attrs(1, 50)),
            upsert("p/s", EntryKind::Symlink, file_attrs(0, 200)),
        ]));
        index.apply_ok(&Observation::new(vec![
            Op::Remove { path: PathBuf::from("p/r/f") },
            upsert("p/r/g", EntryKind::File, file_attrs(1, 10)),
            Op::Remove { path: PathBuf::from("p/r") },
        ]));
        assert_exact_maxima(&index, "queued directory removed");
        assert_eq!(index.total().newest_mtime_ns, 50);
    }

    /// One batch queues `a/b/c` three levels down and `d` one level down, and the stale
    /// value `d` holds is the root's newest: the repair must rebuild every directory after
    /// the queued ones beneath it, `d` before the root, and `c` before `b` and `a`, which
    /// holds a stale value of its own that no check queued.
    #[test]
    fn a_batch_repairs_deeper_queued_directories_before_their_ancestors() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("a", EntryKind::Dir, file_attrs(0, 1)),
            upsert("a/b", EntryKind::Dir, file_attrs(0, 1)),
            upsert("a/b/c", EntryKind::Dir, file_attrs(0, 1)),
            upsert("a/b/c/f1", EntryKind::File, file_attrs(1, 60)),
            upsert("a/b/c/f2", EntryKind::File, file_attrs(1, 5)),
            upsert("a/h", EntryKind::File, file_attrs(1, 50)),
            upsert("d", EntryKind::Dir, file_attrs(0, 1)),
            upsert("d/g1", EntryKind::File, file_attrs(1, 100)),
            upsert("d/g2", EntryKind::File, file_attrs(1, 7)),
        ]));
        index.apply_ok(&Observation::new(vec![
            Op::Remove { path: PathBuf::from("a/b/c/f1") },
            Op::Remove { path: PathBuf::from("a/h") },
            Op::Remove { path: PathBuf::from("d/g1") },
        ]));
        assert_exact_maxima(&index, "two depths queued");
        assert_eq!(index.total().newest_mtime_ns, 7);
    }

    /// Random mixed batches over a small tree: removals of files and directories, kind
    /// changes, earlier and later times on either clock for files and directories, and
    /// ignored and unignored files, many to a batch, so a batch often lowers, removes,
    /// and re-raises one maximum before it ends. Every maximum is exact after each batch.
    #[test]
    fn mixed_batches_leave_every_maximum_exact_at_each_boundary() {
        const PATHS: [&str; 14] = [
            "a",
            "a/b",
            "a/b/c",
            "a/x",
            "a/y.log",
            "a/b/x",
            "a/b/y.log",
            "a/b/c/x",
            "a/b/c/z.log",
            "d",
            "d/x",
            "d/y.log",
            "x",
            "y.log",
        ];
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move |bound: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).expect("31 bits") % bound
        };
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, file_attrs(6, 1)),
            Op::ControlUpsert { path: PathBuf::from(".gitignore"), source: b"*.log\n".to_vec() },
        ]));
        for round in 0..600 {
            // What each path holds as the batch is generated, so every upsert's parent is a
            // directory by the time it applies.
            let mut kinds: BTreeMap<PathBuf, EntryKind> = PATHS
                .iter()
                .filter_map(|path| {
                    index.kind(Path::new(path)).map(|kind| (PathBuf::from(path), kind))
                })
                .collect();
            let mut ops = Vec::new();
            for _ in 0..=next(12) {
                let path = PathBuf::from(PATHS[next(PATHS.len())]);
                if next(3) == 0 {
                    kinds.retain(|held, _| !held.starts_with(&path));
                    ops.push(Op::Remove { path });
                    continue;
                }
                let parent = path.parent().expect("a relative path");
                if !parent.as_os_str().is_empty() && kinds.get(parent) != Some(&EntryKind::Dir) {
                    continue;
                }
                let kind =
                    [EntryKind::File, EntryKind::File, EntryKind::Dir, EntryKind::Symlink][next(4)];
                if kinds.get(&path).is_some_and(|held| *held != kind) {
                    kinds.retain(|held, _| !held.starts_with(&path));
                }
                kinds.insert(path.clone(), kind);
                let modified = i64::try_from(next(24)).expect("small");
                let changed = i64::try_from(next(24)).expect("small");
                let attrs = Attrs { ctime_ns: changed, ..file_attrs(10, modified) };
                ops.push(Op::Upsert { path, kind, attrs });
            }
            index.apply_ok(&Observation::new(ops));
            let label = format!("round {round}");
            assert_exact_maxima(&index, &label);
            crate::query::assert_maintained_activity(&index, &label);
        }
    }

    #[test]
    fn removing_a_directory_cascades_to_descendants() {
        let mut index = index_with_sample_tree();
        let stats = index
            .apply(&Observation::new(vec![Op::Remove { path: PathBuf::from("src") }]))
            .expect("valid observation");

        assert_eq!(stats.removed, 3, "the directory and both files");
        let total = index.total();
        assert_eq!(total.files, 1);
        assert_eq!(total.dirs, 1);
        assert_eq!(total.bytes, 300);
        assert!(index.lookup(Path::new("src/main.rs")).is_none());
        assert!(!total.by_ext.contains_key(".rs"));
    }

    #[test]
    fn freed_slots_are_reused() {
        let mut index = index_with_sample_tree();
        let before = index.len();
        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("src") }]));
        index.apply_ok(&Observation::new(vec![
            upsert("other", EntryKind::Dir, Attrs::default()),
            upsert("other/x.rs", EntryKind::File, file_attrs(1, 1)),
            upsert("other/y.rs", EntryKind::File, file_attrs(1, 1)),
        ]));
        assert_eq!(index.len(), before, "three freed slots, three new entries");
    }

    #[test]
    fn stale_entry_handle_does_not_alias_a_reused_slot() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert(
            "first.txt",
            EntryKind::File,
            file_attrs(1, 1),
        )]));
        let stale = index.lookup(Path::new("first.txt")).expect("first id");
        index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("first.txt") }]));
        index.apply_ok(&Observation::new(vec![upsert(
            "second.txt",
            EntryKind::File,
            file_attrs(2, 2),
        )]));
        let current = index.lookup(Path::new("second.txt")).expect("second id");

        assert_ne!(stale, current, "generation participates in handle identity");
        assert!(index.attrs_of(stale).is_none());
        assert!(index.kind_of(stale).is_none());
        assert!(index.name_of(stale).is_none());
        assert!(index.path_of(stale).is_none());
        assert!(index.children_of(stale).is_none());
        assert!(index.rollup_of(stale).is_none());
        assert_eq!(index.attrs_of(current).map(|attrs| attrs.size), Some(2));
    }

    #[test]
    fn parent_first_batch_establishes_exact_ancestry() {
        let mut index = Index::new("/root");
        let deep = file_attrs(0, 1);
        let nested = file_attrs(0, 2);
        let tree = file_attrs(0, 3);
        index.apply_ok(&Observation::new(vec![
            upsert("deep", EntryKind::Dir, deep),
            upsert("deep/nested", EntryKind::Dir, nested),
            upsert("deep/nested/tree", EntryKind::Dir, tree),
            upsert("deep/nested/tree/file.txt", EntryKind::File, file_attrs(42, 7)),
        ]));

        assert_eq!(index.total().files, 1);
        assert_eq!(index.total().dirs, 3);
        assert_eq!(index.total().bytes, 42);
        assert_eq!(index.rollup(Path::new("deep/nested")).expect("created").files, 1);
        assert_eq!(index.attrs(Path::new("deep")), Some(&deep));
        assert_eq!(index.attrs(Path::new("deep/nested")), Some(&nested));
        assert_eq!(index.attrs(Path::new("deep/nested/tree")), Some(&tree));
    }

    #[test]
    fn scanner_parent_proof_matches_public_parent_first_application() {
        let ops = vec![
            upsert("deep", EntryKind::Dir, file_attrs(0, 1)),
            upsert("deep/nested", EntryKind::Dir, file_attrs(0, 2)),
            upsert("deep/nested/file.txt", EntryKind::File, file_attrs(42, 3)),
        ];
        let mut scanner = Index::new("/root");
        let scanner_stats = scanner
            .apply_scanner_baseline(crate::scan::ScannerBatch::from_ops(ops.clone()))
            .expect("scanner proof");
        let mut public = Index::new("/root");
        let public_stats = public.apply(&Observation::new(ops)).expect("public proof").stats;

        assert_eq!(scanner_stats, public_stats);
        assert_eq!(scanner.total(), public.total());
        assert_eq!(scanner.len(), public.len());
        for path in ["deep", "deep/nested", "deep/nested/file.txt"] {
            assert_eq!(scanner.kind(Path::new(path)), public.kind(Path::new(path)));
            assert_eq!(scanner.attrs(Path::new(path)), public.attrs(Path::new(path)));
        }
    }

    #[test]
    fn scanner_parent_proof_rejects_unknown_ancestry_before_mutation() {
        let mut index = Index::new("/root");
        let before = index.total();
        let error = index
            .apply_scanner_baseline(crate::scan::ScannerBatch::from_ops(vec![upsert(
                "missing/child.txt",
                EntryKind::File,
                file_attrs(1, 1),
            )]))
            .expect_err("scanner proof must reject an unknown parent");

        assert!(matches!(
            error,
            crate::Error::UnknownAncestry { path, .. }
                if path == Path::new("missing/child.txt")
        ));
        assert_eq!(index.total(), before);
        assert_eq!(index.len(), 1);
        assert_eq!(index.clock(), Clock::ZERO);
    }

    #[test]
    fn scanner_kind_replacement_is_proved_by_the_general_lane() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("a", EntryKind::Dir, file_attrs(0, 1)),
            upsert("a/old.txt", EntryKind::File, file_attrs(7, 1)),
        ]));
        let before = index.total();
        let before_clock = index.clock();

        // Once `a` is a file nothing can attach below it, and the batch is refused before
        // any fact moves, exactly as a public observation would be.
        let error = index
            .apply_scanner_baseline(crate::scan::ScannerBatch::from_ops(vec![
                upsert("a", EntryKind::File, file_attrs(2, 2)),
                upsert("a/new.txt", EntryKind::File, file_attrs(3, 2)),
            ]))
            .expect_err("a child cannot attach after its parent became a file");

        assert!(matches!(
            error,
            crate::Error::UnknownAncestry { path, .. } if path == Path::new("a/new.txt")
        ));
        assert_eq!(index.total(), before);
        assert_eq!(index.clock(), before_clock);
        assert_eq!(index.kind(Path::new("a")), Some(EntryKind::Dir));
        assert!(index.lookup(Path::new("a/old.txt")).is_some());
        assert!(index.lookup(Path::new("a/new.txt")).is_none());

        // The replacement on its own is an ordinary verified observation.
        index
            .apply_scanner_baseline(crate::scan::ScannerBatch::from_ops(vec![upsert(
                "a",
                EntryKind::File,
                file_attrs(2, 2),
            )]))
            .expect("a scanner batch can replace an entry's kind");
        assert_eq!(index.kind(Path::new("a")), Some(EntryKind::File));
        assert!(index.lookup(Path::new("a/old.txt")).is_none());
        let total = index.total();
        assert_eq!((total.files, total.dirs, total.bytes), (1, 0, 2));
    }

    #[test]
    fn scanner_discovery_survives_a_kind_changed_by_a_concurrent_refresh() {
        let handle = IndexHandle::new(Index::new("/root"));
        handle
            .apply_scanner_discovery_bounded(
                crate::scan::ScannerBatch::from_ops(vec![upsert(
                    "p",
                    EntryKind::Dir,
                    Attrs::default(),
                )]),
                DiscoveryCommit::default(),
                None,
            )
            .expect("root listing");
        // A refresh, on the general lane, saw that p/d is now a file on disk.
        handle
            .apply(&Observation::new(vec![upsert("p/d", EntryKind::File, file_attrs(1, 1))]))
            .expect("refresh insert");
        // Discovery's pending batch still carries the directory observation it listed.
        let outcome = handle.apply_scanner_discovery_bounded(
            crate::scan::ScannerBatch::from_ops(vec![upsert(
                "p/d",
                EntryKind::Dir,
                Attrs::default(),
            )]),
            DiscoveryCommit { directory_complete: Some(PathBuf::from("p")), transition: None },
            None,
        );
        assert!(outcome.is_ok(), "discovery must not die on a kind race: {outcome:?}");
        // The listed observation replaces the entry, as any verified observation does, and
        // the directory it came from is complete.
        assert_eq!(handle.kind(Path::new("p/d")).expect("kind read"), Some(EntryKind::Dir));
        assert_eq!(handle.directory_complete(Path::new("p")).expect("read"), Some(true));
    }

    #[test]
    fn live_upsert_refuses_unknown_ancestry_without_mutation() {
        let mut index = Index::new("/root");
        let before = index.clock();

        let error = index
            .apply(&Observation::new(vec![upsert(
                "unknown/deep/file.txt",
                EntryKind::File,
                file_attrs(10, 1),
            )]))
            .expect_err("live input must not invent parent metadata");

        assert!(matches!(
            error,
            crate::Error::UnknownAncestry { path, reconcile_from }
                if path == Path::new("unknown/deep/file.txt")
                    && reconcile_from.as_os_str().is_empty()
        ));
        assert_eq!(index.clock(), before);
        assert_eq!(index.len(), 1);
        assert_eq!(index.since(before).commits, Vec::<crate::Commit>::new());
    }

    #[test]
    fn explicit_kind_replacement_precedes_attaching_a_child() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert(
            "conflict",
            EntryKind::File,
            file_attrs(9, 1),
        )]));

        let outcome = index.apply_ok(&Observation::new(vec![
            upsert("conflict", EntryKind::Dir, file_attrs(0, 2)),
            upsert("conflict/child.txt", EntryKind::File, file_attrs(4, 2)),
        ]));

        assert_eq!(index.kind(Path::new("conflict")), Some(EntryKind::Dir));
        assert!(index.lookup(Path::new("conflict/child.txt")).is_some());
        assert_eq!(index.total().files, 1);
        assert_eq!(index.total().dirs, 1);
        assert_eq!(index.total().bytes, 4);
        assert_eq!(outcome.removed, 1);
    }

    #[test]
    fn kind_change_replaces_the_entry() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert(
            "thing",
            EntryKind::File,
            file_attrs(50, 5),
        )]));
        assert_eq!(index.total().files, 1);

        index.apply_ok(&Observation::new(vec![upsert("thing", EntryKind::Dir, Attrs::default())]));
        let total = index.total();
        assert_eq!(total.files, 0);
        assert_eq!(total.dirs, 1);
        assert_eq!(total.bytes, 0);
    }

    #[test]
    fn paths_are_reconstructed_from_parent_pointers() {
        let index = index_with_sample_tree();
        let id = index.lookup(Path::new("src/main.rs")).expect("present");
        assert_eq!(index.path_of(id), Some(PathBuf::from("src/main.rs")));
        assert_eq!(index.path_of(EntryId::ROOT), Some(PathBuf::new()));
    }

    #[test]
    fn since_returns_commits_after_a_clock() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert("a.txt", EntryKind::File, file_attrs(1, 1))]));
        let mark = index.clock();
        index.apply_ok(&Observation::new(vec![upsert("b.txt", EntryKind::File, file_attrs(2, 2))]));

        let since = index.since(mark);
        assert!(!since.truncated);
        assert_eq!(since.commits.len(), 1);
        assert_eq!(since.commits[0].changes[0].path(), Path::new("b.txt"));

        assert_eq!(index.since(index.clock()).commits.len(), 0);
    }

    /// The bytes one batch is charged when it commits against an empty tree.
    fn commit_cost(ops: Vec<Op>) -> usize {
        let mut probe = Index::new("/root");
        probe.apply_ok(&Observation::new(ops)).commit.expect("effective commit").retained_cost()
    }

    #[test]
    fn oversized_single_batch_is_not_retained() {
        let batch = || {
            vec![
                upsert("a.txt", EntryKind::File, file_attrs(1, 1)),
                upsert("b.txt", EntryKind::File, file_attrs(2, 2)),
                upsert("c.txt", EntryKind::File, file_attrs(3, 3)),
            ]
        };
        let mut index = Index::with_journal_capacity_bytes("/root", commit_cost(batch()) - 1);
        let outcome = index.apply_ok(&Observation::new(batch()));

        assert_eq!(outcome.commit.as_ref().expect("committed").changes.len(), 3);
        let since = index.since(Clock::ZERO);
        assert!(since.truncated);
        assert_eq!(since.commits, Vec::<crate::Commit>::new());
    }

    #[test]
    fn journal_eviction_charges_the_complete_retained_payload() {
        let first = || {
            vec![
                upsert("a.txt", EntryKind::File, file_attrs(1, 1)),
                upsert("b.txt", EntryKind::File, file_attrs(2, 2)),
            ]
        };
        let second = || {
            vec![
                upsert("c.txt", EntryKind::File, file_attrs(3, 3)),
                upsert("d.txt", EntryKind::File, file_attrs(4, 4)),
            ]
        };
        // Room for the second commit and all but one byte of the first.
        let capacity = commit_cost(first()) + commit_cost(second()) - 1;
        let mut index = Index::with_journal_capacity_bytes("/root", capacity);
        index.apply_ok(&Observation::new(first()));
        index.apply_ok(&Observation::new(second()));

        let since = index.since(Clock::ZERO);
        assert!(since.truncated);
        assert_eq!(since.commits.len(), 1);
        assert_eq!(since.commits[0].changes.len(), 2);
        assert_eq!(since.commits[0].changes[0].path(), Path::new("c.txt"));
    }

    /// Two commits of one inserted file each: the same item count, but the second names a
    /// path whose bytes alone dwarf the first commit. A budget counted in items held both
    /// and let a long-path tree retain tens of mebibytes under a 64 Ki budget; a budget in
    /// bytes evicts the first.
    #[test]
    fn journal_eviction_is_charged_in_path_bytes() {
        let long_name = format!("{}.txt", "n".repeat(4096));
        let short = || vec![upsert("a.txt", EntryKind::File, file_attrs(1, 1))];
        let long = || vec![upsert(&long_name, EntryKind::File, file_attrs(2, 2))];
        let short_cost = commit_cost(short());
        let long_cost = commit_cost(long());
        assert!(
            long_cost > short_cost + 4096,
            "path bytes must be charged: short {short_cost}, long {long_cost}"
        );

        let mut index = Index::with_journal_capacity_bytes("/root", short_cost + long_cost - 1);
        index.apply_ok(&Observation::new(short()));
        index.apply_ok(&Observation::new(long()));

        let since = index.since(Clock::ZERO);
        assert!(since.truncated, "an item budget kept both commits; a byte budget cannot");
        assert_eq!(since.commits.len(), 1);
        assert_eq!(since.commits[0].changes[0].path(), Path::new(&long_name));
    }

    #[test]
    fn impact_drops_an_overflowing_path_set_instead_of_truncating_it() {
        let mut index = Index::new("/root");
        let ops = (0..=MAX_CHANGED_PATHS)
            .map(|which| {
                upsert(
                    &format!("file-{which}.txt"),
                    EntryKind::File,
                    file_attrs(u64::try_from(which).expect("bounded"), 1),
                )
            })
            .collect();

        let commit =
            index.apply_ok(&Observation::new(ops)).commit.expect("overflowing impact commit");

        assert!(commit.impact.all_dirty);
        assert!(commit.impact.removed_subtrees.is_empty(), "a partial list must not escape");
        assert!(commit.impact.changed_paths.is_empty(), "a partial list must not escape");
        assert!(commit.impact.ancestor_paths.is_empty(), "a partial list must not escape");
        assert!(!commit.impact.domains.is_empty(), "affected domains survive overflow");
        assert_eq!(commit.changes.len(), MAX_CHANGED_PATHS + 1);
    }

    #[test]
    fn invalidations_are_queued_for_the_scan_layer() {
        let mut index = Index::new("/root");
        let stats = index.apply_ok(&Observation::new(vec![Op::InvalidateSubtree {
            path: PathBuf::from("src"),
            reason: InvalidateReason::WatchOverflow,
        }]));

        assert_eq!(stats.invalidated, 1);
        let pending = index.take_pending_invalidations();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].0, PathBuf::from("src"));
        assert_eq!(pending[0].1, InvalidateReason::WatchOverflow);
        assert!(index.take_pending_invalidations().is_empty(), "drained once");
    }

    #[test]
    fn paths_escaping_the_root_are_rejected() {
        assert!(normalize(Path::new("../escape")).is_none());
        assert!(normalize(Path::new("/absolute")).is_none());
        assert_eq!(
            normalize(Path::new("./a/b")).expect("relative"),
            vec![OsString::from("a"), OsString::from("b")]
        );

        let mut index = Index::new("/root");
        let upsert_error = index
            .apply(&Observation::new(vec![upsert("../escape", EntryKind::File, file_attrs(1, 1))]))
            .expect_err("escaping upsert");
        assert!(matches!(upsert_error, crate::Error::PathEscapesRoot(_)));
        assert_eq!(index.total().files, 0);

        let invalidation_error = index
            .apply(&Observation::new(vec![Op::InvalidateSubtree {
                path: PathBuf::from("../outside"),
                reason: InvalidateReason::Requested,
            }]))
            .expect_err("escaping invalidation");
        assert!(matches!(invalidation_error, crate::Error::PathEscapesRoot(_)));
        assert_eq!(
            index.take_pending_invalidations(),
            Vec::<(std::path::PathBuf, crate::InvalidateReason)>::new()
        );
        assert_eq!(index.freshness(), Freshness::Fresh);
    }

    #[cfg(unix)]
    #[test]
    fn distinct_non_utf8_names_have_distinct_identity() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let first = PathBuf::from(OsString::from_vec(vec![b'n', 0x80]));
        let second = PathBuf::from(OsString::from_vec(vec![b'n', 0x81]));
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![
            Op::Upsert { path: first.clone(), kind: EntryKind::File, attrs: file_attrs(10, 1) },
            Op::Upsert { path: second.clone(), kind: EntryKind::File, attrs: file_attrs(20, 2) },
        ]));

        assert_eq!(index.total().files, 2);
        assert_eq!(index.total().bytes, 30);
        assert!(index.lookup(&first).is_some());
        assert!(index.lookup(&second).is_some());
        assert_serving_indexes(&index);
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_parent_still_lists_its_children() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let directory = PathBuf::from(OsString::from_vec(vec![b'd', 0x80]));
        let child = directory.join("child");
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![
            Op::Upsert { path: directory.clone(), kind: EntryKind::Dir, attrs: Attrs::default() },
            Op::Upsert { path: child, kind: EntryKind::File, attrs: file_attrs(1, 1) },
        ]));

        assert_serving_indexes(&index);
        // The directory's own name escapes to `d%80`, and its child is reachable beneath
        // it. While the encoding was partial this directory had no portable name, so its
        // whole subtree was unlistable and the assertion here counted the loss instead.
        assert_eq!(
            index.portable_children(&directory).map(|children| children.nondirectories.len()),
            Some(1)
        );
        assert!(
            index.portable_entries().keys().any(|portable| portable.as_str() == "d%80/child"),
            "a child under a non-utf8 directory is listed at its escaped path"
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_stem_keeps_ascii_extension_tally() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let path = PathBuf::from(OsString::from_vec(vec![b'n', 0x80, b'.', b'R', b'S']));
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![Op::Upsert {
            path,
            kind: EntryKind::File,
            attrs: file_attrs(10, 1),
        }]));

        let tallies = index.total().by_ext;
        assert_eq!(
            tallies.get(".rs"),
            Some(&ExtTally { files: 1, bytes: 10, allocated: file_attrs(10, 1).allocated })
        );
    }

    #[test]
    fn restore_candidates_count_visited_files_not_pathbuf_aliases() {
        use crate::content::AnalysisSet;

        let mut index = Index::new("/root");
        let attrs = file_attrs(10, 1);
        assert!(
            index
                .insert_loaded_child(EntryId::ROOT, OsString::from("a"), EntryKind::File, attrs)
                .is_some()
        );
        assert!(
            index
                .insert_loaded_child(EntryId::ROOT, OsString::from("a/"), EntryKind::File, attrs)
                .is_some()
        );
        let candidates = index
            .restore_analysis_candidates(AnalysisSet::NONE.with_lines(), std::convert::identity);
        assert_eq!(candidates.visited, 2, "each visited regular file is a completeness slot");
        assert_eq!(candidates.slots.len(), 2, "each visited regular file has a slot");
        assert_eq!(candidates.by_path.len(), 1, "PathBuf keys merge trailing-separator aliases");
    }

    #[test]
    fn restore_candidates_match_analysis_file_identities() {
        use crate::content::AnalysisSet;

        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("src", EntryKind::Dir, file_attrs(0, 1)),
            upsert("src/nested", EntryKind::Dir, file_attrs(0, 2)),
            upsert("src/nested/lib.rs", EntryKind::File, file_attrs(10, 1)),
            upsert("README.md", EntryKind::File, file_attrs(20, 2)),
        ]));
        let profile = AnalysisSet::NONE.with_lines();
        let live = index.analysis_candidates(profile);
        let restore = index.restore_analysis_candidates(profile, std::convert::identity);
        assert_eq!(restore.slots.len(), live.len());
        assert_eq!(restore.by_path.len(), live.len());
        assert_eq!(restore.visited, u64::try_from(live.len()).expect("candidate count fits u64"));
        assert_eq!(restore.slots.len(), 2);
        for candidate in &live {
            assert_eq!(
                index.path_of(candidate.entry_id).as_deref(),
                Some(candidate.relative_path.as_path())
            );
            let position = restore
                .by_path
                .get_path(&restore.slots, &candidate.relative_path)
                .expect("candidate path present");
            let restored = &restore.slots[position];
            assert_eq!(restored.relative_path, candidate.relative_path);
            assert_eq!(restored.entry_id, candidate.entry_id);
            assert_eq!(restored.revision, candidate.revision);
            assert_eq!(restored.attrs.fingerprint(), candidate.attrs.fingerprint());
        }
    }

    #[test]
    fn content_results_commit_conditionally_and_metadata_changes_invalidate_them() {
        use crate::content::{
            AnalysisApplyOutcome, AnalysisRequest, AnalysisSet, AnalyzerOutcome, BasicMetrics,
            ContentProvenance, FileAnalysis,
        };

        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("src", EntryKind::Dir, file_attrs(0, 1)),
            upsert("src/lib.rs", EntryKind::File, file_attrs(10, 1)),
        ]));
        let profile = AnalysisSet::NONE.with_lines();
        let candidate =
            index.analysis_candidates(profile).into_iter().next().expect("file candidate");
        let analysis = FileAnalysis {
            fingerprint: candidate.attrs.fingerprint(),
            bytes: candidate.attrs.size,
            detection: candidate.classification.clone().into(),
            lines: AnalyzerOutcome::analyzed(BasicMetrics {
                physical_lines: 2,
                nonblank_lines: 2,
                ..BasicMetrics::default()
            }),
            code: None,
            words: None,
            error: None,
        };
        let provenance = ContentProvenance::for_request(
            AnalysisRequest { profile, ..AnalysisRequest::default() },
            crate::classify::type_rule_fingerprint(),
        );
        let observation = AnalysisObservation {
            candidate: candidate.clone(),
            profile,
            provenance: provenance.clone(),
            analysis: analysis.clone(),
        };
        assert_eq!(
            index.apply_analysis(observation.clone()),
            AnalysisApplyOutcome::Stale,
            "an index prepared for no content identity holds no record"
        );
        assert!(index.content().is_none());

        index.prepare_content_analysis(AnalysisRequest { profile, ..AnalysisRequest::default() });
        assert_eq!(index.content_set(), profile);
        assert_eq!(index.apply_analysis(observation), AnalysisApplyOutcome::Applied);
        assert_eq!(
            index
                .content_rollup(Path::new(""))
                .expect("content root")
                .total
                .lines
                .metrics
                .physical_lines,
            2
        );

        index.apply_ok(&Observation::new(vec![upsert(
            "src/lib.rs",
            EntryKind::File,
            file_attrs(20, 2),
        )]));
        assert!(index.content_rollup(Path::new("")).is_none());
        assert_eq!(
            index.apply_analysis(AnalysisObservation { candidate, profile, provenance, analysis }),
            AnalysisApplyOutcome::Stale
        );
    }

    #[test]
    fn operational_content_failures_are_retained_but_retried_until_recovery() {
        use crate::content::{
            AnalysisApplyOutcome, AnalysisRequest, AnalysisSet, AnalyzerOutcome, BasicMetrics,
            ContentProvenance, CoverageReason, FileAnalysis,
        };

        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("src", EntryKind::Dir, file_attrs(0, 1)),
            upsert("src/lib.rs", EntryKind::File, file_attrs(10, 1)),
        ]));
        let profile = AnalysisSet::LINES_ONLY;
        let request = AnalysisRequest { profile, ..AnalysisRequest::default() };
        index.prepare_content_analysis(request);
        let candidate = index.pending_analysis_candidates(request).pop().expect("candidate");
        let provenance =
            ContentProvenance::for_request(request, crate::classify::type_rule_fingerprint());
        let record = |reason, error: &str| FileAnalysis {
            fingerprint: candidate.attrs.fingerprint(),
            bytes: candidate.attrs.size,
            detection: candidate.classification.clone().into(),
            lines: AnalyzerOutcome::unavailable(reason),
            code: None,
            words: None,
            error: Some(error.to_owned()),
        };

        for (reason, error) in [
            (CoverageReason::IoError, "read failed"),
            (CoverageReason::ChangedDuringRead, "changed during read"),
        ] {
            assert_eq!(
                index.apply_analysis(AnalysisObservation {
                    candidate: candidate.clone(),
                    profile,
                    provenance: provenance.clone(),
                    analysis: record(reason, error),
                }),
                AnalysisApplyOutcome::Applied
            );
            let retained = index.content().expect("content").file(Path::new("src/lib.rs"));
            assert_eq!(retained.and_then(FileAnalysis::operational_failure), Some(reason));
            assert_eq!(
                index.pending_analysis_candidates(request).len(),
                1,
                "an operational failure must remain pending"
            );
        }

        let recovered = FileAnalysis {
            fingerprint: candidate.attrs.fingerprint(),
            bytes: candidate.attrs.size,
            detection: candidate.classification.clone().into(),
            lines: AnalyzerOutcome::analyzed(BasicMetrics {
                physical_lines: 1,
                nonblank_lines: 1,
                raw_words: 1,
                ..BasicMetrics::default()
            }),
            code: None,
            words: None,
            error: None,
        };
        assert_eq!(
            index.apply_analysis(AnalysisObservation {
                candidate,
                profile,
                provenance,
                analysis: recovered,
            }),
            AnalysisApplyOutcome::Applied
        );
        assert!(index.pending_analysis_candidates(request).is_empty());
        assert_eq!(
            index
                .content()
                .expect("content")
                .file(Path::new("src/lib.rs"))
                .and_then(FileAnalysis::operational_failure),
            None
        );
    }

    /// An index that read no control file cannot say what is ignored, so it says that,
    /// rather than calling every entry unignored.
    #[test]
    fn an_index_that_did_not_observe_controls_refuses_ignore_questions() {
        let mut index =
            Index::new_with_scope("/root", crate::test_support::not_observing_controls());
        assert!(!index.observes_controls());
        index.apply_ok(&Observation::new(vec![upsert(
            "debug.log",
            EntryKind::File,
            file_attrs(10, 1),
        )]));
        for path in ["debug.log", "absent.log"] {
            assert!(
                matches!(
                    index.is_ignored(Path::new(path)),
                    Err(crate::Error::ControlStateNotObserved)
                ),
                "{path}"
            );
        }
        assert!(matches!(index.controls(), Err(crate::Error::ControlStateNotObserved)));

        let mut observed =
            Index::new_with_scope("/root", crate::test_support::observing_controls());
        assert!(observed.observes_controls());
        observed.apply_ok(&Observation::new(vec![upsert(
            "debug.log",
            EntryKind::File,
            file_attrs(10, 1),
        )]));
        assert_eq!(observed.is_ignored(Path::new("debug.log")).ok(), Some(Some(false)));
        assert_eq!(observed.is_ignored(Path::new("absent.log")).ok(), Some(None));
        assert!(observed.controls().is_ok_and(crate::control::ControlTable::is_empty));
    }

    /// Control input to an index that observes no control state is refused, typed, and
    /// changes nothing. Accepted, it installed a table and reclassified entries under a
    /// scope that says no rule was read, so `is_ignored` refused over classification the
    /// index held and a snapshot saved from it loaded into an open that turned observation
    /// off as an exact match (`fdu-agb6`). A stale conditional control op is refused as
    /// well: the refusal is about the index's scope, not its state.
    #[test]
    fn an_index_that_does_not_observe_controls_refuses_control_input() {
        let mut index =
            Index::new_with_scope("/root", crate::test_support::not_observing_controls());
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, file_attrs(6, 1)),
            upsert("debug.log", EntryKind::File, file_attrs(10, 2)),
        ]));
        let stale_baseline = index.expectation(Path::new(".gitignore"));
        index.apply_ok(&Observation::new(vec![upsert(
            ".gitignore",
            EntryKind::File,
            file_attrs(7, 3),
        )]));
        let clock = index.clock();
        let total = index.total();
        let controls = || {
            [
                Op::ControlUpsert {
                    path: PathBuf::from(".gitignore"),
                    source: b"*.log\n".to_vec(),
                },
                Op::ControlRemove { path: PathBuf::from(".gitignore") },
            ]
        };

        for control in controls() {
            let batch = Observation::new(vec![
                upsert("new.txt", EntryKind::File, file_attrs(1, 4)),
                control.clone(),
            ]);
            assert!(
                matches!(index.apply(&batch), Err(crate::Error::ControlStateNotObserved)),
                "{control:?}"
            );
            assert!(
                matches!(index.apply_baseline(&batch), Err(crate::Error::ControlStateNotObserved)),
                "{control:?}"
            );
            let stale = Observation::from_ops(vec![ObservationOp::if_state(
                control.clone(),
                stale_baseline,
            )]);
            assert!(
                matches!(index.apply(&stale), Err(crate::Error::ControlStateNotObserved)),
                "stale {control:?}"
            );
        }
        assert_eq!(index.clock(), clock, "a refused batch commits nothing");
        assert_eq!(index.total(), total);
        assert!(index.lookup(Path::new("new.txt")).is_none());
        assert!(index.control_table().is_empty());

        let mut table = crate::control::ControlTable::default();
        table.upsert(Path::new(".gitignore"), b"*.log\n".to_vec()).expect("control source");
        assert!(matches!(
            index.install_controls(table),
            Err(crate::Error::ControlStateNotObserved)
        ));
        assert!(index.control_table().is_empty());

        let mut observed =
            Index::new_with_scope("/root", crate::test_support::observing_controls());
        for control in controls() {
            observed
                .apply(&Observation::new(vec![
                    upsert(".gitignore", EntryKind::File, file_attrs(6, 1)),
                    control,
                ]))
                .expect("an observing index accepts control input");
        }
    }

    /// The unignored partition and a shared child's ignore bit are ignore facts too. On an
    /// index that read no rule the partition equals `all` and every bit reads "not
    /// ignored" only because nobody looked, so they refuse the way `is_ignored` does,
    /// while the `all` roll-up and the children themselves still answer (`fdu-agb6`).
    #[test]
    fn an_index_that_did_not_observe_controls_states_no_partition_or_child_ignore_fact() {
        let tree = Observation::new(vec![
            upsert("dir", EntryKind::Dir, file_attrs(0, 1)),
            upsert("dir/debug.log", EntryKind::File, file_attrs(10, 2)),
        ]);
        let mut unobserved =
            Index::new_with_scope("/root", crate::test_support::not_observing_controls());
        unobserved.apply_ok(&tree);
        assert!(matches!(unobserved.partition_total(), Err(crate::Error::ControlStateNotObserved)));
        for path in ["", "dir", "dir/debug.log", "absent"] {
            assert!(
                matches!(
                    unobserved.partition_rollup(Path::new(path)),
                    Err(crate::Error::ControlStateNotObserved)
                ),
                "{path}"
            );
            assert!(
                matches!(
                    unobserved.partition_rollup_summary(Path::new(path)),
                    Err(crate::Error::ControlStateNotObserved)
                ),
                "{path}"
            );
        }
        assert_eq!(unobserved.total().files, 1, "the all partition still answers");
        let children = IndexHandle::new(unobserved)
            .children(Path::new(""))
            .expect("children read")
            .expect("root directory");
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].ignored, None);
        assert_eq!(children[0].partitions, None);
        assert_eq!(children[0].rollup.as_ref().map(|rollup| rollup.files), Some(1));

        let mut observed =
            Index::new_with_scope("/root", crate::test_support::observing_controls());
        observed.apply_ok(&tree);
        assert_eq!(observed.partition_total().expect("control state observed").unignored.files, 1);
        assert!(
            observed.partition_rollup(Path::new("dir")).expect("control state observed").is_some()
        );
        assert_eq!(
            observed
                .partition_rollup_summary(Path::new("dir/debug.log"))
                .expect("control state observed"),
            None,
            "a file has no partitions"
        );
        let children = IndexHandle::new(observed)
            .children(Path::new(""))
            .expect("children read")
            .expect("root directory");
        assert_eq!(children[0].ignored, Some(false));
        assert_eq!(
            children[0].partitions.as_ref().map(|partitions| partitions.unignored.files),
            Some(1)
        );
    }

    #[test]
    fn control_changes_atomically_move_fixed_partitions_without_changing_all() {
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, file_attrs(6, 1)),
            upsert("debug.log", EntryKind::File, file_attrs(10, 2)),
            upsert("keep.rs", EntryKind::File, file_attrs(20, 3)),
            upsert("docs", EntryKind::Dir, file_attrs(0, 4)),
            upsert("docs/other.log", EntryKind::File, file_attrs(30, 5)),
            upsert("docs/keep.log", EntryKind::File, file_attrs(40, 6)),
        ]));
        let before = index.partition_total().expect("control state observed");

        let outcome = index.apply_ok(&Observation::new(vec![Op::ControlUpsert {
            path: PathBuf::from(".gitignore"),
            source: b"*.log\n".to_vec(),
        }]));
        let partitions = index.partition_total().expect("control state observed");

        assert_eq!(partitions.all, before.all, "classification never changes all facts");
        assert_eq!(partitions.all.files, 5);
        assert_eq!(partitions.unignored.files, 2);
        assert_eq!(partitions.unignored.bytes, 26);
        assert_eq!(outcome.controls, 1);
        assert_eq!(outcome.reclassified, 3);
        assert_eq!(
            index.is_ignored(Path::new("debug.log")).expect("control state observed"),
            Some(true)
        );
        assert_eq!(
            index.is_ignored(Path::new("keep.rs")).expect("control state observed"),
            Some(false)
        );

        let commit = outcome.commit.expect("control and classification commit together");
        assert!(matches!(
            commit.changes.first(),
            Some(EffectiveChange::ControlUpdated { path, previous: None, current: Some(_) })
                if path == Path::new(".gitignore")
        ));
        assert_eq!(
            commit
                .changes
                .iter()
                .filter(|change| matches!(change, EffectiveChange::Reclassified { .. }))
                .count(),
            3
        );
    }

    #[test]
    fn serving_semantics_follow_ignore_reclassification_exactly() {
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            crate::test_support::observing_controls(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, file_attrs(6, 1)),
            upsert("debug.log", EntryKind::File, file_attrs(10, 2)),
            upsert("keep.rs", EntryKind::File, file_attrs(20, 3)),
            upsert("Makefile", EntryKind::File, file_attrs(30, 4)),
        ]));
        assert_serving_indexes(&index);

        index.apply_ok(&Observation::new(vec![Op::ControlUpsert {
            path: PathBuf::from(".gitignore"),
            source: b"*.log\nMakefile\n".to_vec(),
        }]));
        assert_serving_indexes(&index);

        index.apply_ok(&Observation::new(vec![Op::ControlRemove {
            path: PathBuf::from(".gitignore"),
        }]));
        assert_serving_indexes(&index);
    }

    #[test]
    fn nested_negation_edit_and_last_control_deletion_reclassify_exactly() {
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index.apply_ok(&Observation::new(vec![
            upsert(".gitignore", EntryKind::File, file_attrs(6, 1)),
            upsert("docs", EntryKind::Dir, file_attrs(0, 2)),
            upsert("docs/.gitignore", EntryKind::File, file_attrs(10, 3)),
            upsert("docs/keep.log", EntryKind::File, file_attrs(40, 4)),
            Op::ControlUpsert { path: PathBuf::from(".gitignore"), source: b"*.log\n".to_vec() },
            Op::ControlUpsert {
                path: PathBuf::from("docs/.gitignore"),
                source: b"!keep.log\n".to_vec(),
            },
        ]));
        assert_eq!(
            index.is_ignored(Path::new("docs/keep.log")).expect("control state observed"),
            Some(false)
        );

        let edited = index.apply_ok(&Observation::new(vec![Op::ControlUpsert {
            path: PathBuf::from("docs/.gitignore"),
            source: b"# no exception\n".to_vec(),
        }]));
        assert_eq!(edited.reclassified, 1);
        assert_eq!(
            index.is_ignored(Path::new("docs/keep.log")).expect("control state observed"),
            Some(true)
        );

        let removed = index
            .apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from(".gitignore") }]));
        assert_eq!(removed.controls, 1, "removing the retained row removes its control state");
        assert_eq!(removed.reclassified, 1);
        assert_eq!(
            index.controls().expect("control state observed").len(),
            1,
            "the nested control remains"
        );
        assert_eq!(
            index.is_ignored(Path::new("docs/keep.log")).expect("control state observed"),
            Some(false)
        );

        index.apply_ok(&Observation::new(vec![Op::Remove {
            path: PathBuf::from("docs/.gitignore"),
        }]));
        assert!(index.controls().expect("control state observed").is_empty());
        assert_eq!(
            index.is_ignored(Path::new("docs/keep.log")).expect("control state observed"),
            Some(false)
        );
    }

    #[test]
    fn replacing_batch_ancestors_prunes_retained_and_transient_controls() {
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index
            .apply(&Observation::new(vec![
                upsert("docs", EntryKind::Dir, file_attrs(0, 1)),
                upsert("docs/.gitignore", EntryKind::File, file_attrs(6, 2)),
                Op::ControlUpsert { path: "docs/.gitignore".into(), source: b"*.log\n".to_vec() },
            ]))
            .expect("retained control");

        let outcome = index
            .apply(&Observation::new(vec![
                upsert("scratch", EntryKind::Dir, file_attrs(0, 3)),
                upsert("scratch/.gitignore", EntryKind::File, file_attrs(6, 4)),
                Op::ControlUpsert {
                    path: "scratch/.gitignore".into(),
                    source: b"*.log\n".to_vec(),
                },
                upsert("scratch", EntryKind::File, file_attrs(1, 5)),
                upsert("scratch", EntryKind::Dir, file_attrs(0, 6)),
                upsert("scratch/new.log", EntryKind::File, file_attrs(7, 7)),
                Op::Remove { path: "docs".into() },
                upsert("docs", EntryKind::Dir, file_attrs(0, 8)),
                upsert("docs/new.log", EntryKind::File, file_attrs(9, 9)),
            ]))
            .expect("mixed control and structural batch");

        assert!(index.controls().expect("control state observed").is_empty());
        assert_eq!(
            index.is_ignored(Path::new("scratch/new.log")).expect("control state observed"),
            Some(false)
        );
        assert_eq!(
            index.is_ignored(Path::new("docs/new.log")).expect("control state observed"),
            Some(false)
        );
        assert_eq!(outcome.stats.controls, 1, "only the retained control has a net change");
        let controls = outcome
            .commit
            .as_ref()
            .expect("one exact commit")
            .changes
            .iter()
            .filter(|change| matches!(change, EffectiveChange::ControlUpdated { .. }))
            .collect::<Vec<_>>();
        assert!(matches!(
            controls.as_slice(),
            [EffectiveChange::ControlUpdated { path, previous: Some(_), current: None }]
                if path == Path::new("docs/.gitignore")
        ));
    }

    /// A control the budget cannot admit is refused inside the commit that carried it: the
    /// batch's ordinary entries land, the refusal is a change of its own, and a source it
    /// replaces is dropped and its entries reclassified.
    #[test]
    fn an_over_budget_control_is_refused_while_its_batch_commits() {
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            crate::test_support::observing_controls(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        index.apply_ok(&Observation::new(vec![
            Op::ControlUpsert { path: PathBuf::from(".gitignore"), source: b"*.log\n".to_vec() },
            upsert("debug.log", EntryKind::File, file_attrs(10, 1)),
        ]));
        assert_eq!(index.is_ignored(Path::new("debug.log")).expect("observed"), Some(true));
        let mut oversized = crate::control::source_at_test_limit();
        oversized.push(b'a');

        let outcome = index.apply_ok(&Observation::new(vec![
            upsert("ordinary.txt", EntryKind::File, file_attrs(1, 2)),
            Op::ControlUpsert { path: PathBuf::from(".gitignore"), source: oversized },
        ]));

        assert!(index.lookup(Path::new("ordinary.txt")).is_some(), "ordinary work commits");
        assert_eq!(index.total().files, 2);
        assert_eq!(
            index.is_ignored(Path::new("debug.log")).expect("observed"),
            None,
            "the refused replacement leaves classification unknown"
        );
        let changes = &outcome.commit.as_ref().expect("one commit").changes;
        let refused = Some(crate::control::ControlRefusalReason::Budget);
        assert!(changes.iter().any(|change| matches!(
            change,
            EffectiveChange::ControlUpdated { previous: Some(_), current: None, .. }
        )));
        assert!(changes.iter().any(|change| matches!(
            change,
            EffectiveChange::ControlRefusalUpdated { previous: None, current, .. }
                if *current == refused
        )));
        let crate::control::ControlCoverage::Observed(coverage) = index.control_coverage() else {
            panic!("an observing index reports observed coverage");
        };
        assert_eq!((coverage.applied, coverage.refused), (0, 1));
        assert_eq!(coverage.refusals[0].path, Path::new(".gitignore"));

        // Removing the refused file lifts the refusal in a commit of its own.
        let lifted = index.apply_ok(&Observation::new(vec![Op::ControlRemove {
            path: PathBuf::from(".gitignore"),
        }]));
        assert!(matches!(
            lifted.commit.as_ref().expect("lifting a refusal commits").changes.as_slice(),
            [EffectiveChange::ControlRefusalUpdated { previous, current: None, .. }]
                if *previous == refused
        ));
        assert_eq!(
            index.control_coverage(),
            crate::control::ControlCoverage::Observed(crate::control::ControlObservation {
                limits: crate::control::ControlLimits::default(),
                applied: 0,
                rules: 0,
                refused: 0,
                refusals: Vec::new(),
            })
        );
    }

    /// A batch that cannot change the control table does not copy it.
    ///
    /// Every warm revalidate re-reads each refused `.gitignore`, because nothing is
    /// retained where one was refused, and re-upserts it; projecting each such batch copied
    /// the whole table, once per batch, to arrive at the table it started from (fdu-hzm5).
    /// A batch that does change it still projects.
    #[test]
    fn a_batch_that_cannot_change_the_control_table_does_not_copy_it() {
        let projection_clones = |index: &mut Index, ops: Vec<Op>| {
            CONTROL_PROJECTION_CLONES.with(|clones| clones.set(0));
            let outcome = index.apply_ok(&Observation::new(ops));
            (CONTROL_PROJECTION_CLONES.with(std::cell::Cell::get), outcome)
        };
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());

        // The cold lane first: against a table that records nothing, a batch of ordinary
        // entries has nothing to drop or prune, so it never projects (fdu-pro1).
        let (clones, _) = projection_clones(
            &mut index,
            vec![
                upsert("cold", EntryKind::Dir, file_attrs(0, 1)),
                upsert("cold/file.txt", EntryKind::File, file_attrs(1, 1)),
            ],
        );
        assert_eq!(clones, 0, "an empty table has nothing a structural batch can change");

        let mut over_budget = vec![b'x'; crate::control::DEFAULT_CONTROL_LINE_LIMIT + 1];
        over_budget.push(b'\n');
        index.apply_ok(&Observation::new(vec![
            upsert("keep", EntryKind::Dir, file_attrs(0, 1)),
            upsert("keep/file.txt", EntryKind::File, file_attrs(3, 1)),
            upsert("vendor", EntryKind::Dir, file_attrs(0, 1)),
            Op::ControlUpsert { path: PathBuf::from(".gitignore"), source: b"*.log\n".to_vec() },
            Op::ControlUpsert {
                path: PathBuf::from("vendor/.gitignore"),
                source: over_budget.clone(),
            },
        ]));
        let coverage = index.control_coverage();

        // A warm revalidate's shape: the refused source re-read, the retained one re-read
        // unchanged, and ordinary entries beside them.
        let (clones, outcome) = projection_clones(
            &mut index,
            vec![
                upsert("keep/file.txt", EntryKind::File, file_attrs(4, 1)),
                Op::ControlUpsert {
                    path: PathBuf::from(".gitignore"),
                    source: b"*.log\n".to_vec(),
                },
                Op::ControlUpsert { path: PathBuf::from("vendor/.gitignore"), source: over_budget },
            ],
        );
        assert_eq!(clones, 0, "no control op changes anything");
        assert_eq!(index.control_coverage(), coverage);
        assert!(!outcome.commit.expect("the file's size changed").changes.iter().any(
            |change| matches!(
                change,
                EffectiveChange::ControlUpdated { .. }
                    | EffectiveChange::ControlRefusalUpdated { .. }
            )
        ));

        // Removing the refused file is a change, so this batch projects.
        let (clones, _) = projection_clones(
            &mut index,
            vec![Op::ControlRemove { path: PathBuf::from("vendor/.gitignore") }],
        );
        assert_eq!(clones, 1);
        assert_eq!(index.controls().expect("observed").refused_len(), 0);
    }

    /// A structural removal takes the refusals under it along, even when no rule is retained.
    #[test]
    fn removing_a_subtree_lifts_the_refusals_beneath_it() {
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        let mut line = vec![b'x'; crate::control::DEFAULT_CONTROL_LINE_LIMIT + 1];
        line.push(b'\n');
        index.apply_ok(&Observation::new(vec![
            upsert("vendor", EntryKind::Dir, file_attrs(0, 1)),
            upsert("vendor/.gitignore", EntryKind::File, file_attrs(16_386, 1)),
            Op::ControlUpsert { path: PathBuf::from("vendor/.gitignore"), source: line },
        ]));
        assert_eq!(index.controls().expect("observed").refused_len(), 1);

        let outcome =
            index.apply_ok(&Observation::new(vec![Op::Remove { path: PathBuf::from("vendor") }]));

        assert_eq!(index.controls().expect("observed").refused_len(), 0);
        assert!(outcome.commit.expect("commit").changes.iter().any(|change| matches!(
            change,
            EffectiveChange::ControlRefusalUpdated { current: None, .. }
        )));
    }

    #[test]
    fn one_sweep_reports_one_as_of_time_for_everything_it_verified() {
        // Found by reviewing the PR #6 provenance work against the composable-CLI
        // merge. A revalidation sweep elides entries whose attributes did not change,
        // so within one pass some paths are named by a delta and some are not. Both
        // were verified at the same moment and must say so identically: if the
        // delta-touched entry dates itself to index construction while its untouched
        // sibling dates itself to the sweep, a consumer sorting rows by age is
        // comparing two different clocks and cannot tell.
        let mut index = Index::new("/root");
        index.set_applying_source(Source::Cached, 1_000);
        index.apply_ok(&Observation::new(vec![
            Op::Upsert { path: "a".into(), kind: EntryKind::Dir, attrs: file_attrs(0, 1) },
            Op::Upsert {
                path: "a/kept.txt".into(),
                kind: EntryKind::File,
                attrs: file_attrs(1, 1),
            },
            Op::Upsert {
                path: "a/changed.txt".into(),
                kind: EntryKind::File,
                attrs: file_attrs(2, 2),
            },
        ]));

        // A sweep re-observes both: one is unchanged and elided, one is updated.
        index.set_applying_source(Source::Revalidated, 2_000);
        index.begin_reconcile(Path::new("")).expect("begin reconciliation");
        index.apply_ok(&Observation::new(vec![
            Op::Upsert {
                path: "a/kept.txt".into(),
                kind: EntryKind::File,
                attrs: file_attrs(1, 1),
            },
            Op::Upsert {
                path: "a/changed.txt".into(),
                kind: EntryKind::File,
                attrs: file_attrs(9, 2),
            },
        ]));
        index
            .finish_reconcile(
                Path::new(""),
                0,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("finish reconciliation");

        let kept = index.provenance(Path::new("a/kept.txt")).expect("present");
        let changed = index.provenance(Path::new("a/changed.txt")).expect("present");
        assert!(kept.is_verified() && changed.is_verified(), "the sweep covered both");
        assert_eq!(
            kept.observed_at_ns, changed.observed_at_ns,
            "one sweep, one as-of time: {kept:?} vs {changed:?}"
        );
    }

    #[test]
    fn withdrawn_trust_beats_a_verification_interval() {
        // A verification interval records that a sweep once covered a path. If the
        // index has since withdrawn trust — an InvalidateSubtree marking it Stale, or
        // a sweep in progress marking it Reconciling — the interval must not promote
        // it, or provenance answers "partial, and verified" in one breath.
        let mut index = Index::new("/root");
        // The entry arrives the way a snapshot load delivers it: unverified.
        index.set_applying_source(Source::Cached, 1_000);
        index.apply_baseline_ok(&Observation::new(vec![
            Op::Upsert { path: PathBuf::from("a"), kind: EntryKind::Dir, attrs: Attrs::default() },
            Op::Upsert {
                path: PathBuf::from("a/file.txt"),
                kind: EntryKind::File,
                attrs: Attrs { size: 1, ..Attrs::default() },
            },
        ]));
        assert_eq!(
            index.provenance(Path::new("a/file.txt")).expect("present").source,
            Source::Cached,
            "nothing has checked it yet"
        );
        // A completed sweep then covers the whole tree.
        index
            .finish_reconcile(
                Path::new(""),
                0,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("finish reconciliation");
        let path = Path::new("a/file.txt");
        assert_eq!(
            index.provenance(path).expect("present").source,
            Source::Revalidated,
            "a completed sweep covers this path"
        );

        // Now withdraw trust over the subtree.
        index.mark_unfresh(Path::new("a"), Freshness::Stale);
        let provenance = index.provenance(path).expect("present");
        assert!(
            !provenance.is_verified(),
            "an invalidated path must not read as verified: {provenance:?}"
        );
        assert_eq!(
            provenance.status,
            Status::Complete,
            "withdrawing trust changes how far to believe the value, not how much of \
             the subtree it covers: the cached total still accounts for every entry \
             beneath this path, and reporting it as Partial would tell a consumer the \
             number is still being built when it is merely unverified"
        );
    }

    #[test]
    fn verification_intervals_stay_bounded() {
        // Repeated scoped sweeps of sibling subtrees must not grow without bound;
        // dropping the oldest only ever under-claims trust.
        let mut index = Index::new("/root");
        for which in 0..(MAX_VERIFIED_INTERVALS * 2) {
            index
                .finish_reconcile(
                    &PathBuf::from(format!("dir-{which}")),
                    0,
                    true,
                    &[],
                    &[],
                    ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
                )
                .expect("finish reconciliation");
        }
        assert!(
            index.verified.len() <= MAX_VERIFIED_INTERVALS,
            "interval list grew to {}",
            index.verified.len()
        );
    }

    #[test]
    fn retained_walk_issues_are_the_same_first_paths_for_every_arrival_order() {
        let make = |order: Vec<usize>| {
            order
                .into_iter()
                .map(|number| {
                    crate::Error::io(
                        PathBuf::from(format!("/root/file-{number:02}")),
                        std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut reverse_order: Vec<_> = (0..66).rev().collect();
        reverse_order.push(65);
        let mut shuffled_order: Vec<_> = (0..66).step_by(2).collect();
        shuffled_order.extend((0..66).skip(1).step_by(2));
        shuffled_order.push(65);

        let mut reverse = Index::new("/root");
        let mut reverse_errors = make(reverse_order);
        reverse.record_walk_errors(&mut reverse_errors);
        let mut shuffled = Index::new("/root");
        let mut shuffled_errors = make(shuffled_order);
        shuffled.record_walk_errors(&mut shuffled_errors);

        let reverse_paths: Vec<_> =
            reverse.issues().iter().map(|issue| issue.path.clone().expect("path")).collect();
        let shuffled_paths: Vec<_> =
            shuffled.issues().iter().map(|issue| issue.path.clone().expect("path")).collect();
        assert_eq!(reverse_paths, shuffled_paths);
        assert_eq!(reverse_paths.len(), MAX_RETAINED_ISSUES);
        assert_eq!(reverse_paths.first().map(PathBuf::as_path), Some(Path::new("file-00")));
        assert_eq!(reverse_paths.last().map(PathBuf::as_path), Some(Path::new("file-63")));
        assert_eq!(reverse.state().issues.omitted, 2);
        assert_eq!(shuffled.state().issues.omitted, 2);
        assert_eq!(reverse.issue_epochs.len(), reverse.issues.len());
        assert_eq!(shuffled.issue_epochs.len(), shuffled.issues.len());
    }

    #[test]
    fn repeated_partial_root_pass_replaces_bounded_issues_and_omitted_count() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        let run = |index: &mut Index, range: std::ops::Range<usize>| {
            let errors: Vec<_> = range
                .clone()
                .map(|number| {
                    crate::Error::io(
                        root.join(format!("file-{number:02}")),
                        std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
                    )
                })
                .collect();
            let failed: Vec<_> =
                range.map(|number| PathBuf::from(format!("file-{number:02}"))).collect();
            let (started, _) = index.begin_reconcile(Path::new("")).expect("begin");
            index
                .finish_reconcile(
                    Path::new(""),
                    started,
                    false,
                    &[],
                    &failed,
                    ReconcileErrors { errors: &errors, terminal: None, disproves_old: true },
                )
                .expect("finish");
        };

        run(&mut index, 0..66);
        assert_eq!(index.state().issues.omitted, 2);
        run(&mut index, 10..76);

        assert_eq!(index.state().issues.omitted, 2, "a retry replaces the old omission count");
        assert_eq!(index.omitted_issue_epochs.len(), 1, "sequential failures use one bucket");
        assert_eq!(index.issues().len(), crate::MAX_RETAINED_ISSUES);
        assert_eq!(index.issues()[0].path.as_deref(), Some(Path::new("file-10")));
        assert_eq!(index.issues()[63].path.as_deref(), Some(Path::new("file-73")));
    }

    #[test]
    fn partial_pass_preserves_an_issue_published_after_it_began() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        let (started, _) = index.begin_reconcile(Path::new("")).expect("begin");
        index.mark_unfresh(Path::new("concurrent"), Freshness::Stale);
        index.retain_issue(Issue::from_error_under(
            root,
            &crate::Error::io(
                root.join("concurrent"),
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "concurrent"),
            ),
        ));
        let pass_error = crate::Error::io(
            root.join("pass"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "pass"),
        );

        index
            .finish_reconcile(
                Path::new(""),
                started,
                false,
                &[],
                &[PathBuf::from("pass")],
                ReconcileErrors { errors: &[pass_error], terminal: None, disproves_old: true },
            )
            .expect("finish");

        let paths: Vec<_> =
            index.issues().iter().filter_map(|issue| issue.path.as_deref()).collect();
        assert_eq!(paths, [Path::new("concurrent"), Path::new("pass")]);
    }

    #[test]
    fn older_root_closer_preserves_newer_pass_omissions_and_partial_coverage() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        // Issues no pass can disprove, since they name no path, so the bound stays full
        // through both passes and their own errors are what each pass omits.
        for number in 0..66 {
            index.retain_issue(Issue::provider_failure(None, format!("filler {number:02}")));
        }
        index.state.coverage = Coverage::Partial(CoverageReason::Inaccessible);
        assert_eq!(index.state.issues.omitted, 2);

        let (older, _) = index.begin_reconcile(Path::new("")).expect("begin older pass");
        let (newer, _) = index.begin_reconcile(Path::new("")).expect("begin newer pass");
        let newer_errors = ["z-one", "z-two"].map(|path| {
            crate::Error::io(
                root.join(path),
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
            )
        });
        index
            .finish_reconcile(
                Path::new(""),
                newer,
                false,
                &[],
                &[PathBuf::from("z-one"), PathBuf::from("z-two")],
                ReconcileErrors { errors: &newer_errors, terminal: None, disproves_old: true },
            )
            .expect("finish newer pass");
        assert_eq!(index.state.issues.omitted, 2);

        index
            .finish_reconcile(
                Path::new(""),
                older,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("finish older pass");

        assert_eq!(index.state.issues.omitted, 2, "the older closer cannot erase newer omissions");
        assert_eq!(index.state.coverage, Coverage::Partial(CoverageReason::Inaccessible));
    }

    /// A reconciliation that reads past an observation gap retires it; one that began
    /// before the gap opened does not.
    ///
    /// The gap says facts below its path may be stale until that subtree is read again.
    /// Kept after the read that closed it, it outlived the directory it named, so a watched
    /// answer reported an error a cold run of the same tree does not. The change history
    /// still records it, as the invalidation that opened it.
    #[test]
    fn a_reconciliation_retires_only_the_observation_gaps_it_read_past() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        let invalidate = |index: &mut Index, path: &str, reason| {
            index
                .apply(&Observation::new(vec![Op::InvalidateSubtree {
                    path: PathBuf::from(path),
                    reason,
                }]))
                .expect("invalidate")
        };
        let finish = |index: &mut Index, path: &str, started| {
            index
                .finish_reconcile(
                    Path::new(path),
                    started,
                    true,
                    &[],
                    &[],
                    ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
                )
                .expect("finish")
        };
        let gaps = |index: &Index| -> Vec<PathBuf> {
            index
                .issues()
                .iter()
                .filter(|issue| issue.kind == crate::IssueKind::ObservationGap)
                .filter_map(|issue| issue.path.clone())
                .collect()
        };

        let opened = invalidate(&mut index, "new", crate::InvalidateReason::WatchSetupRace);
        assert_eq!(gaps(&index), [PathBuf::from("new")]);
        let (started, _) = index.begin_reconcile(Path::new("new")).expect("begin");
        finish(&mut index, "new", started);
        assert_eq!(gaps(&index), Vec::<PathBuf>::new());
        assert_eq!(index.state().issues, crate::IssueSummary { retained: 0, omitted: 0 });
        let history = index.since(Clock::ZERO);
        let opened = opened.commit.expect("the invalidation commits").clock;
        assert!(history.commits.iter().any(|commit| {
            commit.clock == opened
                && commit.changes.iter().any(|change| {
                    matches!(change, EffectiveChange::Invalidated { path, .. } if path == Path::new("new"))
                })
        }));

        // A gap opened while a pass runs is not one it read past, so the pass keeps it, and
        // a pass over another subtree never touches it.
        let (started, _) = index.begin_reconcile(Path::new("")).expect("begin root pass");
        invalidate(&mut index, "late", crate::InvalidateReason::WatchOverflow);
        finish(&mut index, "", started);
        let (elsewhere, _) = index.begin_reconcile(Path::new("other")).expect("begin");
        finish(&mut index, "other", elsewhere);
        assert_eq!(gaps(&index), [PathBuf::from("late")]);
    }

    /// The gap of a scope whose watch could not be registered survives the reconciliation
    /// that reads it, and the scope stays `Stale`: the read is right when it is made, and
    /// nothing reports a change there afterwards. It goes once the observer reports the
    /// scope watched and a pass reads it again, or once the scope is removed.
    #[test]
    fn a_registration_failure_outlasts_the_reconciliation_that_reads_it() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        let apply =
            |index: &mut Index, op: Op| index.apply(&Observation::new(vec![op])).expect("apply");
        let invalidate = |index: &mut Index, path: &str, reason| {
            apply(index, Op::InvalidateSubtree { path: PathBuf::from(path), reason });
        };
        let reconcile = |index: &mut Index, path: &str| {
            let (started, _) = index.begin_reconcile(Path::new(path)).expect("begin");
            index
                .finish_reconcile(
                    Path::new(path),
                    started,
                    true,
                    &[],
                    &[],
                    ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
                )
                .expect("finish");
        };
        let gaps = |index: &Index| -> Vec<PathBuf> {
            index
                .issues()
                .iter()
                .filter(|issue| issue.kind == crate::IssueKind::ObservationGap)
                .filter_map(|issue| issue.path.clone())
                .collect()
        };
        for name in ["new", "gone"] {
            apply(
                &mut index,
                Op::Upsert {
                    path: PathBuf::from(name),
                    kind: EntryKind::Dir,
                    attrs: Attrs::default(),
                },
            );
        }

        invalidate(&mut index, "new", crate::InvalidateReason::WatchRegistrationFailed);
        reconcile(&mut index, "new");
        reconcile(&mut index, "");
        assert_eq!(gaps(&index), [PathBuf::from("new")]);
        assert_eq!(index.freshness_at(Path::new("new")), Freshness::Stale);
        assert_eq!(index.freshness_at(Path::new("other")), Freshness::Fresh);
        assert_eq!(index.state().freshness, Freshness::Stale);
        assert_eq!(index.state().coverage, Coverage::Complete);

        // Reported watched: the pass that follows retires the gap, and the scope is fresh.
        invalidate(&mut index, "new", crate::InvalidateReason::WatchSetupRace);
        reconcile(&mut index, "new");
        assert_eq!(gaps(&index), Vec::<PathBuf>::new());
        assert_eq!(index.state().freshness, Freshness::Fresh);

        // Removed: nothing is left to observe.
        invalidate(&mut index, "gone", crate::InvalidateReason::WatchRegistrationFailed);
        reconcile(&mut index, "gone");
        assert_eq!(index.state().freshness, Freshness::Stale);
        let removed = apply(&mut index, Op::Remove { path: PathBuf::from("gone") });
        assert_eq!(index.state().freshness, Freshness::Fresh);
        assert!(
            removed.commit.expect("the removal commits").state.iter().any(|transition| matches!(
                transition,
                StateTransition::IndexState { current, .. } if current.freshness == Freshness::Fresh
            )),
            "the removal publishes the freshness it restores"
        );
        reconcile(&mut index, "");
        assert_eq!(gaps(&index), Vec::<PathBuf>::new());
    }

    #[test]
    fn an_unvisited_aborted_scope_does_not_disprove_its_old_issue() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        index.retain_issue(Issue::from_error_under(
            root,
            &crate::Error::io(
                root.join("later/blocked"),
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "old failure"),
            ),
        ));
        let (started, _) = index.begin_reconcile(Path::new("later")).expect("begin later scope");

        index
            .finish_reconcile(
                Path::new("later"),
                started,
                false,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: false },
            )
            .expect("close skipped scope");

        assert_eq!(index.issues().len(), 1);
        assert_eq!(index.issues()[0].path.as_deref(), Some(Path::new("later/blocked")));
    }
    #[test]
    fn older_pass_cannot_publish_errors_after_newer_clean_verification() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        let (older, _) = index.begin_reconcile(Path::new("")).expect("begin older pass");
        let (newer, _) = index.begin_reconcile(Path::new("")).expect("begin newer pass");
        index
            .finish_reconcile(
                Path::new(""),
                newer,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("finish newer pass");
        let stale_error = crate::Error::io(
            root.join("stale"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "older failure"),
        );

        index
            .finish_reconcile(
                Path::new(""),
                older,
                false,
                &[],
                &[PathBuf::from("stale")],
                ReconcileErrors { errors: &[stale_error], terminal: None, disproves_old: true },
            )
            .expect("finish superseded older pass");

        assert_eq!(index.issues(), []);
        assert_eq!(index.state.coverage, Coverage::Complete);
        assert_eq!(index.state.freshness, Freshness::Fresh);
    }

    #[test]
    fn newer_unchanged_verification_refuses_an_older_conditional_fact() {
        let mut index = Index::new("/root");
        index
            .apply(&Observation::new(vec![Op::Upsert {
                path: PathBuf::from("same"),
                kind: EntryKind::File,
                attrs: file_attrs(1, 1),
            }]))
            .expect("fixture");
        let handle = IndexHandle::new(index);
        let baseline = handle.expectation(Path::new("same")).expect("baseline");
        let (older, _) = handle.begin_reconcile(Path::new("")).expect("begin older pass");
        let (newer, _) = handle.begin_reconcile(Path::new("")).expect("begin newer pass");
        handle
            .finish_reconcile(
                Path::new(""),
                newer,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("finish unchanged newer pass");

        let stale = handle
            .apply_reconcile(
                older,
                &Observation::from_ops(vec![ObservationOp::if_state(
                    Op::Remove { path: PathBuf::from("same") },
                    baseline,
                )]),
            )
            .expect("arbitrate older fact");

        assert_eq!(stale.stats.stale, 1);
        assert!(stale.commit.is_none());
        assert!(handle.attrs(Path::new("same")).expect("attrs").is_some());
    }

    #[test]
    fn newer_disjoint_verification_does_not_refuse_an_older_fact() {
        let mut index = Index::new("/root");
        index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a"),
                    kind: EntryKind::File,
                    attrs: file_attrs(1, 1),
                },
                Op::Upsert {
                    path: PathBuf::from("b"),
                    kind: EntryKind::File,
                    attrs: file_attrs(1, 1),
                },
            ]))
            .expect("fixture");
        let handle = IndexHandle::new(index);
        let baseline = handle.expectation(Path::new("a")).expect("baseline");
        let (older, _) = handle.begin_reconcile(Path::new("a")).expect("begin a");
        let (newer, _) = handle.begin_reconcile(Path::new("b")).expect("begin b");
        handle
            .finish_reconcile(
                Path::new("b"),
                newer,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("finish b");

        let applied = handle
            .apply_reconcile(
                older,
                &Observation::from_ops(vec![ObservationOp::if_state(
                    Op::Remove { path: PathBuf::from("a") },
                    baseline,
                )]),
            )
            .expect("apply disjoint a fact");

        assert_eq!(applied.stats.removed, 1);
        assert_eq!(applied.stats.stale, 0);
        assert!(handle.attrs(Path::new("a")).expect("attrs").is_none());
    }
    #[test]
    fn newer_child_verification_preserves_older_sibling_failure() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        index.apply_ok(&Observation::new(
            ["a", "a/old", "b", "b/blocked", "healthy"]
                .map(|path| Op::Upsert {
                    path: PathBuf::from(path),
                    kind: EntryKind::Dir,
                    attrs: Attrs::default(),
                })
                .to_vec(),
        ));
        index.set_initial_scan_freshness(&[]);
        let (older, _) = index.begin_reconcile(Path::new("")).expect("older root");
        let (newer, _) = index.begin_reconcile(Path::new("a")).expect("newer child");
        index
            .finish_reconcile(
                Path::new("a"),
                newer,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("verify a");
        let errors = ["a/old", "b/blocked"].map(|path| {
            crate::Error::io(
                root.join(path),
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "failed read"),
            )
        });
        index
            .finish_reconcile(
                Path::new(""),
                older,
                false,
                &[],
                &[PathBuf::from("a/old"), PathBuf::from("b/blocked")],
                ReconcileErrors { errors: &errors, terminal: None, disproves_old: true },
            )
            .expect("finish older root");
        for path in ["", "a", "a/old", "b", "healthy"] {
            assert_eq!(index.directory_complete(Path::new(path)), Some(true), "{path}");
        }
        assert_eq!(index.directory_complete(Path::new("b/blocked")), Some(false));
        assert_eq!(index.issues().len(), 1);
        assert_eq!(index.issues()[0].path.as_deref(), Some(Path::new("b/blocked")));
        assert_eq!(index.state.coverage, Coverage::Partial(CoverageReason::Inaccessible));
        assert_eq!(index.freshness_at(Path::new("a")), Freshness::Fresh);
        assert_eq!(index.freshness_at(Path::new("b/blocked")), Freshness::Partial);
    }
    #[test]
    fn failure_published_after_a_newer_pass_began_keeps_its_issue_with_its_mark() {
        // A root pass begins, a child pass begins under it, and the root pass fails on
        // that child and closes first. Its `Partial` mark is minted after the child pass
        // began, so the child's clean finish leaves the mark in place; the issue that
        // explains the mark must follow the same rule, or the root reports a partial with
        // no explanation until another root pass runs.
        let root = Path::new("/root");
        let mut index = Index::new(root);
        index.apply_ok(&Observation::new(
            ["x", "x/deep", "healthy"]
                .map(|path| Op::Upsert {
                    path: PathBuf::from(path),
                    kind: EntryKind::Dir,
                    attrs: Attrs::default(),
                })
                .to_vec(),
        ));
        index.set_initial_scan_freshness(&[]);
        let (older_root, _) = index.begin_reconcile(Path::new("")).expect("older root");
        let (newer_child, _) = index.begin_reconcile(Path::new("x")).expect("newer child");
        let error = crate::Error::io(
            root.join("x"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "failed read"),
        );
        index
            .finish_reconcile(
                Path::new(""),
                older_root,
                false,
                &[],
                &[PathBuf::from("x")],
                ReconcileErrors { errors: &[error], terminal: None, disproves_old: true },
            )
            .expect("older root fails on x");
        assert_eq!(index.freshness_at(Path::new("x")), Freshness::Partial);
        assert_eq!(index.issues().len(), 1);

        index
            .finish_reconcile(
                Path::new("x"),
                newer_child,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("newer child verifies clean");

        let explained = !index.issues().is_empty();
        let partial = index.freshness_at(Path::new("x")) == Freshness::Partial;
        assert_eq!(
            partial,
            explained,
            "a surviving partial mark and its issue must be kept or dropped together: \
             partial={partial}, issues={:?}",
            index.issues()
        );
        assert!(partial, "the mark minted after the child pass began is the newer claim");
        assert_eq!(index.issues()[0].path.as_deref(), Some(Path::new("x")));
        assert_eq!(index.state.coverage, Coverage::Partial(CoverageReason::Inaccessible));
        assert_eq!(index.state.freshness, Freshness::Partial);
        let request = crate::query::Request::new(
            crate::query::Basis::held_by(&index),
            crate::query::Query::default(),
            std::time::UNIX_EPOCH,
        );
        let status = crate::query::TreeStatus::of(&index, &request);
        assert!(!status.complete);
        assert_eq!(status.coverage, Coverage::Partial(CoverageReason::Inaccessible));
        assert_eq!(status.errors.len(), 1, "an incomplete status names its cause");
    }
    #[test]
    fn cold_scan_failure_does_not_verify_unknown_descendants_or_unscoped_work() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(
            ["blocked", "blocked/nested", "healthy"]
                .map(|path| Op::Upsert {
                    path: PathBuf::from(path),
                    kind: EntryKind::Dir,
                    attrs: Attrs::default(),
                })
                .to_vec(),
        ));
        let error = crate::Error::io(
            PathBuf::from("/root/blocked"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "failed listing"),
        );
        index.set_initial_scan_freshness(&[error]);
        assert_eq!(index.directory_complete(Path::new("healthy")), Some(true));
        assert_eq!(index.directory_complete(Path::new("")), Some(true));
        assert_eq!(index.freshness_at(Path::new("")), Freshness::Partial);
        for path in ["blocked", "blocked/nested"] {
            assert_eq!(index.directory_complete(Path::new(path)), Some(false), "{path}");
            assert_eq!(index.freshness_at(Path::new(path)), Freshness::Partial, "{path}");
        }
        index.set_initial_scan_freshness(&[crate::Error::Snapshot("unscoped failure".into())]);
        assert_eq!(index.directory_complete(Path::new("healthy")), Some(false));
        assert_eq!(index.freshness_at(Path::new("healthy")), Freshness::Partial);
    }

    #[test]
    fn unscoped_failure_publishes_listing_withdrawal_when_root_state_is_unchanged() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![Op::Upsert {
            path: PathBuf::from("healthy"),
            kind: EntryKind::Dir,
            attrs: Attrs::default(),
        }]));
        index.set_initial_scan_freshness(&[]);
        index.mark_unfresh(Path::new("elsewhere"), Freshness::Partial);
        index.state.freshness = Freshness::Partial;
        index.state.coverage = Coverage::Partial(CoverageReason::Inaccessible);
        let error = crate::Error::Snapshot("unscoped failure".into());
        index.retain_issue(Issue::from_error_under(&index.root_path, &error));
        let progress = index.state.progress;
        let (epoch, _) = index.begin_reconcile(Path::new("")).expect("begin partial root");
        let before = index.state;
        let clock = index.clock;
        let finished = index
            .finish_reconcile(
                Path::new(""),
                epoch,
                false,
                &[],
                &[],
                ReconcileErrors { errors: &[error], terminal: None, disproves_old: true },
            )
            .expect("finish failure");
        assert_eq!(index.state, before, "aggregate root state remains identical");
        assert_eq!(index.state.progress, progress, "discovery progress is cumulative");
        assert_eq!(index.directory_complete(Path::new("healthy")), Some(false));
        let commit = finished.commit.expect("withdrawal must publish even without another effect");
        assert!(index.clock > clock);
        assert_eq!(commit.clock, index.clock);
        assert!(
            commit
                .state
                .iter()
                .all(|effect| matches!(effect, StateTransition::DirectoryIncomplete { .. }))
        );
        assert!(
            commit
                .state
                .contains(&StateTransition::DirectoryIncomplete { path: PathBuf::from("healthy") })
        );
        assert!(
            commit
                .impact
                .ancestor_paths
                .contains(&PortablePath::parse("healthy").expect("portable"))
        );
    }

    #[test]
    fn omitted_failed_entry_withdraws_parent_listing_without_tainting_siblings() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![Op::Upsert {
            path: PathBuf::from("healthy"),
            kind: EntryKind::Dir,
            attrs: Attrs::default(),
        }]));
        let error = crate::Error::io(
            PathBuf::from("/root/missing"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "metadata failed"),
        );
        index.set_initial_scan_freshness(&[error]);
        assert_eq!(index.directory_complete(Path::new("")), Some(false));
        assert_eq!(index.directory_complete(Path::new("healthy")), Some(true));
        index.set_initial_scan_freshness(&[]);
        let (epoch, _) = index.begin_reconcile(Path::new("")).expect("begin root");
        let error = crate::Error::io(
            PathBuf::from("/root/missing"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "metadata failed"),
        );
        index
            .finish_reconcile(
                Path::new(""),
                epoch,
                false,
                &[],
                &[PathBuf::from("missing")],
                ReconcileErrors { errors: &[error], terminal: None, disproves_old: true },
            )
            .expect("partial root");
        assert_eq!(index.directory_complete(Path::new("")), Some(false));
        assert_eq!(index.directory_complete(Path::new("healthy")), Some(true));
    }

    #[test]
    fn complete_older_root_does_not_verify_a_newer_failed_child() {
        let root = Path::new("/root");
        let mut index = Index::new(root);
        let (older, _) = index.begin_reconcile(Path::new("")).expect("older root");
        let (newer, _) = index.begin_reconcile(Path::new("child")).expect("newer child");
        let error = crate::Error::io(
            root.join("child"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "new failure"),
        );
        index
            .finish_reconcile(
                Path::new("child"),
                newer,
                false,
                &[],
                &[PathBuf::from("child")],
                ReconcileErrors { errors: &[error], terminal: None, disproves_old: true },
            )
            .expect("failed child");
        let finish = index
            .finish_reconcile(
                Path::new(""),
                older,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("complete older walk");
        assert_eq!(index.issues().len(), 1);
        assert_eq!(index.freshness_at(Path::new("child")), Freshness::Partial);
        assert_eq!(index.state.coverage, Coverage::Partial(CoverageReason::Inaccessible));
        assert!(!finish.commit.iter().flat_map(|commit| commit.state.iter()).any(|state| {
            matches!(state, StateTransition::Verified { path } if path.as_os_str().is_empty())
        }));
    }

    #[test]
    fn reconciliation_scope_budget_preserves_issues_and_newer_facts() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![Op::Upsert {
            path: PathBuf::from("kept"),
            kind: EntryKind::File,
            attrs: file_attrs(1, 1),
        }]));
        index.retain_issue(Issue::provider_failure(
            Some(Path::new("unvisited")),
            "earlier failure".into(),
        ));
        let (older, _) = index.begin_reconcile(Path::new("")).expect("older pass");
        let budget = index.active_reconciles[&older].scope_budget;
        assert_eq!(budget, 2, "root and kept file define the evidence budget");
        for number in 0..100 {
            let path = PathBuf::from(format!("missing-{number}"));
            let (newer, _) = index.begin_reconcile(&path).expect("newer pass");
            index
                .finish_reconcile(
                    &path,
                    newer,
                    true,
                    &[],
                    &[],
                    ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
                )
                .expect("newer verification");
            if let ReconcileEvidence::Scopes(scopes) = &index.active_reconciles[&older].evidence {
                assert!(scopes.len() <= budget);
            }
        }
        assert!(matches!(index.active_reconciles[&older].evidence, ReconcileEvidence::Retry));
        index.apply_ok(&Observation::new(vec![Op::Upsert {
            path: PathBuf::from("kept"),
            kind: EntryKind::File,
            attrs: file_attrs(9, 2),
        }]));
        let finished = index
            .finish_reconcile(
                Path::new(""),
                older,
                true,
                &[],
                &[],
                ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
            )
            .expect("close interrupted pass");
        assert!(finished.retry);
        assert!(finished.commit.is_some());
        assert_eq!(index.total_scalars().bytes, 9);
        assert!(
            index
                .issues()
                .iter()
                .any(|issue| issue.path.as_deref() == Some(Path::new("unvisited")))
        );
        assert_eq!(index.state.coverage, Coverage::Partial(CoverageReason::Inaccessible));
        assert!(index.active_reconciles.is_empty(), "closed passes retain no shadow history");
    }

    // A whole-tree total no u64 can hold is refused before any mutation (fdu-sqyk).

    fn sized(size: u64) -> Attrs {
        Attrs { size, allocated: size, mtime_ns: 1, ctime_ns: 1, inode: size ^ 7, dev: 1 }
    }

    fn assert_unrepresentable(error: &crate::Error, path: &str, counter: &str) {
        match error {
            crate::Error::UnrepresentableTotal { path: at, counter: which } => {
                assert_eq!(at, Path::new(path));
                assert_eq!(*which, counter);
            }
            other => panic!("expected an unrepresentable-total refusal, got {other:?}"),
        }
    }

    /// Everything a refused batch must leave alone.
    fn observable_state(index: &Index) -> (u64, Clock, RollUp, Vec<PathBuf>, usize) {
        let mut paths: Vec<PathBuf> = Vec::new();
        let mut pending = vec![EntryId::ROOT];
        while let Some(id) = pending.pop() {
            paths.push(index.path_of(id).expect("live entry"));
            if index.entry(id).kind.is_dir() {
                pending.extend(index.child_ids(id));
            }
        }
        paths.sort();
        (index.len(), index.clock(), index.total(), paths, index.journal.len())
    }

    #[test]
    fn a_batch_whose_byte_total_would_exceed_u64_is_refused_before_any_mutation() {
        let mut index = Index::new("/root");
        let before = observable_state(&index);
        let error = index
            .apply(&Observation::new(vec![
                upsert("a", EntryKind::File, sized(u64::MAX)),
                upsert("b", EntryKind::File, sized(1)),
            ]))
            .expect_err("two files summing past u64::MAX cannot be represented");
        assert_unrepresentable(&error, "b", "bytes");
        assert_eq!(observable_state(&index), before, "a refused batch changes nothing");

        // The first file alone fits exactly; the next byte does not, and the directory that
        // would fit on its own is refused with it, because the batch is one commit.
        index.apply_ok(&Observation::new(vec![upsert("a", EntryKind::File, sized(u64::MAX))]));
        let before = observable_state(&index);
        assert_eq!(before.2.bytes, u64::MAX);
        let error = index
            .apply(&Observation::new(vec![
                upsert("dir", EntryKind::Dir, Attrs::default()),
                upsert("dir/b", EntryKind::File, sized(1)),
            ]))
            .expect_err("one more byte is unrepresentable");
        assert_unrepresentable(&error, "dir/b", "bytes");
        assert_eq!(observable_state(&index), before);
        assert!(index.lookup(Path::new("dir")).is_none(), "the batch is fault-atomic");

        // Allocated bytes are checked as their own total.
        let error = index
            .apply(&Observation::new(vec![upsert(
                "c",
                EntryKind::File,
                Attrs { size: 0, allocated: 1, ..sized(0) },
            )]))
            .expect_err("allocated bytes overflow on their own");
        assert_unrepresentable(&error, "c", "allocated bytes");
        assert_eq!(observable_state(&index), before);
    }

    #[test]
    fn exact_fit_replacement_removal_and_kind_change_batches_are_accepted() {
        // Replacing the largest file and adding another lands exactly on u64::MAX.
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert("a", EntryKind::File, sized(u64::MAX))]));
        index.apply_ok(&Observation::new(vec![
            upsert("a", EntryKind::File, sized(1)),
            upsert("b", EntryKind::File, sized(u64::MAX - 1)),
        ]));
        assert_eq!(index.total().bytes, u64::MAX);
        assert_eq!(index.total().files, 2);

        // A removal first makes room for an insertion in the same batch; the batch is
        // applied in order, so the reverse order is refused: the index would have to hold
        // u64::MAX + 5 between the two operations.
        let before = observable_state(&index);
        let error = index
            .apply(&Observation::new(vec![
                upsert("c", EntryKind::File, sized(5)),
                Op::Remove { path: PathBuf::from("b") },
            ]))
            .expect_err("an insertion before the removal that makes room for it");
        assert_unrepresentable(&error, "c", "bytes");
        assert_eq!(observable_state(&index), before);
        index.apply_ok(&Observation::new(vec![
            Op::Remove { path: PathBuf::from("b") },
            upsert("c", EntryKind::File, sized(u64::MAX - 1)),
        ]));
        assert_eq!(index.total().bytes, u64::MAX);

        // A kind change drops the subtree it replaces, and that room counts.
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("d", EntryKind::Dir, Attrs::default()),
            upsert("d/f", EntryKind::File, sized(u64::MAX)),
        ]));
        index.apply_ok(&Observation::new(vec![
            upsert("d", EntryKind::File, sized(5)),
            upsert("e", EntryKind::File, sized(u64::MAX - 5)),
        ]));
        assert_eq!(index.total().bytes, u64::MAX);
        assert_eq!((index.total().files, index.total().dirs), (2, 0));

        // A later operation on the same path supersedes an earlier one in the batch.
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("x", EntryKind::File, sized(u64::MAX)),
            upsert("x", EntryKind::File, sized(1)),
            upsert("y", EntryKind::File, sized(u64::MAX - 1)),
        ]));
        assert_eq!(index.total().bytes, u64::MAX);

        // Removing a subtree that an earlier operation in the batch grew.
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("d", EntryKind::Dir, Attrs::default()),
            upsert("d/f", EntryKind::File, sized(u64::MAX - 10)),
        ]));
        index.apply_ok(&Observation::new(vec![
            upsert("d/g", EntryKind::File, sized(10)),
            Op::Remove { path: PathBuf::from("d") },
            upsert("z", EntryKind::File, sized(u64::MAX)),
        ]));
        assert_eq!(index.total().bytes, u64::MAX);
        assert_eq!((index.total().files, index.total().dirs), (1, 0));
    }

    #[test]
    fn a_stale_conditional_upsert_does_not_count_toward_the_projected_total() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![upsert("a", EntryKind::File, sized(5))]));
        let stale = index.expectation(Path::new("b"));
        index.apply_ok(&Observation::new(vec![upsert("b", EntryKind::File, sized(1))]));
        let outcome = index.apply_ok(&Observation::from_ops(vec![
            ObservationOp::if_state(upsert("b", EntryKind::File, sized(u64::MAX)), stale),
            ObservationOp::unconditional(upsert("c", EntryKind::File, sized(u64::MAX - 6))),
        ]));
        assert_eq!(outcome.stats.stale, 1);
        assert_eq!(index.total().bytes, u64::MAX);
    }

    #[test]
    fn the_baseline_and_scanner_lanes_refuse_unrepresentable_totals() {
        let mut index = Index::new("/root");
        let before = observable_state(&index);
        let error = index
            .apply_baseline(&Observation::new(vec![
                upsert("a", EntryKind::File, sized(u64::MAX)),
                upsert("b", EntryKind::File, sized(1)),
            ]))
            .expect_err("the baseline lane refuses too");
        assert_unrepresentable(&error, "b", "bytes");
        assert_eq!(observable_state(&index), before);

        let error = index
            .apply_scanner_baseline(crate::scan::ScannerBatch::from_ops(vec![
                upsert("dir", EntryKind::Dir, Attrs::default()),
                upsert("dir/a", EntryKind::File, sized(u64::MAX)),
                upsert("dir/b", EntryKind::File, sized(1)),
            ]))
            .expect_err("the scanner lane refuses too");
        assert_unrepresentable(&error, "dir/b", "bytes");
        assert_eq!(observable_state(&index), before);

        // The scanner lane's exact projection accepts what fits.
        index
            .apply_scanner_baseline(crate::scan::ScannerBatch::from_ops(vec![
                upsert("dir", EntryKind::Dir, Attrs::default()),
                upsert("dir/a", EntryKind::File, sized(u64::MAX - 1)),
                upsert("dir/b", EntryKind::File, sized(1)),
            ]))
            .expect("an exact fit");
        assert_eq!(index.total().bytes, u64::MAX);
    }

    // Analysis candidates are handed out in bounded batches over one resumable walk
    // (fdu-xjfk), in the order a whole walk gives them.

    fn tree_for_analysis() -> Index {
        let mut index = Index::new("/root");
        let mut ops = vec![upsert("z.txt", EntryKind::File, file_attrs(3, 1))];
        for directory in ["a", "b", "c"] {
            ops.push(upsert(directory, EntryKind::Dir, Attrs::default()));
            ops.push(upsert(&format!("{directory}/deep"), EntryKind::Dir, Attrs::default()));
            for file in 0..4 {
                ops.push(upsert(
                    &format!("{directory}/f{file}.rs"),
                    EntryKind::File,
                    file_attrs(10 + file, 1),
                ));
            }
            ops.push(upsert(&format!("{directory}/deep/d.md"), EntryKind::File, file_attrs(7, 2)));
            ops.push(upsert(&format!("{directory}/link"), EntryKind::Symlink, Attrs::default()));
        }
        index.apply_ok(&Observation::new(ops));
        index
    }

    #[test]
    fn analysis_candidates_come_in_bounded_batches_in_walk_order() {
        let index = tree_for_analysis();
        let request = crate::content::AnalysisRequest {
            profile: AnalysisSet::NONE.with_lines(),
            ..crate::content::AnalysisRequest::default()
        };
        let whole: Vec<PathBuf> = index
            .pending_analysis_candidates(request)
            .into_iter()
            .map(|candidate| candidate.relative_path)
            .collect();
        assert_eq!(whole.len(), 16, "one root file and five files under each directory");
        assert_eq!(index.count_pending_analysis_candidates(request), 16);

        for limit in [1, 3, 5, 16, 17, usize::MAX] {
            let mut walk = AnalysisWalk::start();
            let mut collected = Vec::new();
            let mut batch_count = 0;
            loop {
                let batch = index.next_analysis_candidates(request, &mut walk, limit);
                if batch.is_empty() {
                    break;
                }
                assert!(batch.len() <= limit, "a batch is bounded by its limit");
                batch_count += 1;
                collected.extend(batch.into_iter().map(|candidate| candidate.relative_path));
            }
            assert_eq!(
                collected, whole,
                "batches of {limit} walk the same files in the same order"
            );
            assert_eq!(batch_count, whole.len().div_ceil(limit.min(whole.len())));
            assert!(
                index.next_analysis_candidates(request, &mut walk, limit).is_empty(),
                "a finished walk stays finished"
            );
        }
    }

    /// A directory of more than two batches is walked once, in order: each batch resumes
    /// the listing where the last one stopped rather than stepping over what it already
    /// walked (R164-6), whether the directory keeps its children sorted, as a cold scan
    /// builds it, or in a map, as an applied batch leaves it.
    #[test]
    fn a_long_listing_is_resumed_where_the_last_batch_stopped() {
        let names: Vec<String> = (0..11).map(|file| format!("f{file:02}.rs")).collect();
        let request = crate::content::AnalysisRequest {
            profile: AnalysisSet::NONE.with_lines(),
            ..crate::content::AnalysisRequest::default()
        };
        let sorted = {
            let mut builder = DetachedIndexBuilder::new(
                "/root",
                ScanScope::default(),
                crate::classify::TypeRegistry::compiled_shared(),
            );
            let mut listing = crate::scan::DetachedDirectory {
                path: PathBuf::new(),
                children: (0_u32..)
                    .zip(&names)
                    .map(|(position, name)| crate::scan::DetachedChild {
                        name: OsString::from(name),
                        kind: EntryKind::File,
                        attrs: file_attrs(10, 1),
                        position,
                    })
                    .collect(),
                control: None,
            };
            builder.push_directory(&mut listing).expect("listing");
            builder.finish()
        };
        let mut mapped = Index::new("/root");
        mapped.apply_ok(&Observation::new(
            names.iter().map(|name| upsert(name, EntryKind::File, file_attrs(10, 1))).collect(),
        ));
        for (storage, index) in [("sorted", &sorted), ("mapped", &mapped)] {
            ANALYSIS_CHILD_STEPS.with(|steps| steps.set(0));
            let mut walk = AnalysisWalk::start();
            let mut walked = Vec::new();
            let mut batches = 0;
            loop {
                let batch = index.next_analysis_candidates(request, &mut walk, 3);
                if batch.is_empty() {
                    break;
                }
                batches += 1;
                walked.extend(batch.into_iter().map(|candidate| candidate.relative_path));
            }
            assert_eq!(batches, 4, "{storage}: eleven files in batches of three");
            assert_eq!(
                walked,
                names.iter().map(PathBuf::from).collect::<Vec<_>>(),
                "{storage}: every file once, in listing order"
            );
            assert_eq!(
                ANALYSIS_CHILD_STEPS.with(std::cell::Cell::get),
                11,
                "{storage}: each child is stepped over once across all four batches"
            );
        }
    }

    #[test]
    fn batches_skip_what_the_content_tier_already_holds() {
        let root = tempfile::tempdir().expect("root");
        for name in ["one.rs", "two.rs", "three.rs"] {
            std::fs::write(root.path().join(name), b"fn main() {}\n").expect("file");
        }
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        let request =
            crate::content::AnalysisRequest { profile: AnalysisSet::NONE.with_lines(), workers: 1 };
        assert_eq!(index.count_pending_analysis_candidates(request), 3);
        crate::content::analyze_index(&mut index, request);
        assert_eq!(index.count_pending_analysis_candidates(request), 0);
        assert!(index.next_analysis_candidates(request, &mut AnalysisWalk::start(), 2).is_empty());

        std::fs::write(root.path().join("two.rs"), b"fn main() { changed(); }\n").expect("grow");
        let (rescanned, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default())
                .expect("rescan");
        index
            .apply(&Observation::new(vec![upsert(
                "two.rs",
                EntryKind::File,
                *rescanned.attrs(Path::new("two.rs")).expect("attrs"),
            )]))
            .expect("apply");
        assert_eq!(index.count_pending_analysis_candidates(request), 1);
        let batch = index.next_analysis_candidates(request, &mut AnalysisWalk::start(), 2);
        assert_eq!(
            batch.iter().map(|candidate| candidate.relative_path.clone()).collect::<Vec<_>>(),
            [PathBuf::from("two.rs")]
        );
    }

    #[test]
    fn add_file_direct_matches_file_contribution_merge_across_edge_cases() {
        let cases = [
            (
                Attrs {
                    size: 10,
                    allocated: 4096,
                    mtime_ns: i64::MIN,
                    ctime_ns: 0,
                    inode: 1,
                    dev: 1,
                },
                true,
            ),
            (
                Attrs {
                    size: 20,
                    allocated: 4096,
                    mtime_ns: -500,
                    ctime_ns: -200,
                    inode: 2,
                    dev: 1,
                },
                false,
            ),
            (
                Attrs { size: 30, allocated: 8192, mtime_ns: 100, ctime_ns: 0, inode: 3, dev: 1 },
                false,
            ),
            (
                Attrs { size: 40, allocated: 4096, mtime_ns: 50, ctime_ns: 500, inode: 4, dev: 1 },
                true,
            ),
        ];
        let mut direct = InternedPartitionRollUp::default();
        let mut via_merge = InternedPartitionRollUp::default();
        // Start with a directory already counted so `dirs > 0, files == 0` is exercised.
        direct.all.dirs = 1;
        via_merge.all.dirs = 1;

        for (attrs, ignored) in cases {
            direct.add_file_direct(&attrs, ignored);
            via_merge.merge(&Index::file_contribution(&attrs, None, ignored));
            assert_eq!(direct, via_merge);
            assert_eq!(direct.all.files, via_merge.all.files);
            assert_eq!(direct.all.dirs, via_merge.all.dirs);
            assert_eq!(direct.all.bytes, via_merge.all.bytes);
            assert_eq!(direct.all.allocated, via_merge.all.allocated);
            assert_eq!(direct.all.newest_mtime_ns, via_merge.all.newest_mtime_ns);
            assert_eq!(direct.all.newest_changed_ns, via_merge.all.newest_changed_ns);
            assert_eq!(direct.unignored_ref().files, via_merge.unignored_ref().files);
            assert_eq!(direct.unignored_ref().bytes, via_merge.unignored_ref().bytes);
            assert_eq!(
                direct.unignored_ref().newest_mtime_ns,
                via_merge.unignored_ref().newest_mtime_ns
            );
            assert_eq!(
                direct.unignored_ref().newest_changed_ns,
                via_merge.unignored_ref().newest_changed_ns
            );
            assert_eq!(direct.newest_activity, via_merge.newest_activity);
        }
    }

    #[test]
    fn ext_tally_map_matches_btreemap_across_small_and_large_merges_and_unmerges() {
        let mut vec_a = ExtTallyMap::default();
        let mut map_a: BTreeMap<ExtId, ExtTally> = BTreeMap::new();
        for (ext, size, alloc) in [
            (7, 10, 512),
            (2, 20, 512),
            (7, 30, 1024),
            (0, 5, 512),
            (15, 100, 4096),
            (4, 1, 512),
            (9, 2, 512),
        ] {
            vec_a.add_one(ext, size, alloc);
            let slot = map_a.entry(ext).or_default();
            slot.files += 1;
            slot.bytes += size;
            slot.allocated += alloc;
        }
        let to_btree =
            |m: &ExtTallyMap| -> BTreeMap<ExtId, ExtTally> { m.iter().copied().collect() };
        assert_eq!(to_btree(&vec_a), map_a);

        // Large two-pointer merge (> 4 entries).
        let mut vec_b = ExtTallyMap::default();
        let mut map_b: BTreeMap<ExtId, ExtTally> = BTreeMap::new();
        for ext in [1, 2, 5, 7, 11, 15, 20] {
            vec_b.add_one(ext, 13, 512);
            let slot = map_b.entry(ext).or_default();
            slot.files += 1;
            slot.bytes += 13;
            slot.allocated += 512;
        }
        vec_a.merge(&vec_b);
        for (&ext, &tally) in &map_b {
            let slot = map_a.entry(ext).or_default();
            slot.files += tally.files;
            slot.bytes += tally.bytes;
            slot.allocated += tally.allocated;
        }
        assert_eq!(to_btree(&vec_a), map_a);

        // Large two-pointer unmerge returning exact pre-merge state, dropping zeroed keys.
        vec_a.unmerge(&vec_b);
        for (&ext, &tally) in &map_b {
            if let Some(slot) = map_a.get_mut(&ext) {
                slot.files = slot.files.saturating_sub(tally.files);
                slot.bytes = slot.bytes.saturating_sub(tally.bytes);
                slot.allocated = slot.allocated.saturating_sub(tally.allocated);
                if slot.files == 0 && slot.bytes == 0 && slot.allocated == 0 {
                    map_a.remove(&ext);
                }
            }
        }
        assert_eq!(to_btree(&vec_a), map_a);
        assert!(vec_a.iter().map(|&(k, _)| k).is_sorted());

        // Small unmerge (<= 4 entries) emptying every remaining key.
        let snapshot_a = vec_a.clone();
        for &(ext, tally) in snapshot_a.iter() {
            vec_a.sub_tally(ext, tally);
        }
        assert!(vec_a.is_empty());
    }

    #[test]
    fn lazy_unignored_rollup_stays_none_when_clean_diverges_on_ignore_and_collapses_on_rebuild() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("clean", EntryKind::Dir, Attrs::default()),
            upsert("clean/a.rs", EntryKind::File, file_attrs(10, 1)),
            upsert("mixed", EntryKind::Dir, Attrs::default()),
            upsert("mixed/keep.rs", EntryKind::File, file_attrs(20, 2)),
            upsert("mixed/skip.log", EntryKind::File, file_attrs(30, 3)),
        ]));
        let clean = index.lookup(Path::new("clean")).expect("clean");
        let mixed = index.lookup(Path::new("mixed")).expect("mixed");
        assert!(index.entry(EntryId::ROOT).rollup().unignored.is_none());
        assert!(index.entry(clean).rollup().unignored.is_none());
        assert!(index.entry(mixed).rollup().unignored.is_none());

        // Install a `.gitignore` rule ignoring `*.log`: `mixed` and root diverge, `clean` stays None.
        let mut controls = crate::control::ControlTable::default();
        controls.upsert(Path::new(".gitignore"), b"*.log\n".to_vec()).expect("valid gitignore");
        index.install_controls(controls).expect("install controls");
        assert!(index.entry(clean).rollup().unignored.is_none(), "clean dir stays None");
        assert!(index.entry(mixed).rollup().unignored.is_some(), "mixed dir diverges");
        assert!(index.entry(EntryId::ROOT).rollup().unignored.is_some(), "root diverges");
        assert_eq!(index.partition_total().expect("observed").all.files, 3);
        assert_eq!(index.partition_total().expect("observed").unignored.files, 2);

        // Removing the ignore rule collapses every directory back to `unignored: None`.
        index.install_controls(crate::control::ControlTable::default()).expect("clear controls");
        assert!(index.entry(EntryId::ROOT).rollup().unignored.is_none());
        assert!(index.entry(clean).rollup().unignored.is_none());
        assert!(index.entry(mixed).rollup().unignored.is_none());
        assert_eq!(index.partition_total().expect("observed").unignored.files, 3);
    }

    #[test]
    fn bulk_snapshot_load_handles_sorted_out_of_order_and_duplicate_names() {
        let mut index = Index::new("/root");
        index.prepare_for_snapshot_load(5).expect("reserve");
        let dir = index
            .insert_loaded_child_bulk(
                EntryId::ROOT,
                OsString::from("dir"),
                EntryKind::Dir,
                file_attrs(0, 1),
            )
            .expect("dir");
        let a = index
            .insert_loaded_child_bulk(
                dir,
                OsString::from("a.rs"),
                EntryKind::File,
                file_attrs(10, 2),
            )
            .expect("a.rs");
        let c = index
            .insert_loaded_child_bulk(
                dir,
                OsString::from("c.rs"),
                EntryKind::File,
                file_attrs(30, 4),
            )
            .expect("c.rs");
        assert!(index.entry(dir).directory().children.is_sorted(), "sorted input stays compact");
        // Duplicate fails closed on sorted storage.
        assert!(
            index
                .insert_loaded_child_bulk(
                    dir,
                    OsString::from("c.rs"),
                    EntryKind::File,
                    file_attrs(1, 1)
                )
                .is_none()
        );
        // Out-of-order child promotes to mutable cleanly, still rejecting duplicates.
        let b = index
            .insert_loaded_child_bulk(
                dir,
                OsString::from("b.rs"),
                EntryKind::File,
                file_attrs(20, 3),
            )
            .expect("b.rs");
        assert!(index.entry(dir).directory().children.is_mutable());
        assert!(
            index
                .insert_loaded_child_bulk(
                    dir,
                    OsString::from("a.rs"),
                    EntryKind::File,
                    file_attrs(1, 1)
                )
                .is_none()
        );
        index.finish_snapshot_load();
        assert_eq!(index.total().files, 3);
        assert_eq!(index.total().bytes, 60);
        assert_eq!(index.total().dirs, 1);
        assert_eq!(index.lookup(Path::new("dir/a.rs")), Some(a));
        assert_eq!(index.lookup(Path::new("dir/b.rs")), Some(b));
        assert_eq!(index.lookup(Path::new("dir/c.rs")), Some(c));
    }

    /// A detached walk returns its arena fitted, not left up to half empty by the doubling
    /// that grew it. 150 files make 151 entries, which doubling leaves in 256 slots.
    #[test]
    fn a_detached_walk_returns_a_fitted_arena() {
        let root = tempfile::tempdir().expect("root");
        for sequence in 0..150 {
            std::fs::write(root.path().join(format!("file-{sequence:03}.txt")), b"x")
                .expect("file");
        }
        let (index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        assert_eq!(index.len(), 151);
        assert!(index.arena_is_fitted(), "capacity {} for {}", index.arena.capacity(), index.len());
    }

    /// Detached indexes use `Arena::Owned` (zero overhead) while opened roots use
    /// `Arena::Shared` (chunked copy-on-write storage) (`fdu-p7q1`, `A4`).
    #[test]
    fn detached_uses_owned_arena_and_opened_uses_shared_chunked_arena() {
        let detached = Index::new("/root");
        assert!(!detached.uses_shared_arena(), "detached indexes must use Owned Vec storage");
        assert!(detached.arena.coordinator().is_none());

        let opened = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        assert!(opened.uses_shared_arena(), "opened roots must use Shared chunked arena");
        let coordinator = opened.arena.coordinator().expect("opened root has pin coordinator");
        assert_eq!(coordinator.policy(), PinPolicy::default());
        assert!(opened.arena_is_fitted());
    }

    /// Unpinned mutations perform zero copies; overlapping pins stay completely isolated
    /// across slot mutations, control-table edits, and new extensions, charging transitive
    /// bytes on fork and releasing every byte back to zero when pins drop (`fdu-p7q1`, `A4`).
    #[test]
    fn zero_copy_unpinned_mutation_and_cow_isolation_across_overlapping_pins() {
        let mut index = Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        let coordinator = Arc::clone(index.arena.coordinator().expect("coordinator"));

        // 1. Mutate 620 entries (20 dirs + 600 files, spanning > 2 chunks) with no pins held -> ZERO copies!
        let mut ops = Vec::with_capacity(620);
        for d in 0..20_u64 {
            ops.push(Op::Upsert {
                path: format!("d{d:02}").into(),
                kind: EntryKind::Dir,
                attrs: file_attrs(0, 1),
            });
        }
        for i in 0..600_u64 {
            let dir = format!("d{:02}", i / 30);
            let long_name = format!("{dir}/entry_{i:04}_{}.rs", "x".repeat(48));
            ops.push(Op::Upsert {
                path: long_name.into(),
                kind: EntryKind::File,
                attrs: file_attrs(100 + i, 1),
            });
        }
        index.apply_ok(&Observation::new(ops));
        assert_eq!(coordinator.stats().cow_forks, 0, "unpinned mutations must be zero-copy");
        assert_eq!(coordinator.stats().retained_cow_bytes, 0);

        // 2. Pin V1 and build a reference report over live V1 before mutating.
        let pin1 = index.pin();
        assert_eq!(pin1.clock(), index.clock());
        let query = crate::query::Query {
            views: vec![
                crate::query::ViewSpec::Summary,
                crate::query::ViewSpec::Tree,
                crate::query::ViewSpec::Extensions,
                crate::query::ViewSpec::Files,
            ],
            ..crate::query::Query::default()
        };
        let req = crate::query::Request::new(
            crate::query::Basis::held_by(&index),
            query,
            std::time::UNIX_EPOCH,
        );
        let live_v1 = crate::query::report(&index, &req, std::time::UNIX_EPOCH, None)
            .expect("live v1 report");

        // 3. Mutate V1 -> V2: add a .gitignore control, a new extension, and edit existing files.
        index.apply_ok(&Observation::new(vec![
            Op::ControlUpsert { path: ".gitignore".into(), source: b"*.ignored\n".to_vec() },
            Op::Upsert {
                path: "d00/new_v2.ignored".into(),
                kind: EntryKind::File,
                attrs: file_attrs(999, 2),
            },
            Op::Upsert {
                path: "d01/extra_v2.customext".into(),
                kind: EntryKind::File,
                attrs: file_attrs(777, 3),
            },
        ]));
        let after_v2 = coordinator.stats();
        assert!(after_v2.cow_forks > 0, "mutating shared chunks/controls/interner must CoW fork");
        assert!(
            after_v2.retained_cow_bytes >= CHUNK_SIZE * std::mem::size_of::<Slot>(),
            "transitive bytes must charge forked chunks, names, dirs, controls, and interner: {after_v2:?}"
        );

        // Pin V2 while V1 is still pinned (overlapping pins!).
        let pin2 = index.pin();
        assert!(pin2.clock() > pin1.clock());
        let live_v2 = crate::query::report(&index, &req, std::time::UNIX_EPOCH, None)
            .expect("live v2 report");

        // Mutate V2 -> V3: delete a whole directory and add another file.
        index.apply_ok(&Observation::new(vec![
            Op::Remove { path: "d00".into() },
            Op::Upsert {
                path: "v3_only.txt".into(),
                kind: EntryKind::File,
                attrs: file_attrs(55, 4),
            },
        ]));
        let peak_during_v3 = coordinator.stats().retained_cow_bytes;
        assert!(peak_during_v3 >= after_v2.retained_cow_bytes);

        // Verify pin1 == live_v1 AND pin2 == live_v2 bit-for-bit after V3 mutations!
        let (pinned_v1, _) = crate::query::report_in_shaped_view(
            pin1.view(),
            &req,
            None,
            std::time::UNIX_EPOCH,
            crate::query::NameIdentity::Native,
            None,
            u64::MAX,
        )
        .expect("pinned v1")
        .expect("within allowance");
        let (pinned_v2, _) = crate::query::report_in_shaped_view(
            pin2.view(),
            &req,
            None,
            std::time::UNIX_EPOCH,
            crate::query::NameIdentity::Native,
            None,
            u64::MAX,
        )
        .expect("pinned v2")
        .expect("within allowance");
        let render = |report: &crate::query::Report| {
            crate::report_format::render(report, crate::report_format::Format::Json, false)
                .expect("render json")
        };
        assert_eq!(
            render(&pinned_v1),
            render(&live_v1),
            "pin1 must equal live V1 after V2 and V3 commits"
        );
        assert_eq!(
            render(&pinned_v2),
            render(&live_v2),
            "pin2 must equal live V2 after V3 commits"
        );
        assert_ne!(render(&pinned_v1), render(&pinned_v2));

        // Drop pin1: V1-only historical allocations release immediately.
        drop(pin1);
        let after_drop1 = coordinator.stats();
        assert!(after_drop1.retained_cow_bytes < peak_during_v3);

        // Drop pin2: EVERY historical byte returns to zero!
        drop(pin2);
        let after_drop2 = coordinator.stats();
        assert_eq!(after_drop2.retained_cow_bytes, 0, "all historical bytes must release");
        assert_eq!(after_drop2.active_pins, 0);
        assert!(after_drop2.peak_retained_cow_bytes >= peak_during_v3);
    }

    /// Tight copy budget makes writers wait off-lock (never blocking concurrent reads or
    /// pin drops), enforces `max_concurrent_pins`, and wakes cleanly on cancellation (`A4`).
    #[test]
    fn copy_budget_wait_for_pins_fallback_and_cancellation() {
        let tight = PinPolicy { max_concurrent_pins: 2, copy_budget_bytes: 1_024 };
        let index = Index::new_opened_with_scope_types_journal_and_pin_policy(
            "/root",
            ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            DEFAULT_JOURNAL_CAPACITY_BYTES,
            tight,
        );
        let handle = IndexHandle::new(index);
        handle
            .apply(&Observation::new(vec![Op::Upsert {
                path: "seed.txt".into(),
                kind: EntryKind::File,
                attrs: file_attrs(10, 1),
            }]))
            .expect("seed");

        // 1. Hold one pin with tight budget -> writer waits off-lock without blocking reads!
        let lease1 = handle.acquire_pin().expect("lease1");
        let pin1 = handle.read_with(|idx| idx.pin_with_lease(lease1)).expect("pin1");
        assert_eq!(handle.pin_stats().expect("stats").active_pins, 1);

        let writer_handle = handle.clone();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let writer = std::thread::spawn(move || {
            let outcome = writer_handle.apply(&Observation::new(vec![Op::Upsert {
                path: "after_pin.txt".into(),
                kind: EntryKind::File,
                attrs: file_attrs(20, 2),
            }]));
            let _ = done_tx.send(outcome);
        });

        // Wait until the writer enters the budget wait.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while handle.pin_stats().expect("stats").budget_waits == 0 {
            assert!(std::time::Instant::now() < deadline, "writer did not hit budget wait");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        // Crucial A4 invariant: while writer waits on copy budget, point lookups MUST NOT block!
        let seen = handle.read_with(|idx| idx.kind(Path::new("seed.txt"))).expect("read_with");
        assert_eq!(seen, Some(EntryKind::File));
        assert!(done_rx.try_recv().is_err(), "writer must still be waiting while pin1 is held");

        // Drop pin1 -> writer wakes up, runs under exclusive permit with ZERO CoW copies!
        drop(pin1);
        let outcome = done_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("writer woke after pin1 drop")
            .expect("writer applied");
        assert_eq!(outcome.inserted, 1);
        writer.join().expect("writer join");
        let stats = handle.pin_stats().expect("stats");
        assert_eq!(stats.cow_forks, 0, "exclusive drain commits in-place with zero copies");
        assert_eq!(stats.active_pins, 0);
        assert_eq!(stats.retained_cow_bytes, 0);

        // 2. Enforce max_concurrent_pins = 2 and verify cancellation wakes blocked readers!
        let l1 = handle.acquire_pin().expect("l1");
        let l2 = handle.acquire_pin().expect("l2");
        let reader_handle = handle.clone();
        let (pin_tx, pin_rx) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let _ = pin_tx.send(reader_handle.acquire_pin());
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while handle.pin_stats().expect("stats").pin_waits == 0 {
            assert!(std::time::Instant::now() < deadline, "3rd pin did not wait on cap");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        handle.cancel_pin_waits();
        let cancelled = pin_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("blocked pin woke on cancel");
        assert!(matches!(cancelled, Err(PinCancelled)));
        reader.join().expect("reader join");
        drop(l1);
        drop(l2);
        assert_eq!(handle.pin_stats().expect("stats").active_pins, 0);
    }

    /// `Impact::merge` collapses later parent tombstones before checking `MAX_REMOVED_SUBTREES` (`A4`),
    /// and `derive_impact` collapses child-before-parent removals before inserting strict
    /// ancestors or checking `MAX_ANCESTOR_PATHS` (`A4`, `B7`).
    #[test]
    fn impact_merge_and_derive_collapse_later_parent_tombstones_before_overflow() {
        let mut first = Impact {
            domains: vec![ImpactDomain::Topology],
            removed_subtrees: (0..200)
                .map(|i| PortablePath::parse(&format!("z/f{i:03}")).expect("path"))
                .collect(),
            ..Impact::default()
        };

        let second = Impact {
            domains: vec![ImpactDomain::Topology],
            removed_subtrees: (0..60)
                .map(|i| PortablePath::parse(&format!("a/f{i:03}")).expect("path"))
                .chain(std::iter::once(PortablePath::parse("z").expect("z")))
                .collect(),
            ..Impact::default()
        };

        first.merge(&second);
        assert!(!first.all_dirty, "collapsing `z/*` into `z` keeps removed_subtrees at 61 <= 256");
        assert_eq!(first.removed_subtrees.len(), 61);
        assert!(first.removed_subtrees.contains(&PortablePath::parse("z").expect("z")));

        // Single-batch child-before-parent removal (`B7`): 256 nested children + parent `z`
        // must collapse to `removed_subtrees = ["z"], ancestor_paths = [""]` without
        // overflowing `ancestor_paths`.
        let mut index = Index::new("/root");
        let mut setup = vec![Op::Upsert {
            path: PathBuf::from("z"),
            kind: EntryKind::Dir,
            attrs: Attrs::default(),
        }];
        for i in 0..256 {
            setup.push(Op::Upsert {
                path: PathBuf::from(format!("z/d{i:03}")),
                kind: EntryKind::Dir,
                attrs: Attrs::default(),
            });
            setup.push(Op::Upsert {
                path: PathBuf::from(format!("z/d{i:03}/f.txt")),
                kind: EntryKind::File,
                attrs: file_attrs(1, 1),
            });
        }
        index.apply_ok(&Observation::new(setup));

        let mut removals: Vec<Op> = (0..256)
            .map(|i| Op::Remove { path: PathBuf::from(format!("z/d{i:03}/f.txt")) })
            .collect();
        removals.push(Op::Remove { path: PathBuf::from("z") });
        let outcome = index.apply_ok(&Observation::new(removals));
        let commit = outcome.commit.expect("commit");
        assert!(!commit.impact.all_dirty, "child-before-parent removal must collapse cleanly");
        assert_eq!(commit.impact.removed_subtrees, vec![PortablePath::parse("z").expect("z")]);
        assert_eq!(commit.impact.changed_paths, Vec::<PortablePath>::new());
        assert_eq!(commit.impact.ancestor_paths, vec![PortablePath::parse("").expect("root")]);
    }

    /// `ObservationTransition::Unavailable` preserves stronger root `Freshness::Partial` (`A5`),
    /// clears `unobserved` so manual root refresh reaches `Freshness::Fresh` (`B4`), ignores
    /// terminal `Stopped`/`Failed` roots (`B5`), and `DiscoveryTransition::{Finish,Cancelled}`
    /// keep `freshness()` and `observation` coherent (`B6`).
    #[test]
    fn observation_and_discovery_transitions_keep_freshness_unobserved_and_terminal_state_coherent()
    {
        let new_opened = || {
            Index::new_opened_with_scope_types_and_journal_capacity_bytes(
                "/root",
                ScanScope::default(),
                crate::classify::TypeRegistry::compiled_shared(),
                crate::DEFAULT_JOURNAL_CAPACITY_BYTES,
            )
        };
        let disc = |index: &mut Index, transition: DiscoveryTransition| {
            let prepared = prepare_observation(&Observation::default()).expect("prepared");
            index
                .commit_prepared_with(
                    prepared,
                    true,
                    Some(DiscoveryCommit {
                        directory_complete: None,
                        transition: Some(transition),
                    }),
                    None,
                    None,
                    true,
                )
                .expect("discovery transition")
        };
        let obs = |index: &mut Index, transition: ObservationTransition| {
            let prepared = prepare_observation(&Observation::default()).expect("prepared");
            index
                .commit_prepared_with(prepared, true, None, Some(transition), None, true)
                .expect("observation transition")
        };
        let clean_reconcile_root = |index: &mut Index| {
            let (token, _) = index.begin_reconcile(Path::new("")).expect("begin");
            index
                .finish_reconcile(
                    Path::new(""),
                    token,
                    true,
                    &[],
                    &[],
                    ReconcileErrors { errors: &[], terminal: None, disproves_old: true },
                )
                .expect("finish");
        };
        let gap_issue = || Issue {
            kind: IssueKind::ObservationGap,
            path: None,
            message: "watcher lost".to_owned(),
            os_error: None,
        };

        // A5: Unavailable must not downgrade an existing root `Partial` freshness mark.
        let mut partial_idx = new_opened();
        disc(
            &mut partial_idx,
            DiscoveryTransition::BeginWithObservation(ObservationState::Starting),
        );
        partial_idx.mark_unfresh(Path::new(""), Freshness::Partial);
        partial_idx.state.freshness = Freshness::Partial;
        obs(&mut partial_idx, ObservationTransition::Unavailable(gap_issue()));
        assert_eq!(partial_idx.freshness(), Freshness::Partial);
        assert_eq!(partial_idx.state().freshness, Freshness::Partial);

        // B4: Unavailable clears dead watcher's `unobserved` so manual root refresh reaches Fresh.
        let mut unobserved_idx = new_opened();
        disc(
            &mut unobserved_idx,
            DiscoveryTransition::BeginWithObservation(ObservationState::Starting),
        );
        disc(&mut unobserved_idx, DiscoveryTransition::Finish);
        obs(&mut unobserved_idx, ObservationTransition::Reconciling);
        obs(
            &mut unobserved_idx,
            ObservationTransition::Watching { issues: Vec::new(), omitted: 0 },
        );
        unobserved_idx.apply_ok(&Observation::new(vec![Op::InvalidateSubtree {
            path: PathBuf::from("sub"),
            reason: InvalidateReason::WatchRegistrationFailed,
        }]));
        assert_eq!(unobserved_idx.freshness(), Freshness::Stale);
        obs(&mut unobserved_idx, ObservationTransition::Unavailable(gap_issue()));
        clean_reconcile_root(&mut unobserved_idx);
        assert_eq!(unobserved_idx.freshness(), Freshness::Fresh);
        assert_eq!(unobserved_idx.state().freshness, Freshness::Fresh);
        assert_eq!(
            unobserved_idx.state().observation,
            ObservationState::Unavailable { reason: IssueKind::ObservationGap }
        );

        // B5: Terminal Stopped (BudgetRefused) and Failed roots ignore late Unavailable.
        let mut budget_idx = new_opened();
        disc(
            &mut budget_idx,
            DiscoveryTransition::BeginWithObservation(ObservationState::Starting),
        );
        disc(
            &mut budget_idx,
            DiscoveryTransition::BudgetRefused(Issue {
                kind: IssueKind::ResourceBudget,
                path: None,
                message: "budget".to_owned(),
                os_error: None,
            }),
        );
        let terminal_budget = budget_idx.state();
        let noop = obs(&mut budget_idx, ObservationTransition::Unavailable(gap_issue()));
        assert!(noop.commit.is_none());
        assert_eq!(budget_idx.state(), terminal_budget);
        assert_eq!(budget_idx.freshness(), Freshness::Fresh);

        let mut failed_idx = new_opened();
        disc(
            &mut failed_idx,
            DiscoveryTransition::BeginWithObservation(ObservationState::Starting),
        );
        disc(
            &mut failed_idx,
            DiscoveryTransition::Failed(Issue {
                kind: IssueKind::ProviderFailure,
                path: None,
                message: "failed".to_owned(),
                os_error: None,
            }),
        );
        let terminal_failed = failed_idx.state();
        let noop = obs(&mut failed_idx, ObservationTransition::Unavailable(gap_issue()));
        assert!(noop.commit.is_none());
        assert_eq!(failed_idx.state(), terminal_failed);

        // B6 (a): Finish under Unavailable installs a root Stale freshness mark so
        // `index.freshness()` matches `index.state().freshness`.
        let mut finish_idx = new_opened();
        disc(
            &mut finish_idx,
            DiscoveryTransition::BeginWithObservation(ObservationState::Starting),
        );
        obs(&mut finish_idx, ObservationTransition::Unavailable(gap_issue()));
        clean_reconcile_root(&mut finish_idx);
        assert_eq!(finish_idx.freshness(), Freshness::Fresh);
        disc(&mut finish_idx, DiscoveryTransition::Finish);
        assert_eq!(finish_idx.state().freshness, Freshness::Stale);
        assert_eq!(finish_idx.freshness(), Freshness::Stale);

        // B6 (b): Cancelled discovery transitions Starting observation to Unavailable.
        let mut cancelled_idx = new_opened();
        disc(
            &mut cancelled_idx,
            DiscoveryTransition::BeginWithObservation(ObservationState::Starting),
        );
        disc(&mut cancelled_idx, DiscoveryTransition::Cancelled);
        assert_eq!(cancelled_idx.state().phase, LifecyclePhase::Stopped);
        assert_eq!(
            cancelled_idx.state().observation,
            ObservationState::Unavailable { reason: IssueKind::ObservationGap }
        );
    }
}
