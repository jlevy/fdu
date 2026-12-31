//! Versioned content-analysis contracts shared across the engine and report layers.

#[cfg(not(unix))]
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::classify::{
    Classification, ClassificationFlags, ContentFamily, DetectionConfidence, DetectionSource,
    FileTypeId,
};
use crate::engine_contract::enum_with_declared_variants;
use crate::query::Rejection;
use crate::{Attrs, EntryId, Fingerprint};

/// Stable analyzer identity.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct AnalyzerId(pub &'static str);

/// Version of an analyzer's counting semantics.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct AnalyzerVersion(pub u16);

/// Definition of one measured value exposed by content reports.
///
/// Non-exhaustive, so a later field, such as an entity metric's kinds, is an additive
/// change: code outside the engine reads the registry ([`METRICS`]) and never builds one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct MetricDef {
    /// Stable report key.
    pub name: &'static str,
    /// Requestable unit that owns the value's presence.
    pub owner: AnalysisSet,
    /// Analyzer dialect that defines the value.
    pub analyzer: AnalyzerId,
    /// Short semantic definition.
    pub doc: &'static str,
    /// How the value combines across files, which decides where a row reports it.
    pub rollup: MetricRollup,
}

/// How a metric's per-file values combine into a directory's or a group's.
///
/// The one statement of which metrics partition: a reader that needs to know asks the
/// registry rather than listing names of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum MetricRollup {
    /// Values add, so a row's value is the sum of its parts' and the metric partitions by
    /// population: a measure in a row's measure objects.
    Sum,
    /// An estimate derived once from statistics pooled across the files measured, so a
    /// total over mixed files is not the sum of its parts' estimates
    /// ([`LogicalWordStats`]): reported beside the measures, never among them.
    Pooled,
}

/// The registry entry named `name`, if any.
pub fn metric_def(name: &str) -> Option<&'static MetricDef> {
    METRICS.iter().find(|metric| metric.name == name)
}

/// Fingerprint of semantic analyzer options; operational worker count is excluded.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct OptionsFingerprint(pub u64);

/// Fused physical-line and raw-word analyzer.
pub const CONTENT_BASIC: AnalyzerId = AnalyzerId("content-basic-v1");
/// Common-language code/comment/blank analyzer.
pub const CODE_SLOC: AnalyzerId = AnalyzerId("code-sloc-v1");
/// Plain-text logical word and paragraph analyzer.
pub const TEXT_LOGICAL: AnalyzerId = AnalyzerId("text-logical-v1");
/// Reader-visible Markdown prose analyzer.
pub const MARKDOWN_PROSE: AnalyzerId = AnalyzerId("markdown-prose-v1");
/// Code-structure declaration and relation analyzer.
pub const CODE_STRUCTURE: AnalyzerId = AnalyzerId("code-structure-v1");

/// The single registry of content metric names, owners, and definitions.
pub const METRICS: &[MetricDef] = &[
    MetricDef {
        name: "physical_lines",
        owner: AnalysisSet::LINES_ONLY,
        analyzer: CONTENT_BASIC,
        doc: "Logical physical lines across admitted text files.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "blank_lines",
        owner: AnalysisSet::LINES_ONLY,
        analyzer: CONTENT_BASIC,
        doc: "Whitespace-only physical lines.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "nonblank_lines",
        owner: AnalysisSet::LINES_ONLY,
        analyzer: CONTENT_BASIC,
        doc: "Physical lines containing non-whitespace text.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "raw_words",
        owner: AnalysisSet::LINES_ONLY,
        analyzer: CONTENT_BASIC,
        doc: "Whitespace-delimited words before document projection.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "code_lines",
        owner: AnalysisSet::CODE_ONLY,
        analyzer: CODE_SLOC,
        doc: "Code-bearing lines in supported source languages.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "comment_lines",
        owner: AnalysisSet::CODE_ONLY,
        analyzer: CODE_SLOC,
        doc: "Comment-only lines in supported source languages.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "code_blank_lines",
        owner: AnalysisSet::CODE_ONLY,
        analyzer: CODE_SLOC,
        doc: "Blank lines under the code analyzer's syntax.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "logical_words",
        owner: AnalysisSet::WORDS_ONLY,
        analyzer: TEXT_LOGICAL,
        doc: "Normalized logical word volume.",
        rollup: MetricRollup::Pooled,
    },
    MetricDef {
        name: "paragraphs",
        owner: AnalysisSet::WORDS_ONLY,
        analyzer: TEXT_LOGICAL,
        doc: "Plain-text runs or reader-visible Markdown paragraphs.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "visible_words",
        owner: AnalysisSet::WORDS_ONLY,
        analyzer: MARKDOWN_PROSE,
        doc: "Reader-visible Markdown words.",
        rollup: MetricRollup::Sum,
    },
    MetricDef {
        name: "visible_logical_words",
        owner: AnalysisSet::WORDS_ONLY,
        analyzer: MARKDOWN_PROSE,
        doc: "Normalized reader-visible Markdown words.",
        rollup: MetricRollup::Pooled,
    },
    MetricDef {
        name: "document_words",
        owner: AnalysisSet::WORDS_ONLY,
        analyzer: TEXT_LOGICAL,
        doc: "Logical words after the document-type projection.",
        rollup: MetricRollup::Pooled,
    },
];

/// The set of content analyzers a request enables.
///
/// A set rather than a ladder, because the analyzers are independent: `code` and `words`
/// measure different things over different families and either is useful without the
/// other.  An ordered enum could name only the combinations somebody thought to
/// enumerate — four of the eight this registry already permits — and it made
/// `text-logical-v1` without `markdown-prose-v1` unreachable.
///
/// `lines` is the base every analyzer shares: any analyzer that runs has already
/// streamed the file, so line counts cost nothing extra.  It is therefore implicit in
/// every non-empty set rather than something a caller must remember to request, which is
/// why each `with_*` constructor sets it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct AnalysisSet(u8);

impl AnalysisSet {
    const LINES: u8 = 1 << 0;
    const CODE: u8 = 1 << 1;
    const WORDS: u8 = 1 << 2;
    const STRUCTURE: u8 = 1 << 3;
    const METRICS_KNOWN: u8 = Self::LINES | Self::CODE | Self::WORDS;
    const KNOWN: u8 = Self::LINES | Self::CODE | Self::WORDS | Self::STRUCTURE;

