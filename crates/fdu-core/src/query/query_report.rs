//! Views over a built index, and the report they produce.
//!
//! Every view is a pure function of an index and a [`Selection`]: they read, and nothing
//! else. Producers submit observations and the index commits them; a report can never
//! become a third way to change state.
//!
//! # Two metadata query tiers
//!
//! An unfiltered request reads the roll-up state the index already maintains, so it costs
//! O(directories) for a tree and O(1) for a summary regardless of how many files the tree
//! holds. Any selection filter forces the other tier: the report walks the retained
//! entries and re-aggregates only what the filter admits, because a pre-computed roll-up
//! cannot answer a question about a subset. Both tiers are milliseconds warm and neither
//! touches the filesystem; the difference is visible in a profile, not in a user's wait.
//! Optional content I/O happens before this pure reader boundary and is retained in the
//! index's separate derived tier.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::classify::{Classification, ContentFamily, DetectionConfidence, DetectionSource};
use crate::content::{
    AnalysisSet, CodeMetrics, ContentDetection, ContentProvenance, CoverageReason, FileAnalysis,
    LogicalWordStats, MetricDef, MetricRollup,
};
use crate::control::ControlCoverage;
use crate::engine_contract::{EntryKind, ScanScope, TimeBasis, Times};
use crate::index::{EntryId, ExtTally, Index, IndexView, RollUpScalars};
use crate::query::query_measures::{
    RowEstimates, RowMeasures, RowMeasuring, RowMetrics, RowTallies, TypeMix,
};
use crate::query::query_request::{Basis, NamedRoot, Request, RequestError, Roots};
use crate::query::query_selection::{
    Bound, CompiledFilter, DirectoryMetricBasis, ExtensionLevel, FilterEvaluationMode,
    IgnoredEntries, NameIdentity, Selection, ShareThreshold, SizeMetric, SortKey,
};
use crate::query::query_subtrees::newer_times;
use crate::query::{Rejection, ReportProvenance, TreeStatus, query_subtrees, query_volumes};

/// Which roll-up or listing a view reports.
///
/// Non-exhaustive, so a later view is an additive change: a match outside this crate
/// carries a wildcard arm.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ViewSpec {
    /// Matching entries, rendered as a tree or a flat list by the format axis.
    List,
    /// Per-directory roll-ups down the hierarchy.
    Tree,
    /// One row per stable detected file type.
    Types,
    /// One row per raw derived extension.
    Extensions,
    /// One row per broad content family.
    Families,
    /// Code-family rows grouped by language/type.
    Languages,
    /// Code totals, language ranking, and population contributions.
    Code,
    /// Prose and markup rows with text-volume metrics.
    Documents,
    /// A flat listing of matching entries.
    Files,
    /// The largest files, by size.
    ///
    /// A named preset over [`Self::Files`], not separate machinery:
    /// `largest ≡ files --sort size --limit 20`, restricted to regular files.
    Largest,
    /// The most recently changed regular files, on the report's clock; 20 by default.
    ///
    /// A heuristic ranked view for "what did I change lately", not a preset over
    /// [`Self::Files`]: when the caller chooses no sort, it fills its bound with files no
    /// rule ignores before gitignored ones, so a dependency install does not crowd out the
    /// caller's own work, and shows the chosen rows in time order. An explicit sort key is
    /// strict on every view, this one included, so `--sort time` is time order alone.
    Recent,
    /// One aggregate row for everything selected.
    Summary,
    /// The selected regular files by age band on the report's clock, newest first: every
    /// window from one walk ([`AgeProfile`](crate::query::AgeProfile)).
    Ages,
    /// Each filesystem the report touches, its capacity beside the bytes the report counted
    /// there ([`VolumesSection`](crate::query::VolumesSection)).
    Volumes,
}

impl ViewSpec {
    /// What this view's rows are called when they carry no time, so `--sort time` cannot
    /// order them: they keep the order they have without it, and a note says so.
    pub(crate) const fn timeless_rows(self) -> Option<&'static str> {
        match self {
            Self::Types => Some("type"),
            Self::Extensions => Some("extension"),
            Self::Families => Some("family"),
            Self::Languages => Some("language"),
            Self::Documents => Some("document"),
            _ => None,
        }
    }

    /// Whether a sort orders this view's rows. The summary, the age bands, and the
    /// filesystems each have a fixed order.
    pub(crate) const fn is_sorted(self) -> bool {
        !matches!(self, Self::Summary | Self::Ages | Self::Volumes)
    }

    /// The key this view's rows are ordered by: the caller's, unless it is a time and
    /// these rows carry none.
    fn sort_key(self, requested: Option<SortKey>) -> SortKey {
        match requested {
            Some(SortKey::Time) if self.timeless_rows().is_some() => self.default_sort(),
            Some(key) => key,
            None => self.default_sort(),
        }
    }

    /// Whether this view ranks gitignored rows last when it selects: `recent` when the
    /// caller chose no sort.
    ///
    /// An explicit sort key is strict: it means exactly that order on every view, `recent`
    /// included. `recent` alone is a heuristic for "what did I change lately", so it follows
    /// the engine architecture's ranked-recency contract (rows selected by ignored state,
    /// then time, then path, and the page shown by time and path), because installing
    /// dependencies writes thousands of files at once and time alone would answer with a
    /// page of vendored output.
    fn ranks_ignored_last(self, requested: Option<SortKey>) -> bool {
        matches!(self, Self::Recent) && requested.is_none()
    }

    /// The ordering this view uses when the caller did not choose one.
    fn default_sort(self) -> SortKey {
        match self {
            // Size-ranked by default, because "what is big" is the question these answer.
            Self::List
            | Self::Tree
            | Self::Types
            | Self::Extensions
            | Self::Families
            | Self::Languages
            | Self::Code
            | Self::Documents
            | Self::Summary
            | Self::Ages
            | Self::Volumes
            // `largest` lands here for its own reason: it is named for the ranking,
            // so the ranking is not a display default but the view's whole content.
            | Self::Largest => SortKey::Size,
            // A complete listing reads and diffs in name order, which is the only
            // reason name order is right here: the stability that justifies it
            // disappears the moment the list is truncated, which is why `files` is
            // unbounded and the two bounded presets sort by what they are named for.
            Self::Files => SortKey::Name,
            Self::Recent => SortKey::Time,
        }
    }

    /// The bound this view applies when the caller named none.
    ///
    /// `files` enumerates, so it is complete: it stands in for `fd` and `find`, and the
    /// incremental-sync watermark query depends on it — a watermark that silently returns
    /// twenty of 192,871 changed files loses data rather than merely under-reporting.
    /// The presets are summaries and bound themselves; every other view keeps the
    /// display default.
    const fn default_limit(self) -> Bound {
        match self {
            Self::Largest | Self::Recent => Bound::Limit(20),
            _ => Bound::All,
        }
    }

    /// How deep a rendered tree descends when the caller named no depth.
    ///
    /// Two levels is what makes `fdu` answer "what is big here" at a glance: the root's
    /// children and theirs. Only the tree renders a hierarchy at all, so every other
    /// view is unbounded and the question does not arise.
    const fn default_depth(self) -> Bound {
        match self {
            Self::Tree => Bound::Limit(5),
            _ => Bound::All,
        }
    }

    /// Whether this view reports regular files only.
    ///
    /// `tree` already reports directory sizes, so a `largest` that listed directories
    /// would duplicate it at a coarser grain and push the actual files out of the window.
    const fn files_only(self) -> bool {
        matches!(self, Self::Largest | Self::Recent)
    }

    /// Every view, in the order a full report renders them.
    ///
    /// One list, so a front end cannot hold a stale copy: the Python binding kept its own
    /// view parser and silently rejected `largest` and `recent` for exactly that reason.
    ///
    /// A slice, so a later view changes its length and not its type: as an array, every
    /// view added was a break for a caller that named `[ViewSpec; N]`, and one that
    /// `cargo-semver-checks` does not report.
    pub const ALL: &'static [Self] = &[
        Self::List,
        Self::Summary,
        Self::Volumes,
        Self::Ages,
        Self::Tree,
        Self::Families,
        Self::Types,
        Self::Extensions,
        Self::Languages,
        Self::Code,
        Self::Documents,
        Self::Largest,
        Self::Recent,
        Self::Files,
    ];

    /// Parse one view name.
    ///
    /// Lives here rather than in a front end because it is the axis's grammar, not one
    /// surface's flag parsing — the CLI and the Python binding must accept exactly the
    /// same words or the two disagree about what a request means.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "list" => Ok(Self::List),
            "tree" => Ok(Self::Tree),
            "types" => Ok(Self::Types),
            "extensions" => Ok(Self::Extensions),
            "families" => Ok(Self::Families),
            "languages" => Ok(Self::Languages),
            "code" => Ok(Self::Code),
            "documents" => Ok(Self::Documents),
            "largest" => Ok(Self::Largest),
            "recent" => Ok(Self::Recent),
            "files" => Ok(Self::Files),
            "summary" => Ok(Self::Summary),
            "ages" => Ok(Self::Ages),
            "volumes" => Ok(Self::Volumes),
            // The expectation only. Each front end names its own flag and quotes the
            // offending token, so neither ends up saying "invalid --view invalid view".
            _ => Err(format!("expected one of {}", Self::vocabulary())),
        }
    }

    /// The accepted spellings, for an error message that teaches the vocabulary.
    pub fn vocabulary() -> String {
        let mut names: Vec<&str> = Self::ALL.iter().map(|view| view.label()).collect();
        names.push("full");
        names.join(", ")
    }

    /// Stable wire label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Tree => "tree",
            Self::Types => "types",
            Self::Extensions => "extensions",
            Self::Families => "families",
            Self::Languages => "languages",
            Self::Code => "code",
            Self::Documents => "documents",
            Self::Largest => "largest",
            Self::Recent => "recent",
            Self::Files => "files",
            Self::Summary => "summary",
            Self::Ages => "ages",
            Self::Volumes => "volumes",
        }
    }

    /// The analyzers this view shows, and so requests when a request builds its own basis.
    ///
    /// Only a view with no metadata meaning implies anything. `code` and `documents`
    /// display nothing without analysis, so naming one is asking for its analyzer, and
    /// refusing it would only make the caller type the analyzer as well. `languages`,
    /// `types`, and `families` gain metrics under an analyzer but are metadata reports
    /// without one, and `full` is the metadata digest: none of them implies anything,
    /// because a display choice with a cheap meaning must never turn into a read of every
    /// file in the tree with nothing in the command to say so.
    ///
    /// A match over every view, so a new one forces this decision. A basis an index
    /// already holds is never widened by it: a read refuses a view its basis cannot
    /// answer ([`RequestError::ViewNeedsAnalyzer`](crate::query::RequestError)).
    pub const fn implies(self) -> AnalysisSet {
        match self {
            Self::Code => AnalysisSet::CODE_ONLY,
            Self::Documents => AnalysisSet::WORDS_ONLY,
            Self::List
            | Self::Tree
            | Self::Types
            | Self::Extensions
            | Self::Families
            | Self::Languages
            | Self::Files
            | Self::Largest
            | Self::Recent
            | Self::Summary
            | Self::Ages
            | Self::Volumes => AnalysisSet::NONE,
        }
    }

    /// The analyzers whose results this view displays, when its basis holds them.
    ///
    /// The other half of [`Self::implies`]: a view shows everything it implies, and the
    /// grouping views show more than they imply. `types`, `families`, and `languages` add
    /// line, code, and word columns to each row under whichever analyzers ran, while `code`
    /// shows only code analysis and `documents` only words. What a report says about
    /// analysis no selected view displays is decided against this table, so a request that
    /// pays for code analysis and shows only `documents` says so rather than staying silent
    /// because one view displayed something.
    ///
    /// A match over every view, so a new one forces this decision too.
    pub const fn shows(self) -> AnalysisSet {
        match self {
            Self::Types | Self::Families | Self::Languages => AnalysisSet::ALL,
            Self::Code => AnalysisSet::CODE_ONLY,
            Self::Documents => AnalysisSet::WORDS_ONLY,
            Self::List
            | Self::Tree
            | Self::Extensions
            | Self::Files
            | Self::Largest
            | Self::Recent
            | Self::Summary
            | Self::Ages
            | Self::Volumes => AnalysisSet::NONE,
        }
    }

    /// The view a request displays its analysis in when the caller named none.
    ///
    /// The converse of [`Self::implies`], and free for the same reason: it re-projects
    /// state the request already pays for. Without it, a request that reads every
    /// eligible file reports a directory tree containing none of the results. For each
    /// view that implies an analyzer, this is that view, which a test pins so the two
    /// tables cannot drift.
    pub const fn default_for(analysis: AnalysisSet) -> Self {
        match (analysis.includes_code(), analysis.includes_words()) {
            (true, _) => Self::Code,
            (false, true) => Self::Documents,
            (false, false) if analysis.is_enabled() => Self::Families,
            (false, false) => Self::List,
        }
    }

    /// Resolve the view axis from a caller's spec against what the analyzers can answer.
    ///
    /// The whole job in one place: the list grammar, `full` expansion, and the default
    /// when the caller named nothing. All three lived in the CLI, so `--view tree,tree`
    /// was a typo there and a silent no-op through the Python API -- one request meaning
    /// two things depending on which door it came through (fdu-jozr) -- and the binding
    /// kept its own partial copy that had already drifted (fdu-ggux, fdu-gw5b).
    ///
    /// Returns the views to render and the ones `full` had to drop, so a caller can state
    /// the omission rather than hide it.
    ///
    /// `label` names the axis as the calling surface spells it, for the reason
    /// `AnalysisSet::parse_labeled` takes one: rewriting the message afterwards hits the
    /// user's own token (fdu-7j6z).
    pub fn resolve(
        spec: Option<&str>,
        analysis: AnalysisSet,
        label: &str,
    ) -> Result<(Vec<Self>, Vec<Self>), String> {
        Self::resolve_rejecting(spec, analysis).map_err(|rejection| rejection.labeled(label))
    }

    /// [`Self::resolve`], refusing with the value and expectation rather than a sentence, so
    /// the request model can name the axis in a typed refusal.
    pub(crate) fn resolve_rejecting(
        spec: Option<&str>,
        analysis: AnalysisSet,
    ) -> Result<(Vec<Self>, Vec<Self>), Rejection> {
        ViewList::parse(spec).map(|views| views.resolve(analysis))
    }

    /// The views a request displays when its caller named none: the one
    /// [`Self::default_for`] the analyzers, or both content views when both analyzers ran.
    pub fn defaults_for(analysis: AnalysisSet) -> Vec<Self> {
        if analysis.includes_code() && analysis.includes_words() {
            vec![Self::Code, Self::Documents]
        } else {
            vec![Self::default_for(analysis)]
        }
    }

    /// Why `full` cannot appear beside another view.
    ///
    /// Stated once, here, because it was stated twice: the CLI and the Python binding
    /// each carried their own copy, and the binding's had lost the trailing clause. Two
    /// copies of one rule drift silently, and a parity test comparing surface to surface
    /// only catches it when the drift reaches the wording (fdu-gw5b).
    pub const FULL_IS_EXCLUSIVE: &'static str =
        "it names the whole report and cannot be combined with another view";

    /// The summary views `full` expands to, given what the analyzers can answer.
    ///
    /// Returns the satisfiable views and those it had to skip, so a caller can report the
    /// omission rather than drop it silently. A view is satisfiable when the analyzers
    /// include everything it [`implies`](Self::implies), the same test a read applies to a
    /// view its caller named: `full` implies nothing, so it never reads for a view it
    /// contains.
    pub fn full_report(analysis: AnalysisSet) -> (Vec<Self>, Vec<Self>) {
        Self::ALL
            .iter()
            .copied()
            .filter(|view| {
                view.is_summary_view()
                    && (!analysis.includes_code() || !matches!(view, Self::Languages))
            })
            .partition(|view| analysis.contains(view.implies()))
    }

    /// Whether this view belongs in `--view full`.
    ///
    /// `full` is every *summary* view of the tree. `files` is an unbounded enumeration,
    /// and putting one inside a digest destroys the digest. `volumes` describes the host,
    /// not the tree: it asks each filesystem's capacity when the report is read, so two
    /// full reports of an unchanged tree would differ, and a digest would make capacity
    /// calls a tree of the same request does not. It is asked for by name.
    pub const fn is_summary_view(self) -> bool {
        !matches!(self, Self::List | Self::Files | Self::Volumes)
    }
}

/// The view axis as its caller wrote it: parsed, and not yet resolved against the
/// analyzers that will answer it.
///
/// Parsing and resolving are two steps because a request that builds its own basis needs
/// what the named views imply before it can know its analyzers, and `full` and the default
/// can only be resolved once it does. The grammar runs once either way, so a refusal is
/// the same whichever step a caller stops at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ViewList {
    /// The caller named no view, so the analyzers choose ([`ViewSpec::defaults_for`]).
    Default,
    /// `full`: every summary view the analyzers can answer.
    Full,
    /// The views named, in the caller's order.
    Named(Vec<ViewSpec>),
}

impl ViewList {
    /// Read a comma list of view names, or `full` alone.
    pub(crate) fn parse(spec: Option<&str>) -> Result<Self, Rejection> {
        let Some(spec) = spec else {
            return Ok(Self::Default);
        };
        let mut parsed: Vec<ViewSpec> = Vec::new();
        let mut full_seen = false;
        for raw in spec.split(',') {
            let token = raw.trim();
            if token.is_empty() {
                return Err(Rejection::new(spec, "empty entry in the list"));
            }
            if token.eq_ignore_ascii_case("full") {
                if full_seen || !parsed.is_empty() {
                    return Err(Rejection::new("full", ViewSpec::FULL_IS_EXCLUSIVE));
                }
                full_seen = true;
                continue;
            }
            if full_seen {
                return Err(Rejection::new("full", ViewSpec::FULL_IS_EXCLUSIVE));
            }
            let view =
                ViewSpec::parse(token).map_err(|expected| Rejection::new(token, expected))?;
            if parsed.contains(&view) {
                return Err(Rejection::new(spec, format!("{token:?} appears more than once")));
            }
            parsed.push(view);
        }
        Ok(if full_seen { Self::Full } else { Self::Named(parsed) })
    }

    /// The named views that imply an analyzer, in the caller's order.
    ///
    /// Empty for `full` and for the default, which imply nothing: one is the metadata
    /// digest and the other is chosen *by* the analyzers.
    pub(crate) fn implying(&self) -> Vec<ViewSpec> {
        match self {
            Self::Named(views) => {
                views.iter().copied().filter(|view| view.implies().is_enabled()).collect()
            }
            Self::Default | Self::Full => Vec::new(),
        }
    }

    /// Every analyzer the named views imply.
    pub(crate) fn implies(&self) -> AnalysisSet {
        self.implying().into_iter().fold(AnalysisSet::NONE, |set, view| set.union(view.implies()))
    }

    /// The views to render and the ones `full` had to drop, given the analyzers.
    pub(crate) fn resolve(self, analysis: AnalysisSet) -> (Vec<ViewSpec>, Vec<ViewSpec>) {
        match self {
            Self::Default => (ViewSpec::defaults_for(analysis), Vec::new()),
            Self::Full => ViewSpec::full_report(analysis),
            Self::Named(views) => (views, Vec::new()),
        }
    }
}

/// What the calling surface calls the knobs a report's diagnostics name.
///
/// The same reason `ViewSpec::resolve` and `AnalysisSet::parse_labeled` take a label: a
/// rule belongs to the library, but the words a caller can act on belong to the surface
/// they came through. Telling a Python caller to "add --analyze" names a flag that does
/// not exist in their surface -- the defect that made these messages worth moving here in
/// the first place, reappearing one door over (fdu-4apt).
///
/// The view and analyzer axes both, because both diagnostics name both: the view that
/// cannot be answered, and the analyzer that would answer it. The two control limits,
/// because the note about refused `.gitignore` files names the limit that applies them.
/// The ignored-state selections and the observation switch, because selecting by ignored
/// state in a scan that reads no `.gitignore` is refused by naming both.
///
/// And every other axis a [`RequestError`](crate::query::RequestError) names: the value
/// grammars of the request model reject a value by naming its axis, and the watch
/// refusals name the knobs a watch cannot honor, so one type states each rule and each
/// surface supplies only its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisNames {
    /// The view axis.
    pub view: &'static str,
    /// The output format axis.
    pub format: &'static str,
    /// The analyzer axis.
    pub analyze: &'static str,
    /// The budget on retained `.gitignore` state.
    pub control_budget: &'static str,
    /// The limit on one `.gitignore` line.
    pub control_line_limit: &'static str,
    /// The selection of unignored entries only.
    pub exclude_ignored: &'static str,
    /// The selection of ignored entries only.
    pub only_ignored: &'static str,
    /// The switch that turns `.gitignore` observation off.
    pub read_controls: &'static str,
    /// The retention depth of a scan.
    pub scan_depth: &'static str,
    /// The switch that keeps a scan on the root's filesystem.
    pub one_filesystem: &'static str,
    /// The switch that walks into what a symbolic link points at.
    pub follow_symlinks: &'static str,
    /// The patterns an entry must match.
    pub include: &'static str,
    /// The inclusive lower bound on the entry's time.
    pub since: &'static str,
    /// The exclusive upper bound on the entry's time.
    pub before: &'static str,
    /// Which clock every time is read from.
    pub time: &'static str,
    /// The entry kinds a selection admits.
    pub kind: &'static str,
    /// The selection by ignored state, as one axis.
    pub ignored: &'static str,
    /// How deep a rendered tree descends.
    pub depth: &'static str,
    /// The minimum displayed share of the selected root.
    pub min_share: &'static str,
    /// Maximum child rows per directory.
    pub breadth: &'static str,
    /// File types per directory row's type mix.
    pub type_mix: &'static str,
    /// How many rows a view keeps.
    pub limit: &'static str,
    /// The ordering key.
    pub sort: &'static str,
    /// The size metric.
    pub size: &'static str,
    /// The logical-word denominator of a document page.
    pub words_per_page: &'static str,
    /// The cache policy.
    pub cache: &'static str,
    /// The request to answer from the snapshot alone.
    pub stale_ok: &'static str,
    /// The request to repeat the answer as a watch.
    pub watch: &'static str,
    /// Extension level for the `extensions` view.
    pub extension_level: &'static str,
    /// Opt-in `ignored_from` provenance switch.
    pub ignored_from: &'static str,
    /// Maximum size filter.
    pub max_size: &'static str,
    /// Subtree scope filter.
    pub subtree: &'static str,
    /// Directory metric basis (`own` or `subtree`).
    pub directory_metrics: &'static str,
    /// Classification kind ID filter.
    pub kind_id: &'static str,
    /// Classification family ID filter.
    pub family_id: &'static str,
    /// Classification group ID filter.
    pub group_id: &'static str,
    /// Exact ancestor component name filter.
    pub ancestor_name: &'static str,
    /// Exact basename filter.
    pub exact_name: &'static str,
    /// Logical extension filter.
    pub logical_ext: &'static str,
    /// Canonical terminal suffix filter.
    pub terminal_ext: &'static str,
    /// What joins several settings in one suggestion: flags read as one command line,
    /// keyword arguments as one call's arguments.
    pub setting_separator: &'static str,
}

impl AxisNames {
    /// How the command line spells them.
    ///
    /// `ignored` names the CLI's one `--ignored` value; the two specific selection
    /// values are available for diagnostics that prescribe one of them.
    ///
    /// `follow_symlinks` is the one axis this surface cannot set at all, so it keeps the
    /// library's name: a request carrying it came from a library or `open` caller, and
    /// naming a `--follow-symlinks` that does not exist would point them at the wrong door.
    pub const FLAGS: Self = Self {
        view: "--view",
        format: "--format",
        analyze: "--analyze",
        control_budget: "--gitignore-budget",
        control_line_limit: "--gitignore-line-limit",
        exclude_ignored: "--ignored=exclude",
        only_ignored: "--ignored=only",
        read_controls: "--no-gitignore",
        scan_depth: "--scan-depth",
        one_filesystem: "--one-filesystem",
        follow_symlinks: "follow_symlinks",
        include: "--include",
        since: "--since",
        before: "--before",
        time: "--time",
        kind: "--kind",
        ignored: "--ignored",
        depth: "--depth",
        min_share: "--min-share",
        breadth: "--breadth",
        type_mix: "--type-mix",
        limit: "--limit",
        sort: "--sort",
        size: "--size",
        words_per_page: "--words-per-page",
        cache: "--cache",
        stale_ok: "--stale-ok",
        watch: "--watch",
        extension_level: "--extension-level",
        ignored_from: "include_ignored_from",
        max_size: "--max-size",
        subtree: "--subtree",
        directory_metrics: "directory_metrics",
        kind_id: "kind_ids",
        family_id: "family_ids",
        group_id: "group_ids",
        ancestor_name: "ancestor_names",
        exact_name: "exact_names",
        logical_ext: "logical_extensions",
        terminal_ext: "terminal_extensions",
        setting_separator: " ",
    };

    /// How the library and the Python API spell them, and the default: a `Query` built
    /// without saying otherwise belongs to a library caller, not to the command line.
    ///
    /// `view` singular, matching the label the binding already passes to
    /// `ViewSpec::resolve`, so every diagnostic about this axis names it one way. It also
    /// keeps the difference from the command line to the flag dashes alone, which is what
    /// the parity harness's `surface-label` class checks.
    ///
    /// `cache` is the one name that is not a field: the Python parameter is `cache`, but its
    /// refusal has always said `invalid cache policy`, and this type moved the wording
    /// without changing it.
    pub const FIELDS: Self = Self {
        view: "view",
        format: "format",
        analyze: "analyze",
        control_budget: "control_budget",
        control_line_limit: "control_line_limit",
        exclude_ignored: "ignored=exclude",
        only_ignored: "ignored=only",
        read_controls: "read_controls",
        scan_depth: "max_depth",
        one_filesystem: "one_filesystem",
        follow_symlinks: "follow_symlinks",
        include: "include",
        since: "since",
        before: "before",
        time: "time",
        kind: "kind",
        ignored: "ignored",
        depth: "depth",
        min_share: "min_share",
        breadth: "breadth",
        type_mix: "type_mix",
        limit: "limit",
        sort: "sort",
        size: "size",
        words_per_page: "words_per_page",
        cache: "cache policy",
        stale_ok: "stale_ok",
        watch: "watch",
        extension_level: "extension_level",
        ignored_from: "include_ignored_from",
        max_size: "max_size",
        subtree: "subtree",
        directory_metrics: "directory_metrics",
        kind_id: "kind_ids",
        family_id: "family_ids",
        group_id: "group_ids",
        ancestor_name: "ancestor_names",
        exact_name: "exact_names",
        logical_ext: "logical_extensions",
        terminal_ext: "terminal_extensions",
        setting_separator: ", ",
    };
}

impl Default for AxisNames {
    fn default() -> Self {
        Self::FIELDS
    }
}

/// What a report was asked for.
#[derive(Clone, Debug)]
pub struct Query {
    /// Which entries to consider and how to shape results.
    pub selection: Selection,
    /// Which views to report, in the order they were requested.
    pub views: Vec<ViewSpec>,
    /// Presentation requested before projecting retained entries.
    pub format: crate::report_format::Format,
    /// Views `full` had to drop because the requested analyzers cannot answer them.
    ///
    /// Carried so the report can name the omission rather than leave a caller to notice a
    /// section is missing. It lived in the CLI, which meant only the CLI could tell anyone
    /// (fdu-x8u6); `ViewSpec::resolve` returns it and this is where it lands.
    pub omitted_views: Vec<ViewSpec>,
    /// What the requesting surface calls the axes its diagnostics name.
    ///
    /// Carried on the request because that is what knows which door the caller came
    /// through; the rules themselves stay here and are each stated once.
    pub axes: &'static AxisNames,
    /// Fixed logical-word denominator used to derive page equivalents after aggregation.
    pub words_per_page: u64,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            selection: Selection::default(),
            views: Vec::new(),
            format: crate::report_format::Format::Text,
            omitted_views: Vec::new(),
            axes: &AxisNames::FIELDS,
            words_per_page: crate::query::Request::DEFAULTS.words_per_page,
        }
    }
}

impl Query {
    /// Whether this view needs the directory hierarchy rather than matching flat rows.
    pub fn tree_for(&self, view: ViewSpec) -> bool {
        use crate::report_format::Format;
        match view {
            ViewSpec::List => matches!(self.format, Format::Text | Format::Tree),
            ViewSpec::Tree => !matches!(self.format, Format::Paths | Format::Long),
            ViewSpec::Files => self.format == Format::Tree,
            _ => false,
        }
    }

    /// Whether `view`'s rows carry the requested type mix: a view with directory rows, a
    /// list's, a files listing's, or a tree's.
    pub(crate) fn mixes_types(&self, view: ViewSpec) -> bool {
        self.selection.type_mix.is_some()
            && (matches!(view, ViewSpec::List | ViewSpec::Files) || self.tree_for(view))
    }

    /// Whether this read needs directory candidates and their subtree measurements.
    pub(crate) fn needs_selection_walk(&self) -> bool {
        !self.selection.is_unfiltered()
            || self.views.iter().any(|view| {
                matches!(view, ViewSpec::List | ViewSpec::Tree | ViewSpec::Files)
                    && !self.tree_for(*view)
            })
    }

    /// The bound to apply for `view`: the caller's if they named one, else the view's own.
    pub fn limit_for(&self, view: ViewSpec) -> Bound {
        self.selection.limit.unwrap_or_else(|| {
            if self.tree_for(view) {
                ViewSpec::Tree.default_limit()
            } else if view == ViewSpec::Tree {
                Bound::All
            } else {
                view.default_limit()
            }
        })
    }

    /// The tree depth to apply for `view`, on the same terms as `limit_for`.
    pub fn depth_for(&self, view: ViewSpec) -> Bound {
        self.selection.depth.unwrap_or_else(|| {
            if self.tree_for(view) { ViewSpec::Tree.default_depth() } else { view.default_depth() }
        })
    }

    /// The independent per-directory breadth cap.
    pub fn breadth_for(&self) -> Bound {
        self.selection.breadth.unwrap_or(Bound::All)
    }

    /// The minimum root-relative share for tree rows.
    pub fn min_share_for(&self) -> ShareThreshold {
        self.selection.min_share.clone().unwrap_or_else(ShareThreshold::one_percent)
    }
}

/// Which tier of the freshness ladder produced the index behind a report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReportSource {
    /// The tree was walked from scratch.
    ColdScan,
    /// A snapshot was loaded and revalidated against the filesystem.
    WarmRevalidate,
    /// A snapshot answered without the filesystem being consulted.
    CacheOnly,
}

impl ReportSource {
    /// The weaker of two sources, which is what an answer built from both can claim: one no
    /// filesystem verified is weaker than a revalidated one, which is weaker than a cold
    /// walk. A report over several roots takes it across them, as one takes it across tiers.
    #[must_use]
    pub fn weaker(self, other: Self) -> Self {
        let rank = |source| match source {
            Self::ColdScan => 0,
            Self::WarmRevalidate => 1,
            Self::CacheOnly => 2,
        };
        if rank(other) > rank(self) { other } else { self }
    }
}

/// One directory's row in a tree view.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// its fields; only the engine builds one.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TreeNode {
    /// Path relative to the index root; empty for the root itself.
    pub path: PathBuf,
    /// Final path component, or `.` for the root.
    pub name: String,
    /// What the entry is.
    pub kind: EntryKind,
    /// Whether this entry itself is gitignored, or `None` when its classification is unknown.
    /// This is independent of the selected subtree's `ignored` tally.
    pub entry_ignored: Option<bool>,
    /// Opt-in 0-based depth of the first effectively ignored path component; `None` when
    /// not requested.
    pub ignored_from: Option<crate::IgnoredFrom>,
    /// Apparent bytes in this subtree.
    pub bytes: u64,
    /// Allocated bytes in this subtree.
    pub allocated: u64,
    /// Files in this subtree.
    pub files: u64,
    /// Directories in this subtree.
    pub dirs: u64,
    /// Symbolic links in this subtree.
    pub symlinks: u64,
    /// Special/other entries in this subtree.
    pub others: u64,
    /// Descendant directories whose listing was not complete, excluding this node itself.
    pub incomplete_dirs: u64,
    /// The part of this subtree's tallies that `.gitignore` rules ignore, or `None` when
    /// governing controls were unobserved or could not be verified.
    ///
    /// Counted over the selected entries, like every other tally on the row, so it is zero
    /// when the selection excludes ignored entries and the whole row when it admits only
    /// them.
    pub ignored: Option<IgnoredTally>,
    /// Newest time on each clock among the regular files in this subtree, when it holds
    /// any: the files-only recency of [`SummaryRow::newest_file`], which a summary reports
    /// and which no directory's own churn moves.
    pub newest_file: Option<Times>,
    /// Newest time on each clock among the entries this row counts, or `None` when it
    /// counts none.
    ///
    /// The row's own entry counts when the selection admits it, and so does every entry
    /// beneath it that the row's tallies count, of any kind: a directory's time moves when
    /// an entry in it is created, renamed, or removed, which no surviving file's time
    /// records, and a symlink is an entry like any other. The report root is a traversal
    /// boundary rather than an entry, so its own time never counts, as no list row shows
    /// it either. Under a selection that admits everything this is a list row's
    /// [`FileRow::times`] for the same directory, so a tree and `--long` agree; under a
    /// filter each follows its own row's population. A lower bound when
    /// [`Self::complete`] is false.
    pub time: Option<Times>,
    /// Whether every directory in this row's subtree was listed in full, so its tallies and
    /// [`Self::time`] are exact rather than lower bounds; `None` for a file.
    ///
    /// False at a scan-depth boundary, below a listing that failed, and in an opened root
    /// for a directory discovery has not listed yet, by the rule a list row's
    /// [`FileRow::complete`] follows.
    pub complete: Option<bool>,
    /// Whether this directory's own child listing was complete (excluding scan-depth
    /// boundaries); `None` for non-directories. Combined with [`Self::incomplete_dirs`],
    /// distinguishes an empty directory from an unreadable owner.
    pub children_complete: Option<bool>,
    /// Signed nanoseconds from [`Self::time`] on the report's clock ([`Report::time`]) to
    /// its [`Report::age_reference_ns`], negative for a time after it; `None` when the row
    /// counts nothing, when its subtree is incomplete, since a lower-bound maximum is not
    /// an age, or when the reference cannot be represented.
    pub age_ns: Option<i128>,
    /// A file node's type and detection evidence, as a list row carries it, so a tree
    /// consumer colors a file by its type; `None` for a directory.
    pub classification: Option<ContentDetection>,
    /// What the request asked this node to measure, on the terms of
    /// [`FileRow::measures`]: its measure objects' `unignored` is `None` exactly where
    /// [`Self::ignored`] is. Read through [`Self::metrics`], [`Self::estimates`], and
    /// [`Self::type_mix`].
    pub measures: Option<Box<RowMeasures>>,
    /// Children reported beneath this node.
    pub children: Vec<TreeNode>,
    /// Disjoint child subtrees first excluded at this node's display boundary.
    pub omissions: Vec<TreeOmission>,
    /// Whether children were withheld by the depth or limit bound.
    pub truncated: bool,
}

impl TreeNode {
    /// Canonical POSIX-relative portable path matching [`crate::EntryValue::portable_path`].
    ///
    /// Derived on demand from [`Self::path`] so tree rows retain no duplicate path string.
    #[must_use]
    pub fn portable_path(&self) -> crate::PortablePath {
        crate::path_identity::portable_path(&self.path)
    }

    /// The node's measure object per population, when the request enabled content
    /// analysis ([`FileRow::metrics`]).
    pub fn metrics(&self) -> Option<&RowMetrics> {
        self.measures.as_deref().and_then(|measures| measures.metrics.as_ref())
    }

    /// The node's pooled estimates per population, when the request enabled words
    /// analysis.
    pub fn estimates(&self) -> Option<&RowEstimates> {
        self.measures.as_deref().and_then(|measures| measures.estimates.as_deref())
    }

    /// A directory node's files by type, when the request asked for a type mix
    /// ([`Selection::type_mix`]).
    pub fn type_mix(&self) -> Option<&TypeMix> {
        self.measures.as_deref().and_then(|measures| measures.type_mix.as_deref())
    }
}

/// Which independent display bound first removed a tree subtree.
///
/// Non-exhaustive, so a later bound's reason, such as a node budget's, is an additive
/// change: a match outside this crate carries a wildcard arm and labels any reason with
/// [`Self::label`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TreeOmissionReason {
    /// Below the root-relative minimum share.
    Share,
    /// Beyond the per-directory breadth cap.
    Breadth,
    /// Beyond the maximum displayed depth.
    Depth,
    /// Beyond the section's total data-row cap.
    Rows,
}

impl TreeOmissionReason {
    /// Stable machine spelling.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Share => "share",
            Self::Breadth => "breadth",
            Self::Depth => "depth",
            Self::Rows => "rows",
        }
    }
}

/// A disjoint group of direct child subtrees omitted by one display bound.
///
/// Non-exhaustive, so a later tally of what was omitted, such as its symlinks beside its
/// files, is an additive change: code outside the engine reads its fields; only the engine
/// builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TreeOmission {
    /// The first exclusion boundary.
    pub reason: TreeOmissionReason,
    /// Direct child roots omitted at this boundary.
    pub entries: usize,
    /// Exact recursive regular-file tally, distinct from direct child roots.
    pub files: Option<u64>,
    /// Exact apparent remainder when the subtree measurements are complete.
    pub bytes: Option<u64>,
    /// Exact allocated remainder when the subtree measurements are complete.
    pub allocated: Option<u64>,
    /// Ignored part of the omitted subtrees, when their governing rules are known.
    pub ignored: Option<IgnoredSize>,
}

/// Exact ignored byte sizes on a disjoint omitted subtree.
/// Directory inode usage is not part of either size metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IgnoredSize {
    /// Apparent bytes of ignored regular files.
    pub bytes: u64,
    /// Allocated bytes of ignored regular files.
    pub allocated: u64,
}

impl IgnoredSize {
    fn from_tally(tally: IgnoredTally) -> Self {
        Self { bytes: tally.bytes, allocated: tally.allocated }
    }

    fn checked_add(self, other: Self) -> Option<Self> {
        Some(Self {
            bytes: self.bytes.checked_add(other.bytes)?,
            allocated: self.allocated.checked_add(other.allocated)?,
        })
    }
}

/// Content not represented by a listed row in a projected tree, shared by every format.
/// The root gives context; each displayed direct child represents its entire recursive
/// subtree, even where expansion below that child is bounded. Only the root's immediate
/// omission boundaries contribute, or the omitted root when no root row is shown.
/// Unknown or overflowing constituents propagate as `None`.
///
/// Non-exhaustive, so a later tally beside `files` is an additive change: code outside the
/// engine reads its fields and builds one with [`Self::from_tree`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TreeRemainder {
    /// Recursive regular files outside displayed top-level subtrees.
    pub files: Option<u64>,
    /// Apparent bytes in hidden subtrees.
    pub bytes: Option<u64>,
    /// Allocated bytes in hidden subtrees.
    pub allocated: Option<u64>,
    /// Ignored part of the disjoint hidden subtrees, when classification is known.
    /// Human bar coloring consumes this fact; the machine remainder schema is unchanged.
    pub ignored: Option<IgnoredSize>,
    /// Applicable boundaries in stable share, depth, breadth, row order.
    pub reasons: Vec<TreeOmissionReason>,
}

impl TreeRemainder {
    /// Summarize the selected population not represented by displayed top-level rows.
    pub fn from_tree(root: Option<&TreeNode>, omissions: &[TreeOmission]) -> Option<Self> {
        let mut result = Self {
            files: Some(0),
            bytes: Some(0),
            allocated: Some(0),
            ignored: Some(IgnoredSize::default()),
            reasons: Vec::new(),
        };
        let mut add = |omission: &TreeOmission| {
            result.files = result.files.zip(omission.files).and_then(|(a, b)| a.checked_add(b));
            result.bytes = result.bytes.zip(omission.bytes).and_then(|(a, b)| a.checked_add(b));
            result.allocated =
                result.allocated.zip(omission.allocated).and_then(|(a, b)| a.checked_add(b));
            result.ignored =
                result.ignored.zip(omission.ignored).and_then(|(a, b)| a.checked_add(b));
            if !result.reasons.contains(&omission.reason) {
                result.reasons.push(omission.reason);
            }
        };
        // A displayed child directory already carries all of its descendants in its
        // rollup. Omissions below it limit expansion, not the represented population.
        let boundary = root.map_or(omissions, |root| root.omissions.as_slice());
        for omission in boundary {
            add(omission);
        }
        result.reasons.sort_by_key(|why| match why {
            TreeOmissionReason::Share => 0,
            TreeOmissionReason::Depth => 1,
            TreeOmissionReason::Breadth => 2,
            TreeOmissionReason::Rows => 3,
        });
        (!result.reasons.is_empty()).then_some(result)
    }
}

/// Resolved, independent display bounds for one hierarchical section.
///
/// Non-exhaustive, so a later bound is an additive change: code outside the engine reads
/// its fields; only the engine builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TreeDisplayLimits {
    /// Deepest displayed entry; root is depth zero.
    pub depth: Bound,
    /// Root-relative minimum share.
    pub min_share: ShareThreshold,
    /// Child rows admitted per directory.
    pub breadth: Bound,
    /// Data rows admitted in the section, including the root.
    pub rows: Bound,
}

impl Drop for TreeNode {
    /// Release children iteratively.
    ///
    /// The derived drop glue recurses once per level, so a deeply nested tree would
    /// exhaust the stack on release even after every renderer was made iterative — the
    /// same hazard the index avoids when freeing a subtree. Taking the children out first
    /// turns that recursion into a loop.
    fn drop(&mut self) {
        let mut pending = std::mem::take(&mut self.children);
        while let Some(mut node) = pending.pop() {
            pending.extend(std::mem::take(&mut node.children));
        }
    }
}

/// The part of a row's tallies that `.gitignore` rules ignore.
///
/// An entry is ignored when a rule matches it or any ancestor directory, as git cannot
/// re-include a file below an excluded directory. Below a refused `.gitignore`
/// ([`Report::ignore_rules`]) the split is not exact in either direction; the sizes it
/// divides are.
///
/// Non-exhaustive, so a later count beside `files` and `dirs` is an additive change: code
/// outside the engine reads its fields, and builds one only from [`Default`], then by
/// field.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct IgnoredTally {
    /// Ignored files.
    pub files: u64,
    /// Ignored directories. Always zero on an extension row, which counts files only.
    pub dirs: u64,
    /// Apparent bytes across ignored files.
    pub bytes: u64,
    /// Allocated bytes across ignored files.
    pub allocated: u64,
}

impl IgnoredTally {
    /// The ignored share of a roll-up: what `all` holds beyond `unignored`.
    pub(crate) fn between(all: RollUpScalars, unignored: RollUpScalars) -> Self {
        Self {
            files: all.files.saturating_sub(unignored.files),
            dirs: all.dirs.saturating_sub(unignored.dirs),
            bytes: all.bytes.saturating_sub(unignored.bytes),
            allocated: all.allocated.saturating_sub(unignored.allocated),
        }
    }

    pub(super) fn add(&mut self, other: Self) {
        self.files = self.files.saturating_add(other.files);
        self.dirs = self.dirs.saturating_add(other.dirs);
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.allocated = self.allocated.saturating_add(other.allocated);
    }
}

/// One extension's row in a types view.
#[derive(Clone, Debug)]
pub struct TypeRow {
    /// The derived extension, including its leading dot.
    pub extension: String,
    /// Files with this extension.
    pub files: u64,
    /// Apparent bytes across those files.
    pub bytes: u64,
    /// Allocated bytes across those files.
    pub allocated: u64,
    /// The ignored part of this row, or `None` when governing controls are unknown.
    pub ignored: Option<IgnoredTally>,
}

/// Dimension used by a generic metric-summary section.
///
/// Non-exhaustive, so a later dimension, such as a tally by registry group, is an additive
/// change: a match outside this crate carries a wildcard arm.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum MetricGroup {
    /// Stable detected file type or language ID.
    Type,
    /// Broad code/prose/markup/data/binary family.
    Family,
}

/// Exact share represented as an integer fraction.
///
/// A grouped section's rows partition its denominator: with no share filter or row bound,
/// their numerators sum to it exactly.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MetricShare {
    /// This row's value in the section's share metric. On a section's total row it is the
    /// denominator itself, the sum of the rows, which for document words can differ from
    /// the total row's own pooled `document_words`.
    pub numerator: u64,
    /// Sum of every row's numerator before the share filter and display truncation.
    pub denominator: u64,
}

/// Metric used as the numerator and denominator of grouped percentages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShareMetric {
    /// Apparent file bytes selected by the query.
    ApparentBytes,
    /// Allocated filesystem bytes selected by the query.
    AllocatedBytes,
    /// Standard code lines from `code-sloc-v1`.
    CodeLines,
    /// Raw or reader-visible normalized document words, selected by analysis depth.
    DocumentWords,
    /// Whitespace-delimited words from the shared lines unit.
    RawWords,
}

impl ShareMetric {
    /// Stable machine label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ApparentBytes => "apparent_bytes",
            Self::AllocatedBytes => "allocated_bytes",
            Self::CodeLines => "code_lines",
            Self::DocumentWords => "document_words",
            Self::RawWords => "raw_words",
        }
    }
}

/// One stable group in a metric-summary section.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct ReportMetricValues {
    /// Physical lines, present with the lines unit.
    pub physical_lines: Option<u64>,
    /// Blank lines, present with the lines unit.
    pub blank_lines: Option<u64>,
    /// Nonblank lines, present with the lines unit.
    pub nonblank_lines: Option<u64>,
    /// Raw words, present with the lines unit.
    pub raw_words: Option<u64>,
    /// Code lines, present with the code unit.
    pub code_lines: Option<u64>,
    /// Comment lines, present with the code unit.
    pub comment_lines: Option<u64>,
    /// Code-analyzer blank lines, present with the code unit.
    pub code_blank_lines: Option<u64>,
    /// Logical words, present with the words unit.
    pub logical_words: Option<u64>,
    /// Paragraphs, present with the words unit.
    pub paragraphs: Option<u64>,
    /// Reader-visible words, present with the words unit.
    pub visible_words: Option<u64>,
    /// Reader-visible logical words, present with the words unit.
    pub visible_logical_words: Option<u64>,
    /// Query-selected document words, present with the words unit.
    pub document_words: Option<u64>,
}

impl ReportMetricValues {
    fn for_analysis(analysis: AnalysisSet) -> Self {
        let lines = analysis.is_enabled().then_some(0);
        let code = analysis.includes_code().then_some(0);
        let words = analysis.includes_words().then_some(0);
        Self {
            physical_lines: lines,
            blank_lines: lines,
            nonblank_lines: lines,
            raw_words: lines,
            code_lines: code,
            comment_lines: code,
            code_blank_lines: code,
            logical_words: words,
            paragraphs: words,
            visible_words: words,
            visible_logical_words: words,
            document_words: words,
        }
    }

    fn add_assign(&mut self, other: &Self) {
        add_optional(&mut self.physical_lines, other.physical_lines);
        add_optional(&mut self.blank_lines, other.blank_lines);
        add_optional(&mut self.nonblank_lines, other.nonblank_lines);
        add_optional(&mut self.raw_words, other.raw_words);
        add_optional(&mut self.code_lines, other.code_lines);
        add_optional(&mut self.comment_lines, other.comment_lines);
        add_optional(&mut self.code_blank_lines, other.code_blank_lines);
        add_optional(&mut self.paragraphs, other.paragraphs);
        add_optional(&mut self.visible_words, other.visible_words);
    }
}

fn add_optional(total: &mut Option<u64>, value: Option<u64>) {
    if let (Some(total), Some(value)) = (total, value) {
        *total = total.saturating_add(value);
    }
}

/// One stable group in a metric-summary section.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct MetricRow {
    /// Analyzer units requested for this row.
    pub analysis: AnalysisSet,
    /// Stable type or family label.
    pub id: String,
    /// Broad family for type-grouped rows.
    pub family: ContentFamily,
    /// Matching regular files.
    pub files: u64,
    /// Apparent bytes.
    pub bytes: u64,
    /// Allocated bytes.
    pub allocated: u64,
    /// Files whose requested metrics completed.
    pub analyzed_files: u64,
    /// Additive content metric slots.
    pub metrics: ReportMetricValues,
    /// Additive sufficient statistics behind `logical_words`.
    pub(crate) logical_word_stats: LogicalWordStats,
    /// Additive sufficient statistics behind `visible_logical_words`.
    pub(crate) visible_logical_word_stats: LogicalWordStats,
    /// Query-selected raw document words before normalization.
    pub document_raw_words: u64,
    /// Additive sufficient statistics for the query-selected document projection.
    pub document_word_stats: LogicalWordStats,
    /// Analyzed files that supplied normalized document statistics.
    pub document_metric_files: u64,
    /// Explicit content-analysis outcomes.
    pub coverage: BTreeMap<CoverageReason, u64>,
    /// Lines-unit outcomes.
    pub lines_coverage: BTreeMap<CoverageReason, u64>,
    /// Code-unit outcomes when requested.
    pub code_coverage: Option<BTreeMap<CoverageReason, u64>>,
    /// Words-unit outcomes when requested.
    pub words_coverage: Option<BTreeMap<CoverageReason, u64>>,
    /// Files by the classification tier that established their type.
    pub detection_sources: BTreeMap<DetectionSource, u64>,
    /// Files by classification confidence.
    pub detection_confidence: BTreeMap<DetectionConfidence, u64>,
    /// Files carrying a bounded generated-file marker.
    pub generated_files: u64,
    /// Files below a conventional vendored path.
    pub vendored_files: u64,
    /// Files below a conventional documentation path or basename.
    pub documentation_files: u64,
    /// Exact share in the report's selected size metric.
    pub share: MetricShare,
}

impl MetricRow {
    /// Return one registry metric when its owning analyzer unit was requested.
    pub fn metric_value(&self, metric: &MetricDef) -> Option<u64> {
        if !self.analysis.contains(metric.owner) {
            return None;
        }
        match metric.name {
            "physical_lines" => self.metrics.physical_lines,
            "blank_lines" => self.metrics.blank_lines,
            "nonblank_lines" => self.metrics.nonblank_lines,
            "raw_words" => self.metrics.raw_words,
            "code_lines" => self.metrics.code_lines,
            "comment_lines" => self.metrics.comment_lines,
            "code_blank_lines" => self.metrics.code_blank_lines,
            "logical_words" => self.metrics.logical_words,
            "paragraphs" => self.metrics.paragraphs,
            "visible_words" => self.metrics.visible_words,
            "visible_logical_words" => self.metrics.visible_logical_words,
            "document_words" => self.metrics.document_words,
            _ => None,
        }
    }

    fn finish_derived_metrics(&mut self) {
        if self.analysis.includes_words() {
            self.metrics.logical_words = Some(self.logical_word_stats.logical_words());
            self.metrics.visible_logical_words =
                Some(self.visible_logical_word_stats.logical_words());
            self.metrics.document_words = Some(self.document_word_stats.logical_words());
        }
    }
}

/// Totals and grouped rows for types, families, languages, or documents.
#[derive(Clone, Debug)]
pub struct MetricSummary {
    /// Grouping dimension.
    pub group: MetricGroup,
    /// Totals across every row before display truncation.
    ///
    /// Logical, visible logical, and document words are derived from the pooled
    /// statistics, so they can differ from the sum of the rows' values. The total's share
    /// is the rows' sum over itself, the denominator every row's share uses.
    pub total: MetricRow,
    /// Sorted, display-bounded rows.
    pub rows: Vec<MetricRow>,
    /// Rows before the bound was applied.
    pub total_rows: usize,
    /// Rows removed by the explicit minimum-share filter before the row bound.
    pub share_omitted: usize,
    /// Metric used for every row's exact share.
    pub share_metric: ShareMetric,
    /// Logical words per derived page.
    pub words_per_page: u64,
}

/// Code measurements for one selected file population.
#[derive(Clone, Debug, Default)]
pub struct CodeTally {
    /// Code-family regular files, including files the analyzer could not measure.
    pub source_files: u64,
    /// Files with a successful code result.
    pub analyzed_files: u64,
    /// Sum of successful code results; coverage identifies unavailable contributions.
    pub metrics: CodeMetrics,
    /// Outcome counts for records that reached the code analyzer.
    pub coverage: BTreeMap<CoverageReason, u64>,
    /// Selected source files without a retained analyzer record.
    pub missing_records: u64,
}

impl CodeTally {
    fn add_file(&mut self, record: Option<&crate::content::FileAnalysis>) {
        self.source_files = self.source_files.saturating_add(1);
        match record.and_then(|record| record.code) {
            Some(outcome) => {
                *self.coverage.entry(outcome.coverage()).or_default() += 1;
                if let Some(value) = outcome.value() {
                    self.analyzed_files = self.analyzed_files.saturating_add(1);
                    self.metrics.code_lines =
                        self.metrics.code_lines.saturating_add(value.code_lines);
                    self.metrics.comment_lines =
                        self.metrics.comment_lines.saturating_add(value.comment_lines);
                    self.metrics.code_blank_lines =
                        self.metrics.code_blank_lines.saturating_add(value.code_blank_lines);
                }
            }
            None => self.missing_records = self.missing_records.saturating_add(1),
        }
    }
}

/// Complete measured contribution of one detected code language.
#[derive(Clone, Debug)]
pub struct CodeLanguageRow {
    /// Stable file-type ID.
    pub language: String,
    /// All selected files in this language.
    pub selected: CodeTally,
    /// Selected files known to be non-ignored, when classification was observed.
    pub non_ignored: Option<CodeTally>,
    /// Selected files known to be ignored, when classification was observed.
    pub ignored: Option<CodeTally>,
    /// Selected files whose ignore classification is unknown.
    pub unknown: CodeTally,
    /// Share of measured code lines in the selected population.
    pub share: MetricShare,
}

/// Code-first projection with explicit coverage and display omissions.
#[derive(Clone, Debug)]
pub struct CodeOverview {
    /// Selected ignored population for this answer.
    pub population: IgnoredEntries,
    /// Totals for the selected population before display bounds.
    pub selected: CodeTally,
    /// Known non-ignored contribution when classification was observed.
    pub non_ignored: Option<CodeTally>,
    /// Known ignored contribution when classification was observed.
    pub ignored: Option<CodeTally>,
    /// Contribution whose ignore classification could not be established.
    pub unknown: CodeTally,
    /// Selected regular files whose type cascade did not establish a family.
    pub unclassified_files: u64,
    /// Languages with at least one analyzed source file.
    pub analyzed_languages: u64,
    /// Language rows eligible before the display row bound.
    pub total_languages: usize,
    /// Rows removed by the explicit minimum-share filter before the row bound.
    pub share_omitted: usize,
    /// Detected code languages ordered by the resolved sort and stable name ties.
    pub languages: Vec<CodeLanguageRow>,
    /// Denominator of language shares, always measured selected code lines.
    pub share_metric: ShareMetric,
}

/// Analyzer identity attached to a content-capable report.
#[derive(Clone, Debug)]
pub struct ContentReportMetadata {
    /// Requested analysis profile.
    pub profile: AnalysisSet,
    /// Type-rule, option, and analyzer dialect identity.
    pub provenance: ContentProvenance,
}

/// 4-byte packed storage for `Option<IgnoredFrom>` on [`FileRow`], keeping [`FileRow`]
/// within its 192-byte layout by fitting inside the row's 4 bytes of tail padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompactIgnoredFrom(u32);

impl CompactIgnoredFrom {
    pub(crate) const NONE: Self = Self(u32::MAX);
    const UNKNOWN: u32 = u32::MAX - 1;
    const NOT_IGNORED: u32 = u32::MAX - 2;

    pub(crate) const fn encode(value: Option<crate::IgnoredFrom>) -> Self {
        match value {
            None => Self::NONE,
            Some(crate::IgnoredFrom::Unknown) => Self(Self::UNKNOWN),
            Some(crate::IgnoredFrom::NotIgnored) => Self(Self::NOT_IGNORED),
            Some(crate::IgnoredFrom::Depth(depth)) => {
                Self(if depth < Self::NOT_IGNORED { depth } else { Self::NOT_IGNORED - 1 })
            }
        }
    }

    pub(crate) const fn decode(self) -> Option<crate::IgnoredFrom> {
        match self.0 {
            u32::MAX => None,
            Self::UNKNOWN => Some(crate::IgnoredFrom::Unknown),
            Self::NOT_IGNORED => Some(crate::IgnoredFrom::NotIgnored),
            depth => Some(crate::IgnoredFrom::Depth(depth)),
        }
    }
}

/// One matching entry in a flat view. Directory size and times describe its subtree
/// after exclusions; other entries carry their own metadata. Nested rows may overlap.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// its fields; only the engine builds one.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FileRow {
    /// Position of the row's root among the report's roots ([`Report::roots`]); 0 for a
    /// report over one root.
    pub root: usize,
    /// Path relative to the row's root.
    pub path: PathBuf,
    /// What the entry is.
    pub kind: EntryKind,
    /// Apparent bytes.
    pub bytes: u64,
    /// Allocated bytes.
    pub allocated: u64,
    /// The entry's time on both clocks ([`Attrs::times`](crate::Attrs::times)); a
    /// measured directory's is the newest of each in its eligible subtree, and a lower
    /// bound when `complete` is `Some(false)`.
    pub times: Times,
    /// Whether the entry's status change was observed; when it was not, `times.changed`
    /// is its modification time ([`crate::Attrs::times`]), [`Self::changed_ns`] is
    /// `None`, as a watch record's is for the same entry, and a report that counts a
    /// regular file by change time says how many files it so timed. Always true for a
    /// directory, whose times are maxima.
    pub status_observed: bool,
    /// Descendant regular files for a directory; absent for other entry kinds.
    pub files: Option<u64>,
    /// Descendant directories, excluding the matching root; absent for other kinds.
    pub dirs: Option<u64>,
    /// Whether a directory's eligible subtree was listed in full, so its bytes, counts,
    /// and times are exact; `Some(false)` makes them lower bounds and its age unknown.
    /// Absent for other kinds.
    pub complete: Option<bool>,
    /// Signed nanoseconds since the entry's time on the report's clock at the request's
    /// reference instant, or `None` when the reference is unrepresentable or the subtree
    /// is incomplete.
    pub age_ns: Option<i128>,
    /// Whether `.gitignore` rules ignore this entry, or `None` when its governing rules
    /// were unobserved or could not be verified.
    pub ignored: Option<bool>,
    /// Opt-in 0-based depth of the first effectively ignored path component; packed into
    /// 4 bytes so [`FileRow`] stays 192 bytes. Read through [`Self::ignored_from`].
    pub(crate) ignored_from: CompactIgnoredFrom,
    /// Value of the requested numeric metric used for sorting, when measured.
    ///
    /// Unchanged by the row's measure objects, and equal to them: under an additive sort
    /// metric it is `metrics.all`'s value of it, under a pooled one `estimates.all`'s.
    pub sort_value: Option<u64>,
    /// Existing type and heuristic evidence for regular files.
    pub classification: Option<ContentDetection>,
    /// What the request asked this row to measure beyond the fields above, or `None`
    /// when it asked for nothing: no content analysis and no type mix. One box, so a
    /// row of a report that measures nothing is no larger for it. Read through
    /// [`Self::metrics`], [`Self::estimates`], and [`Self::type_mix`].
    pub measures: Option<Box<RowMeasures>>,
}

impl FileRow {
    /// Canonical POSIX-relative portable path matching [`crate::EntryValue::portable_path`].
    ///
    /// Derived on demand from [`Self::path`] so flat rows keep their 192-byte layout and
    /// pay no extra allocation per row during walks.
    #[must_use]
    pub fn portable_path(&self) -> crate::PortablePath {
        crate::path_identity::portable_path(&self.path)
    }

    /// Opt-in 0-based depth of the first effectively ignored path component, or `None`
    /// when `include_ignored_from` was not requested.
    #[must_use]
    pub const fn ignored_from(&self) -> Option<crate::IgnoredFrom> {
        self.ignored_from.decode()
    }

    /// The row's measure object per population, when the request enabled content
    /// analysis; `None` otherwise, and for a symlink or other entry, which counts no
    /// regular file.
    pub fn metrics(&self) -> Option<&RowMetrics> {
        self.measures.as_deref().and_then(|measures| measures.metrics.as_ref())
    }

    /// The row's pooled estimates per population, when the request enabled words
    /// analysis, on the terms of [`Self::metrics`].
    pub fn estimates(&self) -> Option<&RowEstimates> {
        self.measures.as_deref().and_then(|measures| measures.estimates.as_deref())
    }

    /// A directory row's files by type, when the request asked for a type mix
    /// ([`Selection::type_mix`]); `None` for every other row.
    pub fn type_mix(&self) -> Option<&TypeMix> {
        self.measures.as_deref().and_then(|measures| measures.type_mix.as_deref())
    }

    /// The entry's observed change time, or `None` when its status change was not
    /// observed and `times.changed` stands in with its modification time; machine
    /// output's `changed_ns`.
    #[must_use]
    pub const fn changed_ns(&self) -> Option<i64> {
        if self.status_observed { Some(self.times.changed) } else { None }
    }
}

/// The aggregate row of a summary view.
///
/// Non-exhaustive, so a later count beside `files` and `dirs`, such as the roll-up's leaf
/// counts, is an additive change: code outside the engine reads its fields, and builds one
/// only from [`Default`], then by field.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct SummaryRow {
    /// Files selected.
    pub files: u64,
    /// Directories selected.
    pub dirs: u64,
    /// Symbolic links selected.
    pub symlinks: u64,
    /// Special/other entries selected.
    pub others: u64,
    /// Descendant directories whose listing was not complete, excluding the summary's own
    /// root directory.
    pub incomplete_dirs: u64,
    /// Whether the summary root directory's own child listing was complete (`Some(true)` /
    /// `Some(false)`).
    pub children_complete: Option<bool>,
    /// Apparent bytes.
    pub bytes: u64,
    /// Allocated bytes.
    pub allocated: u64,
    /// The ignored part of what was selected, or `None` when governing rules were
    /// unobserved or could not be verified for a contributing entry.
    pub ignored: Option<IgnoredTally>,
    /// Newest regular file's time on each clock, when any was selected.
    pub newest_file: Option<Times>,
}

/// One view's results.
///
/// Non-exhaustive, and so is each variant with named fields, so a later section or field
/// is an additive change: a match outside this crate carries a wildcard arm and reads a
/// variant's fields with `..`; only the engine builds one.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Section {
    /// A code-first overview with selected totals and bounded language rows.
    Code(Box<CodeOverview>),
    /// A tree view.
    #[non_exhaustive]
    Tree {
        /// The view whose directory hierarchy is shown.
        view: ViewSpec,
        /// Bounds resolved before projection.
        limits: TreeDisplayLimits,
        /// The bounded directory roll-ups of a report over one root, or `None` when the row
        /// limit is zero or the report has several roots.
        root: Option<Box<TreeNode>>,
        /// What the section's top boundary omitted: the root of one root's tree under a
        /// zero row limit, or the root rows the row limit cut from several roots' trees.
        omissions: Vec<TreeOmission>,
        /// The rows of a report over several roots, which has no single root node: a total
        /// and one ordinary tree per root. `None` for a report over one root.
        roots: Option<Box<RootTrees>>,
    },
    /// An extension view at the requested [`ExtensionLevel`].
    #[non_exhaustive]
    Extensions {
        /// Extension level tallied (`Raw`, `Logical`, or `Canonical`).
        level: ExtensionLevel,
        /// The rows, already sorted and bounded.
        rows: Vec<TypeRow>,
        /// Rows before the bound was applied.
        total: usize,
        /// Rows removed by the explicit minimum-share filter before the row bound.
        share_omitted: usize,
    },
    /// A generic type/family content summary.
    #[non_exhaustive]
    Metrics {
        /// Requested preset that selected grouping and family filters.
        view: ViewSpec,
        /// Generic grouped metrics.
        summary: Box<MetricSummary>,
    },
    /// A flat listing: `files`, or one of its bounded presets.
    ///
    /// Carries the view for the same reason `Metrics` does — three views share this shape
    /// and a reader has to be told which one produced the rows.
    #[non_exhaustive]
    Files {
        /// Which of `files`, `largest`, or `recent` produced these rows.
        view: ViewSpec,
        /// The rows, already sorted and bounded for that view.
        rows: Vec<FileRow>,
        /// Rows before the bound was applied.
        ///
        /// Reported so a bound can never be silent: twenty rows of 192,871 look complete
        /// unless the report says otherwise, and a consumer reading the machine format
        /// has no other way to tell.
        total: usize,
        /// Gitignored rows that order ahead of this page's last row by time, which time
        /// alone would show before it, left out because `recent` ranks gitignored rows
        /// last when the caller chose no sort; zero for every other view, for an explicit
        /// sort, which is strict, and whenever the ranking passed over nothing.
        ///
        /// The ranking states itself as a bound does: the rows are what the ranking chose,
        /// and this says how many ignored files it passed over to choose them, newer ones,
        /// or older under [`Selection::reverse`](crate::query::Selection::reverse). Machine
        /// output names it `ignored_demoted` where it is not zero.
        ignored_demoted: usize,
    },
    /// A summary view.
    Summary(SummaryRow),
    /// An age profile.
    Ages(Box<crate::query::AgeProfile>),
    /// The filesystems the report touches.
    Volumes(Box<crate::query::VolumesSection>),
}

/// The rows of a tree over several roots.
///
/// No synthetic node joins the roots: a tree node is an entry, with a kind from the
/// snapshot's vocabulary, and the total is none. So the section carries the total beside
/// the trees, and each tree is the one its root alone would have, measured against the
/// combined total.
#[derive(Clone, Debug)]
pub struct RootTrees {
    /// The first row: every root's totals together, or `None` when the row limit is zero.
    pub total: Option<TreeTotal>,
    /// The trees the row limit kept, in display order: the tree sorter's, with each root's
    /// label as its name.
    pub trees: Vec<RootTree>,
}

/// One root's tree in a report over several roots.
#[derive(Clone, Debug)]
pub struct RootTree {
    /// Position of the tree's root among the report's roots.
    pub root: usize,
    /// The root's row and what it shows beneath it, named by the root's label, with paths
    /// relative to the root. Every root is a row, whatever its share, since its caller
    /// named it; its own bounds are recorded on it as one root's would be.
    pub tree: TreeNode,
}

/// The total row of a tree over several roots: the merge of their root rows.
///
/// The same values a [`TreeNode`] carries, without the identity of an entry: no path,
/// name, or kind, because no entry is the total.
///
/// Non-exhaustive, so a later value a tree node gains is an additive change here too: code
/// outside the engine reads its fields; only the engine builds one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TreeTotal {
    /// Apparent bytes under every root.
    pub bytes: u64,
    /// Allocated bytes under every root.
    pub allocated: u64,
    /// Files under every root.
    pub files: u64,
    /// Directories under every root.
    pub dirs: u64,
    /// Symbolic links under every root.
    pub symlinks: u64,
    /// Special/other entries under every root.
    pub others: u64,
    /// Descendant incomplete directories across every root.
    pub incomplete_dirs: u64,
    /// The ignored part of the totals, or `None` when any root's is unknown.
    pub ignored: Option<IgnoredTally>,
    /// The newest regular file under any root ([`TreeNode::newest_file`]).
    pub newest_file: Option<Times>,
    /// The newest activity any root's row counts ([`TreeNode::time`]).
    pub time: Option<Times>,
    /// Whether every root was listed in full.
    pub complete: bool,
    /// Whether every root directory's own direct child listing was complete.
    pub children_complete: bool,
    /// Signed nanoseconds from [`Self::time`] to the report's age reference, on the
    /// terms of [`TreeNode::age_ns`].
    pub age_ns: Option<i128>,
}

impl Section {
    /// Which view produced this section.
    pub fn view(&self) -> ViewSpec {
        match self {
            Self::Code(_) => ViewSpec::Code,
            Self::Extensions { .. } => ViewSpec::Extensions,
            Self::Tree { view, .. } | Self::Metrics { view, .. } | Self::Files { view, .. } => {
                *view
            }
            Self::Summary(_) => ViewSpec::Summary,
            Self::Ages(_) => ViewSpec::Ages,
            Self::Volumes(_) => ViewSpec::Volumes,
        }
    }
}

/// A rendered answer: provenance, plus one section per requested view.
#[derive(Clone)]
#[non_exhaustive]
pub struct Report {
    /// The instant every age is measured from, on the report's clock, in epoch
    /// nanoseconds; unknown outside i64.
    pub age_reference_ns: Option<i64>,
    /// Requested presentation; Text resolves from each section projection.
    pub format: crate::report_format::Format,
    /// Completeness and bounded failure detail for this answer.
    pub status: TreeStatus,
    /// Source, currency, and timing for this answer and its retained tiers.
    pub provenance: ReportProvenance,
    /// The semantic scan scope represented by this report.
    ///
    /// A projected cache load constructs its index directly in the requested controls-off
    /// scope, so every report route reads this value from the same requested-scope index.
    pub scope: ScanScope,
    /// Analyzer units requested for this answer.
    pub requested_analysis: AnalysisSet,
    /// Resolved views requested and answerable by this analyzer set.
    pub requested_views: Vec<ViewSpec>,
    /// Resolved views requested but unavailable from this analyzer set.
    pub omitted_views: Vec<ViewSpec>,
    /// Absolute path of the indexed root of a report over one root, and `None` for a
    /// report over several, which names them in [`Self::roots`].
    ///
    /// Exactly one of the two is set, so a report over one root needs no label and has the
    /// same shape on every route: a one-shot report, an opened root's, and a watch's.
    pub root: Option<PathBuf>,
    /// The roots of a report over several, each with its label and canonical path, in the
    /// caller's order; `None` for a report over one root.
    ///
    /// Every path in the report stays relative to its own root, and rows, status errors,
    /// and `.gitignore` refusals carry the position of that root here, so
    /// `roots[row.root].path.join(&row.path)` names an entry exactly. Text prints each
    /// path after its root's label instead.
    pub roots: Option<Vec<NamedRoot>>,
    /// Remarks about the report itself, in the order a renderer should print them.
    ///
    /// Facts about what was asked for and what could be answered -- not telemetry about
    /// the run, which the schema deliberately excludes. Deliberately not serialised: a
    /// machine consumer reads the omission from which sections are absent, and adding a
    /// field to the envelope would be a schema change for something only humans read.
    pub notes: Vec<String>,
    /// Actionable suggestions, rendered once after factual notes; excluded from wire data.
    pub tips: Vec<String>,
    /// Surface vocabulary for actionable display-bound suggestions.
    pub axes: &'static AxisNames,
    /// Which size metric this report answers in.
    ///
    /// Carried on the report so a renderer shows the same number the ordering used;
    /// printing apparent bytes beside an allocated-bytes ranking looks like a sorting
    /// bug and is worse than either metric alone.
    pub size: SizeMetric,
    /// Which clock every time in this report is read from, serialised as the request's
    /// `time`: each row's `time_ns` and `age_ns`, the tree's age column, and `ages`.
    ///
    /// Rows keep both clocks ([`FileRow::times`]), so a renderer reads this rather than
    /// guess which one a row's age was measured on.
    pub time: TimeBasis,
    /// Registered numeric metric used for sorting, when selected.
    pub sort_metric: Option<&'static str>,
    /// The requested type mix's bound ([`Selection::type_mix`]), serialised in the request
    /// when set.
    pub type_mix: Option<Bound>,
    /// Requested extension level for the `extensions` view ([`Selection::extension_level`]).
    pub extension_level: ExtensionLevel,
    /// Whether list rows and tree nodes include opt-in `ignored_from` provenance.
    pub include_ignored_from: bool,
    /// Analyzer identity when sparse content records are present.
    pub analysis: Option<ContentReportMetadata>,
    /// Which entries the rows count by `.gitignore` classification.
    ///
    /// Carried for the renderer, like [`Self::size`], and not serialised: a row whose
    /// selection admits only ignored entries is wholly ignored, so text leaves the ignored
    /// share off rather than repeat the size beside it.
    pub ignored_entries: IgnoredEntries,
    /// Whether ignore classification applies every `.gitignore` in scope, serialised as
    /// `ignore_rules`.
    ///
    /// Not operational completeness: a refused control file leaves [`TreeStatus::complete`]
    /// true and every size exact, and costs only the ignored and unignored split below
    /// it. [`Self::notes`] names the directories and the knob that applies them.
    pub ignore_rules: ControlCoverage,
    /// One section per requested view, in request order.
    pub sections: Vec<Section>,
    /// What the selection admitted beside what the scan retained, serialised as the
    /// envelope's `selected` and `scanned`.
    ///
    /// A filtered tree's root is 100% of what was selected, which reads as the whole tree
    /// unless the report says otherwise; these two tallies are what lets it say so, in a
    /// note for people and in fields a parser needs no note for.
    pub selection: SelectionCoverage,
    /// True when the caller prepared this report with `include_row_measures = false` and
    /// skipped a `RowMeasuring` pass that `RowMeasuring::for_request` would otherwise have
    /// run; machine renderers refuse such a report rather than emitting incomplete rows.
    pub(crate) row_measures_omitted: bool,
}

impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = f.debug_struct("Report");
        s.field("age_reference_ns", &self.age_reference_ns)
            .field("format", &self.format)
            .field("status", &self.status)
            .field("provenance", &self.provenance)
            .field("scope", &self.scope)
            .field("requested_analysis", &self.requested_analysis)
            .field("requested_views", &self.requested_views)
            .field("omitted_views", &self.omitted_views)
            .field("root", &self.root)
            .field("roots", &self.roots)
            .field("notes", &self.notes)
            .field("tips", &self.tips)
            .field("axes", &self.axes)
            .field("size", &self.size)
            .field("time", &self.time)
            .field("sort_metric", &self.sort_metric)
            .field("type_mix", &self.type_mix)
            .field("extension_level", &self.extension_level)
            .field("include_ignored_from", &self.include_ignored_from)
            .field("analysis", &self.analysis)
            .field("ignored_entries", &self.ignored_entries)
            .field("ignore_rules", &self.ignore_rules)
            .field("sections", &self.sections)
            .field("selection", &self.selection);
        if self.row_measures_omitted {
            s.field("row_measures_omitted", &self.row_measures_omitted);
        }
        s.finish()
    }
}

/// What a report's selection admitted, beside what its scan retained.
///
/// Both tallies are the root totals over every root of the report: `selected` is what a
/// summary of the same selection reports, the files the selection admits or covers, and
/// `scanned` is the unfiltered root roll-up the index already maintains, of the scan's
/// own population (under `--ignored=only`, its ignored part), so the pair costs nothing a
/// report did not already compute. They are equal for a selection that filters nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionCoverage {
    /// What the selection admitted or covers.
    pub selected: EntryTotals,
    /// Everything the scan retained of its population.
    pub scanned: EntryTotals,
}

/// Files, directories, and bytes in both metrics, for [`SelectionCoverage`].
///
/// Non-exhaustive, so a later count a summary row gains is an additive change here too:
/// code outside the engine reads its fields, and builds one only from [`Default`], then by
/// field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct EntryTotals {
    /// Regular files.
    pub files: u64,
    /// Directories.
    pub dirs: u64,
    /// Apparent bytes of the regular files.
    pub bytes: u64,
    /// Allocated bytes of the regular files.
    pub allocated: u64,
}

impl EntryTotals {
    fn of(row: &SummaryRow) -> Self {
        Self { files: row.files, dirs: row.dirs, bytes: row.bytes, allocated: row.allocated }
    }

    /// What a scan of `population` retained of it, from the index's maintained roll-up.
    ///
    /// An `--ignored=only` scan also holds the unignored directories it walks through to
    /// reach what is ignored, and the `.gitignore` files it reads, which its population
    /// does not admit: counting them, `scanned` read as more than a selection of the same
    /// ignored state could ever select, a narrowing no note mentioned (review G7 on
    /// #209). So its tally is the index's ignored part, an `--ignored=exclude` scan's the
    /// unignored part, which is all it holds, and a full scan's everything. A selection by
    /// the same ignored state then selects exactly this.
    fn of_population(index: IndexView<'_>, population: IgnoredEntries) -> Self {
        let Some((all, unignored)) = index.partition_scalars_of(EntryId::ROOT) else {
            return Self::default();
        };
        let held = match population {
            IgnoredEntries::Include => return Self::of(&summary_from_scalars(all)),
            IgnoredEntries::Exclude => return Self::of(&summary_from_scalars(unignored)),
            IgnoredEntries::Only => IgnoredTally::between(all, unignored),
        };
        Self { files: held.files, dirs: held.dirs, bytes: held.bytes, allocated: held.allocated }
    }

    fn add(self, other: Self) -> Self {
        Self {
            files: self.files + other.files,
            dirs: self.dirs + other.dirs,
            bytes: self.bytes + other.bytes,
            allocated: self.allocated + other.allocated,
        }
    }

    const fn size(self, metric: SizeMetric) -> u64 {
        match metric {
            SizeMetric::Apparent => self.bytes,
            SizeMetric::Allocated => self.allocated,
        }
    }
}

impl SelectionCoverage {
    /// The note a filtered report ends with, or `None` when its selection admitted every
    /// file and byte the scan retained, where the note would say nothing.
    ///
    /// Files and bytes only: a `--kind file` selection admits no directory row yet every
    /// file, and its totals are the tree's.
    ///
    /// Under a scan that already kept only part of the population (`population` is not
    /// [`IgnoredEntries::Include`]), what it retained is not the tree, so the note names
    /// the scan rather than let its total read as the whole tree's (review D2 on #209).
    ///
    /// A `time_bounded` selection keeps its note when it admitted everything, as
    /// `note: selected all 2 files, 98 KiB`: a time window without `--kind file` admits a
    /// directory whenever anything in it falls inside the window, and every file beneath
    /// with it, so a root that reads 100% must not read as an unqualified "written since"
    /// (review D14 on #209). A scan that retained no file has nothing to qualify.
    fn note(
        self,
        metric: SizeMetric,
        population: IgnoredEntries,
        axes: &AxisNames,
        time_bounded: bool,
    ) -> Option<String> {
        let (selected, scanned) = (self.selected, self.scanned);
        let everything =
            selected.files == scanned.files && selected.size(metric) == scanned.size(metric);
        if everything && (!time_bounded || scanned.files == 0) {
            return None;
        }
        let human = crate::report_format::human_count;
        let bytes = crate::report_format::human_bytes;
        let files = if scanned.files == 1 { "file" } else { "files" };
        let tally = format!("{} {files}", human(scanned.files));
        let of = match population {
            IgnoredEntries::Include => tally,
            IgnoredEntries::Exclude => {
                format!("the {tally} an {} scan retained", axes.exclude_ignored)
            }
            IgnoredEntries::Only => format!("the {tally} an {} scan retained", axes.only_ignored),
        };
        if everything {
            let whole = match (scanned.files, population) {
                (1, IgnoredEntries::Include) => format!("the {of}"),
                (1, _) => of,
                _ => format!("all {of}"),
            };
            return Some(format!("note: selected {whole}, {}", bytes(scanned.size(metric))));
        }
        Some(format!(
            "note: selected {} of {of}, {} of {}",
            human(selected.files),
            bytes(selected.size(metric)),
            bytes(scanned.size(metric)),
        ))
    }
}

/// Remarks a report makes about itself.
///
/// Only what the request, the analyzers its basis holds, the resolved views, and the
/// index's coverage can establish. The CLI also prints a note quoting how many bytes
/// analysis read, which is walk telemetry the report envelope does not carry, so that one
/// stays with the performance footer where the rest of the run's telemetry lives.
///
/// Two remarks relate the analyzers to the views, one for each direction a request can
/// leave them unmatched. `full` implies nothing, so it names the views it skipped and the
/// one value of the analyzer axis that includes them alongside what already ran. And
/// analysis no selected view displays -- warming the sidecar is a supported use, so this
/// is a note rather than an error -- is named analyzer by analyzer against
/// [`ViewSpec::shows`], with a metric sort counting as a display of its analyzer. When no
/// selected view shows any analysis, the tip names the views [`ViewSpec::defaults_for`]
/// the analyzers; when some is shown, it keeps the caller's views and adds the ones that
/// show the rest, so following it never drops what the caller already sees.
///
/// `roots` names a report's roots when it has several, whose labels a note naming a
/// directory puts before it, as text puts a label before every path; `None` for one root.
fn display_notes(
    query: &Query,
    content: AnalysisSet,
    ignore_rules: &ControlCoverage,
    roots: Option<&[NamedRoot]>,
) -> (Vec<String>, Vec<String>) {
    let mut notes = Vec::new();
    let mut tips = Vec::new();
    let labels = |views: &[ViewSpec]| views.iter().map(|view| view.label()).collect::<Vec<_>>();
    if !query.omitted_views.is_empty() {
        let needed = query
            .omitted_views
            .iter()
            .fold(AnalysisSet::NONE, |set, view| set.union(view.implies()));
        let held = content.labels();
        let missing: Vec<&str> =
            needed.named().into_iter().filter(|name| !held.contains(name)).collect();
        let without = if content.is_enabled() {
            format!("{} analysis", missing.join(" and "))
        } else {
            "analysis".to_owned()
        };
        notes.push(format!(
            "note: full omits {} without {without}",
            labels(&query.omitted_views).join(", ")
        ));
        tips.push(format!(
            "tip: include them: {} {}",
            query.axes.analyze,
            content.union(needed).request_label()
        ));
    }
    if let Some((note, tip)) = refused_controls_note(ignore_rules, query.axes, roots) {
        notes.push(note);
        tips.extend(tip);
    }
    // A metric sort uses its analyzer even where no column shows it.
    let ranked = match query.selection.sort {
        Some(SortKey::Metric(name)) => crate::content::METRICS
            .iter()
            .find(|metric| metric.name == name)
            .map_or(AnalysisSet::NONE, |metric| metric.owner),
        _ => AnalysisSet::NONE,
    };
    let shown = query.views.iter().fold(ranked, |set, view| set.union(view.shows()));
    let unshown = unshown_analysis(content, shown);
    if unshown.is_enabled() {
        notes.push(format!(
            "note: {} analysis not shown by {}",
            unshown.named().join(" and "),
            labels(&query.views).join(", ")
        ));
        let mut views = if shown.is_enabled() { query.views.clone() } else { Vec::new() };
        views.extend(ViewSpec::defaults_for(unshown));
        tips.push(format!("tip: show it: {} {}", query.axes.view, labels(&views).join(",")));
    }
    (notes, tips)
}

/// The analyzers in `content` that `shown` does not display, as a set a caller could
/// request.
///
/// Every view that shows any analysis shows the shared line pass, so line counts go unshown
/// only when nothing is shown at all, and then the whole set is.
fn unshown_analysis(content: AnalysisSet, shown: AnalysisSet) -> AnalysisSet {
    if !shown.is_enabled() {
        return content;
    }
    let mut unshown = AnalysisSet::NONE;
    if content.includes_code() && !shown.includes_code() {
        unshown = unshown.with_code();
    }
    if content.includes_words() && !shown.includes_words() {
        unshown = unshown.with_words();
    }
    unshown
}

/// Directories a refused-controls note names before it counts the rest.
const REFUSED_DIRECTORIES_NAMED: usize = 5;

/// Say which `.gitignore` files were not applied, why, where, and what applies them.
///
/// The truncation states itself: the note names a few directories and counts the rest,
/// and a structured report lists up to [`crate::MAX_RETAINED_ISSUES`] beside the exact
/// count. Each limit is named with the refusals it caused only when every refusal is
/// listed; otherwise the note names every limit that could have refused an unlisted file.
/// The remedy raises exactly the limits it named, each by the name the requesting surface
/// uses, so lifting one never reads as lifting the other.
fn refused_controls_note(
    ignore_rules: &ControlCoverage,
    axes: &AxisNames,
    labels: Option<&[NamedRoot]>,
) -> Option<(String, Option<String>)> {
    use crate::control::ControlRefusalReason::{Budget, LineLimit};

    let ControlCoverage::Observed(observed) = ignore_rules else {
        return None;
    };
    if observed.is_complete() {
        return None;
    }
    let every_listed = observed.lists_every_refusal();
    let listed =
        |reason| observed.refusals.iter().filter(|refusal| refusal.reason == reason).count();
    // A listed reason certainly fired. When the list is truncated, a bounded limit may also
    // have refused an unlisted file; an unbounded one refuses nothing.
    let fired: Vec<_> = [Budget, LineLimit]
        .into_iter()
        .filter(|reason| {
            listed(*reason) > 0 || (!every_listed && observed.limits.limit_for(*reason).is_some())
        })
        .collect();
    let size = |reason| {
        observed.limits.limit_for(reason).map(|bytes| {
            crate::report_format::human_bytes(u64::try_from(bytes).unwrap_or(u64::MAX))
        })
    };
    // A refusal recorded under an unbounded limit names the limit without a size, never a
    // zero one.
    let over = |reason| {
        let (lead, noun) = match reason {
            Budget => ("over", "ignore-rule budget"),
            LineLimit => ("with a line over", "line limit"),
        };
        size(reason).map_or_else(
            || format!("{lead} the {noun}"),
            |size| format!("{lead} the {size} {noun}"),
        )
    };
    let why = if every_listed {
        let parts: Vec<String> =
            fired.iter().map(|reason| format!("{} {}", listed(*reason), over(*reason))).collect();
        parts.join(", ")
    } else {
        let parts: Vec<String> = fired.iter().map(|reason| over(*reason)).collect();
        parts.join(" or ")
    };

    let shown = observed.refusals.len().min(REFUSED_DIRECTORIES_NAMED);
    let mut directories: Vec<String> = observed.refusals[..shown]
        .iter()
        .map(|refusal| {
            let parent = refusal.path.parent().unwrap_or(Path::new(""));
            let shown = crate::query::labelled_path(labels, refusal.root, parent);
            // One root's own directory has no path to print, and is named as `.`.
            if shown.as_os_str().is_empty() { ".".to_owned() } else { shown.display().to_string() }
        })
        .collect();
    let unnamed = observed.refused.saturating_sub(u64::try_from(shown).unwrap_or(u64::MAX));
    if unnamed > 0 {
        directories.push(format!("{} more", crate::report_format::human_count(unnamed)));
    }

    // Only a bounded limit can be raised.
    let raises: Vec<String> = fired
        .iter()
        .filter_map(|reason| {
            let knob = match reason {
                Budget => axes.control_budget,
                LineLimit => axes.control_line_limit,
            };
            size(*reason).map(|size| format!("{knob} above {size}"))
        })
        .collect();
    let remedy = match raises.as_slice() {
        [] => None,
        [raise] => {
            Some(format!("tip: apply refused ignore files: raise {raise}, or set it to all"))
        }
        raises => Some(format!(
            "tip: apply refused ignore files: raise {}, or set them to all",
            raises.join(" and ")
        )),
    };
    let files = crate::report_format::human_count(observed.refused);
    let noun = if observed.refused == 1 { "file" } else { "files" };
    Some((
        format!(
            "note: ignore classification incomplete: {files} ignore {noun} not applied ({why}); affected: {}",
            directories.join(", ")
        ),
        remedy,
    ))
}

/// How many other paths a volume row's note names; past this it counts them.
const NAMED_OTHER_PATHS: usize = 3;

/// The note for a filesystem the report entered at more than one path: each other path by
/// name when there are few, so a row labelled by one root says which other root or mount
/// counted on it as well, and otherwise how many.
fn also_entered_note(labels: Option<&[NamedRoot]>, row: &crate::query::VolumeRow) -> String {
    let at = crate::report_format::volume_path(labels, row.root, &row.path);
    let others: Vec<String> = row
        .also_entered
        .iter()
        .map(|(root, path)| crate::report_format::volume_path(labels, *root, path))
        .collect();
    let named = match others.as_slice() {
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] if others.len() <= NAMED_OTHER_PATHS => {
            format!("{}, and {last}", rest.join(", "))
        }
        _ => format!("{} other paths", crate::report_format::human_count(others.len() as u64)),
    };
    format!("note: the filesystem at {at} was also entered at {named}")
}

/// Build a report from an index.
///
/// Pure: the same index, request, provenance, and capacity observation always produce
/// the same report, and nothing here reads the filesystem or mutates the index.
///
/// `capacity` is what [`observe_volumes`](crate::query::observe_volumes) observed of the
/// filesystems the index touches, which a serving route makes just before it reads a
/// request that names the `volumes` view. Capacity is a fact about the host at one
/// instant, not about the tree, so it is an argument rather than something the reader
/// looks up: given `None`, a `volumes` view reports every capacity as unknown, with a
/// note, never as zero. A request that names no `volumes` view reads none of it.
///
/// # Errors
///
/// [`Error::InvalidRequest`](crate::Error::InvalidRequest) when this index cannot answer
/// the request: it holds another analyzer set than the read asks for, a view needs content
/// nothing analyzed, or the request selects by ignored state
/// ([`Filter::ignored`](crate::query::Filter::ignored)) over an index that read no `.gitignore` -- which can say of no
/// entry that it is ignored or that it is not, so the request is refused rather than
/// answered with every entry or none.
pub fn report(
    index: &Index,
    request: &Request,
    generated_at: std::time::SystemTime,
    capacity: Option<&crate::query::VolumesObservation>,
) -> crate::Result<Report> {
    report_in(index, request, generated_at, NameIdentity::Native, capacity)
}

/// [`report`], with the selection evaluated against the named spelling of each path.
///
/// A one-shot report matches native names; an opened-root read matches portable ones, so
/// its report projection agrees with its flat and aggregate projections over one query.
pub(crate) fn report_in(
    index: &Index,
    request: &Request,
    generated_at: std::time::SystemTime,
    identity: NameIdentity,
    capacity: Option<&crate::query::VolumesObservation>,
) -> crate::Result<Report> {
    read_roots(&[index], None, request, generated_at, identity, capacity, true)
}

/// [`report_in`] under `allowance`, the rows its views may shape from a filtered walk's
/// retained result, which is what an opened read has left once the walk is paid for.
///
/// The walk runs first, and what it retained bounds what each view can shape before any
/// section is built: a listing reads its matches, a grouped view its counted files, and a
/// tree at most the children of the directories the walk kept ([`Walked::tree_reach`]).
/// A read whose views could shape more than `allowance` is refused there, `None`, having
/// read its walk and nothing else. Otherwise the report comes with the rows its views
/// shaped, the tree counted as it was built, which is never more than the bound admitted.
/// Without a walk every view reads the index directly, and nothing is shaped.
pub(crate) fn report_in_shaped_view(
    index: IndexView<'_>,
    request: &Request,
    compiled: Option<&CompiledFilter>,
    generated_at: std::time::SystemTime,
    identity: NameIdentity,
    capacity: Option<&crate::query::VolumesObservation>,
    allowance: u64,
) -> crate::Result<Option<(Report, u64)>> {
    let reads = match compiled {
        Some(compiled) => {
            let read = RootRead::new_with_compiled(0, index, request, compiled, identity);
            let reads = vec![read];
            combined_totals_fit(&reads)?;
            reads
        }
        None => root_reads(&[index], None, request, identity)?,
    };
    let query = &request.query;
    let read = &reads[0];
    let Some(walked) = &read.walked else {
        return Ok(Some((report_of(&reads, None, request, generated_at, capacity, true).0, 0)));
    };
    let trees = query.views.iter().filter(|view| query.tree_for(**view)).count();
    let listed = query
        .views
        .iter()
        .fold(0_u64, |total, view| total.saturating_add(walked.shaped_rows(*view, query)));
    let reach =
        walked.tree_reach(read.index).saturating_mul(u64::try_from(trees).unwrap_or(u64::MAX));
    if listed.saturating_add(reach) > allowance {
        return Ok(None);
    }
    let (report, examined) = report_of(&reads, None, request, generated_at, capacity, true);
    debug_assert!(examined <= reach, "a tree examines no more than the walk let it reach");
    Ok(Some((report, listed.saturating_add(examined))))
}

/// Build one report over several roots from one index per root, in the roots' order.
///
/// The report is the sum of the reports over each root, merged before any display bound:
/// sizes, counts, rows, shares, and bounds are taken over the union, once. A tree has a
/// total row and one tree per root, rows and issues carry the position of their root in
/// [`Report::roots`], and every path stays relative to its own root. With one root this is
/// [`report`], unchanged: no total, no labels, and [`Report::root`] set.
///
/// Pure, as [`report`] is, and given capacity as it is. A caller that already holds an
/// index per root, from [`open`](crate::open) or
/// [`scan_into_index`](crate::scan::scan_into_index), composes them here; a one-shot
/// caller uses [`prepare_roots_report`](crate::prepare_roots_report), which walks each
/// root first.
///
/// Over several roots on Unix, the overlap check below visits every entry of every index,
/// so each call costs time in proportion to the entries the indexes hold, not only to the
/// rows the report shows; a caller reporting repeatedly over the same indexes pays it on
/// each call (review E2 on #192, `fdu-hv0l`).
///
/// # Errors
///
/// [`Error::InvalidRequest`](crate::Error::InvalidRequest) with
/// [`RequestError::RootMismatch`] when the indexes are not the roots' indexes, one for one
/// and in order; with [`RequestError::RootScopesDiffer`] when they hold different scan
/// scopes; with [`RequestError::RootReachedInside`] when, on Unix, one root's index
/// entered a directory with another root's device and inode, as
/// [`prepare_roots_report`](crate::prepare_roots_report) refuses it; and whatever
/// [`report`] refuses of any of them. The overlap check compares identities as each index
/// recorded them and reads nothing, so an index loaded without verification
/// ([`Delivery::stale_ok`](crate::query::Delivery::stale_ok)) is refused for a directory
/// whose device and inode another root's directory has taken since the snapshot was
/// written, where [`prepare_roots_report`](crate::prepare_roots_report) confirms the match
/// with one read and answers (review E3 on #192, `fdu-eqyx`).
pub fn report_roots(
    indexes: &[&Index],
    roots: &Roots,
    request: &Request,
    generated_at: std::time::SystemTime,
    capacity: Option<&crate::query::VolumesObservation>,
) -> crate::Result<Report> {
    let named = roots.as_slice();
    for position in 0..indexes.len().max(named.len()) {
        let held = indexes.get(position).map(|index| index.root_path().to_path_buf());
        let requested = named.get(position).map(|root| root.path.clone());
        if held != requested {
            return Err(crate::Error::InvalidRequest(RequestError::RootMismatch {
                held: held.unwrap_or_default(),
                requested: requested.unwrap_or_default(),
            }));
        }
    }
    // One report has one scope: its sizes, its `.gitignore` coverage, and what it says it
    // scanned are each one root's under it, so indexes opened under different scopes have
    // no one answer (review B4 on #192). The engine's own runs take one request's scope.
    if let Some(other) = indexes.iter().find(|index| index.scope() != indexes[0].scope()) {
        return Err(crate::Error::InvalidRequest(RequestError::RootScopesDiffer {
            first: indexes[0].root_path().to_path_buf(),
            other: other.root_path().to_path_buf(),
        }));
    }
    // An index that entered another root through an alias, a bind mount or a firmlink no
    // path showed when the roots were resolved, would count that root's paths twice, and a
    // several-root report refuses it as its walks do (review D3 on #192). Each index is
    // compared as it was walked, with no filesystem read, so the read stays pure.
    let aliases = roots.aliases();
    if !aliases.is_empty() {
        for (position, index) in indexes.iter().enumerate() {
            let other = |identity| aliases.other_root(identity, position);
            if let Some((inner, at)) = index.entered_directory_with(other) {
                return Err(crate::Error::InvalidRequest(
                    roots.reached_inside(position, inner, &at),
                ));
            }
        }
    }
    let labels = roots.is_several().then_some(roots);
    read_roots(indexes, labels, request, generated_at, NameIdentity::Native, capacity, true)
}

/// [`report_roots`] for the engine's own runs, which built each index from its root and
/// need not check that they belong together; `roots` is `None` for one root.
pub(crate) fn read_indexes(
    indexes: &[&Index],
    roots: Option<&Roots>,
    request: &Request,
    generated_at: std::time::SystemTime,
) -> crate::Result<Report> {
    read_indexes_with_row_measures(indexes, roots, request, generated_at, true)
}

/// [`read_indexes`], allowing a caller that will render only a human format (`text`,
/// `tree`, `paths`, or `long`) to skip per-row measure accumulation that those renderers
/// never read.
pub(crate) fn read_indexes_with_row_measures(
    indexes: &[&Index],
    roots: Option<&Roots>,
    request: &Request,
    generated_at: std::time::SystemTime,
    include_row_measures: bool,
) -> crate::Result<Report> {
    let capacity = crate::query::observe_volumes(indexes, request);
    read_roots(
        indexes,
        roots,
        request,
        generated_at,
        NameIdentity::Native,
        capacity.as_ref(),
        include_row_measures,
    )
}

/// Whether a walked tree over `index` reads its rows' completeness from subtree
/// measurements: the read walks, a view is a tree, and some subtree may be unlisted, so the
/// walk alone cannot say which rows are complete.
fn walked_tree_measured(index: IndexView<'_>, query: &Query) -> bool {
    query.needs_selection_walk()
        && query.views.iter().any(|view| query.tree_for(*view))
        && !query_subtrees::every_subtree_listed(index)
}

/// Resolve the tightest directory anchor inside `index` for `filter`'s `subtree`,
/// returning `None` when that anchor does not exist as a directory.
pub(crate) fn resolve_scope_anchor(
    index: IndexView<'_>,
    filter: &CompiledFilter,
) -> Option<(EntryId, PathBuf)> {
    if let Some(sub) = filter.subtree_native() {
        if sub.as_os_str().is_empty() {
            return Some((EntryId::ROOT, PathBuf::new()));
        }
        let id = index.lookup(sub)?;
        return (index.kind_of(id) == Some(EntryKind::Dir)).then(|| (id, sub.to_path_buf()));
    }
    Some((EntryId::ROOT, PathBuf::new()))
}

/// Number of retained entries inside `filter`'s resolved scope anchor, read in O(1) from
/// maintained roll-ups so `report_work` preflight charges only the resolved subtree.
pub(crate) fn scope_entry_count_view(index: IndexView<'_>, filter: &CompiledFilter) -> u64 {
    let Some((id, _)) = resolve_scope_anchor(index, filter) else {
        return 0;
    };
    if id == EntryId::ROOT {
        return index.len().saturating_sub(1);
    }
    let Some((all, _)) = index.partition_scalars_of(id) else {
        return 0;
    };
    all.files
        .saturating_add(all.dirs)
        .saturating_add(all.symlinks)
        .saturating_add(all.others)
        .saturating_add(u64::from(filter.subtree_include_self()))
}

/// Whether a read of `query` over `index` measures every subtree, in a pass of its own,
/// before its selection walk: for the walk's directory candidates when directory metrics
/// read subtrees and the filter can admit a directory, or for a walked tree's completeness
/// ([`walked_tree_measured`]).
pub(crate) fn measures_subtrees_view(index: IndexView<'_>, query: &Query) -> bool {
    let uses_subtree_metrics =
        query.selection.filter.directory_metrics != DirectoryMetricBasis::Own;
    walked_tree_measured(index, query)
        || (query.needs_selection_walk()
            && uses_subtree_metrics
            && (query.selection.filter.kinds.is_empty()
                || query.selection.filter.kinds.contains(&EntryKind::Dir)))
}

/// One root's part of a read: its index, and everything the reader derives from that index
/// before a section combines it with any other root's.
struct RootRead<'a> {
    /// Position among the report's roots; 0 for a report over one root.
    root: usize,
    /// The root's index view.
    index: IndexView<'a>,
    /// Resolved scope anchor `(id, native_path)`, or `None` when a `subtree`
    /// names a directory that does not exist in this index.
    scope_anchor: Option<(EntryId, PathBuf)>,
    /// The filtered traversal, when the selection needs one.
    walked: Option<Walked>,
    /// Subtree measurements, for the walk's directory predicates and, where
    /// [`Self::tree_measured`], a walked tree's completeness.
    directories: Option<BTreeMap<EntryId, query_subtrees::SubtreeValues>>,
    /// Whether a walked tree reads its completeness from [`Self::directories`].
    tree_measured: bool,
    /// An unfiltered tree's activity pass, over an index that may hold an unlisted subtree.
    activity: Option<query_subtrees::ActivityTable>,
    /// Whether any requested view is a tree, which is what reads recency.
    tree_views: bool,
    /// Every entry as a row, built once when more than one unfiltered view consumes rows.
    unfiltered_rows: Option<Vec<FileRow>>,
    /// Whether rows should compute opt-in `ignored_from` provenance.
    include_ignored_from: bool,
}

impl<'a> RootRead<'a> {
    /// Validate `request` against what `index` holds and derive what its sections read.
    fn new(
        root: usize,
        index: IndexView<'a>,
        request: &Request,
        identity: NameIdentity,
    ) -> crate::Result<Self> {
        request.validate_read(&Basis::held_by_view(index)).map_err(crate::Error::InvalidRequest)?;
        let compiled = request.query.selection.filter.compile(
            FilterEvaluationMode::Report,
            index.observes_controls(),
            index.types(),
            identity,
        )?;
        Ok(Self::from_compiled(root, index, &request.query, &compiled, identity))
    }

    /// Derive what a pre-validated, pre-compiled request's sections read without
    /// recompiling `Filter` (used by `OpenedIndex::read(Report)`).
    fn new_with_compiled(
        root: usize,
        index: IndexView<'a>,
        request: &Request,
        compiled: &CompiledFilter,
        identity: NameIdentity,
    ) -> Self {
        Self::from_compiled(root, index, &request.query, compiled, identity)
    }

    fn from_compiled(
        root: usize,
        index: IndexView<'a>,
        query: &Query,
        compiled: &CompiledFilter,
        identity: NameIdentity,
    ) -> Self {
        let scope_anchor = resolve_scope_anchor(index, compiled);
        let needs_walk = query.needs_selection_walk();
        let tree_views = query.views.iter().any(|view| query.tree_for(*view));
        let collect_extensions = query.views.contains(&ViewSpec::Extensions);
        let activity = (tree_views && !needs_walk && !query_subtrees::every_subtree_listed(index))
            .then(|| query_subtrees::activity(index));
        let tree_measured = walked_tree_measured(index, query);
        let directories =
            (measures_subtrees_view(index, query) && scope_anchor.is_some()).then(|| {
                let start = scope_anchor.clone().expect("checked present");
                query_subtrees::measure(index, compiled, identity, start)
            });
        let walked = needs_walk.then(|| {
            walk(
                index,
                compiled,
                query.selection.extension_level,
                collect_extensions,
                query.selection.include_ignored_from,
                identity,
                directories.as_ref(),
                scope_anchor.as_ref(),
            )
        });
        let row_consumers =
            query.views.iter().copied().filter(|view| needs_unfiltered_entry_rows(*view)).count();
        let unfiltered_rows = (walked.is_none() && row_consumers > 1)
            .then(|| every_entry(index, query.selection.include_ignored_from));
        Self {
            root,
            index,
            scope_anchor,
            walked,
            directories,
            tree_measured,
            activity,
            tree_views,
            unfiltered_rows,
            include_ignored_from: query.selection.include_ignored_from,
        }
    }

    /// Where this root's tree reads each row's newest activity and completeness, when the
    /// request has a tree.
    fn recency(&self) -> Option<TreeRecency<'_>> {
        let measured = self.directories.as_ref().filter(|_| self.tree_measured);
        match (&self.activity, &self.walked) {
            (Some(table), _) => Some(TreeRecency::Unfiltered(table)),
            (None, Some(walked)) => Some(TreeRecency::Walked { walked, measured }),
            (None, None) => self.tree_views.then_some(TreeRecency::Maintained(self.index)),
        }
    }

    /// The root's own totals under the selection.
    fn summary(&self) -> SummaryRow {
        match &self.walked {
            None => unfiltered_summary(self.index, EntryId::ROOT, Path::new("")),
            Some(walked) => {
                let Some((id, _)) = &self.scope_anchor else {
                    return SummaryRow {
                        children_complete: Some(
                            self.index.state().coverage == crate::Coverage::Complete,
                        ),
                        ignored: (self.index.observes_controls()
                            && self.index.all_controls_known())
                        .then(IgnoredTally::default),
                        ..SummaryRow::default()
                    };
                };
                walked.summary_of(*id)
            }
        }
    }

    /// The rows a flat view lists from this root.
    fn entry_rows(&self) -> Cow<'_, [FileRow]> {
        entry_rows(
            self.index,
            self.walked.as_ref(),
            self.unfiltered_rows.as_deref(),
            self.include_ignored_from,
        )
    }

    /// The files a grouped view counts from this root: what the selection admitted or
    /// covers, or every entry when it filters nothing.
    fn members(&self) -> Cow<'_, [FileRow]> {
        self.walked
            .as_ref()
            .map_or_else(|| self.entry_rows(), |walked| Cow::Borrowed(walked.members.as_slice()))
    }

    /// The content records this root's index holds for the request's analyzers.
    fn content(&self, content: AnalysisSet) -> Option<crate::stored_state::ContentProjection<'a>> {
        let wanted = self.index.content_identity(content);
        self.index.content().and_then(|held| held.admit(&wanted))
    }
}

/// Refuse roots whose combined totals no `u64` can hold, as every route refuses one root's
/// ([`crate::Error::UnrepresentableTotal`]).
///
/// Each root's totals are representable, since its index refused anything else. Their sum
/// may not be, and every count, size, and share across roots is a part of it, so checking
/// it once here is what makes every sum below exact rather than wrapped or saturated.
fn combined_totals_fit(reads: &[RootRead<'_>]) -> crate::Result<()> {
    totals_fit(reads.iter().filter_map(|read| {
        let (all, _) = read.index.partition_scalars_of(EntryId::ROOT)?;
        Some((read.index.root_path(), [all.files, all.dirs, all.bytes, all.allocated]))
    }))
}

/// [`combined_totals_fit`] for the summary tier, whose roots kept a reduced row each rather
/// than an index; each row is its whole root, since that tier filters nothing.
pub(crate) fn summary_totals_fit(parts: &[SummaryPart]) -> crate::Result<()> {
    totals_fit(parts.iter().map(|part| {
        let row = part.summary;
        (part.root.as_path(), [row.files, row.dirs, row.bytes, row.allocated])
    }))
}

/// Refuse totals, each root's files, directories, bytes, and allocated bytes, whose sum
/// no `u64` holds, naming the root whose addition overflowed.
fn totals_fit<'a>(roots: impl Iterator<Item = (&'a Path, [u64; 4])>) -> crate::Result<()> {
    const COUNTERS: [&str; 4] = ["files", "directories", "bytes", "allocated bytes"];
    let mut sums = [0_u64; 4];
    for (root, values) in roots {
        for ((sum, value), counter) in sums.iter_mut().zip(values).zip(COUNTERS) {
            *sum = sum.checked_add(value).ok_or_else(|| crate::Error::UnrepresentableTotal {
                path: root.to_path_buf(),
                counter,
            })?;
        }
    }
    Ok(())
}

/// The note for the gitignored files `recent` passed over to rank them last: newer ones,
/// or older ones when the page reads oldest first.
fn passed_over_note(passed_over: usize, reverse: bool) -> String {
    format!(
        "note: gitignored files rank last: {} {} not shown",
        crate::report_format::human_count(passed_over as u64),
        if reverse { "older" } else { "newer" }
    )
}

/// The note for a time sort beside views whose rows carry no time, which keep size order
/// rather than fall back silently; `None` when the sort reached every sorted view. A
/// request in which no sorted view carries a time is refused before it is read.
///
/// `--reverse` reverses every sorted view, these rows' size order included, so the note
/// says so rather than describe an order the reader does not see.
fn timeless_rows_note(query: &Query) -> Option<String> {
    if query.selection.sort != Some(SortKey::Time) {
        return None;
    }
    let rows: Vec<&str> = query.views.iter().filter_map(|view| view.timeless_rows()).collect();
    let (last, rest) = rows.split_last()?;
    let named = match rest {
        [] => (*last).to_owned(),
        [first] => format!("{first} and {last}"),
        _ => format!("{}, and {last}", rest.join(", ")),
    };
    let reversed = if query.selection.reverse { ", reversed" } else { "" };
    Some(format!("note: {named} rows carry no time, so they keep size order{reversed}"))
}

/// The note for `files` regular files whose status change was not observed, where a
/// change-time window or `ages` counted them: their change time is their modification
/// time, a lower bound, and the reader is told so rather than left to take it as observed.
fn timed_by_modification_note(files: u64) -> String {
    let (noun, possessive) = if files == 1 { ("file has", "its") } else { ("files have", "their") };
    format!(
        "note: {} {noun} no observed status change, so {possessive} modification time stands \
         for {possessive} change time",
        crate::report_format::human_count(files)
    )
}

/// Read one report from the indexes of its roots, in the roots' order.
///
/// Every section accumulates over each root's [`RootRead`] and finalizes once, so display
/// bounds apply after the merge, against the combined total, and a report over one root is
/// this with one input.
///
/// `roots` names the roots of a report over several, one per index; `None` reads a report
/// over one root, which has no labels and keeps [`Report::root`].
fn read_roots(
    indexes: &[&Index],
    roots: Option<&Roots>,
    request: &Request,
    generated_at: std::time::SystemTime,
    identity: NameIdentity,
    capacity: Option<&crate::query::VolumesObservation>,
    include_row_measures: bool,
) -> crate::Result<Report> {
    let views: Vec<IndexView<'_>> = indexes.iter().map(|index| index.view()).collect();
    let reads = root_reads(&views, roots, request, identity)?;
    Ok(report_of(&reads, roots, request, generated_at, capacity, include_row_measures).0)
}

/// Each root's [`RootRead`], in the roots' order: every walk and pass a report makes before
/// it builds a section, so what the walks retained can price the sections first
/// ([`report_in_shaped`]).
fn root_reads<'a>(
    indexes: &[IndexView<'a>],
    roots: Option<&Roots>,
    request: &Request,
    identity: NameIdentity,
) -> crate::Result<Vec<RootRead<'a>>> {
    debug_assert!(
        roots.map_or(indexes.len() == 1, |roots| roots.as_slice().len() == indexes.len()),
        "one index per root, and labels exactly when there are several"
    );
    let reads = indexes
        .iter()
        .enumerate()
        .map(|(root, &index)| RootRead::new(root, index, request, identity))
        .collect::<crate::Result<Vec<_>>>()?;
    combined_totals_fit(&reads)?;
    Ok(reads)
}

/// The report [`read_roots`] reads from each root's [`RootRead`], with the children its
/// trees examined ([`expand`]).
fn report_of(
    reads: &[RootRead<'_>],
    roots: Option<&Roots>,
    request: &Request,
    generated_at: std::time::SystemTime,
    capacity: Option<&crate::query::VolumesObservation>,
    include_row_measures: bool,
) -> (Report, u64) {
    let labels = roots.map(Roots::as_slice);
    let index = reads[0].index;
    debug_assert!(
        reads.iter().all(|read| read.index.scope() == index.scope()),
        "every root of one request is read under one scope"
    );

    let query = &request.query;
    let content = request.basis.content;
    let unfiltered = reads.iter().all(|read| read.walked.is_none());
    let metric_consumers =
        query.views.iter().copied().filter(|view| needs_metric_resolution(*view)).count();
    // Every view that needs metric resolution also needs unfiltered entry rows, so more
    // than one metric consumer means each root built the rows they share.
    let mut shared_metric_summaries = (unfiltered && metric_consumers > 1)
        .then(|| metric_summaries(&query.views, reads, query, content));

    let age_reference_ns = crate::query::system_time_to_nanos(request.now);
    let mut examined = 0;
    let mut row_measures_omitted = false;
    let mut sections: Vec<Section> = query
        .views
        .iter()
        .enumerate()
        .map(|(position, view)| {
            let shared_metric_summary =
                shared_metric_summaries.as_mut().and_then(|summaries| summaries[position].take());
            if let Some(summary) = shared_metric_summary {
                return Section::Metrics { view: *view, summary: Box::new(summary) };
            }
            build_section(
                *view,
                reads,
                labels,
                query,
                content,
                age_reference_ns,
                capacity,
                include_row_measures,
                &mut row_measures_omitted,
                &mut examined,
            )
        })
        .collect();

    measure_ages(&mut sections, age_reference_ns, query.selection.filter.time);
    let ignore_rules =
        merge_ignore_rules(reads.iter().map(|read| read.index.control_coverage()).collect());
    let (mut notes, mut tips) = display_notes(query, content, &ignore_rules, labels);
    if content.includes_words() {
        // Of the files the report's views show, not of every record the index holds: a
        // selection that leaves a Markdown file out says nothing of it. Each metric view's
        // total counts the selection before its rows are bounded, and every view that
        // groups Markdown counts all of it, so the largest total is the count; a sum would
        // count one file once per view.
        let text_only = sections
            .iter()
            .filter_map(|section| match section {
                Section::Metrics { summary, .. } => summary
                    .total
                    .words_coverage
                    .as_ref()?
                    .get(&crate::content::CoverageReason::TextOnly)
                    .copied(),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        if text_only > 0 {
            let files = if text_only == 1 { "file" } else { "files" };
            notes.push(format!(
                "note: {text_only} Markdown {files} over {} MiB counted as plain text: every \
                 word counted visible, paragraphs are blank-line runs",
                crate::content::MARKDOWN_EXACT_BYTES / (1024 * 1024)
            ));
        }
    }
    tips.extend(retained_refusals_tip(query, &ignore_rules));
    let population = request.basis.scope.population;
    let selection =
        reads.iter().fold(SelectionCoverage::default(), |total, read| SelectionCoverage {
            selected: total.selected.add(EntryTotals::of(&read.summary())),
            scanned: total.scanned.add(EntryTotals::of_population(read.index, population)),
        });
    // A selection by the ignored state the scan already kept narrows nothing it retained.
    if query.selection.narrows(population) {
        notes.extend(selection.note(
            query.selection.filter.size,
            population,
            query.axes,
            !query.selection.filter.window.is_unbounded(),
        ));
    }
    for section in &sections {
        if let Section::Volumes(volumes) = section {
            if volumes
                .rows
                .iter()
                .any(|row| row.unknown_reason.as_deref() == Some(query_volumes::NOT_OBSERVED))
            {
                notes.push(
                    "note: capacity unknown: this read was given no capacity observation \
                     (pass what observe_volumes observed to the reader)"
                        .to_owned(),
                );
            }
            for row in volumes.rows.iter().filter(|row| !row.also_entered.is_empty()) {
                notes.push(also_entered_note(labels, row));
            }
        }
    }
    // A file the window judged and `ages` banded is counted once. A selection that
    // filters walks every root or none: with no walk there was no window, and every file
    // the profile banded is its own count; with one, the walk counted the files the window
    // judged and, apart, the members it did not, which `ages` bands as well.
    let walks: Vec<&Walked> = reads.iter().filter_map(|read| read.walked.as_ref()).collect();
    let judged = walks.iter().map(|walked| walked.timed_by_modification).sum::<u64>();
    let profiled = sections.iter().find_map(|section| match section {
        Section::Ages(profile) => Some(profile.timed_by_modification),
        _ => None,
    });
    let timed_by_modification = match profiled {
        None => judged,
        Some(profiled) if walks.is_empty() => profiled,
        Some(_) => {
            judged
                + walks
                    .iter()
                    .map(|walked| walked.unjudged_members_timed_by_modification)
                    .sum::<u64>()
        }
    };
    if timed_by_modification > 0 {
        notes.push(timed_by_modification_note(timed_by_modification));
    }
    notes.extend(timeless_rows_note(query));
    for section in &sections {
        if let Section::Files { ignored_demoted, .. } = section
            && *ignored_demoted > 0
        {
            notes.push(passed_over_note(*ignored_demoted, query.selection.reverse));
        }
    }
    if shows_incomplete_row_below_share(&sections, query) {
        notes.push(INCOMPLETE_ROW_NOTE.to_owned());
    }
    if reads.iter().any(|read| {
        read.index.observes_controls()
            && !read.index.ignored_classification_complete_below(Path::new(""))
    }) {
        notes.push(UNVERIFIED_IGNORED_NOTE.to_owned());
    }
    let report = Report {
        age_reference_ns,
        format: query.format,
        notes,
        tips,
        axes: query.axes,
        status: TreeStatus::merge(
            reads.iter().map(|read| TreeStatus::of_view(read.index, request)).collect(),
        ),
        provenance: ReportProvenance::merge(
            reads
                .iter()
                .map(|read| ReportProvenance::of_view(read.index, content, generated_at))
                .collect(),
        ),
        scope: index.scope(),
        requested_analysis: content,
        requested_views: query.views.clone(),
        omitted_views: query.omitted_views.clone(),
        root: roots.is_none().then(|| index.root_path().to_path_buf()),
        roots: roots.map(|roots| roots.as_slice().to_vec()),
        size: query.selection.filter.size,
        time: query.selection.filter.time,
        sort_metric: match query.selection.sort {
            Some(SortKey::Metric(name)) => Some(name),
            _ => None,
        },
        type_mix: query.selection.type_mix,
        extension_level: query.selection.extension_level,
        include_ignored_from: query.selection.include_ignored_from,
        analysis: merge_analysis(reads.iter().map(|read| {
            read.content(content).map(|projected| ContentReportMetadata {
                profile: projected.identity().analysis,
                provenance: projected.identity().record_provenance(),
            })
        })),
        ignored_entries: query.selection.filter.ignored,
        ignore_rules,
        sections,
        selection,
        row_measures_omitted,
    };
    (report, examined)
}

/// The `.gitignore` coverage of several roots as one: counts add, and refusals keep root
/// order, each marked with its root, within the shared retention bound.
///
/// One request reads every root under one scope, so either all of them observed control
/// state or none did. Were that ever to change, a root that observed nothing would make
/// the whole report unobserved, since no rule read under the others says anything of it.
/// Over one root this is that root's coverage.
fn merge_ignore_rules(parts: Vec<ControlCoverage>) -> ControlCoverage {
    debug_assert!(
        parts.iter().all(|part| matches!(part, ControlCoverage::Observed(_)))
            || parts.iter().all(|part| matches!(part, ControlCoverage::NotObserved)),
        "every root of one request observes control state or none does"
    );
    let mut merged: Option<crate::control::ControlObservation> = None;
    for (root, part) in parts.into_iter().enumerate() {
        let ControlCoverage::Observed(mut observed) = part else {
            return ControlCoverage::NotObserved;
        };
        for refusal in &mut observed.refusals {
            refusal.root = root;
        }
        match &mut merged {
            None => merged = Some(observed),
            Some(total) => {
                total.applied += observed.applied;
                total.rules += observed.rules;
                total.refused += observed.refused;
                let room = crate::MAX_RETAINED_ISSUES.saturating_sub(total.refusals.len());
                total.refusals.extend(observed.refusals.into_iter().take(room));
            }
        }
    }
    merged.map_or(ControlCoverage::NotObserved, ControlCoverage::Observed)
}

/// The analyzer identity of several roots as one: each analyzer once, in first-seen order.
///
/// One request reads every root with one analyzer set and one set of type rules, so their
/// fingerprints agree; a root whose index holds no admissible records adds nothing, and
/// the report has none only when no root does.
fn merge_analysis(
    parts: impl Iterator<Item = Option<ContentReportMetadata>>,
) -> Option<ContentReportMetadata> {
    parts.flatten().reduce(|mut merged, part| {
        debug_assert_eq!(
            merged.provenance.type_rules_fingerprint, part.provenance.type_rules_fingerprint,
            "every root of one request is classified by one set of type rules"
        );
        merged.profile = merged.profile.union(part.profile);
        for analyzer in part.provenance.analyzers {
            if !merged.provenance.analyzers.iter().any(|(id, _)| *id == analyzer.0) {
                merged.provenance.analyzers.push(analyzer);
            }
        }
        merged
    })
}

/// Said of a tree that shows a row [`ShareDecision::KeptIncomplete`] kept.
const INCOMPLETE_ROW_NOTE: &str =
    "note: incomplete subtrees remain visible below the size threshold";

/// Said of a report whose ignored subtotals a refused or unreadable control file withheld.
const UNVERIFIED_IGNORED_NOTE: &str =
    "note: gitignored subtotals are unavailable where governing rules could not be verified";

/// Point at the structured report when the refused-controls note could not name every
/// directory it counted.
fn retained_refusals_tip(query: &Query, ignore_rules: &ControlCoverage) -> Option<String> {
    matches!(ignore_rules, ControlCoverage::Observed(observed) if observed.refusals.len() > REFUSED_DIRECTORIES_NAMED)
        .then(|| format!("tip: show retained ignore-file details: {} json", query.axes.format))
}

/// What the summary tier keeps of one root's walk: the reduced row and everything the
/// report states about the walk that produced it.
pub(crate) struct SummaryPart {
    /// The canonical root.
    pub(crate) root: PathBuf,
    /// The scope the walk observed.
    pub(crate) scope: ScanScope,
    /// The root's totals.
    pub(crate) summary: SummaryRow,
    /// The control table's coverage.
    pub(crate) ignore_rules: ControlCoverage,
    /// Whether the row withholds its ignored share because a governing rule could not be
    /// verified.
    pub(crate) ignored_unverified: bool,
    /// The walk's completeness and failures.
    pub(crate) status: TreeStatus,
    /// When the walk began.
    pub(crate) scan_started: std::time::SystemTime,
    /// Whether the walk read everything in scope.
    pub(crate) complete: bool,
}

/// Whether a tree in `sections` shows a row that the share threshold alone would have
/// omitted: one [`ShareDecision::KeptIncomplete`], the rule [`child_rows`] built the row
/// under. The note that explains the exception is printed exactly when this holds.
///
/// Read from the rows as rendered, after the selection and the depth, breadth, and row
/// bounds have each applied, so the note never describes a row the report does not show.
/// An incomplete root is not enough: a selection gives an unreadable directory that holds
/// no selected entry no row at all, and a bound can hide the row it has. A root's own row
/// is not one either, since the caller named it and no threshold applies to it.
///
/// The usual report costs nothing here. A threshold that admits everything keeps no row
/// by exception, and completeness rises to the root ([`TreeRecency::complete`]), so a
/// directory listed in full has no incomplete row beneath it: a complete tree is decided
/// by its root rows, and a partial one is read only below its incomplete rows.
fn shows_incomplete_row_below_share(sections: &[Section], query: &Query) -> bool {
    let threshold = query.min_share_for();
    if threshold.admits(0, 1) {
        return false;
    }
    let size = |bytes: u64, allocated: u64| match query.selection.filter.size {
        SizeMetric::Apparent => bytes,
        SizeMetric::Allocated => allocated,
    };
    sections.iter().any(|section| {
        let Section::Tree { root, roots, .. } = section else {
            return false;
        };
        // The denominator each row was admitted against ([`expand`]'s `grand`): the root's
        // own total for one root, and the total row for several.
        let (grand, tops): (u64, Vec<&TreeNode>) = match (root, roots) {
            (Some(root), _) => (size(root.bytes, root.allocated), vec![&**root]),
            (None, Some(roots)) => match &roots.total {
                Some(total) => (
                    size(total.bytes, total.allocated),
                    roots.trees.iter().map(|tree| &tree.tree).collect(),
                ),
                None => return false,
            },
            (None, None) => return false,
        };
        // Iterative, as every tree traversal here is: a deep tree must not exhaust the
        // stack. Each directory on it is incomplete, and its rows are the ones tested.
        let mut incomplete: Vec<&TreeNode> =
            tops.into_iter().filter(|top| top.complete == Some(false)).collect();
        while let Some(directory) = incomplete.pop() {
            for row in directory.children.iter().filter(|row| row.complete == Some(false)) {
                let value = size(row.bytes, row.allocated);
                if ShareDecision::of(&threshold, value, grand, row.complete)
                    == ShareDecision::KeptIncomplete
                {
                    return true;
                }
                incomplete.push(row);
            }
        }
        false
    })
}

/// Build a one-section report from an already reduced exact summary.
///
/// Pure for the same reason as [`report`]: scanning and time sampling happened before
/// this boundary.  The execution planner uses this when a one-shot request proves that
/// retaining paths and hierarchy cannot affect its answer. Every field is the one
/// [`report`] derives for that request from an index of the same walk: `ignore_rules` is
/// the control table's coverage, and `ignored_unverified` says the row withholds its
/// ignored share, which [`report`] reads from the index as the root's classification
/// being incomplete. The notes are therefore the same notes, in the same order, less
/// those about content and trees this tier never answers.
///
/// Over several roots, `parts` holds each root's reduction in the roots' order and merges
/// as [`report_roots`] merges indexes: the rows sum, the coverage adds, and the status and
/// provenance take every root's.
pub(crate) fn report_summary(
    parts: Vec<SummaryPart>,
    roots: Option<&Roots>,
    request: &Request,
    generated_at: std::time::SystemTime,
) -> Report {
    let query = &request.query;
    let first = parts.first().expect("a report reads at least one root");
    let (root, scope) = (first.root.clone(), first.scope);
    let ignored_unverified = parts.iter().any(|part| part.ignored_unverified);
    let summary = sum_roots(parts.iter().map(|part| part.summary));
    let provenance = ReportProvenance::merge(
        parts
            .iter()
            .map(|part| ReportProvenance::of_walk(part.scan_started, generated_at, part.complete))
            .collect(),
    );
    let (ignore_rules, status): (Vec<_>, Vec<_>) =
        parts.into_iter().map(|part| (part.ignore_rules, part.status)).unzip();
    let ignore_rules = merge_ignore_rules(ignore_rules);
    let labels = roots.map(Roots::as_slice);
    let (mut notes, mut tips) = display_notes(query, request.basis.content, &ignore_rules, labels);
    tips.extend(retained_refusals_tip(query, &ignore_rules));
    if ignored_unverified {
        notes.push(UNVERIFIED_IGNORED_NOTE.to_owned());
    }
    Report {
        age_reference_ns: crate::query::system_time_to_nanos(request.now),
        format: query.format,
        notes,
        tips,
        axes: query.axes,
        status: TreeStatus::merge(status),
        provenance,
        scope,
        requested_analysis: AnalysisSet::NONE,
        requested_views: query.views.clone(),
        omitted_views: query.omitted_views.clone(),
        root: roots.is_none().then_some(root),
        roots: roots.map(|roots| roots.as_slice().to_vec()),
        size: query.selection.filter.size,
        time: query.selection.filter.time,
        sort_metric: match query.selection.sort {
            Some(SortKey::Metric(name)) => Some(name),
            _ => None,
        },
        type_mix: query.selection.type_mix,
        extension_level: query.selection.extension_level,
        include_ignored_from: query.selection.include_ignored_from,
        // The planner only selects this tier when no analysis was requested, so there is
        // no analyzer provenance to report.
        analysis: None,
        ignored_entries: query.selection.filter.ignored,
        ignore_rules,
        // This tier filters nothing, so what was selected is what was scanned.
        selection: SelectionCoverage {
            selected: EntryTotals::of(&summary),
            scanned: EntryTotals::of(&summary),
        },
        sections: vec![Section::Summary(summary)],
        row_measures_omitted: false,
    }
}

/// Aggregates gathered by one filtered traversal.
struct Walked {
    /// Whether the walked index observed control state, so its rows carry ignored shares.
    observed: bool,
    /// Filtered subtree aggregates, keyed by directory id.
    ///
    /// A row's `ignored` stays `None` until an ignored entry is admitted beneath it;
    /// [`Self::summary_of`] is what reads it as the index's observation says.
    per_directory: BTreeMap<EntryId, DirectoryTally>,
    /// Filtered per-extension tallies.
    by_ext: BTreeMap<String, ExtTally>,
    /// The ignored part of each filtered per-extension tally, for extensions that have one.
    ignored_by_ext: BTreeMap<String, ExtTally>,
    /// Entries the selection admitted.
    rows: Vec<FileRow>,
    /// Regular files in the union of matches and selected subtrees, counted once.
    members: Vec<FileRow>,
    /// Directories in that union or on a path to it, including empty matches.
    visible: BTreeSet<EntryId>,
    visible_files: BTreeSet<EntryId>,
    /// Non-file leaf entries (`Symlink`, `Other`) explicitly admitted when `Filter::kinds`
    /// names them (`U3` strict fix).
    visible_leaves: BTreeSet<EntryId>,
    /// Scope anchor directory this walk started from (so tree reach starts there).
    scope_anchor: Option<EntryId>,
    /// Selected contents whose ignore classification is unavailable, by ancestor directory.
    unknown_ignored: BTreeSet<EntryId>,
    /// Files the window counted whose status change was not observed, so the change-time
    /// clock timed them by modification.
    timed_by_modification: u64,
    /// The [`Self::members`] so timed that the window did not count: what `ages`, which
    /// bands every member, adds to [`Self::timed_by_modification`] for the note.
    unjudged_members_timed_by_modification: u64,
}

impl Walked {
    /// One directory's filtered totals, with an ignored share exactly when observed.
    fn summary_of(&self, id: EntryId) -> SummaryRow {
        let mut row = self.per_directory.get(&id).map_or_default(|tally| tally.summary);
        row.ignored = (self.observed && !self.unknown_ignored.contains(&id))
            .then(|| row.ignored.unwrap_or_default());
        row
    }

    /// The rows `view` shapes from this walk's retained result, known before it shapes
    /// any: a listing reads the matches, not every entry, a grouped view the files it
    /// counted, and extensions one bucket each. Zero for a summary or `volumes`, whose cost
    /// does not depend on what the walk retained, and for a tree, which reads the index's
    /// children ([`Self::tree_reach`]). Each is a collection of distinct entries, or of
    /// buckets of them, so it never exceeds the entries a pass reads.
    fn shaped_rows(&self, view: ViewSpec, query: &Query) -> u64 {
        let rows = match view {
            ViewSpec::Summary | ViewSpec::Volumes => 0,
            _ if query.tree_for(view) => 0,
            // A bucket's ignored share rides on the bucket, so the view reads one row each.
            ViewSpec::Extensions => self.by_ext.len(),
            ViewSpec::Types
            | ViewSpec::Families
            | ViewSpec::Languages
            | ViewSpec::Code
            | ViewSpec::Documents
            | ViewSpec::Ages => self.members.len(),
            ViewSpec::List
            | ViewSpec::Tree
            | ViewSpec::Files
            | ViewSpec::Largest
            | ViewSpec::Recent => self.rows.len(),
        };
        // A type mix counts every file the walk counted into the rows the view keeps.
        let mixed = if query.mixes_types(view) { self.members.len() } else { 0 };
        u64::try_from(rows.saturating_add(mixed)).unwrap_or(u64::MAX)
    }

    /// The most children a tree over this walk can examine in `index`: those of the root
    /// and of every directory the walk kept visible, which are the only directories
    /// [`expand`] reaches. It examines every child of each directory it reaches, visible
    /// or not, so one match in a wide directory costs the directory's width. The share
    /// threshold, the depth, and the breadth can leave some of these directories
    /// unreached, so [`expand`] counts what it examined. Every entry is the child of one
    /// directory, so this never exceeds the entries a pass reads.
    fn tree_reach(&self, index: IndexView<'_>) -> u64 {
        let Some(anchor) = self.scope_anchor else {
            return 0;
        };
        let width = |id: EntryId| index.children_of(id).map_or(0, |children| children.len());
        let root = if self.visible.contains(&anchor) { 0 } else { width(anchor) };
        let visible = self.visible.iter().map(|id| width(*id)).sum::<usize>();
        u64::try_from(root.saturating_add(visible)).unwrap_or(u64::MAX)
    }

    /// The newest time on each clock among the entries one directory's row counts, its own
    /// entry included when the selection admitted it ([`TreeNode::time`]).
    fn activity_of(&self, id: EntryId) -> Option<Times> {
        self.per_directory.get(&id).and_then(|tally| tally.newest_activity)
    }
}

/// Where a tree reads each directory row's newest activity and completeness.
#[derive(Clone, Copy)]
enum TreeRecency<'a> {
    /// An unfiltered tree over an index whose every subtree was listed
    /// ([`query_subtrees::every_subtree_listed`]): each row's activity is read from the
    /// roll-up the index maintains ([`query_subtrees::maintained_activity`]), and every
    /// row is complete.
    Maintained(IndexView<'a>),
    /// An unfiltered tree over an index that may hold an unlisted subtree: one pass over
    /// the index by id ([`query_subtrees::activity`]).
    Unfiltered(&'a query_subtrees::ActivityTable),
    /// A walked tree: activity the walk folded over what the selection counts, and
    /// completeness from the subtree measurements when the index or its scope can leave
    /// a subtree unlisted. Without them every subtree is complete.
    Walked {
        walked: &'a Walked,
        measured: Option<&'a BTreeMap<EntryId, query_subtrees::SubtreeValues>>,
    },
}

impl TreeRecency<'_> {
    /// The newest activity directory `id`'s row counts ([`TreeNode::time`]).
    fn activity(self, id: EntryId) -> Option<Times> {
        match self {
            Self::Maintained(index) => query_subtrees::maintained_activity(index, id),
            Self::Unfiltered(table) => table.get(id).and_then(|value| value.newest),
            Self::Walked { walked, .. } => walked.activity_of(id),
        }
    }

    /// Whether directory `id`'s subtree was listed in full ([`TreeNode::complete`]).
    ///
    /// A directory the measurements do not hold was pruned by the selection and is never
    /// a row; reading it as incomplete keeps it out of any share proof.
    fn complete(self, id: EntryId) -> bool {
        match self {
            Self::Maintained(_) => true,
            Self::Unfiltered(table) => table.get(id).is_some_and(|value| value.complete),
            Self::Walked { measured, .. } => {
                measured.is_none_or(|values| values.get(&id).is_some_and(|value| value.complete))
            }
        }
    }

    /// Whether directory `id`'s own direct child listing was complete (excluding scan-depth
    /// boundaries).
    fn children_complete(self, index: IndexView<'_>, id: EntryId, depth: usize) -> bool {
        match self {
            Self::Maintained(_) => true,
            Self::Unfiltered(table) => table.get(id).is_some_and(|value| value.children_complete),
            Self::Walked { measured, .. } => {
                if let Some(values) = measured {
                    values.get(&id).is_some_and(|value| value.children_complete)
                } else {
                    let listed = index.state().coverage == crate::Coverage::Complete
                        || index.directory_complete_of(id).unwrap_or(false);
                    let at_boundary = index.scope().max_depth.is_some_and(|limit| depth >= limit);
                    listed && !at_boundary
                }
            }
        }
    }

    /// Descendant incomplete directories beneath `id` (excluding `id` itself).
    fn incomplete_dirs(self, index: IndexView<'_>, id: EntryId) -> Option<u64> {
        match self {
            Self::Maintained(_) => Some(0),
            Self::Unfiltered(table) => table.get(id).map(|value| value.incomplete_dirs),
            Self::Walked { measured, .. } => {
                let _ = index;
                measured.and_then(|values| values.get(&id).map(|value| value.incomplete_dirs))
            }
        }
    }
}

/// Measure every row age in `sections` from `reference_ns`, the report's age reference.
///
/// The one rule for list rows and tree nodes alike: a signed difference from the row's
/// newest counted time on the report's clock, and no age at all when the row counts nothing, when the
/// reference cannot be represented, or when the subtree is incomplete. An incomplete
/// subtree's time is a lower bound, and a lower-bound maximum is not an age: the activity
/// that would make the directory younger may sit in the part that was never listed.
fn measure_ages(sections: &mut [Section], reference_ns: Option<i64>, time: TimeBasis) {
    let age = |times: Option<Times>, complete: Option<bool>| match complete {
        Some(false) => None,
        Some(true) | None => Some(i128::from(reference_ns?) - i128::from(times?.get(time))),
    };
    for section in sections {
        match section {
            Section::Files { rows, .. } => {
                for row in rows {
                    row.age_ns = age(Some(row.times), row.complete);
                }
            }
            Section::Tree { root, roots, .. } => {
                // Iterative, as every tree traversal here is: a deep tree must not
                // exhaust the stack.
                let mut stack: Vec<&mut TreeNode> =
                    root.iter_mut().map(|root| &mut **root).collect();
                if let Some(roots) = roots {
                    if let Some(total) = &mut roots.total {
                        total.age_ns = age(total.time, Some(total.complete));
                    }
                    stack.extend(roots.trees.iter_mut().map(|tree| &mut tree.tree));
                }
                while let Some(node) = stack.pop() {
                    node.age_ns = age(node.time, node.complete);
                    stack.extend(node.children.iter_mut());
                }
            }
            // A band's edges are ages, fixed; only their instants follow the reference.
            // Which band holds a file was decided against the request instant, so a watch
            // whose identity pins the reference repaints when a file crosses an edge and
            // not merely because the clock moved.
            Section::Ages(profile) => {
                let instant = |age: Option<i64>| {
                    reference_ns.zip(age).and_then(|(reference, age)| reference.checked_sub(age))
                };
                for band in &mut profile.bands {
                    band.since_ns = instant(band.since_age_ns);
                    band.before_ns = instant(band.before_age_ns);
                }
            }
            _ => {}
        }
    }
}

impl Report {
    /// Measure this report's ages from another reference instant, in epoch nanoseconds.
    ///
    /// Every age is a function of a row's time on the report's clock, its completeness, and the
    /// reference, so this gives exactly the ages the same read at that reference has. A
    /// watch session uses it to compare two repaints with the reference held fixed, so
    /// ages that only grew older do not count as a change.
    #[cfg(feature = "watch")]
    pub(crate) fn measure_ages_from(&mut self, reference_ns: Option<i64>) {
        self.age_reference_ns = reference_ns;
        measure_ages(&mut self.sections, reference_ns, self.time);
    }
}

/// One directory's filtered totals in the walk, beside the newest activity its tree row
/// counts.
///
/// Activity is not a [`SummaryRow`] field because a summary keeps its files-only recency
/// (`newest_file`); it rides in the same map entry so the walk folds it with no lookup of
/// its own.
#[derive(Clone, Copy, Default)]
struct DirectoryTally {
    summary: SummaryRow,
    /// The newest time on each clock among the counted entries beneath the directory, of
    /// any kind, and of the directory itself once its post-order visit adds its own time
    /// when the selection counted it.
    newest_activity: Option<Times>,
}

/// Count descendant directories beneath `(start_id, start_depth)` whose own listing is
/// incomplete or truncated by `max_depth`, matching `query_subtrees::activity` and `walk`.
fn count_incomplete_dirs_below(index: IndexView<'_>, start_id: EntryId, start_depth: usize) -> u64 {
    let coverage_complete = index.state().coverage == crate::Coverage::Complete;
    let max_depth = index.scope().max_depth;
    let mut incomplete = 0_u64;
    let mut stack = vec![(start_id, start_depth)];
    while let Some((dir, depth)) = stack.pop() {
        let Some(children) = index.children_of(dir) else { continue };
        for (_, child) in children {
            if index.kind_of(child) != Some(EntryKind::Dir) {
                continue;
            }
            let child_depth = depth + 1;
            let listed = coverage_complete || index.directory_complete_of(child).unwrap_or(false);
            let at_boundary = max_depth.is_some_and(|limit| child_depth >= limit);
            if !listed || at_boundary {
                incomplete += 1;
            }
            stack.push((child, child_depth));
        }
    }
    incomplete
}

/// One directory's unfiltered totals from the roll-up state the index maintains, with its
/// ignored share, `all` less `unignored`, when the index observed control state.
pub(crate) fn unfiltered_summary(index: IndexView<'_>, id: EntryId, path: &Path) -> SummaryRow {
    let observed = index.observes_controls() && index.ignored_classification_complete_below(path);
    let listed = index.state().coverage == crate::Coverage::Complete
        || index.directory_complete_of(id).unwrap_or(false);
    let at_boundary = index.scope().max_depth.is_some_and(|d| path.components().count() >= d);
    let children_complete = Some(listed && !at_boundary);
    let Some((all, unignored)) = index.partition_scalars_of(id) else {
        return SummaryRow {
            children_complete,
            ignored: observed.then(IgnoredTally::default),
            ..SummaryRow::default()
        };
    };
    let mut row = SummaryRow {
        children_complete,
        ignored: observed.then(|| IgnoredTally::between(all, unignored)),
        ..summary_from_scalars(all)
    };
    if index.scope().max_depth.is_some() {
        row.incomplete_dirs = count_incomplete_dirs_below(index, id, path.components().count());
    } else if index.state().coverage == crate::Coverage::Complete {
        row.incomplete_dirs = 0;
    }
    row
}

/// Visit one regular file's extension bucket at `level` without allocating per file:
/// `Logical` computes on the stack via `InlineExtension::logical` and `Canonical` borrows
/// directly from the active `TypeRegistry`.
fn with_extension_bucket<R>(
    index: IndexView<'_>,
    child: EntryId,
    name: &std::ffi::OsStr,
    level: ExtensionLevel,
    f: impl FnOnce(&str) -> R,
) -> R {
    match level {
        ExtensionLevel::Raw => {
            if let Some(bucket) = index.ext_bucket_of(child) {
                f(bucket)
            } else {
                let owned = crate::classify::ext_bucket(name);
                f(&owned)
            }
        }
        ExtensionLevel::Logical => match crate::classify::InlineExtension::logical(name) {
            Some(ext) => f(ext.as_str()),
            None => f(crate::classify::NO_EXTENSION),
        },
        ExtensionLevel::Canonical => {
            let bucket =
                index.types().canonical_ext_str(name).unwrap_or(crate::classify::NO_EXTENSION);
            f(bucket)
        }
    }
}

/// Derive one child's opt-in `ignored_from` state in O(1) from its parent directory's
/// propagated state during a top-down traversal.
fn child_ignored_from(
    index: IndexView<'_>,
    parent_state: crate::IgnoredFrom,
    children_known: bool,
    child: EntryId,
    child_depth: u32,
) -> crate::IgnoredFrom {
    match parent_state {
        crate::IgnoredFrom::Depth(depth) => crate::IgnoredFrom::Depth(depth),
        crate::IgnoredFrom::Unknown => crate::IgnoredFrom::Unknown,
        crate::IgnoredFrom::NotIgnored => {
            if !children_known {
                crate::IgnoredFrom::Unknown
            } else if index.entry_ignored(child) == Some(true) {
                crate::IgnoredFrom::Depth(child_depth)
            } else {
                crate::IgnoredFrom::NotIgnored
            }
        }
    }
}

/// Walk the retained index once from `scope_anchor`, aggregating only what `compiled`
/// admits.
#[allow(clippy::too_many_arguments)]
fn walk(
    index: IndexView<'_>,
    compiled: &CompiledFilter,
    extension_level: ExtensionLevel,
    collect_extensions: bool,
    include_ignored_from: bool,
    identity: NameIdentity,
    directories: Option<&BTreeMap<EntryId, query_subtrees::SubtreeValues>>,
    scope_anchor: Option<&(EntryId, PathBuf)>,
) -> Walked {
    debug_assert!(!index.is_folded(), "a folded index keeps too few files to be filtered");
    let observed = index.observes_controls();
    let filter = compiled.filter();
    let unfiltered = compiled.is_unfiltered();
    let mut walked = Walked {
        observed,
        per_directory: BTreeMap::new(),
        by_ext: BTreeMap::new(),
        ignored_by_ext: BTreeMap::new(),
        rows: Vec::new(),
        members: Vec::new(),
        visible: BTreeSet::new(),
        visible_files: BTreeSet::new(),
        visible_leaves: BTreeSet::new(),
        scope_anchor: scope_anchor.map(|(id, _)| *id),
        unknown_ignored: BTreeSet::new(),
        timed_by_modification: 0,
        unjudged_members_timed_by_modification: 0,
    };
    let Some((start_id, start_path)) = scope_anchor else {
        return walked;
    };
    let start_id = *start_id;
    if start_id != EntryId::ROOT && compiled.has_excluded_ancestor_or_self_native(start_path) {
        return walked;
    }
    debug_assert!(
        observed || filter.ignored == IgnoredEntries::Include,
        "a selection by ignored state over an unobserving index is refused before the walk"
    );

    let covers_subtree = compiled.directory_metrics() == DirectoryMetricBasis::Subtree;
    let requires_complete_subtree = !filter.window.is_unbounded() || filter.max_size.is_some();
    let unwindowed = (filter.time == TimeBasis::Changed && !filter.window.is_unbounded())
        .then(|| compiled.without_window());
    let start_portable = if identity == NameIdentity::Portable {
        crate::path_identity::portable_path(start_path).into_string()
    } else {
        String::new()
    };
    let start_ignored_from = if !include_ignored_from {
        crate::IgnoredFrom::Unknown
    } else if start_id == EntryId::ROOT {
        if observed { crate::IgnoredFrom::NotIgnored } else { crate::IgnoredFrom::Unknown }
    } else {
        index.ignored_from_of(start_id)
    };
    let start_child_depth = u32::try_from(start_path.components().count()).unwrap_or(u32::MAX);

    let mut covered_start = false;
    let mut start_own_time: Option<Times> = None;
    if start_id != EntryId::ROOT
        && compiled.subtree_include_self()
        && let Some(attrs) = index.attrs_of(start_id)
    {
        let classification = index.ignored_classification(start_path);
        let ignored = classification.unwrap_or(false);
        let classification_admitted =
            classification.is_some() || filter.ignored == IgnoredEntries::Include;
        let mut measured = *attrs;
        let mut times = attrs.times();
        let subtree = covers_subtree
            .then(|| directories.and_then(|values| values.get(&start_id)).copied())
            .flatten();
        if let Some(subtree) = subtree {
            measured.size = subtree.bytes;
            measured.allocated = subtree.allocated;
            times = subtree.times;
        }
        let relative = if identity == NameIdentity::Portable {
            Path::new(&start_portable)
        } else {
            start_path.as_path()
        };
        let (pruned, matches) = query_subtrees::with_spelled_candidate(
            relative,
            EntryKind::Dir,
            measured,
            times,
            ignored,
            |candidate| {
                (
                    query_subtrees::pruned(compiled, &candidate),
                    compiled.admits_with_native_name(
                        &candidate,
                        index.name_of(start_id),
                        index.types(),
                    ),
                )
            },
        );
        if pruned {
            return walked;
        }
        let matches = matches
            && classification_admitted
            && (!requires_complete_subtree || subtree.is_none_or(|subtree| subtree.complete));
        if matches {
            covered_start = covers_subtree;
            start_own_time = Some(attrs.times());
            let ignored_from = include_ignored_from.then_some(start_ignored_from);
            walked.rows.push(FileRow {
                root: 0,
                path: start_path.clone(),
                kind: EntryKind::Dir,
                bytes: measured.size,
                allocated: measured.allocated,
                times,
                status_observed: true,
                files: subtree.map(|subtree| subtree.files),
                dirs: subtree.map(|subtree| subtree.dirs),
                complete: subtree.map(|subtree| subtree.complete),
                age_ns: None,
                ignored: classification,
                ignored_from: CompactIgnoredFrom::encode(ignored_from),
                sort_value: None,
                classification: None,
                measures: None,
            });
            walked.visible.insert(start_id);
            let own = &mut walked.per_directory.entry(start_id).or_default().summary;
            own.dirs += 1;
            if classification == Some(true) {
                own.ignored.get_or_insert_with(IgnoredTally::default).dirs += 1;
            } else if observed && classification.is_none() {
                walked.unknown_ignored.insert(start_id);
            }
        }
    }

    let coverage_complete = index.state().coverage == crate::Coverage::Complete;
    let max_depth = index.scope().max_depth;
    let mut stack = vec![(
        start_id,
        start_path.clone(),
        start_portable,
        false,
        covered_start,
        start_own_time,
        start_ignored_from,
        start_child_depth,
    )];
    let (mut native, mut portable) = (PathBuf::new(), String::new());
    while let Some((
        id,
        path,
        portable_directory,
        expanded,
        covered,
        own_time,
        dir_ignored_from,
        child_depth,
    )) = stack.pop()
    {
        if expanded {
            let mut total = walked.per_directory.remove(&id).unwrap_or_default();
            total.newest_activity = newer_times(total.newest_activity, own_time);
            if let Some(children) = index.children_of(id) {
                for (_, child) in children {
                    if let Some(sub) = walked.per_directory.get(&child) {
                        let sub = *sub;
                        merge_summary(&mut total.summary, &sub.summary);
                        if sub.summary.children_complete == Some(false) {
                            total.summary.incomplete_dirs += 1;
                        }
                        total.newest_activity =
                            newer_times(total.newest_activity, sub.newest_activity);
                        if walked.unknown_ignored.contains(&child) {
                            walked.unknown_ignored.insert(id);
                        }
                    }
                }
            }
            if total.summary.files > 0
                || total.summary.dirs > 0
                || total.summary.symlinks > 0
                || total.summary.others > 0
            {
                walked.visible.insert(id);
            }
            walked.per_directory.insert(id, total);
            continue;
        }

        let listed = coverage_complete || index.directory_complete_of(id).unwrap_or(false);
        let at_boundary = max_depth.is_some_and(|depth| path.components().count() >= depth);
        walked.per_directory.entry(id).or_default().summary.children_complete =
            Some(listed && !at_boundary);
        stack.push((
            id,
            PathBuf::new(),
            String::new(),
            true,
            covered,
            own_time,
            dir_ignored_from,
            child_depth,
        ));
        let Some(children) = index.children_of(id) else {
            continue;
        };
        let children_known = index.children_classification_known(&path);
        if unfiltered && observed && !children_known {
            walked.unknown_ignored.insert(id);
        }

        for (name, child) in children {
            let (Some(kind), Some(attrs)) = (index.kind_of(child), index.attrs_of(child)) else {
                continue;
            };
            native.clone_from(&path);
            native.push(name);
            if identity == NameIdentity::Portable {
                portable.clone_from(&portable_directory);
                if !portable.is_empty() {
                    portable.push('/');
                }
                crate::opened::read::push_component(&mut portable, name);
            }
            let classification = if children_known { index.entry_ignored(child) } else { None };
            let ignored = classification.unwrap_or(false);
            let classification_admitted =
                classification.is_some() || filter.ignored == IgnoredEntries::Include;
            let mut measured = *attrs;
            let mut times = attrs.times();
            let status_observed = kind == EntryKind::Dir || attrs.change_time_ns().is_some();
            let subtree = covers_subtree
                .then(|| directories.and_then(|values| values.get(&child)).copied())
                .flatten();
            if let Some(subtree) = subtree {
                measured.size = subtree.bytes;
                measured.allocated = subtree.allocated;
                times = subtree.times;
            }
            let relative =
                if identity == NameIdentity::Portable { Path::new(&portable) } else { &native };
            let (pruned, matches, timed_by_modification) = query_subtrees::with_spelled_candidate(
                relative,
                kind,
                measured,
                times,
                ignored,
                |candidate| {
                    (
                        query_subtrees::pruned(compiled, &candidate),
                        compiled.admits_with_native_name(&candidate, Some(name), index.types()),
                        kind == EntryKind::File
                            && !status_observed
                            && unwindowed.as_ref().is_some_and(|rest| {
                                rest.admits_with_native_name(&candidate, Some(name), index.types())
                            }),
                    )
                },
            );
            if pruned {
                continue;
            }
            if timed_by_modification && classification_admitted {
                walked.timed_by_modification += 1;
            }
            let matches = matches
                && classification_admitted
                && (!requires_complete_subtree || subtree.is_none_or(|subtree| subtree.complete));
            let counted =
                matches || (covered && classification_admitted && filter.ignored.admits(ignored));
            let next_ignored_from = if include_ignored_from {
                child_ignored_from(index, dir_ignored_from, children_known, child, child_depth)
            } else {
                crate::IgnoredFrom::Unknown
            };
            let row = (matches || (counted && kind == EntryKind::File)).then(|| FileRow {
                root: 0,
                path: native.clone(),
                kind,
                bytes: measured.size,
                allocated: measured.allocated,
                times,
                status_observed,
                files: subtree.map(|subtree| subtree.files),
                dirs: subtree.map(|subtree| subtree.dirs),
                complete: subtree.map(|subtree| subtree.complete),
                age_ns: None,
                ignored: classification,
                ignored_from: CompactIgnoredFrom::encode(
                    include_ignored_from.then_some(next_ignored_from),
                ),
                sort_value: None,
                classification: None,
                measures: None,
            });
            if matches {
                walked.rows.push(row.clone().expect("a listed entry has a row"));
            }
            if counted {
                if classification.is_none() {
                    walked.unknown_ignored.insert(id);
                }
                if kind == EntryKind::File {
                    if filter.time == TimeBasis::Changed
                        && !status_observed
                        && !timed_by_modification
                    {
                        walked.unjudged_members_timed_by_modification += 1;
                    }
                    walked.members.push(row.expect("a counted file has a row"));
                    walked.visible_files.insert(child);
                } else if kind == EntryKind::Dir {
                    walked.visible.insert(child);
                } else if !filter.kinds.is_empty() && filter.kinds.contains(&kind) {
                    walked.visible_leaves.insert(child);
                }

                let tally = walked.per_directory.entry(id).or_default();
                if kind != EntryKind::Dir {
                    tally.newest_activity = newer_times(tally.newest_activity, Some(attrs.times()));
                }
                match kind {
                    EntryKind::File => {
                        let own = &mut tally.summary;
                        own.files += 1;
                        own.bytes += attrs.size;
                        own.allocated += attrs.allocated;
                        own.newest_file = newer_times(own.newest_file, Some(attrs.times()));
                        if ignored {
                            own.ignored.get_or_insert_with(IgnoredTally::default).add(
                                IgnoredTally {
                                    files: 1,
                                    dirs: 0,
                                    bytes: attrs.size,
                                    allocated: attrs.allocated,
                                },
                            );
                        }
                        if collect_extensions {
                            with_extension_bucket(index, child, name, extension_level, |bucket| {
                                if ignored {
                                    add_to_ext_tally(&mut walked.ignored_by_ext, bucket, attrs);
                                }
                                add_to_ext_tally(&mut walked.by_ext, bucket, attrs);
                            });
                        }
                    }
                    EntryKind::Dir => {
                        let own = &mut tally.summary;
                        own.dirs += 1;
                        if ignored {
                            own.ignored.get_or_insert_with(IgnoredTally::default).dirs += 1;
                        }
                    }
                    EntryKind::Symlink => {
                        tally.summary.symlinks += 1;
                    }
                    EntryKind::Other => {
                        tally.summary.others += 1;
                    }
                }
            }

            if kind == EntryKind::Dir {
                let own_time = counted.then_some(attrs.times());
                let portable_child = if identity == NameIdentity::Portable {
                    portable.clone()
                } else {
                    String::new()
                };
                stack.push((
                    child,
                    native.clone(),
                    portable_child,
                    false,
                    covered || (covers_subtree && matches),
                    own_time,
                    next_ignored_from,
                    child_depth.saturating_add(1),
                ));
            }
        }
    }

    walked
}

/// Count one file into its extension's tally, copying the bucket's name only the first
/// time the walk meets it.
fn add_to_ext_tally(tallies: &mut BTreeMap<String, ExtTally>, bucket: &str, attrs: &crate::Attrs) {
    let tally = if let Some(tally) = tallies.get_mut(bucket) {
        tally
    } else {
        tallies.entry(bucket.to_owned()).or_default()
    };
    tally.files += 1;
    tally.bytes += attrs.size;
    tally.allocated += attrs.allocated;
}

/// Fold one subtree's filtered totals into another's.
fn merge_summary(into: &mut SummaryRow, from: &SummaryRow) {
    into.files += from.files;
    into.dirs += from.dirs;
    into.symlinks += from.symlinks;
    into.others += from.others;
    into.incomplete_dirs += from.incomplete_dirs;
    into.bytes += from.bytes;
    into.allocated += from.allocated;
    into.newest_file = newer_times(into.newest_file, from.newest_file);
    if let Some(share) = from.ignored {
        into.ignored.get_or_insert_with(IgnoredTally::default).add(share);
    }
}

/// Views that reconstruct every path into a [`FileRow`] when the selection is unfiltered.
fn needs_unfiltered_entry_rows(view: ViewSpec) -> bool {
    matches!(
        view,
        ViewSpec::Types
            | ViewSpec::Families
            | ViewSpec::Languages
            | ViewSpec::Code
            | ViewSpec::Documents
            | ViewSpec::Files
            | ViewSpec::Largest
            | ViewSpec::Recent
    )
}

/// Content-grouping views that resolve the same current classification and analysis row.
fn needs_metric_resolution(view: ViewSpec) -> bool {
    matches!(view, ViewSpec::Types | ViewSpec::Families | ViewSpec::Languages | ViewSpec::Documents)
}

/// The entry rows a view aggregates: the filtered walk, a shared unfiltered walk, or a
/// fresh [`every_entry`] when this is the only consumer.
fn entry_rows<'a>(
    index: IndexView<'_>,
    walked: Option<&'a Walked>,
    unfiltered_rows: Option<&'a [FileRow]>,
    include_ignored_from: bool,
) -> Cow<'a, [FileRow]> {
    match (walked, unfiltered_rows) {
        (Some(walked), _) => Cow::Borrowed(&walked.rows),
        (None, Some(rows)) => Cow::Borrowed(rows),
        (None, None) => Cow::Owned(every_entry(index, include_ignored_from)),
    }
}

/// Build one view's section over every root, using the pre-computed tier when the
/// selection allows. A tree adds the children it examined to `examined` ([`expand`]).
#[allow(clippy::too_many_arguments)]
fn build_section(
    view: ViewSpec,
    reads: &[RootRead<'_>],
    labels: Option<&[NamedRoot]>,
    query: &Query,
    content: AnalysisSet,
    now_ns: Option<i64>,
    capacity: Option<&crate::query::VolumesObservation>,
    include_row_measures: bool,
    row_measures_omitted: &mut bool,
    examined: &mut u64,
) -> Section {
    if query.tree_for(view) {
        let limits = TreeDisplayLimits {
            depth: query.depth_for(view),
            min_share: query.min_share_for(),
            breadth: query.breadth_for(),
            rows: query.limit_for(view),
        };
        if let Some(labels) = labels {
            let (roots, omissions) = root_trees(
                reads,
                labels,
                query,
                content,
                include_row_measures,
                row_measures_omitted,
                examined,
            );
            return Section::Tree {
                view,
                limits,
                root: None,
                omissions,
                roots: Some(Box::new(roots)),
            };
        }
        let (root, omissions) = tree_section(
            reads,
            query,
            content,
            include_row_measures,
            row_measures_omitted,
            examined,
        );
        return Section::Tree { view, limits, root: root.map(Box::new), omissions, roots: None };
    }
    match view {
        ViewSpec::Code => Section::Code(Box::new(code_overview(reads, query, content))),
        ViewSpec::Summary => Section::Summary(sum_roots(reads.iter().map(RootRead::summary))),
        ViewSpec::Ages => {
            use crate::query::query_ages::{AgeCounter, AgedFile, each_file};
            let observed = reads.iter().all(|read| read.index.observes_controls());
            let mut ages = AgeCounter::new(now_ns, query.selection.filter.time, observed);
            for read in reads {
                match &read.walked {
                    Some(walked) => walked
                        .members
                        .iter()
                        .filter_map(AgedFile::of_row)
                        .for_each(|file| ages.count(file)),
                    None => each_file(read.index, |file| ages.count(file)),
                }
            }
            Section::Ages(Box::new(ages.finish()))
        }
        ViewSpec::Volumes => {
            // What the selection counted on each device: every regular file when it filters
            // nothing, and otherwise exactly the files its walk counted.
            let parts = reads
                .iter()
                .map(|read| {
                    let root_device = capacity
                        .and_then(|seen| seen.root_devices.get(read.root).copied().flatten());
                    let (entries, tallies) =
                        query_volumes::devices(read.index, root_device, |id| {
                            read.walked
                                .as_ref()
                                .is_none_or(|walked| walked.visible_files.contains(&id))
                        });
                    (read.root, read.index.root_path(), entries, tallies)
                })
                .collect();
            Section::Volumes(Box::new(query_volumes::volumes_section(parts, capacity)))
        }
        ViewSpec::Extensions => {
            let (rows, total, share_omitted) = extension_rows(reads, query);
            Section::Extensions {
                level: query.selection.extension_level,
                rows,
                total,
                share_omitted,
            }
        }
        ViewSpec::Types | ViewSpec::Families | ViewSpec::Languages | ViewSpec::Documents => {
            Section::Metrics {
                view,
                summary: Box::new(metric_summary(view, reads, query, content)),
            }
        }
        ViewSpec::List
        | ViewSpec::Tree
        | ViewSpec::Files
        | ViewSpec::Largest
        | ViewSpec::Recent => {
            let (rows, total, ignored_demoted) = file_rows(
                view,
                reads,
                labels,
                query,
                content,
                include_row_measures,
                row_measures_omitted,
            );
            Section::Files { view, rows, total, ignored_demoted }
        }
    }
}

/// The totals of several roots as one row: counts and sizes add and the newest file time
/// is the newest of any, as if one walk had counted them all.
///
/// The ignored share is unknown when any root's is, because a sum with an unknown term is
/// unknown. That is what makes this not [`merge_summary`], where an absent share means a
/// subtree that met no ignored entry yet and contributes nothing. Over one root it is that
/// root's row. The adds cannot overflow: [`read_roots`] has already refused roots whose
/// combined totals no `u64` holds, and every row here is part of those.
fn sum_roots(rows: impl IntoIterator<Item = SummaryRow>) -> SummaryRow {
    let mut rows = rows.into_iter();
    let mut total = rows.next().unwrap_or_default();
    for row in rows {
        total.files += row.files;
        total.dirs += row.dirs;
        total.symlinks += row.symlinks;
        total.others += row.others;
        total.incomplete_dirs += row.incomplete_dirs;
        total.children_complete = match (total.children_complete, row.children_complete) {
            (Some(a), Some(b)) => Some(a && b),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        total.bytes += row.bytes;
        total.allocated += row.allocated;
        total.newest_file = newer_times(total.newest_file, row.newest_file);
        total.ignored = total.ignored.zip(row.ignored).map(|(mut sum, share)| {
            sum.add(share);
            sum
        });
    }
    total
}

/// A summary row taken straight from pre-computed roll-up state, before any ignored share.
fn summary_from_scalars(rollup: RollUpScalars) -> SummaryRow {
    SummaryRow {
        files: rollup.files,
        dirs: rollup.dirs,
        symlinks: rollup.symlinks,
        others: rollup.others,
        incomplete_dirs: rollup.incomplete_dirs,
        children_complete: None,
        bytes: rollup.bytes,
        allocated: rollup.allocated,
        ignored: None,
        newest_file: (rollup.files > 0).then_some(Times {
            modified: rollup.newest_mtime_ns,
            changed: rollup.newest_changed_ns,
        }),
    }
}

/// What each extension tally in `all` holds beyond the same extension in `unignored`.
fn ignored_by_extension(
    all: &BTreeMap<String, ExtTally>,
    unignored: &BTreeMap<String, ExtTally>,
) -> BTreeMap<String, ExtTally> {
    all.iter()
        .filter_map(|(extension, tally)| {
            let kept = unignored.get(extension).copied().unwrap_or_default();
            let ignored = ExtTally {
                files: tally.files.saturating_sub(kept.files),
                bytes: tally.bytes.saturating_sub(kept.bytes),
                allocated: tally.allocated.saturating_sub(kept.allocated),
            };
            (ignored.files > 0).then(|| (extension.clone(), ignored))
        })
        .collect()
}

/// One root's per-extension tallies, before shares, sorting, and bounds.
struct ExtensionTallies {
    /// Every selected file, by extension.
    all: BTreeMap<String, ExtTally>,
    /// The ignored part of each, for extensions that have one.
    ignored: BTreeMap<String, ExtTally>,
    /// Whether the ignored parts are known, so rows carry an ignored share.
    observed: bool,
}

impl ExtensionTallies {
    /// What one root's selection counts, by extension at `level`.
    fn of(read: &RootRead<'_>, level: ExtensionLevel) -> Self {
        let index = read.index;
        debug_assert!(!index.is_folded(), "a folded index keeps no extension tallies (H176)");
        let observed = match &read.walked {
            Some(walked) => {
                let anchor = walked.scope_anchor.unwrap_or(EntryId::ROOT);
                walked.observed && !walked.unknown_ignored.contains(&anchor)
            }
            None => {
                index.observes_controls()
                    && index.ignored_classification_complete_below(Path::new(""))
            }
        };
        let (all, ignored) = match &read.walked {
            None if level == ExtensionLevel::Raw => match index.partition_total() {
                Ok(partitions) => {
                    let ignored =
                        ignored_by_extension(&partitions.all.by_ext, &partitions.unignored.by_ext);
                    (partitions.all.by_ext, ignored)
                }
                Err(_not_observed) => (index.total().by_ext, BTreeMap::new()),
            },
            None => {
                let mut all = BTreeMap::new();
                let mut ignored = BTreeMap::new();
                let mut stack = vec![EntryId::ROOT];
                while let Some(dir) = stack.pop() {
                    let Some(children) = index.children_of(dir) else { continue };
                    for (name, child) in children {
                        let (Some(kind), Some(attrs)) =
                            (index.kind_of(child), index.attrs_of(child))
                        else {
                            continue;
                        };
                        match kind {
                            EntryKind::Dir => stack.push(child),
                            EntryKind::File => {
                                with_extension_bucket(index, child, name, level, |bucket| {
                                    add_to_ext_tally(&mut all, bucket, attrs);
                                    if observed && index.entry_ignored(child) == Some(true) {
                                        add_to_ext_tally(&mut ignored, bucket, attrs);
                                    }
                                });
                            }
                            EntryKind::Symlink | EntryKind::Other => {}
                        }
                    }
                }
                (all, ignored)
            }
            Some(walked) => (walked.by_ext.clone(), walked.ignored_by_ext.clone()),
        };
        Self { all, ignored, observed }
    }

    /// Add another root's tallies: buckets add, and the ignored parts stay known only if
    /// they are known for both.
    fn absorb(&mut self, other: Self) {
        let add = |into: &mut BTreeMap<String, ExtTally>, from: BTreeMap<String, ExtTally>| {
            for (extension, tally) in from {
                let sum = into.entry(extension).or_default();
                sum.files += tally.files;
                sum.bytes += tally.bytes;
                sum.allocated += tally.allocated;
            }
        };
        add(&mut self.all, other.all);
        add(&mut self.ignored, other.ignored);
        self.observed &= other.observed;
    }
}

/// Rows for the types view, over every root.
fn extension_rows(reads: &[RootRead<'_>], query: &Query) -> (Vec<TypeRow>, usize, usize) {
    let level = query.selection.extension_level;
    let mut tallies = reads.iter().map(|read| ExtensionTallies::of(read, level));
    let mut merged = tallies.next().expect("a report reads at least one root");
    for other in tallies {
        merged.absorb(other);
    }
    let ExtensionTallies { all: tallies, ignored, observed } = merged;

    let mut rows: Vec<TypeRow> = tallies
        .into_iter()
        .map(|(extension, tally)| {
            let share = ignored.get(&extension).copied().unwrap_or_default();
            TypeRow {
                files: tally.files,
                bytes: tally.bytes,
                allocated: tally.allocated,
                ignored: observed.then_some(IgnoredTally {
                    files: share.files,
                    dirs: 0,
                    bytes: share.bytes,
                    allocated: share.allocated,
                }),
                extension,
            }
        })
        .collect();

    let before_share = rows.len();
    if let Some(threshold) = &query.selection.min_share {
        let root = sum_roots(reads.iter().map(RootRead::summary));
        let denominator = match query.selection.filter.size {
            SizeMetric::Apparent => root.bytes,
            SizeMetric::Allocated => root.allocated,
        };
        rows.retain(|row| {
            threshold.admits(
                match query.selection.filter.size {
                    SizeMetric::Apparent => row.bytes,
                    SizeMetric::Allocated => row.allocated,
                },
                denominator,
            )
        });
    }

    sort_rows(
        &mut rows,
        query,
        ViewSpec::Extensions,
        SortAccessors {
            size: |row: &TypeRow, metric| match metric {
                SizeMetric::Apparent => row.bytes,
                SizeMetric::Allocated => row.allocated,
            },
            count: |row: &TypeRow| row.files,
            time: |_: &TypeRow| None,
            name: borrowed_name(|row: &TypeRow| std::borrow::Cow::Borrowed(row.extension.as_str())),
            content_metric: |_: &TypeRow, _: &MetricDef| None,
            rank: |_: &TypeRow| 0,
        },
    );
    let total = truncate(&mut rows, query.limit_for(ViewSpec::Extensions));
    (rows, total, before_share - total)
}

/// One grouped section over every root: each root's files accumulate into one set of
/// buckets, which finish once.
///
/// One accumulator over every root's files is exactly the merge of one per root, since a
/// bucket's counts add and its pooled word statistics merge as sufficient statistics
/// ([`LogicalWordStats::add_assign`]); shares and bounds are taken only at the finish.
fn metric_summary(
    view: ViewSpec,
    reads: &[RootRead<'_>],
    query: &Query,
    content: AnalysisSet,
) -> MetricSummary {
    let mut accumulator = MetricAccumulator::new(view);
    for read in reads {
        let held = read.content(content);
        for file in read.members().iter().filter(|row| row.kind == EntryKind::File) {
            let cached = held.and_then(|content| content.file(&file.path));
            let classification = read.index.classify(&file.path);
            accumulator.push(content, file, cached, &classification);
        }
    }
    accumulator.finish(query, content)
}

/// Build several unfiltered metric sections in one file pass over each root.
fn metric_summaries(
    views: &[ViewSpec],
    reads: &[RootRead<'_>],
    query: &Query,
    content: AnalysisSet,
) -> Vec<Option<MetricSummary>> {
    let mut accumulators = views
        .iter()
        .copied()
        .filter(|view| needs_metric_resolution(*view))
        .map(MetricAccumulator::new)
        .collect::<Vec<_>>();
    for read in reads {
        let rows = read
            .unfiltered_rows
            .as_deref()
            .expect("multiple metric views share their unfiltered entry rows");
        let held = read.content(content);
        for file in rows.iter().filter(|row| row.kind == EntryKind::File) {
            let cached = held.and_then(|content| content.file(&file.path));
            let classification = read.index.classify(&file.path);
            for accumulator in &mut accumulators {
                accumulator.push(content, file, cached, &classification);
            }
        }
    }

    let mut finished =
        accumulators.into_iter().map(|accumulator| accumulator.finish(query, content));
    let summaries = views
        .iter()
        .map(|view| needs_metric_resolution(*view).then(|| finished.next().expect("metric view")))
        .collect();
    debug_assert!(finished.next().is_none());
    summaries
}

struct MetricAccumulator {
    view: ViewSpec,
    group: MetricGroup,
    grouped: BTreeMap<String, MetricRow>,
}

impl MetricAccumulator {
    fn new(view: ViewSpec) -> Self {
        debug_assert!(needs_metric_resolution(view));
        let group =
            if view == ViewSpec::Families { MetricGroup::Family } else { MetricGroup::Type };
        Self { view, group, grouped: BTreeMap::new() }
    }

    fn push(
        &mut self,
        content: AnalysisSet,
        file: &FileRow,
        cached: Option<&FileAnalysis>,
        classification: &Classification,
    ) {
        let included = match self.view {
            ViewSpec::Languages => classification.family == ContentFamily::Code,
            ViewSpec::Documents => {
                matches!(classification.family, ContentFamily::Prose | ContentFamily::Markup)
            }
            ViewSpec::Types | ViewSpec::Families => true,
            ViewSpec::List
            | ViewSpec::Tree
            | ViewSpec::Extensions
            | ViewSpec::Code
            | ViewSpec::Files
            | ViewSpec::Largest
            | ViewSpec::Recent
            | ViewSpec::Summary
            | ViewSpec::Ages
            | ViewSpec::Volumes => false,
        };
        if !included {
            return;
        }
        let id = match self.group {
            MetricGroup::Type => classification.file_type.as_str().to_string(),
            MetricGroup::Family => classification.family.as_str().to_string(),
        };
        let row = self.grouped.entry(id.clone()).or_insert_with(|| MetricRow {
            analysis: content,
            id,
            family: classification.family,
            files: 0,
            bytes: 0,
            allocated: 0,
            analyzed_files: 0,
            metrics: ReportMetricValues::for_analysis(content),
            logical_word_stats: LogicalWordStats::default(),
            visible_logical_word_stats: LogicalWordStats::default(),
            document_raw_words: 0,
            document_word_stats: LogicalWordStats::default(),
            document_metric_files: 0,
            coverage: BTreeMap::new(),
            lines_coverage: BTreeMap::new(),
            code_coverage: content.includes_code().then(BTreeMap::new),
            words_coverage: content.includes_words().then(BTreeMap::new),
            detection_sources: BTreeMap::new(),
            detection_confidence: BTreeMap::new(),
            generated_files: 0,
            vendored_files: 0,
            documentation_files: 0,
            share: MetricShare::default(),
        });
        row.files = row.files.saturating_add(1);
        row.bytes = row.bytes.saturating_add(file.bytes);
        row.allocated = row.allocated.saturating_add(file.allocated);
        let detection = cached.map_or(
            (classification.source, classification.confidence, classification.flags),
            |record| (record.detection.source, record.detection.confidence, record.detection.flags),
        );
        *row.detection_sources.entry(detection.0).or_default() += 1;
        *row.detection_confidence.entry(detection.1).or_default() += 1;
        row.generated_files = row.generated_files.saturating_add(u64::from(detection.2.generated));
        row.vendored_files = row.vendored_files.saturating_add(u64::from(detection.2.vendored));
        row.documentation_files =
            row.documentation_files.saturating_add(u64::from(detection.2.documentation));
        if let Some(record) = cached {
            *row.lines_coverage.entry(record.lines.coverage()).or_default() += 1;
            if let (Some(coverage), Some(outcome)) = (&mut row.code_coverage, record.code) {
                *coverage.entry(outcome.coverage()).or_default() += 1;
            }
            if let (Some(coverage), Some(outcome)) = (&mut row.words_coverage, record.words) {
                *coverage.entry(outcome.coverage()).or_default() += 1;
            }
            let selected = match self.view {
                ViewSpec::Languages if content.includes_code() => {
                    record.code.map(|outcome| outcome.coverage())
                }
                ViewSpec::Documents if content.includes_words() => {
                    record.words.map(|outcome| outcome.coverage())
                }
                _ => None,
            }
            .unwrap_or(record.lines.coverage());
            *row.coverage.entry(selected).or_default() += 1;
            if selected == CoverageReason::Analyzed {
                row.analyzed_files = row.analyzed_files.saturating_add(1);
            }
            if let Some(lines) = record.lines.value() {
                add_optional(&mut row.metrics.physical_lines, Some(lines.physical_lines));
                add_optional(&mut row.metrics.blank_lines, Some(lines.blank_lines));
                add_optional(&mut row.metrics.nonblank_lines, Some(lines.nonblank_lines));
                add_optional(&mut row.metrics.raw_words, Some(lines.raw_words));
                row.document_raw_words = row.document_raw_words.saturating_add(lines.raw_words);
            }
            if let Some(code_metrics) = record.code.and_then(crate::content::AnalyzerOutcome::value)
            {
                add_optional(&mut row.metrics.code_lines, Some(code_metrics.code_lines));
                add_optional(&mut row.metrics.comment_lines, Some(code_metrics.comment_lines));
                add_optional(
                    &mut row.metrics.code_blank_lines,
                    Some(code_metrics.code_blank_lines),
                );
            }
            if let Some(words) = record.words.and_then(crate::content::AnalyzerOutcome::value) {
                add_optional(&mut row.metrics.paragraphs, Some(words.paragraphs));
                add_optional(&mut row.metrics.visible_words, Some(words.visible_words));
                row.logical_word_stats.add_assign(words.logical_word_stats);
                row.visible_logical_word_stats.add_assign(words.visible_logical_word_stats);
                row.document_metric_files = row.document_metric_files.saturating_add(1);
                if classification.file_type.as_str() == "markdown" {
                    row.document_raw_words = row
                        .document_raw_words
                        .saturating_sub(record.lines.value().map_or(0, |lines| lines.raw_words));
                    row.document_raw_words =
                        row.document_raw_words.saturating_add(words.visible_words);
                    row.document_word_stats.add_assign(words.visible_logical_word_stats);
                } else {
                    row.document_word_stats.add_assign(words.logical_word_stats);
                }
            }
        }
    }

    fn finish(self, query: &Query, content: AnalysisSet) -> MetricSummary {
        let Self { view, group, mut grouped } = self;

        for row in grouped.values_mut() {
            row.finish_derived_metrics();
        }

        let mut total = MetricRow {
            analysis: content,
            id: "total".to_string(),
            family: ContentFamily::Unknown,
            files: 0,
            bytes: 0,
            allocated: 0,
            analyzed_files: 0,
            metrics: ReportMetricValues::for_analysis(content),
            logical_word_stats: LogicalWordStats::default(),
            visible_logical_word_stats: LogicalWordStats::default(),
            document_raw_words: 0,
            document_word_stats: LogicalWordStats::default(),
            document_metric_files: 0,
            coverage: BTreeMap::new(),
            lines_coverage: BTreeMap::new(),
            code_coverage: content.includes_code().then(BTreeMap::new),
            words_coverage: content.includes_words().then(BTreeMap::new),
            detection_sources: BTreeMap::new(),
            detection_confidence: BTreeMap::new(),
            generated_files: 0,
            vendored_files: 0,
            documentation_files: 0,
            share: MetricShare::default(),
        };
        for row in grouped.values() {
            total.files = total.files.saturating_add(row.files);
            total.bytes = total.bytes.saturating_add(row.bytes);
            total.allocated = total.allocated.saturating_add(row.allocated);
            total.analyzed_files = total.analyzed_files.saturating_add(row.analyzed_files);
            total.metrics.add_assign(&row.metrics);
            total.logical_word_stats.add_assign(row.logical_word_stats);
            total.visible_logical_word_stats.add_assign(row.visible_logical_word_stats);
            total.document_raw_words =
                total.document_raw_words.saturating_add(row.document_raw_words);
            total.document_word_stats.add_assign(row.document_word_stats);
            total.document_metric_files =
                total.document_metric_files.saturating_add(row.document_metric_files);
            for (reason, count) in &row.coverage {
                *total.coverage.entry(*reason).or_default() += count;
            }
            merge_coverage(&mut total.lines_coverage, &row.lines_coverage);
            if let (Some(total), Some(row)) = (&mut total.code_coverage, &row.code_coverage) {
                merge_coverage(total, row);
            }
            if let (Some(total), Some(row)) = (&mut total.words_coverage, &row.words_coverage) {
                merge_coverage(total, row);
            }
            for (source, count) in &row.detection_sources {
                *total.detection_sources.entry(*source).or_default() += count;
            }
            for (confidence, count) in &row.detection_confidence {
                *total.detection_confidence.entry(*confidence).or_default() += count;
            }
            total.generated_files = total.generated_files.saturating_add(row.generated_files);
            total.vendored_files = total.vendored_files.saturating_add(row.vendored_files);
            total.documentation_files =
                total.documentation_files.saturating_add(row.documentation_files);
        }
        total.finish_derived_metrics();
        let byte_share_metric = match query.selection.filter.size {
            SizeMetric::Apparent => ShareMetric::ApparentBytes,
            SizeMetric::Allocated => ShareMetric::AllocatedBytes,
        };
        let share_metric = match view {
            // The requested analyzers, not the stored ones: a share is a fact about what the
            // request asked to measure, and `validate_read` proved the index holds exactly it.
            ViewSpec::Languages if content.includes_code() => ShareMetric::CodeLines,
            ViewSpec::Documents if content.includes_words() => ShareMetric::DocumentWords,
            ViewSpec::Languages | ViewSpec::Documents if content.is_enabled() => {
                ShareMetric::RawWords
            }
            ViewSpec::Languages | ViewSpec::Documents | ViewSpec::Types | ViewSpec::Families => {
                byte_share_metric
            }
            ViewSpec::List
            | ViewSpec::Tree
            | ViewSpec::Extensions
            | ViewSpec::Code
            | ViewSpec::Files
            | ViewSpec::Largest
            | ViewSpec::Recent
            | ViewSpec::Summary
            | ViewSpec::Ages
            | ViewSpec::Volumes => {
                unreachable!("only grouped views reach metric_summary")
            }
        };
        let mut rows = grouped.into_values().collect::<Vec<_>>();
        let denominator = share_denominator(&rows, share_metric);
        total.share = MetricShare { numerator: denominator, denominator };
        for row in &mut rows {
            row.share = MetricShare { numerator: share_value(row, share_metric), denominator };
        }
        sort_rows(
            &mut rows,
            query,
            view,
            SortAccessors {
                size: |row: &MetricRow, metric| match view {
                    ViewSpec::Languages | ViewSpec::Documents => share_value(row, share_metric),
                    _ => match metric {
                        SizeMetric::Apparent => row.bytes,
                        SizeMetric::Allocated => row.allocated,
                    },
                },
                count: |row: &MetricRow| row.files,
                time: |_: &MetricRow| None,
                name: borrowed_name(|row: &MetricRow| std::borrow::Cow::Borrowed(row.id.as_str())),
                content_metric: MetricRow::metric_value,
                rank: |_: &MetricRow| 0,
            },
        );
        let before_share = rows.len();
        if let Some(threshold) = &query.selection.min_share {
            rows.retain(|row| threshold.admits(row.share.numerator, row.share.denominator));
        }
        let share_omitted = before_share - rows.len();
        let total_rows = truncate(&mut rows, query.limit_for(view));
        MetricSummary {
            group,
            total,
            rows,
            total_rows,
            share_omitted,
            share_metric,
            words_per_page: query.words_per_page.max(1),
        }
    }
}

/// The code overview over every root: each root's source files tally into one set of
/// language rows, whose shares and bounds are taken once.
fn code_overview(reads: &[RootRead<'_>], query: &Query, content: AnalysisSet) -> CodeOverview {
    #[derive(Default)]
    struct SortFacts {
        apparent: u64,
        allocated: u64,
        newest_file: Option<Times>,
        metric: MetricAggregate,
    }

    // The roots share one scope, so either every index observed control state or none
    // did; requiring all of them keeps the split honest if that ever changed.
    let split = query.selection.filter.ignored == IgnoredEntries::Include
        && reads.iter().all(|read| read.index.observes_controls());
    let sort_key = query.selection.sort.unwrap_or(SortKey::Metric("code_lines"));
    let sort_metric = match sort_key {
        SortKey::Metric(name) => Some(name),
        _ => None,
    };
    let mut overview = CodeOverview {
        population: query.selection.filter.ignored,
        selected: CodeTally::default(),
        non_ignored: split.then(CodeTally::default),
        ignored: split.then(CodeTally::default),
        unknown: CodeTally::default(),
        unclassified_files: 0,
        analyzed_languages: 0,
        total_languages: 0,
        share_omitted: 0,
        languages: Vec::new(),
        share_metric: ShareMetric::CodeLines,
    };
    let mut grouped = BTreeMap::<String, CodeLanguageRow>::new();
    let mut sort_facts = BTreeMap::<String, SortFacts>::new();
    for read in reads {
        let (index, held, files) = (read.index, read.content(content), read.members());
        for file in files.iter().filter(|row| row.kind == EntryKind::File) {
            let record = held.and_then(|tier| tier.file(&file.path));
            let classification = record.map_or_else(
                || index.classify(&file.path).into(),
                |record| record.detection.clone(),
            );
            if classification.family == ContentFamily::Unknown {
                overview.unclassified_files = overview.unclassified_files.saturating_add(1);
            }
            if classification.family != ContentFamily::Code {
                continue;
            }
            let language = classification.file_type.as_str().to_string();
            let facts = sort_facts.entry(language.clone()).or_default();
            facts.apparent = facts.apparent.saturating_add(file.bytes);
            facts.allocated = facts.allocated.saturating_add(file.allocated);
            facts.newest_file = newer_times(facts.newest_file, Some(file.times));
            if let (Some(name), Some(record)) = (sort_metric, record)
                && let Some(value) =
                    measured_file_metric(record, classification.file_type.as_str(), name)
            {
                facts.metric.add(value);
            }
            let row = grouped.entry(language.clone()).or_insert_with(|| CodeLanguageRow {
                language,
                selected: CodeTally::default(),
                non_ignored: split.then(CodeTally::default),
                ignored: split.then(CodeTally::default),
                unknown: CodeTally::default(),
                share: MetricShare::default(),
            });
            row.selected.add_file(record);
            overview.selected.add_file(record);
            match index.ignored_classification(&file.path) {
                Some(false) if split => {
                    row.non_ignored.as_mut().expect("split initialized").add_file(record);
                    overview.non_ignored.as_mut().expect("split initialized").add_file(record);
                }
                Some(true) if split => {
                    row.ignored.as_mut().expect("split initialized").add_file(record);
                    overview.ignored.as_mut().expect("split initialized").add_file(record);
                }
                None => {
                    row.unknown.add_file(record);
                    overview.unknown.add_file(record);
                }
                Some(_) => {}
            }
        }
    }
    let denominator = overview.selected.metrics.code_lines;
    overview.analyzed_languages =
        grouped.values().filter(|row| row.selected.analyzed_files > 0).count() as u64;
    overview.languages = grouped.into_values().collect();
    for row in &mut overview.languages {
        row.share = MetricShare { numerator: row.selected.metrics.code_lines, denominator };
    }
    let normalized = sort_metric
        .and_then(crate::content::metric_def)
        .is_some_and(|metric| metric.rollup == MetricRollup::Pooled);
    overview.languages.sort_by(|left, right| {
        let left_facts = &sort_facts[&left.language];
        let right_facts = &sort_facts[&right.language];
        let ordering = match sort_key {
            SortKey::Size => {
                let value = |facts: &SortFacts| match query.selection.filter.size {
                    SizeMetric::Apparent => facts.apparent,
                    SizeMetric::Allocated => facts.allocated,
                };
                value(right_facts).cmp(&value(left_facts))
            }
            SortKey::Count => right.selected.source_files.cmp(&left.selected.source_files),
            SortKey::Time => {
                let at = |facts: &SortFacts| {
                    facts.newest_file.map(|times| times.get(query.selection.filter.time))
                };
                at(right_facts).cmp(&at(left_facts))
            }
            SortKey::Name => left.language.cmp(&right.language),
            SortKey::Metric(_) => {
                let left_value = left_facts.metric.value(normalized);
                let right_value = right_facts.metric.value(normalized);
                match (left_value, right_value) {
                    (Some(left), Some(right)) if query.selection.reverse => left.cmp(&right),
                    (Some(left), Some(right)) => right.cmp(&left),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                }
            }
        };
        let ordering = if query.selection.reverse && !matches!(sort_key, SortKey::Metric(_)) {
            ordering.reverse()
        } else {
            ordering
        };
        ordering.then_with(|| left.language.cmp(&right.language))
    });
    let before_share = overview.languages.len();
    if let Some(threshold) = &query.selection.min_share {
        overview.languages.retain(|row| threshold.admits(row.share.numerator, denominator));
    }
    overview.share_omitted = before_share - overview.languages.len();
    overview.total_languages = overview.languages.len();
    if let Some(limit) = query.limit_for(ViewSpec::Code).limit() {
        overview.languages.truncate(limit);
    }
    overview
}

fn merge_coverage(total: &mut BTreeMap<CoverageReason, u64>, row: &BTreeMap<CoverageReason, u64>) {
    for (reason, count) in row {
        *total.entry(*reason).or_default() += count;
    }
}

/// The denominator every row of a grouped section shares: the sum of all its rows'
/// numerators, taken before the share filter and the row bound.
///
/// It is the rows' sum rather than the total row's own value because the two differ for
/// document words. Logical words are derived from pooled statistics
/// ([`LogicalWordStats::logical_words`]), whose regime the pool decides, so a section
/// mixing formats has a total that differs from the sum of its rows, in either direction.
/// Dividing by that total would make the rows' shares sum past 100% beside long-token
/// formats and fall short of it beside very short tokens (fdu-ij5n). For bytes, code
/// lines, and raw words the two are equal, so this rule changes nothing there.
fn share_denominator(rows: &[MetricRow], metric: ShareMetric) -> u64 {
    rows.iter().fold(0_u64, |sum, row| sum.saturating_add(share_value(row, metric)))
}

fn share_value(row: &MetricRow, metric: ShareMetric) -> u64 {
    match metric {
        ShareMetric::ApparentBytes => row.bytes,
        ShareMetric::AllocatedBytes => row.allocated,
        ShareMetric::CodeLines => row.metrics.code_lines.unwrap_or(0),
        ShareMetric::DocumentWords => document_words(row).unwrap_or(0),
        ShareMetric::RawWords => row.metrics.raw_words.unwrap_or(0),
    }
}

/// Derive the selected document volume only after every sufficient statistic is added.
pub fn document_words(row: &MetricRow) -> Option<u64> {
    row.metrics.document_words
}

/// Derived page inputs, absent unless the words unit was requested.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pages {
    /// Query-selected document words.
    pub words: u64,
    /// Words represented by one page.
    pub words_per_page: u64,
}

/// Build page inputs only when document words were measured.
pub fn pages(row: &MetricRow, words_per_page: u64) -> Option<Pages> {
    document_words(row).map(|words| Pages { words, words_per_page: words_per_page.max(1) })
}

/// Rows for a flat view, over every root.
/// A flat view's rows, the candidates before its bound, and the gitignored rows ranked
/// recency passed over ([`ViewSpec::ranks_ignored_last`]).
fn file_rows(
    view: ViewSpec,
    reads: &[RootRead<'_>],
    labels: Option<&[NamedRoot]>,
    query: &Query,
    content: AnalysisSet,
    include_row_measures: bool,
    row_measures_omitted: &mut bool,
) -> (Vec<FileRow>, usize, usize) {
    let ranks = labels.map(label_ranks);
    let ranks = ranks.as_deref();
    let ranked =
        query.limit_for(view).limit().filter(|_| view.ranks_ignored_last(query.selection.sort));
    // Each root's rows are built once. With no selection walk and one row-consuming
    // section they are built on demand, a join and clone of every path, so ranked
    // recency's count of what it passed over reads the rows the page was chosen from
    // rather than building them a second time.
    if let [read] = reads {
        let source = read.entry_rows();
        let (rows, total) = root_file_rows(
            view,
            read,
            &source,
            ranks,
            query,
            content,
            include_row_measures,
            row_measures_omitted,
        );
        return match ranked {
            Some(limit) => {
                let rows = rank_ignored_last(rows, limit, query, view, ranks);
                let demoted = passed_over(&[(read.root, &*source)], &rows, query, view, ranks);
                (rows, total, demoted)
            }
            None => (rows, total, 0),
        };
    }
    // Each root's rows are bounded on their own first. That is exact for a sorted top-k:
    // the comparator orders a root's rows among themselves as it orders them alone, since
    // the root's rank ties within it, so no row the merged bound keeps can have been cut
    // by its own root's. Ranked recency keeps each root's first rows of each class, which
    // hold the union's ranked page.
    // Ranked recency keeps each root's rows until the union's page is known, which is
    // what its count needs; that holds at most what a report with two row-consuming
    // sections holds anyway. Any other view drops each root's rows once bounded.
    let mut rows = Vec::new();
    let mut total = 0;
    let mut sources = Vec::new();
    for read in reads {
        let source = read.entry_rows();
        let (part, count) = root_file_rows(
            view,
            read,
            &source,
            ranks,
            query,
            content,
            include_row_measures,
            row_measures_omitted,
        );
        rows.extend(part);
        total += count;
        if ranked.is_some() {
            sources.push((read.root, source));
        }
    }
    if let Some(limit) = ranked {
        let rows = rank_ignored_last(rows, limit, query, view, ranks);
        let sources: Vec<(usize, &[FileRow])> =
            sources.iter().map(|(root, source)| (*root, &**source)).collect();
        let demoted = passed_over(&sources, &rows, query, view, ranks);
        return (rows, total, demoted);
    }
    sort_file_rows(&mut rows, query, view, ranks);
    truncate(&mut rows, query.limit_for(view));
    (rows, total, 0)
}

/// Ranked recency's page of at most `limit` rows from `rows`.
///
/// Rows are selected unignored first, each class in the view's own order (newest first,
/// or oldest under `--reverse`), and the selected rows keep that order, so an ignored row
/// that fills the bound sits among the others by its time. `rows` must hold, for each
/// class, at least its first `limit` rows in that order, which is what
/// [`root_file_rows`] keeps for this view. A row whose ignored state is unknown is not
/// ranked last: nothing shows it is ignored.
fn rank_ignored_last(
    mut rows: Vec<FileRow>,
    limit: usize,
    query: &Query,
    view: ViewSpec,
    ranks: Option<&[usize]>,
) -> Vec<FileRow> {
    let ignored = |row: &FileRow| row.ignored == Some(true);
    sort_file_rows(&mut rows, query, view, ranks);
    let keep_unignored = rows.iter().filter(|row| !ignored(row)).count().min(limit);
    let keep_ignored = limit - keep_unignored;
    let (mut unignored_kept, mut ignored_kept) = (0, 0);
    rows.retain(|row| {
        let (kept, bound) = if ignored(row) {
            (&mut ignored_kept, keep_ignored)
        } else {
            (&mut unignored_kept, keep_unignored)
        };
        *kept += 1;
        *kept <= bound
    });
    rows
}

/// How many gitignored rows ranked recency passed over to choose `page`: the candidate
/// rows that order ahead of its last row (newer, or older under `reverse`, then by path)
/// but are not on it, because `recent` ranks gitignored rows last. That is not how many a
/// page in time order alone would have shown in their place, which is at most the page's
/// length.
///
/// Every such row is gitignored, since an unignored one ahead of the last row is chosen
/// before it, so the count needs no ignored state. `sources` pairs each root's position
/// with the rows its page was chosen from, so this is one comparator pass over rows
/// already built; an empty page passed over nothing.
fn passed_over(
    sources: &[(usize, &[FileRow])],
    page: &[FileRow],
    query: &Query,
    view: ViewSpec,
    ranks: Option<&[usize]>,
) -> usize {
    let Some(last) = page.last() else {
        return 0;
    };
    let rank_of = |root: usize| ranks.map_or(0, |ranks| ranks[root]);
    let mut ahead = 0;
    for &(root, rows) in sources {
        // A read's rows carry root 0 until chosen, so each is ranked as its read's.
        let rank = |row: &FileRow| {
            if std::ptr::eq(row, last) { rank_of(last.root) } else { rank_of(root) }
        };
        let (order, reversed) = row_order(query, view, file_row_accessors(rank));
        let first = if reversed { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Less };
        ahead += rows
            .iter()
            .filter(|row| !view.files_only() || row.kind == EntryKind::File)
            .filter(|row| order(row, last) == first)
            .count();
    }
    ahead.saturating_sub(page.len() - 1)
}

/// Each root's rank in label order, by position: where its rows fall among the roots' when
/// rows are otherwise equal or ordered by name.
///
/// Text prints a path after its root's label, so ordering by label and then by path is what
/// reads as sorted; ordering by the relative path alone would interleave the roots. Labels
/// that compare equal keep the caller's order. A report over one root has no labels and
/// takes no ranks ([`sort_file_rows`]).
fn label_ranks(labels: &[NamedRoot]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by(|left, right| {
        labels[*left].label.to_string_lossy().cmp(&labels[*right].label.to_string_lossy())
    });
    let mut ranks = vec![0; labels.len()];
    for (rank, root) in order.into_iter().enumerate() {
        ranks[root] = rank;
    }
    ranks
}

/// Order flat rows by the view's key, ranking rows of different roots by label where names
/// decide ([`label_ranks`]).
///
/// One root, with no `ranks`, takes a constant rank: its own instance of the comparator,
/// which is the one-root comparator with no lookup per comparison (review C8 on #192).
fn sort_file_rows(rows: &mut [FileRow], query: &Query, view: ViewSpec, ranks: Option<&[usize]>) {
    match ranks {
        None => sort_file_rows_ranked(rows, query, view, |_: &FileRow| 0),
        Some(ranks) => sort_file_rows_ranked(rows, query, view, |row: &FileRow| ranks[row.root]),
    }
}

fn sort_file_rows_ranked(
    rows: &mut [FileRow],
    query: &Query,
    view: ViewSpec,
    rank: impl Fn(&FileRow) -> usize,
) {
    sort_rows(rows, query, view, file_row_accessors(rank));
}

/// The positions of the first `limit` of `candidates` in `rows` as [`sort_file_rows`] and a
/// truncation order them ([`first_in_order`]).
fn first_file_rows(
    rows: &[FileRow],
    candidates: Vec<usize>,
    limit: usize,
    query: &Query,
    view: ViewSpec,
    ranks: Option<&[usize]>,
) -> Vec<usize> {
    match ranks {
        None => {
            let (order, reversed) = row_order(query, view, file_row_accessors(|_: &FileRow| 0));
            first_in_order(rows, candidates, limit, order, reversed)
        }
        Some(ranks) => {
            let rank = |row: &FileRow| ranks[row.root];
            let (order, reversed) = row_order(query, view, file_row_accessors(rank));
            first_in_order(rows, candidates, limit, order, reversed)
        }
    }
}

/// How [`sort_rows`] reads a flat row, with `rank` placing its root.
#[allow(
    clippy::type_complexity,
    reason = "each accessor is a closure no caller can name; SortAccessors names their roles"
)]
fn file_row_accessors<R: Fn(&FileRow) -> usize>(
    rank: R,
) -> SortAccessors<
    impl Fn(&FileRow, SizeMetric) -> u64,
    impl Fn(&FileRow) -> u64,
    impl Fn(&FileRow) -> Option<Times>,
    impl for<'r> Fn(&'r FileRow) -> std::borrow::Cow<'r, str>,
    impl Fn(&FileRow, &MetricDef) -> Option<u64>,
    R,
> {
    SortAccessors {
        size: |row: &FileRow, metric| match metric {
            SizeMetric::Apparent => row.bytes,
            SizeMetric::Allocated => row.allocated,
        },
        count: |row: &FileRow| row.files.unwrap_or(1),
        time: |row: &FileRow| Some(row.times),
        // The text `to_string_lossy` borrows for a UTF-8 path, which nearly every path is,
        // found by `to_str`'s validator: the lossy decoder steps through a path byte by
        // byte at every compared pair, which was 15% of a JSON listing's instructions on
        // linux-v6.12.
        name: borrowed_name(|row: &FileRow| {
            row.path.to_str().map_or_else(|| row.path.to_string_lossy(), std::borrow::Cow::Borrowed)
        }),
        content_metric: |row: &FileRow, _: &MetricDef| row.sort_value,
        rank,
    }
}

/// One root's rows for a flat view: classified, sorted, and bounded on their own.
#[allow(clippy::too_many_arguments)]
fn root_file_rows(
    view: ViewSpec,
    read: &RootRead<'_>,
    source: &[FileRow],
    ranks: Option<&[usize]>,
    query: &Query,
    content: AnalysisSet,
    include_row_measures: bool,
    row_measures_omitted: &mut bool,
) -> (Vec<FileRow>, usize) {
    let (index, walked) = (read.index, read.walked.as_ref());
    let candidates: Vec<usize> = (0..source.len())
        .filter(|position| !view.files_only() || source[*position].kind == EntryKind::File)
        .collect();
    let total = candidates.len();
    let mut rows = match (query.limit_for(view).limit(), query.selection.sort) {
        // A metric's values are attached to every row before it sorts, so it takes the
        // general route below.
        (_, Some(SortKey::Metric(_))) | (None, _) => {
            let mut rows: Vec<FileRow> =
                candidates.into_iter().map(|position| source[position].clone()).collect();
            // Every row is built with root 0, which is already right for the first root.
            if read.root != 0 {
                for row in &mut rows {
                    row.root = read.root;
                }
            }
            if let Some(SortKey::Metric(name)) = query.selection.sort {
                let sources = walked.map_or(rows.as_slice(), |walked| walked.members.as_slice());
                let values = metric_sort_values(index, content, sources, name);
                for row in &mut rows {
                    row.sort_value = values.get(&row.path).copied();
                }
            }
            sort_file_rows(&mut rows, query, view, ranks);
            truncate(&mut rows, query.limit_for(view));
            rows
        }
        // A bounded view keeps its first rows, so it finds them among the rows the read
        // holds and copies only those, rather than copying and sorting every one: `recent`
        // with a limit of one sorted every file of the tree. Every row of one root carries
        // the same root, so its rank orders nothing among them, and the root is set once
        // the rows are chosen. Ranked recency keeps the first rows of each class, unignored
        // and ignored, for [`rank_ignored_last`] to choose from: both its page and the
        // time-ordered one it compares with are among them.
        (Some(limit), _) => {
            let positions = if view.ranks_ignored_last(query.selection.sort) {
                let (ignored, unignored): (Vec<usize>, Vec<usize>) = candidates
                    .into_iter()
                    .partition(|position| source[*position].ignored == Some(true));
                let mut positions = first_file_rows(source, unignored, limit, query, view, ranks);
                positions.extend(first_file_rows(source, ignored, limit, query, view, ranks));
                positions
            } else {
                first_file_rows(source, candidates, limit, query, view, ranks)
            };
            positions
                .into_iter()
                .map(|position| FileRow { root: read.root, ..source[position].clone() })
                .collect()
        }
    };
    let held = read.content(content);
    for row in &mut rows {
        if row.kind == EntryKind::File {
            row.classification = Some(file_detection(index, held, &row.path));
        }
    }
    // Only a request with content analysis or a type mix measures rows, and then only the
    // rows this view keeps, from the files its selection counts. Callers rendering only
    // human formats that never emit row measures skip this pass, recording the omission so
    // machine renderers refuse to emit incomplete rows.
    let requested_measuring = RowMeasuring::for_request(
        content,
        query.selection.type_mix.filter(|_| query.mixes_types(view)),
    );
    if !include_row_measures && requested_measuring.is_some() {
        *row_measures_omitted = true;
    }
    if let Some(measuring) = requested_measuring.filter(|_| include_row_measures) {
        // A symlink or other entry counts no regular file, so it carries no measure.
        let counts = |kind: EntryKind| matches!(kind, EntryKind::File | EntryKind::Dir);
        let paths =
            rows.iter().filter(|row| counts(row.kind)).map(|row| (row.path.as_path(), row.kind));
        let mut measures = match walked {
            Some(walked) => count_members(index, held, measuring, &walked.members, paths),
            None => count_unfiltered_index(index, held, measuring, paths),
        };
        for row in rows.iter_mut().filter(|row| counts(row.kind)) {
            // A directory's own ignored state does not describe the files beneath
            // it. Use the same selected or unfiltered control coverage as a tree row.
            let directory = row.kind == EntryKind::Dir;
            let known = if directory {
                match walked {
                    Some(walked) => index
                        .lookup(&row.path)
                        .is_some_and(|id| walked.summary_of(id).ignored.is_some()),
                    None => index.ignored_classification_complete_below(&row.path),
                }
            } else {
                row.ignored.is_some()
            };
            row.measures = measures.finish(&row.path, known);
        }
    }
    (rows, total)
}

/// A regular file's type and detection evidence: its content record's when one is held,
/// its type rules' otherwise.
fn file_detection(
    index: IndexView<'_>,
    held: Option<crate::stored_state::ContentProjection<'_>>,
    path: &Path,
) -> ContentDetection {
    held.and_then(|tier| tier.file(path))
        .map_or_else(|| index.classify(path).into(), |record| record.detection.clone())
}

/// Count `members`, the files one root's selection counts, into the displayed rows at
/// `rows` ([`RowTallies`]). `held` holds the admitted records whose detection also
/// classifies file rows, even when only a type mix was requested.
fn count_members<'p>(
    index: IndexView<'_>,
    held: Option<crate::stored_state::ContentProjection<'_>>,
    measuring: RowMeasuring,
    members: &[FileRow],
    rows: impl Iterator<Item = (&'p Path, EntryKind)>,
) -> RowTallies {
    let mut measures = RowTallies::new(measuring, rows);
    if measures.is_empty() {
        return measures;
    }
    for file in members.iter().filter(|row| row.kind == EntryKind::File) {
        measures.add_file(
            &file.path,
            file.bytes,
            file.allocated,
            file.ignored,
            || held.and_then(|tier| tier.file(&file.path)),
            || index.classify(&file.path),
        );
    }
    measures
}

/// Count every regular file of an unfiltered index directly into the displayed rows at
/// `rows` via an `EntryId`-keyed DFS, skipping `every_entry`, per-file `PathBuf`
/// materialization, and per-ancestor hash-table lookups (`H220`).
fn count_unfiltered_index<'p>(
    index: IndexView<'_>,
    held: Option<crate::stored_state::ContentProjection<'_>>,
    measuring: RowMeasuring,
    rows: impl Iterator<Item = (&'p Path, EntryKind)>,
) -> RowTallies {
    enum Step {
        Enter(EntryId),
        Leave { pop_slot: bool, pop_path: bool },
    }

    debug_assert!(!index.is_folded(), "a folded index keeps too few files to measure");
    let displayed: Vec<(&'p Path, EntryKind)> = rows.collect();
    let mut measures = RowTallies::new(measuring, displayed.iter().copied());
    if measures.is_empty() {
        return measures;
    }

    let mut slot_by_id: std::collections::HashMap<EntryId, usize> =
        std::collections::HashMap::with_capacity(displayed.len());
    let mut needed_dirs: std::collections::HashSet<EntryId> = std::collections::HashSet::new();
    let mut has_file_slots = false;
    for (path, kind) in displayed {
        let Some(slot) = measures.slot_of(path) else { continue };
        let Some(id) = index.lookup(path) else { continue };
        if kind == EntryKind::File {
            has_file_slots = true;
        }
        slot_by_id.insert(id, slot);
        let mut cursor = if kind == EntryKind::Dir { Some(id) } else { index.parent_of(id) };
        while let Some(dir) = cursor {
            if !needed_dirs.insert(dir) {
                break;
            }
            cursor = index.parent_of(dir);
        }
    }
    if slot_by_id.is_empty() {
        return measures;
    }

    let observes_controls = index.observes_controls();
    let all_controls_known = index.all_controls_known();
    let needs_rel_path = held.is_some() || (observes_controls && !all_controls_known);

    let mut stack = Vec::with_capacity(64);
    stack.push(Step::Enter(EntryId::ROOT));
    let mut active_slots: Vec<usize> = Vec::with_capacity(16);
    let mut rel_path = PathBuf::new();

    while let Some(step) = stack.pop() {
        match step {
            Step::Leave { pop_slot, pop_path } => {
                if pop_slot {
                    active_slots.pop();
                }
                if pop_path {
                    rel_path.pop();
                }
            }
            Step::Enter(dir_id) => {
                let pushed_path = if needs_rel_path && dir_id != EntryId::ROOT {
                    if let Some(name) = index.name_of(dir_id) {
                        rel_path.push(name);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                let pushed_slot = if let Some(&slot) = slot_by_id.get(&dir_id) {
                    active_slots.push(slot);
                    true
                } else {
                    false
                };
                stack.push(Step::Leave { pop_slot: pushed_slot, pop_path: pushed_path });

                let Some(children) = index.children_of(dir_id) else { continue };
                let children_known = if !observes_controls {
                    false
                } else if all_controls_known {
                    true
                } else {
                    index.children_classification_known(&rel_path)
                };
                let has_active = !active_slots.is_empty();
                for (name, child_id) in children {
                    let Some((kind, bytes, allocated, entry_ignored)) =
                        index.entry_measure_fields(child_id)
                    else {
                        continue;
                    };
                    match kind {
                        EntryKind::File => {
                            let file_slot = if has_file_slots {
                                slot_by_id.get(&child_id).copied()
                            } else {
                                None
                            };
                            if !has_active && file_slot.is_none() {
                                continue;
                            }
                            let ignored = children_known.then_some(entry_ignored);
                            if let Some(tier) = held {
                                rel_path.push(name);
                                measures.add_file_to_slots(
                                    &active_slots,
                                    file_slot,
                                    bytes,
                                    allocated,
                                    ignored,
                                    || tier.file(&rel_path),
                                    || index.classify_name_type_and_family(name),
                                );
                                rel_path.pop();
                            } else {
                                measures.add_file_to_slots(
                                    &active_slots,
                                    file_slot,
                                    bytes,
                                    allocated,
                                    ignored,
                                    || None,
                                    || index.classify_name_type_and_family(name),
                                );
                            }
                        }
                        EntryKind::Dir => {
                            if has_active || needed_dirs.contains(&child_id) {
                                stack.push(Step::Enter(child_id));
                            }
                        }
                        EntryKind::Symlink | EntryKind::Other => {}
                    }
                }
            }
        }
    }

    measures
}

#[derive(Clone, Copy)]
pub(super) enum MetricMeasure {
    Additive(u64),
    Normalized(LogicalWordStats),
}

#[derive(Default)]
struct MetricAggregate {
    additive: u64,
    normalized: LogicalWordStats,
    measured: bool,
}

impl MetricAggregate {
    fn add(&mut self, measure: MetricMeasure) {
        self.measured = true;
        match measure {
            MetricMeasure::Additive(value) => {
                self.additive = self.additive.saturating_add(value);
            }
            MetricMeasure::Normalized(stats) => self.normalized.add_assign(stats),
        }
    }

    fn value(&self, normalized: bool) -> Option<u64> {
        self.measured.then(
            || {
                if normalized { self.normalized.logical_words() } else { self.additive }
            },
        )
    }
}

pub(super) fn measured_file_metric(
    record: &crate::content::FileAnalysis,
    file_type: &str,
    metric_name: &str,
) -> Option<MetricMeasure> {
    let direct = |value| Some(MetricMeasure::Additive(value));
    match metric_name {
        "physical_lines" => direct(record.lines.value()?.physical_lines),
        "blank_lines" => direct(record.lines.value()?.blank_lines),
        "nonblank_lines" => direct(record.lines.value()?.nonblank_lines),
        "raw_words" => direct(record.lines.value()?.raw_words),
        "code_lines" => direct(record.code?.value()?.code_lines),
        "comment_lines" => direct(record.code?.value()?.comment_lines),
        "code_blank_lines" => direct(record.code?.value()?.code_blank_lines),
        "paragraphs" => direct(record.words?.value()?.paragraphs),
        "visible_words" => direct(record.words?.value()?.visible_words),
        "logical_words" => {
            Some(MetricMeasure::Normalized(record.words?.value()?.logical_word_stats))
        }
        "visible_logical_words" => {
            Some(MetricMeasure::Normalized(record.words?.value()?.visible_logical_word_stats))
        }
        "document_words" => {
            let words = record.words?.value()?;
            Some(MetricMeasure::Normalized(if file_type == "markdown" {
                words.visible_logical_word_stats
            } else {
                words.logical_word_stats
            }))
        }
        _ => None,
    }
}

fn metric_sort_values(
    index: IndexView<'_>,
    content: AnalysisSet,
    sources: &[FileRow],
    metric_name: &str,
) -> BTreeMap<PathBuf, u64> {
    let held = index.content().and_then(|tier| tier.admit(&index.content_identity(content)));
    let mut aggregate = BTreeMap::<PathBuf, MetricAggregate>::new();
    let needs_file_type = metric_name == "document_words";
    for file in sources.iter().filter(|row| row.kind == EntryKind::File) {
        let Some(record) = held.and_then(|tier| tier.file(&file.path)) else { continue };
        let classification = (needs_file_type
            && record.words.and_then(crate::content::AnalyzerOutcome::value).is_some())
        .then(|| index.classify(&file.path));
        let Some(measure) = measured_file_metric(
            record,
            classification.as_ref().map_or("", |found| found.file_type.as_str()),
            metric_name,
        ) else {
            continue;
        };
        let mut path = Some(file.path.as_path());
        while let Some(current) = path {
            if current.as_os_str().is_empty() {
                break;
            }
            aggregate.entry(current.to_path_buf()).or_default().add(measure);
            path = current.parent();
        }
    }
    let normalized = crate::content::metric_def(metric_name)
        .is_some_and(|metric| metric.rollup == MetricRollup::Pooled);
    aggregate
        .into_iter()
        .filter_map(|(path, values)| values.value(normalized).map(|value| (path, value)))
        .collect()
}

/// Every entry in the index, for an unfiltered files view.
fn every_entry(index: IndexView<'_>, include_ignored_from: bool) -> Vec<FileRow> {
    debug_assert!(!index.is_folded(), "a folded index keeps too few files to list");
    let root_ignored_from = if include_ignored_from && index.observes_controls() {
        crate::IgnoredFrom::NotIgnored
    } else {
        crate::IgnoredFrom::Unknown
    };
    let mut rows = Vec::new();
    let mut stack: Vec<(EntryId, PathBuf, crate::IgnoredFrom, u32)> =
        vec![(EntryId::ROOT, PathBuf::new(), root_ignored_from, 0)];
    while let Some((id, path, dir_ignored_from, child_depth)) = stack.pop() {
        let Some(children) = index.children_of(id) else {
            continue;
        };
        // Known for every child of this directory or for none ([`walk`] says why).
        let children_known = index.children_classification_known(&path);
        for (name, child) in children {
            let (Some(kind), Some(attrs)) = (index.kind_of(child), index.attrs_of(child)) else {
                continue;
            };
            let next_ignored_from = if include_ignored_from {
                child_ignored_from(index, dir_ignored_from, children_known, child, child_depth)
            } else {
                crate::IgnoredFrom::Unknown
            };
            let child_path = path.join(name);
            let row_path = if kind == EntryKind::Dir {
                let cloned = child_path.clone();
                stack.push((child, child_path, next_ignored_from, child_depth.saturating_add(1)));
                cloned
            } else {
                child_path
            };
            rows.push(FileRow {
                root: 0,
                path: row_path,
                kind,
                bytes: attrs.size,
                allocated: attrs.allocated,
                times: attrs.times(),
                status_observed: kind == EntryKind::Dir || attrs.change_time_ns().is_some(),
                files: None,
                dirs: None,
                complete: None,
                age_ns: None,
                ignored: if children_known { index.entry_ignored(child) } else { None },
                ignored_from: CompactIgnoredFrom::encode(
                    include_ignored_from.then_some(next_ignored_from),
                ),
                sort_value: None,
                classification: None,
                measures: None,
            });
        }
    }
    rows
}

/// The tree section's rows: the root, expanded to the requested depth and bounded, beside
/// what the section's top boundary omitted.
fn tree_section(
    reads: &[RootRead<'_>],
    query: &Query,
    content: AnalysisSet,
    include_row_measures: bool,
    row_measures_omitted: &mut bool,
    examined: &mut u64,
) -> (Option<TreeNode>, Vec<TreeOmission>) {
    debug_assert_eq!(reads.len(), 1, "several roots' trees assemble once the section has a total");
    let read = &reads[0];
    let Some((start_id, start_path)) = &read.scope_anchor else {
        return (None, Vec::new());
    };
    let recency = read.recency().expect("a tree view reads recency from its pass or its walk");
    let root_name = start_path
        .file_name()
        .map_or_else(|| ".".to_string(), |n| n.to_string_lossy().into_owned());
    let mut root = tree_root(read, recency, *start_id, start_path, root_name);
    let mut top = Vec::new();
    let limit = query.limit_for(ViewSpec::Tree);
    if limit == Bound::Limit(0) {
        let kept = cap_tree_forest(vec![(root, read.listed_in_full())], 0, &mut top);
        debug_assert!(kept.is_empty(), "a zero row cap keeps no root");
        return (None, top);
    }
    let grand = match query.selection.filter.size {
        SizeMetric::Apparent => root.bytes,
        SizeMetric::Allocated => root.allocated,
    };
    let requested_measuring = RowMeasuring::for_request(content, query.selection.type_mix);
    if !include_row_measures && requested_measuring.is_some() {
        *row_measures_omitted = true;
    }
    let measuring = requested_measuring.filter(|_| include_row_measures);
    let members = tree_members(read, query, measuring);
    let metric_values = tree_metric_values(read.index, query, content, members.as_deref());
    let walked = read.walked.as_ref();
    let children =
        expand(read.index, query, walked, &metric_values, recency, grand, *start_id, &mut root);
    *examined = examined.saturating_add(children);
    if let Some(cap) = limit.limit() {
        root = cap_tree_forest(vec![(root, read.listed_in_full())], cap, &mut top)
            .pop()
            .expect("a positive row cap keeps the root");
    }
    finish_tree_rows(read, content, measuring, members.as_deref(), &mut root);
    (Some(root), top)
}

/// The tree section of a report over several roots: a total row and one tree per root,
/// beside the root rows the row limit cut.
///
/// Each root's tree is the one its root alone would have, built by the same expansion with
/// the combined total as its share denominator, so a row's share is of the whole report
/// and `--depth` counts below each root. Every root is a row, whatever its share and with
/// no breadth bound, because the caller named it; the roots are ordered by the tree sorter
/// with their labels as names, so a metric sort, which measures no root, puts them in label
/// order. The row limit applies once, over the assembled pre-order with the total as the
/// first row, so `--limit 1` shows only the total and `--limit 0` nothing.
fn root_trees(
    reads: &[RootRead<'_>],
    labels: &[NamedRoot],
    query: &Query,
    content: AnalysisSet,
    include_row_measures: bool,
    row_measures_omitted: &mut bool,
    examined: &mut u64,
) -> (RootTrees, Vec<TreeOmission>) {
    let summary = sum_roots(reads.iter().map(RootRead::summary));
    let grand = match query.selection.filter.size {
        SizeMetric::Apparent => summary.bytes,
        SizeMetric::Allocated => summary.allocated,
    };
    let limit = query.limit_for(ViewSpec::Tree);
    let requested_measuring = RowMeasuring::for_request(content, query.selection.type_mix);
    let measuring = requested_measuring.filter(|_| include_row_measures);
    let mut rows: Vec<(TreeNode, usize, EntryId)> = reads
        .iter()
        .filter_map(|read| {
            let (start_id, start_path) = read.scope_anchor.as_ref()?;
            let recency =
                read.recency().expect("a tree view reads recency from its pass or its walk");
            let label = labels[read.root].label.to_string_lossy().into_owned();
            Some((tree_root(read, recency, *start_id, start_path, label), read.root, *start_id))
        })
        .collect();
    sort_rows_by(
        &mut rows,
        query,
        ViewSpec::Tree,
        SortAccessors {
            size: |(row, _, _): &(TreeNode, usize, EntryId), metric| match metric {
                SizeMetric::Apparent => row.bytes,
                SizeMetric::Allocated => row.allocated,
            },
            count: |(row, _, _): &(TreeNode, usize, EntryId)| row.files,
            time: |(row, _, _): &(TreeNode, usize, EntryId)| row.time,
            name: borrowed_name(|(row, _, _): &(TreeNode, usize, EntryId)| {
                std::borrow::Cow::Borrowed(row.name.as_str())
            }),
            content_metric: |_: &(TreeNode, usize, EntryId), _: &MetricDef| None,
            rank: |_: &(TreeNode, usize, EntryId)| 0,
        },
    );
    let total = TreeTotal {
        bytes: summary.bytes,
        allocated: summary.allocated,
        files: summary.files,
        dirs: summary.dirs,
        symlinks: summary.symlinks,
        others: summary.others,
        incomplete_dirs: summary.incomplete_dirs,
        ignored: summary.ignored,
        newest_file: summary.newest_file,
        time: rows.iter().fold(None, |newest, (row, _, _)| newer_times(newest, row.time)),
        complete: rows.iter().all(|(row, _, _)| row.complete == Some(true)),
        children_complete: rows.iter().all(|(row, _, _)| row.children_complete == Some(true)),
        age_ns: None,
    };
    // The total takes one row. Each root spends the rest of the budget in
    // pre-order, and roots cut by the budget need only their summary.
    let mut remaining = limit.limit().map(|cap| cap.saturating_sub(1));
    let total = (limit != Bound::Limit(0)).then_some(total);
    let mut top = Vec::new();
    let mut trees = Vec::new();
    for (mut node, root, start_id) in rows {
        let read = &reads[root];
        let members = if remaining == Some(0) {
            None
        } else {
            let members = tree_members(read, query, measuring);
            let metric_values = tree_metric_values(read.index, query, content, members.as_deref());
            let recency =
                read.recency().expect("a tree view reads recency from its pass or its walk");
            let children = expand(
                read.index,
                query,
                read.walked.as_ref(),
                &metric_values,
                recency,
                grand,
                start_id,
                &mut node,
            );
            *examined = examined.saturating_add(children);
            members
        };
        if let Some(remaining) = &mut remaining {
            let Some(kept) = cap_tree_forest_with_budget(
                vec![(node, read.listed_in_full())],
                remaining,
                &mut top,
            )
            .pop() else {
                continue;
            };
            node = kept;
        }
        finish_tree_rows(read, content, measuring, members.as_deref(), &mut node);
        trees.push(RootTree { root, tree: node });
    }
    if !trees.is_empty() && !include_row_measures && requested_measuring.is_some() {
        *row_measures_omitted = true;
    }
    (RootTrees { total, trees }, top)
}

/// One root's tree row, before its children: the root's totals under the selection, its
/// newest activity, and whether it was listed in full.
fn tree_root(
    read: &RootRead<'_>,
    recency: TreeRecency<'_>,
    start_id: EntryId,
    start_path: &Path,
    name: String,
) -> TreeNode {
    let summary = read.summary();
    let incomplete_dirs =
        recency.incomplete_dirs(read.index, start_id).unwrap_or(summary.incomplete_dirs);
    let children_complete =
        Some(recency.children_complete(read.index, start_id, start_path.components().count()));
    TreeNode {
        path: start_path.to_path_buf(),
        name,
        kind: EntryKind::Dir,
        entry_ignored: read.index.ignored_classification_of(start_path, start_id),
        ignored_from: read.include_ignored_from.then(|| read.index.ignored_from_of(start_id)),
        bytes: summary.bytes,
        allocated: summary.allocated,
        files: summary.files,
        dirs: summary.dirs,
        symlinks: summary.symlinks,
        others: summary.others,
        incomplete_dirs,
        ignored: summary.ignored,
        newest_file: summary.newest_file,
        time: recency.activity(start_id),
        complete: Some(recency.complete(start_id)),
        children_complete,
        age_ns: None,
        classification: None,
        measures: None,
        children: Vec::new(),
        omissions: Vec::new(),
        truncated: false,
    }
}

/// The files one root's tree rows count, read once when a metric sort or a filtered
/// measure needs them: the walk's members, or every entry of an unfiltered root when
/// metric-sorted. Unfiltered measures without a metric sort traverse the index directly
/// by `EntryId` ([`count_unfiltered_index`]) instead of materializing `every_entry`.
fn tree_members<'r>(
    read: &'r RootRead<'_>,
    query: &Query,
    measuring: Option<RowMeasuring>,
) -> Option<Cow<'r, [FileRow]>> {
    let sorted = matches!(query.selection.sort, Some(SortKey::Metric(_)));
    (sorted || (measuring.is_some() && read.walked.is_some())).then(|| read.members())
}

/// The values a metric sort ranks one root's tree rows by, keyed by root-relative path.
fn tree_metric_values(
    index: IndexView<'_>,
    query: &Query,
    content: AnalysisSet,
    members: Option<&[FileRow]>,
) -> BTreeMap<PathBuf, u64> {
    match (query.selection.sort, members) {
        (Some(SortKey::Metric(name)), Some(members)) => {
            metric_sort_values(index, content, members, name)
        }
        _ => BTreeMap::new(),
    }
}

/// Finish one root's tree rows: each file row's classification, as a list row carries it,
/// and the measures the request asked for, counted from `members` into these rows alone.
fn finish_tree_rows(
    read: &RootRead<'_>,
    content: AnalysisSet,
    measuring: Option<RowMeasuring>,
    members: Option<&[FileRow]>,
    root: &mut TreeNode,
) {
    let held = read.content(content);
    let mut measures = measuring.map(|measuring| {
        let mut paths = Vec::new();
        let mut pending = vec![&*root];
        while let Some(node) = pending.pop() {
            if matches!(node.kind, EntryKind::File | EntryKind::Dir) {
                paths.push((node.path.as_path(), node.kind));
            }
            pending.extend(node.children.iter());
        }
        match members {
            Some(members) => count_members(read.index, held, measuring, members, paths.into_iter()),
            None => count_unfiltered_index(read.index, held, measuring, paths.into_iter()),
        }
    });
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.kind == EntryKind::File {
            node.classification = Some(file_detection(read.index, held, &node.path));
        }
        if let Some(measures) = &mut measures
            && matches!(node.kind, EntryKind::File | EntryKind::Dir)
        {
            // A row's unignored part is unknown exactly where its ignored tally is.
            let known = node.ignored.is_some();
            node.measures = measures.finish(&node.path, known);
        }
        pending.extend(node.children.iter_mut());
    }
}

impl RootRead<'_> {
    /// Whether this root's index listed its whole scope, so an omitted row's sizes are
    /// exact rather than lower bounds.
    fn listed_in_full(&self) -> bool {
        self.index.state().coverage == crate::Coverage::Complete
    }
}

/// The files a folded index counted in one directory without keeping them, as the rows
/// of one file each that a share threshold omits there: every such file is below it.
#[derive(Clone, Copy)]
struct FoldedRows {
    entries: usize,
    files: u64,
    bytes: u64,
    allocated: u64,
    /// Their ignored part, `None` exactly where a kept file's row in the same directory
    /// would carry no classification ([`Index::children_classification_known`]).
    ignored: Option<IgnoredSize>,
}

impl FoldedRows {
    /// No rows at all.
    const NONE: Self = Self {
        entries: 0,
        files: 0,
        bytes: 0,
        allocated: 0,
        ignored: Some(IgnoredSize { bytes: 0, allocated: 0 }),
    };

    /// The folded rows of directory `id` at `path`, if its index folded any there.
    fn of(index: IndexView<'_>, id: EntryId, path: &Path) -> Option<Self> {
        let folded = index.folded_children(id)?;
        Some(Self {
            entries: usize::try_from(folded.files).unwrap_or(usize::MAX),
            files: folded.files,
            bytes: folded.bytes,
            allocated: folded.allocated,
            ignored: index.children_classification_known(path).then_some(folded.ignored),
        })
    }
}

/// What an omitted row contributes to its omission: the scalars of a [`TreeNode`],
/// without the path and name a node also carries. A row the share threshold omits is
/// counted here without ever becoming a node (H186).
#[derive(Clone, Copy)]
struct RowFacts {
    files: u64,
    bytes: u64,
    allocated: u64,
    ignored: Option<IgnoredTally>,
}

impl From<&TreeNode> for RowFacts {
    fn from(node: &TreeNode) -> Self {
        let (bytes, allocated) = if matches!(node.kind, EntryKind::Symlink | EntryKind::Other) {
            (0, 0)
        } else {
            (node.bytes, node.allocated)
        };
        Self { files: node.files, bytes, allocated, ignored: node.ignored }
    }
}

fn facts_of(rows: &[(TreeNode, EntryId)]) -> Vec<RowFacts> {
    rows.iter().map(|(row, _)| RowFacts::from(row)).collect()
}

fn record_omission(
    node: &mut TreeNode,
    reason: TreeOmissionReason,
    rows: &[RowFacts],
    folded: Option<FoldedRows>,
    complete: bool,
) {
    if rows.is_empty() && folded.is_none() {
        return;
    }
    // Folded rows are summed first. Every term is unsigned, so a checked sum overflows
    // exactly when the sum of all of them does, in whatever order they are added.
    let seed = folded.unwrap_or(FoldedRows::NONE);
    let bytes = complete
        .then(|| rows.iter().try_fold(seed.bytes, |sum, row| sum.checked_add(row.bytes)))
        .flatten();
    let allocated = complete
        .then(|| rows.iter().try_fold(seed.allocated, |sum, row| sum.checked_add(row.allocated)))
        .flatten();
    let files = complete
        .then(|| rows.iter().try_fold(seed.files, |sum, row| sum.checked_add(row.files)))
        .flatten();
    let ignored = complete
        .then(|| {
            rows.iter().try_fold(seed.ignored?, |sum, row| {
                sum.checked_add(IgnoredSize::from_tally(row.ignored?))
            })
        })
        .flatten();
    node.omissions.push(TreeOmission {
        reason,
        entries: rows.len().saturating_add(seed.entries),
        files,
        bytes,
        allocated,
        ignored,
    });
    node.truncated = true;
}

/// Keep the first `cap` rows of a forest in pre-order and omit the rest, each tree's rows
/// with that tree's completeness.
///
/// A cut row is recorded as a row omission on its parent, merged with any row omission
/// already there, and its whole subtree goes with it. A cut tree root has no parent, so its
/// record goes to `top`, the section's own top boundary. One definition for every row
/// bound: a single tree under a positive cap keeps its root, and under a zero cap leaves
/// only the record of the root in `top`; several trees under one cap share it in order.
/// Returns the trees that kept their roots, in order.
fn cap_tree_forest(
    trees: Vec<(TreeNode, bool)>,
    mut cap: usize,
    top: &mut Vec<TreeOmission>,
) -> Vec<TreeNode> {
    cap_tree_forest_with_budget(trees, &mut cap, top)
}

fn cap_tree_forest_with_budget(
    trees: Vec<(TreeNode, bool)>,
    remaining: &mut usize,
    top: &mut Vec<TreeOmission>,
) -> Vec<TreeNode> {
    struct Pending {
        node: TreeNode,
        parent: Option<usize>,
        /// Whether this row's tree was listed in full, so its omission is exact.
        complete: bool,
    }
    let mut pending: Vec<Pending> = trees
        .into_iter()
        .rev()
        .map(|(node, complete)| Pending { node, parent: None, complete })
        .collect();
    let mut kept: Vec<Pending> = Vec::new();
    while let Some(mut item) = pending.pop() {
        if *remaining == 0 {
            let complete = item.complete;
            let (node_bytes, node_allocated) =
                if matches!(item.node.kind, EntryKind::Symlink | EntryKind::Other) {
                    (0, 0)
                } else {
                    (item.node.bytes, item.node.allocated)
                };
            let omission = TreeOmission {
                reason: TreeOmissionReason::Rows,
                entries: 1,
                files: complete.then_some(item.node.files),
                bytes: complete.then_some(node_bytes),
                allocated: complete.then_some(node_allocated),
                ignored: complete
                    .then_some(item.node.ignored)
                    .flatten()
                    .map(IgnoredSize::from_tally),
            };
            let omissions = match item.parent {
                Some(parent) => {
                    let owner = &mut kept[parent].node;
                    owner.truncated = true;
                    &mut owner.omissions
                }
                None => &mut *top,
            };
            if let Some(existing) =
                omissions.iter_mut().find(|existing| existing.reason == TreeOmissionReason::Rows)
            {
                existing.entries += 1;
                existing.files =
                    existing.files.zip(omission.files).and_then(|(a, b)| a.checked_add(b));
                existing.bytes =
                    existing.bytes.zip(omission.bytes).and_then(|(a, b)| a.checked_add(b));
                existing.allocated =
                    existing.allocated.zip(omission.allocated).and_then(|(a, b)| a.checked_add(b));
                existing.ignored =
                    existing.ignored.zip(omission.ignored).and_then(|(a, b)| a.checked_add(b));
            } else {
                omissions.push(omission);
            }
            continue;
        }
        *remaining -= 1;
        let children = std::mem::take(&mut item.node.children);
        let (current, complete) = (kept.len(), item.complete);
        kept.push(item);
        for child in children.into_iter().rev() {
            pending.push(Pending { node: child, parent: Some(current), complete });
        }
    }
    // Fold from the end: every parent's position is smaller than its child's, so by the time
    // a row is folded into its parent, every row beneath it already has been. Each row is
    // taken from its slot rather than removed, so no later row moves (review C9 on #192),
    // and children arrive last first, so each row's are reversed once, when it is folded.
    let mut slots: Vec<Option<Pending>> = kept.into_iter().map(Some).collect();
    for position in (0..slots.len()).rev() {
        let Some(parent) = slots[position].as_ref().and_then(|item| item.parent) else {
            continue;
        };
        let mut child = slots[position].take().expect("each row is folded once").node;
        child.children.reverse();
        slots[parent].as_mut().expect("a parent precedes its child").node.children.push(child);
    }
    slots
        .into_iter()
        .flatten()
        .map(|mut item| {
            item.node.children.reverse();
            item.node
        })
        .collect()
}

/// Attach a node's children, honoring the depth and per-directory limit bounds.
///
/// Iterative rather than recursive: this engine indexes trees deep enough that recursive
/// expansion would exhaust the stack, and a report that panics on a deep tree fails
/// exactly where the tool is most useful. Nodes are built flat with parent links in
/// pre-order, then folded together from the leaves up.
///
/// `grand` is the share threshold's denominator: the root's own total for one root, and
/// the total of every root for several, so a row's share means one thing in one report.
///
/// Returns the children it examined: every child of each directory it reached, the rows it
/// built and the ones it passed over alike, which is what an opened read charges a walked
/// tree ([`report_in_shaped`]).
#[allow(clippy::too_many_arguments)]
fn expand(
    index: IndexView<'_>,
    query: &Query,
    walked: Option<&Walked>,
    metric_values: &BTreeMap<PathBuf, u64>,
    recency: TreeRecency<'_>,
    grand: u64,
    start_id: EntryId,
    node: &mut TreeNode,
) -> u64 {
    /// One node awaiting its children.
    struct Pending {
        node: TreeNode,
        id: EntryId,
        depth: usize,
        parent: Option<usize>,
    }

    let mut built = vec![Pending {
        // Only identity and bounds matter while expanding; the caller keeps the
        // populated root and receives its children back at the end.
        node: TreeNode {
            path: node.path.clone(),
            name: node.name.clone(),
            kind: node.kind,
            entry_ignored: node.entry_ignored,
            ignored_from: node.ignored_from,
            bytes: node.bytes,
            allocated: node.allocated,
            files: node.files,
            dirs: node.dirs,
            symlinks: node.symlinks,
            others: node.others,
            incomplete_dirs: node.incomplete_dirs,
            ignored: node.ignored,
            newest_file: node.newest_file,
            time: node.time,
            complete: node.complete,
            children_complete: node.children_complete,
            age_ns: node.age_ns,
            classification: None,
            measures: None,
            children: Vec::new(),
            omissions: Vec::new(),
            truncated: false,
        },
        id: start_id,
        depth: 0,
        parent: None,
    }];

    let threshold = query.min_share_for();
    let complete = index.state().coverage == crate::Coverage::Complete;
    let mut examined = 0_u64;
    let mut cursor = 0;
    while cursor < built.len() {
        let (id, depth) = (built[cursor].id, built[cursor].depth);
        let path = built[cursor].node.path.clone();
        let width = index.children_of(id).map_or(0, |children| children.len());
        examined = examined.saturating_add(u64::try_from(width).unwrap_or(u64::MAX));

        let (mut rows, below_share) =
            child_rows(index, query, walked, metric_values, recency, id, &path, &threshold, grand);
        // A folded index kept only files that can reach the share, so the files it folded
        // here are rows below it as well.
        record_omission(
            &mut built[cursor].node,
            TreeOmissionReason::Share,
            &below_share,
            FoldedRows::of(index, id, &path),
            true,
        );
        if !query.depth_for(ViewSpec::Tree).admits(depth) {
            record_omission(
                &mut built[cursor].node,
                TreeOmissionReason::Depth,
                &facts_of(&rows),
                None,
                complete,
            );
            cursor += 1;
            continue;
        }
        if let Some(cap) = query.breadth_for().limit() {
            let hidden = rows.split_off(cap.min(rows.len()));
            record_omission(
                &mut built[cursor].node,
                TreeOmissionReason::Breadth,
                &facts_of(&hidden),
                None,
                complete,
            );
        }

        for (child_node, child_id) in rows {
            built.push(Pending {
                node: child_node,
                id: child_id,
                depth: depth + 1,
                parent: Some(cursor),
            });
        }
        cursor += 1;
    }

    // Fold from the end: every parent index is smaller than its child's, so removing the
    // last element never disturbs an index still to be used.
    for position in (1..built.len()).rev() {
        let child = built.remove(position);
        let parent = child.parent.expect("only the root has no parent");
        built[parent].node.children.insert(0, child.node);
    }

    let mut root = built.pop().expect("the root is always present");
    node.children = std::mem::take(&mut root.node.children);
    node.omissions = std::mem::take(&mut root.node.omissions);
    node.truncated = root.node.truncated;
    examined
}

/// What the share threshold decides for one row below a root.
///
/// The one statement of the rule. [`child_rows`] reads it to build or omit a row, and
/// [`shows_incomplete_row_below_share`] reads it to say that a row was kept by exception,
/// so a change to the rule reaches both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ShareDecision {
    /// The row reaches the threshold.
    Admitted,
    /// The row is below the threshold and stays, because it is a directory whose subtree
    /// was not listed in full and the contents nobody listed could be large. A complete
    /// row below a partial root's observed total is also below the true total, which is
    /// at least as large; only a row's own unknown contents prevent that proof, and an
    /// unrelated scan error does not.
    KeptIncomplete,
    /// The row is below the threshold and is omitted.
    Omitted,
}

impl ShareDecision {
    /// Decide for a row of `value` against the denominator `grand`, where `complete` is
    /// the row's [`TreeNode::complete`]: `None` for a file, which has no subtree.
    fn of(threshold: &ShareThreshold, value: u64, grand: u64, complete: Option<bool>) -> Self {
        if threshold.admits(value, grand) {
            Self::Admitted
        } else if complete == Some(false) {
            Self::KeptIncomplete
        } else {
            Self::Omitted
        }
    }
}

/// The directory children of one node that the share threshold admits, shaped and
/// sorted but not yet expanded, beside the facts of those it omits.
///
/// Each child's roll-up decides its admission before anything else is built for it
/// (H186): a node carries a path and a name, and the share omits most children of a wide
/// directory, so the report used to build, sort, clone and free a node for every child
/// it would never show. The omitted children are summed by [`record_omission`] from their
/// facts alone. Admitting before sorting orders the admitted rows exactly as sorting all
/// of them would, since names are unique within a directory.
#[allow(clippy::too_many_arguments)]
fn child_rows(
    index: IndexView<'_>,
    query: &Query,
    walked: Option<&Walked>,
    metric_values: &BTreeMap<PathBuf, u64>,
    recency: TreeRecency<'_>,
    id: EntryId,
    path: &Path,
    threshold: &ShareThreshold,
    grand: u64,
) -> (Vec<(TreeNode, EntryId)>, Vec<RowFacts>) {
    let Some(children) = index.children_of(id) else {
        return (Vec::new(), Vec::new());
    };
    let kinds = &query.selection.filter.kinds;
    let include_non_file_leaf = |k: EntryKind| !kinds.is_empty() && kinds.contains(&k);
    let include_ignored_from = query.selection.include_ignored_from;
    // Every child's classification is known exactly when its parent's controls are.
    let children_known = index.children_classification_known(path);
    let mut child_path = path.to_path_buf();
    let mut rows: Vec<(TreeNode, EntryId)> = Vec::new();
    let mut below_share: Vec<RowFacts> = Vec::new();
    for (name, child) in children {
        let Some(kind) = index.kind_of(child) else {
            continue;
        };
        let is_non_file_leaf = matches!(kind, EntryKind::Symlink | EntryKind::Other);
        if is_non_file_leaf && !include_non_file_leaf(kind) {
            continue;
        }
        if walked.is_some_and(|walked| match kind {
            EntryKind::Dir => !walked.visible.contains(&child),
            EntryKind::File => !walked.visible_files.contains(&child),
            EntryKind::Symlink | EntryKind::Other => !walked.visible_leaves.contains(&child),
        }) {
            continue;
        }
        let entry_ignored = children_known.then(|| index.entry_ignored(child)).flatten();
        let ignored_from = include_ignored_from.then(|| index.ignored_from_of(child));
        child_path.push(name);
        let summary = if kind == EntryKind::File {
            let attrs = index.attrs_of(child).expect("live child has attributes");
            let ignored = entry_ignored.map(|ignored| {
                if ignored {
                    IgnoredTally {
                        files: 1,
                        dirs: 0,
                        bytes: attrs.size,
                        allocated: attrs.allocated,
                    }
                } else {
                    IgnoredTally::default()
                }
            });
            SummaryRow {
                files: 1,
                dirs: 0,
                symlinks: 0,
                others: 0,
                incomplete_dirs: 0,
                children_complete: None,
                bytes: attrs.size,
                allocated: attrs.allocated,
                ignored,
                newest_file: Some(attrs.times()),
            }
        } else if is_non_file_leaf {
            let attrs = index.attrs_of(child).expect("live child has attributes");
            SummaryRow {
                files: 0,
                dirs: 0,
                symlinks: u64::from(kind == EntryKind::Symlink),
                others: u64::from(kind == EntryKind::Other),
                incomplete_dirs: 0,
                children_complete: None,
                bytes: attrs.size,
                allocated: attrs.allocated,
                ignored: entry_ignored.map(|_| IgnoredTally::default()),
                newest_file: None,
            }
        } else {
            match walked {
                None => unfiltered_summary(index, child, &child_path),
                Some(walked) => walked.summary_of(child),
            }
        };
        let value = match query.selection.filter.size {
            SizeMetric::Apparent => summary.bytes,
            SizeMetric::Allocated => summary.allocated,
        };
        let (time, complete, children_complete, incomplete_dirs) = match kind {
            EntryKind::File => (summary.newest_file, None, None, 0),
            EntryKind::Symlink | EntryKind::Other => {
                let attrs = index.attrs_of(child).expect("live child has attributes");
                (Some(attrs.times()), None, None, 0)
            }
            EntryKind::Dir => (
                recency.activity(child),
                Some(recency.complete(child)),
                Some(recency.children_complete(index, child, child_path.components().count())),
                recency.incomplete_dirs(index, child).unwrap_or(summary.incomplete_dirs),
            ),
        };
        // Non-file leaves (symlinks, other) do not contribute bytes to their parent
        // directory's regular-file byte sum; when explicitly requested via `Filter::kinds`,
        // exempt them and directories holding them from regular-file byte `min_share`
        // omission so they are neither silently hidden nor compared against an unrelated
        // regular-file denominator, while keeping omitted regular-file accounting exact.
        let holds_selected_non_file_leaves = (include_non_file_leaf(EntryKind::Symlink)
            && summary.symlinks > 0)
            || (include_non_file_leaf(EntryKind::Other) && summary.others > 0);
        let omitted = if is_non_file_leaf || holds_selected_non_file_leaves {
            false
        } else {
            ShareDecision::of(threshold, value, grand, complete) == ShareDecision::Omitted
        };
        if omitted {
            below_share.push(if is_non_file_leaf {
                RowFacts {
                    files: 0,
                    bytes: 0,
                    allocated: 0,
                    ignored: entry_ignored.map(|_| IgnoredTally::default()),
                }
            } else {
                RowFacts {
                    files: summary.files,
                    bytes: summary.bytes,
                    allocated: summary.allocated,
                    ignored: summary.ignored,
                }
            });
            child_path.pop();
            continue;
        }
        rows.push((
            TreeNode {
                path: child_path.clone(),
                name: name.to_string_lossy().into_owned(),
                kind,
                entry_ignored,
                ignored_from,
                bytes: summary.bytes,
                allocated: summary.allocated,
                files: summary.files,
                dirs: summary.dirs,
                symlinks: summary.symlinks,
                others: summary.others,
                incomplete_dirs,
                ignored: summary.ignored,
                newest_file: summary.newest_file,
                time,
                complete,
                children_complete,
                age_ns: None,
                classification: None,
                measures: None,
                children: Vec::new(),
                omissions: Vec::new(),
                truncated: false,
            },
            child,
        ));
        child_path.pop();
    }

    sort_rows_by(
        &mut rows,
        query,
        ViewSpec::Tree,
        SortAccessors {
            size: |(row, _): &(TreeNode, EntryId), metric| match metric {
                SizeMetric::Apparent => row.bytes,
                SizeMetric::Allocated => row.allocated,
            },
            count: |(row, _): &(TreeNode, EntryId)| row.files,
            // The activity the age column shows, so the order matches the column it sorts
            // and the order a list sorted by recency already has.
            time: |(row, _): &(TreeNode, EntryId)| row.time,
            name: borrowed_name(|(row, _): &(TreeNode, EntryId)| {
                std::borrow::Cow::Borrowed(row.name.as_str())
            }),
            content_metric: |(row, _): &(TreeNode, EntryId), _: &MetricDef| {
                metric_values.get(&row.path).copied()
            },
            rank: |_: &(TreeNode, EntryId)| 0,
        },
    );
    (rows, below_share)
}

/// Trim a row list to the configured limit.
fn truncate<T>(rows: &mut Vec<T>, limit: Bound) -> usize {
    let total = rows.len();
    if let Some(limit) = limit.limit() {
        rows.truncate(limit);
    }
    total
}

/// Sort rows by the effective key for a view.
struct SortAccessors<S, C, M, N, V, R> {
    size: S,
    count: C,
    /// A row's time on both clocks, `None` when it counts nothing; a view whose rows carry
    /// no time ([`ViewSpec::timeless_rows`]) keeps its default order under `--sort time`.
    time: M,
    name: N,
    content_metric: V,
    /// The rank of the row's root ([`label_ranks`]), which decides before the name does;
    /// constant for rows of one root, so it never reorders them among themselves.
    rank: R,
}

fn sort_rows<T>(
    rows: &mut [T],
    query: &Query,
    view: ViewSpec,
    accessors: SortAccessors<
        impl Fn(&T, SizeMetric) -> u64,
        impl Fn(&T) -> u64,
        impl Fn(&T) -> Option<Times>,
        impl for<'r> Fn(&'r T) -> std::borrow::Cow<'r, str>,
        impl Fn(&T, &MetricDef) -> Option<u64>,
        impl Fn(&T) -> usize,
    >,
) {
    sort_rows_by(rows, query, view, accessors);
}

/// A name accessor that borrows from its row, given the higher-ranked signature a closure
/// written inside a [`SortAccessors`] literal is not inferred to have.
fn borrowed_name<T, F>(name: F) -> F
where
    F: for<'r> Fn(&'r T) -> std::borrow::Cow<'r, str>,
{
    name
}

/// Sort rows by the effective key, with a stable name tiebreak.
///
/// The name accessor borrows: the tiebreak runs once per compared pair, and a sort that
/// cloned two `String`s for each was 4.6G instructions on an 80k-row listing (H186).
fn sort_rows_by<T>(
    rows: &mut [T],
    query: &Query,
    view: ViewSpec,
    accessors: SortAccessors<
        impl Fn(&T, SizeMetric) -> u64,
        impl Fn(&T) -> u64,
        impl Fn(&T) -> Option<Times>,
        impl for<'r> Fn(&'r T) -> std::borrow::Cow<'r, str>,
        impl Fn(&T, &MetricDef) -> Option<u64>,
        impl Fn(&T) -> usize,
    >,
) {
    let (order, reversed) = row_order(query, view, accessors);
    rows.sort_by(order);
    if reversed {
        rows.reverse();
    }
}

/// The order [`sort_rows_by`] sorts rows in, stably, and whether it then reverses them.
fn row_order<T>(
    query: &Query,
    view: ViewSpec,
    accessors: SortAccessors<
        impl Fn(&T, SizeMetric) -> u64,
        impl Fn(&T) -> u64,
        impl Fn(&T) -> Option<Times>,
        impl for<'r> Fn(&'r T) -> std::borrow::Cow<'r, str>,
        impl Fn(&T, &MetricDef) -> Option<u64>,
        impl Fn(&T) -> usize,
    >,
) -> (impl Fn(&T, &T) -> std::cmp::Ordering, bool) {
    let SortAccessors { size, count, time, name, content_metric, rank } = accessors;
    let clock = query.selection.filter.time;
    let key = view.sort_key(query.selection.sort);
    let metric = query.selection.filter.size;
    // A row's name is its path under its root, so the root's rank comes first wherever the
    // name decides: rows read as sorted by label and then path.
    let named = move |left: &T, right: &T| {
        rank(left).cmp(&rank(right)).then_with(|| name(left).cmp(&name(right)))
    };
    let reverse = query.selection.reverse;

    let order = move |left: &T, right: &T| {
        let ordering = match key {
            // Size, count, and recency read most-first: the interesting end is the top.
            SortKey::Size => size(right, metric).cmp(&size(left, metric)),
            SortKey::Count => count(right).cmp(&count(left)),
            SortKey::Time => {
                let at = |row: &T| time(row).map(|times| times.get(clock));
                at(right).cmp(&at(left))
            }
            SortKey::Name => named(left, right),
            SortKey::Metric(metric_name) => {
                let definition =
                    crate::content::METRICS.iter().find(|entry| entry.name == metric_name);
                let left_value = definition.and_then(|definition| content_metric(left, definition));
                let right_value =
                    definition.and_then(|definition| content_metric(right, definition));
                match (left_value, right_value) {
                    (Some(left), Some(right)) if reverse => left.cmp(&right),
                    (Some(left), Some(right)) => right.cmp(&left),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                }
            }
        };
        // A name tiebreak keeps equal rows in a deterministic order, which is what makes
        // the goldens stable across runs and platforms.
        ordering.then_with(|| named(left, right))
    };
    (order, reverse && !matches!(key, SortKey::Metric(_)))
}

/// The positions in `rows` of the first `limit` of `candidates` in the order a stable sort
/// by `order`, reversed when `reversed`, and a truncation to `limit` would leave them,
/// found without sorting the rest.
///
/// A stable sort orders rows `order` ties by position, so comparing positions last makes
/// the order total and an unstable selection exact: the same rows, in the same order,
/// ties included. Reversing a stable sort puts the greatest first, so a reversed bound
/// selects from the other end.
fn first_in_order<T>(
    rows: &[T],
    mut candidates: Vec<usize>,
    limit: usize,
    order: impl Fn(&T, &T) -> std::cmp::Ordering,
    reversed: bool,
) -> Vec<usize> {
    let total = |left: &usize, right: &usize| {
        order(&rows[*left], &rows[*right]).then_with(|| left.cmp(right))
    };
    if limit == 0 {
        candidates.clear();
    } else if limit < candidates.len() {
        if reversed {
            let first = candidates.len() - limit;
            candidates.select_nth_unstable_by(first, total);
            candidates.drain(..first);
        } else {
            candidates.select_nth_unstable_by(limit - 1, total);
            candidates.truncate(limit);
        }
    }
    candidates.sort_unstable_by(total);
    if reversed {
        candidates.reverse();
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_contract::{Attrs, Observation, Op};
    use crate::query::query_glob::Pattern;
    use crate::query::query_selection::{Filter, TimeWindow};
    use std::fs;
    use std::time::{Duration, UNIX_EPOCH};

    /// A bounded flat view picks its rows without sorting the rest, and must pick exactly
    /// the rows a stable sort and a truncation would, in the same order: with ties the
    /// order alone does not break, at every bound, reversed or not.
    #[test]
    fn a_bounded_selection_keeps_what_a_stable_sort_and_truncation_keep() {
        let mut state = 0x0bad_5eed_u64;
        let mut next = |bound: u64| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (state >> 33) % bound
        };
        for case in 0..400 {
            let length = usize::try_from(next(24)).expect("small");
            // Few distinct keys, so most rows tie on the order and only position decides.
            let rows: Vec<(u64, u64)> = (0..length).map(|_| (next(4), next(3))).collect();
            let candidates: Vec<usize> = (0..length).filter(|_| next(5) != 0).collect();
            let limit = usize::try_from(next(26)).expect("small");
            let reversed = next(2) == 0;
            let order = |left: &(u64, u64), right: &(u64, u64)| left.0.cmp(&right.0);

            let mut expected: Vec<usize> = candidates.clone();
            expected.sort_by(|left, right| order(&rows[*left], &rows[*right]));
            if reversed {
                expected.reverse();
            }
            expected.truncate(limit);

            let chosen = first_in_order(&rows, candidates, limit, order, reversed);
            assert_eq!(chosen, expected, "case {case}: {rows:?}, limit {limit}, {reversed}");
        }
    }

    fn attrs(size: u64, mtime_ns: i64) -> Attrs {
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

    /// A time that [`attrs`] stamped alike on both clocks, as the one value either reads.
    fn alike(times: Times) -> i64 {
        assert_eq!(times.modified, times.changed, "stamped alike on both clocks: {times:?}");
        times.changed
    }

    /// A tree with two top-level directories, a nested level, and three extensions.
    fn sample() -> Index {
        let mut index = Index::new("/root");
        index
            .apply(&Observation::new(vec![
                upsert("src", EntryKind::Dir, Attrs::default()),
                upsert("src/main.rs", EntryKind::File, attrs(100, 10)),
                upsert("src/lib.rs", EntryKind::File, attrs(200, 20)),
                upsert("src/deep", EntryKind::Dir, Attrs::default()),
                upsert("src/deep/nested.rs", EntryKind::File, attrs(50, 40)),
                upsert("docs", EntryKind::Dir, Attrs::default()),
                upsert("docs/guide.md", EntryKind::File, attrs(300, 30)),
                upsert("notes.txt", EntryKind::File, attrs(7, 5)),
            ]))
            .expect("apply");
        index
    }

    /// A directory row of `bytes`, apparent and allocated alike, over `children`.
    fn row(name: &str, bytes: u64, children: Vec<TreeNode>) -> TreeNode {
        TreeNode {
            path: PathBuf::from(name),
            name: name.to_owned(),
            kind: EntryKind::Dir,
            entry_ignored: Some(false),
            ignored_from: None,
            bytes,
            allocated: bytes,
            files: 1,
            dirs: 0,
            symlinks: 0,
            others: 0,
            incomplete_dirs: 0,
            children_complete: Some(true),
            ignored: Some(IgnoredTally::default()),
            newest_file: None,
            time: None,
            complete: Some(true),
            age_ns: None,
            classification: None,
            measures: None,
            children,
            omissions: Vec::new(),
            truncated: false,
        }
    }

    /// A row's name, with the entries and bytes of its row omission when it has one.
    type CappedRow = (String, Option<(usize, Option<u64>)>);

    /// Every row in pre-order, as [`CappedRow`]s.
    fn capped(trees: &[TreeNode]) -> Vec<CappedRow> {
        let mut out = Vec::new();
        let mut stack: Vec<&TreeNode> = trees.iter().rev().collect();
        while let Some(node) = stack.pop() {
            let rows = node.omissions.iter().find(|o| o.reason == TreeOmissionReason::Rows);
            out.push((node.name.clone(), rows.map(|o| (o.entries, o.bytes))));
            stack.extend(node.children.iter().rev());
        }
        out
    }

    /// The row cap keeps the first rows in pre-order, whole forest or one tree: a cut row
    /// takes its subtree with it into its parent's record, a cut tree root goes to the
    /// section's top record, and an incomplete tree's records are not exact.
    #[test]
    fn the_row_cap_keeps_the_first_rows_of_a_forest_in_pre_order() {
        let tree = || {
            row(
                ".",
                100,
                vec![row("a", 60, vec![row("a1", 40, Vec::new())]), row("b", 30, Vec::new())],
            )
        };
        let some = |name: &str| (name.to_owned(), None);
        let cut = |name: &str, entries, bytes| (name.to_owned(), Some((entries, Some(bytes))));

        let mut top = Vec::new();
        assert!(cap_tree_forest(vec![(tree(), true)], 0, &mut top).is_empty());
        assert_eq!(
            top,
            [TreeOmission {
                reason: TreeOmissionReason::Rows,
                entries: 1,
                files: Some(1),
                bytes: Some(100),
                allocated: Some(100),
                ignored: Some(IgnoredSize::default()),
            }]
        );
        for (cap, expected) in [
            (1, vec![cut(".", 2, 90)]),
            (2, vec![cut(".", 1, 30), cut("a", 1, 40)]),
            (3, vec![cut(".", 1, 30), some("a"), some("a1")]),
            (4, vec![some("."), some("a"), some("a1"), some("b")]),
        ] {
            let mut top = Vec::new();
            let kept = cap_tree_forest(vec![(tree(), true)], cap, &mut top);
            assert_eq!(capped(&kept), expected, "cap {cap}");
            assert!(top.is_empty(), "cap {cap} keeps the root");
            assert_eq!(kept[0].truncated, cap < 4, "cap {cap}");
        }
        let mut top = Vec::new();
        let kept = cap_tree_forest(vec![(tree(), false)], 1, &mut top);
        assert_eq!(capped(&kept), [(".".to_owned(), Some((2, None)))], "inexact when incomplete");

        // Several trees share one cap in order; the cut roots merge into one top record,
        // each exact by its own tree's completeness.
        let mut top = Vec::new();
        let forest = vec![
            (tree(), true),
            (row("x", 50, Vec::new()), true),
            (row("y", 5, Vec::new()), false),
        ];
        let kept = cap_tree_forest(forest, 3, &mut top);
        assert_eq!(capped(&kept), [cut(".", 1, 30), some("a"), some("a1")]);
        assert_eq!((top.len(), top[0].entries, top[0].bytes), (1, 2, None));
        let mut top = Vec::new();
        let forest = vec![(tree(), true), (row("x", 50, Vec::new()), true)];
        let kept = cap_tree_forest(forest, 5, &mut top);
        assert_eq!(capped(&kept), [some("."), some("a"), some("a1"), some("b"), some("x")]);
        assert_eq!(top, Vec::<crate::query::TreeOmission>::new());
    }

    #[test]
    fn ages_use_one_signed_reference_and_unrepresentable_clocks_are_unknown() {
        let mut index = sample();
        index.apply_ok(&Observation::new(vec![
            upsert("past", EntryKind::File, attrs(1, -10)),
            upsert("future", EntryKind::File, attrs(1, i64::MAX)),
        ]));
        let query = query(
            &[ViewSpec::Files],
            Selection {
                filter: Filter {
                    include: vec![pattern("past"), pattern("future")],
                    ..Selection::default().filter
                },
                ..Selection::default()
            },
        );
        let mut request = Request::new(Basis::held_by(&index), query, UNIX_EPOCH);
        let answer = report(&index, &request, UNIX_EPOCH, None).expect("report");
        let rows = files_of(&answer);
        assert_eq!(answer.age_reference_ns, Some(0));
        assert_eq!(
            rows.iter().map(|r| r.age_ns).collect::<Vec<_>>(),
            [Some(-i128::from(i64::MAX)), Some(10)]
        );
        request.now = UNIX_EPOCH + Duration::from_secs(10_000_000_000);
        let answer = report(&index, &request, UNIX_EPOCH, None)
            .expect("out-of-range reference is representable as unknown age");
        assert_eq!(answer.age_reference_ns, None);
        assert!(files_of(&answer).iter().all(|row| row.age_ns.is_none()));
    }

    #[test]
    fn matching_a_directory_selects_its_subtree_once() {
        let index = sample();
        let selection = Selection {
            filter: Filter {
                include: vec![pattern("src"), pattern("deep")],
                kinds: vec![EntryKind::Dir],
                size: SizeMetric::Apparent,
                min_size: Some(40),
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        let report = run(
            &index,
            &query(&[ViewSpec::Files, ViewSpec::Summary, ViewSpec::Extensions], selection),
        );
        let rows = files_of(&report);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].bytes, alike(rows[0].times)), (350, 40));
        let Section::Summary(summary) = &report.sections[1] else { panic!("summary") };
        assert_eq!((summary.files, summary.dirs, summary.bytes), (3, 2, 350));
        let Section::Extensions { rows, .. } = &report.sections[2] else { panic!("extensions") };
        assert_eq!((rows[0].files, rows[0].bytes), (3, 350));
    }

    #[test]
    fn a_selection_over_an_exactly_full_tree_sums_to_u64_max() {
        // Every route that builds an index refuses a total a u64 cannot hold (fdu-sqyk),
        // so every selected subset of an index's tree fits too; the filtered tier
        // re-aggregates entry by entry and must reach the exact bound without saturating
        // or wrapping.
        let exact =
            |size: u64, mtime_ns: i64| Attrs { size, allocated: size, ..attrs(1, mtime_ns) };
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("big", EntryKind::Dir, Attrs::default()),
            upsert("big/half.bin", EntryKind::File, exact(1 << 63, 1)),
            upsert("big/rest.bin", EntryKind::File, exact((1 << 63) - 1, 2)),
            upsert("empty.txt", EntryKind::File, exact(0, 3)),
        ]));
        assert_eq!(index.total().bytes, u64::MAX);
        let selection = Selection {
            filter: Filter {
                include: vec![pattern("big")],
                size: SizeMetric::Apparent,
                min_size: Some(1),
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        let report = run(&index, &query(&[ViewSpec::Summary, ViewSpec::Files], selection));
        let Section::Summary(summary) = &report.sections[0] else { panic!("summary") };
        assert_eq!((summary.files, summary.dirs, summary.bytes), (2, 1, u64::MAX));
        let Section::Files { rows, .. } = &report.sections[1] else { panic!("files") };
        assert_eq!(rows.iter().map(|row| row.bytes).sum::<u64>(), u64::MAX);
    }

    #[test]
    fn subtree_predicates_include_directory_and_symlink_activity_but_only_file_bytes() {
        let mut index = sample();
        index
            .apply(&Observation::new(vec![
                upsert("src", EntryKind::Dir, attrs(9999, 45)),
                upsert("src/empty", EntryKind::Dir, attrs(8888, 60)),
                upsert("src/link", EntryKind::Symlink, attrs(7777, 70)),
                upsert("empty", EntryKind::Dir, attrs(6666, -10)),
            ]))
            .expect("apply");
        let base = Selection {
            filter: Filter {
                include: vec![pattern("src"), pattern("empty")],
                size: SizeMetric::Apparent,
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        // A one-shot report matches native names, so the nested spelling is joined rather
        // than written with a literal separator: `src/empty` holds only on Unix.
        let nested = PathBuf::from("src").join("empty").to_string_lossy().into_owned();
        let rows = files_of(&run(&index, &query(&[ViewSpec::Files], base.clone())));
        assert_eq!(
            rows.iter()
                .map(|r| (r.path.to_string_lossy().into_owned(), r.bytes, alike(r.times)))
                .collect::<Vec<_>>(),
            [("empty".into(), 0, -10), ("src".into(), 350, 70), (nested.clone(), 0, 60)]
        );
        for (before, since, expected) in [
            (70, 0, vec![nested.clone()]),
            (71, 70, vec!["src".to_owned()]),
            (0, -10, vec!["empty".to_owned()]),
        ] {
            let selection = {
                let mut __sel = base.clone();
                __sel.filter.window = TimeWindow { before: Some(before), since: Some(since) };
                __sel
            };
            let rows = files_of(&run(&index, &query(&[ViewSpec::Files], selection)));
            assert_eq!(
                rows.iter().map(|r| r.path.to_string_lossy().into_owned()).collect::<Vec<_>>(),
                expected
            );
        }
        for (size, minimum, expected) in [
            (SizeMetric::Apparent, 350, 1),
            (SizeMetric::Apparent, 351, 0),
            (SizeMetric::Allocated, 1536, 1),
            (SizeMetric::Allocated, 1537, 0),
        ] {
            let selection = {
                let mut __sel = base.clone();
                __sel.filter.size = size;
                __sel.filter.min_size = Some(minimum);
                __sel
            };
            assert_eq!(
                files_of(&run(&index, &query(&[ViewSpec::Files], selection))).len(),
                expected
            );
        }
    }

    #[test]
    fn exclusions_apply_before_subtree_bounds_and_selected_ancestor_coverage() {
        let index = classified_sample();
        for (ignored, exclude, bytes, newest) in [
            (IgnoredEntries::Include, vec![], 325, 70),
            (IgnoredEntries::Exclude, vec![], 300, 20),
            (IgnoredEntries::Include, vec![pattern("*.log")], 300, 20),
            (IgnoredEntries::Include, vec![pattern("lib.rs")], 125, 70),
        ] {
            let selection = Selection {
                filter: Filter {
                    include: vec![pattern("src")],
                    kinds: vec![EntryKind::Dir],
                    ignored,
                    exclude,
                    size: SizeMetric::Apparent,
                    ..Selection::default().filter
                },
                ..Selection::default()
            };
            let report = run(
                &index,
                &query(&[ViewSpec::Files, ViewSpec::Summary, ViewSpec::Types], selection),
            );
            let row = &files_of(&report)[0];
            assert_eq!((row.bytes, alike(row.times)), (bytes, newest));
            let Section::Summary(summary) = &report.sections[1] else { panic!("summary") };
            assert_eq!(summary.bytes, bytes);
            let Section::Metrics { summary, .. } = &report.sections[2] else { panic!("types") };
            assert_eq!(summary.rows.iter().map(|r| r.bytes).sum::<u64>(), bytes);
        }
        let selection = Selection {
            filter: Filter {
                include: vec![pattern("build")],
                exclude: vec![pattern("cache")],
                kinds: vec![EntryKind::Dir],
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        let report = run(&index, &query(&[ViewSpec::Files, ViewSpec::Summary], selection));
        assert_eq!(files_of(&report)[0].bytes, 0);
        let Section::Summary(summary) = &report.sections[1] else { panic!("summary") };
        assert_eq!((summary.files, summary.dirs, summary.bytes), (0, 1, 0));
        let only = Selection {
            filter: Filter {
                include: vec![pattern("cache")],
                kinds: vec![EntryKind::Dir],
                ignored: IgnoredEntries::Only,
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        assert_eq!(files_of(&run(&index, &query(&[ViewSpec::Files], only)))[0].bytes, 1000);
    }

    /// A directory whose subtree was not listed in full says so, and its lower-bound
    /// activity is not an age: it matches no time bound on either clock, in either
    /// direction, while a size bound still holds on the lower bound it can prove.
    #[test]
    fn an_incomplete_subtree_reports_lower_bounds_and_matches_no_time_bound() {
        // `--scan-depth 2`: `env/lib` sits at the boundary, retained and never listed, so
        // `env` is incomplete; `docs` holds only files at that depth and is complete.
        let mut index = Index::new_with_scope(
            "/root",
            crate::ScanScope { max_depth: Some(2), ..crate::ScanScope::default() },
        );
        index.apply_ok(&Observation::new(vec![
            upsert("env", EntryKind::Dir, attrs(0, 5)),
            upsert("env/lib", EntryKind::Dir, attrs(0, 7)),
            upsert("env/a.bin", EntryKind::File, attrs(100, 40)),
            upsert("docs", EntryKind::Dir, attrs(0, 5)),
            upsert("docs/guide.md", EntryKind::File, attrs(30, 50)),
        ]));
        let directories = |selection: Selection| {
            let selection = {
                let mut __sel = selection;
                __sel.filter.kinds = vec![EntryKind::Dir];
                __sel.filter.size = SizeMetric::Apparent;
                __sel
            };
            files_of(&run(&index, &flat(selection)))
                .into_iter()
                .map(|row| {
                    (row.path.to_string_lossy().into_owned(), row.complete, row.bytes, row.age_ns)
                })
                .collect::<Vec<_>>()
        };
        // Joined natively, as the report joins it: Windows spells this row `env\lib`.
        let env_lib = Path::new("env").join("lib").to_string_lossy().into_owned();
        assert_eq!(
            directories(Selection::default()),
            vec![
                ("env".to_string(), Some(false), 100, None),
                ("docs".to_string(), Some(true), 30, Some(-50)),
                (env_lib, Some(false), 0, None),
            ],
            "sizes are lower bounds and the age is unknown below the boundary"
        );
        // An unlisted descendant could have changed at any time, on either clock.
        for time in [TimeBasis::Changed, TimeBasis::Modified] {
            for window in [
                TimeWindow { since: None, before: Some(100) },
                TimeWindow { since: Some(0), before: None },
            ] {
                assert_eq!(
                    directories(Selection {
                        filter: Filter { window, time, ..Selection::default().filter },
                        ..Selection::default()
                    }),
                    vec![("docs".to_string(), Some(true), 30, Some(-50))],
                    "an unknown age satisfies no bound, not even one its lower bound would \
                     prove ({time:?})"
                );
            }
        }
        assert_eq!(
            directories(Selection {
                filter: Filter { min_size: Some(100), ..Selection::default().filter },
                ..Selection::default()
            }),
            vec![("env".to_string(), Some(false), 100, None)],
            "a lower bound at or above the minimum proves the true size is too"
        );
        assert_eq!(
            directories(Selection {
                filter: Filter { min_size: Some(101), ..Selection::default().filter },
                ..Selection::default()
            }),
            Vec::<(String, Option<bool>, u64, Option<i128>)>::new()
        );
        // A regular file has no subtree to be incomplete, and its own age stands.
        let files = files_of(&run(
            &index,
            &flat(Selection {
                filter: Filter {
                    kinds: vec![EntryKind::File],
                    window: TimeWindow { since: Some(45), before: None },
                    ..Selection::default().filter
                },
                ..Selection::default()
            }),
        ));
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].complete, files[0].age_ns), (None, Some(-50)));
    }

    /// Attributes whose status change differs from their modification time; zero is an
    /// unobserved status change.
    fn stamped(size: u64, mtime_ns: i64, ctime_ns: i64) -> Attrs {
        Attrs { ctime_ns, ..attrs(size, mtime_ns) }
    }

    /// `copy` holds a file restored with an old modification time, `stale` one that has
    /// not changed, and `blind` one whose status change was never observed, which the
    /// change clock therefore times by its modification.
    fn change_time_sample() -> Index {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("copy", EntryKind::Dir, stamped(0, 5, 100)),
            upsert("copy/old.bin", EntryKind::File, stamped(40, 1, 100)),
            upsert("stale", EntryKind::Dir, stamped(0, 5, 5)),
            upsert("stale/a.txt", EntryKind::File, stamped(10, 10, 10)),
            upsert("blind", EntryKind::Dir, stamped(0, 5, 5)),
            upsert("blind/b.dat", EntryKind::File, stamped(20, 200, 0)),
        ]));
        index
    }

    fn paths(rows: &[FileRow]) -> Vec<String> {
        rows.iter().map(|row| row.path.to_string_lossy().into_owned()).collect()
    }

    /// One window read on each clock: the change clock finds the copy that kept an old
    /// modification time, which the modification clock calls old; a file whose status
    /// change went unobserved is timed by its modification on both; and a directory's
    /// time on each clock is the newest of that clock in what it counts.
    #[test]
    fn the_change_clock_finds_what_the_modification_clock_misses() {
        let index = change_time_sample();
        let window = |kinds: Vec<EntryKind>, time, window| {
            let sort = Some(SortKey::Name);
            files_of(&run(
                &index,
                &flat(Selection {
                    filter: Filter { kinds, window, time, ..Selection::default().filter },
                    sort,
                    ..Selection::default()
                }),
            ))
        };
        let since = TimeWindow { since: Some(50), before: None };
        let before = TimeWindow { since: None, before: Some(50) };
        let file = || vec![EntryKind::File];
        let dir = || vec![EntryKind::Dir];
        let native =
            |parts: &[&str]| parts.iter().collect::<PathBuf>().to_string_lossy().into_owned();
        let (copied, blind) = (native(&["copy", "old.bin"]), native(&["blind", "b.dat"]));
        // The copy's change time is new and its modification time old; the blind file is
        // new by its modification time, which the change clock reads in its place.
        assert_eq!(
            paths(&window(file(), TimeBasis::Changed, since)),
            [blind.clone(), copied.clone()]
        );
        assert_eq!(paths(&window(file(), TimeBasis::Modified, since)), [blind.as_str()]);
        assert_eq!(
            paths(&window(file(), TimeBasis::Modified, before)),
            [copied, native(&["stale", "a.txt"])]
        );
        assert_eq!(
            paths(&window(file(), TimeBasis::Changed, before)),
            [native(&["stale", "a.txt"])]
        );
        // A directory changed when anything it counts changed, on each clock apart.
        assert_eq!(paths(&window(dir(), TimeBasis::Changed, since)), ["blind", "copy"]);
        assert_eq!(paths(&window(dir(), TimeBasis::Changed, before)), ["stale"]);
        assert_eq!(paths(&window(dir(), TimeBasis::Modified, since)), ["blind"]);
        assert_eq!(paths(&window(dir(), TimeBasis::Modified, before)), ["copy", "stale"]);
        // Unbounded, every row is listed with both clocks, whichever the report reads.
        for time in [TimeBasis::Changed, TimeBasis::Modified] {
            let rows: BTreeMap<String, (Times, bool)> =
                window(Vec::new(), time, TimeWindow::default())
                    .iter()
                    .map(|row| {
                        (row.path.to_string_lossy().into_owned(), (row.times, row.status_observed))
                    })
                    .collect();
            let at = |modified, changed| Times { modified, changed };
            assert_eq!(rows["copy"], (at(5, 100), true));
            assert_eq!(rows[&native(&["copy", "old.bin"])], (at(1, 100), true));
            assert_eq!(rows["stale"], (at(10, 10), true));
            assert_eq!(rows["blind"], (at(200, 200), true), "a directory's times are maxima");
            assert_eq!(rows[&blind], (at(200, 200), false), "timed by its modification");
        }
    }

    /// A change-clock window that judged a file by its modification time, for want of an
    /// observed status change, says how many it so judged, and so does `ages`; a window on
    /// the modification clock, or no window at all, judged none that way.
    #[test]
    fn a_change_clock_window_counts_the_files_it_timed_by_modification() {
        let index = change_time_sample();
        let notes =
            |views: &[ViewSpec], selection: Selection| run(&index, &query(views, selection)).notes;
        let note = "note: 1 file has no observed status change, so its modification time \
                    stands for its change time";
        assert_eq!(timed_by_modification_note(1), note);
        let summary = &[ViewSpec::Summary][..];
        let bounded = |window| Selection {
            filter: Filter { kinds: vec![EntryKind::File], window, ..Selection::default().filter },
            ..Selection::default()
        };
        // Judged by its time whether the window admits it or refuses it.
        for window in [
            TimeWindow { since: Some(50), before: None },
            TimeWindow { since: None, before: Some(50) },
        ] {
            assert!(notes(summary, bounded(window)).iter().any(|n| n == note), "{window:?}");
            let modified = {
                let mut __sel = bounded(window);
                __sel.filter.time = TimeBasis::Modified;
                __sel
            };
            assert!(!notes(summary, modified).iter().any(|n| n.contains("status change")));
        }
        // A file the rest of the selection refuses was judged by that, whatever its time:
        // no file in the sample holds a kibibyte, so that minimum leaves none so timed.
        let larger = {
            let mut __sel = bounded(TimeWindow { since: Some(50), before: None });
            __sel.filter.min_size = Some(1024);
            __sel
        };
        assert!(!notes(summary, larger).iter().any(|n| n.contains("status change")));
        assert!(!notes(summary, Selection::default()).iter().any(|n| n.contains("status change")));
        // `ages` bands every file by its time, so it counts the file without a window; on
        // the modification clock it needs no status change. Beside a window the two count
        // the same file once.
        let ages = &[ViewSpec::Ages][..];
        assert!(notes(ages, Selection::default()).iter().any(|n| n == note));
        let modified = Selection {
            filter: Filter { time: TimeBasis::Modified, ..Selection::default().filter },
            ..Selection::default()
        };
        assert!(!notes(ages, modified).iter().any(|n| n.contains("status change")));
        let both = &[ViewSpec::Summary, ViewSpec::Ages][..];
        let windowed = bounded(TimeWindow { since: Some(50), before: None });
        assert_eq!(
            notes(both, windowed)
                .iter()
                .filter(|n| n.contains("status change"))
                .collect::<Vec<_>>(),
            [note]
        );
        assert_eq!(
            timed_by_modification_note(2_000),
            "note: 2,000 files have no observed status change, so their modification time \
             stands for their change time"
        );
    }

    /// The note counts the union of what a window judged and what `ages` banded. A file a
    /// selected directory covers is banded though the rest of the selection refuses it,
    /// and a file the window refuses was judged though no band holds it, so neither count
    /// contains the other.
    #[test]
    fn the_note_counts_a_window_and_ages_once_each_where_neither_holds_the_other() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("big", EntryKind::Dir, stamped(0, 5, 100)),
            upsert("big/huge.bin", EntryKind::File, stamped(2_000, 300, 300)),
            upsert("big/small.dat", EntryKind::File, stamped(10, 200, 0)),
            upsert("far", EntryKind::Dir, stamped(0, 5, 5)),
            upsert("far/large.dat", EntryKind::File, stamped(1_500, 20, 0)),
        ]));
        let selection = Selection {
            filter: Filter {
                min_size: Some(1_024),
                window: TimeWindow { since: Some(100), before: None },
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        let report = run(&index, &query(&[ViewSpec::Summary, ViewSpec::Ages], selection));
        let counted: Vec<_> =
            report.notes.iter().filter(|note| note.contains("status change")).collect();
        assert_eq!(counted, [&timed_by_modification_note(2)], "{:?}", report.notes);
    }

    /// A test cannot give a file an old change time, so the old side comes from moving the
    /// request's instant: every window resolves against `request.now`.
    ///
    /// Unix only, where setting a modification time is itself a status change by POSIX;
    /// a Windows walker reads change time from each entry's handle, which the synthetic
    /// tests above cover through the same selection.
    #[cfg(unix)]
    #[test]
    fn the_change_clock_finds_a_backdated_file_and_both_clocks_age_with_the_requests_instant() {
        use crate::query::{AxisNames, ReadSpec, RequestSpec};
        let root = tempfile::tempdir().expect("root");
        fs::write(root.path().join("fresh.txt"), "written now").expect("fresh");
        fs::write(root.path().join("copied.txt"), "kept an old time").expect("copied");
        // What `cp -p`, `tar -x`, and `touch -d` do: restore an old modification time.
        let two_years = Duration::from_hours(2 * 365 * 24);
        fs::File::options()
            .write(true)
            .open(root.path().join("copied.txt"))
            .expect("open for timestamp")
            .set_times(fs::FileTimes::new().set_modified(std::time::SystemTime::now() - two_years))
            .expect("set timestamp");
        let (index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        let names = |now: std::time::SystemTime, read: ReadSpec<'_>| {
            let spec = RequestSpec {
                read: ReadSpec { views: Some("files"), kinds: Some("file"), ..read },
                ..RequestSpec::new(root.path())
            };
            let request = Request::build(&spec, now, &AxisNames::FIELDS).expect("parses");
            paths(&files_of(&report(&index, &request, generated_at(), None).expect("report")))
        };
        let (both, fresh, copied) = (["copied.txt", "fresh.txt"], ["fresh.txt"], ["copied.txt"]);
        let none: [&str; 0] = [];
        let now = std::time::SystemTime::now() + Duration::from_secs(1);
        let since = |since, time| ReadSpec { since: Some(since), time, ..ReadSpec::new() };
        let before = |before, time| ReadSpec { before: Some(before), time, ..ReadSpec::new() };
        let (changed, modified) = (Some("changed"), Some("modified"));
        assert_eq!(names(now, since("1h", None)), both, "the default clock sees the copy as new");
        assert_eq!(names(now, since("1h", changed)), both);
        assert_eq!(names(now, since("1h", modified)), fresh, "modification time does not");
        // The same file is new by one clock and old by the other.
        assert_eq!(names(now, before("365d", modified)), copied);
        assert_eq!(names(now, before("365d", changed)), none);

        // Four hundred days on, both files are old by both clocks.
        let later = now + Duration::from_hours(400 * 24);
        for time in [changed, modified] {
            assert_eq!(names(later, since("365d", time)), none, "{time:?}");
            assert_eq!(names(later, before("365d", time)), both, "{time:?}");
        }

        // The age profile moves with the instant too, on the request's clock: both files
        // arrived under an hour ago by change time, while by modification time the copy is
        // two years old; 400 days on, both have aged by as much.
        let bands = |now: std::time::SystemTime, time| {
            let spec = RequestSpec {
                read: ReadSpec { views: Some("ages"), time, ..ReadSpec::new() },
                ..RequestSpec::new(root.path())
            };
            let request = Request::build(&spec, now, &AxisNames::FIELDS).expect("parses");
            match &report(&index, &request, generated_at(), None).expect("report").sections[0] {
                Section::Ages(profile) => profile
                    .bands
                    .iter()
                    .filter(|band| band.tally.files > 0)
                    .map(|band| (band.band, band.tally.files))
                    .collect::<Vec<_>>(),
                other => panic!("expected ages, got {other:?}"),
            }
        };
        assert_eq!(bands(now, changed), [("under 1h", 2)]);
        assert_eq!(bands(now, modified), [("under 1h", 1), ("1y to 3y", 1)]);
        assert_eq!(bands(later, changed), [("1y to 3y", 2)]);
        assert_eq!(bands(later, modified), [("1y to 3y", 1), ("over 3y", 1)]);
    }

    /// A filtered root is 100% of what was selected; the coverage note and the envelope's
    /// two tallies say how much of the scanned tree that is.
    #[test]
    fn a_filtered_report_says_how_much_of_the_scan_it_selected() {
        let index = sample();
        let reported = |selection: Selection| {
            run(
                &index,
                &query(&[ViewSpec::Tree], {
                    let mut __sel = selection;
                    __sel.filter.size = SizeMetric::Apparent;
                    __sel
                }),
            )
        };
        let tree = EntryTotals { files: 5, dirs: 3, bytes: 657, allocated: 2560 };
        let rust = reported(Selection {
            filter: Filter { include: vec![pattern("*.rs")], ..Selection::default().filter },
            ..Selection::default()
        });
        assert_eq!(rust.selection.scanned, tree);
        assert_eq!((rust.selection.selected.files, rust.selection.selected.bytes), (3, 350));
        assert!(
            rust.notes.iter().any(|note| note == "note: selected 3 of 5 files, 350 B of 657 B"),
            "{:?}",
            rust.notes
        );
        // Nothing filtered, or a filter that admits every file and byte: no note, and the
        // two tallies agree.
        for selection in [
            Selection::default(),
            Selection {
                filter: Filter { kinds: vec![EntryKind::File], ..Selection::default().filter },
                ..Selection::default()
            },
        ] {
            let report = reported(selection);
            assert_eq!(report.selection.scanned, tree);
            assert_eq!(report.selection.selected.files, tree.files);
            assert!(
                !report.notes.iter().any(|note| note.contains("selected")),
                "{:?}",
                report.notes
            );
        }
        // A display bound is not a selection, and has its own note.
        let bounded = reported(Selection { depth: Some(Bound::Limit(1)), ..Selection::default() });
        assert!(!bounded.notes.iter().any(|note| note.contains("selected")));
    }

    /// A scan that keeps part of the tree counts only that part as `scanned`. An
    /// `--ignored=only` scan also holds the unignored directories it walks through to
    /// reach what is ignored and the `.gitignore` files it reads, which its population
    /// does not admit; counted, they made `scanned` more than a selection of the same
    /// ignored state could select, a narrowing no note mentioned (review G7 on #209).
    #[test]
    fn a_narrowed_scan_counts_only_its_own_population_as_scanned() {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("build/out")).expect("build");
        fs::create_dir_all(root.path().join("src/deep")).expect("src");
        fs::write(root.path().join(".gitignore"), "build/\n*.log\n").expect("rules");
        fs::write(root.path().join("build/out/a.o"), vec![0_u8; 2_000]).expect("object");
        fs::write(root.path().join("src/x.log"), vec![0_u8; 300]).expect("log");
        fs::write(root.path().join("src/main.rs"), "fn main() {}\n").expect("source");
        let summary = |index: &Index, selection: Selection| {
            run(
                index,
                &query(&[ViewSpec::Summary], {
                    let mut __sel = selection;
                    __sel.filter.size = SizeMetric::Apparent;
                    __sel
                }),
            )
        };
        for (population, files, bytes) in
            [(IgnoredEntries::Exclude, 2, 26), (IgnoredEntries::Only, 2, 2_300)]
        {
            let config = crate::ScanConfig { population, ..crate::ScanConfig::default() };
            let (index, _) = crate::scan::scan_into_index(root.path(), &config).expect("scan");
            let same = summary(
                &index,
                Selection {
                    filter: Filter { ignored: population, ..Selection::default().filter },
                    ..Selection::default()
                },
            );
            assert_eq!(same.selection.selected, same.selection.scanned, "{population:?}");
            assert_eq!(
                (same.selection.scanned.files, same.selection.scanned.bytes),
                (files, bytes),
                "{population:?}"
            );
            assert!(!same.notes.iter().any(|note| note.contains("selected")), "{:?}", same.notes);
        }
        // A narrower selection is measured against the ignored files alone.
        let config =
            crate::ScanConfig { population: IgnoredEntries::Only, ..crate::ScanConfig::default() };
        let (index, _) = crate::scan::scan_into_index(root.path(), &config).expect("scan");
        let objects = summary(
            &index,
            Selection {
                filter: Filter {
                    ignored: IgnoredEntries::Only,
                    include: vec![pattern("*.o")],
                    ..Selection::default().filter
                },
                ..Selection::default()
            },
        );
        assert!(
            objects.notes.iter().any(|note| note
                == "note: selected 1 of the 2 files an ignored=only scan retained, 1.9 KiB of 2.2 KiB"),
            "{:?}",
            objects.notes
        );
    }

    /// The plan's identities for `ages`, on each clock: the bands partition `summary`, and
    /// each band is the `--kind file` window it names, over the same selection, clock, and
    /// instant. A file whose status change went unobserved is banded by its modification
    /// time on the change clock, as that clock's window judges it.
    #[test]
    fn every_age_band_is_its_window_and_the_bands_partition_the_summary() {
        const HOUR: i64 = 3_600_000_000_000;
        const DAY: i64 = 24 * HOUR;
        let now_ns: i64 = 1_800_000_000_000_000_000;
        let mut ops = vec![upsert("d", EntryKind::Dir, stamped(0, now_ns - 5, now_ns - 5))];
        // One file per band and on each side of its edges, each with a modification time
        // older than its change time, as a copy has.
        let ages = [-3, 0, 1, HOUR, HOUR + 1, DAY, 3 * DAY, 8 * DAY, 40 * DAY, 100 * DAY];
        let ages = ages.into_iter().chain([400 * DAY, 2_000 * DAY]);
        for (position, age) in ages.enumerate() {
            let size = 10 + position as u64;
            let changed = now_ns - age;
            ops.push(upsert(
                &format!("d/f{position}"),
                EntryKind::File,
                stamped(size, changed - 10 * DAY, changed),
            ));
        }
        ops.push(upsert("d/blind", EntryKind::File, stamped(5, now_ns, 0)));
        ops.push(upsert("loose.txt", EntryKind::File, stamped(7, now_ns - DAY, now_ns - DAY)));
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(ops));
        let now =
            UNIX_EPOCH + Duration::from_nanos(u64::try_from(now_ns).expect("after the epoch"));
        let read = |selection: Selection, view: ViewSpec| {
            let query = Query {
                selection: {
                    let mut __sel = selection;
                    __sel.filter.size = SizeMetric::Apparent;
                    __sel
                },
                views: vec![view],
                ..Query::default()
            };
            report(&index, &Request::new(Basis::held_by(&index), query, now), generated_at(), None)
                .expect("report")
                .sections
                .remove(0)
        };
        let summary = |selection: Selection| match read(selection, ViewSpec::Summary) {
            Section::Summary(row) => (row.files, row.bytes),
            other => panic!("expected a summary, got {other:?}"),
        };
        let profile = |selection: Selection| match read(selection, ViewSpec::Ages) {
            Section::Ages(profile) => profile,
            other => panic!("expected ages, got {other:?}"),
        };
        for time in [TimeBasis::Changed, TimeBasis::Modified] {
            // A directory match covers its contents, in ages as in summary, so the bands
            // partition what it covers. Its bands are not `--kind file` windows, which
            // would replace the kind that selected the directory.
            let covering = Selection {
                filter: Filter {
                    kinds: vec![EntryKind::Dir],
                    include: vec![pattern("d")],
                    time,
                    ..Selection::default().filter
                },
                ..Selection::default()
            };
            let covered = profile(covering.clone());
            assert_eq!((covered.total.files, covered.total.bytes), summary(covering), "{time:?}");
            assert_eq!(covered.total.files, 13, "d's files, not loose.txt");
            for selection in [
                Selection {
                    filter: Filter { time, ..Selection::default().filter },
                    ..Selection::default()
                },
                Selection {
                    filter: Filter {
                        include: vec![pattern("d/**")],
                        time,
                        ..Selection::default().filter
                    },
                    ..Selection::default()
                },
            ] {
                let ages = profile(selection.clone());
                assert_eq!((ages.total.files, ages.total.bytes), summary(selection.clone()));
                assert_eq!(ages.bands.len(), 9, "future .. over 3y");
                let mut banded = (0, 0);
                for band in &ages.bands {
                    let window = {
                        let mut __sel = selection.clone();
                        __sel.filter.kinds = vec![EntryKind::File];
                        __sel.filter.window =
                            TimeWindow { since: band.since_ns, before: band.before_ns };
                        __sel
                    };
                    assert_eq!(
                        (band.tally.files, band.tally.bytes),
                        summary(window),
                        "{} is its window ({time:?})",
                        band.band
                    );
                    banded = (banded.0 + band.tally.files, banded.1 + band.tally.bytes);
                    assert_eq!(
                        (band.cumulative.files, band.cumulative.bytes),
                        banded,
                        "{} holds every newer band",
                        band.band
                    );
                }
                assert_eq!(banded, (ages.total.files, ages.total.bytes), "the bands partition");
                let blind = u64::from(time == TimeBasis::Changed);
                assert_eq!(ages.timed_by_modification, blind, "d/blind, on the change clock");
            }
        }
        let files = |time| -> Vec<u64> {
            profile(Selection {
                filter: Filter { time, ..Selection::default().filter },
                ..Selection::default()
            })
            .bands
            .iter()
            .map(|band| band.tally.files)
            .collect()
        };
        // `d/blind`'s modification time is the request instant, `future` on both clocks;
        // every other file in `d` was modified ten days before it changed.
        assert_eq!(files(TimeBasis::Changed), [3, 2, 3, 1, 1, 1, 1, 1, 1], "future .. over 3y");
        assert_eq!(files(TimeBasis::Modified), [1, 0, 1, 0, 8, 1, 1, 1, 1], "future .. over 3y");
    }

    /// An unfiltered `ages` reads every regular file from the index by id, building no
    /// row and no path (review F5 on #209); a selection that filters nothing but walks
    /// (`min_size` of zero) bands the walk's members. The two routes give one profile on
    /// both clocks: every band's tally, ignored part, and cumulative tally, the total, and
    /// the count of files timed by modification.
    #[test]
    fn an_unfiltered_age_profile_from_the_index_is_the_walked_one() {
        const DAY: i64 = 86_400_000_000_000;
        let now_ns: i64 = 1_800_000_000_000_000_000;
        let mut ops = vec![
            upsert("a", EntryKind::Dir, stamped(0, now_ns - DAY, now_ns - DAY)),
            upsert("a/b", EntryKind::Dir, stamped(0, now_ns - 2 * DAY, now_ns - DAY)),
            upsert("a/link", EntryKind::Symlink, stamped(3, now_ns, now_ns)),
            upsert("a/blind.bin", EntryKind::File, stamped(5, now_ns - 4 * DAY, 0)),
        ];
        for (position, age) in [0, 1, 3, 9, 40, 100, 400, 2_000].into_iter().enumerate() {
            let changed = now_ns - age * DAY;
            let parent = if position % 2 == 0 { "a" } else { "a/b" };
            ops.push(upsert(
                &format!("{parent}/f{position}"),
                EntryKind::File,
                stamped(10 + position as u64, changed - 30 * DAY, changed),
            ));
        }
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(ops));
        let now =
            UNIX_EPOCH + Duration::from_nanos(u64::try_from(now_ns).expect("after the epoch"));
        let profile = |index: &Index, now, selection: Selection| {
            let query = Query { selection, views: vec![ViewSpec::Ages], ..Query::default() };
            match report(index, &Request::new(Basis::held_by(index), query, now), now, None)
                .expect("report")
                .sections
                .remove(0)
            {
                Section::Ages(profile) => *profile,
                other => panic!("expected ages, got {other:?}"),
            }
        };
        let both = |index: &Index, now, time| {
            let unfiltered = Selection {
                filter: Filter { time, ..Selection::default().filter },
                ..Selection::default()
            };
            assert!(
                !Query { selection: unfiltered.clone(), ..Query::default() }.needs_selection_walk()
            );
            let walked = {
                let mut __sel = unfiltered.clone();
                __sel.filter.min_size = Some(0);
                __sel
            };
            (profile(index, now, unfiltered), profile(index, now, walked))
        };
        for time in [TimeBasis::Changed, TimeBasis::Modified] {
            let (from_index, walked) = both(&index, now, time);
            assert_eq!(from_index, walked, "{time:?}");
            assert_eq!(from_index.total.files, 9, "{time:?}");
            assert_eq!(from_index.timed_by_modification, u64::from(time == TimeBasis::Changed));
        }

        // Ignored parts, from a real walk: rules read in full give each band its part,
        // `noise.log` and `guarded/uncertain.rs`, and a refused rule leaves the files below
        // it, and so every band, without one.
        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("guarded")).expect("directory");
        fs::write(root.path().join(".gitignore"), "*.log\n").expect("rules");
        fs::write(root.path().join("kept.rs"), "fn kept() {}\n").expect("kept");
        fs::write(root.path().join("noise.log"), "noise\n").expect("ignored");
        fs::write(root.path().join("guarded/.gitignore"), "*.rs\n").expect("refused rules");
        fs::write(root.path().join("guarded/uncertain.rs"), "fn uncertain() {}\n")
            .expect("uncertain");
        let now = std::time::SystemTime::now();
        for line_limit in [None, Some(1)] {
            let config = crate::ScanConfig {
                control_limits: crate::control::ControlLimits {
                    line_limit,
                    ..crate::control::ControlLimits::default()
                },
                ..crate::ScanConfig::default()
            };
            let (index, _) = crate::scan::scan_into_index(root.path(), &config).expect("scan");
            for time in [TimeBasis::Changed, TimeBasis::Modified] {
                let (from_index, walked) = both(&index, now, time);
                assert_eq!(from_index, walked, "{line_limit:?} {time:?}");
                let ignored = from_index.total.ignored.map(|part| part.files);
                assert_eq!(ignored, line_limit.is_none().then_some(2), "{line_limit:?} {time:?}");
            }
        }
    }

    /// An entry whose status change was not observed says so on its list row whatever its
    /// kind, as its watch record does (review F8 on #209): a symlink's row gives no
    /// `changed_ns`, as a file's does not, while a directory's, whose times are maxima,
    /// always observes. The note still counts the regular files a window timed by
    /// modification, which is all its wording claims.
    #[test]
    fn an_unobserved_status_change_is_unobserved_on_every_row_but_a_directorys() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("d", EntryKind::Dir, stamped(0, 40, 0)),
            upsert("d/blind.bin", EntryKind::File, stamped(5, 40, 0)),
            upsert("d/blind-link", EntryKind::Symlink, stamped(3, 40, 0)),
            upsert("d/seen-link", EntryKind::Symlink, stamped(3, 40, 60)),
        ]));
        let rows = |selection: Selection| {
            let report = run(&index, &flat(selection));
            let Section::Files { rows, .. } = &report.sections[0] else { panic!("files") };
            let rows: Vec<_> = rows
                .iter()
                .map(|row| (row.path.to_string_lossy().into_owned(), row.changed_ns()))
                .collect();
            (rows, report.notes)
        };
        // Rows name paths with the platform's separator.
        let native =
            |parts: &[&str]| parts.iter().collect::<PathBuf>().to_string_lossy().into_owned();
        let expected = [
            (native(&["d"]), Some(60)),
            (native(&["d", "blind-link"]), None),
            (native(&["d", "blind.bin"]), None),
            (native(&["d", "seen-link"]), Some(60)),
        ];
        // Unfiltered, from every entry; and walked, by a selection that filters nothing.
        for selection in [
            Selection::default(),
            Selection {
                filter: Filter { min_size: Some(0), ..Selection::default().filter },
                ..Selection::default()
            },
        ] {
            assert_eq!(rows(selection.clone()).0, expected, "{selection:?}");
        }
        // Each row's `changed_ns` is what a watch record gives the same entry, but a
        // directory's, which is its subtree's newest.
        for (path, changed) in &expected[1..] {
            let attrs = index.attrs(Path::new(path)).expect("retained");
            assert_eq!(attrs.change_time_ns(), *changed, "{path}");
        }
        let windowed = Selection {
            filter: Filter {
                window: TimeWindow { since: Some(10), before: None },
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        let (_, notes) = rows(windowed);
        assert!(notes.contains(&timed_by_modification_note(1)), "the file alone: {notes:?}");
    }

    /// A filesystem entered at a few other paths names them, so a row labelled by one root
    /// says which other root or mount counted on it as well; past three it counts them
    /// (review F16 on #209).
    #[test]
    fn a_filesystem_entered_at_a_few_other_paths_names_them() {
        let row = |others: &[&str]| crate::query::VolumeRow {
            device: 1,
            root: 0,
            path: PathBuf::new(),
            absolute: PathBuf::from("/srv"),
            also_entered: others.iter().map(|path| (0, PathBuf::from(path))).collect(),
            capacity: None,
            unknown_reason: None,
            counted: crate::query::VolumeCounted::default(),
        };
        let note = |others: &[&str]| also_entered_note(None, &row(others));
        assert_eq!(note(&["a/mnt"]), "note: the filesystem at . was also entered at a/mnt");
        assert_eq!(note(&["a", "b"]), "note: the filesystem at . was also entered at a and b");
        assert_eq!(
            note(&["a", "b", "c"]),
            "note: the filesystem at . was also entered at a, b, and c"
        );
        assert_eq!(
            note(&["a", "b", "c", "d"]),
            "note: the filesystem at . was also entered at 4 other paths"
        );
        // Over several roots, each path is named after its root's label, as a row is: the
        // row `fdu t1 empty --view volumes` labels `empty` names `t1` as well.
        let base = tempfile::tempdir().expect("base");
        let (empty, t1) = (base.path().join("empty"), base.path().join("t1"));
        fs::create_dir(&empty).expect("empty");
        fs::create_dir(&t1).expect("t1");
        let roots = Roots::resolve(&[empty, t1]).expect("disjoint roots");
        let label =
            |root| crate::report_format::volume_path(Some(roots.as_slice()), root, Path::new(""));
        let mut two = row(&[]);
        two.also_entered = vec![(1, PathBuf::new())];
        let note = also_entered_note(Some(roots.as_slice()), &two);
        assert_eq!(
            note,
            format!("note: the filesystem at {} was also entered at {}", label(0), label(1))
        );
        assert!(label(1).ends_with("t1"), "{note}");
    }

    /// A scan that kept only part of the population retained less than the tree, so a
    /// selection that repeats its population narrows nothing, and a note over it names
    /// the scan (review D2 on #209).
    #[test]
    fn coverage_under_a_narrowed_population_names_the_scan() {
        let exclude = Selection {
            filter: Filter { ignored: IgnoredEntries::Exclude, ..Selection::default().filter },
            ..Selection::default()
        };
        assert!(!exclude.narrows(IgnoredEntries::Exclude));
        assert!(exclude.narrows(IgnoredEntries::Include));
        let files = {
            let mut __sel = exclude.clone();
            __sel.filter.kinds = vec![EntryKind::File];
            __sel
        };
        assert!(files.narrows(IgnoredEntries::Exclude));
        let coverage = SelectionCoverage {
            selected: EntryTotals { files: 1, dirs: 0, bytes: 10, allocated: 512 },
            scanned: EntryTotals { files: 4, dirs: 1, bytes: 40, allocated: 2048 },
        };
        let note = |population| {
            coverage
                .note(SizeMetric::Apparent, population, &AxisNames::FLAGS, false)
                .expect("narrowed")
        };
        assert_eq!(note(IgnoredEntries::Include), "note: selected 1 of 4 files, 10 B of 40 B");
        assert_eq!(
            note(IgnoredEntries::Exclude),
            "note: selected 1 of the 4 files an --ignored=exclude scan retained, 10 B of 40 B"
        );
        assert_eq!(
            coverage
                .note(SizeMetric::Apparent, IgnoredEntries::Only, &AxisNames::FIELDS, false)
                .expect("narrowed"),
            "note: selected 1 of the 4 files an ignored=only scan retained, 10 B of 40 B"
        );
    }

    /// A time window that admitted every file keeps its note, saying so, where any other
    /// selection that admitted everything says nothing: a window without `--kind file`
    /// admits a directory whenever anything in it falls inside, and every file beneath
    /// with it, so the root's 100% must not read as an unqualified "written since"
    /// (review D14 on #209).
    #[test]
    fn a_time_window_that_selected_everything_says_so() {
        let totals = |files, bytes| EntryTotals { files, dirs: 1, bytes, allocated: bytes };
        let all = |files, bytes| SelectionCoverage {
            selected: totals(files, bytes),
            scanned: totals(files, bytes),
        };
        let note = |coverage: SelectionCoverage, population, bounded| {
            coverage.note(SizeMetric::Apparent, population, &AxisNames::FLAGS, bounded)
        };
        let two = all(2, 100_352);
        assert_eq!(note(two, IgnoredEntries::Include, false), None, "no window, nothing said");
        assert_eq!(
            note(two, IgnoredEntries::Include, true).as_deref(),
            Some("note: selected all 2 files, 98 KiB")
        );
        assert_eq!(
            note(two, IgnoredEntries::Exclude, true).as_deref(),
            Some("note: selected all the 2 files an --ignored=exclude scan retained, 98 KiB")
        );
        assert_eq!(
            note(all(1, 10), IgnoredEntries::Include, true).as_deref(),
            Some("note: selected the 1 file, 10 B")
        );
        assert_eq!(
            note(all(1, 10), IgnoredEntries::Only, true).as_deref(),
            Some("note: selected the 1 file an --ignored=only scan retained, 10 B")
        );
        assert_eq!(note(all(0, 0), IgnoredEntries::Include, true), None, "nothing to qualify");

        // End to end: a window every file's directory has activity in admits the root, and
        // the report says it selected everything.
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("d", EntryKind::Dir, stamped(0, 5, 5)),
            upsert("d/new.bin", EntryKind::File, stamped(30, 100, 100)),
            upsert("d/old.bin", EntryKind::File, stamped(70, 1, 1)),
        ]));
        let windowed = Selection {
            filter: Filter {
                window: TimeWindow { since: Some(50), before: None },
                size: SizeMetric::Apparent,
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        let report = run(&index, &query(&[ViewSpec::Summary], windowed));
        assert!(
            report.notes.iter().any(|note| note == "note: selected all 2 files, 100 B"),
            "{:?}",
            report.notes
        );
    }

    /// `--sort time` reads the report's clock, newest first or reversed, and a file whose
    /// status change went unobserved sorts by its modification time on the change clock,
    /// among the rest rather than after them.
    #[test]
    fn a_time_sort_reads_the_reports_clock() {
        let index = change_time_sample();
        let sorted = |time, reverse| {
            let selection = Selection {
                filter: Filter {
                    kinds: vec![EntryKind::File],
                    time,
                    ..Selection::default().filter
                },
                sort: Some(SortKey::Time),
                reverse,
                ..Selection::default()
            };
            paths(&files_of(&run(&index, &query(&[ViewSpec::Files], selection))))
        };
        let native =
            |parts: &[&str]| parts.iter().collect::<PathBuf>().to_string_lossy().into_owned();
        let (copy, stale, blind) = (
            native(&["copy", "old.bin"]),
            native(&["stale", "a.txt"]),
            native(&["blind", "b.dat"]),
        );
        let changed = [blind.clone(), copy.clone(), stale.clone()];
        assert_eq!(sorted(TimeBasis::Changed, false), changed);
        assert_eq!(sorted(TimeBasis::Changed, true), [stale.clone(), copy.clone(), blind.clone()]);
        assert_eq!(
            sorted(TimeBasis::Modified, false),
            [blind.clone(), stale.clone(), copy.clone()]
        );
        assert_eq!(sorted(TimeBasis::Modified, true), [copy, stale, blind]);
    }

    /// Beside a view a time sort orders, rows that carry no time keep size order, and a
    /// note says so rather than leave the reader to take that order as a time's; with no
    /// time sort, or none of those rows, there is nothing to say. `--reverse` reverses
    /// every sorted view, those rows included, and the note says that too.
    #[test]
    fn rows_without_a_time_keep_size_order_under_a_time_sort_and_say_so() {
        let index = change_time_sample();
        let read = |views: &[ViewSpec], sort, reverse| {
            let selection = Selection {
                filter: Filter { kinds: vec![EntryKind::File], ..Selection::default().filter },
                sort,
                reverse,
                ..Selection::default()
            };
            run(&index, &query(views, selection))
        };
        let extensions = |report: &Report| {
            report
                .sections
                .iter()
                .find_map(|section| match section {
                    Section::Extensions { rows, .. } => {
                        Some(rows.iter().map(|row| row.extension.clone()).collect::<Vec<_>>())
                    }
                    _ => None,
                })
                .expect("an extensions section")
        };
        let both = read(&[ViewSpec::Files, ViewSpec::Extensions], Some(SortKey::Time), false);
        assert_eq!(extensions(&both), [".bin", ".dat", ".txt"]);
        let note = "note: extension rows carry no time, so they keep size order";
        assert!(both.notes.iter().any(|line| line == note), "{:?}", both.notes);
        let reversed = read(&[ViewSpec::Files, ViewSpec::Extensions], Some(SortKey::Time), true);
        assert_eq!(extensions(&reversed), [".txt", ".dat", ".bin"], "smallest first");
        let note = "note: extension rows carry no time, so they keep size order, reversed";
        assert!(reversed.notes.iter().any(|line| line == note), "{:?}", reversed.notes);
        for (views, sort, reverse) in [
            (&[ViewSpec::Files, ViewSpec::Extensions][..], Some(SortKey::Size), false),
            (&[ViewSpec::Files, ViewSpec::Extensions][..], Some(SortKey::Size), true),
            (&[ViewSpec::Files, ViewSpec::Summary][..], Some(SortKey::Time), false),
            (&[ViewSpec::Files, ViewSpec::Summary][..], Some(SortKey::Time), true),
        ] {
            let report = read(views, sort, reverse);
            assert!(!report.notes.iter().any(|line| line.contains("carry no time")));
        }
        let timed = Selection { sort: Some(SortKey::Time), ..Selection::default() };
        let grouped = query(&[ViewSpec::Types, ViewSpec::Extensions, ViewSpec::Families], timed);
        assert_eq!(
            timeless_rows_note(&grouped).as_deref(),
            Some("note: type, extension, and family rows carry no time, so they keep size order")
        );
        let timed = Selection { sort: Some(SortKey::Time), ..Selection::default() };
        let grouped = query(&[ViewSpec::Tree, ViewSpec::Languages, ViewSpec::Documents], timed);
        assert_eq!(
            timeless_rows_note(&grouped).as_deref(),
            Some("note: language and document rows carry no time, so they keep size order")
        );
        let timed = Selection { sort: Some(SortKey::Time), reverse: true, ..Selection::default() };
        let grouped = query(&[ViewSpec::Tree, ViewSpec::Types, ViewSpec::Documents], timed);
        assert_eq!(
            timeless_rows_note(&grouped).as_deref(),
            Some("note: type and document rows carry no time, so they keep size order, reversed")
        );
    }

    /// A legacy unscoped partial marker carries no authoritative child-list evidence,
    /// so no directory row can claim completeness. Scoped scan failures preserve healthy
    /// siblings, as the public partial-directory integration test proves.
    #[test]
    fn an_unscoped_partial_marker_marks_every_directory_row_incomplete() {
        let directories = |index: &Index| {
            files_of(&run(
                index,
                &flat(Selection {
                    filter: Filter { kinds: vec![EntryKind::Dir], ..Selection::default().filter },
                    ..Selection::default()
                }),
            ))
        };
        let mut partial = sample();
        partial.set_initial_freshness(false);
        let rows = directories(&partial);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.complete == Some(false) && row.age_ns.is_none()));
        let mut complete = sample();
        complete.set_initial_freshness(true);
        let rows = directories(&complete);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.complete == Some(true) && row.age_ns.is_some()));
    }

    /// While an opened root is discovering, a directory is complete exactly when
    /// discovery has listed it, so a report served mid-discovery marks the rest.
    #[test]
    fn an_opened_root_marks_a_directory_complete_only_once_discovery_listed_it() {
        let handle = crate::index::IndexHandle::new(Index::new("/root"));
        handle
            .transition_discovery(crate::index::DiscoveryTransition::Begin)
            .expect("begin discovery");
        handle
            .apply(&Observation::new(vec![
                upsert("known", EntryKind::Dir, attrs(0, 5)),
                upsert("pending", EntryKind::Dir, attrs(0, 5)),
            ]))
            .expect("seed directories");
        handle
            .apply_discovery(
                &Observation::new(Vec::new()),
                crate::index::DiscoveryCommit {
                    directory_complete: Some(PathBuf::from("known")),
                    transition: None,
                },
            )
            .expect("list one directory");
        let completeness = handle
            .read_with(|index| {
                files_of(&run(
                    index,
                    &flat(Selection {
                        filter: Filter {
                            kinds: vec![EntryKind::Dir],
                            ..Selection::default().filter
                        },
                        ..Selection::default()
                    }),
                ))
                .into_iter()
                .map(|row| (row.path.to_string_lossy().into_owned(), row.complete))
                .collect::<BTreeMap<_, _>>()
            })
            .expect("read");
        assert_eq!(
            completeness,
            BTreeMap::from([
                ("known".to_string(), Some(true)),
                ("pending".to_string(), Some(false))
            ])
        );
    }

    #[test]
    fn a_filtered_tree_keeps_empty_matches_and_only_folds_visible_directories() {
        let mut index = sample();
        index
            .apply(&Observation::new(vec![upsert("src/empty", EntryKind::Dir, Attrs::default())]))
            .expect("apply");
        let selection = Selection {
            filter: Filter { include: vec![pattern("empty")], ..Selection::default().filter },
            depth: Some(Bound::All),
            min_share: Some(ShareThreshold::parse("0%").expect("valid share")),
            ..Selection::default()
        };
        let root = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));
        assert_eq!(root.children.len(), 1);
        assert_eq!(root.children[0].name, "src");
        assert_eq!(root.children[0].children[0].name, "empty");
        let selection = Selection {
            filter: Filter { include: vec![pattern("notes.txt")], ..Selection::default().filter },
            depth: Some(Bound::Limit(0)),
            min_share: Some(ShareThreshold::parse("0%").expect("valid share")),
            ..Selection::default()
        };
        let root = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));
        assert!(root.truncated, "a file leaf is hidden by depth zero");
        assert_eq!(root.bytes, 7);
    }

    /// One tree row's activity, on the one value [`alike`] reads, completeness, and age.
    type RowAge = (Option<i64>, Option<bool>, Option<i128>);

    /// Every row of a tree by path, with its [`RowAge`].
    fn ages_of(root: &TreeNode) -> BTreeMap<PathBuf, RowAge> {
        let mut rows = BTreeMap::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            rows.insert(node.path.clone(), (node.time.map(alike), node.complete, node.age_ns));
            stack.extend(node.children.iter());
        }
        rows
    }

    /// Every bound lifted, so a tree shows every row its selection counts.
    fn whole(selection: Selection) -> Selection {
        Selection {
            depth: Some(Bound::All),
            breadth: Some(Bound::All),
            limit: Some(Bound::All),
            min_share: Some(ShareThreshold::parse("0%").expect("share")),
            ..selection
        }
    }

    /// The sample with a directory and a symlink newer than any file, an empty directory,
    /// and an other entry, beside directories whose own times are older than their files.
    fn active_sample() -> Index {
        let mut index = sample();
        index.apply_ok(&Observation::new(vec![
            upsert("src", EntryKind::Dir, attrs(0, 3)),
            upsert("docs", EntryKind::Dir, attrs(0, 4)),
            upsert("src/deep", EntryKind::Dir, attrs(0, 6)),
            upsert("src/empty", EntryKind::Dir, attrs(0, 60)),
            upsert("docs/link", EntryKind::Symlink, attrs(9, 70)),
            upsert("fifo", EntryKind::Other, attrs(0, 80)),
        ]));
        index.set_initial_freshness(true);
        index
    }

    /// A tree row's age is the newest time among the entries it counts, of any kind and
    /// its own included, measured from the request's instant; the root's own time never
    /// counts. Under a selection that admits everything it is the list row's for the same
    /// directory, and the unfiltered pass and the walk agree on it.
    #[test]
    fn tree_rows_age_their_counted_activity_as_list_rows_do() {
        let index = active_sample();
        let joined = |parts: &[&str]| parts.iter().collect::<PathBuf>();
        let expected = BTreeMap::from([
            (PathBuf::new(), (Some(80), Some(true), Some(-80))),
            (joined(&["src"]), (Some(60), Some(true), Some(-60))),
            (joined(&["src", "deep"]), (Some(40), Some(true), Some(-40))),
            (joined(&["src", "empty"]), (Some(60), Some(true), Some(-60))),
            (joined(&["docs"]), (Some(70), Some(true), Some(-70))),
            (joined(&["notes.txt"]), (Some(5), None, Some(-5))),
            (joined(&["src", "main.rs"]), (Some(10), None, Some(-10))),
            (joined(&["src", "lib.rs"]), (Some(20), None, Some(-20))),
            (joined(&["src", "deep", "nested.rs"]), (Some(40), None, Some(-40))),
            (joined(&["docs", "guide.md"]), (Some(30), None, Some(-30))),
        ]);
        let unfiltered =
            tree_of(&run(&index, &query(&[ViewSpec::Tree], whole(Selection::default()))));
        assert_eq!(ages_of(&unfiltered), expected);
        // A flat files view beside the tree takes the walk, which must agree.
        let walked =
            run(&index, &query(&[ViewSpec::Tree, ViewSpec::Files], whole(Selection::default())));
        assert_eq!(ages_of(&tree_of(&walked)), expected);
        // The list row of each directory carries the same time.
        for row in files_of(&run(
            &index,
            &flat(Selection {
                filter: Filter { kinds: vec![EntryKind::Dir], ..Selection::default().filter },
                ..Selection::default()
            }),
        )) {
            assert_eq!(expected[&row.path].0, Some(alike(row.times)), "{}", row.path.display());
        }
        // `newest_file` keeps its files-only meaning.
        assert_eq!(unfiltered.newest_file.map(alike), Some(40));
        // A root's own time is not activity: an empty root counts nothing and has no age.
        let mut empty = Index::new("/empty");
        empty.set_initial_freshness(true);
        let root = tree_of(&run(&empty, &query(&[ViewSpec::Tree], Selection::default())));
        assert_eq!((root.time, root.complete, root.age_ns), (None, Some(true), None));
    }

    /// Under a filter a row ages what it counts: `--kind file` counts no directory's own
    /// time, a window leaves its newest entries out, and a row that counts nothing has no
    /// age at all.
    #[test]
    fn a_filtered_tree_row_ages_only_what_its_selection_counts() {
        let index = active_sample();
        let files = tree_of(&run(
            &index,
            &query(
                &[ViewSpec::Tree],
                whole(Selection {
                    filter: Filter { kinds: vec![EntryKind::File], ..Selection::default().filter },
                    ..Selection::default()
                }),
            ),
        ));
        let rows = ages_of(&files);
        assert_eq!(rows[Path::new("")].0, Some(40), "the newest file, not the fifo");
        assert_eq!(rows[Path::new("src")].0, Some(40), "not src/empty's own time");
        assert_eq!(rows[Path::new("docs")].0, Some(30), "not the symlink");
        assert!(!rows.contains_key(Path::new("src/empty")), "an empty directory counts nothing");

        let older = tree_of(&run(
            &index,
            &query(
                &[ViewSpec::Tree],
                whole(Selection {
                    filter: Filter {
                        window: TimeWindow { since: None, before: Some(25) },
                        ..Selection::default().filter
                    },
                    ..Selection::default()
                }),
            ),
        ));
        assert_eq!(older.time.map(alike), Some(20), "src/lib.rs is the newest entry before 25");
        assert_eq!(older.age_ns, Some(-20));

        let nothing = tree_of(&run(
            &index,
            &query(
                &[ViewSpec::Tree],
                whole(Selection {
                    filter: Filter {
                        include: vec![pattern("absent")],
                        ..Selection::default().filter
                    },
                    ..Selection::default()
                }),
            ),
        ));
        assert_eq!((nothing.time, nothing.complete, nothing.age_ns), (None, Some(true), None));
    }

    /// An incomplete subtree keeps its lower-bound activity and has no age; a time after
    /// the reference is a negative age; and `--sort time` orders by the activity the age
    /// column shows, so a directory whose newest entry is a symlink sorts by it.
    #[test]
    fn tree_ages_are_unknown_when_incomplete_and_sort_by_activity() {
        let mut bounded = Index::new_with_scope(
            "/root",
            crate::ScanScope { max_depth: Some(2), ..crate::ScanScope::default() },
        );
        bounded.apply_ok(&Observation::new(vec![
            upsert("env", EntryKind::Dir, attrs(0, 5)),
            upsert("env/lib", EntryKind::Dir, attrs(0, 7)),
            upsert("env/a.bin", EntryKind::File, attrs(100, 40)),
            upsert("docs", EntryKind::Dir, attrs(0, 5)),
            upsert("docs/guide.md", EntryKind::File, attrs(30, 50)),
        ]));
        bounded.set_initial_freshness(true);
        for views in [&[ViewSpec::Tree][..], &[ViewSpec::Tree, ViewSpec::Files]] {
            let rows =
                ages_of(&tree_of(&run(&bounded, &query(views, whole(Selection::default())))));
            assert_eq!(rows[Path::new("")], (Some(50), Some(false), None), "{views:?}");
            assert_eq!(rows[Path::new("env")], (Some(40), Some(false), None), "{views:?}");
            assert_eq!(rows[Path::new("docs")], (Some(50), Some(true), Some(-50)), "{views:?}");
        }

        let index = active_sample();
        let mut request = crate::test_support::read_of(
            &index,
            query(&[ViewSpec::Tree], whole(Selection::default())),
        );
        // A `SystemTime` is 100 ns apart on Windows, so the reference sits on a multiple of
        // that: a finer one would be truncated to an earlier instant there.
        request.now = UNIX_EPOCH;
        let root = tree_of(&report(&index, &request, generated_at(), None).expect("report"));
        assert_eq!(ages_of(&root)[Path::new("docs")].2, Some(-70), "70 is after the epoch");

        let by_activity = tree_of(&run(
            &index,
            &query(
                &[ViewSpec::Tree],
                whole(Selection { sort: Some(SortKey::Time), ..Selection::default() }),
            ),
        ));
        assert_eq!(
            by_activity.children.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["docs", "src", "notes.txt"],
            "docs's symlink (70) is newer than anything in src (60)"
        );
    }

    #[test]
    fn the_undocumented_docs_view_alias_is_rejected() {
        assert_eq!(
            ViewSpec::parse("documents").expect("the canonical view name parses"),
            ViewSpec::Documents
        );
        assert_eq!(
            ViewSpec::parse("docs").expect_err("an unreleased alias must not become a contract"),
            format!("expected one of {}", ViewSpec::vocabulary())
        );
    }

    #[test]
    fn code_analysis_defaults_to_code_overview_and_keeps_document_projection() {
        assert_eq!(
            ViewSpec::resolve(None, AnalysisSet::NONE.with_code(), "view").expect("default").0,
            vec![ViewSpec::Code]
        );
        assert_eq!(
            ViewSpec::resolve(None, AnalysisSet::ALL, "view").expect("combined default").0,
            vec![ViewSpec::Code, ViewSpec::Documents]
        );
        assert_eq!(
            ViewSpec::resolve(Some("files"), AnalysisSet::ALL, "view").expect("explicit").0,
            vec![ViewSpec::Files]
        );
    }

    /// The two directions between views and analyzers are one table read both ways: a view
    /// that implies an analyzer set is the view that set defaults to, so `--view code` and
    /// `--analyze code` cannot come to mean different reports.
    #[test]
    fn a_view_implies_exactly_the_analyzers_that_choose_it() {
        for &view in ViewSpec::ALL {
            let implied = view.implies();
            match view {
                ViewSpec::Code | ViewSpec::Documents => {
                    assert!(implied.is_enabled(), "{view:?} has no metadata meaning");
                    assert_eq!(ViewSpec::default_for(implied), view, "{view:?}");
                }
                _ => assert_eq!(implied, AnalysisSet::NONE, "{view:?} has a metadata meaning"),
            }
        }
        assert_eq!(ViewSpec::Code.implies(), AnalysisSet::CODE_ONLY);
        assert_eq!(ViewSpec::Documents.implies(), AnalysisSet::WORDS_ONLY);
    }

    /// The list grammar parses before any analyzer is known, and only named views imply:
    /// `full` is the metadata digest and the default is chosen by the analyzers.
    #[test]
    fn only_named_content_views_imply_analysis() {
        let implied = |spec| ViewList::parse(spec).expect("parses").implies();
        assert_eq!(implied(Some("code")), AnalysisSet::CODE_ONLY);
        assert_eq!(implied(Some("documents")), AnalysisSet::WORDS_ONLY);
        assert_eq!(implied(Some("tree,code,documents")), AnalysisSet::ALL);
        for spec in [None, Some("full"), Some("languages"), Some("types,families,summary")] {
            assert_eq!(implied(spec), AnalysisSet::NONE, "{spec:?}");
        }
        assert_eq!(
            ViewList::parse(Some("summary,documents,code")).expect("parses").implying(),
            [ViewSpec::Documents, ViewSpec::Code],
            "the caller's order"
        );
    }

    /// `full` keeps a view exactly when the analyzers include what it implies, the test a
    /// read applies to a view its caller named.
    #[test]
    fn full_keeps_a_view_only_when_its_analyzers_ran() {
        let omitted = |content| ViewSpec::full_report(content).1;
        assert_eq!(omitted(AnalysisSet::NONE), [ViewSpec::Code, ViewSpec::Documents]);
        assert_eq!(omitted(AnalysisSet::LINES_ONLY), [ViewSpec::Code, ViewSpec::Documents]);
        assert_eq!(omitted(AnalysisSet::CODE_ONLY), [ViewSpec::Documents]);
        assert_eq!(omitted(AnalysisSet::WORDS_ONLY), [ViewSpec::Code]);
        assert_eq!(omitted(AnalysisSet::ALL), Vec::<crate::query::ViewSpec>::new());
    }

    fn generated_at() -> std::time::SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_001)
    }

    fn run(index: &Index, query: &Query) -> Report {
        let report = report(
            index,
            &crate::test_support::read_of(index, query.clone()),
            generated_at(),
            None,
        )
        .expect("the query is answerable over this index");
        assert_incomplete_rows_are_found(&report, query);
        report
    }

    /// Holds a report's trees to what [`shows_incomplete_row_below_share`] rests on when
    /// it descends only below incomplete rows. Completeness rises, so no row listed in
    /// full has an incomplete row beneath it; and so the note is there exactly when a
    /// reading of every row finds one kept by exception. Every tree a test here builds
    /// through [`run`] or [`run_roots`] passes through this, whatever the test is about,
    /// so a change to how a tree measures completeness cannot quietly unsettle the
    /// pruning.
    fn assert_incomplete_rows_are_found(report: &Report, query: &Query) {
        let threshold = query.min_share_for();
        let size = |bytes: u64, allocated: u64| match query.selection.filter.size {
            SizeMetric::Apparent => bytes,
            SizeMetric::Allocated => allocated,
        };
        let mut kept = false;
        for section in &report.sections {
            let Section::Tree { root, roots, .. } = section else { continue };
            let (grand, mut rows): (u64, Vec<&TreeNode>) = match (root, roots) {
                (Some(root), _) => (size(root.bytes, root.allocated), vec![&**root]),
                (None, Some(roots)) => (
                    roots.total.map_or(0, |total| size(total.bytes, total.allocated)),
                    roots.trees.iter().map(|tree| &tree.tree).collect(),
                ),
                (None, None) => continue,
            };
            while let Some(parent) = rows.pop() {
                for row in &parent.children {
                    assert!(
                        !(parent.complete == Some(true) && row.complete == Some(false)),
                        "`{}` is listed in full and holds the incomplete `{}`",
                        parent.path.display(),
                        row.path.display()
                    );
                    let value = size(row.bytes, row.allocated);
                    kept |= ShareDecision::of(&threshold, value, grand, row.complete)
                        == ShareDecision::KeptIncomplete;
                    rows.push(row);
                }
            }
        }
        assert_eq!(
            report.notes.iter().any(|note| note == INCOMPLETE_ROW_NOTE),
            kept,
            "the note must agree with a reading of every row"
        );
    }

    fn query(views: &[ViewSpec], selection: Selection) -> Query {
        Query { selection, views: views.to_vec(), ..Query::default() }
    }

    /// A flat List: the projection whose rows carry subtree metrics and completeness.
    fn flat(selection: Selection) -> Query {
        Query {
            selection,
            views: vec![ViewSpec::List],
            format: crate::report_format::Format::Paths,
            ..Query::default()
        }
    }

    fn pattern(source: &str) -> Pattern {
        Pattern::parse(source).expect("pattern compiles")
    }

    fn summary_of(report: &Report) -> SummaryRow {
        match report.sections.first().expect("a section") {
            Section::Summary(row) => *row,
            other => panic!("expected a summary, got {other:?}"),
        }
    }

    fn files_of(report: &Report) -> Vec<FileRow> {
        match report.sections.first().expect("a section") {
            Section::Files { rows, .. } => rows.clone(),
            other => panic!("expected files, got {other:?}"),
        }
    }

    fn types_of(report: &Report) -> Vec<TypeRow> {
        match report.sections.first().expect("a section") {
            Section::Extensions { rows, .. } => rows.clone(),
            other => panic!("expected types, got {other:?}"),
        }
    }

    fn tree_of(report: &Report) -> TreeNode {
        match report.sections.first().expect("a section") {
            Section::Tree { root: Some(node), .. } => (**node).clone(),
            other => panic!("expected a tree, got {other:?}"),
        }
    }

    #[test]
    fn an_unfiltered_summary_matches_the_precomputed_rollup() {
        let index = sample();
        let row = summary_of(&run(&index, &query(&[ViewSpec::Summary], Selection::default())));
        assert_eq!(row.files, 5);
        assert_eq!(row.dirs, 3);
        assert_eq!(row.bytes, 657);
        assert_eq!(row.newest_file.map(alike), Some(40));
    }

    #[test]
    fn the_two_tiers_agree_on_the_same_question() {
        // The load-bearing property: reading pre-computed roll-ups and re-aggregating a
        // filtered walk must answer identically when the filter admits everything.
        let index = sample();
        let fast = summary_of(&run(&index, &query(&[ViewSpec::Summary], Selection::default())));

        // A filter that excludes nothing still forces the traversal tier.
        let admits_everything = Selection {
            filter: Filter { min_size: Some(0), ..Selection::default().filter },
            ..Selection::default()
        };
        assert!(!admits_everything.is_unfiltered());
        let slow = summary_of(&run(&index, &query(&[ViewSpec::Summary], admits_everything)));

        // `dirs` belongs in this comparison like every other tally. It used to be left
        // out because the two tiers genuinely disagreed: the traversal tier counted every
        // directory it descended into, so a filter admitting everything was the only
        // filter the two tiers could agree under.
        assert_eq!(
            (fast.files, fast.dirs, fast.bytes, fast.allocated, fast.newest_file),
            (slow.files, slow.dirs, slow.bytes, slow.allocated, slow.newest_file)
        );
    }

    #[test]
    fn extension_rows_account_for_every_file_in_both_tiers() {
        // The rows are a partition of the tree, not a selection from it, so they have to
        // sum to what the summary reports. They did not: a name with no extension was
        // dropped from the roll-up rather than bucketed, so a 657-byte tree came back as
        // rows totalling less and nothing in the output said which files were missing.
        let mut index = sample();
        index
            .apply(&Observation::new(vec![
                upsert("Makefile", EntryKind::File, attrs(28, 50)),
                upsert(".gitignore", EntryKind::File, attrs(11, 51)),
            ]))
            .expect("apply");

        // Both tiers: unfiltered reads the pre-computed roll-up, and any filter at all
        // forces the traversal to re-aggregate. They are separate code paths.
        for selection in [
            Selection::default(),
            Selection {
                filter: Filter { min_size: Some(0), ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { kinds: vec![EntryKind::File], ..Selection::default().filter },
                ..Selection::default()
            },
        ] {
            let rows = types_of(&run(&index, &query(&[ViewSpec::Extensions], selection.clone())));
            let summary = summary_of(&run(&index, &query(&[ViewSpec::Summary], selection.clone())));
            assert_eq!(
                rows.iter().map(|row| row.bytes).sum::<u64>(),
                summary.bytes,
                "bytes unaccounted for under {selection:?}: {rows:?}"
            );
            assert_eq!(
                rows.iter().map(|row| row.files).sum::<u64>(),
                summary.files,
                "files unaccounted for under {selection:?}: {rows:?}"
            );
        }
    }

    #[test]
    fn names_without_an_extension_share_one_bucket() {
        // `Makefile` and `.gitignore` have nothing in common as names, and inventing a
        // row per such name would turn the view into a file listing. One bucket keeps it
        // a roll-up while still accounting for the bytes.
        let mut index = sample();
        index
            .apply(&Observation::new(vec![
                upsert("Makefile", EntryKind::File, attrs(28, 50)),
                upsert(".gitignore", EntryKind::File, attrs(11, 51)),
            ]))
            .expect("apply");

        let rows = types_of(&run(&index, &query(&[ViewSpec::Extensions], Selection::default())));
        let bucket = rows
            .iter()
            .find(|row| row.extension == crate::classify::NO_EXTENSION)
            .expect("a bucket for the extension-less names");
        assert_eq!(bucket.files, 2);
        assert_eq!(bucket.bytes, 39);
        // And it never swallows a name that does have one.
        assert!(rows.iter().any(|row| row.extension == ".rs"), "{rows:?}");
    }

    #[test]
    fn a_summary_counts_the_union_of_listed_entries_and_directory_contents() {
        // One query must not give two answers. The directory tally is folded from the
        // walk while the files view is filtered entry by entry, so they are two paths to
        // the same number and drifted apart: `--kind file` answered "5 files, 3
        // directories" while the files view under the same selection listed no directory
        // at all.
        let index = sample();
        for selection in [
            Selection {
                filter: Filter { kinds: vec![EntryKind::File], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { kinds: vec![EntryKind::Dir], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { include: vec![pattern("*.rs")], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { exclude: vec![pattern("docs")], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { min_size: Some(1_000_000), ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { min_size: Some(0), ..Selection::default().filter },
                ..Selection::default()
            },
        ] {
            let summary = summary_of(&run(&index, &query(&[ViewSpec::Summary], selection.clone())));
            let listed = files_of(&run(&index, &query(&[ViewSpec::Files], selection.clone())));
            let dirs = listed.iter().filter(|row| row.kind == EntryKind::Dir).count() as u64;
            let files = every_entry(index.view(), false)
                .iter()
                .filter(|entry| {
                    entry.kind == EntryKind::File
                        && listed.iter().any(|row| {
                            entry.path == row.path
                                || (row.kind == EntryKind::Dir && entry.path.starts_with(&row.path))
                        })
                })
                .count() as u64;
            assert_eq!(summary.dirs, dirs, "directory counts disagree under {selection:?}");
            assert_eq!(summary.files, files, "file counts disagree under {selection:?}");
        }
    }

    #[test]
    fn a_rejected_directory_is_still_descended_into() {
        // Filtering a directory out of the tally must not filter out what is under it:
        // `--kind file` reports no directories and every file, at every depth.
        let index = sample();
        let selection = Selection {
            filter: Filter { kinds: vec![EntryKind::File], ..Selection::default().filter },
            ..Selection::default()
        };
        let row = summary_of(&run(&index, &query(&[ViewSpec::Summary], selection)));
        assert_eq!(row.dirs, 0, "no directory was admitted");
        assert_eq!(row.files, 5, "including src/deep/nested.rs, two levels down");
        assert_eq!(row.bytes, 657, "and its bytes");
    }

    #[test]
    fn nested_directory_counts_roll_up_through_every_level() {
        // The tally is taken in the pre-order pass and folded in the post-order one, so a
        // directory admitted three levels down has to reach the root through both.
        let index = sample();
        let selection = Selection {
            filter: Filter { kinds: vec![EntryKind::Dir], ..Selection::default().filter },
            ..Selection::default()
        };
        let root = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));
        assert_eq!(root.dirs, 3, "src, src/deep, and docs");
        assert_eq!(root.files, 4, "matching directories cover their regular files");
        let src = root.children.iter().find(|node| node.name == "src").expect("src");
        assert_eq!(src.dirs, 1, "src/deep, counted for src as well as for the root");
    }

    #[test]
    fn selection_narrows_a_summary_to_what_it_admits() {
        let index = sample();
        let selection = Selection {
            filter: Filter { include: vec![pattern("*.rs")], ..Selection::default().filter },
            ..Selection::default()
        };
        let row = summary_of(&run(&index, &query(&[ViewSpec::Summary], selection)));
        assert_eq!(row.files, 3, "three .rs files");
        assert_eq!(row.bytes, 350);
    }

    #[test]
    fn a_files_view_lists_matching_entries_in_name_order_by_default() {
        let index = sample();
        let selection = Selection {
            filter: Filter { include: vec![pattern("*.rs")], ..Selection::default().filter },
            ..Selection::default()
        };
        let rows = files_of(&run(&index, &query(&[ViewSpec::Files], selection)));
        // Built from components so the expectation carries the native separator: a
        // literal "src/main.rs" passes on Unix and fails on Windows for a reason that
        // has nothing to do with the view under test.
        let paths: Vec<PathBuf> = rows.iter().map(|row| row.path.clone()).collect();
        let expected: Vec<PathBuf> = [["src", "deep", "nested.rs"].iter().collect::<PathBuf>()]
            .into_iter()
            .chain([["src", "lib.rs"].iter().collect::<PathBuf>()])
            .chain([["src", "main.rs"].iter().collect::<PathBuf>()])
            .collect();
        assert_eq!(paths, expected);
    }

    #[test]
    fn sorting_and_limiting_compose_without_a_dedicated_view() {
        // "Largest files" is not a view; it is files plus sort plus limit.
        let index = sample();
        // Apparent, because the sample's allocated sizes round to 512-byte blocks and tie.
        let selection = Selection {
            filter: Filter {
                kinds: vec![EntryKind::File],
                size: SizeMetric::Apparent,
                ..Selection::default().filter
            },
            sort: Some(SortKey::Size),
            limit: Some(Bound::Limit(2)),
            ..Selection::default()
        };
        let rows = files_of(&run(&index, &query(&[ViewSpec::Files], selection)));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].bytes, 300, "largest first");
        assert_eq!(rows[1].bytes, 200);
    }

    #[test]
    fn reverse_flips_whatever_order_is_in_effect() {
        let index = sample();
        let selection = Selection {
            filter: Filter {
                kinds: vec![EntryKind::File],
                size: SizeMetric::Apparent,
                ..Selection::default().filter
            },
            sort: Some(SortKey::Size),
            reverse: true,
            ..Selection::default()
        };
        let rows = files_of(&run(&index, &query(&[ViewSpec::Files], selection)));
        assert_eq!(rows[0].bytes, 7, "smallest first once reversed");
    }

    #[test]
    fn a_window_selects_by_time() {
        let index = sample();
        let selection = Selection {
            filter: Filter {
                kinds: vec![EntryKind::File],
                window: TimeWindow { since: Some(20), before: Some(40) },
                ..Selection::default().filter
            },
            sort: Some(SortKey::Time),
            ..Selection::default()
        };
        let rows = files_of(&run(&index, &query(&[ViewSpec::Files], selection)));
        let mut times: Vec<i64> = rows.iter().map(|row| alike(row.times)).collect();
        times.sort_unstable();
        assert_eq!(times, vec![20, 30], "inclusive start, exclusive end");
    }

    #[test]
    fn a_types_view_reports_both_size_metrics_per_extension() {
        let index = sample();
        let rows = types_of(&run(&index, &query(&[ViewSpec::Extensions], Selection::default())));
        let rs = rows.iter().find(|row| row.extension == ".rs").expect(".rs present");
        assert_eq!((rs.files, rs.bytes), (3, 350));
        assert_eq!(rs.allocated, 1536, "three files, one 512-byte block each");
        // Size-ranked by default: .rs (350) then .md (300) then .txt (7).
        let order: Vec<&str> = rows.iter().map(|row| row.extension.as_str()).collect();
        assert_eq!(order, vec![".rs", ".md", ".txt"]);
    }

    #[test]
    fn a_tree_view_reports_directories_with_their_subtree_totals() {
        let index = sample();
        let tree = tree_of(&run(&index, &query(&[ViewSpec::Tree], Selection::default())));
        assert_eq!(tree.name, ".");
        assert_eq!(tree.bytes, 657);
        // Size-ranked children: src (350) before docs (300).
        let names: Vec<&str> = tree.children.iter().map(|child| child.name.as_str()).collect();
        assert_eq!(names, vec!["src", "docs", "notes.txt"]);
        let src = &tree.children[0];
        assert_eq!(src.bytes, 350);
        let nested: Vec<&str> = src.children.iter().map(|child| child.name.as_str()).collect();
        assert!(nested.contains(&"deep"));
    }

    #[test]
    fn depth_zero_keeps_dus_meaning_of_root_totals_only() {
        let index = sample();
        let selection = Selection { depth: Some(Bound::Limit(0)), ..Selection::default() };
        let tree = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));
        assert_eq!(tree.bytes, 657, "totals still cover the whole tree");
        assert!(tree.children.is_empty(), "but nothing below the root is listed");
        assert!(tree.truncated, "and the report says so rather than implying emptiness");
    }

    /// A view `full` had to drop is named on the report, so every surface says so.
    ///
    /// This lived in the CLI, which meant a caller reaching the same wall through the
    /// library got a report quietly missing a section and no way to learn why (fdu-x8u6).
    #[test]
    fn a_dropped_view_is_named_on_the_report_rather_than_by_one_surface() {
        let (selected, omitted) = ViewSpec::resolve(Some("full"), AnalysisSet::NONE, "view")
            .expect("full resolves without analyzers");
        assert!(omitted.contains(&ViewSpec::Code));
        assert!(omitted.contains(&ViewSpec::Documents));

        let query = Query { views: selected, omitted_views: omitted, ..Query::default() };
        let (notes, tips) =
            display_notes(&query, AnalysisSet::NONE, &ControlCoverage::NotObserved, None);
        assert_eq!(notes, ["note: full omits code, documents without analysis"]);
        assert_eq!(tips, ["tip: include them: analyze all"]);

        // Nothing dropped, nothing said.
        let (selected, omitted) = ViewSpec::resolve(Some("full"), AnalysisSet::ALL, "view")
            .expect("full resolves with analyzers");
        assert!(omitted.is_empty(), "every view is answerable with analysis enabled");
        let query = Query { views: selected, omitted_views: omitted, ..Query::default() };
        assert_eq!(
            display_notes(&query, AnalysisSet::ALL, &ControlCoverage::NotObserved, None).0,
            Vec::<String>::new()
        );
    }

    /// `full` implies nothing, so under one analyzer it drops the view that needs the
    /// other. The note names the analyzer that is missing, and the tip names the one value
    /// that keeps what ran and adds what is missing -- naming only the missing analyzer
    /// would be a command that loses the one already chosen.
    #[test]
    fn full_names_the_missing_analyzer_and_a_value_that_keeps_the_present_one() {
        for (content, omitted, note) in [
            (
                AnalysisSet::LINES_ONLY,
                "code, documents",
                "note: full omits code, documents without code and words analysis",
            ),
            (
                AnalysisSet::CODE_ONLY,
                "documents",
                "note: full omits documents without words analysis",
            ),
            (AnalysisSet::WORDS_ONLY, "code", "note: full omits code without code analysis"),
        ] {
            let (selected, dropped) =
                ViewSpec::resolve(Some("full"), content, "view").expect("full resolves");
            let labels: Vec<&str> = dropped.iter().map(|view| view.label()).collect();
            assert_eq!(labels.join(", "), omitted, "{content:?}");
            let query = Query {
                views: selected,
                omitted_views: dropped,
                axes: &AxisNames::FLAGS,
                ..Query::default()
            };
            let (notes, tips) = display_notes(&query, content, &ControlCoverage::NotObserved, None);
            assert_eq!(notes, [note], "{content:?}");
            assert_eq!(tips, ["tip: include them: --analyze all"], "{content:?}");
        }
    }

    /// Analysis no selected view displays is named with the views where it would show:
    /// the default for the analyzers, which is the view each implies.
    #[test]
    fn analysis_no_view_shows_names_the_view_that_would_show_it() {
        for (content, views, note, tip) in [
            (
                AnalysisSet::CODE_ONLY,
                vec![ViewSpec::Summary],
                "note: code analysis not shown by summary",
                "tip: show it: --view code",
            ),
            (
                AnalysisSet::ALL,
                vec![ViewSpec::Tree],
                "note: code and words analysis not shown by tree",
                "tip: show it: --view code,documents",
            ),
            (
                AnalysisSet::LINES_ONLY,
                vec![ViewSpec::Summary, ViewSpec::Files],
                "note: lines analysis not shown by summary, files",
                "tip: show it: --view families",
            ),
            (
                AnalysisSet::WORDS_ONLY,
                vec![ViewSpec::List],
                "note: words analysis not shown by list",
                "tip: show it: --view documents",
            ),
        ] {
            let query = Query { views, axes: &AxisNames::FLAGS, ..Query::default() };
            let (notes, tips) = display_notes(&query, content, &ControlCoverage::NotObserved, None);
            assert_eq!((notes, tips), (vec![note.to_owned()], vec![tip.to_owned()]));
        }

        // A view that displays analysis, or a ranking by one of its metrics, says nothing.
        let shown = Query { views: vec![ViewSpec::Languages], ..Query::default() };
        let (notes, tips) =
            display_notes(&shown, AnalysisSet::CODE_ONLY, &ControlCoverage::NotObserved, None);
        assert!(notes.is_empty() && tips.is_empty(), "{notes:?} {tips:?}");
        let ranked = Query {
            views: vec![ViewSpec::Files],
            selection: Selection {
                sort: Some(SortKey::Metric("code_lines")),
                ..Selection::default()
            },
            ..Query::default()
        };
        let (notes, _) =
            display_notes(&ranked, AnalysisSet::CODE_ONLY, &ControlCoverage::NotObserved, None);
        assert!(notes.is_empty(), "{notes:?}");
    }

    /// Analysis some selected view displays and some does not is named analyzer by
    /// analyzer, and the tip keeps the caller's views, adding the ones that show the rest.
    #[test]
    fn analysis_partly_shown_names_what_no_view_displays() {
        for (content, views, sort, note, tip) in [
            (
                AnalysisSet::ALL,
                vec![ViewSpec::Documents],
                None,
                "note: code analysis not shown by documents",
                "tip: show it: --view documents,code",
            ),
            (
                AnalysisSet::ALL,
                vec![ViewSpec::Summary, ViewSpec::Code],
                None,
                "note: words analysis not shown by summary, code",
                "tip: show it: --view summary,code,documents",
            ),
            // A ranking displays its own analyzer and nothing else.
            (
                AnalysisSet::ALL,
                vec![ViewSpec::Files],
                Some(SortKey::Metric("code_lines")),
                "note: words analysis not shown by files",
                "tip: show it: --view files,documents",
            ),
        ] {
            let query = Query {
                views,
                selection: Selection { sort, ..Selection::default() },
                axes: &AxisNames::FLAGS,
                ..Query::default()
            };
            let (notes, tips) = display_notes(&query, content, &ControlCoverage::NotObserved, None);
            assert_eq!((notes, tips), (vec![note.to_owned()], vec![tip.to_owned()]));
        }

        // The grouping views show every analyzer, so beside one nothing goes unremarked.
        for view in [ViewSpec::Types, ViewSpec::Families, ViewSpec::Languages] {
            let query = Query { views: vec![view], ..Query::default() };
            let (notes, tips) =
                display_notes(&query, AnalysisSet::ALL, &ControlCoverage::NotObserved, None);
            assert!(notes.is_empty() && tips.is_empty(), "{view:?}: {notes:?} {tips:?}");
        }
    }

    /// The display table agrees with the implication table and the defaults: each view
    /// shows what it implies, and the default views for any analyzer set show all of it,
    /// so a request that names no view is never told its analysis went unshown.
    #[test]
    fn every_view_shows_what_it_implies_and_the_defaults_show_everything() {
        for view in ViewSpec::ALL {
            assert!(view.shows().contains(view.implies()), "{view:?}");
        }
        for content in [
            AnalysisSet::LINES_ONLY,
            AnalysisSet::CODE_ONLY,
            AnalysisSet::WORDS_ONLY,
            AnalysisSet::ALL,
        ] {
            let shown = ViewSpec::defaults_for(content)
                .into_iter()
                .fold(AnalysisSet::NONE, |set, view| set.union(view.shows()));
            assert!(shown.contains(content), "{content:?}");
            let query = Query { views: ViewSpec::defaults_for(content), ..Query::default() };
            let (notes, _) = display_notes(&query, content, &ControlCoverage::NotObserved, None);
            assert!(notes.is_empty(), "{content:?}: {notes:?}");
        }
    }

    /// A rule belongs to the library; the words a caller can act on belong to their
    /// surface. Both diagnostics name two axes, and naming them with flags told a Python
    /// caller to add an `--analyze` their surface does not have (fdu-4apt).
    ///
    /// Asserted as "names mine, never the other's" rather than by quoting either sentence,
    /// so rewording the rule cannot break this and changing the vocabulary cannot pass it.
    /// The refused-controls note names a few directories and counts the rest, breaks the
    /// reasons down only when every refusal is listed, and raises exactly the limits that
    /// fired, each by its own knob.
    #[test]
    fn the_refused_controls_note_bounds_its_list_and_matches_its_remedy_to_the_reasons() {
        use crate::control::{
            ControlLimits, ControlObservation, ControlRefusalReason, RefusedControl,
        };
        let defaults = ControlLimits::default();
        for (reason, wanted, unwanted) in [
            (ControlRefusalReason::Budget, "--gitignore-budget", "--gitignore-line-limit"),
            (ControlRefusalReason::LineLimit, "--gitignore-line-limit", "--gitignore-budget"),
        ] {
            let coverage = ControlCoverage::Observed(ControlObservation {
                limits: defaults,
                applied: 7,
                rules: 0,
                refused: 1,
                refusals: vec![RefusedControl {
                    root: 0,
                    path: Path::new("vendor").join(".gitignore"),
                    reason,
                }],
            });
            let (note, tip) =
                refused_controls_note(&coverage, &AxisNames::FLAGS, None).expect("refusal");
            assert!(
                note.starts_with(
                    "note: ignore classification incomplete: 1 ignore file not applied"
                )
            );
            assert!(note.contains("vendor"));
            assert!(!note.contains("--"), "facts do not repeat flag advice");
            let tip = tip.expect("bounded refusal has a remedy");
            assert!(tip.starts_with("tip:"));
            assert!(tip.contains(wanted));
            assert!(!tip.contains(unwanted));
        }
        let coverage = |limits, refused| {
            ControlCoverage::Observed(ControlObservation {
                limits,
                applied: 7,
                rules: 0,
                refused,
                refusals: (0..crate::MAX_RETAINED_ISSUES)
                    .map(|i| RefusedControl {
                        root: 0,
                        path: Path::new(&format!("d{i:02}")).join(".gitignore"),
                        reason: ControlRefusalReason::Budget,
                    })
                    .collect(),
            })
        };
        let (note, tip) = refused_controls_note(&coverage(defaults, 1000), &AxisNames::FLAGS, None)
            .expect("truncated");
        assert!(note.contains("995 more"));
        assert!(!note.contains("d05"));
        let tip = tip.expect("both bounded limits may explain unlisted refusals");
        assert!(tip.contains("--gitignore-budget") && tip.contains("--gitignore-line-limit"));
        let (_, tip) = refused_controls_note(
            &coverage(ControlLimits { line_limit: None, ..defaults }, 1000),
            &AxisNames::FLAGS,
            None,
        )
        .expect("truncated");
        assert!(!tip.expect("budget remedy").contains("--gitignore-line-limit"));
        let (_, tip) = refused_controls_note(
            &coverage(ControlLimits { budget: None, line_limit: None }, 64),
            &AxisNames::FLAGS,
            None,
        )
        .expect("retained refusal");
        assert!(tip.is_none(), "do not suggest raising unbounded limits");
        assert!(
            refused_controls_note(&ControlCoverage::NotObserved, &AxisNames::FLAGS, None).is_none()
        );
    }

    #[test]
    fn a_diagnostic_names_the_axes_the_requesting_surface_uses() {
        let (selected, omitted) = ViewSpec::resolve(Some("full"), AnalysisSet::NONE, "view")
            .expect("full resolves without analyzers");

        for (axes, mine, theirs) in [
            (&AxisNames::FLAGS, "--analyze", "analyze"),
            (&AxisNames::FIELDS, "analyze", "--analyze"),
        ] {
            let query = Query {
                views: selected.clone(),
                omitted_views: omitted.clone(),
                axes,
                ..Query::default()
            };
            // Anchored on the whole phrase, because `--analyze` contains `analyze`: a bare
            // `contains` for the other surface's spelling matches its own. That is the same
            // tokenisation trap the watch-scope substitution had to avoid.
            let tip = display_notes(&query, AnalysisSet::NONE, &ControlCoverage::NotObserved, None)
                .1
                .remove(0);
            assert!(tip.contains(&format!(": {mine} ")), "{tip} must name {mine}");
            assert!(!tip.contains(&format!(": {theirs} ")), "{tip} must not name {theirs}");
        }

        // The same for the hard error, which names the view axis as well. The rule is the
        // request model's; what a surface reads is this rendering of it.
        for (axes, view, analyze) in
            [(&AxisNames::FLAGS, "--view", "--analyze"), (&AxisNames::FIELDS, "view", "analyze")]
        {
            let error = crate::query::RequestError::ViewNeedsAnalyzer {
                view: ViewSpec::Documents,
                held: AnalysisSet::NONE,
                holder: crate::query::BasisHolder::Index,
            }
            .message(axes);
            assert!(error.starts_with(&format!("{view} documents")), "{error}");
            assert!(error.contains(&format!("with {analyze} ")), "{error}");
            let theirs = if analyze == "--analyze" { "analyze" } else { "--analyze" };
            assert!(!error.contains(&format!("with {theirs} ")), "{error}");
        }
    }

    /// A library caller who never says otherwise is not the command line, so the default
    /// vocabulary is the one their surface uses.
    #[test]
    fn the_default_vocabulary_is_the_librarys_own() {
        assert_eq!(*Query::default().axes, AxisNames::FIELDS);
    }

    #[test]
    fn a_depth_bound_marks_hidden_file_and_directory_rows_as_truncated() {
        let index = sample();
        let selection = Selection { depth: Some(Bound::Limit(1)), ..Selection::default() };
        let tree = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));

        let src = tree.children.iter().find(|child| child.name == "src").expect("src");
        assert!(src.truncated, "src with a hidden directory child is truncated");

        let docs = tree.children.iter().find(|child| child.name == "docs").expect("docs");
        assert!(docs.children.is_empty());
        assert!(docs.truncated, "significant file leaves are rows beyond the depth boundary");
    }

    #[test]
    fn a_tree_limit_caps_section_rows_including_the_root() {
        let index = sample();
        let selection = Selection { limit: Some(Bound::Limit(1)), ..Selection::default() };
        let tree = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));
        assert_eq!(tree.children.len(), 0);
        assert!(tree.truncated);
        assert!(tree.omissions.iter().any(|omission| omission.reason == TreeOmissionReason::Rows));
    }

    #[test]
    fn tree_share_is_root_relative_inclusive_and_does_not_hide_eleventh_sibling() {
        let mut index = Index::new("/root");
        let mut ops = Vec::new();
        for number in 0..11 {
            let directory = format!("d{number:02}");
            ops.push(upsert(&directory, EntryKind::Dir, Attrs::default()));
            ops.push(upsert(&format!("{directory}/file"), EntryKind::File, attrs(20, 1)));
        }
        ops.push(upsert("filler", EntryKind::File, attrs(780, 1)));
        index.apply(&Observation::new(ops)).expect("apply");
        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            ..Selection::default()
        };
        let root = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));
        assert_eq!(root.children.len(), 12, "eleven 2% directories plus the large file");
        assert!(root.children.iter().any(|child| child.name == "d10"));
        assert_eq!(root.omissions, Vec::<crate::query::TreeOmission>::new());

        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            breadth: Some(Bound::Limit(10)),
            ..Selection::default()
        };
        let root = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));
        assert_eq!(root.children.len(), 10);
        assert_eq!(root.omissions[0].reason, TreeOmissionReason::Breadth);
        assert_eq!(root.omissions[0].entries, 2);
        assert_eq!(root.omissions[0].bytes, Some(40));
    }

    #[test]
    fn tree_threshold_keeps_exact_one_percent_file_leaf() {
        let mut index = Index::new("/root");
        index
            .apply(&Observation::new(vec![
                upsert("one-percent", EntryKind::File, attrs(10, 1)),
                upsert("below", EntryKind::File, attrs(9, 1)),
                upsert("rest", EntryKind::File, attrs(981, 1)),
            ]))
            .expect("apply");
        let root = tree_of(&run(
            &index,
            &query(
                &[ViewSpec::Tree],
                Selection {
                    filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
                    ..Selection::default()
                },
            ),
        ));
        assert_eq!(root.children.len(), 2);
        assert!(
            root.children
                .iter()
                .any(|child| child.name == "one-percent" && child.kind == EntryKind::File)
        );
        assert_eq!(root.omissions[0].reason, TreeOmissionReason::Share);
        assert_eq!(root.omissions[0].bytes, Some(9));
    }

    /// Each display boundary hides a disjoint subtree. The breadth omission covers
    /// two files under one directory, so omitted child roots cannot stand in for files.
    fn mixed_remainder_index() -> Index {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("A", EntryKind::Dir, attrs(0, 0)),
            upsert("A/a1", EntryKind::Dir, attrs(0, 0)),
            upsert("A/a1/x", EntryKind::Dir, attrs(0, 0)),
            upsert("A/a1/x/leaf", EntryKind::File, attrs(1960, 0)),
            upsert("A/a1/tiny", EntryKind::File, attrs(40, 0)),
            upsert("A/a2", EntryKind::Dir, attrs(0, 0)),
            upsert("A/a2/file", EntryKind::File, attrs(2000, 0)),
            upsert("B", EntryKind::Dir, attrs(0, 0)),
            upsert("B/b1", EntryKind::Dir, attrs(0, 0)),
            upsert("B/b1/file", EntryKind::File, attrs(2000, 0)),
            upsert("B/b2", EntryKind::Dir, attrs(0, 0)),
            upsert("B/b2/file", EntryKind::File, attrs(2000, 0)),
            upsert("C", EntryKind::Dir, attrs(0, 0)),
            upsert("C/c1", EntryKind::Dir, attrs(0, 0)),
            upsert("C/c1/first", EntryKind::File, attrs(1000, 0)),
            upsert("C/c1/second", EntryKind::File, attrs(1000, 0)),
        ]));
        index
    }

    #[test]
    fn nested_mixed_omissions_have_one_exact_remainder_golden() {
        let index = mixed_remainder_index();
        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            depth: Some(Bound::Limit(3)),
            breadth: Some(Bound::Limit(2)),
            limit: Some(Bound::Limit(8)),
            min_share: Some(ShareThreshold::parse("0.5%").expect("share")),
            ..Selection::default()
        };
        let report = run(&index, &query(&[ViewSpec::Tree], selection));
        let Section::Tree { root: Some(root), omissions, .. } = &report.sections[0] else {
            panic!("expected tree")
        };
        let remainder = TreeRemainder::from_tree(Some(root), omissions).expect("hidden content");
        assert_eq!((root.files, root.bytes, root.allocated), (7, 10_000, 10_752));
        assert_eq!(
            (remainder.files, remainder.bytes, remainder.allocated),
            (Some(2), Some(2_000), Some(2_048))
        );
        assert_eq!(remainder.reasons, vec![TreeOmissionReason::Breadth]);
        assert_eq!(
            crate::report_format::render(&report, crate::report_format::Format::Text, false)
                .expect("render"),
            include_str!("../../tests/golden/remainder-tree.txt"),
        );
    }

    #[test]
    fn displayed_directories_represent_their_descendants_even_when_expansion_stops() {
        let index = mixed_remainder_index();
        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            depth: Some(Bound::Limit(1)),
            breadth: Some(Bound::All),
            limit: Some(Bound::All),
            min_share: Some(ShareThreshold::parse("0%").expect("share")),
            ..Selection::default()
        };
        let report = run(&index, &query(&[ViewSpec::Tree], selection));
        let Section::Tree { root: Some(root), omissions, .. } = &report.sections[0] else {
            panic!("expected tree")
        };
        assert_eq!((root.files, root.bytes), (7, 10_000));
        assert_eq!(root.children.len(), 3);
        assert!(root.children.iter().all(|child| child.kind == EntryKind::Dir));
        assert!(root.children.iter().any(|child| !child.omissions.is_empty()));
        assert!(TreeRemainder::from_tree(Some(root), omissions).is_none());
        let diagnostics = crate::report_format::diagnostic_lines(&report);
        assert!(!diagnostics.notes.iter().any(|note| note.contains("… and more")));
        assert!(diagnostics.notes.iter().any(|note| note.contains("depth 1")));
        assert!(diagnostics.tips.contains(&format!("tip: show more: {}=all", report.axes.depth)));

        let depth_zero = run(
            &index,
            &query(
                &[ViewSpec::Tree],
                Selection {
                    filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
                    depth: Some(Bound::Limit(0)),
                    min_share: Some(ShareThreshold::parse("0%").expect("share")),
                    ..Selection::default()
                },
            ),
        );
        let Section::Tree { root: Some(root), omissions, .. } = &depth_zero.sections[0] else {
            panic!("expected tree")
        };
        let remainder = TreeRemainder::from_tree(Some(root), omissions).expect("root alone");
        assert_eq!((remainder.files, remainder.bytes), (Some(7), Some(10_000)));
    }

    #[test]
    fn selected_leaf_ledger_conserves_every_top_level_tree_partition() {
        // This ledger is independent of the index rollups and omission records. A listed
        // direct child represents all selected leaves below it, whether or not its own
        // children were expanded. The root is context, not a second represented set.
        let files = [
            ("src/main.rs", 100, 512, false),
            ("src/lib.rs", 200, 512, false),
            ("src/debug.log", 25, 512, true),
            ("docs/guide.md", 300, 512, false),
            ("build/cache/out.bin", 1_000, 1_024, true),
        ];
        let dirs = [("src", false), ("docs", false), ("build", true), ("build/cache", true)];
        let index = classified_sample();
        let within = |path: &str, parent: &Path| {
            parent.as_os_str().is_empty() || Path::new(path).starts_with(parent)
        };
        for (population, excluded) in [
            (IgnoredEntries::Include, None),
            (IgnoredEntries::Exclude, None),
            (IgnoredEntries::Only, None),
            (IgnoredEntries::Include, Some("build")),
            (IgnoredEntries::Include, Some("*.rs")),
        ] {
            let admitted = |path: &str, ignored: bool| {
                population.admits(ignored)
                    && !matches!(excluded, Some("build") if Path::new(path).starts_with("build"))
                    && !matches!(excluded, Some("*.rs") if Path::new(path)
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("rs")))
            };
            let selected_files: Vec<_> = files
                .iter()
                .copied()
                .filter(|(path, _, _, ignored)| admitted(path, *ignored))
                .collect();
            let selected_dirs: Vec<_> =
                dirs.iter().copied().filter(|(path, ignored)| admitted(path, *ignored)).collect();
            for size in [SizeMetric::Apparent, SizeMetric::Allocated] {
                for share in ["0%", "1%", "50%", "100%"] {
                    for depth in [Bound::Limit(0), Bound::Limit(1), Bound::All] {
                        for breadth in
                            [Bound::Limit(0), Bound::Limit(1), Bound::Limit(2), Bound::All]
                        {
                            for limit in
                                [Bound::Limit(0), Bound::Limit(1), Bound::Limit(3), Bound::All]
                            {
                                let selection = Selection {
                                    filter: Filter {
                                        ignored: population,
                                        exclude: excluded
                                            .map_or_else(Vec::new, |name| vec![pattern(name)]),
                                        size,
                                        ..Selection::default().filter
                                    },
                                    min_share: Some(ShareThreshold::parse(share).expect("share")),
                                    depth: Some(depth),
                                    breadth: Some(breadth),
                                    limit: Some(limit),
                                    ..Selection::default()
                                };
                                let report = run(
                                    &index,
                                    &query(&[ViewSpec::Summary, ViewSpec::Tree], selection.clone()),
                                );
                                let Section::Summary(summary) = &report.sections[0] else {
                                    panic!("summary")
                                };
                                let Section::Tree { root, omissions, .. } = &report.sections[1]
                                else {
                                    panic!("tree")
                                };
                                let expected = (
                                    selected_files.len() as u64,
                                    selected_dirs.len() as u64,
                                    selected_files.iter().map(|file| file.1).sum::<u64>(),
                                    selected_files.iter().map(|file| file.2).sum::<u64>(),
                                );
                                let context = format!("{selection:?}");
                                assert_eq!(
                                    (summary.files, summary.dirs, summary.bytes, summary.allocated),
                                    expected,
                                    "summary: {context}"
                                );
                                if let Some(root) = root {
                                    assert_eq!(
                                        (root.files, root.dirs, root.bytes, root.allocated),
                                        expected,
                                        "root: {context}"
                                    );
                                    let mut stack = vec![root.as_ref()];
                                    while let Some(node) = stack.pop() {
                                        let contained: Vec<_> = selected_files
                                            .iter()
                                            .filter(|file| within(file.0, &node.path))
                                            .collect();
                                        let contained_dirs = selected_dirs
                                            .iter()
                                            .filter(|dir| {
                                                within(dir.0, &node.path)
                                                    && Path::new(dir.0) != node.path
                                            })
                                            .count()
                                            as u64;
                                        let ignored: Vec<_> =
                                            contained.iter().filter(|file| file.3).collect();
                                        let ignored_dirs = selected_dirs
                                            .iter()
                                            .filter(|dir| {
                                                dir.1
                                                    && within(dir.0, &node.path)
                                                    && Path::new(dir.0) != node.path
                                            })
                                            .count()
                                            as u64;
                                        assert_eq!(
                                            (node.files, node.dirs, node.bytes, node.allocated),
                                            (
                                                contained.len() as u64,
                                                contained_dirs,
                                                contained.iter().map(|file| file.1).sum::<u64>(),
                                                contained.iter().map(|file| file.2).sum::<u64>(),
                                            ),
                                            "node {:?}: {context}",
                                            node.path
                                        );
                                        assert_eq!(
                                            node.ignored.map(|part| (
                                                part.files,
                                                part.dirs,
                                                part.bytes,
                                                part.allocated
                                            )),
                                            Some((
                                                ignored.len() as u64,
                                                ignored_dirs,
                                                ignored.iter().map(|file| file.1).sum::<u64>(),
                                                ignored.iter().map(|file| file.2).sum::<u64>(),
                                            )),
                                            "ignored {:?}: {context}",
                                            node.path
                                        );
                                        stack.extend(node.children.iter());
                                    }
                                }
                                let represented: Vec<_> = root
                                    .iter()
                                    .flat_map(|root| root.children.iter().map(|child| &child.path))
                                    .collect();
                                let uncovered: Vec<_> = selected_files
                                    .iter()
                                    .filter(|file| {
                                        !represented.iter().any(|path| within(file.0, path))
                                    })
                                    .collect();
                                let remainder =
                                    TreeRemainder::from_tree(root.as_deref(), omissions);
                                if let Some(remainder) = remainder {
                                    assert_eq!(
                                        (remainder.files, remainder.bytes, remainder.allocated),
                                        (
                                            Some(uncovered.len() as u64),
                                            Some(uncovered.iter().map(|file| file.1).sum::<u64>()),
                                            Some(uncovered.iter().map(|file| file.2).sum::<u64>()),
                                        ),
                                        "remainder: {context}"
                                    );
                                    assert_eq!(
                                        remainder.ignored.map(|part| (part.bytes, part.allocated)),
                                        Some((
                                            uncovered
                                                .iter()
                                                .filter(|file| file.3)
                                                .map(|file| file.1)
                                                .sum(),
                                            uncovered
                                                .iter()
                                                .filter(|file| file.3)
                                                .map(|file| file.2)
                                                .sum(),
                                        )),
                                        "remainder ignored: {context}"
                                    );
                                } else {
                                    assert!(uncovered.is_empty(), "missing remainder: {context}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn empty_tree_and_unrepresentable_remainder_stay_honest() {
        let empty = Index::new_with_scope("/root", crate::test_support::observing_controls());
        let report = run(
            &empty,
            &query(
                &[ViewSpec::Tree],
                Selection {
                    depth: Some(Bound::Limit(0)),
                    min_share: Some(ShareThreshold::parse("1%").expect("share")),
                    ..Selection::default()
                },
            ),
        );
        let Section::Tree { root: Some(root), omissions, .. } = &report.sections[0] else {
            panic!("empty tree")
        };
        assert_eq!((root.files, root.dirs, root.bytes, root.allocated), (0, 0, 0, 0));
        assert!(TreeRemainder::from_tree(Some(root), omissions).is_none());

        let first = TreeOmission {
            reason: TreeOmissionReason::Share,
            entries: 1,
            files: Some(u64::MAX),
            bytes: Some(u64::MAX),
            allocated: Some(u64::MAX),
            ignored: Some(IgnoredSize { bytes: u64::MAX, allocated: u64::MAX }),
        };
        let second = TreeOmission {
            reason: TreeOmissionReason::Breadth,
            entries: 1,
            files: Some(1),
            bytes: Some(1),
            allocated: None,
            ignored: Some(IgnoredSize { bytes: 1, allocated: 1 }),
        };
        let remainder = TreeRemainder::from_tree(None, &[first, second]).expect("omissions");
        assert_eq!((remainder.files, remainder.bytes, remainder.allocated), (None, None, None));
        assert_eq!(remainder.ignored, None);
    }

    #[test]
    fn unbounded_tree_expands_every_entry_without_a_remainder_or_diagnostics() {
        let index = mixed_remainder_index();
        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            depth: Some(Bound::All),
            breadth: Some(Bound::All),
            limit: Some(Bound::All),
            min_share: Some(ShareThreshold::parse("0%").expect("share")),
            ..Selection::default()
        };
        let report = run(&index, &query(&[ViewSpec::Tree], selection));
        let Section::Tree { root: Some(root), omissions, .. } = &report.sections[0] else {
            panic!("expected tree")
        };
        let mut paths = std::collections::BTreeSet::new();
        let mut stack = vec![root.as_ref()];
        while let Some(node) = stack.pop() {
            assert!(node.omissions.is_empty() && !node.truncated);
            paths.insert(node.path.to_string_lossy().replace('\\', "/"));
            stack.extend(&node.children);
        }
        assert_eq!(
            paths,
            [
                "",
                "A",
                "A/a1",
                "A/a1/tiny",
                "A/a1/x",
                "A/a1/x/leaf",
                "A/a2",
                "A/a2/file",
                "B",
                "B/b1",
                "B/b1/file",
                "B/b2",
                "B/b2/file",
                "C",
                "C/c1",
                "C/c1/first",
                "C/c1/second"
            ]
            .into_iter()
            .map(str::to_owned)
            .collect()
        );
        assert_eq!((root.files, root.dirs, root.bytes, root.allocated), (7, 9, 10_000, 10_752));
        assert_eq!(omissions.as_slice(), []);
        assert!(TreeRemainder::from_tree(Some(root), omissions).is_none());
        assert!(report.notes.is_empty() && report.tips.is_empty());
    }

    #[test]
    fn an_unlisted_hidden_branch_makes_remainder_counts_and_sizes_unknown() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("known", EntryKind::File, attrs(100, 0)),
            upsert("denied", EntryKind::Dir, attrs(0, 0)),
        ]));
        index.set_initial_scan_freshness(&[crate::Error::io(
            Path::new("/root").join("denied"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "failed listing"),
        )]);
        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            depth: Some(Bound::Limit(0)),
            min_share: Some(ShareThreshold::parse("0%").expect("share")),
            ..Selection::default()
        };
        let report = run(&index, &query(&[ViewSpec::Tree], selection));
        let Section::Tree { root: Some(root), omissions, .. } = &report.sections[0] else {
            panic!("expected tree")
        };
        let remainder = TreeRemainder::from_tree(Some(root), omissions).expect("depth bound");
        assert_eq!((remainder.files, remainder.bytes, remainder.allocated), (None, None, None));
        assert_eq!(remainder.reasons, vec![TreeOmissionReason::Depth]);
        let text = crate::report_format::render(&report, crate::report_format::Format::Text, false)
            .expect("render");
        // The root's age is unknown too, and the remainder's age cell is blank beneath it.
        assert!(text.contains("100 B  unknown  . 1 file"), "{text}");
        assert!(text.contains("—     unknown             … and more files (count unknown)"));
    }

    /// A failed listing must not turn off the default threshold for verified siblings.
    /// The whole rendered report is golden; exact arithmetic and unknown retention stay
    /// visible together rather than passing as isolated bounds/status assertions.
    #[test]
    fn partial_tree_keeps_default_share_pruning_golden() {
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("large", EntryKind::File, attrs(9898, 0)),
            upsert("one-percent", EntryKind::File, attrs(100, 0)),
            upsert("tiny", EntryKind::File, attrs(1, 0)),
            upsert("zero", EntryKind::File, attrs(0, 0)),
            upsert("small", EntryKind::Dir, attrs(0, 0)),
            upsert("small/tiny", EntryKind::File, attrs(1, 0)),
            upsert("denied", EntryKind::Dir, attrs(0, 0)),
        ]));
        index.set_initial_scan_freshness(&[crate::Error::io(
            Path::new("/root").join("denied"),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "failed listing"),
        )]);
        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            ..Selection::default()
        };
        // An hour after every time in the tree, as the command-line test that shares this
        // golden stamps its fixture an hour and a half minute back.
        let mut request =
            crate::test_support::read_of(&index, query(&[ViewSpec::Tree], selection.clone()));
        request.now = UNIX_EPOCH + Duration::from_secs(3_600);
        let report = report(&index, &request, generated_at(), None).expect("report");
        assert!(!report.status.complete);
        assert_eq!(
            crate::report_format::render(&report, crate::report_format::Format::Text, false)
                .expect("render"),
            include_str!("../../tests/golden/partial-tree.txt"),
        );
        // A filtered partial tree uses the selected total (102 B), not the whole
        // observed root (10,000 B), while reusing selection's subtree measurement.
        let filtered = run(
            &index,
            &query(&[ViewSpec::Tree], {
                let mut __sel = selection.clone();
                __sel.filter.exclude = vec![pattern("large")];
                __sel.min_share = Some(ShareThreshold::parse("50%").expect("share"));
                __sel
            }),
        );
        let filtered_root = tree_of(&filtered);
        assert_eq!(filtered_root.children.len(), 2);
        assert_eq!(filtered_root.children[0].name, "one-percent");
        assert_eq!(filtered_root.children[1].name, "denied");
        let unbounded = run(
            &index,
            &query(
                &[ViewSpec::Tree],
                Selection {
                    min_share: Some(ShareThreshold::parse("0%").expect("share")),
                    ..selection
                },
            ),
        );
        assert_eq!(tree_of(&unbounded).children.len(), 6, "zero share lifts only share pruning");
    }

    /// The note that explains why an incomplete directory stays below the share threshold
    /// is printed exactly when a tree shows such a row. A selection that gives the
    /// directory no row, or a bound that hides the row, leaves the note nothing to explain,
    /// and the status still says the tree is partial.
    #[test]
    fn the_incomplete_subtree_note_follows_the_rows_the_tree_shows() {
        const NOTE: &str = INCOMPLETE_ROW_NOTE;
        let denied = |root: &str, path: &str| {
            crate::Error::io(
                Path::new(root).join(path),
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "failed listing"),
            )
        };
        // `half` is a tenth of the root and incomplete, because `half/denied` was never
        // listed; `half/denied` itself holds nothing anyone saw, so it is below any share.
        let mut index = Index::new("/root");
        index.apply_ok(&Observation::new(vec![
            upsert("large", EntryKind::File, attrs(9_000, 50)),
            upsert("half", EntryKind::Dir, attrs(0, 5)),
            upsert("half/file", EntryKind::File, attrs(1_000, 50)),
            upsert("half/denied", EntryKind::Dir, attrs(0, 5)),
        ]));
        index.set_initial_scan_freshness(&[denied("/root", "half/denied")]);
        // Whether the tree shows the unlisted directory's row, and whether the note is there.
        let shown_and_noted = |selection: Selection| {
            let selection = {
                let mut __sel = selection;
                __sel.filter.size = SizeMetric::Apparent;
                __sel
            };
            let report = run(&index, &query(&[ViewSpec::Tree], selection));
            assert!(!report.status.complete, "the tree is partial under every selection");
            let mut shown = false;
            if let Section::Tree { root: Some(root), .. } = &report.sections[0] {
                let mut stack = vec![root.as_ref()];
                while let Some(node) = stack.pop() {
                    shown |= node.name == "denied";
                    stack.extend(&node.children);
                }
            }
            (shown, report.notes.iter().any(|note| note == NOTE))
        };
        let share = |percent: &str| Some(ShareThreshold::parse(percent).expect("share"));
        let since = TimeWindow { since: Some(0), before: None };
        let files = vec![EntryKind::File];

        assert_eq!(shown_and_noted(Selection::default()), (true, true));
        for selection in [
            Selection {
                filter: Filter { exclude: vec![pattern("large")], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { include: vec![pattern("denied")], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { kinds: vec![EntryKind::Dir], ..Selection::default().filter },
                ..Selection::default()
            },
        ] {
            assert_eq!(
                shown_and_noted(selection),
                (true, true),
                "a selection that leaves the directory its row leaves the note too"
            );
        }
        // A selection of files, or of a time window no unlisted directory can satisfy,
        // gives it no row: it holds no selected entry.
        for selection in [
            Selection {
                filter: Filter {
                    kinds: files.clone(),
                    window: since,
                    ..Selection::default().filter
                },
                ..Selection::default()
            },
            Selection {
                filter: Filter { kinds: files, ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { window: since, ..Selection::default().filter },
                ..Selection::default()
            },
        ] {
            assert_eq!(shown_and_noted(selection), (false, false));
        }
        // A bound that hides the row hides what the note would explain. Under `--depth 1`
        // the incomplete `half` is still a row, at a tenth of the root: the threshold
        // admits it, so no exception was made for it.
        for selection in [
            Selection { depth: Some(Bound::Limit(1)), ..Selection::default() },
            Selection { depth: Some(Bound::Limit(0)), ..Selection::default() },
            Selection { breadth: Some(Bound::Limit(1)), ..Selection::default() },
            Selection { limit: Some(Bound::Limit(4)), ..Selection::default() },
            Selection { limit: Some(Bound::Limit(0)), ..Selection::default() },
        ] {
            assert_eq!(shown_and_noted(selection), (false, false));
        }
        assert_eq!(
            shown_and_noted(Selection { min_share: share("0%"), ..Selection::default() }),
            (true, false),
            "with no threshold the row needs no exception"
        );
        assert_eq!(
            shown_and_noted(Selection { min_share: share("20%"), ..Selection::default() }),
            (true, true),
            "the incomplete `half` stays below a threshold it does not reach, as its child does"
        );

        // The two size metrics can disagree about one row, and the note follows the one
        // the report answers in. Each tree holds a file and an incomplete directory whose
        // own file is a small share of one metric and a large share of the other; under
        // `--depth 1` the directory is the only incomplete row. A reading that took the
        // row's size from one metric and the root's from the other would flip an answer.
        for (file, directory_file, below_in) in [
            // 100 of 10,000 apparent bytes, 4,096 of 4,608 allocated.
            ((9_900, 512), (100, 4_096), SizeMetric::Apparent),
            // 4,096 of 4,608 apparent bytes, 512 of 20,992 allocated.
            ((512, 20_480), (4_096, 512), SizeMetric::Allocated),
        ] {
            let sized = |(size, allocated): (u64, u64)| Attrs { allocated, ..attrs(size, 50) };
            let mut index = Index::new("/root");
            index.apply_ok(&Observation::new(vec![
                upsert("large", EntryKind::File, sized(file)),
                upsert("part", EntryKind::Dir, attrs(0, 5)),
                upsert("part/file", EntryKind::File, sized(directory_file)),
                upsert("part/denied", EntryKind::Dir, attrs(0, 5)),
            ]));
            index.set_initial_scan_freshness(&[denied("/root", "part/denied")]);
            for size in [SizeMetric::Apparent, SizeMetric::Allocated] {
                let selection = Selection {
                    filter: Filter { size, ..Selection::default().filter },
                    depth: Some(Bound::Limit(1)),
                    min_share: share("5%"),
                    ..Selection::default()
                };
                let report = run(&index, &query(&[ViewSpec::Tree], selection));
                let root = tree_of(&report);
                assert!(
                    root.children
                        .iter()
                        .any(|row| row.name == "part" && row.complete == Some(false)),
                    "the incomplete directory is a row on either metric ({size:?})"
                );
                assert_eq!(
                    report.notes.iter().any(|note| note == NOTE),
                    size == below_in,
                    "`part` is below 5% of the root only in {below_in:?} bytes ({size:?})"
                );
            }
        }

        // Several roots: a root's own row is there because its caller named it, whatever
        // its share and however incomplete, so only a row below a root can need the note.
        let docs = rooted("/docs", &[("guide.md", EntryKind::File, 9_999, 30)]);
        let mut part =
            rooted("/part", &[("tiny", EntryKind::File, 1, 30), ("denied", EntryKind::Dir, 0, 5)]);
        part.set_initial_scan_freshness(&[denied("/part", "denied")]);
        let roots = labelled(&[("docs", "/docs"), ("part", "/part")]);
        let noted = |selection: Selection| {
            let selection = {
                let mut __sel = selection;
                __sel.filter.size = SizeMetric::Apparent;
                __sel
            };
            let report = run_roots(&[&docs, &part], &roots, &query(&[ViewSpec::Tree], selection));
            assert!(!report.status.complete);
            report.notes.iter().any(|note| note == NOTE)
        };
        assert!(noted(Selection::default()), "`part/denied` is a row below the threshold");
        assert!(
            !noted(Selection { depth: Some(Bound::Limit(0)), ..Selection::default() }),
            "the incomplete root `part` is a row at a hundredth of a percent, by name"
        );
        assert!(!noted(Selection { limit: Some(Bound::Limit(0)), ..Selection::default() }));
    }

    /// Completeness rises in every source a tree reads it from, which is what lets the
    /// note's reading skip a row listed in full. [`run`] and [`run_roots`] hold each tree
    /// to that, and to the note agreeing with a reading of every row; this builds the
    /// trees that put it at risk: listings that failed at two depths beside healthy
    /// siblings, a scan-depth boundary, and an index with no per-listing marks, each read
    /// unfiltered and through a walk, with every display bound lifted and under the
    /// defaults.
    #[test]
    fn no_row_listed_in_full_holds_an_incomplete_row_under_any_selection() {
        use EntryKind::{Dir, File};
        let entries = [
            ("large", File, 9_000),
            ("a", Dir, 0),
            ("a/ok", Dir, 0),
            ("a/ok/file", File, 300),
            ("a/denied", Dir, 0),
            ("b", Dir, 0),
            ("b/file", File, 200),
            ("c", Dir, 0),
            ("c/d", Dir, 0),
            ("c/d/file", File, 100),
            ("c/d/e", Dir, 0),
            ("c/d/e/denied", Dir, 0),
        ];
        let filled = |mut index: Index| {
            index.apply_ok(&Observation::new(
                entries
                    .iter()
                    .map(|(path, kind, size)| upsert(path, *kind, attrs(*size, 50)))
                    .collect(),
            ));
            index
        };
        let failed = |path: &str| {
            crate::Error::io(
                Path::new("/root").join(path),
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "failed listing"),
            )
        };
        let mut partial = filled(Index::new("/root"));
        partial.set_initial_scan_freshness(&[failed("a/denied"), failed("c/d/e/denied")]);
        let bounded = filled(Index::new_with_scope(
            "/root",
            crate::ScanScope { max_depth: Some(2), ..crate::ScanScope::default() },
        ));
        let mut unmarked = filled(Index::new("/root"));
        unmarked.set_initial_freshness(false);
        let complete = filled(Index::new("/root"));

        let since = TimeWindow { since: Some(0), before: None };
        let selections = [
            Selection::default(),
            Selection {
                filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { kinds: vec![File], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { kinds: vec![Dir], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { kinds: vec![File], window: since, ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { window: since, ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { exclude: vec![pattern("large")], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter {
                    exclude: vec![pattern("a/denied")],
                    ..Selection::default().filter
                },
                ..Selection::default()
            },
            Selection {
                filter: Filter { include: vec![pattern("denied")], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { include: vec![pattern("file")], ..Selection::default().filter },
                ..Selection::default()
            },
            Selection {
                filter: Filter { min_size: Some(150), ..Selection::default().filter },
                ..Selection::default()
            },
        ];
        let every_row = |selection: &Selection| Selection {
            depth: Some(Bound::All),
            min_share: Some(ShareThreshold::parse("0%").expect("share")),
            ..selection.clone()
        };
        for index in [&partial, &bounded, &unmarked, &complete] {
            for selection in &selections {
                for selection in [selection.clone(), every_row(selection)] {
                    run(index, &query(&[ViewSpec::Tree], selection));
                }
            }
        }
        let other = rooted("/other", &[("guide.md", File, 4_000, 30)]);
        let roots = labelled(&[("part", "/root"), ("other", "/other")]);
        for selection in &selections {
            for selection in [selection.clone(), every_row(selection)] {
                run_roots(&[&partial, &other], &roots, &query(&[ViewSpec::Tree], selection));
            }
        }

        // The partial tree is the case with something to get wrong: beside incomplete rows
        // nested under incomplete rows, it has rows listed in full, the ones a reading
        // may skip.
        let tree = tree_of(&run(&partial, &query(&[ViewSpec::Tree], every_row(&selections[0]))));
        let mut listed = Vec::new();
        let mut stack = vec![&tree];
        while let Some(node) = stack.pop() {
            if node.kind == Dir && !node.path.as_os_str().is_empty() {
                listed.push((node.path.to_string_lossy().replace('\\', "/"), node.complete));
            }
            stack.extend(&node.children);
        }
        listed.sort();
        let row = |path: &str, complete: bool| (path.to_string(), Some(complete));
        assert_eq!(
            listed,
            [
                row("a", false),
                row("a/denied", false),
                row("a/ok", true),
                row("b", true),
                row("c", false),
                row("c/d", false),
                row("c/d/e", false),
                row("c/d/e/denied", false),
            ]
        );
    }

    #[test]
    fn tree_zero_and_composed_caps_keep_typed_first_boundaries() {
        let index = sample();
        let selection = Selection { limit: Some(Bound::Limit(0)), ..Selection::default() };
        let report = run(&index, &query(&[ViewSpec::Tree], selection));
        let Section::Tree { root: None, omissions, .. } = &report.sections[0] else {
            panic!("zero row cap must omit the root")
        };
        assert_eq!(omissions[0].reason, TreeOmissionReason::Rows);
        assert_eq!(omissions[0].entries, 1);

        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            depth: Some(Bound::Limit(1)),
            breadth: Some(Bound::Limit(1)),
            limit: Some(Bound::Limit(2)),
            min_share: Some(ShareThreshold::parse("1%").expect("share")),
            ..Selection::default()
        };
        let root = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)));
        assert_eq!(root.children.len(), 1);
        assert!(
            root.omissions.iter().any(|omission| omission.reason == TreeOmissionReason::Breadth)
        );
        assert!(
            root.children[0]
                .omissions
                .iter()
                .any(|omission| omission.reason == TreeOmissionReason::Depth)
        );
    }

    #[test]
    fn requesting_more_views_never_changes_another_views_answer() {
        // The property that makes `--view types,tree` one scan and one consistent state.
        let index = sample();
        let alone = types_of(&run(&index, &query(&[ViewSpec::Extensions], Selection::default())));
        let together = run(
            &index,
            &query(
                &[ViewSpec::Extensions, ViewSpec::Tree, ViewSpec::Summary],
                Selection::default(),
            ),
        );
        let with_others = match &together.sections[0] {
            Section::Extensions { rows, .. } => rows.clone(),
            other => panic!("expected types first, got {other:?}"),
        };

        assert_eq!(alone.len(), with_others.len());
        for (left, right) in alone.iter().zip(with_others.iter()) {
            assert_eq!(
                (&left.extension, left.files, left.bytes),
                (&right.extension, right.files, right.bytes)
            );
        }
        assert_eq!(together.sections.len(), 3, "one section per view, in request order");
        assert_eq!(together.sections[1].view(), ViewSpec::Tree);
        assert_eq!(together.sections[2].view(), ViewSpec::Summary);
    }

    #[test]
    fn analyzed_unfiltered_views_together_match_independent_answers_and_each_view_alone() {
        const RUST: &str = "fn main() {\n    println!(\"hi\");\n}\n";
        const MARKDOWN: &str = "# Guide\n\nA small useful guide.\n";
        const TEXT: &str = "plain notes here\n";
        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("src")).expect("src");
        fs::create_dir_all(root.path().join("docs")).expect("docs");
        fs::write(root.path().join("src/main.rs"), RUST).expect("rust");
        fs::write(root.path().join("docs/guide.md"), MARKDOWN).expect("markdown");
        fs::write(root.path().join("notes.txt"), TEXT).expect("text");
        for (path, seconds) in [("src/main.rs", 10), ("notes.txt", 20), ("docs/guide.md", 30)] {
            fs::File::options()
                .write(true)
                .open(root.path().join(path))
                .expect("open for timestamp")
                .set_times(
                    fs::FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(seconds)),
                )
                .expect("set timestamp");
        }
        let (mut index, _) = crate::scan::scan_into_index(
            root.path(),
            &crate::ScanConfig { read_controls: false, ..crate::ScanConfig::default() },
        )
        .expect("scan");
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest {
                profile: AnalysisSet::ALL,
                ..crate::content::AnalysisRequest::default()
            },
        );

        let views = [
            ViewSpec::Types,
            ViewSpec::Families,
            ViewSpec::Languages,
            ViewSpec::Documents,
            ViewSpec::Files,
            ViewSpec::Largest,
            ViewSpec::Recent,
            ViewSpec::Summary,
            ViewSpec::Tree,
            ViewSpec::Extensions,
        ];
        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            ..Selection::default()
        };
        let together = run(&index, &query(&views, selection.clone()));
        for (i, view) in views.iter().enumerate() {
            let alone = run(&index, &query(&[*view], selection.clone()));
            assert_eq!(
                format!("{:?}", together.sections[i]),
                format!("{:?}", alone.sections[0]),
                "{view:?} changed when requested with the other views"
            );
        }

        for (at, view, files) in [(0, ViewSpec::Types, 3), (1, ViewSpec::Families, 3)] {
            let Section::Metrics { view: actual, summary } = &together.sections[at] else {
                panic!("expected {view:?} metrics")
            };
            assert_eq!(*actual, view);
            assert_eq!(summary.total.files, files);
            assert_eq!(summary.total.analyzed_files, files);
        }
        let Section::Metrics { summary: languages, .. } = &together.sections[2] else {
            panic!("languages")
        };
        assert_eq!(languages.total.files, 1);
        assert_eq!(languages.total.metrics.code_lines, Some(3));
        let Section::Metrics { summary: documents, .. } = &together.sections[3] else {
            panic!("documents")
        };
        assert_eq!(documents.total.files, 2);
        assert_eq!(documents.total.analyzed_files, 2);
        assert_eq!(documents.total.document_metric_files, 2);
        assert_eq!(documents.total.document_raw_words, 8);
        assert_eq!(documents.total.document_word_stats.logical_words(), 8);
        assert_eq!(documents.total.share, MetricShare { numerator: 8, denominator: 8 });

        let Section::Files { rows: files, total, .. } = &together.sections[4] else {
            panic!("files")
        };
        assert_eq!(*total, 5);
        assert_eq!(
            files.iter().map(|row| row.path.as_path()).collect::<Vec<_>>(),
            ["docs", "docs/guide.md", "notes.txt", "src", "src/main.rs"].map(Path::new).to_vec()
        );
        let Section::Files { rows: largest, total, .. } = &together.sections[5] else {
            panic!("largest")
        };
        assert_eq!(*total, 3);
        assert_eq!(
            largest.iter().map(|row| row.path.as_path()).collect::<Vec<_>>(),
            ["src/main.rs", "docs/guide.md", "notes.txt"].map(Path::new).to_vec()
        );
        let Section::Files { rows: recent, total, .. } = &together.sections[6] else {
            panic!("recent")
        };
        assert_eq!(*total, 3);
        assert_eq!(
            recent.iter().map(|row| row.path.as_path()).collect::<Vec<_>>(),
            ["docs/guide.md", "notes.txt", "src/main.rs"].map(Path::new).to_vec()
        );
        let Section::Summary(summary) = &together.sections[7] else { panic!("summary") };
        assert_eq!((summary.files, summary.dirs), (3, 2));
        assert_eq!(
            summary.bytes,
            u64::try_from(RUST.len() + MARKDOWN.len() + TEXT.len()).expect("fixture bytes")
        );
        let Section::Tree { root: Some(tree), .. } = &together.sections[8] else { panic!("tree") };
        assert_eq!((tree.files, tree.dirs), (3, 2));
        let Section::Extensions { rows, total, .. } = &together.sections[9] else {
            panic!("extensions")
        };
        assert_eq!((*total, rows.len()), (3, 3));
    }

    #[test]
    fn one_pass_metric_summaries_match_independent_views() {
        let root = tempfile::tempdir().expect("root");
        fs::write(root.path().join("main.rs"), "fn main() {}\n").expect("rust");
        fs::write(root.path().join("guide.md"), "# Guide\n\nWords.\n").expect("markdown");
        fs::write(root.path().join(".gitignore"), "generated/\n").expect("ignore rules");
        fs::create_dir(root.path().join("generated")).expect("generated directory");
        fs::write(root.path().join("generated/app.js"), "const a = 1;\nconst b = 2;\n")
            .expect("ignored code");
        fs::write(root.path().join("script"), "#!/bin/sh\necho hello\n").expect("detected code");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest {
                profile: AnalysisSet::ALL,
                ..crate::content::AnalysisRequest::default()
            },
        );

        let views = [
            ViewSpec::Types,
            ViewSpec::Summary,
            ViewSpec::Families,
            ViewSpec::Languages,
            ViewSpec::Documents,
            ViewSpec::Code,
        ];
        let request = query(&views, Selection::default());
        let read = RootRead {
            root: 0,
            index: index.view(),
            walked: None,
            directories: None,
            tree_measured: false,
            activity: None,
            tree_views: false,
            unfiltered_rows: Some(every_entry(index.view(), false)),
            scope_anchor: None,
            include_ignored_from: false,
        };
        let reads = std::slice::from_ref(&read);
        let summaries = metric_summaries(&views, reads, &request, AnalysisSet::ALL);

        assert!(summaries[1].is_none(), "non-metric views keep their own projection");
        assert!(summaries[5].is_none(), "Code keeps its admitted-content classification");
        for (position, view) in
            views.iter().copied().enumerate().filter(|(_, view)| needs_metric_resolution(*view))
        {
            let independent = metric_summary(view, reads, &request, AnalysisSet::ALL);
            assert_eq!(
                format!("{:?}", summaries[position].as_ref().expect("metric summary")),
                format!("{independent:?}"),
                "{view:?} changed in the one-pass multi-view aggregation"
            );
        }

        // Exercise the integrated population and presentation controls through the report
        // boundary. Include uses the shared pass; Exclude and Only use the filtered path.
        // Content-detected extensionless code also keeps Code's classification distinct.
        // Summary alone does not accept a share threshold, so compare additive views here.
        let views = views.into_iter().filter(|view| *view != ViewSpec::Summary).collect::<Vec<_>>();
        for ignored in [IgnoredEntries::Include, IgnoredEntries::Exclude, IgnoredEntries::Only] {
            for sort in [None, Some(SortKey::Metric("code_lines")), Some(SortKey::Name)] {
                for min_share in [None, Some(ShareThreshold::parse("50%").expect("share"))] {
                    let selection = Selection {
                        filter: Filter { ignored, ..Selection::default().filter },
                        sort,
                        min_share,
                        limit: Some(Bound::Limit(1)),
                        ..Selection::default()
                    };
                    let together = run(&index, &query(&views, selection.clone()));
                    for (position, view) in views.iter().enumerate() {
                        let alone = run(&index, &query(&[*view], selection.clone()));
                        assert_eq!(
                            format!("{:?}", together.sections[position]),
                            format!("{:?}", alone.sections[0]),
                            "{view:?} differs for {selection:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn code_overview_keeps_a_complete_language_table_and_population_contributions() {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("generated")).expect("generated");
        fs::write(root.path().join(".gitignore"), "generated/\n").expect("ignore rules");
        fs::create_dir_all(root.path().join("src")).expect("src");
        fs::write(root.path().join("src/main.rs"), "fn main() {\n}\n// comment\n").expect("rust");
        fs::write(
            root.path().join("generated/app.js"),
            "// Code generated by fixture\nconst answer = 42;\n",
        )
        .expect("javascript");
        fs::write(root.path().join("README.md"), "# Guide\n").expect("documentation");
        fs::write(root.path().join("mystery.widget"), "opaque text\n").expect("unknown type");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest { profile: AnalysisSet::NONE.with_code(), workers: 1 },
        );
        let answer = run(&index, &query(&[ViewSpec::Code], Selection::default()));
        let Section::Code(overview) = &answer.sections[0] else { panic!("code overview") };
        assert_eq!(overview.selected.metrics.code_lines, 3);
        assert_eq!(overview.selected.metrics.comment_lines, 2);
        assert_eq!(overview.selected.analyzed_files, 2);
        assert_eq!(overview.analyzed_languages, 2);
        assert_eq!(overview.unclassified_files, 2); // .gitignore and mystery.widget
        assert_eq!(overview.languages.len(), 2);
        assert_eq!(overview.languages[0].share.denominator, 3);
        assert_eq!(overview.non_ignored.as_ref().expect("classified").metrics.code_lines, 2);
        assert_eq!(overview.ignored.as_ref().expect("classified").metrics.code_lines, 1);
        assert_eq!(overview.unknown.source_files, 0);

        for (population, expected_lines) in
            [(IgnoredEntries::Exclude, 2), (IgnoredEntries::Only, 1)]
        {
            let selected = run(
                &index,
                &query(
                    &[ViewSpec::Code],
                    Selection {
                        filter: Filter { ignored: population, ..Selection::default().filter },
                        ..Selection::default()
                    },
                ),
            );
            let Section::Code(overview) = &selected.sections[0] else { panic!("population") };
            assert_eq!(overview.selected.metrics.code_lines, expected_lines);
            assert!(overview.non_ignored.is_none() && overview.ignored.is_none());
            assert_eq!(overview.unknown.source_files, 0);
        }

        let threshold = run(
            &index,
            &query(
                &[ViewSpec::Code],
                Selection {
                    min_share: Some(ShareThreshold::parse("50%").expect("share")),
                    ..Selection::default()
                },
            ),
        );
        let Section::Code(overview) = &threshold.sections[0] else { panic!("threshold") };
        assert_eq!(overview.selected.metrics.code_lines, 3);
        assert_eq!(overview.total_languages, 1);
        assert_eq!(overview.share_omitted, 1);
        assert_eq!(overview.languages[0].language, "rust");

        let bounded = run(
            &index,
            &query(
                &[ViewSpec::Code],
                Selection { limit: Some(Bound::Limit(0)), ..Selection::default() },
            ),
        );
        let Section::Code(overview) = &bounded.sections[0] else { panic!("bounded") };
        assert_eq!(overview.selected.metrics.code_lines, 3);
        assert_eq!(overview.total_languages, 2);
        assert_eq!(overview.share_omitted, 0);
        assert!(overview.languages.is_empty());

        let code_and_extensions = run(
            &index,
            &query(
                &[ViewSpec::Languages, ViewSpec::Extensions],
                Selection {
                    min_share: Some(ShareThreshold::parse("100%").expect("share")),
                    ..Selection::default()
                },
            ),
        );
        let Section::Metrics { summary, .. } = &code_and_extensions.sections[0] else {
            panic!("languages")
        };
        let Section::Extensions { rows, total, share_omitted, .. } =
            &code_and_extensions.sections[1]
        else {
            panic!("extensions")
        };
        assert_eq!(summary.total.metrics.code_lines, Some(3));
        assert!(summary.rows.is_empty() && summary.total_rows == 0);
        assert_eq!(summary.share_omitted, 2);
        assert!(rows.is_empty() && *total == 0);
        assert!(*share_omitted > 0);

        let reversed_code = run(
            &index,
            &query(&[ViewSpec::Code], Selection { reverse: true, ..Selection::default() }),
        );
        let Section::Code(reversed) = &reversed_code.sections[0] else { panic!("reversed code") };
        assert_eq!(reversed.languages[0].language, "javascript");
        assert_eq!(reversed.languages[1].language, "rust");

        let named_code = run(
            &index,
            &query(
                &[ViewSpec::Code],
                Selection { sort: Some(SortKey::Name), ..Selection::default() },
            ),
        );
        let Section::Code(named) = &named_code.sections[0] else { panic!("named code") };
        assert_eq!(named.languages[0].language, "javascript");
        assert_eq!(named.languages[1].language, "rust");

        let sized_code = run(
            &index,
            &query(
                &[ViewSpec::Code],
                Selection {
                    filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
                    sort: Some(SortKey::Size),
                    ..Selection::default()
                },
            ),
        );
        let Section::Code(sized) = &sized_code.sections[0] else { panic!("sized code") };
        assert_eq!(sized.languages[0].language, "javascript");

        let files = |reverse| {
            let selection = Selection {
                filter: Filter { kinds: vec![EntryKind::File], ..Selection::default().filter },
                sort: Some(SortKey::Metric("code_lines")),
                reverse,
                ..Selection::default()
            };
            run(&index, &query(&[ViewSpec::Files], selection))
        };
        let descending = files(false);
        let Section::Files { rows, .. } = &descending.sections[0] else { panic!("files") };
        assert_eq!(rows[0].path, PathBuf::from("src/main.rs"));
        assert_eq!(rows[0].sort_value, Some(2));
        assert_eq!(rows[1].path, PathBuf::from("generated/app.js"));
        assert_eq!(rows[1].sort_value, Some(1));
        assert!(rows[2..].iter().all(|row| row.sort_value.is_none()));
        let classification = rows[1].classification.as_ref().expect("file classification");
        assert!(classification.flags.generated);

        let ascending = files(true);
        let Section::Files { rows, .. } = &ascending.sections[0] else { panic!("files") };
        assert_eq!((rows[0].sort_value, rows[1].sort_value), (Some(1), Some(2)));
        assert!(rows[2..].iter().all(|row| row.sort_value.is_none()));

        let mut dir_query = query(
            &[ViewSpec::List],
            Selection {
                filter: Filter { kinds: vec![EntryKind::Dir], ..Selection::default().filter },
                sort: Some(SortKey::Metric("code_lines")),
                ..Selection::default()
            },
        );
        dir_query.format = crate::report_format::Format::Json;
        let dirs = run(&index, &dir_query);
        let Section::Files { rows, .. } = &dirs.sections[0] else { panic!("directories") };
        assert_eq!((rows[0].path.as_path(), rows[0].sort_value), (Path::new("src"), Some(2)));
        assert_eq!((rows[1].path.as_path(), rows[1].sort_value), (Path::new("generated"), Some(1)));
    }

    /// A fixture with one ignored directory and five file types, which every analyzer
    /// reads when `analyzed`.
    fn measured_fixture(analyzed: bool) -> (tempfile::TempDir, Index) {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("generated")).expect("generated");
        fs::create_dir_all(root.path().join("src/deep")).expect("src");
        fs::write(root.path().join(".gitignore"), "generated/\n").expect("ignore rules");
        fs::write(root.path().join("src/main.rs"), "fn main() {\n}\n// comment\n").expect("rust");
        fs::write(root.path().join("src/deep/lib.rs"), "pub fn f() {}\n\n").expect("rust");
        fs::write(root.path().join("generated/app.js"), "const answer = 42;\n").expect("js");
        fs::write(root.path().join("README.md"), "# Guide\n\nSome words here.\n").expect("md");
        fs::write(root.path().join("notes.txt"), "plain words\n").expect("text");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        if analyzed {
            crate::content::analyze_index(
                &mut index,
                crate::content::AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 },
            );
        }
        (root, index)
    }

    /// Every tree node of `tree`, the root included, in pre-order.
    fn nodes(tree: &TreeNode) -> Vec<&TreeNode> {
        let mut found = Vec::new();
        let mut pending = vec![tree];
        while let Some(node) = pending.pop() {
            found.push(node);
            pending.extend(node.children.iter().rev());
        }
        found
    }

    #[test]
    fn row_coverage_survives_hidden_children_and_an_exact_type_remainder() {
        use crate::content::{ContentUnit, CoverageReason};

        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("src/hidden")).expect("directories");
        fs::write(root.path().join("src/good.rs"), "fn main() {}\n").expect("valid source");
        fs::write(root.path().join("src/hidden/bad.rs"), b"invalid \xff\n")
            .expect("invalid source");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 },
        );
        let mut request = query(
            &[ViewSpec::List, ViewSpec::Tree],
            Selection {
                depth: Some(Bound::Limit(1)),
                type_mix: Some(Bound::Limit(0)),
                min_share: Some(ShareThreshold::parse("0%").expect("share")),
                ..Selection::default()
            },
        );
        request.format = crate::report_format::Format::Json;
        let answer = run(&index, &request);
        assert!(answer.status.complete, "expected analyzer omissions are not scan failures");
        let Section::Files { rows, .. } = &answer.sections[0] else { panic!("list") };
        let src = rows.iter().find(|row| row.path == Path::new("src")).expect("src");
        let metrics = src.metrics().expect("metrics");
        assert_eq!((metrics.all.files, metrics.all.metric("code_lines")), (2, Some(1)));
        assert_eq!(metrics.unignored, Some(metrics.all));
        for unit in ContentUnit::ALL {
            let coverage = metrics.all.coverage(*unit).expect("enabled unit");
            assert_eq!((coverage.measured_files, coverage.missing_records), (1, 0));
            assert_eq!(
                coverage.outcomes().collect::<BTreeMap<_, _>>(),
                BTreeMap::from([(CoverageReason::Analyzed, 1), (CoverageReason::InvalidUtf8, 1)])
            );
        }
        assert!(src.estimates().expect("words").all.metric("logical_words").is_some());
        assert_eq!(src.type_mix().expect("mix").others.expect("remainder").metrics, *metrics);
        let Section::Tree { root: Some(tree), .. } = &answer.sections[1] else { panic!("tree") };
        let src_node =
            nodes(tree).into_iter().find(|node| node.path == Path::new("src")).expect("src");
        assert!(src_node.children.is_empty(), "the files contributing coverage are hidden");
        assert_eq!(src_node.metrics(), Some(metrics));
        assert_eq!(src_node.type_mix(), src.type_mix());

        let wire = crate::report_format::render(&answer, crate::report_format::Format::Json, false)
            .expect("render");
        assert!(wire.contains("\"measured_files\": 1"), "{wire}");
        assert!(wire.contains("\"invalid_utf8\": 1"), "{wire}");
    }

    #[test]
    fn type_mixes_follow_file_detection_without_changing_name_groups_or_metric_sorting() {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir(root.path().join("src")).expect("src");
        fs::write(
            root.path().join("src/script.inc"),
            "# vim: set filetype=rust:\n// comment\nfn main() {}\n",
        )
        .expect("modeline");
        fs::write(
            root.path().join("src/guide.md"),
            "A [useful guide](https://example.com/long/link).\n",
        )
        .expect("markdown");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 },
        );
        let mut request = query(
            &[ViewSpec::List, ViewSpec::Tree, ViewSpec::Types],
            Selection {
                type_mix: Some(Bound::All),
                sort: Some(SortKey::Metric("document_words")),
                min_share: Some(ShareThreshold::parse("0%").expect("share")),
                ..Selection::default()
            },
        );
        request.format = crate::report_format::Format::Json;
        let answer = run(&index, &request);
        let Section::Files { rows, .. } = &answer.sections[0] else { panic!("list") };
        let file = rows.iter().find(|row| row.path == Path::new("src/script.inc")).expect("file");
        assert_eq!(file.classification.as_ref().expect("detection").file_type.as_str(), "rust");
        for row in rows {
            assert_eq!(
                row.estimates().expect("words").all.metric("document_words"),
                row.sort_value
            );
            if let Some(mix) = row.type_mix() {
                assert_eq!(
                    mix.types.iter().map(|part| part.file_type.as_str()).collect::<BTreeSet<_>>(),
                    BTreeSet::from(["markdown", "rust"])
                );
            }
        }
        let Section::Tree { root: Some(tree), .. } = &answer.sections[1] else { panic!("tree") };
        assert_eq!(tree.type_mix().expect("root mix").types.len(), 2);
        let Section::Metrics { summary, .. } = &answer.sections[2] else { panic!("types") };
        assert!(summary.rows.iter().any(|row| row.id == "unknown:.inc"));
        assert!(summary.rows.iter().any(|row| row.id == "markdown"), "groups stay name-based");
    }

    #[test]
    fn empty_flat_directories_keep_unobserved_unignored_populations_unknown() {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir(root.path().join("empty")).expect("empty directory");
        fs::create_dir(root.path().join("links")).expect("symlink-only directory");
        #[cfg(unix)]
        std::os::unix::fs::symlink("../empty", root.path().join("links/link")).expect("symlink");
        let (mut index, _) = crate::scan::scan_into_index(
            root.path(),
            &crate::ScanConfig { read_controls: false, ..crate::ScanConfig::default() },
        )
        .expect("scan");
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 },
        );
        let mut request = query(
            &[ViewSpec::List, ViewSpec::Tree],
            Selection {
                min_share: Some(ShareThreshold::parse("0%").expect("share")),
                ..Selection::default()
            },
        );
        request.format = crate::report_format::Format::Json;
        let answer = run(&index, &request);
        let Section::Files { rows, .. } = &answer.sections[0] else { panic!("list") };
        let Section::Tree { root: Some(tree), .. } = &answer.sections[1] else { panic!("tree") };
        assert_eq!(rows.iter().filter(|row| row.kind == EntryKind::Dir).count(), 2);
        for row in rows.iter().filter(|row| row.kind == EntryKind::Dir) {
            let node =
                nodes(tree).into_iter().find(|node| node.path == row.path).expect("same node");
            assert_eq!(row.ignored, None);
            assert_eq!(row.metrics().expect("metrics").all.files, 0);
            assert_eq!(row.metrics().expect("metrics").unignored, None);
            assert_eq!(row.estimates().expect("estimates").unignored, None);
            assert_eq!(row.metrics(), node.metrics());
            assert_eq!(row.estimates(), node.estimates());
        }
    }

    #[test]
    fn empty_directories_in_refused_control_scopes_agree_across_views() {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir(root.path().join("empty")).expect("empty directory");
        fs::write(root.path().join(".gitignore"), "*.rs\n").expect("control");
        let config = crate::ScanConfig {
            control_limits: crate::control::ControlLimits {
                line_limit: Some(1),
                ..crate::control::ControlLimits::default()
            },
            ..crate::ScanConfig::default()
        };
        let (mut index, _) = crate::scan::scan_into_index(root.path(), &config).expect("scan");
        let path = Path::new("empty");
        assert!(!index.ignored_classification_complete_below(path));
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 },
        );

        let mut request = query(
            &[ViewSpec::List, ViewSpec::Tree],
            Selection {
                min_share: Some(ShareThreshold::parse("0%").expect("share")),
                ..Selection::default()
            },
        );
        request.format = crate::report_format::Format::Json;
        let answer = run(&index, &request);
        let Section::Files { rows, .. } = &answer.sections[0] else { panic!("list") };
        let Section::Tree { root: Some(tree), .. } = &answer.sections[1] else { panic!("tree") };
        let row = rows.iter().find(|row| row.path == path).expect("directory row");
        let node = nodes(tree).into_iter().find(|node| node.path == path).expect("directory node");
        let measures = row.metrics().expect("directory metrics");
        assert_eq!(measures.all.files, 0);
        assert!(measures.unignored.is_none());
        assert!(node.ignored.is_none());
        assert_eq!(node.metrics(), Some(measures));

        request.views = vec![ViewSpec::Tree];
        let tree_only = run(&index, &request);
        let Section::Tree { root: Some(tree), .. } = &tree_only.sections[0] else { panic!("tree") };
        let node = nodes(tree).into_iter().find(|node| node.path == path).expect("directory node");
        assert!(node.ignored.is_none());
        assert_eq!(node.metrics(), Some(measures));
    }

    #[test]
    fn row_measures_equal_the_sort_value_under_every_metric_sort() {
        let (_root, index) = measured_fixture(true);
        for metric in crate::content::METRICS {
            let mut listed = query(
                &[ViewSpec::List],
                Selection { sort: Some(SortKey::Metric(metric.name)), ..Selection::default() },
            );
            listed.format = crate::report_format::Format::Json;
            let answer = run(&index, &listed);
            let Section::Files { rows, .. } = &answer.sections[0] else { panic!("list") };
            assert!(rows.iter().any(|row| row.sort_value.is_some()), "{} sorts", metric.name);
            for row in rows {
                let measured = match metric.rollup {
                    MetricRollup::Sum => row.metrics().and_then(|m| m.all.metric(metric.name)),
                    MetricRollup::Pooled => row.estimates().and_then(|e| e.all.metric(metric.name)),
                };
                assert_eq!(measured, row.sort_value, "{} on {}", metric.name, row.path.display());
            }
        }
    }

    #[test]
    fn list_rows_measure_what_they_count_in_each_population() {
        let (_root, index) = measured_fixture(true);
        let mut listed = query(&[ViewSpec::List], Selection::default());
        listed.format = crate::report_format::Format::Json;
        let answer = run(&index, &listed);
        let Section::Files { rows, .. } = &answer.sections[0] else { panic!("list") };
        let row = |path: &str| rows.iter().find(|row| row.path == Path::new(path)).expect(path);

        let generated = row("generated").metrics().expect("measured");
        assert_eq!((generated.all.files, generated.all.metric("code_lines")), (1, Some(1)));
        let unignored = generated.unignored.expect("rules were read");
        assert_eq!(
            (unignored.files, unignored.bytes, unignored.metric("code_lines")),
            (0, 0, None)
        );

        let src = row("src").metrics().expect("measured");
        assert_eq!((src.all.files, src.all.metric("code_lines")), (2, Some(3)));
        assert_eq!(src.unignored, Some(src.all), "nothing under src is ignored");
        let main = row("src/main.rs").metrics().expect("measured");
        assert_eq!(main.all.bytes, row("src/main.rs").bytes);
        assert_eq!(main.all.metric("comment_lines"), Some(1));
        // Prose has no code metric, and a pooled metric is not a measure.
        let readme = row("README.md").metrics().expect("measured");
        assert_eq!(
            (readme.all.metric("code_lines"), readme.all.metric("logical_words")),
            (None, None)
        );
        let estimates = row("README.md").estimates().expect("words were requested");
        assert!(estimates.all.metric("document_words").is_some());
        // No type mix was asked for, and a file row never carries one.
        assert!(rows.iter().all(|row| row.type_mix().is_none()));
    }

    #[test]
    fn tree_rows_carry_measures_classification_and_a_conserving_type_mix() {
        let (_root, index) = measured_fixture(true);
        let answer = run(
            &index,
            &query(
                &[ViewSpec::Tree],
                Selection {
                    type_mix: Some(Bound::Limit(1)),
                    min_share: Some(ShareThreshold::parse("0%").expect("share")),
                    ..Selection::default()
                },
            ),
        );
        let Section::Tree { root: Some(tree), .. } = &answer.sections[0] else { panic!("tree") };
        for node in nodes(tree) {
            let metrics = node.metrics().expect("every node is measured");
            assert_eq!(
                (metrics.all.files, metrics.all.bytes, metrics.all.allocated_bytes),
                (node.files, node.bytes, node.allocated),
                "{} measures what it counts",
                node.path.display()
            );
            let ignored = node.ignored.expect("rules were read");
            let unignored = metrics.unignored.expect("known where the ignored share is");
            assert_eq!(unignored.files, node.files - ignored.files);
            assert_eq!(unignored.bytes, node.bytes - ignored.bytes);
            assert!(node.estimates().is_some(), "words were requested");
            if node.kind == EntryKind::File {
                let detection = node.classification.as_ref().expect("a file is classified");
                assert_eq!(detection.file_type, index.classify(&node.path).file_type);
                assert!(node.type_mix().is_none(), "a file is its own type");
            } else {
                assert!(node.classification.is_none());
                let mix = node.type_mix().expect("a directory has a type mix");
                let mut sum = (0, 0);
                for part in mix
                    .types
                    .iter()
                    .map(|share| share.metrics)
                    .chain(mix.others.iter().map(|others| others.metrics))
                {
                    sum = (sum.0 + part.all.files, sum.1 + part.all.bytes);
                }
                assert_eq!(sum, (node.files, node.bytes), "the mix partitions the row");
                assert!(mix.types.len() <= 1);
            }
        }
        let mix = tree.type_mix().expect("root mix");
        // .gitignore, rust, javascript, markdown, and text: five types, one kept.
        let others = mix.others.expect("four left out");
        assert_eq!(others.omitted_distinct_values, 4);
        assert_eq!(mix.types[0].file_type.as_str(), "rust");
        let code = tree.metrics().expect("root").all.metric("code_lines");
        assert_eq!(code, Some(4), "every rust and javascript code line");
    }

    #[test]
    fn a_report_that_asks_for_no_measure_carries_none() {
        let (_root, index) = measured_fixture(false);
        let mut listed = query(&[ViewSpec::List], Selection::default());
        listed.format = crate::report_format::Format::Json;
        let tree = query(&[ViewSpec::Tree], Selection::default());
        for answer in [run(&index, &listed), run(&index, &tree)] {
            match &answer.sections[0] {
                Section::Files { rows, .. } => {
                    assert!(rows.iter().all(|row| row.metrics().is_none()
                        && row.estimates().is_none()
                        && row.type_mix().is_none()));
                }
                Section::Tree { root: Some(tree), .. } => {
                    for node in nodes(tree) {
                        assert!(node.metrics().is_none() && node.estimates().is_none());
                        assert!(node.type_mix().is_none());
                        assert_eq!(node.classification.is_some(), node.kind == EntryKind::File);
                    }
                }
                other => panic!("unexpected section {other:?}"),
            }
        }
    }

    #[test]
    fn a_type_mix_alone_measures_files_and_bytes_and_no_content() {
        let (_root, index) = measured_fixture(false);
        let mut listed = query(
            &[ViewSpec::List],
            Selection { type_mix: Some(Bound::All), ..Selection::default() },
        );
        listed.format = crate::report_format::Format::Json;
        let answer = run(&index, &listed);
        let Section::Files { rows, .. } = &answer.sections[0] else { panic!("list") };
        for row in rows {
            assert!(row.metrics().is_none() && row.estimates().is_none(), "no analysis ran");
            assert_eq!(row.type_mix().is_some(), row.kind == EntryKind::Dir);
        }
        let src = rows.iter().find(|row| row.path == Path::new("src")).expect("src");
        let mix = src.type_mix().expect("a directory row");
        assert!(mix.others.is_none(), "an unbounded mix leaves nothing out");
        let [rust] = mix.types.as_slice() else { panic!("one type under src: {mix:?}") };
        assert_eq!((rust.file_type.as_str(), rust.metrics.all.files), ("rust", 2));
        assert_eq!(rust.metrics.all.metrics().count(), 0, "no content metric was requested");
    }

    #[test]
    fn a_file_only_type_mix_keeps_the_same_bounded_rows_without_measures() {
        let index = sample();
        let mut listed = query(
            &[ViewSpec::Files],
            Selection {
                filter: Filter { kinds: vec![EntryKind::File], ..Selection::default().filter },
                limit: Some(Bound::Limit(2)),
                ..Selection::default()
            },
        );
        listed.format = crate::report_format::Format::Json;
        let without_mix = run(&index, &listed);
        listed.selection.type_mix = Some(Bound::Limit(5));
        let with_mix = run(&index, &listed);
        let before = files_of(&without_mix);
        let after = files_of(&with_mix);
        assert_eq!(after.len(), 2, "the same row bound applies");
        assert_eq!(
            after.iter().map(|row| &row.path).collect::<Vec<_>>(),
            before.iter().map(|row| &row.path).collect::<Vec<_>>()
        );
        for (before, after) in before.iter().zip(&after) {
            assert_eq!(after.kind, EntryKind::File);
            assert_eq!(after.classification, before.classification);
            assert_eq!((after.bytes, after.allocated), (before.bytes, before.allocated));
            assert!(after.measures.is_none(), "a file's classification already names its type");
        }
    }

    #[test]
    fn a_type_mix_needs_a_view_with_directory_rows() {
        let (_root, index) = measured_fixture(true);
        let mixed = |views: &[ViewSpec]| {
            let query =
                query(views, Selection { type_mix: Some(Bound::All), ..Selection::default() });
            report(&index, &crate::test_support::read_of(&index, query), generated_at(), None)
                .map(|_| ())
                .map_err(|error| error.to_string())
        };
        for views in [&[ViewSpec::Summary][..], &[ViewSpec::Largest], &[ViewSpec::Types]] {
            let refused = mixed(views).expect_err("no directory rows");
            assert!(refused.contains("invalid type_mix \"all\":"), "{refused}");
            assert!(refused.contains("list, files, or tree"), "{refused}");
        }
        for views in
            [&[ViewSpec::Tree][..], &[ViewSpec::List], &[ViewSpec::Files, ViewSpec::Summary]]
        {
            mixed(views).expect("a view with directory rows");
        }
    }

    #[test]
    fn code_overview_counts_selected_directory_members_once() {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("src/deep")).expect("directories");
        fs::write(root.path().join("src/main.rs"), "fn main() {}\n").expect("main");
        fs::write(root.path().join("src/deep/keep.rs"), "fn keep() {}\n").expect("keep");
        fs::write(root.path().join("src/deep/skip.rs"), "fn skip() {}\n").expect("skip");
        fs::write(root.path().join("outside.rs"), "fn outside() {}\n").expect("outside");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest { profile: AnalysisSet::NONE.with_code(), workers: 1 },
        );
        let selection = Selection {
            filter: Filter {
                include: vec![pattern("src"), pattern("deep")],
                exclude: vec![pattern("skip.rs")],
                ..Selection::default().filter
            },
            ..Selection::default()
        };
        let answer = run(&index, &query(&[ViewSpec::Code], selection));
        let Section::Code(overview) = &answer.sections[0] else { panic!("code overview") };
        assert_eq!(overview.selected.source_files, 2);
        assert_eq!(overview.selected.analyzed_files, 2);
        assert_eq!(overview.selected.metrics.code_lines, 2);
        assert_eq!(overview.languages.len(), 1);
        assert_eq!(overview.languages[0].selected.source_files, 2);
    }

    #[test]
    fn code_overview_uses_retained_content_detection_for_ambiguous_sources() {
        let root = tempfile::tempdir().expect("root");
        fs::write(root.path().join("ambiguous.h"), "namespace demo { int value; }\n")
            .expect("header");
        fs::write(root.path().join("script.inc"), "# vim: set filetype=rust:\nfn main() {}\n")
            .expect("modeline");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &crate::ScanConfig::default()).expect("scan");
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest { profile: AnalysisSet::NONE.with_code(), workers: 1 },
        );
        let answer = run(&index, &query(&[ViewSpec::Code], Selection::default()));
        let Section::Code(overview) = &answer.sections[0] else { panic!("code overview") };
        assert_eq!(overview.selected.source_files, 2);
        assert_eq!(overview.selected.analyzed_files, 2);
        assert!(overview.languages.iter().any(|row| row.language == "cpp"));
        assert!(overview.languages.iter().any(|row| row.language == "rust"));
    }

    #[test]
    fn refused_control_subtrees_do_not_enter_a_known_ignored_population() {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("guarded")).expect("directory");
        fs::write(root.path().join("known.rs"), "fn known() {}\n").expect("known source");
        fs::write(root.path().join("guarded/.gitignore"), "*.rs\n").expect("refused control");
        fs::write(root.path().join("guarded/uncertain.rs"), "fn uncertain() {}\n")
            .expect("uncertain source");
        let config = crate::ScanConfig {
            control_limits: crate::control::ControlLimits {
                line_limit: Some(1),
                ..crate::control::ControlLimits::default()
            },
            ..crate::ScanConfig::default()
        };
        let (index, _) = crate::scan::scan_into_index(root.path(), &config).expect("scan");
        assert_eq!(index.ignored_classification(Path::new("known.rs")), Some(false));
        assert_eq!(index.ignored_classification(Path::new("guarded/uncertain.rs")), None);
        for selection in [
            Selection::default(),
            Selection {
                filter: Filter { min_size: Some(0), ..Selection::default().filter },
                ..Selection::default()
            },
        ] {
            let report = run(
                &index,
                &query(&[ViewSpec::Summary, ViewSpec::Tree, ViewSpec::Extensions], selection),
            );
            let Section::Summary(summary) = &report.sections[0] else { panic!("summary") };
            let Section::Tree { root: Some(tree), .. } = &report.sections[1] else {
                panic!("tree")
            };
            let Section::Extensions { rows, .. } = &report.sections[2] else {
                panic!("extensions")
            };
            assert_eq!(summary.ignored, None);
            assert_eq!(tree.ignored, None);
            assert_eq!(
                tree.children
                    .iter()
                    .find(|node| node.path == Path::new("known.rs"))
                    .and_then(|node| node.ignored),
                Some(IgnoredTally::default())
            );
            assert!(
                tree.children
                    .iter()
                    .find(|node| node.path == Path::new("guarded"))
                    .is_some_and(|node| node.ignored.is_none())
            );
            assert!(rows.iter().all(|row| row.ignored.is_none()));
            assert!(
                report
                    .notes
                    .iter()
                    .any(|note| note.contains("gitignored subtotals are unavailable"))
            );
            assert!(
                crate::report_format::report_notes(&report)
                    .iter()
                    .all(|note| !note.contains("include gitignored sizes"))
            );
        }
        let hidden_report = run(
            &index,
            &query(
                &[ViewSpec::Tree],
                Selection { depth: Some(Bound::Limit(0)), ..Selection::default() },
            ),
        );
        let Section::Tree { root, omissions, .. } = &hidden_report.sections[0] else {
            panic!("expected tree")
        };
        let hidden = TreeRemainder::from_tree(root.as_deref(), omissions).expect("hidden rows");
        assert!(hidden.bytes.is_some() && hidden.ignored.is_none());
        for population in [IgnoredEntries::Exclude, IgnoredEntries::Only] {
            let answer = run(
                &index,
                &query(
                    &[ViewSpec::Files],
                    Selection {
                        filter: Filter {
                            kinds: vec![EntryKind::File],
                            ignored: population,
                            ..Selection::default().filter
                        },
                        ..Selection::default()
                    },
                ),
            );
            let Section::Files { rows, .. } = &answer.sections[0] else { panic!("files") };
            assert!(rows.iter().all(|row| !row.path.starts_with("guarded")));
            assert_eq!(
                rows.iter().any(|row| row.path == Path::new("known.rs")),
                population == IgnoredEntries::Exclude
            );
        }
    }

    #[test]
    fn a_report_derives_provenance_from_its_index() {
        let index = sample();
        let report = run(&index, &query(&[ViewSpec::Summary], Selection::default()));
        assert_eq!(report.provenance.source, ReportSource::ColdScan);
        assert!(report.status.complete);
        assert!(report.provenance.scan_started_at.is_some());
        assert_eq!(report.provenance.generated_at, generated_at());
        assert_eq!(report.root.as_deref(), Some(Path::new("/root")));
    }

    #[test]
    fn reporting_is_pure_and_repeatable() {
        let index = sample();
        let request = query(&[ViewSpec::Tree, ViewSpec::Extensions], Selection::default());
        assert_eq!(format!("{:?}", run(&index, &request)), format!("{:?}", run(&index, &request)));
    }

    #[test]
    fn metadata_grouping_views_use_the_generic_metric_projection() {
        let index = sample();
        let apparent = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            ..Selection::default()
        };
        let report = run(
            &index,
            &query(&[ViewSpec::Types, ViewSpec::Families, ViewSpec::Languages], apparent),
        );
        let Section::Metrics { summary: types, .. } = &report.sections[0] else {
            panic!("expected type metrics")
        };
        let rust = types.rows.iter().find(|row| row.id == "rust").expect("rust");
        assert_eq!((rust.files, rust.bytes), (3, 350));
        assert_eq!((rust.share.numerator, rust.share.denominator), (350, 657));
        assert_eq!(types.share_metric, ShareMetric::ApparentBytes);

        let Section::Metrics { summary: families, .. } = &report.sections[1] else {
            panic!("expected family metrics")
        };
        assert!(families.rows.iter().any(|row| row.id == "code"));
        assert!(families.rows.iter().any(|row| row.id == "prose"));
        assert_eq!(families.share_metric, ShareMetric::ApparentBytes);

        let Section::Metrics { summary: languages, .. } = &report.sections[2] else {
            panic!("expected language metrics")
        };
        let rust = languages.rows.iter().find(|row| row.id == "rust").expect("rust");
        assert_eq!((rust.files, rust.bytes), (3, 350));
        assert_eq!((rust.share.numerator, rust.share.denominator), (350, 350));
        assert_eq!(languages.share_metric, ShareMetric::ApparentBytes);
    }

    /// The control file's name, spelled once for the fixtures that write one.
    const CONTROL: &str = ".gitignore";

    /// A small tree under a control source ignoring `build/` and `*.log`.
    fn classified_sample() -> Index {
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index
            .apply(&Observation::new(vec![
                Op::ControlUpsert {
                    path: PathBuf::from(CONTROL),
                    source: b"build/\n*.log\n".to_vec(),
                },
                upsert("src", EntryKind::Dir, Attrs::default()),
                upsert("src/main.rs", EntryKind::File, attrs(100, 10)),
                upsert("src/lib.rs", EntryKind::File, attrs(200, 20)),
                upsert("src/debug.log", EntryKind::File, attrs(25, 70)),
                upsert("docs", EntryKind::Dir, Attrs::default()),
                upsert("docs/guide.md", EntryKind::File, attrs(300, 30)),
                upsert("build", EntryKind::Dir, Attrs::default()),
                upsert("build/cache", EntryKind::Dir, Attrs::default()),
                upsert("build/cache/out.bin", EntryKind::File, attrs(1_000, 60)),
            ]))
            .expect("apply");
        index
    }

    /// H186: a directory's children are admitted from their roll-ups before any row is
    /// built, in the order sorting every row would give; the children the share omits are
    /// summed from their facts alone, an ignored tally included; an incomplete child below
    /// the share is admitted regardless; and `complete = false` withholds the sums.
    #[test]
    fn child_rows_admit_from_roll_ups_and_sum_what_the_share_omits() {
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index.apply_ok(&Observation::new(vec![
            Op::ControlUpsert { path: PathBuf::from(CONTROL), source: b"*.log\n".to_vec() },
            upsert("big", EntryKind::Dir, Attrs::default()),
            upsert("big/a", EntryKind::File, attrs(1_000, 10)),
            upsert("small", EntryKind::Dir, Attrs::default()),
            upsert("small/x.log", EntryKind::File, attrs(5, 20)),
            upsert("tiny", EntryKind::Dir, Attrs::default()),
            upsert("tiny/t", EntryKind::File, attrs(3, 30)),
            upsert("f1", EntryKind::File, attrs(200, 40)),
            upsert("f2", EntryKind::File, attrs(2, 50)),
        ]));
        let id = |path: &str| index.lookup(Path::new(path)).expect("an indexed path");
        let measured = |newest_ns, complete| query_subtrees::DirectoryActivity {
            newest: Some(Times { modified: newest_ns, changed: newest_ns }),
            complete,
            children_complete: complete,
            incomplete_dirs: u64::from(!complete),
        };
        let activity = query_subtrees::ActivityTable::of(
            &index,
            [
                (id("big"), measured(10, true)),
                (id("small"), measured(20, true)),
                (id("tiny"), measured(30, false)),
            ],
        );
        // Apparent bytes, so the shares below are the file sizes' rather than their
        // allocated blocks', which round every small file up to one.
        let query = query(
            &[ViewSpec::Tree],
            Selection {
                filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
                ..Selection::default()
            },
        );
        let grand = 1_000 + 5 + 3 + 200 + 2;

        let (rows, omitted) = child_rows(
            index.view(),
            &query,
            None,
            &BTreeMap::new(),
            TreeRecency::Unfiltered(&activity),
            EntryId::ROOT,
            Path::new(""),
            &ShareThreshold::one_percent(),
            grand,
        );
        // 1% of 1,210 is 12.1: `big` and `f1` clear it, `tiny` does not but is incomplete,
        // and the rows come sorted by size, largest first, as the tree sorts them. Each
        // directory row carries its activity and completeness, and a file its own time.
        assert_eq!(
            rows.iter().map(|(row, id)| (row.name.as_str(), row.bytes, *id)).collect::<Vec<_>>(),
            [("big", 1_000, id("big")), ("f1", 200, id("f1")), ("tiny", 3, id("tiny"))]
        );
        assert_eq!(
            rows.iter().map(|(row, _)| (row.time.map(alike), row.complete)).collect::<Vec<_>>(),
            [(Some(10), Some(true)), (Some(40), None), (Some(30), Some(false))]
        );
        assert!(rows.iter().all(|(row, _)| row.path.as_path() == Path::new(&row.name)));
        // `small` and `f2` are below the share: their facts alone, `small` with the ignored
        // file it holds and `f2` with an empty tally, since its classification is known.
        let mut facts: Vec<_> =
            omitted.iter().map(|row| (row.bytes, row.files, row.allocated, row.ignored)).collect();
        facts.sort_unstable_by_key(|(bytes, ..)| *bytes);
        assert_eq!(
            facts,
            [
                (2, 1, 512, Some(IgnoredTally::default())),
                (5, 1, 512, Some(IgnoredTally { files: 1, dirs: 0, bytes: 5, allocated: 512 })),
            ]
        );

        for complete in [true, false] {
            let mut node = TreeNode {
                path: PathBuf::new(),
                name: String::new(),
                kind: EntryKind::Dir,
                entry_ignored: None,
                ignored_from: None,
                bytes: grand,
                allocated: 0,
                files: 5,
                dirs: 3,
                symlinks: 0,
                others: 0,
                incomplete_dirs: 0,
                children_complete: Some(complete),
                ignored: None,
                newest_file: None,
                time: None,
                complete: Some(complete),
                age_ns: None,
                classification: None,
                measures: None,
                children: Vec::new(),
                omissions: Vec::new(),
                truncated: false,
            };
            record_omission(&mut node, TreeOmissionReason::Share, &omitted, None, complete);
            assert!(node.truncated);
            let [omission] = node.omissions.as_slice() else {
                panic!("one Share omission, complete = {complete}: {:?}", node.omissions)
            };
            assert_eq!(omission.reason, TreeOmissionReason::Share);
            assert_eq!(omission.entries, 2);
            let sums = (omission.files, omission.bytes, omission.allocated, omission.ignored);
            let expected = if complete {
                (Some(2), Some(7), Some(1_024), Some(IgnoredSize { bytes: 5, allocated: 512 }))
            } else {
                (None, None, None, None)
            };
            assert_eq!(sums, expected, "complete = {complete}");
        }
    }

    #[test]
    fn tree_entry_classification_is_independent_of_selected_subtree_tallies() {
        let mut index = Index::new_with_scope("/root", crate::test_support::observing_controls());
        index.apply_ok(&Observation::new(vec![
            Op::ControlUpsert {
                path: PathBuf::from(CONTROL),
                source: b"empty/\nzero.txt\n*.log\n".to_vec(),
            },
            upsert("empty", EntryKind::Dir, Attrs::default()),
            upsert("zero.txt", EntryKind::File, attrs(0, 0)),
            upsert("mixed", EntryKind::Dir, Attrs::default()),
            upsert("mixed/ignored.log", EntryKind::File, attrs(5, 5)),
            upsert("mixed/ordinary.rs", EntryKind::File, attrs(7, 7)),
        ]));
        let selection = |ignored| Selection {
            filter: Filter { ignored, ..Selection::default().filter },
            depth: Some(Bound::All),
            breadth: Some(Bound::All),
            limit: Some(Bound::All),
            min_share: Some(ShareThreshold::parse("0%").expect("share")),
            ..Selection::default()
        };
        let included =
            tree_of(&run(&index, &query(&[ViewSpec::Tree], selection(IgnoredEntries::Include))));
        assert_eq!(included.entry_ignored, Some(false));
        let child = |name: &str| included.children.iter().find(|row| row.name == name).expect(name);
        let empty = child("empty");
        assert_eq!((empty.kind, empty.bytes, empty.entry_ignored), (EntryKind::Dir, 0, Some(true)));
        assert_eq!(child("zero.txt").entry_ignored, Some(true));
        let mixed = child("mixed");
        assert_eq!(mixed.entry_ignored, Some(false));
        assert_eq!(mixed.ignored.expect("known").bytes, 5);
        assert_eq!(
            mixed
                .children
                .iter()
                .find(|row| row.name == "ignored.log")
                .expect("ignored leaf")
                .entry_ignored,
            Some(true)
        );

        let only =
            tree_of(&run(&index, &query(&[ViewSpec::Tree], selection(IgnoredEntries::Only))));
        assert_eq!(only.entry_ignored, Some(false));
        let mixed_only = only.children.iter().find(|row| row.name == "mixed").expect("ancestor");
        assert_eq!(mixed_only.entry_ignored, Some(false));
        assert_eq!(mixed_only.ignored.expect("known").bytes, 5);

        let mut unobserved =
            Index::new_with_scope("/root", crate::test_support::not_observing_controls());
        unobserved.apply_ok(&Observation::new(vec![upsert(
            "plain",
            EntryKind::Dir,
            Attrs::default(),
        )]));
        let unknown = tree_of(&run(
            &unobserved,
            &query(&[ViewSpec::Tree], selection(IgnoredEntries::Include)),
        ));
        assert_eq!(unknown.entry_ignored, None);
        assert_eq!(unknown.children[0].entry_ignored, None);
    }

    #[test]
    fn ignored_size_interpretation_note_appears_once_only_when_relevant() {
        let classified = classified_sample();
        for (population, expected) in
            [(IgnoredEntries::Include, 1), (IgnoredEntries::Exclude, 0), (IgnoredEntries::Only, 0)]
        {
            let report = run(
                &classified,
                &query(
                    &[ViewSpec::Summary, ViewSpec::Tree, ViewSpec::Extensions],
                    Selection {
                        filter: Filter { ignored: population, ..Selection::default().filter },
                        depth: Some(Bound::All),
                        min_share: Some(ShareThreshold::parse("0%").expect("share")),
                        ..Selection::default()
                    },
                ),
            );
            let notes = crate::report_format::report_notes(&report);
            assert_eq!(
                notes.iter().filter(|note| note.contains("include gitignored sizes")).count(),
                expected,
                "{population:?}: {notes:?}"
            );
        }
        let mut unobserved =
            Index::new_with_scope("/root", crate::test_support::not_observing_controls());
        unobserved.apply_ok(&Observation::new(vec![upsert(
            "plain.rs",
            EntryKind::File,
            attrs(10, 0),
        )]));
        let blind =
            run(&unobserved, &query(&[ViewSpec::Summary, ViewSpec::Tree], Selection::default()));
        assert!(
            crate::report_format::report_notes(&blind)
                .iter()
                .all(|note| !note.contains("include gitignored sizes"))
        );
    }

    #[test]
    fn tree_remainder_counts_only_unrepresented_root_children() {
        let index = classified_sample();
        let remainder = |selection| {
            let report = run(&index, &query(&[ViewSpec::Tree], selection));
            let Section::Tree { root, omissions, .. } = &report.sections[0] else {
                panic!("expected tree")
            };
            TreeRemainder::from_tree(root.as_deref(), omissions).expect("hidden rows")
        };
        let mixed = remainder(Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            depth: Some(Bound::Limit(1)),
            breadth: Some(Bound::Limit(2)),
            min_share: Some(ShareThreshold::parse("5%").expect("share")),
            ..Selection::default()
        });
        let usage = |ignored: Option<IgnoredSize>| ignored.map(|part| (part.bytes, part.allocated));
        assert_eq!(
            (mixed.files, mixed.bytes, usage(mixed.ignored)),
            (Some(1), Some(300), Some((0, 0)))
        );
        assert_eq!(mixed.reasons, vec![TreeOmissionReason::Breadth]);

        for limit in [Bound::Limit(1), Bound::Limit(0)] {
            let rows = remainder(Selection { limit: Some(limit), ..Selection::default() });
            assert_eq!((rows.bytes, usage(rows.ignored)), (Some(1_625), Some((1_025, 1_536))));
        }
        let excluded = remainder(Selection {
            filter: Filter { ignored: IgnoredEntries::Exclude, ..Selection::default().filter },
            depth: Some(Bound::Limit(0)),
            ..Selection::default()
        });
        assert_eq!((excluded.bytes, excluded.ignored), (Some(600), Some(IgnoredSize::default())));
        let only = remainder(Selection {
            filter: Filter { ignored: IgnoredEntries::Only, ..Selection::default().filter },
            depth: Some(Bound::Limit(0)),
            ..Selection::default()
        });
        assert_eq!((only.bytes, usage(only.ignored)), (Some(1_025), Some((1_025, 1_536))));
    }

    #[test]
    fn colored_tree_populations_share_one_golden() {
        let classified = classified_sample();
        let mut unobserved =
            Index::new_with_scope("/root", crate::test_support::not_observing_controls());
        unobserved.apply_ok(&Observation::new(vec![upsert(
            "plain.rs",
            EntryKind::File,
            attrs(10, 0),
        )]));

        let root = tempfile::tempdir().expect("root");
        fs::create_dir(root.path().join("guarded")).expect("directory");
        fs::write(root.path().join("known.rs"), "K").expect("known file");
        fs::write(root.path().join("guarded/.gitignore"), "*.rs\n").expect("control");
        fs::write(root.path().join("guarded/uncertain.rs"), "U").expect("uncertain file");
        let config = crate::ScanConfig {
            control_limits: crate::control::ControlLimits {
                line_limit: Some(1),
                ..crate::control::ControlLimits::default()
            },
            ..crate::ScanConfig::default()
        };
        let (refused, _) = crate::scan::scan_into_index(root.path(), &config).expect("scan");
        assert_eq!(refused.ignored_classification(Path::new("known.rs")), Some(false));
        assert_eq!(refused.ignored_classification(Path::new("guarded/uncertain.rs")), None);

        let selection = |ignored| Selection {
            filter: Filter { size: SizeMetric::Apparent, ignored, ..Selection::default().filter },
            depth: Some(Bound::Limit(0)),
            ..Selection::default()
        };
        let cases = [
            ("INCLUDE", &classified, selection(IgnoredEntries::Include)),
            (
                "INCLUDE EXPANDED",
                &classified,
                Selection {
                    depth: Some(Bound::Limit(2)),
                    min_share: Some(ShareThreshold::parse("0%").expect("share")),
                    ..selection(IgnoredEntries::Include)
                },
            ),
            ("EXCLUDE", &classified, selection(IgnoredEntries::Exclude)),
            ("ONLY", &classified, selection(IgnoredEntries::Only)),
            ("NO CONTROLS", &unobserved, selection(IgnoredEntries::Include)),
            ("REFUSED CONTROL", &refused, selection(IgnoredEntries::Include)),
        ];
        let mut actual = String::new();
        for (label, index, selection) in cases {
            // Ages are incidental here, and one fixture is written to disk as the test
            // runs. Read each tree a microsecond after its newest activity, so every age is
            // `0s` however long ago the fixture was written. Not at that instant itself: a
            // `SystemTime` is 100 ns apart on Windows, and the instant would be truncated to
            // one before the newest time there, which renders `-0s`.
            let query = query(&[ViewSpec::Tree], selection);
            let newest = tree_of(&run(index, &query))
                .time
                .expect("every tree has activity")
                .get(query.selection.filter.time);
            let mut request = crate::test_support::read_of(index, query);
            request.now = UNIX_EPOCH
                + Duration::from_nanos(u64::try_from(newest).expect("after the epoch"))
                + Duration::from_micros(1);
            let report = report(index, &request, generated_at(), None).expect("report");
            actual.push_str(label);
            actual.push('\n');
            actual.push_str(
                &crate::report_format::render(&report, crate::report_format::Format::Text, true)
                    .expect("colored tree")
                    .replace('\u{1b}', "<ESC>"),
            );
            actual.push('\n');
        }
        assert_eq!(actual, include_str!("../../tests/golden/tree-populations.txt"));
    }

    #[test]
    fn tree_remainder_ignored_share_is_unknown_without_control_observation() {
        let mut index =
            Index::new_with_scope("/root", crate::test_support::not_observing_controls());
        index.apply_ok(&Observation::new(vec![upsert("file", EntryKind::File, attrs(10, 0))]));
        let report = run(
            &index,
            &query(
                &[ViewSpec::Tree],
                Selection { depth: Some(Bound::Limit(0)), ..Selection::default() },
            ),
        );
        let Section::Tree { root, omissions, .. } = &report.sections[0] else {
            panic!("expected tree")
        };
        let hidden = TreeRemainder::from_tree(root.as_deref(), omissions).expect("hidden file");
        assert_eq!((hidden.bytes, hidden.ignored), (Some(10), None));
    }

    fn ignored_of(row: &SummaryRow) -> IgnoredTally {
        row.ignored.expect("an observing index reports an ignored share")
    }

    /// Both tiers report the same ignored share on every row kind that carries one: the
    /// unfiltered tier subtracts the maintained partitions, and the traversal tier counts
    /// the entries it admits.
    #[test]
    fn the_two_tiers_agree_on_the_ignored_share() {
        let index = classified_sample();
        let expected = IgnoredTally { files: 2, dirs: 2, bytes: 1_025, allocated: 1_024 + 512 };
        for selection in [
            Selection::default(),
            Selection {
                filter: Filter { min_size: Some(0), ..Selection::default().filter },
                ..Selection::default()
            },
        ] {
            let unfiltered = selection.is_unfiltered();
            let summary = summary_of(&run(&index, &query(&[ViewSpec::Summary], selection.clone())));
            assert_eq!(ignored_of(&summary), expected, "unfiltered: {unfiltered}");

            let tree = tree_of(&run(&index, &query(&[ViewSpec::Tree], selection.clone())));
            assert_eq!(tree.ignored, Some(expected), "unfiltered: {unfiltered}");
            let child = |name: &str| {
                tree.children.iter().find(|node| node.name == name).expect(name).ignored
            };
            assert_eq!(
                child("build"),
                Some(IgnoredTally { files: 1, dirs: 1, bytes: 1_000, allocated: 1_024 }),
                "an ignored directory is wholly ignored below it, unfiltered: {unfiltered}"
            );
            assert_eq!(
                child("src"),
                Some(IgnoredTally { files: 1, dirs: 0, bytes: 25, allocated: 512 }),
                "unfiltered: {unfiltered}"
            );
            assert_eq!(child("docs"), Some(IgnoredTally::default()), "observed, nothing ignored");

            let rows = types_of(&run(&index, &query(&[ViewSpec::Extensions], selection.clone())));
            let row = |extension: &str| {
                rows.iter().find(|row| row.extension == extension).expect(extension).ignored
            };
            assert_eq!(
                row(".log"),
                Some(IgnoredTally { files: 1, dirs: 0, bytes: 25, allocated: 512 }),
                "unfiltered: {unfiltered}"
            );
            assert_eq!(row(".rs"), Some(IgnoredTally::default()), "unfiltered: {unfiltered}");

            let files = files_of(&run(&index, &query(&[ViewSpec::Files], selection)));
            let flag =
                |path: PathBuf| files.iter().find(|row| row.path == path).map(|row| row.ignored);
            assert_eq!(flag(PathBuf::from("build")), Some(Some(true)));
            assert_eq!(flag(PathBuf::from("src")), Some(Some(false)));
            assert_eq!(flag(["src", "debug.log"].iter().collect()), Some(Some(true)));
            assert_eq!(flag(["build", "cache", "out.bin"].iter().collect()), Some(Some(true)));
        }
    }

    /// Excluding ignored entries and selecting only them split the tree into two parts that
    /// sum to it, and each sizes and ranks its rows by what it selected.
    #[test]
    fn ignored_entries_partition_the_tree_and_rank_by_what_they_select() {
        let index = classified_sample();
        // Apparent, so the ranking is by the distinct sizes the sample wrote rather than by
        // the 512-byte blocks they round up to.
        let apparent = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            ..Selection::default()
        };
        let with = |ignored| {
            let mut __sel = apparent.clone();
            __sel.filter.ignored = ignored;
            __sel
        };
        let summary = |selection| summary_of(&run(&index, &query(&[ViewSpec::Summary], selection)));
        let total = summary(apparent.clone());
        let kept = summary(with(IgnoredEntries::Exclude));
        let only = summary(with(IgnoredEntries::Only));
        assert_eq!(
            (kept.files + only.files, kept.dirs + only.dirs, kept.bytes + only.bytes),
            (total.files, total.dirs, total.bytes)
        );
        assert_eq!(ignored_of(&kept), IgnoredTally::default());
        let whole = ignored_of(&only);
        assert_eq!((whole.files, whole.dirs, whole.bytes), (only.files, only.dirs, only.bytes));

        let ranked = |selection| {
            tree_of(&run(&index, &query(&[ViewSpec::Tree], selection)))
                .children
                .iter()
                .map(|node| (node.name.clone(), node.bytes))
                .collect::<Vec<_>>()
        };
        let row = |name: &str, bytes: u64| (name.to_string(), bytes);
        assert_eq!(
            ranked(apparent.clone()),
            [row("build", 1_000), row("src", 325), row("docs", 300)]
        );
        assert_eq!(
            ranked(with(IgnoredEntries::Exclude)),
            [row("docs", 300), row("src", 300)],
            "unignored sizes rank the rows, with the name breaking the tie"
        );
        assert_eq!(ranked(with(IgnoredEntries::Only)), [row("build", 1_000), row("src", 25)]);
    }

    /// An index that read no rule reports no ignored share on any row, and refuses a
    /// selection by ignored state in the vocabulary of the surface that asked.
    #[test]
    fn an_index_that_observed_no_control_state_has_no_ignored_share_to_select_by() {
        let mut index =
            Index::new_with_scope("/root", crate::test_support::not_observing_controls());
        index
            .apply(&Observation::new(vec![
                upsert("build", EntryKind::Dir, Attrs::default()),
                upsert("build/out.bin", EntryKind::File, attrs(1_000, 60)),
            ]))
            .expect("apply");
        let views = [ViewSpec::Summary, ViewSpec::Tree, ViewSpec::Extensions, ViewSpec::Files];
        let report = run(&index, &query(&views, Selection::default()));
        let Section::Summary(summary) = &report.sections[0] else { panic!("a summary") };
        let Section::Tree { root: Some(tree), .. } = &report.sections[1] else { panic!("a tree") };
        let Section::Extensions { rows: extensions, .. } = &report.sections[2] else {
            panic!("extensions")
        };
        let Section::Files { rows: files, .. } = &report.sections[3] else { panic!("files") };
        assert_eq!(summary.ignored, None);
        assert_eq!(tree.ignored, None);
        assert!(tree.children.iter().all(|node| node.ignored.is_none()));
        assert!(extensions.iter().all(|row| row.ignored.is_none()));
        assert!(files.iter().all(|row| row.ignored.is_none()));

        let exclude = Query {
            selection: Selection {
                filter: Filter { ignored: IgnoredEntries::Exclude, ..Selection::default().filter },
                ..Selection::default()
            },
            views: vec![ViewSpec::Summary],
            ..Query::default()
        };
        let only = Query {
            selection: Selection {
                filter: Filter { ignored: IgnoredEntries::Only, ..Selection::default().filter },
                ..Selection::default()
            },
            ..exclude.clone()
        };
        // The request model refuses such a request before it reaches a reader, in each
        // surface's words (`query_request`'s tests). The library path refuses it too, rather
        // than answering with no rows: a caller that reaches `report` without validating gets
        // the same typed refusal every other surface renders.
        for refused in [exclude, only] {
            assert!(
                matches!(
                    super::report(
                        &index,
                        &crate::test_support::read_of(&index, refused),
                        generated_at(),
                        None
                    ),
                    Err(crate::Error::InvalidRequest(
                        crate::query::RequestError::IgnoredWithoutObservation(_)
                    ))
                ),
                "a selection by ignored state over an unobserving index is refused"
            );
        }
        assert_eq!(summary_of(&run(&index, &query(&views, Selection::default()))).files, 1);
    }

    // ---- several roots --------------------------------------------------------------

    /// An index at `root` holding `entries`, each a path, a kind, and for a file its size
    /// and time.
    fn rooted(root: &str, entries: &[(&str, EntryKind, u64, i64)]) -> Index {
        let mut index = Index::new(root);
        index
            .apply(&Observation::new(
                entries
                    .iter()
                    .map(|(path, kind, size, mtime)| match kind {
                        EntryKind::File => upsert(path, *kind, attrs(*size, *mtime)),
                        _ => upsert(path, *kind, Attrs { mtime_ns: *mtime, ..Attrs::default() }),
                    })
                    .collect(),
            ))
            .expect("apply");
        index
    }

    /// Two disjoint roots, `/docs` and `/src`, labelled `docs` and `src`.
    fn two_roots() -> (Index, Index, Roots) {
        use EntryKind::{Dir, File};
        let docs = rooted(
            "/docs",
            &[
                ("guide.md", File, 300, 30),
                ("api", Dir, 0, 35),
                ("api/index.md", File, 40, 50),
                ("logo.png", File, 9, 7),
            ],
        );
        let src = rooted(
            "/src",
            &[
                ("main.rs", File, 100, 10),
                ("lib.rs", File, 200, 20),
                ("deep", Dir, 0, 3),
                ("deep/nested.rs", File, 50, 40),
                ("notes.md", File, 5, 5),
            ],
        );
        (docs, src, labelled(&[("docs", "/docs"), ("src", "/src")]))
    }

    fn labelled(roots: &[(&str, &str)]) -> Roots {
        Roots::named(
            roots
                .iter()
                .map(|(label, path)| NamedRoot { label: label.into(), path: path.into() })
                .collect(),
        )
    }

    fn run_roots(indexes: &[&Index], roots: &Roots, query: &Query) -> Report {
        let request = crate::test_support::read_of(indexes[0], query.clone());
        let report =
            report_roots(indexes, roots, &request, generated_at(), None).expect("answerable");
        assert_incomplete_rows_are_found(&report, query);
        report
    }

    fn root_trees_of(report: &Report) -> (&RootTrees, &[TreeOmission]) {
        match report.sections.first().expect("a section") {
            Section::Tree { root: None, roots: Some(roots), omissions, .. } => (roots, omissions),
            other => panic!("expected the trees of several roots, got {other:?}"),
        }
    }

    /// Every display bound off, so a section shows everything it counts.
    fn unbounded() -> Selection {
        Selection {
            min_share: Some(ShareThreshold::parse("0%").expect("share")),
            limit: Some(Bound::All),
            depth: Some(Bound::All),
            ..Selection::default()
        }
    }

    /// A tree's rows in pre-order with their size and share-bearing fields, for comparing
    /// trees that differ only in their root's name.
    fn shape(root: &TreeNode) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            out.push(format!(
                "{} {} {} {} {:?} {:?} {:?}",
                node.path.display(),
                node.bytes,
                node.files,
                node.dirs,
                node.time,
                node.age_ns,
                node.omissions
            ));
            stack.extend(node.children.iter().rev());
        }
        out
    }

    /// A report over several roots is the sum of the reports over each: every additive
    /// value adds, every maximum is the maximum, and each root's tree is its own.
    #[test]
    fn several_roots_report_the_sum_of_their_single_root_reports() {
        let (docs, src, roots) = two_roots();
        let both = [&docs, &src];

        let summary =
            summary_of(&run_roots(&both, &roots, &query(&[ViewSpec::Summary], unbounded())));
        let (one, two) = (
            summary_of(&run(&docs, &query(&[ViewSpec::Summary], unbounded()))),
            summary_of(&run(&src, &query(&[ViewSpec::Summary], unbounded()))),
        );
        assert_eq!(
            (summary.files, summary.dirs, summary.bytes, summary.allocated),
            (
                one.files + two.files,
                one.dirs + two.dirs,
                one.bytes + two.bytes,
                one.allocated + two.allocated
            )
        );
        assert_eq!(summary.newest_file.map(alike), Some(50));

        let types =
            types_of(&run_roots(&both, &roots, &query(&[ViewSpec::Extensions], unbounded())));
        let mut expected = BTreeMap::<String, (u64, u64)>::new();
        for index in [&docs, &src] {
            for row in types_of(&run(index, &query(&[ViewSpec::Extensions], unbounded()))) {
                let sum = expected.entry(row.extension).or_default();
                sum.0 += row.files;
                sum.1 += row.bytes;
            }
        }
        let merged: BTreeMap<String, (u64, u64)> =
            types.into_iter().map(|row| (row.extension, (row.files, row.bytes))).collect();
        assert_eq!(merged, expected);
        assert_eq!(merged[".md"], (3, 345), "one bucket counts both roots' Markdown");

        let files = files_of(&run_roots(&both, &roots, &query(&[ViewSpec::Files], unbounded())));
        let mut union: Vec<(usize, PathBuf)> = Vec::new();
        for (root, index) in [&docs, &src].into_iter().enumerate() {
            union.extend(
                files_of(&run(index, &query(&[ViewSpec::Files], unbounded())))
                    .into_iter()
                    .map(|row| (root, row.path)),
            );
        }
        let mut listed: Vec<(usize, PathBuf)> =
            files.iter().map(|row| (row.root, row.path.clone())).collect();
        listed.sort();
        union.sort();
        assert_eq!(listed, union, "every row of each root, once, with its root");

        let report = run_roots(&both, &roots, &query(&[ViewSpec::Tree], unbounded()));
        assert_eq!(report.root, None);
        assert_eq!(report.roots.as_deref(), Some(roots.as_slice()));
        let (trees, top) = root_trees_of(&report);
        assert_eq!(top, []);
        let total = trees.total.expect("a total row");
        assert_eq!(
            (total.bytes, total.files, total.dirs),
            (summary.bytes, summary.files, summary.dirs)
        );
        assert_eq!(total.time.map(alike), Some(50), "the newest activity under any root");
        assert!(total.complete);
        assert_eq!(total.age_ns, Some(i128::from(report.age_reference_ns.expect("now")) - 50));
        for (index, label) in [(&docs, "docs"), (&src, "src")] {
            let alone = tree_of(&run(index, &query(&[ViewSpec::Tree], unbounded())));
            let tree = trees
                .trees
                .iter()
                .find(|tree| tree.tree.name == label)
                .unwrap_or_else(|| panic!("{label} is a row"));
            assert_eq!(report.roots.as_ref().expect("roots")[tree.root].label, Path::new(label));
            assert_eq!(shape(&tree.tree), shape(&alone), "{label}'s tree is its own");
        }
    }

    /// Pooled word statistics merge as sufficient statistics: the combined total's logical
    /// words come from the merged pool, not from adding two rounded estimates.
    #[test]
    fn several_roots_pool_their_word_statistics() {
        let directories: Vec<tempfile::TempDir> =
            (0..2).map(|_| tempfile::tempdir().expect("tempdir")).collect();
        fs::write(directories[0].path().join("a.md"), "# Title\n\nshort words here\n").expect("a");
        fs::write(directories[0].path().join("b.txt"), "x ".repeat(40)).expect("b");
        fs::write(
            directories[1].path().join("c.md"),
            "incomprehensibilities notwithstanding extraordinarily\n",
        )
        .expect("c");
        let indexes: Vec<Index> = directories
            .iter()
            .map(|directory| {
                let root = directory.path().canonicalize().expect("canonical");
                let (mut index, _) =
                    crate::scan::scan_into_index(&root, &crate::ScanConfig::default())
                        .expect("scan");
                crate::content::analyze_index(
                    &mut index,
                    crate::content::AnalysisRequest {
                        profile: AnalysisSet::ALL,
                        ..crate::content::AnalysisRequest::default()
                    },
                );
                index
            })
            .collect();
        let roots = Roots::named(
            indexes
                .iter()
                .enumerate()
                .map(|(position, index)| NamedRoot {
                    label: format!("r{position}").into(),
                    path: index.root_path().to_path_buf(),
                })
                .collect(),
        );
        let documents = |report: &Report| match report.sections.first() {
            Some(Section::Metrics { summary, .. }) => summary.total.clone(),
            other => panic!("expected documents, got {other:?}"),
        };
        let words = query(&[ViewSpec::Documents], unbounded());
        let request = |index: &Index| {
            let mut request = crate::test_support::read_of(index, words.clone());
            request.basis.content = AnalysisSet::ALL;
            request
        };
        let alone: Vec<MetricRow> = indexes
            .iter()
            .map(|index| {
                documents(&report(index, &request(index), generated_at(), None).expect("one"))
            })
            .collect();
        let both = report_roots(
            &indexes.iter().collect::<Vec<_>>(),
            &roots,
            &request(&indexes[0]),
            generated_at(),
            None,
        )
        .expect("both");
        let merged = documents(&both);
        let mut pooled = alone[0].logical_word_stats;
        pooled.add_assign(alone[1].logical_word_stats);
        assert_eq!(merged.logical_word_stats, pooled);
        assert_eq!(merged.files, alone[0].files + alone[1].files);
    }

    /// Roots whose combined totals no `u64` holds are refused, naming the root whose
    /// addition overflowed and the counter, as one root's unrepresentable total is.
    #[test]
    fn combined_totals_past_u64_are_refused_naming_the_root() {
        let roots = [(Path::new("/a"), [1, 1, u64::MAX - 5, 10]), (Path::new("/b"), [1, 1, 5, 10])];
        totals_fit(roots.into_iter()).expect("exactly u64::MAX fits");
        let over = [(Path::new("/a"), [1, 1, u64::MAX - 5, 10]), (Path::new("/b"), [1, 1, 6, 10])];
        match totals_fit(over.into_iter()) {
            Err(crate::Error::UnrepresentableTotal { path, counter }) => {
                assert_eq!((path, counter), (PathBuf::from("/b"), "bytes"));
            }
            other => panic!("expected an unrepresentable total, got {other:?}"),
        }
    }

    /// The ignored share of a sum is unknown when any term's is, never a partial sum.
    #[test]
    fn a_sum_of_roots_withholds_an_ignored_share_any_root_withholds() {
        let known = SummaryRow {
            files: 2,
            bytes: 10,
            ignored: Some(IgnoredTally { files: 1, dirs: 0, bytes: 4, allocated: 4 }),
            newest_file: Some(Times { modified: 3, changed: 10 }),
            ..SummaryRow::default()
        };
        let unknown = SummaryRow { ignored: None, newest_file: None, ..known };
        let both = sum_roots([known, known]);
        assert_eq!(both.ignored.map(|share| share.bytes), Some(8));
        assert_eq!((both.files, both.bytes, both.newest_file), (4, 20, known.newest_file));
        assert_eq!(sum_roots([known, unknown]).ignored, None);
        assert_eq!(sum_roots([unknown, known]).newest_file, known.newest_file);
        // Each clock is the newest of its own, not one root's pair.
        let crossed = SummaryRow { newest_file: Some(Times { modified: 5, changed: 6 }), ..known };
        assert_eq!(
            sum_roots([known, crossed]).newest_file,
            Some(Times { modified: 5, changed: 10 })
        );
        assert_eq!(format!("{:?}", sum_roots([known])), format!("{known:?}"));
    }

    /// A flat view's top rows over several roots are exactly the top rows of their union,
    /// under every key and direction, although each root is bounded on its own first.
    #[test]
    fn a_bounded_flat_view_over_several_roots_is_the_top_of_their_union() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % bound
        };
        let names = ["a", "b", "c", "dd", "e"];
        let indexes: Vec<Index> = (0..3)
            .map(|root| {
                let entries: Vec<(String, EntryKind, u64, i64)> = (0..12)
                    .map(|file| {
                        let name =
                            format!("{}{file}", names[usize::try_from(next(5)).expect("small")]);
                        (
                            name,
                            EntryKind::File,
                            next(6) * 100,
                            i64::try_from(next(4)).expect("small"),
                        )
                    })
                    .collect();
                let borrowed: Vec<(&str, EntryKind, u64, i64)> = entries
                    .iter()
                    .map(|(name, kind, size, mtime)| (name.as_str(), *kind, *size, *mtime))
                    .collect();
                rooted(&format!("/r{root}"), &borrowed)
            })
            .collect();
        // Labels whose order differs from the argument order, so rank is not position.
        let roots = labelled(&[("zeta", "/r0"), ("alpha", "/r1"), ("mid", "/r2")]);
        let both: Vec<&Index> = indexes.iter().collect();
        let key = |row: &FileRow| {
            format!("{}/{}", roots.as_slice()[row.root].label.display(), row.path.display())
        };
        for sort in [SortKey::Size, SortKey::Name, SortKey::Count, SortKey::Time] {
            for reverse in [false, true] {
                let selection = |limit| Selection {
                    sort: Some(sort),
                    reverse,
                    limit: Some(limit),
                    ..Selection::default()
                };
                let everything = files_of(&run_roots(
                    &both,
                    &roots,
                    &query(&[ViewSpec::Files], selection(Bound::All)),
                ));
                for limit in [1, 4, 9, 20] {
                    let top = files_of(&run_roots(
                        &both,
                        &roots,
                        &query(&[ViewSpec::Files], selection(Bound::Limit(limit))),
                    ));
                    let expected: Vec<String> = everything.iter().take(limit).map(key).collect();
                    assert_eq!(
                        top.iter().map(key).collect::<Vec<_>>(),
                        expected,
                        "{sort:?} reverse={reverse} limit={limit}"
                    );
                }
                if sort == SortKey::Name && !reverse {
                    let listed: Vec<String> = everything.iter().map(key).collect();
                    let mut sorted = listed.clone();
                    sorted.sort_by_key(|path| {
                        let (label, rest) = path.split_once('/').expect("labelled");
                        (label.to_owned(), rest.to_owned())
                    });
                    assert_eq!(listed, sorted, "name order is label, then path");
                    assert!(listed[0].starts_with("alpha/"), "{listed:?}");
                }
            }
        }
    }

    /// A root whose newest files are gitignored dependencies, by modification time.
    fn installed_dependencies(root: &Path, offset: u64) -> Index {
        for (path, contents, seconds) in [
            (".gitignore", "deps/\n", 5),
            ("keep-old.txt", "old", 10),
            ("keep-new.txt", "new", 20),
            ("deps/a.js", "a", 30),
            ("deps/b.js", "b", 40),
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().expect("parent")).expect("directories");
            fs::write(&path, contents).expect("fixture");
            fs::File::options()
                .write(true)
                .open(&path)
                .expect("open for timestamp")
                .set_times(
                    fs::FileTimes::new()
                        .set_modified(UNIX_EPOCH + Duration::from_secs(seconds + offset)),
                )
                .expect("set timestamp");
        }
        crate::scan::scan_into_index(root, &crate::ScanConfig::default()).expect("scan").0
    }

    /// What the ranked-recency contract selects from `everything`, in the contract's own
    /// words rather than the view's: order the files by ignored state, then modification
    /// time (newest first, or oldest under `reverse`), then root and path; keep the first
    /// `limit`; show those by time; and count, by a linear scan of every file in time
    /// order, those ahead of the last one shown that are not shown.
    fn ranked_recency(
        everything: &[FileRow],
        limit: usize,
        reverse: bool,
    ) -> (Vec<FileRow>, usize) {
        let by_time = |a: &&FileRow, b: &&FileRow| {
            let order = b
                .times
                .modified
                .cmp(&a.times.modified)
                .then_with(|| a.root.cmp(&b.root))
                .then_with(|| a.path.cmp(&b.path));
            if reverse { order.reverse() } else { order }
        };
        let mut in_time: Vec<&FileRow> = everything.iter().collect();
        in_time.sort_by(by_time);
        let mut shown = in_time.clone();
        shown.sort_by(|a, b| {
            (a.ignored == Some(true)).cmp(&(b.ignored == Some(true))).then_with(|| by_time(a, b))
        });
        shown.truncate(limit);
        shown.sort_by(by_time);
        let passed_over = shown.last().map_or(0, |last| {
            in_time
                .iter()
                .take_while(|row| !std::ptr::eq(**row, *last))
                .filter(|row| !shown.iter().any(|kept| std::ptr::eq(*kept, **row)))
                .count()
        });
        (shown.into_iter().cloned().collect(), passed_over)
    }

    fn recent_of(report: &Report) -> (Vec<FileRow>, usize) {
        match report.sections.first() {
            Some(Section::Files { view: ViewSpec::Recent, rows, ignored_demoted, .. }) => {
                (rows.clone(), *ignored_demoted)
            }
            other => panic!("expected a recent section, got {other:?}"),
        }
    }

    /// `recent` with no sort chosen ranks gitignored files last on every route, as the
    /// engine architecture's ranked-recency contract requires: a bound is filled with
    /// unignored files first, newest first, and only then with ignored ones, and the page
    /// that survives is shown newest first. A dependency install newer than the caller's
    /// own work no longer answers "what changed recently", and the section counts the newer
    /// ignored files it passed over. Not observing ignore rules ranks by time alone.
    #[test]
    fn recent_ranks_gitignored_files_last_and_counts_what_that_left_out() {
        let root = tempfile::tempdir().expect("root");
        let index = installed_dependencies(root.path(), 0);
        let selection = |limit| Selection {
            filter: Filter { time: TimeBasis::Modified, ..Selection::default().filter },
            limit: Some(limit),
            ..Selection::default()
        };
        // Portable spellings, so the expected paths read the same on Windows.
        let names = |rows: &[FileRow]| {
            rows.iter().map(|row| row.path.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>()
        };

        let (everything, demoted) =
            recent_of(&run(&index, &query(&[ViewSpec::Recent], selection(Bound::All))));
        assert_eq!(
            names(&everything),
            ["deps/b.js", "deps/a.js", "keep-new.txt", "keep-old.txt", ".gitignore"],
            "an unbounded page is every file, newest first"
        );
        assert_eq!(demoted, 0);

        for (limit, shown, left_out) in [
            (1, &["keep-new.txt"][..], 2),
            (2, &["keep-new.txt", "keep-old.txt"][..], 2),
            (4, &["deps/b.js", "keep-new.txt", "keep-old.txt", ".gitignore"][..], 1),
            (5, &["deps/b.js", "deps/a.js", "keep-new.txt", "keep-old.txt", ".gitignore"][..], 0),
        ] {
            let report = run(&index, &query(&[ViewSpec::Recent], selection(Bound::Limit(limit))));
            let (rows, demoted) = recent_of(&report);
            assert_eq!(names(&rows), shown, "limit {limit}");
            assert_eq!(demoted, left_out, "limit {limit}");
            // Machine output says so only where the ranking passed something over.
            let json =
                crate::report_format::render(&report, crate::report_format::Format::Json, false)
                    .expect("json");
            assert_eq!(
                json.contains(&format!("\"ignored_demoted\": {left_out},")),
                left_out > 0,
                "limit {limit}: {json}"
            );
            assert_eq!(json.contains("ignored_demoted"), left_out > 0, "limit {limit}");
            assert_eq!((names(&rows), demoted), {
                let (expected, displaced) = ranked_recency(&everything, limit, false);
                (names(&expected), displaced)
            });
        }

        // Excluding ignored files leaves nothing to rank last.
        let excluded = {
            let mut __sel = selection(Bound::Limit(1));
            __sel.filter.ignored = IgnoredEntries::Exclude;
            __sel
        };
        let (rows, demoted) = recent_of(&run(&index, &query(&[ViewSpec::Recent], excluded)));
        assert_eq!((names(&rows), demoted), (vec!["keep-new.txt".to_owned()], 0));

        // `files` sorted by time is a listing, not ranked recency: time order alone.
        let timed = {
            let mut __sel = selection(Bound::Limit(1));
            __sel.filter.kinds = vec![EntryKind::File];
            __sel.sort = Some(SortKey::Time);
            __sel
        };
        let Section::Files { rows, ignored_demoted, .. } =
            &run(&index, &query(&[ViewSpec::Files], timed)).sections[0]
        else {
            panic!("files")
        };
        assert_eq!((names(rows), *ignored_demoted), (vec!["deps/b.js".to_owned()], 0));

        // A scan that read no rules ranks by time alone.
        let (unobserved, _) = crate::scan::scan_into_index(
            root.path(),
            &crate::ScanConfig { read_controls: false, ..crate::ScanConfig::default() },
        )
        .expect("scan without rules");
        let (rows, demoted) =
            recent_of(&run(&unobserved, &query(&[ViewSpec::Recent], selection(Bound::Limit(1)))));
        assert_eq!((names(&rows), demoted), (vec!["deps/b.js".to_owned()], 0));
    }

    /// `--sort` is strict: an explicit key means exactly that order on every view, `recent`
    /// included. Only `recent` with no sort chosen ranks gitignored files last, so under
    /// every key, the content metrics included, in either direction and at every bound, it
    /// is the order `files` lists its regular files in: a bound only cuts that order short,
    /// no file is passed over, no note says one was, and machine output carries no
    /// `ignored_demoted`.
    #[test]
    fn recent_with_any_explicit_sort_is_that_order_alone() {
        let root = tempfile::tempdir().expect("root");
        // A gitignored file that is the largest, the oldest, and the longest, so that under
        // every key, in each direction, a gitignored file orders ahead of one no rule
        // ignores, and ranking gitignored files last would change some page.
        let big = root.path().join("deps/big.js");
        fs::create_dir_all(big.parent().expect("parent")).expect("deps");
        fs::write(&big, "x();\n".repeat(1_000)).expect("big");
        fs::File::options()
            .write(true)
            .open(&big)
            .expect("open for timestamp")
            .set_times(fs::FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(1)))
            .expect("set timestamp");
        let mut index = installed_dependencies(root.path(), 0);
        // A content metric is a key once its analyzer has run.
        crate::content::analyze_index(
            &mut index,
            crate::content::AnalysisRequest {
                profile: AnalysisSet::ALL,
                ..crate::content::AnalysisRequest::default()
            },
        );
        let names = |rows: &[FileRow]| {
            rows.iter().map(|row| row.path.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>()
        };
        // The fixture's files by modification time alone, newest first: an anchor for the
        // listing each key's page is compared with.
        let newest_first =
            ["deps/b.js", "deps/a.js", "keep-new.txt", "keep-old.txt", ".gitignore", "deps/big.js"];
        let keys = [SortKey::Size, SortKey::Count, SortKey::Time, SortKey::Name]
            .into_iter()
            .chain(crate::content::METRICS.iter().map(|metric| SortKey::Metric(metric.name)));
        for key in keys {
            for reverse in [false, true] {
                let selection = |limit| Selection {
                    filter: Filter {
                        time: TimeBasis::Modified,
                        size: SizeMetric::Apparent,
                        ..Selection::default().filter
                    },
                    limit: Some(limit),
                    sort: Some(key),
                    reverse,
                    ..Selection::default()
                };
                // `files` over regular files is a listing, which never ranks: the order an
                // explicit key means.
                let listed = |limit| {
                    let files = {
                        let mut __sel = selection(limit);
                        __sel.filter.kinds = vec![EntryKind::File];
                        __sel
                    };
                    match &run(&index, &query(&[ViewSpec::Files], files)).sections[0] {
                        Section::Files { rows, .. } => names(rows),
                        other => panic!("expected a files section, got {other:?}"),
                    }
                };
                let order = listed(Bound::All);
                if key == SortKey::Time {
                    let mut in_time = newest_first.map(str::to_owned).to_vec();
                    if reverse {
                        in_time.reverse();
                    }
                    assert_eq!(order, in_time, "reverse={reverse}");
                }
                // With no bound `recent` ranks nothing: it is that listing, each row carrying
                // its file's ignored state.
                let (everything, _) =
                    recent_of(&run(&index, &query(&[ViewSpec::Recent], selection(Bound::All))));
                assert_eq!(names(&everything), order, "{key:?} reverse={reverse}");
                let first_ignored = everything.iter().position(|row| row.ignored == Some(true));
                let last_unignored = everything.iter().rposition(|row| row.ignored == Some(false));
                assert!(
                    matches!((first_ignored, last_unignored), (Some(i), Some(u)) if i < u),
                    "{key:?} reverse={reverse}: no gitignored file orders ahead of an unignored \
                     one in {order:?}"
                );
                for limit in 1..=order.len() {
                    let context = format!("{key:?} reverse={reverse} limit={limit}");
                    let report =
                        run(&index, &query(&[ViewSpec::Recent], selection(Bound::Limit(limit))));
                    let (rows, demoted) = recent_of(&report);
                    assert_eq!(names(&rows), order[..limit], "{context}");
                    assert_eq!(names(&rows), listed(Bound::Limit(limit)), "{context}");
                    assert_eq!(demoted, 0, "{context}");
                    assert!(
                        !report
                            .notes
                            .iter()
                            .any(|note| note.contains("gitignored files rank last")),
                        "{context}: {:?}",
                        report.notes
                    );
                    let json = crate::report_format::render(
                        &report,
                        crate::report_format::Format::Json,
                        false,
                    )
                    .expect("json");
                    assert!(!json.contains("ignored_demoted"), "{context}: {json}");
                }
            }
        }
        // With no sort chosen the same page differs: an unignored file comes first.
        let unsorted = Selection {
            filter: Filter { time: TimeBasis::Modified, ..Selection::default().filter },
            limit: Some(Bound::Limit(1)),
            ..Selection::default()
        };
        let (rows, demoted) = recent_of(&run(&index, &query(&[ViewSpec::Recent], unsorted)));
        assert_eq!((names(&rows), demoted), (vec!["keep-new.txt".to_owned()], 2));
    }

    /// Over several roots the ranking applies once, to their union, exactly as over one.
    #[test]
    fn recent_over_several_roots_ranks_their_union() {
        let (first, second) =
            (tempfile::tempdir().expect("first"), tempfile::tempdir().expect("second"));
        let indexes =
            [installed_dependencies(first.path(), 0), installed_dependencies(second.path(), 1)];
        let both: Vec<&Index> = indexes.iter().collect();
        // Each root as its index holds it: Windows canonicalizes a temporary directory's
        // short name and adds the verbatim prefix, and the request must name the same root.
        let roots = Roots::named(vec![
            NamedRoot { label: "one".into(), path: indexes[0].root_path().to_path_buf() },
            NamedRoot { label: "two".into(), path: indexes[1].root_path().to_path_buf() },
        ]);
        let key = |rows: &[FileRow]| {
            rows.iter()
                .map(|row| format!("{}:{}", row.root, row.path.display()))
                .collect::<Vec<_>>()
        };
        // Under `--reverse` the page reads oldest first, and gitignored files still rank last.
        for reverse in [false, true] {
            let selection = |limit| Selection {
                filter: Filter { time: TimeBasis::Modified, ..Selection::default().filter },
                limit: Some(limit),
                reverse,
                ..Selection::default()
            };
            let (everything, _) = recent_of(&run_roots(
                &both,
                &roots,
                &query(&[ViewSpec::Recent], selection(Bound::All)),
            ));
            assert_eq!(everything.len(), 10);
            for limit in 1..=10 {
                let report = run_roots(
                    &both,
                    &roots,
                    &query(&[ViewSpec::Recent], selection(Bound::Limit(limit))),
                );
                let (rows, demoted) = recent_of(&report);
                let (expected, passed_over) = ranked_recency(&everything, limit, reverse);
                assert_eq!(
                    (key(&rows), demoted),
                    (key(&expected), passed_over),
                    "reverse={reverse} limit={limit}"
                );
                let noted =
                    report.notes.iter().any(|note| *note == passed_over_note(passed_over, reverse));
                assert_eq!(noted, passed_over > 0, "{:?}", report.notes);
            }
        }
    }

    /// Several roots under one tree: every root is a row whatever its share, `--depth`
    /// counts below each root, `--breadth` never hides a root, shares are of the total, and
    /// the row limit applies once with the total as the first row.
    #[test]
    fn a_tree_over_several_roots_bounds_once_and_shows_every_root() {
        use EntryKind::{Dir, File};
        // `big/x` is 1.5% of `big`, but 0.5% of the total, so the 1% default omits it.
        let big = rooted("/big", &[("x", File, 15, 1), ("y", File, 985, 2)]);
        let other = rooted("/other", &[("d", Dir, 0, 3), ("d/z", File, 2_000, 4)]);
        let empty = rooted("/empty", &[]);
        let roots = labelled(&[("big", "/big"), ("other", "/other"), ("empty", "/empty")]);
        let all = [&big, &other, &empty];
        // Apparent bytes, so each file's size is exactly what the shares above say.
        let tree = |selection: Selection| {
            let selection = {
                let mut __sel = selection;
                __sel.filter.size = SizeMetric::Apparent;
                __sel
            };
            run_roots(&all, &roots, &query(&[ViewSpec::Tree], selection))
        };
        let names = |trees: &RootTrees| {
            trees.trees.iter().map(|tree| tree.tree.name.clone()).collect::<Vec<_>>()
        };

        let report = tree(Selection::default());
        let (trees, top) = root_trees_of(&report);
        assert_eq!(top, []);
        assert_eq!(names(trees), ["other", "big", "empty"], "by size, the empty root included");
        let big_tree = &trees.trees[1].tree;
        assert_eq!(trees.trees[1].root, 0);
        assert_eq!(
            big_tree.children.iter().map(|child| child.name.as_str()).collect::<Vec<_>>(),
            ["y"],
            "x is under 1% of the total though not of its root"
        );
        assert!(
            TreeRemainder::from_tree(Some(big_tree), &[]).is_some(),
            "its remainder is its own"
        );
        assert_eq!(trees.trees[2].tree.bytes, 0);

        let reversed = tree(Selection { reverse: true, ..Selection::default() });
        assert_eq!(names(root_trees_of(&reversed).0), ["empty", "big", "other"]);
        let by_name = tree(Selection { sort: Some(SortKey::Name), ..Selection::default() });
        assert_eq!(names(root_trees_of(&by_name).0), ["big", "empty", "other"]);

        let shallow = tree(Selection { depth: Some(Bound::Limit(0)), ..Selection::default() });
        let (trees, _) = root_trees_of(&shallow);
        assert_eq!(trees.trees.len(), 3, "depth counts below each root");
        assert!(trees.trees.iter().all(|tree| tree.tree.children.is_empty()));
        let narrow = tree(Selection { breadth: Some(Bound::Limit(1)), ..unbounded() });
        assert_eq!(root_trees_of(&narrow).0.trees.len(), 3, "breadth bounds no root");

        let only_total = tree(Selection { limit: Some(Bound::Limit(1)), ..Selection::default() });
        let (trees, top) = root_trees_of(&only_total);
        assert!(trees.total.is_some() && trees.trees.is_empty());
        assert_eq!((top.len(), top[0].entries, top[0].reason), (1, 3, TreeOmissionReason::Rows));
        assert_eq!(top[0].bytes, Some(3_000));
        let first = tree(Selection { limit: Some(Bound::Limit(2)), ..Selection::default() });
        let (trees, top) = root_trees_of(&first);
        assert_eq!(names(trees), ["other"]);
        assert!(trees.trees[0].tree.children.is_empty(), "its children are past the cap");
        assert_eq!(top[0].entries, 2);
        let none = tree(Selection { limit: Some(Bound::Limit(0)), ..Selection::default() });
        let (trees, top) = root_trees_of(&none);
        assert!(trees.total.is_none() && trees.trees.is_empty());
        assert_eq!((top[0].entries, top[0].bytes), (3, Some(3_000)));
    }

    /// A metric sort measures no root, so roots fall back to their labels, as rows with no
    /// value sort last among rows that have one.
    #[test]
    fn a_metric_sort_orders_roots_by_label() {
        let (mut docs, mut src, _) = two_roots();
        let code = AnalysisSet::NONE.with_code();
        for index in [&mut docs, &mut src] {
            index.prepare_content_analysis(crate::content::AnalysisRequest {
                profile: code,
                ..crate::content::AnalysisRequest::default()
            });
        }
        let by_lines =
            Selection { sort: Some(SortKey::Metric("code_lines")), ..Selection::default() };
        let mut request =
            crate::test_support::read_of(&src, query(&[ViewSpec::Tree], by_lines.clone()));
        request.basis.content = code;
        // `src` is the larger root, so a size sort lists it first; by label it is second.
        let roots = labelled(&[("src", "/src"), ("docs", "/docs")]);
        let names = |report: &Report| {
            root_trees_of(report)
                .0
                .trees
                .iter()
                .map(|tree| tree.tree.name.clone())
                .collect::<Vec<_>>()
        };
        let report =
            report_roots(&[&src, &docs], &roots, &request, generated_at(), None).expect("sorted");
        assert_eq!(names(&report), ["docs", "src"]);
        request.query.selection = Selection { sort: None, ..by_lines };
        let report =
            report_roots(&[&src, &docs], &roots, &request, generated_at(), None).expect("sized");
        assert_eq!(names(&report), ["src", "docs"]);
    }

    #[test]
    fn report_roots_over_one_root_is_the_single_root_report() {
        let index = sample();
        let one = labelled(&[("root", "/root")]);
        for views in
            [&[ViewSpec::Tree][..], &[ViewSpec::Files], &[ViewSpec::Summary, ViewSpec::Extensions]]
        {
            let query = query(views, Selection::default());
            let request = crate::test_support::read_of(&index, query);
            let alone = report(&index, &request, generated_at(), None).expect("one");
            let through =
                report_roots(&[&index], &one, &request, generated_at(), None).expect("roots");
            for format in [crate::report_format::Format::Json, crate::report_format::Format::Text] {
                assert_eq!(
                    crate::report_format::render(&through, format, false).expect("render"),
                    crate::report_format::render(&alone, format, false).expect("render"),
                    "{views:?} {format:?}"
                );
            }
            assert!(through.roots.is_none() && through.root.is_some());
        }
    }

    #[test]
    fn report_roots_refuses_indexes_that_are_not_the_roots() {
        let (docs, src, roots) = two_roots();
        let request =
            crate::test_support::read_of(&docs, query(&[ViewSpec::Tree], Selection::default()));
        for indexes in [&[&src, &docs][..], &[&docs]] {
            assert!(matches!(
                report_roots(indexes, &roots, &request, generated_at(), None),
                Err(crate::Error::InvalidRequest(RequestError::RootMismatch { .. }))
            ));
        }
    }

    /// Indexes opened under different scan scopes have no one scope to report under, and
    /// are refused rather than reported under the first one's (review B4 on #192).
    #[test]
    fn report_roots_refuses_indexes_under_different_scopes() {
        let (docs, _, roots) = two_roots();
        let shallow =
            Index::new_with_scope("/src", ScanScope { max_depth: Some(1), ..ScanScope::default() });
        let request =
            crate::test_support::read_of(&docs, query(&[ViewSpec::Tree], Selection::default()));
        assert!(matches!(
            report_roots(&[&docs, &shallow], &roots, &request, generated_at(), None),
            Err(crate::Error::InvalidRequest(RequestError::RootScopesDiffer { first, other }))
                if first == Path::new("/docs") && other == Path::new("/src")
        ));
    }

    /// Indexes read into one report are compared against the roots' identities as each
    /// was walked, and one that entered another root through an alias is refused, as a
    /// several-root report refuses the walk that did (review D3 on #192): `/srv` beside
    /// `/mnt/view/x`, where `/mnt/view` is `/srv/data` bound elsewhere. One that only
    /// listed the directory, at the scan depth, counted nothing twice.
    #[test]
    fn report_roots_refuses_an_index_that_entered_another_root() {
        let identity = |dev, inode| Attrs { inode, dev, ..Attrs::default() };
        let roots = Roots::identified(vec![
            (NamedRoot { label: "srv".into(), path: "/srv".into() }, (1, 3)),
            (NamedRoot { label: "view/x".into(), path: "/mnt/view/x".into() }, (1, 30)),
        ]);
        let inner = rooted("/mnt/view/x", &[("f", EntryKind::File, 1, 1)]);
        let outer = |entered: bool| {
            let mut ops = vec![
                upsert("data", EntryKind::Dir, identity(1, 10)),
                upsert("data/x", EntryKind::Dir, identity(1, 30)),
            ];
            if entered {
                ops.push(upsert("data/x/f", EntryKind::File, attrs(1, 1)));
            }
            let mut index = Index::new("/srv");
            index.apply_ok(&Observation::new(ops));
            index
        };
        let (entered, listed) = (outer(true), outer(false));
        let request =
            crate::test_support::read_of(&entered, query(&[ViewSpec::Tree], Selection::default()));
        assert!(matches!(
            report_roots(&[&entered, &inner], &roots, &request, generated_at(), None),
            Err(crate::Error::InvalidRequest(RequestError::RootReachedInside { inner, outer, at }))
                if inner == Path::new("view/x")
                    && outer == Path::new("srv")
                    && at == Path::new("srv").join("data").join("x")
        ));
        report_roots(&[&listed, &inner], &roots, &request, generated_at(), None)
            .expect("listed, not entered");
    }

    /// A flat row's size is a layout decision: the root index rides in padding, and the
    /// next 8-byte field grows every row a walk builds (review C13 on #192). Pinned where
    /// the layout is known.
    ///
    /// 192 bytes: the row's 16-byte alignment (its `i128` age) rounds any 8-byte field up
    /// to 16, so its second clock ([`FileRow::times`]) and `status_observed` took it from
    /// 176. Kept on the row because sorting and windowing a flat view by either clock read
    /// it there, and rows are built only for admitted entries.
    #[cfg(all(unix, target_pointer_width = "64"))]
    #[test]
    fn a_flat_row_keeps_its_size() {
        assert_eq!(std::mem::size_of::<FileRow>(), 192);
    }

    /// Coverage over several roots adds its counts and keeps each refusal's root, and a
    /// note naming a refused file's directory puts that root's label before it.
    #[test]
    fn ignore_coverage_over_several_roots_adds_and_labels_its_refusals() {
        use crate::control::{
            ControlLimits, ControlObservation, ControlRefusalReason, RefusedControl,
        };
        let observed = |refused: Vec<&str>| {
            ControlCoverage::Observed(ControlObservation {
                limits: ControlLimits::default(),
                applied: 2,
                rules: 5,
                refused: refused.len() as u64,
                refusals: refused
                    .into_iter()
                    .map(|path| RefusedControl {
                        root: 0,
                        path: PathBuf::from(path),
                        reason: ControlRefusalReason::Budget,
                    })
                    .collect(),
            })
        };
        let merged =
            merge_ignore_rules(vec![observed(vec!["a/.gitignore"]), observed(vec![".gitignore"])]);
        let ControlCoverage::Observed(merged) = merged else { panic!("observed") };
        assert_eq!((merged.applied, merged.rules, merged.refused), (4, 10, 2));
        assert_eq!(
            merged
                .refusals
                .iter()
                .map(|refusal| (refusal.root, refusal.path.clone()))
                .collect::<Vec<_>>(),
            [(0, PathBuf::from("a/.gitignore")), (1, PathBuf::from(".gitignore"))]
        );
        let roots = labelled(&[("docs", "/docs"), ("src", "/src")]);
        let (note, _) = refused_controls_note(
            &ControlCoverage::Observed(merged),
            &AxisNames::FLAGS,
            Some(roots.as_slice()),
        )
        .expect("a note");
        // Joined as every text path is, so with `\` on Windows.
        let affected = format!("affected: {}, src", Path::new("docs").join("a").display());
        assert!(note.ends_with(&affected), "{note}");
        let many: Vec<String> = (0..40).map(|i| format!("d{i}/.gitignore")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let ControlCoverage::Observed(bounded) =
            merge_ignore_rules(vec![observed(many.clone()), observed(many)])
        else {
            panic!("observed")
        };
        assert_eq!((bounded.refused, bounded.refusals.len()), (80, crate::MAX_RETAINED_ISSUES));
        assert!(!bounded.lists_every_refusal());
        assert_eq!(
            merge_ignore_rules(vec![ControlCoverage::NotObserved, ControlCoverage::NotObserved]),
            ControlCoverage::NotObserved
        );
    }

    /// Status over several roots: complete when every root is, the first incomplete root's
    /// coverage, errors in root order within the retention bound, every drop counted.
    #[test]
    fn status_over_several_roots_merges_in_root_order_within_the_bound() {
        let failed = |paths: &[&str], omitted| TreeStatus {
            complete: false,
            coverage: crate::Coverage::Partial(crate::CoverageReason::Inaccessible),
            errors: paths
                .iter()
                .map(|path| {
                    crate::query::StatusIssue::of_one_root(crate::Issue::provider_failure(
                        Some(Path::new(path)),
                        "denied".to_owned(),
                    ))
                })
                .collect(),
            errors_omitted: omitted,
        };
        let complete = TreeStatus {
            complete: true,
            coverage: crate::Coverage::Complete,
            errors: Vec::new(),
            errors_omitted: 0,
        };
        let merged = TreeStatus::merge(vec![complete.clone(), failed(&["a", "b"], 3)]);
        assert!(!merged.complete);
        assert_eq!(merged.coverage, crate::Coverage::Partial(crate::CoverageReason::Inaccessible));
        assert_eq!(merged.errors.iter().map(|detail| detail.root).collect::<Vec<_>>(), [1, 1]);
        assert_eq!(merged.errors_omitted, 3);
        let paths: Vec<String> = (0..40).map(|i| format!("p{i:02}")).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let bounded = TreeStatus::merge(vec![failed(&paths, 1), failed(&paths, 2)]);
        assert_eq!(bounded.errors.len(), crate::MAX_RETAINED_ISSUES);
        assert_eq!(bounded.errors[39].root, 0);
        assert_eq!(bounded.errors[40].root, 1);
        assert_eq!(bounded.errors_omitted, 1 + 2 + (80 - 64));
        assert!(TreeStatus::merge(vec![complete.clone(), complete]).complete);
    }

    #[test]
    fn skipping_row_measures_preserves_every_human_format_rendering_exactly() {
        use crate::report_format::{Format, render};
        type HumanParityCase = (&'static [ViewSpec], Format, Option<SortKey>, Option<Bound>, bool);

        let (_root, index) = measured_fixture(true);
        let (_root_b, index_b) = measured_fixture(true);
        let roots = labelled(&[
            ("a", index.root_path().to_str().expect("utf8")),
            ("b", index_b.root_path().to_str().expect("utf8")),
        ]);

        let cases: &[HumanParityCase] = &[
            (&[ViewSpec::Summary, ViewSpec::Code, ViewSpec::Tree], Format::Text, None, None, false),
            (&[ViewSpec::List], Format::Tree, None, Some(Bound::All), false),
            (&[ViewSpec::Files], Format::Paths, None, None, false),
            (&[ViewSpec::Files], Format::Long, None, None, false),
            (&[ViewSpec::Largest], Format::Text, None, None, false),
            (
                &[ViewSpec::Files],
                Format::Text,
                Some(SortKey::Metric("code_lines")),
                Some(Bound::All),
                false,
            ),
            (
                &[ViewSpec::Files],
                Format::Text,
                Some(SortKey::Metric("document_words")),
                None,
                false,
            ),
            (
                &[ViewSpec::Tree],
                Format::Tree,
                Some(SortKey::Metric("code_lines")),
                Some(Bound::All),
                false,
            ),
            (&[ViewSpec::Summary, ViewSpec::Tree], Format::Text, None, Some(Bound::All), true),
            (
                &[ViewSpec::List],
                Format::Tree,
                Some(SortKey::Metric("document_words")),
                Some(Bound::All),
                true,
            ),
            (&[ViewSpec::Files], Format::Paths, None, None, true),
            (&[ViewSpec::Files], Format::Long, None, None, true),
        ];

        for &(views, format, sort, type_mix, multi_root) in cases {
            let mut query = query(
                views,
                Selection {
                    sort,
                    type_mix,
                    min_share: Some(ShareThreshold::parse("0%").expect("share")),
                    ..Selection::default()
                },
            );
            query.format = format;
            let request = crate::test_support::read_of(&index, query);
            let (indexes, labels): (&[&Index], Option<&Roots>) =
                if multi_root { (&[&index, &index_b], Some(&roots)) } else { (&[&index], None) };
            let measured =
                read_indexes_with_row_measures(indexes, labels, &request, generated_at(), true)
                    .expect("measured");
            let skipped =
                read_indexes_with_row_measures(indexes, labels, &request, generated_at(), false)
                    .expect("skipped");
            assert!(!measured.row_measures_omitted);
            assert!(skipped.row_measures_omitted);
            assert_eq!(
                render(&skipped, format, false).expect("render skipped"),
                render(&measured, format, false).expect("render measured"),
                "{views:?} {format:?} sort={sort:?} type_mix={type_mix:?} multi_root={multi_root}"
            );
            for section in &skipped.sections {
                match section {
                    Section::Files { rows, .. } => {
                        assert!(rows.iter().all(|row| row.measures.is_none()));
                    }
                    Section::Tree { root: Some(tree), .. } => {
                        assert!(nodes(tree).into_iter().all(|node| node.measures.is_none()));
                    }
                    Section::Tree { roots: Some(forest), .. } => {
                        for root_tree in &forest.trees {
                            assert!(
                                nodes(&root_tree.tree)
                                    .into_iter()
                                    .all(|node| node.measures.is_none())
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn multi_root_forest_capping_before_finish_tree_rows_preserves_surviving_measures() {
        let (_root_a, index_a) = measured_fixture(true);
        let (_root_b, index_b) = measured_fixture(true);
        let roots = labelled(&[
            ("a", index_a.root_path().to_str().expect("utf8")),
            ("b", index_b.root_path().to_str().expect("utf8")),
        ]);
        for limit in
            [Bound::Limit(0), Bound::Limit(1), Bound::Limit(2), Bound::Limit(4), Bound::All]
        {
            for sort in [None, Some(SortKey::Metric("code_lines"))] {
                let mut q = query(
                    &[ViewSpec::Tree],
                    Selection {
                        limit: Some(limit),
                        sort,
                        type_mix: Some(Bound::Limit(2)),
                        min_share: Some(ShareThreshold::parse("0%").expect("share")),
                        ..Selection::default()
                    },
                );
                q.format = crate::report_format::Format::Json;
                let request = crate::test_support::read_of(&index_a, q);
                let answer = read_indexes_with_row_measures(
                    &[&index_a, &index_b],
                    Some(&roots),
                    &request,
                    generated_at(),
                    true,
                )
                .expect("multi-root tree");
                let (forest, omissions) = root_trees_of(&answer);
                match limit {
                    Bound::Limit(0) => {
                        assert!(forest.total.is_none());
                        assert!(forest.trees.is_empty());
                        assert_ne!(omissions, []);
                    }
                    Bound::Limit(1) => {
                        assert!(forest.total.is_some());
                        assert!(forest.trees.is_empty());
                        assert_ne!(omissions, []);
                    }
                    _ => {
                        assert!(forest.total.is_some());
                        assert!(!forest.trees.is_empty());
                        for root_tree in &forest.trees {
                            for node in nodes(&root_tree.tree) {
                                let metrics = node.metrics().expect("surviving node measured");
                                assert_eq!(metrics.all.files, node.files);
                                if node.kind == EntryKind::File {
                                    assert!(node.classification.is_some());
                                } else {
                                    assert!(node.type_mix().is_some());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn root_trees_budget_crosses_roots_and_drops_incomplete_discarded_totals() {
        use EntryKind::{Dir, File};

        // (a) Three complete roots whose shared row budget keeps root 0 in full, caps
        // root 1 mid-tree, and discards root 2 with `remaining == 0`.
        let alpha = rooted("/alpha", &[("a1", File, 2_000, 10), ("a2", File, 1_000, 20)]);
        let beta = rooted(
            "/beta",
            &[("b1", File, 1_000, 10), ("b2", File, 600, 20), ("b3", File, 400, 30)],
        );
        let gamma = rooted(
            "/gamma",
            &[("sub", Dir, 0, 5), ("sub/c1", File, 300, 10), ("c2", File, 200, 20)],
        );
        let roots = labelled(&[("alpha", "/alpha"), ("beta", "/beta"), ("gamma", "/gamma")]);
        let selection = Selection {
            filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
            min_share: Some(ShareThreshold::parse("0%").expect("share")),
            limit: Some(Bound::Limit(6)),
            ..Selection::default()
        };
        let report =
            run_roots(&[&alpha, &beta, &gamma], &roots, &query(&[ViewSpec::Tree], selection));
        assert!(report.status.complete);

        let (forest, top) = root_trees_of(&report);
        let total = forest.total.expect("total row");
        assert!(total.complete);
        assert_eq!((total.files, total.dirs, total.bytes), (7, 1, 5_500));

        // 1 total row + 3 rows in `alpha` (full) + 2 rows in `beta` (root + b1) = 6.
        assert_eq!(
            forest.trees.iter().map(|t| (t.root, t.tree.name.as_str())).collect::<Vec<_>>(),
            [(0, "alpha"), (1, "beta")]
        );
        assert_eq!(nodes(&forest.trees[0].tree).len(), 3);
        assert_eq!(nodes(&forest.trees[1].tree).len(), 2);
        assert_eq!(
            1 + forest.trees.iter().map(|t| nodes(&t.tree).len()).sum::<usize>(),
            6,
            "total plus kept tree rows match the exact row budget"
        );

        let alpha_tree = &forest.trees[0].tree;
        assert_eq!(
            alpha_tree.children.iter().map(|child| child.name.as_str()).collect::<Vec<_>>(),
            ["a1", "a2"]
        );
        assert!(!alpha_tree.truncated);
        assert_eq!(alpha_tree.omissions, []);

        let beta_tree = &forest.trees[1].tree;
        assert_eq!(
            beta_tree.children.iter().map(|child| child.name.as_str()).collect::<Vec<_>>(),
            ["b1"]
        );
        assert!(beta_tree.truncated);
        assert_eq!(beta_tree.omissions.len(), 1);
        assert_eq!(beta_tree.omissions[0].reason, TreeOmissionReason::Rows);
        assert_eq!(beta_tree.omissions[0].entries, 2);
        assert_eq!(beta_tree.omissions[0].files, Some(2));
        assert_eq!(beta_tree.omissions[0].bytes, Some(1_000));
        assert_eq!(
            beta_tree.omissions[0].allocated,
            Some(attrs(600, 20).allocated + attrs(400, 30).allocated)
        );

        assert_eq!(top.len(), 1);
        assert_eq!(top[0].reason, TreeOmissionReason::Rows);
        assert_eq!(top[0].entries, 1);
        assert_eq!(top[0].files, Some(2));
        assert_eq!(top[0].bytes, Some(500));
        assert_eq!(top[0].allocated, Some(attrs(300, 10).allocated + attrs(200, 20).allocated));

        // (b) An incomplete discarded root beside a complete discarded root drops `top`
        // omission totals to `None` while keeping `entries` exact, in either discard order.
        let denied = |root: &str, path: &str| {
            crate::Error::io(
                Path::new(root).join(path),
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "failed listing"),
            )
        };
        let kept = rooted("/kept", &[("big", File, 5_000, 10)]);
        for (complete_size, partial_size) in [(2_000, 500), (500, 2_000)] {
            let complete_cut = rooted("/complete", &[("ok", File, complete_size, 10)]);
            let mut partial_cut =
                rooted("/partial", &[("ok", File, partial_size, 10), ("denied", Dir, 0, 5)]);
            partial_cut.set_initial_scan_freshness(&[denied("/partial", "denied")]);
            assert_eq!(
                partial_cut.state().coverage,
                crate::Coverage::Partial(crate::CoverageReason::Inaccessible)
            );

            let partial_roots =
                labelled(&[("kept", "/kept"), ("complete", "/complete"), ("partial", "/partial")]);
            let capped = Selection {
                filter: Filter { size: SizeMetric::Apparent, ..Selection::default().filter },
                min_share: Some(ShareThreshold::parse("0%").expect("share")),
                limit: Some(Bound::Limit(2)),
                ..Selection::default()
            };
            let report = run_roots(
                &[&kept, &complete_cut, &partial_cut],
                &partial_roots,
                &query(&[ViewSpec::Tree], capped),
            );
            assert!(!report.status.complete);
            let (forest, top) = root_trees_of(&report);
            assert!(!forest.total.expect("total row").complete);
            assert_eq!(
                forest.trees.iter().map(|t| t.tree.name.as_str()).collect::<Vec<_>>(),
                ["kept"]
            );
            assert_eq!(top.len(), 1);
            assert_eq!(top[0].reason, TreeOmissionReason::Rows);
            assert_eq!(top[0].entries, 2);
            assert_eq!(top[0].files, None);
            assert_eq!(top[0].bytes, None);
            assert_eq!(top[0].allocated, None);
            assert_eq!(top[0].ignored, None);
        }
    }

    #[test]
    fn count_unfiltered_index_matches_count_members_across_controls_and_subtree_pruning() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("src/nested")).expect("dirs");
        std::fs::create_dir_all(dir.path().join("ignored_dir")).expect("ignored dir");
        std::fs::create_dir_all(dir.path().join("pruned_branch")).expect("pruned dir");
        std::fs::write(dir.path().join(".gitignore"), b"ignored_dir/\n*.log\n").expect("gi");
        std::fs::write(dir.path().join("Makefile"), b"all:\n\techo hi\n").expect("mk");
        std::fs::write(dir.path().join("src/lib.rs"), b"pub fn a() {}\n").expect("rs");
        std::fs::write(dir.path().join("src/header.h"), b"namespace demo { class Widget {}; }\n")
            .expect("cpp header");
        std::fs::write(dir.path().join("src/nested/data.xyz123"), b"12345").expect("unk");
        std::fs::write(dir.path().join("src/nested/debug.log"), b"ignored").expect("log");
        std::fs::write(dir.path().join("ignored_dir/inside.rs"), b"fn b() {}\n").expect("ign");
        std::fs::write(dir.path().join("pruned_branch/other.md"), b"# Title\n\nSome prose.\n")
            .expect("md");

        let (normal_index, _) =
            crate::scan::scan_into_index(dir.path(), &crate::ScanConfig::default()).expect("scan");
        #[cfg(unix)]
        let normal_index = {
            use std::os::unix::ffi::OsStrExt;
            let mut normal_index = normal_index;
            let non_utf8 = PathBuf::from(std::ffi::OsStr::from_bytes(b"src/nested/bad_\xff.rs"));
            normal_index
                .apply(&crate::Observation::new(vec![crate::Op::Upsert {
                    path: non_utf8,
                    kind: EntryKind::File,
                    attrs: crate::Attrs { size: 10, allocated: 4096, ..crate::Attrs::default() },
                }]))
                .expect("apply non-utf8");
            normal_index
        };
        let basis = crate::query::Basis::new(
            dir.path().canonicalize().expect("canon"),
            crate::query::Scope::default(),
            AnalysisSet::ALL,
        );
        let delivery = crate::query::Delivery::new(crate::CachePolicy::Off, None);
        let (analyzed_index, _) = crate::open(&basis, &delivery).expect("open analyzed");
        let tight_limits =
            crate::ControlLimits { budget: Some(4), ..crate::ControlLimits::default() };
        let (refused_index, _) = crate::scan::scan_into_index(
            dir.path(),
            &crate::ScanConfig { control_limits: tight_limits, ..crate::ScanConfig::default() },
        )
        .expect("refused scan");
        assert!(normal_index.all_controls_known());
        assert!(!refused_index.all_controls_known());

        for (index, analysis) in [
            (&normal_index, AnalysisSet::NONE),
            (&refused_index, AnalysisSet::NONE),
            (&analyzed_index, AnalysisSet::ALL),
        ] {
            let view = index.view();
            let members = every_entry(view, false);
            let held =
                index.content().and_then(|tier| tier.admit(&index.content_identity(analysis)));
            let measuring =
                RowMeasuring::for_request(analysis, Some(Bound::Limit(3))).expect("type mix");
            // (a) Full displayed tree including ROOT and files.
            // Use `Path::join` so relative row paths carry the platform separator,
            // matching `every_entry` and `RowTallies`'s raw encoded-byte keys on Windows.
            let src_nested = Path::new("src").join("nested");
            let src_header = Path::new("src").join("header.h");
            let full_rows: Vec<(&Path, EntryKind)> = vec![
                (Path::new(""), EntryKind::Dir),
                (Path::new("src"), EntryKind::Dir),
                (src_nested.as_path(), EntryKind::Dir),
                (Path::new("ignored_dir"), EntryKind::Dir),
                (Path::new("Makefile"), EntryKind::File),
                (src_header.as_path(), EntryKind::File),
            ];
            let mut expected =
                count_members(view, held, measuring, &members, full_rows.iter().copied());
            let mut actual =
                count_unfiltered_index(view, held, measuring, full_rows.iter().copied());
            for &(path, kind) in &full_rows {
                let known = if kind == EntryKind::Dir {
                    index.ignored_classification_complete_below(path)
                } else {
                    index.ignored_classification(path).is_some()
                };
                assert_eq!(actual.finish(path, known), expected.finish(path, known), "{path:?}");
            }

            // (b) Subset list without ROOT, exercising `needed_dirs` subtree pruning.
            let subset_rows: Vec<(&Path, EntryKind)> = vec![
                (src_nested.as_path(), EntryKind::Dir),
                (Path::new("Makefile"), EntryKind::File),
            ];
            let mut expected =
                count_members(view, held, measuring, &members, subset_rows.iter().copied());
            let mut actual =
                count_unfiltered_index(view, held, measuring, subset_rows.iter().copied());
            for &(path, kind) in &subset_rows {
                let known = if kind == EntryKind::Dir {
                    index.ignored_classification_complete_below(path)
                } else {
                    index.ignored_classification(path).is_some()
                };
                assert_eq!(actual.finish(path, known), expected.finish(path, known), "{path:?}");
            }
        }
    }

    #[test]
    fn file_row_and_tree_node_carry_canonical_portable_path() {
        let mut index = Index::new("/root");
        let ops = vec![
            Op::Upsert {
                path: PathBuf::from("dir%1"),
                kind: EntryKind::Dir,
                attrs: Attrs::default(),
            },
            Op::Upsert {
                path: PathBuf::from("dir%1/a%b.py"),
                kind: EntryKind::File,
                attrs: Attrs { size: 40, allocated: 40, ..Attrs::default() },
            },
            #[cfg(unix)]
            Op::Upsert {
                path: PathBuf::from("dir%1/a\\b.py"),
                kind: EntryKind::File,
                attrs: Attrs { size: 60, allocated: 60, ..Attrs::default() },
            },
        ];
        index.apply_ok(&Observation::new(ops));
        let query = Query { views: vec![ViewSpec::Tree, ViewSpec::Files], ..Query::default() };
        let request = crate::query::Request::new(
            crate::query::Basis::held_by(&index),
            query,
            std::time::SystemTime::UNIX_EPOCH,
        );
        let report =
            report(&index, &request, std::time::SystemTime::UNIX_EPOCH, None).expect("report");
        let files = report
            .sections
            .iter()
            .find_map(|s| match s {
                Section::Files { rows, .. } => Some(rows),
                _ => None,
            })
            .expect("files section");
        let pct_row = files.iter().find(|r| r.path == Path::new("dir%1/a%b.py")).expect("pct row");
        assert_eq!(pct_row.portable_path().as_str(), "dir%251/a%25b.py");
        #[cfg(unix)]
        {
            let bs_row =
                files.iter().find(|r| r.path == Path::new("dir%1/a\\b.py")).expect("bs row");
            assert_eq!(bs_row.portable_path().as_str(), "dir%251/a%5Cb.py");
        }
        let tree = report
            .sections
            .iter()
            .find_map(|s| match s {
                Section::Tree { root: Some(root), .. } => Some(root),
                _ => None,
            })
            .expect("tree section");
        assert_eq!(tree.portable_path().as_str(), "");
        let dir_node = tree.children.iter().find(|n| n.path == Path::new("dir%1")).expect("dir%1");
        assert_eq!(dir_node.portable_path().as_str(), "dir%251");
    }
}
