//! Which retained entries a query considers, and how its results are shaped.
//!
//! Selection is evaluated at view time against the index that a scan already built, never
//! during the walk. That split is what makes filters cheap and the cache reusable: scope
//! decides what is observed and cached, so one snapshot answers every selection, and
//! changing `--include` never invalidates anything. It is the same reasoning as tagging
//! ignored entries rather than pruning them.
//!
//! All admission predicates live on one unified [`Filter`], compiled once into a
//! [`CompiledFilter`] against `(mode, read_controls, registry, identity)` so `Flat`,
//! `Aggregate`, `Report`, the command line, and graph extraction evaluate one consistent
//! admission and directory-pruning contract.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::classify::{NameClassification, TypeRegistry};
use crate::engine_contract::{EntryKind, EntryPath, Error, PortablePath, Result, TimeBasis, Times};
use crate::query::query_glob::Pattern;

/// Which size metric a report or filter answers in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum SizeMetric {
    /// Bytes the file's contents occupy logically.
    Apparent,
    /// Bytes the filesystem allocated, which sparse files and clones make differ.
    Allocated,
}

impl SizeMetric {
    /// Stable label, the inverse of [`parse_size_metric`](crate::query::parse_size_metric).
    ///
    /// `const` so a surface can declare the default metric's spelling from the defaults
    /// table rather than writing the word out again: the command line's `--size` help said
    /// `allocated` in a literal of its own.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Apparent => "apparent",
            Self::Allocated => "allocated",
        }
    }

    /// One entry's own size in this metric.
    pub(crate) const fn of(self, attrs: &crate::Attrs) -> u64 {
        match self {
            Self::Apparent => attrs.size,
            Self::Allocated => attrs.allocated,
        }
    }
}

/// Allocated, from the request model's defaults table.
///
/// Read from the table rather than declared here, because this was the one place the
/// default was apparent: every surface answered in allocated bytes, and a Rust caller or
/// an opened-root read that named no metric got a different answer to the same request.
impl Default for SizeMetric {
    fn default() -> Self {
        crate::query::Request::DEFAULTS.size
    }
}

/// Whether directory size and time predicates read the directory's own attributes or its
/// eligible subtree measurement.
///
/// Making this basis explicit eliminates silent disagreement between entry-level
/// projections (`Flat` and `Aggregate`, which evaluate entry-own attributes) and report
/// projections (`Report`, which measures subtrees by default unless `Own` is requested).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[non_exhaustive]
pub enum DirectoryMetricBasis {
    /// Evaluate directories on their own inode size and timestamps.
    #[default]
    Own,
    /// Evaluate directories on their eligible subtree bytes and newest activity.
    Subtree,
}

impl DirectoryMetricBasis {
    /// Every basis, in declaration order.
    pub const ALL: &'static [Self] = &[Self::Own, Self::Subtree];

    /// Parse the library's spelling: `own` or `subtree`.
    pub fn parse(value: &str) -> std::result::Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "own" => Ok(Self::Own),
            "subtree" => Ok(Self::Subtree),
            _ => Err("expected one of own, subtree".to_owned()),
        }
    }

    /// Stable label, the inverse of [`Self::parse`].
    pub const fn label(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Subtree => "subtree",
        }
    }
}

/// Which extension level [`ViewSpec::Extensions`](crate::query::ViewSpec::Extensions) tallies.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[non_exhaustive]
pub enum ExtensionLevel {
    /// Raw final dotted component (preserving `.tar.*`), fdu's historical default.
    #[default]
    Raw,
    /// Name-owned logical extension from [`NameClassification::logical_extension`].
    Logical,
    /// Registry-declared canonical extension from [`NameClassification::canonical_extension`].
    Canonical,
}

impl ExtensionLevel {
    /// Every level, in declaration order.
    pub const ALL: &'static [Self] = &[Self::Raw, Self::Logical, Self::Canonical];

    /// Parse the library's spelling: `raw`, `logical`, or `canonical`.
    pub fn parse(value: &str) -> std::result::Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "raw" => Ok(Self::Raw),
            "logical" => Ok(Self::Logical),
            "canonical" => Ok(Self::Canonical),
            _ => Err("expected one of raw, logical, canonical".to_owned()),
        }
    }

    /// Stable label, the inverse of [`Self::parse`].
    pub const fn label(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Logical => "logical",
            Self::Canonical => "canonical",
        }
    }
}

/// Which key results are ordered by.
///
/// A key is strict: it gives exactly that order on every view,
/// [`ViewSpec::Recent`](crate::query::ViewSpec::Recent) included. Naming the key a view
/// would choose anyway is therefore not the same as naming none: `recent` ranks gitignored
/// files last only when [`Selection::sort`] is `None`, and under `Some(SortKey::Time)` it
/// is time order alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SortKey {
    /// Bytes, in the selected metric.
    #[default]
    Size,
    /// Entry counts.
    Count,
    /// Newest time, on the clock [`Filter::time`] names: tree, list, and code rows, each of
    /// which carries the time its column shows. Type, extension, family, language, and
    /// document rows carry none: beside a view that has a time, as in `--view full`, they
    /// keep size order under a note. The summary, age bands, and filesystems have a fixed
    /// order, which no sort changes. A request in which the sort would order no view, because
    /// it has only these views, is refused.
    Time,
    /// Path or name, lexicographically.
    Name,
    /// One numeric content metric named by the shared metric registry.
    Metric(&'static str),
}

impl SortKey {
    /// Stable label, the inverse of [`parse_sort`](crate::query::parse_sort): a metric
    /// key's is the metric's registered name.
    ///
    /// A surface that types its sort keys reads this to learn which key a spelling the
    /// grammar accepted names, so it need not restate the grammar's trimming and case
    /// rules to find out.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Size => "size",
            Self::Count => "count",
            Self::Time => "time",
            Self::Name => "name",
            Self::Metric(name) => name,
        }
    }
}

/// An inclusive-start, exclusive-end window over one entry timestamp, in nanoseconds since
/// the Unix epoch.
///
/// Half-open on purpose: `[since, before)` composes without double-counting when a caller
/// walks a tree in windows, and the inclusive start is the safe side for sync — a file
/// whose time equals the watermark re-lists, because duplicates are cheap and omissions
/// are not.
///
/// It bounds an entry's time on the clock [`Filter::time`] names.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct TimeWindow {
    /// Inclusive lower bound.
    pub since: Option<i64>,
    /// Exclusive upper bound.
    pub before: Option<i64>,
}

impl TimeWindow {
    /// Whether a timestamp falls inside the window.
    pub fn contains(&self, time_ns: i64) -> bool {
        self.since.is_none_or(|since| time_ns >= since)
            && self.before.is_none_or(|before| time_ns < before)
    }

    /// Whether the window constrains anything at all.
    pub fn is_unbounded(&self) -> bool {
        self.since.is_none() && self.before.is_none()
    }

    /// Whether the window admits no timestamp at all (`since >= before`).
    pub fn is_empty(&self) -> bool {
        matches!((self.since, self.before), (Some(since), Some(before)) if since >= before)
    }
}

/// Which entries a query considers by their `.gitignore` classification.
///
/// Selection rather than scope, like every other filter: the scan classifies every entry
/// and the index keeps both partitions, so choosing one never costs a rescan. An ignored
/// directory's descendants are all ignored, so rejecting entries one at a time prunes
/// exactly the subtrees `git` would.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum IgnoredEntries {
    /// Every entry, ignored or not. Rows carry their ignored share.
    #[default]
    Include,
    /// Only entries no `.gitignore` rule ignores.
    Exclude,
    /// Only entries a `.gitignore` rule ignores.
    Only,
}

impl IgnoredEntries {
    /// Whether an entry with this classification passes.
    pub const fn admits(self, ignored: bool) -> bool {
        match self {
            Self::Include => true,
            Self::Exclude => !ignored,
            Self::Only => ignored,
        }
    }

    /// Parse the library's spelling: `include`, `exclude`, or `only`.
    ///
    /// The expectation only, as [`crate::query::ViewSpec::parse`] returns it, so each
    /// surface names its own knob in front of it.
    pub fn parse(value: &str) -> std::result::Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "include" => Ok(Self::Include),
            "exclude" => Ok(Self::Exclude),
            "only" => Ok(Self::Only),
            _ => Err("expected one of include, exclude, only".to_string()),
        }
    }

    /// Stable label, the inverse of [`Self::parse`].
    pub const fn label(self) -> &'static str {
        match self {
            Self::Include => "include",
            Self::Exclude => "exclude",
            Self::Only => "only",
        }
    }
}

