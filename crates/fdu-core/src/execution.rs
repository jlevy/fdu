//! Planning and executing one-shot reports with the least retained state they require.
//!
//! The command surface stays composable: callers describe cache policy and a query, not
//! an implementation strategy.  This module derives that strategy.  Most reports need
//! the complete [`Index`](crate::Index), either because another view needs hierarchy or
//! paths, or because the cache must retain reusable state.  An unfiltered summary needs
//! only its aggregate values and, when it observes `.gitignore`, the ignored share of
//! them, so that one plan reduces the scan's observations directly and never builds an
//! index.  An unfiltered tree with a positive share threshold needs every directory but
//! only the files large enough to be shown, so that plan builds an index of those alone.

use std::path::Path;
use std::time::SystemTime;

use crate::query::{
    Delivery, NamedRoot, Report, ReportSource, Request, RootAliases, Roots, RootsRequest,
    SizeMetric, SortKey, SummaryPart, SummaryRow, TreeStatus, ViewSpec, read_indexes,
    read_indexes_with_row_measures, report_summary, summary_totals_fit,
};
use crate::{CachePolicy, EntryKind, Error, OpenPath, PendingSave, Progress, Result};

/// The minimum state a one-shot report plan retains while scanning.
///
/// This is deliberately a small closed set.  Add another tier only when a measured view
/// can be answered exactly from materially less state than an index; callers should not
/// have to select it themselves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RetainedState {
    /// One aggregate row; no path or hierarchy records survive the scan.
    ///
    /// A scan that observes control state keeps the control table and the few ignored
    /// directories that head an ignored subtree, which is all it needs to classify each
    /// entry as the index would ([`SummaryFold`]).
    Summary,
    /// A folded index: every directory, symlink, and other entry, but only the largest
    /// regular files, and only the reducers a tree reads.
    ///
    /// Every other file still counts in its directory's roll-ups, and in a folded tally
    /// that stands for the rows a share threshold would have omitted
    /// ([`Index::folded_children`](crate::Index)). Such an index answers its one tree
    /// report exactly and nothing else, so the plan that builds it reports from it and
    /// frees it: it is never returned, persisted, or mutated ([`Index::is_folded`]).
    Tree(TreeRetention),
    /// The complete reusable metadata index.
    FullIndex,
}

/// The inventory the one-shot consumer needs after the walk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InventoryRequirement {
    Report,
    Full,
}

/// What a folded index ([`RetainedState::Tree`]) keeps of the regular files it walks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TreeRetention {
    /// How many of the largest files it keeps as entries: at least as many as the share
    /// threshold can show as rows ([`ShareThreshold::admitted_parts_bound`]), since every
    /// file is a part of the root total the threshold measures it against.
    ///
    /// [`ShareThreshold::admitted_parts_bound`]: crate::query::ShareThreshold
    pub(crate) largest_files: u32,
    /// The metric the share threshold measures, which is the one that ranks them.
    pub(crate) size: SizeMetric,
}

impl TreeRetention {
    /// The most files a folded index keeps.
    ///
    /// Beyond this a request takes the full index. The bound is on the memory the kept
    /// files hold at once, each a heap slot with its name and attributes until the walk
    /// ends, and on the cost of ranking against them. It admits every share of at least
    /// `100 / 65,536` percent, about 0.0015%.
    pub(crate) const MAX_FILES: u32 = 65_536;

    /// The retention that answers `request` exactly, when a folded index can.
    ///
    /// That is when the tree projection is the report's only reader of the index: every
    /// requested view is a List or Tree rendered as a tree, whose rows [`report`] builds
    /// from roll-ups and direct children alone, never from a flat inventory or extension
    /// tallies; the selection filters nothing, so every row is measured against the
    /// root's maintained total; the scan retains its whole population; nothing is sorted
    /// by a content metric, and no row breaks its files down by type, which reads every
    /// file ([`crate::query::Selection::type_mix`]); and the share threshold is positive
    /// and admits at most [`Self::MAX_FILES`] rows. A files view is a flat inventory even
    /// where it renders as a tree, so it takes the index.
    fn for_request(request: &Request) -> Option<Self> {
        let query = &request.query;
        let tree_only = !query.views.is_empty()
            && query.views.iter().all(|view| {
                matches!(view, ViewSpec::List | ViewSpec::Tree) && query.tree_for(*view)
            });
        if !tree_only
            || !query.selection.is_unfiltered()
            || matches!(query.selection.sort, Some(SortKey::Metric(_)))
            || query.selection.type_mix.is_some()
            || request.basis.scope.population != crate::query::IgnoredEntries::Include
        {
            return None;
        }
        let largest_files = query
            .min_share_for()
            .admitted_parts_bound()
            .and_then(|bound| u32::try_from(bound).ok())
            .filter(|bound| *bound <= Self::MAX_FILES)?;
        Some(Self { largest_files, size: query.selection.size })
    }
}

/// The engine lifecycle that will deliver an answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// A single report may retain only an aggregate.
    OneShot,
    /// A reusable index returned to the caller.
    Retained,
    /// Verification of an index already held by the caller.
    Refresh,
    /// A continuing observation session.
    Watch,
    /// Progressive discovery and serving of an opened root.
    Opened,
}

/// Which persisted state execution may read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load {
    /// Start without a metadata snapshot.
    None,
    /// Attempt to restore a serving metadata snapshot.
    Snapshot,
}

/// Whether execution must verify the filesystem.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verify {
    /// Answer only from persisted facts, marked unverified.
    None,
    /// Observe the requested filesystem scope.
    Filesystem,
}

/// Whether an answer fulfills the caller's delivery contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutcomeClass {
    /// A complete answer, or a partial answer the caller explicitly accepts.
    Success,
    /// An incomplete answer the caller did not accept.
    Partial,
}

/// Validated policy shared by all engine execution routes.
#[derive(Clone, Debug)]
pub struct Plan {
    pub(crate) basis: crate::query::Basis,
    pub(crate) route: Route,
    pub(crate) retained: RetainedState,
    pub(crate) load: Load,
    pub(crate) verify: Verify,
    pub(crate) persist: bool,
    pub(crate) delivery: Delivery,
}

impl Plan {
    /// Classify the answer using the caller's partial-answer policy.
    pub fn outcome(&self, status: &TreeStatus) -> OutcomeClass {
        if status.complete || self.delivery.accept_partial {
            OutcomeClass::Success
        } else {
            OutcomeClass::Partial
        }
    }
    /// The semantic basis validated when the plan was constructed.
    pub fn basis(&self) -> &crate::query::Basis {
        &self.basis
    }
    /// The lifecycle this plan executes.
    pub const fn route(&self) -> Route {
        self.route
    }
    /// The persisted state this plan may read.
    pub const fn load(&self) -> Load {
        self.load
    }
    /// The verification this plan performs.
    pub const fn verify(&self) -> Verify {
        self.verify
    }
    /// Whether this plan may write the snapshot and its content sidecar.
    ///
    /// Each tier still writes only under its own rule (`Plan::writes`); this is the
    /// authorization those rules start from, and a caller deciding whether to warn that a
    /// run leaves nothing behind asks it here rather than of the policy, whose meaning
    /// under `Auto` depends on the route and the analysis.
    pub const fn persists(&self) -> bool {
        self.persist
    }
    /// The caller's operational choices after validation.
    pub fn delivery(&self) -> &Delivery {
        &self.delivery
    }
}

/// Stored tier declarations and restoration evidence presented to a plan.
pub(crate) struct StoreHeader<'a> {
    pub(crate) root: &'a std::path::Path,
    pub(crate) snapshot: crate::SnapshotIdentity,
    pub(crate) content: Option<&'a crate::ContentTierIdentity>,
    pub(crate) content_complete: bool,
}

/// Why persisted state cannot deliver a planned answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    Serve(crate::Serves),
    NoLocation,
    Missing,
    WrongRoot,
    WrongScope,
    IncompleteContent,
}

impl Plan {
    /// The one decision of whether stored state answers this plan's basis.
    ///
    /// Every route that reads a snapshot admits it here, warm and cache-only alike, and
    /// persistence asks the same question of the header on disk before it decides what an
    /// unchanged pass owes the store. The content arm applies only to a plan that verifies
    /// nothing, because a verifying route re-reads what its sidecar lacks.
    pub(crate) fn admit(
        &self,
        stored: Option<&StoreHeader<'_>>,
        basis: &crate::query::Basis,
    ) -> Admission {
        if self.delivery.cache_path.is_none() {
            return Admission::NoLocation;
        }
        let Some(stored) = stored else {
            return Admission::Missing;
        };
        if stored.root != basis.root {
            return Admission::WrongRoot;
        }
        let relation = crate::serves_snapshot(stored.snapshot, basis.scope.snapshot_identity());
        if relation == crate::Serves::Refuse {
            return Admission::WrongScope;
        }
        if self.verify == Verify::None && basis.content.is_enabled() {
            let wanted = crate::ContentTierIdentity::for_request(
                basis.scope.snapshot_identity().entries,
                basis.content,
            );
            if !stored.content_complete
                || stored.content.and_then(|identity| wanted.admit(identity)).is_none()
            {
                return Admission::IncompleteContent;
            }
        }
        Admission::Serve(relation)
    }
}

/// Facts observed by execution, independent of the route that observed them.
#[derive(Clone, Copy, Debug)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct RunFacts {
    pub(crate) entries_verified: bool,
    pub(crate) entries_changed: bool,
    pub(crate) content_changed: bool,
    pub(crate) content_requested: bool,
    pub(crate) projected: bool,
    pub(crate) paired_entries: bool,
}

/// Artifacts the plan authorizes its executor to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SaveTargets {
    pub(crate) metadata: bool,
    pub(crate) content: bool,
}

impl SaveTargets {
    pub(crate) const fn none(self) -> bool {
        !self.metadata && !self.content
    }
}

impl Plan {
    pub(crate) fn writes(&self, run: RunFacts) -> SaveTargets {
        let allowed = self.persist && self.delivery.cache_path.is_some();
        SaveTargets {
            metadata: allowed && run.entries_verified && run.entries_changed && !run.projected,
            content: allowed
                && run.content_requested
                && run.content_changed
                && (run.entries_verified || run.paired_entries),
        }
    }
}

/// Operational work behind one one-shot report.
///
/// This is deliberately separate from [`Report`]: it is transient CLI telemetry, not
/// part of the stable machine-report schema or the pure query result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PerformanceSummary {
    /// Regular files whose metadata was observed during this run.
    pub walked_files: u64,
    /// Apparent bytes represented by those walked files.
    pub walked_bytes: u64,
    /// Allocated bytes of those walked files, the figure to show beside an answer
    /// measured in allocated bytes.
    pub walked_allocated: u64,
    /// Fresh content-analysis candidates processed.
    pub fresh_files: u64,
    /// Bytes actually returned by fresh content reads.
    pub bytes_read: u64,
    /// Wall time spent processing fresh analysis candidates.
    pub analysis_ns: u64,
    /// Content-analysis records restored from the sidecar.
    pub cached_files: u64,
    /// Apparent bytes represented by restored content records.
    pub cached_bytes: u64,
    /// Metadata cache tier used for this report.
    pub source: ReportSource,
}

impl Default for PerformanceSummary {
    fn default() -> Self {
        Self {
            walked_files: 0,
            walked_bytes: 0,
            walked_allocated: 0,
            fresh_files: 0,
            bytes_read: 0,
            analysis_ns: 0,
            cached_files: 0,
            cached_bytes: 0,
            source: ReportSource::ColdScan,
        }
    }
}

impl PerformanceSummary {
    /// Total metadata throughput over the same elapsed sample as the report duration.
    /// GiB/s represents walked size, not storage read bandwidth.
    pub fn total_throughput(
        self,
        elapsed: std::time::Duration,
        size: crate::query::SizeMetric,
    ) -> String {
        let bytes = match size {
            crate::query::SizeMetric::Apparent => self.walked_bytes,
            crate::query::SizeMetric::Allocated => self.walked_allocated,
        };
        throughput_rates(self.walked_files, bytes, elapsed).map_or_else(
            || "throughput unavailable".to_owned(),
            |(files, gib)| format!("{files} files/s ({gib} GiB/s)"),
        )
    }

    /// The work of several roots' runs as one: the counts and times add, and the source is
    /// the weakest any root took, as a report's provenance takes it.
    ///
    /// A surface naming each root's tier reads them from the parts, since one tier cannot
    /// say that one root was walked and another served from its snapshot.
    pub fn sum(parts: &[Self]) -> Self {
        parts.iter().fold(Self::default(), |sum, part| Self {
            walked_files: sum.walked_files.saturating_add(part.walked_files),
            walked_bytes: sum.walked_bytes.saturating_add(part.walked_bytes),
            walked_allocated: sum.walked_allocated.saturating_add(part.walked_allocated),
            fresh_files: sum.fresh_files.saturating_add(part.fresh_files),
            bytes_read: sum.bytes_read.saturating_add(part.bytes_read),
            analysis_ns: sum.analysis_ns.saturating_add(part.analysis_ns),
            cached_files: sum.cached_files.saturating_add(part.cached_files),
            cached_bytes: sum.cached_bytes.saturating_add(part.cached_bytes),
            source: sum.source.weaker(part.source),
        })
    }

    fn from_open_report(report: &crate::OpenReport) -> Self {
        let analysis = report.analysis.unwrap_or_default();
        Self {
            walked_files: report.scan.files_walked,
            walked_bytes: report.scan.bytes_walked,
            walked_allocated: report.scan.allocated_walked,
            fresh_files: analysis.candidates,
            bytes_read: analysis.bytes_read,
            analysis_ns: analysis.elapsed_ns,
            cached_files: report.content_cache.hits,
            cached_bytes: report.content_cache.bytes,
            source: match report.path_taken {
                OpenPath::ColdScan => ReportSource::ColdScan,
                OpenPath::WarmRevalidate => ReportSource::WarmRevalidate,
                OpenPath::CacheOnly => ReportSource::CacheOnly,
            },
        }
    }
}

/// Cumulative walk rates over one actual elapsed sample. The byte rate is binary GiB/s,
/// rounded to three decimals; the grouped file rate counts complete files per second.
/// Returns `(files_per_second, gib_per_second)` without unit labels, or `None` when
/// elapsed time is zero. Neither rate estimates storage read bandwidth.
pub fn throughput_rates(
    files: u64,
    bytes: u64,
    elapsed: std::time::Duration,
) -> Option<(String, String)> {
    let ns = elapsed.as_nanos();
    if ns == 0 {
        return None;
    }
    let files_per_second = u128::from(files) * 1_000_000_000 / ns;
    let gib_denominator = ns * (1_u128 << 30);
    let gib_thousandths =
        (u128::from(bytes) * 1_000_000_000 * 1_000 + gib_denominator / 2) / gib_denominator;
    Some((
        crate::report_format::human_count_u128(files_per_second),
        format!("{}.{:03}", gib_thousandths / 1_000, gib_thousandths % 1_000),
    ))
}

/// Validate a request and derive the least-retention plan for its delivery and route.
///
/// A summary reducer is legal when no content analysis is requested, the sole requested
/// view is an unfiltered summary, the scan retains its whole population, and the policy
/// does not require the snapshot to participate.  [`crate::open`] and live sessions still
/// promise an index and therefore always plan full retention. Any future requirement the
/// compact tier cannot prove falls closed to `RetainedState::FullIndex`.
///
/// Control observation is the caller's decision, not this planner's: a report's rows carry
/// the ignored share of every size they show (fdu-elnn), so a scan that reads `.gitignore`
/// displays what it paid for, and one that turned it off shows no share rather than a zero.
/// The summary reducer classifies each entry against the control table the index would
/// hold and folds the ignored share without retaining the entry (fdu-1ovb), so the default
/// `fdu --view summary` takes it as well. A narrowed population (`--ignored=exclude|only`)
/// is also a selection by ignored state, which `is_unfiltered` sends to the index; the
/// planner checks the scope's population as well rather than rest on validation pairing
/// the two.
///
/// The compact tier is not gated on the cache being unavailable, because for an
/// unfiltered metadata summary the snapshot cannot save the work the scan is doing.
/// Revalidating a loaded snapshot stats every entry anyway, so the reusable index and its
/// write are additive cost with nothing to amortise them: measured on Linux/ext4 over
/// 84,539 entries, the compact tier answered in 71 ms against 161 ms for a warm
/// revalidating `Auto` run, and even a no-scan stale answer cost 81 ms because
/// deserialisation is about as expensive per record as a warm walk.  A snapshot earns its
/// keep when it avoids expensive work — re-reading file bodies for content analysis, or a
/// cold filesystem walk — not when it merely mirrors a walk that still has to happen.
///
/// Two deliveries still require the index, for reasons that are about intent rather than
/// cost.  [`Delivery::stale_ok`] must answer from the snapshot without touching the tree,
/// so it has no scan to reduce.  [`CachePolicy::On`] is an explicit request to leave a
/// current snapshot, and honouring it means materialising the index that gets written —
/// though with no cache location configured, neither [`Delivery::cache_path`] nor
/// [`Delivery::cache_dir`], there is nothing to write, and the compact tier answers it
/// like any other summary. A delivery naming a cache directory plans as the one naming the
/// file that directory names for the root would.
///
/// A tree takes a folded index under the same route, policy, and analysis conditions,
/// when `TreeRetention::for_request` finds the tree projection is its only reader and
/// its share threshold bounds the rows it can show. Every directory is kept, since the
/// tree shows directories by their subtree totals; only files too small to be shown are
/// folded into their directory. The default `fdu PATH` is such a tree: at its 1% share
/// the index keeps at most a hundred files.
///
/// Persistence follows the same reasoning as the read.  Under [`CachePolicy::Auto`] a
/// one-shot metadata report writes nothing, because no later one-shot report reads what
/// it would store: on a million-entry Linux tree the write was 0.26 s of a 1.51 s default
/// run.  Content analysis writes, because its sidecar spares re-reading unchanged files
/// and is paired with the snapshot beside it; sessions, watches, and refreshes write,
/// because they are the later reader.
pub fn plan(
    request: &Request,
    delivery: &Delivery,
    route: Route,
) -> std::result::Result<Plan, crate::query::RequestError> {
    plan_with_inventory(request, delivery, route, InventoryRequirement::Report)
}

fn plan_with_inventory(
    request: &Request,
    delivery: &Delivery,
    route: Route,
    inventory: InventoryRequirement,
) -> std::result::Result<Plan, crate::query::RequestError> {
    request.validate()?;
    let mut normalized = delivery.clone();
    if route == Route::Watch {
        normalized.watch.get_or_insert_with(crate::query::WatchDelivery::default);
    }
    let delivery = &normalized;
    request.validate_delivery(delivery)?;
    if route == Route::Opened {
        if delivery.cache != CachePolicy::Off
            || delivery.watch.is_some()
            || request.basis.content.is_enabled()
        {
            return Err(crate::query::RequestError::DeliveryUnsupported {
                route: "opened",
                reason: "progressive discovery requires cache off, no content analyzers, and observation configured through OpenOptions",
            });
        }
        // An opened root runs one breadth-first producer and publishes coverage as state
        // rather than as one answer, so these fields have no effect there. Refused rather
        // than dropped: a delivery the route accepts is one it executes.
        if delivery.workers.scan.is_some()
            || delivery.order != crate::ScanOrder::default()
            || delivery.accept_partial
        {
            return Err(crate::query::RequestError::DeliveryUnsupported {
                route: "opened",
                reason: "progressive discovery schedules one breadth-first producer and reports coverage as state, so it takes no scan worker count, traversal order, or partial-answer acceptance",
            });
        }
    }
    if route == Route::Refresh && delivery.stale_ok {
        return Err(crate::query::RequestError::DeliveryUnsupported {
            route: "refresh",
            reason: "a stale answer cannot verify filesystem state",
        });
    }
    let analysis_requested = request.basis.content.is_enabled();
    let summary_is_sufficient = request.query.views.as_slice() == [ViewSpec::Summary]
        && request.query.selection.is_unfiltered()
        && request.basis.scope.population == crate::query::IgnoredEntries::Include;
    // A cache directory is a location as the file it names for this root is: a route
    // resolves it to that file before it executes ([`Delivery::for_root`]), and the plan
    // must describe the route that runs, not an uncached one (review D7 on #192).
    let cache_located = delivery.cache_path.is_some() || delivery.cache_dir.is_some();
    let policy_requires_index =
        delivery.stale_ok || (delivery.cache == CachePolicy::On && cache_located);
    // What a later request can reuse decides both directions. A one-shot metadata query
    // cannot amortize loading and reconciling a snapshot: both paths stat every entry. On
    // macOS/APFS (494,031 entries), warm revalidation cost 4.8 s versus 3.6 s cold. Nor
    // does a later one-shot metadata query read what it would write. Content avoids body
    // reads, and retained routes are their own later reader.
    let stored_state_pays = route != Route::OneShot || analysis_requested;
    let read_snapshot = delivery.stale_ok
        || match delivery.cache {
            CachePolicy::Off => false,
            CachePolicy::Auto | CachePolicy::On => stored_state_pays,
        };
    let persist = !delivery.stale_ok
        && match delivery.cache {
            CachePolicy::Off => false,
            CachePolicy::Auto => stored_state_pays,
            CachePolicy::On => true,
        };
    let may_reduce = inventory == InventoryRequirement::Report
        && route == Route::OneShot
        && !policy_requires_index
        && !analysis_requested;
    let retained = if !may_reduce {
        RetainedState::FullIndex
    } else if summary_is_sufficient {
        RetainedState::Summary
    } else if let Some(retention) = TreeRetention::for_request(request) {
        RetainedState::Tree(retention)
    } else {
        RetainedState::FullIndex
    };
    Ok(Plan {
        basis: request.basis.clone(),
        route,
        retained,
        load: if read_snapshot { Load::Snapshot } else { Load::None },
        verify: if delivery.stale_ok { Verify::None } else { Verify::Filesystem },
        persist,
        delivery: delivery.clone(),
    })
}

/// Execute a one-shot report, retaining the least state the request needs.
///
/// The returned report is complete as a value even while the optional save runs.  The
/// caller must join the handle before exit; dropping it also joins defensively.
///
/// This is the contract the command line has always run under, and until now the only way
/// to get it was to be the command line. `open` takes the session path: it retains an
/// index and writes a snapshot, which is right for a caller asking many questions and
/// wrong for one asking a single question -- an unfiltered summary is answered by a
/// transient tier that retains no index, and writing a snapshot for it caches state the
/// walk did not save. A Python caller therefore left
/// cache state on a tree that the same command would not have, which a later cache-only
/// read could see (fdu-4msv).
///
/// The report observes `.gitignore` control state as the request's
/// [`ScanConfig::read_controls`](crate::ScanConfig) says, on by default as for
/// [`crate::open`], so the two share one snapshot scope. Observing,
/// every tree, summary, extension, and file row carries its ignored share, and
/// [`Report::ignore_rules`](crate::query::Report::ignore_rules) names any file a control
/// limit refused, by the budget or by the line limit. Turned off, no `.gitignore` is
/// read, every share is `None`, and a selection by ignored state is refused with
/// [`Error::InvalidRequest`] before anything is scanned. Such a report reads a default
/// snapshot under every reading policy by constructing a requested-scope index from its
/// all-entry facts and discarding its classification.
///
/// The caller owns the returned [`PendingSave`] and decides when to join it, exactly as
/// the command line does, so a renderer can run while the snapshot is still being written.
pub fn prepare_report(
    request: &Request,
    delivery: &Delivery,
) -> Result<(Report, PendingSave, PerformanceSummary)> {
    prepare_report_internal(request, delivery, false, None)
        .map(|(report, pending, performance, _diagnostics)| (report, pending, performance))
}

/// Execute a one-shot report, reporting its progress through `progress` as it runs.
///
/// The same contract and the same answer as [`prepare_report`]: the handle observes the
/// run and changes nothing about it, so a report prepared with one is byte-for-byte the
/// report prepared without. The caller polls [`Progress::snapshot`] from another thread
/// while this blocks, typically to draw a wait indicator. Which phases the run passes
/// through, what the counters mean, and what holds when this returns are documented on
/// [`Progress`]; in short, the walk counters equal the returned
/// [`PerformanceSummary`]'s walked totals, and a run that requested content analysis
/// leaves `analysis` at `(fresh_files, fresh_files)`.
///
/// A run over a full index ends in [`ProgressPhase::Summarizing`](crate::ProgressPhase)
/// while it builds the answer; a save it started continues in the background, and the
/// caller decides when to join it, as with [`prepare_report`]. `Saving` is therefore
/// shown only for the moment between the save's start and the answer's, however long
/// the write takes.
pub fn prepare_report_with_progress(
    request: &Request,
    delivery: &Delivery,
    progress: &Progress,
) -> Result<(Report, PendingSave, PerformanceSummary)> {
    prepare_report_internal(request, delivery, false, Some(progress))
        .map(|(report, pending, performance, _diagnostics)| (report, pending, performance))
}

/// Execute a one-shot report and retain scan diagnostics.
///
/// Public because the command line needs it and the command line is an ordinary consumer:
/// it drives repository-controlled measurement of the installed binary. Kept separate
/// from [`prepare_report`] so callers who do not want traces pay for neither collection
/// nor serialization. The diagnostic value is present only when the report performs a
/// cold scan; cache-only opens do not scan, and warm reconciliation has a different
/// execution contract.
pub fn prepare_report_with_scan_diagnostics(
    request: &Request,
    delivery: &Delivery,
) -> Result<(Report, PendingSave, PerformanceSummary, Option<crate::scan::ScanDiagnostics>)> {
    prepare_report_internal(request, delivery, true, None)
}

fn prepare_report_internal(
    request: &Request,
    delivery: &Delivery,
    collect_scan_diagnostics: bool,
    progress: Option<&Progress>,
) -> Result<(Report, PendingSave, PerformanceSummary, Option<crate::scan::ScanDiagnostics>)> {
    // A cache directory names this root's snapshot, as it names each root's over several.
    let delivery = delivery.for_root(&request.basis.root)?;
    let RootRun { state, save, performance, diagnostics, .. } = run_root(
        request,
        &delivery,
        InventoryRequirement::Report,
        collect_scan_diagnostics,
        progress,
        None,
    )?;
    // Started at once, as one root's write always has: the read and the caller's rendering
    // overlap it.
    let pending = save.map_or_else(PendingSave::none, |save| save.spawn(progress));
    let report = read_states(vec![state], None, request, progress, true)?;
    Ok((report, pending, performance, diagnostics))
}

/// What one root's plan keeps for the read, instead of reading at once.
enum RootState {
    /// The summary tier's reduction of the walk.
    Summary(Box<SummaryPart>),
    /// A folded index, which answers its one tree and is never returned.
    Folded(Box<crate::Index>),
    /// A full index, which a pending save may still be writing from.
    Full(std::sync::Arc<crate::Index>),
}

impl RootState {
    /// The canonical root the state was built from.
    fn root(&self) -> &Path {
        match self {
            Self::Summary(part) => &part.root,
            Self::Folded(index) => index.root_path(),
            Self::Full(index) => index.root_path(),
        }
    }
}

/// One root's run: what it keeps for the read, the cache writes it decided on, its
/// telemetry, and any other root its walk entered.
struct RootRun {
    state: RootState,
    /// The writes the run owes, not yet started; its caller starts them.
    save: Option<crate::SaveJob>,
    performance: PerformanceSummary,
    diagnostics: Option<crate::scan::ScanDiagnostics>,
    /// Another root, by position, that this root's walk entered through an alias, and the
    /// directory under this root where it did ([`RootAliases`]).
    reached: Option<(usize, std::path::PathBuf)>,
}

/// Run one root's plan up to the read: validate, plan, and walk, load, or reduce, keeping
/// the least state the request needs.
///
/// `aliases` is the report's other roots by identity, with this root's position among them,
/// when there are several: every directory the run enters is compared against them.
fn run_root(
    request: &Request,
    delivery: &Delivery,
    inventory: InventoryRequirement,
    collect_scan_diagnostics: bool,
    progress: Option<&Progress>,
    aliases: Option<(&RootAliases, usize)>,
) -> Result<RootRun> {
    // Before anything is scanned, loaded, or reduced: a request its own basis cannot answer
    // has no answer at any cost, and the compact summary tier below never reaches a reader,
    // so a check made there would not cover this route at all. A scope this build cannot
    // honour is part of that one check rather than a second one beside it, which is what
    // keeps the refusal independent of the delivery: the cache-only tier never scans and
    // the cold tier never loads, so a rule stated at either would hold for one of them.
    request.validate().map_err(Error::InvalidRequest)?;
    let scan_config = crate::ScanConfig {
        progress: progress.cloned(),
        ..request.basis.scope.scan_config(delivery)
    };
    let root = request.basis.root.as_path();
    let scan_started_at = SystemTime::now();
    let plan = plan_with_inventory(request, delivery, Route::OneShot, inventory)
        .map_err(Error::InvalidRequest)?;
    let walked = |scan: &crate::ScanReport| PerformanceSummary {
        walked_files: scan.files_walked,
        walked_bytes: scan.bytes_walked,
        walked_allocated: scan.allocated_walked,
        source: ReportSource::ColdScan,
        ..PerformanceSummary::default()
    };
    // Another root this index entered, compared once the run is over: every tier but the
    // summary keeps every directory it entered.
    let entered = |index: &crate::Index| {
        aliases.and_then(|(aliases, own)| {
            reached_root(index, aliases, own, plan.verify == Verify::Filesystem)
        })
    };
    match plan.retained {
        RetainedState::Summary => {
            let root = root.canonicalize().map_err(|error| Error::io(root, error))?;
            let mut fold = SummaryFold::new(&scan_config);
            // One root's reducer is the fold alone, which holds no alias state and checks
            // nothing per entry beyond what it reduces (review D4 on #192). Over several
            // roots a watch for the other roots runs beside it, and every directory is
            // stated so the watch sees its identity, as the index tiers state it.
            let (mut scan, diagnostics, reached) = if let Some((roots, own)) = aliases {
                let mut watch = FoldAliases::new(roots, own);
                let (scan, diagnostics) = crate::scan::scan_summary_fold_identified(
                    &root,
                    &scan_config,
                    &mut |observed: &crate::ObservationOp| {
                        watch.observe(observed);
                        fold.observe(observed);
                    },
                    collect_scan_diagnostics,
                )?;
                (scan, diagnostics, watch.reached)
            } else {
                let mut reduce = |observed: &crate::ObservationOp| fold.observe(observed);
                if collect_scan_diagnostics {
                    let (scan, diagnostics) = crate::scan::scan_summary_fold_with_diagnostics(
                        &root,
                        &scan_config,
                        &mut reduce,
                    )?;
                    (scan, Some(diagnostics), None)
                } else {
                    (crate::scan::scan_summary_fold(&root, &scan_config, &mut reduce)?, None, None)
                }
            };
            let complete = scan.is_complete();
            let (summary, ignore_rules, ignored_unverified) = fold.finish(&root, &scan.errors)?;
            let performance = walked(&scan);
            let part = SummaryPart {
                status: TreeStatus::of_walk(&root, &mut scan),
                root,
                scope: scan_config.scope(),
                summary,
                ignore_rules,
                ignored_unverified,
                scan_started: scan_started_at,
                complete,
            };
            Ok(RootRun {
                state: RootState::Summary(Box::new(part)),
                save: None,
                performance,
                diagnostics,
                reached,
            })
        }
        RetainedState::Tree(retention) => {
            // The cold walk `execute` would run for this plan, which neither loads nor
            // writes a snapshot and analyzes nothing, into a folded index. This arm is the
            // only one that builds such an index, and it never lets it go: the read reports
            // from it and frees it.
            let root = root.canonicalize().map_err(|error| Error::io(root, error))?;
            let (index, scan, diagnostics) = crate::scan::scan_into_folded_index(
                &root,
                &scan_config,
                retention,
                collect_scan_diagnostics,
            )?;
            debug_assert_eq!(index.scope(), scan_config.scope());
            let reached = entered(&index);
            Ok(RootRun {
                state: RootState::Folded(Box::new(index)),
                save: None,
                performance: walked(&scan),
                diagnostics,
                reached,
            })
        }
        RetainedState::FullIndex => {
            let (index, open_report, save, diagnostics) = crate::execute_deferring(
                &plan,
                &request.basis,
                collect_scan_diagnostics,
                progress,
            )?;
            debug_assert_eq!(index.scope(), scan_config.scope());
            let reached = entered(&index);
            Ok(RootRun {
                state: RootState::Full(index),
                save,
                performance: PerformanceSummary::from_open_report(&open_report),
                diagnostics,
                reached,
            })
        }
    }
}

/// A walk resolves its root again, so refuse state from a different root even after
/// the path was validated. A symlink can change between validation and the walk.
fn validate_state_root(state: &RootState, root: &NamedRoot) -> Result<()> {
    if state.root() != root.path {
        return Err(Error::InvalidRequest(crate::query::RequestError::RootMismatch {
            held: state.root().to_path_buf(),
            requested: root.path.clone(),
        }));
    }
    Ok(())
}

fn validate_state_roots(states: &[RootState], validated: &Roots) -> Result<()> {
    for (state, root) in states.iter().zip(validated) {
        validate_state_root(state, root)?;
    }
    Ok(())
}

/// Read what every root's run kept into one report, then free it.
///
/// `validated` is the report's roots when they were resolved and named ([`Roots`]): each
/// state must then be of its root, one for one and in order, since a walk resolves its
/// root again and a symlink can change between validation and the walk (review B2 on
/// #192). The report is labelled only when there are several.
///
/// Every root's plan derives from one request and from deliveries that differ only in a
/// snapshot path under one cache directory, so every root takes the same tier: all kept a
/// summary, or all kept an index. A folded index stays sound over several roots, because
/// a file that reaches the share threshold of the combined total reaches it of its own
/// root, so each root kept every file the merged tree can show.
fn read_states(
    states: Vec<RootState>,
    validated: Option<&Roots>,
    request: &Request,
    progress: Option<&Progress>,
    include_row_measures: bool,
) -> Result<Report> {
    if let Some(validated) = validated {
        validate_state_roots(&states, validated)?;
    }
    let roots = validated.filter(|roots| roots.is_several());
    if states.iter().all(|state| matches!(state, RootState::Summary(_))) {
        let parts: Vec<SummaryPart> = states
            .into_iter()
            .filter_map(|state| match state {
                RootState::Summary(part) => Some(*part),
                RootState::Folded(_) | RootState::Full(_) => None,
            })
            .collect();
        // As the indexed reader does: every sum across roots below is exact only if the
        // combined totals are representable.
        summary_totals_fit(&parts)?;
        return Ok(report_summary(parts, roots, request, SystemTime::now()));
    }
    let indexes: Vec<std::sync::Arc<crate::Index>> = states
        .into_iter()
        .map(|state| match state {
            RootState::Folded(index) => Ok(std::sync::Arc::from(index)),
            RootState::Full(index) => Ok(index),
            RootState::Summary(_) => {
                Err(Error::InvalidRequest(crate::query::RequestError::DeliveryUnsupported {
                    route: "several roots",
                    reason: "every root of one request takes one cache tier",
                }))
            }
        })
        .collect::<Result<_>>()?;
    if let Some(progress) = progress {
        progress.enter(crate::ProgressPhase::Summarizing);
    }
    let borrowed: Vec<&crate::Index> = indexes.iter().map(AsRef::as_ref).collect();
    let answer = read_indexes_with_row_measures(
        &borrowed,
        roots,
        request,
        SystemTime::now(),
        include_row_measures,
    );
    // The answer is complete and owns no part of any index, so freeing them is no longer
    // the caller's wait.
    drop(borrowed);
    crate::release_indexes(indexes);
    answer
}

/// A one-shot report over one or more roots, with their pending saves and telemetry.
///
/// Returned by [`prepare_roots_report`]; the caller joins the saves, as it joins the one
/// [`prepare_report`] returns.
#[derive(Debug)]
#[must_use = "join the pending saves before exiting or a snapshot may be abandoned"]
pub struct RootsPrepared {
    /// The one report over every root.
    pub report: Report,
    /// Every root's deferred cache writes, in one handle; [`PendingSave::join_all`] names
    /// each that failed.
    pub pending: PendingSave,
    /// Each root's walk telemetry, in the roots' order; [`PerformanceSummary::sum`] totals
    /// them.
    pub performance: Vec<PerformanceSummary>,
}

/// Execute a one-shot report over one or more disjoint roots, as if each had been
/// reported alone and the reports added.
///
/// Each root runs its own plan, in the roots' order, with the request every root shares
/// ([`RootsRequest`]), and keeps what the read needs rather than reading at once; then
/// one read merges them, so every display bound applies once, to the combined total. Any
/// root that fails fails the run, naming its label where the error does not name a path;
/// a partial root makes the report partial, which [`Plan::outcome`] classifies as for
/// one root. Peak memory is every root's retained state at once: one summary row each on
/// the summary tier; every directory of every root and each root's largest files on the
/// folded tier; every root's full index otherwise.
///
/// Each root has its own walk, and the roots are assembled in their order. With at least
/// eight roots for each worker the delivery has, the walks share those workers, one each, so
/// that many small roots do not each start workers of their own; a root too large for one
/// worker, to walk or to analyze, is set aside once a bounded part of it has been read, and
/// run afterwards with all of them, in its place in the order, as are the roots after a run
/// of such roots. Otherwise, and for a narrowed population without analysis, the roots run
/// one after another with all of them.
/// Either way the report, its performance summaries, the snapshots written, and the error
/// returned are those of running the roots one after another.
///
/// The cache location is the delivery's: [`Delivery::cache_dir`] names each root's
/// snapshot, as one root's is named, and with neither it nor [`Delivery::cache_path`]
/// nothing is cached. One root may take a snapshot file instead; several cannot. Over
/// several roots, no root's snapshot is written until every root has been walked, since a
/// cache directory can lie inside a later root, and the writes run on a bounded number of
/// threads.
///
/// On Unix each root's walk is compared against the other roots' identities, and a walk
/// that enters another root through an alias fails the run as overlapping
/// ([`RequestError::RootReachedInside`](crate::query::RequestError::RootReachedInside)).
///
/// # Errors
///
/// [`Error::InvalidRequest`] before any work for a request no basis can answer, and, over
/// several roots, for a delivery naming one snapshot file or a watch, neither of which can
/// hold several roots; then any error of any root's run, and an overlap a walk found.
pub fn prepare_roots_report(request: &RootsRequest, delivery: &Delivery) -> Result<RootsPrepared> {
    prepare_roots_internal(request, delivery, PrepareReportOptions::default())
        .map(|(prepared, _)| prepared)
}

