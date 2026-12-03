//! Every requested metric on every list and tree row: a measure object per population,
//! the pooled estimates beside them, and a directory's type mix.
//!
//! The shape is File Rollup Format v0.1's: a row maps each population (`all`, every
//! regular file the row counts under the selection, and `unignored`, the part no
//! `.gitignore` rule ignores) to a measure object holding `files`, `bytes`,
//! `allocated_bytes`, and every additive metric the request's analyzers own. Estimates
//! derived from pooled statistics do not partition, so they sit beside the measures
//! ([`crate::content::MetricRollup`]).
//!
//! Nothing here runs unless the request enables content analysis or a type mix
//! ([`RowMeasuring::for_request`]): a metadata report's rows carry no measure object and
//! pay for none. When it runs, one pass over the files the selection counts adds each
//! file into the displayed rows among its ancestors, and into no other directory.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::classify::{ContentFamily, FileTypeId};
use crate::content::{
    AnalysisSet, ContentUnit, CoverageReason, FileAnalysis, LogicalWordStats, METRICS, MetricDef,
    MetricRollup,
};
use crate::engine_contract::EntryKind;
use crate::query::Bound;

use super::query_report::{MetricMeasure, measured_file_metric};

/// One slot per registry metric, so a value's position is its metric's.
const SLOTS: usize = METRICS.len();

const OUTCOMES: [CoverageReason; 8] = [
    CoverageReason::Analyzed,
    CoverageReason::Binary,
    CoverageReason::InvalidUtf8,
    CoverageReason::UnsupportedEncoding,
    CoverageReason::Unsupported,
    CoverageReason::IoError,
    CoverageReason::ChangedDuringRead,
    CoverageReason::TextOnly,
];

fn unit_slot(unit: ContentUnit) -> usize {
    ContentUnit::ALL.iter().position(|candidate| *candidate == unit).expect("registered unit")
}

/// One requested analyzer unit's coverage of a measure's counted files.
///
/// Successful partial sums and pooled estimates describe the measured subset. Outcomes
/// plus missing records account for every counted file, even when display bounds hide it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct MeasureCoverage {
    /// Files whose unit produced a value, including a plain-text fallback.
    pub measured_files: u64,
    /// Counted files with no current outcome for this unit.
    pub missing_records: u64,
    outcomes: [u64; OUTCOMES.len()],
}

impl MeasureCoverage {
    const EMPTY: Self =
        Self { measured_files: 0, missing_records: 0, outcomes: [0; OUTCOMES.len()] };

    /// Nonzero known outcome counts, in coverage-reason order.
    pub fn outcomes(&self) -> impl Iterator<Item = (CoverageReason, u64)> + '_ {
        OUTCOMES.into_iter().zip(self.outcomes).filter(|(_, count)| *count != 0)
    }

    fn add(&mut self, outcome: Option<CoverageReason>) {
        let Some(reason) = outcome else {
            self.missing_records = self.missing_records.saturating_add(1);
            return;
        };
        let slot = match reason {
            CoverageReason::Analyzed => 0,
            CoverageReason::Binary => 1,
            CoverageReason::InvalidUtf8 => 2,
            CoverageReason::UnsupportedEncoding => 3,
            CoverageReason::Unsupported => 4,
            CoverageReason::IoError => 5,
            CoverageReason::ChangedDuringRead => 6,
            CoverageReason::TextOnly => 7,
        };
        self.outcomes[slot] = self.outcomes[slot].saturating_add(1);
        if matches!(reason, CoverageReason::Analyzed | CoverageReason::TextOnly) {
            self.measured_files = self.measured_files.saturating_add(1);
        }
    }

    fn merge(&mut self, other: &Self) {
        self.measured_files = self.measured_files.saturating_add(other.measured_files);
        self.missing_records = self.missing_records.saturating_add(other.missing_records);
        for (total, count) in self.outcomes.iter_mut().zip(other.outcomes) {
            *total = total.saturating_add(count);
        }
    }
}