/// A bound that may be unlimited.
///
/// `--depth all` and `-n all` are spelled the same way as their numeric forms rather than
/// as a separate flag, so "how deep" and "how many" stay single questions.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Bound {
    /// No limit.
    #[default]
    All,
    /// At most this many.
    Limit(usize),
}

impl Bound {
    /// Whether a zero-based index is within the bound.
    pub fn admits(self, index: usize) -> bool {
        match self {
            Self::All => true,
            Self::Limit(limit) => index < limit,
        }
    }

    /// The bound as a count, when it has one.
    pub fn limit(self) -> Option<usize> {
        match self {
            Self::All => None,
            Self::Limit(limit) => Some(limit),
        }
    }
}

/// An exact decimal percentage used only to select displayed rows.
///
/// Digits are kept as entered so comparisons never round a 1% boundary through a
/// floating-point conversion, including on very large byte counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareThreshold {
    whole: u8,
    fractional: Vec<u8>,
}

impl ShareThreshold {
    /// The ordinary tree threshold.
    pub fn one_percent() -> Self {
        Self { whole: 1, fractional: Vec::new() }
    }

    /// Parse a finite percentage from 0% through 100%.
    pub fn parse(value: &str) -> Option<Self> {
        let digits = value.trim().strip_suffix('%')?;
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        if whole.is_empty()
            || !whole.bytes().all(|byte| byte.is_ascii_digit())
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
            || (digits.contains('.') && fraction.is_empty())
        {
            return None;
        }
        let whole: u8 = whole.parse().ok()?;
        if whole > 100 || (whole == 100 && fraction.bytes().any(|digit| digit != b'0')) {
            return None;
        }
        Some(Self { whole, fractional: fraction.bytes().map(|digit| digit - b'0').collect() })
    }

    /// Whether `part` contributes at least this share of `whole`.
    pub fn admits(&self, part: u64, whole: u64) -> bool {
        if self.whole == 0 && self.fractional.iter().all(|digit| *digit == 0) {
            return true;
        }
        if whole == 0 {
            return false;
        }
        let numerator = u128::from(part) * 100;
        let denominator = u128::from(whole);
        let integral = numerator / denominator;
        if integral != u128::from(self.whole) {
            return integral > u128::from(self.whole);
        }
        let mut remainder = numerator % denominator;
        for digit in &self.fractional {
            remainder *= 10;
            let actual = remainder / denominator;
            if actual != u128::from(*digit) {
                return actual > u128::from(*digit);
            }
            remainder %= denominator;
        }
        true
    }

    /// At least as many parts as this threshold can admit out of one whole they partition,
    /// or `None` when it bounds nothing this arithmetic can state.
    pub(crate) fn admitted_parts_bound(&self) -> Option<u64> {
        const PLACES: usize = 18;
        let places = self.fractional.len().min(PLACES);
        let scale = 10_u128.pow(u32::try_from(places).expect("at most 18 places"));
        let spelled = self.fractional[..places]
            .iter()
            .fold(u128::from(self.whole), |value, digit| value * 10 + u128::from(*digit));
        if spelled == 0 {
            return None;
        }
        u64::try_from((100 * scale).div_ceil(spelled)).ok()
    }

    /// Stable spelling for request serialization.
    pub fn label(&self) -> String {
        let mut out = self.whole.to_string();
        if !self.fractional.is_empty() {
            out.push('.');
            for digit in &self.fractional {
                out.push(char::from(b'0' + *digit));
            }
        }
        out.push('%');
        out
    }
}

/// Directory subtree scope on a [`Filter`], matching descendants of `path`.
///
/// Distinct from [`PortablePathPrefix`] so `src` never aliases `src-old`. The index root
/// (`""`) is always a traversal boundary; a non-root subtree directory is itself a
/// selectable directory candidate when `include_self` is set and [`Filter::kinds`] admits
/// directories.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
#[non_exhaustive]
pub struct SubtreeScope {
    /// Validated directory path relative to the root (`""` for the root itself).
    pub path: EntryPath,
    /// Whether a non-root subtree directory itself may match as a selectable entry.
    pub include_self: bool,
}

impl SubtreeScope {
    /// Scope descendants beneath `path`, excluding `path` itself.
    pub fn new(path: impl Into<EntryPath>) -> Self {
        Self { path: path.into(), include_self: false }
    }

    /// Scope `path` and its descendants, admitting a non-root `path` itself when kinds allow.
    pub fn including_self(path: impl Into<EntryPath>) -> Self {
        Self { path: path.into(), include_self: true }
    }

    /// Set whether a non-root subtree directory itself is a selectable candidate.
    #[must_use]
    pub const fn with_include_self(mut self, include_self: bool) -> Self {
        self.include_self = include_self;
        self
    }

    pub(crate) fn retained_heap_bytes(&self) -> usize {
        match &self.path {
            EntryPath::Portable(portable) => portable.retained_heap_bytes(),
            EntryPath::Native(path) => path.capacity(),
        }
    }
}

/// A validated lexical prefix over canonical [`PortablePath`] strings.
///
/// Matches any entry whose canonical `portable_path` starts with this string. Rejects raw
/// backslashes, leading or repeated slashes, traversal segments, and prefixes truncated
/// inside or containing non-canonical `%XX` percent-escapes.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct PortablePathPrefix(String);

impl PortablePathPrefix {
    /// Parse and validate a lexical prefix over canonical portable paths.
    pub fn parse(input: &str) -> Result<Self> {
        let invalid = |hint: &str| Error::InvalidValue {
            kind: "portable path prefix",
            value: input.to_owned(),
            hint: hint.to_owned(),
        };
        if input.is_empty() {
            return Ok(Self(String::new()));
        }
        if input.starts_with('/') {
            return Err(invalid("portable path prefix must be relative with no leading slash"));
        }
        if input.contains('\\') {
            return Err(invalid("portable path prefix must escape backslashes as %5C"));
        }
        if input.contains('\0') {
            return Err(invalid("portable path prefix must not contain NUL bytes"));
        }
        let segments: Vec<&str> = input.split('/').collect();
        for (index, segment) in segments.iter().enumerate() {
            let is_last = index + 1 == segments.len();
            if segment.is_empty() {
                if !is_last {
                    return Err(invalid("portable path prefix must not contain empty segments"));
                }
                continue;
            }
            if !is_last && (*segment == "." || *segment == "..") {
                return Err(invalid("portable path prefix must not contain traversal segments"));
            }
            if is_last && *segment == ".." {
                return Err(invalid("portable path prefix must not end with `..`"));
            }
        }
        let bytes = input.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                if i + 2 >= bytes.len() {
                    return Err(invalid(
                        "portable path prefix must not be truncated inside a percent-escape",
                    ));
                }
                let Some(hi) = upper_hex(bytes[i + 1]) else {
                    return Err(invalid(
                        "portable path prefix percent-escapes must use uppercase hex digits",
                    ));
                };
                let Some(lo) = upper_hex(bytes[i + 2]) else {
                    return Err(invalid(
                        "portable path prefix percent-escapes must use uppercase hex digits",
                    ));
                };
                let decoded = (hi << 4) | lo;
                if decoded < 0x80 && decoded != b'%' && decoded != b'\\' {
                    return Err(invalid(
                        "portable path prefix contains a non-canonical percent-escape",
                    ));
                }
                i += 3;
            } else {
                i += 1;
            }
        }
        Ok(Self(input.to_owned()))
    }

    /// Borrow the validated prefix string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether `portable` starts with this prefix.
    pub fn matches(&self, portable: &str) -> bool {
        portable.starts_with(&self.0)
    }

    /// Tight exclusive upper bound for range-seeking a `BTreeMap<PortablePath, _>`.
    pub(crate) fn range_upper_bound(&self) -> std::ops::Bound<String> {
        next_lexicographical_prefix(&self.0)
    }

    /// Longest complete directory prefix guaranteed to contain every matching entry,
    /// decoded to a native relative path (`None` when the prefix has no `/` boundary).
    pub(crate) fn directory_anchor(&self) -> Option<PathBuf> {
        let slash = self.0.rfind('/')?;
        let dir_portable = &self.0[..slash];
        PortablePath::parse(dir_portable).ok().map(|p| p.to_native_path())
    }

    pub(crate) fn retained_heap_bytes(&self) -> usize {
        self.0.capacity()
    }
}

