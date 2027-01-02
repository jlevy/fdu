//! Independent state-machine oracle for the retained metadata index.
//!
//! This deliberately does not call index mutation or reducer helpers. The model keeps
//! a canonical path map, recomputes every roll-up from facts, and uses its own logical
//! identities for conditional observations. A failing generated trace prints the seed
//! and every prior action so a discovery can be minimized into a named regression.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use fdu_core::query::{Basis, Bound, Query, Request, Section, ShareThreshold, TreeNode, ViewSpec};
use fdu_core::{
    ApplyOutcome, ApplyStats, Attrs, Clock, Commit, Coverage, EffectiveChange, EntryKind, ExtTally,
    Freshness, Impact, ImpactDomain, Index, IndexState, InvalidateReason, Observation,
    ObservationOp, Op, PathExpectation, PathState, PortablePath, RollUp, StateTransition, Times,
};

/// Contractual journal budget in bytes, checked independently of the production default.
const JOURNAL_CAPACITY_BYTES: usize = 8 * 1024 * 1024;
/// Contractual dirty-path bound checked independently of the production constant.
const EXPECTED_DIRTY_PATH_LIMIT: usize = 256;
/// Contractual retained-issue bound checked independently of the production constant.
const EXPECTED_RETAINED_ISSUE_LIMIT: u64 = 64;
/// Number of transitions exercised for each reproducible generator seed.
const GENERATED_STEPS: usize = 400;
/// State-machine actions from which each generated transition chooses.
const ACTION_COUNT: usize = 10;
const CAPTURE_ACTION: usize = 8;
const APPLY_CAPTURED_ACTION: usize = 9;
/// Linear-congruential constants from the well-known MMIX generator.
const GENERATOR_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
const GENERATOR_INCREMENT: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Identity {
    id: u64,
    revision: u64,
    children_revision: u64,
    directory: bool,
}

#[derive(Clone, Debug)]
struct Node {
    kind: EntryKind,
    attrs: Attrs,
    id: u64,
    revision: u64,
    children_revision: u64,
    children_complete: bool,
}