    /// Open no file; preserve the metadata-only behavior.
    pub const NONE: Self = Self(0);
    /// Physical-line and raw-word unit.
    pub const LINES_ONLY: Self = Self(Self::LINES);
    /// Code unit, including its shared line pass.
    pub const CODE_ONLY: Self = Self(Self::LINES | Self::CODE);
    /// Word unit, including its shared line pass.
    pub const WORDS_ONLY: Self = Self(Self::LINES | Self::WORDS);
    /// Structure unit alone (independent of line/code/word metrics).
    pub(crate) const STRUCTURE_ONLY: Self = Self(Self::STRUCTURE);
    /// The released metrics preset: lines, code, and words.
    ///
    /// Keep this bitset fixed when adding registered analyzers. Existing requests
    /// using the preset must keep their workload and cache identity.
    pub const ALL: Self = Self(Self::LINES | Self::CODE | Self::WORDS);

    /// Add physical, blank, and nonblank line counts.
    #[must_use]
    pub const fn with_lines(self) -> Self {
        Self(self.0 | Self::LINES)
    }

    /// Add common-language standard SLOC over the `code` family.
    #[must_use]
    pub const fn with_code(self) -> Self {
        Self(self.0 | Self::LINES | Self::CODE)
    }

    /// Add raw, normalized, and reader-visible word volume.
    #[must_use]
    pub const fn with_words(self) -> Self {
        Self(self.0 | Self::LINES | Self::WORDS)
    }

    /// Whether any source file may be opened.
    pub const fn is_enabled(self) -> bool {
        self.0 != 0
    }

    /// Whether physical-line and raw-word metrics are requested.
    pub const fn includes_lines(self) -> bool {
        self.0 & Self::LINES != 0
    }

    /// Whether standard SLOC is requested.
    pub const fn includes_code(self) -> bool {
        self.0 & Self::CODE != 0
    }

    /// Whether logical and visible word metrics are requested.
    pub const fn includes_words(self) -> bool {
        self.0 & Self::WORDS != 0
    }

    /// Whether code-structure extraction is requested.
    pub const fn includes_structure(self) -> bool {
        self.0 & Self::STRUCTURE != 0
    }

    /// Whether this request includes every unit in `other`.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Every unit in either set.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The analyzers a caller names to request this set, in canonical order.
    ///
    /// [`Self::labels`] without `lines` beside another analyzer, since every analyzer
    /// includes it: a caller types `code`, not `lines,code`. What a note or a tip says when
    /// it names a set, so the words it shows are the words a caller would type.
    pub fn named(self) -> Vec<&'static str> {
        let labels = self.labels();
        if labels.len() > 1 {
            labels.into_iter().filter(|label| *label != "lines").collect()
        } else {
            labels
        }
    }

    /// The shortest value of this axis's grammar that requests exactly this set: `none`,
    /// `all`, or [`Self::named`] joined by commas.
    pub fn request_label(self) -> String {
        if !self.is_enabled() {
            Self::NONE_LABEL.to_owned()
        } else if self == Self::ALL {
            "all".to_owned()
        } else {
            self.named().join(",")
        }
    }

    /// Stable on-disk and fingerprint encoding.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Decode [`Self::bits`], rejecting any analyzer this build does not know.
    ///
    /// How the grammar spells the empty set, and the one spelling of an analyzer set a
    /// `const` can state: every other set is a list [`Self::labels`] builds.
    ///
    /// Named because a surface whose help text states the default analyzer set must read
    /// that spelling rather than write the word again.
    pub const NONE_LABEL: &'static str = "none";

    /// Unknown bits mean a record written by a newer build whose extra analyzers cannot
    /// be honored, so it is refused rather than silently under-reported.
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits & !Self::KNOWN == 0 { Some(Self(bits)) } else { None }
    }

    /// Parse the comma-delimited vocabulary both front ends accept, naming the axis as
    /// the library and the Python API spell it.
    ///
    /// Lives here rather than in either front end because it is the axis's grammar, not
    /// one surface's flag parsing: the CLI and the Python binding must accept exactly the
    /// same words or the two surfaces disagree about what a request means.
    ///
    /// `metrics` and `all` each name the fixed lines, code, and words preset. These and
    /// `none` must stand alone so a total cannot hide additional requested work.
    pub fn parse(value: &str) -> Result<Self, String> {
        Self::parse_labeled(value, "analyze")
    }

    /// `label` is how the calling surface names this axis in its diagnostics: `--analyze`
    /// for the CLI, `analyze` for the Python API. Passed in rather than rewritten
    /// afterwards, because the CLI used to relabel by substring replace and that hit the
    /// user's own token: `--analyze analyzer` reported `invalid --analyze "--analyzer"`,
    /// misquoting the very value it was rejecting (fdu-7j6z).
    pub fn parse_labeled(value: &str, label: &str) -> Result<Self, String> {
        Self::parse_rejecting(value).map_err(|rejection| rejection.labeled(label))
    }

    /// [`Self::parse_labeled`], refusing with the value and expectation rather than a
    /// sentence, so the request model can name the axis in a typed refusal.
    pub(crate) fn parse_rejecting(value: &str) -> Result<Self, Rejection> {
        let mut set = Self::NONE;
        let mut seen: Vec<String> = Vec::new();
        let mut total: Option<&'static str> = None;
        for raw in value.split(',') {
            let token = raw.trim().to_ascii_lowercase();
            if token.is_empty() {
                return Err(Rejection::new(value, "empty entry in the list"));
            }
            if seen.contains(&token) {
                return Err(Rejection::new(value, format!("{token:?} appears more than once")));
            }
            seen.push(token.clone());
            match token.as_str() {
                "none" => total = Some(Self::NONE_LABEL),
                "all" | "metrics" => {
                    total = Some(if token == "all" { "all" } else { "metrics" });
                    set = Self::ALL;
                }
                "lines" => set = set.with_lines(),
                "code" => set = set.with_code(),
                "words" => set = set.with_words(),
                other => {
                    return Err(Rejection::new(
                        other,
                        "expected one of none, lines, code, words, all, metrics",
                    ));
                }
            }
        }
        if let Some(total) = total {
            if seen.len() > 1 {
                return Err(Rejection::new(
                    value,
                    format!("{total:?} names the whole axis and cannot be combined"),
                ));
            }
            if total == Self::NONE_LABEL {
                return Ok(Self::NONE);
            }
        }
        Ok(set)
    }

    /// The analyzer units this set requests, in canonical order: `lines` for every
    /// non-empty set, then `code` and `words` when requested.
    pub fn units(self) -> impl Iterator<Item = ContentUnit> {
        ContentUnit::ALL.iter().copied().filter(move |unit| self.0 & unit.bit() != 0)
    }

    /// Requested analyzers in canonical order, as the CLI and reports spell them.
    pub fn labels(self) -> Vec<&'static str> {
        let mut labels = Vec::new();
        if self.includes_lines() {
            labels.push("lines");
        }
        if self.includes_code() {
            labels.push("code");
        }
        if self.includes_words() {
            labels.push("words");
        }
        if self.includes_structure() {
            labels.push("structure");
        }
        labels
    }
}