/// Compute the tight exclusive upper bound for every valid UTF-8 string starting with `prefix`.
pub(crate) fn next_lexicographical_prefix(prefix: &str) -> std::ops::Bound<String> {
    if prefix.is_empty() {
        return std::ops::Bound::Unbounded;
    }
    let mut chars: Vec<char> = prefix.chars().collect();
    while let Some(last) = chars.pop() {
        let next_scalar = match u32::from(last) {
            0x0010_FFFF => continue,
            0xD7FF => 0xE000,
            other => other + 1,
        };
        if let Some(next_char) = char::from_u32(next_scalar) {
            chars.push(next_char);
            return std::ops::Bound::Excluded(chars.into_iter().collect());
        }
    }
    std::ops::Bound::Unbounded
}

const fn upper_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// One basename or extension identity predicate on [`Filter::names`].
///
/// All entries in [`Filter::names`] compose with logical OR and admit regular files only.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
#[non_exhaustive]
pub enum NamePredicate {
    /// Logical extension with leading dot (e.g. `.tar.gz`, `.v2.zip`), matched ASCII
    /// case-insensitively against [`NameClassification::logical_extension`].
    LogicalExtension(String),
    /// Canonical lowercase final dotted suffix with leading dot (e.g. `.rs`, `.c++`),
    /// matched ASCII case-insensitively against the entry's final dotted component.
    TerminalSuffix(String),
    /// Exact basename (e.g. `Makefile`), matched ASCII case-insensitively.
    ExactName(String),
}

impl NamePredicate {
    fn retained_heap_bytes(&self) -> usize {
        match self {
            Self::LogicalExtension(value)
            | Self::TerminalSuffix(value)
            | Self::ExactName(value) => value.capacity(),
        }
    }

    fn matches(&self, name: &str) -> bool {
        match self {
            Self::LogicalExtension(expected) => crate::classify::logical_ext(OsStr::new(name))
                .is_some_and(|extension| extension.eq_ignore_ascii_case(expected)),
            Self::TerminalSuffix(expected) => {
                terminal_suffix(name).is_some_and(|suffix| suffix.eq_ignore_ascii_case(expected))
            }
            Self::ExactName(expected) => name.eq_ignore_ascii_case(expected),
        }
    }
}

/// Which projection family a [`Filter`] is being compiled for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FilterEvaluationMode {
    /// Entry-level projections (`Flat`, `Aggregate`), which evaluate directories on own
    /// attributes only and reject [`DirectoryMetricBasis::Subtree`].
    EntryOwn,
    /// Report projections (`Report`, CLI, graph), which default directories to
    /// [`DirectoryMetricBasis::Subtree`] unless [`DirectoryMetricBasis::Own`] is requested.
    Report,
}

/// Unified admission-only filter shared across `Flat`, `Aggregate`, `Report`, the CLI,
/// and graph extraction.
///
/// Composition truth table:
/// - Within each list (`include`, `ancestor_names`, `names`, `kinds`): logical **OR**
///   (empty means unconstrained).
/// - Across classification lists (`kind_ids`, `family_ids`, `group_ids`): one combined
///   classification predicate — logical **OR** across all supplied IDs, admitting regular
///   files only.
/// - Across distinct axes (`ignored`, size range, `kinds`, `window`, `include`, `subtree`,
///   `path_prefix`, `ancestor_names`, `names`, classification): logical **AND**.
/// - Exclusions (`exclude` globs): always win over `include` and every other axis, and
///   prune excluded directories' entire subtrees on every projection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Filter {
    /// Entries to consider by `.gitignore` classification.
    pub ignored: IgnoredEntries,
    /// Smallest size, inclusive, in [`Self::size`] metric.
    pub min_size: Option<u64>,
    /// Largest size, inclusive, in [`Self::size`] metric.
    pub max_size: Option<u64>,
    /// Which size metric size bounds (and inherited report views) read.
    pub size: SizeMetric,
    /// Entry kinds to admit; empty means every kind.
    pub kinds: Vec<EntryKind>,
    /// Half-open `[since, before)` time window on [`Self::time`]'s clock.
    pub window: TimeWindow,
    /// Which clock time windows (and inherited report views) read.
    pub time: TimeBasis,
    /// Glob patterns an entry must match at least one of, when non-empty.
    pub include: Vec<Pattern>,
    /// Glob patterns that exclude an entry (and prune excluded directories).
    pub exclude: Vec<Pattern>,
    /// Optional directory subtree scope (`src` never aliases `src-old`).
    pub subtree: Option<SubtreeScope>,
    /// Optional lexical portable-path prefix.
    pub path_prefix: Option<PortablePathPrefix>,
    /// Exact ancestor path-component names to admit (OR within list).
    pub ancestor_names: Vec<String>,
    /// Basename and extension predicates (OR within list, regular files only).
    pub names: Vec<NamePredicate>,
    /// Registry kind IDs to admit (combined OR with `family_ids` and `group_ids`, files only).
    pub kind_ids: Vec<String>,
    /// Registry family IDs to admit (combined OR with `kind_ids` and `group_ids`, files only).
    pub family_ids: Vec<String>,
    /// Registry group IDs to admit (combined OR with `kind_ids` and `family_ids`, files only).
    pub group_ids: Vec<String>,
    /// Explicit directory size/time metric policy (`None` defaults to `Own` on `Flat` and
    /// `Aggregate`, and `Subtree` on `Report`).
    pub directory_metrics: Option<DirectoryMetricBasis>,
}

impl Filter {
    /// Add one terminal suffix, refusing any spelling that could never match.
    pub fn admit_terminal_extension(&mut self, value: impl Into<String>) -> Result<()> {
        let value = value.into();
        if self.names.iter().any(
            |pred| matches!(pred, NamePredicate::TerminalSuffix(existing) if existing == &value),
        ) {
            return Err(refusal(TERMINAL_KIND, &value, TERMINAL_UNIQUE));
        }
        check_value(TERMINAL_KIND, &value, TERMINAL_RULES)?;
        self.names.push(NamePredicate::TerminalSuffix(value));
        Ok(())
    }

    /// Add one logical extension predicate, refusing invalid spellings.
    pub fn admit_logical_extension(&mut self, value: impl Into<String>) -> Result<()> {
        let value = value.into();
        check_value(LOGICAL_KIND, &value, LOGICAL_RULES)?;
        self.names.push(NamePredicate::LogicalExtension(value));
        Ok(())
    }

    /// Add one exact basename predicate, refusing invalid path components.
    pub fn admit_exact_name(&mut self, value: impl Into<String>) -> Result<()> {
        let value = value.into();
        check_value(EXACT_NAME_KIND, &value, EXACT_NAME_RULES)?;
        self.names.push(NamePredicate::ExactName(value));
        Ok(())
    }

    /// Add one ancestor component name, refusing duplicates or invalid components.
    pub fn admit_ancestor_name(&mut self, value: impl Into<String>) -> Result<()> {
        let value = value.into();
        if self.ancestor_names.contains(&value) {
            return Err(refusal(ANCESTOR_KIND, &value, ANCESTOR_UNIQUE));
        }
        check_value(ANCESTOR_KIND, &value, ANCESTOR_RULES)?;
        self.ancestor_names.push(value);
        Ok(())
    }

    /// Whether this filter constrains any entry at all.
    ///
    /// Note that `size`, `time`, and `directory_metrics` alone constrain nothing when no
    /// predicate reads them.
    pub fn is_unfiltered(&self) -> bool {
        self.ignored == IgnoredEntries::Include
            && self.min_size.is_none()
            && self.max_size.is_none()
            && self.kinds.is_empty()
            && self.window.is_unbounded()
            && self.include.is_empty()
            && self.exclude.is_empty()
            && self.subtree.is_none()
            && self.path_prefix.is_none()
            && self.ancestor_names.is_empty()
            && self.names.is_empty()
            && self.kind_ids.is_empty()
            && self.family_ids.is_empty()
            && self.group_ids.is_empty()
    }

    /// Whether this filter narrows what a scan retaining `population` kept.
    pub(crate) fn narrows(&self, population: IgnoredEntries) -> bool {
        let ignored_narrows = self.ignored != IgnoredEntries::Include && self.ignored != population;
        ignored_narrows
            || !Self { ignored: IgnoredEntries::Include, ..self.clone() }.is_unfiltered()
    }