impl Node {
    fn identity(&self) -> Identity {
        Identity {
            id: self.id,
            revision: self.revision,
            children_revision: self.children_revision,
            directory: self.kind.is_dir(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ModelExpectation {
    state: PathState,
    entry: Option<Identity>,
    absence_guard: Option<Identity>,
}

#[derive(Clone, Copy, Debug)]
enum ModelCondition {
    Any,
    State(ModelExpectation),
}

#[derive(Clone, Debug)]
struct ModelOp {
    op: Op,
    condition: ModelCondition,
}

#[derive(Clone, Debug)]
struct Model {
    nodes: BTreeMap<PathBuf, Node>,
    next_id: u64,
    clock: Clock,
    journal: VecDeque<Commit>,
    journal_cost: usize,
    journal_floor: Clock,
    pending_invalidations: Vec<(PathBuf, InvalidateReason)>,
    freshness_epoch: u64,
    freshness: BTreeMap<PathBuf, (Freshness, u64)>,
    /// Paths with a retained observation-gap issue: one issue per cause, never a copy.
    gap_issues: BTreeSet<PathBuf>,
    /// Scopes whose watch registration failed: `Stale` whatever the marks say, until a
    /// setup race at or above one reports it watched, or it is removed.
    unobserved: BTreeSet<PathBuf>,
    state: IndexState,
}

impl Model {
    fn new() -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert(
            PathBuf::new(),
            Node {
                kind: EntryKind::Dir,
                attrs: Attrs::default(),
                id: 0,
                revision: 0,
                children_revision: 0,
                children_complete: false,
            },
        );
        Self {
            nodes,
            next_id: 1,
            clock: Clock::ZERO,
            journal: VecDeque::new(),
            journal_cost: 0,
            journal_floor: Clock::ZERO,
            pending_invalidations: Vec::new(),
            freshness_epoch: 0,
            freshness: BTreeMap::new(),
            gap_issues: BTreeSet::new(),
            unobserved: BTreeSet::new(),
            state: IndexState::default(),
        }
    }

    fn capture(&self, path: &Path) -> ModelExpectation {
        let entry = self.nodes.get(path).map(Node::identity);
        ModelExpectation {
            state: self.path_state(path),
            entry,
            absence_guard: entry.is_none().then(|| self.absence_guard(path)).flatten(),
        }
    }

    fn path_state(&self, path: &Path) -> PathState {
        self.nodes.get(path).map_or(PathState::Absent, |node| PathState::Present {
            kind: node.kind,
            attrs: node.attrs,
        })
    }

    fn absence_guard(&self, path: &Path) -> Option<Identity> {
        let mut current = PathBuf::new();
        let mut identity = self.nodes.get(Path::new("")).map(Node::identity);
        let mut components = path.components().peekable();
        while let Some(component) = components.next() {
            if components.peek().is_none() {
                break;
            }
            current.push(component.as_os_str());
            let Some(node) = self.nodes.get(&current) else {
                break;
            };
            identity = Some(node.identity());
        }
        identity
    }

    fn expectation_matches(&self, op: &Op, expected: ModelExpectation) -> bool {
        let current = self.path_state(op.path());
        // An operation the index already reflects is accepted on any baseline: it changes
        // nothing, so there is no older state for it to overwrite.
        let target = match op {
            Op::Upsert { kind, attrs, .. } => {
                Some(PathState::Present { kind: *kind, attrs: *attrs })
            }
            Op::Remove { .. } => Some(PathState::Absent),
            // The engine gives a control op the control table as its target. The model holds
            // no table and never applies one, so only an invalidation reaches this arm.
            Op::ControlUpsert { .. } | Op::ControlRemove { .. } | Op::InvalidateSubtree { .. } => {
                None
            }
        };
        if target == Some(current) {
            return true;
        }
        if current != expected.state {
            return false;
        }
        let require_structure = match (op, expected.state) {
            (Op::Remove { .. }, _) => true,
            (Op::Upsert { kind, .. }, PathState::Present { kind: old, .. }) => *kind != old,
            (
                Op::Upsert { .. }
                | Op::ControlUpsert { .. }
                | Op::ControlRemove { .. }
                | Op::InvalidateSubtree { .. },
                _,
            ) => false,
        };
        if !same_target(
            self.nodes.get(op.path()).map(Node::identity),
            expected.entry,
            require_structure,
        ) {
            return false;
        }
        expected.absence_guard.is_none_or(|expected_guard| {
            self.absence_guard(op.path())
                .is_some_and(|current| same_absence_guard(current, expected_guard))
        })
    }

    fn apply(&mut self, ops: &[ModelOp]) -> ApplyOutcome {
        let accepted: Vec<bool> = ops
            .iter()
            .map(|observed| match observed.condition {
                ModelCondition::Any => true,
                ModelCondition::State(expected) => self.expectation_matches(&observed.op, expected),
            })
            .collect();
        let observed = u64::try_from(ops.len()).expect("model operation count");
        let mut stats = ApplyStats::default();
        let mut changes = Vec::new();
        let mut transitions = Vec::new();
        for (observed, accepted) in ops.iter().zip(accepted) {
            if !accepted {
                stats.stale += 1;
                continue;
            }
            match &observed.op {
                Op::Upsert { path, kind, attrs } => {
                    self.upsert(path, *kind, *attrs, &mut stats, &mut changes);
                }
                Op::Remove { path } => {
                    self.remove(path, &mut stats, &mut changes);
                }
                Op::ControlUpsert { .. } | Op::ControlRemove { .. } => {
                    panic!("control operations use the dedicated control-state oracle")
                }
                Op::InvalidateSubtree { path, reason } => {
                    let previous_index_state = self.state;
                    let previous = self.freshness_at(path);
                    self.pending_invalidations.push((path.clone(), *reason));
                    match reason {
                        InvalidateReason::WatchRegistrationFailed => {
                            self.unobserved.insert(path.clone());
                        }
                        InvalidateReason::WatchSetupRace => {
                            self.unobserved.retain(|scope| !scope.starts_with(path));
                        }
                        _ => {}
                    }
                    self.mark_unfresh(path, Freshness::Stale);
                    let current = self.freshness_at(path);
                    self.state.freshness = self.freshness_at(Path::new(""));
                    if is_observation_gap(*reason) && !self.gap_issues.contains(path) {
                        if self.state.issues.retained < EXPECTED_RETAINED_ISSUE_LIMIT {
                            self.gap_issues.insert(path.clone());
                            self.state.issues.retained += 1;
                        } else {
                            self.state.issues.omitted += 1;
                        }
                    }
                    stats.invalidated += 1;
                    changes
                        .push(EffectiveChange::Invalidated { path: path.clone(), reason: *reason });
                    if previous != current {
                        transitions.push(StateTransition::Freshness {
                            path: path.clone(),
                            previous,
                            current,
                        });
                    }
                    if previous_index_state != self.state {
                        transitions.push(StateTransition::IndexState {
                            previous: previous_index_state,
                            current: self.state,
                        });
                    }
                }
            }
        }
        if changes.is_empty() && transitions.is_empty() {
            return ApplyOutcome { stats, commit: None };
        }
        self.clock = self.clock.checked_next().expect("model clock");
        let commit = Commit {
            clock: self.clock,
            impact: model_impact(&changes, &transitions),
            changes,
            state: transitions,
            work: model_work(observed, stats),
        };
        self.retain(commit.clone());
        ApplyOutcome { stats, commit: Some(commit) }
    }

    fn upsert(
        &mut self,
        path: &Path,
        kind: EntryKind,
        attrs: Attrs,
        stats: &mut ApplyStats,
        changes: &mut Vec<EffectiveChange>,
    ) -> bool {
        if path.as_os_str().is_empty() {
            let root = self.nodes.get_mut(Path::new("")).expect("model root");
            if root.attrs == attrs {
                stats.unchanged += 1;
                return false;
            }
            let previous = root.attrs;
            root.attrs = attrs;
            root.revision += 1;
            stats.updated += 1;
            changes.push(EffectiveChange::Updated {
                path: PathBuf::new(),
                kind: EntryKind::Dir,
                previous,
                current: attrs,
            });
            return true;
        }
        let parent = path.parent().unwrap_or(Path::new(""));
        assert!(
            self.nodes.get(parent).is_some_and(|node| node.kind.is_dir()),
            "reference producer must establish exact directory ancestry before {}",
            path.display()
        );
        if let Some(node) = self.nodes.get_mut(path) {
            if node.kind == kind && node.attrs == attrs {
                stats.unchanged += 1;
                return false;
            }
            if node.kind == kind {
                let previous = node.attrs;
                node.attrs = attrs;
                node.revision += 1;
                stats.updated += 1;
                changes.push(EffectiveChange::Updated {
                    path: path.to_path_buf(),
                    kind,
                    previous,
                    current: attrs,
                });
                return true;
            }
            self.remove(path, stats, changes);
        }
        self.insert(path, kind, attrs);
        stats.inserted += 1;
        changes.push(EffectiveChange::Inserted { path: path.to_path_buf(), kind, attrs });
        true
    }

    fn insert(&mut self, path: &Path, kind: EntryKind, attrs: Attrs) {
        let parent = path.parent().unwrap_or(Path::new(""));
        self.bump_children(parent);
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.insert(
            path.to_path_buf(),
            Node { kind, attrs, id, revision: 0, children_revision: 0, children_complete: false },
        );
    }

    fn remove(
        &mut self,
        path: &Path,
        stats: &mut ApplyStats,
        changes: &mut Vec<EffectiveChange>,
    ) -> bool {
        if path.as_os_str().is_empty() || !self.nodes.contains_key(path) {
            stats.unchanged += 1;
            return false;
        }
        let parent = path.parent().unwrap_or(Path::new("")).to_path_buf();
        self.unobserved.retain(|scope| !scope.starts_with(path));
        let removed = self.removal_order(path);
        stats.removed += u64::try_from(removed.len()).expect("model entry count");
        for candidate in removed {
            let node = self.nodes.get(&candidate).expect("model removal node");
            changes.push(EffectiveChange::Removed {
                path: candidate.clone(),
                kind: node.kind,
                attrs: node.attrs,
            });
            self.nodes.remove(&candidate);
        }
        self.bump_children(&parent);
        true
    }

    fn removal_order(&self, path: &Path) -> Vec<PathBuf> {
        let mut result = Vec::new();
        let mut queue = VecDeque::from([path.to_path_buf()]);
        while let Some(current) = queue.pop_front() {
            result.push(current.clone());
            queue.extend(
                self.nodes
                    .keys()
                    .filter(|candidate| {
                        candidate.as_path() != current
                            && candidate.parent() == Some(current.as_path())
                    })
                    .cloned(),
            );
        }
        result
    }

    fn bump_children(&mut self, path: &Path) {
        self.nodes.get_mut(path).expect("model parent").children_revision += 1;
    }

    fn mark_unfresh(&mut self, path: &Path, freshness: Freshness) {
        self.freshness_epoch += 1;
        self.freshness.insert(path.to_path_buf(), (freshness, self.freshness_epoch));
    }

    fn begin_reconcile(&mut self, path: &Path) -> u64 {
        let previous_index_state = self.state;
        let previous = self.freshness_at(path);
        self.mark_unfresh(path, Freshness::Reconciling);
        let started_at = self.freshness_epoch;
        let current = self.freshness_at(path);
        self.state.freshness = self.freshness_at(Path::new(""));
        let mut state = Vec::new();
        if previous != current {
            state.push(StateTransition::Freshness { path: path.to_path_buf(), previous, current });
        }
        if previous_index_state != self.state {
            state.push(StateTransition::IndexState {
                previous: previous_index_state,
                current: self.state,
            });
        }
        if !state.is_empty() {
            self.commit_state(state);
        }
        started_at
    }

    fn finish_reconcile(&mut self, path: &Path, started_at: u64, complete: bool) {
        let previous_index_state = self.state;
        let previous = self.freshness_at(path);
        self.freshness
            .retain(|marked, (_, epoch)| !marked.starts_with(path) || *epoch > started_at);
        let mut state = Vec::new();
        if complete {
            state.push(StateTransition::Verified { path: path.to_path_buf() });
        } else {
            self.mark_unfresh(path, Freshness::Partial);
        }
        let current = self.freshness_at(path);
        self.state.freshness = self.freshness_at(Path::new(""));
        if previous != current {
            state.push(StateTransition::Freshness { path: path.to_path_buf(), previous, current });
        }
        if previous_index_state != self.state {
            state.push(StateTransition::IndexState {
                previous: previous_index_state,
                current: self.state,
            });
        }
        if !state.is_empty() {
            self.commit_state(state);
        }
    }

    fn commit_state(&mut self, state: Vec<StateTransition>) {
        self.clock = self.clock.checked_next().expect("model state clock");
        let commit = Commit {
            clock: self.clock,
            changes: Vec::new(),
            impact: model_impact(&[], &state),
            state,
            work: fdu_core::Work::default(),
        };
        self.retain(commit);
    }

    fn freshness_at(&self, path: &Path) -> Freshness {
        let unobserved = self
            .unobserved
            .iter()
            .any(|scope| path.starts_with(scope) || scope.starts_with(path))
            .then_some(Freshness::Stale);
        self.freshness
            .iter()
            .filter(|(marked, _)| path.starts_with(marked) || marked.starts_with(path))
            .map(|(_, (state, _))| *state)
            .chain(unobserved)
            .max_by_key(|state| freshness_rank(*state))
            .unwrap_or(Freshness::Fresh)
    }

    fn rollup(&self, path: &Path) -> Option<RollUp> {
        self.nodes.get(path)?.kind.is_dir().then(|| {
            let mut result = RollUp::default();
            let mut newest: Option<Times> = None;
            for (candidate, node) in &self.nodes {
                if candidate == path || !candidate.starts_with(path) {
                    continue;
                }
                match node.kind {
                    EntryKind::Dir => {
                        result.dirs += 1;
                        if !node.children_complete {
                            result.incomplete_dirs += 1;
                        }
                    }
                    EntryKind::File => {
                        result.files += 1;
                        result.bytes += node.attrs.size;
                        result.allocated += node.attrs.allocated;
                        let own = times_of(&node.attrs);
                        newest = Some(newest.map_or(own, |old| Times {
                            modified: old.modified.max(own.modified),
                            changed: old.changed.max(own.changed),
                        }));
                        let ext = extension_bucket(candidate.file_name().expect("non-root file"));
                        let tally = result.by_ext.entry(ext).or_insert_with(ExtTally::default);
                        tally.files += 1;
                        tally.bytes += node.attrs.size;
                        tally.allocated += node.attrs.allocated;
                    }
                    EntryKind::Symlink => result.symlinks += 1,
                    EntryKind::Other => result.others += 1,
                }
            }
            result.newest_mtime_ns = newest.map_or(0, |newest| newest.modified);
            result.newest_changed_ns = newest.map_or(0, |newest| newest.changed);
            result
        })
    }

    /// A tree row's activity for directory `path`, from facts: on each clock apart, the
    /// newest time among every node beneath it, of any kind, and its own unless it is the
    /// root, whose own time is never activity.
    fn activity(&self, path: &Path) -> Option<Times> {
        let own = (!path.as_os_str().is_empty()).then(|| times_of(&self.nodes[path].attrs));
        let counted: Vec<Times> = self
            .nodes
            .iter()
            .filter(|(candidate, _)| candidate.as_path() != path && candidate.starts_with(path))
            .map(|(_, node)| times_of(&node.attrs))
            .chain(own)
            .collect();
        Some(Times {
            modified: counted.iter().map(|times| times.modified).max()?,
            changed: counted.iter().map(|times| times.changed).max()?,
        })
    }

    fn children(&self, path: &Path) -> Option<Vec<OsString>> {
        self.nodes.get(path)?.kind.is_dir().then(|| {
            self.nodes
                .keys()
                .filter(|candidate| {
                    !candidate.as_os_str().is_empty() && candidate.parent() == Some(path)
                })
                .map(|candidate| candidate.file_name().expect("child").to_os_string())
                .collect()
        })
    }

    fn has_known_ancestry(&self, path: &Path) -> bool {
        path.parent()
            .unwrap_or(Path::new(""))
            .ancestors()
            .all(|ancestor| self.nodes.get(ancestor).is_some_and(|node| node.kind.is_dir()))
    }

    fn retain(&mut self, commit: Commit) {
        let cost = model_commit_cost(&commit);
        if cost > JOURNAL_CAPACITY_BYTES {
            self.journal.clear();
            self.journal_cost = 0;
            self.journal_floor = commit.clock;
            return;
        }
        while self.journal_cost + cost > JOURNAL_CAPACITY_BYTES {
            let dropped = self.journal.pop_front().expect("over-capacity model journal");
            self.journal_cost -= model_commit_cost(&dropped);
            self.journal_floor = dropped.clock;
        }
        self.journal_cost += cost;
        self.journal.push_back(commit);
    }

    fn since(&self, clock: Clock) -> (Vec<Commit>, bool) {
        let commits: Vec<Commit> =
            self.journal.iter().filter(|commit| commit.clock > clock).cloned().collect();
        (commits, clock < self.journal_floor)
    }

    fn take_pending_invalidations(&mut self) -> Vec<(PathBuf, InvalidateReason)> {
        std::mem::take(&mut self.pending_invalidations)
    }
}

/// The bytes one commit is charged: a fixed 256 for its frame, plus 128 for each retained
/// change, transition, or dirty path and the bytes of the path it names. Stated here
/// independently, not read back from the engine, and fixed rather than measured so the
/// budget means the same on every target.
fn model_commit_cost(commit: &Commit) -> usize {
    let mut cost = 256;
    for change in &commit.changes {
        cost += 128 + change.path().as_os_str().len();
    }
    for transition in &commit.state {
        cost += 128 + transition.path().as_os_str().len();
    }
    for path in commit
        .impact
        .removed_subtrees
        .iter()
        .chain(commit.impact.changed_paths.iter())
        .chain(commit.impact.ancestor_paths.iter())
    {
        cost += 128 + path.as_str().len();
    }
    cost
}

fn model_portable(path: &Path) -> PortablePath {
    // Independent encoder covering non-UTF-8 Unix bytes, Windows unpaired surrogates,
    // literal `%` (`%25`), and literal backslashes (`%5C`).
    let mut out = String::new();
    for component in path.components() {
        if let std::path::Component::Normal(part) = component {
            if !out.is_empty() {
                out.push('/');
            }
            push_model_component(&mut out, part);
        }
    }
    PortablePath::parse(&out).expect("canonical model portable path")
}

#[cfg(unix)]
fn push_model_component(out: &mut String, part: &OsStr) {
    use std::fmt::Write as _;
    use std::os::unix::ffi::OsStrExt;
    let mut bytes = part.as_bytes();
    while !bytes.is_empty() {
        match std::str::from_utf8(bytes) {
            Ok(valid) => {
                for ch in valid.chars() {
                    match ch {
                        '%' => out.push_str("%25"),
                        '\\' => out.push_str("%5C"),
                        other => out.push(other),
                    }
                }
                break;
            }
            Err(err) => {
                let valid = std::str::from_utf8(&bytes[..err.valid_up_to()]).expect("valid prefix");
                for ch in valid.chars() {
                    match ch {
                        '%' => out.push_str("%25"),
                        '\\' => out.push_str("%5C"),
                        other => out.push(other),
                    }
                }
                let bad_len = err.error_len().unwrap_or(bytes.len() - err.valid_up_to());
                for &byte in &bytes[err.valid_up_to()..err.valid_up_to() + bad_len] {
                    let _ = write!(out, "%{byte:02X}");
                }
                bytes = &bytes[err.valid_up_to() + bad_len..];
            }
        }
    }
}

#[cfg(windows)]
fn push_model_component(out: &mut String, part: &OsStr) {
    use std::fmt::Write as _;
    use std::os::windows::ffi::OsStrExt;
    for decoded in std::char::decode_utf16(part.encode_wide()) {
        match decoded {
            Ok('%') => out.push_str("%25"),
            Ok('\\') => out.push_str("%5C"),
            Ok(ch) => out.push(ch),
            Err(surrogate) => {
                let _ = write!(out, "%u{:04X}", surrogate.unpaired_surrogate());
            }
        }
    }
}

fn model_covered_by_removed(removed: &BTreeSet<PortablePath>, candidate: &PortablePath) -> bool {
    removed.iter().any(|prefix| Impact::is_subtree_prefix(prefix, candidate))
}

fn model_insert_removed(removed: &mut BTreeSet<PortablePath>, candidate: PortablePath) {
    if model_covered_by_removed(removed, &candidate) {
        return;
    }
    removed.retain(|existing| !Impact::is_subtree_prefix(&candidate, existing));
    removed.insert(candidate);
}

fn model_insert_strict_ancestors(
    path: &Path,
    changed: &BTreeSet<PortablePath>,
    skip_removed: Option<&BTreeSet<PortablePath>>,
    ancestors: &mut BTreeSet<PortablePath>,
    limit: usize,
) -> bool {
    for ancestor in path.ancestors().skip(1) {
        let portable = model_portable(ancestor);
        if changed.contains(&portable) {
            continue;
        }
        if skip_removed.is_some_and(|removed| model_covered_by_removed(removed, &portable)) {
            continue;
        }
        ancestors.insert(portable);
        if ancestors.len() > limit {
            return false;
        }
    }
    true
}

fn is_observation_gap(reason: InvalidateReason) -> bool {
    matches!(
        reason,
        InvalidateReason::WatchOverflow
            | InvalidateReason::UnpairedRename
            | InvalidateReason::WatchSetupRace
            | InvalidateReason::WatchRegistrationFailed
            | InvalidateReason::VerificationFailed
            | InvalidateReason::UnknownAncestry
            | InvalidateReason::WatchContention
    )
}

fn model_impact(changes: &[EffectiveChange], state: &[StateTransition]) -> Impact {
    let mut domains = BTreeSet::new();
    let mut removed_subtrees = BTreeSet::new();
    let mut changed_paths = BTreeSet::new();
    let mut ancestor_paths = BTreeSet::new();
    let mut invalidated = Vec::new();
    let mut all_dirty = false;
    let escalate = |removed: &mut BTreeSet<PortablePath>,
                    changed: &mut BTreeSet<PortablePath>,
                    ancestors: &mut BTreeSet<PortablePath>,
                    all_dirty: &mut bool| {
        removed.clear();
        changed.clear();
        ancestors.clear();
        *all_dirty = true;
    };
    let last_dir_remove_idx = changes
        .iter()
        .rposition(|c| matches!(c, EffectiveChange::Removed { kind: EntryKind::Dir, .. }));
    let last_remove_idx =
        changes.iter().rposition(|c| matches!(c, EffectiveChange::Removed { .. }));
    for (idx, change) in changes.iter().enumerate() {
        match change {
            EffectiveChange::Inserted { .. } | EffectiveChange::Removed { .. } => {
                domains.extend([
                    ImpactDomain::Topology,
                    ImpactDomain::Metadata,
                    ImpactDomain::Classification,
                    ImpactDomain::Aggregates,
                    ImpactDomain::Content,
                ]);
            }
            EffectiveChange::Updated { .. } => {
                domains.extend([
                    ImpactDomain::Metadata,
                    ImpactDomain::Aggregates,
                    ImpactDomain::Content,
                ]);
            }
            EffectiveChange::Invalidated { .. } => {
                domains.insert(ImpactDomain::State);
            }
            EffectiveChange::ControlUpdated { .. } | EffectiveChange::Reclassified { .. } => {
                domains.extend([ImpactDomain::Classification, ImpactDomain::Aggregates]);
            }
            EffectiveChange::ControlRefusalUpdated { .. } => {
                domains.insert(ImpactDomain::Classification);
            }
        }
        if all_dirty {
            continue;
        }
        let portable = model_portable(change.path());
        match change {
            EffectiveChange::Removed { .. } => {
                model_insert_removed(&mut removed_subtrees, portable.clone());
                changed_paths.retain(|p| !Impact::is_subtree_prefix(&portable, p));
                if last_dir_remove_idx.is_none_or(|last| idx >= last)
                    && removed_subtrees.len() > EXPECTED_DIRTY_PATH_LIMIT
                {
                    escalate(
                        &mut removed_subtrees,
                        &mut changed_paths,
                        &mut ancestor_paths,
                        &mut all_dirty,
                    );
                }
            }
            EffectiveChange::Inserted { .. }
            | EffectiveChange::Updated { .. }
            | EffectiveChange::Reclassified { .. }
            | EffectiveChange::ControlUpdated { .. }
            | EffectiveChange::ControlRefusalUpdated { .. } => {
                changed_paths.insert(portable);
                if last_remove_idx.is_none_or(|last| idx >= last)
                    && changed_paths.len() > EXPECTED_DIRTY_PATH_LIMIT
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
                invalidated.push((change.path(), portable));
            }
        }
    }
    if !all_dirty
        && (removed_subtrees.len() > EXPECTED_DIRTY_PATH_LIMIT
            || changed_paths.len() > EXPECTED_DIRTY_PATH_LIMIT)
    {
        escalate(&mut removed_subtrees, &mut changed_paths, &mut ancestor_paths, &mut all_dirty);
    }
    if !all_dirty {
        for removed in &removed_subtrees {
            let native = removed.to_native_path();
            if !model_insert_strict_ancestors(
                &native,
                &changed_paths,
                Some(&removed_subtrees),
                &mut ancestor_paths,
                EXPECTED_DIRTY_PATH_LIMIT,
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
            let native = changed.to_native_path();
            if !model_insert_strict_ancestors(
                &native,
                &changed_paths,
                None,
                &mut ancestor_paths,
                EXPECTED_DIRTY_PATH_LIMIT,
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
        for (path, portable) in invalidated {
            if !changed_paths.contains(&portable)
                && !model_covered_by_removed(&removed_subtrees, &portable)
            {
                ancestor_paths.insert(portable);
                if ancestor_paths.len() > EXPECTED_DIRTY_PATH_LIMIT {
                    escalate(
                        &mut removed_subtrees,
                        &mut changed_paths,
                        &mut ancestor_paths,
                        &mut all_dirty,
                    );
                    break;
                }
            }
            if !model_insert_strict_ancestors(
                path,
                &changed_paths,
                Some(&removed_subtrees),
                &mut ancestor_paths,
                EXPECTED_DIRTY_PATH_LIMIT,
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
        domains.insert(ImpactDomain::State);
        if all_dirty {
            continue;
        }
        let portable = model_portable(transition.path());
        if !changed_paths.contains(&portable)
            && !model_covered_by_removed(&removed_subtrees, &portable)
        {
            ancestor_paths.insert(portable);
            if ancestor_paths.len() > EXPECTED_DIRTY_PATH_LIMIT {
                escalate(
                    &mut removed_subtrees,
                    &mut changed_paths,
                    &mut ancestor_paths,
                    &mut all_dirty,
                );
                continue;
            }
        }
        if !model_insert_strict_ancestors(
            transition.path(),
            &changed_paths,
            Some(&removed_subtrees),
            &mut ancestor_paths,
            EXPECTED_DIRTY_PATH_LIMIT,
        ) {
            escalate(
                &mut removed_subtrees,
                &mut changed_paths,
                &mut ancestor_paths,
                &mut all_dirty,
            );
        }
    }
    let mut impact = Impact::default();
    impact.domains = domains.into_iter().collect();
    if !all_dirty {
        impact.removed_subtrees = removed_subtrees.into_iter().collect();
        impact.changed_paths = changed_paths.into_iter().collect();
        impact.ancestor_paths = ancestor_paths.into_iter().collect();
    }
    impact.all_dirty = all_dirty;
    impact
}

fn model_work(observations: u64, stats: ApplyStats) -> fdu_core::Work {
    fdu_core::Work {
        observations,
        unchanged: stats.unchanged,
        stale: stats.stale,
        ..fdu_core::Work::default()
    }
}

fn same_target(current: Option<Identity>, expected: Option<Identity>, structure: bool) -> bool {
    match (current, expected) {
        (Some(current), Some(expected)) => {
            current.id == expected.id
                && current.revision == expected.revision
                && (!structure || current.children_revision == expected.children_revision)
        }
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

fn same_absence_guard(current: Identity, expected: Identity) -> bool {
    current.id == expected.id
        && current.children_revision == expected.children_revision
        && (expected.directory || current.revision == expected.revision)
}

fn freshness_rank(freshness: Freshness) -> u8 {
    match freshness {
        Freshness::Fresh => 0,
        Freshness::Reconciling => 1,
        Freshness::Stale => 2,
        Freshness::Partial => 3,
    }
}

fn extension_bucket(name: &OsStr) -> String {
    // The model derives this from name bytes independently of the production
    // classifier. Lossy conversion is sufficient here because generated extensions
    // are ASCII and an invalid native stem must not erase an otherwise valid suffix.
    let name = name.to_string_lossy();
    let searchable = name.strip_prefix('.').unwrap_or(&name);
    let Some(dot) = searchable.rfind('.') else {
        return "(none)".into();
    };
    let (stem, extension) = searchable.split_at(dot);
    if extension.len() <= 1 {
        return "(none)".into();
    }
    if let Some(inner_dot) = stem.rfind('.')
        && stem[inner_dot..].eq_ignore_ascii_case(".tar")
    {
        return format!(".tar{}", extension.to_ascii_lowercase());
    }
    extension.to_ascii_lowercase()
}

/// An entry's time on both clocks, from the definition rather than the engine's
/// helper: change time is the newer of modification and status change, and an
/// unobserved status change (`ctime_ns == 0`) leaves modification time to stand for it.
fn times_of(attrs: &Attrs) -> Times {
    let changed =
        if attrs.ctime_ns == 0 { attrs.mtime_ns } else { attrs.ctime_ns.max(attrs.mtime_ns) };
    Times { modified: attrs.mtime_ns, changed }
}

/// Status-change times both before and after the modification time, and zero, the
/// unobserved one, so the two clocks' maxima land on different entries.
fn attrs(value: u64) -> Attrs {
    let signed = i64::try_from(value % 41).expect("bounded") - 20;
    Attrs {
        size: value % 4096,
        allocated: (value % 9) * 512,
        mtime_ns: signed,
        ctime_ns: signed.wrapping_mul(3),
        inode: value.wrapping_mul(31),
        dev: value % 3,
    }
}

/// Every directory row of an unbounded, unfiltered tree over `index`, with its activity.
///
/// Over a complete index the tree reads each row's activity from the roll-up the index
/// maintains, so this holds that maintenance to the model's from-scratch definition.
fn tree_activity(index: &Index) -> BTreeMap<PathBuf, Option<Times>> {
    let mut query = Query { views: vec![ViewSpec::Tree], ..Query::default() };
    query.selection.depth = Some(Bound::All);
    query.selection.breadth = Some(Bound::All);
    query.selection.limit = Some(Bound::All);
    query.selection.min_share = Some(ShareThreshold::parse("0%").expect("share"));
    let instant = std::time::SystemTime::UNIX_EPOCH;
    let request = Request::new(Basis::held_by(index), query, instant);
    let report = fdu_core::query::report(index, &request, instant, None).expect("tree report");
    let Some(Section::Tree { root: Some(root), .. }) = report.sections.first() else {
        panic!("an unbounded tree report has a root");
    };
    let mut rows = BTreeMap::new();
    let mut stack: Vec<&TreeNode> = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind == EntryKind::Dir {
            rows.insert(node.path.clone(), node.time);
        }
        stack.extend(node.children.iter());
    }
    rows
}

fn assert_equivalent(index: &mut Index, model: &mut Model, seed: u64, trace: &[String]) {
    let context = || format!("seed={seed:#018x}\n{}", trace.join("\n"));
    assert_eq!(index.clock(), model.clock, "clock mismatch\n{}", context());
    assert_eq!(
        usize::try_from(index.len()).expect("model-sized index"),
        model.nodes.len(),
        "entry count mismatch\n{}",
        context()
    );
    assert_eq!(
        index.freshness(),
        model.freshness_at(Path::new("")),
        "freshness mismatch\n{}",
        context()
    );

    for (path, node) in &model.nodes {
        assert_eq!(index.kind(path), Some(node.kind), "kind at {}\n{}", path.display(), context());
        assert_eq!(
            index.attrs(path),
            Some(&node.attrs),
            "attrs at {}\n{}",
            path.display(),
            context()
        );
        assert_eq!(
            index.rollup(path),
            model.rollup(path),
            "roll-up at {}\n{}",
            path.display(),
            context()
        );
        let actual_children = index
            .children(path)
            .map(|children| children.map(|(name, _)| name.to_os_string()).collect::<Vec<_>>());
        assert_eq!(
            actual_children,
            model.children(path),
            "children at {}\n{}",
            path.display(),
            context()
        );
        assert_eq!(
            index.freshness_at(path),
            model.freshness_at(path),
            "freshness at {}\n{}",
            path.display(),
            context()
        );
    }

    let mut actual_paths = Vec::new();
    let mut frontier = vec![PathBuf::new()];
    while let Some(path) = frontier.pop() {
        actual_paths.push(path.clone());
        if let Some(children) = index.children(&path) {
            for (name, _) in children.rev() {
                frontier.push(path.join(name));
            }
        }
    }
    assert_eq!(
        actual_paths.into_iter().collect::<BTreeSet<_>>(),
        model.nodes.keys().cloned().collect::<BTreeSet<_>>(),
        "path set mismatch\n{}",
        context()
    );
    let expected_activity = model
        .nodes
        .iter()
        .filter(|(_, node)| node.kind.is_dir())
        .map(|(path, _)| (path.clone(), model.activity(path)))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(tree_activity(index), expected_activity, "tree row activity\n{}", context());

    let actual_since = index.since(Clock::ZERO);
    let (model_commits, model_truncated) = model.since(Clock::ZERO);
    assert_eq!(actual_since.commits, model_commits, "commit journal mismatch\n{}", context());
    assert_eq!(actual_since.truncated, model_truncated, "journal floor mismatch\n{}", context());
    assert_eq!(
        index.take_pending_invalidations(),
        model.take_pending_invalidations(),
        "pending invalidations mismatch\n{}",
        context()
    );
}

#[derive(Clone, Copy)]
struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(GENERATOR_MULTIPLIER).wrapping_add(GENERATOR_INCREMENT);
        self.0
    }

    fn choose(&mut self, length: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(length).expect("choice length"))
            .expect("choice")
    }
}

#[derive(Clone)]
struct Pending {
    op: Op,
    engine: PathExpectation,
    model: ModelExpectation,
}

fn parent_first_upsert(model: &Model, op: Op, generator: &mut Generator) -> Vec<Op> {
    let Op::Upsert { path, kind, attrs: entry_attrs } = op else {
        return vec![op];
    };
    let mut operations = Vec::new();
    let mut established = BTreeSet::new();
    let mut current = PathBuf::new();
    let mut components = path.components().peekable();
    while let Some(component) = components.next() {
        if components.peek().is_none() {
            break;
        }
        current.push(component.as_os_str());
        let known = established.contains(&current)
            || model.nodes.get(&current).is_some_and(|node| node.kind.is_dir());
        if !known {
            operations.push(Op::Upsert {
                path: current.clone(),
                kind: EntryKind::Dir,
                attrs: attrs(generator.next()),
            });
            established.insert(current.clone());
        }
    }
    operations.push(Op::Upsert { path, kind, attrs: entry_attrs });
    operations
}

#[test]
fn issue_and_dirty_path_bounds_match_the_independent_model_beyond_their_limits() {
    let mut index = Index::new("/model-root");
    let mut model = Model::new();
    let gap_count = usize::try_from(EXPECTED_RETAINED_ISSUE_LIMIT).expect("small limit") + 7;
    let gaps = (0..gap_count)
        .map(|which| Op::InvalidateSubtree {
            path: PathBuf::from(format!("gap-{which}")),
            reason: InvalidateReason::WatchOverflow,
        })
        .collect::<Vec<_>>();
    let actual = index.apply(&Observation::new(gaps.clone())).expect("bounded invalidations");
    let expected = model.apply(
        &gaps
            .into_iter()
            .map(|op| ModelOp { op, condition: ModelCondition::Any })
            .collect::<Vec<_>>(),
    );

    assert_eq!(actual, expected);
    assert_eq!(model.state.issues.retained, EXPECTED_RETAINED_ISSUE_LIMIT);
    assert_eq!(model.state.issues.omitted, 7);
    let current = actual
        .commit
        .as_ref()
        .expect("gap commit")
        .state
        .iter()
        .rev()
        .find_map(|transition| match transition {
            StateTransition::IndexState { current, .. } => Some(current),
            _ => None,
        })
        .expect("issue changes are observable state");
    assert_eq!(current.issues, model.state.issues);
    assert_equivalent(&mut index, &mut model, 0x64, &["issue detail overflow".into()]);

    let dirty = (0..=EXPECTED_DIRTY_PATH_LIMIT)
        .map(|which| Op::InvalidateSubtree {
            path: PathBuf::from(format!("dirty-{which}")),
            reason: InvalidateReason::Requested,
        })
        .collect::<Vec<_>>();
    let actual = index.apply(&Observation::new(dirty.clone())).expect("bounded impact");
    let expected = model.apply(
        &dirty
            .into_iter()
            .map(|op| ModelOp { op, condition: ModelCondition::Any })
            .collect::<Vec<_>>(),
    );

    assert_eq!(actual, expected);
    let impact = &actual.commit.as_ref().expect("dirty-path commit").impact;
    assert!(impact.all_dirty);
    assert!(impact.removed_subtrees.is_empty(), "a partial path list must never escape");
    assert!(impact.changed_paths.is_empty(), "a partial path list must never escape");
    assert!(impact.ancestor_paths.is_empty(), "a partial path list must never escape");
    assert_equivalent(&mut index, &mut model, 0x256, &["dirty path overflow".into()]);
}

#[test]
fn fixed_seed_operation_sequences_match_the_independent_model_after_every_step() {
    const SEEDS: [u64; 6] = [
        0x18f4_9a22_d71c_6501,
        0x2b71_0fd3_a484_11ce,
        0x5849_6a4f_028d_94b7,
        0x8873_931a_bf44_62a9,
        0xc139_a641_75de_0403,
        0xf40a_d227_09b2_777d,
    ];
    let paths = [
        "alpha.txt",
        "beta.RS",
        "src",
        "src/lib.rs",
        "src/deep/item.bin",
        "src/deep/other",
        "docs",
        "docs/guide.md",
        "docs/api/index.html",
        "build/out.o",
        "swap/child.txt",
        "missing/late.json",
    ];

    for seed in SEEDS {
        let mut generator = Generator(seed);
        let mut index = Index::new("/model-root");
        let mut model = Model::new();
        let mut pending = Vec::<Pending>::new();
        let mut trace = Vec::new();

        for step in 0..GENERATED_STEPS {
            let path = PathBuf::from(paths[generator.choose(paths.len())]);
            let action = generator.choose(ACTION_COUNT);
            if action == CAPTURE_ACTION {
                let op = match generator.choose(3) {
                    0 => Op::Remove { path: path.clone() },
                    1 => Op::InvalidateSubtree {
                        path: path.clone(),
                        reason: InvalidateReason::Requested,
                    },
                    _ if model.has_known_ancestry(&path) => {
                        let kind =
                            [EntryKind::File, EntryKind::Dir, EntryKind::Symlink, EntryKind::Other]
                                [generator.choose(4)];
                        Op::Upsert { path: path.clone(), kind, attrs: attrs(generator.next()) }
                    }
                    _ => Op::Remove { path: path.clone() },
                };
                pending.push(Pending {
                    engine: index.expectation(&path),
                    model: model.capture(&path),
                    op: op.clone(),
                });
                trace.push(format!("{step:03} capture {op:?}"));
                assert_equivalent(&mut index, &mut model, seed, &trace);
                continue;
            }

            let (observation, model_ops, label) = if action == APPLY_CAPTURED_ACTION
                && !pending.is_empty()
            {
                let captured = pending.remove(generator.choose(pending.len()));
                (
                    Observation::from_ops(vec![ObservationOp::if_state(
                        captured.op.clone(),
                        captured.engine,
                    )]),
                    vec![ModelOp {
                        op: captured.op.clone(),
                        condition: ModelCondition::State(captured.model),
                    }],
                    format!("conditional {:?}", captured.op),
                )
            } else {
                let ops = match action {
                    0..=4 => {
                        let kind =
                            [EntryKind::File, EntryKind::Dir, EntryKind::Symlink, EntryKind::Other]
                                [generator.choose(4)];
                        let op =
                            Op::Upsert { path: path.clone(), kind, attrs: attrs(generator.next()) };
                        parent_first_upsert(&model, op, &mut generator)
                    }
                    5 => vec![Op::Remove { path: path.clone() }],
                    6 => vec![Op::InvalidateSubtree {
                        path: path.clone(),
                        reason: [
                            InvalidateReason::WatchOverflow,
                            InvalidateReason::UnpairedRename,
                            InvalidateReason::WatchSetupRace,
                            InvalidateReason::WatchRegistrationFailed,
                            InvalidateReason::PeriodicSweep,
                            InvalidateReason::VerificationFailed,
                            InvalidateReason::WatchContention,
                            InvalidateReason::Requested,
                        ][generator.choose(8)],
                    }],
                    7 => model.nodes.get(&path).map_or_else(
                        || vec![Op::Remove { path: path.clone() }],
                        |node| {
                            vec![Op::Upsert {
                                path: path.clone(),
                                kind: node.kind,
                                attrs: node.attrs,
                            }]
                        },
                    ),
                    _ => parent_first_upsert(
                        &model,
                        Op::Upsert {
                            path: PathBuf::from("ordered/child/value.txt"),
                            kind: EntryKind::File,
                            attrs: attrs(generator.next()),
                        },
                        &mut generator,
                    ),
                };
                (
                    Observation::new(ops.clone()),
                    ops.iter()
                        .cloned()
                        .map(|op| ModelOp { op, condition: ModelCondition::Any })
                        .collect(),
                    format!("unconditional {ops:?}"),
                )
            };
            trace.push(format!("{step:03} {label}"));
            let actual = index.apply(&observation).expect("generated paths are valid");
            let expected = model.apply(&model_ops);
            assert_eq!(
                actual,
                expected,
                "outcome mismatch\nseed={seed:#018x}\n{}",
                trace.join("\n")
            );
            assert_equivalent(&mut index, &mut model, seed, &trace);
            // A complete index with no scan depth is the one whose tree reads each row's
            // activity from the maintained roll-up, so every tree compared here read it.
            assert_eq!(model.state.coverage, Coverage::Complete, "seed={seed:#018x}");
        }
    }
}

#[test]
fn reconciliation_state_only_commits_match_the_independent_model() {
    let dir = tempfile::tempdir().expect("temporary root");
    std::fs::write(dir.path().join("file.txt"), b"stable").expect("fixture file");
    let config = fdu_core::ScanConfig::default();
    let (mut index, _) = fdu_core::scan::scan_into_index(dir.path(), &config).expect("baseline");
    let before = index.clock();
    let mut model = Model::new();
    let started_at = model.begin_reconcile(Path::new(""));
    model.finish_reconcile(Path::new(""), started_at, true);

    let mut observed_commits = Vec::new();
    let report = fdu_core::scan::reconcile(&mut index, &config, &mut |commit| {
        observed_commits.push(commit.clone());
    })
    .expect("unchanged reconciliation");

    assert!(report.is_complete());
    let actual = index.since(before);
    let (expected_commits, expected_truncated) = model.since(Clock::ZERO);
    assert_eq!(observed_commits, expected_commits);
    assert_eq!(actual.commits, expected_commits);
    assert_eq!(actual.truncated, expected_truncated);
}

#[test]
fn delayed_observations_reject_present_and_absent_aba() {
    let mut index = Index::new("/model-root");
    let mut model = Model::new();
    let initial = Op::Upsert { path: "file.txt".into(), kind: EntryKind::File, attrs: attrs(7) };
    let initial_model = ModelOp { op: initial.clone(), condition: ModelCondition::Any };
    index.apply(&Observation::new(vec![initial])).expect("initial");
    model.apply(&[initial_model]);

    let delayed_path = Path::new("file.txt");
    let engine_expected = index.expectation(delayed_path);
    let model_expected = model.capture(delayed_path);
    let absent_path = Path::new("later.txt");
    let engine_absent = index.expectation(absent_path);
    let model_absent = model.capture(absent_path);

    for op in [
        Op::Remove { path: delayed_path.into() },
        Op::Upsert { path: delayed_path.into(), kind: EntryKind::File, attrs: attrs(7) },
        Op::Upsert { path: absent_path.into(), kind: EntryKind::File, attrs: attrs(9) },
        Op::Remove { path: absent_path.into() },
    ] {
        index.apply(&Observation::new(vec![op.clone()])).expect("ABA mutation");
        model.apply(&[ModelOp { op, condition: ModelCondition::Any }]);
    }

    let present_update =
        Op::Upsert { path: delayed_path.into(), kind: EntryKind::File, attrs: attrs(70) };
    let absent_update =
        Op::Upsert { path: absent_path.into(), kind: EntryKind::File, attrs: attrs(90) };
    let actual = index
        .apply(&Observation::from_ops(vec![
            ObservationOp::if_state(present_update.clone(), engine_expected),
            ObservationOp::if_state(absent_update.clone(), engine_absent),
        ]))
        .expect("delayed observation");
    let expected = model.apply(&[
        ModelOp { op: present_update, condition: ModelCondition::State(model_expected) },
        ModelOp { op: absent_update, condition: ModelCondition::State(model_absent) },
    ]);

    assert_eq!(actual, expected);
    assert_eq!(actual.stats.stale, 2);
    assert!(actual.commit.is_none());
    assert_equivalent(&mut index, &mut model, 0xaba, &["named ABA regression".into()]);
}

#[test]
fn lowering_a_nested_max_repairs_ancestors_above_an_already_correct_parent() {
    // Minimized from seed 0x18f49a22d71c6501. The leaf's single-child parent becomes
    // correct during differential re-merge, while the root still has another file to
    // compare. An early-exit repair walk used to leave the old leaf maximum at root.
    let mut index = Index::new("/model-root");
    let mut model = Model::new();
    let initial = vec![
        Op::Upsert { path: "nested".into(), kind: EntryKind::Dir, attrs: attrs(1) },
        Op::Upsert { path: "nested/only".into(), kind: EntryKind::Dir, attrs: attrs(2) },
        Op::Upsert {
            path: "nested/only/value.txt".into(),
            kind: EntryKind::File,
            attrs: attrs(38),
        },
        Op::Upsert { path: "sibling.txt".into(), kind: EntryKind::File, attrs: attrs(35) },
    ];
    index.apply(&Observation::new(initial.clone())).expect("initial tree");
    model.apply(
        &initial
            .into_iter()
            .map(|op| ModelOp { op, condition: ModelCondition::Any })
            .collect::<Vec<_>>(),
    );
    let lower =
        Op::Upsert { path: "nested/only/value.txt".into(), kind: EntryKind::File, attrs: attrs(1) };
    index.apply(&Observation::new(vec![lower.clone()])).expect("lower nested max");
    model.apply(&[ModelOp { op: lower, condition: ModelCondition::Any }]);

    assert_equivalent(
        &mut index,
        &mut model,
        0x18f4_9a22_d71c_6501,
        &["minimized nested newest-mtime regression".into()],
    );
}

#[test]
fn maximum_recomputation_excludes_symlinks_and_special_objects() {
    // Minimized from the same generated trace. Incremental contributions exclude
    // non-files, but the old full repair path accidentally read every non-directory's
    // mtime and could promote a symlink or special object to the directory maximum.
    let mut index = Index::new("/model-root");
    let mut model = Model::new();
    let initial = vec![
        Op::Upsert { path: "kept.txt".into(), kind: EntryKind::File, attrs: attrs(28) },
        Op::Upsert { path: "link".into(), kind: EntryKind::Symlink, attrs: attrs(37) },
        Op::Upsert { path: "lowered.txt".into(), kind: EntryKind::File, attrs: attrs(38) },
    ];
    index.apply(&Observation::new(initial.clone())).expect("initial tree");
    model.apply(
        &initial
            .into_iter()
            .map(|op| ModelOp { op, condition: ModelCondition::Any })
            .collect::<Vec<_>>(),
    );
    let lower = Op::Upsert { path: "lowered.txt".into(), kind: EntryKind::File, attrs: attrs(1) };
    index.apply(&Observation::new(vec![lower.clone()])).expect("lower file max");
    model.apply(&[ModelOp { op: lower, condition: ModelCondition::Any }]);

    assert_equivalent(
        &mut index,
        &mut model,
        0x18f4_9a22_d71c_6501,
        &["minimized non-file newest-mtime regression".into()],
    );
}

#[test]
fn mixed_structural_batches_match_the_independent_model() {
    for width in [1_u64, 257] {
        let mut index = Index::new("/model-root");
        let mut model = Model::new();
        let put = |path: &str, kind, value| Op::Upsert {
            path: PathBuf::from(path),
            kind,
            attrs: attrs(value),
        };
        let mut initial = vec![
            put("tree", EntryKind::Dir, 1),
            put("tree/deep", EntryKind::Dir, 2),
            put("survivor", EntryKind::Dir, 3),
        ];
        // Deliberately interleave sibling groups in reverse numeric order. Temporary lookup
        // storage must not impose an ordering on the public observation or its commit.
        for entry in (0..width).rev() {
            initial.push(put(&format!("tree/deep/{entry}.txt"), EntryKind::File, entry));
            initial.push(put(&format!("survivor/{entry}.txt"), EntryKind::File, entry));
        }
        let edits = vec![
            put("transient", EntryKind::Dir, 4),
            put("transient/old.txt", EntryKind::File, 5),
            Op::Remove { path: "tree".into() },
            put("tree", EntryKind::File, 6),
            put("tree", EntryKind::Dir, 7),
            put("tree/deep", EntryKind::Dir, 8),
            put("tree/deep/recreated.txt", EntryKind::File, 9),
            put("transient", EntryKind::File, 10),
            put("transient", EntryKind::Dir, 11),
            put("transient/new.txt", EntryKind::File, 12),
            Op::Remove { path: "survivor/0.txt".into() },
            put("survivor/0.txt", EntryKind::File, 13),
            Op::Remove { path: "missing".into() },
            put("tree/deep/recreated.txt", EntryKind::File, 14),
        ];
        for (label, ops) in [("initial", initial), ("mixed replacements", edits)] {
            let actual = index.apply(&Observation::new(ops.clone())).expect(label);
            let expected = model.apply(
                &ops.into_iter()
                    .map(|op| ModelOp { op, condition: ModelCondition::Any })
                    .collect::<Vec<_>>(),
            );

            assert_eq!(actual, expected, "{label}, width={width}");
            assert_equivalent(&mut index, &mut model, width, &[label.into()]);
        }
    }
}

#[test]
fn recreated_parent_does_not_restore_removed_batch_ancestry() {
    let mut index = Index::new("/model-root");
    let mut model = Model::new();
    let error = index
        .apply(&Observation::new(vec![
            Op::Upsert { path: "tree".into(), kind: EntryKind::Dir, attrs: attrs(1) },
            Op::Upsert { path: "tree/old".into(), kind: EntryKind::Dir, attrs: attrs(2) },
            Op::Remove { path: "tree".into() },
            Op::Upsert { path: "tree".into(), kind: EntryKind::Dir, attrs: attrs(3) },
            Op::Upsert {
                path: "tree/old/ghost.txt".into(),
                kind: EntryKind::File,
                attrs: attrs(4),
            },
        ]))
        .expect_err("recreating a directory does not recreate its former children");

    assert!(matches!(
        error,
        fdu_core::Error::UnknownAncestry { path, reconcile_from }
            if path == Path::new("tree/old/ghost.txt") && reconcile_from == Path::new("tree")
    ));
    assert_equivalent(&mut index, &mut model, 0x0bad, &["rejected recreated ancestry".into()]);
}

#[test]
fn invalid_observation_is_atomic_and_does_not_advance_the_model() {
    let mut index = Index::new("/model-root");
    let mut model = Model::new();
    let before = index.clone();
    let error = index
        .apply(&Observation::new(vec![
            Op::Upsert {
                path: "would-have-applied.txt".into(),
                kind: EntryKind::File,
                attrs: attrs(1),
            },
            Op::Remove { path: "../escape".into() },
        ]))
        .expect_err("invalid path must refuse the complete observation");

    assert!(matches!(error, fdu_core::Error::PathEscapesRoot(_)));
    assert_eq!(index.clock(), before.clock());
    assert_eq!(index.total(), before.total());
    assert_eq!(index.len(), before.len());
    assert_equivalent(&mut index, &mut model, 0xbad, &["invalid batch".into()]);
}

#[test]
fn bounded_journal_reports_loss_at_the_same_clock_as_the_model() {
    let mut index = Index::new("/model-root");
    let mut model = Model::new();
    // A long path makes each commit cost kibibytes, so the byte budget overflows in
    // hundreds of commits rather than millions. Stop one commit after the model first
    // dropped history, so the loss is settled on both sides.
    let path = PathBuf::from(format!("{}.txt", "changing-".repeat(512)));
    let mut value = 0_u64;
    let mut lost_at = None;
    loop {
        let op = Op::Upsert { path: path.clone(), kind: EntryKind::File, attrs: attrs(value) };
        index.apply(&Observation::new(vec![op.clone()])).expect("journal mutation");
        model.apply(&[ModelOp { op, condition: ModelCondition::Any }]);
        value += 1;
        assert!(value < 1_000_000, "the model journal never overflowed");
        if lost_at.is_none() && model.journal_floor > Clock::ZERO {
            lost_at = Some(value);
        }
        if lost_at.is_some_and(|at| value > at) {
            break;
        }
    }

    let actual = index.since(Clock::ZERO);
    let (expected_commits, expected_truncated) = model.since(Clock::ZERO);
    assert_eq!(actual.truncated, expected_truncated);
    assert_eq!(actual.commits, expected_commits);
    assert!(actual.truncated);
    assert_ne!(actual.commits, Vec::<fdu_core::Commit>::new());
}

#[cfg(unix)]
#[test]
fn non_unicode_names_remain_distinct_in_the_model_and_index() {
    use std::os::unix::ffi::OsStringExt;

    let first = PathBuf::from(OsString::from_vec(vec![b'n', 0x80, b'.', b'R', b'S']));
    let second = PathBuf::from(OsString::from_vec(vec![b'n', 0x81, b'.', b'R', b'S']));
    let ops = vec![
        Op::Upsert { path: first, kind: EntryKind::File, attrs: attrs(10) },
        Op::Upsert { path: second, kind: EntryKind::File, attrs: attrs(20) },
    ];
    let mut index = Index::new("/model-root");
    let mut model = Model::new();
    let actual = index.apply(&Observation::new(ops.clone())).expect("native names");
    let expected = model.apply(
        &ops.into_iter()
            .map(|op| ModelOp { op, condition: ModelCondition::Any })
            .collect::<Vec<_>>(),
    );

    assert_eq!(actual, expected);
    assert_equivalent(&mut index, &mut model, 0x80_81, &["non-Unicode names".into()]);
}