enum_with_declared_variants! {
    /// One analyzer unit: the outcomes a content record holds for one analyzer of an
    /// [`AnalysisSet`], and the unit a content sidecar keeps one record set for.
    ///
    /// `lines` is the shared pass every other metrics unit runs on top of, so its set also
    /// holds what every metrics unit shares: a record's apparent bytes and its content
    /// detection. `structure` is an independent sidecar holding verified per-file
    /// code-structure extraction records.
    ///
    /// Non-exhaustive, because later builds may add units (such as entity metrics), so each
    /// is an additive change: a match outside this crate names the units it acts on and
    /// handles the rest as a group, and labels any with [`Self::label`].
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
    #[non_exhaustive]
    pub enum ContentUnit {
        /// Physical, blank, and nonblank lines and raw words, with the shared detection.
        Lines,
        /// Common-language standard SLOC.
        Code,
        /// Logical and reader-visible words.
        Words,
        /// Per-file code-structure declarations and written relationships.
        Structure,
    }
}

impl ContentUnit {
    /// Every unit, in canonical order: the vocabulary the Python package is held to
    /// (`contract()["content_units"]`), so a unit added here fails that check until Python
    /// decodes it, rather than reaching a caller as a later build's plain label.
    ///
    /// Built from the enum's own declaration, so a unit added there is listed here. A
    /// slice, so a later unit changes its length and not its type.
    pub const ALL: &'static [Self] = &Self::DECLARED;

    /// The label a request, a report, and a sidecar's name give this unit.
    ///
    /// Labels are a naming contract with released builds: a build recognizes the sidecar
    /// of a unit it does not know only by a label of 1 to 32 lowercase ASCII letters, so a
    /// unit added later keeps that shape, or older builds list its sidecar as a file that
    /// is not fdu's and never clear it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lines => "lines",
            Self::Code => "code",
            Self::Words => "words",
            Self::Structure => "structure",
        }
    }

    /// The unit a label names, or `None` for a label this build does not know.
    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|unit| unit.label() == label)
    }

    /// The analyzer set a run of this unit alone requests: metrics units include the shared
    /// lines pass (`code` is `lines,code`); `structure` stands alone.
    pub const fn set(self) -> AnalysisSet {
        match self {
            Self::Lines => AnalysisSet::LINES_ONLY,
            Self::Code => AnalysisSet::CODE_ONLY,
            Self::Words => AnalysisSet::WORDS_ONLY,
            Self::Structure => AnalysisSet::STRUCTURE_ONLY,
        }
    }

    const fn bit(self) -> u8 {
        match self {
            Self::Lines => AnalysisSet::LINES,
            Self::Code => AnalysisSet::CODE,
            Self::Words => AnalysisSet::WORDS,
            Self::Structure => AnalysisSet::STRUCTURE,
        }
    }
}

/// A set of analyzer units, as opposed to an [`AnalysisSet`]: `code` here is the code unit
/// alone, never the lines pass it runs on. Which record sets a run restored, holds stale
/// records in, or produced afresh, and so which it writes back.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct ContentUnits(u8);

impl ContentUnits {
    /// No unit.
    pub(crate) const NONE: Self = Self(0);

    /// Every unit `set` requests.
    pub(crate) fn of(set: AnalysisSet) -> Self {
        set.units().fold(Self::NONE, Self::with)
    }

    /// This set and `unit`.
    #[must_use]
    pub(crate) const fn with(self, unit: ContentUnit) -> Self {
        Self(self.0 | unit.bit())
    }

    /// Units in either set.
    #[must_use]
    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Units in this set and not in `other`.
    #[must_use]
    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub(crate) const fn contains(self, unit: ContentUnit) -> bool {
        self.0 & unit.bit() != 0
    }

    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The units, in canonical order.
    pub(crate) fn iter(self) -> impl Iterator<Item = ContentUnit> {
        ContentUnit::ALL.iter().copied().filter(move |unit| self.contains(*unit))
    }

    /// The analyzer set a run of these units requests: metrics units include the shared
    /// lines pass every metrics unit runs on. Empty for no unit.
    pub(crate) const fn run(self) -> AnalysisSet {
        if self.0 == 0 {
            AnalysisSet::NONE
        } else if self.0 & AnalysisSet::METRICS_KNOWN != 0 {
            AnalysisSet(self.0 | AnalysisSet::LINES)
        } else {
            AnalysisSet(self.0)
        }
    }
}

/// Content-derived classification evidence retained separately from name grouping.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ContentDetection {
    /// Type suggested by the bounded content probe.
    pub file_type: FileTypeId,
    /// Broad family suggested by the bounded content probe.
    pub family: ContentFamily,
    /// Evidence source.
    pub source: DetectionSource,
    /// Strength of the evidence.
    pub confidence: DetectionConfidence,
    /// Orthogonal generated, vendored, and documentation markers.
    pub flags: ClassificationFlags,
}

impl From<Classification> for ContentDetection {
    fn from(value: Classification) -> Self {
        Self {
            file_type: value.file_type,
            family: value.family,
            source: value.source,
            confidence: value.confidence,
            flags: value.flags,
        }
    }
}

impl From<ContentDetection> for Classification {
    fn from(value: ContentDetection) -> Self {
        Self {
            file_type: value.file_type,
            family: value.family,
            source: value.source,
            confidence: value.confidence,
            flags: value.flags,
        }
    }
}

/// Settings for one analysis pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct AnalysisRequest {
    /// Analyzer bundle to run.
    pub profile: AnalysisSet,
    /// Maximum worker count; zero selects the available parallelism.
    pub workers: usize,
}

impl Default for AnalysisRequest {
    fn default() -> Self {
        Self { profile: AnalysisSet::NONE, workers: 0 }
    }
}

impl AnalysisRequest {
    /// Set the analyzer bundle and worker limit. Zero workers selects automatic parallelism.
    pub const fn new(profile: AnalysisSet, workers: usize) -> Self {
        Self { profile, workers }
    }

    /// Fingerprint only settings that can change a stored answer.
    pub fn options_fingerprint(self) -> OptionsFingerprint {
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01b3;
        let hash = [self.profile.bits()]
            .into_iter()
            .fold(OFFSET, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(PRIME));
        OptionsFingerprint(hash)
    }
}