    /// Validate structural predicate invariants independent of a registry or control mode.
    pub fn validate(&self) -> Result<()> {
        if let (Some(min), Some(max)) = (self.min_size, self.max_size)
            && min > max
        {
            return Err(Error::InvalidValue {
                kind: "size range",
                value: format!("{min}..={max}"),
                hint: "min_size must not exceed max_size".to_owned(),
            });
        }
        if self.window.is_empty() {
            return Err(Error::InvalidValue {
                kind: "time window",
                value: format!("{:?}..{:?}", self.window.since, self.window.before),
                hint: "since must be earlier than before".to_owned(),
            });
        }
        let has_file_only_predicates = !self.names.is_empty()
            || !self.kind_ids.is_empty()
            || !self.family_ids.is_empty()
            || !self.group_ids.is_empty();
        if has_file_only_predicates
            && !self.kinds.is_empty()
            && !self.kinds.contains(&EntryKind::File)
        {
            return Err(Error::InvalidValue {
                kind: "filter",
                value: "kinds".to_owned(),
                hint: "name and classification predicates match regular files only; include EntryKind::File or clear kinds".to_owned(),
            });
        }
        if let Some(subtree) = &self.subtree {
            let _ = subtree.path.to_native_normalized()?;
        }
        let terminal: Vec<String> = self
            .names
            .iter()
            .filter_map(|pred| match pred {
                NamePredicate::TerminalSuffix(value) => Some(value.clone()),
                _ => None,
            })
            .collect();
        check_list(TERMINAL_KIND, &terminal, TERMINAL_UNIQUE, TERMINAL_RULES)?;
        for pred in &self.names {
            match pred {
                NamePredicate::TerminalSuffix(_) => {}
                NamePredicate::LogicalExtension(value) => {
                    check_value(LOGICAL_KIND, value, LOGICAL_RULES)?;
                }
                NamePredicate::ExactName(value) => {
                    check_value(EXACT_NAME_KIND, value, EXACT_NAME_RULES)?;
                }
            }
        }
        check_list(ANCESTOR_KIND, &self.ancestor_names, ANCESTOR_UNIQUE, ANCESTOR_RULES)?;
        Ok(())
    }

    /// Compile and validate this filter once against `(mode, read_controls, registry, identity)`.
    pub fn compile(
        &self,
        mode: FilterEvaluationMode,
        read_controls: bool,
        registry: &TypeRegistry,
        identity: NameIdentity,
    ) -> Result<CompiledFilter> {
        self.validate()?;
        if self.ignored != IgnoredEntries::Include && !read_controls {
            return Err(Error::ControlStateNotObserved);
        }
        let directory_metrics = match (mode, self.directory_metrics) {
            (FilterEvaluationMode::EntryOwn, Some(DirectoryMetricBasis::Subtree)) => {
                return Err(Error::InvalidValue {
                    kind: "directory_metrics",
                    value: "subtree".to_owned(),
                    hint: "entry-level Flat and Aggregate projections evaluate own directory attributes only; use Report for subtree directory metrics".to_owned(),
                });
            }
            (FilterEvaluationMode::EntryOwn, _) => DirectoryMetricBasis::Own,
            (FilterEvaluationMode::Report, Some(basis)) => basis,
            (FilterEvaluationMode::Report, None) => DirectoryMetricBasis::Subtree,
        };
        for id in &self.kind_ids {
            if !registry.has_kind(id) {
                return Err(Error::InvalidValue {
                    kind: "kind_id",
                    value: id.clone(),
                    hint: "unknown kind_id in active type registry".to_owned(),
                });
            }
        }
        for id in &self.family_ids {
            if !registry.has_family(id) {
                return Err(Error::InvalidValue {
                    kind: "family_id",
                    value: id.clone(),
                    hint: "unknown family_id in active type registry".to_owned(),
                });
            }
        }
        for id in &self.group_ids {
            if !registry.has_group(id) {
                return Err(Error::InvalidValue {
                    kind: "group_id",
                    value: id.clone(),
                    hint: "unknown group_id in active type registry".to_owned(),
                });
            }
        }
        let subtree = match &self.subtree {
            Some(scope) => {
                let native = scope.path.to_native_normalized()?;
                let portable = crate::path_identity::portable_path(&native);
                Some(CompiledSubtree { native, portable, include_self: scope.include_self })
            }
            None => None,
        };
        Ok(CompiledFilter {
            filter: self.clone(),
            directory_metrics,
            identity,
            subtree,
            has_classification: !self.kind_ids.is_empty()
                || !self.family_ids.is_empty()
                || !self.group_ids.is_empty(),
        })
    }

    /// Evaluate this filter against `candidate` using the compiled default type registry
    /// and native path identity (convenience wrapper for pure unit tests and simple callers).
    pub fn admits(&self, candidate: &Candidate<'_>) -> bool {
        self.admits_with_registry(candidate, None, TypeRegistry::compiled(), NameIdentity::Native)
    }

    /// Evaluate this filter with an explicit registry and name identity.
    pub(crate) fn admits_with_registry(
        &self,
        candidate: &Candidate<'_>,
        native_name: Option<&OsStr>,
        registry: &TypeRegistry,
        identity: NameIdentity,
    ) -> bool {
        let compiled = CompiledFilter {
            filter: self.clone(),
            directory_metrics: self.directory_metrics.unwrap_or(DirectoryMetricBasis::Own),
            identity,
            subtree: self.subtree.as_ref().and_then(|scope| {
                let native = scope.path.to_native_normalized().ok()?;
                let portable = crate::path_identity::portable_path(&native);
                Some(CompiledSubtree { native, portable, include_self: scope.include_self })
            }),
            has_classification: !self.kind_ids.is_empty()
                || !self.family_ids.is_empty()
                || !self.group_ids.is_empty(),
        };
        compiled.admits_with_native_name(candidate, native_name, registry)
    }

    /// Size of `candidate` in this filter's selected metric.
    pub fn size_of(&self, candidate: &Candidate<'_>) -> u64 {
        match self.size {
            SizeMetric::Apparent => candidate.bytes,
            SizeMetric::Allocated => candidate.allocated,
        }
    }

    /// Heap payload retained when an opened-root continuation owns this filter.
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        let pattern_bytes =
            self.include.iter().chain(&self.exclude).fold(0_usize, |total, pattern| {
                total.saturating_add(pattern.retained_heap_bytes())
            });
        let name_bytes = self
            .names
            .capacity()
            .saturating_mul(std::mem::size_of::<NamePredicate>())
            .saturating_add(
                self.names
                    .iter()
                    .fold(0_usize, |total, pred| total.saturating_add(pred.retained_heap_bytes())),
            );
        self.include
            .capacity()
            .saturating_add(self.exclude.capacity())
            .saturating_mul(std::mem::size_of::<Pattern>())
            .saturating_add(pattern_bytes)
            .saturating_add(self.kinds.capacity().saturating_mul(std::mem::size_of::<EntryKind>()))
            .saturating_add(self.subtree.as_ref().map_or(0, SubtreeScope::retained_heap_bytes))
            .saturating_add(
                self.path_prefix.as_ref().map_or(0, PortablePathPrefix::retained_heap_bytes),
            )
            .saturating_add(retained_strings(&self.ancestor_names, self.ancestor_names.capacity()))
            .saturating_add(name_bytes)
            .saturating_add(retained_strings(&self.kind_ids, self.kind_ids.capacity()))
            .saturating_add(retained_strings(&self.family_ids, self.family_ids.capacity()))
            .saturating_add(retained_strings(&self.group_ids, self.group_ids.capacity()))
    }
}

#[derive(Clone, Debug)]
struct CompiledSubtree {
    native: PathBuf,
    portable: PortablePath,
    include_self: bool,
}

/// A validated, compiled [`Filter`] bound to an evaluation mode, path identity, and
/// [`TypeRegistry`].
#[derive(Clone, Debug)]
pub struct CompiledFilter {
    filter: Filter,
    directory_metrics: DirectoryMetricBasis,
    identity: NameIdentity,
    subtree: Option<CompiledSubtree>,
    has_classification: bool,
}

impl CompiledFilter {
    /// Borrow the underlying [`Filter`].
    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// Effective directory metric policy (`Own` or `Subtree`).
    pub const fn directory_metrics(&self) -> DirectoryMetricBasis {
        self.directory_metrics
    }