/// Execution options for [`prepare_roots_report_with_options`].
///
/// Defaults preserve full row measures, no progress handle, and no scan diagnostics.
/// Callers that will render only a human format (`text`, `tree`, `paths`, or `long`)
/// can disable `include_row_measures` to skip per-row measure accumulation those
/// renderers never read.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct PrepareReportOptions<'a> {
    /// Progress sink for interactive reporting.
    pub progress: Option<&'a Progress>,
    /// Retain per-root scan diagnostics for trace output.
    pub collect_scan_diagnostics: bool,
    /// Populate per-row measures (`metrics`, `estimates`, `type_mix`) on list and tree
    /// rows. Machine formats (`json`, `jsonl`, `yaml`) and typed report inspection
    /// require `true` (the default).
    pub include_row_measures: bool,
}

impl Default for PrepareReportOptions<'_> {
    fn default() -> Self {
        Self { progress: None, collect_scan_diagnostics: false, include_row_measures: true }
    }
}

impl<'a> PrepareReportOptions<'a> {
    /// Report walk and summarization progress through `progress`.
    #[must_use]
    pub const fn with_progress(mut self, progress: Option<&'a Progress>) -> Self {
        self.progress = progress;
        self
    }

    /// Control whether per-root scan diagnostics are retained.
    #[must_use]
    pub const fn with_scan_diagnostics(mut self, collect: bool) -> Self {
        self.collect_scan_diagnostics = collect;
        self
    }

    /// Control whether per-row measures (`metrics`, `estimates`, `type_mix`) are
    /// accumulated on list and tree rows.
    #[must_use]
    pub const fn with_row_measures(mut self, include: bool) -> Self {
        self.include_row_measures = include;
        self
    }
}

/// [`prepare_roots_report`], configured with [`PrepareReportOptions`].
///
/// The returned diagnostics `Vec` is empty when `options.collect_scan_diagnostics` is
/// `false`, and otherwise holds one entry per root in request order. Single-root callers
/// needing [`PrepareReportOptions`] (such as `with_row_measures(false)`) should pass a
/// single-root [`RootsRequest`], which takes the same single-root execution path as
/// [`prepare_report`].
///
/// # Errors
///
/// As [`prepare_roots_report`].
pub fn prepare_roots_report_with_options(
    request: &RootsRequest,
    delivery: &Delivery,
    options: PrepareReportOptions<'_>,
) -> Result<(RootsPrepared, Vec<Option<crate::scan::ScanDiagnostics>>)> {
    prepare_roots_internal(request, delivery, options)
}

/// [`prepare_roots_report`], reporting its progress through `progress`.
///
/// One handle spans every root: the counters are cumulative, the phase starts over at
/// each root, and [`ProgressSnapshot::root`](crate::ProgressSnapshot::root) names the root
/// being walked and its position. A run over full or folded indexes ends at `Summarizing`
/// once, after the last root; the summary tier, over one root or several, never enters it.
///
/// # Errors
///
/// As [`prepare_roots_report`].
pub fn prepare_roots_report_with_progress(
    request: &RootsRequest,
    delivery: &Delivery,
    progress: &Progress,
) -> Result<RootsPrepared> {
    prepare_roots_internal(
        request,
        delivery,
        PrepareReportOptions::default().with_progress(Some(progress)),
    )
    .map(|(prepared, _)| prepared)
}

/// [`prepare_roots_report`], retaining each root's scan diagnostics, in the roots' order,
/// as [`prepare_report_with_scan_diagnostics`] retains one root's.
///
/// # Errors
///
/// As [`prepare_roots_report`].
pub fn prepare_roots_report_with_scan_diagnostics(
    request: &RootsRequest,
    delivery: &Delivery,
) -> Result<(RootsPrepared, Vec<Option<crate::scan::ScanDiagnostics>>)> {
    prepare_roots_internal(
        request,
        delivery,
        PrepareReportOptions::default().with_scan_diagnostics(true),
    )
}

fn prepare_roots_internal(
    request: &RootsRequest,
    delivery: &Delivery,
    options: PrepareReportOptions<'_>,
) -> Result<(RootsPrepared, Vec<Option<crate::scan::ScanDiagnostics>>)> {
    let RootsRun { states, pending, performance, diagnostics } = run_roots(
        request,
        delivery,
        InventoryRequirement::Report,
        options.collect_scan_diagnostics,
        options.progress,
    )?;
    let report = read_states(
        states,
        Some(request.roots()),
        request.request(),
        options.progress,
        options.include_row_measures,
    )?;
    Ok((RootsPrepared { report, pending, performance }, diagnostics))
}

/// An immutable full inventory and the report request it was prepared to answer.
///
/// The indexes retain the admitted scan scope, content records and provenance at
/// preparation time. Multiple report reads and other inventory consumers can borrow the
/// same indexes even after the filesystem changes.
#[derive(Debug)]
#[non_exhaustive]
#[must_use = "join the pending saves before exiting or a snapshot may be abandoned"]
pub struct PreparedCapture {
    snapshot: crate::graph::CaptureToken,
    request: RootsRequest,
    indexes: Vec<std::sync::Arc<crate::Index>>,
    pending: PendingSave,
    performance: Vec<PerformanceSummary>,
}

impl PreparedCapture {
    #[cfg(test)]
    pub(crate) fn from_retained_fixture(
        request: RootsRequest,
        indexes: Vec<std::sync::Arc<crate::Index>>,
    ) -> Self {
        assert_eq!(request.roots().as_slice().len(), indexes.len());
        for (root, index) in request.roots().into_iter().zip(&indexes) {
            assert_eq!(root.path.as_path(), index.root_path());
        }
        Self {
            snapshot: crate::graph::CaptureToken::new().expect("fixture capture identity"),
            request,
            indexes,
            pending: PendingSave::none(),
            performance: Vec::new(),
        }
    }

    /// Opaque identity of the immutable retained facts held by this preparation.
    ///
    /// Independent preparations have distinct identities, even at the same metadata
    /// clock. This token does not cover live volume capacity or report generation time.
    pub fn snapshot(&self) -> &crate::graph::CaptureToken {
        &self.snapshot
    }

    /// The shared request and validated roots, in the caller's order.
    pub fn request(&self) -> &RootsRequest {
        &self.request
    }

    /// The retained indexes, in the same order as the request's roots.
    pub fn indexes(&self) -> impl ExactSizeIterator<Item = &crate::Index> {
        self.indexes.iter().map(AsRef::as_ref)
    }

    /// Borrow a graph inventory over these same captured indexes.
    ///
    /// Graph keys identify paths, not capture equivalence. Independently prepared
    /// captures can reuse keys while holding different facts.
    pub fn graph_inventory(&self) -> crate::graph::GraphInventory<'_> {
        crate::graph::GraphInventory::new(self)
    }

    /// Each root's walk telemetry, in request order.
    pub fn performance(&self) -> &[PerformanceSummary] {
        &self.performance
    }

    /// Take the pending cache writes so the caller can join them without dropping the capture.
    pub fn take_pending_save(&mut self) -> PendingSave {
        std::mem::replace(&mut self.pending, PendingSave::none())
    }

    /// Read the ordinary report from the held indexes and the original request.
    ///
    /// The request's reference time stays fixed. The report's generation time and any
    /// requested live volume capacity are observed when this method runs.
    ///
    /// # Errors
    /// Returns the same read errors as an ordinary report over these indexes.
    pub fn report(&self) -> Result<Report> {
        let roots = self.request.roots();
        let indexes: Vec<_> = self.indexes().collect();
        read_indexes(
            &indexes,
            roots.is_several().then_some(roots),
            self.request.request(),
            SystemTime::now(),
        )
    }
}

impl Drop for PreparedCapture {
    fn drop(&mut self) {
        // Finish any unjoined pending writes first so background writers release their
        // index clones before offloading the last strong references.
        drop(std::mem::replace(&mut self.pending, PendingSave::none()));
        crate::release_indexes(std::mem::take(&mut self.indexes));
    }
}

/// Prepare a full inventory for consumers that share one capture with a report.
///
/// Walks and validates the roots as [`prepare_roots_report`] does, retaining each full
/// index even if the report alone can use a summary or folded tree. The request still
/// controls scan scope, and the one-shot delivery still controls caching. Call [`PreparedCapture::take_pending_save`]
/// and join the returned writes before exiting.
///
/// # Errors
/// As [`prepare_roots_report`] during preparation. Returns [`Error::CaptureIdentity`]
/// if the system cannot mint an identity. Report reads can fail separately.
pub fn prepare_capture(request: &RootsRequest, delivery: &Delivery) -> Result<PreparedCapture> {
    let RootsRun { states, pending, performance, .. } =
        run_roots(request, delivery, InventoryRequirement::Full, false, None)?;
    validate_state_roots(&states, request.roots())?;
    let indexes = states
        .into_iter()
        .map(|state| {
            let RootState::Full(index) = state else {
                unreachable!("capture requires a full inventory");
            };
            index
        })
        .collect();
    let snapshot = match crate::graph::CaptureToken::new() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            drop(pending.join_all());
            return Err(error);
        }
    };
    Ok(PreparedCapture { snapshot, request: request.clone(), indexes, pending, performance })
}

/// Entries a pooled attempt at one of many roots may list on its one worker, the root not
/// counted, before it gives the root back to the caller's own workers ([`attempt_roots`]).
///
/// One worker per root is what lets many small roots share the machine without a thread
/// pool each (`H222`), and it is a loss for a large root, which v0.8.0 walked with the
/// caller's adaptive pool. A root given back has cost what its attempt listed, at most
/// this many entries however large its directories ([`crate::scan::EntryCap`]), so the cap
/// is as low as keeps small roots pooled: 570 of 586 crates hold no more. An attempt that
/// lists this many costs less than a small root saves by being pooled, which is what lets
/// the pool weigh attempts given back against those kept. With 4 tiny roots and then 28
/// just past the cap, a cap of 1,024 took 1.22 of v0.8.0's CPU time, and this one 1.04 for
/// the same wall time (`H222`). Measured on a 4-CPU Linux VM (`exp-253`); verified on
/// M1 Pro macOS (`exp-262`, `docs/project/experiments/evidence/exp-262/macos-cli-shapes.txt`);
/// Windows inherits it.
const POOLED_ROOT_ENTRIES: u64 = 256;

/// Roots per worker below which a report runs its roots in turn, as v0.8.0 did.
///
/// The pool pays off only where many small roots would each start a walk of their own,
/// and the attempts it gives back are a smaller part of the run the more roots it has. On
/// a 4-CPU Linux host, 32 crates as roots took 0.33 of v0.8.0's time, and 32 roots just
/// past the entry cap the same time within noise; at 4 per worker and a cap of 1,024
/// entries, 16 roots just past it took 1.10 (`H222`). Verified on M1 Pro macOS (`exp-262`,
/// 520 roots -46.2% wall and 1+47 worst case +2.3%); Windows inherits it.
const POOLED_ROOTS_PER_WORKER: usize = 8;

/// Apparent bytes a pooled attempt may analyze on its one worker before it gives its root
/// back to be analyzed with the caller's own workers ([`crate::within_analysis_cap`]).
///
/// A root of few entries can hold more content than one worker should read while the
/// others wait: claimed last beside 15 tiny roots, when so few were pooled, a root of
/// 3.8 MB took 1.33 of v0.8.0's time under a cap of 4 MiB. Beside 31 tiny ones, a root of
/// 1 MB, which this cap keeps, took 0.78 of it in 100 files and 0.55 in one, on a 4-CPU
/// Linux host; verified on M1 Pro macOS (`exp-262`,
/// `docs/project/experiments/evidence/exp-262/macos-cli-shapes.txt`); Windows inherits it.
/// The file count needs no cap of its own, as a kept root has at most [`POOLED_ROOT_ENTRIES`]
/// entries.
pub(crate) const POOLED_ROOT_BYTES: u64 = 1 << 20;

struct RootsRun {
    states: Vec<RootState>,
    pending: PendingSave,
    performance: Vec<PerformanceSummary>,
    diagnostics: Vec<Option<crate::scan::ScanDiagnostics>>,
}

fn run_roots(
    request: &RootsRequest,
    delivery: &Delivery,
    inventory: InventoryRequirement,
    collect_scan_diagnostics: bool,
    progress: Option<&Progress>,
) -> Result<RootsRun> {
    let roots = request.roots();
    let count = roots.as_slice().len();
    // Refused before any root is walked, in the order one root's request is refused.
    request.request().validate().map_err(Error::InvalidRequest)?;
    request.request().validate_roots_delivery(count, delivery).map_err(Error::InvalidRequest)?;
    if !roots.is_several() {
        // One root is `prepare_report` over its validated path, with its snapshot named by
        // the delivery, and its write started at once.
        let (root, request) = request.per_root().next().expect("a report has a root");
        let delivery = delivery.for_canonical_root(&root.path)?;
        let run =
            run_root(&request, &delivery, inventory, collect_scan_diagnostics, progress, None)
                .map_err(|error| for_root(error, root, false))?;
        validate_state_root(&run.state, root)?;
        return Ok(RootsRun {
            states: vec![run.state],
            pending: run.save.map_or_else(PendingSave::none, |save| save.spawn(progress)),
            performance: vec![run.performance],
            diagnostics: if collect_scan_diagnostics { vec![run.diagnostics] } else { Vec::new() },
        });
    }
    let aliases = roots.aliases();
    let aliases = (!aliases.is_empty()).then_some(&aliases);
    let mut pool_workers = crate::scan::multi_root_worker_budget(delivery.workers.scan);
    let analyzed = request.request().basis.content.is_enabled();
    if analyzed {
        let analysis_budget = if delivery.workers.analysis == 0 {
            std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
        } else {
            delivery.workers.analysis
        };
        pool_workers = pool_workers.min(analysis_budget);
    }
    // A narrowed population is walked on one worker wherever it runs, on the caller's
    // thread when the roots run in turn. On the pool, each thread's allocator keeps its own
    // free memory beside the indexes it built, which raised peak memory by a tenth over 40
    // roots of 1,200 entries; with analysis, the readers' threads are there either way.
    let narrowed =
        request.request().basis.scope.population != crate::query::IgnoredEntries::Include;
    let poolable = !collect_scan_diagnostics && (analyzed || !narrowed);
    let mut attempts = if poolable
        && pool_workers > 1
        && count >= POOLED_ROOTS_PER_WORKER.saturating_mul(pool_workers)
    {
        attempt_roots(request, delivery, inventory, progress, aliases, pool_workers)
    } else {
        Vec::new()
    };
    let mut states = Vec::with_capacity(count);
    let mut saves = Vec::with_capacity(count);
    let mut performance = Vec::with_capacity(count);
    let mut diagnostics = Vec::with_capacity(if collect_scan_diagnostics { count } else { 0 });
    for (position, (root, root_request)) in request.per_root().enumerate() {
        if let Some(progress) = progress {
            progress.enter_root(position, count);
        }
        // What the pool did with this root, or, for one it gave back, a run here, in the
        // root's place in the order, with the caller's own workers.
        let ran = attempts.get_mut(position).and_then(Option::take).unwrap_or_else(|| {
            run_root_of_several(
                root,
                &root_request,
                delivery,
                inventory,
                collect_scan_diagnostics,
                progress,
                aliases.map(|aliases| (aliases, position)),
            )
        });
        let run = match ran {
            Ok(run) => run,
            Err(error) => return Err(failed(error, saves, progress)),
        };
        saves.extend(run.save);
        if let Some((other, at)) = run.reached {
            let refusal = roots.reached_inside(position, other, &at);
            return Err(failed(Error::InvalidRequest(refusal), saves, progress));
        }
        states.push(run.state);
        performance.push(run.performance);
        if collect_scan_diagnostics {
            diagnostics.push(run.diagnostics);
        }
    }
    // Every root is walked, so no write can land inside one while it is.
    let pending = crate::spawn_saves(saves, progress);
    Ok(RootsRun { states, pending, performance, diagnostics })
}

/// One of several roots run as the sequential route runs it: under the delivery's cache
/// location for it, with an error naming the root, through its state's validation.
fn run_root_of_several(
    root: &NamedRoot,
    request: &Request,
    delivery: &Delivery,
    inventory: InventoryRequirement,
    collect_scan_diagnostics: bool,
    progress: Option<&Progress>,
    aliases: Option<(&RootAliases, usize)>,
) -> Result<RootRun> {
    let run = delivery
        .for_canonical_root(&root.path)
        .and_then(|delivery| {
            run_root(request, &delivery, inventory, collect_scan_diagnostics, progress, aliases)
        })
        .map_err(|error| for_root(error, root, true))?;
    validate_state_root(&run.state, root)?;
    Ok(run)
}

/// Attempt the roots on one bounded pool of `pool_workers` threads, each running the roots
/// it claims inline with one scan worker and one analysis worker, instead of a thread pool
/// per root (`fdu-ich9`, `H222`), and return, by position, what each attempt kept.
///
/// The pool finishes small roots only. An attempt whose listings pass
/// [`POOLED_ROOT_ENTRIES`], whose root's snapshot already holds more, or whose analysis
/// would read more than [`POOLED_ROOT_BYTES`], fails
/// there, before anything is analyzed or owed ([`crate::scan::EntryCap`]), and its root is
/// given back: its partial state is dropped, its slot left empty, and `run_roots` runs it
/// with the caller's own workers once the pool is done, in its place in the roots' order,
/// as it runs every root the pool did not claim. So the roots are assembled exactly as the
/// sequential route assembles them, and a large root costs at most its bounded attempt.
/// Its walk runs beside the state of every root kept, later ones included: about 3 MB over
/// v0.8.0's 10 MB with 400 roots of 219 entries. Pausing the pool at each root given back
/// avoids that, and cost cold analysis of 586 crates 0.74 of v0.8.0's time instead of 0.63
/// in the same run.
///
/// Each attempt counts on a progress handle of its own, added to the caller's only when
/// its root is kept, so a root given back is counted once and no counter moves back; the
/// position names a root being attempted, and once that one ends, the latest still being
/// attempted. No root after one whose kept attempt failed or found another root is claimed,
/// as the sequential route would not reach it, and none once more attempts have been given
/// back than kept, or `pool_workers` in a row. The attempts run one at a time until one is
/// kept, and only then on every worker, so roots that are mostly large cost one attempt, and
/// small roots followed by large ones about two for each worker, however many were kept.
///
/// The calling thread is one of the `pool_workers`: a root it claims is run where the
/// sequential route would run it, with the caller's own allocator, and the pool adds one
/// thread fewer. Each thread's allocator keeps memory of its own, so a thread spawned only
/// to wait would cost peak memory.
fn attempt_roots(
    request: &RootsRequest,
    delivery: &Delivery,
    inventory: InventoryRequirement,
    progress: Option<&Progress>,
    aliases: Option<&RootAliases>,
    pool_workers: usize,
) -> Vec<Option<Result<RootRun>>> {
    use std::sync::{Mutex, PoisonError};

    /// What the pool's threads share, under one lock.
    struct Pool {
        /// The next position to claim.
        next: usize,
        /// The lowest position whose kept attempt failed or found another root.
        first_failure: usize,
        kept: usize,
        given_back: usize,
        /// Attempts given back since the last one kept.
        streak: usize,
        /// The positions claimed and not yet finished, one of which the progress names.
        running: std::collections::BTreeSet<usize>,
        attempts: Vec<Option<Result<RootRun>>>,
    }

    let items: Vec<(&NamedRoot, Request)> = request.per_root().collect();
    let count = items.len();
    let mut worker_delivery = delivery.clone();
    worker_delivery.workers.scan = Some(1);
    worker_delivery.workers.analysis = 1;
    let pool = Mutex::new(Pool {
        next: 0,
        first_failure: usize::MAX,
        kept: 0,
        given_back: 0,
        streak: 0,
        running: std::collections::BTreeSet::new(),
        attempts: (0..count).map(|_| None).collect(),
    });

    let (items, worker_delivery, pool_ref) = (&items, &worker_delivery, &pool);
    // Claim the next root and attempt it, returning whether the attempt was kept, or
    // `None` once no root is left to claim.
    let attempt_next = move || {
        let position = {
            let mut pool = pool_ref.lock().unwrap_or_else(PoisonError::into_inner);
            let position = pool.next;
            if position >= count
                || position > pool.first_failure
                || pool.given_back > pool.kept
                || pool.streak >= pool_workers
            {
                return None;
            }
            pool.next += 1;
            pool.running.insert(position);
            if let Some(progress) = progress {
                progress.enter_root(position, count);
            }
            position
        };
        let (root, root_request) = &items[position];
        let own = progress.map(|_| Progress::new());
        let cap = crate::scan::EntryCap::enter(POOLED_ROOT_ENTRIES);
        let ran = run_root_of_several(
            root,
            root_request,
            worker_delivery,
            inventory,
            false,
            own.as_ref(),
            aliases.map(|aliases| (aliases, position)),
        );
        let given_back = cap.finish();
        #[cfg(test)]
        POOL_ATTEMPTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((root.path.clone(), given_back));
        let mut pool = pool_ref.lock().unwrap_or_else(PoisonError::into_inner);
        pool.running.remove(&position);
        if let Some(progress) = progress
            && progress.names_root(position, count)
            && let Some(&latest) = pool.running.last()
        {
            progress.enter_root(latest, count);
        }
        if given_back {
            pool.given_back += 1;
            pool.streak += 1;
            return Some(false);
        }
        pool.kept += 1;
        pool.streak = 0;
        if !matches!(&ran, Ok(run) if run.reached.is_none()) {
            pool.first_failure = pool.first_failure.min(position);
        }
        if let (Some(progress), Some(own)) = (progress, &own) {
            progress.absorb(own);
        }
        pool.attempts[position] = Some(ran);
        Some(true)
    };
    let work = move || {
        let _counter_guard = crate::counters::thread_flush_guard();
        while attempt_next().is_some() {}
    };
    // A panic on the calling thread still waits for the others before it unwinds: the
    // scope joins every thread it spawned first.
    std::thread::scope(|scope| {
        // One attempt at a time until one is kept, so that roots which are mostly large
        // cost one attempt rather than one for each worker.
        while let Some(kept) = attempt_next() {
            if kept {
                for _ in 1..pool_workers {
                    scope.spawn(work);
                }
                break;
            }
        }
        work();
    });
    pool.into_inner().unwrap_or_else(PoisonError::into_inner).attempts
}

/// Every root the pool attempted, as its attempt ended, and whether it was given back:
/// what the tests of the pool's rules observe.
#[cfg(test)]
static POOL_ATTEMPTS: std::sync::Mutex<Vec<(std::path::PathBuf, bool)>> =
    std::sync::Mutex::new(Vec::new());

/// A run that failed after earlier roots were walked: their snapshots are still written
/// before the error returns, so one failing root never costs another its warm start.
fn failed(error: Error, saves: Vec<crate::SaveJob>, progress: Option<&Progress>) -> Error {
    // The run's own error is what the caller is told; a write failing besides it costs
    // only the next run's warmth.
    drop(crate::spawn_saves(saves, progress).join_all());
    error
}

/// Name the root an error belongs to when the error does not.
///
/// A root missing at its own canonical path, which every walk resolves again, vanished
/// after validation, and is named by the label its caller used, as one root's missing root
/// always was (review B6 on #192); any other failure at the root keeps the scanner's
/// canonical path, as it always has. A snapshot that cannot serve a stale answer says only
/// "this root", which over `several` roots needs the label to mean one. Any other error
/// names its own path, and a refusal is the request's.
fn for_root(error: Error, root: &NamedRoot, several: bool) -> Error {
    match error {
        Error::Io { path, source }
            if path == root.path && source.kind() == std::io::ErrorKind::NotFound =>
        {
            Error::Io { path: root.label.clone(), source }
        }
        Error::Snapshot(message) if several => {
            Error::Snapshot(format!("{}: {message}", root.label.display()))
        }
        other => other,
    }
}

/// Another root, other than the one at `own`, that `index` entered through an alias, and
/// the directory under its root where it did ([`RootAliases`]).
///
/// An index its run `verified` against the tree holds each directory's identity as the
/// tree has it now. A snapshot answered without touching the tree holds each as of the walk
/// that wrote it, and an inode reused since, or a device numbered anew across a remount,
/// can match a root that index never reached; so a match there is kept only when the
/// directory, stated now, is still that root (review D5 on #192). That is one stat for each
/// match, and none for a report that has none.
fn reached_root(
    index: &crate::Index,
    aliases: &RootAliases,
    own: usize,
    verified: bool,
) -> Option<(usize, std::path::PathBuf)> {
    let other = |identity| aliases.other_root(identity, own);
    if verified {
        return index.entered_directory_with(other);
    }
    index.entered_directory_where(other, |root, at| {
        live_directory_identity(&index.root_path().join(at)).and_then(other) == Some(*root)
    })
}