/// Analyzer/rule/options identity attached to cached and reported content.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct ContentProvenance {
    /// Compiled file-type rule identity.
    pub type_rules_fingerprint: u64,
    /// Semantic option identity.
    pub options_fingerprint: OptionsFingerprint,
    /// Analyzer dialects enabled by the profile.
    pub analyzers: Vec<(AnalyzerId, AnalyzerVersion)>,
}

impl ContentProvenance {
    /// Resolve analyzer dialects implied by a request, under a given set of type rules.
    ///
    /// The fingerprint is passed rather than read from a global: a caller may run two
    /// indexes under different taxonomies in one process, and a record must record the
    /// rules that actually produced it.
    pub fn for_request(request: AnalysisRequest, type_rules_fingerprint: u64) -> Self {
        const VERSION_ONE: AnalyzerVersion = AnalyzerVersion(1);
        let mut analyzers = Vec::new();
        if request.profile.includes_lines() {
            analyzers.push((CONTENT_BASIC, VERSION_ONE));
        }
        if request.profile.includes_code() {
            // 5: preserve Python f-string context in replacement fields (fdu-ti1n).
            // Version 4 can count nested string text as a comment or expression
            // comments as literal text.
            analyzers.push((CODE_SLOC, AnalyzerVersion(6)));
        }
        if request.profile.includes_words() {
            analyzers.push((TEXT_LOGICAL, VERSION_ONE));
            // 2: a Markdown file over the exact bound is counted as plain text and its
            // record says so (fdu-b2qz); a record from 1 held the rendered count.
            analyzers.push((MARKDOWN_PROSE, AnalyzerVersion(2)));
        }
        if request.profile.includes_structure() {
            analyzers.push((CODE_STRUCTURE, VERSION_ONE));
        }
        Self {
            type_rules_fingerprint,
            options_fingerprint: request.options_fingerprint(),
            analyzers,
        }
    }
}

/// Additive sufficient statistics for FlexDoc-style logical word volume.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LogicalWordStats {
    /// Non-whitespace wide/fullwidth characters, each worth half a logical word.
    pub wide_chars: u64,
    /// Whitespace-delimited non-wide tokens.
    pub nonwide_tokens: u64,
    /// Non-whitespace non-wide characters used by the 3..6 clamp.
    pub nonwide_chars: u64,
}

/// Metrics owned by the always-present line analyzer unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BasicMetrics {
    /// Logical physical lines across admitted text files.
    pub physical_lines: u64,
    /// Whitespace-only lines.
    pub blank_lines: u64,
    /// Lines containing at least one non-whitespace character.
    pub nonblank_lines: u64,
    /// Whitespace-delimited words before document projection.
    pub raw_words: u64,
}

/// Metrics owned by the code analyzer unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CodeMetrics {
    /// Code-bearing lines.
    pub code_lines: u64,
    /// Comment-only lines.
    pub comment_lines: u64,
    /// Blank lines under the code analyzer's syntax.
    pub code_blank_lines: u64,
}

/// Metrics owned by the word analyzer unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WordMetrics {
    /// Plain-text paragraph runs or visible Markdown paragraphs.
    pub paragraphs: u64,
    /// Reader-visible Markdown words.
    pub visible_words: u64,
    /// Additive logical-word sufficient statistics.
    pub logical_word_stats: LogicalWordStats,
    /// Reader-visible Markdown logical-word sufficient statistics.
    pub visible_logical_word_stats: LogicalWordStats,
}

/// One analyzer unit's explicit coverage and optional successful value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AnalyzerOutcome<T> {
    /// Why the unit did or did not produce a value.
    coverage: CoverageReason,
    /// Successful measured value; absent for every non-analyzed outcome.
    value: Option<T>,
}

impl<T> AnalyzerOutcome<T> {
    /// A successful analyzer result.
    pub(crate) const fn analyzed(value: T) -> Self {
        Self { coverage: CoverageReason::Analyzed, value: Some(value) }
    }

    /// A unit that could not produce a value for the named reason.
    pub(crate) fn unavailable(coverage: CoverageReason) -> Self {
        assert!(
            !matches!(coverage, CoverageReason::Analyzed | CoverageReason::TextOnly),
            "an outcome with a value must carry one"
        );
        Self { coverage, value: None }
    }

    /// A value counted from the file as plain text ([`CoverageReason::TextOnly`]).
    pub(crate) const fn text_only(value: T) -> Self {
        Self { coverage: CoverageReason::TextOnly, value: Some(value) }
    }

    /// Coverage outcome for this unit.
    pub const fn coverage(&self) -> CoverageReason {
        self.coverage
    }

    /// Measured value: present for an analyzed outcome and for one counted as plain
    /// text, absent for every unavailable outcome.
    pub const fn value(self) -> Option<T>
    where
        T: Copy,
    {
        self.value
    }

    pub(crate) fn from_parts(coverage: CoverageReason, value: Option<T>) -> Option<Self> {
        if matches!(coverage, CoverageReason::Analyzed | CoverageReason::TextOnly)
            == value.is_some()
        {
            Some(Self { coverage, value })
        } else {
            None
        }
    }

    /// Operational failures must be retried rather than treated as cache hits.
    pub const fn is_reusable(&self) -> bool {
        !matches!(self.coverage, CoverageReason::IoError | CoverageReason::ChangedDuringRead)
    }
}

impl LogicalWordStats {
    pub(crate) fn add_assign(&mut self, other: Self) {
        self.wide_chars = self.wide_chars.saturating_add(other.wide_chars);
        self.nonwide_tokens = self.nonwide_tokens.saturating_add(other.nonwide_tokens);
        self.nonwide_chars = self.nonwide_chars.saturating_add(other.nonwide_chars);
    }

    /// Derive rounded logical words after aggregation.
    pub fn logical_words(self) -> u64 {
        let chars = u128::from(self.nonwide_chars);
        let tokens = u128::from(self.nonwide_tokens);
        let wide = u128::from(self.wide_chars);
        let (numerator, denominator) = if tokens.saturating_mul(6) < chars {
            (chars.saturating_add(wide.saturating_mul(3)), 6)
        } else if tokens.saturating_mul(3) > chars {
            (chars.saturating_mul(2).saturating_add(wide.saturating_mul(3)), 6)
        } else {
            (tokens.saturating_mul(2).saturating_add(wide), 2)
        };
        let rounded = numerator.saturating_add(denominator / 2) / denominator;
        u64::try_from(rounded).unwrap_or(u64::MAX)
    }
}