    /// Whether this filter constrains nothing at all.
    pub fn is_unfiltered(&self) -> bool {
        self.filter.is_unfiltered()
    }

    /// Whether any `exclude` glob is configured (meaning ancestors must be checked for
    /// directory pruning when iterating a flat key order).
    pub fn has_exclude_patterns(&self) -> bool {
        !self.filter.exclude.is_empty()
    }

    /// Normalized native subtree path, when [`Filter::subtree`] was set.
    pub fn subtree_native(&self) -> Option<&Path> {
        self.subtree.as_ref().map(|sub| sub.native.as_path())
    }

    /// Canonical portable subtree path, when [`Filter::subtree`] was set.
    pub fn subtree_portable(&self) -> Option<&PortablePath> {
        self.subtree.as_ref().map(|sub| &sub.portable)
    }

    /// Whether a non-root subtree directory itself is a selectable candidate.
    pub fn subtree_include_self(&self) -> bool {
        self.subtree.as_ref().is_some_and(|sub| sub.include_self)
    }

    /// Lexical portable-path prefix, when [`Filter::path_prefix`] was set.
    pub fn path_prefix(&self) -> Option<&PortablePathPrefix> {
        self.filter.path_prefix.as_ref()
    }

    /// A clone of this compiled filter with its time window cleared (used to count files
    /// timed by modification that pass all non-window predicates).
    pub(crate) fn without_window(&self) -> Self {
        let mut clone = self.clone();
        clone.filter.window = TimeWindow::default();
        clone
    }

    /// Whether an entry (or directory during traversal) is pruned along with its entire
    /// subtree: excluded by an `exclude` glob or by `ignored == Exclude`.
    pub fn prunes(&self, candidate: &Candidate<'_>) -> bool {
        (self.filter.ignored == IgnoredEntries::Exclude && candidate.ignored)
            || self
                .filter
                .exclude
                .iter()
                .any(|pattern| pattern.matches(candidate.relative, candidate.name))
    }

    /// Whether an ancestor directory spelled as `relative` with final component `name`
    /// is pruned by any `exclude` glob.
    pub fn prunes_ancestor_by_exclude(&self, relative: &Path, name: &str) -> bool {
        self.filter.exclude.iter().any(|pattern| pattern.matches(relative, name))
    }

    /// Whether `candidate` passes every predicate in this compiled filter.
    pub fn admits(&self, candidate: &Candidate<'_>, registry: &TypeRegistry) -> bool {
        self.admits_with_native_name(candidate, None, registry)
    }

    /// Whether `candidate` passes every predicate, classifying by `native_name` when
    /// supplied so non-UTF-8 or percent-escaped filenames match their true registry identity.
    pub fn admits_with_native_name(
        &self,
        candidate: &Candidate<'_>,
        native_name: Option<&OsStr>,
        registry: &TypeRegistry,
    ) -> bool {
        if let Some(subtree) = &self.subtree {
            let inside = match self.identity {
                NameIdentity::Portable => {
                    let target = subtree.portable.as_str();
                    let rel = candidate.relative.to_str().unwrap_or_default();
                    if target.is_empty() {
                        !rel.is_empty()
                    } else if rel == target {
                        subtree.include_self && candidate.kind == EntryKind::Dir
                    } else {
                        rel.len() > target.len()
                            && rel.starts_with(target)
                            && rel.as_bytes()[target.len()] == b'/'
                    }
                }
                NameIdentity::Native => {
                    let target = subtree.native.as_path();
                    if target.as_os_str().is_empty() {
                        !candidate.relative.as_os_str().is_empty()
                    } else if candidate.relative == target {
                        subtree.include_self && candidate.kind == EntryKind::Dir
                    } else {
                        candidate.relative.starts_with(target)
                    }
                }
            };
            if !inside {
                return false;
            }
        }
        if let Some(prefix) = &self.filter.path_prefix {
            let matches_prefix = match self.identity {
                NameIdentity::Portable => {
                    candidate.relative.to_str().is_some_and(|rel| prefix.matches(rel))
                }
                NameIdentity::Native => {
                    let portable = crate::path_identity::portable_path(candidate.relative);
                    prefix.matches(portable.as_str())
                }
            };
            if !matches_prefix {
                return false;
            }
        }
        if !self.filter.kinds.is_empty() && !self.filter.kinds.contains(&candidate.kind) {
            return false;
        }
        if !self.filter.ignored.admits(candidate.ignored) {
            return false;
        }
        let size = self.filter.size_of(candidate);
        if let Some(min_size) = self.filter.min_size
            && size < min_size
        {
            return false;
        }
        if let Some(max_size) = self.filter.max_size
            && size > max_size
        {
            return false;
        }
        if !self.filter.window.contains(candidate.times.get(self.filter.time)) {
            return false;
        }
        if self
            .filter
            .exclude
            .iter()
            .any(|pattern| pattern.matches(candidate.relative, candidate.name))
        {
            return false;
        }
        if !self.filter.include.is_empty()
            && !self
                .filter
                .include
                .iter()
                .any(|pattern| pattern.matches(candidate.relative, candidate.name))
        {
            return false;
        }
        if !self.filter.ancestor_names.is_empty() {
            let matches_ancestor = candidate.relative.parent().is_some_and(|parent| {
                parent.components().any(|component| {
                    let std::path::Component::Normal(name) = component else {
                        return false;
                    };
                    self.filter.ancestor_names.iter().any(|expected| name == expected.as_str())
                })
            });
            if !matches_ancestor {
                return false;
            }
        }
        if !self.filter.names.is_empty() {
            if candidate.kind != EntryKind::File {
                return false;
            }
            if !self.filter.names.iter().any(|predicate| predicate.matches(candidate.name)) {
                return false;
            }
        }
        if self.has_classification {
            if candidate.kind != EntryKind::File {
                return false;
            }
            let raw_name = native_name.unwrap_or_else(|| OsStr::new(candidate.name));
            let classification = registry.classify_name(raw_name);
            if !self.classification_matches(&classification, registry) {
                return false;
            }
        }
        true
    }

    fn classification_matches(
        &self,
        classification: &NameClassification,
        registry: &TypeRegistry,
    ) -> bool {
        let kind_hit = !self.filter.kind_ids.is_empty()
            && classification
                .kind_id()
                .is_some_and(|id| self.filter.kind_ids.iter().any(|expected| expected == id));
        let family_hit = !self.filter.family_ids.is_empty()
            && if registry.uses_content_families() {
                let family = classification.content_family().as_str();
                self.filter.family_ids.iter().any(|expected| expected == family)
            } else {
                classification
                    .family_id()
                    .is_some_and(|id| self.filter.family_ids.iter().any(|expected| expected == id))
            };
        let group_hit = !self.filter.group_ids.is_empty()
            && classification
                .group_id()
                .is_some_and(|id| self.filter.group_ids.iter().any(|expected| expected == id));
        kind_hit || family_hit || group_hit
    }
}

/// Which retained entries a report considers, and how its results are shaped.
///
/// Composes the unified admission [`Filter`] alongside presentation, ordering, extension
/// level, and opt-in row provenance controls. Report display and sorting inherit
/// [`Filter::size`] and [`Filter::time`] directly from [`Self::filter`].
///
/// Non-exhaustive, so a later field is an additive change. Every field is optional: code
/// outside the engine starts from [`Self::default`], which selects everything, and sets
/// the public fields it needs.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Selection {
    /// Entry admission predicates and effective `(size, time)` basis.
    pub filter: Filter,
    /// How deep a rendered tree descends, or `None` to let each view apply its own.
    pub depth: Option<Bound>,
    /// Minimum displayed share of the selected root, as an exact percentage.
    pub min_share: Option<ShareThreshold>,
    /// Maximum immediate child rows displayed per directory.
    pub breadth: Option<Bound>,
    /// Rows to keep, or `None` to let each view apply its own bound.
    pub limit: Option<Bound>,
    /// Ordering key, or `None` to let each view apply its own default.
    pub sort: Option<SortKey>,
    /// Whether the ordering is reversed.
    pub reverse: bool,
    /// How many file types a directory row of a list or tree breaks its files into, the
    /// rest summed as one remainder, or `None` for no breakdown, the default.
    pub type_mix: Option<Bound>,
    /// Which extension level [`ViewSpec::Extensions`](crate::query::ViewSpec::Extensions)
    /// tallies (`Raw`, `Logical`, or `Canonical`).
    pub extension_level: ExtensionLevel,
    /// Whether report rows compute opt-in 0-based `ignored_from` provenance.
    pub include_ignored_from: bool,
}

