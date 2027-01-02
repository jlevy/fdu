//! Ownership and joined shutdown for one long-lived opened root.
//!
//! [`OpenedIndex`] is the public behavior surface. Its private shared state contains
//! data and synchronization only; it is deliberately not a second API-shaped service.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

#[cfg(test)]
use crate::EntryKind;
#[cfg(test)]
use crate::Observation;
use crate::index::{DiscoveryCommit, DiscoveryTransition};
use crate::scan::ReconcileControl;
use crate::{Error, Index, IndexHandle, ObservationOp, Op, Result, ScanConfig, SessionId};

mod continuation;
#[cfg(all(test, feature = "watch"))]
mod golden_support;
#[cfg(all(test, feature = "watch"))]
mod golden_tests;
mod journal;
pub(crate) mod read;

pub use journal::ChangeCancel;

/// First ordinal reserved for a minted session; zero never identifies a live owner.
const FIRST_SESSION_ORDINAL: u64 = 1;
/// FNV-1a offset used to mix the process and open instance into an opaque identity.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a prime used for the opened-root identity mix.
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
/// Nonzero fallback for the reserved zero identity.
const FIRST_SESSION_ID: u64 = 1;
/// Maximum paths accepted by one best-effort priority request.
pub const MAX_PRIORITY_PATHS: usize = 64;
/// Maximum paths accepted by one refresh operation.
pub const MAX_REFRESH_PATHS: usize = 1_024;
#[cfg(test)]
/// Deadline for a missing deterministic test barrier to fail instead of hanging.
const TEST_GATE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Identity of one live opened-root lifetime.
///
/// The value is process-local, opaque, and never persisted. It prevents a future cursor
/// or continuation from being accepted by another open whose sequence also began at
/// zero; it is not a credential.
impl crate::SessionId {
    fn mint() -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(FIRST_SESSION_ORDINAL);

        let ordinal = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| current.checked_add(1))
            .map_err(|_| Error::OpenedIdentityExhausted)?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| {
                u64::try_from(elapsed.as_nanos() & u128::from(u64::MAX)).unwrap_or(0)
            });
        let process = u64::from(std::process::id());
        let mut hash = FNV_OFFSET_BASIS;
        for byte in nanos
            .to_le_bytes()
            .iter()
            .chain(process.to_le_bytes().iter())
            .chain(ordinal.to_le_bytes().iter())
        {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        Ok(Self(hash.max(FIRST_SESSION_ID)))
    }
}

/// Resource bounds applied to progressive discovery.
///
/// The first version deliberately has one measured resource: retained regular files.
/// The value is execution policy, not semantic scan scope, and therefore is absent from
/// [`crate::ScanScope`] and snapshot identity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DiscoveryBudget {
    /// Maximum regular files retained, or no limit when absent.
    pub max_files: Option<u64>,
}

/// Configuration for a long-lived [`OpenedIndex`].
///
/// Scope and execution settings are flat here because each is one independent decision;
/// display depth is absent by design and belongs to a read request. The options bind
/// progressive discovery, exact-history bounds, and optional live observation without
/// changing the one-shot API.
#[derive(Clone, Debug)]
pub struct OpenOptions {
    /// Ops per committed discovery batch.
    pub batch_size: usize,
    /// Follow directory symlinks when the configured platform semantics support it.
    pub follow_symlinks: bool,
    /// Stay on the filesystem containing the opened root.
    pub one_filesystem: bool,
    /// Hidden-component admission, or `None` to retain every component.
    pub hidden: Option<Arc<crate::HiddenPolicy>>,
    /// Exclude objects other than files, directories, and symlinks.
    pub exclude_special: bool,
    /// File-type rules, or `None` for the rules compiled into fdu.
    pub types: Option<Arc<crate::classify::TypeRegistry>>,
    /// Resource policy for the cold progressive walk.
    pub budget: DiscoveryBudget,
    /// Optional filesystem observation captured before cold discovery begins.
    #[cfg(feature = "watch")]
    pub observation: Option<crate::watch::WatchConfig>,
    /// Test-only replacement for the native event source.
    #[cfg(all(feature = "watch", test))]
    #[doc(hidden)]
    pub observation_script: Option<PathBuf>,
    /// Approximate bytes the exact commit journal may retain, as
    /// [`crate::Commit::retained_cost`] estimates them; see
    /// [`crate::DEFAULT_JOURNAL_CAPACITY_BYTES`] for the default and why there is no
    /// unbounded setting. [`OpenedIndex::open`] refuses a budget below
    /// [`crate::MIN_JOURNAL_CAPACITY_BYTES`] with [`Error::JournalCapacityTooSmall`].
    pub journal_capacity_bytes: usize,
    /// The budget and the line limit `.gitignore` files are applied under. See
    /// [`ScanConfig::control_limits`]: a refused file ends nothing, and
    /// [`crate::ReadDiagnostics::controls`] names it and the limit that fired.
    pub control_limits: crate::control::ControlLimits,
}

impl Default for OpenOptions {
    fn default() -> Self {
        let scan = ScanConfig::default();
        Self {
            batch_size: scan.batch_size,
            follow_symlinks: scan.follow_symlinks,
            one_filesystem: scan.one_filesystem,
            hidden: scan.hidden,
            exclude_special: scan.exclude_special,
            types: scan.types,
            budget: DiscoveryBudget::default(),
            #[cfg(feature = "watch")]
            observation: None,
            #[cfg(all(feature = "watch", test))]
            observation_script: None,
            journal_capacity_bytes: crate::DEFAULT_JOURNAL_CAPACITY_BYTES,
            control_limits: scan.control_limits,
        }
    }
}

impl OpenOptions {
    /// Construct a validated cold-progressive plan from these options and a delivery.
    pub fn plan(&self, root: &Path, delivery: &crate::query::Delivery) -> Result<crate::Plan> {
        let scan = self.clone().into_parts().0;
        let basis = crate::query::Basis {
            root: root.into(),
            scope: scan.into(),
            content: crate::content::AnalysisSet::NONE,
        };
        let request = crate::query::Request::new(
            basis,
            crate::query::Query::default(),
            std::time::SystemTime::now(),
        );
        crate::plan(&request, delivery, crate::Route::Opened).map_err(Error::InvalidRequest)
    }

    fn into_parts(self) -> (ScanConfig, DiscoveryBudget, usize) {
        let scan = ScanConfig {
            max_depth: None,
            batch_size: self.batch_size,
            follow_symlinks: self.follow_symlinks,
            one_filesystem: self.one_filesystem,
            hidden: self.hidden,
            exclude_special: self.exclude_special,
            // The first opened-root scheduler is intentionally one parent-first
            // producer. Parallel I/O is an internal optimization, not a public
            // semantic or tuning promise for this new API. `crate::plan` refuses a
            // `Route::Opened` delivery that asks for another worker count or order, so
            // nothing a caller asked for is dropped here.
            threads: Some(1),
            order: crate::ScanOrder::BreadthFirst,
            types: self.types,
            // Never optional here: the basis an opened root holds says control state is
            // always observed, and this scan is what makes that true.
            read_controls: OpenedIndex::basis().scope.read_controls,
            population: crate::query::IgnoredEntries::Include,
            control_limits: self.control_limits,
            // An opened root reports through its own `DiscoveryProgress`, which is
            // state the lifecycle publishes rather than a count of work done.
            progress: None,
        };
        (scan, self.budget, self.journal_capacity_bytes)
    }
}

/// A long-lived, synchronously controlled filesystem index.
///
/// Clones are cheap references to one authority. Calling [`Self::close`] through any
/// clone cancels and joins every worker owned by that authority, and every concurrent
/// caller receives the same stored terminal outcome.
///
/// # Bounds
///
/// Every request is bounded in what it may name, every flat page, count, and report in its
/// work allowance, and the continuations, commit impacts, issues, and journal kept beside
/// the index in what they may retain. Each such bound, or for the journal its minimum and
/// default, is a public constant, so a caller sizes its requests from these values rather
/// than copying them. Python exports the same names from `fdu.opened`. A request past an
/// input bound is refused whole with a typed error naming the limit, never truncated.
///
/// Three costs have no constant. Discovery retains every entry under the root unless
/// [`DiscoveryBudget::max_files`] caps its regular files. A [`Self::refresh`] of a
/// directory walks that whole subtree, since only the number of paths it names is bounded.
/// And a tree page stops at its allowance but may read past it first, until it has a row
/// and through one search for the next parent ([`crate::PageRequest::max_work`]).
///
/// | Constant | Bounds |
/// | --- | --- |
/// | [`crate::MAX_READ_PROJECTIONS`] | Projections in one [`Self::read`] |
/// | [`crate::MAX_LOOKUP_PATHS`] | Paths in one [`crate::ReadProjection::LookupMany`] |
/// | [`crate::MAX_PAGE_ROWS`] | [`crate::PageRequest::limit`] |
/// | [`crate::MAX_PAGE_WORK`] | Every `max_work`: pages, counts, and reports |
/// | [`crate::MAX_COUNT_CAP`] | An aggregate's `count_cap`; [`crate::DEFAULT_COUNT_CAP`] is the usual one |
/// | [`crate::MAX_REPORT_VIEWS`] | Views and omitted-view records in one report projection |
/// | [`crate::MAX_CONTINUATIONS`] | Continuations retained at once; the oldest is evicted |
/// | [`crate::MAX_CONTINUATION_RECORD_BYTES`] | One continuation record's retained payload |
/// | [`MAX_REFRESH_PATHS`] | Paths in one [`Self::refresh`] |
/// | [`MAX_PRIORITY_PATHS`] | Paths in one [`Self::prioritize`] |
/// | [`crate::MAX_REMOVED_SUBTREES`], [`crate::MAX_CHANGED_PATHS`], [`crate::MAX_ANCESTOR_PATHS`] | Structured impact path lists before escalating to `all_dirty` |
/// | [`crate::MAX_RETAINED_ISSUES`] | Issues retained with detail; the rest are counted |
/// | [`crate::MAX_ISSUE_MESSAGE_BYTES`], [`crate::MAX_ISSUE_PATH_BYTES`] | One issue's message and path |
/// | [`crate::MIN_JOURNAL_CAPACITY_BYTES`] | The smallest journal budget [`OpenOptions`] accepts; [`crate::DEFAULT_JOURNAL_CAPACITY_BYTES`] is the default |
#[derive(Clone)]
pub struct OpenedIndex {
    state: Arc<OpenedState>,
}

impl std::fmt::Debug for OpenedIndex {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OpenedIndex")
            .field("session", &self.state.session)
            .field("root", &self.state.root)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
fn open_fixture(root: &Path, options: OpenOptions) -> Result<OpenedIndex> {
    let mut delivery = crate::query::Delivery::new(crate::CachePolicy::Off, None);
    delivery.batch_size = options.batch_size;
    let plan = options.plan(root, &delivery)?;
    OpenedIndex::open(&plan, options)
}

impl OpenedIndex {
    /// The basis every opened root holds, stated once for every route into one.
    ///
    /// No analyzers, because an opened root runs none, and control state always observed,
    /// because its ignored and unignored partitions are part of what it serves --
    /// [`OpenOptions`] has no switch for either, and reads this rather than restating it.
    /// The root is empty because no rule in the request model compares roots and an opened
    /// read names none: it asks the root it already holds.
    ///
    /// Stated rather than read back from the retained index, so a read is refused before
    /// any stored state is touched, which is where every other surface refuses one.
    pub fn basis() -> crate::query::Basis {
        Self::basis_with_types(None)
    }

    /// The basis of an opened root carrying `types` as its active type registry.
    pub(crate) fn basis_with_types(
        types: Option<Arc<crate::classify::TypeRegistry>>,
    ) -> crate::query::Basis {
        crate::query::Basis {
            root: PathBuf::new(),
            scope: crate::query::Scope {
                read_controls: true,
                types,
                ..crate::query::Scope::default()
            },
            content: crate::content::AnalysisSet::NONE,
        }
    }

    /// The immutable type registry active on this opened root.
    pub fn types(&self) -> Arc<crate::classify::TypeRegistry> {
        self.state
            .index
            .read_with(crate::Index::types_shared)
            .unwrap_or_else(|_| crate::classify::TypeRegistry::compiled_shared())
    }

    /// Open one live root without changing the existing blocking [`crate::open`] API.
    ///
    /// This constructor validates and binds the root and semantic configuration, starts
    /// cold progressive discovery, and captures optional observation before that
    /// baseline begins. No cache image or second mutable index is created here.
    pub fn open(plan: &crate::Plan, mut options: OpenOptions) -> Result<Self> {
        if plan.route() != crate::Route::Opened {
            return Err(Error::InvalidRequest(crate::query::RequestError::DeliveryUnsupported {
                route: "opened",
                reason: "expected an opened-root execution plan",
            }));
        }
        let basis = plan.basis();
        options.clone().into_parts().0.validate_for_scope(basis.scope.scope())?;
        options.batch_size = plan.delivery().batch_size;
        let root = basis.root.as_path();
        #[cfg(test)]
        let opened = Self::open_inner(root, options, Arc::default());
        #[cfg(not(test))]
        let opened = Self::open_inner(root, options);
        opened
    }

    #[cfg(not(test))]
    fn open_inner(root: &Path, options: OpenOptions) -> Result<Self> {
        Self::build(root, options)
    }

    #[cfg(test)]
    fn open_inner(root: &Path, options: OpenOptions, controls: Arc<TestControls>) -> Result<Self> {
        Self::build(root, options, controls)
    }

    #[cfg(not(test))]
    fn build(root: &Path, options: OpenOptions) -> Result<Self> {
        let state = OpenedState::new(root, options)?;
        let opened = Self { state: Arc::new(state) };
        opened.start_discovery()?;
        #[cfg(feature = "watch")]
        if let Err(error) = opened.start_observation() {
            let _ = opened.close();
            return Err(error);
        }
        Ok(opened)
    }

    #[cfg(test)]
    fn build(root: &Path, options: OpenOptions, controls: Arc<TestControls>) -> Result<Self> {
        let state = OpenedState::new(root, options, controls)?;
        let opened = Self { state: Arc::new(state) };
        if opened.state.test_controls.discovery_disabled.load(Ordering::Acquire) {
            #[cfg(feature = "watch")]
            opened.publish_pending_observation_unavailable()?;
        } else {
            opened.start_discovery()?;
        }
        #[cfg(feature = "watch")]
        if let Err(error) = opened.start_observation() {
            let _ = opened.close();
            return Err(error);
        }
        Ok(opened)
    }

    /// Cancel and join all work owned by this opened root.
    ///
    /// The first caller performs shutdown. Concurrent and repeated callers wait for or
    /// replay its stored terminal outcome; success is never reported while a worker is
    /// still live.
    pub fn close(&self) -> Result<()> {
        self.state.shutdown()
    }

    /// Reorder pending discovery toward the supplied relative paths.
    ///
    /// This is a bounded best-effort scheduling hint. It does not change scope, facts,
    /// lifecycle state, or the index clock, and paths that are already complete simply
    /// have no effect.
    ///
    /// Each call replaces the whole priority set rather than adding to it: the paths an
    /// earlier call named stop being prioritized, and an empty slice clears the set. One
    /// call takes at most [`MAX_PRIORITY_PATHS`] paths, and more is refused with
    /// [`crate::Error::PriorityPathLimit`] rather than truncated, so a caller with a longer
    /// list cannot chunk it across calls: only the last chunk would count. A prioritized
    /// path pulls its ancestors and its whole pending subtree ahead of other work.
    pub fn prioritize(&self, paths: &[crate::EntryPath]) -> Result<()> {
        self.ensure_open()?;
        if paths.len() > MAX_PRIORITY_PATHS {
            return Err(Error::PriorityPathLimit {
                attempted: paths.len(),
                limit: MAX_PRIORITY_PATHS,
            });
        }
        if self.state.index.state()?.phase == crate::LifecyclePhase::Stopped {
            return Err(Error::OpenedIndexStopped);
        }
        let mut normalized = Vec::with_capacity(paths.len());
        for path in paths {
            normalized.push(path.to_native_normalized()?);
        }
        normalized.sort();
        normalized.dedup();
        self.state.frontier.prioritize(normalized);
        Ok(())
    }

    /// Return requested projections from one committed version and state boundary.
    ///
    /// # Errors
    ///
    /// The whole read fails only when no projection in it can be trusted: the request's
    /// shape is invalid (a bound out of range, too many projections, a path that escapes the
    /// root, a continuation another root issued or this one never did), the root is closed,
    /// or [`crate::ReadRequest::expected`] or a continuation pins a version the index no
    /// longer holds. What one projection finds at the pinned version -- including a
    /// continuation this root issued and has since consumed or evicted -- is that
    /// projection's [`crate::ProjectionRefusal`] instead, returned in its position while
    /// every other projection answers.
    ///
    /// The lifecycle lock guards only the phase check. The projection's coherence comes
    /// from the index read boundary, which any number of readers share, so holding the
    /// lifecycle lock across it would serialize every read with every other read and with
    /// refresh, worker registration, and the start of close. A read that races close cannot
    /// leave state behind: the continuation table refuses records once shutdown clears it.
    pub fn read(&self, request: crate::ReadRequest) -> Result<crate::ReadResponse> {
        self.ensure_open()?;
        read::read(self, request)
    }

    /// Return exact commits after one version, waiting up to the supplied timeout.
    ///
    /// A poll waiting on an idle journal returns as soon as an owned worker panics, with
    /// [`Error::OpenedWorkerPanicked`] naming the worker -- the cause [`Self::close`] will
    /// report -- rather than at its timeout. Commits retained before the panic are still
    /// returned first, unless the panic struck inside a commit: that poisons the index,
    /// which leaves nothing to read. A poll parked on the journal then reports the panic.
    /// A poll already reading when the commit panics can observe the poisoned index before
    /// the worker has recorded its panic, and returns [`Error::IndexLockPoisoned`]; the
    /// panic is recorded moments later, and [`Self::close`] names it either way.
    pub fn changes(&self, request: crate::ChangeRequest) -> Result<crate::ChangePoll> {
        self.ensure_open()?;
        journal::poll(self, request, None)
    }

    /// [`Self::changes`], and stop waiting when `cancel` is cancelled.
    ///
    /// A poll that would wait returns [`crate::ChangeOutcome::Idle`] with its cursor
    /// unmoved as soon as [`ChangeCancel::cancel`] is called, from any thread, or at once
    /// if it already was; one that finds retained commits returns them as `changes`
    /// would. The root stays open and other waiters keep waiting, so this, not
    /// [`Self::close`], is how one caller stops one poll.
    pub fn changes_cancellable(
        &self,
        request: crate::ChangeRequest,
        cancel: &ChangeCancel,
    ) -> Result<crate::ChangePoll> {
        self.ensure_open()?;
        journal::poll(self, request, Some(cancel))
    }

    /// Verify a bounded set of relative paths and conditionally commit exact changes.
    ///
    /// Inputs are classified as one set: duplicates are removed, descendants covered
    /// by an accepted ancestor cost no second walk, and an empty set is a no-op. The
    /// returned `(after, version]` interval is safe as the next journal boundary even
    /// when another producer committed concurrently.
    ///
    /// A refresh commits what it finds and then closes in one commit that records each
    /// verified path. Every directory walk is announced before it commits anything, by
    /// marking its scope [`crate::Freshness::Reconciling`], because it can commit in several
    /// steps: a walk of a directory the root holds is announced at the start, all of them in
    /// one commit, and a path the root held as a file, a symlink, or nothing is announced
    /// only if its walk finds a directory there and no newer verification has superseded
    /// it, since a superseded walk commits nothing. A file or a missing path is verified in
    /// one step, so a refresh that walks no directory and finds nothing changed moves the
    /// version once, with no fact changed.
    pub fn refresh(&self, paths: &[crate::EntryPath]) -> Result<crate::RefreshResult> {
        let _active = self.state.begin_refresh()?;
        if paths.len() > MAX_REFRESH_PATHS {
            return Err(Error::RefreshPathLimit {
                attempted: paths.len(),
                limit: MAX_REFRESH_PATHS,
            });
        }
        let native_paths: Vec<PathBuf> =
            paths.iter().map(crate::EntryPath::to_refresh_native).collect();
        let control = OpenedReconcileControl { state: &self.state };
        let (after, initial_state) = self.version_and_state()?;
        // A stopped partial root remains readable and may verify work that proves it
        // cannot expand retained truth. Before that terminal state, the exact commit
        // boundary arbitrates every file upsert against the shared budget.
        let forbid_expansion = initial_state.phase == crate::LifecyclePhase::Stopped
            && initial_state.coverage == crate::Coverage::Partial(crate::CoverageReason::Budget);
        let report = crate::scan::reconcile_paths_handle_controlled(
            &self.state.index,
            &native_paths,
            &self.state.scan,
            forbid_expansion,
            &control,
            &mut |_commit| self.state.journal.notify_commit(),
        )?;
        control.check_active()?;
        let (version, state, impact) = self.state.index.read_with(|index| {
            let scope = index.scope();
            let version = crate::EngineVersion {
                session: self.state.session,
                sequence: index.clock(),
                scope: scope.entry_scope(),
                semantics: scope.semantic_identity(),
            };
            let impact = index.impact_since(after.sequence);
            (version, index.state(), impact)
        })?;
        let mut issues = Vec::new();
        let mut omitted_issues = 0_u64;
        for error in &report.reconciliation.scan.errors {
            let issue = crate::Issue::from_error_under(&self.state.root, error);
            if issues.len() < crate::MAX_RETAINED_ISSUES {
                issues.push(issue);
            } else {
                omitted_issues = omitted_issues.saturating_add(1);
            }
        }
        if report.reconciliation.apply.resource_refused > 0 {
            let issue = crate::Issue::resource_budget(
                self.state
                    .budget
                    .max_files
                    .expect("resource refusal requires a configured file limit"),
            );
            if issues.len() < crate::MAX_RETAINED_ISSUES {
                issues.push(issue);
            } else {
                omitted_issues = omitted_issues.saturating_add(1);
            }
        }
        // A pass retired by newer verification closed its scope partial without an
        // error of its own: the receipt has to say so, or a caller sees a partial
        // state with nothing to retry.
        if report.reconciliation.retry_required() {
            let issue = crate::Issue::provider_failure(
                None,
                "reconciliation interrupted by newer verification; retry this refresh".to_string(),
            );
            if issues.len() < crate::MAX_RETAINED_ISSUES {
                issues.push(issue);
            } else {
                omitted_issues = omitted_issues.saturating_add(1);
            }
        }
        let work = crate::Work {
            observations: report.reconciliation.observations,
            unchanged: report.reconciliation.apply.unchanged,
            stale: report.reconciliation.apply.stale,
            resource_refused: report.reconciliation.apply.resource_refused,
            directories_read: report.reconciliation.scan.dirs_read,
            entries_visited: report.reconciliation.scan.entries,
            files_visited: report.reconciliation.scan.files_walked,
            bytes_visited: report.reconciliation.scan.bytes_walked,
            ..crate::Work::default()
        };
        Ok(crate::RefreshResult {
            after,
            version,
            state,
            accepted: report.accepted,
            rejected: report.rejected,
            impact,
            work,
            issues,
            omitted_issues,
        })
    }

    fn version_and_state(&self) -> Result<(crate::EngineVersion, crate::IndexState)> {
        self.state.index.read_with(|index| {
            let scope = index.scope();
            (
                crate::EngineVersion {
                    session: self.state.session,
                    sequence: index.clock(),
                    scope: scope.entry_scope(),
                    semantics: scope.semantic_identity(),
                },
                index.state(),
            )
        })
    }

    fn start_discovery(&self) -> Result<()> {
        #[cfg(feature = "watch")]
        let begin = {
            let has_observer =
                self.state.observer.lock().map_err(|_| Error::OpenedLifecyclePoisoned)?.is_some();
            let has_pending_unavailable = self
                .state
                .init_observation_unavailable
                .lock()
                .map_err(|_| Error::OpenedLifecyclePoisoned)?
                .is_some();
            if has_observer || has_pending_unavailable {
                DiscoveryTransition::BeginWithObservation(crate::ObservationState::Starting)
            } else {
                DiscoveryTransition::Begin
            }
        };
        #[cfg(not(feature = "watch"))]
        let begin = DiscoveryTransition::Begin;
        publish_discovery_transition(&self.state.index, &self.state.journal, begin)?;
        #[cfg(feature = "watch")]
        self.publish_pending_observation_unavailable()?;
        let root = self.state.root.clone();
        let index = self.state.index.clone();
        let journal = Arc::clone(&self.state.journal);
        let scan = self.state.scan.clone();
        let budget = self.state.budget;
        let frontier = Arc::clone(&self.state.frontier);
        #[cfg(feature = "watch")]
        let baseline = Arc::clone(&self.state.baseline);
        #[cfg(test)]
        let controls = Arc::clone(&self.state.test_controls);
        self.spawn_worker("discovery", move |cancellation| {
            #[cfg(feature = "watch")]
            let _baseline_finished = BaselineCompletion(baseline);
            #[cfg(test)]
            controls.reach(TestPoint::BeforeDiscovery);
            #[cfg(not(test))]
            let outcome =
                { run_discovery(&root, &index, &journal, &scan, budget, &frontier, &cancellation) };
            #[cfg(test)]
            let outcome = {
                run_discovery(
                    &root,
                    &index,
                    &journal,
                    &scan,
                    budget,
                    &frontier,
                    &cancellation,
                    &controls,
                )
            };
            if let Err(error) = outcome {
                let state = index.state()?;
                if state.phase == crate::LifecyclePhase::Discovering {
                    publish_discovery_transition(
                        &index,
                        &journal,
                        DiscoveryTransition::Failed(crate::Issue::from_error_under(&root, &error)),
                    )?;
                }
                return Err(error);
            }
            Ok(())
        })
    }

    #[cfg(feature = "watch")]
    fn publish_pending_observation_unavailable(&self) -> Result<()> {
        let pending = self
            .state
            .init_observation_unavailable
            .lock()
            .map_err(|_| Error::OpenedLifecyclePoisoned)?
            .take();
        if let Some(issue) = pending {
            publish_observation_transition(
                &self.state.index,
                &self.state.journal,
                crate::index::ObservationTransition::Unavailable(issue),
            )?;
        }
        Ok(())
    }

    #[cfg(feature = "watch")]
    fn start_observation(&self) -> Result<()> {
        let watcher =
            self.state.observer.lock().map_err(|_| Error::OpenedLifecyclePoisoned)?.take();
        let Some(watcher) = watcher else {
            return Ok(());
        };
        let root = self.state.root.clone();
        let index = self.state.index.clone();
        let journal = Arc::clone(&self.state.journal);
        let scan = self.state.scan.clone();
        let budget = self.state.budget;
        let baseline = Arc::clone(&self.state.baseline);
        #[cfg(test)]
        let controls = Arc::clone(&self.state.test_controls);
        self.spawn_worker("observation", move |cancellation| {
            let outcome = run_observation(
                watcher,
                &root,
                &index,
                &journal,
                &scan,
                budget,
                &baseline,
                &cancellation,
                #[cfg(test)]
                &controls,
            );
            if matches!(outcome, Err(Error::OpenedIndexClosed)) && cancellation.is_cancelled() {
                return Ok(());
            }
            if let Err(error) = outcome {
                if cancellation.is_cancelled() {
                    return Ok(());
                }
                if is_recoverable_observation_error(&error) {
                    publish_observation_transition(
                        &index,
                        &journal,
                        crate::index::ObservationTransition::Unavailable(
                            observation_unavailable_issue(&root, &error),
                        ),
                    )?;
                    return Ok(());
                }
                publish_observation_transition(
                    &index,
                    &journal,
                    crate::index::ObservationTransition::Failed(crate::Issue::from_error_under(
                        &root, &error,
                    )),
                )?;
                return Err(error);
            }
            Ok(())
        })
    }

    #[allow(dead_code)]
    fn ensure_open(&self) -> Result<()> {
        self.state.ensure_open()
    }

    /// Register one worker with the shared owner before it can race with close.
    ///
    /// The worker receives only cancellation, not a strong owner reference. Discovery
    /// and observation both use this boundary, which deterministic lifecycle tests
    /// exercise directly.
    #[allow(dead_code)]
    fn spawn_worker<F>(&self, name: &'static str, run: F) -> Result<()>
    where
        F: FnOnce(Arc<Cancellation>) -> Result<()> + Send + 'static,
    {
        let locked = self.state.lock_lifecycle();
        if locked.poisoned {
            return Err(Error::OpenedLifecyclePoisoned);
        }
        let mut lifecycle = locked.guard;
        if lifecycle.phase != OwnerPhase::Open {
            return Err(Error::OpenedIndexClosed);
        }

        let cancellation = Arc::clone(&self.state.cancellation);
        let journal = Arc::clone(&self.state.journal);
        let failures = Arc::clone(&self.state.failures);
        #[cfg(test)]
        let controls = Arc::clone(&self.state.test_controls);
        let worker = thread::Builder::new()
            .name(format!("fdu-{name}"))
            .spawn(move || {
                // The worker records its own failure as it leaves, and a panic is caught
                // for exactly that long before it resumes. Left to the join, a panic would
                // be learned of only at close -- a change poll blocked on the journal would
                // sleep to its timeout -- and close could report failures only in spawn
                // order, letting discovery's poisoned-lock error stand in for the panic
                // that poisoned it.
                let outcome =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(cancellation)));
                #[cfg(test)]
                {
                    if name != "discovery" {
                        controls.reach(TestPoint::BeforeWorkerExit);
                    }
                }
                match outcome {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => {
                        failures.record(CloseOutcome::WorkerFailed {
                            worker: name,
                            source: Arc::new(error),
                        });
                        journal.wake();
                    }
                    Err(payload) => {
                        failures.record(CloseOutcome::WorkerPanicked { worker: name });
                        journal.wake();
                        std::panic::resume_unwind(payload);
                    }
                }
            })
            .map_err(|source| Error::OpenedWorkerSpawn { worker: name, source })?;
        lifecycle.workers.push(Worker { name, handle: worker });
        Ok(())
    }

    #[cfg(test)]
    fn open_for_test(
        root: &Path,
        options: OpenOptions,
        controls: Arc<TestControls>,
    ) -> Result<Self> {
        Self::open_inner(root, options, controls)
    }
}

struct OpenedState {
    session: SessionId,
    root: std::path::PathBuf,
    index: IndexHandle,
    /// Retained for discovery and verified producers; semantic identity is also
    /// fixed in `index`, so this cannot reinterpret already-retained facts.
    #[allow(dead_code)]
    scan: ScanConfig,
    budget: DiscoveryBudget,
    frontier: Arc<DiscoveryFrontier>,
    continuations: Mutex<continuation::ContinuationTable>,
    journal: Arc<journal::JournalWait>,
    /// Worker failures in the order they happened; shared with the workers that record them.
    failures: Arc<WorkerFailures>,
    cancellation: Arc<Cancellation>,
    #[cfg(feature = "watch")]
    baseline: Arc<BaselineLatch>,
    #[cfg(feature = "watch")]
    observer: Mutex<Option<crate::watch::Watcher>>,
    #[cfg(feature = "watch")]
    init_observation_unavailable: Mutex<Option<crate::Issue>>,
    lifecycle: Mutex<Lifecycle>,
    lifecycle_changed: Condvar,
    #[cfg(test)]
    test_controls: Arc<TestControls>,
}

impl OpenedState {
    #[cfg(not(test))]
    fn new(root: &Path, options: OpenOptions) -> Result<Self> {
        Self::build(root, options)
    }

    #[cfg(test)]
    fn new(root: &Path, options: OpenOptions, controls: Arc<TestControls>) -> Result<Self> {
        Self::build(root, options, controls)
    }

    #[cfg(not(test))]
    fn build(root: &Path, options: OpenOptions) -> Result<Self> {
        #[cfg(feature = "watch")]
        let observation = options.observation;
        let (root, index, scan, budget) = bind_root(root, options)?;
        #[cfg(feature = "watch")]
        let (observer, init_unavailable) = if let Some(config) = observation {
            scan.validate_for_watch_scope(index.scope()?)?;
            match crate::watch::Watcher::for_scope(&root, config, scan.follow_symlinks) {
                Ok(watcher) => (Some(watcher), None),
                Err(error) if is_recoverable_observation_error(&error) => {
                    (None, Some(observation_unavailable_issue(&root, &error)))
                }
                Err(error) => return Err(error),
            }
        } else {
            (None, None)
        };
        Ok(Self {
            session: SessionId::mint()?,
            root,
            index,
            scan,
            budget,
            frontier: Arc::new(DiscoveryFrontier::new()),
            continuations: Mutex::new(continuation::ContinuationTable::default()),
            journal: Arc::new(journal::JournalWait::new()),
            failures: Arc::new(WorkerFailures::default()),
            cancellation: Arc::new(Cancellation::default()),
            #[cfg(feature = "watch")]
            baseline: Arc::new(BaselineLatch::default()),
            #[cfg(feature = "watch")]
            observer: Mutex::new(observer),
            #[cfg(feature = "watch")]
            init_observation_unavailable: Mutex::new(init_unavailable),
            lifecycle: Mutex::new(Lifecycle::default()),
            lifecycle_changed: Condvar::new(),
        })
    }

    #[cfg(test)]
    fn build(root: &Path, options: OpenOptions, controls: Arc<TestControls>) -> Result<Self> {
        #[cfg(feature = "watch")]
        let observation = options.observation;
        #[cfg(feature = "watch")]
        let observation_script = options.observation_script.clone();
        let max_concurrent_pins = controls.max_concurrent_pins();
        let (root, index, scan, budget) =
            bind_root_with_max_pins(root, options, max_concurrent_pins)?;
        #[cfg(feature = "watch")]
        if observation.is_some() {
            scan.validate_for_watch_scope(index.scope()?)?;
        }
        #[cfg(feature = "watch")]
        let (observer, scripted_sender, init_unavailable) = if let Some(config) = observation {
            let injected = controls
                .fail_watch_init
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let started = if let Some(error) = injected {
                Err(error)
            } else if let Some(events) = observation_script {
                crate::watch::Watcher::scripted(&root, config, &events)
                    .map(|(watcher, sender)| (watcher, Some(sender)))
            } else {
                crate::watch::Watcher::for_scope(&root, config, scan.follow_symlinks)
                    .map(|watcher| (watcher, None))
            };
            match started {
                Ok((watcher, sender)) => {
                    if controls.discovery_disabled.load(Ordering::Acquire) {
                        index.set_initial_observation(crate::ObservationState::Starting)?;
                    }
                    (Some(watcher), sender, None)
                }
                Err(error) if is_recoverable_observation_error(&error) => {
                    (None, None, Some(observation_unavailable_issue(&root, &error)))
                }
                Err(error) => return Err(error),
            }
        } else {
            (None, None, None)
        };
        #[cfg(feature = "watch")]
        {
            *controls.scripted_observer.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                scripted_sender;
        }
        Ok(Self {
            session: SessionId::mint()?,
            root,
            index,
            scan,
            budget,
            frontier: Arc::new(DiscoveryFrontier::new()),
            continuations: Mutex::new(continuation::ContinuationTable::default()),
            journal: Arc::new(journal::JournalWait::new()),
            failures: Arc::new(WorkerFailures::default()),
            cancellation: Arc::new(Cancellation::default()),
            #[cfg(feature = "watch")]
            baseline: Arc::new(BaselineLatch::default()),
            #[cfg(feature = "watch")]
            observer: Mutex::new(observer),
            #[cfg(feature = "watch")]
            init_observation_unavailable: Mutex::new(init_unavailable),
            lifecycle: Mutex::new(Lifecycle::default()),
            lifecycle_changed: Condvar::new(),
            test_controls: controls,
        })
    }

    #[allow(dead_code)]
    fn ensure_open(&self) -> Result<()> {
        let locked = self.lock_lifecycle();
        if locked.poisoned {
            return Err(Error::OpenedLifecyclePoisoned);
        }
        if locked.guard.phase != OwnerPhase::Open {
            return Err(Error::OpenedIndexClosed);
        }
        Ok(())
    }

    fn lock_lifecycle(&self) -> LockedLifecycle<'_> {
        match self.lifecycle.lock() {
            Ok(guard) => LockedLifecycle { guard, poisoned: false },
            Err(poisoned) => LockedLifecycle { guard: poisoned.into_inner(), poisoned: true },
        }
    }

    fn begin_refresh(&self) -> Result<ActiveRefresh<'_>> {
        let locked = self.lock_lifecycle();
        if locked.poisoned {
            return Err(Error::OpenedLifecyclePoisoned);
        }
        let mut lifecycle = locked.guard;
        if lifecycle.phase != OwnerPhase::Open {
            return Err(Error::OpenedIndexClosed);
        }
        lifecycle.active_refreshes = lifecycle.active_refreshes.saturating_add(1);
        Ok(ActiveRefresh { state: self })
    }

    fn shutdown(&self) -> Result<()> {
        let mut saw_poison = false;
        let workers = loop {
            let locked = self.lock_lifecycle();
            saw_poison |= locked.poisoned;
            let mut lifecycle = locked.guard;
            match lifecycle.phase {
                OwnerPhase::Open => {
                    lifecycle.phase = OwnerPhase::Closing;
                    let workers = std::mem::take(&mut lifecycle.workers);
                    self.cancellation.cancel();
                    self.index.cancel_pin_waits();
                    #[cfg(feature = "watch")]
                    self.baseline.wake();
                    drop(lifecycle);
                    self.journal.close();
                    match self.continuations.lock() {
                        Ok(mut continuations) => continuations.close(),
                        Err(poisoned) => poisoned.into_inner().close(),
                    }
                    self.lifecycle_changed.notify_all();
                    break workers;
                }
                OwnerPhase::Closing => {
                    #[cfg(test)]
                    self.test_controls.reach(TestPoint::BeforeCloseWait);
                    let waited = self.lifecycle_changed.wait(lifecycle);
                    match waited {
                        Ok(_) => {}
                        Err(poisoned) => {
                            saw_poison = true;
                            drop(poisoned.into_inner());
                        }
                    }
                }
                OwnerPhase::Closed => {
                    return lifecycle
                        .terminal
                        .as_ref()
                        .expect("closed lifecycle stores one outcome")
                        .to_result();
                }
            }
        };

        let worker_outcome = join_workers(workers, &self.failures);
        let locked = self.lock_lifecycle();
        saw_poison |= locked.poisoned;
        let mut lifecycle = locked.guard;
        while lifecycle.active_refreshes > 0 {
            match self.lifecycle_changed.wait(lifecycle) {
                Ok(next) => lifecycle = next,
                Err(poisoned) => {
                    saw_poison = true;
                    lifecycle = poisoned.into_inner();
                }
            }
        }
        drop(lifecycle);
        let index_poisoned = self.index.clock().is_err();
        let mut outcome = if saw_poison {
            CloseOutcome::LifecyclePoisoned
        } else if let Some(outcome) = worker_outcome {
            outcome
        } else if index_poisoned {
            CloseOutcome::IndexPoisoned
        } else {
            CloseOutcome::Success
        };

        let locked = self.lock_lifecycle();
        if locked.poisoned {
            outcome = CloseOutcome::LifecyclePoisoned;
        }
        let mut lifecycle = locked.guard;
        lifecycle.phase = OwnerPhase::Closed;
        lifecycle.terminal = Some(outcome.clone());
        self.lifecycle_changed.notify_all();
        outcome.to_result()
    }
}

impl Drop for OpenedState {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// What one opened root still retains, read from its own state.
///
/// The session goldens' `final` record is derived from this rather than written as a
/// literal: a regression that left a worker, a blocked poll, or a page record behind a
/// closed root would otherwise print the same text as a clean shutdown.
#[cfg(all(test, feature = "watch"))]
pub(super) struct RetainedOwnership {
    session: SessionId,
    /// Shutdown finished: every worker was joined before its outcome was stored.
    joined: bool,
    workers: usize,
    waiters: usize,
    continuations: usize,
    /// The outcome every later `close()` replays, once shutdown has stored one.
    close: Option<Result<()>>,
}

#[cfg(all(test, feature = "watch"))]
impl RetainedOwnership {
    pub(super) fn is_released(&self) -> bool {
        self.joined && self.workers == 0 && self.waiters == 0 && self.continuations == 0
    }
}

#[cfg(all(test, feature = "watch"))]
impl std::fmt::Display for RetainedOwnership {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "session={:?} joined={} workers={} waiters={} continuations={} close=",
            self.session, self.joined, self.workers, self.waiters, self.continuations
        )?;
        match &self.close {
            Some(outcome) => write!(formatter, "{outcome:?}"),
            None => formatter.write_str("none"),
        }
    }
}

#[cfg(all(test, feature = "watch"))]
impl OpenedState {
    pub(super) fn retained_ownership(&self) -> RetainedOwnership {
        let (joined, workers, close) = {
            let lifecycle = self.lock_lifecycle().guard;
            (
                lifecycle.phase == OwnerPhase::Closed,
                lifecycle.workers.len(),
                lifecycle.terminal.as_ref().map(CloseOutcome::to_result),
            )
        };
        let continuations =
            self.continuations.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len();
        RetainedOwnership {
            session: self.session,
            joined,
            workers,
            waiters: self.journal.waiting(),
            continuations,
            close,
        }
    }
}

#[cfg(not(test))]
fn bind_root(
    root: &Path,
    options: OpenOptions,
) -> Result<(std::path::PathBuf, IndexHandle, ScanConfig, DiscoveryBudget)> {
    bind_root_with_max_pins(root, options, crate::index::DEFAULT_MAX_CONCURRENT_PINS)
}

fn bind_root_with_max_pins(
    root: &Path,
    options: OpenOptions,
    max_concurrent_pins: usize,
) -> Result<(std::path::PathBuf, IndexHandle, ScanConfig, DiscoveryBudget)> {
    let (scan, budget, journal_capacity_bytes) = options.into_parts();
    scan.validate()?;
    if budget.max_files == Some(0) {
        return Err(Error::UnsupportedScanConfig(
            "max_files must be nonzero; omit it for an unlimited discovery",
        ));
    }
    if journal_capacity_bytes < crate::MIN_JOURNAL_CAPACITY_BYTES {
        return Err(Error::JournalCapacityTooSmall {
            requested: journal_capacity_bytes,
            minimum: crate::MIN_JOURNAL_CAPACITY_BYTES,
        });
    }
    let root = root.canonicalize().map_err(|source| Error::io(root, source))?;
    let metadata = std::fs::symlink_metadata(&root).map_err(|source| Error::io(&root, source))?;
    if !metadata.is_dir() {
        return Err(Error::io(
            &root,
            std::io::Error::new(
                std::io::ErrorKind::NotADirectory,
                "opened-index root is not a directory",
            ),
        ));
    }

    let scope = scan.scope();
    let types = scan.types_shared();
    let mut index = Index::new_opened_with_scope_types_journal_and_max_pins(
        &root,
        scope,
        types,
        journal_capacity_bytes,
        max_concurrent_pins,
    );
    index.set_control_limits(scan.control_limits);
    // The device the root is on, recorded as every walk records it, before any reader
    // holds the index (`scan::root_device_op`); discovery lists the root next.
    index.record_root_device(
        crate::scan::root_device(&root, &metadata).map_err(|source| Error::io(&root, source))?,
    );
    let index = IndexHandle::new(index);
    Ok((root, index, scan, budget))
}

#[derive(Clone, Debug)]
struct PendingDirectory {
    path: PathBuf,
    depth: usize,
    /// The device the directory is on, which its children are compared with
    /// ([`crate::scan::entered_directory_attrs`]); zero for the root, whose device the
    /// discovery reads when it starts.
    device: u64,
}

struct DiscoveryFrontier {
    state: Mutex<FrontierState>,
}

/// Pending directories, grouped by the first priority each one serves.
///
/// The next directory is the earliest queued one serving the earliest priority, and
/// otherwise the earliest queued one. Which priority a directory serves depends only on
/// its path and the priority list, so it is decided once -- when the directory is queued,
/// or when the priorities change -- rather than on every pop. Rescanning the whole queue
/// against every priority per pop made one breadth-first level of width `w` cost
/// `O(w² · priorities)`: 4,000 pops under 64 priorities took 40 seconds.
struct FrontierState {
    /// Directories serving no priority, in queue order.
    unprioritized: VecDeque<QueuedDirectory>,
    /// `serving[k]` holds the directories whose first matching priority is
    /// `priorities[k]`, in queue order.
    serving: Vec<VecDeque<QueuedDirectory>>,
    priorities: Vec<PathBuf>,
    /// Queue order, kept so that changing priorities regroups without reordering.
    next_sequence: u64,
    stopped: bool,
}

struct QueuedDirectory {
    sequence: u64,
    directory: PendingDirectory,
}

impl FrontierState {
    fn enqueue(&mut self, queued: QueuedDirectory) {
        let path = &queued.directory.path;
        match self
            .priorities
            .iter()
            .position(|priority| priority.starts_with(path) || path.starts_with(priority))
        {
            Some(priority) => self.serving[priority].push_back(queued),
            None => self.unprioritized.push_back(queued),
        }
    }
}

impl DiscoveryFrontier {
    fn new() -> Self {
        Self {
            state: Mutex::new(FrontierState {
                unprioritized: VecDeque::from([QueuedDirectory {
                    sequence: 0,
                    directory: PendingDirectory { path: PathBuf::new(), depth: 0, device: 0 },
                }]),
                serving: Vec::new(),
                priorities: Vec::new(),
                next_sequence: 1,
                stopped: false,
            }),
        }
    }

    fn pop(&self) -> Option<PendingDirectory> {
        let mut guard = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = &mut *guard;
        if state.stopped {
            return None;
        }
        if let Some(queue) = state.serving.iter_mut().find(|queue| !queue.is_empty()) {
            return queue.pop_front().map(|queued| queued.directory);
        }
        state.unprioritized.pop_front().map(|queued| queued.directory)
    }

    fn extend(&self, directories: impl IntoIterator<Item = PendingDirectory>) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.stopped {
            return;
        }
        for directory in directories {
            let sequence = state.next_sequence;
            state.next_sequence = sequence.wrapping_add(1);
            state.enqueue(QueuedDirectory { sequence, directory });
        }
    }

    fn prioritize(&self, priorities: Vec<PathBuf>) {
        let mut guard = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = &mut *guard;
        if state.stopped {
            return;
        }
        let mut queued: Vec<_> =
            state.unprioritized.drain(..).chain(state.serving.drain(..).flatten()).collect();
        queued.sort_unstable_by_key(|queued| queued.sequence);
        state.serving = priorities.iter().map(|_| VecDeque::new()).collect();
        state.priorities = priorities;
        for directory in queued {
            state.enqueue(directory);
        }
    }

    fn stop(&self) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.stopped = true;
        state.unprioritized.clear();
        state.serving.clear();
        state.priorities.clear();
    }
}

#[allow(clippy::too_many_arguments)]
fn run_discovery(
    root: &Path,
    index: &IndexHandle,
    journal: &journal::JournalWait,
    scan: &ScanConfig,
    budget: DiscoveryBudget,
    frontier: &DiscoveryFrontier,
    cancellation: &Cancellation,
    #[cfg(test)] controls: &TestControls,
) -> Result<()> {
    let root_metadata =
        std::fs::symlink_metadata(root).map_err(|source| Error::io(root, source))?;
    let root_dev =
        crate::scan::root_device(root, &root_metadata).map_err(|source| Error::io(root, source))?;
    let mut readers = crate::scan::Readers::new();

    while let Some(directory) = frontier.pop() {
        if cancellation.is_cancelled() {
            frontier.stop();
            publish_discovery_transition(index, journal, DiscoveryTransition::Cancelled)?;
            return Ok(());
        }
        match discover_directory(
            root,
            index,
            journal,
            scan,
            budget,
            root_dev,
            &directory,
            frontier,
            cancellation,
            &mut readers,
            #[cfg(test)]
            controls.deterministic_discovery_order.load(Ordering::Acquire),
        )? {
            DiscoveryStep::Continue => {}
            DiscoveryStep::Stopped => return Ok(()),
        }
        #[cfg(test)]
        if directory.path.as_os_str().is_empty() {
            controls.reach(TestPoint::AfterRootDirectory);
        }
    }
    publish_discovery_transition(index, journal, DiscoveryTransition::Finish)?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiscoveryStep {
    Continue,
    Stopped,
}

/// How the index answered one discovery commit.
///
/// Discovery walks a tree other producers are free to change underneath it, so a refused
/// commit is usually news about the world rather than a failure of the walk. Only an
/// engine failure -- a poisoned lock, an exhausted clock, a malformed observation -- is
/// returned as an error and ends discovery.
#[derive(Clone, Copy, Debug)]
enum DiscoveryAnswer {
    /// Committed, or verified to change nothing; the listing continues.
    Accepted,
    /// The root is terminal: this commit's upsert crossed the shared file budget, or an
    /// earlier commit had already stopped or failed the root.
    Stopped,
    /// The commit named a directory the index no longer holds, or a child whose ancestry
    /// it no longer holds. A refresh or the observer verified that part of the tree after
    /// this directory was queued, so the frontier entry is stale and the newer commit
    /// stands; whichever producer next verifies the path records what is there now.
    Stale,
}

/// Classify a refused discovery commit, keeping engine failures fatal.
///
/// A control file the control budget or line limit cannot admit is not a refusal of the
/// commit: the index refuses that one source and commits the listing (fdu-1onj).
fn discovery_rejection(error: Error) -> Result<DiscoveryAnswer> {
    match error {
        Error::OpenedIndexStopped => Ok(DiscoveryAnswer::Stopped),
        Error::InvalidDirectoryCompletion(_) | Error::UnknownAncestry { .. } => {
            Ok(DiscoveryAnswer::Stale)
        }
        error => Err(error),
    }
}

/// Stop listing one directory whose commit the index did not accept.
///
/// A directory whose listing was cut short is never marked complete, so absence below it
/// stays unknown. The answer decides what happens next:
///
/// - `Stale`: the index no longer holds the directory or an ancestor, so the
///   subdirectories earlier batches committed left with it, and the producer that replaced
///   it records what is there.
/// - `Stopped`: the root is terminal and nothing more is queued.
fn abandon_directory(frontier: &DiscoveryFrontier, answer: DiscoveryAnswer) -> DiscoveryStep {
    match answer {
        DiscoveryAnswer::Accepted | DiscoveryAnswer::Stale => DiscoveryStep::Continue,
        DiscoveryAnswer::Stopped => {
            frontier.stop();
            DiscoveryStep::Stopped
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn discover_directory(
    root: &Path,
    index: &IndexHandle,
    journal: &journal::JournalWait,
    scan: &ScanConfig,
    budget: DiscoveryBudget,
    root_dev: u64,
    directory: &PendingDirectory,
    frontier: &DiscoveryFrontier,
    cancellation: &Cancellation,
    readers: &mut crate::scan::Readers,
    #[cfg(test)] deterministic_discovery_order: bool,
) -> Result<DiscoveryStep> {
    let absolute = root.join(&directory.path);
    let dir_dev = if directory.path.as_os_str().is_empty() { root_dev } else { directory.device };
    let policy = crate::scan::ListingPolicy::every_child_stated(scan.one_filesystem);
    let listing = match crate::scan::list_directory(readers, &absolute, policy, None) {
        Ok(listing) => listing,
        // Removed or replaced after its parent was listed -- a build cache, an editor's
        // temporary directory. That is stale frontier work, not an inaccessible boundary:
        // marking the root inaccessible for it would outlive every later verification
        // that the path is simply gone. The root itself is never stale work; losing it is
        // a failure of the whole walk.
        Err(source)
            if !directory.path.as_os_str().is_empty()
                && matches!(
                    source.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
        {
            return Ok(DiscoveryStep::Continue);
        }
        Err(source) => {
            let error = Error::io(&absolute, source);
            publish_discovery_transition(
                index,
                journal,
                DiscoveryTransition::Inaccessible {
                    issues: vec![crate::Issue::from_error_under(root, &error)],
                    omitted: 0,
                },
            )?;
            return Ok(DiscoveryStep::Continue);
        }
    };
    #[cfg(test)]
    let listing = test_directory_listing(listing, deterministic_discovery_order);
    let mut batch = Vec::with_capacity(scan.batch_size);
    // Subdirectories to queue once the listing commits.
    let mut discovered = Vec::new();
    let mut issues = Vec::new();
    let mut omitted_issues = 0_u64;

    for item in listing {
        if cancellation.is_cancelled() {
            let answer = commit_discovery_batch(
                index,
                journal,
                &mut batch,
                None,
                Some(DiscoveryTransition::Cancelled),
                budget.max_files,
            )?;
            if matches!(answer, DiscoveryAnswer::Stale) {
                // The stale batch carried the transition with it.
                publish_discovery_transition(index, journal, DiscoveryTransition::Cancelled)?;
            }
            frontier.stop();
            return Ok(DiscoveryStep::Stopped);
        }
        let (name, observed, automount) = match item {
            crate::scan::Listed::Child { name, observed, automount } => (name, observed, automount),
            crate::scan::Listed::Failed(source) => {
                retain_local_issue(
                    &mut issues,
                    &mut omitted_issues,
                    crate::Issue::from_io_under(root, &absolute, &source),
                );
                continue;
            }
        };
        let (kind, attrs) = match observed {
            Ok(Some(observed)) => observed,
            Ok(None) => continue,
            Err(source) => {
                retain_local_issue(
                    &mut issues,
                    &mut omitted_issues,
                    crate::Issue::from_io_under(root, &absolute.join(&name), &source),
                );
                continue;
            }
        };
        let Some(prepared) = crate::scan::prepare_walk_entry(
            root,
            &directory.path,
            directory.depth,
            dir_dev,
            &name,
            kind,
            attrs,
            automount,
            root_dev,
            scan,
        ) else {
            continue;
        };
        let crate::scan::PreparedWalkEntry {
            path,
            kind,
            attrs,
            retained,
            control,
            descend,
            control_error,
        } = prepared;
        if let Some(error) = control_error {
            retain_local_issue(
                &mut issues,
                &mut omitted_issues,
                crate::Issue::from_error_under(root, &error),
            );
        }
        if !retained {
            if let Some(control) = control {
                let answer = push_discovery_op(
                    index,
                    journal,
                    scan.batch_size,
                    &mut batch,
                    control,
                    budget.max_files,
                )?;
                if !matches!(answer, DiscoveryAnswer::Accepted) {
                    return Ok(abandon_directory(frontier, answer));
                }
            }
            continue;
        }

        // Queued before its upsert is pushed; the whole list is queued once the listing
        // commits.
        if descend {
            discovered.push(PendingDirectory {
                path: path.clone(),
                depth: directory.depth.saturating_add(1),
                device: crate::scan::listed_device(attrs, dir_dev),
            });
        }
        let answer = push_discovery_op(
            index,
            journal,
            scan.batch_size,
            &mut batch,
            Op::Upsert { path, kind, attrs },
            budget.max_files,
        )?;
        if !matches!(answer, DiscoveryAnswer::Accepted) {
            return Ok(abandon_directory(frontier, answer));
        }
        if let Some(control) = control {
            let answer = push_discovery_op(
                index,
                journal,
                scan.batch_size,
                &mut batch,
                control,
                budget.max_files,
            )?;
            if !matches!(answer, DiscoveryAnswer::Accepted) {
                return Ok(abandon_directory(frontier, answer));
            }
        }
    }

    let incomplete = !issues.is_empty() || omitted_issues > 0;
    let transition = incomplete.then(|| DiscoveryTransition::Inaccessible {
        issues: issues.clone(),
        omitted: omitted_issues,
    });
    let complete = (!incomplete).then(|| directory.path.clone());
    let answer =
        commit_discovery_batch(index, journal, &mut batch, complete, transition, budget.max_files)?;
    if !matches!(answer, DiscoveryAnswer::Accepted) {
        return Ok(abandon_directory(frontier, answer));
    }
    frontier.extend(discovered);
    Ok(DiscoveryStep::Continue)
}

#[cfg(test)]
fn test_directory_listing<'r>(
    listing: crate::scan::Listing<'r>,
    deterministic: bool,
) -> Box<dyn Iterator<Item = crate::scan::Listed<'r>> + 'r> {
    use crate::scan::Listed;
    if !deterministic {
        return Box::new(listing);
    }

    // Schedule real filesystem inputs before they enter production admission; do not
    // normalize or reorder the commits whose exact sequence the golden records.
    let mut entries = listing.collect::<Vec<_>>();
    entries.sort_by(|left, right| match (left, right) {
        (Listed::Child { name: left, .. }, Listed::Child { name: right, .. }) => left.cmp(right),
        (Listed::Child { .. }, Listed::Failed(_)) => std::cmp::Ordering::Less,
        (Listed::Failed(_), Listed::Child { .. }) => std::cmp::Ordering::Greater,
        (Listed::Failed(_), Listed::Failed(_)) => std::cmp::Ordering::Equal,
    });
    Box::new(entries.into_iter())
}

fn retain_local_issue(issues: &mut Vec<crate::Issue>, omitted: &mut u64, issue: crate::Issue) {
    if issues.len() < crate::MAX_RETAINED_ISSUES {
        issues.push(issue);
    } else {
        *omitted = omitted.saturating_add(1);
    }
}

fn push_discovery_op(
    index: &IndexHandle,
    journal: &journal::JournalWait,
    batch_size: usize,
    batch: &mut Vec<ObservationOp>,
    op: Op,
    max_files: Option<u64>,
) -> Result<DiscoveryAnswer> {
    batch.push(ObservationOp::unconditional(op));
    if batch.len() >= batch_size {
        return commit_discovery_batch(index, journal, batch, None, None, max_files);
    }
    Ok(DiscoveryAnswer::Accepted)
}

/// Commit one batch of `directory`'s listing.
fn commit_discovery_batch(
    index: &IndexHandle,
    journal: &journal::JournalWait,
    batch: &mut Vec<ObservationOp>,
    directory_complete: Option<PathBuf>,
    transition: Option<DiscoveryTransition>,
    max_files: Option<u64>,
) -> Result<DiscoveryAnswer> {
    let scanner_batch = crate::scan::ScannerBatch::new(std::mem::take(batch));
    let outcome = match index.apply_scanner_discovery_bounded(
        scanner_batch,
        DiscoveryCommit { directory_complete, transition },
        max_files,
    ) {
        Ok(outcome) => outcome,
        Err(error) => return discovery_rejection(error),
    };
    if outcome.commit.is_some() {
        journal.notify_commit();
    }
    Ok(if outcome.stats.resource_refused > 0 {
        DiscoveryAnswer::Stopped
    } else {
        DiscoveryAnswer::Accepted
    })
}

/// Publish a state-only discovery transition.
///
/// A root that has already stopped or failed refuses every discovery commit, and a
/// transition it refuses has nothing left to say: the terminal state it would have
/// replaced is the answer.
fn publish_discovery_transition(
    index: &IndexHandle,
    journal: &journal::JournalWait,
    transition: DiscoveryTransition,
) -> Result<()> {
    let outcome = match index.transition_discovery(transition) {
        Ok(outcome) => outcome,
        Err(Error::OpenedIndexStopped) => return Ok(()),
        Err(error) => return Err(error),
    };
    if outcome.commit.is_some() {
        journal.notify_commit();
    }
    Ok(())
}

#[cfg(feature = "watch")]
/// Maximum time the owner waits for an idle observation before checking cancellation.
const OBSERVATION_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);
#[cfg(feature = "watch")]
/// Full-root handoff retries allowed after benign conditional conflicts with a producer.
const MAX_HANDOFF_RECONCILIATION_ATTEMPTS: usize = 3;

#[cfg(feature = "watch")]
fn is_recoverable_observation_error(error: &Error) -> bool {
    matches!(error, Error::Io { .. } | Error::WatchStopped | Error::ObservationHandoffIncomplete)
}

#[cfg(feature = "watch")]
fn observation_unavailable_issue(root: &Path, error: &Error) -> crate::Issue {
    let raw = crate::Issue::from_error_under(root, error);
    crate::Issue {
        kind: crate::IssueKind::ObservationGap,
        path: None,
        message: raw.message,
        os_error: raw.os_error,
    }
}

#[cfg(feature = "watch")]
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_pass_by_value)] // Ownership keeps the backend alive for this worker.
fn run_observation(
    watcher: crate::watch::Watcher,
    root: &Path,
    index: &IndexHandle,
    journal: &journal::JournalWait,
    scan: &ScanConfig,
    budget: DiscoveryBudget,
    baseline: &BaselineLatch,
    cancellation: &Cancellation,
    #[cfg(test)] controls: &TestControls,
) -> Result<()> {
    loop {
        if baseline.wait_timeout(cancellation, OBSERVATION_POLL_INTERVAL) {
            break;
        }
        if cancellation.is_cancelled() {
            return Ok(());
        }
        watcher.check_alive()?;
    }
    watcher.check_alive()?;
    let state = index.state()?;
    if state.phase != crate::LifecyclePhase::Ready {
        return Ok(());
    }

    publish_observation_transition(
        index,
        journal,
        crate::index::ObservationTransition::Reconciling,
    )?;
    let state = index.state()?;
    if state.phase == crate::LifecyclePhase::Stopped {
        return Ok(());
    }
    if state.phase != crate::LifecyclePhase::Reconciling {
        return Err(Error::ObservationHandoffIncomplete);
    }
    #[cfg(test)]
    controls.reach(TestPoint::BeforeObservationHandoff);
    let control = ObservationReconcileControl {
        cancellation,
        max_files: budget.max_files,
        #[cfg(test)]
        controls,
    };
    let handoff_intents = watcher.capture_backlog_bound();
    let mut handoff_evidence = HandoffEvidence::default();

    watcher.flush_capture()?;
    let _ = drain_observation_hints(
        &watcher,
        root,
        index,
        journal,
        scan,
        &control,
        handoff_intents,
        &mut handoff_evidence,
    )?;
    if index.state()?.phase == crate::LifecyclePhase::Stopped {
        return Ok(());
    }
    watcher.flush_capture()?;
    let mut handoff_complete = false;
    for _ in 0..MAX_HANDOFF_RECONCILIATION_ATTEMPTS {
        let final_pass = crate::scan::reconcile_paths_handle_controlled(
            index,
            &[PathBuf::new()],
            scan,
            false,
            &control,
            &mut |_commit| journal.notify_commit(),
        )?;
        handoff_evidence.retain(root, &final_pass.reconciliation);
        watcher.flush_capture()?;
        let drained = drain_observation_hints(
            &watcher,
            root,
            index,
            journal,
            scan,
            &control,
            handoff_intents,
            &mut handoff_evidence,
        )?;
        let final_settled = final_pass.reconciliation.apply.resource_refused == 0
            && final_pass.reconciliation.apply.stale == 0;
        if final_settled && drained.complete {
            handoff_complete = true;
            break;
        }
        if index.state()?.phase == crate::LifecyclePhase::Stopped {
            return Ok(());
        }
        let final_retryable =
            final_settled || reconcile_conflict_is_retryable(&final_pass.reconciliation);
        let retryable_conflict =
            final_retryable && (drained.complete || drained.retryable_conflict);
        if !retryable_conflict {
            break;
        }
    }

    control.check_active()?;
    let state = index.state()?;
    if state.phase == crate::LifecyclePhase::Stopped {
        return Ok(());
    }
    if !handoff_complete {
        return Err(Error::ObservationHandoffIncomplete);
    }
    #[cfg(test)]
    controls.reach(TestPoint::BeforeObservationWatching);
    publish_observation_transition(
        index,
        journal,
        crate::index::ObservationTransition::Watching {
            issues: handoff_evidence.issues,
            omitted: handoff_evidence.omitted,
        },
    )?;
    let state = index.state()?;
    if state.phase == crate::LifecyclePhase::Stopped {
        return Ok(());
    }
    if state.phase != crate::LifecyclePhase::Watching {
        return Err(Error::ObservationHandoffIncomplete);
    }

    loop {
        control.check_active()?;
        #[cfg(test)]
        controls.reach(TestPoint::BeforeObservationPoll);
        match watcher.apply_next_controlled(
            index,
            scan,
            OBSERVATION_POLL_INTERVAL,
            &control,
            &mut |_commit| journal.notify_commit(),
        ) {
            Ok(Some(report)) => {
                // The reconciliation already left what it could not read partial, and that
                // boundary is settled rather than retried on every later event. Retaining
                // the causes is what lets a consumer see why.
                let mut unreadable = HandoffEvidence::default();
                unreadable.retain(root, &report.reconciliation);
                if !unreadable.issues.is_empty() || unreadable.omitted > 0 {
                    publish_observation_transition(
                        index,
                        journal,
                        crate::index::ObservationTransition::Unreadable {
                            issues: unreadable.issues,
                            omitted: unreadable.omitted,
                        },
                    )?;
                }
            }
            Ok(None) => {}
            Err(Error::OpenedIndexClosed) if cancellation.is_cancelled() => return Ok(()),
            Err(error) => return Err(error),
        }
        if index.state()?.phase == crate::LifecyclePhase::Stopped {
            return Ok(());
        }
    }
}

#[cfg(feature = "watch")]
#[allow(clippy::too_many_arguments)]
fn drain_observation_hints(
    watcher: &crate::watch::Watcher,
    root: &Path,
    index: &IndexHandle,
    journal: &journal::JournalWait,
    scan: &ScanConfig,
    control: &dyn ReconcileControl,
    limit: usize,
    evidence: &mut HandoffEvidence,
) -> Result<HandoffDrain> {
    let mut drained = HandoffDrain { complete: true, retryable_conflict: true };
    for _ in 0..limit {
        let Some(report) = watcher.apply_next_controlled(
            index,
            scan,
            std::time::Duration::ZERO,
            control,
            &mut |_commit| journal.notify_commit(),
        )?
        else {
            break;
        };
        evidence.retain(root, &report.reconciliation);
        let report_complete = report.apply.resource_refused == 0
            && report.apply.stale == 0
            && report.reconciliation.apply.resource_refused == 0
            && report.reconciliation.apply.stale == 0;
        if !report_complete {
            drained.complete = false;
            drained.retryable_conflict &= report.apply.resource_refused == 0
                && report.reconciliation.apply.resource_refused == 0
                && (report.apply.stale > 0 || report.reconciliation.apply.stale > 0);
        }
    }
    Ok(drained)
}

#[cfg(feature = "watch")]
struct HandoffDrain {
    complete: bool,
    retryable_conflict: bool,
}

#[cfg(feature = "watch")]
fn reconcile_conflict_is_retryable(report: &crate::scan::ReconcileReport) -> bool {
    report.apply.resource_refused == 0 && report.apply.stale > 0
}

#[cfg(feature = "watch")]
#[derive(Default)]
struct HandoffEvidence {
    issues: Vec<crate::Issue>,
    omitted: u64,
}

#[cfg(feature = "watch")]
impl HandoffEvidence {
    fn retain(&mut self, root: &Path, report: &crate::scan::ReconcileReport) {
        for error in &report.scan.errors {
            retain_local_issue(
                &mut self.issues,
                &mut self.omitted,
                crate::Issue::from_error_under(root, error),
            );
        }
    }
}

#[cfg(feature = "watch")]
fn publish_observation_transition(
    index: &IndexHandle,
    journal: &journal::JournalWait,
    transition: crate::index::ObservationTransition,
) -> Result<()> {
    let outcome = index.transition_observation(transition)?;
    if outcome.commit.is_some() {
        journal.notify_commit();
    }
    Ok(())
}

#[cfg(feature = "watch")]
struct ObservationReconcileControl<'a> {
    cancellation: &'a Cancellation,
    max_files: Option<u64>,
    #[cfg(test)]
    controls: &'a TestControls,
}

#[cfg(feature = "watch")]
impl ReconcileControl for ObservationReconcileControl<'_> {
    fn check_active(&self) -> Result<()> {
        if self.cancellation.is_cancelled() { Err(Error::OpenedIndexClosed) } else { Ok(()) }
    }

    fn before_conditional_commit(&self) -> Result<()> {
        self.check_active()?;
        #[cfg(test)]
        self.controls.reach(TestPoint::AfterObservationVerification);
        self.check_active()
    }

    fn max_files(&self) -> Option<u64> {
        self.max_files
    }
}

struct LockedLifecycle<'a> {
    guard: MutexGuard<'a, Lifecycle>,
    poisoned: bool,
}

#[derive(Default)]
struct Lifecycle {
    phase: OwnerPhase,
    workers: Vec<Worker>,
    active_refreshes: usize,
    terminal: Option<CloseOutcome>,
}

struct ActiveRefresh<'a> {
    state: &'a OpenedState,
}

impl Drop for ActiveRefresh<'_> {
    fn drop(&mut self) {
        let mut lifecycle = self.state.lock_lifecycle().guard;
        lifecycle.active_refreshes = lifecycle.active_refreshes.saturating_sub(1);
        self.state.lifecycle_changed.notify_all();
    }
}

struct OpenedReconcileControl<'a> {
    state: &'a OpenedState,
}

impl crate::scan::ReconcileControl for OpenedReconcileControl<'_> {
    fn check_active(&self) -> Result<()> {
        if self.state.cancellation.is_cancelled() { Err(Error::OpenedIndexClosed) } else { Ok(()) }
    }

    fn before_conditional_commit(&self) -> Result<()> {
        self.check_active()?;
        #[cfg(test)]
        self.state.test_controls.reach(TestPoint::AfterRefreshVerification);
        self.check_active()
    }

    fn max_files(&self) -> Option<u64> {
        self.state.budget.max_files
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum OwnerPhase {
    #[default]
    Open,
    Closing,
    Closed,
}

struct Worker {
    name: &'static str,
    handle: JoinHandle<()>,
}

/// Worker exits that ended in failure, in the order they happened.
///
/// Each worker records its own exit before its thread ends, so close can report the
/// failure that came first rather than the first in spawn order, and a change poll
/// blocked on the journal can be answered with a typed cause instead of its timeout.
#[derive(Default)]
struct WorkerFailures {
    recorded: Mutex<Vec<CloseOutcome>>,
}

impl WorkerFailures {
    fn record(&self, outcome: CloseOutcome) {
        self.recorded.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(outcome);
    }

    /// The worker whose panic ended this root, if one did.
    fn panicked(&self) -> Option<&'static str> {
        self.recorded.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().find_map(
            |outcome| match outcome {
                CloseOutcome::WorkerPanicked { worker } => Some(*worker),
                _ => None,
            },
        )
    }

    /// The failure close reports.
    ///
    /// The earliest, unless the earliest is only the trace a recorded worker panic left. A
    /// poisoned lock is then a consequence: the guard is poisoned while its thread is still
    /// unwinding, before that thread can record its panic, so the worker that trips over
    /// the poison can record first, and discovery's `IndexLockPoisoned` would stand in for
    /// the observation worker's panic. With no panic recorded, nothing here explains the
    /// poisoning -- the caller's own thread may have panicked inside a commit -- so it is
    /// a failure like any other, and a later unrelated error does not displace it.
    fn first(&self) -> Option<CloseOutcome> {
        let recorded = self.recorded.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let panicked =
            recorded.iter().any(|outcome| matches!(outcome, CloseOutcome::WorkerPanicked { .. }));
        recorded.iter().find(|outcome| !(panicked && outcome.is_poison_trace())).cloned()
    }
}

#[derive(Clone)]
enum CloseOutcome {
    Success,
    LifecyclePoisoned,
    IndexPoisoned,
    WorkerPanicked { worker: &'static str },
    WorkerFailed { worker: &'static str, source: Arc<Error> },
}

impl CloseOutcome {
    /// Whether this failure only reports a lock some panic poisoned, rather than a cause.
    fn is_poison_trace(&self) -> bool {
        match self {
            Self::WorkerFailed { source, .. } => matches!(
                **source,
                Error::IndexLockPoisoned
                    | Error::OpenedLifecyclePoisoned
                    | Error::OpenedJournalPoisoned
            ),
            Self::LifecyclePoisoned | Self::IndexPoisoned => true,
            Self::Success | Self::WorkerPanicked { .. } => false,
        }
    }

    fn to_result(&self) -> Result<()> {
        match self {
            Self::Success => Ok(()),
            Self::LifecyclePoisoned => Err(Error::OpenedLifecyclePoisoned),
            Self::IndexPoisoned => Err(Error::IndexLockPoisoned),
            Self::WorkerPanicked { worker } => Err(Error::OpenedWorkerPanicked { worker }),
            Self::WorkerFailed { worker, source } => {
                Err(Error::OpenedWorkerFailed { worker, source: Arc::clone(source) })
            }
        }
    }
}

/// Join every worker, then report the failure the workers themselves recorded first.
///
/// The join only waits: each worker records its exit before its thread ends. The join's
/// own view is kept as the answer of last resort for a panic that escaped recording.
fn join_workers(workers: Vec<Worker>, failures: &WorkerFailures) -> Option<CloseOutcome> {
    let mut first_unrecorded = None;
    for worker in workers {
        if worker.handle.join().is_err() && first_unrecorded.is_none() {
            first_unrecorded = Some(CloseOutcome::WorkerPanicked { worker: worker.name });
        }
    }
    failures.first().or(first_unrecorded)
}

#[cfg(feature = "watch")]
#[derive(Default)]
struct BaselineLatch {
    finished: Mutex<bool>,
    changed: Condvar,
}

#[cfg(feature = "watch")]
impl BaselineLatch {
    fn finish(&self) {
        let mut finished = self.finished.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *finished = true;
        self.changed.notify_all();
    }

    fn wake(&self) {
        let guard = self.finished.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.changed.notify_all();
        drop(guard);
    }

    fn wait_timeout(&self, cancellation: &Cancellation, timeout: std::time::Duration) -> bool {
        let mut finished = self.finished.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !*finished && !cancellation.is_cancelled() {
            let (next, _) = self
                .changed
                .wait_timeout(finished, timeout)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            finished = next;
        }
        *finished && !cancellation.is_cancelled()
    }
}

#[cfg(feature = "watch")]
struct BaselineCompletion(Arc<BaselineLatch>);

#[cfg(feature = "watch")]
impl Drop for BaselineCompletion {
    fn drop(&mut self) {
        self.0.finish();
    }
}

#[derive(Default)]
struct Cancellation {
    cancelled: AtomicBool,
    wait_lock: Mutex<()>,
    changed: Condvar,
}

impl Cancellation {
    fn cancel(&self) {
        let guard = self.wait_lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.cancelled.store(true, Ordering::Release);
        self.changed.notify_all();
        drop(guard);
    }

    #[allow(dead_code)]
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    #[allow(dead_code)]
    fn wait_cancelled(&self) {
        let mut guard = self.wait_lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        while !self.cancelled.load(Ordering::Acquire) {
            guard = self.changed.wait(guard).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }
}

#[cfg(test)]
#[derive(Clone, Copy)]
enum TestPoint {
    BeforeWorkerExit,
    BeforeCloseWait,
    BeforeDiscovery,
    AfterRootDirectory,
    BeforeJournalWait,
    AfterRefreshVerification,
    DuringTreeProjection,
    DuringCapacityObservation,
    DuringPinnedReportWalk,
    #[cfg(feature = "watch")]
    BeforeObservationHandoff,
    #[cfg(feature = "watch")]
    BeforeObservationWatching,
    #[cfg(feature = "watch")]
    BeforeObservationPoll,
    #[cfg(feature = "watch")]
    AfterObservationVerification,
}

#[cfg(test)]
#[derive(Default)]
struct TestControls {
    before_worker_exit: TestGate,
    before_close_wait: TestGate,
    before_discovery: TestGate,
    after_root_directory: TestGate,
    before_journal_wait: TestGate,
    after_refresh_verification: TestGate,
    during_tree_projection: TestGate,
    during_capacity_observation: TestGate,
    during_pinned_report_walk: TestGate,
    max_concurrent_pins: Mutex<Option<usize>>,
    #[cfg(feature = "watch")]
    before_observation_handoff: TestGate,
    #[cfg(feature = "watch")]
    before_observation_watching: TestGate,
    #[cfg(feature = "watch")]
    before_observation_poll: TestGate,
    #[cfg(feature = "watch")]
    after_observation_verification: TestGate,
    #[cfg(feature = "watch")]
    scripted_observer: Mutex<Option<crate::watch::ScriptedSender>>,
    #[cfg(feature = "watch")]
    fail_watch_init: Mutex<Option<Error>>,
    discovery_disabled: AtomicBool,
    deterministic_discovery_order: AtomicBool,
}

#[cfg(test)]
impl TestControls {
    fn use_deterministic_discovery_order(&self) {
        self.deterministic_discovery_order.store(true, Ordering::Release);
    }

    fn set_max_concurrent_pins(&self, max_pins: usize) {
        *self.max_concurrent_pins.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some(max_pins);
    }

    fn max_concurrent_pins(&self) -> usize {
        self.max_concurrent_pins
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .unwrap_or(crate::index::DEFAULT_MAX_CONCURRENT_PINS)
    }

    fn gate(&self, point: TestPoint) -> &TestGate {
        match point {
            TestPoint::BeforeWorkerExit => &self.before_worker_exit,
            TestPoint::BeforeCloseWait => &self.before_close_wait,
            TestPoint::BeforeDiscovery => &self.before_discovery,
            TestPoint::AfterRootDirectory => &self.after_root_directory,
            TestPoint::BeforeJournalWait => &self.before_journal_wait,
            TestPoint::AfterRefreshVerification => &self.after_refresh_verification,
            TestPoint::DuringTreeProjection => &self.during_tree_projection,
            TestPoint::DuringCapacityObservation => &self.during_capacity_observation,
            TestPoint::DuringPinnedReportWalk => &self.during_pinned_report_walk,
            #[cfg(feature = "watch")]
            TestPoint::BeforeObservationHandoff => &self.before_observation_handoff,
            #[cfg(feature = "watch")]
            TestPoint::BeforeObservationWatching => &self.before_observation_watching,
            #[cfg(feature = "watch")]
            TestPoint::BeforeObservationPoll => &self.before_observation_poll,
            #[cfg(feature = "watch")]
            TestPoint::AfterObservationVerification => &self.after_observation_verification,
        }
    }

    fn reach(&self, point: TestPoint) {
        self.gate(point).reach();
    }

    #[cfg(feature = "watch")]
    fn send_observation_hints(&self, source: &str) {
        self.scripted_observer
            .lock()
            .expect("scripted observer lock")
            .as_ref()
            .expect("scripted observer installed")
            .send(source)
            .expect("valid scripted hints");
    }

    #[cfg(feature = "watch")]
    fn stop_observation_backend(&self) {
        self.scripted_observer
            .lock()
            .expect("scripted observer lock")
            .as_ref()
            .expect("scripted observer installed")
            .stop();
    }

    #[cfg(feature = "watch")]
    fn panic_observation_backend(&self) {
        self.scripted_observer
            .lock()
            .expect("scripted observer lock")
            .as_ref()
            .expect("scripted observer installed")
            .panic_worker();
    }

    #[cfg(feature = "watch")]
    fn inject_watch_init_error(&self, error: Error) {
        *self.fail_watch_init.lock().expect("fail_watch_init lock") = Some(error);
    }
}

#[cfg(test)]
#[derive(Default)]
struct TestGate {
    state: Mutex<TestGateState>,
    changed: Condvar,
}

#[cfg(test)]
#[derive(Default)]
struct TestGateState {
    armed: bool,
    reached: bool,
    released: bool,
}

#[cfg(test)]
impl TestGate {
    fn arm(&self) {
        let mut state = self.state.lock().expect("test gate lock");
        *state = TestGateState { armed: true, reached: false, released: false };
    }

    fn reach(&self) {
        let mut state = self.state.lock().expect("test gate lock");
        if !state.armed {
            return;
        }
        state.reached = true;
        self.changed.notify_all();
        while !state.released {
            state = self.changed.wait(state).expect("test gate wait");
        }
        state.armed = false;
    }

    fn wait_reached(&self) {
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        let mut state = self.state.lock().expect("test gate lock");
        while !state.reached {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!remaining.is_zero(), "test gate was not reached");
            let (next, timed_out) =
                self.changed.wait_timeout(state, remaining).expect("test gate wait");
            state = next;
            assert!(!timed_out.timed_out() || state.reached, "test gate was not reached");
        }
    }

    fn release(&self) {
        let mut state = self.state.lock().expect("test gate lock");
        state.released = true;
        self.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn wait_until_settled(opened: &OpenedIndex) -> crate::IndexState {
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        loop {
            let state = opened.state.index.state().expect("read state");
            if state.phase != crate::LifecyclePhase::Discovering {
                return state;
            }
            assert!(std::time::Instant::now() < deadline, "discovery did not settle");
            std::thread::yield_now();
        }
    }

    /// Block until every worker registered under `name` has returned, without closing.
    ///
    /// A state that should stay put cannot be awaited by polling for a change, so this
    /// waits for the worker that might change it to finish instead.
    fn wait_for_worker_exit(opened: &OpenedIndex, name: &str) {
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        loop {
            let (registered, finished) = {
                let lifecycle = opened.state.lock_lifecycle();
                let named = lifecycle.guard.workers.iter().filter(|worker| worker.name == name);
                named.fold((0, 0), |(registered, finished), worker| {
                    (registered + 1, finished + usize::from(worker.handle.is_finished()))
                })
            };
            assert!(registered > 0, "no worker named {name}");
            if registered == finished {
                return;
            }
            assert!(std::time::Instant::now() < deadline, "worker {name} did not exit");
            std::thread::yield_now();
        }
    }

    #[cfg(feature = "watch")]
    fn wait_until_phase(
        opened: &OpenedIndex,
        expected: crate::LifecyclePhase,
    ) -> crate::IndexState {
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        loop {
            let state = opened.state.index.state().expect("read state");
            if state.phase == expected {
                return state;
            }
            assert!(std::time::Instant::now() < deadline, "phase did not become {expected:?}");
            std::thread::yield_now();
        }
    }

    #[cfg(feature = "watch")]
    fn scripted_options(script: &Path) -> OpenOptions {
        OpenOptions {
            observation: Some(crate::watch::WatchConfig {
                settle: std::time::Duration::from_millis(1),
                max_hold: std::time::Duration::from_millis(10),
                ..crate::watch::WatchConfig::default()
            }),
            observation_script: Some(script.to_path_buf()),
            ..OpenOptions::default()
        }
    }

    fn child_facts(index: &Index, path: &Path) -> Vec<(OsString, EntryKind, crate::Attrs)> {
        index
            .children(path)
            .expect("known directory")
            .map(|(name, id)| {
                (
                    name.to_os_string(),
                    index.kind(&index.path_of(id).expect("path")).expect("kind"),
                    *index.attrs(&index.path_of(id).expect("path")).expect("attrs"),
                )
            })
            .collect()
    }

    fn opened(controls: Arc<TestControls>) -> (tempfile::TempDir, OpenedIndex) {
        controls.discovery_disabled.store(true, Ordering::Release);
        let root = tempfile::tempdir().expect("temp root");
        let opened = OpenedIndex::open_for_test(root.path(), OpenOptions::default(), controls)
            .expect("open live root");
        (root, opened)
    }

    fn current_version(opened: &OpenedIndex) -> crate::EngineVersion {
        opened.read(crate::ReadRequest::default()).expect("read version").version
    }

    fn apply_and_notify(opened: &OpenedIndex, observation: &Observation) -> crate::ApplyOutcome {
        let outcome = opened.state.index.apply(observation).expect("apply observation");
        if outcome.commit.is_some() {
            opened.state.journal.notify_commit();
        }
        outcome
    }

    /// An opened root takes a control file spelled `.GITIGNORE` as a detached scan does:
    /// in discovery, and in a refresh of the variant's own path once it is gone, which no
    /// stat can verify and the directory's control lookup answers (fdu-0w1b).
    #[test]
    fn an_opened_root_takes_a_case_variant_control_as_a_detached_scan_does() {
        use crate::test_support::CaseLookups;

        let probe = tempfile::tempdir().expect("temp root");
        for (lookups, governs) in CaseLookups::on_this_host(probe.path()) {
            let root = tempfile::tempdir().expect("temp root");
            let _lookups = lookups.install(root.path());
            std::fs::create_dir(root.path().join("up")).expect("directory");
            std::fs::write(root.path().join("up/.GITIGNORE"), b"*.tmp\n").expect("variant");
            std::fs::write(root.path().join("up/x.tmp"), b"governed").expect("fixture");
            std::fs::write(root.path().join("up/notes.txt"), b"never").expect("fixture");
            let facts = |index: &Index| {
                let sources: Vec<(PathBuf, Vec<u8>)> = index
                    .controls()
                    .expect("observed")
                    .sources()
                    .map(|(path, source)| (path, source.to_vec()))
                    .collect();
                (index.is_ignored(Path::new("up/x.tmp")).expect("observed"), sources)
            };
            let cold = || {
                let (cold, _) =
                    crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default())
                        .expect("cold scan");
                facts(&cold)
            };

            let options = OpenOptions { batch_size: 1, ..OpenOptions::default() };
            let opened = open_fixture(root.path(), options).expect("opened root");
            wait_until_settled(&opened);
            let discovered = opened.state.index.read_with(facts).expect("read");
            assert_eq!(discovered, cold(), "{lookups:?}: discovery");
            assert_eq!(discovered.0, Some(governs), "{lookups:?}");

            std::fs::remove_file(root.path().join("up/.GITIGNORE")).expect("remove the variant");
            opened
                .refresh(&[crate::EntryPath::Native(PathBuf::from("up/.GITIGNORE"))])
                .expect("refresh");
            let refreshed = opened.state.index.read_with(facts).expect("read");
            assert_eq!(refreshed, cold(), "{lookups:?}: refresh of the removed variant");
            assert_eq!(refreshed.0, Some(false), "{lookups:?}");
            opened.close().expect("close");
        }
    }

    #[test]
    fn associated_and_free_open_contracts_coexist() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("file.txt"), b"one").expect("fixture");

        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        let (detached, _) = crate::open_fixture(
            root.path(),
            &crate::OpenFixture {
                cache_path: None,
                policy: crate::CachePolicy::Off,
                ..crate::OpenFixture::default()
            },
        )
        .expect("blocking open");

        assert_eq!(detached.total().files, 1);
        opened.close().expect("close");
    }

    #[test]
    fn one_clone_closes_the_shared_authority_and_close_is_idempotent() {
        let (_root, opened) = opened(Arc::default());
        let clone = opened.clone();
        assert_eq!(opened.state.session, clone.state.session);
        assert!(Arc::ptr_eq(&opened.state, &clone.state));

        clone.close().expect("first close");
        assert!(matches!(opened.ensure_open(), Err(Error::OpenedIndexClosed)));
        opened.close().expect("repeated close");
    }

    #[test]
    fn shutdown_refuses_new_owned_work() {
        let (_root, opened) = opened(Arc::default());
        opened.close().expect("close");
        let ran = Arc::new(AtomicBool::new(false));
        let worker_ran = Arc::clone(&ran);

        assert!(matches!(
            opened.spawn_worker("late", move |_cancellation| {
                worker_ran.store(true, Ordering::SeqCst);
                Ok(())
            }),
            Err(Error::OpenedIndexClosed)
        ));
        assert!(!ran.load(Ordering::SeqCst));
    }

    #[test]
    fn concurrent_close_waits_for_one_stored_worker_failure() {
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeWorkerExit).arm();
        controls.gate(TestPoint::BeforeCloseWait).arm();
        let (_root, opened) = opened(Arc::clone(&controls));
        opened
            .spawn_worker("failure", |cancellation| {
                cancellation.wait_cancelled();
                Err(Error::CommitRejected("injected opened worker failure"))
            })
            .expect("spawn worker");

        let first = opened.clone();
        let first_close = thread::spawn(move || first.close());
        controls.gate(TestPoint::BeforeWorkerExit).wait_reached();
        let second = opened.clone();
        let second_close = thread::spawn(move || second.close());
        controls.gate(TestPoint::BeforeCloseWait).wait_reached();

        controls.gate(TestPoint::BeforeCloseWait).release();
        controls.gate(TestPoint::BeforeWorkerExit).release();
        let first_error = first_close.join().expect("first close thread").expect_err("failure");
        let second_error = second_close.join().expect("second close thread").expect_err("failure");
        assert_eq!(first_error.to_string(), second_error.to_string());
        assert!(matches!(first_error, Error::OpenedWorkerFailed { worker: "failure", .. }));
        assert_eq!(
            opened.close().expect_err("stored failure").to_string(),
            second_error.to_string()
        );
    }

    #[test]
    fn a_panicking_worker_is_joined_and_reported() {
        let (_root, opened) = opened(Arc::default());
        opened
            .spawn_worker("panic", |_cancellation| panic!("injected worker panic"))
            .expect("spawn worker");

        let error = opened.close().expect_err("panic is terminal");
        assert!(matches!(error, Error::OpenedWorkerPanicked { worker: "panic" }));
        assert!(matches!(opened.close(), Err(Error::OpenedWorkerPanicked { worker: "panic" })));
    }

    /// A poll blocked on the journal learns of a worker panic when it happens, with the
    /// cause close will report, instead of sleeping to its timeout. That holds for a panic
    /// inside a commit too, the likeliest place for one: the unwinding guard poisons the
    /// index lock, and the poll reports the panic rather than the poisoning it left.
    #[test]
    fn a_worker_panic_wakes_a_blocked_change_poll_with_its_typed_failure() {
        for holds_index_lock in [false, true] {
            let controls = Arc::new(TestControls::default());
            controls.gate(TestPoint::BeforeJournalWait).arm();
            let (_root, opened) = opened(Arc::clone(&controls));
            let cursor = current_version(&opened);
            let poller = opened.clone();
            let poll = thread::spawn(move || {
                poller
                    .changes(crate::ChangeRequest::new(cursor, std::time::Duration::from_secs(60)))
            });
            controls.gate(TestPoint::BeforeJournalWait).wait_reached();
            let index = opened.state.index.clone();
            opened
                .spawn_worker("panic", move |_cancellation| {
                    if holds_index_lock {
                        index.panic_holding_the_write_lock_for_test();
                    }
                    panic!("injected worker panic")
                })
                .expect("spawn worker");
            controls.gate(TestPoint::BeforeJournalWait).release();

            let outcome = poll.join().expect("poll thread");
            assert!(
                matches!(outcome, Err(Error::OpenedWorkerPanicked { worker: "panic" })),
                "holds index lock {holds_index_lock}: {outcome:?}"
            );
            assert!(matches!(opened.close(), Err(Error::OpenedWorkerPanicked { worker: "panic" })));
        }
    }

    /// Close reports the failure that happened first, not the worker that was spawned first.
    #[test]
    fn close_reports_the_failure_that_happened_first_not_the_worker_spawned_first() {
        let (_root, opened) = opened(Arc::default());
        opened
            .spawn_worker("slow", |cancellation| {
                cancellation.wait_cancelled();
                Err(Error::CommitRejected("slow worker failed at close"))
            })
            .expect("spawn slow worker");
        opened
            .spawn_worker("fast", |_cancellation| {
                Err(Error::CommitRejected("fast worker failed first"))
            })
            .expect("spawn fast worker");
        wait_for_worker_exit(&opened, "fast");

        assert!(matches!(opened.close(), Err(Error::OpenedWorkerFailed { worker: "fast", .. })));
    }

    /// A poisoned lock is what a panic leaves behind, and the worker that trips over it can
    /// record its error before the unwinding thread records the panic. The panic is the
    /// cause, so it is the failure close reports.
    #[test]
    fn close_reports_a_panic_before_the_poisoning_it_left_behind() {
        let (_root, opened) = opened(Arc::default());
        opened
            .spawn_worker("tripped", |_cancellation| Err(Error::IndexLockPoisoned))
            .expect("spawn tripped worker");
        wait_for_worker_exit(&opened, "tripped");
        opened
            .spawn_worker("panicked", |_cancellation| panic!("injected worker panic"))
            .expect("spawn panicking worker");
        wait_for_worker_exit(&opened, "panicked");

        assert!(matches!(opened.close(), Err(Error::OpenedWorkerPanicked { worker: "panicked" })));
    }

    /// Without a recorded panic, nothing explains a poisoning: the caller's own thread can
    /// poison the index by panicking inside a commit. A worker that trips over it first is
    /// then the earliest failure, and close reports it rather than a later, unrelated one.
    #[test]
    fn close_reports_a_poisoning_no_worker_panic_explains_when_it_came_first() {
        let (_root, opened) = opened(Arc::default());
        opened.state.index.poison_for_test();
        let index = opened.state.index.clone();
        opened
            .spawn_worker("tripped", move |_cancellation| index.clock().map(|_| ()))
            .expect("spawn tripped worker");
        wait_for_worker_exit(&opened, "tripped");
        opened
            .spawn_worker("later", |_cancellation| {
                Err(Error::CommitRejected("unrelated later failure"))
            })
            .expect("spawn later worker");
        wait_for_worker_exit(&opened, "later");

        let closed = opened.close();
        assert!(
            matches!(
                &closed,
                Err(Error::OpenedWorkerFailed { worker: "tripped", source })
                    if matches!(**source, Error::IndexLockPoisoned)
            ),
            "{closed:?}"
        );
    }

    #[test]
    fn dropping_the_last_reference_cancels_and_joins() {
        let active = Arc::new(AtomicUsize::new(0));
        let (started_sender, started_receiver) = std::sync::mpsc::sync_channel(0);
        let (_root, opened) = opened(Arc::default());
        let worker_active = Arc::clone(&active);
        opened
            .spawn_worker("drop", move |cancellation| {
                worker_active.fetch_add(1, Ordering::SeqCst);
                started_sender.send(()).expect("report worker start");
                cancellation.wait_cancelled();
                worker_active.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            })
            .expect("spawn worker");

        started_receiver.recv_timeout(std::time::Duration::from_secs(5)).expect("worker started");
        drop(opened);
        assert_eq!(active.load(Ordering::SeqCst), 0, "drop returned before worker join");
    }

    #[test]
    fn poisoned_lifecycle_still_joins_before_returning_its_typed_failure() {
        let active = Arc::new(AtomicUsize::new(0));
        let (started_sender, started_receiver) = std::sync::mpsc::sync_channel(0);
        let (_root, opened) = opened(Arc::default());
        let worker_active = Arc::clone(&active);
        opened
            .spawn_worker("poison", move |cancellation| {
                worker_active.fetch_add(1, Ordering::SeqCst);
                started_sender.send(()).expect("report worker start");
                cancellation.wait_cancelled();
                worker_active.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            })
            .expect("spawn worker");
        started_receiver.recv_timeout(std::time::Duration::from_secs(5)).expect("worker started");

        let state = Arc::clone(&opened.state);
        thread::spawn(move || {
            let _guard = state.lifecycle.lock().expect("lifecycle lock");
            panic!("inject lifecycle poison");
        })
        .join()
        .expect_err("injected panic");

        assert!(matches!(opened.close(), Err(Error::OpenedLifecyclePoisoned)));
        assert_eq!(active.load(Ordering::SeqCst), 0, "poison bypassed worker join");
        assert!(matches!(opened.close(), Err(Error::OpenedLifecyclePoisoned)));
    }

    #[test]
    fn poisoned_index_still_joins_and_replays_the_typed_failure() {
        let (_root, opened) = opened(Arc::default());
        opened.state.index.poison_for_test();

        assert!(matches!(opened.close(), Err(Error::IndexLockPoisoned)));
        assert!(matches!(opened.close(), Err(Error::IndexLockPoisoned)));
    }

    #[test]
    fn opened_root_rejects_invalid_scan_policy_and_nondirectories() {
        let root = tempfile::tempdir().expect("temp root");
        let options = OpenOptions { batch_size: 0, ..OpenOptions::default() };
        assert!(matches!(open_fixture(root.path(), options), Err(Error::UnsupportedScanConfig(_))));

        let file = root.path().join("file");
        std::fs::write(&file, b"x").expect("fixture");
        assert!(matches!(open_fixture(&file, OpenOptions::default()), Err(Error::Io { .. })));

        let zero_budget = OpenOptions {
            budget: DiscoveryBudget { max_files: Some(0) },
            ..OpenOptions::default()
        };
        assert!(matches!(
            open_fixture(root.path(), zero_budget),
            Err(Error::UnsupportedScanConfig(_))
        ));

        let minimum = crate::MIN_JOURNAL_CAPACITY_BYTES;
        let below_minimum =
            OpenOptions { journal_capacity_bytes: minimum - 1, ..OpenOptions::default() };
        let error = open_fixture(root.path(), below_minimum).expect_err("refused");
        assert!(
            matches!(error, Error::JournalCapacityTooSmall { requested, minimum: stated }
                if requested == minimum - 1 && stated == minimum),
            "{error:?}"
        );
        let message = error.to_string();
        assert!(message.contains(&format!("at least {minimum} bytes")), "{message}");

        let at_minimum = OpenOptions { journal_capacity_bytes: minimum, ..OpenOptions::default() };
        open_fixture(root.path(), at_minimum).expect("accepted").close().expect("close");
    }

    #[test]
    fn distinct_opens_have_distinct_live_identity() {
        let root = tempfile::tempdir().expect("temp root");
        let first = open_fixture(root.path(), OpenOptions::default()).expect("first");
        let second = open_fixture(root.path(), OpenOptions::default()).expect("second");
        assert_ne!(first.state.session, second.state.session);
        first.close().expect("first close");
        second.close().expect("second close");
    }

    #[test]
    fn terminal_discovery_failure_retains_bounded_typed_evidence() {
        let root = tempfile::tempdir().expect("temp root");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeDiscovery).arm();
        let opened =
            OpenedIndex::open_for_test(root.path(), OpenOptions::default(), Arc::clone(&controls))
                .expect("opened root");
        std::fs::remove_dir(root.path()).expect("remove empty fixture root");
        controls.gate(TestPoint::BeforeDiscovery).release();

        let state = wait_until_settled(&opened);
        assert_eq!(state.phase, crate::LifecyclePhase::Failed);
        assert_eq!(state.coverage, crate::Coverage::Partial(crate::CoverageReason::Failed));
        assert_eq!(state.issues.retained, 1);
        let issues = opened.state.index.issues().expect("issues");
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, crate::IssueKind::Disappeared);
        assert!(matches!(opened.close(), Err(Error::OpenedWorkerFailed { .. })));
    }

    #[test]
    fn progressive_discovery_settles_to_the_one_shot_tree() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::create_dir_all(root.path().join("alpha/deep")).expect("fixture directories");
        std::fs::write(root.path().join("root.txt"), b"root").expect("root fixture");
        std::fs::write(root.path().join("alpha/child.bin"), b"child").expect("child fixture");
        std::fs::write(root.path().join("alpha/deep/leaf.rs"), b"leaf").expect("leaf fixture");
        crate::test_support::settle_allocations(root.path());
        let options = OpenOptions { batch_size: 2, ..OpenOptions::default() };

        let opened = open_fixture(root.path(), options.clone()).expect("opened root");
        let state = wait_until_settled(&opened);
        assert_eq!(state.phase, crate::LifecyclePhase::Ready);
        assert_eq!(state.coverage, crate::Coverage::Complete);
        assert_eq!(state.progress.files_retained, 3);

        let live = opened.state.index.snapshot().expect("live snapshot");
        let (one_shot, report) =
            crate::scan::scan_into_index(root.path(), &options.clone().into_parts().0)
                .expect("one-shot scan");
        assert!(report.is_complete());
        assert_eq!(live.total(), one_shot.total());
        assert_eq!(live.len(), one_shot.len());
        for path in [Path::new(""), Path::new("alpha"), Path::new("alpha/deep")] {
            assert_eq!(child_facts(&live, path), child_facts(&one_shot, path));
            assert_eq!(live.directory_complete(path), Some(true));
        }
        opened.close().expect("close");
    }

    #[test]
    fn parent_listing_commits_before_prioritized_child_work_without_a_clock_change() {
        let root = tempfile::tempdir().expect("temp root");
        for directory in ["alpha", "target"] {
            std::fs::create_dir(root.path().join(directory)).expect("fixture directory");
            std::fs::write(root.path().join(directory).join("leaf"), directory)
                .expect("fixture file");
        }
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::AfterRootDirectory).arm();
        let opened = OpenedIndex::open_for_test(
            root.path(),
            OpenOptions { batch_size: 64, ..OpenOptions::default() },
            Arc::clone(&controls),
        )
        .expect("opened root");
        controls.gate(TestPoint::AfterRootDirectory).wait_reached();

        let before_priority = opened.state.index.clock().expect("clock");
        assert_eq!(
            opened.state.index.directory_complete(Path::new("")).expect("root completeness"),
            Some(true)
        );
        assert_eq!(
            opened
                .state
                .index
                .directory_complete(Path::new("target"))
                .expect("target completeness"),
            Some(false)
        );
        opened
            .prioritize(&[crate::EntryPath::Native(PathBuf::from("target"))])
            .expect("prioritize");
        assert_eq!(opened.state.index.clock().expect("clock"), before_priority);
        controls.gate(TestPoint::AfterRootDirectory).release();
        let state = wait_until_settled(&opened);
        assert_eq!(state.coverage, crate::Coverage::Complete);

        let since = opened.state.index.since(before_priority).expect("commits after root");
        let first_file = since
            .commits
            .iter()
            .flat_map(|commit| &commit.changes)
            .find_map(|change| match change {
                crate::EffectiveChange::Inserted { path, kind: EntryKind::File, .. } => {
                    Some(path.clone())
                }
                _ => None,
            })
            .expect("child file commit");
        assert_eq!(first_file, PathBuf::from("target/leaf"));
        opened.close().expect("close");
    }

    /// Grouping by priority changes what a pop costs, never which directory it returns.
    ///
    /// The reference is the per-pop scan the frontier used to run: the pending directory
    /// whose first matching priority is earliest, ties broken by queue position, and
    /// otherwise the front of the queue. A deterministic mix of pops that queue children,
    /// arbitrary extends, and priority changes must pop the same sequence from both.
    #[test]
    fn the_grouped_frontier_pops_in_the_order_the_scan_chose() {
        fn reference_pop(
            pending: &mut VecDeque<PendingDirectory>,
            priorities: &[PathBuf],
        ) -> Option<PendingDirectory> {
            let selected = pending
                .iter()
                .enumerate()
                .filter_map(|(position, entry)| {
                    priorities
                        .iter()
                        .position(|priority| {
                            priority.starts_with(&entry.path) || entry.path.starts_with(priority)
                        })
                        .map(|priority| (priority, position))
                })
                .min()
                .map_or(0, |(_, position)| position);
            pending.remove(selected)
        }

        const PATHS: [&str; 7] = ["a", "b", "a/b", "b/a", "a/b/c", "c", "c/a/b"];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move |bound: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % u64::try_from(bound).expect("small bound")).expect("fits")
        };
        let frontier = DiscoveryFrontier::new();
        let mut reference =
            VecDeque::from([PendingDirectory { path: PathBuf::new(), depth: 0, device: 0 }]);
        let mut priorities = Vec::new();
        for step in 0..4_000 {
            match next(10) {
                0..=4 => {
                    let expected = reference_pop(&mut reference, &priorities);
                    let actual = frontier.pop();
                    assert_eq!(
                        actual.as_ref().map(|directory| &directory.path),
                        expected.as_ref().map(|directory| &directory.path),
                        "step {step}"
                    );
                    if let Some(parent) = expected {
                        let children: Vec<_> = (0..next(3))
                            .map(|child| PendingDirectory {
                                path: parent.path.join(["a", "b", "c"][child]),
                                depth: parent.depth + 1,
                                device: 0,
                            })
                            .collect();
                        reference.extend(children.iter().cloned());
                        frontier.extend(children);
                    }
                }
                5..=7 => {
                    let directory = PendingDirectory {
                        path: PathBuf::from(PATHS[next(7)]),
                        depth: 1,
                        device: 0,
                    };
                    reference.push_back(directory.clone());
                    frontier.extend([directory]);
                }
                _ => {
                    let mut chosen: Vec<_> =
                        (0..next(4)).map(|_| PathBuf::from(PATHS[next(7)])).collect();
                    chosen.sort();
                    chosen.dedup();
                    frontier.prioritize(chosen.clone());
                    priorities = chosen;
                }
            }
        }
        while let Some(expected) = reference_pop(&mut reference, &priorities) {
            assert_eq!(frontier.pop().map(|directory| directory.path), Some(expected.path));
        }
        assert!(frontier.pop().is_none());
    }

    #[test]
    fn reaching_a_file_limit_without_refusal_remains_complete() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("one"), b"1").expect("fixture");
        std::fs::write(root.path().join("two"), b"2").expect("fixture");
        let opened = open_fixture(
            root.path(),
            OpenOptions {
                budget: DiscoveryBudget { max_files: Some(2) },
                ..OpenOptions::default()
            },
        )
        .expect("opened root");

        let state = wait_until_settled(&opened);
        assert_eq!(state.coverage, crate::Coverage::Complete);
        assert_eq!(state.progress.files_retained, 2);
        assert_eq!(
            opened.state.index.directory_complete(Path::new("")).expect("root completeness"),
            Some(true)
        );
        opened.close().expect("close");
    }

    #[test]
    fn one_read_returns_lookup_state_and_version_from_one_boundary() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![Op::Upsert {
                path: PathBuf::from("note.txt"),
                kind: EntryKind::File,
                attrs: crate::Attrs { size: 7, ..crate::Attrs::default() },
            }]))
            .expect("seed entry");

        let response = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("note.txt")),
                        include_ignored_from: false,
                    },
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("missing.txt")),
                        include_ignored_from: false,
                    },
                ],
                ..crate::ReadRequest::default()
            })
            .expect("coherent read");

        assert_eq!(response.version.sequence, opened.state.index.clock().expect("clock"));
        assert_eq!(response.state, opened.state.index.state().expect("state"));
        assert_eq!(response.results.len(), 2);
        assert!(matches!(
            &response.results[0],
            crate::ProjectionResult::Lookup(crate::Knowledge::Present(entry))
                if entry.path == Path::new("note.txt") && entry.attrs.size == 7
        ));
        assert!(matches!(
            response.results[1],
            crate::ProjectionResult::Lookup(crate::Knowledge::Absent)
        ));
        opened.close().expect("close");
    }

    #[test]
    fn change_poll_returns_the_detached_exact_range_and_terminal_state() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let after = current_version(&opened);
        apply_and_notify(
            &opened,
            &Observation::new(vec![Op::Upsert {
                path: PathBuf::from("note.txt"),
                kind: EntryKind::File,
                attrs: crate::Attrs { size: 7, ..crate::Attrs::default() },
            }]),
        );
        let state_only = opened
            .state
            .index
            .transition_discovery(DiscoveryTransition::Begin)
            .expect("state-only commit");
        assert!(state_only.commit.as_ref().is_some_and(|commit| commit.changes.is_empty()));
        opened.state.journal.notify_commit();

        let poll = opened
            .changes(crate::ChangeRequest::new(after, std::time::Duration::ZERO))
            .expect("immediate changes");
        let crate::ChangeOutcome::Changes { commits, impact } = &poll.outcome else {
            panic!("expected changes");
        };
        let detached = opened.state.index.since(after.sequence).expect("detached range");
        assert_eq!(commits, &detached.commits);
        assert_eq!(commits.len(), 2);
        assert!(commits[1].changes.is_empty(), "state-only commit remains observable");
        assert!(impact.domains.contains(&crate::ImpactDomain::State));
        assert_eq!(poll.cursor, poll.version);
        assert_eq!(poll.version.sequence, detached.clock);
        assert_eq!(poll.state, detached.state);
        assert_eq!(poll.work.commits_visited, 2);
        assert_eq!(poll.work.commits_returned, 2);
        opened.close().expect("close");
    }

    #[test]
    fn idle_change_poll_waits_without_advancing_its_cursor() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let after = current_version(&opened);
        let poll = opened
            .changes(crate::ChangeRequest::new(after, std::time::Duration::from_millis(5)))
            .expect("idle poll");

        assert!(matches!(poll.outcome, crate::ChangeOutcome::Idle));
        assert_eq!(poll.cursor, after);
        assert_eq!(poll.version, after);
        assert_eq!(poll.work, crate::Work::default());
        opened.close().expect("close");
    }

    #[test]
    fn a_commit_at_the_wait_boundary_cannot_lose_its_wakeup() {
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeJournalWait).arm();
        let (_root, opened) = opened(Arc::clone(&controls));
        let after = current_version(&opened);
        let poller = opened.clone();
        let poll = thread::spawn(move || {
            poller.changes(crate::ChangeRequest::new(after, std::time::Duration::from_secs(5)))
        });
        controls.gate(TestPoint::BeforeJournalWait).wait_reached();

        let (applied_sender, applied_receiver) = std::sync::mpsc::sync_channel(0);
        let committer = opened.clone();
        let commit = thread::spawn(move || {
            let outcome = committer
                .state
                .index
                .apply(&Observation::new(vec![Op::Upsert {
                    path: PathBuf::from("arrived"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                }]))
                .expect("commit at wait boundary");
            applied_sender.send(()).expect("report applied commit");
            if outcome.commit.is_some() {
                committer.state.journal.notify_commit();
            }
        });
        applied_receiver.recv_timeout(TEST_GATE_TIMEOUT).expect("commit applied");
        controls.gate(TestPoint::BeforeJournalWait).release();

        commit.join().expect("committer");
        let poll = poll.join().expect("poller").expect("change poll");
        assert!(matches!(
            poll.outcome,
            crate::ChangeOutcome::Changes { ref commits, .. } if commits.len() == 1
        ));
        opened.close().expect("close");
    }

    /// A long timeout, so a poll that returns within the gate's deadline was woken by its
    /// cancel and did not wait the timeout out.
    const UNCANCELLED_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

    fn spawn_poll(
        opened: &OpenedIndex,
        after: crate::EngineVersion,
        cancel: Option<ChangeCancel>,
    ) -> std::sync::mpsc::Receiver<Result<crate::ChangePoll>> {
        let poller = opened.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let request = crate::ChangeRequest::new(after, UNCANCELLED_WAIT);
            let poll = match cancel {
                Some(cancel) => poller.changes_cancellable(request, &cancel),
                None => poller.changes(request),
            };
            let _ = sender.send(poll);
        });
        receiver
    }

    /// Cancelling wakes the one blocked wait at once, idle with its cursor unmoved, and
    /// leaves the root open. The cancel is issued while the poll holds the journal lock on
    /// its way into the wait, the boundary where a wakeup could be lost.
    #[test]
    fn a_cancelled_wait_returns_idle_at_once_and_leaves_the_root_open() {
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeJournalWait).arm();
        let (_root, opened) = opened(Arc::clone(&controls));
        let after = current_version(&opened);
        let cancel = ChangeCancel::new();
        let poll = spawn_poll(&opened, after, Some(cancel.clone()));
        controls.gate(TestPoint::BeforeJournalWait).wait_reached();

        let handle = cancel.clone();
        let cancel_thread = thread::spawn(move || handle.cancel());
        controls.gate(TestPoint::BeforeJournalWait).release();
        cancel_thread.join().expect("cancel thread");

        let poll = poll
            .recv_timeout(TEST_GATE_TIMEOUT)
            .expect("the cancel woke the wait")
            .expect("a cancelled wait is not an error");
        assert!(matches!(poll.outcome, crate::ChangeOutcome::Idle), "{:?}", poll.outcome);
        assert_eq!(poll.cursor, after);
        assert_eq!(poll.version, after);
        assert!(cancel.is_cancelled());

        let after_cancel = opened.read(crate::ReadRequest::default()).expect("still open");
        assert_eq!(after_cancel.version, after, "a cancel commits nothing");
        opened.close().expect("close");
    }

    /// A cancel ends waiting, never an answer: a cancelled handle stays cancelled, so a
    /// poll given it never waits, and it still returns commits that are already there.
    #[test]
    fn a_cancelled_handle_never_waits_but_still_returns_retained_commits() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let after = current_version(&opened);
        let cancel = ChangeCancel::new();
        cancel.cancel();
        cancel.cancel();

        let idle = spawn_poll(&opened, after, Some(cancel.clone()))
            .recv_timeout(TEST_GATE_TIMEOUT)
            .expect("a cancelled handle does not wait")
            .expect("idle poll");
        assert!(matches!(idle.outcome, crate::ChangeOutcome::Idle), "{:?}", idle.outcome);
        assert_eq!(idle.cursor, after);

        apply_and_notify(
            &opened,
            &Observation::new(vec![Op::Upsert {
                path: PathBuf::from("arrived"),
                kind: EntryKind::File,
                attrs: crate::Attrs::default(),
            }]),
        );
        let changes = spawn_poll(&opened, after, Some(cancel))
            .recv_timeout(TEST_GATE_TIMEOUT)
            .expect("retained commits need no wait")
            .expect("change poll");
        assert!(matches!(
            changes.outcome,
            crate::ChangeOutcome::Changes { ref commits, .. } if commits.len() == 1
        ));
        assert!(changes.cursor.sequence > after.sequence);
        opened.close().expect("close");
    }

    /// Cancelling one wait leaves every other waiter waiting: a waiter with no handle and
    /// one with its own still return only for the commit, and each is woken at most once
    /// in between, by the cancel's notification, rather than spinning.
    #[test]
    fn cancelling_one_wait_leaves_the_other_waiters_waiting() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let after = current_version(&opened);
        let cancelled = ChangeCancel::new();
        let kept = ChangeCancel::new();
        let plain = spawn_poll(&opened, after, None);
        let own = spawn_poll(&opened, after, Some(kept.clone()));
        let target = spawn_poll(&opened, after, Some(cancelled.clone()));
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while opened.state.journal.waiting() < 3 {
            assert!(std::time::Instant::now() < deadline, "three polls never waited");
            thread::yield_now();
        }
        let wakeups = opened.state.journal.wakeups();

        cancelled.cancel();
        let target = target
            .recv_timeout(TEST_GATE_TIMEOUT)
            .expect("the cancel woke its wait")
            .expect("idle poll");
        assert!(matches!(target.outcome, crate::ChangeOutcome::Idle));
        assert!(!kept.is_cancelled());
        assert!(matches!(plain.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)));
        assert!(matches!(own.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)));
        // The cancel woke all three, and the two it did not cancel go back to waiting.
        // Commit only once all three have woken and both have resumed, so the count below
        // cannot depend on whether the commit beat one of them back.
        while opened.state.journal.wakeups() - wakeups < 3 || opened.state.journal.waiting() != 2 {
            assert!(std::time::Instant::now() < deadline, "the other waits never resumed");
            thread::yield_now();
        }

        apply_and_notify(
            &opened,
            &Observation::new(vec![Op::Upsert {
                path: PathBuf::from("arrived"),
                kind: EntryKind::File,
                attrs: crate::Attrs::default(),
            }]),
        );
        for waiter in [plain, own] {
            let poll = waiter
                .recv_timeout(TEST_GATE_TIMEOUT)
                .expect("the commit woke the wait")
                .expect("change poll");
            assert!(matches!(
                poll.outcome,
                crate::ChangeOutcome::Changes { ref commits, .. } if commits.len() == 1
            ));
        }
        // Five wakeups: the cancel wakes all three waits and the commit the two that went
        // back to waiting. The slack admits the spurious wakeups a condition variable may
        // deliver; a waiter that spun would exceed it by orders of magnitude.
        // A spurious wakeup can also land between the cancel and the commit, which only
        // adds to the count.
        let woken = opened.state.journal.wakeups() - wakeups;
        assert!((5..=8).contains(&woken), "waiters woke {woken} times");
        opened.close().expect("close");
    }

    /// Close still wins over a cancellable wait: closing the root ends it with
    /// `OpenedIndexClosed`, as it ends every waiter, and cancelling the handle afterwards
    /// is harmless. A later poll given the handle is refused as closed, not answered idle.
    #[test]
    fn closing_the_root_ends_a_cancellable_wait_as_closed() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let after = current_version(&opened);
        let cancel = ChangeCancel::new();
        let poll = spawn_poll(&opened, after, Some(cancel.clone()));
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while opened.state.journal.waiting() < 1 {
            assert!(std::time::Instant::now() < deadline, "the poll never waited");
            thread::yield_now();
        }

        opened.close().expect("close");
        let closed = poll.recv_timeout(TEST_GATE_TIMEOUT).expect("close woke the wait");
        assert!(matches!(closed, Err(Error::OpenedIndexClosed)), "{closed:?}");
        assert!(!cancel.is_cancelled());

        cancel.cancel();
        assert!(cancel.is_cancelled());
        let later =
            opened.changes_cancellable(crate::ChangeRequest::new(after, UNCANCELLED_WAIT), &cancel);
        assert!(matches!(later, Err(Error::OpenedIndexClosed)), "{later:?}");
    }

    #[test]
    fn progressive_discovery_notifies_the_same_change_poll() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("discovered"), b"data").expect("fixture");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeDiscovery).arm();
        let opened =
            OpenedIndex::open_for_test(root.path(), OpenOptions::default(), Arc::clone(&controls))
                .expect("opened root");
        let after = current_version(&opened);
        let poller = opened.clone();
        let poll = thread::spawn(move || {
            poller.changes(crate::ChangeRequest::new(after, std::time::Duration::from_secs(5)))
        });

        controls.gate(TestPoint::BeforeDiscovery).release();
        let poll = poll.join().expect("poller").expect("discovery changes");
        assert!(matches!(
            poll.outcome,
            crate::ChangeOutcome::Changes { ref commits, .. } if !commits.is_empty()
        ));
        assert!(poll.version.sequence > after.sequence);
        wait_until_settled(&opened);
        opened.close().expect("close");
    }

    #[test]
    fn terminal_state_only_discovery_commit_wakes_a_blocked_poll() {
        let root = tempfile::tempdir().expect("temp root");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::AfterRootDirectory).arm();
        controls.gate(TestPoint::BeforeJournalWait).arm();
        let opened =
            OpenedIndex::open_for_test(root.path(), OpenOptions::default(), Arc::clone(&controls))
                .expect("opened root");
        controls.gate(TestPoint::AfterRootDirectory).wait_reached();
        let after = current_version(&opened);
        let poller = opened.clone();
        let poll = thread::spawn(move || {
            poller.changes(crate::ChangeRequest::new(after, std::time::Duration::from_secs(5)))
        });
        controls.gate(TestPoint::BeforeJournalWait).wait_reached();
        controls.gate(TestPoint::BeforeJournalWait).release();
        controls.gate(TestPoint::AfterRootDirectory).release();

        let poll = poll.join().expect("poller").expect("terminal change");
        let crate::ChangeOutcome::Changes { commits, .. } = poll.outcome else {
            panic!("expected terminal change");
        };
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].changes, Vec::<crate::EffectiveChange>::new());
        assert!(commits[0].state.iter().any(|transition| matches!(
            transition,
            crate::StateTransition::IndexState {
                current: crate::IndexState { phase: crate::LifecyclePhase::Ready, .. },
                ..
            }
        )));
        assert_eq!(poll.state.phase, crate::LifecyclePhase::Ready);
        opened.close().expect("close");
    }

    #[test]
    fn change_cursors_reject_foreign_identity_and_future_sequences() {
        let (_first_root, first) = opened(Arc::new(TestControls::default()));
        let (_second_root, second) = opened(Arc::new(TestControls::default()));
        let first_version = current_version(&first);
        let second_version = current_version(&second);

        assert!(matches!(
            first.changes(crate::ChangeRequest::new(second_version, std::time::Duration::ZERO)),
            Err(Error::ChangeCursorUnavailable { .. })
        ));
        let future = crate::EngineVersion {
            sequence: first_version.sequence.checked_next().expect("future sequence"),
            ..first_version
        };
        assert!(matches!(
            first.changes(crate::ChangeRequest::new(future, std::time::Duration::ZERO)),
            Err(Error::ChangeCursorUnavailable { .. })
        ));
        first.close().expect("first close");
        second.close().expect("second close");
    }

    /// Opens a root with no discovery, at the smallest journal budget it accepts.
    fn opened_at_the_minimum_journal_budget() -> (tempfile::TempDir, OpenedIndex) {
        let controls = Arc::new(TestControls::default());
        controls.discovery_disabled.store(true, Ordering::Release);
        let root = tempfile::tempdir().expect("temp root");
        let opened = OpenedIndex::open_for_test(
            root.path(),
            OpenOptions {
                journal_capacity_bytes: crate::MIN_JOURNAL_CAPACITY_BYTES,
                ..OpenOptions::default()
            },
            controls,
        )
        .expect("opened root");
        (root, opened)
    }

    /// The least budget accepted holds history worth polling, not one commit: a consumer
    /// that falls behind by a burst of single-file commits still receives every one.
    #[test]
    fn the_minimum_journal_budget_delivers_a_burst_of_single_file_commits() {
        const BURST: usize = 64;
        let (_root, opened) = opened_at_the_minimum_journal_budget();
        let after = current_version(&opened);
        for index in 0..BURST {
            apply_and_notify(
                &opened,
                &Observation::new(vec![Op::Upsert {
                    path: PathBuf::from(format!("file-{index:02}")),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                }]),
            );
        }

        let poll = opened
            .changes(crate::ChangeRequest::new(after, std::time::Duration::ZERO))
            .expect("burst");
        let crate::ChangeOutcome::Changes { commits, .. } = &poll.outcome else {
            panic!("expected the burst's commits: {:?}", poll.outcome);
        };
        assert_eq!(commits.len(), BURST);
        opened.close().expect("close");
    }

    #[test]
    fn a_slow_consumer_gets_one_coherent_all_dirty_reset() {
        let (_root, opened) = opened_at_the_minimum_journal_budget();
        let after = current_version(&opened);
        // One commit that costs more than the whole budget: many long names at once.
        let outcome = apply_and_notify(
            &opened,
            &Observation::new(
                (0..=crate::MAX_CHANGED_PATHS)
                    .map(|index| Op::Upsert {
                        path: PathBuf::from(format!("{index:0>200}")),
                        kind: EntryKind::File,
                        attrs: crate::Attrs::default(),
                    })
                    .collect(),
            ),
        );
        let commit = outcome.commit.expect("effective commit");
        assert!(commit.retained_cost() > crate::MIN_JOURNAL_CAPACITY_BYTES);

        let poll = opened
            .changes(crate::ChangeRequest::new(after, std::time::Duration::ZERO))
            .expect("consumer reset");
        let crate::ChangeOutcome::Reset { impact } = &poll.outcome else {
            panic!("expected reset");
        };
        assert!(impact.all_dirty);
        assert_eq!(impact.removed_subtrees, Vec::<crate::PortablePath>::new());
        assert_eq!(impact.changed_paths, Vec::<crate::PortablePath>::new());
        assert_eq!(impact.ancestor_paths, Vec::<crate::PortablePath>::new());
        assert_eq!(impact.domains.len(), 6);
        assert_eq!(poll.cursor, poll.version);
        assert_eq!(poll.state, opened.state.index.state().expect("terminal state"));
        assert!(opened.state.index.since(after.sequence).expect("history").truncated);
        opened.close().expect("close");
    }

    #[test]
    fn close_wakes_a_blocked_change_poll() {
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeJournalWait).arm();
        let (_root, opened) = opened(Arc::clone(&controls));
        let after = current_version(&opened);
        let poller = opened.clone();
        let poll = thread::spawn(move || {
            poller.changes(crate::ChangeRequest::new(after, std::time::Duration::from_secs(60)))
        });
        controls.gate(TestPoint::BeforeJournalWait).wait_reached();
        controls.gate(TestPoint::BeforeJournalWait).release();
        opened.close().expect("close");

        assert!(matches!(poll.join().expect("poller"), Err(Error::OpenedIndexClosed)));
    }

    #[test]
    fn change_invalidations_fail_closed_at_the_existing_path_bound() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let after = current_version(&opened);
        let ops = (0..=crate::MAX_CHANGED_PATHS)
            .map(|index| Op::Upsert {
                path: PathBuf::from(format!("entry-{index}")),
                kind: EntryKind::File,
                attrs: crate::Attrs::default(),
            })
            .collect();
        apply_and_notify(&opened, &Observation::new(ops));

        let poll = opened
            .changes(crate::ChangeRequest::new(after, std::time::Duration::ZERO))
            .expect("bounded invalidation");
        assert!(matches!(
            poll.outcome,
            crate::ChangeOutcome::Changes {
                ref commits,
                impact: crate::Impact {
                    all_dirty: true,
                    ref removed_subtrees,
                    ref changed_paths,
                    ref ancestor_paths,
                    ..
                },
            } if commits.len() == 1
                && removed_subtrees.is_empty()
                && changed_paths.is_empty()
                && ancestor_paths.is_empty()
        ));
        opened.close().expect("close");
    }

    #[test]
    fn lookup_uses_directory_completeness_before_global_discovery_settles() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .transition_discovery(DiscoveryTransition::Begin)
            .expect("begin discovery");
        opened
            .state
            .index
            .apply(&Observation::new(vec![Op::Upsert {
                path: PathBuf::from("known"),
                kind: EntryKind::Dir,
                attrs: crate::Attrs::default(),
            }]))
            .expect("seed directory");

        let lookup = || {
            opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("known/missing")),
                        include_ignored_from: false,
                    }],
                    ..crate::ReadRequest::default()
                })
                .expect("lookup")
                .results
                .into_iter()
                .next()
                .expect("lookup result")
        };
        assert!(matches!(
            lookup(),
            crate::ProjectionResult::Lookup(crate::Knowledge::Unknown {
                reason: crate::CoverageReason::Building
            })
        ));

        opened
            .state
            .index
            .apply_discovery(
                &Observation::new(Vec::new()),
                DiscoveryCommit {
                    directory_complete: Some(PathBuf::from("known")),
                    transition: None,
                },
            )
            .expect("complete directory");
        assert!(matches!(lookup(), crate::ProjectionResult::Lookup(crate::Knowledge::Absent)));
        assert!(matches!(
            opened.state.index.state().expect("state").coverage,
            crate::Coverage::Partial(_)
        ));
        opened.close().expect("close");
    }

    /// The completion transition carries the canonical relative path, whatever spelling the
    /// producer used. Discovery happened to build canonical paths; nothing else guaranteed it.
    #[test]
    fn directory_completion_publishes_the_canonical_relative_path() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .transition_discovery(DiscoveryTransition::Begin)
            .expect("begin discovery");
        opened
            .state
            .index
            .apply(&Observation::new(vec![Op::Upsert {
                path: PathBuf::from("known"),
                kind: EntryKind::Dir,
                attrs: crate::Attrs::default(),
            }]))
            .expect("seed directory");

        let outcome = opened
            .state
            .index
            .apply_discovery(
                &Observation::new(Vec::new()),
                DiscoveryCommit {
                    directory_complete: Some(PathBuf::from("./known")),
                    transition: None,
                },
            )
            .expect("complete directory");

        let commit = outcome.commit.expect("completion commit");
        assert!(
            commit.state.contains(&crate::StateTransition::DirectoryComplete {
                path: PathBuf::from("known"),
            }),
            "{:?}",
            commit.state
        );
        assert_eq!(
            opened.state.index.directory_complete(Path::new("known")).expect("lookup"),
            Some(true)
        );
        opened.close().expect("close");
    }

    /// A tree page and a roll-up on a retained file refuse that projection, and only it.
    ///
    /// They used to contradict the lookup of the same path on a complete root: the tree
    /// answered `Absent`, which claims coverage proves the path missing, and the roll-up
    /// answered `Unknown { reason: Building }`, which a caller polling for an answer would
    /// wait on forever. Then they failed the whole read, so a mixed request lost the
    /// lookup beside them because one path had changed kind since an earlier page
    /// (`fdu-l89e`).
    #[test]
    fn a_path_of_the_wrong_kind_refuses_its_projection_and_the_read_still_answers() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let file = |path: &str| Op::Upsert {
            path: PathBuf::from(path),
            kind: EntryKind::File,
            attrs: crate::Attrs { size: 5, ..crate::Attrs::default() },
        };
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                file("a"),
                file("README.md"),
                Op::Upsert {
                    path: PathBuf::from("dir"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
            ]))
            .expect("seed tree");
        let page = crate::PageRequest { limit: 16, max_work: 64 };
        let tree = |path: &str| crate::ReadProjection::Tree {
            path: crate::EntryPath::Native(PathBuf::from(path)),
            depth: crate::query::Bound::Limit(1),
            include_ignored: true,
            include_ignored_from: false,
            page,
        };
        // The directory answers while it is one: the path a caller holds is a good path.
        let before = opened
            .read(crate::ReadRequest { projections: vec![tree("dir")], ..Default::default() })
            .expect("tree of a directory");
        assert!(matches!(
            before.results.as_slice(),
            [crate::ProjectionResult::Tree(crate::Knowledge::Present(_))]
        ));

        opened.state.index.apply(&Observation::new(vec![file("dir")])).expect("dir became a file");
        assert_eq!(opened.state.index.state().expect("state").coverage, crate::Coverage::Complete);
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("a")),
                        include_ignored_from: false,
                    },
                    tree("dir"),
                    crate::ReadProjection::RollUp {
                        path: crate::EntryPath::Native(PathBuf::from("README.md")),
                    },
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("dir")),
                        include_ignored_from: false,
                    },
                ],
                ..crate::ReadRequest::default()
            })
            .expect("a refusal does not fail the read");
        match response.results.as_slice() {
            [
                crate::ProjectionResult::Lookup(crate::Knowledge::Present(a)),
                crate::ProjectionResult::Refused(crate::ProjectionRefusal::NotADirectory {
                    path: tree_path,
                }),
                crate::ProjectionResult::Refused(crate::ProjectionRefusal::NotADirectory {
                    path: rollup_path,
                }),
                crate::ProjectionResult::Lookup(crate::Knowledge::Present(dir)),
            ] => {
                assert_eq!(a.path, Path::new("a"));
                assert_eq!(tree_path, Path::new("dir"));
                assert_eq!(rollup_path, Path::new("README.md"));
                assert_eq!(dir.kind, EntryKind::File);
            }
            other => panic!("each projection answers for itself: {other:?}"),
        }
        assert_eq!(response.work.rows_returned, 2, "a refusal returns no rows");

        // Below a file nothing can exist, and a complete root can say so.
        assert!(matches!(
            opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::RollUp {
                        path: crate::EntryPath::Native(PathBuf::from("README.md/inner")),
                    }],
                    ..crate::ReadRequest::default()
                })
                .expect("rollup below a file")
                .results[0],
            crate::ProjectionResult::RollUp(crate::Knowledge::Absent)
        ));
        opened.close().expect("close");
    }

    /// Seed an opened root whose names need escaping, without touching a filesystem.
    #[cfg(unix)]
    fn opened_with_escaped_names() -> (tempfile::TempDir, OpenedIndex) {
        use std::os::unix::ffi::OsStrExt;
        let (root, opened) = opened(Arc::new(TestControls::default()));
        let native = |bytes: &[u8]| PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
        let file = |path: PathBuf| Op::Upsert {
            path,
            kind: EntryKind::File,
            attrs: crate::Attrs { size: 3, ..crate::Attrs::default() },
        };
        let dir = |path: PathBuf| Op::Upsert {
            path,
            kind: EntryKind::Dir,
            attrs: crate::Attrs::default(),
        };
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                dir(native(b"x\xff")),
                file(native(b"x\xff/inner.txt")),
                dir(PathBuf::from("a\\b")),
                file(PathBuf::from("a\\b/deep.txt")),
                file(PathBuf::from("a\\b.txt")),
                file(PathBuf::from("100%.txt")),
                dir(PathBuf::from("src")),
                file(PathBuf::from("src/lib.rs")),
            ]))
            .expect("seed escaped names");
        (root, opened)
    }

    /// The portable paths of the files one projection admits.
    #[cfg(unix)]
    fn admitted_files(result: &crate::ProjectionResult) -> std::collections::BTreeSet<String> {
        match result {
            crate::ProjectionResult::Flat(page) => {
                assert!(page.next.is_none(), "one page holds the fixture");
                page.rows
                    .iter()
                    .filter(|row| row.kind == EntryKind::File)
                    .map(|row| row.portable_path.as_str().to_owned())
                    .collect()
            }
            crate::ProjectionResult::Report(report) => match report.sections.as_slice() {
                [crate::query::Section::Files { rows, .. }] => rows
                    .iter()
                    .filter(|row| row.kind == EntryKind::File)
                    .map(|row| read::portable_path(&row.path).as_str().to_owned())
                    .collect(),
                other => panic!("a files report: {other:?}"),
            },
            other => panic!("a page or a report: {other:?}"),
        }
    }

    /// Every projection in an opened read filters by one spelling: the portable path.
    ///
    /// Flat and aggregate took the name from the portable path and the relative path from
    /// the native one, ancestor names compared native components, and a report projection
    /// matched native names, so `exact_names: ["100%.txt"]`, an unanchored glob, and an
    /// anchored one each answered differently, and a non-UTF-8 ancestor could not be named
    /// at all (`fdu-8w5k`).
    #[cfg(unix)]
    #[test]
    fn every_projection_filters_by_the_portable_identity_a_page_returns() {
        let (_root, opened) = opened_with_escaped_names();
        let glob = |source: &str| crate::query::Pattern::parse(source).expect("pattern");
        let names = |values: &[&str]| values.iter().map(ToString::to_string).collect::<Vec<_>>();
        let cases: Vec<(&str, crate::query::Filter, &[&str])> = vec![
            (
                "an exact name, escaped",
                crate::query::Filter {
                    names: vec![crate::query::NamePredicate::ExactName("100%25.txt".into())],
                    ..Default::default()
                },
                &["100%25.txt"],
            ),
            (
                "an exact name in its native spelling",
                crate::query::Filter {
                    names: vec![crate::query::NamePredicate::ExactName("100%.txt".into())],
                    ..Default::default()
                },
                &[],
            ),
            (
                "a non-UTF-8 ancestor",
                crate::query::Filter { ancestor_names: names(&["x%FF"]), ..Default::default() },
                &["x%FF/inner.txt"],
            ),
            (
                "a terminal suffix below that ancestor",
                crate::query::Filter {
                    names: vec![crate::query::NamePredicate::TerminalSuffix(".txt".into())],
                    ancestor_names: names(&["x%FF"]),
                    ..Default::default()
                },
                &["x%FF/inner.txt"],
            ),
            (
                "an anchored glob through the escaped directory",
                crate::query::Filter { include: vec![glob("x%FF/*")], ..Default::default() },
                &["x%FF/inner.txt"],
            ),
            (
                "an unanchored glob on an escaped name",
                crate::query::Filter { include: vec![glob("100%25.txt")], ..Default::default() },
                &["100%25.txt"],
            ),
            (
                "an unanchored glob in the native spelling",
                crate::query::Filter { include: vec![glob("100%.txt")], ..Default::default() },
                &[],
            ),
            (
                "an exclusion by escaped directory",
                crate::query::Filter { exclude: vec![glob("x%FF/**")], ..Default::default() },
                &["100%25.txt", "a%5Cb.txt", "a%5Cb/deep.txt", "src/lib.rs"],
            ),
            (
                "a backslash directory as an ancestor name",
                crate::query::Filter { ancestor_names: names(&["a%5Cb"]), ..Default::default() },
                &["a%5Cb/deep.txt"],
            ),
            (
                "an exact name with an escaped backslash",
                crate::query::Filter {
                    names: vec![crate::query::NamePredicate::ExactName("a%5Cb.txt".to_owned())],
                    ..Default::default()
                },
                &["a%5Cb.txt"],
            ),
            (
                "an anchored glob through a backslash directory",
                crate::query::Filter { include: vec![glob("a%5Cb/*")], ..Default::default() },
                &["a%5Cb/deep.txt"],
            ),
        ];
        for (case, filter, expected) in cases {
            let expected: std::collections::BTreeSet<String> =
                expected.iter().map(ToString::to_string).collect();
            let report = crate::ReadProjection::Report(crate::ReportRequest {
                query: crate::query::Query {
                    views: vec![crate::query::ViewSpec::Files],
                    selection: crate::query::Selection {
                        filter: filter.clone(),
                        ..crate::query::Selection::default()
                    },
                    ..crate::query::Query::default()
                },
                now: std::time::SystemTime::UNIX_EPOCH,
                max_work: 1_000,
            });
            let response = opened
                .read(crate::ReadRequest {
                    projections: vec![
                        crate::ReadProjection::Flat {
                            filter: filter.clone(),
                            shape: crate::RowShape::Compact,
                            page: crate::PageRequest { limit: 64, max_work: 1_000 },
                        },
                        crate::ReadProjection::Aggregate {
                            filter: crate::query::Filter {
                                kinds: vec![EntryKind::File],
                                ..filter.clone()
                            },
                            count_cap: 64,
                            max_work: 1_000,
                        },
                        report,
                    ],
                    ..crate::ReadRequest::default()
                })
                .expect(case);
            assert_eq!(admitted_files(&response.results[0]), expected, "flat: {case}");
            assert!(
                matches!(
                    response.results[1],
                    crate::ProjectionResult::Aggregate(crate::CountResult::Exact(count))
                        if count == expected.len() as u64
                ),
                "aggregate: {case}: {:?}",
                response.results[1]
            );
            assert_eq!(admitted_files(&response.results[2]), expected, "report: {case}");
        }
        opened.close().expect("close");
    }

    /// A path a page returned is a filter a caller can write back, on every axis.
    #[cfg(unix)]
    #[test]
    fn a_path_from_a_page_passes_back_into_a_filter_unchanged() {
        let (_root, opened) = opened_with_escaped_names();
        let flat = |filter: crate::query::Filter| {
            let response = opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::Flat {
                        filter,
                        shape: crate::RowShape::Compact,
                        page: crate::PageRequest { limit: 64, max_work: 1_000 },
                    }],
                    ..crate::ReadRequest::default()
                })
                .expect("flat page");
            admitted_files(&response.results[0])
        };
        let every = flat(crate::query::Filter::default());
        assert_eq!(
            every,
            ["100%25.txt", "a%5Cb.txt", "a%5Cb/deep.txt", "src/lib.rs", "x%FF/inner.txt"]
                .map(String::from)
                .into(),
            "the page names every file by its portable path"
        );
        for shown in &every {
            let only: std::collections::BTreeSet<String> = [shown.clone()].into();
            let (ancestors, name) = match shown.rsplit_once('/') {
                Some((ancestors, name)) => (Some(ancestors), name),
                None => (None, shown.as_str()),
            };
            let anchored = crate::query::Pattern::parse(&format!("**/{shown}")).expect("glob");
            assert_eq!(
                flat(crate::query::Filter { include: vec![anchored], ..Default::default() }),
                only,
                "the whole path as a glob: {shown}"
            );
            assert_eq!(
                flat(crate::query::Filter {
                    names: vec![crate::query::NamePredicate::ExactName(name.to_owned())],
                    ..Default::default()
                }),
                only,
                "its name as an exact name: {shown}"
            );
            if let Some(ancestors) = ancestors {
                let mut filter = crate::query::Filter::default();
                filter.admit_ancestor_name(ancestors).expect("a page component is a valid name");
                assert_eq!(flat(filter), only, "its parent as an ancestor name: {shown}");
            }
        }
        opened.close().expect("close");
    }

    #[test]
    fn nul_bearing_native_paths_are_rejected_without_degrading_healthy_root() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("a.txt"), b"hello").expect("write");
        let opened = open_fixture(dir.path(), OpenOptions::default()).expect("open");
        wait_until_settled(&opened);
        let before = opened.read(crate::ReadRequest::default()).expect("state");
        assert_eq!(before.state.coverage, crate::Coverage::Complete);
        assert_eq!(before.state.freshness, crate::Freshness::Fresh);

        assert!(matches!(
            opened.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::lookup(crate::EntryPath::native("a\0b"))],
                ..crate::ReadRequest::default()
            }),
            Err(crate::Error::PathEscapesRoot(_))
        ));
        assert!(matches!(
            opened.prioritize(&[crate::EntryPath::native("a\0b")]),
            Err(crate::Error::PathEscapesRoot(_))
        ));

        let receipt = opened.refresh(&[crate::EntryPath::native("a\0b")]).expect("refresh");
        assert_eq!(receipt.accepted, Vec::<PathBuf>::new());
        assert_eq!(receipt.rejected.len(), 1);
        assert_eq!(receipt.rejected[0].reason, crate::RefreshRejection::OutsideRoot);
        assert_eq!(receipt.state.coverage, crate::Coverage::Complete);
        assert_eq!(receipt.state.freshness, crate::Freshness::Fresh);
        opened.close().expect("close");
    }

    #[test]
    fn invalid_entry_path_in_batch_read_fails_before_consuming_continuation() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("a.txt"), b"a").expect("write");
        std::fs::write(dir.path().join("b.txt"), b"b").expect("write");
        let opened = open_fixture(dir.path(), OpenOptions::default()).expect("open");
        wait_until_settled(&opened);
        let first = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Flat {
                    filter: crate::query::Filter::default(),
                    shape: crate::RowShape::Compact,
                    page: crate::PageRequest { limit: 1, max_work: 64 },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("first page");
        let token = match &first.results[0] {
            crate::ProjectionResult::Flat(page) => page.next.expect("continuation token"),
            other => panic!("expected flat page: {other:?}"),
        };

        let failed = opened.read(crate::ReadRequest {
            projections: vec![
                crate::ReadProjection::continue_from(
                    token,
                    crate::PageRequest { limit: 1, max_work: 64 },
                ),
                crate::ReadProjection::lookup(crate::EntryPath::native("../escape")),
            ],
            ..crate::ReadRequest::default()
        });
        assert!(matches!(failed, Err(crate::Error::PathEscapesRoot(_))));

        // Token was never consumed because validate_request rejected ../escape up front.
        let resumed = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(
                    token,
                    crate::PageRequest { limit: 1, max_work: 64 },
                )],
                ..crate::ReadRequest::default()
            })
            .expect("resume after failed batch");
        assert!(matches!(resumed.results[0], crate::ProjectionResult::Flat(_)));
        opened.close().expect("close");
    }

    #[cfg(unix)]
    #[test]
    fn budget_stopped_refresh_rejects_symlink_ancestry_before_observing_target() {
        let outer = tempfile::tempdir().expect("outer");
        let root = outer.path().join("root");
        let outside = outer.path().join("outside");
        std::fs::create_dir(&root).expect("mkdir root");
        std::fs::create_dir(&outside).expect("mkdir outside");
        std::fs::write(root.join("a.txt"), b"a").expect("write a");
        std::fs::write(root.join("b.txt"), b"b").expect("write b");
        std::fs::write(outside.join("secret.txt"), vec![b's'; 1_337]).expect("write secret");
        std::os::unix::fs::symlink(&outside, root.join("link")).expect("symlink");

        let opened = open_fixture(
            &root,
            OpenOptions {
                budget: DiscoveryBudget { max_files: Some(1) },
                ..OpenOptions::default()
            },
        )
        .expect("open");
        let settled = wait_until_settled(&opened);
        assert_eq!(settled.phase, crate::LifecyclePhase::Stopped);
        assert_eq!(settled.coverage, crate::Coverage::Partial(crate::CoverageReason::Budget));

        let receipt = opened
            .refresh(&[crate::EntryPath::parse_portable("link/secret.txt").expect("portable")])
            .expect("refresh");
        assert_eq!(receipt.accepted, Vec::<PathBuf>::new());
        assert_eq!(receipt.rejected.len(), 1);
        assert_eq!(receipt.rejected[0].reason, crate::RefreshRejection::UnsafeAncestry);
        assert_eq!(receipt.work.files_visited, 0);
        assert_eq!(receipt.work.bytes_visited, 0);
        opened.close().expect("close");
    }

    /// Admitting before building a row changes nothing a flat or aggregate read returns.
    ///
    /// The oracle is the definition those reads had before they admitted from retained
    /// facts: build every entry's full row from its native path, decide admission from
    /// that row, and keep the admitted rows in portable order. Generated selections over a
    /// tree holding every name shape a predicate reads -- escaped, not UTF-8, uppercase,
    /// compound, unrecognized, ignored -- must get the same rows and counts from both, at
    /// every page size, and a drain must be charged once per entry however it was paged.
    #[cfg(unix)]
    #[test]
    fn admitting_before_building_returns_the_rows_every_built_row_admitted() {
        use std::os::unix::ffi::OsStrExt;

        const SELECTIONS: usize = 160;
        let root = tempfile::tempdir().expect("temp root");
        let native = |bytes: &[u8]| root.path().join(std::ffi::OsStr::from_bytes(bytes));
        let files: [(&[u8], usize, u64); 16] = [
            (b"src/lib.rs", 40, 10),
            (b"src/Main.RS", 7, 20),
            (b"src/archive.tar.gz", 900, 30),
            (b"src/release.v2.zip", 64, 40),
            (b"README", 12, 50),
            (b"Makefile", 3, 60),
            (b"docs/guide.md", 300, 70),
            (b"docs/file.c++", 18, 80),
            (b"100%.txt", 5, 90),
            (b"x\xff/inner.txt", 9, 100),
            (b"x\xff/caf\xe9.rs", 33, 110),
            (b"build/out.o", 4_000, 120),
            (b"build/gen/made.rs", 2, 130),
            (b"app.log", 77, 140),
            (b"deep/a/b/c.py", 1, 150),
            (b".gitignore", 0, 160),
        ];
        for (bytes, size, seconds) in files {
            let path = native(bytes);
            let parent = path.parent().expect("a fixture file has a parent");
            // A filesystem that holds only Unicode names (APFS) refuses the undecodable
            // ones; the escaped `%` names still cover the portable spelling there.
            if let Err(error) = std::fs::create_dir_all(parent) {
                assert!(std::str::from_utf8(bytes).is_err(), "fixture directory: {error}");
                continue;
            }
            if let Err(error) = std::fs::write(&path, vec![b'x'; size]) {
                assert!(std::str::from_utf8(bytes).is_err(), "fixture file: {error}");
                continue;
            }
            std::fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|file| {
                    file.set_modified(
                        std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds),
                    )
                })
                .expect("fixture mtime");
        }
        std::fs::write(root.path().join(".gitignore"), "*.log\nbuild/\n").expect("controls");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).coverage, crate::Coverage::Complete);

        // Every entry's row built from its native path, with admission read off that row.
        let built: Vec<crate::EntryValue> = opened
            .state
            .index
            .read_with(|index| {
                index
                    .portable_entries()
                    .values()
                    .map(|id| {
                        let path = index.path_of(*id).expect("a served entry has a path");
                        let portable = crate::opened::read::portable_path(&path);
                        index.entry_value_at_with_ignored_from(*id, path, portable, false)
                    })
                    .collect()
            })
            .expect("read the oracle rows");
        let registry = crate::classify::TypeRegistry::compiled_shared();
        let admitted_by_row = |filter: &crate::query::Filter| -> Vec<&crate::EntryValue> {
            let compiled = filter
                .compile(
                    crate::query::FilterEvaluationMode::EntryOwn,
                    true,
                    &registry,
                    crate::query::NameIdentity::Portable,
                )
                .expect("valid generated filter");
            // Evaluate ancestor exclusion with the same tree semantics as the engine.
            let mut excluded_dirs: Vec<String> = Vec::new();
            built
                .iter()
                .filter(|row| {
                    let portable = row.portable_path.as_str();
                    let name = portable.rsplit('/').next().unwrap_or(portable);
                    if excluded_dirs.iter().any(|dir| {
                        portable.len() > dir.len()
                            && portable.starts_with(dir.as_str())
                            && portable.as_bytes()[dir.len()] == b'/'
                    }) {
                        return false;
                    }
                    if row.kind == EntryKind::Dir
                        && compiled.prunes_ancestor_by_exclude(Path::new(portable), name)
                    {
                        excluded_dirs.push(portable.to_owned());
                        return false;
                    }
                    let candidate = crate::query::Candidate {
                        relative: Path::new(portable),
                        name,
                        kind: row.kind,
                        bytes: row.attrs.size,
                        allocated: row.attrs.allocated,
                        times: row.attrs.times(),
                        ignored: row.ignored,
                    };
                    compiled.admits(&candidate, &registry)
                })
                .collect()
        };

        let mut state = 0x5eed_u64;
        let mut next = |bound: usize| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            usize::try_from(state >> 33).expect("31 bits fit") % bound
        };
        let patterns = ["*.rs", "src/**", "**/inner.txt", "x%FF/*", "*.MD", "deep/**/*.py"];
        let extensions = [".rs", ".gz", ".tar.gz", ".v2.zip", ".zip", ".md", ".txt"];
        let names = ["readme", "Makefile", "100%25.txt", "lib.rs"];
        let terminals = [".rs", ".zip", ".o", ".txt"];
        let ancestors = ["src", "x%FF", "a", "build", "gen"];
        let kinds = [EntryKind::File, EntryKind::Dir];
        for case in 0..SELECTIONS {
            let mut filter = crate::query::Filter::default();
            if next(3) == 0 {
                filter.kinds.push(kinds[next(kinds.len())]);
            }
            if next(4) == 0 {
                filter.include.push(
                    crate::query::Pattern::parse(patterns[next(patterns.len())]).expect("glob"),
                );
            }
            if next(5) == 0 {
                filter.exclude.push(
                    crate::query::Pattern::parse(patterns[next(patterns.len())]).expect("glob"),
                );
            }
            if next(4) == 0 {
                filter.min_size = Some([1, 10, 64][next(3)]);
            }
            if next(4) == 0 {
                filter.time = crate::TimeBasis::Modified;
                let since = (next(2) == 0).then(|| [0, 45, 95][next(3)] * 1_000_000_000);
                let before = (next(2) == 0).then(|| [60, 125, 200][next(3)] * 1_000_000_000);
                if since.zip(before).is_none_or(|(s, b)| s < b) {
                    filter.window = crate::query::TimeWindow { since, before };
                }
            }
            filter.ignored = [
                crate::query::IgnoredEntries::Include,
                crate::query::IgnoredEntries::Exclude,
                crate::query::IgnoredEntries::Only,
            ][next(5).min(2)];
            if next(5) == 0 {
                filter.size = crate::query::SizeMetric::Allocated;
            }
            if next(4) == 0 {
                let max = [0, 40, 512][next(3)];
                if filter.min_size.is_none_or(|min| min <= max) {
                    filter.max_size = Some(max);
                }
            }
            if next(6) == 0 {
                filter.ignored = crate::query::IgnoredEntries::Exclude;
            }
            let allows_files = filter.kinds.is_empty() || filter.kinds.contains(&EntryKind::File);
            if allows_files && next(3) == 0 {
                filter.names.push(crate::query::NamePredicate::LogicalExtension(
                    extensions[next(extensions.len())].into(),
                ));
            }
            if allows_files && next(5) == 0 {
                filter
                    .names
                    .push(crate::query::NamePredicate::ExactName(names[next(names.len())].into()));
            }
            if allows_files && next(4) == 0 {
                filter
                    .admit_terminal_extension(terminals[next(terminals.len())])
                    .expect("terminal suffix");
            }
            if next(4) == 0 {
                filter.admit_ancestor_name(ancestors[next(ancestors.len())]).expect("ancestor");
            }

            let expected = admitted_by_row(&filter);
            let shape = [crate::RowShape::Full, crate::RowShape::Compact][next(2)];
            let page =
                crate::PageRequest { limit: [1, 3, 64][next(3)], max_work: crate::MAX_PAGE_WORK };
            let mut projection =
                crate::ReadProjection::Flat { filter: filter.clone(), shape, page };
            let (mut rows, mut charged) = (Vec::new(), 0_u64);
            loop {
                let response = opened
                    .read(crate::ReadRequest { projections: vec![projection], expected: None })
                    .expect("flat page");
                charged += response.work.rows_visited;
                let [crate::ProjectionResult::Flat(flat)] = response.results.as_slice() else {
                    panic!("case {case}: a flat page: {:?}", response.results)
                };
                assert_eq!(response.work.rows_returned, flat.rows.len() as u64, "case {case}");
                rows.extend(flat.rows.iter().cloned());
                let Some(continuation) = flat.next else { break };
                projection = crate::ReadProjection::continue_from(continuation, page);
            }
            let shaped: Vec<crate::EntryValue> = expected
                .iter()
                .map(|row| {
                    let mut row = (*row).clone();
                    if shape == crate::RowShape::Compact {
                        row.rollup = None;
                        row.children_complete = None;
                    }
                    row
                })
                .collect();
            assert_eq!(rows, shaped, "case {case}: {filter:?}");
            assert!(
                charged <= built.len() as u64,
                "case {case}: charged {charged} exceeds {} entries",
                built.len()
            );

            let count_cap = [1, 2, crate::MAX_COUNT_CAP][next(3)];
            let response = opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::Aggregate {
                        filter: filter.clone(),
                        count_cap,
                        max_work: crate::MAX_PAGE_WORK,
                    }],
                    expected: None,
                })
                .expect("aggregate");
            let matches = expected.len() as u64;
            let count = if filter.is_unfiltered() || matches <= count_cap {
                crate::CountResult::Exact(matches)
            } else {
                crate::CountResult::AtLeast(count_cap)
            };
            let [crate::ProjectionResult::Aggregate(counted)] = response.results.as_slice() else {
                panic!("case {case}: an aggregate: {:?}", response.results)
            };
            assert_eq!(*counted, count, "case {case}: {filter:?}");
        }
        opened.close().expect("close");
    }

    /// A selection a constructor would refuse is refused by a read too, before any answer.
    #[test]
    fn a_read_refuses_a_hand_written_selection_the_constructors_would_refuse() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        for filter in [
            crate::query::Filter {
                names: vec![crate::query::NamePredicate::TerminalSuffix("rs".to_string())],
                ..Default::default()
            },
            crate::query::Filter { ancestor_names: vec!["..".to_string()], ..Default::default() },
        ] {
            let read = opened.read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::lookup(PathBuf::new()),
                    crate::ReadProjection::Aggregate { filter, count_cap: 8, max_work: 64 },
                ],
                ..crate::ReadRequest::default()
            });
            assert!(matches!(read, Err(Error::InvalidValue { .. })), "{read:?}");
        }
        opened.close().expect("close");
    }

    /// A page whose resume state is too large to retain refuses that page, and only it.
    ///
    /// The page has rows left, so returning them with no continuation would present a
    /// truncated page as a finished one. Failing the read instead discarded every other
    /// projection in it (READ-8).
    #[test]
    fn a_page_whose_continuation_cannot_be_retained_refuses_alone() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let file = |path: &str| Op::Upsert {
            path: PathBuf::from(path),
            kind: EntryKind::File,
            attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
        };
        opened
            .state
            .index
            .apply(&Observation::new(vec![file("a.txt"), file("b.txt")]))
            .expect("seed tree");
        // A selection this large is valid, and admits both files; it is only too large to
        // carry into a continuation record.
        let mut names = vec![
            crate::query::NamePredicate::ExactName("a.txt".to_string()),
            crate::query::NamePredicate::ExactName("b.txt".to_string()),
        ];
        names.extend((0..4_000).map(|number| {
            crate::query::NamePredicate::ExactName(format!("unused-{number:05}.txt"))
        }));
        let filter = crate::query::Filter { names, ..Default::default() };
        let flat = crate::ReadProjection::Flat {
            filter,
            shape: crate::RowShape::Compact,
            page: crate::PageRequest { limit: 1, max_work: 64 },
        };
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![flat, crate::ReadProjection::lookup(PathBuf::from("b.txt"))],
                ..crate::ReadRequest::default()
            })
            .expect("a refused page does not fail the read");
        match response.results.as_slice() {
            [
                crate::ProjectionResult::Refused(
                    crate::ProjectionRefusal::ContinuationRecordLimit { attempted, limit },
                ),
                crate::ProjectionResult::Lookup(crate::Knowledge::Present(_)),
            ] => {
                assert_eq!(*limit, crate::MAX_CONTINUATION_RECORD_BYTES);
                assert!(attempted > limit, "{attempted} > {limit}");
            }
            other => panic!("the page refuses and the lookup answers: {other:?}"),
        }
        assert_eq!(response.work.rows_returned, 1, "the refused page returns no rows");
        assert_eq!(
            opened.state.continuations.lock().expect("table").len(),
            0,
            "a refused page retains nothing"
        );
        opened.close().expect("close");
    }

    #[test]
    fn mixed_read_preserves_projection_order_and_uses_maintained_rollups() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![Op::Upsert {
                path: PathBuf::from("note.txt"),
                kind: EntryKind::File,
                attrs: crate::Attrs { size: 7, ..crate::Attrs::default() },
            }]))
            .expect("seed entry");

        let response = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Diagnostics,
                    crate::ReadProjection::RollUp {
                        path: crate::EntryPath::Native(PathBuf::new()),
                    },
                ],
                ..crate::ReadRequest::default()
            })
            .expect("coherent read");

        assert!(matches!(
            &response.results[0],
            crate::ProjectionResult::Diagnostics(diagnostics)
                if diagnostics.root == opened.state.root && diagnostics.entries == 2
        ));
        assert!(matches!(
            &response.results[1],
            crate::ProjectionResult::RollUp(crate::Knowledge::Present(rollup))
                if rollup.all.files == 1 && rollup.all.bytes == 7
        ));
        assert_eq!(response.work.maintained_index_work, 1);
        opened.close().expect("close");
    }

    #[test]
    fn tree_pages_are_directory_first_and_resume_at_the_same_version() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("z-dir"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("a.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                },
                Op::Upsert {
                    path: PathBuf::from("b.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 2, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed entries");

        let first = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::Limit(1),
                    include_ignored: true,
                    include_ignored_from: false,
                    page: crate::PageRequest { limit: 2, max_work: 4 },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("first page");
        let crate::ProjectionResult::Tree(crate::Knowledge::Present(first_page)) =
            &first.results[0]
        else {
            panic!("tree page");
        };
        assert_eq!(
            first_page.rows.iter().map(|row| row.path.as_path()).collect::<Vec<_>>(),
            vec![Path::new("z-dir"), Path::new("a.txt")]
        );
        let continuation = first_page.next.expect("more rows");

        let second = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(
                    continuation,
                    crate::PageRequest { limit: 2, max_work: 2 },
                )],
                expected: Some(first.version),
            })
            .expect("second page");
        let crate::ProjectionResult::Tree(crate::Knowledge::Present(second_page)) =
            &second.results[0]
        else {
            panic!("continued tree page");
        };
        assert_eq!(
            second_page.rows.iter().map(|row| row.path.as_path()).collect::<Vec<_>>(),
            vec![Path::new("b.txt")]
        );
        assert!(second_page.next.is_none());
        assert_eq!(first.version, second.version);
        opened.close().expect("close");
    }

    #[test]
    fn flat_pages_follow_complete_portable_path_order_without_rescanning() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("c.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("a.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
            ]))
            .expect("seed entries");

        let first = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Flat {
                    filter: crate::query::Filter::default(),
                    shape: crate::RowShape::Compact,
                    page: crate::PageRequest { limit: 2, max_work: 3 },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("first page");
        let crate::ProjectionResult::Flat(first_page) = &first.results[0] else {
            panic!("flat page");
        };
        assert_eq!(
            first_page.rows.iter().map(|row| row.portable_path.as_str()).collect::<Vec<_>>(),
            vec!["a.txt", "b.txt"]
        );
        let continuation = first_page.next.expect("more rows");

        let second = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(
                    continuation,
                    crate::PageRequest { limit: 2, max_work: 2 },
                )],
                expected: Some(first.version),
            })
            .expect("second page");
        let crate::ProjectionResult::Flat(second_page) = &second.results[0] else {
            panic!("continued flat page");
        };
        assert_eq!(
            second_page.rows.iter().map(|row| row.portable_path.as_str()).collect::<Vec<_>>(),
            vec!["c.txt"]
        );
        assert!(second_page.next.is_none());
        assert!(second.work.rows_visited <= 2, "continuation resumed from retained position");
        opened.close().expect("close");
    }

    /// A full page is an answer, whatever the budget left over after filling it.
    ///
    /// The page used to keep scanning past its last row for the next *admitted* entry to
    /// name as its cursor, charging the budget as it went, and a budget that ran out during
    /// that look-ahead returned `Limit` and threw the finished page away. The same request at
    /// the same budget did the same thing forever, so a fixed-budget client could not page
    /// past a run of unselected entries. Swept rather than named, because the defect lived
    /// in a band of budgets rather than at one value.
    #[test]
    fn a_full_flat_page_survives_any_budget_that_filled_it() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let file = |name: &str| Op::Upsert {
            path: PathBuf::from(name),
            kind: EntryKind::File,
            attrs: crate::Attrs::default(),
        };
        let mut ops = vec![file("a0.rs"), file("a1.rs")];
        ops.extend((0..5).map(|i| file(&format!("b{i}.txt"))));
        ops.push(file("c.rs"));
        opened.state.index.apply(&Observation::new(ops)).expect("seed entries");
        let filter = crate::query::Filter {
            include: vec![crate::query::Pattern::parse("*.rs").expect("pattern")],
            ..crate::query::Filter::default()
        };
        let rows = |page: &crate::FlatPage| {
            page.rows.iter().map(|row| row.portable_path.as_str().to_string()).collect::<Vec<_>>()
        };

        for max_work in 1..=12 {
            let first = opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::Flat {
                        filter: filter.clone(),
                        shape: crate::RowShape::Compact,
                        page: crate::PageRequest { limit: 2, max_work },
                    }],
                    ..crate::ReadRequest::default()
                })
                .expect("first page");
            if max_work < 2 {
                // Too small to fill the page: no position to name, so a typed limit.
                assert!(
                    matches!(first.results[0], crate::ProjectionResult::Limit(_)),
                    "max_work {max_work}: {:?}",
                    first.results[0]
                );
                continue;
            }
            let crate::ProjectionResult::Flat(first_page) = &first.results[0] else {
                panic!("max_work {max_work}: a full page was refused: {:?}", first.results[0]);
            };
            assert_eq!(rows(first_page), ["a0.rs", "a1.rs"], "max_work {max_work}");
            assert!(first.work.rows_visited <= max_work, "max_work {max_work}: {:?}", first.work);
            let continuation = first_page.next.expect("the page stopped with rows left");

            let second = opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::continue_from(
                        continuation,
                        crate::PageRequest { limit: 2, max_work: crate::MAX_PAGE_WORK },
                    )],
                    expected: Some(first.version),
                })
                .expect("second page");
            let crate::ProjectionResult::Flat(second_page) = &second.results[0] else {
                panic!("max_work {max_work}: continued flat page: {:?}", second.results[0]);
            };
            assert_eq!(rows(second_page), ["c.rs"], "max_work {max_work}");
            assert!(second_page.next.is_none(), "max_work {max_work}");
        }
        opened.close().expect("close");
    }

    /// The work bound is inclusive: reaching it is not a refusal.
    ///
    /// A projection stays complete until admissible work is actually refused, as
    /// `PageRequest::max_work` documents, so an allowance equal to the work an answer needs
    /// returns that answer whole: no continuation, no limit, no lower bound. One row less
    /// stops it. A provider that stopped at `>=` would report the same budget incomplete.
    ///
    /// The tree compares its allowance in two places, as it reads a row and as it steps to
    /// the next level's first parent. The empty directory `z` is that next level, so the
    /// tree's answer ends by stepping into it, and each comparison is reached at exactly
    /// the allowance.
    #[test]
    fn a_projection_whose_work_meets_its_budget_exactly_is_complete() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let file = |name: &str| Op::Upsert {
            path: PathBuf::from(name),
            kind: EntryKind::File,
            attrs: crate::Attrs::default(),
        };
        let mut ops = vec![file("a0.rs"), file("a1.rs")];
        ops.extend((0..5).map(|i| file(&format!("b{i}.txt"))));
        ops.push(file("c.rs"));
        ops.push(Op::Upsert {
            path: PathBuf::from("z"),
            kind: EntryKind::Dir,
            attrs: crate::Attrs::default(),
        });
        opened.state.index.apply(&Observation::new(ops)).expect("seed entries");
        let filter = crate::query::Filter {
            include: vec![crate::query::Pattern::parse("*.rs").expect("pattern")],
            ..crate::query::Filter::default()
        };
        let page = |max_work| crate::PageRequest { limit: crate::MAX_PAGE_ROWS, max_work };
        let projection = |name: &str, max_work: u64| match name {
            "flat" => crate::ReadProjection::Flat {
                filter: filter.clone(),
                shape: crate::RowShape::Compact,
                page: page(max_work),
            },
            "aggregate" => crate::ReadProjection::Aggregate {
                filter: filter.clone(),
                count_cap: crate::DEFAULT_COUNT_CAP,
                max_work,
            },
            _ => crate::ReadProjection::Tree {
                path: crate::EntryPath::Native(PathBuf::new()),
                depth: crate::query::Bound::All,
                include_ignored: true,
                include_ignored_from: false,
                page: page(max_work),
            },
        };
        let read = |projection| {
            opened
                .read(crate::ReadRequest { projections: vec![projection], ..Default::default() })
                .expect("bounded read")
        };
        // The complete answer, or `None` when the projection stopped short of one.
        let complete = |result: &crate::ProjectionResult| match result {
            crate::ProjectionResult::Flat(page) if page.next.is_none() => Some(format!("{page:?}")),
            crate::ProjectionResult::Aggregate(count @ crate::CountResult::Exact(_)) => {
                Some(format!("{count:?}"))
            }
            crate::ProjectionResult::Tree(crate::Knowledge::Present(page))
                if page.next.is_none() =>
            {
                Some(format!("{page:?}"))
            }
            _ => None,
        };

        for name in ["flat", "aggregate", "tree"] {
            let unbounded = read(projection(name, crate::MAX_PAGE_WORK));
            let answer = complete(&unbounded.results[0]).expect("an unbounded answer");
            let needed = unbounded.work.rows_visited;
            assert!(needed > 1, "{name}: the fixture must cost more than one row");

            let exact = read(projection(name, needed));
            assert_eq!(
                complete(&exact.results[0]).as_ref(),
                Some(&answer),
                "{name}: an allowance of exactly {needed} rows stopped: {:?}",
                exact.results[0]
            );
            assert_eq!(exact.work.rows_visited, needed, "{name}");

            let short = read(projection(name, needed - 1));
            assert_eq!(
                complete(&short.results[0]),
                None,
                "{name}: an allowance of {} rows answered whole",
                needed - 1
            );
        }
        opened.close().expect("close");
    }

    /// Two reads proceed together: a page in progress does not hold the lifecycle lock.
    ///
    /// `read()` used to bind the lifecycle guard and project as its tail expression, so the
    /// guard lived until the page returned. Every read then excluded every other read, and
    /// refresh, worker registration, and the start of close, for up to a full page of work.
    #[test]
    fn a_read_proceeds_while_another_read_is_projecting() {
        let controls = Arc::new(TestControls::default());
        let (_root, opened) = opened(Arc::clone(&controls));
        opened
            .state
            .index
            .apply(&Observation::new(vec![Op::Upsert {
                path: PathBuf::from("a.txt"),
                kind: EntryKind::File,
                attrs: crate::Attrs::default(),
            }]))
            .expect("seed entry");
        controls.gate(TestPoint::DuringTreeProjection).arm();
        let tree_reader = opened.clone();
        let tree = thread::spawn(move || {
            tree_reader.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::Limit(1),
                    include_ignored: true,
                    include_ignored_from: false,
                    page: crate::PageRequest { limit: 16, max_work: 64 },
                }],
                ..crate::ReadRequest::default()
            })
        });
        controls.gate(TestPoint::DuringTreeProjection).wait_reached();

        let (sender, receiver) = std::sync::mpsc::channel();
        let lookup_reader = opened.clone();
        let lookup = thread::spawn(move || {
            let _ = sender.send(lookup_reader.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Lookup {
                    path: crate::EntryPath::Native(PathBuf::from("a.txt")),
                    include_ignored_from: false,
                }],
                ..crate::ReadRequest::default()
            }));
        });
        let concurrent = receiver.recv_timeout(TEST_GATE_TIMEOUT);
        controls.gate(TestPoint::DuringTreeProjection).release();
        let concurrent = concurrent.expect("a second read finished while the first projected");
        assert!(matches!(
            concurrent.expect("lookup").results[0],
            crate::ProjectionResult::Lookup(crate::Knowledge::Present(_))
        ));
        lookup.join().expect("lookup thread");
        tree.join().expect("tree thread").expect("tree page");
        opened.close().expect("close");
    }

    /// A page that finishes after close began cannot leave a continuation in a closed root.
    #[test]
    fn a_read_racing_close_leaves_no_continuation_behind() {
        let controls = Arc::new(TestControls::default());
        let (_root, opened) = opened(Arc::clone(&controls));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
            ]))
            .expect("seed entries");
        controls.gate(TestPoint::DuringTreeProjection).arm();
        let reader = opened.clone();
        let page = thread::spawn(move || {
            reader.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::Limit(1),
                    include_ignored: true,
                    include_ignored_from: false,
                    page: crate::PageRequest { limit: 1, max_work: 64 },
                }],
                ..crate::ReadRequest::default()
            })
        });
        controls.gate(TestPoint::DuringTreeProjection).wait_reached();

        let (sender, receiver) = std::sync::mpsc::channel();
        let closer = opened.clone();
        let close = thread::spawn(move || {
            let _ = sender.send(closer.close());
        });
        let shutdown = receiver.recv_timeout(TEST_GATE_TIMEOUT);
        controls.gate(TestPoint::DuringTreeProjection).release();
        shutdown.expect("close did not wait for a read in progress").expect("close");
        close.join().expect("close thread");

        assert!(matches!(page.join().expect("page thread"), Err(Error::OpenedIndexClosed)));
        assert_eq!(opened.state.continuations.lock().expect("continuations").len(), 0);
    }

    #[test]
    fn flat_continuation_retains_its_normalized_native_query() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a.rs"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("c.rs"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
            ]))
            .expect("seed entries");
        let filter = crate::query::Filter {
            include: vec![crate::query::Pattern::parse("*.rs").expect("pattern")],
            ..crate::query::Filter::default()
        };

        let first = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Flat {
                    filter,
                    shape: crate::RowShape::Compact,
                    page: crate::PageRequest { limit: 1, max_work: 3 },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("first page");
        let crate::ProjectionResult::Flat(first_page) = &first.results[0] else {
            panic!("flat page");
        };
        assert_eq!(first_page.rows[0].portable_path.as_str(), "a.rs");

        let second = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(
                    first_page.next.expect("continuation"),
                    crate::PageRequest { limit: 1, max_work: 2 },
                )],
                expected: Some(first.version),
            })
            .expect("continued page");
        let crate::ProjectionResult::Flat(second_page) = &second.results[0] else {
            panic!("continued flat page");
        };
        assert_eq!(second_page.rows[0].portable_path.as_str(), "c.rs");
        assert!(second_page.next.is_none());
        // The full first page stopped at `b.txt`, the first entry it had not examined, so
        // the resumed page is the one that pays to re-evaluate and skip it under the
        // retained `*.rs` selection before reaching `c.rs`.
        assert_eq!(second.work.rows_visited, 2);
        opened.close().expect("close");
    }

    /// A consumed or evicted token refuses its `Continue` and the rest of the read answers;
    /// a foreign token or a version it no longer holds still fails the read (`fdu-l89e`).
    #[test]
    fn continuations_are_single_use_version_pinned_handle_local_and_bounded() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
            ]))
            .expect("seed entries");
        let page = crate::PageRequest { limit: 1, max_work: 2 };
        let new_token = || {
            let response = opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::Flat {
                        filter: crate::query::Filter::default(),
                        shape: crate::RowShape::Compact,
                        page,
                    }],
                    ..crate::ReadRequest::default()
                })
                .expect("first page");
            let crate::ProjectionResult::Flat(result) = &response.results[0] else {
                panic!("flat page");
            };
            result.next.expect("continuation")
        };

        // A token this root issued and no longer holds costs only its own projection: the
        // lookup beside it still answers.
        let refuses_beside_a_lookup = |continuation| {
            let response = opened
                .read(crate::ReadRequest {
                    projections: vec![
                        crate::ReadProjection::continue_from(continuation, page),
                        crate::ReadProjection::Lookup {
                            path: crate::EntryPath::Native(PathBuf::from("a")),
                            include_ignored_from: false,
                        },
                    ],
                    ..crate::ReadRequest::default()
                })
                .expect("a refused continuation does not fail the read");
            matches!(
                response.results.as_slice(),
                [
                    crate::ProjectionResult::Refused(
                        crate::ProjectionRefusal::ContinuationUnavailable
                    ),
                    crate::ProjectionResult::Lookup(crate::Knowledge::Present(_)),
                ]
            )
        };

        let replay = new_token();
        opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(replay, page)],
                ..crate::ReadRequest::default()
            })
            .expect("first continuation use");
        assert!(refuses_beside_a_lookup(replay), "a consumed token refuses its page");

        let stale = new_token();
        opened
            .state
            .index
            .apply(&Observation::new(vec![Op::Upsert {
                path: PathBuf::from("c"),
                kind: EntryKind::File,
                attrs: crate::Attrs::default(),
            }]))
            .expect("advance version");
        assert!(matches!(
            opened.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(stale, page)],
                ..crate::ReadRequest::default()
            }),
            Err(Error::ContinuationStale { .. })
        ));

        let retryable = new_token();
        // Two rows on a budget of one: the budget runs out before the page fills, so there
        // is no position to name. A one-row page would fill on its first entry and return.
        let limited = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(
                    retryable,
                    crate::PageRequest { limit: 2, max_work: 1 },
                )],
                ..crate::ReadRequest::default()
            })
            .expect("bounded continuation");
        assert!(matches!(limited.results[0], crate::ProjectionResult::Limit(_)));
        assert!(matches!(
            opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::continue_from(
                        retryable,
                        crate::PageRequest { limit: 1, max_work: 2 },
                    )],
                    ..crate::ReadRequest::default()
                })
                .expect("retry continuation")
                .results[0],
            crate::ProjectionResult::Flat(_)
        ));

        let foreign = new_token();
        let (_other_root, other) = self::opened(Arc::new(TestControls::default()));
        assert!(matches!(
            other.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(foreign, page)],
                ..crate::ReadRequest::default()
            }),
            Err(Error::ContinuationUnavailable)
        ));

        let oldest = new_token();
        for _ in 0..crate::MAX_CONTINUATIONS {
            let _ = new_token();
        }
        assert!(refuses_beside_a_lookup(oldest), "an evicted token refuses its page");
        other.close().expect("close other");
        opened.close().expect("close");
    }

    /// Level order, proved against the sequence pre-order would have produced.
    ///
    /// An order is only proved by a fixture whose answer differs between the plausible
    /// readings, and "parent-first" admits both. This tree is three levels deep and wide
    /// at the top, so the two disagree:
    ///
    /// ```text
    /// a/  a/a1/  a/a1/deep.txt  b/  b/b1/  z.txt
    /// ```
    ///
    /// Level order returns `a`, `b`, `z.txt`, then `a/a1`, `b/b1`, then `a/a1/deep.txt` —
    /// every level whole before descending. Pre-order would return `a`, `a/a1`,
    /// `a/a1/deep.txt`, `b`, `b/b1`, `z.txt`, burying `b` behind the whole of `a`'s
    /// subtree. A page bound cutting the pre-order sequence at three rows would hide the
    /// existence of `b` and `z.txt` entirely, which is what level order prevents.
    #[test]
    fn tree_pages_are_breadth_first_across_levels() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("z.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                },
                Op::Upsert {
                    path: PathBuf::from("a/a1"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b/b1"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("a/a1/deep.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 2, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed tree");

        let rows = |depth: crate::query::Bound| -> Vec<String> {
            let response = opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::Tree {
                        path: crate::EntryPath::Native(PathBuf::new()),
                        depth,
                        include_ignored: true,
                        include_ignored_from: false,
                        page: crate::PageRequest {
                            limit: crate::MAX_PAGE_ROWS,
                            max_work: crate::MAX_PAGE_WORK,
                        },
                    }],
                    ..crate::ReadRequest::default()
                })
                .expect("tree read");
            let crate::ProjectionResult::Tree(crate::Knowledge::Present(page)) =
                &response.results[0]
            else {
                panic!("tree page");
            };
            page.rows.iter().map(|row| row.portable_path.as_str().to_owned()).collect()
        };

        // One level is this directory's own children: directories first, then files, each
        // partition in canonical byte order.
        assert_eq!(rows(crate::query::Bound::Limit(1)), vec!["a", "b", "z.txt"]);

        // Two levels adds the next level whole, never a subtree at a time.
        assert_eq!(rows(crate::query::Bound::Limit(2)), vec!["a", "b", "z.txt", "a/a1", "b/b1"]);

        // Unbounded reaches the leaf, still level by level. Pre-order would have placed
        // `a/a1` and `a/a1/deep.txt` before `b`.
        assert_eq!(
            rows(crate::query::Bound::All),
            vec!["a", "b", "z.txt", "a/a1", "b/b1", "a/a1/deep.txt"]
        );

        opened.close().expect("close");
    }

    /// Paging a multi-level tree one row at a time reassembles the same sequence.
    ///
    /// Resumption is where a level-order traversal can go wrong invisibly: the cursor
    /// holds one frame, and crossing a level boundary means re-deriving the position from
    /// the ancestor chain. A page bound that lands exactly on such a boundary is the case
    /// that would duplicate or drop a row, so this walks every boundary in the fixture.
    #[test]
    fn tree_pages_resume_across_level_boundaries() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("z.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                },
                Op::Upsert {
                    path: PathBuf::from("a/a1"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b/b1"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("a/a1/deep.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 2, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed tree");

        let whole = vec!["a", "b", "z.txt", "a/a1", "b/b1", "a/a1/deep.txt"];
        let page = crate::PageRequest { limit: 1, max_work: crate::MAX_PAGE_WORK };

        let mut seen: Vec<String> = Vec::new();
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::All,
                    include_ignored: true,
                    include_ignored_from: false,
                    page,
                }],
                ..crate::ReadRequest::default()
            })
            .expect("first page");
        let crate::ProjectionResult::Tree(crate::Knowledge::Present(first)) = &response.results[0]
        else {
            panic!("tree page");
        };
        seen.extend(first.rows.iter().map(|row| row.portable_path.as_str().to_owned()));
        let mut continuation = first.next;

        while let Some(token) = continuation {
            let response = opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::continue_from(token, page)],
                    ..crate::ReadRequest::default()
                })
                .expect("resumed page");
            let crate::ProjectionResult::Tree(crate::Knowledge::Present(next)) =
                &response.results[0]
            else {
                panic!("tree page");
            };
            seen.extend(next.rows.iter().map(|row| row.portable_path.as_str().to_owned()));
            continuation = next.next;
            assert!(seen.len() <= whole.len(), "paging must terminate, saw {seen:?}");
        }

        assert_eq!(seen, whole, "one row at a time reassembles the single-page order");
        opened.close().expect("close");
    }

    /// A page the work budget stops must hand back a continuation.
    ///
    /// The row limit and the work budget are different stopping conditions, and only the
    /// row limit is reached inside `collect_children`, which knows the exact child it
    /// stopped at. The budget can also run out while *advancing* between parents, where
    /// no row has been reached to point at. Breaking there returns `next: None`, which a
    /// caller cannot tell apart from a traversal that finished — the tree simply comes
    /// back missing every level below the one that fit.
    ///
    /// Sweeping the budget rather than naming one keeps this from testing an arithmetic
    /// coincidence: every budget large enough to make progress must reassemble the whole
    /// tree, whichever of the two conditions happens to stop each page.
    #[test]
    fn a_tree_page_stopped_by_the_work_budget_is_resumable() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("z.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                },
                Op::Upsert {
                    path: PathBuf::from("a/a1"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b/b1"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("a/a1/deep.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 2, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed tree");

        let whole = ["a", "b", "z.txt", "a/a1", "b/b1", "a/a1/deep.txt"];

        // Two is the smallest budget that can still afford a row after the path walk, so
        // it is the smallest at which paging is obliged to make progress at all.
        for max_work in 2..=14_u64 {
            let page = crate::PageRequest { limit: crate::MAX_PAGE_ROWS, max_work };
            let mut seen: Vec<String> = Vec::new();
            let mut continuation = None;
            let mut pages = 0;

            loop {
                let projection = match continuation {
                    None => crate::ReadProjection::Tree {
                        path: crate::EntryPath::Native(PathBuf::new()),
                        depth: crate::query::Bound::All,
                        include_ignored: true,
                        include_ignored_from: false,
                        page,
                    },
                    Some(token) => crate::ReadProjection::continue_from(token, page),
                };
                let response = opened
                    .read(crate::ReadRequest {
                        projections: vec![projection],
                        ..crate::ReadRequest::default()
                    })
                    .expect("tree read");
                let current = match &response.results[0] {
                    crate::ProjectionResult::Tree(crate::Knowledge::Present(page)) => page,
                    // A limit here would mean a budget the tree cannot be read at, and
                    // re-asking cannot help: the search that overran would restart and
                    // overrun again. Every budget that can hold a row must finish.
                    other => panic!("unexpected result at budget {max_work}: {other:?}"),
                };
                seen.extend(current.rows.iter().map(|row| row.portable_path.as_str().to_owned()));
                continuation = current.next;
                pages += 1;
                assert!(
                    pages <= whole.len() * 4 + 16,
                    "budget {max_work} never finished paging, saw {seen:?}"
                );
                if continuation.is_none() {
                    break;
                }
            }

            let mut sorted = seen.clone();
            sorted.sort();
            let mut expected: Vec<String> = whole.iter().map(|row| (*row).to_owned()).collect();
            expected.sort();
            assert_eq!(
                sorted, expected,
                "budget {max_work} finished with next: None while missing rows; saw {seen:?}"
            );
        }

        opened.close().expect("close");
    }

    /// A page must move, even when the path walk has already spent the budget.
    ///
    /// `spent` starts at the cost of walking to the requested directory, and only a walk
    /// strictly longer than the budget is refused outright. At exactly the budget the walk
    /// is allowed, and then the first child pushes `spent` over before any row is emitted:
    /// the page returns no rows and a cursor pointing at that same child, and resuming
    /// reproduces it exactly. The bound stops being "how much work per page" and becomes
    /// "no page ever finishes".
    ///
    /// A budget says where to stop, not whether to start. Every page therefore emits at
    /// least one row or ends the traversal, and this reads a nested directory so the path
    /// walk is expensive enough to collide with the budget at all.
    #[test]
    fn a_page_moves_even_when_the_path_walk_spends_the_budget() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("a/b"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("a/b/x.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                },
                Op::Upsert {
                    path: PathBuf::from("a/b/y.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 2, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed tree");

        // Walking to `a/b` costs three, so three is the budget that is spent on arrival.
        // Sweeping upward from it keeps this a property rather than one arithmetic
        // coincidence: every budget the request is allowed to make must terminate.
        for max_work in 3..=12_u64 {
            let page = crate::PageRequest { limit: crate::MAX_PAGE_ROWS, max_work };
            let mut seen: Vec<String> = Vec::new();
            let mut continuation = None;
            let mut pages = 0;

            loop {
                let projection = match continuation {
                    None => crate::ReadProjection::Tree {
                        path: crate::EntryPath::Native(PathBuf::from("a/b")),
                        depth: crate::query::Bound::All,
                        include_ignored: true,
                        include_ignored_from: false,
                        page,
                    },
                    Some(token) => crate::ReadProjection::continue_from(token, page),
                };
                let response = opened
                    .read(crate::ReadRequest {
                        projections: vec![projection],
                        ..crate::ReadRequest::default()
                    })
                    .expect("tree read");
                let crate::ProjectionResult::Tree(crate::Knowledge::Present(current)) =
                    &response.results[0]
                else {
                    panic!("tree page");
                };
                seen.extend(current.rows.iter().map(|row| row.portable_path.as_str().to_owned()));
                continuation = current.next;
                pages += 1;
                assert!(
                    pages <= 16,
                    "budget {max_work} never terminated; after {pages} pages saw {seen:?}"
                );
                if continuation.is_none() {
                    break;
                }
            }

            assert_eq!(seen, vec!["a/b/x.txt", "a/b/y.txt"], "budget {max_work} lost rows");
        }
        opened.close().expect("close");
    }

    /// A tree page stops only after a row, also when it stops between parents.
    ///
    /// A resumed page starts with no rows and its path walk charged. When its first parents
    /// are empty, stepping from one to the next crosses the allowance before any child is
    /// read, and stopping there returned no rows with a continuation: a page a caller could
    /// take for the end. The cursor still moved, so paging finished, but only the row rule
    /// in `collect_children` held. Twelve empty directories and a file below the last one
    /// put a run of eleven empty parents before the only second-level row: without the
    /// rule at the level step, every budget from 2 to 8 returned such a page, 15 in all.
    #[test]
    fn a_tree_page_with_a_continuation_always_has_a_row() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let mut whole: Vec<String> = (1..=12).map(|index| format!("d{index:02}")).collect();
        let mut ops: Vec<Op> = whole
            .iter()
            .map(|name| Op::Upsert {
                path: PathBuf::from(name),
                kind: EntryKind::Dir,
                attrs: crate::Attrs::default(),
            })
            .collect();
        ops.push(Op::Upsert {
            path: PathBuf::from("d12/last.txt"),
            kind: EntryKind::File,
            attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
        });
        opened.state.index.apply(&Observation::new(ops)).expect("seed tree");
        whole.push("d12/last.txt".to_owned());

        for max_work in 2..=12_u64 {
            let page = crate::PageRequest { limit: crate::MAX_PAGE_ROWS, max_work };
            let mut seen: Vec<String> = Vec::new();
            let mut continuation = None;
            let mut pages = 0;
            loop {
                let projection = match continuation {
                    None => crate::ReadProjection::Tree {
                        path: crate::EntryPath::Native(PathBuf::new()),
                        depth: crate::query::Bound::All,
                        include_ignored: true,
                        include_ignored_from: false,
                        page,
                    },
                    Some(token) => crate::ReadProjection::continue_from(token, page),
                };
                let response = opened
                    .read(crate::ReadRequest {
                        projections: vec![projection],
                        ..crate::ReadRequest::default()
                    })
                    .expect("tree read");
                let crate::ProjectionResult::Tree(crate::Knowledge::Present(current)) =
                    &response.results[0]
                else {
                    panic!("tree page");
                };
                pages += 1;
                assert!(
                    current.next.is_none() || !current.rows.is_empty(),
                    "budget {max_work}: page {pages} stopped with no rows after {seen:?}"
                );
                seen.extend(current.rows.iter().map(|row| row.portable_path.as_str().to_owned()));
                continuation = current.next;
                assert!(pages <= whole.len() + 1, "budget {max_work} never finished paging");
                if continuation.is_none() {
                    break;
                }
            }
            assert_eq!(seen, whole, "budget {max_work} lost or reordered rows");
        }
        opened.close().expect("close");
    }

    /// Descending must not scan the level it is leaving.
    ///
    /// A level of leaf directories is the shape of every tree's last level, and searching
    /// it for a directory child asks every parent in order to conclude there is nothing
    /// below. Noticing the first directory while the level is emitted answers the same
    /// question for free, so the work a page reports has to stay proportional to the rows
    /// it returns rather than to the width of the level under it.
    #[test]
    fn descending_costs_nothing_on_a_level_of_leaves() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let mut ops = Vec::new();
        for index in 0..60 {
            ops.push(Op::Upsert {
                path: PathBuf::from(format!("d{index:03}")),
                kind: EntryKind::Dir,
                attrs: crate::Attrs::default(),
            });
            ops.push(Op::Upsert {
                path: PathBuf::from(format!("d{index:03}/leaf.txt")),
                kind: EntryKind::File,
                attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
            });
        }
        opened.state.index.apply(&Observation::new(ops)).expect("seed wide leaf level");

        let response = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::All,
                    include_ignored: true,
                    include_ignored_from: false,
                    page: crate::PageRequest {
                        limit: crate::MAX_PAGE_ROWS,
                        max_work: crate::MAX_PAGE_WORK,
                    },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("tree read");
        let crate::ProjectionResult::Tree(crate::Knowledge::Present(page)) = &response.results[0]
        else {
            panic!("tree page");
        };
        assert_eq!(page.rows.len(), 120, "60 directories and their 60 files");
        assert!(page.next.is_none(), "one page holds the whole tree");
        // Three steps per directory and no more: emit the directory as a row at level
        // one, emit its file as a row at level two, and step past it to its sibling. The
        // slack covers the path walk and the two advances that end each level.
        //
        // Searching for the descent instead of remembering it adds a fourth step per
        // directory, because it asks every one of them for a directory child before
        // concluding there is no level below. That is what this bound rejects: measured,
        // it is 180 steps with the memo and 241 without, for the same 121 rows.
        let width = 60;
        assert!(
            response.work.rows_visited <= 3 * width + 10,
            "descent scanned the level it was leaving: {} steps for {} rows",
            response.work.rows_visited,
            response.work.rows_returned
        );
        opened.close().expect("close");
    }

    /// Every row path of one unbounded tree page from the root.
    fn tree_rows(opened: &OpenedIndex, include_ignored: bool) -> Vec<String> {
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::All,
                    include_ignored,
                    include_ignored_from: false,
                    page: crate::PageRequest {
                        limit: crate::MAX_PAGE_ROWS,
                        max_work: crate::MAX_PAGE_WORK,
                    },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("tree read");
        let crate::ProjectionResult::Tree(crate::Knowledge::Present(page)) = &response.results[0]
        else {
            panic!("tree page");
        };
        page.rows.iter().map(|row| row.portable_path.as_str().to_owned()).collect()
    }

    /// A tree read that excludes ignored entries reads each row's ignore bit without the
    /// observation check `Index::is_ignored` makes, on the invariant that an opened root
    /// always observes control state. The invariant is pinned here, in every build profile,
    /// and a read over a tree nothing ignores keeps every row.
    #[test]
    fn an_opened_tree_read_excluding_ignored_entries_relies_on_an_observing_root() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("src"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("src/main.rs"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed tree");

        let image = opened.state.index.snapshot().expect("snapshot");
        assert!(image.observes_controls());
        let excluded = tree_rows(&opened, false);
        assert_eq!(excluded, ["src", "src/main.rs"]);
        assert_eq!(excluded, tree_rows(&opened, true));

        opened.close().expect("close");
    }

    /// Excluding ignored entries prunes the subtree, not merely the row.
    ///
    /// Filtering the row and descending anyway is an equally reasonable reading of an
    /// unstated rule, and it is observably different: it would still return
    /// `vendor/keep.txt` while hiding the directory that explains where it came from.
    #[test]
    fn excluding_ignored_prunes_the_subtree() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("src"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("src/main.rs"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                },
                Op::ControlUpsert {
                    path: PathBuf::from(".gitignore"),
                    source: b"vendor/\n".to_vec(),
                },
                Op::Upsert {
                    path: PathBuf::from("vendor"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("vendor/keep.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 2, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed tree");

        let included = tree_rows(&opened, true);
        assert!(included.iter().any(|row| row == "vendor"));
        assert!(included.iter().any(|row| row == "vendor/keep.txt"));

        let excluded = tree_rows(&opened, false);
        assert!(!excluded.iter().any(|row| row == "vendor"), "the row is gone");
        assert!(
            !excluded.iter().any(|row| row == "vendor/keep.txt"),
            "and so is everything beneath it, which is what pruning means"
        );
        assert!(excluded.iter().any(|row| row == "src/main.rs"), "unignored work is untouched");

        opened.close().expect("close");
    }

    /// The remembered descent must be the first *unpruned* directory, not the first one.
    ///
    /// Noticing the next level's first parent while emitting is only equivalent to
    /// searching for it if both apply the same pruning rule. `first_directory_child`
    /// skips ignored directories, so remembering one before the ignore check makes the
    /// two disagree and hands the traversal a parent the search would never have chosen.
    ///
    /// No row leaks when that happens — every child of a pruned directory is itself
    /// ignored, so the row filter catches them a second time. Which is the point: the
    /// mistake is invisible in the output and visible only in the work, and a fixture
    /// that checked rows alone would pass either way. Pruning means an excluded
    /// directory is never expanded; being saved by a second filter is not pruning.
    ///
    /// So the ignored directory sorts first and is given enough children that expanding
    /// it cannot hide in the noise.
    #[test]
    fn the_remembered_descent_skips_a_pruned_first_child() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::ControlUpsert {
                    path: PathBuf::from(".gitignore"),
                    source: b"aaa_vendor/\n".to_vec(),
                },
                Op::Upsert {
                    path: PathBuf::from("src"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("src/aaa_vendor"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("src/bbb_keep"),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("src/bbb_keep/kept.txt"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 2, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed tree");
        let buried: Vec<Op> = (0..40)
            .map(|index| Op::Upsert {
                path: PathBuf::from(format!("src/aaa_vendor/hidden{index:03}.txt")),
                kind: EntryKind::File,
                attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
            })
            .collect();
        opened.state.index.apply(&Observation::new(buried)).expect("seed the pruned subtree");

        let response = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::All,
                    include_ignored: false,
                    include_ignored_from: false,
                    page: crate::PageRequest {
                        limit: crate::MAX_PAGE_ROWS,
                        max_work: crate::MAX_PAGE_WORK,
                    },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("tree read");
        let crate::ProjectionResult::Tree(crate::Knowledge::Present(page)) = &response.results[0]
        else {
            panic!("tree page");
        };
        let rows: Vec<String> =
            page.rows.iter().map(|row| row.portable_path.as_str().to_owned()).collect();

        assert!(rows.iter().any(|row| row == "src/bbb_keep"), "the kept directory is listed");
        assert!(
            rows.iter().any(|row| row == "src/bbb_keep/kept.txt"),
            "and the descent reached the level below it"
        );
        assert!(
            !rows.iter().any(|row| row == "src/aaa_vendor"),
            "the pruned directory is not a row"
        );
        assert!(
            !rows.iter().any(|row| row.starts_with("src/aaa_vendor/")),
            "and nothing beneath it is listed"
        );

        // The load-bearing assertion. Expanding the pruned directory charges a step for
        // each of its forty children before discarding every one of them, so the work
        // separates a remembered descent that prunes from one that does not, where the
        // rows above cannot.
        assert!(
            response.work.rows_visited < 40,
            "the pruned subtree was expanded: {} steps for {} rows",
            response.work.rows_visited,
            response.work.rows_returned
        );

        opened.close().expect("close");
    }

    /// A name whose bytes are not UTF-8 is escaped and listed, not omitted.
    ///
    /// This fixture used to prove the opposite. While a portable name was optional these
    /// two entries were retained, counted in roll-ups, and absent from every page, and
    /// the page reported an omission count with escaped examples so the loss was at least
    /// visible. It also meant a lookup below such a directory had to answer `unknown`
    /// rather than `absent`, because the name asked for might have been in the invisible
    /// set.
    ///
    /// The encoding is total now, so the same fixture must show the opposite: both rows
    /// appear, ordered pages and roll-ups agree on the population, and absence is
    /// answerable. `x\xff` becomes `x%FF`; the valid prefix survives as text and only the
    /// undecodable byte is escaped.
    #[cfg(unix)]
    #[test]
    fn non_utf8_names_are_escaped_into_pages_rather_than_omitted() {
        use std::os::unix::ffi::OsStringExt;

        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let invalid = PathBuf::from(OsString::from_vec(vec![b'x', 0xff]));
        // A literal `%` beside an escaped byte is the pair that proves injectivity: if
        // `%` were left alone, a file actually named `y%FE` and this one would collide.
        let literal_percent = PathBuf::from("y%FE");
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: invalid.clone(),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 9, ..crate::Attrs::default() },
                },
                Op::Upsert {
                    path: literal_percent.clone(),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed non-utf8 and literal-percent entries");

        let response = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("missing")),
                        include_ignored_from: false,
                    },
                    crate::ReadProjection::Tree {
                        path: crate::EntryPath::Native(PathBuf::new()),
                        depth: crate::query::Bound::Limit(1),
                        include_ignored: true,
                        include_ignored_from: false,
                        page: crate::PageRequest {
                            limit: crate::MAX_PAGE_ROWS,
                            max_work: crate::MAX_PAGE_WORK,
                        },
                    },
                    crate::ReadProjection::Flat {
                        filter: crate::query::Filter::default(),
                        shape: crate::RowShape::Compact,
                        page: crate::PageRequest {
                            limit: crate::MAX_PAGE_ROWS,
                            max_work: crate::MAX_PAGE_WORK,
                        },
                    },
                    crate::ReadProjection::RollUp {
                        path: crate::EntryPath::Native(PathBuf::new()),
                    },
                ],
                ..crate::ReadRequest::default()
            })
            .expect("portable read");

        // Absence is answerable: nothing can be hiding in an unlistable set any more.
        assert!(matches!(
            response.results[0],
            crate::ProjectionResult::Lookup(crate::Knowledge::Absent)
        ));

        let crate::ProjectionResult::Tree(crate::Knowledge::Present(tree)) = &response.results[1]
        else {
            panic!("tree page");
        };
        assert!(tree.complete);
        let names: Vec<_> =
            tree.rows.iter().map(|row| row.portable_path.as_str().to_owned()).collect();
        assert_eq!(names, vec!["x%FF".to_owned(), "y%25FE".to_owned()]);

        let crate::ProjectionResult::Flat(flat) = &response.results[2] else {
            panic!("flat page");
        };
        let flat_names: Vec<_> =
            flat.rows.iter().map(|row| row.portable_path.as_str().to_owned()).collect();
        assert_eq!(flat_names, names, "ordered pages agree on one population");

        // The population the pages return is the population the roll-up counts.
        assert!(matches!(
            &response.results[3],
            crate::ProjectionResult::RollUp(crate::Knowledge::Present(rollup))
                if rollup.all.files == 2
                    && rollup.all.files
                        == u64::try_from(flat.rows.len()).expect("row count fits u64")
        ));

        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Remove { path: invalid },
                Op::Remove { path: literal_percent },
            ]))
            .expect("remove escaped entries");
        let after = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::Limit(1),
                    include_ignored: true,
                    include_ignored_from: false,
                    page: crate::PageRequest {
                        limit: crate::MAX_PAGE_ROWS,
                        max_work: crate::MAX_PAGE_WORK,
                    },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("read after removal");
        let crate::ProjectionResult::Tree(crate::Knowledge::Present(tree)) = &after.results[0]
        else {
            panic!("tree page");
        };
        assert!(tree.rows.is_empty(), "removal is symmetric for escaped names too");
        opened.close().expect("close");
    }

    #[test]
    fn read_bounds_are_validated_before_any_continuation_is_consumed() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
                Op::Upsert {
                    path: PathBuf::from("b"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs::default(),
                },
            ]))
            .expect("seed entries");
        let first = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Flat {
                    filter: crate::query::Filter::default(),
                    shape: crate::RowShape::Compact,
                    page: crate::PageRequest { limit: 1, max_work: 2 },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("first page");
        let crate::ProjectionResult::Flat(page) = &first.results[0] else {
            panic!("flat page");
        };
        let continuation = page.next.expect("continuation");

        assert!(matches!(
            opened.read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::continue_from(
                        continuation,
                        crate::PageRequest { limit: 1, max_work: 2 },
                    ),
                    crate::ReadProjection::Tree {
                        path: crate::EntryPath::Native(PathBuf::new()),
                        depth: crate::query::Bound::Limit(1),
                        include_ignored: true,
                        include_ignored_from: false,
                        page: crate::PageRequest { limit: 0, max_work: 1 },
                    },
                ],
                ..crate::ReadRequest::default()
            }),
            Err(Error::PageRowLimit { attempted: 0, .. })
        ));
        opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::continue_from(
                    continuation,
                    crate::PageRequest { limit: 1, max_work: 2 },
                )],
                ..crate::ReadRequest::default()
            })
            .expect("validation preserved continuation");

        assert!(matches!(
            opened.read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Diagnostics;
                    crate::MAX_READ_PROJECTIONS + 1
                ],
                ..crate::ReadRequest::default()
            }),
            Err(Error::ReadProjectionLimit { .. })
        ));
        assert!(matches!(
            opened.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Aggregate {
                    filter: crate::query::Filter::default(),
                    count_cap: 0,
                    max_work: 1,
                }],
                ..crate::ReadRequest::default()
            }),
            Err(Error::CountCapLimit { attempted: 0, .. })
        ));
        // Zero levels is its own rejection, not a row-bound one. It once reported
        // `PageRowLimit { attempted: 0 }`, which named a bound the caller had not set and
        // sent them to inspect `page.limit` instead of `depth`.
        assert!(matches!(
            opened.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::new()),
                    depth: crate::query::Bound::Limit(0),
                    include_ignored: true,
                    include_ignored_from: false,
                    page: crate::PageRequest { limit: 1, max_work: 1 },
                }],
                ..crate::ReadRequest::default()
            }),
            Err(Error::TreeDepthZero)
        ));
        let bounded_path = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Tree {
                    path: crate::EntryPath::Native(PathBuf::from("missing/deep")),
                    depth: crate::query::Bound::Limit(1),
                    include_ignored: true,
                    include_ignored_from: false,
                    page: crate::PageRequest { limit: 1, max_work: 1 },
                }],
                ..crate::ReadRequest::default()
            })
            .expect("bounded path traversal");
        assert!(matches!(
            bounded_path.results[0],
            crate::ProjectionResult::Limit(crate::QueryLimit {
                projection: crate::LimitedProjection::Tree,
                rows_visited: 1,
                ..
            })
        ));
        assert!(matches!(
            opened.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![crate::query::ViewSpec::Summary; crate::MAX_REPORT_VIEWS + 1],
                        ..crate::query::Query::default()
                    },
                    now: std::time::UNIX_EPOCH,
                    max_work: crate::MAX_PAGE_WORK,
                })],
                ..crate::ReadRequest::default()
            }),
            Err(Error::ReportViewLimit { .. })
        ));
        opened.close().expect("close");
    }

    /// An opened root is a serving route: a report projection that names `volumes`
    /// observes the filesystem its root is on before it reads (review D4 on #209).
    #[test]
    fn an_opened_report_naming_volumes_observes_capacity() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        apply_and_notify(
            &opened,
            &Observation::new(vec![Op::Upsert {
                path: PathBuf::from("a.bin"),
                kind: EntryKind::File,
                attrs: crate::Attrs { size: 300, allocated: 512, ..crate::Attrs::default() },
            }]),
        );
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![crate::query::ViewSpec::Volumes],
                        ..crate::query::Query::default()
                    },
                    now: std::time::SystemTime::now(),
                    max_work: crate::MAX_PAGE_WORK,
                })],
                ..crate::ReadRequest::default()
            })
            .expect("read");
        let crate::ProjectionResult::Report(report) = &response.results[0] else {
            panic!("expected a report, got {:?}", response.results[0]);
        };
        let crate::query::Section::Volumes(volumes) = &report.sections[0] else {
            panic!("expected volumes")
        };
        assert!(volumes.observed_at_ns.is_some(), "capacity was observed");
        assert_eq!(volumes.rows.len(), 1);
        let row = &volumes.rows[0];
        assert!(row.capacity.as_ref().is_some_and(|capacity| capacity.capacity_bytes > 0));
        assert_eq!(row.counted.files, 1);
        opened.close().expect("close");
    }

    /// A filtered `volumes` report refused after its walk counts the capacity pass made
    /// before its read beside the walk, as the report that answers is charged it (review C1
    /// on #224): neither the refusal nor the answer understates what was read.
    #[test]
    fn a_volumes_report_refused_after_its_walk_counts_the_capacity_pass() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        apply_and_notify(
            &opened,
            &Observation::new(
                (0..64_u64)
                    .map(|n| Op::Upsert {
                        path: PathBuf::from(format!("f-{n:02}.bin")),
                        kind: EntryKind::File,
                        attrs: crate::Attrs {
                            size: n + 1,
                            allocated: 512,
                            ..crate::Attrs::default()
                        },
                    })
                    .collect(),
            ),
        );
        let one_filesystem =
            opened.state.index.read_with(|index| index.scope().one_filesystem).expect("guard");
        assert!(!one_filesystem, "the default scope crosses filesystems, so a capacity pass runs");
        let read_at = |max_work: u64| {
            opened
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                        query: crate::query::Query {
                            views: vec![
                                crate::query::ViewSpec::Volumes,
                                crate::query::ViewSpec::Files,
                            ],
                            selection: crate::query::Selection {
                                filter: crate::query::Filter {
                                    kinds: vec![EntryKind::File],
                                    ..crate::query::Filter::default()
                                },
                                ..crate::query::Selection::default()
                            },
                            ..crate::query::Query::default()
                        },
                        now: std::time::SystemTime::now(),
                        max_work,
                    })],
                    ..crate::ReadRequest::default()
                })
                .expect("read")
        };
        // The walk (64) and the capacity pass (64) fit 200; the views' shaping does not.
        let refused = read_at(200);
        match &refused.results[0] {
            crate::ProjectionResult::Limit(limit) => assert_eq!(limit.rows_visited, 128),
            other => panic!("expected a refusal after the walk, got {other:?}"),
        }
        assert_eq!(refused.work.rows_visited, 128);
        let answered = read_at(256);
        assert!(matches!(answered.results[0], crate::ProjectionResult::Report(_)));
        assert_eq!(answered.work.rows_visited, 256);
        opened.close().expect("close");
    }

    /// A report that names `volumes` observes capacity holding no index guard, so a
    /// filesystem slow to answer delays that report alone, never a refresh or the readers
    /// queued behind one (review F2 on #209).
    #[test]
    fn a_refresh_returns_while_a_report_observes_capacity() {
        let controls = Arc::new(TestControls::default());
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("a.bin"), b"bytes").expect("fixture");
        let opened =
            OpenedIndex::open_for_test(root.path(), OpenOptions::default(), Arc::clone(&controls))
                .expect("open live root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);
        controls.gate(TestPoint::DuringCapacityObservation).arm();
        let reader = opened.clone();
        let report = thread::spawn(move || {
            reader.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![crate::query::ViewSpec::Volumes],
                        ..crate::query::Query::default()
                    },
                    now: std::time::SystemTime::now(),
                    max_work: crate::MAX_PAGE_WORK,
                })],
                ..crate::ReadRequest::default()
            })
        });
        controls.gate(TestPoint::DuringCapacityObservation).wait_reached();

        std::fs::write(root.path().join("new.txt"), b"new").expect("new file");
        let (sender, receiver) = std::sync::mpsc::channel();
        let writer = opened.clone();
        let refresh = thread::spawn(move || {
            let _ =
                sender.send(writer.refresh(&[crate::EntryPath::Native(PathBuf::from("new.txt"))]));
        });
        let refreshed = receiver.recv_timeout(TEST_GATE_TIMEOUT);
        controls.gate(TestPoint::DuringCapacityObservation).release();
        let refreshed = refreshed.expect("a refresh finished while capacity was observed");
        assert_eq!(refreshed.expect("refresh").accepted, [PathBuf::from("new.txt")]);
        refresh.join().expect("refresh thread");

        let response = report.join().expect("report thread").expect("read");
        let crate::ProjectionResult::Report(report) = &response.results[0] else {
            panic!("expected a report, got {:?}", response.results[0]);
        };
        let crate::query::Section::Volumes(volumes) = &report.sections[0] else {
            panic!("expected volumes")
        };
        assert!(volumes.rows[0].capacity.is_some(), "the observation reached the read");
        // Under pinned reads (fdu-p7q1, fdu-5ao5), capacity observation and the report walk
        // both run off-lock against the same pinned version captured before the concurrent
        // refresh landed, so the pinned read sees 1 file while a subsequent read sees 2.
        assert_eq!(
            volumes.rows[0].counted.files, 1,
            "the pinned read stayed coherent at its pinned version"
        );
        let after = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![crate::query::ViewSpec::Volumes],
                        ..crate::query::Query::default()
                    },
                    now: std::time::SystemTime::now(),
                    max_work: crate::MAX_PAGE_WORK,
                })],
                ..crate::ReadRequest::default()
            })
            .expect("follow-up read");
        let crate::ProjectionResult::Report(after_report) = &after.results[0] else {
            panic!("expected a report");
        };
        let crate::query::Section::Volumes(after_volumes) = &after_report.sections[0] else {
            panic!("expected volumes")
        };
        assert_eq!(after_volumes.rows[0].counted.files, 2, "next read sees the refreshed file");
        opened.close().expect("close");
    }

    #[test]
    fn a_coherent_read_cannot_straddle_a_commit() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let writer_stop = Arc::clone(&stop);
        let writer_index = opened.state.index.clone();
        let writer = std::thread::spawn(move || {
            for round in 0..400_u64 {
                if writer_stop.load(Ordering::Relaxed) {
                    break;
                }
                writer_index
                    .apply(&Observation::new(vec![Op::Upsert {
                        path: PathBuf::from(format!("file-{round}")),
                        kind: EntryKind::File,
                        attrs: crate::Attrs { size: 1, ..crate::Attrs::default() },
                    }]))
                    .expect("writer commit");
            }
        });

        for _ in 0..500 {
            let response = opened
                .read(crate::ReadRequest {
                    projections: vec![
                        crate::ReadProjection::Tree {
                            path: crate::EntryPath::Native(PathBuf::new()),
                            depth: crate::query::Bound::Limit(1),
                            include_ignored: true,
                            include_ignored_from: false,
                            page: crate::PageRequest {
                                limit: crate::MAX_PAGE_ROWS,
                                max_work: crate::MAX_PAGE_WORK,
                            },
                        },
                        crate::ReadProjection::RollUp {
                            path: crate::EntryPath::Native(PathBuf::new()),
                        },
                    ],
                    ..crate::ReadRequest::default()
                })
                .expect("coherent read");
            let crate::ProjectionResult::Tree(crate::Knowledge::Present(tree)) =
                &response.results[0]
            else {
                panic!("tree page");
            };
            let crate::ProjectionResult::RollUp(crate::Knowledge::Present(rollup)) =
                &response.results[1]
            else {
                panic!("root roll-up");
            };
            assert!(tree.next.is_none());
            assert_eq!(
                tree.rows.iter().filter(|row| row.kind == EntryKind::File).count() as u64,
                rollup.all.files
            );
        }
        stop.store(true, Ordering::Relaxed);
        writer.join().expect("writer");
        opened.close().expect("close");
    }

    #[test]
    fn aggregates_distinguish_maintained_exact_totals_from_capped_counts() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(
                ["a", "b", "c"]
                    .into_iter()
                    .map(|path| Op::Upsert {
                        path: PathBuf::from(path),
                        kind: EntryKind::File,
                        attrs: crate::Attrs::default(),
                    })
                    .collect(),
            ))
            .expect("seed entries");

        let response = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Aggregate {
                        filter: crate::query::Filter::default(),
                        count_cap: 1,
                        max_work: 1,
                    },
                    crate::ReadProjection::Aggregate {
                        filter: crate::query::Filter {
                            kinds: vec![EntryKind::File],
                            ..crate::query::Filter::default()
                        },
                        count_cap: 2,
                        max_work: 3,
                    },
                ],
                ..crate::ReadRequest::default()
            })
            .expect("aggregate read");

        assert!(matches!(
            response.results[0],
            crate::ProjectionResult::Aggregate(crate::CountResult::Exact(3))
        ));
        assert!(matches!(
            response.results[1],
            crate::ProjectionResult::Aggregate(crate::CountResult::AtLeast(2))
        ));
        opened.close().expect("close");
    }

    #[test]
    fn report_projection_matches_the_existing_query_and_fails_closed_at_its_work_bound() {
        let (_root, opened) = opened(Arc::new(TestControls::default()));
        opened
            .state
            .index
            .apply(&Observation::new(vec![
                Op::Upsert {
                    path: PathBuf::from("a"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 3, ..crate::Attrs::default() },
                },
                Op::Upsert {
                    path: PathBuf::from("b"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 5, ..crate::Attrs::default() },
                },
            ]))
            .expect("seed entries");
        let query = crate::query::Query {
            views: vec![crate::query::ViewSpec::Summary],
            ..crate::query::Query::default()
        };

        let response = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: query.clone(),
                    now: std::time::UNIX_EPOCH,
                    max_work: 1,
                })],
                ..crate::ReadRequest::default()
            })
            .expect("maintained report");
        let crate::ProjectionResult::Report(report) = &response.results[0] else {
            panic!("report projection");
        };
        let crate::query::Section::Summary(summary) = &report.sections[0] else {
            panic!("summary section");
        };
        assert_eq!((summary.files, summary.bytes), (2, 8));

        let limited = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        selection: crate::query::Selection {
                            filter: crate::query::Filter {
                                kinds: vec![EntryKind::File],
                                ..crate::query::Filter::default()
                            },
                            ..crate::query::Selection::default()
                        },
                        views: vec![crate::query::ViewSpec::Summary],
                        ..crate::query::Query::default()
                    },
                    now: std::time::UNIX_EPOCH,
                    max_work: 1,
                })],
                ..crate::ReadRequest::default()
            })
            .expect("bounded report");
        assert!(matches!(
            limited.results[0],
            crate::ProjectionResult::Limit(crate::QueryLimit {
                projection: crate::LimitedProjection::Report,
                ..
            })
        ));
        opened.close().expect("close");
    }

    #[test]
    fn first_refusal_stops_expansion_and_commits_the_budget_state_with_prior_facts() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::create_dir(root.path().join("nested")).expect("fixture directory");
        std::fs::write(root.path().join("one"), b"1").expect("fixture");
        std::fs::write(root.path().join("two"), b"2").expect("fixture");
        std::fs::write(root.path().join("nested/deep"), b"deep").expect("deep fixture");
        let opened = open_fixture(
            root.path(),
            OpenOptions {
                batch_size: 64,
                budget: DiscoveryBudget { max_files: Some(1) },
                ..OpenOptions::default()
            },
        )
        .expect("opened root");

        let state = wait_until_settled(&opened);
        assert_eq!(state.phase, crate::LifecyclePhase::Stopped);
        assert_eq!(state.coverage, crate::Coverage::Partial(crate::CoverageReason::Budget));
        assert_eq!(state.progress.files_retained, 1);
        assert_eq!(opened.state.index.total().expect("total").files, 1);
        assert_eq!(opened.state.index.kind(Path::new("nested/deep")).expect("deep lookup"), None);
        assert_eq!(
            opened.state.index.directory_complete(Path::new("")).expect("root completeness"),
            Some(false)
        );
        let partial = opened.state.index.snapshot().expect("partial snapshot image");
        assert!(matches!(
            crate::snapshot::save(&partial, &root.path().join("partial.fdu")),
            Err(Error::Snapshot(_))
        ));
        assert!(matches!(
            opened.prioritize(&[crate::EntryPath::Native(PathBuf::from("nested"))]),
            Err(Error::OpenedIndexStopped)
        ));

        let terminal = opened
            .state
            .index
            .since(crate::Clock::ZERO)
            .expect("journal")
            .commits
            .into_iter()
            .find(|commit| {
                commit.state.iter().any(|transition| {
                    matches!(
                        transition,
                        crate::StateTransition::IndexState {
                            current: crate::IndexState {
                                coverage: crate::Coverage::Partial(crate::CoverageReason::Budget),
                                ..
                            },
                            ..
                        }
                    )
                })
            })
            .expect("budget commit");
        assert!(terminal.changes.iter().any(|change| matches!(
            change,
            crate::EffectiveChange::Inserted { kind: EntryKind::File, .. }
        )));
        opened.close().expect("close");
    }

    #[test]
    fn refresh_receipt_counts_verified_no_op_work_without_a_fact_commit() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("stable.txt"), b"stable").expect("fixture");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);

        let result = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("stable.txt"))])
            .expect("refresh");

        assert_eq!(result.accepted, vec![PathBuf::from("stable.txt")]);
        assert_eq!(result.rejected, Vec::<crate::RejectedRefreshPath>::new());
        assert_eq!(result.work.observations, 1, "the verified observation is still work");
        assert_eq!(result.work.unchanged, 1, "the matching fact is reported as unchanged");
        assert_eq!(result.work.stale, 0);
        opened.close().expect("close");
    }

    /// The commits a refresh published, read back from the journal.
    fn refresh_commits(opened: &OpenedIndex, paths: &[&str]) -> Vec<crate::Commit> {
        let paths: Vec<crate::EntryPath> =
            paths.iter().map(|p| crate::EntryPath::native(*p)).collect();
        let result = opened.refresh(&paths).expect("refresh");
        let poll = opened
            .changes(crate::ChangeRequest::new(result.after, std::time::Duration::ZERO))
            .expect("refresh commits");
        match poll.outcome {
            crate::ChangeOutcome::Changes { commits, .. } => {
                assert_eq!(
                    commits.last().map(|commit| commit.clock),
                    Some(result.version.sequence)
                );
                commits
            }
            crate::ChangeOutcome::Idle => Vec::new(),
            crate::ChangeOutcome::ImpactOnly { .. } => panic!("default poll returns commits"),
            crate::ChangeOutcome::Reset { .. } => panic!("the journal lost the refresh"),
        }
    }

    fn quiet_fixture() -> (tempfile::TempDir, OpenedIndex) {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("stable.txt"), b"stable").expect("fixture");
        std::fs::create_dir_all(root.path().join("d/e")).expect("fixture directories");
        std::fs::write(root.path().join("d/inner.txt"), b"inner").expect("fixture");
        std::fs::write(root.path().join("d/e/deep.txt"), b"deep").expect("fixture");
        std::fs::create_dir(root.path().join("f")).expect("fixture directory");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);
        (root, opened)
    }

    /// A refresh that walks no directory and finds nothing changed moves the version once.
    ///
    /// Every path it names is verified in one step, a file stated or a missing path found
    /// absent, so there is nothing in progress to announce: the freshness bracket, fresh to
    /// reconciling and back, used to cost two state-only commits per path, and each moved
    /// every version-keyed cache downstream. Now one commit records that the set was
    /// verified, and no fact changes.
    #[test]
    fn a_refresh_that_finds_nothing_changed_commits_once() {
        let (_root, opened) = quiet_fixture();
        let commits = refresh_commits(&opened, &["stable.txt", "d/inner.txt", "missing.txt"]);

        assert_eq!(commits.len(), 1, "{commits:#?}");
        let commit = &commits[0];
        assert!(commit.changes.is_empty(), "a fact changed: {:?}", commit.changes);
        assert_eq!(
            commit.state,
            ["d/inner.txt", "missing.txt", "stable.txt"]
                .map(|path| crate::StateTransition::Verified { path: PathBuf::from(path) }),
            "only the verification is recorded, with no freshness bracket"
        );
        assert_eq!(opened.state.index.state().expect("state").freshness, crate::Freshness::Fresh);
        opened.close().expect("close");
    }

    /// A refresh that walks retained directories announces the walk once and closes it
    /// once, whatever it names: the bracket stays, because a walk can commit what it finds
    /// in several steps, but every directory shares one opening and one closing commit.
    #[test]
    fn a_refresh_that_walks_directories_brackets_them_in_one_pair_of_commits() {
        let (_root, opened) = quiet_fixture();
        let commits = refresh_commits(&opened, &["d", "f", "stable.txt"]);

        assert_eq!(commits.len(), 2, "{commits:#?}");
        assert!(commits.iter().all(|commit| commit.changes.is_empty()));
        let freshness = |commit: &crate::Commit| {
            commit
                .state
                .iter()
                .filter_map(|transition| match transition {
                    crate::StateTransition::Freshness { path, current, .. } => {
                        Some((path.clone(), *current))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            freshness(&commits[0]),
            [
                (PathBuf::from("d"), crate::Freshness::Reconciling),
                (PathBuf::from("f"), crate::Freshness::Reconciling)
            ],
            "only the directories are announced"
        );
        assert_eq!(
            freshness(&commits[1]),
            [
                (PathBuf::from("d"), crate::Freshness::Fresh),
                (PathBuf::from("f"), crate::Freshness::Fresh)
            ]
        );
        for path in ["d", "f", "stable.txt"] {
            assert!(
                commits[1]
                    .state
                    .contains(&crate::StateTransition::Verified { path: PathBuf::from(path) }),
                "{path} was not recorded verified: {:?}",
                commits[1].state
            );
        }
        opened.close().expect("close");
    }

    /// A refresh that finds a directory where the root held none, a directory made since or
    /// one that replaced a file, walks it in several commits. Its pass opens unannounced,
    /// since the root holds no directory there to re-verify, and announces itself once the
    /// walk finds one, before its first commit, as every directory walk is announced. So no
    /// reader sees the directory held but unlisted while the index reads fresh: every
    /// commit that changes a fact lands while it reads reconciling, and the closing commit
    /// returns the path and the index to fresh.
    #[test]
    fn a_refresh_that_finds_a_new_directory_announces_its_walk() {
        let new_directory = |root: &Path| {
            for sub in ["s0", "s1", "s2"] {
                std::fs::create_dir_all(root.join("n").join(sub)).expect("new directory");
                std::fs::write(root.join("n").join(sub).join("f.txt"), b"f").expect("file");
            }
            "n"
        };
        let replaced_file = |root: &Path| {
            std::fs::remove_file(root.join("stable.txt")).expect("remove file");
            for sub in ["s0", "s1"] {
                std::fs::create_dir_all(root.join("stable.txt").join(sub)).expect("directory");
                std::fs::write(root.join("stable.txt").join(sub).join("f.txt"), b"f")
                    .expect("file");
            }
            "stable.txt"
        };
        for (case, make) in [
            ("a new directory", &new_directory as &dyn Fn(&Path) -> &'static str),
            ("a file replaced by a directory", &replaced_file),
        ] {
            let (root, opened) = quiet_fixture();
            let path = PathBuf::from(make(root.path()));
            let commits = refresh_commits(&opened, &[path.to_str().expect("utf-8")]);

            let freshness_of = |commit: &crate::Commit| {
                commit.state.iter().find_map(|transition| match transition {
                    crate::StateTransition::Freshness { path: marked, previous, current }
                        if *marked == path =>
                    {
                        Some((*previous, *current))
                    }
                    _ => None,
                })
            };
            let (first, last) = (&commits[0], &commits[commits.len() - 1]);
            assert!(commits.len() >= 3, "{case}: {commits:#?}");
            assert!(first.changes.is_empty(), "{case}: the announcement changed a fact");
            assert_eq!(
                freshness_of(first),
                Some((crate::Freshness::Fresh, crate::Freshness::Reconciling)),
                "{case}: the walk was not announced first: {first:#?}"
            );
            assert_eq!(
                freshness_of(last),
                Some((crate::Freshness::Reconciling, crate::Freshness::Fresh)),
                "{case}: the close did not return the path to fresh: {last:#?}"
            );
            assert!(
                last.state.contains(&crate::StateTransition::Verified { path: path.clone() }),
                "{case}: {last:#?}"
            );
            // The index-level freshness each commit leaves, replayed from its transitions.
            let mut index_freshness = crate::Freshness::Fresh;
            for commit in &commits {
                for transition in &commit.state {
                    if let crate::StateTransition::IndexState { current, .. } = transition {
                        index_freshness = current.freshness;
                    }
                }
                if !commit.changes.is_empty() {
                    assert_eq!(
                        index_freshness,
                        crate::Freshness::Reconciling,
                        "{case}: a fact changed while the index read fresh: {commit:#?}"
                    );
                }
            }
            assert_eq!(index_freshness, crate::Freshness::Fresh, "{case}");
            assert!(
                commits[1..commits.len() - 1].iter().all(|commit| freshness_of(commit).is_none()),
                "{case}: the walk was announced or closed twice"
            );
            assert_eq!(
                opened.state.index.kind(&path.join("s1/f.txt")).expect("lookup"),
                Some(EntryKind::File),
                "{case}"
            );
            opened.close().expect("close");
        }
    }

    /// A pass opened unannounced still retires the marks older than it in its scope: a file
    /// marked stale before a refresh of it reads fresh again in the refresh's one commit.
    #[test]
    fn an_unannounced_refresh_clears_an_older_stale_mark() {
        let (_root, opened) = quiet_fixture();
        opened
            .state
            .index
            .apply(&Observation::new(vec![Op::InvalidateSubtree {
                path: PathBuf::from("stable.txt"),
                reason: crate::InvalidateReason::UnpairedRename,
            }]))
            .expect("mark stale");
        assert_eq!(
            opened.state.index.freshness_at(Path::new("stable.txt")).expect("freshness"),
            crate::Freshness::Stale
        );

        let commits = refresh_commits(&opened, &["stable.txt"]);
        assert_eq!(commits.len(), 1, "{commits:#?}");
        assert!(
            commits[0].state.contains(&crate::StateTransition::Freshness {
                path: PathBuf::from("stable.txt"),
                previous: crate::Freshness::Stale,
                current: crate::Freshness::Fresh,
            }),
            "{commits:#?}"
        );
        assert_eq!(
            opened.state.index.freshness_at(Path::new("stable.txt")).expect("freshness"),
            crate::Freshness::Fresh
        );
        opened.close().expect("close");
    }

    /// A refresh that finds a change still commits it, and a file it changed is verified in
    /// the same refresh: the fact, then the verification, and no bracket around a stat.
    #[test]
    fn a_refresh_that_finds_a_changed_file_commits_the_change_then_its_verification() {
        let (root, opened) = quiet_fixture();
        std::fs::write(root.path().join("stable.txt"), b"changed and longer").expect("change");
        let commits = refresh_commits(&opened, &["stable.txt", "d/inner.txt"]);

        assert_eq!(commits.len(), 2, "{commits:#?}");
        assert!(matches!(
            commits[0].changes.as_slice(),
            [crate::EffectiveChange::Updated { path, .. }] if path == Path::new("stable.txt")
        ));
        assert_eq!(commits[1].changes, Vec::<crate::EffectiveChange>::new());
        assert!(
            commits
                .iter()
                .flat_map(|commit| &commit.state)
                .all(|transition| !matches!(transition, crate::StateTransition::Freshness { .. }))
        );
        let read = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Lookup {
                    path: crate::EntryPath::Native(PathBuf::from("stable.txt")),
                    include_ignored_from: false,
                }],
                ..crate::ReadRequest::default()
            })
            .expect("read");
        let crate::ProjectionResult::Lookup(crate::Knowledge::Present(entry)) = &read.results[0]
        else {
            panic!("lookup: {:?}", read.results[0]);
        };
        assert_eq!(entry.attrs.size, 18);
        opened.close().expect("close");
    }

    #[test]
    fn refresh_can_fill_remaining_file_budget_without_exceeding_it() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("one"), b"1").expect("fixture");
        let opened = open_fixture(
            root.path(),
            OpenOptions {
                budget: DiscoveryBudget { max_files: Some(2) },
                ..OpenOptions::default()
            },
        )
        .expect("opened root");
        assert_eq!(wait_until_settled(&opened).progress.files_retained, 1);
        std::fs::write(root.path().join("two"), b"2").expect("new file");

        let result =
            opened.refresh(&[crate::EntryPath::Native(PathBuf::from("two"))]).expect("refresh");

        assert_eq!(result.accepted, vec![PathBuf::from("two")]);
        assert_eq!(result.rejected, Vec::<crate::RejectedRefreshPath>::new());
        assert_eq!(opened.state.index.total().expect("total").files, 2);
        assert_eq!(result.state.phase, crate::LifecyclePhase::Ready);
        assert_eq!(result.state.progress.files_retained, 2);
        opened.close().expect("close");
    }

    /// Once discovery settles an opened root holds each directory's activity exactly as
    /// the pass computes it, and keeps it so while refreshes add a newer file, stamp the
    /// newest file older, and remove a subtree. A tree over a settled root reads it per row.
    #[test]
    fn an_opened_root_maintains_the_activity_the_pass_computes() {
        let root = tempfile::tempdir().expect("temp root");
        let write = |relative: &str, seconds: u64| {
            let path = root.path().join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("parents");
            std::fs::write(&path, relative.as_bytes()).expect("file");
            std::fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|file| {
                    file.set_modified(
                        std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds),
                    )
                })
                .expect("stamp");
        };
        write("a/b/old.txt", 1_000);
        write("a/new.txt", 2_000);
        write("c/kept.txt", 1_500);
        std::fs::create_dir(root.path().join("empty")).expect("empty directory");
        #[cfg(unix)]
        std::os::unix::fs::symlink("kept.txt", root.path().join("c/link")).expect("symlink");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        let settled = wait_until_settled(&opened);
        assert_eq!(settled.coverage, crate::Coverage::Complete);
        let check = |label: &str| {
            opened
                .state
                .index
                .read_with(|index| crate::query::assert_maintained_activity(index, label))
                .expect("read");
        };
        check("settled");

        write("a/b/fresh.txt", 3_000);
        opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("a/b/fresh.txt"))])
            .expect("refresh a new file");
        check("a newer file");
        write("a/b/fresh.txt", 10);
        opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("a/b/fresh.txt"))])
            .expect("refresh an older stamp");
        check("the newest file stamped older");
        std::fs::remove_dir_all(root.path().join("a/b")).expect("remove subtree");
        opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("a/b"))])
            .expect("refresh a removed subtree");
        check("a subtree removed");
        opened.close().expect("close");
    }

    /// Discovery ends with its arena fitted, not left up to half empty by the doubling that
    /// grew it. 150 files make 151 entries, which doubling leaves in 256 slots.
    #[test]
    fn discovery_ends_with_a_fitted_arena() {
        let root = tempfile::tempdir().expect("temp root");
        for sequence in 0..150 {
            std::fs::write(root.path().join(format!("file-{sequence:03}.txt")), b"x")
                .expect("file");
        }
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).coverage, crate::Coverage::Complete);
        let fitted = opened.state.index.read_with(Index::arena_is_fitted).expect("read");
        assert!(fitted, "discovery fits the arena where its growth ends");
        opened.close().expect("close");
    }

    /// Refreshing a path whose entry was removed, or moved in from outside the tree, also
    /// re-reads its directory's own time, which moved with it and which no listing in
    /// the refresh reads: the opened root then ages that directory as a cold walk of the
    /// same tree does (B1 on #191).
    #[test]
    fn a_refresh_ages_its_directory_as_a_cold_walk_does() {
        use crate::test_support::{stamped_file, wait_past_modification};

        let root = tempfile::tempdir().expect("temp root");
        let outside = tempfile::tempdir().expect("outside the opened root");
        stamped_file(&root.path().join("a/old.txt"), b"old", 1_000_000_000);
        stamped_file(&root.path().join("a/new.txt"), b"new", 1_020_000_000);
        stamped_file(&outside.path().join("report.pdf"), b"pdf", 990_000_000);
        wait_past_modification(&root.path().join("a"));
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).coverage, crate::Coverage::Complete);
        let check = |label: &str| {
            opened
                .state
                .index
                .read_with(|index| {
                    crate::query::assert_same_as_cold_walk(
                        index,
                        root.path(),
                        &crate::ScanConfig::default(),
                        label,
                    );
                })
                .expect("read");
        };

        std::fs::remove_file(root.path().join("a/new.txt")).expect("remove the newest file");
        opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("a/new.txt"))])
            .expect("refresh the removal");
        check("the newest file removed");

        wait_past_modification(&root.path().join("a"));
        std::fs::rename(outside.path().join("report.pdf"), root.path().join("a/report.pdf"))
            .expect("move an old file in");
        opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("a/report.pdf"))])
            .expect("refresh the arrival");
        check("an old file moved in");
        opened.close().expect("close");
    }

    #[test]
    fn refresh_classifies_paths_and_collapses_overlapping_walks() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::create_dir_all(root.path().join("visible/nested")).expect("fixture directories");
        std::fs::write(root.path().join("visible/nested/leaf"), b"leaf").expect("fixture");
        std::fs::create_dir(root.path().join(".hidden")).expect("hidden directory");
        std::fs::write(root.path().join(".hidden/leaf"), b"hidden").expect("hidden fixture");
        let opened = open_fixture(
            root.path(),
            OpenOptions {
                hidden: Some(Arc::new(crate::HiddenPolicy::prune_hidden::<[&str; 0], &str>([]))),
                ..OpenOptions::default()
            },
        )
        .expect("opened root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);

        let result = opened
            .refresh(&[
                crate::EntryPath::Native(PathBuf::from("visible/nested")),
                crate::EntryPath::Native(PathBuf::from("visible")),
                crate::EntryPath::Native(PathBuf::from("visible/nested")),
                crate::EntryPath::Native(PathBuf::from("../escape")),
                crate::EntryPath::Native(PathBuf::from(".hidden/leaf")),
            ])
            .expect("refresh");

        assert_eq!(
            result.accepted,
            vec![PathBuf::from("visible"), PathBuf::from("visible/nested")]
        );
        assert_eq!(
            result.rejected,
            vec![
                crate::RejectedRefreshPath {
                    path: PathBuf::from("../escape"),
                    reason: crate::RefreshRejection::OutsideRoot,
                },
                crate::RejectedRefreshPath {
                    path: PathBuf::from(".hidden/leaf"),
                    reason: crate::RefreshRejection::NotAdmitted,
                },
            ]
        );
        assert_eq!(result.work.directories_read, 2, "the descendant was not walked twice");
        opened.close().expect("close");
    }

    #[test]
    fn refresh_widens_through_a_replaced_ancestor_and_reports_exact_commits() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::create_dir_all(root.path().join("parent/child")).expect("fixture directories");
        std::fs::write(root.path().join("parent/child/leaf"), b"leaf").expect("fixture");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);
        std::fs::remove_dir_all(root.path().join("parent")).expect("remove old subtree");
        std::fs::write(root.path().join("parent"), b"replacement").expect("replacement file");
        let before = current_version(&opened);

        let result = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("parent/child/leaf"))])
            .expect("refresh widened path");
        let poll = opened
            .changes(crate::ChangeRequest::new(before, std::time::Duration::ZERO))
            .expect("refresh commits");

        assert_eq!(result.after, before);
        assert_eq!(result.version, poll.version);
        assert_eq!(result.accepted, vec![PathBuf::from("parent/child/leaf")]);
        assert_eq!(
            opened.state.index.kind(Path::new("parent")).expect("kind"),
            Some(EntryKind::File)
        );
        assert_eq!(
            opened.state.index.kind(Path::new("parent/child/leaf")).expect("removed child"),
            None
        );
        let crate::ChangeOutcome::Changes { commits, impact } = poll.outcome else {
            panic!("refresh must advance the journal");
        };
        assert_ne!(commits, Vec::<crate::Commit>::new());
        assert_eq!(impact, result.impact);
        assert!(commits.iter().all(|commit| {
            commit.clock.0 > result.after.sequence.0 && commit.clock.0 <= result.version.sequence.0
        }));
        opened.close().expect("close");
    }

    #[cfg(unix)]
    #[test]
    fn refresh_rejects_symlink_shadowed_ancestry_without_aborting_other_paths() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().expect("temp root");
        let outside = tempfile::tempdir().expect("outside root");
        std::fs::create_dir_all(root.path().join("shadow/child")).expect("baseline ancestry");
        std::fs::write(root.path().join("good.txt"), b"before").expect("baseline file");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);

        std::fs::remove_dir_all(root.path().join("shadow")).expect("remove ancestry");
        symlink(outside.path(), root.path().join("shadow")).expect("shadow with symlink");
        std::fs::write(root.path().join("good.txt"), b"after and larger").expect("mutate file");

        let result = opened
            .refresh(&[
                crate::EntryPath::Native(PathBuf::from("shadow/child/leaf")),
                crate::EntryPath::Native(PathBuf::from("good.txt")),
            ])
            .expect("one unsafe path is a rejection, not a batch error");

        assert_eq!(result.accepted, vec![PathBuf::from("good.txt")]);
        assert_eq!(result.rejected.len(), 1);
        assert_eq!(result.rejected[0].path, Path::new("shadow/child/leaf"));
        assert_eq!(result.rejected[0].reason, crate::RefreshRejection::UnsafeAncestry);
        assert_eq!(
            opened.state.index.attrs(Path::new("good.txt")).expect("attrs").expect("retained").size,
            16
        );
        opened.close().expect("close");
    }

    #[test]
    fn refresh_refusal_is_atomic_with_the_shared_file_budget() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("one"), b"1").expect("fixture");
        let opened = open_fixture(
            root.path(),
            OpenOptions {
                budget: DiscoveryBudget { max_files: Some(2) },
                ..OpenOptions::default()
            },
        )
        .expect("opened root");
        assert_eq!(wait_until_settled(&opened).progress.files_retained, 1);
        std::fs::write(root.path().join("two"), b"2").expect("new file");
        std::fs::write(root.path().join("three"), b"3").expect("new file");

        let result = opened
            .refresh(&[
                crate::EntryPath::Native(PathBuf::from("two")),
                crate::EntryPath::Native(PathBuf::from("three")),
            ])
            .expect("bounded refresh");

        assert_eq!(result.accepted.len(), 2);
        assert_eq!(result.rejected, Vec::<crate::RejectedRefreshPath>::new());
        assert_eq!(result.work.observations, 2);
        assert_eq!(result.work.resource_refused, 1);
        assert_eq!(opened.state.index.total().expect("total").files, 2);
        assert_eq!(result.state.progress.files_retained, 2);
        assert_eq!(result.state.phase, crate::LifecyclePhase::Stopped);
        assert_eq!(result.state.coverage, crate::Coverage::Partial(crate::CoverageReason::Budget));
        assert_eq!(result.issues.len(), 1);
        assert_eq!(result.issues[0].kind, crate::IssueKind::ResourceBudget);

        std::fs::write(root.path().join("four"), b"4").expect("later file");
        let stopped = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("four"))])
            .expect("stopped refresh receipt");
        assert_eq!(stopped.accepted, Vec::<std::path::PathBuf>::new());
        assert_eq!(
            stopped.rejected,
            vec![crate::RejectedRefreshPath {
                path: PathBuf::from("four"),
                reason: crate::RefreshRejection::ResourceBudget,
            }]
        );
        assert_eq!(stopped.work.entries_visited, 1, "the refusal reports its probe");
        assert_eq!(stopped.work.files_visited, 1);
        assert_eq!(stopped.work.bytes_visited, 1);
        assert_eq!(opened.state.index.total().expect("bounded total").files, 2);
        opened.close().expect("close");
    }

    #[test]
    fn concurrent_discovery_and_refresh_share_one_atomic_file_budget() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("from-discovery"), b"discovery").expect("fixture");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeDiscovery).arm();
        let opened = OpenedIndex::open_for_test(
            root.path(),
            OpenOptions {
                budget: DiscoveryBudget { max_files: Some(1) },
                ..OpenOptions::default()
            },
            Arc::clone(&controls),
        )
        .expect("opened root");
        controls.gate(TestPoint::BeforeDiscovery).wait_reached();
        std::fs::write(root.path().join("from-refresh"), b"refresh").expect("new file");

        let refreshed = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("from-refresh"))])
            .expect("refresh during discovery");
        assert_eq!(refreshed.accepted, vec![PathBuf::from("from-refresh")]);
        assert_eq!(opened.state.index.total().expect("after refresh").files, 1);
        controls.gate(TestPoint::BeforeDiscovery).release();

        let state = wait_until_settled(&opened);
        assert_eq!(opened.state.index.total().expect("bounded total").files, 1);
        assert_eq!(state.progress.files_retained, 1);
        assert_eq!(state.phase, crate::LifecyclePhase::Stopped);
        assert_eq!(state.coverage, crate::Coverage::Partial(crate::CoverageReason::Budget));
        opened.close().expect("close");
    }

    /// A directory another producer removed while it waited in the frontier is stale work.
    ///
    /// Discovery queues `sub` from the root listing. While it waits -- minutes, on a wide
    /// breadth-first walk -- `sub` is deleted, a refresh commits the removal, and `sub` is
    /// recreated. Discovery then lists the new directory and commits it beneath a parent the
    /// index no longer holds. That rejection used to end discovery as `Failed`, so
    /// observation never started and `close()` reported a worker failure. Both commit shapes
    /// are covered: with a batch of one the first flush fails on the child's ancestry, and
    /// with the default batch the final commit fails naming the directory complete.
    #[test]
    fn a_refresh_racing_discovery_leaves_the_queued_directory_as_stale_work() {
        for batch_size in [1, OpenOptions::default().batch_size] {
            let controls = Arc::new(TestControls::default());
            controls.gate(TestPoint::AfterRootDirectory).arm();
            let root = tempfile::tempdir().expect("temp root");
            std::fs::create_dir(root.path().join("sub")).expect("sub");
            std::fs::write(root.path().join("sub/inner.txt"), b"x").expect("fixture");
            let opened = OpenedIndex::open_for_test(
                root.path(),
                OpenOptions { batch_size, ..OpenOptions::default() },
                Arc::clone(&controls),
            )
            .expect("open");
            controls.gate(TestPoint::AfterRootDirectory).wait_reached();
            assert_eq!(
                opened.state.index.kind(Path::new("sub")).expect("lookup"),
                Some(EntryKind::Dir),
                "the root listing queued `sub`"
            );

            std::fs::remove_dir_all(root.path().join("sub")).expect("remove sub");
            let refreshed =
                opened.refresh(&[crate::EntryPath::Native(PathBuf::from("sub"))]).expect("refresh");
            assert_eq!(refreshed.accepted, vec![PathBuf::from("sub")]);
            std::fs::create_dir(root.path().join("sub")).expect("recreate sub");
            std::fs::write(root.path().join("sub/again.txt"), b"y").expect("fixture");
            controls.gate(TestPoint::AfterRootDirectory).release();

            let state = wait_until_settled(&opened);
            assert_eq!(state.phase, crate::LifecyclePhase::Ready, "batch size {batch_size}");
            assert_eq!(state.coverage, crate::Coverage::Complete, "batch size {batch_size}");
            assert_eq!(state.issues.retained, 0, "batch size {batch_size}");
            // The refresh's verified removal stands. The recreated directory belongs to the
            // next producer that verifies the path, not to a frontier entry older than it.
            assert_eq!(opened.state.index.kind(Path::new("sub")).expect("lookup"), None);
            opened.close().unwrap_or_else(|error| panic!("batch size {batch_size}: {error}"));
        }
    }

    /// A directory removed or replaced between its parent's listing and its own is stale
    /// work, not an inaccessible boundary that outlives every later verification.
    #[test]
    fn a_directory_that_vanishes_during_discovery_is_not_inaccessible() {
        for replace_with_file in [false, true] {
            let controls = Arc::new(TestControls::default());
            controls.gate(TestPoint::AfterRootDirectory).arm();
            let root = tempfile::tempdir().expect("temp root");
            std::fs::create_dir(root.path().join("sub")).expect("sub");
            std::fs::write(root.path().join("sub/inner.txt"), b"x").expect("fixture");
            std::fs::write(root.path().join("keep.txt"), b"k").expect("fixture");
            let opened = OpenedIndex::open_for_test(
                root.path(),
                OpenOptions::default(),
                Arc::clone(&controls),
            )
            .expect("open");
            controls.gate(TestPoint::AfterRootDirectory).wait_reached();
            std::fs::remove_dir_all(root.path().join("sub")).expect("remove sub");
            if replace_with_file {
                std::fs::write(root.path().join("sub"), b"now a file").expect("replacement");
            }
            controls.gate(TestPoint::AfterRootDirectory).release();

            let state = wait_until_settled(&opened);
            let case = if replace_with_file { "replaced by a file" } else { "removed" };
            assert_eq!(state.phase, crate::LifecyclePhase::Ready, "{case}");
            assert_eq!(state.coverage, crate::Coverage::Complete, "{case}");
            assert_eq!(state.freshness, crate::Freshness::Fresh, "{case}");
            assert_eq!(state.issues.retained, 0, "{case}");
            opened.close().unwrap_or_else(|error| panic!("{case}: {error}"));
        }
    }

    /// A budget stop is terminal even when it lands in the middle of discovery.
    ///
    /// A refresh trips the shared budget while discovery still has a file-less directory
    /// queued. Nothing that directory holds is refused, so discovery used to run on to
    /// `Finish`, which set the phase `Ready` unconditionally: `prioritize` succeeded again and
    /// an observer could have reached `Watching` with budget-partial coverage.
    #[test]
    fn a_budget_stop_during_discovery_stays_terminal() {
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::AfterRootDirectory).arm();
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("a.txt"), b"a").expect("fixture");
        std::fs::create_dir(root.path().join("emptydir")).expect("fixture");
        let opened = OpenedIndex::open_for_test(
            root.path(),
            OpenOptions {
                budget: DiscoveryBudget { max_files: Some(1) },
                ..OpenOptions::default()
            },
            Arc::clone(&controls),
        )
        .expect("open");
        controls.gate(TestPoint::AfterRootDirectory).wait_reached();
        std::fs::write(root.path().join("b.txt"), b"b").expect("over budget");
        let refreshed =
            opened.refresh(&[crate::EntryPath::Native(PathBuf::from("b.txt"))]).expect("refresh");
        assert_eq!(refreshed.work.resource_refused, 1);
        assert_eq!(refreshed.state.phase, crate::LifecyclePhase::Stopped);
        controls.gate(TestPoint::AfterRootDirectory).release();

        wait_for_worker_exit(&opened, "discovery");
        let state = opened.state.index.state().expect("state");
        assert_eq!(state.phase, crate::LifecyclePhase::Stopped);
        assert_eq!(state.coverage, crate::Coverage::Partial(crate::CoverageReason::Budget));
        assert_eq!(
            opened.state.index.directory_complete(Path::new("emptydir")).expect("lookup"),
            Some(false),
            "a listing that arrives after the stop must not land"
        );
        assert!(matches!(
            opened.prioritize(&[crate::EntryPath::Native(PathBuf::from("emptydir"))]),
            Err(Error::OpenedIndexStopped)
        ));
        opened.close().expect("close");
    }

    /// A `.gitignore` in `a` over the default line limit, listed between `-early/` and
    /// `zzz.txt`, with one entry per batch so the control lands in a batch of its own.
    fn tree_with_a_guarded_control() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("temp root");
        let a = root.path().join("a");
        std::fs::create_dir_all(a.join("-early")).expect("fixture");
        std::fs::write(a.join("-early").join("leaf.txt"), b"l").expect("fixture");
        let mut line = b"*.txt\n".to_vec();
        line.extend(std::iter::repeat_n(b'x', crate::control::DEFAULT_CONTROL_LINE_LIMIT + 1));
        std::fs::write(a.join(crate::control::CONTROL_FILE_NAME), &line).expect("control");
        std::fs::write(a.join("zzz.txt"), b"z").expect("fixture");
        std::fs::create_dir(root.path().join("b")).expect("fixture");
        std::fs::write(root.path().join("b/kept.txt"), b"k").expect("fixture");
        root
    }

    fn diagnostics(opened: &OpenedIndex) -> crate::ReadDiagnostics {
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Diagnostics],
                ..crate::ReadRequest::default()
            })
            .expect("read");
        let [crate::ProjectionResult::Diagnostics(diagnostics)] = response.results.as_slice()
        else {
            panic!("one diagnostics result: {:?}", response.results);
        };
        diagnostics.clone()
    }

    /// A control over a limit is refused, and the listing that carried it commits.
    ///
    /// The directory's other entries land and it completes, so structural coverage stays
    /// complete and no issue is retained; the refusal is a control-coverage fact naming the
    /// file (fdu-1onj). The listing used to be refused with its control: the directory
    /// stayed incomplete, the rest of its entries were dropped, and coverage said
    /// `Inaccessible` about a file that was perfectly readable.
    #[test]
    fn a_control_over_a_bound_is_refused_while_its_listing_commits() {
        let controls = Arc::new(TestControls::default());
        controls.use_deterministic_discovery_order();
        let root = tree_with_a_guarded_control();
        let opened = OpenedIndex::open_for_test(
            root.path(),
            OpenOptions { batch_size: 1, ..OpenOptions::default() },
            Arc::clone(&controls),
        )
        .expect("open");
        let state = wait_until_settled(&opened);
        assert_eq!(state.phase, crate::LifecyclePhase::Ready);
        assert_eq!(state.coverage, crate::Coverage::Complete);
        assert_eq!(state.issues, crate::IssueSummary::default());

        let index = &opened.state.index;
        assert_eq!(index.directory_complete(Path::new("a")).expect("lookup"), Some(true));
        assert_eq!(index.directory_complete(Path::new("a/-early")).expect("lookup"), Some(true));
        assert_eq!(index.kind(Path::new("a/zzz.txt")).expect("lookup"), Some(EntryKind::File));
        assert_eq!(index.kind(Path::new("b/kept.txt")).expect("lookup"), Some(EntryKind::File));
        assert_eq!(
            index
                .snapshot()
                .expect("snapshot")
                .is_ignored(Path::new("a/zzz.txt"))
                .expect("observed"),
            None,
            "the refused file could have governed this entry"
        );
        assert_eq!(
            diagnostics(&opened).controls,
            crate::control::ControlObservation {
                limits: crate::control::ControlLimits::default(),
                applied: 0,
                rules: 0,
                refused: 1,
                refusals: vec![crate::control::RefusedControl {
                    root: 0,
                    path: PathBuf::from("a/.gitignore"),
                    reason: crate::control::ControlRefusalReason::LineLimit,
                }],
            }
        );
        opened.close().expect("close");
    }

    /// An opened root with no line limit applies the file the default limit refuses, and
    /// its scope says which limits it ran under.
    #[test]
    fn an_opened_root_without_a_line_limit_applies_what_the_default_limit_refuses() {
        let root = tree_with_a_guarded_control();
        let limits = crate::control::ControlLimits {
            line_limit: None,
            ..crate::control::ControlLimits::default()
        };
        let options = OpenOptions { control_limits: limits, ..OpenOptions::default() };
        let opened = open_fixture(root.path(), options).expect("open");
        wait_until_settled(&opened);

        let diagnostics = diagnostics(&opened);
        assert_eq!((diagnostics.controls.limits, diagnostics.controls.applied), (limits, 1));
        assert_eq!(diagnostics.controls.refused, 0);
        assert_eq!(
            diagnostics.scope,
            ScanConfig { control_limits: limits, ..ScanConfig::default() }.scope()
        );
        let snapshot = opened.state.index.snapshot().expect("snapshot");
        assert_eq!(snapshot.is_ignored(Path::new("a/zzz.txt")).expect("observed"), Some(true));
        opened.close().expect("close");
    }

    /// Deliver `hints` to a scripted observer, then block until the observer has finished
    /// the pass that applied a marker event sent after them, so every earlier event has
    /// been applied and reconciled.
    ///
    /// The marker is visible as soon as its batch commits, but the same pass then
    /// reconciles what the batch invalidated, which is what retires a relisted directory's
    /// gap, and retains any cause it could not read. Reading at the marker raced that
    /// (fdu-qifr). The observer returns to its poll only once the pass is over, so the
    /// helper waits for it there.
    #[cfg(feature = "watch")]
    fn observe_then_settle(
        opened: &OpenedIndex,
        controls: &TestControls,
        root: &Path,
        hints: &str,
    ) {
        static MARKERS: AtomicUsize = AtomicUsize::new(0);
        let marker = format!("settled-{}.txt", MARKERS.fetch_add(1, Ordering::Relaxed));
        std::fs::write(root.join(&marker), b"marker").expect("marker");
        controls.send_observation_hints(&format!("{hints}create\t{marker}\n"));
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while opened.state.index.kind(Path::new(&marker)).expect("lookup") != Some(EntryKind::File)
        {
            assert!(std::time::Instant::now() < deadline, "{marker} was not applied");
            std::thread::yield_now();
        }
        // Armed after the marker's commit, so the poll it stops at follows that pass.
        let poll = controls.gate(TestPoint::BeforeObservationPoll);
        poll.arm();
        poll.wait_reached();
        poll.release();
    }

    /// A watched root over a control bound reaches `Watching`, and later events and
    /// refreshes over the refused directory degrade instead of failing the observer.
    ///
    /// The observation handoff's full reconciliation reads the same refused control, and
    /// used to fail with the error discovery had already walked past, ending the root
    /// `Failed` after an extra full walk. In steady state, the first event touching the
    /// control-bearing directory failed it the same way.
    #[cfg(feature = "watch")]
    #[test]
    fn a_watched_root_over_a_control_bound_keeps_watching_through_events() {
        let root = tree_with_a_guarded_control();
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open");
        let state = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(state.coverage, crate::Coverage::Complete);
        assert_eq!(diagnostics(&opened).controls.refused, 1);

        // An edit that keeps the file over the guard, and a sibling created beside it.
        let control = root.path().join("a/.gitignore");
        let mut grown = std::fs::read(&control).expect("control");
        grown.extend_from_slice(b"\n*.md\n");
        std::fs::write(&control, grown).expect("grown control");
        std::fs::write(root.path().join("a/new.txt"), b"new").expect("fixture");
        let hints = "modify\ta/.gitignore\ncreate\ta/new.txt\n";
        observe_then_settle(&opened, &controls, root.path(), hints);
        let watching = crate::LifecyclePhase::Watching;
        assert_eq!(opened.state.index.state().expect("state").phase, watching);
        assert_eq!(
            opened.state.index.kind(Path::new("a/new.txt")).expect("lookup"),
            Some(EntryKind::File)
        );
        assert_eq!(diagnostics(&opened).controls.refused, 1);

        // A refresh over the refused directory commits too.
        let refreshed = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("a"))])
            .expect("refresh over the refusal");
        assert_eq!(refreshed.state.phase, watching);

        // Rules that fit lift the refusal and apply.
        std::fs::write(&control, b"*.txt\n").expect("fitting control");
        observe_then_settle(&opened, &controls, root.path(), "modify\ta/.gitignore\n");
        let coverage = diagnostics(&opened).controls;
        assert_eq!((coverage.applied, coverage.refused), (1, 0));
        let snapshot = opened.state.index.snapshot().expect("snapshot");
        assert_eq!(snapshot.is_ignored(Path::new("a/new.txt")).expect("observed"), Some(true));
        assert_eq!(opened.state.index.state().expect("state").phase, watching);
        opened.close().expect("close");
    }

    /// A directory created after discovery is complete once a refresh has listed it.
    #[test]
    fn a_directory_created_after_discovery_is_complete_once_refreshed() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("before.txt"), b"b").expect("fixture");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("open");
        let settled = wait_until_settled(&opened);
        assert_eq!(settled.coverage, crate::Coverage::Complete);

        std::fs::create_dir_all(root.path().join("later/deeper")).expect("fixture");
        std::fs::write(root.path().join("later/deeper/inner.txt"), b"i").expect("fixture");
        let receipt =
            opened.refresh(&[crate::EntryPath::Native(PathBuf::from("later"))]).expect("refresh");
        assert!(receipt.issues.is_empty(), "{:?}", receipt.issues);

        let index = &opened.state.index;
        assert_eq!(index.directory_complete(Path::new("later")).expect("lookup"), Some(true));
        assert_eq!(
            index.directory_complete(Path::new("later/deeper")).expect("lookup"),
            Some(true)
        );
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("later/missing")),
                        include_ignored_from: false,
                    },
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("later/deeper/missing")),
                        include_ignored_from: false,
                    },
                ],
                ..crate::ReadRequest::default()
            })
            .expect("read");
        assert_eq!(response.state.coverage, crate::Coverage::Complete);
        for result in &response.results {
            assert!(
                matches!(result, crate::ProjectionResult::Lookup(crate::Knowledge::Absent)),
                "{result:?}"
            );
        }
        let completed: Vec<_> = index
            .since(receipt.after.sequence)
            .expect("journal")
            .commits
            .iter()
            .flat_map(|commit| commit.state.iter())
            .filter_map(|transition| match transition {
                crate::StateTransition::DirectoryComplete { path } => Some(path.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(completed, [PathBuf::from("later"), PathBuf::from("later/deeper")]);
        assert_eq!(
            receipt.state.progress.directories_complete,
            settled.progress.directories_complete + 2
        );
        opened.close().expect("close");
    }

    #[test]
    fn refresh_rejects_an_unbounded_input_before_filesystem_work() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("same"), b"same").expect("fixture");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);
        let paths = vec![crate::EntryPath::native("same"); MAX_REFRESH_PATHS + 2];

        assert!(matches!(
            opened.refresh(&paths),
            Err(Error::RefreshPathLimit {
                attempted,
                limit: MAX_REFRESH_PATHS,
            }) if attempted == MAX_REFRESH_PATHS + 2
        ));
        opened.close().expect("close");
    }

    #[test]
    fn refresh_rejects_stale_preparation_and_counts_the_lost_race() {
        let controls = Arc::new(TestControls::default());
        let (root, opened) = opened(Arc::clone(&controls));
        std::fs::write(root.path().join("race"), b"filesystem").expect("fixture");
        controls.gate(TestPoint::AfterRefreshVerification).arm();
        let refresher = opened.clone();
        let refresh = thread::spawn(move || {
            refresher.refresh(&[crate::EntryPath::Native(PathBuf::from("race"))])
        });
        controls.gate(TestPoint::AfterRefreshVerification).wait_reached();
        let concurrent = Observation::new(vec![
            Op::Upsert {
                path: PathBuf::from("race"),
                kind: EntryKind::File,
                attrs: crate::Attrs { size: 99, ..crate::Attrs::default() },
            },
            Op::Upsert {
                path: PathBuf::from("other"),
                kind: EntryKind::File,
                attrs: crate::Attrs { size: 5, ..crate::Attrs::default() },
            },
        ]);
        apply_and_notify(&opened, &concurrent);
        controls.gate(TestPoint::AfterRefreshVerification).release();

        let result = refresh.join().expect("refresh thread").expect("refresh receipt");
        assert_eq!(result.work.observations, 1);
        assert_eq!(result.work.stale, 1);
        assert!(
            result
                .impact
                .changed_paths
                .contains(&crate::PortablePath::parse("other").expect("portable")),
            "advancing to the receipt version must cover a concurrent producer"
        );
        assert_eq!(
            opened.state.index.attrs(Path::new("race")).expect("attrs").expect("retained").size,
            99
        );
        opened.close().expect("close");
    }

    #[test]
    fn refresh_receipt_names_a_pass_retired_by_newer_verification() {
        let controls = Arc::new(TestControls::default());
        let (root, opened) = opened(Arc::clone(&controls));
        std::fs::write(root.path().join("stable.txt"), b"stable").expect("fixture");
        controls.gate(TestPoint::AfterRefreshVerification).arm();
        let refresher = opened.clone();
        let refresh = thread::spawn(move || {
            refresher.refresh(&[crate::EntryPath::Native(PathBuf::from(""))])
        });
        controls.gate(TestPoint::AfterRefreshVerification).wait_reached();
        // The held root pass keeps bounded evidence about newer passes: one entry per
        // entry present when it began. One more distinct newer scope than that retires
        // it, so its scope closes partial with no error of its own to report.
        let budget = opened.state.index.len().expect("entry count");
        for number in 0..=budget {
            let path = PathBuf::from(format!("missing-{number}"));
            let (epoch, _) = opened.state.index.begin_reconcile(&path).expect("begin newer");
            opened
                .state
                .index
                .finish_reconcile(
                    &path,
                    epoch,
                    true,
                    &[],
                    &[],
                    crate::index::ReconcileErrors {
                        errors: &[],
                        terminal: None,
                        disproves_old: true,
                    },
                )
                .expect("finish newer");
        }
        controls.gate(TestPoint::AfterRefreshVerification).release();

        let result = refresh.join().expect("refresh thread").expect("refresh receipt");

        assert_eq!(
            result.state.coverage,
            crate::Coverage::Partial(crate::CoverageReason::Inaccessible),
            "the retired pass publishes its scope partial"
        );
        assert!(
            result.issues.iter().any(|issue| issue.message.contains("retry")),
            "the receipt must name the retry the retired pass earned: {:?}",
            result.issues
        );
        opened.close().expect("close");
    }

    /// One refresh over two subtrees, one of them unreadable: the readable subtree is
    /// verified on its own walk. One completion flag for the whole set marked it partial
    /// because its sibling could not be read.
    #[cfg(unix)]
    #[test]
    fn multi_path_refresh_closes_each_subtree_on_its_own_walk() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }

        let root = tempfile::tempdir().expect("temp root");
        std::fs::create_dir(root.path().join("readable")).expect("readable directory");
        std::fs::write(root.path().join("readable/file"), b"ok").expect("readable fixture");
        let blocked = root.path().join("blocked");
        std::fs::create_dir(&blocked).expect("blocked directory");
        std::fs::write(blocked.join("secret"), b"secret").expect("blocked fixture");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("open");
        let settled = wait_until_settled(&opened);
        assert_eq!(settled.phase, crate::LifecyclePhase::Ready);
        std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000))
            .expect("make directory unreadable");

        let receipt = opened
            .refresh(&[
                crate::EntryPath::Native(PathBuf::from("readable")),
                crate::EntryPath::Native(PathBuf::from("blocked")),
            ])
            .expect("refresh");
        std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o700))
            .expect("restore directory permissions");

        assert_eq!(receipt.issues.len(), 1, "{:?}", receipt.issues);
        let index = &opened.state.index;
        assert_eq!(
            index.freshness_at(Path::new("readable")).expect("freshness"),
            crate::Freshness::Fresh
        );
        assert_eq!(
            index.freshness_at(Path::new("blocked")).expect("freshness"),
            crate::Freshness::Partial
        );
        let since = index.since(receipt.after.sequence).expect("journal");
        assert!(
            since.commits.iter().flat_map(|commit| commit.state.iter()).any(|transition| {
                matches!(
                    transition,
                    crate::StateTransition::Verified { path } if path == Path::new("readable")
                )
            }),
            "the readable subtree was not verified"
        );
        opened.close().expect("close");
    }

    /// Discovery records a child gone by its stat as it records one the listing never
    /// returned: absent, with no issue, under complete coverage.
    #[test]
    fn discovery_omits_a_child_deleted_between_listing_and_stat() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("kept"), b"kept").expect("kept fixture");
        std::fs::write(root.path().join("gone"), b"gone").expect("gone fixture");
        let hook = crate::scan::install_child_metadata_hook(root.path(), |path| {
            if path.file_name() == Some(std::ffi::OsStr::new("gone")) {
                std::fs::remove_file(path).expect("delete between listing and stat");
            }
            None
        });
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("open");
        let settled = wait_until_settled(&opened);
        drop(hook);

        assert_eq!(settled.coverage, crate::Coverage::Complete);
        assert_eq!(settled.issues.retained, 0);
        let index = &opened.state.index;
        assert!(index.kind(Path::new("gone")).expect("lookup").is_none());
        assert!(index.kind(Path::new("kept")).expect("lookup").is_some());
        opened.close().expect("close");
    }

    /// One transient child error no longer withholds completeness from every directory
    /// the pass listed. Each is recorded on its own listing, as discovery decides, so a
    /// directory first listed by such a pass answers Absent below it instead of staying
    /// Unknown { Building } under a complete root.
    #[test]
    fn refresh_records_completeness_per_listed_directory_despite_a_child_error() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::create_dir(root.path().join("steady")).expect("steady directory");
        std::fs::write(root.path().join("steady/kept"), b"kept").expect("steady fixture");
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("open");
        let settled = wait_until_settled(&opened);
        assert_eq!(settled.coverage, crate::Coverage::Complete);
        std::fs::create_dir(root.path().join("fresh")).expect("fresh directory");
        std::fs::write(root.path().join("fresh/new"), b"new").expect("fresh fixture");

        let hook = crate::scan::install_child_metadata_hook(root.path(), |path| {
            (path.file_name() == Some(std::ffi::OsStr::new("kept"))).then(|| {
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "injected child error")
            })
        });
        let receipt = opened.refresh(&[crate::EntryPath::Native(PathBuf::new())]);
        drop(hook);
        let receipt = receipt.expect("refresh");

        assert_eq!(receipt.issues.len(), 1, "{:?}", receipt.issues);
        let index = &opened.state.index;
        assert_eq!(
            index.freshness_at(Path::new("")).expect("freshness"),
            crate::Freshness::Partial
        );
        assert_eq!(index.directory_complete(Path::new("fresh")).expect("lookup"), Some(true));
        // Its enumerated child could not be verified, so the retained listing proof is withdrawn.
        assert_eq!(index.directory_complete(Path::new("steady")).expect("lookup"), Some(false));
        let lookup = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Lookup {
                    path: crate::EntryPath::Native(PathBuf::from("fresh/missing")),
                    include_ignored_from: false,
                }],
                ..crate::ReadRequest::default()
            })
            .expect("lookup")
            .results
            .into_iter()
            .next()
            .expect("lookup result");
        assert!(
            matches!(lookup, crate::ProjectionResult::Lookup(crate::Knowledge::Absent)),
            "{lookup:?}"
        );
        opened.close().expect("close");
    }

    /// A refresh on a Failed root keeps the issue that explains the failure. The failure
    /// is the state the root is in, so a clean walk below the issue's path disproves
    /// nothing; dropping it left a Failed root with no retained cause.
    #[test]
    fn refresh_on_a_failed_root_keeps_the_issue_that_explains_it() {
        let (root, opened) = opened(Arc::default());
        std::fs::create_dir(root.path().join("sub")).expect("fixture directory");
        opened
            .state
            .index
            .transition_discovery(DiscoveryTransition::Begin)
            .expect("begin discovery");
        let failure = crate::Issue::from_error_under(
            root.path(),
            &Error::io(root.path().join("sub"), std::io::Error::other("provider failed here")),
        );
        opened
            .state
            .index
            .transition_discovery(DiscoveryTransition::Failed(failure))
            .expect("fail discovery");
        let failed = opened.state.index.state().expect("state");
        assert_eq!(failed.phase, crate::LifecyclePhase::Failed);
        assert_eq!(failed.issues.retained, 1);

        let receipt = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("sub"))])
            .expect("refresh on a failed root");
        assert_eq!(receipt.work.stale, 0);

        let after = opened.state.index.state().expect("state");
        assert_eq!(after.phase, crate::LifecyclePhase::Failed);
        let issues = opened.state.index.issues().expect("issues");
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].path.as_deref(), Some(Path::new("sub")));
        assert_eq!(after.issues.retained, 1);
        opened.close().expect("close");
    }

    #[test]
    fn close_cancels_verified_refresh_before_its_conditional_commit() {
        let controls = Arc::new(TestControls::default());
        let (root, opened) = opened(Arc::clone(&controls));
        std::fs::write(root.path().join("late"), b"late").expect("fixture");
        controls.gate(TestPoint::AfterRefreshVerification).arm();
        let refresher = opened.clone();
        let refresh = thread::spawn(move || {
            refresher.refresh(&[crate::EntryPath::Native(PathBuf::from("late"))])
        });
        controls.gate(TestPoint::AfterRefreshVerification).wait_reached();
        let closer = opened.clone();
        let close = thread::spawn(move || closer.close());
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while !opened.state.cancellation.is_cancelled() {
            assert!(std::time::Instant::now() < deadline, "close did not cancel refresh");
            thread::yield_now();
        }
        controls.gate(TestPoint::AfterRefreshVerification).release();

        assert!(matches!(refresh.join().expect("refresh thread"), Err(Error::OpenedIndexClosed)));
        close.join().expect("close thread").expect("joined close");
        assert_eq!(opened.state.index.kind(Path::new("late")).expect("lookup"), None);
        opened.close().expect("repeat close");
    }

    #[test]
    fn refresh_tracks_hidden_control_creation_edit_and_deletion() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("debug.log"), b"log").expect("fixture");
        std::fs::write(root.path().join("keep.rs"), b"keep").expect("fixture");
        let opened = open_fixture(
            root.path(),
            OpenOptions {
                hidden: Some(Arc::new(crate::HiddenPolicy::prune_hidden::<[&str; 0], &str>([]))),
                ..OpenOptions::default()
            },
        )
        .expect("opened root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);

        std::fs::write(root.path().join(".gitignore"), b"*.log\n").expect("create control");
        let created = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from(".gitignore"))])
            .expect("create refresh");
        assert_eq!(created.accepted, vec![PathBuf::from(".gitignore")]);
        let image = opened.state.index.snapshot().expect("snapshot");
        assert!(
            image
                .controls()
                .expect("control state observed")
                .source_is(Path::new(".gitignore"), b"*.log\n")
        );
        assert_eq!(
            image.is_ignored(Path::new("debug.log")).expect("control state observed"),
            Some(true)
        );

        std::fs::write(root.path().join(".gitignore"), b"*.tmp\n").expect("edit control");
        opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from(".gitignore"))])
            .expect("edit refresh");
        let image = opened.state.index.snapshot().expect("snapshot");
        assert!(
            image
                .controls()
                .expect("control state observed")
                .source_is(Path::new(".gitignore"), b"*.tmp\n")
        );
        assert_eq!(
            image.is_ignored(Path::new("debug.log")).expect("control state observed"),
            Some(false)
        );
        let unchanged = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from(".gitignore"))])
            .expect("unchanged control refresh");
        assert_eq!(unchanged.work.observations, 1);

        std::fs::remove_file(root.path().join(".gitignore")).expect("delete control");
        opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from(".gitignore"))])
            .expect("delete refresh");
        let image = opened.state.index.snapshot().expect("snapshot");
        assert!(image.controls().expect("control state observed").is_empty());
        let partitions = image.partition_total().expect("control state observed");
        assert_eq!(partitions.all, partitions.unignored);
        opened.close().expect("close");
    }

    #[cfg(feature = "watch")]
    #[test]
    #[cfg(unix)]
    fn inaccessible_baseline_enters_watching_with_partial_coverage() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }

        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let inaccessible = root.path().join("inaccessible");
        std::fs::create_dir(&inaccessible).expect("inaccessible directory");
        std::fs::write(inaccessible.join("secret"), b"secret").expect("fixture");
        std::fs::set_permissions(&inaccessible, std::fs::Permissions::from_mode(0o000))
            .expect("make directory inaccessible");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");

        let opened = open_fixture(root.path(), scripted_options(&script)).expect("open");
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        let state = loop {
            let state = opened.state.index.state().expect("read state");
            if matches!(
                state.phase,
                crate::LifecyclePhase::Watching | crate::LifecyclePhase::Failed
            ) {
                break state;
            }
            assert!(std::time::Instant::now() < deadline, "observation handoff did not settle");
            std::thread::yield_now();
        };
        std::fs::set_permissions(&inaccessible, std::fs::Permissions::from_mode(0o700))
            .expect("restore directory permissions");

        assert_eq!(state.phase, crate::LifecyclePhase::Watching);
        assert_eq!(state.coverage, crate::Coverage::Partial(crate::CoverageReason::Inaccessible));
        assert_eq!(state.freshness, crate::Freshness::Partial);
        assert!(state.issues.retained > 0);
        opened.close().expect("close");
    }

    /// A boundary discovery could not read, and the handoff then read cleanly, is gone.
    ///
    /// Discovery records `blocked` as inaccessible; it becomes readable before the
    /// observation handoff, whose full pass then lists it without an error. `Finish` only
    /// ever upgraded a building root and `Watching` never upgraded coverage at all, so the
    /// root stayed partial for the life of the session after a pass proving otherwise.
    #[cfg(all(unix, feature = "watch"))]
    #[test]
    fn watching_after_a_clean_handoff_rederives_complete_coverage() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let blocked = root.path().join("blocked");
        std::fs::create_dir(&blocked).expect("blocked directory");
        std::fs::write(blocked.join("secret"), b"secret").expect("fixture");
        std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000))
            .expect("make directory inaccessible");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeObservationHandoff).arm();
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open");
        controls.gate(TestPoint::BeforeObservationHandoff).wait_reached();
        let discovered = opened.state.index.state().expect("state after discovery");
        std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o700))
            .expect("restore directory permissions");
        controls.gate(TestPoint::BeforeObservationHandoff).release();

        let state = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(
            discovered.coverage,
            crate::Coverage::Partial(crate::CoverageReason::Inaccessible)
        );
        assert_eq!(state.coverage, crate::Coverage::Complete);
        assert_eq!(state.freshness, crate::Freshness::Fresh);
        assert_eq!(
            opened.state.index.kind(Path::new("blocked/secret")).expect("lookup"),
            Some(EntryKind::File),
            "the handoff read the formerly inaccessible directory"
        );
        // Complete coverage has to hold one level down as well. The handoff listed `blocked`
        // in full, so a name it does not hold is absent; before a reconcile recorded
        // completeness this answered `Unknown { Building }` forever on a complete root.
        assert_eq!(
            opened.state.index.directory_complete(Path::new("blocked")).expect("lookup"),
            Some(true)
        );
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Lookup {
                    path: crate::EntryPath::Native(PathBuf::from("blocked/missing")),
                    include_ignored_from: false,
                }],
                ..crate::ReadRequest::default()
            })
            .expect("read");
        assert_eq!(response.state.phase, crate::LifecyclePhase::Watching);
        assert_eq!(response.state.coverage, crate::Coverage::Complete);
        assert!(
            matches!(
                response.results[0],
                crate::ProjectionResult::Lookup(crate::Knowledge::Absent)
            ),
            "{:?}",
            response.results[0]
        );
        opened.close().expect("close");
    }

    /// A directory the observer adds after discovery is complete once its relist finishes.
    ///
    /// Only discovery used to mark a directory complete, so one created while the root was
    /// watched stayed incomplete for the session, and a lookup below it on a complete root
    /// answered `Unknown { Building }`, which never resolves.
    #[cfg(feature = "watch")]
    #[test]
    fn a_directory_the_observer_adds_is_complete_after_its_relist() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted observer");
        wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        let start = current_version(&opened);
        let watching = opened.read(crate::ReadRequest::default()).expect("read state").state;
        assert_eq!(watching.coverage, crate::Coverage::Complete);

        std::fs::create_dir_all(root.path().join("later/deeper")).expect("fixture");
        std::fs::write(root.path().join("later/deeper/inner.txt"), b"i").expect("fixture");
        controls.send_observation_hints("create-dir\tlater\n");
        wait_for_observed_walk(&opened, &controls, root.path(), start, Path::new("later"), 1);

        let index = &opened.state.index;
        assert_eq!(
            index.kind(Path::new("later/deeper/inner.txt")).expect("lookup"),
            Some(EntryKind::File)
        );
        assert_eq!(index.directory_complete(Path::new("later")).expect("lookup"), Some(true));
        assert_eq!(
            index.directory_complete(Path::new("later/deeper")).expect("lookup"),
            Some(true)
        );
        let response = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("later/missing")),
                        include_ignored_from: false,
                    },
                    crate::ReadProjection::Lookup {
                        path: crate::EntryPath::Native(PathBuf::from("later/deeper/missing")),
                        include_ignored_from: false,
                    },
                ],
                ..crate::ReadRequest::default()
            })
            .expect("read");
        assert_eq!(response.state.coverage, crate::Coverage::Complete);
        for result in &response.results {
            assert!(
                matches!(result, crate::ProjectionResult::Lookup(crate::Knowledge::Absent)),
                "{result:?}"
            );
        }
        let since = index.since(start.sequence).expect("journal");
        let completed: Vec<_> = since
            .commits
            .iter()
            .flat_map(|commit| commit.state.iter())
            .filter_map(|transition| match transition {
                crate::StateTransition::DirectoryComplete { path } => Some(path.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(completed, [PathBuf::from("later"), PathBuf::from("later/deeper")]);
        assert_eq!(
            response.state.progress.directories_complete,
            watching.progress.directories_complete + 2,
            "the progress count agrees with the transitions"
        );
        opened.close().expect("close");
    }

    /// A directory deleted during discovery leaves a watched root complete.
    #[cfg(feature = "watch")]
    #[test]
    fn a_directory_that_vanishes_during_discovery_leaves_a_watched_root_complete() {
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::AfterRootDirectory).arm();
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        std::fs::create_dir(root.path().join("sub")).expect("sub");
        std::fs::write(root.path().join("sub/inner.txt"), b"x").expect("fixture");
        std::fs::write(root.path().join("keep.txt"), b"k").expect("fixture");
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open");
        controls.gate(TestPoint::AfterRootDirectory).wait_reached();
        std::fs::remove_dir_all(root.path().join("sub")).expect("remove sub during discovery");
        controls.gate(TestPoint::AfterRootDirectory).release();

        let state = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(state.coverage, crate::Coverage::Complete);
        assert_eq!(state.freshness, crate::Freshness::Fresh);
        assert_eq!(state.issues.retained, 0);
        assert_eq!(
            opened.state.index.kind(Path::new("sub")).expect("lookup"),
            None,
            "the handoff pass removed the vanished directory"
        );
        assert_eq!(opened.state.index.directory_complete(Path::new("")).expect("root"), Some(true));
        opened.close().expect("close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn observation_is_captured_before_baseline_and_closes_the_handoff_gap() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let path = root.path().join("during.txt");
        std::fs::write(&path, b"before").expect("fixture");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"modify\tduring.txt\n").expect("script");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeDiscovery).arm();

        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("opened observed root");
        controls.gate(TestPoint::BeforeDiscovery).wait_reached();
        std::fs::write(&path, b"changed-during-baseline").expect("mutate during handoff");
        controls.gate(TestPoint::BeforeDiscovery).release();

        let state = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(state.freshness, crate::Freshness::Fresh);
        assert_eq!(state.coverage, crate::Coverage::Complete);
        assert_eq!(
            opened
                .state
                .index
                .attrs(Path::new("during.txt"))
                .expect("attrs")
                .expect("retained")
                .size,
            23
        );
        let since = opened.state.index.since(crate::Clock::ZERO).expect("journal");
        assert!(since.commits.iter().any(|commit| {
            commit.state.iter().any(|transition| {
                matches!(
                    transition,
                    crate::StateTransition::IndexState { current, .. }
                        if current.phase == crate::LifecyclePhase::Reconciling
                )
            })
        }));
        assert!(since.commits.iter().any(|commit| {
            commit.state.iter().any(|transition| {
                matches!(
                    transition,
                    crate::StateTransition::IndexState { current, .. }
                        if current.phase == crate::LifecyclePhase::Watching
                )
            })
        }));
        opened.close().expect("joined close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn scripted_overflow_is_provider_recovery_not_a_consumer_reset() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        std::fs::create_dir(root.path().join("src")).expect("directory");
        std::fs::write(root.path().join("src/present"), b"present").expect("fixture");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"rescan\tsrc\n").expect("script");
        let opened = open_fixture(root.path(), scripted_options(&script)).expect("open");

        let state = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(state.freshness, crate::Freshness::Fresh);
        let since = opened.state.index.since(crate::Clock::ZERO).expect("journal");
        assert!(!since.truncated);
        // The overflow is in the history as the invalidation that opened it; the
        // reconciliation that closed it read `src` again, so no gap remains to report.
        assert!(since.commits.iter().any(|commit| commit.changes.iter().any(|change| {
            matches!(
                change,
                crate::EffectiveChange::Invalidated {
                    path,
                    reason: crate::InvalidateReason::WatchOverflow,
                } if path == Path::new("src")
            )
        })));
        assert_eq!(state.issues, crate::IssueSummary { retained: 0, omitted: 0 });
        opened.close().expect("close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn scripted_directory_creation_closes_the_registration_gap() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        std::fs::create_dir(root.path().join("newdir")).expect("directory");
        std::fs::write(root.path().join("newdir/child"), b"child").expect("fixture");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"create-dir\tnewdir\n").expect("script");
        let opened = open_fixture(root.path(), scripted_options(&script)).expect("open");

        wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        let since = opened.state.index.since(crate::Clock::ZERO).expect("journal");
        assert!(since.commits.iter().any(|commit| commit.changes.iter().any(|change| {
            matches!(
                change,
                crate::EffectiveChange::Invalidated {
                    path,
                    reason: crate::InvalidateReason::WatchSetupRace,
                } if path == Path::new("newdir")
            )
        })));
        assert_eq!(
            opened.state.index.kind(Path::new("newdir/child")).expect("lookup"),
            Some(EntryKind::File)
        );
        opened.close().expect("close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn scripted_observation_keeps_the_opened_index_live_after_handoff() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted observer");
        wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        let before = current_version(&opened);

        std::fs::write(root.path().join("live.txt"), b"live").expect("live mutation");
        controls.send_observation_hints("create\tlive.txt\n");
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        loop {
            if opened.state.index.kind(Path::new("live.txt")).expect("lookup")
                == Some(EntryKind::File)
            {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "scripted hint was not applied");
            std::thread::yield_now();
        }
        let since = opened.state.index.since(before.sequence).expect("journal");
        assert!(since.commits.iter().any(|commit| commit.changes.iter().any(|change| {
            matches!(
                change,
                crate::EffectiveChange::Inserted { path, .. }
                    if path == Path::new("live.txt")
            )
        })));
        opened.close().expect("close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn live_observation_gap_recovers_before_reporting_freshness() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted observer");
        wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        let before = current_version(&opened);

        std::fs::write(root.path().join("recovered.txt"), b"recovered").expect("missed mutation");
        controls.send_observation_hints("rescan\t.\n");
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        loop {
            let state = opened.state.index.state().expect("read state");
            let recovered = opened.state.index.kind(Path::new("recovered.txt")).expect("lookup")
                == Some(EntryKind::File);
            if recovered && state.freshness == crate::Freshness::Fresh {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "gap recovery did not finish");
            std::thread::yield_now();
        }

        let since = opened.state.index.since(before.sequence).expect("journal");
        assert!(since.commits.iter().any(|commit| commit.changes.iter().any(|change| {
            matches!(
                change,
                crate::EffectiveChange::Invalidated {
                    path,
                    reason: crate::InvalidateReason::WatchOverflow,
                } if path.as_os_str().is_empty()
            )
        })));
        assert!(since.commits.iter().any(|commit| commit.state.iter().any(|transition| {
            matches!(
                transition,
                crate::StateTransition::Freshness {
                    current: crate::Freshness::Reconciling | crate::Freshness::Stale,
                    ..
                }
            )
        })));
        assert!(since.commits.iter().any(|commit| commit.state.iter().any(|transition| {
            matches!(
                transition,
                crate::StateTransition::Freshness { current: crate::Freshness::Fresh, .. }
            )
        })));
        // Fresh because the root was read again, which is also what retires the gap.
        assert_eq!(opened.state.index.issues().expect("issues"), []);
        opened.close().expect("close");
    }

    #[cfg(feature = "watch")]
    fn reconciles_of(opened: &OpenedIndex, since: crate::EngineVersion, path: &Path) -> usize {
        opened
            .state
            .index
            .since(since.sequence)
            .expect("journal")
            .commits
            .iter()
            .flat_map(|commit| commit.state.iter())
            .filter(|transition| {
                matches!(
                    transition,
                    crate::StateTransition::Freshness { path: marked, current, .. }
                        if marked == path && *current == crate::Freshness::Reconciling
                )
            })
            .count()
    }

    /// Wait until the observer has walked `path` `walks` times since `start` and published
    /// everything the last walk will.
    ///
    /// The observer applies one intent at a time and publishes a walk's outcome before it
    /// takes the next, so a marker event sent after the walk has begun lands only once that
    /// walk is over. A marker sent together with the event that caused the walk could
    /// coalesce into the same intent and land first.
    #[cfg(feature = "watch")]
    fn wait_for_observed_walk(
        opened: &OpenedIndex,
        controls: &TestControls,
        root: &Path,
        start: crate::EngineVersion,
        path: &Path,
        walks: usize,
    ) {
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while reconciles_of(opened, start, path) < walks {
            assert!(std::time::Instant::now() < deadline, "walk {walks} of {path:?} did not begin");
            std::thread::yield_now();
        }
        let marker = format!("marker-{}-{walks}.txt", path.display());
        std::fs::write(root.join(&marker), &marker).expect("marker");
        controls.send_observation_hints(&format!("create\t{marker}\n"));
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while opened.state.index.kind(Path::new(&marker)).expect("lookup") != Some(EntryKind::File)
        {
            assert!(std::time::Instant::now() < deadline, "{marker} was not applied");
            std::thread::yield_now();
        }
    }

    /// A gap over an unreadable directory is walked once, and its cause is retained.
    ///
    /// The walk's permission error made the reconciliation incomplete, so the invalidation
    /// was restored, and the observer drains that queue after every event: each unrelated
    /// event re-walked the same unreadable subtree, forever -- a full-tree walk per event
    /// for a root escalation. The report was then discarded, so the resulting partial
    /// freshness had no issue to explain it.
    #[cfg(all(unix, feature = "watch"))]
    #[test]
    fn an_unreadable_gap_is_walked_once_and_explains_itself() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let blocked = root.path().join("blocked");
        std::fs::create_dir(&blocked).expect("blocked");
        std::fs::write(blocked.join("secret"), b"s").expect("fixture");
        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted observer");
        let watching = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(watching.freshness, crate::Freshness::Fresh);
        let start = current_version(&opened);

        std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000))
            .expect("make directory inaccessible");
        controls.send_observation_hints("rescan\tblocked\n");
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while reconciles_of(&opened, start, Path::new("blocked")) < 1 {
            assert!(std::time::Instant::now() < deadline, "the gap was not reconciled");
            std::thread::yield_now();
        }

        // Two later events elsewhere. Once the second has landed, the drain that followed
        // the first has finished, so any re-walk it did is already in the journal.
        for name in ["live.txt", "marker.txt"] {
            std::fs::write(root.path().join(name), name).expect("unrelated mutation");
            controls.send_observation_hints(&format!("create\t{name}\n"));
            let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
            while opened.state.index.kind(Path::new(name)).expect("lookup") != Some(EntryKind::File)
            {
                assert!(std::time::Instant::now() < deadline, "{name} was not applied");
                std::thread::yield_now();
            }
        }

        let walks = reconciles_of(&opened, start, Path::new("blocked"));
        let state = opened.state.index.state().expect("state");
        let issues = opened.state.index.issues().expect("issues");
        std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o700))
            .expect("restore directory permissions");
        assert_eq!(walks, 1, "an unreadable subtree must not be re-walked per unrelated event");
        assert_eq!(state.phase, crate::LifecyclePhase::Watching);
        assert_eq!(state.freshness, crate::Freshness::Partial);
        assert!(
            issues.iter().any(|issue| issue.kind == crate::IssueKind::Permission
                && issue.path.as_deref().is_some_and(|path| path.ends_with("blocked"))),
            "{issues:?}"
        );
        opened.close().expect("close");
    }

    /// Re-walking one unreadable boundary retains one issue per cause, and a clean re-walk
    /// drops the cause it disproved.
    ///
    /// Each re-walk follows an observation gap at the boundary, and reads past it as far as
    /// it can: the gap is closed, and what the walk could not read is the permission issue.
    ///
    /// Every provider gap over an unreadable directory retained another `ObservationGap`
    /// and another `Permission` issue, so a few dozen routine gaps filled the bounded list
    /// with copies and every later distinct issue was omitted with no text. The permission
    /// issue also named an absolute path where the gap named the root-relative one.
    #[cfg(all(unix, feature = "watch"))]
    #[test]
    fn repeated_unreadable_reconciles_retain_one_issue_per_boundary() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let blocked = root.path().join("blocked");
        std::fs::create_dir(&blocked).expect("blocked");
        std::fs::write(blocked.join("secret"), b"s").expect("fixture");
        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted observer");
        let watching = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(watching.issues.retained, 0);
        let start = current_version(&opened);
        let walks = std::cell::Cell::new(0);
        let rescan_then_wait = || {
            controls.send_observation_hints("rescan\tblocked\n");
            walks.set(walks.get() + 1);
            wait_for_observed_walk(
                &opened,
                &controls,
                root.path(),
                start,
                Path::new("blocked"),
                walks.get(),
            );
        };
        let issues_of = |kind: crate::IssueKind| {
            opened
                .state
                .index
                .issues()
                .expect("issues")
                .into_iter()
                .filter(|issue| issue.kind == kind)
                .collect::<Vec<_>>()
        };

        std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000))
            .expect("make directory inaccessible");
        for _ in 0..5 {
            rescan_then_wait();
        }
        let state = opened.state.index.state().expect("state");
        let permission = issues_of(crate::IssueKind::Permission);
        let gaps = issues_of(crate::IssueKind::ObservationGap);
        std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o700))
            .expect("restore directory permissions");
        assert_eq!(state.phase, crate::LifecyclePhase::Watching);
        assert_eq!(permission.len(), 1, "{permission:?}");
        assert_eq!(permission[0].path.as_deref(), Some(Path::new("blocked")), "{permission:?}");
        assert_eq!(gaps, [], "each re-walk closed the gap before it");
        assert_eq!(state.issues, crate::IssueSummary { retained: 1, omitted: 0 });

        // Readable again: the next re-walk completes, which disproves the permission issue.
        rescan_then_wait();
        let state = opened.state.index.state().expect("state");
        assert_eq!(issues_of(crate::IssueKind::Permission), []);
        assert_eq!(issues_of(crate::IssueKind::ObservationGap), []);
        assert_eq!(state.issues, crate::IssueSummary { retained: 0, omitted: 0 });
        assert_eq!(state.freshness, crate::Freshness::Fresh);
        assert_eq!(
            opened.state.index.kind(Path::new("blocked/secret")).expect("lookup"),
            Some(EntryKind::File)
        );
        opened.close().expect("close");
    }

    /// An observed open over a tree holding a directory the process cannot read reaches
    /// `Watching` and keeps the rest of the root live.
    ///
    /// The native watch used to fail at that directory, so the open failed and a caller
    /// could serve the root only unobserved. The directory is partial coverage with a
    /// permission issue at its path, as a walk reports it, and nothing else.
    ///
    /// On inotify, where the watch plan runs, that holds at `Watching`. `FSEvents` can
    /// deliver the fixture's own creates after its stream starts, and verification relists
    /// each directory created as a registration race, an observation gap that says nothing
    /// about the refusal. Those gaps retire once the relist finds the directory watched
    /// (fdu-vcr1), so elsewhere the test waits, bounded, for them to go and then holds the
    /// issues to the same exact list. A gap that never retires fails it.
    /// `late_creates_over_an_unreadable_directory_leave_only_its_permission_issue` holds
    /// that shape on every platform.
    #[cfg(all(unix, feature = "watch"))]
    #[test]
    fn an_observed_open_watches_around_an_unreadable_directory() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }
        let root = tempfile::tempdir().expect("temp root");
        let locked = root.path().join("b/locked");
        std::fs::create_dir_all(&locked).expect("locked");
        std::fs::write(locked.join("secret"), b"s").expect("fixture");
        std::fs::create_dir_all(root.path().join("c")).expect("c");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000))
            .expect("make directory inaccessible");
        let options = OpenOptions {
            observation: Some(crate::watch::WatchConfig {
                settle: std::time::Duration::from_millis(1),
                max_hold: std::time::Duration::from_millis(10),
                ..crate::watch::WatchConfig::default()
            }),
            ..OpenOptions::default()
        };
        let opened = open_fixture(root.path(), options);
        let restore = || {
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700))
                .expect("restore directory permissions");
        };
        let opened = opened.inspect_err(|_| restore()).expect("an observed open");

        let watching = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        let planned =
            <notify::RecommendedWatcher as notify::Watcher>::kind() == notify::WatcherKind::Inotify;
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        let issues = loop {
            let issues = opened.state.index.issues().expect("issues");
            let racing = issues.iter().any(|issue| {
                issue.kind == crate::IssueKind::ObservationGap
                    && issue.message.ends_with("WatchSetupRace")
            });
            if planned || !racing || std::time::Instant::now() >= deadline {
                break issues;
            }
            std::thread::yield_now();
        };
        std::fs::write(root.path().join("c/live.txt"), b"live").expect("live mutation");
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        let observed = loop {
            if opened.state.index.kind(Path::new("c/live.txt")).expect("lookup")
                == Some(EntryKind::File)
            {
                break true;
            }
            if std::time::Instant::now() >= deadline {
                break false;
            }
            std::thread::yield_now();
        };
        restore();
        opened.close().expect("close");

        assert_eq!(
            watching.coverage,
            crate::Coverage::Partial(crate::CoverageReason::Inaccessible)
        );
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].kind, crate::IssueKind::Permission, "{issues:?}");
        assert_eq!(issues[0].path.as_deref(), Some(Path::new("b/locked")), "{issues:?}");
        assert!(observed, "a change beside the unreadable directory was not observed");
    }

    /// The fixture of `an_observed_open_watches_around_an_unreadable_directory`, with its
    /// own directory creates delivered after the observer starts, as `FSEvents` can deliver
    /// them, through a scripted observer, so no watch plan runs on any platform.
    ///
    /// Verification relists each directory created as a registration race, and the gap
    /// retires once the relist finds it watched (fdu-vcr1). So the only issue is the
    /// refusal's, both at `Watching` and after the same creates arrive again and settle.
    /// Without the retirement, both `WatchSetupRace` gaps stayed: the failure macOS CI
    /// reported.
    #[cfg(all(unix, feature = "watch"))]
    #[test]
    fn late_creates_over_an_unreadable_directory_leave_only_its_permission_issue() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }
        let root = tempfile::tempdir().expect("temp root");
        let locked = root.path().join("b/locked");
        std::fs::create_dir_all(&locked).expect("locked");
        std::fs::write(locked.join("secret"), b"s").expect("fixture");
        std::fs::create_dir_all(root.path().join("c")).expect("c");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000))
            .expect("make directory inaccessible");
        let restore = || {
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700))
                .expect("restore directory permissions");
        };
        let late_creates = "create-dir\tb/locked\ncreate-dir\tc\n";
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, late_creates).expect("script");
        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .inspect_err(|_| restore())
        .expect("open scripted observer");

        let watching = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        let at_watching = opened.state.index.issues().expect("issues");
        observe_then_settle(&opened, &controls, root.path(), late_creates);
        let settled = opened.state.index.issues().expect("issues");
        restore();
        opened.close().expect("close");

        assert_eq!(
            watching.coverage,
            crate::Coverage::Partial(crate::CoverageReason::Inaccessible)
        );
        for (when, issues) in [("at Watching", &at_watching), ("once settled", &settled)] {
            assert_eq!(issues.len(), 1, "{when}: {issues:?}");
            assert_eq!(issues[0].kind, crate::IssueKind::Permission, "{when}: {issues:?}");
            assert_eq!(
                issues[0].path.as_deref(),
                Some(Path::new("b/locked")),
                "{when}: {issues:?}"
            );
        }
    }

    #[cfg(feature = "watch")]
    #[test]
    fn live_observation_shares_the_exact_opened_root_file_budget() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        std::fs::write(root.path().join("baseline.txt"), b"baseline").expect("fixture");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        let mut options = scripted_options(&script);
        options.budget.max_files = Some(1);
        let opened = OpenedIndex::open_for_test(root.path(), options, Arc::clone(&controls))
            .expect("open scripted observer");
        wait_until_phase(&opened, crate::LifecyclePhase::Watching);

        std::fs::write(root.path().join("over-budget.txt"), b"refused")
            .expect("over-budget mutation");
        controls.send_observation_hints("create\tover-budget.txt\n");
        let state = wait_until_phase(&opened, crate::LifecyclePhase::Stopped);

        assert_eq!(state.coverage, crate::Coverage::Partial(crate::CoverageReason::Budget));
        assert_eq!(opened.state.index.kind(Path::new("over-budget.txt")).expect("lookup"), None);
        assert_eq!(opened.state.index.total().expect("total").files, 1);
        assert!(
            opened
                .state
                .index
                .issues()
                .expect("issues")
                .iter()
                .any(|issue| issue.kind == crate::IssueKind::ResourceBudget)
        );
        opened.close().expect("close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn close_after_observation_verification_prevents_publication() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted observer");
        wait_until_phase(&opened, crate::LifecyclePhase::Watching);

        controls.gate(TestPoint::AfterObservationVerification).arm();
        std::fs::write(root.path().join("too-late.txt"), b"verified").expect("late mutation");
        controls.send_observation_hints("create\ttoo-late.txt\n");
        controls.gate(TestPoint::AfterObservationVerification).wait_reached();

        let closer = opened.clone();
        let close = thread::spawn(move || closer.close());
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while !opened.state.cancellation.is_cancelled() {
            assert!(std::time::Instant::now() < deadline, "close did not cancel observation");
            thread::yield_now();
        }
        assert!(!close.is_finished(), "close returned before the commit boundary released");
        controls.gate(TestPoint::AfterObservationVerification).release();
        close.join().expect("close thread").expect("joined close");

        assert_eq!(opened.state.index.kind(Path::new("too-late.txt")).expect("lookup"), None);
        opened.close().expect("repeat close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn stopped_discovery_never_claims_to_be_watching() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        std::fs::write(root.path().join("one"), b"one").expect("fixture");
        std::fs::write(root.path().join("two"), b"two").expect("fixture");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let mut options = scripted_options(&script);
        options.budget.max_files = Some(1);
        let opened = open_fixture(root.path(), options).expect("open");

        wait_until_phase(&opened, crate::LifecyclePhase::Stopped);
        let since = opened.state.index.since(crate::Clock::ZERO).expect("journal");
        assert!(!since.commits.iter().any(|commit| commit.state.iter().any(|transition| {
            matches!(
                transition,
                crate::StateTransition::IndexState { current, .. }
                    if current.phase == crate::LifecyclePhase::Watching
            )
        })));
        opened.close().expect("close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn close_joins_an_observation_worker_blocked_at_a_named_boundary() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeObservationPoll).arm();
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open");
        controls.gate(TestPoint::BeforeObservationPoll).wait_reached();

        let closer = opened.clone();
        let close = thread::spawn(move || closer.close());
        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while !opened.state.cancellation.is_cancelled() {
            assert!(std::time::Instant::now() < deadline, "close did not cancel observation");
            thread::yield_now();
        }
        assert!(!close.is_finished(), "close returned before the owned worker was released");
        controls.gate(TestPoint::BeforeObservationPoll).release();
        close.join().expect("close thread").expect("joined close");
        opened.close().expect("repeat close");
    }

    #[cfg(feature = "watch")]
    #[test]
    fn malformed_script_fails_before_discovery_starts() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"teleport\tmissing\n").expect("script");
        let error = open_fixture(root.path(), scripted_options(&script))
            .expect_err("invalid observer configuration must fail open");
        assert!(matches!(error, Error::WatchScript(_)));
    }

    #[cfg(feature = "watch")]
    #[test]
    fn observation_rejects_a_restricted_scope_before_open_returns() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let mut options = scripted_options(&script);
        options.one_filesystem = true;

        let error = open_fixture(root.path(), options)
            .expect_err("unsupported observed scope must fail open");
        // A platform that cannot express this scope refuses it while planning,
        // before the observer's narrower live-scope contract is considered.
        #[cfg(not(unix))]
        assert!(matches!(
            error,
            Error::InvalidRequest(crate::query::RequestError::ScopeUnsupported {
                axis: crate::query::ScopeAxis::OneFilesystem,
                ..
            })
        ));
        #[cfg(unix)]
        assert!(matches!(error, Error::UnsupportedScanConfig(_)));
    }

    #[cfg(feature = "watch")]
    #[test]
    fn handoff_retries_a_benign_refresh_conflict_before_watching() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        let path = root.path().join("shared.txt");
        std::fs::write(&path, b"before").expect("fixture");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::AfterObservationVerification).arm();
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted observer");
        controls.gate(TestPoint::AfterObservationVerification).wait_reached();

        std::fs::write(&path, b"updated-by-refresh").expect("concurrent mutation");
        let refreshed = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("shared.txt"))])
            .expect("overlapping refresh succeeds");
        assert_eq!(refreshed.work.stale, 0);
        controls.gate(TestPoint::AfterObservationVerification).release();

        wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(
            opened
                .state
                .index
                .attrs(Path::new("shared.txt"))
                .expect("attrs")
                .expect("retained")
                .size,
            18
        );
        opened.close().expect("close");
    }

    /// A refresh that commits the very facts the handoff is about to commit is not a
    /// conflict. The handoff's conditional upserts were refused as stale because their
    /// baselines had moved, so it walked the whole root again, and three such refreshes in
    /// a row failed the root over commits that would have applied as unchanged. A control
    /// file is the case with two ops on one baseline, the entry and its rules, and both
    /// must converge.
    #[cfg(feature = "watch")]
    #[test]
    fn handoff_settles_through_a_convergent_refresh_without_a_second_walk() {
        for name in ["shared.txt", ".gitignore"] {
            let root = tempfile::tempdir().expect("temp root");
            let scripts = tempfile::tempdir().expect("script root");
            let path = root.path().join(name);
            std::fs::write(&path, b"before").expect("fixture");
            let script = scripts.path().join("events.script");
            std::fs::write(&script, b"").expect("script");
            let controls = Arc::new(TestControls::default());
            controls.gate(TestPoint::BeforeObservationHandoff).arm();
            controls.gate(TestPoint::AfterObservationVerification).arm();
            let opened = OpenedIndex::open_for_test(
                root.path(),
                scripted_options(&script),
                Arc::clone(&controls),
            )
            .expect("open scripted observer");
            controls.gate(TestPoint::BeforeObservationHandoff).wait_reached();
            // Discovery retained six bytes; the handoff's walk is about to stat seven.
            std::fs::write(&path, b"changed").expect("mutation before the handoff walk");
            controls.gate(TestPoint::BeforeObservationHandoff).release();
            controls.gate(TestPoint::AfterObservationVerification).wait_reached();

            // The refresh sees the same seven bytes and commits them first.
            let refreshed =
                opened.refresh(&[crate::EntryPath::Native(PathBuf::from(name))]).expect("refresh");
            assert_eq!(refreshed.work.stale, 0, "{name}");
            let ops = if name == crate::control::CONTROL_FILE_NAME { 2 } else { 1 };
            assert_eq!(refreshed.work.observations, ops, "{name}");
            controls.gate(TestPoint::AfterObservationVerification).release();

            let state = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
            assert_eq!(state.coverage, crate::Coverage::Complete, "{name}");
            assert_eq!(state.freshness, crate::Freshness::Fresh, "{name}");
            let since = opened.state.index.since(crate::Clock::ZERO).expect("journal");
            let transitions: Vec<&crate::StateTransition> =
                since.commits.iter().flat_map(|commit| commit.state.iter()).collect();
            // A refused pass leaves the root partial before the retry verifies it.
            assert!(
                !transitions.iter().any(|transition| matches!(
                    transition,
                    crate::StateTransition::Freshness { current: crate::Freshness::Partial, .. }
                )),
                "{name}: the handoff's first pass was refused: {transitions:?}"
            );
            assert_eq!(
                transitions
                    .iter()
                    .filter(|transition| matches!(
                        transition,
                        crate::StateTransition::Verified { path } if path.as_os_str().is_empty()
                    ))
                    .count(),
                1,
                "{name}"
            );
            let index = &opened.state.index;
            assert_eq!(
                index.attrs(Path::new(name)).expect("attrs").expect("retained").size,
                7,
                "{name}"
            );
            if name == crate::control::CONTROL_FILE_NAME {
                assert!(
                    index
                        .read_with(|index| {
                            index.controls().is_ok_and(|controls| {
                                controls.source_is(Path::new(name), b"changed")
                            })
                        })
                        .expect("controls"),
                    "the refreshed rules are retained"
                );
            }
            opened.close().expect("close");
        }
    }

    #[cfg(feature = "watch")]
    #[test]
    fn budget_stop_wins_a_race_with_the_transition_to_watching() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("script root");
        std::fs::write(root.path().join("baseline.txt"), b"baseline").expect("fixture");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");
        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::BeforeObservationWatching).arm();
        let mut options = scripted_options(&script);
        options.budget.max_files = Some(1);
        let opened =
            OpenedIndex::open_for_test(root.path(), options, Arc::clone(&controls)).expect("open");
        controls.gate(TestPoint::BeforeObservationWatching).wait_reached();

        std::fs::write(root.path().join("over-budget.txt"), b"refused")
            .expect("over-budget mutation");
        let refreshed = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("over-budget.txt"))])
            .expect("resource refusal is a typed result");
        assert_eq!(refreshed.work.resource_refused, 1);
        assert_eq!(refreshed.state.phase, crate::LifecyclePhase::Stopped);
        controls.gate(TestPoint::BeforeObservationWatching).release();

        let state = wait_until_phase(&opened, crate::LifecyclePhase::Stopped);
        assert_eq!(state.coverage, crate::Coverage::Partial(crate::CoverageReason::Budget));
        let since = opened.state.index.since(crate::Clock::ZERO).expect("journal");
        assert!(!since.commits.iter().any(|commit| commit.state.iter().any(|transition| {
            matches!(
                transition,
                crate::StateTransition::IndexState { current, .. }
                    if current.phase == crate::LifecyclePhase::Watching
            )
        })));
        opened.close().expect("close");
    }

    #[test]
    fn portable_path_and_native_path_inputs_round_trip_collisions_without_aliasing() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("a%b.py"), b"111").expect("a%b.py");
        std::fs::write(root.path().join("a%25b.py"), b"22222").expect("a%25b.py");
        std::fs::create_dir(root.path().join("dir%one")).expect("dir%one");
        std::fs::write(root.path().join("dir%one/child.txt"), b"cc").expect("child");
        std::fs::create_dir(root.path().join("dir%25one")).expect("dir%25one");
        std::fs::write(root.path().join("dir%25one/other.txt"), b"oooo").expect("other");
        #[cfg(unix)]
        {
            std::fs::write(root.path().join("a\\b.py"), b"bs").expect("a\\b.py");
            std::fs::write(root.path().join("a%5Cb.py"), b"lit5c").expect("a%5Cb.py");
        }

        let opened = open_fixture(root.path(), OpenOptions::default()).expect("opened root");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);

        let flat = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Flat {
                    filter: crate::query::Filter::default(),
                    shape: crate::RowShape::Compact,
                    page: crate::PageRequest { limit: 64, max_work: 10_000 },
                }],
                expected: None,
            })
            .expect("flat read");
        let crate::ProjectionResult::Flat(page) = &flat.results[0] else {
            panic!("expected flat page");
        };
        let row_pct = page.rows.iter().find(|r| r.path == Path::new("a%b.py")).expect("a%b.py");
        let row_lit = page.rows.iter().find(|r| r.path == Path::new("a%25b.py")).expect("a%25b.py");
        let dir_pct = page.rows.iter().find(|r| r.path == Path::new("dir%one")).expect("dir%one");
        assert_eq!(row_pct.portable_path.as_str(), "a%25b.py");
        assert_eq!(row_lit.portable_path.as_str(), "a%2525b.py");

        let resp = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::lookup(&row_pct.portable_path),
                    crate::ReadProjection::lookup(&row_lit.portable_path),
                    crate::ReadProjection::lookup(crate::EntryPath::native("a%25b.py")),
                    crate::ReadProjection::lookup(crate::EntryPath::native("a%b.py")),
                    crate::ReadProjection::rollup(&dir_pct.portable_path),
                    crate::ReadProjection::rollup(crate::EntryPath::native("dir%25one")),
                    crate::ReadProjection::tree(
                        &dir_pct.portable_path,
                        crate::query::Bound::Limit(1),
                        true,
                        crate::PageRequest { limit: 16, max_work: 1_000 },
                    ),
                ],
                expected: None,
            })
            .expect("lookup read");
        let lookup_path = |idx: usize| match &resp.results[idx] {
            crate::ProjectionResult::Lookup(crate::Knowledge::Present(e)) => e.path.clone(),
            other => panic!("unexpected result[{idx}]: {other:?}"),
        };
        assert_eq!(lookup_path(0), PathBuf::from("a%b.py"));
        assert_eq!(lookup_path(1), PathBuf::from("a%25b.py"));
        assert_eq!(lookup_path(2), PathBuf::from("a%25b.py"));
        assert_eq!(lookup_path(3), PathBuf::from("a%b.py"));

        let crate::ProjectionResult::RollUp(crate::Knowledge::Present(r_pct)) = &resp.results[4]
        else {
            panic!("expected dir%one rollup");
        };
        let crate::ProjectionResult::RollUp(crate::Knowledge::Present(r_lit)) = &resp.results[5]
        else {
            panic!("expected dir%25one rollup");
        };
        assert_eq!(r_pct.all.bytes, 2);
        assert_eq!(r_lit.all.bytes, 4);

        let crate::ProjectionResult::Tree(crate::Knowledge::Present(tree_page)) = &resp.results[6]
        else {
            panic!("expected dir%one tree");
        };
        assert_eq!(tree_page.rows.len(), 1);
        assert_eq!(tree_page.rows[0].path, PathBuf::from("dir%one/child.txt"));

        #[cfg(unix)]
        {
            let row_bs = page.rows.iter().find(|r| r.path == Path::new("a\\b.py")).expect("bs");
            let row_5c = page.rows.iter().find(|r| r.path == Path::new("a%5Cb.py")).expect("5c");
            assert_eq!(row_bs.portable_path.as_str(), "a%5Cb.py");
            assert_eq!(row_5c.portable_path.as_str(), "a%255Cb.py");
            let bs_resp = opened
                .read(crate::ReadRequest {
                    projections: vec![
                        crate::ReadProjection::lookup(&row_bs.portable_path),
                        crate::ReadProjection::lookup(&row_5c.portable_path),
                        crate::ReadProjection::lookup(crate::EntryPath::native("a\\b.py")),
                        crate::ReadProjection::lookup(crate::EntryPath::native("a%5Cb.py")),
                    ],
                    expected: None,
                })
                .expect("backslash lookup");
            let got: Vec<PathBuf> = bs_resp
                .results
                .iter()
                .map(|r| match r {
                    crate::ProjectionResult::Lookup(crate::Knowledge::Present(e)) => e.path.clone(),
                    other => panic!("unexpected: {other:?}"),
                })
                .collect();
            assert_eq!(
                got,
                vec![
                    PathBuf::from("a\\b.py"),
                    PathBuf::from("a%5Cb.py"),
                    PathBuf::from("a\\b.py"),
                    PathBuf::from("a%5Cb.py"),
                ]
            );
        }

        // Refresh and prioritize accept validated PortablePath without aliasing native names.
        std::fs::write(root.path().join("a%b.py"), b"1111111").expect("mutate a%b.py");
        let receipt = opened
            .refresh(&[crate::EntryPath::portable(row_pct.portable_path.clone())])
            .expect("refresh");
        assert_eq!(receipt.accepted, vec![PathBuf::from("a%b.py")]);
        opened
            .prioritize(&[crate::EntryPath::portable(dir_pct.portable_path.clone())])
            .expect("prioritize");
        opened.close().expect("close");
    }

    /// Recoverable watch init errors (e.g. ENOSPC/EMFILE/kqueue limits) degrade
    /// `ObservationState` to `Unavailable` without failing `open()`, keep discovery and
    /// manual refreshes working, and let `close()` return `Ok(())` (A11).
    #[cfg(feature = "watch")]
    #[test]
    fn recoverable_watch_init_failure_degrades_observation_without_failing_open_or_close() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("seed.txt"), b"hello").expect("seed");
        let controls = Arc::new(TestControls::default());
        controls
            .inject_watch_init_error(Error::io(root.path(), std::io::Error::from_raw_os_error(28)));
        let options = OpenOptions {
            observation: Some(crate::watch::WatchConfig::default()),
            ..OpenOptions::default()
        };
        let opened =
            OpenedIndex::open_for_test(root.path(), options, controls).expect("degraded open");

        let state = wait_until_settled(&opened);
        assert_eq!(state.phase, crate::LifecyclePhase::Ready);
        assert_eq!(state.coverage, crate::Coverage::Complete);
        assert_eq!(state.freshness, crate::Freshness::Stale);
        assert_eq!(
            state.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ObservationGap }
        );
        // Stepping from Clock(0) one commit at a time never reports `Disabled` at Clock(1) (`A6`).
        let head = opened.read(crate::ReadRequest::default()).expect("head");
        let zero = crate::EngineVersion { sequence: crate::Clock::ZERO, ..head.version };
        let step1 = opened
            .changes(
                crate::ChangeRequest::new(zero, std::time::Duration::ZERO)
                    .with_max_commits(std::num::NonZeroU32::new(1).expect("nonzero")),
            )
            .expect("step 1");
        assert_eq!(step1.version.sequence, crate::Clock(1));
        assert_eq!(step1.state.observation, crate::ObservationState::Starting);
        let step2 = opened
            .changes(
                crate::ChangeRequest::new(step1.cursor, std::time::Duration::ZERO)
                    .with_max_commits(std::num::NonZeroU32::new(1).expect("nonzero")),
            )
            .expect("step 2");
        assert_eq!(step2.version.sequence, crate::Clock(2));
        assert_eq!(
            step2.state.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ObservationGap }
        );
        let issues = opened.state.index.issues().expect("issues");
        assert!(issues.iter().any(|issue| issue.kind == crate::IssueKind::ObservationGap));

        // Manual refresh makes the snapshot Fresh at that instant while observation remains
        // durably Unavailable.
        std::fs::write(root.path().join("added.txt"), b"new").expect("added");
        let receipt = opened.refresh(&[crate::EntryPath::native("")]).expect("manual refresh");
        assert_eq!(receipt.state.phase, crate::LifecyclePhase::Ready);
        assert_eq!(receipt.state.freshness, crate::Freshness::Fresh);
        assert_eq!(
            receipt.state.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ObservationGap }
        );
        let lookup = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::lookup(crate::EntryPath::native(
                    "added.txt",
                ))],
                expected: None,
            })
            .expect("read added");
        assert!(matches!(
            lookup.results[0],
            crate::ProjectionResult::Lookup(crate::Knowledge::Present(_))
        ));

        // Close succeeds cleanly without surfacing the handled init error.
        opened.close().expect("clean close after degraded init");
    }

    /// Recoverable observer loss during `Discovering` preserves `LifecyclePhase::Discovering`,
    /// publishes one state-transition commit setting `observation = Unavailable` and
    /// `freshness = Stale`, lets discovery finish to `Ready`, and closes cleanly (A11).
    #[cfg(feature = "watch")]
    #[test]
    fn observer_loss_during_discovery_preserves_discovering_and_closes_cleanly() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("scripts");
        std::fs::create_dir(root.path().join("sub")).expect("sub");
        std::fs::write(root.path().join("sub/leaf.txt"), b"leaf").expect("leaf");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");

        let controls = Arc::new(TestControls::default());
        controls.gate(TestPoint::AfterRootDirectory).arm();
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted");
        controls.gate(TestPoint::AfterRootDirectory).wait_reached();

        let before = opened.read(crate::ReadRequest::default()).expect("mid-discovery state");
        assert_eq!(before.state.phase, crate::LifecyclePhase::Discovering);
        assert_eq!(before.state.observation, crate::ObservationState::Starting);

        // Kill the watch backend while discovery is parked mid-walk.
        controls.stop_observation_backend();
        wait_for_worker_exit(&opened, "observation");

        let poll = opened
            .changes(crate::ChangeRequest::new(before.change_cursor, std::time::Duration::ZERO))
            .expect("state transition poll");
        assert_eq!(poll.state.phase, crate::LifecyclePhase::Discovering);
        assert_eq!(poll.state.freshness, crate::Freshness::Stale);
        assert_eq!(
            poll.state.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ObservationGap }
        );
        let crate::ChangeOutcome::Changes { commits, .. } = poll.outcome else {
            panic!("expected state transition commit, got {:?}", poll.outcome);
        };
        assert_eq!(commits.len(), 1, "one observable state transition commit");
        assert!(commits[0].state.iter().any(|transition| matches!(
            transition,
            crate::StateTransition::IndexState { current, .. }
                if current.observation
                    == crate::ObservationState::Unavailable {
                        reason: crate::IssueKind::ObservationGap
                    }
        )));

        // Release discovery and confirm it settles cleanly to Ready + Stale + Unavailable.
        controls.gate(TestPoint::AfterRootDirectory).release();
        let settled = wait_until_settled(&opened);
        assert_eq!(settled.phase, crate::LifecyclePhase::Ready);
        assert_eq!(settled.coverage, crate::Coverage::Complete);
        assert_eq!(settled.freshness, crate::Freshness::Stale);
        assert_eq!(
            settled.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ObservationGap }
        );
        opened.close().expect("clean close");
    }

    /// Recoverable observer loss while `Watching` transitions to `Ready` (never `Failed`),
    /// keeps `ObservationState::Unavailable` durable across manual `refresh()` and issue-ring
    /// eviction, stops watching later edits, and closes cleanly (A11).
    #[cfg(feature = "watch")]
    #[test]
    fn observer_loss_while_watching_survives_refresh_and_issue_ring_eviction() {
        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("scripts");
        std::fs::write(root.path().join("seed.txt"), b"seed").expect("seed");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");

        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted");
        let watching = wait_until_phase(&opened, crate::LifecyclePhase::Watching);
        assert_eq!(watching.observation, crate::ObservationState::Active);
        let before = opened.read(crate::ReadRequest::default()).expect("watching state");

        // Kill the watch backend after Watching is active.
        controls.stop_observation_backend();
        wait_for_worker_exit(&opened, "observation");

        let poll = opened
            .changes(crate::ChangeRequest::new(before.change_cursor, std::time::Duration::ZERO))
            .expect("loss transition poll");
        assert_eq!(poll.state.phase, crate::LifecyclePhase::Ready);
        assert_eq!(poll.state.freshness, crate::Freshness::Stale);
        assert_eq!(
            poll.state.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ObservationGap }
        );
        let crate::ChangeOutcome::Changes { commits, .. } = poll.outcome else {
            panic!("expected loss commit, got {:?}", poll.outcome);
        };
        assert_eq!(commits.len(), 1);

        // Manual refresh makes freshness Fresh, yet ObservationState stays Unavailable.
        let receipt = opened.refresh(&[crate::EntryPath::native("")]).expect("refresh");
        assert_eq!(receipt.state.phase, crate::LifecyclePhase::Ready);
        assert_eq!(receipt.state.freshness, crate::Freshness::Fresh);
        assert_eq!(
            receipt.state.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ObservationGap }
        );

        // Evict the bounded issue ring with > MAX_RETAINED_ISSUES distinct issues; durable
        // ObservationState::Unavailable must survive completely intact.
        let flooding: Vec<crate::Issue> = (0..=crate::MAX_RETAINED_ISSUES + 4)
            .map(|i| crate::Issue {
                kind: crate::IssueKind::Permission,
                path: Some(PathBuf::from(format!("dir-{i:03}"))),
                message: format!("permission denied on dir-{i:03}"),
                os_error: None,
            })
            .collect();
        opened
            .state
            .index
            .transition_observation(crate::index::ObservationTransition::Unreadable {
                issues: flooding,
                omitted: 0,
            })
            .expect("flood issue ring");
        let after_eviction = opened.read(crate::ReadRequest::default()).expect("after eviction");
        assert!(after_eviction.state.issues.omitted > 0);
        assert_eq!(
            after_eviction.state.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ObservationGap }
        );

        // An edit after refresh is not observed because the dead watcher was torn down.
        std::fs::write(root.path().join("unobserved.txt"), b"x").expect("unobserved");
        let idle = opened
            .changes(crate::ChangeRequest::new(
                after_eviction.change_cursor,
                std::time::Duration::from_millis(30),
            ))
            .expect("idle poll");
        assert!(matches!(idle.outcome, crate::ChangeOutcome::Idle));

        // Concurrent close() from two clones succeeds cleanly.
        let clone = opened.clone();
        let handle = thread::spawn(move || clone.close());
        opened.close().expect("primary close");
        handle.join().expect("join clone").expect("clone close");
    }

    /// Invalid open-time watch configuration remains fatal (not degraded) (A11).
    #[cfg(feature = "watch")]
    #[test]
    fn invalid_watch_configuration_remains_fatal_at_open() {
        let root = tempfile::tempdir().expect("temp root");
        // Invalid WatchConfig bounds fail open fatally on every platform.
        let bad_config = OpenOptions {
            observation: Some(crate::watch::WatchConfig {
                event_capacity: 0,
                ..crate::watch::WatchConfig::default()
            }),
            ..OpenOptions::default()
        };
        let err =
            open_fixture(root.path(), bad_config).expect_err("invalid watch config must fail");
        assert!(matches!(err, Error::UnsupportedScanConfig(_)), "{err:?}");

        // Narrowed scan scope that observation cannot honor fails open fatally on every platform.
        let bad_scope = OpenOptions {
            one_filesystem: true,
            observation: Some(crate::watch::WatchConfig::default()),
            ..OpenOptions::default()
        };
        let err = open_fixture(root.path(), bad_scope).expect_err("invalid watch scope must fail");
        #[cfg(unix)]
        assert!(matches!(err, Error::UnsupportedScanConfig(_)), "{err:?}");
        #[cfg(not(unix))]
        assert!(
            matches!(
                err,
                Error::InvalidRequest(crate::query::RequestError::ScopeUnsupported {
                    axis: crate::query::ScopeAxis::OneFilesystem,
                    ..
                })
            ),
            "{err:?}"
        );
    }

    /// A report walk held in its off-lock pinned phase never blocks concurrent commits,
    /// point lookups, flat/tree pages, or change polls, and stays coherent at its pinned
    /// version (`fdu-p7q1`, `A4`).
    #[test]
    fn pinned_report_walk_does_not_block_commits_lookups_or_pages() {
        let controls = Arc::new(TestControls::default());
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("a.rs"), b"fn a() {}").expect("a");
        std::fs::write(root.path().join("b.rs"), b"fn b() {}").expect("b");
        let opened =
            OpenedIndex::open_for_test(root.path(), OpenOptions::default(), Arc::clone(&controls))
                .expect("open");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);
        let v1 = opened.read(crate::ReadRequest::default()).expect("v1 state").version;

        controls.gate(TestPoint::DuringPinnedReportWalk).arm();
        let reader = opened.clone();
        let report_handle = thread::spawn(move || {
            reader.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![
                            crate::query::ViewSpec::Summary,
                            crate::query::ViewSpec::Tree,
                            crate::query::ViewSpec::Files,
                        ],
                        ..crate::query::Query::default()
                    },
                    now: std::time::SystemTime::now(),
                    max_work: crate::MAX_PAGE_WORK,
                })],
                ..crate::ReadRequest::default()
            })
        });
        controls.gate(TestPoint::DuringPinnedReportWalk).wait_reached();
        assert_eq!(opened.state.index.pin_stats().expect("stats").active_pins, 1);

        // While the report is paused in its pinned walk, commits, lookups, and pages MUST finish!
        std::fs::write(root.path().join("c.rs"), b"fn c() {}").expect("c");
        let receipt = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("c.rs"))])
            .expect("refresh while pinned");
        assert_eq!(receipt.accepted, [PathBuf::from("c.rs")]);
        assert!(receipt.version.sequence > v1.sequence);

        let live_read = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::lookup(Path::new("c.rs")),
                    crate::ReadProjection::Flat {
                        filter: crate::query::Filter::default(),
                        shape: crate::RowShape::Compact,
                        page: crate::PageRequest { limit: 16, max_work: crate::MAX_PAGE_WORK },
                    },
                ],
                ..crate::ReadRequest::default()
            })
            .expect("lookup + flat while report pinned");
        assert!(matches!(
            live_read.results[0],
            crate::ProjectionResult::Lookup(crate::Knowledge::Present(_))
        ));
        assert_eq!(live_read.version, receipt.version);

        // Release the pinned report walk -> must answer coherently at V1 (2 files, no c.rs).
        controls.gate(TestPoint::DuringPinnedReportWalk).release();
        let pinned_response = report_handle.join().expect("join report").expect("pinned report");
        assert_eq!(pinned_response.version, v1);
        let crate::ProjectionResult::Report(report) = &pinned_response.results[0] else {
            panic!("expected report");
        };
        let crate::query::Section::Summary(summary) = &report.sections[0] else {
            panic!("expected summary");
        };
        assert_eq!(summary.files, 2, "pinned report saw V1, not concurrent V2");

        let stats = opened.state.index.pin_stats().expect("stats");
        assert_eq!(stats.active_pins, 0);
        assert!(stats.cow_forks > 0);
        opened.close().expect("close");
    }

    /// Mixed page + lookup + report requests answer from ONE exact `EngineVersion` even when
    /// commits land during the off-lock report walk, and late report errors roll back
    /// continuations cleanly (`fdu-p7q1`, `A4`).
    #[test]
    fn mixed_page_lookup_and_report_share_one_coherent_version_and_rollback_continuations() {
        let controls = Arc::new(TestControls::default());
        let root = tempfile::tempdir().expect("temp root");
        for i in 0..10 {
            std::fs::write(root.path().join(format!("f{i:02}.txt")), b"hello").expect("file");
        }
        let opened =
            OpenedIndex::open_for_test(root.path(), OpenOptions::default(), Arc::clone(&controls))
                .expect("open");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);
        let v1 = opened.read(crate::ReadRequest::default()).expect("v1").version;

        controls.gate(TestPoint::DuringPinnedReportWalk).arm();
        let reader = opened.clone();
        let mixed_handle = thread::spawn(move || {
            reader.read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::lookup(Path::new("f00.txt")),
                    crate::ReadProjection::Flat {
                        filter: crate::query::Filter::default(),
                        shape: crate::RowShape::Compact,
                        page: crate::PageRequest { limit: 3, max_work: crate::MAX_PAGE_WORK },
                    },
                    crate::ReadProjection::Flat {
                        filter: crate::query::Filter::default(),
                        shape: crate::RowShape::Compact,
                        page: crate::PageRequest { limit: 3, max_work: crate::MAX_PAGE_WORK },
                    },
                    crate::ReadProjection::Report(crate::ReportRequest {
                        query: crate::query::Query {
                            views: vec![crate::query::ViewSpec::Summary],
                            ..crate::query::Query::default()
                        },
                        now: std::time::SystemTime::now(),
                        max_work: crate::MAX_PAGE_WORK,
                    }),
                ],
                ..crate::ReadRequest::default()
            })
        });
        controls.gate(TestPoint::DuringPinnedReportWalk).wait_reached();

        // Commit a new file while the mixed request's report runs off-lock.
        std::fs::write(root.path().join("zzz_late.txt"), b"late").expect("late");
        opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("zzz_late.txt"))])
            .expect("refresh");
        controls.gate(TestPoint::DuringPinnedReportWalk).release();

        let response = mixed_handle.join().expect("join").expect("mixed read");
        assert_eq!(response.version, v1);
        assert!(matches!(
            response.results[0],
            crate::ProjectionResult::Lookup(crate::Knowledge::Present(_))
        ));
        let crate::ProjectionResult::Flat(page_a) = &response.results[1] else {
            panic!("expected flat page a");
        };
        assert_eq!(page_a.first_version, v1);
        assert_eq!(page_a.page_version, v1);
        let token_a = page_a.next.expect("continuation token a");
        let crate::ProjectionResult::Flat(page_b) = &response.results[2] else {
            panic!("expected flat page b");
        };
        let token_b = page_b.next.expect("continuation token b");
        let crate::ProjectionResult::Report(report) = &response.results[3] else {
            panic!("expected report");
        };
        let crate::query::Section::Summary(summary) = &report.sections[0] else {
            panic!("expected summary");
        };
        assert_eq!(summary.files, 10, "report and pages agreed on V1 (10 files)");

        // Exercise real post-`validate_request` ContinuationTxn rollback (`A5`):
        // Projection 0 stages a new Flat continuation, Projection 1 consumes `token_a`
        // under `Resume` and stages a successor, Projection 2 stashes a valid Report (pin
        // lease already acquired!), and Projection 3 fails inside `read_with` because
        // `token_b` is stale under `ContinuePolicy::Fail`.
        let before_count = opened.state.continuations.lock().expect("lock").len();
        let err = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::Flat {
                        filter: crate::query::Filter::default(),
                        shape: crate::RowShape::Compact,
                        page: crate::PageRequest { limit: 2, max_work: crate::MAX_PAGE_WORK },
                    },
                    crate::ReadProjection::continue_with_policy(
                        token_a,
                        crate::PageRequest { limit: 3, max_work: crate::MAX_PAGE_WORK },
                        crate::ContinuePolicy::Resume,
                    ),
                    crate::ReadProjection::Report(crate::ReportRequest {
                        query: crate::query::Query {
                            views: vec![crate::query::ViewSpec::Summary],
                            ..crate::query::Query::default()
                        },
                        now: std::time::SystemTime::now(),
                        max_work: crate::MAX_PAGE_WORK,
                    }),
                    crate::ReadProjection::continue_with_policy(
                        token_b,
                        crate::PageRequest { limit: 3, max_work: crate::MAX_PAGE_WORK },
                        crate::ContinuePolicy::Fail,
                    ),
                ],
                ..crate::ReadRequest::default()
            })
            .expect_err("stale Fail continuation must fail post-validation");
        assert!(matches!(err, Error::ContinuationStale { .. }), "{err:?}");

        // Neither staged continuation committed, both consumed tokens were restored, and
        // the acquired pin lease dropped back to 0!
        assert_eq!(opened.state.continuations.lock().expect("lock").len(), before_count);
        assert_eq!(opened.state.index.pin_stats().expect("stats").active_pins, 0);

        let resumed = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::continue_with_policy(
                        token_a,
                        crate::PageRequest { limit: 3, max_work: crate::MAX_PAGE_WORK },
                        crate::ContinuePolicy::Resume,
                    ),
                    crate::ReadProjection::continue_with_policy(
                        token_b,
                        crate::PageRequest { limit: 3, max_work: crate::MAX_PAGE_WORK },
                        crate::ContinuePolicy::Resume,
                    ),
                ],
                ..crate::ReadRequest::default()
            })
            .expect("both rolled-back continuations still resume");
        assert!(matches!(resumed.results[0], crate::ProjectionResult::Flat(_)));
        assert!(matches!(resumed.results[1], crate::ProjectionResult::Flat(_)));
        opened.close().expect("close");
    }

    /// Regression for `B3`: `subtree`-scoped `volumes` reports price the full-index
    /// passes that `observe_pinned_capacity` and `query_volumes::devices` actually walk,
    /// so `rows_visited <= max_work` always holds.
    #[test]
    fn subtree_scoped_volumes_report_respects_max_work() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::create_dir(root.path().join("sub")).expect("sub");
        std::fs::create_dir(root.path().join("big")).expect("big");
        for i in 0..5 {
            std::fs::write(root.path().join(format!("sub/s{i}.txt")), b"sub").expect("sub file");
        }
        for i in 0..100 {
            std::fs::write(root.path().join(format!("big/b{i:03}.txt")), b"big").expect("big file");
        }
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("open");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);

        let make_req = |max_work: u64| crate::ReadRequest {
            projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                query: crate::query::Query {
                    views: vec![crate::query::ViewSpec::Volumes, crate::query::ViewSpec::Files],
                    selection: crate::query::Selection {
                        filter: crate::query::Filter {
                            subtree: Some(crate::query::SubtreeScope::new(
                                crate::EntryPath::native("sub"),
                            )),
                            ..crate::query::Filter::default()
                        },
                        ..crate::query::Selection::default()
                    },
                    ..crate::query::Query::default()
                },
                now: std::time::SystemTime::now(),
                max_work,
            })],
            ..crate::ReadRequest::default()
        };

        // 107 non-root entries exist; max_work = 20 must refuse pre-walk with 0 rows visited.
        let refused = opened.read(make_req(20)).expect("refused read");
        assert!(
            matches!(
                refused.results[0],
                crate::ProjectionResult::Limit(crate::QueryLimit {
                    max_work: 20,
                    rows_visited: 0,
                    ..
                })
            ),
            "{:?}",
            refused.results[0]
        );
        assert_eq!(refused.work.rows_visited, 0);

        // Generous allowance succeeds and charges the full-index volumes passes honestly.
        let ok = opened.read(make_req(500)).expect("allowed read");
        assert!(matches!(ok.results[0], crate::ProjectionResult::Report(_)));
        assert!(ok.work.rows_visited >= 107, "must price full-index volumes pass: {:?}", ok.work);
        assert!(ok.work.rows_visited <= 500);
        opened.close().expect("close");
    }

    /// `fdu-5ao5` + Review D4: one-filesystem root charges 0 capacity-pass rows, and a
    /// mixed request containing several `volumes` reports observes capacity once off-lock
    /// at the read's exact pinned version with exact `rows_visited` accounting.
    #[test]
    fn volumes_capacity_pass_and_review_d4_one_filesystem_and_mixed_multi_report() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("a.bin"), b"1234").expect("a");
        std::fs::write(root.path().join("b.bin"), b"5678").expect("b");

        // 1. Mixed request with TWO `volumes` reports + a Lookup on default root (2 entries).
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("open");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);
        let volumes_req = || {
            crate::ReadProjection::Report(crate::ReportRequest {
                query: crate::query::Query {
                    views: vec![crate::query::ViewSpec::Volumes],
                    ..crate::query::Query::default()
                },
                now: std::time::SystemTime::now(),
                max_work: crate::MAX_PAGE_WORK,
            })
        };
        let multi = opened
            .read(crate::ReadRequest {
                projections: vec![
                    crate::ReadProjection::lookup(Path::new("a.bin")),
                    volumes_req(),
                    volumes_req(),
                ],
                ..crate::ReadRequest::default()
            })
            .expect("mixed multi-report volumes");
        assert!(matches!(
            multi.results[0],
            crate::ProjectionResult::Lookup(crate::Knowledge::Present(_))
        ));
        assert!(matches!(multi.results[1], crate::ProjectionResult::Report(_)));
        assert!(matches!(multi.results[2], crate::ProjectionResult::Report(_)));
        // Lookup("a.bin") charges 2 rows (root + a.bin) + 2 reports * (2 entries * 2 passes) = 10.
        assert_eq!(multi.work.rows_visited, 10);

        // Pre-walk refusal reports rows_visited == 0 (never ran the capacity pass).
        let refused = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![crate::query::ViewSpec::Volumes],
                        ..crate::query::Query::default()
                    },
                    now: std::time::SystemTime::now(),
                    max_work: 3, // needs 4 (2 entries * 2 passes)
                })],
                ..crate::ReadRequest::default()
            })
            .expect("pre-walk refused");
        assert!(matches!(
            refused.results[0],
            crate::ProjectionResult::Limit(crate::QueryLimit { rows_visited: 0, .. })
        ));
        assert_eq!(refused.work.rows_visited, 0);
        opened.close().expect("close");

        // 2. Review D4: one-filesystem root makes no capacity pass (1 pass = 2 rows total).
        #[cfg(unix)]
        {
            let one_fs = open_fixture(
                root.path(),
                OpenOptions { one_filesystem: true, ..OpenOptions::default() },
            )
            .expect("open one_fs");
            assert_eq!(wait_until_settled(&one_fs).phase, crate::LifecyclePhase::Ready);
            let resp = one_fs
                .read(crate::ReadRequest {
                    projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                        query: crate::query::Query {
                            views: vec![crate::query::ViewSpec::Volumes],
                            ..crate::query::Query::default()
                        },
                        now: std::time::SystemTime::now(),
                        max_work: 2, // exact fit for 1 pass (0 capacity pass rows!)
                    })],
                    ..crate::ReadRequest::default()
                })
                .expect("one-fs volumes report");
            assert!(matches!(resp.results[0], crate::ProjectionResult::Report(_)));
            assert_eq!(resp.work.rows_visited, 2);
            one_fs.close().expect("close one_fs");
        }
    }

    /// Stalled capacity I/O never blocks writers or deadlocks `close()`, and `close()`
    /// wakes readers waiting on `max_concurrent_pins` immediately (`A4`, `B2`).
    #[test]
    fn stalled_capacity_io_and_pinned_walk_never_block_concurrent_close_or_writer_cancellation() {
        let controls = Arc::new(TestControls::default());
        controls.set_max_concurrent_pins(1);
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join("a.bin"), b"1234").expect("a");
        let opened =
            OpenedIndex::open_for_test(root.path(), OpenOptions::default(), Arc::clone(&controls))
                .expect("open");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);

        // Stall a Volumes report inside off-lock capacity I/O (holding the 1 pin lease).
        controls.gate(TestPoint::DuringCapacityObservation).arm();
        let reader = opened.clone();
        let report = thread::spawn(move || {
            reader.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![crate::query::ViewSpec::Volumes],
                        ..crate::query::Query::default()
                    },
                    now: std::time::SystemTime::now(),
                    max_work: crate::MAX_PAGE_WORK,
                })],
                ..crate::ReadRequest::default()
            })
        });
        controls.gate(TestPoint::DuringCapacityObservation).wait_reached();

        // A concurrent refresh writer completes immediately without waiting on stalled I/O!
        std::fs::write(root.path().join("b.bin"), b"5678").expect("b");
        let receipt = opened
            .refresh(&[crate::EntryPath::Native(PathBuf::from("b.bin"))])
            .expect("writer never blocks behind stalled capacity I/O");
        assert_eq!(receipt.accepted, [PathBuf::from("b.bin")]);

        // Start a second Report reader (blocked on max_concurrent_pins = 1).
        let reader2 = opened.clone();
        let blocked_reader = thread::spawn(move || {
            reader2.read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![crate::query::ViewSpec::Summary],
                        ..crate::query::Query::default()
                    },
                    now: std::time::SystemTime::now(),
                    max_work: crate::MAX_PAGE_WORK,
                })],
                ..crate::ReadRequest::default()
            })
        });

        let deadline = std::time::Instant::now() + TEST_GATE_TIMEOUT;
        while opened.state.index.pin_stats().expect("stats").pin_waits == 0 {
            assert!(std::time::Instant::now() < deadline, "2nd reader did not block on pin cap");
            thread::sleep(std::time::Duration::from_millis(5));
        }

        // close() MUST complete promptly without waiting on stalled capacity I/O!
        let (close_tx, close_rx) = std::sync::mpsc::channel();
        let closer = opened.clone();
        let close_thread = thread::spawn(move || {
            let _ = close_tx.send(closer.close());
        });
        close_rx
            .recv_timeout(TEST_GATE_TIMEOUT)
            .expect("close completed while capacity I/O stalled")
            .expect("clean close");
        close_thread.join().expect("close join");

        // Blocked second reader woke immediately with OpenedIndexClosed.
        let r2 = blocked_reader.join().expect("r2 join");
        assert!(matches!(r2, Err(Error::OpenedIndexClosed)), "{r2:?}");

        // Release stalled capacity I/O -> original pinned reader finishes and frees pin.
        controls.gate(TestPoint::DuringCapacityObservation).release();
        let _ = report.join().expect("report join");
        let final_stats = opened.state.index.pin_stats().expect("stats");
        assert_eq!(final_stats.active_pins, 0);
    }

    /// Stress test (`A4`, `C3`): genuinely wide root (2,048 direct files in root + 16 nested
    /// directories with long names and `.gitignore`), 3 concurrent threads looping heavy
    /// filtered reports while a writer commits 40 mutations and a lookup thread loops.
    /// Verifies zero panics/deadlocks, active lookup progress, and exact final convergence.
    #[test]
    fn pinned_reads_stress_wide_root_concurrent_reports_writes_and_lookups() {
        let root = tempfile::tempdir().expect("temp root");
        std::fs::write(root.path().join(".gitignore"), b"*.tmp\n").expect("gitignore");
        for w in 0..2_048 {
            std::fs::write(root.path().join(format!("root_wide_{w:04}.txt")), b"wide")
                .expect("wide root file");
        }
        for d in 0..16 {
            let dir = root.path().join(format!("dir_{d:02}"));
            std::fs::create_dir(&dir).expect("dir");
            for f in 0..32 {
                std::fs::write(
                    dir.join(format!("file_{f:03}_{}.rs", "name".repeat(8))),
                    format!("// content {d}-{f}\n"),
                )
                .expect("file");
            }
        }
        let opened = open_fixture(root.path(), OpenOptions::default()).expect("open");
        assert_eq!(wait_until_settled(&opened).phase, crate::LifecyclePhase::Ready);

        let stop = Arc::new(AtomicBool::new(false));
        let mut readers = Vec::new();
        for _ in 0..3 {
            let reader = opened.clone();
            let stop_flag = Arc::clone(&stop);
            readers.push(thread::spawn(move || {
                let mut completed = 0_u64;
                while !stop_flag.load(Ordering::Acquire) {
                    let resp = reader
                        .read(crate::ReadRequest {
                            projections: vec![
                                crate::ReadProjection::Flat {
                                    filter: crate::query::Filter {
                                        kinds: vec![crate::EntryKind::File],
                                        ..crate::query::Filter::default()
                                    },
                                    shape: crate::RowShape::Compact,
                                    page: crate::PageRequest {
                                        limit: 64,
                                        max_work: crate::MAX_PAGE_WORK,
                                    },
                                },
                                crate::ReadProjection::Report(crate::ReportRequest {
                                    query: crate::query::Query {
                                        views: vec![
                                            crate::query::ViewSpec::Tree,
                                            crate::query::ViewSpec::Recent,
                                            crate::query::ViewSpec::Summary,
                                        ],
                                        selection: crate::query::Selection {
                                            filter: crate::query::Filter {
                                                include: vec![
                                                    crate::query::Pattern::parse("**/*.rs")
                                                        .expect("pattern"),
                                                ],
                                                ..crate::query::Filter::default()
                                            },
                                            ..crate::query::Selection::default()
                                        },
                                        ..crate::query::Query::default()
                                    },
                                    now: std::time::SystemTime::now(),
                                    max_work: crate::MAX_PAGE_WORK,
                                }),
                            ],
                            ..crate::ReadRequest::default()
                        })
                        .expect("concurrent mixed flat + report read");
                    assert!(matches!(resp.results[0], crate::ProjectionResult::Flat(_)));
                    assert!(matches!(resp.results[1], crate::ProjectionResult::Report(_)));
                    completed += 1;
                }
                completed
            }));
        }

        let lookup_reader = opened.clone();
        let lookup_stop = Arc::clone(&stop);
        let lookups = thread::spawn(move || {
            let mut count = 0_u64;
            let mut max_us = 0_u128;
            while !lookup_stop.load(Ordering::Acquire) || count < 100 {
                let start = std::time::Instant::now();
                let resp = lookup_reader
                    .read(crate::ReadRequest {
                        projections: vec![crate::ReadProjection::lookup(Path::new("dir_00"))],
                        ..crate::ReadRequest::default()
                    })
                    .expect("concurrent lookup");
                let elapsed = start.elapsed().as_micros();
                max_us = max_us.max(elapsed);
                assert!(matches!(
                    resp.results[0],
                    crate::ProjectionResult::Lookup(crate::Knowledge::Present(_))
                ));
                count += 1;
                if count >= 200 && lookup_stop.load(Ordering::Acquire) {
                    break;
                }
            }
            (count, max_us)
        });

        // Apply 40 live mutations across distinct chunks while reports & lookups loop!
        for step in 0..40 {
            let target = format!("dir_{:02}/mut_{step:02}.rs", step % 16);
            std::fs::write(root.path().join(&target), format!("// mut {step}")).expect("write");
            opened
                .refresh(&[crate::EntryPath::Native(PathBuf::from(target))])
                .expect("concurrent refresh");
        }

        stop.store(true, Ordering::Release);
        let total_reports: u64 = readers.into_iter().map(|h| h.join().expect("reader join")).sum();
        let (lookup_count, max_lookup_us) = lookups.join().expect("lookup join");
        assert!(total_reports > 0);
        assert!(lookup_count >= 100);
        assert!(
            max_lookup_us < 5_000_000,
            "concurrent point lookup stalled abnormally: {max_lookup_us} us"
        );

        // Final settled state matches exact expected file count (2048 + 512 + 40 + .gitignore = 2601).
        let final_resp = opened
            .read(crate::ReadRequest {
                projections: vec![crate::ReadProjection::Report(crate::ReportRequest {
                    query: crate::query::Query {
                        views: vec![crate::query::ViewSpec::Summary],
                        ..crate::query::Query::default()
                    },
                    now: std::time::SystemTime::now(),
                    max_work: crate::MAX_PAGE_WORK,
                })],
                ..crate::ReadRequest::default()
            })
            .expect("final summary");
        let crate::ProjectionResult::Report(report) = &final_resp.results[0] else {
            panic!("expected report");
        };
        let crate::query::Section::Summary(summary) = &report.sections[0] else {
            panic!("expected summary");
        };
        assert_eq!(summary.files, 2_601);

        let stats = opened.state.index.pin_stats().expect("stats");
        assert_eq!(stats.active_pins, 0);
        opened.close().expect("close");
    }

    /// A panicked `fdu-watch` background worker is fatal, never degraded to recoverable
    /// `Ready`: the root enters `LifecyclePhase::Failed` and `close()` surfaces the panic (`A1`, `B3`).
    #[cfg(feature = "watch")]
    #[test]
    fn watch_worker_panic_is_fatal_and_surfaces_on_close() {
        assert!(!is_recoverable_observation_error(&Error::WatchWorkerPanicked));

        let root = tempfile::tempdir().expect("temp root");
        let scripts = tempfile::tempdir().expect("scripts");
        std::fs::write(root.path().join("seed.txt"), b"seed").expect("seed");
        let script = scripts.path().join("events.script");
        std::fs::write(&script, b"").expect("script");

        let controls = Arc::new(TestControls::default());
        let opened = OpenedIndex::open_for_test(
            root.path(),
            scripted_options(&script),
            Arc::clone(&controls),
        )
        .expect("open scripted");
        let _ = wait_until_phase(&opened, crate::LifecyclePhase::Watching);

        controls.panic_observation_backend();
        wait_for_worker_exit(&opened, "observation");

        let after = opened.read(crate::ReadRequest::default()).expect("read after watch panic");
        assert_eq!(after.state.phase, crate::LifecyclePhase::Failed);
        assert_eq!(
            after.state.observation,
            crate::ObservationState::Unavailable { reason: crate::IssueKind::ProviderFailure }
        );
        let close_err = opened.close().expect_err("close must surface watch worker panic");
        assert!(
            matches!(
                &close_err,
                Error::OpenedWorkerFailed { worker, source }
                    if *worker == "observation" && matches!(source.as_ref(), Error::WatchWorkerPanicked)
            ),
            "{close_err:?}"
        );
    }
}