/// Fixed additive metric slots shipped by the first content schema.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MetricValues {
    /// Logical physical lines across accepted text files.
    pub physical_lines: u64,
    /// Whitespace-only lines.
    pub blank_lines: u64,
    /// Lines containing at least one non-whitespace character.
    pub nonblank_lines: u64,
    /// Whitespace-delimited prose words before markup projection.
    pub raw_words: u64,
    /// Code-bearing lines under `code-sloc-v1`.
    pub code_lines: u64,
    /// Comment-only lines under `code-sloc-v1`.
    pub comment_lines: u64,
    /// Blank lines under `code-sloc-v1`, distinct from whitespace-only source lines.
    pub code_blank_lines: u64,
    /// Plain-text paragraph runs.
    pub paragraphs: u64,
    /// Reader-visible Markdown words.
    pub visible_words: u64,
    /// Additive logical-word sufficient statistics.
    pub logical_word_stats: LogicalWordStats,
    /// Reader-visible Markdown logical-word sufficient statistics.
    pub visible_logical_word_stats: LogicalWordStats,
}

/// Why a requested file did or did not produce metrics.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub enum CoverageReason {
    /// Requested analyzers completed.
    Analyzed,
    /// Known binary type or a NUL byte made text metrics inapplicable.
    Binary,
    /// Input was not valid UTF-8.
    InvalidUtf8,
    /// A recognized Unicode byte-order mark names an encoding no analyzer decodes.
    UnsupportedEncoding,
    /// No shipped analyzer accepts this type.
    Unsupported,
    /// File I/O failed; the human error is retained separately.
    IoError,
    /// Metadata changed while the file was being read.
    ChangedDuringRead,
    /// The unit produced a value by counting the file as plain text rather than as the
    /// document it is: a Markdown file over the exact bound under the words unit, whose
    /// every word is counted visible and whose paragraphs are its blank-line runs.
    TextOnly,
}

impl CoverageReason {
    /// The stable label emitted in machine reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Analyzed => "analyzed",
            Self::Binary => "binary",
            Self::InvalidUtf8 => "invalid_utf8",
            Self::UnsupportedEncoding => "unsupported_encoding",
            Self::Unsupported => "unsupported",
            Self::IoError => "io_error",
            Self::ChangedDuringRead => "changed_during_read",
            Self::TextOnly => "text_only",
        }
    }
}

/// Sparse analysis record for one regular file.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct FileAnalysis {
    /// Metadata fingerprint this result describes.
    pub fingerprint: Fingerprint,
    /// Apparent bytes represented by the record.
    pub bytes: u64,
    /// Bounded content evidence, kept separate from name-based grouping.
    pub detection: ContentDetection,
    /// Shared physical-line and raw-word outcome.
    pub lines: AnalyzerOutcome<BasicMetrics>,
    /// Code outcome when the request included the code unit.
    pub code: Option<AnalyzerOutcome<CodeMetrics>>,
    /// Word outcome when the request included the word unit.
    pub words: Option<AnalyzerOutcome<WordMetrics>>,
    /// Optional path-specific failure detail.
    pub error: Option<String>,
}

impl FileAnalysis {
    /// Whether optional unit slots exactly match the tier's requested analyzer set.
    pub const fn matches_profile(&self, profile: AnalysisSet) -> bool {
        self.code.is_some() == profile.includes_code()
            && self.words.is_some() == profile.includes_words()
    }

    /// File-level operational failure, counted once even though it affects every unit.
    pub const fn operational_failure(&self) -> Option<CoverageReason> {
        match self.lines.coverage() {
            CoverageReason::IoError => Some(CoverageReason::IoError),
            CoverageReason::ChangedDuringRead => Some(CoverageReason::ChangedDuringRead),
            CoverageReason::Analyzed
            | CoverageReason::TextOnly
            | CoverageReason::Binary
            | CoverageReason::InvalidUtf8
            | CoverageReason::UnsupportedEncoding
            | CoverageReason::Unsupported => None,
        }
    }

    /// Whether every retained requested unit is safe to reuse.
    pub const fn is_reusable(&self) -> bool {
        self.operational_failure().is_none()
            && self.lines.is_reusable()
            && match self.code {
                Some(outcome) => outcome.is_reusable(),
                None => true,
            }
            && match self.words {
                Some(outcome) => outcome.is_reusable(),
                None => true,
            }
    }

    /// The units this record holds an outcome for: `lines` always, and `code` and
    /// `words` where their slots are filled.
    pub(crate) const fn units(&self) -> ContentUnits {
        let units = ContentUnits::NONE.with(ContentUnit::Lines);
        let units = if self.code.is_some() { units.with(ContentUnit::Code) } else { units };
        if self.words.is_some() { units.with(ContentUnit::Words) } else { units }
    }
}

/// Owned immutable candidate captured before worker execution.
///
/// Crate-private with [`Index::analysis_candidates`] and [`Index::apply_analysis`] until
/// the request model (P1.3) decides whether an out-of-crate analyzer is a supported
/// surface (`fdu-5upj`): the tier must be prepared for a candidate's identity before a
/// result for it can commit, and preparation is crate-private.
///
/// [`Index::analysis_candidates`]: crate::Index::analysis_candidates
/// [`Index::apply_analysis`]: crate::Index::apply_analysis
#[derive(Clone, Debug)]
pub(crate) struct AnalysisCandidate {
    /// Generation-safe index identity.
    pub entry_id: EntryId,
    /// Entry revision at capture time.
    pub revision: u64,
    /// Path relative to the index root.
    pub relative_path: PathBuf,
    /// Absolute filesystem path.
    pub absolute_path: PathBuf,
    /// Last observed attributes.
    pub attrs: Attrs,
    /// Metadata-only classification.
    pub classification: Classification,
    /// The outcomes the sidecar already holds for this file under its fingerprint, when
    /// some but not all of the request's unit sets restored it, so the read runs only the
    /// units that missed. Always holds the lines unit, which the read verifies.
    pub cached: Option<FileAnalysis>,
}

/// Live file identity used to match a sidecar record on cache-only restore.
///
/// Restore does not classify and does not open the file. The sidecar already stores the
/// classification that `apply_analysis` would have committed, and the apply-path
/// classify self-check is a crate-private consistency guard, not part of the answer.
#[derive(Clone, Debug)]
pub(crate) struct RestoreCandidate {
    /// Generation-safe index identity.
    pub entry_id: EntryId,
    /// Entry revision at capture time.
    pub revision: u64,
    /// Path relative to the index root.
    pub relative_path: PathBuf,
    /// Last observed attributes.
    pub attrs: Attrs,
}

/// Trait exposing the relative path owned by each slot in [`RestoreCandidates`], allowing
/// [`PathSlotMap`] to hash and compare slot paths without cloning every `PathBuf`.
pub(crate) trait HasRelativePath {
    fn relative_path(&self) -> &Path;
}

impl HasRelativePath for RestoreCandidate {
    fn relative_path(&self) -> &Path {
        &self.relative_path
    }
}