impl From<Filter> for Selection {
    fn from(filter: Filter) -> Self {
        Self { filter, ..Self::default() }
    }
}

/// The facts about one entry that selection examines.
///
/// Passing a small explicit record rather than an index handle keeps the predicate pure
/// and trivially testable, and keeps selection from reaching into index internals.
///
/// `relative` and `name` carry one spelling of the entry, and every name-shaped predicate
/// -- globs, exact names, extensions, terminal suffixes, ancestor names -- is evaluated
/// against that spelling. A one-shot report and a watch use the native path. An opened-root
/// read uses the portable path a page returns, so a caller filters by the names it was
/// shown.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    /// Path relative to the index root, in the spelling the selection is evaluated in.
    pub relative: &'a Path,
    /// Final path component, in the same spelling as `relative`.
    pub name: &'a str,
    /// What the entry is.
    pub kind: EntryKind,
    /// Apparent size in bytes.
    pub bytes: u64,
    /// Allocated size in bytes.
    pub allocated: u64,
    /// The entry's time on both clocks: [`Attrs::times`](crate::Attrs::times) for an
    /// entry read from its own attributes, and a directory's newest in its eligible
    /// subtree where a report measures one.
    pub times: Times,
    /// Whether a `.gitignore` rule ignores the entry, or an ancestor of it.
    ///
    /// `false` in an index that observed no control state, where no selection by it is
    /// accepted.
    pub ignored: bool,
}

/// Which spelling of an entry's path a selection is evaluated against.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameIdentity {
    /// The native path, as one-shot reports and watches match it.
    Native,
    /// The canonical escaped path, as every opened-root read matches it.
    Portable,
}

impl Selection {
    /// Whether this selection constrains which entries are considered.
    ///
    /// An unconstrained selection lets a view read pre-computed roll-up state directly
    /// instead of traversing entries, which is the difference between the two performance
    /// tiers a report can run in.
    pub fn is_unfiltered(&self) -> bool {
        self.filter.is_unfiltered()
    }

    /// Whether this selection narrows what a scan retaining `population` kept.
    pub(crate) fn narrows(&self, population: IgnoredEntries) -> bool {
        self.filter.narrows(population)
    }

    /// Whether an entry passes every filter in [`Self::filter`].
    pub fn admits(&self, candidate: &Candidate<'_>) -> bool {
        self.filter.admits(candidate)
    }

    /// The size of an entry in the selected metric ([`Filter::size`]).
    pub fn size_of(&self, candidate: &Candidate<'_>) -> u64 {
        self.filter.size_of(candidate)
    }
}

const TERMINAL_KIND: &str = "terminal extension";
const LOGICAL_KIND: &str = "logical extension";
const EXACT_NAME_KIND: &str = "exact name";
const ANCESTOR_KIND: &str = "ancestor name";
const TERMINAL_UNIQUE: &str = "terminal_extensions entries must be unique";
const ANCESTOR_UNIQUE: &str = "ancestor_names entries must be unique";