/// One population's additive measures: File Rollup Format's measure object.
///
/// Non-exhaustive, so a later measure, such as an entity tally, is an additive change:
/// code outside the engine reads it; only the engine builds one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Measure {
    /// Regular files.
    pub files: u64,
    /// Apparent bytes across those files.
    pub bytes: u64,
    /// Allocated bytes across those files.
    pub allocated_bytes: u64,
    /// The content analyzers the request enabled, which decide the metrics present.
    analysis: AnalysisSet,
    /// Each additive metric's sum over the files that measured it, by registry slot;
    /// `None` where no file did.
    values: [Option<u64>; SLOTS],
    coverage: [MeasureCoverage; ContentUnit::ALL.len()],
}

impl Measure {
    const fn empty(analysis: AnalysisSet) -> Self {
        Self {
            files: 0,
            bytes: 0,
            allocated_bytes: 0,
            analysis,
            values: [None; SLOTS],
            coverage: [MeasureCoverage::EMPTY; ContentUnit::ALL.len()],
        }
    }

    /// An additive metric's value: `None` when no file of the population measured it, when
    /// the request did not enable its analyzer, or when it is pooled ([`Estimate`]).
    /// A value sums the measured subset identified by [`Self::coverage`].
    pub fn metric(&self, name: &str) -> Option<u64> {
        let slot = METRICS.iter().position(|metric| metric.name == name)?;
        self.owns(&METRICS[slot]).then_some(self.values[slot]).flatten()
    }

    /// Every additive metric the request's analyzers own, in registry order, with its
    /// value, or `None` when no file of the population measured it.
    pub fn metrics(&self) -> impl Iterator<Item = (&'static MetricDef, Option<u64>)> + '_ {
        METRICS
            .iter()
            .enumerate()
            .filter(|(_, metric)| self.owns(metric))
            .map(|(slot, metric)| (metric, self.values[slot]))
    }

    /// Coverage of a requested analyzer unit, or `None` when it was not requested.
    pub fn coverage(&self, unit: ContentUnit) -> Option<&MeasureCoverage> {
        self.analysis.contains(unit.set()).then(|| &self.coverage[unit_slot(unit)])
    }

    /// Coverage of every requested unit, in registry order. Pooled estimates use the
    /// same population's words coverage rather than claiming the whole was measured.
    pub fn coverages(&self) -> impl Iterator<Item = (ContentUnit, &MeasureCoverage)> + '_ {
        self.analysis.units().map(|unit| (unit, &self.coverage[unit_slot(unit)]))
    }

    fn owns(&self, metric: &MetricDef) -> bool {
        metric.rollup == MetricRollup::Sum && self.analysis.contains(metric.owner)
    }

    fn add(&mut self, file: &FileValues) {
        self.files = self.files.saturating_add(1);
        self.bytes = self.bytes.saturating_add(file.bytes);
        self.allocated_bytes = self.allocated_bytes.saturating_add(file.allocated);
        for unit in self.analysis.units() {
            let slot = unit_slot(unit);
            self.coverage[slot].add(file.outcomes[slot]);
        }
        for (slot, value) in file.sums.iter().enumerate() {
            if let Some(value) = value {
                let total = self.values[slot].get_or_insert(0);
                *total = total.saturating_add(*value);
            }
        }
    }

    fn merge(&mut self, other: &Self) {
        self.files = self.files.saturating_add(other.files);
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.allocated_bytes = self.allocated_bytes.saturating_add(other.allocated_bytes);
        for (coverage, part) in self.coverage.iter_mut().zip(&other.coverage) {
            coverage.merge(part);
        }
        for (slot, value) in other.values.iter().enumerate() {
            if let Some(value) = value {
                let total = self.values[slot].get_or_insert(0);
                *total = total.saturating_add(*value);
            }
        }
    }
}

/// One population's pooled estimates, which do not partition and so are not measures.
///
/// Non-exhaustive, so a later estimate is an additive change: code outside the engine
/// reads it; only the engine builds one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Estimate {
    analysis: AnalysisSet,
    /// Each pooled metric's statistics over the files that measured it, by registry slot.
    stats: [Option<LogicalWordStats>; SLOTS],
}