/// The device and inode of the directory at `path` as it is now, without following a final
/// symlink, which a walk would not have entered; `None` where nothing is there, it is not a
/// directory, or the platform has no identities.
fn live_directory_identity(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(path)
            .ok()
            .filter(std::fs::Metadata::is_dir)
            .map(|metadata| (metadata.dev(), metadata.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// The transient summary tier's reducer: the root roll-up the index would report, folded
/// from the walk's observations as they arrive, with nothing retained per entry.
///
/// Observing `.gitignore`, it also classifies every entry as the detached index builder
/// does, and tallies the entries no rule ignores beside every entry, the index's
/// `unignored` and `all` partitions; the share it reports is
/// [`IgnoredTally::between`](crate::query::IgnoredTally) the two, the index's own formula.
///
/// **Why each classification is the index's.** The builder classifies a child from two
/// inputs: its parent's classification, since nothing below an ignored directory can be
/// re-included, and the admitted control files of the directories above it, deepest
/// first. The fold has both when each entry arrives:
///
/// - A worker publishes a listing before any directory in it becomes claimable, so an
///   entry arrives after its parent's own observation, as a listing reaches the builder
///   after its parent's.
/// - A classifying walk sends each directory's control ahead of its entries
///   (`SinkMode::groups_directories` in the scanner), so it is applied before any entry
///   in the directory is classified, as the builder applies a listing's control before
///   its children. A listing that fills a batch before its `.gitignore` is listed has
///   that file read directly, only under the exact name a listing accepts, and the read
///   stands for the listing; on a tree nothing modifies during the walk it is the same
///   file with the same bytes.
/// - One consumer applies every control in arrival order, as the builder's one consumer
///   does. Which files a budget refuses when several compete for it depends on that
///   order on both routes; with one worker the order is the same on both, and with
///   several it is an order the index could also have met. Whether any file is refused
///   does not depend on it, because a cold walk only adds charges.
///
/// **Why it keeps no entries.** A parent's classification is final once its own
/// observation is folded, since every ancestor's was folded first. So the fold keeps only
/// the ignored directories whose parent is not ignored, which head every ignored subtree,
/// and a parent is ignored exactly when one of them is its ancestor or itself.
///
/// **What it withholds.** The share, where the index withholds the root's: when a control
/// file was refused, because it may have held negations as well as ignore rules, or could
/// not be read. The coverage it reports is the table's, refusals included.
///
/// **What it refuses.** A tree whose apparent or allocated bytes no `u64` can hold, as the
/// index refuses it on every route ([`crate::index::add_file_sizes`]): the first file that
/// would carry `all` past `u64::MAX` is not counted, and the report fails with
/// [`Error::UnrepresentableTotal`]. The unignored tally is a part of `all`, so it cannot
/// overflow while `all` does not.
///
/// **What it does not look for.** Another root reached through an alias: over several
/// roots a [`FoldAliases`] watches beside the fold, in the reducer the walk calls, so the
/// fold one root takes holds no alias state and tests nothing for it per entry (review D4
/// on #192).
struct SummaryFold {
    /// Every entry the walk retained.
    all: SummaryRow,
    /// The classifier, when the scan observes `.gitignore`.
    controls: Option<SummaryControls>,
    /// The first file the root total could not hold, which fails the report.
    unrepresentable: Option<Error>,
}

/// What the summary tier over one of several roots looks for beside its [`SummaryFold`]: a
/// directory that is another root, reached through an alias, that the walk entered.
///
/// The fold keeps no directory, so this decides as each arrives: a directory whose device
/// and inode are another root's is a candidate, and an entry arriving with a candidate as
/// its parent shows the walk entered it, since a listing reaches the reducer after its
/// parent does. A candidate nothing arrives under -- at the scan depth, across a filesystem
/// boundary, or empty -- counted nothing twice. Candidates are the other roots' own
/// directories, so the set holds at most one per root.
struct FoldAliases<'a> {
    roots: &'a RootAliases,
    /// This root's position, whose own identity is not an alias.
    own: usize,
    /// Directories seen with another root's identity, by path bytes, with that root.
    candidates: std::collections::HashMap<std::ffi::OsString, usize>,
    /// The first candidate the walk entered.
    reached: Option<(usize, std::path::PathBuf)>,
}

impl<'a> FoldAliases<'a> {
    fn new(roots: &'a RootAliases, own: usize) -> Self {
        Self { roots, own, candidates: std::collections::HashMap::new(), reached: None }
    }

    fn observe(&mut self, observed: &crate::ObservationOp) {
        if self.reached.is_some() {
            return;
        }
        match &observed.op {
            crate::Op::Remove { path } => {
                self.candidates.remove(path.as_os_str());
                return;
            }
            crate::Op::Upsert { .. } => {}
            _ => return,
        }
        let crate::Op::Upsert { path, kind, attrs } = &observed.op else { unreachable!() };
        if !self.candidates.is_empty() {
            let (parent, _) = crate::control::split_parent(path);
            if let Some(&root) = self.candidates.get(parent) {
                self.reached = Some((root, std::path::PathBuf::from(parent)));
                return;
            }
        }
        if *kind == EntryKind::Dir
            && (attrs.dev, attrs.inode) != (0, 0)
            && let Some(root) = self.roots.other_root((attrs.dev, attrs.inode), self.own)
        {
            self.candidates.insert(path.as_os_str().to_os_string(), root);
        }
    }
}

/// What a classifying [`SummaryFold`] keeps: the control table, the heads of ignored
/// subtrees, and the tallies of what no rule ignores.
struct SummaryControls {
    table: crate::control::ControlTable,
    /// Ignored directories whose parent is not ignored.
    ///
    /// Unbounded by design: no head lies below another, so the set holds one path per
    /// separately ignored subtree, which is what classifying an entry needs. It grows with
    /// such subtrees, not with the entries in them: a tree of many small ignored
    /// directories, each under a directory that is not ignored, is the case that makes it
    /// large. The RSS evidence so far (exp-170, exp-171) is on trees with few heads.
    ///
    /// Keyed by the path's bytes: an `OsString` hashes and compares as bytes, where a
    /// `PathBuf` does both component by component, which cost this fold 28M instructions
    /// of hashing on `linux-v6.12` (H188).
    ignored_heads: std::collections::HashSet<std::ffi::OsString>,
    /// The parent last looked up, and whether it is ignored. A listing's entries mostly
    /// arrive together, so this answers nearly all of them. Compared as bytes (H188).
    parent: Option<(std::ffi::OsString, bool)>,
    /// The controls governing the parent last classified under, resolved once for its
    /// listing (H163) with the parent's components split once for it too (H171), and
    /// dropped whenever the table changes. Compared as bytes (H188).
    chain:
        Option<(std::ffi::OsString, crate::control::ControlChain, crate::control::SplitDirectory)>,
    /// Every entry no rule ignores, as the index's `unignored` partition.
    unignored: crate::index::RollUpScalars,
    /// The first control observation the table rejected, which fails the report as it
    /// fails the index build.
    rejected: Option<Error>,
}

impl SummaryFold {
    fn new(config: &crate::ScanConfig) -> Self {
        Self {
            all: SummaryRow::default(),
            controls: config.read_controls.then(|| SummaryControls {
                table: crate::control::ControlTable::with_limits(config.control_limits),
                ignored_heads: std::collections::HashSet::new(),
                parent: None,
                chain: None,
                unignored: crate::index::RollUpScalars::default(),
                rejected: None,
            }),
            unrepresentable: None,
        }
    }

    fn observe(&mut self, observed: &crate::ObservationOp) {
        match &observed.op {
            crate::Op::Upsert { path, kind, attrs } => {
                match kind {
                    EntryKind::File => {
                        if let Err(error) = crate::index::add_file_sizes(
                            &mut self.all.bytes,
                            &mut self.all.allocated,
                            attrs,
                            || path.clone(),
                        ) {
                            self.unrepresentable.get_or_insert(error);
                            return;
                        }
                        self.all.files += 1;
                        self.all.newest_file = Some(
                            self.all
                                .newest_file
                                .map_or(attrs.times(), |seen| seen.max(attrs.times())),
                        );
                    }
                    EntryKind::Dir => self.all.dirs += 1,
                    EntryKind::Symlink | EntryKind::Other => {}
                }
                let Some(controls) = &mut self.controls else { return };
                if controls.classify(path, *kind) {
                    return;
                }
                // The index's contribution of an unignored entry: a file's sizes, one
                // directory, nothing for any other kind.
                match kind {
                    EntryKind::File => {
                        controls.unignored.files += 1;
                        controls.unignored.bytes += attrs.size;
                        controls.unignored.allocated += attrs.allocated;
                    }
                    EntryKind::Dir => controls.unignored.dirs += 1,
                    EntryKind::Symlink | EntryKind::Other => {}
                }
            }
            crate::Op::ControlUpsert { path, source } => {
                if let Some(controls) = &mut self.controls {
                    controls.chain = None;
                    let admitted = controls.table.upsert(path, source.clone()).map(drop);
                    controls.record(admitted);
                }
            }
            crate::Op::ControlRemove { path } => {
                if let Some(controls) = &mut self.controls {
                    controls.chain = None;
                    let removed = controls.table.remove(path).map(drop);
                    controls.record(removed);
                }
            }
            // Cold walks emit `Op::Remove` only to retract a queued directory whose open
            // vanished or was replaced by a non-directory entry (followed by `Op::Upsert`
            // for an admitted replacement). Never call `SummaryControls::classify` here:
            // that method mutates `ignored_heads`.
            crate::Op::Remove { path } => {
                self.all.dirs = self.all.dirs.saturating_sub(1);
                let Some(controls) = &mut self.controls else { return };
                let removed_head = controls.ignored_heads.remove(path.as_os_str());
                if removed_head {
                    controls.parent = None;
                }
                let ignored = if removed_head {
                    true
                } else {
                    let (parent, _) = crate::control::split_parent(path);
                    controls.parent_ignored(parent)
                };
                if !ignored {
                    controls.unignored.dirs = controls.unignored.dirs.saturating_sub(1);
                }
            }
            crate::Op::InvalidateSubtree { .. } => {}
        }
    }

    /// The summary row, the control coverage, and whether the row withholds its ignored
    /// share because a governing rule could not be verified.
    ///
    /// `errors` are the walk's, normalized, as the index records them.
    fn finish(
        self,
        root: &std::path::Path,
        errors: &[Error],
    ) -> Result<(SummaryRow, crate::control::ControlCoverage, bool)> {
        if let Some(error) = self.unrepresentable {
            return Err(error);
        }
        let Some(controls) = self.controls else {
            return Ok((
                SummaryRow { ignored: None, ..self.all },
                crate::control::ControlCoverage::NotObserved,
                false,
            ));
        };
        if let Some(error) = controls.rejected {
            return Err(error);
        }
        let unreadable =
            errors.iter().any(|error| crate::control::unreadable_control(root, error).is_some());
        let verified = controls.table.refused_len() == 0 && !unreadable;
        let all = crate::index::RollUpScalars {
            files: self.all.files,
            dirs: self.all.dirs,
            bytes: self.all.bytes,
            allocated: self.all.allocated,
            newest_mtime_ns: self.all.newest_file.map_or(0, |times| times.modified),
            newest_changed_ns: self.all.newest_file.map_or(0, |times| times.changed),
        };
        let summary = SummaryRow {
            ignored: verified.then(|| crate::query::IgnoredTally::between(all, controls.unignored)),
            ..self.all
        };
        Ok((
            summary,
            crate::control::ControlCoverage::Observed(controls.table.observation()),
            !verified,
        ))
    }
}

impl SummaryControls {
    /// Whether the entry at `path` is ignored, decided as
    /// `DetachedIndexBuilder::push_directory` decides it: an entry below an ignored
    /// directory is ignored, one in a table with no rules is not, and otherwise the
    /// deepest control with an opinion decides.
    fn classify(&mut self, path: &std::path::Path, kind: EntryKind) -> bool {
        // No rule and no ignored subtree yet, as in every tree without a `.gitignore`:
        // nothing is ignored, and the parent need not even be derived.
        if self.ignored_heads.is_empty() && self.table.is_empty() {
            return false;
        }
        // The parent and the name are the bytes before and after the last separator
        // (H188): `Path::parent` and `Path::file_name` each parse the components, and the
        // fold asked for both on every entry, then compared the parent with the cached one
        // component by component. On `linux-v6.12` that was 180M of the fold's 373M
        // instructions; the bytes say the same thing for the normalized relative paths a
        // walk emits.
        let (parent, name) = crate::control::split_parent(path);
        let parent_ignored = self.parent_ignored(parent);
        let ignored = if parent_ignored || self.table.is_empty() {
            parent_ignored
        } else if !name.is_empty() {
            if !matches!(&self.chain, Some((cached, ..)) if cached.as_os_str() == parent) {
                let directory = std::path::Path::new(parent);
                self.chain = Some((
                    parent.to_os_string(),
                    self.table.chain_for(directory),
                    crate::control::SplitDirectory::new(directory),
                ));
            }
            let (_, chain, split) = self.chain.as_ref().expect("the chain was just resolved");
            !chain.is_empty()
                && split.with_components(|directory| {
                    chain.is_ignored_within(directory, name.as_encoded_bytes(), kind.is_dir())
                })
        } else {
            self.table.matcher_for(path).is_ignored(kind.is_dir())
        };
        if ignored && !parent_ignored && kind.is_dir() {
            self.ignored_heads.insert(path.as_os_str().to_os_string());
        }
        ignored
    }

    fn parent_ignored(&mut self, parent: &std::ffi::OsStr) -> bool {
        if self.ignored_heads.is_empty() {
            return false;
        }
        if let Some((cached, ignored)) = &self.parent
            && cached.as_os_str() == parent
        {
            return *ignored;
        }
        let ignored =
            crate::control::ancestors(parent).any(|ancestor| self.ignored_heads.contains(ancestor));
        self.parent = Some((parent.to_os_string(), ignored));
        ignored
    }

    fn record(&mut self, applied: Result<()>) {
        if let Err(error) = applied {
            self.rejected.get_or_insert(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::query::{IgnoredEntries, Pattern, Query, Section, report};
    use crate::{OpenFixture, ScanConfig};

    /// Every analyzer unit, as a caller that changed every unit's set passes it.
    #[cfg(unix)]
    fn every_unit() -> crate::content::ContentUnits {
        crate::content::ContentUnits::of(crate::content::AnalysisSet::ALL)
    }

    /// H188: the byte-wise parent, name, and ancestors of a walked path are the ones
    /// `Path` parses, for every shape a normalized relative path takes, including the
    /// root itself, names with dots, and bytes that are not UTF-8.
    #[test]
    fn byte_wise_path_splits_match_the_parsed_ones() {
        use std::ffi::{OsStr, OsString};
        let named = ["", "a", "a/b", "a/b/c.txt", ".gitignore", "d.d/.h", "x/..y"]
            .into_iter()
            .map(OsString::from);
        #[cfg(unix)]
        let paths: Vec<OsString> = {
            use std::os::unix::ffi::OsStringExt as _;
            named
                .chain([
                    OsString::from_vec(b"d\xff/f\xfe".to_vec()),
                    OsString::from_vec(b"\xfe".to_vec()),
                ])
                .collect()
        };
        #[cfg(not(unix))]
        let paths: Vec<OsString> = named.collect();
        for path in &paths {
            let path = Path::new(path);
            let (parent, name) = crate::control::split_parent(path);
            assert_eq!(parent, path.parent().map_or(OsStr::new(""), Path::as_os_str), "{path:?}");
            assert_eq!(name, path.file_name().unwrap_or(OsStr::new("")), "{path:?}");
            let by_bytes: Vec<&OsStr> = crate::control::ancestors(parent).collect();
            let parsed: Vec<&OsStr> = Path::new(parent).ancestors().map(Path::as_os_str).collect();
            assert_eq!(by_bytes, parsed, "{path:?}");
        }
    }

    #[test]
    fn total_throughput_uses_one_elapsed_sample_and_selected_size() {
        use crate::query::SizeMetric;
        let work = PerformanceSummary {
            walked_files: 200,
            walked_bytes: 4_000_000_000,
            walked_allocated: 1_000_000_000,
            ..PerformanceSummary::default()
        };
        assert_eq!(
            work.total_throughput(std::time::Duration::from_secs(2), SizeMetric::Apparent),
            "100 files/s (1.863 GiB/s)"
        );
        assert_eq!(
            work.total_throughput(std::time::Duration::from_secs(2), SizeMetric::Allocated),
            "100 files/s (0.466 GiB/s)"
        );
        assert_eq!(
            work.total_throughput(std::time::Duration::ZERO, SizeMetric::Apparent),
            "throughput unavailable"
        );
        assert_eq!(
            PerformanceSummary::default()
                .total_throughput(std::time::Duration::from_secs(1), SizeMetric::Apparent),
            "0 files/s (0.000 GiB/s)"
        );
        assert_eq!(
            throughput_rates(12_345, 3 * (1_u64 << 30), std::time::Duration::from_secs(2)),
            Some(("6,172".to_owned(), "1.500".to_owned()))
        );
    }

    /// Every route that counts a tree refuses a total no `u64` can hold with the same
    /// error, and accepts one that fits exactly (fdu-sqyk).
    ///
    /// The one-shot routes are the summary fold and the detached builder, full or folded,
    /// which the default `fdu PATH` takes; a narrowed population, `open`, and a watch
    /// commit through the apply lane. Three sparse files of `u64::MAX / 2 + 1` apparent
    /// bytes, which tmpfs lets anyone create, are what each is given here, in the shape
    /// each takes them: as observations, as listings, and as a batch. Each file sits in a
    /// directory of its own as well as all in one, so no directory overflows where the
    /// root does, and the allocated total is checked on its own.
    #[test]
    fn every_route_refuses_a_total_no_u64_can_hold_and_accepts_an_exact_fit() {
        use crate::index::DetachedIndexBuilder;
        use crate::scan::{DetachedChild, DetachedDirectory};
        use crate::{Attrs, Index, Observation, ObservationOp, Op};

        #[derive(Clone, Copy, Debug)]
        enum Layout {
            OneDirectory,
            DirectoryEach,
        }
        let attrs = |size: u64, allocated: u64, inode: u64| Attrs {
            size,
            allocated,
            mtime_ns: 1,
            ctime_ns: 1,
            inode,
            dev: 1,
        };
        // Each file's path, relative to the root, and the directories above it.
        let files = |layout: Layout, count: usize| -> Vec<(PathBuf, Option<PathBuf>)> {
            (0..count)
                .map(|file| match layout {
                    Layout::OneDirectory => (PathBuf::from(format!("f{file}")), None),
                    Layout::DirectoryEach => {
                        let directory = PathBuf::from(format!("d{file}"));
                        (directory.join("f"), Some(directory))
                    }
                })
                .collect()
        };
        let upserts = |layout: Layout, sizes: &[(u64, u64)]| -> Vec<Op> {
            let mut ops = Vec::new();
            for ((path, directory), (inode, &(size, allocated))) in
                files(layout, sizes.len()).into_iter().zip((1_u64..).zip(sizes))
            {
                if let Some(directory) = directory {
                    ops.push(Op::Upsert {
                        path: directory,
                        kind: EntryKind::Dir,
                        attrs: Attrs::default(),
                    });
                }
                ops.push(Op::Upsert {
                    path,
                    kind: EntryKind::File,
                    attrs: attrs(size, allocated, inode),
                });
            }
            ops
        };
        let summary_fold = |layout: Layout, sizes: &[(u64, u64)], read_controls: bool| {
            let config = ScanConfig { read_controls, ..ScanConfig::default() };
            let mut fold = SummaryFold::new(&config);
            for op in upserts(layout, sizes) {
                fold.observe(&ObservationOp::unconditional(op));
            }
            fold.finish(Path::new("/root"), &[]).map(|(row, ..)| (row.bytes, row.allocated))
        };
        let builder = |layout: Layout, sizes: &[(u64, u64)], folding: bool| -> Result<(u64, u64)> {
            let mut builder = DetachedIndexBuilder::new(
                "/root",
                crate::ScanScope::default(),
                crate::classify::TypeRegistry::compiled_shared(),
            );
            if folding {
                builder =
                    builder.folding(TreeRetention { largest_files: 1, size: SizeMetric::Apparent });
            }
            let child = |name: &Path, kind, attrs, position| DetachedChild {
                name: name.as_os_str().to_owned(),
                kind,
                attrs,
                position,
            };
            let mut root =
                DetachedDirectory { path: PathBuf::new(), children: Vec::new(), control: None };
            let mut nested = Vec::new();
            for (position, ((path, directory), (inode, &(size, allocated)))) in
                (0_u32..).zip(files(layout, sizes.len()).into_iter().zip((1_u64..).zip(sizes)))
            {
                let file = attrs(size, allocated, inode);
                match directory {
                    None => root.children.push(child(&path, EntryKind::File, file, position)),
                    Some(directory) => {
                        root.children.push(child(
                            &directory,
                            EntryKind::Dir,
                            Attrs::default(),
                            position,
                        ));
                        let name = path.file_name().expect("a file name");
                        nested.push(DetachedDirectory {
                            path: directory,
                            children: vec![child(Path::new(name), EntryKind::File, file, 0)],
                            control: None,
                        });
                    }
                }
            }
            builder.push_directory(&mut root)?;
            for listing in &mut nested {
                builder.push_directory(listing)?;
            }
            let total = builder.finish().total();
            Ok((total.bytes, total.allocated))
        };
        let apply_lane = |layout: Layout, sizes: &[(u64, u64)]| -> Result<(u64, u64)> {
            let mut index = Index::new("/root");
            index.apply(&Observation::new(upserts(layout, sizes)))?;
            let total = index.total();
            Ok((total.bytes, total.allocated))
        };
        let routes =
            |layout: Layout, sizes: &[(u64, u64)]| -> Vec<(&'static str, Result<(u64, u64)>)> {
                vec![
                    ("the summary fold", summary_fold(layout, sizes, false)),
                    ("the classifying summary fold", summary_fold(layout, sizes, true)),
                    ("the detached builder", builder(layout, sizes, false)),
                    ("the folding builder", builder(layout, sizes, true)),
                    ("the apply lane", apply_lane(layout, sizes)),
                ]
            };

        let half = u64::MAX / 2 + 1;
        for layout in [Layout::OneDirectory, Layout::DirectoryEach] {
            for (sizes, counter) in [
                (&[(half, 0), (half, 0), (half, 0)][..], "bytes"),
                (&[(0, half), (0, half)][..], "allocated bytes"),
            ] {
                for (route, outcome) in routes(layout, sizes) {
                    match outcome {
                        Err(Error::UnrepresentableTotal { counter: refused, .. }) => {
                            assert_eq!(refused, counter, "{route}, {layout:?}");
                        }
                        other => panic!(
                            "{route}, {layout:?}: expected the {counter} total refused, got {other:?}"
                        ),
                    }
                }
            }
            let exact = [(half, half), (half - 1, half - 1)];
            for (route, outcome) in routes(layout, &exact) {
                assert_eq!(
                    outcome.expect("an exact fit is representable"),
                    (u64::MAX, u64::MAX),
                    "{route}, {layout:?}"
                );
            }
        }
    }

    #[test]
    #[cfg(unix)]
    fn an_unreadable_stored_header_never_authorizes_live_replacement() {
        use std::os::unix::fs::PermissionsExt;
        if !crate::test_support::require_permission_bits() {
            return;
        }
        let root = tempfile::tempdir().expect("root");
        let cache = tempfile::tempdir().expect("cache");
        let snapshot = cache.path().join("snapshot.fdu");
        fs::write(root.path().join(".gitignore"), b"ignored\n").expect("control");
        let observed = crate::query::Basis {
            root: root.path().into(),
            scope: crate::query::Scope::default(),
            content: crate::content::AnalysisSet::NONE,
        };
        let delivery = Delivery::new(CachePolicy::Auto, Some(snapshot.clone()));
        crate::open(&observed, &delivery).expect("stronger snapshot");
        let original = fs::read(&snapshot).expect("original image");
        let basis = crate::query::Basis {
            scope: crate::query::Scope { read_controls: false, ..Default::default() },
            ..observed
        };
        let (mut index, _) =
            crate::open(&basis, &Delivery::new(CachePolicy::Off, None)).expect("fresh blind index");
        let request = Request::new(basis, Query::default(), SystemTime::now());
        let plan = plan(&request, &delivery, Route::Refresh).expect("plan");
        fs::set_permissions(&snapshot, fs::Permissions::from_mode(0o000))
            .expect("deny header read");
        let nonwriting = Delivery { cache: CachePolicy::Off, ..delivery.clone() };
        let nonwriting_plan =
            super::plan(&request, &nonwriting, Route::Refresh).expect("nonwriting plan");
        assert!(
            !crate::persist_index_changes(&index, &nonwriting_plan, true, every_unit())
                .expect("nonwriting policy never reads the header")
        );
        fs::write(root.path().join("fresh.txt"), b"fresh").expect("mutation");
        crate::refresh(
            &mut index,
            &request.basis,
            &Delivery { cache: CachePolicy::Off, ..delivery.clone() },
        )
        .expect("off refresh does not inspect cache state");
        let result = crate::persist_index_changes(&index, &plan, true, every_unit());
        fs::set_permissions(&snapshot, fs::Permissions::from_mode(0o600)).expect("restore");
        assert!(
            result.is_err(),
            "a writable parent must not let unknown identity authorize replacement"
        );
        assert_eq!(fs::read(&snapshot).expect("retained image"), original);
    }

    #[test]
    fn refresh_rejects_another_root_before_mutating_or_persisting() {
        let a = tempfile::tempdir().expect("root a");
        let b = tempfile::tempdir().expect("root b");
        let cache = tempfile::tempdir().expect("cache");
        let basis = crate::query::Basis {
            root: a.path().into(),
            scope: crate::query::Scope::default(),
            content: crate::content::AnalysisSet::NONE,
        };
        let (mut index, _) =
            crate::open(&basis, &Delivery::new(CachePolicy::Off, None)).expect("open a");
        fs::write(a.path().join("new"), b"new facts").expect("mutation a");
        let before = index.clock();
        let snapshot = cache.path().join("snapshot.fdu");
        let wrong = crate::query::Basis { root: b.path().into(), ..basis.clone() };
        let delivery = Delivery::new(CachePolicy::Auto, Some(snapshot.clone()));
        let error = crate::refresh(&mut index, &wrong, &delivery).expect_err("different root");
        assert!(matches!(
            error,
            Error::InvalidRequest(crate::query::RequestError::RootMismatch { .. })
        ));
        assert_eq!(index.clock(), before);
        assert!(!snapshot.exists());
        let alias = crate::query::Basis { root: a.path().join("."), ..basis };
        crate::refresh(&mut index, &alias, &delivery).expect("same root spelling");
        assert_eq!(index.total().files, 1);
        #[cfg(unix)]
        {
            let link = cache.path().join("root-alias");
            std::os::unix::fs::symlink(a.path(), &link).expect("root alias");
            let symlink_basis = crate::query::Basis { root: link, ..alias };
            crate::refresh(&mut index, &symlink_basis, &delivery)
                .expect("same canonical root through symlink");
        }
    }

    #[test]
    fn unchanged_refresh_replaces_an_incompatible_stored_baseline() {
        let root = tempfile::tempdir().expect("root");
        let other = tempfile::tempdir().expect("other root");
        let cache = tempfile::tempdir().expect("cache");
        fs::write(root.path().join("file"), b"retained").expect("file");
        let basis = crate::query::Basis {
            root: root.path().into(),
            scope: crate::query::Scope::default(),
            content: crate::content::AnalysisSet::NONE,
        };
        let delivery = Delivery::new(CachePolicy::Auto, Some(cache.path().join("snapshot.fdu")));
        for wrong_root in [false, true] {
            let wrong = if wrong_root {
                crate::query::Basis { root: other.path().into(), ..basis.clone() }
            } else {
                crate::query::Basis {
                    scope: crate::query::Scope { max_depth: Some(0), ..basis.scope.clone() },
                    ..basis.clone()
                }
            };
            crate::open(&wrong, &Delivery { cache: CachePolicy::On, ..delivery.clone() })
                .expect("incompatible snapshot");
            let (mut index, _) = crate::open(&basis, &Delivery::new(CachePolicy::Off, None))
                .expect("retained index");
            let refreshed =
                crate::refresh(&mut index, &basis, &delivery).expect("refresh reseeds cache");
            assert!(!refreshed.apply.mutated(), "the existing index was already current");
            let (cached, _) = crate::open(&basis, &Delivery { stale_ok: true, ..delivery.clone() })
                .expect("cache-only can now answer");
            assert_eq!(cached.total().bytes, 8);
        }
    }

    #[test]
    fn refreshed_metadata_and_content_are_visible_to_a_later_cache_only_open() {
        let root = tempfile::tempdir().expect("root");
        let cache = tempfile::tempdir().expect("cache");
        let path = root.path().join("note.txt");
        fs::write(&path, b"old\n").expect("old file");
        let basis = crate::query::Basis {
            root: root.path().into(),
            scope: crate::query::Scope::default(),
            content: crate::content::AnalysisSet::NONE.with_lines(),
        };
        let delivery = Delivery::new(CachePolicy::Auto, Some(cache.path().join("snapshot.fdu")));
        let (mut index, _) = crate::open(&basis, &delivery).expect("initial open");
        fs::write(&path, b"new longer text\nsecond line\n").expect("mutation");
        let refreshed = crate::refresh(&mut index, &basis, &delivery).expect("refresh");
        assert!(refreshed.is_complete());
        let (cached, report) = crate::open(&basis, &Delivery { stale_ok: true, ..delivery })
            .expect("cache-only sees refreshed tiers");
        assert_eq!(report.path_taken, OpenPath::CacheOnly);
        assert_eq!(cached.total(), index.total());
        assert_eq!(
            cached.total().bytes,
            u64::try_from(b"new longer text\nsecond line\n".len()).expect("length")
        );
        assert_eq!(report.content_cache.hits, 1);
        let original = index
            .content()
            .expect("fresh content")
            .file(Path::new("note.txt"))
            .expect("fresh file");
        let restored = cached
            .content()
            .expect("restored content")
            .file(Path::new("note.txt"))
            .expect("restored file");
        assert_eq!(restored, original);
    }

    /// One root with one file and one empty directory, and a writing delivery whose
    /// snapshot lives in its own directory so a test can make that directory read-only.
    #[cfg(unix)]
    fn owed_persistence_fixture()
    -> (tempfile::TempDir, tempfile::TempDir, crate::query::Basis, Delivery) {
        let root = tempfile::tempdir().expect("root");
        let cache = tempfile::tempdir().expect("cache");
        fs::create_dir(root.path().join("locked")).expect("locked dir");
        fs::write(root.path().join("first"), b"first").expect("first file");
        let basis = crate::query::Basis {
            root: root.path().into(),
            scope: crate::query::Scope::default(),
            content: crate::content::AnalysisSet::NONE,
        };
        let delivery = Delivery::new(CachePolicy::Auto, Some(cache.path().join("snapshot.fdu")));
        (root, cache, basis, delivery)
    }

    /// The files a cache-only open of `delivery`'s snapshot answers with.
    #[cfg(unix)]
    fn cached_files(basis: &crate::query::Basis, delivery: &Delivery) -> u64 {
        let cache_only = Delivery { stale_ok: true, ..delivery.clone() };
        crate::open(basis, &cache_only).expect("cache-only open").0.total().files
    }

    /// A refresh whose metadata write failed leaves the index holding facts the snapshot
    /// lacks; the next refresh must write them even though it changes nothing itself.
    ///
    /// The metadata write used to be keyed to the pass that ran it: a later pass that
    /// mutated nothing wrote nothing, so a snapshot that missed one write missed the
    /// facts for good, and cache-only reads answered older facts than the index held.
    #[test]
    #[cfg(unix)]
    fn an_unchanged_refresh_repeats_the_metadata_write_a_failed_refresh_owed() {
        use std::os::unix::fs::PermissionsExt;
        if !crate::test_support::require_permission_bits() {
            return;
        }
        let (root, cache, basis, delivery) = owed_persistence_fixture();
        let (mut index, _) = crate::open(&basis, &delivery).expect("initial open");
        assert_eq!(cached_files(&basis, &delivery), 1);

        fs::write(root.path().join("second"), b"second").expect("second file");
        fs::set_permissions(cache.path(), fs::Permissions::from_mode(0o555)).expect("deny write");
        let failed = crate::refresh(&mut index, &basis, &delivery);
        fs::set_permissions(cache.path(), fs::Permissions::from_mode(0o755)).expect("restore");
        assert!(failed.is_err(), "a read-only cache directory fails the write");
        assert_eq!(index.total().files, 2, "the index advanced before the write");
        assert_eq!(cached_files(&basis, &delivery), 1, "the failed write left the old image");

        let unchanged = crate::refresh(&mut index, &basis, &delivery).expect("unchanged refresh");
        assert!(unchanged.is_complete());
        assert!(!unchanged.apply.mutated(), "nothing changed between the passes");
        assert_eq!(cached_files(&basis, &delivery), 2, "the owed write ran");

        // Paid once: the next unchanged pass has nothing to write.
        let snapshot = delivery.cache_path.as_deref().expect("path");
        let written = fs::metadata(snapshot).expect("snapshot").modified().expect("mtime");
        crate::refresh(&mut index, &basis, &delivery).expect("settled refresh");
        assert_eq!(fs::metadata(snapshot).expect("snapshot").modified().expect("mtime"), written);
    }

    /// The same debt when the failed write is the one a warm `open` started: a caller
    /// keeping the index through [`crate::open_with_pending_save`] keeps the debt too.
    #[test]
    #[cfg(unix)]
    fn an_unchanged_refresh_repeats_the_metadata_write_a_failed_open_owed() {
        use std::os::unix::fs::PermissionsExt;
        if !crate::test_support::require_permission_bits() {
            return;
        }
        let (root, cache, basis, delivery) = owed_persistence_fixture();
        crate::open(&basis, &delivery).expect("complete open writes the snapshot");
        fs::write(root.path().join("second"), b"second").expect("second file");
        fs::set_permissions(cache.path(), fs::Permissions::from_mode(0o555)).expect("deny write");
        let opened = crate::open_with_pending_save(&basis, &delivery);
        // Joined before the directory is writable again: the write runs in the background.
        let outcome = opened.map(|(index, report, pending)| (index, report, pending.join()));
        fs::set_permissions(cache.path(), fs::Permissions::from_mode(0o755)).expect("restore");
        let (index, report, joined) = outcome.expect("the open itself succeeds");
        assert_eq!(report.path_taken, OpenPath::WarmRevalidate);
        assert!(joined.is_err(), "the startup write failed");
        let mut index = std::sync::Arc::into_inner(index).expect("the writer released the index");
        assert_eq!(cached_files(&basis, &delivery), 1);

        let unchanged = crate::refresh(&mut index, &basis, &delivery).expect("unchanged refresh");
        assert!(!unchanged.apply.mutated(), "nothing changed between the passes");
        assert_eq!(cached_files(&basis, &delivery), 2, "the owed write ran");
    }

    /// A partial refresh cannot write the entry tier; once the tree is readable again a
    /// complete refresh delivers the partial pass's facts to the snapshot.
    ///
    /// Restoring the directory's permissions updates its change time, so on a POSIX host
    /// the recovering pass reports that directory as updated and would write on its own
    /// account. The failed-write tests above are the ones that prove the debt is carried;
    /// this one guards that a partial pass's verified facts reach the snapshot at all.
    #[test]
    #[cfg(unix)]
    fn a_complete_refresh_persists_the_facts_a_partial_refresh_could_not() {
        use std::os::unix::fs::PermissionsExt;
        if !crate::test_support::require_permission_bits() {
            return;
        }
        let (root, _cache, basis, delivery) = owed_persistence_fixture();
        let locked = root.path().join("locked");
        let (mut index, _) = crate::open(&basis, &delivery).expect("initial open");
        assert_eq!(index.total().files, 1);

        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("deny read");
        fs::write(root.path().join("second"), b"second").expect("second file");
        let partial = crate::refresh(&mut index, &basis, &delivery);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("restore");
        let partial = partial.expect("partial refresh");
        assert!(!partial.is_complete(), "the locked directory made the pass partial");
        assert!(partial.apply.mutated(), "the second file was inserted");
        assert_eq!(index.total().files, 2);
        assert_eq!(cached_files(&basis, &delivery), 1, "a partial pass never writes entries");

        let complete = crate::refresh(&mut index, &basis, &delivery).expect("complete refresh");
        assert!(complete.is_complete(), "{:?}", complete.scan.errors);
        assert_eq!(cached_files(&basis, &delivery), 2, "the complete pass wrote the facts");
    }

    #[test]
    fn cache_only_refusals_name_location_root_and_absence_separately() {
        let root = tempfile::tempdir().expect("root");
        let other = tempfile::tempdir().expect("other root");
        let cache = tempfile::tempdir().expect("cache");
        let basis = crate::query::Basis {
            root: root.path().into(),
            scope: crate::query::Scope::default(),
            content: crate::content::AnalysisSet::NONE,
        };
        let snapshot = cache.path().join("snapshot.fdu");
        let message = |delivery: &Delivery| {
            crate::open(&basis, delivery).expect_err("cache-only refusal").to_string()
        };
        let no_location = message(&Delivery::stale_ok(None));
        assert!(no_location.contains("no cache location"), "{no_location}");
        assert!(!no_location.contains("`on`"), "no write can succeed without a location");
        let missing = message(&Delivery::stale_ok(Some(snapshot.clone())));
        assert!(missing.contains("no usable snapshot"), "{missing}");
        assert!(missing.contains("with the `on` cache policy"), "{missing}");
        let other_basis = crate::query::Basis { root: other.path().into(), ..basis.clone() };
        crate::open(&other_basis, &Delivery::new(CachePolicy::Auto, Some(snapshot.clone())))
            .expect("other snapshot");
        let wrong_root = message(&Delivery::stale_ok(Some(snapshot)));
        assert!(wrong_root.contains("different root"), "{wrong_root}");
    }

    #[test]
    fn route_delivery_matrix_rejects_contracts_the_route_cannot_execute() {
        let basis = crate::query::Basis {
            root: ".".into(),
            scope: crate::query::Scope::default(),
            content: crate::content::AnalysisSet::NONE,
        };
        let request = Request::new(basis, Query::default(), SystemTime::now());
        for delivery in Delivery::enumerate() {
            for route in
                [Route::OneShot, Route::Retained, Route::Refresh, Route::Watch, Route::Opened]
            {
                let result = plan(&request, &delivery, route);
                let forbidden = delivery.stale_ok
                    && (delivery.watch.is_some()
                        || matches!(route, Route::Watch | Route::Refresh)
                        || delivery.cache == CachePolicy::Off)
                    || route == Route::Opened
                        && (delivery.cache != CachePolicy::Off
                            || delivery.watch.is_some()
                            || delivery.accept_partial);
                assert_eq!(result.is_err(), forbidden, "{route:?} {delivery:?}");
                if let Ok(plan) = result
                    && route == Route::Opened
                {
                    assert_eq!(plan.load(), Load::None);
                    assert_eq!(plan.verify(), Verify::Filesystem);
                }
            }
        }
    }

    #[test]
    fn an_opened_root_refuses_the_scheduling_it_would_otherwise_drop() {
        // `OpenOptions::into_parts` runs one breadth-first producer whatever the delivery
        // says, and an opened root has no single answer for `accept_partial` to classify.
        // A value the route would silently ignore is refused at planning instead, and the
        // same values plan on a route that executes them.
        let basis = crate::query::Basis {
            root: ".".into(),
            scope: crate::query::Scope::default(),
            content: crate::content::AnalysisSet::NONE,
        };
        let request = Request::new(basis, Query::default(), SystemTime::now());
        let default = Delivery::new(CachePolicy::Off, None);
        let plan_opened = plan(&request, &default, Route::Opened).expect("defaults plan");
        assert_eq!(plan_opened.delivery().batch_size, default.batch_size);
        let unhonored = [
            (
                "scan workers",
                Delivery {
                    workers: crate::query::Workers { scan: Some(4), ..default.workers },
                    ..default.clone()
                },
            ),
            (
                "depth-first order",
                Delivery { order: crate::ScanOrder::DepthFirst, ..default.clone() },
            ),
            ("accept partial", Delivery { accept_partial: true, ..default.clone() }),
        ];
        for (case, delivery) in unhonored {
            let refused = plan(&request, &delivery, Route::Opened).expect_err(case);
            assert!(
                matches!(
                    refused,
                    crate::query::RequestError::DeliveryUnsupported { route: "opened", .. }
                ),
                "{case}: {refused}"
            );
            plan(&request, &delivery, Route::Retained)
                .unwrap_or_else(|error| panic!("{case} executes on a retained route: {error}"));
        }
        // A larger batch is honored, so it is not refused.
        let batched = Delivery { batch_size: default.batch_size * 2, ..default };
        let plan_batched = plan(&request, &batched, Route::Opened).expect("batch size plans");
        assert_eq!(plan_batched.delivery().batch_size, batched.batch_size);
    }

    #[test]
    fn tier_writes_depend_only_on_authorization_and_observed_facts() {
        // Which routes are authorized is `plan`'s decision, pinned by
        // `auto_persists_where_a_later_request_reads_what_it_stores`; this pins what each
        // tier does with the authorization it was given.
        let routes = [Route::OneShot, Route::Retained, Route::Refresh, Route::Watch, Route::Opened];
        for (delivery, persist) in
            Delivery::enumerate().flat_map(|delivery| [(delivery.clone(), false), (delivery, true)])
        {
            for bits in 0_u8..64 {
                let facts = RunFacts {
                    entries_verified: bits & 1 != 0,
                    entries_changed: bits & 2 != 0,
                    content_changed: bits & 4 != 0,
                    content_requested: bits & 8 != 0,
                    projected: bits & 16 != 0,
                    paired_entries: bits & 32 != 0,
                };
                let allowed = persist;
                let expected = SaveTargets {
                    metadata: allowed
                        && facts.entries_verified
                        && facts.entries_changed
                        && !facts.projected,
                    content: allowed
                        && facts.content_requested
                        && facts.content_changed
                        && (facts.entries_verified || facts.paired_entries),
                };
                for route in routes {
                    let plan = Plan {
                        basis: crate::query::Basis {
                            root: ".".into(),
                            scope: crate::query::Scope::default(),
                            content: crate::content::AnalysisSet::NONE,
                        },
                        route,
                        retained: RetainedState::FullIndex,
                        load: Load::Snapshot,
                        verify: Verify::Filesystem,
                        persist,
                        delivery: delivery.clone(),
                    };
                    assert_eq!(plan.writes(facts), expected, "{route:?} {delivery:?} {facts:?}");
                    let unavailable = Plan {
                        delivery: Delivery { cache_path: None, ..delivery.clone() },
                        ..plan
                    };
                    assert!(unavailable.writes(facts).none());
                }
            }
        }
    }

    fn planned(config: &OpenFixture, query: &Query) -> Plan {
        let (request, delivery) = split(Path::new("."), config, query);
        plan(&request, &delivery, Route::OneShot).expect("valid plan")
    }

    fn summary_query() -> Query {
        Query { views: vec![ViewSpec::Summary], ..Query::default() }
    }

    /// The request and the delivery a test's `OpenFixture` spells, split the way the two
    /// models now divide it: what the answer says, and how it is carried out.
    fn split(root: &Path, config: &OpenFixture, query: &Query) -> (Request, Delivery) {
        let (basis, delivery) = config.split(root);
        (Request::new(basis, query.clone(), std::time::UNIX_EPOCH), delivery)
    }

    /// [`prepare_report`] as these tests ask for it: one configuration, one query.
    fn prepared(
        root: &Path,
        config: &OpenFixture,
        query: &Query,
    ) -> Result<(Report, PendingSave, PerformanceSummary)> {
        let (request, delivery) = split(root, config, query);
        prepare_report(&request, &delivery)
    }

    /// [`prepared`], keeping the scan diagnostics.
    fn prepared_with_diagnostics(
        root: &Path,
        config: &OpenFixture,
        query: &Query,
    ) -> Result<(Report, PendingSave, PerformanceSummary, Option<crate::scan::ScanDiagnostics>)>
    {
        let (request, delivery) = split(root, config, query);
        prepare_report_with_scan_diagnostics(&request, &delivery)
    }

    fn config(policy: CachePolicy, cache_path: Option<PathBuf>) -> OpenFixture {
        OpenFixture { scan: ScanConfig::default(), cache_path, policy, ..OpenFixture::default() }
    }

    /// [`config`] with `.gitignore` observation turned off.
    fn blind(policy: CachePolicy, cache_path: Option<PathBuf>) -> OpenFixture {
        OpenFixture {
            scan: ScanConfig { read_controls: false, ..ScanConfig::default() },
            ..config(policy, cache_path)
        }
    }

    fn controls_config(
        policy: CachePolicy,
        cache_path: PathBuf,
        read_controls: bool,
    ) -> OpenFixture {
        OpenFixture {
            scan: ScanConfig { read_controls, ..ScanConfig::default() },
            cache_path: Some(cache_path),
            policy,
            ..OpenFixture::default()
        }
    }

    /// `fixture`, answered from its snapshot alone.
    fn stale(fixture: OpenFixture) -> OpenFixture {
        OpenFixture { stale_ok: true, ..fixture }
    }

    fn seed_controls_snapshot(root: &Path, cache_path: PathBuf) {
        fs::write(root.join(".gitignore"), b"ignored.log\n").expect("control file");
        fs::write(root.join("ignored.log"), b"ignored").expect("ignored file");
        crate::open_fixture(root, &controls_config(CachePolicy::Auto, cache_path, true))
            .expect("seed controls-on snapshot");
    }

    #[test]
    fn planner_uses_compact_state_only_when_the_request_proves_it_is_sufficient() {
        let off = blind(CachePolicy::Off, Some(PathBuf::from("unused.fdu")));
        assert_eq!(planned(&off, &summary_query()).retained, RetainedState::Summary);

        for policy in [CachePolicy::Auto, CachePolicy::On] {
            let unavailable = blind(policy, None);
            assert_eq!(planned(&unavailable, &summary_query()).retained, RetainedState::Summary);
        }

        let mut several_views = summary_query();
        several_views.views.push(ViewSpec::Types);
        assert_eq!(planned(&off, &several_views).retained, RetainedState::FullIndex);

        let mut filtered = summary_query();
        filtered.selection.include.push(Pattern::parse("*.rs").expect("pattern"));
        assert_eq!(planned(&off, &filtered).retained, RetainedState::FullIndex);

        // Changed deliberately by fdu-1ovb. The reducer classifies each entry with the
        // control table the index would hold, so the default summary, whose row carries an
        // ignored share, no longer needs the index; this assertion used to expect
        // `FullIndex`. `compact_summary_equals_the_indexed_summary_under_every_control_case`
        // is what licenses the change.
        let observing = config(CachePolicy::Off, None);
        assert!(observing.scan.read_controls, "observation is the default");
        assert_eq!(planned(&observing, &summary_query()).retained, RetainedState::Summary);
        // Selecting by ignored state is a filter, and a narrowed population is one retained
        // in the scope as well: both still need the index, whose traversal answers them.
        let mut by_ignored = summary_query();
        by_ignored.selection.ignored = IgnoredEntries::Exclude;
        assert_eq!(planned(&observing, &by_ignored).retained, RetainedState::FullIndex);
        for population in [IgnoredEntries::Exclude, IgnoredEntries::Only] {
            let narrowed = OpenFixture {
                scan: ScanConfig { population, ..ScanConfig::default() },
                ..config(CachePolicy::Off, None)
            };
            let mut query = summary_query();
            query.selection.ignored = population;
            assert_eq!(planned(&narrowed, &query).retained, RetainedState::FullIndex);
        }
    }

    #[test]
    fn an_available_snapshot_does_not_force_the_index_for_a_metadata_summary() {
        // A loaded snapshot cannot save the work an unfiltered metadata summary is
        // already doing: revalidation stats every entry regardless, so retaining the
        // index and writing it back is additive cost with nothing to amortise it. The
        // compact tier stays selected so the common one-shot totals request pays for a
        // walk and nothing else.
        let cached = blind(CachePolicy::Auto, Some(PathBuf::from("cache.fdu")));
        assert_eq!(
            planned(&cached, &summary_query()).retained,
            RetainedState::Summary,
            "a present snapshot must not force the index"
        );
    }

    #[test]
    fn deliveries_whose_intent_is_the_snapshot_itself_still_retain_the_index() {
        // These two are not cost decisions. A stale answer must come without touching the
        // tree, so it has no scan to reduce; `On` is an explicit request to leave a
        // current snapshot, which means materialising the index that gets written.
        let cached = || blind(CachePolicy::Auto, Some(PathBuf::from("cache.fdu")));
        for (name, delivery) in [
            ("stale", stale(cached())),
            ("on", OpenFixture { policy: CachePolicy::On, ..cached() }),
        ] {
            assert_eq!(
                planned(&delivery, &summary_query()).retained,
                RetainedState::FullIndex,
                "{name} needs the index to honour its contract"
            );
        }
    }

    /// A cache directory is a cache location to the planner, as the file it names for the
    /// root is, so a delivery naming either plans one route (review D7 on #192): `On` with
    /// a directory keeps the index it writes rather than planning the uncached tier.
    #[test]
    fn a_cache_directory_plans_as_the_file_it_names() {
        let root = tempfile::tempdir().expect("root");
        let cache = tempfile::tempdir().expect("cache dir");
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let shape = |plan: Plan| (plan.retained, plan.load, plan.verify, plan.persist);
        for policy in [CachePolicy::Auto, CachePolicy::On, CachePolicy::Off] {
            for query in [summary_query(), tree.clone()] {
                let (request, delivery) = split(root.path(), &blind(policy, None), &query);
                let directory = under(cache.path(), &delivery);
                let file = directory.for_root(root.path()).expect("resolved");
                assert!(file.cache_path.is_some() && file.cache_dir.is_none());
                assert_eq!(
                    shape(plan(&request, &directory, Route::OneShot).expect("plan")),
                    shape(plan(&request, &file, Route::OneShot).expect("plan")),
                    "{policy:?} {:?}",
                    query.views
                );
            }
        }
        let (request, delivery) = split(root.path(), &blind(CachePolicy::On, None), &tree);
        let planned = plan(&request, &under(cache.path(), &delivery), Route::OneShot);
        assert_eq!(planned.expect("plan").retained, RetainedState::FullIndex);
    }

    #[test]
    fn a_one_shot_metadata_query_does_not_read_the_snapshot_it_cannot_use() {
        // Revalidation stats every entry regardless of what the snapshot holds, so for
        // a metadata query the load and the reconciliation against it are additive cost:
        // measured on macOS/APFS over 494,031 entries, warm revalidation cost 4.8 s
        // against 3.6 s for the cold path. This holds for every view, not just the
        // compact summary — the tree default was the measured case.
        let mut tree_query = summary_query();
        tree_query.views = vec![ViewSpec::Tree];
        for policy in [CachePolicy::Auto, CachePolicy::On] {
            let cached = config(policy, Some(PathBuf::from("cache.fdu")));
            assert!(
                planned(&cached, &tree_query).load != Load::Snapshot,
                "{policy:?} must not pay for a read that saves no work"
            );
        }
    }

    #[test]
    fn the_snapshot_is_read_where_reading_pays_or_is_the_contract() {
        // A stale answer comes from the snapshot; reading it is the request itself.
        let only = stale(config(CachePolicy::Auto, Some(PathBuf::from("cache.fdu"))));
        assert_eq!(planned(&only, &summary_query()).load, Load::Snapshot);

        // Analysis reuses the content sidecar, which avoids re-reading file bodies —
        // the one measured case where a warm read wins (639 ms to 325 ms).
        let analyzed = OpenFixture {
            analysis: crate::content::AnalysisRequest {
                profile: crate::content::AnalysisSet::NONE.with_code(),
                ..Default::default()
            },
            ..config(CachePolicy::Auto, Some(PathBuf::from("cache.fdu")))
        };
        assert_eq!(planned(&analyzed, &summary_query()).load, Load::Snapshot);

        // `Off` never reads by definition.
        let never = config(CachePolicy::Off, Some(PathBuf::from("cache.fdu")));
        assert_eq!(planned(&never, &summary_query()).load, Load::None);
    }

    #[test]
    fn auto_persists_where_a_later_request_reads_what_it_stores() {
        // The policy table in one place. A one-shot metadata report under `Auto` leaves
        // nothing: no later one-shot report reads it, and it cost 0.26 s of a 1.51 s
        // default run on a million-entry Linux tree. Analysis keeps its sidecar and the
        // snapshot it pairs with; retained routes are their own later reader. `On` writes
        // everywhere a verified answer is produced, `Off` and a stale answer nowhere.
        let cache = Some(PathBuf::from("cache.fdu"));
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let persists = |fixture: &OpenFixture, query: &Query, route: Route| {
            let (request, delivery) = split(Path::new("."), fixture, query);
            plan(&request, &delivery, route).expect("valid plan").persists()
        };
        for (policy, one_shot, analysis, retained) in [
            (CachePolicy::Auto, false, true, true),
            (CachePolicy::On, true, true, true),
            (CachePolicy::Off, false, false, false),
        ] {
            let metadata = config(policy, cache.clone());
            assert_eq!(persists(&metadata, &tree, Route::OneShot), one_shot, "{policy:?}");
            assert_eq!(
                persists(&analyzing(metadata.clone()), &tree, Route::OneShot),
                analysis,
                "{policy:?} with analysis"
            );
            for route in [Route::Retained, Route::Refresh, Route::Watch] {
                assert_eq!(persists(&metadata, &tree, route), retained, "{policy:?} {route:?}");
            }
        }
        let stale_answer = stale(config(CachePolicy::On, cache));
        assert!(!persists(&stale_answer, &tree, Route::OneShot), "a stale answer writes nothing");
        assert!(!persists(&stale_answer, &tree, Route::Retained), "a stale answer writes nothing");
    }

    #[test]
    fn an_analysis_request_never_selects_the_compact_summary_tier() {
        // Analysis reads file contents keyed by retained entries and writes its own
        // sidecar, so the aggregate-only tier cannot answer it even though the request
        // otherwise looks like the uncached unfiltered summary the planner compacts.
        let off = blind(CachePolicy::Off, None);
        assert_eq!(planned(&off, &summary_query()).retained, RetainedState::Summary);

        for profile in [
            crate::content::AnalysisSet::NONE.with_lines(),
            crate::content::AnalysisSet::NONE.with_code(),
            crate::content::AnalysisSet::NONE.with_words(),
            crate::content::AnalysisSet::ALL,
        ] {
            let analyzed = OpenFixture {
                analysis: crate::content::AnalysisRequest { profile, ..Default::default() },
                ..blind(CachePolicy::Off, None)
            };
            assert_eq!(
                planned(&analyzed, &summary_query()).retained,
                RetainedState::FullIndex,
                "{profile:?} must retain the index"
            );
        }
    }

    #[test]
    fn a_repeated_one_shot_report_scans_cold_while_open_still_revalidates() {
        // The same snapshot, two consumers, two right answers. A one-shot report cannot
        // amortise a snapshot load, so its second run scans cold again; a caller holding
        // the index through `open` amortises it across everything that follows, so its
        // second open still takes the warm path. Both report truthfully.
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("file.txt"), b"contents").expect("file");
        let cache = tempfile::tempdir().expect("cache dir");
        let auto = config(CachePolicy::Auto, Some(cache.path().join("cache.fdu")));
        let on = OpenFixture { policy: CachePolicy::On, ..auto.clone() };
        let mut tree_query = summary_query();
        tree_query.views = vec![ViewSpec::Tree];

        let (first, pending, _) = prepared(root.path(), &on, &tree_query).expect("first report");
        pending.join().expect("first save");
        assert_eq!(first.provenance.source, ReportSource::ColdScan);
        assert!(on.cache_path.as_deref().expect("path").exists(), "`on` persists");

        let (second, pending, performance) =
            prepared(root.path(), &auto, &tree_query).expect("second report");
        pending.join().expect("second save");
        assert_eq!(
            second.provenance.source,
            ReportSource::ColdScan,
            "a repeated one-shot must not pay for a read that saves no work"
        );
        assert_eq!(performance.walked_files, 1, "the walk still happened");

        // A default report and a default `open` both observe control state, so they share
        // one snapshot scope and the `open` starts from the report's snapshot.
        let (_, open_report) = crate::open_fixture(root.path(), &auto).expect("library open");
        assert_eq!(
            open_report.path_taken,
            OpenPath::WarmRevalidate,
            "a caller holding the index still amortises the load"
        );
    }

    #[test]
    fn a_stale_answer_reads_what_an_on_report_leaves_and_auto_leaves_nothing() {
        // `auto` skips the write a one-shot metadata report cannot use, so a stale answer
        // after it has nothing to read and says how to leave something; `on` is that way,
        // and what it leaves is answered from without touching the tree.
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("file.txt"), b"contents").expect("file");
        let cache = tempfile::tempdir().expect("cache dir");
        let auto = config(CachePolicy::Auto, Some(cache.path().join("cache.fdu")));
        let mut tree_query = summary_query();
        tree_query.views = vec![ViewSpec::Tree];

        let (_, pending, _) = prepared(root.path(), &auto, &tree_query).expect("report");
        assert!(!pending.writes_metadata(), "`auto` starts no metadata write");
        pending.join().expect("nothing to save");
        assert!(!cache.path().join("cache.fdu").exists(), "`auto` leaves nothing");
        let only = stale(config(CachePolicy::Auto, Some(cache.path().join("cache.fdu"))));
        let missing = prepared(root.path(), &only, &tree_query).expect_err("nothing to read");
        assert!(missing.to_string().contains("with the `on` cache policy"), "{missing}");

        let on = OpenFixture { policy: CachePolicy::On, ..auto };
        let (_, pending, _) = prepared(root.path(), &on, &tree_query).expect("report");
        pending.join().expect("save");

        let (from_cache, pending, performance, diagnostics) =
            prepared_with_diagnostics(root.path(), &only, &tree_query).expect("cache-only report");
        pending.join().expect("no save");
        assert_eq!(from_cache.provenance.source, ReportSource::CacheOnly);
        assert_eq!(performance.walked_files, 0, "cache-only never touches the tree");
        assert!(diagnostics.is_none(), "a cache-only open has no scan trace");
    }

    #[test]
    fn controls_on_snapshot_projects_to_an_equivalent_controls_off_cache_only_report() {
        let root = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache dir");
        let cache_path = cache.path().join("cache.fdu");
        fs::create_dir(root.path().join("src")).expect("source dir");
        fs::write(root.path().join("src/lib.rs"), b"library").expect("source file");
        seed_controls_snapshot(root.path(), cache_path.clone());

        let controls_off = stale(controls_config(CachePolicy::Auto, cache_path, false));
        let query = Query {
            views: vec![
                ViewSpec::Summary,
                ViewSpec::Tree,
                ViewSpec::Families,
                ViewSpec::Types,
                ViewSpec::Extensions,
                ViewSpec::Languages,
                ViewSpec::Largest,
                ViewSpec::Recent,
                ViewSpec::Files,
            ],
            ..Query::default()
        };
        let (projected, pending, performance) =
            prepared(root.path(), &controls_off, &query).expect("projected report");
        pending.join().expect("no cache-only save");

        let cold = OpenFixture {
            policy: CachePolicy::Off,
            stale_ok: false,
            cache_path: None,
            ..controls_off
        };
        let (mut expected, pending, _) =
            prepared(root.path(), &cold, &query).expect("controls-off cold report");
        pending.join().expect("no cold save");
        expected.provenance = projected.provenance.clone();

        assert_eq!(performance.source, ReportSource::CacheOnly);
        assert_eq!(projected.scope, cold.scan.scope());
        assert_eq!(projected.ignore_rules, crate::control::ControlCoverage::NotObserved);
        assert_eq!(
            crate::report_format::render(&projected, crate::report_format::Format::Json, false,)
                .expect("compatible report format"),
            crate::report_format::render(&expected, crate::report_format::Format::Json, false,)
                .expect("compatible report format"),
        );
    }

    #[test]
    fn controls_on_snapshot_projects_to_controls_off_auto_report() {
        let root = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache dir");
        let cache_path = cache.path().join("cache.fdu");
        seed_controls_snapshot(root.path(), cache_path.clone());

        let controls_off = OpenFixture {
            analysis: crate::content::AnalysisRequest {
                profile: crate::content::AnalysisSet::NONE.with_lines(),
                ..Default::default()
            },
            ..controls_config(CachePolicy::Auto, cache_path, false)
        };
        let (report, pending, performance) = prepared(root.path(), &controls_off, &summary_query())
            .expect("controls-off warm projection");
        pending.join().expect("save content only");

        assert_eq!(report.provenance.source, ReportSource::WarmRevalidate);
        assert_eq!(report.scope, controls_off.scan.scope());
        assert_eq!(performance.source, ReportSource::WarmRevalidate);
    }

    /// Control sources past both limits, so no scan can observe them without saying so.
    ///
    /// The root rule is longer than the line limit and the nested source is past the
    /// table budget. An observing scan refuses both and records it in its control coverage;
    /// a report whose scope observes no control state read neither.
    fn write_unobservable_controls(root: &Path) {
        let mut rule = vec![b'a'; crate::control::DEFAULT_CONTROL_LINE_LIMIT + 1];
        rule.push(b'\n');
        fs::write(root.join(".gitignore"), rule).expect("oversized rule");
        fs::create_dir(root.join("vendored")).expect("nested directory");
        fs::write(
            root.join("vendored/.gitignore"),
            b"x\n".repeat(crate::control::DEFAULT_CONTROL_BUDGET / 2),
        )
        .expect("oversized source");
    }

    #[test]
    fn a_one_shot_report_observes_control_state_as_its_caller_configures() {
        // A default report reads every `.gitignore`, and a file past a bound is refused and
        // named without ending the report or its snapshot. A report that turns observation
        // off reads neither file, and says so in its report and in any snapshot it writes;
        // `on` makes each one write.
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("file.txt"), b"contents").expect("file");
        write_unobservable_controls(root.path());
        let mut tree_query = summary_query();
        tree_query.views = vec![ViewSpec::Tree];

        for read_controls in [true, false] {
            let cache = tempfile::tempdir().expect("cache dir");
            let cache_path = cache.path().join("cache.fdu");
            let caller = controls_config(CachePolicy::On, cache_path.clone(), read_controls);
            for query in [summary_query(), tree_query.clone()] {
                let (report, pending, _) = prepared(root.path(), &caller, &query)
                    .expect("a refused control file ends nothing");
                pending.join().expect("save");
                assert!(
                    report.status.complete,
                    "a refusal is not a partial: {:?}",
                    report.status.errors
                );
                assert_eq!(report.scope, caller.scan.scope());
                match &report.ignore_rules {
                    crate::control::ControlCoverage::Observed(coverage) => {
                        assert!(read_controls, "observed only when asked");
                        assert_eq!(coverage.refused, 2, "{coverage:?}");
                        assert_eq!(report.notes.len(), 2, "{:?}", report.notes);
                        assert!(
                            report.notes[0].contains("2 ignore files not applied"),
                            "{:?}",
                            report.notes
                        );
                        assert_eq!(
                            report.notes[1],
                            "note: gitignored subtotals are unavailable where governing rules could not be verified"
                        );
                    }
                    crate::control::ControlCoverage::NotObserved => {
                        assert!(!read_controls, "unobserved only when turned off");
                        assert!(report.notes.is_empty(), "{:?}", report.notes);
                    }
                }
            }

            let saved = crate::snapshot::load(&cache_path)
                .expect("load the snapshot")
                .expect("the index tier persisted");
            assert_eq!(saved.scope(), caller.scan.scope());
            assert_eq!(saved.controls().is_ok(), read_controls);
        }
    }

    /// Which failure a run names, and what kind of failure it is, must not depend on how it
    /// was delivered.
    ///
    /// A scope this build cannot honour is refused by every policy, and by a stale answer,
    /// which never scans: under `--stale-ok` the scan that would have refused it never runs,
    /// so the run used to report a snapshot miss instead -- the same request naming two
    /// different failures depending on its delivery, which the path-independence registry
    /// records as `refusal-order` for `--one-filesystem` on Windows. `follow_symlinks` is
    /// the same rule on every platform, so this test runs where the Windows case cannot.
    ///
    /// The refusal is the request model's typed one, not an engine error the surfaces then
    /// classify differently: reporting it as an engine error made the command line exit 1
    /// where Python raised `ValueError`, one request with two kinds of outcome.
    #[test]
    fn a_scope_this_build_cannot_honour_is_refused_before_any_snapshot_is_read() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("file.txt"), b"contents").expect("file");
        let cache = tempfile::tempdir().expect("cache dir");
        let cache_path = cache.path().join("cache.fdu");

        // A usable snapshot exists, so a stale read of a scope this build supports answers
        // from it.
        let warm = config(CachePolicy::On, Some(cache_path.clone()));
        let (_, pending, _) = prepared(root.path(), &warm, &summary_query()).expect("warm");
        pending.join().expect("save");
        let (_, pending, _) = prepared(
            root.path(),
            &stale(config(CachePolicy::Auto, Some(cache_path.clone()))),
            &summary_query(),
        )
        .expect("the snapshot answers a supported scope");
        pending.join().expect("no save");

        let unsupported = ScanConfig { follow_symlinks: true, ..ScanConfig::default() };
        for (policy, stale_ok) in [
            (CachePolicy::Auto, true),
            (CachePolicy::Off, false),
            (CachePolicy::Auto, false),
            (CachePolicy::On, false),
        ] {
            let asked = OpenFixture {
                scan: unsupported.clone(),
                stale_ok,
                ..config(policy, Some(cache_path.clone()))
            };
            let refused = prepared(root.path(), &asked, &summary_query())
                .expect_err("a scope this build cannot honour has no answer at any policy");
            assert!(
                matches!(
                    refused,
                    Error::InvalidRequest(crate::query::RequestError::ScopeUnsupported {
                        axis: crate::query::ScopeAxis::FollowSymlinks,
                        ..
                    })
                ),
                "{policy:?} must refuse the request rather than fail the operation: {refused}"
            );
            assert_eq!(
                refused.to_string(),
                "unsupported scan configuration: follow_symlinks requires cycle, root-boundary, \
                 and filesystem-boundary semantics",
                "{policy:?} must name the scope it cannot honour"
            );
        }
    }

    #[test]
    fn a_report_that_reads_no_gitignore_refuses_to_select_by_ignored_state() {
        // No entry of a scan that read no rule can be shown to be ignored or not, so the
        // request is refused rather than answered with every entry or none.
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join(".gitignore"), b"*.log\n").expect("control file");
        fs::write(root.path().join("debug.log"), b"ignored").expect("ignored file");
        let mut only = summary_query();
        only.selection.ignored = IgnoredEntries::Only;

        // Refused by the request model before anything is scanned: the compact summary
        // tier this request would take reaches no reader, so a check made there would not
        // cover this route at all.
        assert!(matches!(
            prepared(root.path(), &blind(CachePolicy::Off, None), &only),
            Err(Error::InvalidRequest(crate::query::RequestError::IgnoredWithoutObservation(
                IgnoredEntries::Only
            )))
        ));

        let (report, pending, _) =
            prepared(root.path(), &config(CachePolicy::Off, None), &only).expect("observed");
        pending.join().expect("no save");
        let Section::Summary(row) = report.sections[0] else { panic!("a summary") };
        assert_eq!((row.files, row.bytes), (1, 7), "only the ignored file is selected");
    }

    #[test]
    fn an_on_reports_snapshot_serves_either_cache_only_report_but_not_the_reverse() {
        // Every surface reaches this planner observing control state by default, so a
        // snapshot a default-scope report wrote under `on` serves the next one. A cache-only report that
        // turns observation off also answers from it, reading only the all-entry facts. An
        // opted-out snapshot holds no classification, so it cannot serve a default report,
        // and the refusal says why and what recovers.
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("file.txt"), b"contents").expect("file");
        let mut tree_query = summary_query();
        tree_query.views = vec![ViewSpec::Tree];

        for (writer, reader) in [(true, true), (true, false), (false, false), (false, true)] {
            let cache = tempfile::tempdir().expect("cache dir");
            let cache_path = cache.path().join("cache.fdu");
            let write = controls_config(CachePolicy::On, cache_path.clone(), writer);
            let (_, pending, _) =
                prepared(root.path(), &write, &tree_query).expect("writing report");
            pending.join().expect("save");

            let read = stale(controls_config(CachePolicy::Auto, cache_path, reader));
            match prepared(root.path(), &read, &tree_query) {
                Ok((report, pending, _)) => {
                    pending.join().expect("no save");
                    assert!(writer || !reader, "writer {writer} served reader {reader}");
                    assert_eq!(report.provenance.source, ReportSource::CacheOnly);
                    assert_eq!(
                        matches!(report.ignore_rules, crate::control::ControlCoverage::Observed(_)),
                        reader,
                        "a report describes the scope it asked for"
                    );
                }
                Err(Error::Snapshot(message)) => {
                    assert!(!writer && reader, "writer {writer}, reader {reader}: {message}");
                    assert!(message.contains(".gitignore state"), "names the cause: {message}");
                    assert!(message.contains("verified answer"), "names the remedy: {message}");
                }
                Err(other) => panic!("writer {writer}, reader {reader}: {other}"),
            }
        }
    }

    #[test]
    fn a_cache_only_open_answers_from_an_on_reports_snapshot() {
        // A default-scope report and a default `open` share one scope, so the one delivery
        // that forbids a scan answers the `open` from the snapshot the report left under
        // `on`, with the classification the report observed.
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join(".gitignore"), b"*.log\n").expect("control file");
        fs::write(root.path().join("debug.log"), b"ignored").expect("ignored file");
        let cache = tempfile::tempdir().expect("cache dir");
        let cache_path = cache.path().join("cache.fdu");
        let mut tree_query = summary_query();
        tree_query.views = vec![ViewSpec::Tree];

        let on = config(CachePolicy::On, Some(cache_path.clone()));
        let (_, pending, _) = prepared(root.path(), &on, &tree_query).expect("report");
        pending.join().expect("save");

        let only = stale(config(CachePolicy::Auto, Some(cache_path)));
        let (index, report) = crate::open_fixture(root.path(), &only).expect("the shared snapshot");
        assert_eq!(report.path_taken, OpenPath::CacheOnly);
        assert_eq!(index.is_ignored(Path::new("debug.log")).ok(), Some(Some(true)));
    }

    #[test]
    fn an_open_that_opts_out_of_control_state_shares_an_opted_out_reports_snapshot() {
        // A report and an `open` that both turn observation off write and want one scope,
        // so that open answers from the snapshot the report left under `on` without
        // touching the tree, as the one delivery that forbids a scan, and says it cannot
        // classify ignored entries.
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("file.txt"), b"contents").expect("file");
        let cache = tempfile::tempdir().expect("cache dir");
        let cache_path = cache.path().join("cache.fdu");
        let mut tree_query = summary_query();
        tree_query.views = vec![ViewSpec::Tree];

        let on = blind(CachePolicy::On, Some(cache_path.clone()));
        let (_, pending, _) = prepared(root.path(), &on, &tree_query).expect("report");
        pending.join().expect("save");
        assert!(cache_path.exists(), "the report left a snapshot");

        let only = stale(blind(CachePolicy::Auto, Some(cache_path)));
        let (index, report) = crate::open_fixture(root.path(), &only).expect("the shared snapshot");
        assert_eq!(report.path_taken, OpenPath::CacheOnly);
        assert!(matches!(
            index.is_ignored(Path::new("file.txt")),
            Err(Error::ControlStateNotObserved)
        ));
    }

    #[test]
    fn compact_summary_matches_the_indexed_summary_exactly() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::create_dir(root.path().join("src")).expect("directory");
        fs::write(root.path().join("src/lib.rs"), b"library").expect("file");
        fs::write(root.path().join("README.md"), b"read me").expect("file");
        #[cfg(unix)]
        std::os::unix::fs::symlink("README.md", root.path().join("readme-link")).expect("symlink");
        crate::test_support::settle_allocations(root.path());

        let query = summary_query();
        // Two workers so the compact fold exercises StreamingEmission recycle even on
        // a one-vCPU runner (`threads: None` would take the serial walker there).
        let off = OpenFixture {
            scan: ScanConfig { read_controls: false, threads: Some(2), ..ScanConfig::default() },
            ..blind(CachePolicy::Off, None)
        };
        let (compact, pending, performance) =
            prepared(root.path(), &off, &query).expect("compact report");
        pending.join().expect("no pending compact save");
        assert_eq!(performance.walked_files, 2);
        assert_eq!(performance.walked_bytes, 14);

        // This report turns control observation off, so the index it must match exactly is
        // opened under that scope too.
        let (index, _open_report) = crate::open_fixture(root.path(), &off).expect("indexed scan");
        let indexed = report(
            &index,
            &crate::test_support::read_of(&index, query.clone()),
            compact.provenance.generated_at,
            None,
        )
        .expect("report");

        let Section::Summary(compact_row) = compact.sections[0] else {
            panic!("compact plan did not return a summary")
        };
        let Section::Summary(indexed_row) = indexed.sections[0] else {
            panic!("indexed plan did not return a summary")
        };
        assert_eq!(compact_row.files, indexed_row.files);
        assert_eq!(compact_row.dirs, indexed_row.dirs);
        assert_eq!(compact_row.bytes, indexed_row.bytes);
        assert_eq!(compact_row.allocated, indexed_row.allocated);
        assert_eq!(compact_row.newest_file, indexed_row.newest_file);
        assert_eq!(compact.root, indexed.root);
        assert_eq!(compact.scope, indexed.scope);
        assert_eq!(compact.status.complete, indexed.status.complete);
        assert_eq!(compact.provenance.freshness, indexed.provenance.freshness);
    }

    /// One tree for the transient-versus-indexed differential, the scope it is summarized
    /// under, and what the index must say of it, so a case that stopped exercising what it
    /// names fails instead of agreeing vacuously.
    struct ControlCase {
        name: &'static str,
        /// A file the case made unreadable, or a directory it made unsearchable, restored
        /// when the case is dropped so its tree can be removed even after a failed
        /// assertion. Declared before `root`: fields drop in order, and the restore must
        /// precede the removal. Only Unix can make one.
        #[cfg(unix)]
        denied: Option<Unlocked>,
        root: tempfile::TempDir,
        scan: ScanConfig,
        /// Whether the row carries an ignored share, which a refused or unreadable control
        /// file withholds.
        share: bool,
        /// Control files refused.
        refused: u64,
        /// Which files a budget refuses depends on the order controls arrive in, so the two
        /// routes are compared only where that order is fixed: with one worker.
        order_dependent: bool,
        /// Walk errors the case induces.
        errors: bool,
        /// How control lookups under the case's root resolve a case variant of the name.
        lookups: crate::test_support::CaseLookups,
        /// For a tree whose rules sit in a case variant of the name: whether they govern,
        /// which is whether a lookup of `.gitignore` resolves to the variant.
        variant_governs: Option<bool>,
    }

    /// A path a fixture sealed, a file made unreadable or a directory made unsearchable,
    /// restored when dropped so the tree holding it can be removed even after a failed
    /// assertion.
    #[cfg(unix)]
    struct Unlocked(PathBuf);

    #[cfg(unix)]
    impl Drop for Unlocked {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }

    /// A directory that is readable but not searchable, so it lists and then every
    /// child's stat fails with `EACCES`: a subdirectory, a file, and a symlink, whose
    /// `d_type` names them where no stat may (R163-1). The walk reports each child as
    /// an error and holds no entry for any of them, on every route.
    #[cfg(unix)]
    fn seal_search_denied(root: &Path) -> Unlocked {
        use std::os::unix::fs::PermissionsExt;
        let denied = root.join("denied");
        put(root, "denied/sub/inner", b"inner");
        put(root, "denied/f", b"f");
        std::os::unix::fs::symlink("f", denied.join("link")).expect("symlink");
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o400)).expect("deny search");
        Unlocked(denied)
    }

    fn put(root: &Path, path: &str, contents: &[u8]) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("parent directories");
        fs::write(path, contents).expect("fixture file");
    }

    /// Negation, nested files, directory-only and anchored rules, rules below an ignored
    /// directory that try to re-include, a re-included directory, a control file that
    /// ignores itself, and a listing long enough to split across small batches.
    fn rules_tree() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("tempdir");
        let root_path = root.path();
        put(
            root_path,
            ".gitignore",
            b"*.log\n!keep.log\n/anchored.txt\ncache/\nnode_modules/\nvendor/*\n!vendor/keep/\n",
        );
        put(root_path, "a.log", b"alog");
        put(root_path, "keep.log", b"keeplog");
        put(root_path, "anchored.txt", b"anchored");
        put(root_path, "cache", b"a file named like a directory rule");
        put(root_path, "README.md", b"readme!");
        put(root_path, "src/anchored.txt", b"not anchored here");
        put(root_path, "src/x.log", b"xlog-");
        put(root_path, "src/keep.log", b"kept everywhere");
        put(root_path, "src/main.rs", b"fn main() {}");
        put(root_path, "sub/.gitignore", b"!*.log\n*.tmp\n");
        put(root_path, "sub/y.log", b"re-included");
        put(root_path, "sub/z.tmp", b"tmp");
        put(root_path, "sub/cache/data.bin", b"cached bytes");
        put(root_path, "sub/deep/.gitignore", b"*\n!.gitignore\n");
        put(root_path, "sub/deep/f.txt", b"deep");
        put(root_path, "sub/deep/inner/g.txt", b"deeper");
        put(root_path, "node_modules/pkg/.gitignore", b"!*\n");
        put(root_path, "node_modules/pkg/index.js", b"module.exports = 1;");
        put(root_path, "node_modules/pkg/lib/a.js", b"a");
        put(root_path, "vendor/a.c", b"int a;");
        put(root_path, "vendor/keep/k.c", b"int k;");
        put(root_path, "vendor/drop/d.c", b"int d;");
        put(root_path, "selfish/.gitignore", b".gitignore\n*.bak\n");
        put(root_path, "selfish/x.bak", b"backup");
        put(root_path, "selfish/y.txt", b"kept");
        put(root_path, "many/.gitignore", b"*[02468].dat\n");
        for file in 0..40 {
            put(root_path, &format!("many/f{file:02}.dat"), &vec![b'.'; file + 1]);
        }
        root
    }

    /// The control case whose only control-like file is `.GITIGNORE`.
    const CASE_VARIANT: &str = "a case-variant control name";

    /// The control case whose directory lists `.gitignore` beside `.GITIGNORE`.
    const CASE_BOTH: &str = "both spellings of the control name";

    fn control_cases() -> Vec<ControlCase> {
        let case = |name, root, scan, share, refused| ControlCase {
            name,
            root,
            scan,
            share,
            refused,
            order_dependent: false,
            errors: false,
            lookups: crate::test_support::CaseLookups::Host,
            variant_governs: None,
            #[cfg(unix)]
            denied: None,
        };
        let mut cases = vec![
            case("rules", rules_tree(), ScanConfig::default(), true, 0),
            case(
                "rules with hidden entries pruned",
                rules_tree(),
                ScanConfig {
                    hidden: Some(std::sync::Arc::new(crate::HiddenPolicy::prune_hidden(Vec::<
                        std::ffi::OsString,
                    >::new(
                    )))),
                    ..ScanConfig::default()
                },
                true,
                0,
            ),
            case(
                "rules under a depth bound",
                rules_tree(),
                ScanConfig { max_depth: Some(1), ..ScanConfig::default() },
                true,
                0,
            ),
        ];

        let empty = tempfile::tempdir().expect("tempdir");
        put(empty.path(), "only.txt", b"no rules anywhere");
        cases.push(case("no control file", empty, ScanConfig::default(), true, 0));

        // A line over the limit refuses its whole file, whatever order it arrives in.
        let long = tempfile::tempdir().expect("tempdir");
        put(long.path(), ".gitignore", b"*.log\n");
        put(long.path(), "x.log", b"ignored");
        let mut line = vec![b'x'; crate::control::DEFAULT_CONTROL_LINE_LIMIT + 1];
        line.push(b'\n');
        put(long.path(), "long/.gitignore", &line);
        put(long.path(), "long/kept.txt", b"kept");
        put(long.path(), "long/y.log", b"unknown");
        cases.push(case("line limit", long, ScanConfig::default(), false, 1));

        // Each nested file alone exceeds what the root leaves of the budget, so all seventy
        // are refused in any order: more than a note names and more than a report retains.
        let over = tempfile::tempdir().expect("tempdir");
        put(over.path(), ".gitignore", b"*.log\n");
        let mut oversized = vec![b'x'; 200];
        oversized.push(b'\n');
        for directory in 0..70 {
            put(over.path(), &format!("d{directory:02}/.gitignore"), &oversized);
            put(over.path(), &format!("d{directory:02}/f.log"), b"log");
        }
        let limits = crate::control::ControlLimits { budget: Some(256), ..Default::default() };
        cases.push(case(
            "every nested file over the budget",
            over,
            ScanConfig { control_limits: limits, ..ScanConfig::default() },
            false,
            70,
        ));

        // Any two of four fit the budget and no third does: which two is arrival order.
        let competing = tempfile::tempdir().expect("tempdir");
        for (position, directory) in ["a", "b", "c", "d"].into_iter().enumerate() {
            let mut rules = format!("r{position}").into_bytes();
            rules.extend(std::iter::repeat_n(b'y', 100));
            rules.push(b'\n');
            put(competing.path(), &format!("{directory}/.gitignore"), &rules);
            put(competing.path(), &format!("{directory}/file.txt"), b"file");
        }
        let limits = crate::control::ControlLimits { budget: Some(1000), ..Default::default() };
        let mut competing = case(
            "competing for the budget",
            competing,
            ScanConfig { control_limits: limits, ..ScanConfig::default() },
            false,
            2,
        );
        competing.order_dependent = true;
        cases.push(competing);

        // A case variant of the control name governs exactly where a lookup of `.gitignore`
        // resolves to it, as the open git makes does (fdu-0w1b): on a case-insensitive
        // volume, and through folded lookups on a case-sensitive host. Enough entries fill
        // a default batch before the listing reaches `.GITIGNORE` (enumeration order
        // permitting), so the transient fold's probe must find what the listed variant's
        // read and the index find. Hidden pruning drops the variant's row, not its rules.
        let probe = tempfile::tempdir().expect("tempdir");
        for (lookups, governs) in crate::test_support::CaseLookups::on_this_host(probe.path()) {
            for hidden in [None, Some(Vec::<std::ffi::OsString>::new())] {
                let variant = tempfile::tempdir().expect("tempdir");
                put(variant.path(), ".GITIGNORE", b"*.log\n");
                for file in 0..1_200 {
                    put(variant.path(), &format!("f{file:04}.log"), b"log");
                }
                put(variant.path(), "kept.txt", b"kept");
                let scan = ScanConfig {
                    hidden: hidden
                        .map(|allow| std::sync::Arc::new(crate::HiddenPolicy::prune_hidden(allow))),
                    ..ScanConfig::default()
                };
                let mut variant = case(CASE_VARIANT, variant, scan, true, 0);
                variant.lookups = lookups;
                variant.variant_governs = Some(governs);
                cases.push(variant);
            }
        }

        // A case-sensitive directory can list both spellings, and only the exact name
        // governs there, whatever the lookups; a case-insensitive one cannot hold both, and
        // writing the second spelling there rewrites the first file.
        for lookups in
            [crate::test_support::CaseLookups::Host, crate::test_support::CaseLookups::Folded]
        {
            let both = tempfile::tempdir().expect("tempdir");
            put(both.path(), ".gitignore", b"*.log\n");
            put(both.path(), ".GITIGNORE", b"*.tmp\n");
            if fs::read(both.path().join(".gitignore")).expect("read") != b"*.log\n" {
                eprintln!("skipped {CASE_BOTH:?}: the temporary directory is case-insensitive");
                break;
            }
            for file in 0..1_200 {
                put(both.path(), &format!("f{file:04}.tmp"), b"tmp");
            }
            put(both.path(), "x.log", b"log");
            let mut both = case(CASE_BOTH, both, ScanConfig::default(), true, 0);
            both.lookups = lookups;
            cases.push(both);
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            // A control file that is a directory or a symlink applies no rules.
            let shapes = tempfile::tempdir().expect("tempdir");
            put(shapes.path(), ".gitignore", b"*.tmp\n");
            put(shapes.path(), "weird/.gitignore/inner.tmp", b"inner");
            put(shapes.path(), "weird/kept.txt", b"kept");
            put(shapes.path(), "rules.txt", b"*.txt\n");
            fs::create_dir(shapes.path().join("linked")).expect("directory");
            std::os::unix::fs::symlink("../rules.txt", shapes.path().join("linked/.gitignore"))
                .expect("symlink");
            put(shapes.path(), "linked/still.txt", b"still counted");
            cases.push(case(
                "control files that are not files",
                shapes,
                ScanConfig::default(),
                true,
                0,
            ));

            if crate::test_support::require_permission_bits() {
                let unreadable = tempfile::tempdir().expect("tempdir");
                put(unreadable.path(), ".gitignore", b"*.log\n");
                put(unreadable.path(), "x.log", b"ignored");
                put(unreadable.path(), "sub/.gitignore", b"!*.log\n");
                put(unreadable.path(), "sub/y.log", b"unknown");
                let control = unreadable.path().join("sub/.gitignore");
                let mut denied =
                    case("unreadable control file", unreadable, ScanConfig::default(), false, 0);
                fs::set_permissions(&control, fs::Permissions::from_mode(0o000))
                    .expect("deny the control file");
                denied.denied = Some(Unlocked(control));
                denied.errors = true;
                cases.push(denied);

                // Rules beside a search-denied directory, whose listing shows no control
                // file: the children fail, and the classification of the rest is known.
                // At every batch size: a listing that records no entry never fills a
                // batch, so the directory's control is never probed
                // (`StreamingEmission::settle_listing`), on either route.
                let sealed = tempfile::tempdir().expect("tempdir");
                put(sealed.path(), ".gitignore", b"*.log\n");
                put(sealed.path(), "open/x.log", b"ignored");
                put(sealed.path(), "open/y.txt", b"kept");
                let denied = seal_search_denied(sealed.path());
                let mut unsearchable = case(
                    "a directory that lists but refuses search",
                    sealed,
                    ScanConfig::default(),
                    true,
                    0,
                );
                unsearchable.denied = Some(denied);
                unsearchable.errors = true;
                cases.push(unsearchable);
            }
        }
        for case in &cases {
            crate::test_support::settle_allocations(case.root.path());
        }
        cases
    }

    /// The default summary of `root` under `scan`, from the transient tier and from the
    /// index, with the transient report's provenance, which describes the delivery rather
    /// than the tree, set to the index's once the parts both routes share agree.
    fn transient_and_indexed(root: &Path, scan: &ScanConfig, label: &str) -> (Report, Report) {
        let query = summary_query();
        let transient = OpenFixture { scan: scan.clone(), ..config(CachePolicy::Off, None) };
        assert_eq!(planned(&transient, &query).retained, RetainedState::Summary, "{label}");
        let (mut compact, pending, compact_performance) =
            prepared(root, &transient, &query).expect("transient report");
        pending.join().expect("the transient tier saves nothing");

        // `on` with a snapshot path is a delivery about the snapshot, so the same request
        // takes the index: the route every default summary took before fdu-1ovb.
        let cache = tempfile::tempdir().expect("cache dir");
        let indexed = OpenFixture {
            scan: scan.clone(),
            ..config(CachePolicy::On, Some(cache.path().join("snapshot.fdu")))
        };
        assert_eq!(planned(&indexed, &query).retained, RetainedState::FullIndex, "{label}");
        let (indexed, pending, indexed_performance) =
            prepared(root, &indexed, &query).expect("indexed report");
        pending.join().expect("save");

        assert_eq!(
            (
                compact_performance.walked_files,
                compact_performance.walked_bytes,
                compact_performance.walked_allocated,
                compact_performance.source,
            ),
            (
                indexed_performance.walked_files,
                indexed_performance.walked_bytes,
                indexed_performance.walked_allocated,
                indexed_performance.source,
            ),
            "{label}: walked totals"
        );
        assert_eq!(compact.provenance.source, indexed.provenance.source, "{label}");
        assert_eq!(compact.provenance.freshness, indexed.provenance.freshness, "{label}");
        assert_eq!(
            (compact.provenance.tiers.entries.source, compact.provenance.tiers.entries.freshness),
            (indexed.provenance.tiers.entries.source, indexed.provenance.tiers.entries.freshness),
            "{label}"
        );
        compact.provenance = indexed.provenance.clone();
        (compact, indexed)
    }

    /// The transient summary is the indexed summary, whole, for every control case the
    /// index classifies: negations, nested and self-ignoring control files, rules below an
    /// ignored directory, control files that are not files, refusals by the line limit
    /// and by the budget, an unreadable control file, a case-variant control name where
    /// the volume is case-insensitive, and the notes and coverage each produces. Across
    /// worker counts, batch sizes small enough to split every listing, and both traversal
    /// orders (fdu-1ovb).
    #[test]
    fn compact_summary_equals_the_indexed_summary_under_every_control_case() {
        use crate::report_format::{Format, render};

        let default_batch = ScanConfig::default().batch_size;
        for case in control_cases() {
            let _lookups = case.lookups.install(case.root.path());
            let mut compared = 0;
            for threads in [Some(1), Some(2), Some(4), None] {
                if case.order_dependent && threads != Some(1) {
                    continue;
                }
                for batch_size in [default_batch, 1, 3] {
                    for order in [crate::ScanOrder::BreadthFirst, crate::ScanOrder::DepthFirst] {
                        let scan = ScanConfig { batch_size, threads, order, ..case.scan.clone() };
                        let label = format!(
                            "{} ({:?} lookups, {threads:?} workers, batch {batch_size}, {order:?})",
                            case.name, case.lookups
                        );
                        let (compact, indexed) =
                            transient_and_indexed(case.root.path(), &scan, &label);

                        assert_eq!(format!("{compact:#?}"), format!("{indexed:#?}"), "{label}");
                        for format in [Format::Text, Format::Json, Format::Yaml] {
                            assert_eq!(
                                render(&compact, format, false).expect("render"),
                                render(&indexed, format, false).expect("render"),
                                "{label}: {format:?}"
                            );
                        }

                        // What each case exists to exercise.
                        let Section::Summary(row) = indexed.sections[0] else {
                            panic!("{label}: a summary")
                        };
                        let crate::control::ControlCoverage::Observed(coverage) =
                            &indexed.ignore_rules
                        else {
                            panic!("{label}: the default scope observes .gitignore")
                        };
                        assert_eq!(coverage.refused, case.refused, "{label}");
                        assert_eq!(row.ignored.is_some(), case.share, "{label}");
                        assert_eq!(!indexed.status.errors.is_empty(), case.errors, "{label}");
                        if case.share && case.name.starts_with("rules") {
                            let ignored = row.ignored.expect("a share");
                            assert!(
                                ignored.files > 0 && ignored.files < row.files && ignored.dirs > 0,
                                "{label}: {ignored:?} of {row:?}"
                            );
                        }
                        if let Some(governs) = case.variant_governs {
                            assert_eq!(coverage.applied, u64::from(governs), "{label}");
                            assert_eq!(
                                row.ignored.map(|ignored| ignored.files),
                                Some(if governs { 1_200 } else { 0 }),
                                "{label}"
                            );
                        }
                        if case.name == CASE_BOTH {
                            assert_eq!(coverage.applied, 1, "{label}: the exact name alone");
                            assert_eq!(
                                row.ignored.map(|ignored| ignored.files),
                                Some(1),
                                "{label}: only `x.log` is ignored"
                            );
                        }
                        if !case.share {
                            assert!(
                                indexed
                                    .notes
                                    .iter()
                                    .any(|note| note.contains("could not be verified")),
                                "{label}: {:?}",
                                indexed.notes
                            );
                        }
                        compared += 1;
                    }
                }
            }
            assert!(compared > 0, "{} was compared", case.name);
        }
    }

    #[test]
    fn compact_summary_never_creates_the_configured_snapshot() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("payload"), b"payload").expect("file");
        let cache = root.path().join("must-not-exist.fdu");

        let (report, pending, _) =
            prepared(root.path(), &blind(CachePolicy::Off, Some(cache.clone())), &summary_query())
                .expect("compact report");
        pending.join().expect("no pending compact save");

        assert!(report.status.complete);
        assert!(!cache.exists());
    }

    // The folded index (H172): every directory, and only the files a share can show.

    /// A tree request at `share` of the `size` metric, every other bound the view's own.
    fn tree_query(
        views: Vec<ViewSpec>,
        format: crate::report_format::Format,
        share: &str,
        size: crate::query::SizeMetric,
    ) -> Query {
        let mut query = Query { views, format, ..Query::default() };
        query.selection.min_share =
            Some(crate::query::ShareThreshold::parse(share).expect("a share"));
        query.selection.size = size;
        query
    }

    /// Each request the planner must answer from the full index, and each it may answer
    /// from a folded one, with the retention that one keeps.
    #[test]
    fn a_tree_takes_the_folded_index_only_when_the_request_proves_it_suffices() {
        use crate::query::{Bound, SizeMetric, SortKey};
        use crate::report_format::Format;

        let off = config(CachePolicy::Off, None);
        let list = Query { views: vec![ViewSpec::List], ..Query::default() };
        let size = list.selection.size;
        let kept = |largest_files, size| RetainedState::Tree(TreeRetention { largest_files, size });

        // `fdu PATH`: the list rendered as a tree, at the tree's own 1% share.
        assert_eq!(planned(&off, &list).retained, kept(100, size));
        // Every tree rendering, both tree views together, every sort a tree row carries, and
        // every display bound: none reads a file the share cannot show.
        let mut folded = vec![
            Query { format: Format::Tree, ..list.clone() },
            Query { views: vec![ViewSpec::List, ViewSpec::Tree], ..list.clone() },
        ];
        for format in [Format::Text, Format::Tree, Format::Json, Format::Jsonl, Format::Yaml] {
            folded.push(Query { views: vec![ViewSpec::Tree], format, ..Query::default() });
        }
        for sort in [SortKey::Size, SortKey::Name, SortKey::Time, SortKey::Count] {
            for reverse in [false, true] {
                let mut query = list.clone();
                query.selection.sort = Some(sort);
                query.selection.reverse = reverse;
                folded.push(query);
            }
        }
        // Either clock: a tree row carries both, so the clock selects nothing.
        let mut by_modification = list.clone();
        by_modification.selection.time = crate::TimeBasis::Modified;
        by_modification.selection.sort = Some(SortKey::Time);
        folded.push(by_modification);
        for bound in [Bound::Limit(0), Bound::Limit(2), Bound::All] {
            let mut query = list.clone();
            query.selection.depth = Some(bound);
            query.selection.breadth = Some(bound);
            query.selection.limit = Some(bound);
            folded.push(query);
        }
        for query in &folded {
            assert_eq!(planned(&off, query).retained, kept(100, size), "{query:?}");
        }
        // The share decides how many files, and the metric which.
        for (share, largest_files) in
            [("10%", 10), ("0.5%", 200), ("3%", 34), ("0.01%", 10_000), ("100%", 1)]
        {
            for metric in [SizeMetric::Apparent, SizeMetric::Allocated] {
                let query = tree_query(vec![ViewSpec::List], Format::Text, share, metric);
                assert_eq!(planned(&off, &query).retained, kept(largest_files, metric), "{share}");
            }
        }
        // The ceiling is exact: `100 / 65,536` percent keeps 65,536 files, and any finer
        // share would keep more, so it takes the full index.
        let ceiling = tree_query(vec![ViewSpec::Tree], Format::Json, "0.00152587890625%", size);
        assert_eq!(planned(&off, &ceiling).retained, kept(TreeRetention::MAX_FILES, size));
        let past = tree_query(vec![ViewSpec::Tree], Format::Json, "0.0015258%", size);
        assert_eq!(planned(&off, &past).retained, RetainedState::FullIndex);
        // Neither the scan's reach nor whether it reads `.gitignore` changes what a tree
        // reads, and a delivery that keeps no snapshot keeps no index either.
        for fixture in [
            blind(CachePolicy::Off, None),
            OpenFixture {
                scan: ScanConfig { max_depth: Some(2), ..ScanConfig::default() },
                ..off.clone()
            },
            config(CachePolicy::Auto, Some(PathBuf::from("cache.fdu"))),
            config(CachePolicy::On, None),
        ] {
            assert_eq!(planned(&fixture, &list).retained, kept(100, size), "{fixture:?}");
        }

        // What reads more than a tree: a flat inventory, extension or type tallies, or a
        // files view, even one rendered as a tree.
        let mut full = vec![
            Query { format: Format::Json, ..list.clone() },
            Query { views: vec![ViewSpec::Tree], format: Format::Paths, ..list.clone() },
            Query { views: vec![ViewSpec::Tree], format: Format::Long, ..list.clone() },
            Query { views: vec![ViewSpec::Files], format: Format::Tree, ..list.clone() },
            Query { views: vec![ViewSpec::List, ViewSpec::Types], ..list.clone() },
            Query { views: vec![ViewSpec::Tree, ViewSpec::Extensions], ..list.clone() },
            Query { views: vec![ViewSpec::Tree, ViewSpec::Summary], ..list.clone() },
            Query { views: vec![ViewSpec::Tree, ViewSpec::Files], ..list.clone() },
            Query { views: Vec::new(), ..list.clone() },
        ];
        // Any filter, which measures rows against what it selects rather than the root.
        let mut filtered = list.clone();
        filtered.selection.include.push(Pattern::parse("*.rs").expect("pattern"));
        full.push(filtered);
        let mut excluded = list.clone();
        excluded.selection.exclude.push(Pattern::parse("target").expect("pattern"));
        full.push(excluded);
        let mut sized = list.clone();
        sized.selection.min_size = Some(1);
        full.push(sized);
        let mut kinds = list.clone();
        kinds.selection.kinds = vec![EntryKind::Dir];
        full.push(kinds);
        let mut files = list.clone();
        files.selection.kinds = vec![EntryKind::File];
        full.push(files);
        let mut since = list.clone();
        since.selection.window.since = Some(0);
        let mut modified = since.clone();
        modified.selection.time = crate::TimeBasis::Modified;
        full.extend([since, modified]);
        let mut by_ignored = list.clone();
        by_ignored.selection.ignored = IgnoredEntries::Exclude;
        full.push(by_ignored);
        // `-d 2 -n 30 --sort size --min-size 300M` (fdu-6o5o): its bounds and sort fold
        // alone, and its minimum size does not.
        let mut reported = list.clone();
        reported.selection.min_size = Some(300 << 20);
        reported.selection.sort = Some(SortKey::Size);
        reported.selection.depth = Some(Bound::Limit(2));
        reported.selection.limit = Some(Bound::Limit(30));
        full.push(reported);
        // A zero share shows every file.
        full.push(tree_query(vec![ViewSpec::List], Format::Text, "0%", size));
        full.push(tree_query(vec![ViewSpec::Tree], Format::Json, "0.000%", size));
        for query in &full {
            assert_eq!(planned(&off, query).retained, RetainedState::FullIndex, "{query:?}");
        }

        // Content analysis, a narrowed population, and deliveries about the snapshot.
        let cache = || Some(PathBuf::from("cache.fdu"));
        for fixture in [
            analyzing(off.clone()),
            stale(config(CachePolicy::Auto, cache())),
            config(CachePolicy::On, cache()),
        ] {
            assert_eq!(planned(&fixture, &list).retained, RetainedState::FullIndex, "{fixture:?}");
        }
        for population in [IgnoredEntries::Exclude, IgnoredEntries::Only] {
            let narrowed = OpenFixture {
                scan: ScanConfig { population, ..ScanConfig::default() },
                ..off.clone()
            };
            let mut query = list.clone();
            query.selection.ignored = population;
            assert_eq!(planned(&narrowed, &query).retained, RetainedState::FullIndex);
        }
        // Every route but a one-shot report keeps its index.
        let (request, delivery) = split(Path::new("."), &off, &list);
        for route in [Route::Retained, Route::Refresh, Route::Watch, Route::Opened] {
            let plan = plan(&request, &delivery, route).expect("a valid plan");
            assert_eq!(plan.retained, RetainedState::FullIndex, "{route:?}");
        }
    }

    /// The request each surface builds for a bare `fdu PATH` (the command line in its flag
    /// spellings, Python in its field names) plans the folded tree under the deliveries it
    /// runs with. The plan is not observable in any output, so a change to `tree_for`,
    /// `is_unfiltered`, or a default that sends the default report back to the full index
    /// would otherwise show only in a measurement.
    #[test]
    fn the_default_request_of_every_surface_plans_the_folded_tree() {
        use crate::query::{AxisNames, ReadSpec, RequestSpec, SizeMetric};
        let root = Path::new(".");
        let default_tree =
            RetainedState::Tree(TreeRetention { largest_files: 100, size: SizeMetric::Allocated });
        let deliveries = [
            Delivery::new(CachePolicy::Auto, Some(PathBuf::from("cache.fdu"))),
            Delivery::new(CachePolicy::Off, None),
        ];
        let planned = |spec: &RequestSpec<'_>, axes, delivery: &Delivery| {
            let request =
                Request::build(spec, SystemTime::UNIX_EPOCH, axes).expect("a valid request");
            plan(&request, delivery, Route::OneShot).expect("a valid plan").retained
        };
        for axes in [&AxisNames::FLAGS, &AxisNames::FIELDS] {
            for delivery in &deliveries {
                assert_eq!(planned(&RequestSpec::new(root), axes, delivery), default_tree);
                // `--view tree` in a machine format is the same tree; the list in one is flat.
                let tree_json = RequestSpec {
                    read: ReadSpec { views: Some("tree"), format: Some("json"), ..ReadSpec::new() },
                    ..RequestSpec::new(root)
                };
                assert_eq!(planned(&tree_json, axes, delivery), default_tree);
                let list_json = RequestSpec {
                    read: ReadSpec { format: Some("json"), ..ReadSpec::new() },
                    ..RequestSpec::new(root)
                };
                assert_eq!(planned(&list_json, axes, delivery), RetainedState::FullIndex);
            }
        }
    }

    /// A small deterministic generator (xorshift64*), so a randomized tree is the same
    /// tree on every run.
    struct Shuffle(u64);

    impl Shuffle {
        fn below(&mut self, bound: usize) -> usize {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            let drawn = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32;
            usize::try_from(drawn).expect("32 bits") % bound
        }
    }

    /// A file of `size` bytes, written or left sparse, modified at `minute`.
    fn sized_file(path: &Path, size: u64, sparse: bool, minute: u64) {
        use std::io::Write as _;
        fs::create_dir_all(path.parent().expect("a parent")).expect("parent directories");
        let mut file = fs::File::create(path).expect("fixture file");
        if sparse {
            file.set_len(size).expect("sparse length");
        } else {
            file.write_all(&vec![b'.'; usize::try_from(size).expect("small")]).expect("contents");
        }
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(minute * 60))
            .expect("mtime");
    }

    /// `files` files under a random hierarchy up to five deep: empty, small, many exactly
    /// alike, and large ones sparse so apparent and allocated order them differently; a
    /// few modification times, so a newest-first sort meets ties; `.gitignore` rules that
    /// ignore, re-include, and ignore a whole directory; and symlinks, which a tree counts
    /// in no row.
    fn random_tree(seed: u64, files: usize) -> tempfile::TempDir {
        let mut draw = Shuffle(seed);
        let root = tempfile::tempdir().expect("tempdir");
        let mut dirs = vec![PathBuf::new()];
        for index in 0..files.div_ceil(12) {
            let parent = dirs[draw.below(dirs.len())].clone();
            if parent.components().count() < 5 {
                let dir = parent.join(format!("d{index:03}"));
                fs::create_dir(root.path().join(&dir)).expect("directory");
                dirs.push(dir);
            }
        }
        let extensions = ["log", "txt", "bin", "tmp", "rs"];
        for index in 0..files {
            let dir = &dirs[draw.below(dirs.len())];
            let name = format!("f{index:05}.{}", extensions[draw.below(extensions.len())]);
            let (size, sparse) = match draw.below(20) {
                0..=2 => (0, false),
                3..=10 => (draw.below(300) as u64, false),
                11..=13 => (1_000, false),
                14..=17 => (draw.below(40_000) as u64, false),
                _ => (50_000 + draw.below(4_000_000) as u64, true),
            };
            let minute = FIXTURE_MINUTE + draw.below(4) as u64;
            sized_file(&root.path().join(dir).join(name), size, sparse, minute);
        }
        put(root.path(), ".gitignore", b"*.log\n!f000*.log\nd002/\n");
        if let Some(dir) = dirs.get(3) {
            put(&root.path().join(dir), ".gitignore", b"!*.log\n*.tmp\n");
        }
        #[cfg(unix)]
        for (index, dir) in dirs.iter().take(4).enumerate() {
            std::os::unix::fs::symlink(
                "elsewhere",
                root.path().join(dir).join(format!("l{index}")),
            )
            .expect("symlink");
        }
        crate::test_support::settle_allocations(root.path());
        root
    }

    /// One tree built for the share boundary. Fields drop in order: a sealed directory is
    /// restored before the tree is removed.
    struct BoundaryTree {
        name: &'static str,
        #[cfg(unix)]
        _sealed: Option<Unlocked>,
        tree: tempfile::TempDir,
    }

    /// Trees built for the share boundary, each with what it holds there.
    fn boundary_trees() -> Vec<BoundaryTree> {
        let mut trees = Vec::new();

        // Nine files at exactly 10% of apparent bytes and two tied for the tenth place at
        // 5%, which a 10% tree keeps one of and shows neither of; in allocated bytes all
        // eleven tie. Two directories, so the tie spans parents.
        let ties = tempfile::tempdir().expect("tempdir");
        for index in 0..9 {
            sized_file(&ties.path().join(format!("a/at{index}")), 1_000, false, index);
        }
        sized_file(&ties.path().join("a/half"), 500, false, 20);
        sized_file(&ties.path().join("b/half"), 500, false, 20);
        trees.push(("ties at the retention bound", ties));

        // Exactly as many files at 5% as a 5% tree keeps, and empty files beside them.
        let exact = tempfile::tempdir().expect("tempdir");
        for index in 0..20 {
            sized_file(&exact.path().join(format!("d{}/f{index:02}", index % 3)), 50, false, 1);
            sized_file(&exact.path().join(format!("d{}/e{index:02}", index % 4)), 0, false, 2);
        }
        trees.push(("exactly the files a share shows", exact));

        // Nothing but empty files: the root total is zero, and no row reaches any share.
        let zero = tempfile::tempdir().expect("tempdir");
        for index in 0..60 {
            sized_file(&zero.path().join(format!("d{}/z{index:02}", index % 5)), 0, false, 3);
        }
        trees.push(("all files empty", zero));

        let empty = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(empty.path().join("only/directories")).expect("directories");
        trees.push(("no files", empty));

        let single = tempfile::tempdir().expect("tempdir");
        sized_file(&single.path().join("one"), 7, false, 4);
        trees.push(("one file", single));

        // Ignored files at and just below 1%, an ignored directory of small files, and
        // enough unignored small files that most of both populations fold.
        let ignored = tempfile::tempdir().expect("tempdir");
        put(ignored.path(), ".gitignore", b"*.big\nbuild/\n");
        sized_file(&ignored.path().join("src/at.big"), 1_000, false, 5);
        sized_file(&ignored.path().join("src/below.big"), 999, false, 5);
        for index in 0..150 {
            sized_file(&ignored.path().join(format!("build/o{index:03}")), 30, false, 6);
            sized_file(&ignored.path().join(format!("src/s{index:03}.rs")), 38, false, 7);
            sized_file(&ignored.path().join(format!("src/x{index:03}.big")), 5, false, 8);
        }
        trees.push(("ignored files at the share boundary", ignored));

        // Three paths to one file at exactly 10% each, which every route counts once per
        // path, beside seven other files at 10% and empty files a share omits.
        let linked = tempfile::tempdir().expect("tempdir");
        sized_file(&linked.path().join("a/original"), 1_000, false, 9);
        for link in ["b/link", "c/deeper/link"] {
            fs::create_dir_all(linked.path().join(link).parent().expect("a parent"))
                .expect("directories");
            fs::hard_link(linked.path().join("a/original"), linked.path().join(link))
                .expect("hard link");
        }
        for index in 0..7 {
            sized_file(&linked.path().join(format!("d/f{index}")), 1_000, false, 10);
        }
        for index in 0..30 {
            sized_file(&linked.path().join(format!("e/z{index:02}")), 0, false, 11);
        }
        trees.push(("hard links at the share boundary", linked));

        // A FIFO and a socket, which are entries of no row, beside files a share omits.
        #[cfg(unix)]
        {
            let special = tempfile::tempdir().expect("tempdir");
            for index in 0..120 {
                sized_file(&special.path().join(format!("s/f{index:03}")), 10, false, 12);
            }
            sized_file(&special.path().join("s/large"), 5_000, false, 13);
            let fifo = special.path().join("s/pipe");
            let status =
                std::process::Command::new("mkfifo").arg(&fifo).status().expect("run mkfifo");
            assert!(status.success(), "mkfifo exited with {status}");
            drop(
                std::os::unix::net::UnixListener::bind(special.path().join("s/socket"))
                    .expect("bind socket"),
            );
            trees.push(("special files beside folded files", special));
        }

        // Two names that differ only in an invalid byte are one name once made readable,
        // so rows of equal size and equal lossy name fall back to name order.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStrExt as _;
            let lossy = tempfile::tempdir().expect("tempdir");
            for byte in [0xfe_u8, 0xff] {
                let bytes = [b't', b'i', b'e', byte];
                let name = std::ffi::OsStr::from_bytes(&bytes);
                sized_file(&lossy.path().join("n").join(name), 2_000, false, 14);
            }
            for index in 0..80 {
                sized_file(&lossy.path().join(format!("n/small{index:02}")), 3, false, 15);
            }
            trees.push(("names equal once made readable", lossy));
        }
        let trees: Vec<BoundaryTree> = trees
            .into_iter()
            .map(|(name, tree)| BoundaryTree {
                name,
                #[cfg(unix)]
                _sealed: None,
                tree,
            })
            .chain(search_denied_boundary_tree())
            .collect();
        for tree in &trees {
            crate::test_support::settle_allocations(tree.tree.path());
        }
        trees
    }

    /// A directory that lists but refuses search, beside files a share omits: its
    /// subdirectory and symlink are named by `d_type` and must not be admitted on it.
    /// None where the host cannot deny search (Windows, or a root test process).
    #[cfg(unix)]
    fn search_denied_boundary_tree() -> Option<BoundaryTree> {
        if !crate::test_support::require_permission_bits() {
            return None;
        }
        let unsearchable = tempfile::tempdir().expect("tempdir");
        sized_file(&unsearchable.path().join("open/large"), 5_000, false, 18);
        for index in 0..60 {
            sized_file(&unsearchable.path().join(format!("open/s{index:02}")), 5, false, 19);
        }
        let sealed = seal_search_denied(unsearchable.path());
        Some(BoundaryTree {
            name: "a directory that lists but refuses search",
            _sealed: Some(sealed),
            tree: unsearchable,
        })
    }

    #[cfg(not(unix))]
    fn search_denied_boundary_tree() -> Option<BoundaryTree> {
        None
    }

    /// The minute [`random_tree`] and [`crowded_tree`] stamp their oldest files with; each
    /// stamps the next three as well.
    const FIXTURE_MINUTE: u64 = 28_000_000;

    /// A tree on which a minimum size of 1,000 bytes reports neither the roll-ups a folded
    /// index keeps nor only the files it admits (fdu-6o5o).
    ///
    /// `hit/` matches by its subtree, so the selection holds everything in it, `hit/covered`
    /// included though that file is 900 bytes; at 1% of what the selection holds it is a
    /// row. The root holds a file on either side of the minimum, and each of 110 directories
    /// below the minimum holds a 950-byte file the selection never counts: larger than
    /// `hit/covered`, and more of them than a 1% tree keeps. `hit/many` holds more files
    /// the minimum admits than a 10% tree keeps. Ignored files in the root and below it,
    /// empty directories, and directories stamped apart give the other filters something
    /// to select.
    fn crowded_tree() -> tempfile::TempDir {
        let tree = tempfile::tempdir().expect("tempdir");
        let root = tree.path();
        let minute = |offset| FIXTURE_MINUTE + offset;
        put(root, ".gitignore", b"*.skip\n");
        sized_file(&root.join("hit/large"), 20_000, false, minute(3));
        sized_file(&root.join("hit/covered"), 900, false, minute(3));
        sized_file(&root.join("hit/x.skip"), 400, false, minute(2));
        for index in 0..30 {
            let path = root.join(format!("hit/many/m{index:02}.bin"));
            sized_file(&path, 1_000, false, minute(index % 4));
        }
        for index in 0..110 {
            sized_file(&root.join(format!("u{index:03}/f.rs")), 950, false, minute(1));
        }
        sized_file(&root.join("u000/y.skip"), 30, false, minute(1));
        sized_file(&root.join("top-big"), 1_500, false, minute(2));
        sized_file(&root.join("top-small"), 990, false, minute(0));
        sized_file(&root.join("top.skip"), 20, false, minute(1));
        for empty in ["empty", "hit/empty"] {
            fs::create_dir_all(root.join(empty)).expect("empty directory");
        }
        // A directory's own time counts in its subtree's newest activity, so each is
        // stamped once nothing more is written in it.
        #[cfg(unix)]
        {
            let mut stamps = vec![
                ("hit".to_string(), 3),
                ("hit/many".to_string(), 2),
                ("hit/empty".to_string(), 0),
                ("empty".to_string(), 0),
            ];
            stamps.extend((0..110).map(|index| (format!("u{index:03}"), 1)));
            for (directory, offset) in stamps {
                fs::File::open(root.join(directory))
                    .expect("open directory")
                    .set_modified(
                        std::time::UNIX_EPOCH + std::time::Duration::from_secs(minute(offset) * 60),
                    )
                    .expect("directory mtime");
            }
        }
        crate::test_support::settle_allocations(root);
        tree
    }

    /// Worker counts and traversal orders the differential walks each tree under, and
    /// whether it compares every request there or the default ones.
    fn folded_walks(one_worker: bool) -> Vec<(usize, crate::ScanOrder, bool)> {
        use crate::ScanOrder::{BreadthFirst, DepthFirst};
        let mut walks = Vec::new();
        for threads in [1, 2, 4, 8] {
            if one_worker && threads != 1 {
                continue;
            }
            for order in [BreadthFirst, DepthFirst] {
                let every = matches!((threads, order), (1, BreadthFirst) | (8, DepthFirst))
                    || (one_worker && order == DepthFirst);
                walks.push((threads, order, every));
            }
        }
        walks
    }

    /// The tree requests compared at one share and metric: the defaults, or every
    /// rendering, sort, and display bound a tree has.
    fn folded_queries(share: &str, size: crate::query::SizeMetric, every: bool) -> Vec<Query> {
        use crate::query::{Bound, SortKey};
        use crate::report_format::Format;
        let list = tree_query(vec![ViewSpec::List], Format::Text, share, size);
        let json = tree_query(vec![ViewSpec::Tree], Format::Json, share, size);
        let mut queries = vec![list.clone(), json.clone()];
        if !every {
            return queries;
        }
        queries.push(Query { format: Format::Tree, ..list.clone() });
        for format in [Format::Jsonl, Format::Yaml, Format::Text] {
            queries.push(Query { format, ..json.clone() });
        }
        queries.push(Query { views: vec![ViewSpec::List, ViewSpec::Tree], ..list.clone() });
        for sort in [SortKey::Size, SortKey::Name, SortKey::Time, SortKey::Count] {
            for reverse in [false, true] {
                let mut query = list.clone();
                query.selection.sort = Some(sort);
                query.selection.reverse = reverse;
                queries.push(query);
            }
        }
        // A tree row's time on the other clock, which the roll-ups maintain beside it.
        let mut by_modification = list.clone();
        by_modification.selection.time = crate::TimeBasis::Modified;
        by_modification.selection.sort = Some(SortKey::Time);
        queries.push(by_modification);
        let bounds: [(Option<Bound>, Option<Bound>, Option<Bound>); 12] = [
            (Some(Bound::Limit(0)), None, None),
            (None, Some(Bound::Limit(0)), None),
            (Some(Bound::Limit(0)), Some(Bound::Limit(0)), None),
            (Some(Bound::Limit(1)), None, None),
            (Some(Bound::Limit(2)), None, None),
            (Some(Bound::All), None, None),
            (None, Some(Bound::Limit(1)), None),
            (Some(Bound::All), Some(Bound::Limit(3)), None),
            (None, None, Some(Bound::Limit(0))),
            (None, None, Some(Bound::Limit(1))),
            (None, None, Some(Bound::Limit(5))),
            (Some(Bound::All), Some(Bound::Limit(2)), Some(Bound::Limit(7))),
        ];
        for (depth, breadth, limit) in bounds {
            let mut query = json.clone();
            query.selection.depth = depth;
            query.selection.breadth = breadth;
            query.selection.limit = limit;
            queries.push(query.clone());
            query.selection.sort = Some(SortKey::Name);
            queries.push(query);
        }
        queries
    }

    /// The shares every tree is compared at: the default, finer and coarser ones, one
    /// that divides 100 unevenly, the whole, and the ceiling of what a folded index keeps.
    const FOLDED_SHARES: [&str; 8] =
        ["1%", "0.5%", "5%", "10%", "0.01%", "33%", "100%", "0.00152587890625%"];

    /// For every walk of `root` under `scan`, every share and metric, and every request in
    /// [`folded_queries`], the report from the folded index the planner chooses is the
    /// report from the full index of the same walk: as a value, and rendered. Returns
    /// whether any folded index kept fewer entries than the full one, so a tree that stopped
    /// exercising the fold is noticed rather than agreeing vacuously.
    fn assert_folded_reports_match(
        root: &Path,
        scan: &ScanConfig,
        shares: &[&str],
        one_worker: bool,
        label: &str,
    ) -> bool {
        use crate::query::SizeMetric;
        let canonical = root.canonicalize().expect("canonical root");
        let mut folded_any = false;
        for (threads, order, every) in folded_walks(one_worker) {
            let fixture = OpenFixture {
                scan: ScanConfig { threads: Some(threads), order, ..scan.clone() },
                ..config(CachePolicy::Off, None)
            };
            let mut full = None;
            // Every share where every request is compared; the first four elsewhere.
            for share in shares.iter().take(if every { shares.len() } else { 4 }) {
                for size in [SizeMetric::Apparent, SizeMetric::Allocated] {
                    let mut folded: Option<(TreeRetention, crate::Index)> = None;
                    for query in folded_queries(share, size, every) {
                        let (request, delivery) = split(root, &fixture, &query);
                        let scan_config = request.basis.scope.scan_config(&delivery);
                        let RetainedState::Tree(retention) =
                            plan(&request, &delivery, Route::OneShot).expect("plan").retained
                        else {
                            panic!("{label}: {query:?} takes the full index")
                        };
                        let full = full.get_or_insert_with(|| {
                            let (index, _) = crate::scan::scan_into_index(&canonical, &scan_config)
                                .expect("full index");
                            index
                        });
                        if folded.as_ref().is_none_or(|(held, _)| *held != retention) {
                            let (index, _, _) = crate::scan::scan_into_folded_index(
                                &canonical,
                                &scan_config,
                                retention,
                                false,
                            )
                            .expect("folded index");
                            assert!(index.is_folded() && !full.is_folded(), "{label}");
                            folded_any |= index.len() < full.len();
                            folded = Some((retention, index));
                        }
                        let (_, index) = folded.as_ref().expect("a folded index");
                        let mut from_folded = report(index, &request, SystemTime::UNIX_EPOCH, None)
                            .expect("folded report");
                        let from_full = report(full, &request, SystemTime::UNIX_EPOCH, None)
                            .expect("full report");
                        // Provenance describes each walk; everything else describes the tree.
                        assert_eq!(
                            (from_folded.provenance.source, from_folded.provenance.freshness),
                            (from_full.provenance.source, from_full.provenance.freshness),
                            "{label}"
                        );
                        from_folded.provenance = from_full.provenance.clone();
                        assert_eq!(
                            format!("{from_folded:#?}"),
                            format!("{from_full:#?}"),
                            "{label} ({threads} workers, {order:?}, {share} of {size:?}): {query:?}"
                        );
                        assert_eq!(
                            crate::report_format::render(&from_folded, query.format, false)
                                .expect("render"),
                            crate::report_format::render(&from_full, query.format, false)
                                .expect("render"),
                            "{label} ({threads} workers, {order:?}, {share} of {size:?}): {query:?}"
                        );
                    }
                }
            }
        }
        folded_any
    }

    /// The one-shot route end to end: `prepare_report` plans the folded index for the
    /// default tree, and answers exactly what the full index answers under a delivery that
    /// requires one, with the same walked totals.
    fn assert_folded_route_matches(root: &Path, scan: &ScanConfig, label: &str) {
        use crate::report_format::{Format, render};
        let list = Query { views: vec![ViewSpec::List], ..Query::default() };
        for threads in [Some(1), Some(4)] {
            let scan = ScanConfig { threads, ..scan.clone() };
            let transient = OpenFixture { scan: scan.clone(), ..config(CachePolicy::Off, None) };
            assert!(matches!(planned(&transient, &list).retained, RetainedState::Tree(_)));
            let (mut folded, pending, folded_performance) =
                prepared(root, &transient, &list).expect("folded report");
            pending.join().expect("the folded route saves nothing");

            let cache = tempfile::tempdir().expect("cache dir");
            let indexed = OpenFixture {
                scan: scan.clone(),
                ..config(CachePolicy::On, Some(cache.path().join("snapshot.fdu")))
            };
            assert_eq!(planned(&indexed, &list).retained, RetainedState::FullIndex);
            let (indexed, pending, indexed_performance) =
                prepared(root, &indexed, &list).expect("indexed report");
            pending.join().expect("save");

            assert_eq!(folded_performance, indexed_performance, "{label}");
            assert_eq!(folded.provenance.source, indexed.provenance.source, "{label}");
            assert_eq!(folded.provenance.freshness, indexed.provenance.freshness, "{label}");
            folded.provenance = indexed.provenance.clone();
            assert_eq!(format!("{folded:#?}"), format!("{indexed:#?}"), "{label}");
            for format in [Format::Text, Format::Json, Format::Yaml] {
                assert_eq!(
                    render(&folded, format, false).expect("render"),
                    render(&indexed, format, false).expect("render"),
                    "{label}: {format:?}"
                );
            }
        }
    }

    /// A tree from the folded index is the tree from the full index, whole, wherever the
    /// planner chooses the folded one: randomized and boundary-built trees, and every control
    /// case the summary differential uses (refusals by budget and line limit, an unreadable
    /// control file where the host enforces permissions, case variants, hidden pruning, a
    /// scan-depth bound whose subtrees are incomplete); at one, two, four, and eight workers
    /// and both traversal orders; at the default, finer, coarser, uneven, whole, and ceiling
    /// shares; in both size metrics; sorted by every key a tree row carries, both ways; at
    /// every depth, breadth, and row bound; in every rendering. Ties at the retention bound,
    /// empty files, an empty tree, and ignored files at the share are among the trees.
    #[test]
    fn transient_tree_equals_the_indexed_tree_under_every_bound_case() {
        let mut folded_trees = 0;
        for (seed, files, scan) in [
            (0x9E37_79B9_7F4A_7C15_u64, 480, ScanConfig::default()),
            (0xD1B5_4A32_D192_ED03, 700, ScanConfig::default()),
            (
                0x2545_F491_4F6C_DD1D,
                360,
                ScanConfig { max_depth: Some(3), ..ScanConfig::default() },
            ),
            (
                0x94D0_49BB_1331_11EB,
                420,
                ScanConfig { read_controls: false, ..ScanConfig::default() },
            ),
            // Under `--one-filesystem` descent reads each directory's device. Only Unix has
            // that identity: elsewhere the scope is refused before any walk, as
            // `ScanConfig::unsupported_axis` states, so there is no walk to compare.
            #[cfg(unix)]
            (
                0x7C15_9E37_79B9_7F4A,
                390,
                ScanConfig { one_filesystem: true, ..ScanConfig::default() },
            ),
        ] {
            let tree = random_tree(seed, files);
            let label = format!("random tree {seed:#x} of {files} files");
            assert!(
                assert_folded_reports_match(tree.path(), &scan, &FOLDED_SHARES, false, &label),
                "{label} folds at some share"
            );
            assert_folded_route_matches(tree.path(), &scan, &label);
            folded_trees += 1;
        }

        for boundary in boundary_trees() {
            let (name, tree) = (boundary.name, boundary.tree.path());
            let scan = ScanConfig::default();
            let folds = assert_folded_reports_match(tree, &scan, &FOLDED_SHARES, false, name);
            assert_eq!(
                folds,
                !matches!(name, "no files" | "one file"),
                "{name}: whether the tree has files a share omits"
            );
            assert_folded_route_matches(tree, &scan, name);
            folded_trees += usize::from(folds);
        }

        // A directory whose listing failed, beside and above directories with folded files:
        // the walk is partial, the subtree measurements run over the folded index, and the
        // unlisted directory is shown whatever its share.
        #[cfg(unix)]
        if crate::test_support::require_permission_bits() {
            use std::os::unix::fs::PermissionsExt;
            let tree = random_tree(0x1405_7B7E_F767_814F, 300);
            let locked = tree.path().join("locked");
            sized_file(&locked.join("hidden-large"), 900_000, false, 16);
            sized_file(&locked.join("inner/hidden-small"), 4, false, 16);
            for index in 0..60 {
                sized_file(&tree.path().join(format!("beside/b{index:02}")), 7, false, 17);
            }
            crate::test_support::settle_allocations(tree.path());
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("lock");
            let _unlocked = Unlocked(locked);
            let (index, _) = crate::scan::scan_into_index(tree.path(), &ScanConfig::default())
                .expect("a partial index");
            assert_ne!(index.state().coverage, crate::Coverage::Complete, "the listing failed");
            let label = "a failed listing beside folded files";
            assert!(
                assert_folded_reports_match(
                    tree.path(),
                    &ScanConfig::default(),
                    &FOLDED_SHARES,
                    false,
                    label
                ),
                "{label}"
            );
            assert_folded_route_matches(tree.path(), &ScanConfig::default(), label);
            folded_trees += 1;
        }

        for case in control_cases() {
            let _lookups = case.lookups.install(case.root.path());
            let label = format!("{} ({:?} lookups)", case.name, case.lookups);
            let folds = assert_folded_reports_match(
                case.root.path(),
                &case.scan,
                &["1%", "10%", "0.5%"],
                case.order_dependent,
                &label,
            );
            if !case.order_dependent {
                assert_folded_route_matches(case.root.path(), &case.scan, &label);
            }
            folded_trees += usize::from(folds);
        }

        // Enough files that the finest share compared still folds some: ten thousand kept
        // at 0.01%, of twelve thousand.
        let large = random_tree(0x6C8E_9CF5_7093_2BD5, 12_000);
        let label = "a tree larger than 0.01% keeps";
        assert!(
            assert_folded_reports_match(
                large.path(),
                &ScanConfig::default(),
                &["0.01%"],
                true,
                label
            ),
            "{label}"
        );
        assert!(folded_trees > 10, "the differential folded {folded_trees} trees");
    }

    /// Why a filtered tree takes the full index (fdu-6o5o): a filter measures its rows, and
    /// the share that bounds them, against what it selects, which neither the roll-ups nor
    /// the largest files a folded index keeps can state.
    ///
    /// Under a minimum size the root is the sum of what the minimum selects rather than the
    /// root's roll-up, and a directory below the minimum is no row. A directory at or above
    /// it selects every file beneath it, so `hit/covered`, below the minimum, is a row: a
    /// fold that ranked only the files the minimum admits would drop it, and so would one
    /// that ranked every file, since 111 files the selection never counts are larger.
    #[test]
    fn a_filtered_tree_is_measured_against_what_it_selects() {
        use crate::query::{SizeMetric, TreeNode};
        use crate::report_format::Format;
        let tree = crowded_tree();
        let off = config(CachePolicy::Off, None);
        let unfiltered = tree_query(vec![ViewSpec::Tree], Format::Json, "1%", SizeMetric::Apparent);
        let mut filtered = unfiltered.clone();
        filtered.selection.min_size = Some(1_000);
        assert_eq!(planned(&off, &filtered).retained, RetainedState::FullIndex);
        let root_of = |query: &Query| {
            let (report, pending, _) = prepared(tree.path(), &off, query).expect("a report");
            pending.join().expect("a one-shot report saves nothing");
            match report.sections.into_iter().next() {
                Some(Section::Tree { root: Some(root), .. }) => *root,
                other => panic!("expected a tree, got {other:?}"),
            }
        };
        let rows = |node: &TreeNode| {
            node.children.iter().map(|row| (row.name.clone(), row.bytes)).collect::<Vec<_>>()
        };
        let named = |rows: &[(&str, u64)]| {
            rows.iter().map(|(name, bytes)| ((*name).to_string(), *bytes)).collect::<Vec<_>>()
        };

        let selected = root_of(&filtered);
        // `hit/` and `top-big`; the root's roll-up also holds `top-small`, `top.skip`, the
        // 950-byte files, `u000/y.skip`, and the control file.
        assert_eq!(selected.bytes, 20_000 + 900 + 400 + 30 * 1_000 + 1_500);
        assert_eq!(root_of(&unfiltered).bytes, selected.bytes + 990 + 20 + 110 * 950 + 30 + 7);
        assert_eq!(rows(&selected), named(&[("hit", 51_300), ("top-big", 1_500)]));
        assert_eq!(
            rows(&selected.children[0]),
            named(&[("many", 30_000), ("large", 20_000), ("covered", 900)])
        );
    }

    /// One selection by each filter a one-shot tree takes, and compositions of them.
    ///
    /// A maximum size filters opened-root reads alone ([`crate::query::EntrySelection`]), so
    /// no one-shot tree has one to compare.
    fn filtered_selections() -> Vec<(&'static str, crate::query::Selection)> {
        use crate::query::{Selection, TimeWindow};
        let at = |offset: u64| {
            i64::try_from((FIXTURE_MINUTE + offset) * 60 * 1_000_000_000).expect("nanoseconds")
        };
        let globs = |sources: &[&str]| -> Vec<Pattern> {
            sources.iter().map(|source| Pattern::parse(source).expect("pattern")).collect()
        };
        let window = |since, before| TimeWindow { since, before };
        let none = Selection::default;
        let modified = || Selection { time: crate::TimeBasis::Modified, ..none() };
        vec![
            ("a minimum size", Selection { min_size: Some(1_000), ..none() }),
            ("a minimum every nonempty file passes", Selection { min_size: Some(1), ..none() }),
            ("included names", Selection { include: globs(&["*.rs", "*.skip"]), ..none() }),
            ("included directories", Selection { include: globs(&["hit", "d00*"]), ..none() }),
            ("excluded names", Selection { exclude: globs(&["*.log", "*.skip"]), ..none() }),
            (
                "excluded directories",
                Selection { exclude: globs(&["u0*", "d001", "many"]), ..none() },
            ),
            (
                "included and excluded",
                Selection {
                    include: globs(&["*.rs", "hit"]),
                    exclude: globs(&["many", "*.tmp"]),
                    ..none()
                },
            ),
            // The fixture stamps modification times; its change times are when it was
            // written, so the windows read the modification clock.
            ("modified since", Selection { window: window(Some(at(2)), None), ..modified() }),
            ("modified before", Selection { window: window(None, Some(at(2))), ..modified() }),
            (
                "a modified window",
                Selection { window: window(Some(at(1)), Some(at(3))), ..modified() },
            ),
            ("files", Selection { kinds: vec![EntryKind::File], ..none() }),
            ("directories", Selection { kinds: vec![EntryKind::Dir], ..none() }),
            ("symlinks", Selection { kinds: vec![EntryKind::Symlink], ..none() }),
            ("unignored entries", Selection { ignored: IgnoredEntries::Exclude, ..none() }),
            ("ignored entries", Selection { ignored: IgnoredEntries::Only, ..none() }),
            (
                "a minimum size among included names",
                Selection {
                    min_size: Some(1_000),
                    include: globs(&["*.bin", "*.rs", "top-*"]),
                    ..none()
                },
            ),
        ]
    }

    /// The tree requests one selection is compared under at one share and metric: the
    /// list and the tree view, each in the default and in name order; the reporter's
    /// `-d 2 -n 30 --sort size` (fdu-6o5o); and a reversed name order cut by depth and
    /// breadth.
    fn filtered_queries(
        selection: &crate::query::Selection,
        share: &str,
        size: crate::query::SizeMetric,
    ) -> Vec<Query> {
        use crate::query::{Bound, SortKey};
        use crate::report_format::Format;
        let filtered = |views, format| {
            let mut query = tree_query(views, format, share, size);
            query.selection = crate::query::Selection {
                min_share: query.selection.min_share.clone(),
                size,
                ..selection.clone()
            };
            query
        };
        let list = filtered(vec![ViewSpec::List], Format::Text);
        let json = filtered(vec![ViewSpec::Tree], Format::Json);
        let mut queries = vec![list.clone(), json.clone()];
        for query in [&list, &json] {
            let mut named = query.clone();
            named.selection.sort = Some(SortKey::Name);
            queries.push(named);
        }
        let mut reported = list;
        reported.selection.sort = Some(SortKey::Size);
        reported.selection.depth = Some(Bound::Limit(2));
        reported.selection.limit = Some(Bound::Limit(30));
        queries.push(reported);
        let mut bounded = json;
        bounded.selection.sort = Some(SortKey::Name);
        bounded.selection.reverse = true;
        bounded.selection.depth = Some(Bound::Limit(1));
        bounded.selection.breadth = Some(Bound::Limit(2));
        queries.push(bounded);
        queries
    }

    /// `actual` is `expected`, as a value and rendered, once the provenance that describes
    /// each walk rather than the tree is set aside.
    fn assert_same_answer(
        mut actual: Report,
        expected: &Report,
        format: crate::report_format::Format,
        context: &str,
    ) {
        use crate::report_format::render;
        assert_eq!(
            (actual.provenance.source, actual.provenance.freshness),
            (expected.provenance.source, expected.provenance.freshness),
            "{context}"
        );
        actual.provenance = expected.provenance.clone();
        assert_eq!(format!("{actual:#?}"), format!("{expected:#?}"), "{context}");
        assert_eq!(
            render(&actual, format, false).expect("render"),
            render(expected, format, false).expect("render"),
            "{context}"
        );
    }

    /// For every selection in [`filtered_selections`], at two shares that omit rows, in
    /// both metrics, and for every request in [`filtered_queries`]: the one-shot route the
    /// planner chooses answers what the full index of the tree answers, or both refuse; and
    /// wherever that route is a folded index, the folded index answers the same. Each
    /// selection must change the tree's answer, so that no comparison agrees for want of a
    /// filter.
    fn assert_filtered_reports_match(root: &Path, scan: &ScanConfig, label: &str) {
        use crate::query::{Selection, SizeMetric};
        use crate::report_format::Format;
        let root = root.canonicalize().expect("canonical root");
        let fixture = OpenFixture { scan: scan.clone(), ..config(CachePolicy::Off, None) };
        let scan_config = {
            let (request, delivery) = split(&root, &fixture, &Query::default());
            request.basis.scope.scan_config(&delivery)
        };
        let (full, _) = crate::scan::scan_into_index(&root, &scan_config).expect("full index");
        let answer = |query: &Query| {
            let (request, _) = split(&root, &fixture, query);
            report(&full, &request, SystemTime::UNIX_EPOCH, None)
        };
        let whole = tree_query(vec![ViewSpec::Tree], Format::Json, "0%", SizeMetric::Apparent);
        let unfiltered = format!("{:#?}", answer(&whole).expect("unfiltered report").sections);
        let mut vacuous = Vec::new();
        for (name, selection) in filtered_selections() {
            // A selection by ignored state over a tree whose `.gitignore` went unread has no
            // answer on any route.
            let refused = !scan.read_controls && selection.ignored != IgnoredEntries::Include;
            let every_row = Query {
                selection: Selection {
                    min_share: whole.selection.min_share.clone(),
                    size: whole.selection.size,
                    ..selection.clone()
                },
                ..whole.clone()
            };
            match answer(&every_row) {
                Ok(filtered) => {
                    assert!(!refused, "{label}: {name} is answered");
                    if format!("{:#?}", filtered.sections) == unfiltered {
                        vacuous.push(name);
                    }
                }
                Err(error) => assert!(refused, "{label}: {name}: {error}"),
            }
            for share in ["1%", "10%"] {
                for size in [SizeMetric::Apparent, SizeMetric::Allocated] {
                    for query in filtered_queries(&selection, share, size) {
                        let context = format!("{label}, {name}, {share} of {size:?}: {query:?}");
                        let (request, delivery) = split(&root, &fixture, &query);
                        let (expected, routed) =
                            match (answer(&query), prepare_report(&request, &delivery)) {
                                (Ok(expected), Ok((routed, pending, _))) => {
                                    pending.join().expect("a one-shot report saves nothing");
                                    (expected, routed)
                                }
                                (Err(_), Err(_)) if refused => continue,
                                (expected, routed) => panic!(
                                    "{context}: {:?} beside {:?}",
                                    expected.err(),
                                    routed.err()
                                ),
                            };
                        assert_same_answer(routed, &expected, query.format, &context);
                        let RetainedState::Tree(retention) =
                            plan(&request, &delivery, Route::OneShot).expect("plan").retained
                        else {
                            continue;
                        };
                        let (index, _, _) = crate::scan::scan_into_folded_index(
                            &root,
                            &scan_config,
                            retention,
                            false,
                        )
                        .expect("folded index");
                        assert!(index.is_folded(), "{context}");
                        let folded =
                            report(&index, &request, SystemTime::UNIX_EPOCH, None).expect("folded");
                        assert_same_answer(folded, &expected, query.format, &context);
                    }
                }
            }
        }
        assert!(vacuous.is_empty(), "{label}: these select the whole tree: {vacuous:?}");
    }

    /// A filtered tree answers on the one-shot route what the full index answers, under
    /// every filter a one-shot tree takes, alone and composed: a minimum size, names and
    /// directories included and excluded, a modified window open at either end and closed,
    /// entry kinds, and selection by ignored state; in the default and in name order, cut
    /// by depth, breadth, and rows, at shares that omit rows, in both metrics. The trees
    /// are a randomized one, read with and without `.gitignore` and bounded in scan depth,
    /// and [`crowded_tree`], where more files pass a filter than a folded tree keeps and a
    /// fold that ranked only those would lose a row. Wherever the planner folds a filtered
    /// request, the folded index must answer the same.
    #[test]
    fn a_filtered_tree_answers_as_the_full_index_on_every_route() {
        let random = random_tree(0x9E37_79B9_7F4A_7C15, 480);
        let crowded = crowded_tree();
        let deep = |max_depth| ScanConfig { max_depth: Some(max_depth), ..ScanConfig::default() };
        let blind = ScanConfig { read_controls: false, ..ScanConfig::default() };
        for (tree, scan, label) in [
            (&random, ScanConfig::default(), "a random tree"),
            (&random, deep(3), "a random tree scanned three deep"),
            (&random, blind, "a random tree read without .gitignore"),
            (&crowded, ScanConfig::default(), "the crowded tree"),
            (&crowded, deep(1), "the crowded tree scanned one deep"),
        ] {
            assert_filtered_reports_match(tree.path(), &scan, label);
        }
    }

    #[test]
    fn full_index_report_exposes_scan_diagnostics_when_requested() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::create_dir(root.path().join("nested")).expect("directory");
        fs::write(root.path().join("nested/file.txt"), b"trace me").expect("file");
        let query = Query { views: vec![ViewSpec::Tree], ..Query::default() };

        let (report, pending, performance, diagnostics) =
            prepared_with_diagnostics(root.path(), &config(CachePolicy::Off, None), &query)
                .expect("full-index report");
        pending.join().expect("no pending save");

        assert!(report.status.complete);
        assert_eq!(performance.walked_files, 1);
        let diagnostics = diagnostics.expect("full-index scan diagnostics");
        assert_eq!(diagnostics.schema, crate::scan::SCAN_DIAGNOSTICS_SCHEMA);
        assert_eq!(diagnostics.worker_policy.ready_directories_at_finish, 0);
        assert_eq!(diagnostics.worker_policy.in_flight_directories_at_finish, 0);
    }

    /// A tree of `dirs` directories under the root, each holding `files` files of
    /// distinct sizes, with its file count and byte total.
    fn wide_tree(dirs: usize, files: usize) -> (tempfile::TempDir, u64, u64) {
        let root = tempfile::tempdir().expect("tempdir");
        let mut bytes = 0;
        for directory in 0..dirs {
            let path = root.path().join(format!("d{directory:03}"));
            fs::create_dir(&path).expect("directory");
            for file in 0..files {
                let size = directory * files + file + 1;
                fs::write(path.join(format!("f{file}.txt")), vec![b'.'; size]).expect("file");
                bytes += size as u64;
            }
        }
        (root, (dirs * files) as u64, bytes)
    }

    /// [`prepared`], reporting through `progress`.
    fn prepared_with_progress(
        root: &Path,
        config: &OpenFixture,
        query: &Query,
        progress: &Progress,
    ) -> Result<(Report, PendingSave, PerformanceSummary)> {
        let (request, delivery) = split(root, config, query);
        prepare_report_with_progress(&request, &delivery, progress)
    }

    fn analyzing(fixture: OpenFixture) -> OpenFixture {
        OpenFixture {
            analysis: crate::content::AnalysisRequest {
                profile: crate::content::AnalysisSet::LINES_ONLY,
                workers: 0,
            },
            ..fixture
        }
    }

    /// The invariant the plan makes testable: when a route completes, the handle's
    /// files, bytes, and allocated bytes equal the walked totals the route's own
    /// performance summary reports, and its directories equal the directories the route
    /// read. The allocated figure is also the answer's own total, which is what lets a
    /// display put it beside the answer. Every one-shot route: the cold full index, the
    /// transient summary fold, a cold run with content analysis, and a warm revalidation
    /// of the snapshot that run left.
    #[test]
    fn progress_ends_at_the_walked_totals_of_every_one_shot_route() {
        use crate::ProgressPhase::{Scanning, Summarizing};
        let (root, files, bytes) = wide_tree(6, 4);
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };

        let progress = Progress::new();
        let (_, pending, performance) =
            prepared_with_progress(root.path(), &config(CachePolicy::Off, None), &tree, &progress)
                .expect("cold full-index report");
        pending.join().expect("no save");
        let snapshot = progress.snapshot();
        assert_eq!(performance.source, ReportSource::ColdScan);
        assert_eq!((performance.walked_files, performance.walked_bytes), (files, bytes));
        assert_eq!((snapshot.files, snapshot.bytes), (files, bytes), "cold full index");
        assert_eq!(snapshot.allocated, performance.walked_allocated);
        assert!(snapshot.allocated > 0, "files with content occupy blocks");
        assert_eq!(snapshot.directories, 7, "the root and its six children");
        assert_eq!(
            (snapshot.phase, snapshot.analysis),
            (Summarizing, None),
            "the walk ended, the index was assembled, then the answer was built"
        );

        let progress = Progress::new();
        let (report, pending, performance) = prepared_with_progress(
            root.path(),
            &blind(CachePolicy::Off, None),
            &summary_query(),
            &progress,
        )
        .expect("compact summary report");
        pending.join().expect("no save");
        let Section::Summary(row) = report.sections[0] else { panic!("summary section") };
        let snapshot = progress.snapshot();
        assert_eq!((performance.walked_files, performance.walked_bytes), (files, bytes));
        assert_eq!((snapshot.files, snapshot.bytes), (files, bytes), "summary fold");
        assert_eq!(snapshot.allocated, performance.walked_allocated);
        assert_eq!(snapshot.allocated, row.allocated, "the progress figure is the answer's");
        assert_eq!(snapshot.directories, row.dirs + 1, "the row's directories and the root");
        assert_eq!((snapshot.phase, snapshot.analysis), (Scanning, None));

        // Outside the tree: a cache inside it is two more files for the warm walk.
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let cache = cache_dir.path().join("snapshot.fdu");
        let progress = Progress::new();
        let (_, pending, performance) = prepared_with_progress(
            root.path(),
            &analyzing(config(CachePolicy::Auto, Some(cache.clone()))),
            &tree,
            &progress,
        )
        .expect("cold analyzed report");
        let snapshot = progress.snapshot();
        assert_eq!(snapshot.phase, Summarizing, "the answer is built while the save runs");
        pending.join().expect("save");
        assert_eq!(performance.source, ReportSource::ColdScan);
        assert_eq!((snapshot.files, snapshot.bytes), (files, bytes), "cold with analysis");
        assert_eq!(snapshot.allocated, performance.walked_allocated);
        assert_eq!(snapshot.directories, 7);
        assert_eq!(performance.fresh_files, files, "every file is a lines candidate");
        assert_eq!(snapshot.analysis, Some((files, files)));

        let progress = Progress::new();
        let (_, pending, performance) = prepared_with_progress(
            root.path(),
            &analyzing(config(CachePolicy::Auto, Some(cache))),
            &tree,
            &progress,
        )
        .expect("warm analyzed report");
        pending.join().expect("nothing to save");
        let snapshot = progress.snapshot();
        assert_eq!(performance.source, ReportSource::WarmRevalidate);
        assert_eq!((performance.walked_files, performance.walked_bytes), (files, bytes));
        assert_eq!((snapshot.files, snapshot.bytes), (files, bytes), "warm revalidation");
        assert_eq!(snapshot.allocated, performance.walked_allocated);
        assert_eq!(snapshot.directories, 7);
        assert_eq!(performance.fresh_files, 0, "the sidecar answered every candidate");
        assert_eq!((snapshot.phase, snapshot.analysis), (Summarizing, Some((0, 0))));
    }

    /// A cache-only report walks nothing: it ends building the answer, and its walk
    /// counters stay at zero.
    #[test]
    fn a_cache_only_report_ends_summarizing_and_walks_nothing() {
        use crate::ProgressPhase::Summarizing;
        let (root, _, _) = wide_tree(3, 2);
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let cache = cache_dir.path().join("snapshot.fdu");
        let (_, pending, _) =
            prepared(root.path(), &config(CachePolicy::On, Some(cache.clone())), &tree)
                .expect("a report that writes the snapshot");
        pending.join().expect("save");

        let progress = Progress::new();
        let (_, pending, performance) = prepared_with_progress(
            root.path(),
            &stale(config(CachePolicy::Auto, Some(cache))),
            &tree,
            &progress,
        )
        .expect("cache-only report");
        pending.join().expect("nothing to save");
        let snapshot = progress.snapshot();
        assert_eq!(performance.source, ReportSource::CacheOnly);
        assert_eq!(snapshot.phase, Summarizing);
        assert_eq!((snapshot.directories, snapshot.files, snapshot.bytes), (0, 0, 0));
    }

    /// The position of `phase` in `order`, so a poller can assert phases never go back.
    fn rank(phase: crate::ProgressPhase, order: &[crate::ProgressPhase]) -> usize {
        order
            .iter()
            .position(|expected| *expected == phase)
            .unwrap_or_else(|| panic!("{phase:?} is not a phase of this route"))
    }

    /// What a ticker thread sees: every counter non-decreasing from one snapshot to the
    /// next, and the phase moving only forward through the route's order. Deterministic
    /// without a timing assumption, because each claim is about consecutive reads of one
    /// monotonic cell, whatever the interleaving; the poller just reads until the run is
    /// over. The tree spans many worker chunks and many small batches, so the counters
    /// are added to from several threads while the poller reads.
    #[test]
    fn progress_is_monotonic_and_phases_advance_in_order_while_a_report_runs() {
        use crate::ProgressPhase::{
            Analyzing, Indexing, Loading, Revalidating, Saving, Scanning, Starting, Summarizing,
        };
        let (root, files, bytes) = wide_tree(48, 6);
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let cache = cache_dir.path().join("snapshot.fdu");
        let fixture = OpenFixture {
            scan: ScanConfig { threads: Some(3), batch_size: 4, ..ScanConfig::default() },
            ..analyzing(config(CachePolicy::Auto, Some(cache)))
        };
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };

        let routes: [(&str, &[crate::ProgressPhase]); 2] = [
            ("cold", &[Starting, Loading, Scanning, Indexing, Analyzing, Saving, Summarizing]),
            ("warm", &[Starting, Loading, Revalidating, Analyzing, Saving, Summarizing]),
        ];
        for (route, order) in routes {
            let progress = Progress::new();
            // Read before the run can begin, so the first phase seen is the handle's
            // initial one whatever the scheduler does with the poller.
            let initial = progress.snapshot();
            let done = std::sync::atomic::AtomicBool::new(false);
            let (performance, seen) = std::thread::scope(|scope| {
                let poller = scope.spawn(|| {
                    let polled = progress.clone();
                    let mut previous = initial;
                    let mut seen = vec![previous.phase];
                    loop {
                        let finished = done.load(std::sync::atomic::Ordering::Acquire);
                        let current = polled.snapshot();
                        assert!(current.directories >= previous.directories, "{route}");
                        assert!(current.files >= previous.files, "{route}");
                        assert!(current.bytes >= previous.bytes, "{route}");
                        assert!(
                            rank(current.phase, order) >= rank(previous.phase, order),
                            "{route}: {:?} after {:?}",
                            current.phase,
                            previous.phase
                        );
                        if let (Some(before), Some(after)) = (previous.analysis, current.analysis) {
                            assert!(after.0 >= before.0 && after.0 <= after.1, "{route}");
                            assert_eq!(after.1, before.1, "{route}: the total is fixed");
                        }
                        if current.phase != previous.phase {
                            seen.push(current.phase);
                        }
                        previous = current;
                        // Read once more after the run reports done, so the final state
                        // is checked against the last mid-run read.
                        if finished {
                            break;
                        }
                        std::thread::yield_now();
                    }
                    seen
                });
                let (_, pending, performance) =
                    prepared_with_progress(root.path(), &fixture, &tree, &progress)
                        .expect("report");
                pending.join().expect("save");
                done.store(true, std::sync::atomic::Ordering::Release);
                (performance, poller.join().expect("poller"))
            });
            let snapshot = progress.snapshot();
            assert_eq!(
                (snapshot.files, snapshot.bytes),
                (performance.walked_files, performance.walked_bytes),
                "{route}"
            );
            assert_eq!((snapshot.files, snapshot.bytes), (files, bytes), "{route}");
            assert_eq!(snapshot.directories, 49, "{route}");
            assert_eq!(seen.first(), Some(&Starting), "{route}: {seen:?}");
            assert_eq!(
                seen.last().copied(),
                Some(snapshot.phase),
                "{route}: the poller saw the final phase"
            );
            assert_eq!(snapshot.phase, Summarizing, "{route}: the answer is built last");
            if route == "cold" {
                assert_eq!(snapshot.analysis, Some((files, files)));
            } else {
                assert_eq!(snapshot.analysis, Some((0, 0)));
                assert!(!seen.contains(&Indexing), "{route}: a warm run assembles no index");
            }
        }
    }

    /// The handle observes the run and changes nothing about it: the report prepared
    /// with one renders to the bytes of the report prepared without, and the
    /// performance summary is the same value, on the indexed and the compact routes.
    #[test]
    fn a_report_prepared_with_a_handle_is_the_report_prepared_without() {
        let (root, _, _) = wide_tree(5, 3);
        let tree = Query { views: vec![ViewSpec::Tree, ViewSpec::Files], ..Query::default() };
        let cases = [
            ("full index", config(CachePolicy::Off, None), tree),
            ("compact summary", blind(CachePolicy::Off, None), summary_query()),
        ];
        for (route, fixture, query) in cases {
            let (mut plain, pending, plain_performance) =
                prepared(root.path(), &fixture, &query).expect("plain report");
            pending.join().expect("no save");
            let progress = Progress::new();
            let (observed, pending, observed_performance) =
                prepared_with_progress(root.path(), &fixture, &query, &progress)
                    .expect("observed report");
            pending.join().expect("no save");

            assert_eq!(plain_performance, observed_performance, "{route}");
            plain.provenance = observed.provenance.clone();
            let json = |report: &Report| {
                crate::report_format::render(report, crate::report_format::Format::Json, false)
                    .expect("render")
            };
            assert_eq!(json(&plain), json(&observed), "{route}");
            assert!(progress.snapshot().files > 0, "{route}: the handle did observe the run");
        }
    }

    // ---- several roots --------------------------------------------------------------

    /// Two disjoint roots, `a` and `b`, in one temporary directory, with a file large
    /// enough in each to be a row of the combined tree, small ones that are not, and a
    /// `.gitignore` in `a`.
    fn two_root_tree() -> (tempfile::TempDir, Roots) {
        let base = tempfile::tempdir().expect("tempdir");
        for (root, big) in [("a", 30_000), ("b", 50_000)] {
            let path = base.path().join(root);
            fs::create_dir_all(path.join("sub")).expect("sub");
            fs::write(path.join("big.bin"), vec![b'.'; big]).expect("big");
            for file in 0..4 {
                fs::write(path.join("sub").join(format!("f{file}.txt")), [b'x'; 3]).expect("f");
            }
        }
        fs::write(base.path().join("a/.gitignore"), b"*.log\n").expect("control");
        fs::write(base.path().join("a/sub/noise.log"), b"log").expect("ignored");
        crate::test_support::settle_allocations(base.path());
        let roots = Roots::resolve(&[base.path().join("a"), base.path().join("b")])
            .expect("disjoint roots");
        (base, roots)
    }

    /// The request over `roots` an `OpenFixture` spells, with no cache location.
    fn roots_split(roots: &Roots, config: &OpenFixture, query: &Query) -> (RootsRequest, Delivery) {
        let (request, delivery) = split(&roots.first().label, config, query);
        (
            RootsRequest::new(roots.clone(), request),
            Delivery { cache_path: None, cache_dir: None, ..delivery },
        )
    }

    /// `delivery` with its snapshots named under `directory`.
    fn under(directory: &Path, delivery: &Delivery) -> Delivery {
        Delivery { cache_dir: Some(directory.to_path_buf()), ..delivery.clone() }
    }

    /// What a report says, without the instants a run samples.
    fn answer_of(report: &Report) -> String {
        format!(
            "{:?} {:?} {:?} {:?} {:?} {:?}",
            report.sections,
            report.status,
            report.ignore_rules,
            report.notes,
            report.root,
            report.roots
        )
    }

    /// Every tier over several roots answers what reading their cold indexes answers: the
    /// summary fold, the folded tree, and the full index, observing `.gitignore` or not.
    #[test]
    fn several_roots_answer_through_every_tier_as_their_indexes_do() {
        let (_base, roots) = two_root_tree();
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let full = Query {
            views: vec![ViewSpec::Tree, ViewSpec::Extensions, ViewSpec::Files],
            ..Query::default()
        };
        let cases = [
            (
                "summary fold",
                config(CachePolicy::Off, None),
                summary_query(),
                RetainedState::Summary,
            ),
            (
                "blind summary fold",
                blind(CachePolicy::Off, None),
                summary_query(),
                RetainedState::Summary,
            ),
            ("full index", config(CachePolicy::Off, None), full, RetainedState::FullIndex),
        ];
        let folded = (config(CachePolicy::Off, None), tree);
        for (label, fixture, query, retained) in cases
            .into_iter()
            .map(|(label, fixture, query, retained)| (label, fixture, query, Some(retained)))
            .chain([("folded tree", folded.0, folded.1, None)])
        {
            let (request, delivery) = roots_split(&roots, &fixture, &query);
            if let Some(retained) = retained {
                assert_eq!(
                    plan(request.request(), &delivery, Route::OneShot).expect("plan").retained,
                    retained,
                    "{label}"
                );
            }
            let prepared = prepare_roots_report(&request, &delivery).expect(label);
            assert_eq!(prepared.performance.len(), 2, "{label}");
            assert!(prepared.pending.join_all().is_empty(), "{label}: nothing to write");
            let indexes: Vec<crate::Index> = roots
                .iter()
                .map(|root| {
                    crate::scan::scan_into_index(&root.path, &fixture.scan).expect("scan").0
                })
                .collect();
            let borrowed: Vec<&crate::Index> = indexes.iter().collect();
            let expected = crate::query::report_roots(
                &borrowed,
                &roots,
                request.request(),
                SystemTime::UNIX_EPOCH,
                None,
            )
            .expect("read");
            assert_eq!(answer_of(&prepared.report), answer_of(&expected), "{label}");
            assert!(prepared.report.roots.is_some() && prepared.report.root.is_none());
        }
    }

    #[test]
    fn explicit_capture_keeps_complete_inventory_for_compact_reports() {
        let (_base, roots) = two_root_tree();
        let one = Roots::resolve(&[&roots.first().path]).expect("one root");
        let hidden = Path::new("sub").join("f0.txt");
        for roots in [one, roots] {
            for query in
                [summary_query(), Query { views: vec![ViewSpec::Tree], ..Query::default() }]
            {
                let (request, delivery) =
                    roots_split(&roots, &config(CachePolicy::Off, None), &query);
                let ordinary = plan(request.request(), &delivery, Route::OneShot).expect("plan");
                assert!(matches!(
                    ordinary.retained,
                    RetainedState::Summary | RetainedState::Tree(_)
                ));
                let ordinary = prepare_roots_report(&request, &delivery).expect("ordinary");
                ordinary.pending.join().expect("no save");

                let mut capture = crate::prepare_capture(&request, &delivery).expect("capture");
                assert_eq!(capture.indexes().len(), roots.as_slice().len());
                assert_eq!(capture.performance().len(), roots.as_slice().len());
                for (index, root) in capture.indexes().zip(capture.request().roots()) {
                    assert_eq!(index.root_path(), root.path);
                    assert!(index.lookup(&hidden).is_some(), "the inventory keeps small files");
                }
                capture.take_pending_save().join().expect("no save");
                assert_eq!(
                    answer_of(&capture.report().expect("captured read")),
                    answer_of(&ordinary.report),
                );
            }
        }
    }

    #[test]
    fn one_shot_capture_preserves_cache_policy_and_frozen_reads() {
        let (_base, roots) = two_root_tree();
        let cache = tempfile::tempdir().expect("cache dir");
        let (request, on) = roots_split(&roots, &config(CachePolicy::On, None), &summary_query());
        let on = under(cache.path(), &on);
        let auto = Delivery { cache: CachePolicy::Auto, ..on.clone() };
        let snapshots: Vec<_> = roots
            .iter()
            .map(|root| {
                crate::default_cache_path_in(&root.path, Some(cache.path()))
                    .expect("snapshot path")
                    .expect("a directory names a snapshot")
            })
            .collect();
        let mut transient = prepare_capture(&request, &auto).expect("auto capture");
        transient.take_pending_save().join().expect("no save");
        assert!(
            snapshots.iter().all(|path| !path.exists()),
            "retaining a capture does not turn on metadata persistence"
        );

        let mut capture = prepare_capture(&request, &on).expect("cache on capture");
        capture.take_pending_save().join().expect("save each root");
        assert!(snapshots.iter().all(|path| path.exists()));
        let before = capture.report().expect("first read");
        let replaced = Path::new("big.bin");
        fs::write(roots.first().path.join(replaced), b"replacement").expect("edit the root");
        let held = capture.indexes().next().expect("first index");
        assert_eq!(held.attrs(replaced).expect("frozen file").size, 30_000);
        assert_eq!(answer_of(&capture.report().expect("frozen read")), answer_of(&before));

        let stale = Delivery { stale_ok: true, ..auto };
        let mut cached = prepare_capture(&request, &stale).expect("cache-only capture");
        cached.take_pending_save().join().expect("no save");
        let cached_report = cached.report().expect("cached read");
        assert_eq!(cached_report.provenance.source, ReportSource::CacheOnly);
        assert_eq!(cached_report.provenance.freshness, crate::Freshness::Stale);
        assert_eq!(answer_of(&cached_report), answer_of(&before));

        let named = cache.path().join("one.fdu");
        let bad = Delivery { cache_path: Some(named.clone()), cache_dir: None, ..on };
        assert!(matches!(
            prepare_capture(&request, &bad),
            Err(Error::InvalidRequest(crate::query::RequestError::DeliveryUnsupported {
                route: "several roots",
                ..
            }))
        ));
        assert!(!named.exists());
    }

    /// One root through the roots entry is the one-root report, field for field.
    #[test]
    fn one_root_through_the_roots_entry_is_the_one_root_report() {
        let (_base, roots) = two_root_tree();
        let one = Roots::resolve(&[&roots.first().path]).expect("one root");
        for (fixture, query) in [
            (
                config(CachePolicy::Off, None),
                Query { views: vec![ViewSpec::Tree], ..Query::default() },
            ),
            (blind(CachePolicy::Off, None), summary_query()),
        ] {
            let (request, delivery) = roots_split(&one, &fixture, &query);
            let through = prepare_roots_report(&request, &delivery).expect("roots entry");
            through.pending.join().expect("no save");
            let (alone, pending, _) = prepare_report(request.request(), &delivery).expect("one");
            pending.join().expect("no save");
            assert_eq!(answer_of(&through.report), answer_of(&alone));
            assert!(through.report.roots.is_none());
        }
    }

    /// Each root's snapshot lives where one root's would, under the delivery's cache
    /// directory; a stale answer over both serves from them, and one missing fails naming
    /// its root. A single snapshot file cannot hold several roots, and is refused before
    /// any walk; a delivery naming no location caches nothing, never a default directory.
    #[test]
    fn several_roots_cache_one_snapshot_each_under_one_directory() {
        let (_base, roots) = two_root_tree();
        let cache = tempfile::tempdir().expect("cache dir");
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) = roots_split(&roots, &config(CachePolicy::On, None), &tree);
        // No location: `on` has nothing to write, so the plan keeps no index for it.
        assert!(matches!(
            plan(request.request(), &delivery, Route::OneShot).expect("plan").retained,
            RetainedState::Tree(_)
        ));
        let nowhere = prepare_roots_report(&request, &delivery).expect("on, nowhere");
        assert!(nowhere.pending.join_all().is_empty());
        let prepared = prepare_roots_report(&request, &under(cache.path(), &delivery)).expect("on");
        assert!(prepared.pending.join_all().is_empty(), "every save succeeded");
        let snapshots: Vec<PathBuf> = roots
            .iter()
            .map(|root| {
                crate::default_cache_path_in(&root.path, Some(cache.path()))
                    .expect("path")
                    .expect("a directory names a path")
            })
            .collect();
        assert!(snapshots.iter().all(|snapshot| snapshot.exists()), "{snapshots:?}");

        let (request, delivery) =
            roots_split(&roots, &stale(config(CachePolicy::Auto, None)), &tree);
        let delivery = under(cache.path(), &delivery);
        let served = prepare_roots_report(&request, &delivery).expect("stale");
        assert_eq!(served.report.provenance.source, ReportSource::CacheOnly);
        assert_eq!(served.report.provenance.freshness, crate::Freshness::Stale);
        assert!(served.performance.iter().all(|part| part.source == ReportSource::CacheOnly));

        fs::remove_file(&snapshots[1]).expect("remove b's snapshot");
        let missing = prepare_roots_report(&request, &delivery).expect_err("b has no snapshot");
        let label = roots.as_slice()[1].label.display().to_string();
        assert!(
            matches!(&missing, Error::Snapshot(message) if message.starts_with(&format!("{label}: "))),
            "{missing}"
        );

        let named = cache.path().join("one.fdu");
        let (request, delivery) =
            roots_split(&roots, &config(CachePolicy::On, Some(named.clone())), &tree);
        let delivery = Delivery { cache_path: Some(named.clone()), ..delivery };
        assert!(matches!(
            prepare_roots_report(&request, &delivery),
            Err(Error::InvalidRequest(crate::query::RequestError::DeliveryUnsupported {
                route: "several roots",
                ..
            }))
        ));
        assert!(!named.exists(), "refused before any root was walked");
        assert!(matches!(
            prepare_roots_report(&request, &under(cache.path(), &delivery)),
            Err(Error::InvalidRequest(crate::query::RequestError::CacheLocationTwice))
        ));
    }

    /// A cache directory names one root's snapshot on every route that takes a delivery,
    /// where `default_cache_path_in` names it: a one-shot report, an open, and a refresh.
    #[test]
    fn a_cache_directory_names_one_roots_snapshot_on_every_route() {
        let (_base, roots) = two_root_tree();
        let root = &roots.first().path;
        let cache = tempfile::tempdir().expect("cache dir");
        let expected = crate::default_cache_path_in(root, Some(cache.path()))
            .expect("path")
            .expect("a directory names a path");
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) = split(root, &config(CachePolicy::On, None), &tree);
        let delivery = under(cache.path(), &delivery);
        assert_eq!(
            delivery.for_root(root).expect("resolved").cache_path.as_deref(),
            Some(expected.as_path())
        );
        let (_, pending, _) = prepare_report(&request, &delivery).expect("one-shot");
        pending.join().expect("save");
        assert!(expected.exists(), "the one-shot report wrote where the directory names");
        fs::remove_file(&expected).expect("remove");
        let (mut index, _) = crate::open(&request.basis, &delivery).expect("open");
        assert!(expected.exists(), "an open wrote where the directory names");
        // A refresh that finds a change writes it there too (review D9 on #192); the watch
        // session's case is among its own tests, behind its build feature.
        fs::remove_file(&expected).expect("remove");
        fs::write(root.join("added.txt"), b"added").expect("a change to write");
        crate::refresh(&mut index, &request.basis, &delivery).expect("refresh");
        assert!(expected.exists(), "a refresh wrote where the directory names");
        // A file and no directory, or neither, is the delivery as given.
        let file = Delivery { cache_path: Some(expected.clone()), cache_dir: None, ..delivery };
        assert_eq!(file.for_root(root).expect("unchanged"), file);
    }

    /// No root's snapshot is written while a later root is walked: a cache directory inside
    /// the second root holds nothing when that root is walked, so its totals are its own,
    /// and both snapshots are there once the run's writes are joined (review B3 on #192).
    #[test]
    fn no_snapshot_is_written_inside_a_root_while_it_is_walked() {
        let (_base, roots) = two_root_tree();
        let inside = roots.as_slice()[1].path.join("cache");
        let summary = summary_query();
        let (request, delivery) = roots_split(&roots, &config(CachePolicy::On, None), &summary);
        let alone = prepare_roots_report(&request, &delivery).expect("nothing cached");
        let prepared = prepare_roots_report(&request, &under(&inside, &delivery)).expect("on");
        let files = |report: &Report| match &report.sections[..] {
            [Section::Summary(row)] => (row.files, row.dirs),
            other => panic!("a summary, not {other:?}"),
        };
        assert_eq!(files(&prepared.report), files(&alone.report), "no snapshot was counted");
        assert!(prepared.pending.join_all().is_empty(), "every save succeeded");
        for root in &roots {
            let snapshot = crate::default_cache_path_in(&root.path, Some(&inside))
                .expect("path")
                .expect("a directory names a path");
            assert!(snapshot.exists(), "{} was written after the walks", snapshot.display());
        }
    }

    /// One handle spans every root: the counters end at the sum of the roots' walked
    /// totals, the last root is named with its position, and the answer is built once.
    #[test]
    fn one_progress_handle_spans_every_root() {
        let (_base, roots) = two_root_tree();
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) =
            roots_split(&roots, &analyzing(config(CachePolicy::Off, None)), &tree);
        let progress = Progress::new();
        let prepared =
            prepare_roots_report_with_progress(&request, &delivery, &progress).expect("run");
        let sum = PerformanceSummary::sum(&prepared.performance);
        let snapshot = progress.snapshot();
        assert_eq!(
            (snapshot.files, snapshot.bytes, snapshot.allocated),
            (sum.walked_files, sum.walked_bytes, sum.walked_allocated)
        );
        assert_eq!(snapshot.root, Some((1, 2)));
        assert_eq!(snapshot.phase, crate::ProgressPhase::Summarizing);
        assert_eq!(snapshot.analysis, Some((sum.fresh_files, sum.fresh_files)));
        assert!(sum.fresh_files > prepared.performance[0].fresh_files, "both roots analyzed");
    }

    /// Any root that fails fails the run, naming a root that vanished after validation by
    /// its label; the snapshot of a root already walked is still written.
    #[test]
    fn a_failing_root_fails_the_run_after_the_others_saves() {
        let (base, roots) = two_root_tree();
        let cache = tempfile::tempdir().expect("cache dir");
        fs::remove_dir_all(base.path().join("b")).expect("b vanishes after validation");
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) = roots_split(&roots, &config(CachePolicy::On, None), &tree);
        let error =
            prepare_roots_report(&request, &under(cache.path(), &delivery)).expect_err("b is gone");
        let label = &roots.as_slice()[1].label;
        assert!(matches!(&error, Error::Io { path, .. } if path == label), "{error}");
        let first = crate::default_cache_path_in(&roots.first().path, Some(cache.path()))
            .expect("path")
            .expect("a directory names a path");
        assert!(first.exists(), "a's snapshot was written before the run failed");
    }

    /// A partial root makes the report partial; accepting partial answers makes it a
    /// success, as for one root.
    #[test]
    #[cfg(unix)]
    fn a_partial_root_makes_the_report_partial() {
        use std::os::unix::fs::PermissionsExt;
        if !crate::test_support::require_permission_bits() {
            return;
        }
        let (base, roots) = two_root_tree();
        let locked = base.path().join("b/sub");
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) = roots_split(&roots, &config(CachePolicy::Off, None), &tree);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("deny read");
        let prepared = prepare_roots_report(&request, &delivery);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("restore");
        let report = prepared.expect("a partial report").report;
        assert!(!report.status.complete);
        assert!(report.status.errors.iter().all(|detail| detail.root == 1), "{:?}", report.status);
        let strict = plan(request.request(), &delivery, Route::OneShot).expect("plan");
        assert_eq!(strict.outcome(&report.status), OutcomeClass::Partial);
        let accepting = Delivery { accept_partial: true, ..delivery };
        let lenient = plan(request.request(), &accepting, Route::OneShot).expect("plan");
        assert_eq!(lenient.outcome(&report.status), OutcomeClass::Success);
    }

    /// The read refuses a root's state built from another directory than validation
    /// resolved, as a symlink retargeted between the two would make it (review B2 on #192).
    #[test]
    fn the_read_refuses_a_state_of_another_root_than_was_validated() {
        let roots = Roots::named(vec![NamedRoot {
            label: PathBuf::from("docs"),
            path: PathBuf::from("/validated/docs"),
        }]);
        let index = crate::Index::new("/walked/elsewhere");
        let request = crate::test_support::read_of(&index, summary_query());
        let state = RootState::Full(std::sync::Arc::new(index));
        assert!(matches!(
            read_states(vec![state], Some(&roots), &request, None, true),
            Err(Error::InvalidRequest(crate::query::RequestError::RootMismatch { held, requested }))
                if held == Path::new("/walked/elsewhere") && requested == Path::new("/validated/docs")
        ));
    }

    /// `run_roots` validates each root's walked identity before spawning or queuing its
    /// snapshot save, so a mismatched root never writes a snapshot under the validated
    /// root's cache path while earlier validated roots still flush their own saves.
    #[test]
    fn run_roots_refuses_a_mismatched_root_before_spawning_its_save() {
        let base = tempfile::tempdir().expect("base");
        let cache = tempfile::tempdir().expect("cache");
        let valid_dir = base.path().join("valid");
        let target_dir = base.path().join("target");
        fs::create_dir_all(&valid_dir).expect("valid dir");
        fs::create_dir_all(target_dir.join("sub")).expect("target dir");
        fs::write(valid_dir.join("ok.txt"), b"ok").expect("valid file");
        fs::write(target_dir.join("other.txt"), b"other").expect("target file");
        let valid_canon = valid_dir.canonicalize().expect("canonical valid");
        let target_canon = target_dir.canonicalize().expect("canonical target");
        // Non-canonical `root.path` with `sub/..` (joined onto non-verbatim `target_dir` so
        // Windows does not normalize `..` away on a `\\?\` verbatim prefix) has distinct `Path`
        // components and simulates a path whose canonical target changed between validation and
        // the walk.
        let mismatched_path = target_dir.join("sub").join("..");
        assert_ne!(mismatched_path, target_canon);

        // Single-root path (`prepare_capture` and `prepare_roots_report`).
        let single_roots = Roots::named(vec![NamedRoot {
            label: PathBuf::from("target"),
            path: mismatched_path.clone(),
        }]);
        let single_snapshot = cache.path().join("single.fdu");
        let (single_req, single_delivery) = roots_split(
            &single_roots,
            &config(CachePolicy::On, Some(single_snapshot.clone())),
            &summary_query(),
        );
        let single_delivery =
            Delivery { cache_path: Some(single_snapshot.clone()), ..single_delivery };
        assert!(matches!(
            prepare_capture(&single_req, &single_delivery),
            Err(Error::InvalidRequest(crate::query::RequestError::RootMismatch { held, requested }))
                if held == target_canon && requested == mismatched_path
        ));
        assert!(
            !single_snapshot.exists(),
            "single-root prepare_capture must not write a snapshot for a mismatched root"
        );
        assert!(matches!(
            prepare_roots_report(&single_req, &single_delivery),
            Err(Error::InvalidRequest(crate::query::RequestError::RootMismatch { held, requested }))
                if held == target_canon && requested == mismatched_path
        ));
        assert!(
            !single_snapshot.exists(),
            "single-root prepare_roots_report must not write a snapshot for a mismatched root"
        );

        // Multi-root path: root 0 is valid and flushes; root 1 mismatches and writes nothing.
        let multi_roots = Roots::named(vec![
            NamedRoot { label: PathBuf::from("valid"), path: valid_canon.clone() },
            NamedRoot { label: PathBuf::from("target"), path: mismatched_path.clone() },
        ]);
        let (multi_req, multi_delivery) =
            roots_split(&multi_roots, &config(CachePolicy::On, None), &summary_query());
        let multi_delivery = under(cache.path(), &multi_delivery);
        let valid_snapshot = crate::snapshot_path_in(cache.path(), &valid_canon);
        let mismatched_snapshot = crate::snapshot_path_in(cache.path(), &mismatched_path);
        assert!(matches!(
            prepare_capture(&multi_req, &multi_delivery),
            Err(Error::InvalidRequest(crate::query::RequestError::RootMismatch { held, requested }))
                if held == target_canon && requested == mismatched_path
        ));
        assert!(valid_snapshot.exists(), "earlier validated root still flushes its snapshot");
        assert!(
            !mismatched_snapshot.exists(),
            "mismatched root must never enqueue or write a snapshot"
        );
    }

    /// A validated root replaced by a symlink to another directory before the walk runs
    /// fails with `RootMismatch` without persisting the retargeted directory under the
    /// original root's cache location.
    #[cfg(unix)]
    #[test]
    fn retargeted_root_symlink_refuses_without_writing_snapshot() {
        let base = tempfile::tempdir().expect("base");
        let cache = tempfile::tempdir().expect("cache");
        let ok_dir = base.path().join("ok");
        let a_dir = base.path().join("a");
        let b_dir = base.path().join("b");
        for (dir, name) in [(&ok_dir, "ok.txt"), (&a_dir, "a.txt"), (&b_dir, "b.txt")] {
            fs::create_dir_all(dir).expect("root dir");
            fs::write(dir.join(name), name.as_bytes()).expect("file");
        }
        let single_roots = Roots::resolve(&[&a_dir]).expect("resolve single root");
        let multi_roots = Roots::resolve(&[&ok_dir, &a_dir]).expect("resolve multi roots");
        let expected_requested = single_roots.first().path.clone();
        let expected_held = b_dir.canonicalize().expect("canonical b");

        let moved = base.path().join("a-moved");
        fs::rename(&a_dir, &moved).expect("move a aside");
        std::os::unix::fs::symlink(&b_dir, &a_dir).expect("retarget a to b");

        let (single_req, single_del) =
            roots_split(&single_roots, &config(CachePolicy::On, None), &summary_query());
        let single_del = under(cache.path(), &single_del);
        let a_snapshot = crate::snapshot_path_in(cache.path(), &expected_requested);
        assert!(matches!(
            prepare_capture(&single_req, &single_del),
            Err(Error::InvalidRequest(crate::query::RequestError::RootMismatch { held, requested }))
                if held == expected_held && requested == expected_requested
        ));
        assert!(!a_snapshot.exists(), "retargeted single root must not persist a snapshot");

        let (multi_req, multi_del) =
            roots_split(&multi_roots, &config(CachePolicy::On, None), &summary_query());
        let multi_del = under(cache.path(), &multi_del);
        let ok_snapshot = crate::snapshot_path_in(cache.path(), &multi_roots.first().path);
        assert!(matches!(
            prepare_capture(&multi_req, &multi_del),
            Err(Error::InvalidRequest(crate::query::RequestError::RootMismatch { held, requested }))
                if held == expected_held && requested == expected_requested
        ));
        assert!(ok_snapshot.exists(), "earlier validated root still flushes its snapshot");
        assert!(!a_snapshot.exists(), "retargeted second root must not persist a snapshot");
    }

    /// A walk that enters a directory with another root's identity has reached that root
    /// through an alias, on the summary tier as on an index; one that only lists it, at the
    /// scan depth or across a filesystem boundary, entered nothing and counted nothing
    /// twice. The shape the paths cannot show before the walk is review B's on #192:
    /// `/srv` beside `/mnt/view/x`, where `/mnt/view` is `/srv/data` bound elsewhere.
    #[test]
    fn a_walk_finds_another_root_it_enters_through_an_alias() {
        let aliases = RootAliases::of(&[((1, 3), 0), ((1, 30), 1)]);
        let dir = |path: &str, inode| crate::Op::Upsert {
            path: PathBuf::from(path),
            kind: EntryKind::Dir,
            attrs: crate::Attrs { dev: 1, inode, ..crate::Attrs::default() },
        };
        let file = |path: &str| crate::Op::Upsert {
            path: PathBuf::from(path),
            kind: EntryKind::File,
            attrs: crate::Attrs { size: 1, dev: 1, inode: 99, ..crate::Attrs::default() },
        };
        // Root 0, `/srv`, holds `data/x`, which is root 1's directory.
        let entered = [dir("data", 10), dir("data/x", 30), file("data/x/f")];
        let listed = [dir("data", 10), dir("data/x", 30)];
        let fold = |ops: &[crate::Op], own| {
            let mut watch = FoldAliases::new(&aliases, own);
            for op in ops {
                watch.observe(&crate::ObservationOp::unconditional(op.clone()));
            }
            watch.reached
        };
        assert_eq!(fold(&entered, 0), Some((1, PathBuf::from("data/x"))));
        // One root's fold holds no alias state and tests nothing for one per entry (review
        // D4 on #192): it is built from the scan configuration alone and observes each op
        // alone, so it has nowhere to keep another root's identities, and only several
        // roots run the watch beside it. A fold that took them again would change these
        // signatures, and this test with them.
        let new: fn(&ScanConfig) -> SummaryFold = SummaryFold::new;
        let observe: fn(&mut SummaryFold, &crate::ObservationOp) = SummaryFold::observe;
        let mut one = new(&ScanConfig { read_controls: false, ..ScanConfig::default() });
        for op in &entered {
            observe(&mut one, &crate::ObservationOp::unconditional(op.clone()));
        }
        let (row, ..) = one.finish(Path::new("/srv"), &[]).expect("a row");
        assert_eq!((row.dirs, row.files, row.bytes), (2, 1, 1), "folded as entries, nothing more");
        assert_eq!(fold(&listed, 0), None, "listed, not entered");
        assert_eq!(fold(&entered, 1), None, "a root's own identity is no alias");
        let index = |ops: &[crate::Op]| {
            let mut index = crate::Index::new("/srv");
            index.apply(&crate::Observation::new(ops.to_vec())).expect("apply");
            index.entered_directory_with(|identity| aliases.other_root(identity, 0))
        };
        assert_eq!(index(&entered), Some((1, PathBuf::from("data/x"))));
        assert_eq!(index(&listed), None, "listed, not entered");
    }

    /// The real shape on macOS, where `/private` is a firmlink onto the data volume: its
    /// own ancestors never pass through `/System/Volumes/Data`, so the paths cannot show
    /// that the second is inside the first. A walk of the data volume deep enough to enter
    /// `private` finds it, on the summary fold and on the folded tree, and one that stops
    /// above it refuses nothing. Probed rather than assumed, so a host without the firmlink
    /// skips with a message.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_firmlink_into_another_root_is_found_when_the_walk_enters_it() {
        use std::os::unix::fs::MetadataExt;
        let identity =
            |path: &str| fs::metadata(path).map(|metadata| (metadata.dev(), metadata.ino())).ok();
        let (outer, inner) = ("/System/Volumes/Data", "/private");
        if identity("/System/Volumes/Data/private").is_none()
            || identity("/System/Volumes/Data/private") != identity(inner)
        {
            eprintln!("skipped: {inner} is not a firmlink into {outer} on this host");
            return;
        }
        let roots = Roots::resolve(&[outer, inner]).expect("the paths show no overlap");
        let depth = |depth: usize| OpenFixture {
            scan: ScanConfig { max_depth: Some(depth), ..ScanConfig::default() },
            ..config(CachePolicy::Off, None)
        };
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        for query in [summary_query(), tree] {
            let (request, delivery) = roots_split(&roots, &depth(2), &query);
            match prepare_roots_report(&request, &delivery) {
                Err(Error::InvalidRequest(crate::query::RequestError::RootReachedInside {
                    inner: reached,
                    outer: walked,
                    at,
                })) => {
                    assert_eq!(
                        (reached.as_path(), walked.as_path()),
                        (Path::new(inner), Path::new(outer))
                    );
                    assert_eq!(at, Path::new("/System/Volumes/Data/private"));
                }
                other => panic!(
                    "expected the firmlink refused, got {:?}",
                    other.map(|p| p.report.status)
                ),
            }
            let (request, delivery) = roots_split(&roots, &depth(1), &query);
            let listed = prepare_roots_report(&request, &delivery).expect("listed, not entered");
            drop(listed.pending.join_all());
        }
    }

    /// The full index finds a firmlink as the summary fold and the folded tree do, and a
    /// cache-only read of the snapshot it leaves finds it again, confirmed against the tree
    /// as it is now (reviews D5 and D9 on #192). `/usr/local` is a firmlink onto the data
    /// volume's `usr/local`, and the data volume's `usr` is small and readable to depth 2,
    /// so its walk completes and its snapshot is written, which the refusal does not cost
    /// it. Probed rather than assumed, so a host without the firmlink skips with a message.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_firmlink_is_found_by_the_full_index_and_in_its_snapshot() {
        use std::os::unix::fs::MetadataExt;
        let identity =
            |path: &str| fs::metadata(path).map(|metadata| (metadata.dev(), metadata.ino())).ok();
        let (outer, inner) = ("/System/Volumes/Data/usr", "/usr/local");
        let reached = "/System/Volumes/Data/usr/local";
        if identity(reached).is_none() || identity(reached) != identity(inner) {
            eprintln!("skipped: {inner} is not a firmlink into {outer} on this host");
            return;
        }
        let roots = Roots::resolve(&[outer, inner]).expect("the paths show no overlap");
        let refused = |result: Result<RootsPrepared>, tier: &str| match result {
            Err(Error::InvalidRequest(crate::query::RequestError::RootReachedInside {
                inner: found,
                outer: walked,
                at,
            })) => assert_eq!(
                (found.as_path(), walked.as_path(), at.as_path()),
                (Path::new(inner), Path::new(outer), Path::new(reached)),
                "{tier}"
            ),
            other => panic!(
                "{tier}: expected the firmlink refused, got {:?}",
                other.map(|prepared| prepared.report.status)
            ),
        };
        let cache = tempfile::tempdir().expect("cache dir");
        let on = OpenFixture {
            scan: ScanConfig { max_depth: Some(2), ..ScanConfig::default() },
            ..config(CachePolicy::On, None)
        };
        let (request, delivery) = roots_split(&roots, &on, &summary_query());
        let delivery = under(cache.path(), &delivery);
        refused(prepare_roots_report(&request, &delivery), "the full index");
        let snapshot = crate::default_cache_path_in(Path::new(outer), Some(cache.path()))
            .expect("path")
            .expect("a directory names a path");
        assert!(snapshot.exists(), "the outer root's walk was complete and its snapshot kept");
        let stale = Delivery { stale_ok: true, ..delivery };
        refused(prepare_roots_report(&request, &stale), "the cache-only read");
    }

    /// A snapshot answered without touching the tree holds each directory's identity as of
    /// the walk that wrote it, so a match against another root's identity is kept only when
    /// the directory, stated now, is still that root's; an index its run verified is the
    /// tree, and its match stands (review D5 on #192).
    #[cfg(unix)]
    #[test]
    fn a_snapshots_match_is_confirmed_against_the_tree_as_it_is_now() {
        use std::os::unix::fs::MetadataExt;
        let base = tempfile::tempdir().expect("tempdir");
        let root = base.path().canonicalize().expect("canonical");
        for name in ["other", "moved"] {
            fs::create_dir(root.join(name)).expect("directory");
        }
        let metadata = fs::metadata(root.join("other")).expect("stat");
        let other = (metadata.dev(), metadata.ino());
        let aliases = RootAliases::of(&[(other, 1)]);
        // An index that holds `name` with the other root's identity, and a file under it.
        let holding = |name: &str| {
            let mut index = crate::Index::new(&root);
            let ops = vec![
                crate::Op::Upsert {
                    path: PathBuf::from(name),
                    kind: EntryKind::Dir,
                    attrs: crate::Attrs { dev: other.0, inode: other.1, ..crate::Attrs::default() },
                },
                crate::Op::Upsert {
                    path: Path::new(name).join("f"),
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 1, inode: 99, ..crate::Attrs::default() },
                },
            ];
            index.apply(&crate::Observation::new(ops)).expect("apply");
            index
        };
        assert_eq!(
            reached_root(&holding("other"), &aliases, 0, false),
            Some((1, PathBuf::from("other"))),
            "still that root's directory"
        );
        // Gone since, or another directory there now, as an inode reused would leave it.
        for name in ["gone", "moved"] {
            let stored = holding(name);
            assert_eq!(reached_root(&stored, &aliases, 0, true), Some((1, PathBuf::from(name))));
            assert_eq!(reached_root(&stored, &aliases, 0, false), None, "{name}");
        }
    }

    #[test]
    fn performance_sums_its_parts_and_keeps_the_weakest_source() {
        let part = |files, source| PerformanceSummary {
            walked_files: files,
            walked_bytes: files * 10,
            source,
            ..PerformanceSummary::default()
        };
        let sum = PerformanceSummary::sum(&[
            part(2, ReportSource::ColdScan),
            part(3, ReportSource::CacheOnly),
            part(4, ReportSource::WarmRevalidate),
        ]);
        assert_eq!((sum.walked_files, sum.walked_bytes), (9, 90));
        assert_eq!(sum.source, ReportSource::CacheOnly);
        assert_eq!(
            PerformanceSummary::sum(&[part(1, ReportSource::ColdScan)]).source,
            ReportSource::ColdScan
        );
    }

    #[test]
    fn prepared_capture_drop_finishes_unjoined_pending_save_before_releasing_indexes() {
        let root = tempfile::tempdir().expect("root");
        fs::write(root.path().join("file.txt"), b"hello").expect("write file");
        let cache = tempfile::tempdir().expect("cache");
        let snapshot_path = cache.path().join("capture.fdu");
        let roots = Roots::resolve(&[root.path()]).expect("resolve root");
        let (request, delivery) = roots_split(
            &roots,
            &config(CachePolicy::On, Some(snapshot_path.clone())),
            &summary_query(),
        );
        let delivery = Delivery { cache_path: Some(snapshot_path.clone()), ..delivery };
        {
            let capture = prepare_capture(&request, &delivery).expect("prepare capture");
            assert_eq!(capture.indexes().len(), 1);
            // Drop `capture` without calling `take_pending_save()`: `Drop` joins the
            // background save before offloading index release.
        }
        assert!(snapshot_path.exists(), "dropping PreparedCapture must finish its snapshot write");
        let loaded = crate::snapshot::load(&snapshot_path).expect("load saved snapshot");
        assert!(loaded.is_some(), "saved snapshot must be complete and readable");
    }

    #[test]
    fn parallel_multi_root_pool_matches_sequential_order_errors_and_progress() {
        let base = tempfile::tempdir().expect("tempdir");
        let root_count = 12usize;
        let mut paths = Vec::with_capacity(root_count);
        for i in 0..root_count {
            let dir = base.path().join(format!("root-{i:02}"));
            fs::create_dir_all(dir.join("sub")).expect("dir");
            fs::write(dir.join("a.rs"), format!("fn r{i}() {{}}\n")).expect("rs");
            fs::write(dir.join("sub/b.txt"), "x".repeat(i + 1)).expect("txt");
            paths.push(dir);
        }
        let roots = Roots::resolve(&paths).expect("resolve 12 roots");

        // (a) Parallel pool matches sequential (scan=1) on both folded Tree and Summary tiers,
        // and progress ends deterministically at the final root with exact cumulative sums.
        for view in [ViewSpec::Tree, ViewSpec::Summary] {
            let query = Query { views: vec![view], ..Query::default() };
            let (request, base_delivery) =
                roots_split(&roots, &config(CachePolicy::Off, None), &query);
            let mut seq_delivery = base_delivery.clone();
            seq_delivery.workers.scan = Some(1);
            let mut par_delivery = base_delivery.clone();
            par_delivery.workers.scan = Some(4);

            let seq = prepare_roots_report(&request, &seq_delivery).expect("sequential");
            let progress = Progress::new();
            let par = prepare_roots_report_with_progress(&request, &par_delivery, &progress)
                .expect("par");
            assert_eq!(par.performance.len(), root_count);
            assert_eq!(par.performance, seq.performance, "view={view:?}");
            let mut par_report = par.report;
            let mut seq_report = seq.report;
            let pinned = SystemTime::UNIX_EPOCH;
            for report in [&mut par_report, &mut seq_report] {
                report.provenance.generated_at = pinned;
                report.provenance.scan_started_at = Some(pinned);
                report.provenance.tiers.entries.observed_at_ns = Some(0);
                report.age_reference_ns = Some(0);
            }
            let par_json = crate::report_format::render(
                &par_report,
                crate::report_format::Format::Json,
                false,
            )
            .expect("par json");
            let seq_json = crate::report_format::render(
                &seq_report,
                crate::report_format::Format::Json,
                false,
            )
            .expect("seq json");
            assert_eq!(par_json, seq_json, "view={view:?}");
            let sum = PerformanceSummary::sum(&par.performance);
            let snap = progress.snapshot();
            assert_eq!(snap.root, Some((root_count as u64 - 1, root_count as u64)));
            assert_eq!(
                (snap.files, snap.bytes, snap.allocated),
                (sum.walked_files, sum.walked_bytes, sum.walked_allocated)
            );
        }

        // (b) Multiple vanishing roots fail with the lowest-index root's error and save only
        // earlier roots (`0..first_failing`), matching sequential `run_roots`.
        let cache = tempfile::tempdir().expect("cache");
        let query = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, base_delivery) = roots_split(&roots, &config(CachePolicy::On, None), &query);
        let mut par_delivery = under(cache.path(), &base_delivery);
        par_delivery.workers.scan = Some(4);
        let snap_paths: Vec<PathBuf> = roots
            .as_slice()
            .iter()
            .map(|root| {
                crate::default_cache_path_in(&root.path, Some(cache.path()))
                    .expect("cache path")
                    .expect("dir cache path")
            })
            .collect();
        fs::remove_dir_all(&paths[3]).expect("remove root 3");
        fs::remove_dir_all(&paths[9]).expect("remove root 9");
        let error = prepare_roots_report(&request, &par_delivery).expect_err("root 3 vanished");
        let label3 = &roots.as_slice()[3].label;
        assert!(matches!(&error, Error::Io { path, .. } if path == label3), "{error}");
        for (idx, snap) in snap_paths.iter().enumerate() {
            if idx < 3 {
                assert!(snap.exists(), "root {idx} before failure must be saved");
            } else {
                assert!(!snap.exists(), "root {idx} at/after failure must not be saved");
            }
        }
    }

    // ---- the pool's entry cap -----------------------------------------------------------

    /// `files` empty files directly under `path`, which a walk lists in one directory.
    fn flat_root(path: &Path, files: u64) {
        fs::create_dir_all(path).expect("root");
        for file in 0..files {
            fs::write(path.join(format!("f{file:05}")), b"").expect("file");
        }
    }

    /// A root at `path` whose walk reads exactly `entries` entries, the root not counted: a
    /// `.gitignore`, a file it ignores, and directories of up to 31 source files each, so a
    /// walk reads it over several chunks and analysis has lines to count.
    fn sized_root(path: &Path, entries: u64) {
        assert!(entries >= 2, "room for the control file and the file it ignores");
        fs::create_dir_all(path).expect("root");
        fs::write(path.join(".gitignore"), b"*.log\n").expect("control");
        fs::write(path.join("noise.log"), b"ignored\n").expect("ignored");
        let mut left = entries - 2;
        for directory in 0.. {
            if left == 0 {
                break;
            }
            let dir = path.join(format!("d{directory:03}"));
            fs::create_dir(&dir).expect("directory");
            let files = (left - 1).min(31);
            for file in 0..files {
                let line = format!("fn f{file}() {{}}\n");
                fs::write(
                    dir.join(format!("f{file:02}.rs")),
                    line.repeat(usize::try_from(file % 3 + 1).expect("at most three")),
                )
                .expect("file");
            }
            left -= files + 1;
        }
    }

    /// Roots of these entry counts, in this order, under one temporary directory.
    fn sized_roots(entries: &[u64]) -> (tempfile::TempDir, Roots) {
        let base = tempfile::tempdir().expect("tempdir");
        let paths: Vec<PathBuf> = entries
            .iter()
            .enumerate()
            .map(|(position, &entries)| {
                let path = base.path().join(format!("root-{position}"));
                sized_root(&path, entries);
                path
            })
            .collect();
        crate::test_support::settle_allocations(base.path());
        (base, Roots::resolve(&paths).expect("disjoint roots"))
    }

    /// Workers [`pooled`] gives a delivery, and so the fewest roots the pool runs.
    const POOL_WORKERS: usize = 2;
    const POOL_ROOTS: usize = POOLED_ROOTS_PER_WORKER * POOL_WORKERS;

    /// `delivery` through the pool, given [`POOL_ROOTS`] roots or more: two roots at once,
    /// each on one worker unless given back to the caller's two.
    fn pooled(delivery: &Delivery) -> Delivery {
        let workers = crate::query::Workers { scan: Some(POOL_WORKERS), analysis: POOL_WORKERS };
        Delivery { workers, ..delivery.clone() }
    }

    /// `small` small roots with `large` at the positions given, [`POOL_ROOTS`] in all.
    fn layout(large: &[(usize, u64)]) -> Vec<u64> {
        let mut entries = vec![12; POOL_ROOTS];
        for &(position, size) in large {
            entries[position] = size;
        }
        entries
    }

    /// The pool's attempts at roots under `base`, as (position, given back), in the order
    /// they ended.
    fn attempts_under(base: &Path) -> Vec<(usize, bool)> {
        let base = base.canonicalize().expect("canonical base");
        POOL_ATTEMPTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter_map(|(path, given_back)| {
                let name = path.strip_prefix(&base).ok()?.to_str()?;
                Some((name.strip_prefix("root-")?.parse().ok()?, *given_back))
            })
            .collect()
    }

    /// `delivery` through the sequential route, which a budget of one worker never pools.
    fn sequential(delivery: &Delivery) -> Delivery {
        let workers = crate::query::Workers { scan: Some(1), analysis: 1 };
        Delivery { workers, ..delivery.clone() }
    }

    /// A report's JSON with the instants a run samples pinned, equal for two runs exactly
    /// when their answers are.
    fn pinned_json(mut report: Report) -> String {
        let pinned = SystemTime::UNIX_EPOCH;
        report.provenance.generated_at = pinned;
        report.provenance.scan_started_at = Some(pinned);
        report.provenance.tiers.entries.observed_at_ns = Some(0);
        if let Some(content) = report.provenance.tiers.content.as_mut() {
            content.observed_at_ns = Some(0);
        }
        report.age_reference_ns = Some(0);
        crate::report_format::render(&report, crate::report_format::Format::Json, false)
            .expect("json")
    }

    /// The two runs answer and perform alike, and owe the same writes, which succeed.
    fn assert_same_runs(
        request: &RootsRequest,
        pooled: &Delivery,
        sequential: &Delivery,
        label: &str,
    ) {
        let [pooled, sequential] = [pooled, sequential].map(|delivery| {
            let prepared = prepare_roots_report(request, delivery).expect(label);
            assert!(prepared.pending.join_all().is_empty(), "{label}: every save succeeded");
            let performance: Vec<PerformanceSummary> = prepared
                .performance
                .into_iter()
                .map(|part| PerformanceSummary { analysis_ns: 0, ..part })
                .collect();
            (pinned_json(prepared.report), performance)
        });
        assert_eq!(pooled.1, sequential.1, "{label}: performance");
        assert_eq!(pooled.0, sequential.0, "{label}: answer");
    }

    /// Whether each root's snapshot is in `cache`, and how many entries it holds.
    fn snapshots_in(cache: &Path, roots: &Roots) -> Vec<Option<u64>> {
        roots
            .iter()
            .map(|root| {
                let directory = crate::default_cache_dir(Some(cache)).expect("cache dir");
                let path = crate::snapshot_path_in(&directory.expect("named"), &root.path);
                crate::snapshot::read_header(&path).expect("header").map(|header| header.entries)
            })
            .collect()
    }

    /// Through the pool, roots under and past its entry cap answer, perform, and cache
    /// exactly as the sequential route has them, wherever the large ones fall: first, in
    /// the middle, last, all of them, none, and one at the cap beside one just past it. On
    /// the folded tree, the summary fold observing `.gitignore` and not, a cold analysis,
    /// and a warm one reconciling the snapshots a cold one left, once the root at the cap
    /// has grown past it, which only its reconciliation can find.
    #[test]
    fn pooled_roots_answer_as_the_sequential_route_wherever_large_ones_fall() {
        let cap = POOLED_ROOT_ENTRIES;
        let large = 2 * cap + 7;
        let last = POOL_ROOTS - 1;
        let layouts = [
            ("large first", layout(&[(0, large)])),
            ("large in the middle", layout(&[(3, large)])),
            ("large last", layout(&[(last, large)])),
            ("all large", vec![large; POOL_ROOTS]),
            ("all small", layout(&[])),
            ("at the cap and past it", layout(&[(0, cap), (1, cap + 1)])),
            // Under the entry cap, and past the analysis cap in its bytes.
            ("much content", layout(&[(1, 11)])),
        ];
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        for (layout, mut entries) in layouts {
            let (_base, roots) = sized_roots(&entries);
            if layout == "much content" {
                let content = "x\n".repeat(usize::try_from(POOLED_ROOT_BYTES).expect("bytes"));
                fs::write(roots.as_slice()[1].path.join("much.rs"), content).expect("content");
                entries[1] += 1;
            }
            for (root, &entries) in roots.iter().zip(&entries) {
                let walked = crate::scan::scan_into_index(&root.path, &ScanConfig::default());
                assert_eq!(walked.expect("walk").1.entries, entries, "{layout}: the fixture");
            }
            for (route, fixture, query) in [
                ("folded tree", config(CachePolicy::Off, None), tree.clone()),
                ("summary fold", config(CachePolicy::Off, None), summary_query()),
                ("blind summary fold", blind(CachePolicy::Off, None), summary_query()),
                ("cold analysis", analyzing(config(CachePolicy::Off, None)), tree.clone()),
            ] {
                let (request, delivery) = roots_split(&roots, &fixture, &query);
                let label = format!("{layout}, {route}");
                assert_same_runs(&request, &pooled(&delivery), &sequential(&delivery), &label);
            }
            let fixture = analyzing(config(CachePolicy::Auto, None));
            let (request, delivery) = roots_split(&roots, &fixture, &tree);
            let caches = [(); 2].map(|()| tempfile::tempdir().expect("cache dir"));
            for cache in &caches {
                let seeded = prepare_roots_report(&request, &under(cache.path(), &delivery));
                assert!(seeded.expect("seed").pending.join_all().is_empty(), "{layout}: seeded");
            }
            fs::write(roots.first().path.join("grown.rs"), b"fn grown() {}\n").expect("grow");
            let label = format!("{layout}, warm analysis");
            let [in_pool, in_sequence] = [0, 1].map(|cache| under(caches[cache].path(), &delivery));
            assert_same_runs(&request, &pooled(&in_pool), &sequential(&in_sequence), &label);
            assert_eq!(
                snapshots_in(caches[0].path(), &roots),
                snapshots_in(caches[1].path(), &roots),
                "{label}: snapshots"
            );
        }
    }

    /// Warm pooled roots whose cached snapshots grow past [`POOLED_ROOT_ENTRIES`] hit
    /// `reconcile_target_inner` under an entry cap before being handed back to the
    /// sequential route (`fdu-6d97`). Keeping the leading roots small unlocks the full
    /// worker pool so multiple grown roots are concurrently attempted and given back; both
    /// the first warm pass after growth and the following warm pass must match the
    /// sequential route and a cold run, with identical updated snapshots on disk.
    #[test]
    fn pooled_warm_roots_grown_past_cap_match_sequential_and_cold() {
        let small = vec![10_u64; POOL_ROOTS];
        let (base, roots) = sized_roots(&small);
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) = roots_split(&roots, &config(CachePolicy::On, None), &tree);
        let caches = [(); 2].map(|()| tempfile::tempdir().expect("cache dir"));
        for cache in &caches {
            let seeded = prepare_roots_report(&request, &under(cache.path(), &delivery));
            assert!(seeded.expect("seed").pending.join_all().is_empty(), "seeded");
        }

        // Keep roots 0..4 small so `attempt_roots` keeps root 0, spawns all `POOL_WORKERS`
        // threads, and accumulates >= 4 kept roots before encountering grown roots
        // `[4, 7, 10, 13]`, guaranteeing >= 2 grown roots are attempted and given back
        // under every thread interleaving before the consecutive-give-back stop rule can fire.
        let grown = [4_usize, 7, 10, 13];
        for &i in &grown {
            let root = &roots.as_slice()[i];
            for extra in 0..=POOLED_ROOT_ENTRIES + 12 {
                fs::write(root.path.join(format!("grown_{extra:04}.txt")), b"x")
                    .expect("grown file");
            }
            fs::write(root.path.join("ignored.log"), b"ignored").expect("ignored");
        }
        // Settle delayed allocations after writing new files before multi-walk comparisons
        // (fdu-tq70).
        crate::test_support::settle_allocations(base.path());

        let [in_pool, in_sequence] = [0, 1].map(|cache| under(caches[cache].path(), &delivery));
        let (cold_request, cold_delivery) =
            roots_split(&roots, &config(CachePolicy::Off, None), &tree);
        let mut cold_report = prepare_roots_report(&cold_request, &sequential(&cold_delivery))
            .expect("cold oracle")
            .report;
        cold_report.age_reference_ns = Some(0);
        let cold_text =
            crate::report_format::render(&cold_report, crate::report_format::Format::Text, false)
                .expect("cold text");

        for (pass_idx, pass) in
            ["first warm pass after growth", "second warm pass"].into_iter().enumerate()
        {
            let attempts_before = attempts_under(base.path()).len();
            let [(mut pooled_report, pooled_perf), (seq_report, seq_perf)] =
                [pooled(&in_pool), sequential(&in_sequence)].map(|delivery| {
                    let prepared = prepare_roots_report(&request, &delivery).expect(pass);
                    assert!(prepared.pending.join_all().is_empty(), "{pass}: pending saves");
                    let performance: Vec<PerformanceSummary> = prepared
                        .performance
                        .into_iter()
                        .map(|part| PerformanceSummary { analysis_ns: 0, ..part })
                        .collect();
                    (prepared.report, performance)
                });
            assert_eq!(pooled_perf, seq_perf, "{pass}: performance");
            assert_eq!(
                pinned_json(pooled_report.clone()),
                pinned_json(seq_report),
                "{pass}: pooled vs sequential answer"
            );
            pooled_report.age_reference_ns = Some(0);
            let warm_text = crate::report_format::render(
                &pooled_report,
                crate::report_format::Format::Text,
                false,
            )
            .expect("warm text");
            assert_eq!(warm_text, cold_text, "{pass}: warm pooled text matches cold oracle");
            assert_eq!(
                snapshots_in(caches[0].path(), &roots),
                snapshots_in(caches[1].path(), &roots),
                "{pass}: snapshots"
            );
            if pass_idx == 0 {
                let pass_attempts = &attempts_under(base.path())[attempts_before..];
                let kept_small = pass_attempts.iter().filter(|&&(_, gb)| !gb).count();
                let given_back_grown =
                    pass_attempts.iter().filter(|&&(idx, gb)| gb && grown.contains(&idx)).count();
                assert!(
                    pass_attempts.contains(&(0, false)) && kept_small >= 4,
                    "leading small roots must be kept to unlock all pool workers: {pass_attempts:?}"
                );
                assert!(
                    given_back_grown >= 2,
                    "multiple grown roots must hit EntryCap in warm reconcile and be given back: {pass_attempts:?}"
                );
            }
        }
    }

    /// A failure before or after a root the pool gave back fails the run as the sequential
    /// route fails it: with the same error, having written the snapshots of the same
    /// earlier roots, the given-back root's among them when it is earlier, and no others.
    #[test]
    fn a_failure_beside_a_given_back_root_fails_as_the_sequential_route() {
        let large = 2 * POOLED_ROOT_ENTRIES + 7;
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        for vanished in [0, 3] {
            let (base, roots) = sized_roots(&layout(&[(1, large)]));
            fs::remove_dir_all(&roots.as_slice()[vanished].path).expect("vanish after validation");
            let (request, delivery) = roots_split(&roots, &config(CachePolicy::On, None), &tree);
            let caches = [(); 2].map(|()| tempfile::tempdir().expect("cache dir"));
            let errors = [(&caches[0], pooled(&delivery)), (&caches[1], sequential(&delivery))]
                .map(|(cache, delivery)| {
                    prepare_roots_report(&request, &under(cache.path(), &delivery))
                        .expect_err("a root vanished")
                });
            let label = &roots.as_slice()[vanished].label;
            assert!(matches!(&errors[0], Error::Io { path, .. } if path == label), "{}", errors[0]);
            assert_eq!(errors[0].to_string(), errors[1].to_string(), "root {vanished}");
            let written: Vec<bool> =
                snapshots_in(caches[0].path(), &roots).iter().map(Option::is_some).collect();
            let expected: Vec<bool> = (0..POOL_ROOTS).map(|position| position < vanished).collect();
            assert_eq!(written, expected, "root {vanished}: the roots before it, and only those");
            assert_eq!(
                snapshots_in(caches[0].path(), &roots),
                snapshots_in(caches[1].path(), &roots),
                "root {vanished}"
            );
            if vanished == 0 {
                // The pool begins with one attempt, so none is running to finish beside it.
                assert_eq!(attempts_under(base.path()), [(0, false)], "none after a failure");
            }
        }
    }

    /// A root the pool gave back that reaches another root through an alias is refused as
    /// the sequential route refuses it, once its own walk with the caller's workers enters
    /// the alias its pooled attempt stopped short of, with the same snapshots written: the
    /// root before it and its own. The alias is stated rather than mounted: root 3 has the
    /// identity of a directory inside root 1.
    #[cfg(unix)]
    #[test]
    fn an_alias_in_a_given_back_root_is_refused_as_the_sequential_route_refuses_it() {
        use std::os::unix::fs::MetadataExt;
        let base = tempfile::tempdir().expect("tempdir");
        let base_path = base.path().canonicalize().expect("canonical base");
        let paths: Vec<PathBuf> =
            (0..POOL_ROOTS).map(|position| base_path.join(format!("root-{position}"))).collect();
        for (position, path) in paths.iter().enumerate() {
            if position == 1 {
                // Past the cap in its own listing, so its pooled attempt enters nothing.
                flat_root(path, POOLED_ROOT_ENTRIES + 1);
                fs::create_dir(path.join("inner")).expect("inner");
                fs::write(path.join("inner/file.rs"), b"fn inner() {}\n").expect("inner file");
            } else {
                sized_root(path, 12);
            }
        }
        let identity = |path: &Path| {
            let metadata = fs::metadata(path).expect("metadata");
            (metadata.dev(), metadata.ino())
        };
        let roots = Roots::identified(
            paths
                .iter()
                .enumerate()
                .map(|(position, path)| {
                    let named = NamedRoot { label: path.clone(), path: path.clone() };
                    let stated = if position == 3 { paths[1].join("inner") } else { path.clone() };
                    (named, identity(&stated))
                })
                .collect(),
        );
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) = roots_split(&roots, &config(CachePolicy::On, None), &tree);
        let caches = [(); 2].map(|()| tempfile::tempdir().expect("cache dir"));
        let errors = [(&caches[0], pooled(&delivery)), (&caches[1], sequential(&delivery))].map(
            |(cache, delivery)| {
                prepare_roots_report(&request, &under(cache.path(), &delivery))
                    .expect_err("root 1 reaches root 3")
            },
        );
        assert!(
            matches!(
                &errors[0],
                Error::InvalidRequest(crate::query::RequestError::RootReachedInside { inner, outer, .. })
                    if inner == &paths[3] && outer == &paths[1]
            ),
            "{}",
            errors[0]
        );
        assert_eq!(errors[0].to_string(), errors[1].to_string());
        let written: Vec<bool> =
            snapshots_in(caches[0].path(), &roots).iter().map(Option::is_some).collect();
        let expected: Vec<bool> = (0..POOL_ROOTS).map(|position| position < 2).collect();
        assert_eq!(written, expected);
        assert_eq!(snapshots_in(caches[0].path(), &roots), snapshots_in(caches[1].path(), &roots));
    }

    /// Once the root the position names ends, the position names one still being attempted.
    /// The root before the last waits in its first lookup until the last, claimed after it,
    /// has ended, and then until the position names it. A rendezvous, not a timing: the
    /// timeout only bounds how long a position left on an ended root takes to fail.
    #[test]
    fn the_position_passes_to_a_root_still_attempted_when_the_one_it_names_ends() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (_base, roots) = sized_roots(&layout(&[]));
        let (last, waiting) = (POOL_ROOTS - 1, POOL_ROOTS - 2);
        let last_path = roots.as_slice()[last].path.clone();
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) = roots_split(&roots, &config(CachePolicy::Off, None), &tree);
        let progress = Progress::new();
        let count = POOL_ROOTS as u64;
        let (began, named) = (
            std::sync::Arc::new(AtomicBool::new(false)),
            std::sync::Arc::new(AtomicBool::new(false)),
        );
        let _hook = crate::scan::install_child_metadata_hook(&roots.as_slice()[waiting].path, {
            let (progress, began, named) =
                (progress.clone(), std::sync::Arc::clone(&began), std::sync::Arc::clone(&named));
            move |_| {
                if began.swap(true, Ordering::Relaxed) {
                    return None;
                }
                let ended = || {
                    POOL_ATTEMPTS
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .iter()
                        .any(|(path, _)| *path == last_path)
                };
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                while std::time::Instant::now() < deadline {
                    if ended() && progress.snapshot().root == Some((waiting as u64, count)) {
                        named.store(true, Ordering::Relaxed);
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                None
            }
        });
        let prepared = prepare_roots_report_with_progress(&request, &pooled(&delivery), &progress);
        drop(prepared.expect("run"));
        assert!(began.load(Ordering::Relaxed), "the waiting root was walked");
        assert!(named.load(Ordering::Relaxed), "the position named an ended root");
    }

    /// While the pool runs and a root it gave back is walked again, every counter a poller
    /// reads only grows; the run ends at the totals the roots' own walks report, so the
    /// given-back attempt's partial walk is not among them. While the given-back root is
    /// walked with the caller's workers, the position names it, though later roots began
    /// before it.
    #[test]
    fn progress_over_a_given_back_root_only_grows_and_names_the_root_being_walked() {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        let (large, at) = (2 * POOLED_ROOT_ENTRIES + 7, 3);
        let (_base, roots) = sized_roots(&layout(&[(at, large)]));
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) =
            roots_split(&roots, &analyzing(config(CachePolicy::Off, None)), &tree);
        let delivery = pooled(&delivery);
        let progress = Progress::new();
        let count = POOL_ROOTS as u64;
        // The large root's lookups made while the position named it.
        let named = std::sync::Arc::new(AtomicU64::new(0));
        let _hook = crate::scan::install_child_metadata_hook(&roots.as_slice()[at].path, {
            let (progress, named) = (progress.clone(), std::sync::Arc::clone(&named));
            move |_| {
                if progress.snapshot().root == Some((at as u64, count)) {
                    named.fetch_add(1, Ordering::Relaxed);
                }
                None
            }
        });
        let done = AtomicBool::new(false);
        let (prepared, polls) = std::thread::scope(|scope| {
            let poller = scope.spawn(|| {
                let grows = |before: Option<(u64, u64)>, after: Option<(u64, u64)>| {
                    before.is_none_or(|(done, total)| {
                        after.is_some_and(|(now, then)| now >= done && then >= total)
                    })
                };
                let of_the_run = |root: Option<(u64, u64)>| root.is_none_or(|(_, of)| of == count);
                let mut previous = progress.snapshot();
                let mut polls = 0_u64;
                loop {
                    let finished = done.load(Ordering::Acquire);
                    let now = progress.snapshot();
                    assert!(
                        now.directories >= previous.directories
                            && now.files >= previous.files
                            && now.bytes >= previous.bytes
                            && now.allocated >= previous.allocated
                            && grows(previous.analysis, now.analysis)
                            && of_the_run(now.root),
                        "{previous:?} then {now:?}"
                    );
                    previous = now;
                    polls += 1;
                    if finished {
                        return polls;
                    }
                    std::thread::yield_now();
                }
            });
            // The poller stops before anything here can fail, or the scope would wait on it.
            let prepared = prepare_roots_report_with_progress(&request, &delivery, &progress);
            done.store(true, Ordering::Release);
            (prepared.expect("run"), poller.join().expect("progress only grows"))
        });
        assert!(polls > 1);
        let sum = PerformanceSummary::sum(&prepared.performance);
        let snapshot = progress.snapshot();
        assert_eq!(
            (snapshot.files, snapshot.bytes, snapshot.allocated),
            (sum.walked_files, sum.walked_bytes, sum.walked_allocated)
        );
        assert_eq!(snapshot.analysis, Some((sum.fresh_files, sum.fresh_files)));
        assert_eq!(snapshot.root, Some((count - 1, count)));
        assert_eq!(snapshot.phase, crate::ProgressPhase::Summarizing);
        // Its walk with the caller's workers states every entry, all while it is named.
        let named = named.load(Ordering::Relaxed);
        assert!(named >= large, "{named} of the given-back root's {large} lookups named it");
    }

    /// A root of `entries` entries, the root not counted: `files` small source files, and
    /// empty directories for the rest, so that analysis has as few files as asked.
    fn spread_root(path: &Path, entries: u64, files: u64) {
        fs::create_dir_all(path).expect("root");
        for file in 0..files {
            fs::write(path.join(format!("f{file:04}.rs")), b"fn f() {}\n").expect("file");
        }
        for directory in files..entries {
            fs::create_dir(path.join(format!("d{directory:04}"))).expect("directory");
        }
    }

    /// `root`'s request and delivery as a pooled attempt runs it, on one worker of each
    /// kind, analyzing, under `cache`.
    fn attempted(root: &Path, cache: &Path) -> (Request, Delivery) {
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let (request, delivery) = split(root, &analyzing(config(CachePolicy::Auto, None)), &tree);
        let delivery = Delivery {
            workers: crate::query::Workers { scan: Some(1), analysis: 1 },
            ..under(cache, &delivery).for_root(root).expect("snapshot path")
        };
        (request, delivery)
    }

    /// One attempt as the pool makes it: the run, whether it passed its cap, and what its
    /// own progress handle saw.
    fn attempt(
        request: &Request,
        delivery: &Delivery,
    ) -> (Result<RootRun>, bool, crate::ProgressSnapshot) {
        let progress = Progress::new();
        let capped = crate::scan::EntryCap::enter(POOLED_ROOT_ENTRIES);
        let ran =
            run_root(request, delivery, InventoryRequirement::Report, false, Some(&progress), None);
        (ran, capped.finish(), progress.snapshot())
    }

    /// The attempt was kept and analyzed, and its snapshot written.
    fn kept(label: &str, (ran, passed, seen): (Result<RootRun>, bool, crate::ProgressSnapshot)) {
        assert!(!passed, "{label}");
        let run = ran.unwrap_or_else(|error| panic!("{label}: {error}"));
        assert!(seen.analysis.is_some(), "{label}: analyzed");
        if let Some(save) = run.save {
            save.spawn(None).join().expect("save");
        }
    }

    /// The attempt failed past its cap at `phase`, having analyzed nothing.
    fn given_back(
        label: &str,
        (ran, passed, seen): (Result<RootRun>, bool, crate::ProgressSnapshot),
        phase: crate::ProgressPhase,
    ) {
        assert!(passed && ran.is_err(), "{label}");
        assert_eq!((seen.phase, seen.analysis), (phase, None), "{label}");
    }

    /// A walk under a pooled attempt's entry cap fails before anything is analyzed or owed:
    /// a cold walk past the cap, once it has walked; a snapshot holding more than the cap,
    /// before it is loaded; and one within the cap whose tree has grown past it, once its
    /// reconciliation passes the cap, before analysis begins. At the cap a run is kept.
    #[test]
    fn a_capped_attempt_fails_before_it_analyzes_or_owes_anything() {
        use crate::ProgressPhase::{Revalidating, Scanning, Starting};
        let base = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache dir");
        let root = base.path().join("root");
        spread_root(&root, POOLED_ROOT_ENTRIES, 40);
        let (request, delivery) = attempted(&root, cache.path());
        kept("cold at the cap", attempt(&request, &delivery));
        kept("warm at the cap", attempt(&request, &delivery));
        fs::write(root.join("grown.rs"), b"fn grown() {}\n").expect("grow");
        given_back("grown past the cap", attempt(&request, &delivery), Revalidating);
        let uncapped =
            run_root(&request, &delivery, InventoryRequirement::Report, false, None, None);
        uncapped
            .expect("uncapped")
            .save
            .expect("a snapshot past the cap")
            .spawn(None)
            .join()
            .expect("save");
        given_back("a snapshot past the cap", attempt(&request, &delivery), Starting);
        let off = Delivery { cache: CachePolicy::Off, cache_path: None, ..delivery };
        given_back("cold past the cap", attempt(&request, &off), Scanning);
    }

    /// An attempt whose analysis has more bytes to read than [`POOLED_ROOT_BYTES`] fails
    /// once it has walked, before it reads any, and at the cap it is kept. Only what is
    /// still to read counts: once the sidecar holds every file's record, a root past the
    /// cap is kept, and one with a file changed is judged by that file alone.
    #[test]
    fn an_attempt_with_more_to_analyze_than_one_worker_should_read_is_given_back() {
        use crate::ProgressPhase::{Indexing, Revalidating};
        let base = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache dir");
        let root = |name: &str| base.path().join(name);
        let half = usize::try_from(POOLED_ROOT_BYTES / 2).expect("a byte count");
        for (name, extra) in [("full", 0), ("over", 1)] {
            fs::create_dir(root(name)).expect("root");
            fs::write(root(name).join("a.rs"), "x\n".repeat(half / 2)).expect("half");
            fs::write(root(name).join("b.rs"), "x\n".repeat(half / 2) + &"y".repeat(extra))
                .expect("the other half");
        }
        let (request, delivery) = attempted(&root("full"), cache.path());
        kept("at the cap", attempt(&request, &delivery));
        let (request, delivery) = attempted(&root("over"), cache.path());
        given_back("past the cap", attempt(&request, &delivery), Indexing);
        let uncapped =
            run_root(&request, &delivery, InventoryRequirement::Report, false, None, None);
        uncapped.expect("uncapped").save.expect("owed").spawn(None).join().expect("save");
        kept("past the cap, its records cached", attempt(&request, &delivery));
        fs::write(root("over").join("b.rs"), b"changed\n").expect("change");
        kept("a small file changed", attempt(&request, &delivery));
        fs::write(root("over").join("a.rs"), "x".repeat(2 * half + 1)).expect("grow");
        given_back("a file grown past the cap", attempt(&request, &delivery), Revalidating);
    }

    /// A root past the pool's entry cap is given back and walked with the caller's scan
    /// workers, never pinned to one. Its own listing passes the cap, so its pooled attempt
    /// stops before it reads `x` or `y`; then a lookup of a file in each of those waits for
    /// one in the other, and only a walk with two workers in flight gets past. A
    /// rendezvous, not a timing: the timeout only bounds how long a one-worker walk takes
    /// to fail.
    #[test]
    fn a_root_past_the_entry_cap_is_walked_with_the_callers_workers() {
        use std::sync::{Arc, Condvar, Mutex};
        let base = tempfile::tempdir().expect("tempdir");
        let large = base.path().join("large");
        flat_root(&large, POOLED_ROOT_ENTRIES + 1);
        for side in ["x", "y"] {
            fs::create_dir(large.join(side)).expect("side");
            fs::write(large.join(side).join("file"), b"side").expect("side file");
        }
        let mut paths = vec![large];
        for small in 1..POOL_ROOTS {
            let path = base.path().join(format!("small-{small}"));
            flat_root(&path, 2);
            paths.push(path);
        }
        let roots = Roots::resolve(&paths).expect("disjoint roots");
        let large = roots.first().path.clone();
        // Which side has a lookup waiting, and whether both ever waited at once.
        let rendezvous = Arc::new((Mutex::new(([false; 2], false)), Condvar::new()));
        let hook = Arc::clone(&rendezvous);
        let sides = [large.join("x"), large.join("y")];
        let _hook = crate::scan::install_child_metadata_hook(&large, move |path| {
            let side = sides.iter().position(|side| path.parent() == Some(side.as_path()))?;
            let (lock, wake) = &*hook;
            let mut held = lock.lock().expect("rendezvous");
            held.0[side] = true;
            if held.0[1 - side] {
                held.1 = true;
                wake.notify_all();
            }
            let (mut held, _) = wake
                .wait_timeout_while(held, std::time::Duration::from_secs(10), |held| !held.1)
                .expect("rendezvous");
            held.0[side] = false;
            None
        });
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        for (label, fixture, query) in [
            ("folded tree", config(CachePolicy::Off, None), tree),
            ("summary fold", config(CachePolicy::Off, None), summary_query()),
            ("blind summary fold", blind(CachePolicy::Off, None), summary_query()),
        ] {
            rendezvous.0.lock().expect("rendezvous").1 = false;
            let (request, delivery) = roots_split(&roots, &fixture, &query);
            let prepared = prepare_roots_report(&request, &pooled(&delivery)).expect(label);
            assert!(prepared.pending.join_all().is_empty(), "{label}");
            assert!(
                rendezvous.0.lock().expect("rendezvous").1,
                "{label}: x and y were never read at once, so the large root had one worker"
            );
        }
    }

    /// The pool attempts roots only given [`POOLED_ROOTS_PER_WORKER`] for each worker, and
    /// a narrowed population only with analysis; otherwise the roots run in turn.
    #[test]
    fn the_pool_attempts_roots_only_given_enough_of_them_for_its_workers() {
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        let mut narrowed_tree = tree.clone();
        narrowed_tree.selection.ignored = crate::query::IgnoredEntries::Exclude;
        let narrowed = OpenFixture {
            scan: ScanConfig {
                population: crate::query::IgnoredEntries::Exclude,
                ..ScanConfig::default()
            },
            ..config(CachePolicy::Off, None)
        };
        for (label, count, fixture, query, pooled_roots) in [
            ("one root too few", POOL_ROOTS - 1, config(CachePolicy::Off, None), &tree, false),
            ("enough roots", POOL_ROOTS, config(CachePolicy::Off, None), &tree, true),
            ("a narrowed population", POOL_ROOTS, narrowed.clone(), &narrowed_tree, false),
            ("analyzed and narrowed", POOL_ROOTS, analyzing(narrowed), &narrowed_tree, true),
        ] {
            let (base, roots) = sized_roots(&vec![12; count]);
            let (request, delivery) = roots_split(&roots, &fixture, query);
            assert_same_runs(&request, &pooled(&delivery), &sequential(&delivery), label);
            let attempts = attempts_under(base.path());
            let expected = if pooled_roots { count } else { 0 };
            assert_eq!(attempts.len(), expected, "{label}: {attempts:?}");
            assert!(attempts.iter().all(|&(_, given_back)| !given_back), "{label}");
        }
    }

    /// The pool attempts one root at a time until an attempt is kept, and claims no more
    /// roots once more attempts have been given back than kept, or one for each worker in
    /// a row, so roots that are mostly large cost one attempt, or a few once the pool has
    /// begun however many it kept, and the rest run in turn as they would without the
    /// pool. Answers are unchanged, and roots that are mostly small are all attempted.
    #[test]
    fn the_pool_claims_no_more_once_more_attempts_are_given_back_than_kept_or_many_in_a_row() {
        let past = POOLED_ROOT_ENTRIES + 1;
        let many = 2 * POOL_ROOTS;
        let mut small_first = vec![past; many];
        small_first[0] = 12;
        let kept = 3 * POOL_WORKERS;
        let mut several_small_first = vec![past; many];
        several_small_first[..kept].fill(12);
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        // Each other worker may be finishing a small root when the large ones begin, and
        // one kept late starts the run of give-backs again: nearly a run each.
        let restarted = (POOL_WORKERS - 1) * (POOL_WORKERS - 1);
        for (label, entries, late, most) in [
            ("all large", vec![past; many], None, 1),
            ("large first", layout(&[(0, past)]), None, 1),
            // One kept, then two given back, and any begun meanwhile.
            ("small first", small_first, None, 3 + POOL_WORKERS - 1),
            // However many were kept, no more than `POOL_WORKERS` given back in a row, and
            // any begun meanwhile.
            (
                "several small first",
                several_small_first.clone(),
                None,
                kept + restarted + 2 * POOL_WORKERS - 1,
            ),
            (
                "the last small one late",
                several_small_first,
                Some(kept - 1),
                kept + restarted + 2 * POOL_WORKERS - 1,
            ),
            ("large last", layout(&[(POOL_ROOTS - 1, past)]), None, POOL_ROOTS),
        ] {
            let (base, roots) = sized_roots(&entries);
            // The late root's lookups wait until a large one has been given back.
            let _hook = late.map(|late: usize| {
                let path = base.path().to_path_buf();
                let late = &roots.as_slice()[late].path;
                crate::scan::install_child_metadata_hook(late, move |_| {
                    let begun = std::time::Instant::now();
                    while !attempts_under(&path).iter().any(|&(_, given_back)| given_back)
                        && begun.elapsed() < std::time::Duration::from_secs(10)
                    {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    None
                })
            });
            let (request, delivery) = roots_split(&roots, &config(CachePolicy::Off, None), &tree);
            assert_same_runs(&request, &pooled(&delivery), &sequential(&delivery), label);
            let attempts = attempts_under(base.path());
            assert!(!attempts.is_empty() && attempts.len() <= most, "{label}: {attempts:?}");
            if most == POOL_ROOTS {
                assert_eq!(attempts.len(), most, "{label}: every root attempted");
            }
        }
    }

    /// A root whose one listing holds far more than the pool's entry cap is given back
    /// having stated no more of it than the cap allows, so its entries are stated about
    /// once, not twice. A lookup hook counts the root's lookups, and makes its listings
    /// portable; the native readers stop alike (`linux_dents`, `macos_bulk`).
    #[test]
    fn a_root_with_one_listing_past_the_cap_is_stated_about_once() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let files = 4 * POOLED_ROOT_ENTRIES;
        let base = tempfile::tempdir().expect("tempdir");
        let paths: Vec<PathBuf> =
            (0..POOL_ROOTS).map(|position| base.path().join(format!("root-{position}"))).collect();
        flat_root(&paths[0], files);
        for path in &paths[1..] {
            sized_root(path, 12);
        }
        let roots = Roots::resolve(&paths).expect("disjoint roots");
        let stated = std::sync::Arc::new(AtomicU64::new(0));
        let counted = std::sync::Arc::clone(&stated);
        let _hook = crate::scan::install_child_metadata_hook(&roots.first().path, move |_| {
            counted.fetch_add(1, Ordering::Relaxed);
            None
        });
        let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
        for (label, fixture, query) in [
            ("folded tree", config(CachePolicy::Off, None), tree.clone()),
            ("summary fold", config(CachePolicy::Off, None), summary_query()),
            ("blind summary fold", blind(CachePolicy::Off, None), summary_query()),
            ("cold analysis", analyzing(config(CachePolicy::Off, None)), tree),
        ] {
            stated.store(0, Ordering::Relaxed);
            let (request, delivery) = roots_split(&roots, &fixture, &query);
            let prepared = prepare_roots_report(&request, &pooled(&delivery)).expect(label);
            assert!(prepared.pending.join_all().is_empty(), "{label}");
            let stated = stated.load(Ordering::Relaxed);
            assert!(
                (files..=files + POOLED_ROOT_ENTRIES).contains(&stated),
                "{label}: {stated} lookups of {files} entries"
            );
        }
        let given_back =
            attempts_under(base.path()).iter().filter(|&&(at, back)| at == 0 && back).count();
        assert_eq!(given_back, 4, "root 0 was attempted and given back on every route");
    }

    #[test]
    fn same_build_snapshot_reuses_across_two_now_pins_with_wall_clock_provenance() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache_dir = tempfile::tempdir().expect("cache dir");
        let snap = cache_dir.path().join("pinned.snap");
        let root = dir.path().canonicalize().expect("canonical");
        let file_path = root.join("old.txt");
        fs::write(&file_path, b"payload").expect("write");

        // Warm one snapshot on disk.
        let tree = Query { views: vec![ViewSpec::Summary, ViewSpec::Ages], ..Query::default() };
        let (warm_req, warm_del) =
            split(&root, &config(CachePolicy::On, Some(snap.clone())), &tree);
        let (warm_report, pending, _) = prepare_report(&warm_req, &warm_del).expect("warm");
        assert!(pending.join_all().is_empty());
        assert!(warm_report.status.complete);

        // Reuse the SAME snapshot with two distinct `--now` pins (past and future) and
        // confirm scan totals stay identical, `age_reference_ns` shifts to each pin, and
        // `provenance.generated_at` stays near real wall-clock time.
        let before_wall = std::time::SystemTime::now();
        let pin_a = "2020-01-01T00:00:00Z";
        let pin_b = "2035-01-01T00:00:00Z";
        let mut stale_fixture = config(CachePolicy::Auto, Some(snap));
        stale_fixture.stale_ok = true;

        let mut reports = Vec::new();
        for pin in [pin_a, pin_b] {
            let mut spec = crate::query::RequestSpec::new(&root);
            spec.read.views = Some("summary,ages");
            spec.read.now = Some(pin);
            let request = crate::query::Request::build(
                &spec,
                std::time::SystemTime::now(),
                &crate::query::AxisNames::FIELDS,
            )
            .expect("build pinned");
            let (_, delivery) = split(&root, &stale_fixture, &tree);
            let (report, pending, _) = prepare_report(&request, &delivery).expect("stale-ok");
            assert!(pending.join_all().is_empty());
            assert_eq!(report.provenance.source, crate::query::ReportSource::CacheOnly);
            assert_eq!(
                report.age_reference_ns,
                crate::query::system_time_to_nanos(crate::query::parse_instant(pin).expect("pin"))
            );
            assert!(
                report.provenance.generated_at >= before_wall,
                "provenance.generated_at must stay real wall clock, not the pinned instant"
            );
            reports.push(report);
        }
        let (crate::query::Section::Summary(s0), crate::query::Section::Summary(s1)) =
            (&reports[0].sections[0], &reports[1].sections[0])
        else {
            panic!("expected summary sections");
        };
        assert_eq!(
            (s0.files, s0.dirs, s0.bytes),
            (s1.files, s1.dirs, s1.bytes),
            "summary totals match"
        );
        assert_ne!(
            reports[0].age_reference_ns, reports[1].age_reference_ns,
            "pinned age references differ"
        );
        let (crate::query::Section::Ages(a0), crate::query::Section::Ages(a1)) =
            (&reports[0].sections[1], &reports[1].sections[1])
        else {
            panic!("expected ages sections");
        };
        let counts0: Vec<(u64, u64)> =
            a0.bands.iter().map(|b| (b.tally.files, b.tally.bytes)).collect();
        let counts1: Vec<(u64, u64)> =
            a1.bands.iter().map(|b| (b.tally.files, b.tally.bytes)).collect();
        assert_ne!(counts0, counts1, "age bands shift with the pinned reference instant");
    }

    #[test]
    fn summary_fold_replaces_vanished_dir_with_file_and_withholds_snapshot_on_incomplete() {
        // 1. Single-child replacement on `SummaryFold` (Summary view) and `FoldedIndex` (Tree
        // view) plus `--cache on` snapshot write and `--stale-ok` reload (`C2`).
        {
            let dir = tempfile::tempdir().expect("tempdir");
            let cache_dir = tempfile::tempdir().expect("cache dir");
            let root = dir.path().canonicalize().expect("canonical");
            fs::create_dir(root.join("tmp")).expect("tmp dir");
            let tmp_abs = root.join("tmp");

            let t = tmp_abs.clone();
            let hook = crate::scan::install_walk_hook(&root, move |point| {
                if let crate::scan::WalkHookPoint::DirectoryOpen(path) = point
                    && path == t
                    && t.is_dir()
                {
                    fs::remove_dir(&t).expect("remove dir");
                    fs::write(&t, b"hello-world!").expect("replace with 12-byte file");
                }
                None
            });
            let (request, delivery) =
                split(&root, &config(CachePolicy::Off, None), &summary_query());
            let (report, pending, _) = prepare_report(&request, &delivery).expect("summary fold");
            assert!(pending.join_all().is_empty());
            drop(hook);

            assert!(report.status.complete, "{:?}", report.status.errors);
            let Some(Section::Summary(row)) = report.sections.first() else {
                panic!("expected summary section");
            };
            assert_eq!(row.dirs, 0, "SummaryFold must retract old dir count before file upsert");
            assert_eq!(row.files, 1, "SummaryFold must count replacement file once");
            assert_eq!(row.bytes, 12);

            // Now test fresh snapshot write on recoverable vanish + `--stale-ok` reload.
            fs::create_dir(root.join("vanish")).expect("vanish dir");
            let v = root.join("vanish");
            let hook = crate::scan::install_walk_hook(&root, move |point| {
                if let crate::scan::WalkHookPoint::DirectoryOpen(path) = point
                    && path == v
                {
                    let _ = fs::remove_dir_all(path);
                }
                None
            });
            let snap = cache_dir.path().join("vanish.snap");
            let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
            let (request, delivery) =
                split(&root, &config(CachePolicy::On, Some(snap.clone())), &tree);
            let (report, pending, _) = prepare_report(&request, &delivery).expect("tree report");
            let save_errors = pending.join_all();
            assert!(save_errors.is_empty(), "snapshot save failed: {save_errors:?}");
            drop(hook);
            assert!(report.status.complete);

            let mut stale_fixture = config(CachePolicy::Auto, Some(snap));
            stale_fixture.stale_ok = true;
            let (stale_req, stale_del) = split(&root, &stale_fixture, &tree);
            let (cached, pending, _) =
                prepare_report(&stale_req, &stale_del).expect("stale-ok reload");
            assert!(pending.join_all().is_empty());
            assert!(cached.status.complete);
            assert_eq!(cached.provenance.source, crate::query::ReportSource::CacheOnly);
        }

        // 2. Ancestor ENOTDIR withholds fresh snapshot on `--cache on` (`B1`).
        {
            let dir = tempfile::tempdir().expect("tempdir");
            let cache_dir = tempfile::tempdir().expect("cache dir");
            let snap = cache_dir.path().join("incomplete.snap");
            let root = dir.path().canonicalize().expect("canonical");
            fs::create_dir_all(root.join("parent/sub")).expect("parent/sub");
            let p = root.join("parent");
            let s = root.join("parent/sub");
            let hook = crate::scan::install_walk_hook(&root, move |point| {
                if let crate::scan::WalkHookPoint::DirectoryOpen(path) = point
                    && path == s
                    && p.is_dir()
                {
                    fs::remove_dir_all(&p).expect("rm parent");
                    fs::write(&p, b"file").expect("replace parent");
                }
                None
            });
            let tree = Query { views: vec![ViewSpec::Tree], ..Query::default() };
            let (request, delivery) =
                split(&root, &config(CachePolicy::On, Some(snap.clone())), &tree);
            let (report, pending, _) = prepare_report(&request, &delivery).expect("tree report");
            assert!(pending.join_all().is_empty());
            drop(hook);
            assert!(!report.status.complete, "ancestor ENOTDIR must be incomplete");

            let mut stale_fixture = config(CachePolicy::Auto, Some(snap));
            stale_fixture.stale_ok = true;
            let (stale_req, stale_del) = split(&root, &stale_fixture, &tree);
            assert!(
                prepare_report(&stale_req, &stale_del).is_err(),
                "incomplete walk must withhold fresh snapshot"
            );
        }

        // 3. `SummaryFold` with `.gitignore` (`ignored_heads` + dir-only rule):
        //    - `tmp/` (ignored dir head) replaced by unignored file `tmp` (12 B)
        //    - `ign/sub` (ignored dir below ignored head `ign/`) vanishes
        //    - `ign/keep.txt` (ignored file, 4 B) remains
        {
            let dir = tempfile::tempdir().expect("tempdir");
            let root = dir.path().canonicalize().expect("canonical");
            fs::write(root.join(".gitignore"), b"tmp/\nign/\n").expect("gitignore");
            fs::create_dir(root.join("tmp")).expect("tmp dir");
            fs::create_dir_all(root.join("ign/sub")).expect("ign/sub");
            fs::write(root.join("ign/keep.txt"), b"1234").expect("ign/keep");

            let tmp_abs = root.join("tmp");
            let sub_abs = root.join("ign/sub");
            let hook = crate::scan::install_walk_hook(&root, move |point| {
                if let crate::scan::WalkHookPoint::DirectoryOpen(path) = point {
                    if path == tmp_abs && tmp_abs.is_dir() {
                        fs::remove_dir(&tmp_abs).expect("rm tmp dir");
                        fs::write(&tmp_abs, b"hello-world!").expect("write tmp file");
                    } else if path == sub_abs && sub_abs.is_dir() {
                        fs::remove_dir(&sub_abs).expect("rm sub dir");
                    }
                }
                None
            });
            let (request, delivery) =
                split(&root, &config(CachePolicy::Off, None), &summary_query());
            let (report, pending, _) =
                prepare_report(&request, &delivery).expect("summary fold gitignore");
            assert!(pending.join_all().is_empty());
            drop(hook);

            assert!(report.status.complete, "{:?}", report.status.errors);
            let Some(Section::Summary(row)) = report.sections.first() else {
                panic!("expected summary section");
            };
            // Remaining: dirs = [ign] (1, ignored); files = [.gitignore (10 B), tmp (12 B),
            // ign/keep.txt (4 B, ignored)].
            assert_eq!(row.dirs, 1, "only ign/ dir survives");
            assert_eq!(row.files, 3, ".gitignore + replacement file tmp + ign/keep.txt");
            assert_eq!(row.bytes, 10 + 12 + 4);
            let ignored = row.ignored.expect("ignored partition present");
            assert_eq!(ignored.dirs, 1, "ign/ is ignored; retracted tmp/ and ign/sub are gone");
            assert_eq!(ignored.files, 1, "only ign/keep.txt is ignored; file tmp is unignored");
            assert_eq!(ignored.bytes, 4);
        }
    }
}