/// Index from relative path to slot index in [`RestoreCandidates::slots`].
///
/// On Unix, stores a compact open-addressed table of `u32` slot indexes keyed by normalized
/// path bytes so restoring 25k–500k files avoids cloning every `PathBuf` and avoids
/// component-walking `Path::hash` / `Path::eq`. On non-Unix targets, delegates directly to
/// `HashMap<PathBuf, usize>` to preserve platform path semantics verbatim.
#[cfg(unix)]
pub(crate) struct PathSlotMap {
    buckets: Vec<u32>,
    hasher: std::collections::hash_map::RandomState,
    len: usize,
}

#[cfg(unix)]
impl PathSlotMap {
    const EMPTY: u32 = u32::MAX;

    pub(crate) fn with_capacity(capacity: usize) -> Self {
        // Keep load factor <= 0.5 with power-of-two capacity for fast bitmask probing.
        let min_buckets = capacity.saturating_mul(2).max(16);
        let bucket_count = min_buckets.checked_next_power_of_two().unwrap_or(1 << 20);
        Self {
            buckets: vec![Self::EMPTY; bucket_count],
            hasher: std::collections::hash_map::RandomState::new(),
            len: 0,
        }
    }

    #[cfg(test)]
    pub(crate) const fn len(&self) -> usize {
        self.len
    }

    fn hash_bytes(&self, bytes: &[u8]) -> usize {
        use std::hash::BuildHasher as _;
        #[allow(clippy::cast_possible_truncation)]
        {
            self.hasher.hash_one(bytes) as usize
        }
    }

    fn grow<T: HasRelativePath>(&mut self, slots: &[T]) {
        let new_cap =
            self.buckets.len().checked_mul(2).expect("PathSlotMap capacity overflow").max(16);
        let mask = new_cap - 1;
        let mut new_buckets = vec![Self::EMPTY; new_cap];
        for &entry in &self.buckets {
            if entry == Self::EMPTY {
                continue;
            }
            let key = super::content_index::normalized(slots[entry as usize].relative_path());
            let mut idx = self.hash_bytes(key.as_os_str().as_encoded_bytes()) & mask;
            while new_buckets[idx] != Self::EMPTY {
                idx = (idx + 1) & mask;
            }
            new_buckets[idx] = entry;
        }
        self.buckets = new_buckets;
    }

    pub(crate) fn insert<T: HasRelativePath>(&mut self, slots: &[T], slot_idx: usize) {
        assert!(
            slot_idx < Self::EMPTY as usize,
            "PathSlotMap slot index {slot_idx} exceeds u32::MAX - 1"
        );
        #[allow(clippy::cast_possible_truncation)]
        let slot_u32 = slot_idx as u32;
        if self.len.saturating_mul(10) >= self.buckets.len().saturating_mul(6) {
            self.grow(slots);
        }
        let key = super::content_index::normalized(slots[slot_idx].relative_path());
        let key_bytes = key.as_os_str().as_encoded_bytes();
        let mask = self.buckets.len() - 1;
        let mut idx = self.hash_bytes(key_bytes) & mask;
        loop {
            let entry = self.buckets[idx];
            if entry == Self::EMPTY {
                self.buckets[idx] = slot_u32;
                self.len += 1;
                return;
            }
            let existing = super::content_index::normalized(slots[entry as usize].relative_path());
            if existing.as_os_str().as_encoded_bytes() == key_bytes {
                // Preserve HashMap::insert overwrite semantics: last visited alias wins.
                self.buckets[idx] = slot_u32;
                return;
            }
            idx = (idx + 1) & mask;
        }
    }

    pub(crate) fn get_unix_bytes<T: HasRelativePath>(
        &self,
        slots: &[T],
        raw: &[u8],
    ) -> Option<usize> {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt as _;

        if self.len == 0 {
            return None;
        }
        let owned;
        let key_bytes = if super::content_index::needs_normalization(raw) {
            owned = super::content_index::normalized(Path::new(OsStr::from_bytes(raw)));
            owned.as_os_str().as_encoded_bytes()
        } else {
            raw
        };
        let mask = self.buckets.len() - 1;
        let mut idx = self.hash_bytes(key_bytes) & mask;
        loop {
            let entry = self.buckets[idx];
            if entry == Self::EMPTY {
                return None;
            }
            let existing_path = slots[entry as usize].relative_path();
            let existing_raw = existing_path.as_os_str().as_encoded_bytes();
            let matches = if super::content_index::needs_normalization(existing_raw) {
                super::content_index::normalized(existing_path).as_os_str().as_encoded_bytes()
                    == key_bytes
            } else {
                existing_raw == key_bytes
            };
            if matches {
                return Some(entry as usize);
            }
            idx = (idx + 1) & mask;
        }
    }

    #[cfg(test)]
    pub(crate) fn get_path<T: HasRelativePath>(&self, slots: &[T], path: &Path) -> Option<usize> {
        self.get_unix_bytes(slots, path.as_os_str().as_encoded_bytes())
    }
}

#[cfg(not(unix))]
pub(crate) struct PathSlotMap {
    map: HashMap<PathBuf, usize>,
}

#[cfg(not(unix))]
impl PathSlotMap {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self { map: HashMap::with_capacity(capacity) }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    pub(crate) fn insert<T: HasRelativePath>(&mut self, slots: &[T], slot_idx: usize) {
        self.map.insert(slots[slot_idx].relative_path().to_path_buf(), slot_idx);
    }

    pub(crate) fn get_path<T: HasRelativePath>(&self, _slots: &[T], path: &Path) -> Option<usize> {
        self.map.get(path).copied()
    }
}

/// The files an analysis may read, as restore matches sidecar records against them
/// ([`crate::Index::restore_analysis_candidates`]).
pub(crate) struct RestoreCandidates<T> {
    /// What the caller made of each file's [`RestoreCandidate`], in walk order.
    pub slots: Vec<T>,
    /// The position in `slots` of the file at each relative path. Trailing-separator
    /// aliases collapse here: the file visited last holds the path, and an earlier one
    /// stays in `slots`, reachable from no path.
    pub by_path: PathSlotMap,
    /// Files visited, aliases included.
    pub visited: u64,
}

/// Worker result submitted to the index's derived-data mutation boundary.
#[derive(Clone, Debug)]
pub(crate) struct AnalysisObservation {
    /// Candidate identity and expectation.
    pub candidate: AnalysisCandidate,
    /// Analyzer set whose tier may accept the result.
    pub profile: AnalysisSet,
    /// Analyzer identity whose tier may accept the result.
    pub provenance: ContentProvenance,
    /// Completed or skipped analysis record.
    pub analysis: FileAnalysis,
}