impl Estimate {
    const fn empty(analysis: AnalysisSet) -> Self {
        Self { analysis, stats: [None; SLOTS] }
    }

    /// A pooled metric's estimate over the measured subset, `None` when no file of it measured
    /// the metric, when the request did not enable its analyzer, or when it is additive.
    pub fn metric(&self, name: &str) -> Option<u64> {
        let slot = METRICS.iter().position(|metric| metric.name == name)?;
        self.owns(&METRICS[slot])
            .then_some(self.stats[slot])
            .flatten()
            .map(LogicalWordStats::logical_words)
    }

    /// Every pooled metric the request's analyzers own, in registry order, with its
    /// estimate, or `None` when no file of the population measured it.
    pub fn metrics(&self) -> impl Iterator<Item = (&'static MetricDef, Option<u64>)> + '_ {
        METRICS
            .iter()
            .enumerate()
            .filter(|(_, metric)| self.owns(metric))
            .map(|(slot, metric)| (metric, self.stats[slot].map(LogicalWordStats::logical_words)))
    }

    fn owns(&self, metric: &MetricDef) -> bool {
        metric.rollup == MetricRollup::Pooled && self.analysis.contains(metric.owner)
    }

    fn add(&mut self, file: &FileValues) {
        for (slot, stats) in file.pooled.iter().enumerate() {
            if let Some(stats) = stats {
                self.stats[slot].get_or_insert_with(LogicalWordStats::default).add_assign(*stats);
            }
        }
    }
}

/// A row's measure object per population.
///
/// Non-exhaustive, so a later population is an additive change: code outside the engine
/// reads it; only the engine builds one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct RowMetrics {
    /// Every regular file the row counts under the selection.
    pub all: Measure,
    /// The part no `.gitignore` rule ignores, or `None` where the row's ignored share is
    /// unknown: controls were not observed, or a counted file's classification could not be
    /// established.
    pub unignored: Option<Measure>,
}

/// A row's pooled estimates per population, beside its [`RowMetrics`].
///
/// Non-exhaustive, so a later population is an additive change: code outside the engine
/// reads it; only the engine builds one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct RowEstimates {
    /// Over every regular file the row counts.
    pub all: Estimate,
    /// Over the unignored part, with [`RowMetrics::unignored`]'s null rule.
    pub unignored: Option<Estimate>,
}

/// A directory row's files by file type, bounded with an exact remainder.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// it; only the engine builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeMix {
    /// The types the bound kept, ranked by File Rollup Format's bounded-fallback rule.
    pub types: Vec<TypeShare>,
    /// What the bound left out, or `None` when it left nothing out.
    pub others: Option<TypeOthers>,
}

/// One file type's part of a directory row.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// it; only the engine builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeShare {
    /// The file type, as a file row's classification names it.
    pub file_type: FileTypeId,
    /// The type's family.
    pub family: ContentFamily,
    /// The type's files under the row, per population.
    pub metrics: RowMetrics,
}

/// The exact remainder of a bounded [`TypeMix`]: never a claimed type.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// it; only the engine builds one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeOthers {
    /// How many types the bound left out.
    pub omitted_distinct_values: u64,
    /// Their files, summed, per population.
    pub metrics: RowMetrics,
}

/// Everything a row measures beyond its own fields, as the request asked.
///
/// One box per row ([`FileRow::measures`](crate::query::FileRow::measures)), so the rows
/// of a report that asks for none of it, every row of an unfiltered listing among them,
/// are no larger for it. Non-exhaustive, so a later measure, such as an entity tally, is
/// an additive change: code outside the engine reads it; only the engine builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RowMeasures {
    /// The row's measure object per population, when the request enabled content
    /// analysis.
    pub metrics: Option<RowMetrics>,
    /// The row's pooled estimates per population, when the request enabled words
    /// analysis.
    pub estimates: Option<RowEstimates>,
    /// A directory row's files by type, when the request asked for a type mix
    /// ([`Selection::type_mix`](crate::query::Selection::type_mix)).
    pub type_mix: Option<TypeMix>,
}