/// One predicate validation rule: whether a value breaks it, and the message that says so.
type Rule = (fn(&str) -> bool, &'static str);

const TERMINAL_RULES: &[Rule] = &[
    (undotted, "terminal_extensions entries must start with a dot"),
    (not_lowercase, "terminal_extensions entries must be lowercase"),
    (not_terminal_suffix, "terminal_extensions entries must be canonical terminal suffixes"),
];

const LOGICAL_RULES: &[Rule] = &[
    (undotted, "logical_extensions entries must start with a dot"),
    (not_logical_extension, "logical_extensions entries must be canonical logical extensions"),
];

const EXACT_NAME_RULES: &[Rule] =
    &[(not_path_component, "exact_names entries must be exact basename components")];

const ANCESTOR_RULES: &[Rule] =
    &[(not_path_component, "ancestor_names entries must be exact path-component names")];

fn undotted(value: &str) -> bool {
    !value.starts_with('.')
}

/// Unicode lowering: an uppercase letter outside ASCII is refused too, even though
/// matching folds only ASCII.
fn not_lowercase(value: &str) -> bool {
    value.to_lowercase() != value
}

fn not_terminal_suffix(value: &str) -> bool {
    value.chars().count() < 2 || value.contains(['/', '\\']) || value[1..].contains('.')
}

fn not_logical_extension(value: &str) -> bool {
    value.chars().count() < 2
        || value.contains(['/', '\\'])
        || value.ends_with('.')
        || value.contains("..")
}

fn not_path_component(value: &str) -> bool {
    value.is_empty() || value == "." || value == ".." || value.contains(['/', '\\'])
}

fn refusal(kind: &'static str, value: &str, hint: &str) -> Error {
    Error::InvalidValue { kind, value: value.to_owned(), hint: hint.to_owned() }
}

/// Refuse one value by the first rule it breaks.
fn check_value(kind: &'static str, value: &str, rules: &[Rule]) -> Result<()> {
    match rules.iter().find(|(breaks, _)| breaks(value)) {
        Some((_, hint)) => Err(refusal(kind, value, hint)),
        None => Ok(()),
    }
}

/// Refuse a whole list: uniqueness first, then each rule across every value before the
/// next rule is tried.
fn check_list(kind: &'static str, values: &[String], unique: &str, rules: &[Rule]) -> Result<()> {
    let mut seen = HashSet::with_capacity(values.len());
    if let Some(repeated) = values.iter().find(|value| !seen.insert(value.as_str())) {
        return Err(refusal(kind, repeated, unique));
    }
    for (breaks, hint) in rules {
        if let Some(value) = values.iter().find(|value| breaks(value)) {
            return Err(refusal(kind, value, hint));
        }
    }
    Ok(())
}

fn retained_strings(values: &[String], capacity: usize) -> usize {
    capacity.saturating_mul(std::mem::size_of::<String>()).saturating_add(
        values.iter().fold(0_usize, |total, value| total.saturating_add(value.capacity())),
    )
}

fn terminal_suffix(name: &str) -> Option<&str> {
    let dot = name.rfind('.')?;
    (dot > 0 && dot + 1 < name.len()).then_some(&name[dot..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn decimal_shares_compare_exactly_at_and_below_a_boundary() {
        let share = ShareThreshold::parse("1%").expect("percentage");
        assert!(share.admits(1, 100));
        assert!(!share.admits(1, 101));
        assert!(share.admits(u64::MAX / 100, u64::MAX / 100));
        assert!(!share.admits(0, 0));
        assert!(ShareThreshold::parse("0%").expect("zero").admits(0, 0));
        assert!(
            ShareThreshold::parse("0.0000000000000000001%")
                .expect("fine precision")
                .admits(1, u64::MAX)
        );
        for invalid in ["-1%", "101%", "100.1%", "NaN%", "1", "1.%", "1e1%"] {
            assert!(ShareThreshold::parse(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn no_partition_admits_more_parts_than_the_share_bounds() {
        fn partitions(whole: u64, largest: u64, prefix: &mut Vec<u64>, out: &mut Vec<Vec<u64>>) {
            out.push(prefix.clone());
            if prefix.len() == 12 {
                return;
            }
            for part in (0..=largest.min(whole)).rev() {
                prefix.push(part);
                partitions(whole - part, part, prefix, out);
                prefix.pop();
            }
        }

        let bound =
            |share: &str| ShareThreshold::parse(share).expect("percentage").admitted_parts_bound();
        for (share, expected) in [
            ("100%", Some(1)),
            ("10%", Some(10)),
            ("3%", Some(34)),
            ("1%", Some(100)),
            ("1.0%", Some(100)),
            ("0.5%", Some(200)),
            ("0.01%", Some(10_000)),
            ("0.00152587890625%", Some(65_536)),
            ("0.0015258%", Some(65_540)),
            ("0%", None),
            ("0.000%", None),
            ("0.0000000000000000001%", None),
        ] {
            assert_eq!(bound(share), expected, "{share}");
        }
        assert_eq!(bound("0.0010000000000000000001%"), Some(100_000));

        for share in ["100%", "50%", "33%", "33.4%", "25%", "12.5%", "10%", "9.99%"] {
            let threshold = ShareThreshold::parse(share).expect("percentage");
            let bound = threshold.admitted_parts_bound().expect("a positive share bounds parts");
            for whole in 0..=12 {
                let mut all = Vec::new();
                partitions(whole, whole, &mut Vec::new(), &mut all);
                for parts in all {
                    let total = parts.iter().sum::<u64>();
                    let admitted =
                        parts.iter().filter(|part| threshold.admits(**part, total)).count();
                    assert!(
                        u64::try_from(admitted).expect("small") <= bound,
                        "{share}: {parts:?} admits {admitted} > {bound}"
                    );
                }
            }
        }
    }

    fn candidate(path: &str) -> (PathBuf, String) {
        let relative = PathBuf::from(path);
        let name = relative.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        (relative, name)
    }

    fn filter_admits(
        filter: &Filter,
        path: &str,
        kind: EntryKind,
        bytes: u64,
        mtime: i64,
        ignored: bool,
    ) -> bool {
        let (relative, name) = candidate(path);
        let compiled = filter
            .compile(
                FilterEvaluationMode::EntryOwn,
                true,
                TypeRegistry::compiled(),
                NameIdentity::Portable,
            )
            .expect("filter compiles");
        compiled.admits(
            &Candidate {
                relative: &relative,
                name: &name,
                kind,
                bytes,
                allocated: bytes.div_ceil(512) * 512,
                times: Times { modified: mtime, changed: mtime },
                ignored,
            },
            TypeRegistry::compiled(),
        )
    }

    fn admits(selection: &Selection, path: &str, kind: EntryKind, bytes: u64, mtime: i64) -> bool {
        classified_admits(selection, path, kind, bytes, mtime, false)
    }

    fn classified_admits(
        selection: &Selection,
        path: &str,
        kind: EntryKind,
        bytes: u64,
        mtime: i64,
        ignored: bool,
    ) -> bool {
        let (relative, name) = candidate(path);
        selection.admits(&Candidate {
            relative: &relative,
            name: &name,
            kind,
            bytes,
            allocated: bytes.div_ceil(512) * 512,
            times: Times { modified: mtime, changed: mtime },
            ignored,
        })
    }

    fn pattern(source: &str) -> Pattern {
        Pattern::parse(source).expect("pattern compiles")
    }

    #[test]
    fn a_default_selection_admits_everything_and_reads_the_fast_tier() {
        let selection = Selection::default();
        assert!(selection.is_unfiltered());
        assert!(admits(&selection, "src/main.rs", EntryKind::File, 10, 5));
        assert!(admits(&selection, "src", EntryKind::Dir, 0, 5));
    }

    #[test]
    fn include_patterns_narrow_and_exclude_patterns_win() {
        let mut selection = Selection {
            filter: Filter { include: vec![pattern("*.rs")], ..Filter::default() },
            ..Selection::default()
        };
        assert!(!selection.is_unfiltered());
        assert!(admits(&selection, "src/main.rs", EntryKind::File, 10, 5));
        assert!(!admits(&selection, "src/main.toml", EntryKind::File, 10, 5));

        selection.filter.exclude.push(pattern("**/generated/**"));
        assert!(!admits(&selection, "src/generated/api.rs", EntryKind::File, 10, 5));
        assert!(admits(&selection, "src/hand/api.rs", EntryKind::File, 10, 5));
    }

    #[test]
    fn min_size_follows_the_selected_metric() {
        let apparent = Selection {
            filter: Filter { min_size: Some(600), size: SizeMetric::Apparent, ..Filter::default() },
            ..Selection::default()
        };
        assert!(!admits(&apparent, "a.bin", EntryKind::File, 100, 0));

        let allocated = Selection {
            filter: Filter {
                min_size: Some(600),
                size: SizeMetric::Allocated,
                ..Filter::default()
            },
            ..Selection::default()
        };
        assert!(admits(&allocated, "a.bin", EntryKind::File, 600, 0));
        assert!(!admits(&allocated, "b.bin", EntryKind::File, 100, 0));
    }

    fn timed_admits(selection: &Selection, modified: i64, changed: i64) -> bool {
        selection.admits(&Candidate {
            relative: Path::new("a"),
            name: "a",
            kind: EntryKind::File,
            bytes: 1,
            allocated: 512,
            times: Times { modified, changed },
            ignored: false,
        })
    }

    #[test]
    fn the_window_reads_the_filters_clock() {
        let window = TimeWindow { since: Some(100), before: Some(200) };
        let changed =
            Selection { filter: Filter { window, ..Filter::default() }, ..Selection::default() };
        assert!(!changed.is_unfiltered());
        assert_eq!(changed.filter.time, TimeBasis::Changed, "change time is the default");
        assert!(timed_admits(&changed, 0, 100));
        assert!(timed_admits(&changed, 0, 199));
        assert!(!timed_admits(&changed, 0, 200));
        assert!(timed_admits(&changed, -5, 150));
        let modified = Selection {
            filter: Filter { window, time: TimeBasis::Modified, ..Filter::default() },
            ..Selection::default()
        };
        assert!(!timed_admits(&modified, -5, 150));
        assert!(timed_admits(&modified, 150, 300));
        assert!(
            Selection {
                filter: Filter { time: TimeBasis::Modified, ..Filter::default() },
                ..Selection::default()
            }
            .is_unfiltered()
        );
    }

    #[test]
    fn the_window_is_half_open_and_supports_pre_epoch() {
        let selection = Selection {
            filter: Filter {
                window: TimeWindow { since: Some(-200), before: Some(-100) },
                ..Filter::default()
            },
            ..Selection::default()
        };
        assert!(admits(&selection, "a", EntryKind::File, 1, -200));
        assert!(admits(&selection, "b", EntryKind::File, 1, -101));
        assert!(!admits(&selection, "c", EntryKind::File, 1, -100));
        assert!(!admits(&selection, "d", EntryKind::File, 1, -201));
    }

    #[test]
    fn kinds_filter_and_an_empty_list_means_every_kind() {
        let files = Selection {
            filter: Filter { kinds: vec![EntryKind::File], ..Filter::default() },
            ..Selection::default()
        };
        assert!(admits(&files, "a.rs", EntryKind::File, 1, 0));
        assert!(!admits(&files, "src", EntryKind::Dir, 0, 0));

        let both = Selection {
            filter: Filter { kinds: vec![EntryKind::File, EntryKind::Dir], ..Filter::default() },
            ..Selection::default()
        };
        assert!(admits(&both, "src", EntryKind::Dir, 0, 0));
        assert!(!admits(&both, "link", EntryKind::Symlink, 0, 0));
    }

    #[test]
    fn ignored_entries_select_one_partition_or_both() {
        let include = Selection::default();
        let exclude = Selection {
            filter: Filter { ignored: IgnoredEntries::Exclude, ..Filter::default() },
            ..Selection::default()
        };
        let only = Selection {
            filter: Filter { ignored: IgnoredEntries::Only, ..Filter::default() },
            ..Selection::default()
        };
        assert!(!exclude.is_unfiltered() && !only.is_unfiltered());
        for (selection, admits_unignored, admits_ignored) in
            [(&include, true, true), (&exclude, true, false), (&only, false, true)]
        {
            assert_eq!(
                classified_admits(selection, "src/lib.rs", EntryKind::File, 1, 0, false),
                admits_unignored,
            );
            assert_eq!(
                classified_admits(selection, "dist", EntryKind::Dir, 0, 0, true),
                admits_ignored,
            );
        }
        for mode in [IgnoredEntries::Include, IgnoredEntries::Exclude, IgnoredEntries::Only] {
            assert_eq!(IgnoredEntries::parse(mode.label()), Ok(mode));
        }
        assert_eq!(
            IgnoredEntries::parse("some"),
            Err("expected one of include, exclude, only".to_string())
        );
    }

    #[test]
    fn unified_filter_predicates_and_truth_table_compose_cleanly() {
        let filter = Filter {
            size: SizeMetric::Apparent,
            max_size: Some(10),
            ignored: IgnoredEntries::Exclude,
            names: vec![
                NamePredicate::TerminalSuffix(".rs".to_string()),
                NamePredicate::TerminalSuffix(".md".to_string()),
            ],
            ancestor_names: vec!["src".to_string(), "docs".to_string()],
            ..Filter::default()
        };
        assert!(filter_admits(&filter, "src/lib.rs", EntryKind::File, 10, 0, false));
        assert!(filter_admits(&filter, "docs/readme.md", EntryKind::File, 9, 0, false));
        assert!(!filter_admits(&filter, "src/lib.RS", EntryKind::File, 11, 0, false));
        assert!(!filter_admits(&filter, "tests/lib.rs", EntryKind::File, 9, 0, false));
        assert!(!filter_admits(&filter, "src/lib.rs", EntryKind::File, 9, 0, true));
        assert!(!filter_admits(&filter, "src/.gitignore", EntryKind::File, 1, 0, false));
    }

    #[test]
    fn name_predicates_form_one_union_including_compound_and_special_extensions() {
        let filter = Filter {
            names: vec![
                NamePredicate::LogicalExtension(".v2.zip".to_string()),
                NamePredicate::LogicalExtension(".d.ts".to_string()),
                NamePredicate::LogicalExtension(".tar.gz".to_string()),
                NamePredicate::TerminalSuffix(".c++".to_string()),
                NamePredicate::ExactName("makefile".to_string()),
            ],
            ..Filter::default()
        };
        assert!(filter_admits(&filter, "release.v2.zip", EntryKind::File, 1, 0, false));
        assert!(filter_admits(&filter, "types.d.ts", EntryKind::File, 1, 0, false));
        assert!(filter_admits(&filter, "archive.tar.gz", EntryKind::File, 1, 0, false));
        assert!(filter_admits(&filter, "code.c++", EntryKind::File, 1, 0, false));
        assert!(filter_admits(&filter, "Makefile", EntryKind::File, 1, 0, false));
        assert!(!filter_admits(&filter, "plain.zip", EntryKind::File, 1, 0, false));
        assert!(!filter_admits(&filter, "README", EntryKind::File, 1, 0, false));
    }

    #[test]
    fn subtree_scope_and_portable_path_prefix_stay_distinct() {
        let subtree = Filter {
            subtree: Some(SubtreeScope::new(EntryPath::parse_portable("src").expect("portable"))),
            ..Filter::default()
        };
        assert!(filter_admits(&subtree, "src/lib.rs", EntryKind::File, 1, 0, false));
        assert!(!filter_admits(&subtree, "src", EntryKind::Dir, 0, 0, false));
        assert!(!filter_admits(&subtree, "src-old/lib.rs", EntryKind::File, 1, 0, false));

        let including = Filter {
            subtree: Some(SubtreeScope::including_self(
                EntryPath::parse_portable("src").expect("portable"),
            )),
            ..Filter::default()
        };
        assert!(filter_admits(&including, "src", EntryKind::Dir, 0, 0, false));
        assert!(filter_admits(&including, "src/lib.rs", EntryKind::File, 1, 0, false));
        assert!(!filter_admits(&including, "src-old/lib.rs", EntryKind::File, 1, 0, false));

        let prefix = Filter {
            path_prefix: Some(PortablePathPrefix::parse("src").expect("prefix")),
            ..Filter::default()
        };
        assert!(filter_admits(&prefix, "src/lib.rs", EntryKind::File, 1, 0, false));
        assert!(filter_admits(&prefix, "src-old/lib.rs", EntryKind::File, 1, 0, false));
    }

    #[test]
    fn portable_path_prefix_rejects_truncated_and_non_canonical_escapes() {
        for bad in [
            "/src", "src//a", "src\\a", "../src", "src/../a", "src/..", "a%", "a%2", "a%2f",
            "a%41", "a%5c",
        ] {
            assert!(PortablePathPrefix::parse(bad).is_err(), "{bad:?}");
        }
        for good in ["", "src", "src/", "a%25", "a%5C", "a%FF", "src/sub/na"] {
            assert!(PortablePathPrefix::parse(good).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn compile_rejects_impossible_filters_and_unknown_registry_ids() {
        let registry = TypeRegistry::compiled();
        let compile_err = |filter: Filter, mode: FilterEvaluationMode, read_controls: bool| {
            filter
                .compile(mode, read_controls, registry, NameIdentity::Portable)
                .expect_err("refusal")
        };

        // min_size > max_size
        let _ = compile_err(
            Filter { min_size: Some(20), max_size: Some(10), ..Filter::default() },
            FilterEvaluationMode::EntryOwn,
            true,
        );
        // empty time window
        let _ = compile_err(
            Filter {
                window: TimeWindow { since: Some(100), before: Some(100) },
                ..Filter::default()
            },
            FilterEvaluationMode::EntryOwn,
            true,
        );
        // ignored filter without read_controls
        assert!(matches!(
            compile_err(
                Filter { ignored: IgnoredEntries::Exclude, ..Filter::default() },
                FilterEvaluationMode::EntryOwn,
                false,
            ),
            Error::ControlStateNotObserved
        ));
        // file-only predicates when kinds excludes File
        let _ = compile_err(
            Filter {
                kinds: vec![EntryKind::Dir],
                kind_ids: vec!["rust".to_owned()],
                ..Filter::default()
            },
            FilterEvaluationMode::Report,
            true,
        );
        // unknown kind_id / family_id / group_id
        let _ = compile_err(
            Filter { kind_ids: vec!["not_a_kind".to_owned()], ..Filter::default() },
            FilterEvaluationMode::Report,
            true,
        );
        let _ = compile_err(
            Filter { family_ids: vec!["not_a_family".to_owned()], ..Filter::default() },
            FilterEvaluationMode::Report,
            true,
        );
        let _ = compile_err(
            Filter { group_ids: vec!["not_a_group".to_owned()], ..Filter::default() },
            FilterEvaluationMode::Report,
            true,
        );
        // Subtree directory metrics refused on EntryOwn (Flat / Aggregate)
        let _ = compile_err(
            Filter { directory_metrics: Some(DirectoryMetricBasis::Subtree), ..Filter::default() },
            FilterEvaluationMode::EntryOwn,
            true,
        );
    }

    #[test]
    fn terminal_extensions_and_ancestor_names_refuse_what_could_never_match() {
        let refused = |hint: &str, outcome: Result<()>| match outcome {
            Err(Error::InvalidValue { hint: actual, .. }) => {
                assert!(actual.contains(hint), "{actual:?} names {hint:?}");
            }
            other => panic!("expected a refusal naming {hint:?}, got {other:?}"),
        };
        for (value, hint) in [
            ("rs", "start with a dot"),
            (".RS", "lowercase"),
            (".Ée", "lowercase"),
            (".", "canonical terminal suffixes"),
            (".tar.gz", "canonical terminal suffixes"),
            ("..", "canonical terminal suffixes"),
            (".a/b", "canonical terminal suffixes"),
            (".a\\b", "canonical terminal suffixes"),
        ] {
            let mut filter = Filter::default();
            refused(hint, filter.admit_terminal_extension(value));
            assert!(filter.names.is_empty(), "{value:?} was not added");
            let written = Filter {
                names: vec![NamePredicate::TerminalSuffix(value.to_string())],
                ..Filter::default()
            };
            refused(hint, written.validate());
        }
        for value in ["", ".", "..", "a/b", "a\\b"] {
            let mut filter = Filter::default();
            refused("exact path-component names", filter.admit_ancestor_name(value));
            let written = Filter { ancestor_names: vec![value.to_string()], ..Filter::default() };
            refused("exact path-component names", written.validate());
        }

        let mut filter = Filter::default();
        filter.admit_terminal_extension(".rs").expect("a canonical suffix");
        filter.admit_terminal_extension(".c++").expect("a non-alphanumeric suffix");
        refused("unique", filter.admit_terminal_extension(".rs"));
        filter.admit_ancestor_name("src").expect("a component");
        filter.admit_ancestor_name("x%FF").expect("an escaped component");
        filter.admit_ancestor_name("..foo").expect("dots inside a name");
        refused("unique", filter.admit_ancestor_name("src"));
        filter.validate().expect("admitted values validate");
    }

    #[test]
    fn bounds_admit_by_index_and_report_their_limit() {
        assert!(Bound::All.admits(1_000_000));
        assert_eq!(Bound::All.limit(), None);
        assert!(Bound::Limit(2).admits(0));
        assert!(Bound::Limit(2).admits(1));
        assert!(!Bound::Limit(2).admits(2));
        assert_eq!(Bound::Limit(2).limit(), Some(2));
        assert!(!Bound::Limit(0).admits(0));
    }

    #[test]
    fn an_unbounded_window_does_not_constrain() {
        assert!(TimeWindow::default().is_unbounded());
        assert!(TimeWindow::default().contains(i64::MIN));
        assert!(TimeWindow::default().contains(i64::MAX));
    }
}