/// Result of conditionally committing one worker observation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AnalysisApplyOutcome {
    /// The sparse record and ancestor rollups changed.
    Applied,
    /// The result was discarded: metadata changed after candidate capture, or the content
    /// tier holds another identity than the one the result was produced under, which is
    /// the same answer because both mean the result describes something else.
    Stale,
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{
        AnalysisRequest, AnalysisSet, AnalyzerOutcome, AnalyzerVersion, CODE_SLOC,
        ContentProvenance, ContentUnit, CoverageReason, LogicalWordStats, METRICS,
    };

    #[test]
    fn legacy_all_is_the_fixed_metrics_workload() {
        assert_eq!(
            AnalysisSet::parse("all"),
            Ok(AnalysisSet::LINES_ONLY
                .union(AnalysisSet::CODE_ONLY)
                .union(AnalysisSet::WORDS_ONLY)),
        );
    }

    /// Every unit's label parses back to it, and the labels are the ones a request, a
    /// report, and a sidecar's name carry. `ALL` is what the Python package's `ContentUnit`
    /// is held to, and it lists every unit by construction, since it is the list the enum
    /// is declared from: a unit added there is in it and fails Python's check until Python
    /// decodes it.
    #[test]
    fn every_content_unit_round_trips_through_its_stable_label() {
        for &unit in ContentUnit::ALL {
            assert_eq!(ContentUnit::from_label(unit.label()), Some(unit));
            assert!(unit.set().units().any(|requested| requested == unit), "{unit:?}");
        }
        let labels: Vec<&str> = ContentUnit::ALL.iter().map(|unit| unit.label()).collect();
        assert_eq!(labels, ["lines", "code", "words", "structure"]);
        assert_eq!(ContentUnit::from_label("entities"), None, "a later build's unit");
    }

    #[test]
    #[should_panic(expected = "an outcome with a value must carry one")]
    fn unavailable_outcome_cannot_claim_success() {
        let _: AnalyzerOutcome<()> = AnalyzerOutcome::unavailable(CoverageReason::Analyzed);
    }

    #[test]
    fn metric_registry_has_unique_names_and_one_requestable_owner_each() {
        let mut names = HashSet::new();
        for metric in METRICS {
            assert!(names.insert(metric.name), "duplicate metric name {}", metric.name);
            assert!(
                matches!(
                    metric.owner,
                    AnalysisSet::LINES_ONLY | AnalysisSet::CODE_ONLY | AnalysisSet::WORDS_ONLY
                ),
                "{} has a non-unit owner {:?}",
                metric.name,
                metric.owner
            );
        }
        assert_eq!(names.len(), 12);
    }

    #[test]
    fn only_the_logical_word_estimates_are_pooled() {
        let pooled: Vec<&str> = METRICS
            .iter()
            .filter(|metric| metric.rollup == super::MetricRollup::Pooled)
            .map(|metric| metric.name)
            .collect();
        assert_eq!(pooled, ["logical_words", "visible_logical_words", "document_words"]);
    }

    #[test]
    fn logical_words_derive_only_after_additive_stats_are_combined() {
        let first = LogicalWordStats { wide_chars: 3, nonwide_tokens: 1, nonwide_chars: 12 };
        let second = LogicalWordStats { wide_chars: 1, nonwide_tokens: 9, nonwide_chars: 6 };
        let combined = LogicalWordStats {
            wide_chars: first.wide_chars + second.wide_chars,
            nonwide_tokens: first.nonwide_tokens + second.nonwide_tokens,
            nonwide_chars: first.nonwide_chars + second.nonwide_chars,
        };
        assert_eq!(combined.logical_words(), 8);
    }

    #[test]
    fn logical_words_match_the_pinned_rational_clamp_and_half_up_rounding() {
        let logical = |wide_chars, nonwide_tokens, nonwide_chars| {
            LogicalWordStats { wide_chars, nonwide_tokens, nonwide_chars }.logical_words()
        };
        assert_eq!(logical(0, 0, 0), 0);
        assert_eq!(logical(0, 2, 9), 2, "ordinary prose passes through");
        assert_eq!(logical(0, 1, 12), 2, "long tokens use the six-character floor");
        assert_eq!(logical(0, 4, 4), 1, "short tokens use the three-character ceiling");
        assert_eq!(logical(3, 0, 0), 2, "wide halves round up once");
        assert_eq!(logical(1, 1, 1), 1, "mixed fractions combine before rounding");
    }

    #[test]
    fn the_analyzer_vocabulary_parses_every_accepted_spelling() {
        let cases = [
            ("none", AnalysisSet::NONE),
            ("lines", AnalysisSet::NONE.with_lines()),
            ("code", AnalysisSet::NONE.with_code()),
            ("words", AnalysisSet::NONE.with_words()),
            ("all", AnalysisSet::ALL),
            ("metrics", AnalysisSet::ALL),
            ("  MeTrIcS  ", AnalysisSet::ALL),
            // Order is irrelevant: a set has no order, so neither spelling is preferred.
            ("code,words", AnalysisSet::ALL),
            ("words,code", AnalysisSet::ALL),
            // `lines` is already implied by any analyzer, so naming it adds nothing.
            ("lines,code", AnalysisSet::NONE.with_code()),
            // Whitespace and case are incidental, as in every other list flag.
            (" CODE , Words ", AnalysisSet::ALL),
        ];
        for (input, expected) in cases {
            assert_eq!(AnalysisSet::parse(input), Ok(expected), "parsing {input:?}");
        }
    }

    #[test]
    fn the_analyzer_vocabulary_rejects_every_incoherent_request() {
        // Each rejection names what was wrong; a set flag that silently drops a token is
        // how a caller ends up believing it measured something it did not.
        let cases = [
            ("", "empty entry"),
            ("code,,words", "empty entry"),
            ("code,code", "more than once"),
            ("basic", "expected one of"),
            ("documents", "expected one of"),
            ("full", "expected one of"),
            ("none,code", "cannot be combined"),
            ("all,code", "cannot be combined"),
            ("metrics,code", "cannot be combined"),
            ("all,metrics", "cannot be combined"),
            ("metrics,metrics", "more than once"),
            ("none,all", "cannot be combined"),
        ];
        for (input, needle) in cases {
            let error = AnalysisSet::parse(input).expect_err(&format!("{input:?} must fail"));
            assert!(error.contains(needle), "parsing {input:?} said {error:?}, wanted {needle:?}");
        }
    }

    /// The CLI used to relabel by substring replace, which rewrote the user's own token:
    /// `--analyze analyzer` reported `invalid --analyze "--analyzer"`, misquoting the very
    /// value it was rejecting. The label is a parameter now, so the value is untouched.
    #[test]
    fn a_label_never_rewrites_the_value_it_is_reporting() {
        for value in ["analyzer", "reanalyze", "analyze-all"] {
            let error = AnalysisSet::parse_labeled(value, "--analyze")
                .expect_err("must reject an unknown analyzer");
            assert!(
                error.contains(&format!("{value:?}")),
                "{error} must quote {value:?} exactly as typed"
            );
            assert!(error.starts_with("invalid --analyze "), "{error} must carry the label");
        }
    }

    #[test]
    fn the_on_disk_encoding_round_trips_and_refuses_unknown_analyzers() {
        for set in [
            AnalysisSet::NONE,
            AnalysisSet::NONE.with_lines(),
            AnalysisSet::NONE.with_code(),
            AnalysisSet::NONE.with_words(),
            AnalysisSet::ALL,
        ] {
            assert_eq!(AnalysisSet::from_bits(set.bits()), Some(set));
        }
        // A record written by a build with an analyzer this one lacks cannot be honored,
        // so it is refused rather than silently under-reported as absent metrics.
        assert_eq!(AnalysisSet::from_bits(0b1000_0000), None);
    }

    #[test]
    fn code_metrics_use_the_updated_analyzer_version() {
        let request = AnalysisRequest { profile: AnalysisSet::NONE.with_code(), workers: 1 };
        let provenance = ContentProvenance::for_request(request, 42);
        assert!(provenance.analyzers.contains(&(CODE_SLOC, AnalyzerVersion(6))));
    }

    #[test]
    fn labels_are_the_vocabulary_parse_accepts() {
        for set in [
            AnalysisSet::NONE.with_lines(),
            AnalysisSet::NONE.with_code(),
            AnalysisSet::NONE.with_words(),
            AnalysisSet::ALL,
        ] {
            let spelled = set.labels().join(",");
            assert_eq!(AnalysisSet::parse(&spelled), Ok(set), "round trip through {spelled:?}");
        }
        assert_eq!(AnalysisSet::NONE.labels(), Vec::<&str>::new());
    }

    /// The shortest spelling of a set is what a caller types, and parses back to the set.
    #[test]
    fn a_request_label_is_the_shortest_spelling_that_parses_back() {
        for (set, named, label) in [
            (AnalysisSet::NONE, &[][..], "none"),
            (AnalysisSet::LINES_ONLY, &["lines"][..], "lines"),
            (AnalysisSet::CODE_ONLY, &["code"][..], "code"),
            (AnalysisSet::WORDS_ONLY, &["words"][..], "words"),
            (AnalysisSet::ALL, &["code", "words"][..], "all"),
        ] {
            assert_eq!(set.named(), named, "{set:?}");
            assert_eq!(set.request_label(), label, "{set:?}");
            assert_eq!(AnalysisSet::parse(label), Ok(set), "round trip through {label:?}");
        }
        assert_eq!(AnalysisSet::CODE_ONLY.union(AnalysisSet::WORDS_ONLY), AnalysisSet::ALL);
        assert_eq!(AnalysisSet::NONE.union(AnalysisSet::LINES_ONLY), AnalysisSet::LINES_ONLY);
    }

    #[test]
    fn path_slot_map_grows_collapses_normalized_aliases_and_preserves_distinct_paths() {
        use super::{HasRelativePath, PathSlotMap};
        use std::path::{Path, PathBuf};

        struct DummySlot(PathBuf);
        impl HasRelativePath for DummySlot {
            fn relative_path(&self) -> &Path {
                &self.0
            }
        }

        // Start tiny (initial capacity 16) and insert 48 distinct paths to force multiple grows.
        let mut slots: Vec<DummySlot> = (0..48)
            .map(|i| DummySlot(PathBuf::from(format!("dir{}/file_{i}.rs", i / 8))))
            .collect();
        // Add alias and non-alias edge cases.
        let alias_cases = [
            "a", "a/", // aliases "a"
            "a/b", "a//b",  // aliases "a/b"
            "a/./b", // aliases "a/b"
            "./a",   // distinct from "a" under Path::eq
            ".",     // distinct from ""
            "",      // distinct from "."
        ];
        let base_idx = slots.len();
        for path in alias_cases {
            slots.push(DummySlot(PathBuf::from(path)));
        }

        let mut map = PathSlotMap::with_capacity(2);
        for idx in 0..slots.len() {
            map.insert(&slots, idx);
        }

        // All 48 generated files resolve to their exact slot after rehashes.
        for idx in 0..48 {
            assert_eq!(map.get_path(&slots, slots[idx].relative_path()), Some(idx));
        }
        // Last visited normalized alias wins.
        assert_eq!(map.get_path(&slots, Path::new("a")), Some(base_idx + 1));
        assert_eq!(map.get_path(&slots, Path::new("a/")), Some(base_idx + 1));
        assert_eq!(map.get_path(&slots, Path::new("a/b")), Some(base_idx + 4));
        assert_eq!(map.get_path(&slots, Path::new("a//b")), Some(base_idx + 4));
        assert_eq!(map.get_path(&slots, Path::new("a/./b")), Some(base_idx + 4));
        // Distinct Path::eq forms stay distinct.
        assert_eq!(map.get_path(&slots, Path::new("./a")), Some(base_idx + 5));
        assert_eq!(map.get_path(&slots, Path::new(".")), Some(base_idx + 6));
        assert_eq!(map.get_path(&slots, Path::new("")), Some(base_idx + 7));
        assert_eq!(map.get_path(&slots, Path::new("missing.rs")), None);
        // 48 distinct + 5 unique from alias_cases ("a", "a/b", "./a", ".", "").
        assert_eq!(map.len(), 53);

        #[cfg(unix)]
        {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt as _;

            let non_utf8 = PathBuf::from(OsStr::from_bytes(b"bin/\xff/raw.dat"));
            let nul_path = PathBuf::from(OsStr::from_bytes(b"weird/a\0b"));
            let i_non_utf8 = slots.len();
            slots.push(DummySlot(non_utf8));
            map.insert(&slots, i_non_utf8);
            let i_nul = slots.len();
            slots.push(DummySlot(nul_path));
            map.insert(&slots, i_nul);
            assert_eq!(map.get_unix_bytes(&slots, b"bin/\xff/raw.dat"), Some(i_non_utf8));
            assert_eq!(map.get_unix_bytes(&slots, b"bin/\xff//raw.dat"), Some(i_non_utf8));
            assert_eq!(map.get_unix_bytes(&slots, b"weird/a\0b"), Some(i_nul));
        }
    }
}