/// What a request asks rows to measure, or `None` when it asks for nothing, which is
/// the guard that keeps a metadata report from paying for any of this.
#[derive(Clone, Copy, Debug)]
pub(super) struct RowMeasuring {
    /// The content analyzers whose metrics a measure object carries.
    analysis: AnalysisSet,
    /// Whether rows carry measure objects: when the request enabled content analysis.
    metrics: bool,
    /// The type mix's bound, when one was requested.
    type_mix: Option<Bound>,
}

impl RowMeasuring {
    /// The measuring `content` and a requested `type_mix` call for, if any.
    pub(super) fn for_request(content: AnalysisSet, type_mix: Option<Bound>) -> Option<Self> {
        (content.is_enabled() || type_mix.is_some()).then_some(Self {
            analysis: content,
            metrics: content.is_enabled(),
            type_mix,
        })
    }

    /// Whether a reached row needs a file's type, for its mix or words analysis.
    fn needs_type(self, mixes_types: bool) -> bool {
        mixes_types || self.analysis.includes_words()
    }
}

/// One file's contribution, computed once and added into each of its displayed
/// ancestors.
struct FileValues {
    bytes: u64,
    allocated: u64,
    sums: [Option<u64>; SLOTS],
    pooled: [Option<LogicalWordStats>; SLOTS],
    outcomes: [Option<CoverageReason>; ContentUnit::ALL.len()],
}

impl FileValues {
    fn of(
        analysis: AnalysisSet,
        bytes: u64,
        allocated: u64,
        record: Option<&FileAnalysis>,
        file_type: &str,
    ) -> Self {
        let mut values = Self {
            bytes,
            allocated,
            sums: [None; SLOTS],
            pooled: [None; SLOTS],
            outcomes: [None; ContentUnit::ALL.len()],
        };
        let Some(record) = record else { return values };
        for unit in analysis.units() {
            values.outcomes[unit_slot(unit)] = match unit {
                ContentUnit::Lines => Some(record.lines.coverage()),
                ContentUnit::Code => record.code.map(|outcome| outcome.coverage()),
                ContentUnit::Words => record.words.map(|outcome| outcome.coverage()),
            };
        }
        for (slot, metric) in METRICS.iter().enumerate() {
            if !analysis.contains(metric.owner) {
                continue;
            }
            // The one per-file definition every metric sort reads, so a row's measure is
            // its `sort_value` under that sort.
            match measured_file_metric(record, file_type, metric.name) {
                Some(MetricMeasure::Additive(value)) => values.sums[slot] = Some(value),
                Some(MetricMeasure::Normalized(stats)) => values.pooled[slot] = Some(stats),
                None => {}
            }
        }
        values
    }
}

/// A population pair under accumulation.
#[derive(Clone, Copy)]
struct Populations {
    all: Measure,
    unignored: Measure,
}

impl Populations {
    const fn empty(analysis: AnalysisSet) -> Self {
        Self { all: Measure::empty(analysis), unignored: Measure::empty(analysis) }
    }

    fn add(&mut self, file: &FileValues, unignored: bool) {
        self.all.add(file);
        if unignored {
            self.unignored.add(file);
        }
    }

    fn merge(&mut self, other: &Self) {
        self.all.merge(&other.all);
        self.unignored.merge(&other.unignored);
    }

    const fn finish(self, known: bool) -> RowMetrics {
        RowMetrics { all: self.all, unignored: if known { Some(self.unignored) } else { None } }
    }
}

/// One displayed row's tally under accumulation.
struct RowTally {
    measures: Populations,
    estimates: Option<Box<(Estimate, Estimate)>>,
    /// Whether a counted file's ignored classification is unknown.
    unknown: bool,
    /// Only directory slots carry a mix; a file's classification already names its type.
    types: Option<BTreeMap<FileTypeId, (ContentFamily, Populations)>>,
}

/// Measures for a set of displayed rows, keyed by each row's path's bytes, accumulated
/// from the files the selection counts.
pub(super) struct RowTallies {
    measuring: RowMeasuring,
    slots: HashMap<Vec<u8>, RowTally>,
}

impl RowTallies {
    /// Empty tallies for the displayed rows that can carry a requested measure.
    pub(super) fn new<'p>(
        measuring: RowMeasuring,
        rows: impl Iterator<Item = (&'p Path, EntryKind)>,
    ) -> Self {
        let analysis = measuring.analysis;
        let slots = rows
            // A type mix alone has no value on a non-directory row, so it must not
            // allocate a tally there or send files through discarded accumulation.
            .filter(|(_, kind)| measuring.metrics || *kind == EntryKind::Dir)
            .map(|(path, kind)| {
                let tally = RowTally {
                    measures: Populations::empty(analysis),
                    estimates: analysis
                        .includes_words()
                        .then(|| Box::new((Estimate::empty(analysis), Estimate::empty(analysis)))),
                    unknown: false,
                    types: (kind == EntryKind::Dir && measuring.type_mix.is_some())
                        .then(BTreeMap::new),
                };
                (path.as_os_str().as_encoded_bytes().to_vec(), tally)
            })
            .collect();
        Self { measuring, slots }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Add one counted regular file into every displayed row among its ancestors, itself
    /// included. `ignored` is the file's classification, `None` when unknown.
    pub(super) fn add_file(
        &mut self,
        path: &Path,
        bytes: u64,
        allocated: u64,
        ignored: Option<bool>,
        record: Option<&FileAnalysis>,
        classify: impl FnOnce() -> crate::classify::Classification,
    ) {
        let measuring = self.measuring;
        let mut classify = Some(classify);
        // Computed at the first displayed ancestor, so a file no row counts costs only the
        // lookups that find none.
        let mut found: Option<FileValues> = None;
        let mut classification = None;
        let unignored = ignored == Some(false);
        for ancestor in path.ancestors() {
            let Some(tally) = self.slots.get_mut(bytes_of(ancestor)) else { continue };
            // Words need the name-based type before values are computed. A later
            // directory can request a mix without recomputing those values.
            if measuring.needs_type(tally.types.is_some()) {
                classification.get_or_insert_with(|| {
                    classify.take().expect("a counted file is classified at most once")()
                });
            }
            let values = found.get_or_insert_with(|| {
                let file_type =
                    classification.as_ref().map_or("", |found| found.file_type.as_str());
                FileValues::of(measuring.analysis, bytes, allocated, record, file_type)
            });
            tally.measures.add(values, unignored);
            if let Some(estimates) = &mut tally.estimates {
                estimates.0.add(values);
                if unignored {
                    estimates.1.add(values);
                }
            }
            tally.unknown |= ignored.is_none();
            if let Some(types) = &mut tally.types {
                // Document-word projection and metric sorting remain name-based. Only
                // the mix follows the file row's retained detection and fallback.
                let named = classification.as_ref().expect("a type mix classifies its files");
                let (file_type, family) = record.map_or_else(
                    || (&named.file_type, named.family),
                    |record| (&record.detection.file_type, record.detection.family),
                );
                types
                    .entry(file_type.clone())
                    .or_insert_with(|| (family, Populations::empty(measuring.analysis)))
                    .1
                    .add(values, unignored);
            }
        }
    }

    /// Finish the row at `path`: its measure objects, estimates, and type mix, as the
    /// request asked. `known` is whether the row's ignored share is known, which a tree
    /// row states itself; a file whose classification is unknown makes it unknown too.
    /// A file row carries no type mix: its classification is its type. `None` when the
    /// row has nothing the request asked for: a file row under a type mix alone.
    pub(super) fn finish(&mut self, path: &Path, known: bool) -> Option<Box<RowMeasures>> {
        let tally = self.slots.remove(bytes_of(path))?;
        let known = known && !tally.unknown;
        let measures = tally.measures.finish(known);
        let type_mix = match (self.measuring.type_mix, tally.types) {
            (Some(bound), Some(types)) => Some(type_mix(types, bound, &measures, known)),
            _ => None,
        };
        let row = RowMeasures {
            metrics: self.measuring.metrics.then_some(measures),
            estimates: tally.estimates.map(|estimates| {
                let (all, unignored) = *estimates;
                RowEstimates { all, unignored: known.then_some(unignored) }
            }),
            type_mix,
        };
        let any = row.metrics.is_some() || row.type_mix.is_some();
        any.then(|| Box::new(row))
    }
}

fn bytes_of(path: &Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

/// A share as a fraction, zero where the population is empty.
#[derive(Clone, Copy)]
struct Share {
    part: u64,
    whole: u64,
}

impl Share {
    fn cmp(self, other: Self) -> Ordering {
        // a/b against c/d as a*d against c*b, exactly; an empty whole is a zero share.
        let (a, b) = if self.whole == 0 { (0, 1) } else { (self.part, self.whole) };
        let (c, d) = if other.whole == 0 { (0, 1) } else { (other.part, other.whole) };
        (u128::from(a) * u128::from(d)).cmp(&(u128::from(c) * u128::from(b)))
    }

    fn max(shares: impl Iterator<Item = Self>) -> Self {
        shares.fold(Self { part: 0, whole: 1 }, |best, share| {
            if share.cmp(best) == Ordering::Greater { share } else { best }
        })
    }
}

/// The ranking key of one type: its greatest file or byte share in any population, its
/// greatest byte share, and its greatest file share, as File Rollup Format ranks bounded
/// fallback children. Allocated bytes never rank.
fn rank_key(part: &Populations, row: &RowMetrics, known: bool) -> (Share, Share, Share) {
    let mut bytes = vec![Share { part: part.all.bytes, whole: row.all.bytes }];
    let mut files = vec![Share { part: part.all.files, whole: row.all.files }];
    if let (true, Some(unignored)) = (known, row.unignored) {
        bytes.push(Share { part: part.unignored.bytes, whole: unignored.bytes });
        files.push(Share { part: part.unignored.files, whole: unignored.files });
    }
    let byte_share = Share::max(bytes.into_iter());
    let file_share = Share::max(files.into_iter());
    (Share::max([byte_share, file_share].into_iter()), byte_share, file_share)
}

fn type_mix(
    types: BTreeMap<FileTypeId, (ContentFamily, Populations)>,
    bound: Bound,
    row: &RowMetrics,
    known: bool,
) -> TypeMix {
    let mut ranked: Vec<(FileTypeId, ContentFamily, Populations)> =
        types.into_iter().map(|(file_type, (family, part))| (file_type, family, part)).collect();
    ranked.sort_by(|left, right| {
        let (left_key, right_key) = (rank_key(&left.2, row, known), rank_key(&right.2, row, known));
        right_key
            .0
            .cmp(left_key.0)
            .then_with(|| right_key.1.cmp(left_key.1))
            .then_with(|| right_key.2.cmp(left_key.2))
            .then_with(|| left.0.cmp(&right.0))
    });
    let kept = bound.limit().unwrap_or(usize::MAX).min(ranked.len());
    let omitted = ranked.split_off(kept);
    let others = (!omitted.is_empty()).then(|| {
        let mut sum = Populations::empty(row.all.analysis);
        for (_, _, part) in &omitted {
            sum.merge(part);
        }
        TypeOthers {
            omitted_distinct_values: u64::try_from(omitted.len()).unwrap_or(u64::MAX),
            metrics: sum.finish(known),
        }
    });
    TypeMix {
        types: ranked
            .into_iter()
            .map(|(file_type, family, part)| TypeShare {
                file_type,
                family,
                metrics: part.finish(known),
            })
            .collect(),
        others,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;

    use super::{Ordering, RowMeasuring, RowTallies, Share};
    use crate::content::{AnalysisSet, ContentUnit};
    use crate::engine_contract::EntryKind;
    use crate::query::Bound;

    #[test]
    fn type_mixes_allocate_only_directory_tallies_and_keep_the_exact_remainder() {
        let root = Path::new("");
        let path = Path::new("main.rs");
        for analysis in [AnalysisSet::NONE, AnalysisSet::LINES_ONLY] {
            let measuring = RowMeasuring::for_request(analysis, Some(Bound::Limit(0)))
                .expect("type mix requested");
            let mut file_only = RowTallies::new(measuring, [(path, EntryKind::File)].into_iter());
            assert_eq!(file_only.is_empty(), !analysis.is_enabled());
            assert!(file_only.slots.values().all(|slot| slot.types.is_none()));
            file_only.add_file(path, 12, 4096, Some(false), None, || {
                panic!("file metrics without words need no type classification")
            });
            let file = file_only.finish(path, true);
            assert_eq!(file.is_some(), analysis.is_enabled());
            if let Some(file) = file {
                let metrics = file.metrics.expect("content metrics");
                assert_eq!((metrics.all.files, metrics.all.bytes), (1, 12));
                assert_eq!(metrics.unignored, Some(metrics.all));
                assert!(file.type_mix.is_none());
            }

            let mut mixed = RowTallies::new(
                measuring,
                [(root, EntryKind::Dir), (path, EntryKind::File)].into_iter(),
            );
            assert_eq!(mixed.slots.len(), if analysis.is_enabled() { 2 } else { 1 });
            let classified = Cell::new(0);
            mixed.add_file(path, 12, 4096, Some(false), None, || {
                classified.set(classified.get() + 1);
                crate::classify::classify_path(path)
            });
            assert_eq!(classified.get(), 1, "one classification serves every displayed ancestor");
            let directory = mixed.finish(root, true).expect("directory mix");
            let mix = directory.type_mix.expect("type mix");
            assert!(mix.types.is_empty(), "zero types requested");
            let remainder = mix.others.expect("the exact remainder");
            assert_eq!(remainder.omitted_distinct_values, 1);
            assert_eq!((remainder.metrics.all.files, remainder.metrics.all.bytes), (1, 12));
            assert_eq!(remainder.metrics.unignored, Some(remainder.metrics.all));
        }
    }

    #[test]
    fn missing_records_count_toward_every_enabled_units_coverage_and_the_type_remainder() {
        let root = Path::new("");
        let mut tallies = RowTallies::new(
            RowMeasuring::for_request(AnalysisSet::ALL, Some(Bound::Limit(0))).expect("measuring"),
            [(root, EntryKind::Dir)].into_iter(),
        );
        let path = Path::new("unread.rs");
        tallies
            .add_file(path, 12, 4096, Some(false), None, || crate::classify::classify_path(path));
        let row = tallies.finish(root, true).expect("row");
        let metrics = row.metrics.expect("metrics");
        for unit in ContentUnit::ALL {
            let coverage = metrics.all.coverage(*unit).expect("requested unit");
            assert_eq!((coverage.measured_files, coverage.missing_records), (0, 1));
            assert_eq!(coverage.outcomes().count(), 0);
        }
        assert_eq!(metrics.all.files, 1);
        assert_eq!(metrics.all.metric("physical_lines"), None);
        assert_eq!(metrics.unignored, Some(metrics.all));
        assert_eq!(row.estimates.expect("estimates").all.metric("logical_words"), None);
        let others = row.type_mix.expect("mix").others.expect("omitted type");
        assert_eq!(others.metrics, metrics);
    }

    #[test]
    fn shares_compare_exactly_and_an_empty_whole_is_zero() {
        let share = |part, whole| Share { part, whole };
        assert_eq!(share(1, 3).cmp(share(2, 6)), Ordering::Equal);
        assert_eq!(share(1, 3).cmp(share(1, 4)), Ordering::Greater);
        assert_eq!(share(0, 0).cmp(share(0, 5)), Ordering::Equal);
        assert_eq!(share(u64::MAX, u64::MAX).cmp(share(1, 2)), Ordering::Greater);
    }
}
