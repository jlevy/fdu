//! Parallel streaming file reads and conditional analysis commits.

use std::fs::File;
use std::io::{self, Read};
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use crate::classify::{ContentFamily, TypeRegistry, classify_with};
use crate::{Fingerprint, Index};

use super::{
    AnalysisApplyOutcome, AnalysisCandidate, AnalysisObservation, AnalysisRequest, AnalyzerOutcome,
    BasicAccumulator, BasicMetrics, CodeAccumulator, CodeMetrics, ContentProvenance, ContentUnits,
    CoverageReason, FileAnalysis, TextAdmission, WordMetrics,
    content_markdown_metrics::analyze_markdown,
};

const READ_CHUNK_BYTES: usize = 64 * 1024;
const CLASSIFICATION_PREFIX_BYTES: usize = 16 * 1024;
const MAX_ERROR_BYTES: usize = 512;
/// Candidates walked at once, and the most queued for the workers
/// ([`analyze_index_in_batches`]): enough to keep every worker reading while the next
/// batch is walked, and a few megabytes of paths and classifications at most, whatever
/// the tree holds.
const ANALYSIS_BATCH_CANDIDATES: usize = 4096;
/// The largest Markdown file the words unit renders exactly, in bytes.
///
/// Rendering needs the whole source and a document-wide parse beside it, so a worker's
/// memory grows with the file. Up to this size that is a few hundred megabytes at most
/// per worker; above it the file is counted as plain text and its record says so
/// ([`CoverageReason::TextOnly`]). No Markdown document anyone writes is near it: the
/// largest in common corpora are a few megabytes, so every real file is rendered
/// exactly, and the bound exists for the generated or concatenated file that would
/// otherwise exhaust memory (fdu-b2qz).
///
/// Fixed: no request option lifts it, which makes it the one recorded exception to the
/// rule that every bound is liftable (the design principles' "Truncate Freely; Never
/// Truncate Silently" says why). Lifting it needs an analyzer option in the content
/// identity, so that a lifted bound re-analyzes what it counted as text; [`AnalysisLimits`]
/// is the seam such an option would fill.
pub(crate) const MARKDOWN_EXACT_BYTES: u64 = 64 * 1024 * 1024;

/// Resource limits an analysis pass runs under.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnalysisLimits {
    /// [`MARKDOWN_EXACT_BYTES`], or a smaller bound in a test.
    pub(crate) markdown_exact_bytes: u64,
}

impl Default for AnalysisLimits {
    fn default() -> Self {
        Self { markdown_exact_bytes: MARKDOWN_EXACT_BYTES }
    }
}

/// The most bytes [`analyze_open_file`] held of each file beyond its read chunk, by
/// absolute path: the classification prefix, a deferred code buffer, and a Markdown
/// source. A test seam for the retention bounds.
#[cfg(test)]
static PEAK_RETAINED: std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The workers the last analysis pass of each root ran on, by the root's path: a test
/// seam for how many a pooled root of several was given ([`crate::roots_pool`]).
#[cfg(test)]
pub(crate) static ANALYSIS_WORKERS: std::sync::Mutex<
    std::collections::BTreeMap<std::path::PathBuf, usize>,
> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The worker threads that read at least one candidate in each root's last analysis pass,
/// by the root's path: a test seam for how many a promoted pass actually started.
#[cfg(test)]
pub(crate) static ANALYSIS_READERS: std::sync::Mutex<
    std::collections::BTreeMap<std::path::PathBuf, usize>,
> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Operational counters from one content-analysis pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct AnalysisReport {
    /// Regular files considered by the requested profile.
    pub candidates: u64,
    /// Bytes actually returned by fresh file reads, including partial binary probes.
    pub bytes_read: u64,
    /// Wall time spent processing fresh candidates.
    pub elapsed_ns: u64,
    /// Results accepted by the index's conditional mutation boundary.
    pub applied: u64,
    /// Results discarded because indexed metadata changed while workers ran.
    pub stale: u64,
    /// Coverage of the shared lines unit.
    pub lines: AnalyzerCoverage,
    /// Coverage of the code unit when requested.
    pub code: Option<AnalyzerCoverage>,
    /// Coverage of the words unit when requested.
    pub words: Option<AnalyzerCoverage>,
}

/// Operational and semantic outcomes for one requested analyzer unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct AnalyzerCoverage {
    /// Files for which the unit produced metrics.
    pub analyzed: u64,
    /// Known or observed binary files.
    pub binary: u64,
    /// Files whose byte stream was not valid UTF-8.
    pub invalid_utf8: u64,
    /// Files with a recognized but unsupported text encoding.
    pub unsupported_encoding: u64,
    /// Files that changed during their read.
    pub changed_during_read: u64,
    /// File-open, metadata, or read failures.
    pub io_errors: u64,
    /// Files for which this analyzer was unavailable.
    pub unsupported: u64,
}

impl AnalysisReport {
    /// Whether content analysis completed without an operational failure.
    ///
    /// Binary data, invalid UTF-8, and unsupported analyzers are coverage outcomes. They
    /// remain visible in roll-ups but do not mean the filesystem operation failed.
    pub fn is_complete(&self) -> bool {
        self.stale == 0
            && self.lines.is_complete()
            && self.code.is_none_or(AnalyzerCoverage::is_complete)
            && self.words.is_none_or(AnalyzerCoverage::is_complete)
    }

    /// Explain operational failures without presenting expected coverage as an error.
    pub fn failure_message(&self) -> Option<String> {
        (!self.is_complete()).then(|| {
            format!(
                "content analysis had operational failures (I/O errors: {}; changed during read: {}; stale results: {}). File and byte totals remain complete; content metrics omit affected files",
                self.io_errors(), self.changed_during_read(), self.stale
            )
        })
    }

    fn io_errors(&self) -> u64 {
        self.lines.io_errors
    }

    fn changed_during_read(&self) -> u64 {
        self.lines.changed_during_read
    }
}

impl AnalyzerCoverage {
    const fn is_complete(self) -> bool {
        self.changed_during_read == 0 && self.io_errors == 0
    }

    fn count(&mut self, reason: CoverageReason) {
        let counter = match reason {
            // Counted as plain text is still a value the unit produced.
            CoverageReason::Analyzed | CoverageReason::TextOnly => &mut self.analyzed,
            CoverageReason::Binary => &mut self.binary,
            CoverageReason::InvalidUtf8 => &mut self.invalid_utf8,
            CoverageReason::UnsupportedEncoding => &mut self.unsupported_encoding,
            CoverageReason::IoError => &mut self.io_errors,
            CoverageReason::ChangedDuringRead => &mut self.changed_during_read,
            CoverageReason::Unsupported => &mut self.unsupported,
        };
        *counter = counter.saturating_add(1);
    }
}

/// Analyze all regular files selected by `request` with a fixed-size worker pool.
///
/// Workers own immutable candidates and never retain an index borrow during I/O. The
/// caller thread applies observations afterward, so metadata changes remain serialized
/// through the index's own apply step, which is crate-private until the request model
/// decides the public analysis surface.
pub fn analyze_index(index: &mut Index, request: AnalysisRequest) -> AnalysisReport {
    analyze_index_observed(index, request, None).0
}

/// [`analyze_index`], reporting the pass through `progress` when one is attached, and
/// returning beside its report the analyzer units it committed records for afresh: the
/// unit sets this pass changed, and so the ones a save writes.
///
/// The candidate total is known before the first file is read, so this is the one
/// phase with an exact denominator. Each result is counted as it reaches the caller's
/// thread, whether the index applies it or discards it as stale: the file was read
/// either way, and progress counts work done. At return, `analysis` is
/// `(candidates, candidates)`.
pub(crate) fn analyze_index_observed(
    index: &mut Index,
    request: AnalysisRequest,
    progress: Option<&crate::Progress>,
) -> (AnalysisReport, ContentUnits) {
    analyze_pass(index, request, progress, ANALYSIS_BATCH_CANDIDATES, AnalysisLimits::default())
}

/// [`analyze_index`], walking `batch` candidates at a time under `limits`.
#[cfg(test)]
pub(crate) fn analyze_index_in_batches(
    index: &mut Index,
    request: AnalysisRequest,
    progress: Option<&crate::Progress>,
    batch: usize,
    limits: AnalysisLimits,
) -> AnalysisReport {
    analyze_pass(index, request, progress, batch, limits).0
}

/// [`analyze_index_observed`], walking `batch` candidates at a time.
///
/// The candidates are walked in batches rather than materialized whole: each holds two
/// paths and a classification, so a million-file tree cost hundreds of megabytes before
/// the first read (fdu-xjfk). The count is taken first, without building any, so the
/// denominator is exact before the first read. Every result is still applied
/// conditionally on the revision and fingerprint its candidate carried, and nothing else
/// changes ([`analyze_candidates`]).
fn analyze_pass(
    index: &mut Index,
    request: AnalysisRequest,
    progress: Option<&crate::Progress>,
    batch: usize,
    limits: AnalysisLimits,
) -> (AnalysisReport, ContentUnits) {
    if !request.profile.is_enabled() {
        return (AnalysisReport::default(), ContentUnits::NONE);
    }
    let pass_started_at_ns =
        crate::query::system_time_to_nanos(std::time::SystemTime::now()).unwrap_or(0);
    let previous_state = index.content().and_then(super::ContentIndex::state);
    index.prepare_content_analysis(request);
    let (candidates, bytes) = index.pending_analysis_load(request);
    // A pooled root of several with more to read than one worker should is promoted, and
    // reads it with the caller's analysis workers ([`crate::roots_pool`]); one that is not
    // yet may be as the pass goes ([`analyze_candidates`]).
    if candidates != 0 {
        crate::roots_pool::promote_to_analyze(candidates, bytes);
    }
    let mut report = AnalysisReport {
        candidates,
        code: request.profile.includes_code().then(AnalyzerCoverage::default),
        words: request.profile.includes_words().then(AnalyzerCoverage::default),
        ..AnalysisReport::default()
    };
    if let Some(progress) = progress {
        progress.enter(crate::ProgressPhase::Analyzing);
        progress.begin_analysis(report.candidates);
    }
    let mut fresh = ContentUnits::NONE;
    if report.candidates == 0 {
        finish_content_tier(index, &report, previous_state, pass_started_at_ns);
        return (report, fresh);
    }

    let started = std::time::Instant::now();
    // Cloned out before the scope: the workers need the index's rules while the caller's
    // thread holds the index mutably, and an `Arc` is what lets both be true.
    let types = index.types_shared();
    let workers = worker_count(
        crate::roots_pool::analysis_workers(request.workers),
        usize::try_from(report.candidates).unwrap_or(usize::MAX),
    );
    #[cfg(test)]
    ANALYSIS_WORKERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(index.root_path().to_path_buf(), workers);
    let pass = Pass { request, limits, workers, batch: batch.max(1), load: (candidates, bytes) };
    analyze_candidates(index, &types, pass, (&mut report, &mut fresh), progress);
    report.elapsed_ns = elapsed_ns(started);
    finish_content_tier(index, &report, previous_state, pass_started_at_ns);
    (report, fresh)
}

/// What one analysis pass reads under, and how it schedules the reads.
#[derive(Clone, Copy)]
struct Pass {
    request: AnalysisRequest,
    limits: AnalysisLimits,
    workers: usize,
    /// Candidates walked at once, and the most queued for the workers, up to
    /// [`ANALYSIS_BATCH_CANDIDATES`].
    batch: usize,
    /// The candidates the pass has to read, and the bytes they hold.
    load: (u64, u64),
}

/// Reusable read and classification scratch owned by one analysis worker thread.
///
/// Reusing these 80 KiB buffers across files eliminates per-file heap allocation and
/// zero-initialization (previously >90% of allocated bytes during cold content passes).
struct WorkerScratch {
    chunk: Vec<u8>,
    prefix: Vec<u8>,
}

impl WorkerScratch {
    fn new() -> Self {
        Self {
            chunk: vec![0_u8; READ_CHUNK_BYTES],
            prefix: Vec::with_capacity(CLASSIFICATION_PREFIX_BYTES),
        }
    }
}

/// Read every candidate on the pass's workers, in one scope for the whole pass, and
/// apply each result as it arrives.
///
/// The caller's thread does everything that touches the index. It walks the next batch
/// once the last is queued, queues candidates as the workers take them, and applies
/// results in between, so at most two batches of candidates are alive at once: the one
/// queued and the one walked. The workers pull from the queue and never see the index.
///
/// One scope rather than one per batch (R164-6): a scope per batch joined every worker at
/// each batch's end, so the workers that finished first waited for the slowest file of the
/// batch, a multi-gigabyte file near a batch's end serialized the pool, and the next batch
/// was walked only then.
///
/// The caller's thread waits for a result only while the queue is full, when a worker
/// always has a candidate to read, so the pass cannot stall on itself. A worker that
/// panics stops taking candidates; the others finish the queue, and the scope then
/// re-raises the panic, as it did when each batch had its own scope. Every worker says when
/// it stops, unwinding included, so the caller's thread knows when none is left without
/// waiting for the channel to close.
///
/// A pooled root of several that begins on one worker is promoted as it goes, once what
/// is left to read is more than one worker should ([`crate::roots_pool`]): the caller's
/// thread asks before it walks each batch and whenever it waits on the workers, and starts
/// the caller's analysis workers beside the one already reading from the same queue.
fn analyze_candidates(
    index: &mut Index,
    types: &Arc<TypeRegistry>,
    pass: Pass,
    (report, fresh): (&mut AnalysisReport, &mut ContentUnits),
    progress: Option<&crate::Progress>,
) {
    let candidates = usize::try_from(pass.load.0).unwrap_or(usize::MAX);
    // The channel allocates and touches its bound up front, so a caller's larger batch is
    // not its size, and nor is a batch larger than the pass: several pooled roots each
    // hold one at once.
    let bound = pass.batch.min(ANALYSIS_BATCH_CANDIDATES).min(candidates.max(1));
    let (work, queue) = mpsc::sync_channel::<AnalysisCandidate>(bound);
    let queue = std::sync::Mutex::new(queue);
    // As many workers as the pass may come to have, if its root is promoted.
    let most = crate::roots_pool::promotable_analysis_workers()
        .map_or(pass.workers, |caller| worker_count(caller, candidates).max(pass.workers));
    let (sender, results) = mpsc::sync_channel(most.saturating_mul(2).max(1));
    #[cfg(test)]
    let root = index.root_path().to_path_buf();
    #[cfg(test)]
    ANALYSIS_READERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(root.clone(), 0);

    std::thread::scope(|scope| {
        // Owned here, so that if this thread panics the results close as it unwinds, and a
        // worker waiting to send one stops rather than keeping the scope from joining it.
        let results = results;
        let spawn = |sender: mpsc::SyncSender<WorkerMessage>| {
            let queue = &queue;
            #[cfg(test)]
            let root = &root;
            scope.spawn(move || {
                let worker = Stopping(sender);
                let _counter_guard = crate::counters::thread_flush_guard();
                let mut scratch = WorkerScratch::new();
                #[cfg(test)]
                let mut read = false;
                loop {
                    // The lock is released at the end of this statement, before the read.
                    let next =
                        queue.lock().unwrap_or_else(std::sync::PoisonError::into_inner).recv();
                    let Ok(candidate) = next else { break };
                    #[cfg(test)]
                    if !std::mem::replace(&mut read, true) {
                        *ANALYSIS_READERS
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .entry(root.clone())
                            .or_default() += 1;
                    }
                    let size = candidate.attrs.size;
                    let analyzed = analyze_candidate(
                        types,
                        candidate,
                        pass.request,
                        pass.limits,
                        &mut scratch,
                    );
                    if worker.0.send(WorkerMessage::Analyzed(analyzed, size)).is_err() {
                        break;
                    }
                }
            });
        };
        for _ in 0..pass.workers {
            spawn(sender.clone());
        }
        // The spare sender is kept only while the root may still be promoted, to give the
        // workers it starts.
        let mut workers = Workers { running: pass.workers, spare: None };
        if most > pass.workers {
            workers.spare = Some(sender);
        } else {
            drop(sender);
        }
        // Promote the root if what is left to read calls for it, and start the caller's
        // workers beside those already reading.
        let promote = |workers: &mut Workers, (left, bytes): (u64, u64)| {
            if workers.spare.is_none() {
                return;
            }
            crate::roots_pool::promote_to_analyze(left, bytes);
            if crate::roots_pool::may_promote() {
                return;
            }
            let spare = workers.spare.take().expect("checked above");
            let target =
                worker_count(crate::roots_pool::analysis_workers(pass.request.workers), candidates)
                    .max(pass.workers);
            for _ in pass.workers..target {
                spawn(spare.clone());
                workers.running += 1;
            }
            #[cfg(test)]
            ANALYSIS_WORKERS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(root.clone(), target);
        };
        // The next result, deciding on a promotion while none comes; `None` once no worker
        // is left to send one.
        let next = |workers: &mut Workers, left: (u64, u64)| loop {
            promote(workers, left);
            match workers.next(&results) {
                Next::Result(result) => break Some(result),
                Next::Waiting => {}
                Next::Done => break None,
            }
        };
        // What is left to read, which a promotion is decided on: what no result has come
        // back for yet.
        let mut left = pass.load;
        let mut apply = |index: &mut Index, left: &mut (u64, u64), (result, size)| {
            *left = (left.0.saturating_sub(1), left.1.saturating_sub(size));
            apply_result(index, (report, fresh), progress, result);
        };

        let mut walk = crate::index::AnalysisWalk::start();
        let mut walked = std::collections::VecDeque::new();
        loop {
            if walked.is_empty() {
                promote(&mut workers, left);
                walked.extend(index.next_analysis_candidates(pass.request, &mut walk, pass.batch));
                if walked.is_empty() {
                    break;
                }
            }
            while let Some(candidate) = walked.pop_front() {
                match work.try_send(candidate) {
                    Ok(()) => {}
                    Err(mpsc::TrySendError::Full(candidate)) => {
                        walked.push_front(candidate);
                        break;
                    }
                    Err(mpsc::TrySendError::Disconnected(_)) => {
                        unreachable!("the queue's receiver outlives the scope")
                    }
                }
            }
            if !walked.is_empty() {
                // The queue is full, so a worker has a candidate: wait for a result. None
                // arrives only once every worker has stopped, which a panic alone does.
                let Some(result) = next(&mut workers, left) else { break };
                apply(index, &mut left, result);
            }
        }
        // Closing the queue lets the workers finish what it holds and stop. What it holds
        // may still call for more of them.
        drop(work);
        while let Some(result) = next(&mut workers, left) {
            apply(index, &mut left, result);
        }
    });
}

/// What a worker returns for one candidate: its observation, the bytes read, and the units
/// the read produced.
type AnalysisResult = (AnalysisObservation, u64, ContentUnits);

/// What an analysis worker tells the caller's thread.
///
/// Unboxed, as the result was before workers said when they stop: a box would be one more
/// allocation for every file read, and the stop is sent once per worker.
#[allow(clippy::large_enum_variant)]
enum WorkerMessage {
    /// One candidate's result, and the size its file had when it was walked.
    Analyzed(AnalysisResult, u64),
    /// The worker has stopped: the queue closed, or it panicked.
    Stopped,
}

/// A worker's sender, which says the worker has stopped when it drops, unwinding included.
struct Stopping(mpsc::SyncSender<WorkerMessage>);

impl Drop for Stopping {
    fn drop(&mut self) {
        // The caller's thread receives until every worker has stopped, so this is read.
        self.0.send(WorkerMessage::Stopped).ok();
    }
}

/// The workers of one pass, as the caller's thread counts them.
struct Workers {
    /// Started and not yet stopped.
    running: usize,
    /// A sender for workers a promotion may yet start. The results cannot close while it
    /// is held, which is why the workers say when they stop.
    spare: Option<mpsc::SyncSender<WorkerMessage>>,
}

/// What waiting on the workers came to.
#[allow(clippy::large_enum_variant)] // One result at a time, moved on at once.
enum Next {
    /// A result to apply, and its file's size.
    Result((AnalysisResult, u64)),
    /// None yet, after a short wait, while a promotion may still be called for.
    Waiting,
    /// No worker is left to send one.
    Done,
}

impl Workers {
    /// The next result. While a promotion may still be called for, the wait is short, so
    /// the pass can decide during a long read.
    fn next(&mut self, results: &mpsc::Receiver<WorkerMessage>) -> Next {
        loop {
            if self.running == 0 {
                return Next::Done;
            }
            let message = if self.spare.is_some() {
                match results.recv_timeout(std::time::Duration::from_millis(20)) {
                    Ok(message) => message,
                    Err(mpsc::RecvTimeoutError::Timeout) => return Next::Waiting,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Next::Done,
                }
            } else {
                match results.recv() {
                    Ok(message) => message,
                    Err(mpsc::RecvError) => return Next::Done,
                }
            };
            match message {
                WorkerMessage::Analyzed(result, size) => return Next::Result((result, size)),
                WorkerMessage::Stopped => self.running -= 1,
            }
        }
    }
}

/// Count one worker result and apply it conditionally, on the caller's thread.
fn apply_result(
    index: &mut Index,
    (report, fresh): (&mut AnalysisReport, &mut ContentUnits),
    progress: Option<&crate::Progress>,
    (observation, bytes_read, units): AnalysisResult,
) {
    report.bytes_read = report.bytes_read.saturating_add(bytes_read);
    count_coverage(report, &observation.analysis);
    match index.apply_analysis(observation) {
        AnalysisApplyOutcome::Applied => {
            report.applied = report.applied.saturating_add(1);
            *fresh = fresh.union(units);
        }
        AnalysisApplyOutcome::Stale => report.stale = report.stale.saturating_add(1),
    }
    // Per result, on this thread, beside the index apply each result already costs: the
    // workers never touch the handle.
    if let Some(progress) = progress {
        progress.add_analyzed(1);
    }
}

fn finish_content_tier(
    index: &mut Index,
    report: &AnalysisReport,
    previous: Option<super::ContentTierState>,
    pass_started_at_ns: i64,
) {
    let entry = index.state();
    let source = match entry.source {
        crate::Source::Cached => crate::Source::Cached,
        _ if previous.is_some_and(|state| state.source == crate::Source::Cached) => {
            crate::Source::Revalidated
        }
        _ => crate::Source::Scanned,
    };
    let freshness = if report.is_complete() {
        match source {
            crate::Source::Cached => crate::Freshness::Stale,
            _ => entry.freshness,
        }
    } else {
        crate::Freshness::Partial
    };
    let observed_at_ns = if source == crate::Source::Cached {
        previous.and_then(|state| state.observed_at_ns)
    } else {
        Some(pass_started_at_ns)
    };
    index.set_content_tier_state(source, freshness, observed_at_ns);
    // Every staged partial record was joined to a read or belongs to a file that left the
    // pass, and none may outlive the request it was staged for.
    index.clear_staged_content();
}

fn elapsed_ns(started: std::time::Instant) -> u64 {
    u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn worker_count(requested: usize, candidates: usize) -> usize {
    let available = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let requested = if requested == 0 { available } else { requested };
    requested.clamp(1, candidates.max(1))
}

/// Read one candidate for `request`, and return its observation, the bytes read, and the
/// units whose outcomes the read produced rather than joined from the unit sets.
///
/// A candidate with [`AnalysisCandidate::cached`] outcomes is read for the units that
/// missed alone, with the lines pass every unit runs on. The read's lines outcome, bytes,
/// and detection must then equal the cached ones; the record is the read's outcomes joined
/// with the cached ones. Lawful because no unit's outcome depends on which others ran
/// beside it. When they differ, the file changed under one fingerprint, and it is read
/// again for every unit the request names.
///
/// That comparison is a consistency check on this read, not a guarantee across sets. The
/// trust boundary is the fingerprint, as for every cached record: a set of a unit this
/// request does not name keeps its record under the live fingerprint, and a later request
/// composes it whole, so a content change that keeps a file's size and modification time
/// can still leave sets that describe two contents. Equal outcomes also do not prove equal
/// bytes; they only catch the changes the lines pass and the content probe can see.
fn analyze_candidate(
    types: &TypeRegistry,
    mut candidate: AnalysisCandidate,
    request: AnalysisRequest,
    limits: AnalysisLimits,
    scratch: &mut WorkerScratch,
) -> (AnalysisObservation, u64, ContentUnits) {
    let requested = ContentUnits::of(request.profile);
    let cached = candidate.cached.take().filter(|cached| {
        cached.fingerprint == candidate.attrs.fingerprint()
            && cached.units().without(requested).is_empty()
    });
    let (mut analysis, mut bytes_read, mut fresh) = (None, 0, requested);
    if let Some(cached) = cached {
        let missing = requested.without(cached.units());
        let run = AnalysisRequest { profile: missing.run(), ..request };
        let (partial, read) = read_candidate(types, &candidate, run, limits, scratch);
        bytes_read = read;
        match join_cached(partial, &cached, request.profile) {
            Joined::Record(joined) => {
                analysis = Some(joined);
                fresh = missing;
            }
            // Not reusable, so no set keeps it; every set the request reads drops the
            // file, as a read of every unit failing alike would have.
            Joined::Failed(failed) => analysis = Some(failed),
            Joined::OtherBytes => {}
        }
    }
    let analysis = analysis.unwrap_or_else(|| {
        let (analysis, read) = read_candidate(types, &candidate, request, limits, scratch);
        bytes_read = bytes_read.saturating_add(read);
        analysis
    });
    let provenance = ContentProvenance::for_request(request, types.fingerprint());
    (
        AnalysisObservation { candidate, profile: request.profile, provenance, analysis },
        bytes_read,
        fresh,
    )
}

/// Read one candidate's file for `request`'s units, or classify it as binary by name
/// without reading.
fn read_candidate(
    types: &TypeRegistry,
    candidate: &AnalysisCandidate,
    request: AnalysisRequest,
    limits: AnalysisLimits,
    scratch: &mut WorkerScratch,
) -> (FileAnalysis, u64) {
    if candidate.classification.family == ContentFamily::Binary {
        (
            record(
                types,
                candidate,
                request,
                candidate.classification.clone(),
                CoverageReason::Binary,
                None,
            ),
            0,
        )
    } else {
        analyze_open_file::<false, _>(
            types,
            candidate,
            request,
            limits,
            scratch,
            SourceCapture::disabled(&mut None),
        )
    }
}

/// What a read of some units makes of the cached outcomes of the rest.
enum Joined {
    /// The read describes the bytes the cached outcomes do, and the record of the request
    /// joins them.
    Record(FileAnalysis),
    /// The read failed, and the record of the request says so for every unit, as a read
    /// of all of them failing alike does.
    Failed(FileAnalysis),
    /// The read's lines outcome, bytes, or detection differ from the cached ones: the
    /// file changed under one fingerprint, and no cached outcome describes it.
    OtherBytes,
}

/// Join a `read` of some of `profile`'s units to the `cached` outcomes of the rest, when
/// the read is reusable and its lines outcome, bytes, and detection equal the cached ones.
fn join_cached(
    mut read: FileAnalysis,
    cached: &FileAnalysis,
    profile: crate::content::AnalysisSet,
) -> Joined {
    if let Some(failure) = read.operational_failure() {
        read.code = profile
            .includes_code()
            .then(|| read.code.unwrap_or_else(|| AnalyzerOutcome::unavailable(failure)));
        read.words = profile
            .includes_words()
            .then(|| read.words.unwrap_or_else(|| AnalyzerOutcome::unavailable(failure)));
        return Joined::Failed(read);
    }
    let describes_cached = read.error.is_none()
        && read.is_reusable()
        && read.fingerprint == cached.fingerprint
        && read.bytes == cached.bytes
        && read.detection == cached.detection
        && read.lines == cached.lines;
    if !describes_cached {
        return Joined::OtherBytes;
    }
    read.code = read.code.or(cached.code);
    read.words = read.words.or(cached.words);
    if read.matches_profile(profile) { Joined::Record(read) } else { Joined::OtherBytes }
}

/// The handle's own metadata accompanies reads from that same handle.
trait AnalysisFile: Read {
    fn observation<const VERIFY_REGULAR: bool>(&self) -> io::Result<(Fingerprint, bool)>;
}

impl AnalysisFile for File {
    fn observation<const VERIFY_REGULAR: bool>(&self) -> io::Result<(Fingerprint, bool)> {
        let metadata = self.metadata()?;
        let attrs = crate::scan::attrs_from_file(self, &metadata)?;
        Ok((attrs.fingerprint(), VERIFY_REGULAR && metadata.is_file()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureUnavailable {
    ByteLimit,
    AllocationFailed,
}

/// A receiver for a whole, verified UTF-8 text file, including any original BOM.
/// The slice lives only for the callback so the raw buffer stays with the worker.
/// The worker stages the parser output until the index accepts the observation.
struct SourceCapture<'worker, Parse, Output> {
    limit: usize,
    cancelled: Option<&'worker AtomicBool>,
    parse: Parse,
    staged: &'worker mut Option<Result<Output, CaptureUnavailable>>,
}

impl<'worker> SourceCapture<'worker, fn(&[u8]), ()> {
    const fn disabled(staged: &'worker mut Option<Result<(), CaptureUnavailable>>) -> Self {
        Self { limit: 0, cancelled: None, parse: |_| {}, staged }
    }
}

impl<Output, Parse: FnOnce(&[u8]) -> Output> SourceCapture<'_, Parse, Output> {
    fn finish(self, source: Result<&[u8], CaptureUnavailable>) {
        let is_cancelled = || self.cancelled.is_some_and(|cancel| cancel.load(Ordering::Acquire));
        if !is_cancelled() {
            let parsed = source.map(self.parse);
            if !is_cancelled() {
                *self.staged = Some(parsed);
            }
        }
    }
}

fn allocate_source(size: u64, limit: usize) -> Result<Vec<u8>, CaptureUnavailable> {
    let size = usize::try_from(size).map_err(|_| CaptureUnavailable::ByteLimit)?;
    if size > limit {
        return Err(CaptureUnavailable::ByteLimit);
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(|_| CaptureUnavailable::AllocationFailed)?;
    Ok(bytes)
}

fn open_capture_file(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        // A path replaced by a symlink or FIFO must not redirect or block this read.
        File::options().read(true).custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW).open(path)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

        File::options().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)
    }
    #[cfg(not(any(unix, windows)))]
    {
        File::open(path)
    }
}

/// Why the original-byte reader could not produce a verified source callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VerifiedSourceRefusal {
    ByteLimit,
    Allocation,
    Unavailable(CoverageReason),
}

/// Read one retained file's exact verified UTF-8 source bytes directly into `buf` for
/// code-structure extraction, without running `BasicAccumulator` or allocating per-file
/// scratch buffers.
///
/// Preserves the full security and TOCTOU contract of the capture reader:
/// `O_NONBLOCK | O_NOFOLLOW` / `FILE_FLAG_OPEN_REPARSE_POINT` open, regular-file check,
/// before/after handle fingerprint equality, exact `before.size + 1` growth probe,
/// unsupported BOM rejection, NUL binary rejection, and UTF-8 validation.
pub(crate) fn read_verified_source_into(
    types: &TypeRegistry,
    candidate: &AnalysisCandidate,
    limit: usize,
    buf: &mut Vec<u8>,
) -> (Result<(), VerifiedSourceRefusal>, u64) {
    buf.clear();
    if candidate.attrs.size > u64::try_from(limit).unwrap_or(u64::MAX) {
        return (Err(VerifiedSourceRefusal::ByteLimit), 0);
    }
    crate::counters::bump(|c| c.file_opens += 1);
    let Ok(mut file) = open_capture_file(&candidate.absolute_path) else {
        return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::IoError)), 0);
    };
    let Ok((before, regular)) = file.observation::<true>() else {
        return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::IoError)), 0);
    };
    if before != candidate.attrs.fingerprint() || !regular {
        return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::ChangedDuringRead)), 0);
    }
    let Ok(expected) = usize::try_from(before.size) else {
        return (Err(VerifiedSourceRefusal::ByteLimit), 0);
    };
    if expected > limit {
        return (Err(VerifiedSourceRefusal::ByteLimit), 0);
    }
    let Some(probe_len) = expected.checked_add(1) else {
        return (Err(VerifiedSourceRefusal::ByteLimit), 0);
    };
    if buf.capacity() < probe_len && buf.try_reserve_exact(probe_len).is_err() {
        return (Err(VerifiedSourceRefusal::Allocation), 0);
    }
    buf.resize(probe_len, 0);

    let mut filled = 0_usize;
    let mut read_error = false;
    while filled < probe_len {
        crate::counters::bump(|c| c.file_reads += 1);
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(count) => {
                crate::counters::bump(|c| c.bytes_read += count as u64);
                filled = filled.saturating_add(count);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => {
                read_error = true;
                break;
            }
        }
    }
    let bytes_read = u64::try_from(filled).unwrap_or(u64::MAX);
    if filled > expected {
        buf.clear();
        return (
            Err(VerifiedSourceRefusal::Unavailable(CoverageReason::ChangedDuringRead)),
            bytes_read,
        );
    }
    buf.truncate(filled);

    let Ok((after, regular)) = file.observation::<true>() else {
        buf.clear();
        return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::IoError)), bytes_read);
    };
    if before != after || !regular {
        buf.clear();
        return (
            Err(VerifiedSourceRefusal::Unavailable(CoverageReason::ChangedDuringRead)),
            bytes_read,
        );
    }
    if read_error {
        buf.clear();
        return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::IoError)), bytes_read);
    }
    if has_unsupported_encoding_bom(buf) {
        buf.clear();
        return (
            Err(VerifiedSourceRefusal::Unavailable(CoverageReason::UnsupportedEncoding)),
            bytes_read,
        );
    }
    if super::has_nul_byte(buf) {
        buf.clear();
        return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::Binary)), bytes_read);
    }
    if candidate.classification.family == ContentFamily::Binary {
        buf.clear();
        return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::Binary)), bytes_read);
    }
    if candidate.classification.family == ContentFamily::Unknown {
        let prefix = &buf[..buf.len().min(CLASSIFICATION_PREFIX_BYTES)];
        if classify_with(types, &candidate.relative_path, Some(prefix)).family
            == ContentFamily::Binary
        {
            buf.clear();
            return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::Binary)), bytes_read);
        }
    }
    if std::str::from_utf8(buf).is_err() {
        buf.clear();
        return (Err(VerifiedSourceRefusal::Unavailable(CoverageReason::InvalidUtf8)), bytes_read);
    }
    if filled != expected {
        buf.clear();
        return (
            Err(VerifiedSourceRefusal::Unavailable(CoverageReason::ChangedDuringRead)),
            bytes_read,
        );
    }
    (Ok(()), bytes_read)
}

fn analyze_open_file<const CAPTURE: bool, Output>(
    types: &TypeRegistry,
    candidate: &AnalysisCandidate,
    request: AnalysisRequest,
    limits: AnalysisLimits,
    scratch: &mut WorkerScratch,
    capture: SourceCapture<'_, impl FnOnce(&[u8]) -> Output, Output>,
) -> (FileAnalysis, u64) {
    if CAPTURE {
        *capture.staged = None;
    }
    crate::counters::bump(|c| c.file_opens += 1);
    let opened = if CAPTURE {
        open_capture_file(&candidate.absolute_path)
    } else {
        File::open(&candidate.absolute_path)
    };
    let mut file = match opened {
        Ok(file) => file,
        Err(error) => return (io_record(types, candidate, request, &error), 0),
    };
    analyze_file::<CAPTURE, _>(types, candidate, request, limits, scratch, &mut file, capture)
}

/// CAPTURE is fixed at each call site so the metrics reader has no source buffer,
/// per-chunk capture, parser call, or extra check on the ordinary path.
fn analyze_file<const CAPTURE: bool, Output>(
    types: &TypeRegistry,
    candidate: &AnalysisCandidate,
    request: AnalysisRequest,
    limits: AnalysisLimits,
    scratch: &mut WorkerScratch,
    file: &mut impl AnalysisFile,
    capture: SourceCapture<'_, impl FnOnce(&[u8]) -> Output, Output>,
) -> (FileAnalysis, u64) {
    if CAPTURE {
        *capture.staged = None;
    }
    let (before, regular) = match file.observation::<CAPTURE>() {
        Ok(observation) => observation,
        Err(error) => return (io_record(types, candidate, request, &error), 0),
    };
    if before != candidate.attrs.fingerprint() || (CAPTURE && !regular) {
        return (
            record(
                types,
                candidate,
                request,
                candidate.classification.clone(),
                CoverageReason::ChangedDuringRead,
                None,
            ),
            0,
        );
    }

    let mut source = CAPTURE.then(|| allocate_source(before.size, capture.limit));
    let mut accumulator = BasicAccumulator::with_logical_metrics(request.profile.includes_words());
    let mut code_accumulator = request
        .profile
        .includes_code()
        .then(|| {
            CodeAccumulator::for_source(
                candidate.classification.file_type.as_str(),
                &candidate.absolute_path,
            )
        })
        .flatten();
    let mut deferred_code = (request.profile.includes_code()
        && candidate.classification.family == ContentFamily::Unknown)
        .then(Vec::new);
    // A Markdown file over the exact bound is never held: it is counted as plain text.
    let markdown_exact = candidate.attrs.size <= limits.markdown_exact_bytes;
    let mut markdown_source = (request.profile.includes_words()
        && markdown_exact
        && (candidate.classification.file_type.as_str() == "markdown"
            || candidate.classification.family == ContentFamily::Unknown))
        .then(Vec::new);
    #[cfg(test)]
    let mut peak_retained = 0_usize;
    let prefix = &mut scratch.prefix;
    prefix.clear();
    let chunk = &mut scratch.chunk;
    let mut read_failure = None;
    let mut early_binary = None;
    let mut encoding_prefix = [0_u8; 4];
    let mut encoding_prefix_len = 0_usize;
    let mut encoding_decided = false;
    let mut unsupported_encoding = false;
    let mut bytes_read = 0_u64;
    loop {
        crate::counters::bump(|c| c.file_reads += 1);
        let read_limit = if CAPTURE {
            // One byte past the captured extent distinguishes EOF from growth.
            let probe = before.size.saturating_sub(bytes_read).saturating_add(1);
            usize::try_from(probe).unwrap_or(usize::MAX).min(chunk.len())
        } else {
            chunk.len()
        };
        match file.read(&mut chunk[..read_limit]) {
            Ok(0) => break,
            Ok(count) => {
                crate::counters::bump(|c| c.bytes_read += count as u64);
                bytes_read = bytes_read.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
                if CAPTURE && bytes_read > before.size {
                    return (
                        record(
                            types,
                            candidate,
                            request,
                            candidate.classification.clone(),
                            CoverageReason::ChangedDuringRead,
                            None,
                        ),
                        bytes_read,
                    );
                }
                if CAPTURE && let Some(Ok(source)) = &mut source {
                    source.extend_from_slice(&chunk[..count]);
                }
                if prefix.len() < CLASSIFICATION_PREFIX_BYTES {
                    let take = count.min(CLASSIFICATION_PREFIX_BYTES - prefix.len());
                    prefix.extend_from_slice(&chunk[..take]);
                }
                let mut body = &chunk[..count];
                if !encoding_decided {
                    let take = body.len().min(encoding_prefix.len() - encoding_prefix_len);
                    encoding_prefix[encoding_prefix_len..encoding_prefix_len + take]
                        .copy_from_slice(&body[..take]);
                    encoding_prefix_len += take;
                    body = &body[take..];
                    if has_unsupported_encoding_bom(&encoding_prefix[..encoding_prefix_len]) {
                        unsupported_encoding = true;
                        break;
                    }
                    if encoding_prefix_len < encoding_prefix.len() {
                        continue;
                    }
                    encoding_decided = true;
                }
                if prefix.len() >= 8 && candidate.classification.family == ContentFamily::Unknown {
                    let classification =
                        classify_with(types, &candidate.relative_path, Some(prefix));
                    if classification.family == ContentFamily::Binary {
                        early_binary = Some(classification);
                        break;
                    }
                    if prefix.len() == CLASSIFICATION_PREFIX_BYTES {
                        if let Some(deferred) = deferred_code.take()
                            && classification.family == ContentFamily::Code
                            && let Some(mut code) = CodeAccumulator::for_source(
                                classification.file_type.as_str(),
                                &candidate.absolute_path,
                            )
                        {
                            code.push(&deferred);
                            code_accumulator = Some(code);
                        }
                        if classification.file_type.as_str() != "markdown" {
                            markdown_source = None;
                        }
                    }
                }
                if encoding_decided && encoding_prefix_len != 0 {
                    push_analysis_bytes(
                        &mut accumulator,
                        &mut code_accumulator,
                        &mut deferred_code,
                        &mut markdown_source,
                        &encoding_prefix[..encoding_prefix_len],
                    );
                    encoding_prefix_len = 0;
                }
                push_analysis_bytes(
                    &mut accumulator,
                    &mut code_accumulator,
                    &mut deferred_code,
                    &mut markdown_source,
                    body,
                );
                #[cfg(test)]
                {
                    peak_retained = peak_retained.max(
                        prefix.len()
                            + deferred_code.as_ref().map_or(0, Vec::len)
                            + markdown_source.as_ref().map_or(0, Vec::len),
                    );
                }
                if !CAPTURE
                    && accumulator.is_rejected()
                    && prefix.len() >= CLASSIFICATION_PREFIX_BYTES
                {
                    break;
                }
            }
            Err(error) => {
                read_failure = Some(error);
                break;
            }
        }
    }
    #[cfg(test)]
    PEAK_RETAINED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(candidate.absolute_path.clone(), peak_retained);

    let (after, regular) = match file.observation::<CAPTURE>() {
        Ok(observation) => observation,
        Err(error) => return (io_record(types, candidate, request, &error), bytes_read),
    };
    if before != after || (CAPTURE && !regular) {
        return (
            record(
                types,
                candidate,
                request,
                candidate.classification.clone(),
                CoverageReason::ChangedDuringRead,
                None,
            ),
            bytes_read,
        );
    }
    if let Some(error) = read_failure {
        return (io_record(types, candidate, request, &error), bytes_read);
    }
    if unsupported_encoding {
        return (
            record(
                types,
                candidate,
                request,
                candidate.classification.clone(),
                CoverageReason::UnsupportedEncoding,
                None,
            ),
            bytes_read,
        );
    }
    if encoding_prefix_len != 0 {
        push_analysis_bytes(
            &mut accumulator,
            &mut code_accumulator,
            &mut deferred_code,
            &mut markdown_source,
            &encoding_prefix[..encoding_prefix_len],
        );
    }
    if let Some(classification) = early_binary {
        return (
            record(types, candidate, request, classification, CoverageReason::Binary, None),
            bytes_read,
        );
    }
    let classification = classify_with(types, &candidate.relative_path, Some(prefix));
    if classification.family == ContentFamily::Binary {
        return (
            record(types, candidate, request, classification, CoverageReason::Binary, None),
            bytes_read,
        );
    }
    let analysis = match accumulator.finish() {
        TextAdmission::Accepted(mut metrics) => {
            if CAPTURE && bytes_read != before.size {
                return (
                    record(
                        types,
                        candidate,
                        request,
                        classification,
                        CoverageReason::ChangedDuringRead,
                        None,
                    ),
                    bytes_read,
                );
            }
            if CAPTURE && let Some(source) = &source {
                capture.finish(source.as_deref().map_err(|&reason| reason));
            }
            // Word volume is meaningful for any text, and the accumulator has already
            // counted it during the streaming read — zeroing it outside prose and markup
            // discarded finished work and, with it, the answer to "how much text is in
            // this tree", which is the cheap proxy for context-window sizing that agent
            // consumers ask for.
            //
            let mut code_supported = !request.profile.includes_code();
            if request.profile.includes_code() {
                if code_accumulator.is_none()
                    && classification.family == ContentFamily::Code
                    && let Some(deferred) = deferred_code
                    && let Some(mut code) = CodeAccumulator::for_source(
                        classification.file_type.as_str(),
                        &candidate.absolute_path,
                    )
                {
                    code.push(&deferred);
                    code_accumulator = Some(code);
                }
                code_supported = code_accumulator.is_some();
                if let Some(code) = code_accumulator.take() {
                    let code_metrics = code.finish();
                    debug_assert_eq!(metrics.physical_lines, code_metrics.physical_lines);
                    metrics.code_lines = code_metrics.code_lines;
                    metrics.comment_lines = code_metrics.comment_lines;
                    metrics.code_blank_lines = code_metrics.code_blank_lines;
                }
            }
            if request.profile.includes_words()
                && classification.file_type.as_str() == "markdown"
                && let Some(source) = markdown_source
            {
                let source = std::str::from_utf8(&source)
                    .expect("basic admission already established valid UTF-8");
                let visible = analyze_markdown(source);
                metrics.visible_words = visible.visible_words;
                metrics.visible_logical_word_stats = visible.visible_logical_word_stats;
                metrics.paragraphs = visible.paragraphs;
            }
            let lines = BasicMetrics {
                physical_lines: metrics.physical_lines,
                blank_lines: metrics.blank_lines,
                nonblank_lines: metrics.nonblank_lines,
                raw_words: metrics.raw_words,
            };
            let code = request.profile.includes_code().then(|| {
                if code_supported {
                    AnalyzerOutcome::analyzed(CodeMetrics {
                        code_lines: metrics.code_lines,
                        comment_lines: metrics.comment_lines,
                        code_blank_lines: metrics.code_blank_lines,
                    })
                } else {
                    AnalyzerOutcome::unavailable(CoverageReason::Unsupported)
                }
            });
            let words = request.profile.includes_words().then(|| {
                let words = WordMetrics {
                    paragraphs: metrics.paragraphs,
                    visible_words: metrics.visible_words,
                    logical_word_stats: metrics.logical_word_stats,
                    visible_logical_word_stats: metrics.visible_logical_word_stats,
                };
                if classification.file_type.as_str() == "markdown" && !markdown_exact {
                    // Counted as plain text, as a `.txt` of the same bytes is: every
                    // word visible, the paragraphs its blank-line runs.
                    AnalyzerOutcome::text_only(WordMetrics {
                        visible_words: metrics.raw_words,
                        visible_logical_word_stats: metrics.logical_word_stats,
                        ..words
                    })
                } else {
                    AnalyzerOutcome::analyzed(words)
                }
            });
            analyzed_record(candidate, classification, lines, code, words)
        }
        TextAdmission::Binary => {
            record(types, candidate, request, classification, CoverageReason::Binary, None)
        }
        TextAdmission::InvalidUtf8 => {
            record(types, candidate, request, classification, CoverageReason::InvalidUtf8, None)
        }
    };
    (analysis, bytes_read)
}

fn has_unsupported_encoding_bom(prefix: &[u8]) -> bool {
    prefix.starts_with(&[0xff, 0xfe])
        || prefix.starts_with(&[0xfe, 0xff])
        || prefix.starts_with(&[0x00, 0x00, 0xfe, 0xff])
}

fn push_analysis_bytes(
    accumulator: &mut BasicAccumulator,
    code_accumulator: &mut Option<CodeAccumulator>,
    deferred_code: &mut Option<Vec<u8>>,
    markdown_source: &mut Option<Vec<u8>>,
    bytes: &[u8],
) {
    accumulator.push(bytes);
    if accumulator.is_rejected() {
        return;
    }
    if let Some(code) = code_accumulator {
        code.push(bytes);
    }
    if let Some(deferred) = deferred_code {
        deferred.extend_from_slice(bytes);
    }
    if let Some(source) = markdown_source {
        source.extend_from_slice(bytes);
    }
}

fn analyzed_record(
    candidate: &AnalysisCandidate,
    classification: crate::classify::Classification,
    lines: BasicMetrics,
    code: Option<AnalyzerOutcome<CodeMetrics>>,
    words: Option<AnalyzerOutcome<WordMetrics>>,
) -> FileAnalysis {
    FileAnalysis {
        fingerprint: candidate.attrs.fingerprint(),
        bytes: candidate.attrs.size,
        detection: classification.into(),
        lines: AnalyzerOutcome::analyzed(lines),
        code,
        words,
        error: None,
    }
}

fn io_record(
    types: &TypeRegistry,
    candidate: &AnalysisCandidate,
    request: AnalysisRequest,
    error: &std::io::Error,
) -> FileAnalysis {
    let mut detail = error.to_string();
    detail.truncate(char_boundary_at_or_before(&detail, MAX_ERROR_BYTES));
    record(
        types,
        candidate,
        request,
        candidate.classification.clone(),
        CoverageReason::IoError,
        Some(detail),
    )
}

fn char_boundary_at_or_before(value: &str, limit: usize) -> usize {
    let mut boundary = limit.min(value.len());
    while !value.is_char_boundary(boundary) {
        boundary -= 1;
    }
    boundary
}

fn record(
    _types: &TypeRegistry,
    candidate: &AnalysisCandidate,
    request: AnalysisRequest,
    classification: crate::classify::Classification,
    coverage: CoverageReason,
    error: Option<String>,
) -> FileAnalysis {
    FileAnalysis {
        fingerprint: candidate.attrs.fingerprint(),
        bytes: candidate.attrs.size,
        detection: classification.into(),
        lines: AnalyzerOutcome::unavailable(coverage),
        code: request.profile.includes_code().then_some(AnalyzerOutcome::unavailable(coverage)),
        words: request.profile.includes_words().then_some(AnalyzerOutcome::unavailable(coverage)),
        error,
    }
}

fn count_coverage(report: &mut AnalysisReport, analysis: &FileAnalysis) {
    report.lines.count(analysis.lines.coverage());
    if let (Some(coverage), Some(outcome)) = (&mut report.code, analysis.code) {
        coverage.count(outcome.coverage());
    }
    if let (Some(coverage), Some(outcome)) = (&mut report.words, analysis.words) {
        coverage.count(outcome.coverage());
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;

    use crate::content::AnalysisSet;
    use crate::scan::ScanConfig;

    use super::*;

    /// Exercises many streaming chunks with a realistically large generated source file.
    const LARGE_CODE_FILE_BYTES: usize = 17 * 1024 * 1024;

    #[test]
    fn expected_coverage_gaps_are_not_operational_failures() {
        let report = AnalysisReport {
            lines: AnalyzerCoverage { invalid_utf8: 1, ..AnalyzerCoverage::default() },
            code: Some(AnalyzerCoverage { unsupported: 3, ..AnalyzerCoverage::default() }),
            ..AnalysisReport::default()
        };

        assert!(report.is_complete());
        assert_eq!(report.failure_message(), None);

        let failed = AnalysisReport {
            lines: AnalyzerCoverage {
                io_errors: 1,
                changed_during_read: 2,
                ..AnalyzerCoverage::default()
            },
            stale: 3,
            ..AnalysisReport::default()
        };
        assert!(!failed.is_complete());
        assert_eq!(
            failed.failure_message().as_deref(),
            Some(
                "content analysis had operational failures (I/O errors: 1; changed during read: 2; stale results: 3). File and byte totals remain complete; content metrics omit affected files"
            )
        );
    }

    fn limits(markdown_exact_bytes: u64) -> AnalysisLimits {
        AnalysisLimits { markdown_exact_bytes }
    }

    fn analyzed_under(
        root: &Path,
        request: AnalysisRequest,
        limits: AnalysisLimits,
    ) -> (Index, AnalysisReport) {
        let (mut index, _) =
            crate::scan::scan_into_index(root, &ScanConfig::default()).expect("scan");
        let report = analyze_index_in_batches(&mut index, request, None, 4096, limits);
        (index, report)
    }

    fn record(index: &Index, name: &str) -> FileAnalysis {
        index.content().and_then(|content| content.file(Path::new(name))).cloned().expect(name)
    }

    fn peak_retained(root: &Path, name: &str) -> usize {
        let path = root.canonicalize().expect("canonical root").join(name);
        *PEAK_RETAINED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&path)
            .unwrap_or_else(|| panic!("{name} was analyzed"))
    }

    /// A Markdown file over the exact bound is counted as plain text, as a `.txt` of the
    /// same bytes is, and every surface says so: the record's words coverage, the
    /// documents row, the machine coverage map, and a report note (fdu-b2qz). At and
    /// below the bound the answer is the rendered one it always was.
    #[test]
    fn a_markdown_file_over_the_exact_bound_is_counted_as_plain_text_and_says_so() {
        let root = tempfile::tempdir().expect("tempdir");
        let paragraph = "# Title\n\nRead [the label](https://example.test/very/long/url) and \
                         ![alt](image.png).\n\n```rust\nlet fenced = \"hidden\";\n```\n\n\
                         plain words here\n\n";
        let markdown: Vec<u8> = paragraph.repeat(40).into_bytes();
        fs::write(root.path().join("doc.md"), &markdown).expect("markdown");
        fs::write(root.path().join("doc.txt"), &markdown).expect("text twin");
        let size = u64::try_from(markdown.len()).expect("fits");
        let request = AnalysisRequest { profile: AnalysisSet::ALL, workers: 2 };

        let (exact, exact_report) = analyzed_under(root.path(), request, limits(size));
        let rendered = record(&exact, "doc.md");
        let rendered_words = rendered.words.expect("words").value().expect("rendered value");
        assert_eq!(rendered.words.expect("words").coverage(), CoverageReason::Analyzed);
        let twin_words = record(&exact, "doc.txt").words.expect("words").value().expect("twin");
        assert!(
            rendered_words.visible_words < rendered.lines.value().expect("lines").raw_words,
            "rendering hides link destinations and code: {rendered_words:?}"
        );

        let (bounded, bounded_report) = analyzed_under(root.path(), request, limits(size - 1));
        let counted = record(&bounded, "doc.md");
        let words = counted.words.expect("words");
        assert_eq!(words.coverage(), CoverageReason::TextOnly);
        let counted_words = words.value().expect("a text-only outcome carries its value");
        let raw_words = counted.lines.value().expect("lines").raw_words;
        assert_eq!(counted_words.visible_words, raw_words, "every word is visible");
        assert_eq!(counted_words.visible_logical_word_stats, twin_words.logical_word_stats);
        assert_eq!(
            counted_words.paragraphs, twin_words.paragraphs,
            "paragraphs are blank-line runs"
        );
        assert_eq!(counted_words.logical_word_stats, twin_words.logical_word_stats);
        assert_eq!(counted.lines, rendered.lines, "the lines unit is unchanged");
        assert_eq!(counted.code, rendered.code, "the code unit is unchanged");
        assert_eq!(bounded_report.candidates, exact_report.candidates);
        assert_eq!(bounded_report.words, exact_report.words, "counted as text is still a value");
        assert!(counted.is_reusable());
        assert_eq!(counted.operational_failure(), None);

        // The documents view says so, in text, in the machine coverage map, and in a note.
        let request = crate::query::Request::new(
            crate::query::Basis::held_by(&bounded),
            crate::query::Query {
                views: vec![crate::query::ViewSpec::Documents],
                ..crate::query::Query::default()
            },
            std::time::UNIX_EPOCH,
        );
        let report =
            crate::query::report(&bounded, &request, std::time::UNIX_EPOCH, None).expect("report");
        assert!(
            report.notes.iter().any(|note| note
                == "note: 1 Markdown file over 64 MiB counted as plain text: every word counted \
                    visible, paragraphs are blank-line runs"),
            "{:?}",
            report.notes
        );
        let text = crate::report_format::render(&report, crate::report_format::Format::Text, false)
            .expect("text");
        assert!(text.contains("1 counted as text"), "{text}");
        let json = crate::report_format::render(&report, crate::report_format::Format::Json, false)
            .expect("json");
        assert!(json.contains("\"text_only\": 1"), "{json}");

        let exact_request = crate::query::Request::new(
            crate::query::Basis::held_by(&exact),
            crate::query::Query {
                views: vec![crate::query::ViewSpec::Documents],
                ..crate::query::Query::default()
            },
            std::time::UNIX_EPOCH,
        );
        let exact_report =
            crate::query::report(&exact, &exact_request, std::time::UNIX_EPOCH, None)
                .expect("report");
        assert!(exact_report.notes.iter().all(|note| !note.contains("counted as plain text")));

        // The note speaks for the report's selection, not for every record the index
        // holds: a selection that leaves the Markdown file out says nothing of it, and two
        // views of one selection count it once.
        let notes_for = |views: Vec<crate::query::ViewSpec>, include: &[&str]| {
            let selection = crate::query::Selection {
                include: include
                    .iter()
                    .map(|source| crate::query::Pattern::parse(source).expect("pattern"))
                    .collect(),
                ..crate::query::Selection::default()
            };
            let query = crate::query::Query { selection, views, ..crate::query::Query::default() };
            let request = crate::query::Request::new(
                crate::query::Basis::held_by(&bounded),
                query,
                std::time::UNIX_EPOCH,
            );
            crate::query::report(&bounded, &request, std::time::UNIX_EPOCH, None)
                .expect("report")
                .notes
        };
        let text_only = |notes: &[String]| -> Vec<String> {
            notes.iter().filter(|note| note.contains("counted as plain text")).cloned().collect()
        };
        let documents = crate::query::ViewSpec::Documents;
        let types = crate::query::ViewSpec::Types;
        assert_eq!(
            text_only(&notes_for(vec![documents], &["*.txt"])),
            Vec::<String>::new(),
            "no selected row was counted as text"
        );
        assert_eq!(
            text_only(&notes_for(vec![documents, types], &[])),
            ["note: 1 Markdown file over 64 MiB counted as plain text: every word counted \
              visible, paragraphs are blank-line runs"],
            "two views of one selection count the file once"
        );
    }

    /// The other half of the bound (fdu-b2qz): a file of unknown type retains at most
    /// its classification prefix and one read chunk once the prefix has settled its
    /// type, a Markdown file over the exact bound retains the same, and only a Markdown
    /// file within the bound holds its source, which the exact rendering needs.
    #[test]
    fn an_unknown_type_file_retains_at_most_the_prefix_and_a_chunk() {
        let root = tempfile::tempdir().expect("tempdir");
        let line = b"2026-09-30T00:00:00Z info the quick brown fox jumps over the lazy dog\n";
        let mut body = Vec::with_capacity(1024 * 1024 + line.len());
        while body.len() < 1024 * 1024 {
            body.extend_from_slice(line);
        }
        fs::write(root.path().join("service.log"), &body).expect("log");
        fs::write(root.path().join("dump"), &body).expect("no extension");
        fs::write(root.path().join("notes.md"), &body).expect("markdown");
        let request = AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 };
        let bound = 2 * CLASSIFICATION_PREFIX_BYTES + READ_CHUNK_BYTES;

        let (_, _) = analyzed_under(root.path(), request, limits(512 * 1024));
        for name in ["service.log", "dump", "notes.md"] {
            let peak = peak_retained(root.path(), name);
            assert!(peak <= bound, "{name} retained {peak} bytes of a {}-byte file", body.len());
        }

        let (_, _) = analyzed_under(root.path(), request, AnalysisLimits::default());
        assert!(peak_retained(root.path(), "service.log") <= bound);
        assert!(
            peak_retained(root.path(), "notes.md") >= body.len(),
            "within the bound the rendered answer needs the whole source"
        );
    }

    /// Batched scheduling changes what is alive at once and nothing else (fdu-xjfk):
    /// one candidate at a time and every candidate at once leave the same records,
    /// counts, and denominator.
    #[test]
    fn scheduling_in_batches_of_one_leaves_the_same_records_as_all_at_once() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(root.path().join("src/deep")).expect("directories");
        fs::write(root.path().join("src/main.rs"), b"fn main() {\n    // hi\n}\n").expect("write");
        fs::write(root.path().join("src/deep/lib.rs"), b"pub fn f() {}\n").expect("write");
        fs::write(root.path().join("notes.md"), b"one two\n\nthree\n").expect("write");
        fs::write(root.path().join("blob.bin"), b"\x00\x01\x02").expect("write");
        fs::write(root.path().join("latin.txt"), b"caf\xe9\n").expect("write");
        let request = AnalysisRequest { profile: AnalysisSet::ALL, workers: 3 };
        let records = |batch: usize| {
            let (mut index, _) =
                crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
            let report = analyze_index_in_batches(
                &mut index,
                request,
                None,
                batch,
                AnalysisLimits::default(),
            );
            let content = index.content().expect("content");
            let records: BTreeMap<_, _> = content
                .records()
                .map(|(path, analysis)| (path.to_path_buf(), format!("{analysis:?}")))
                .collect();
            (report, records)
        };
        let (one_at_a_time, singly) = records(1);
        let (all_at_once, whole) = records(usize::MAX);
        assert_eq!(singly.len(), 5);
        assert_eq!(singly, whole);
        assert_eq!(one_at_a_time.candidates, 5);
        assert_eq!(all_at_once.candidates, 5);
        assert_eq!(one_at_a_time.applied, all_at_once.applied);
        assert_eq!(one_at_a_time.stale, all_at_once.stale);
        assert_eq!(one_at_a_time.bytes_read, all_at_once.bytes_read);
        assert_eq!(one_at_a_time.lines, all_at_once.lines);
        assert_eq!(one_at_a_time.code, all_at_once.code);
        assert_eq!(one_at_a_time.words, all_at_once.words);
        // Batches that split the tree unevenly, so the queue fills and the next batch is
        // walked while candidates are still being read.
        for batch in [2, 3] {
            let (split, records) = records(batch);
            assert_eq!(records, whole, "batches of {batch}");
            assert_eq!(
                (split.candidates, split.applied, split.stale, split.bytes_read),
                (
                    all_at_once.candidates,
                    all_at_once.applied,
                    all_at_once.stale,
                    all_at_once.bytes_read
                ),
                "batches of {batch}"
            );
            assert_eq!(
                (split.lines, split.code, split.words),
                (all_at_once.lines, all_at_once.code, all_at_once.words),
                "batches of {batch}"
            );
        }
    }

    /// Every words-unit metric is independent of whether code was also requested.
    #[test]
    fn code_carries_word_volume_and_paragraphs() {
        let root = tempfile::tempdir().expect("tempdir");
        std::fs::write(root.path().join("main.rs"), b"fn main() {\n\n    let x = 1;\n}\n")
            .expect("write");
        std::fs::write(root.path().join("notes.md"), b"one two\n\nthree four\n").expect("write");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        analyze_index(
            &mut index,
            AnalysisRequest { profile: super::super::AnalysisSet::ALL, workers: 2 },
        );

        let content = index.content().expect("content");
        let code = content.file(std::path::Path::new("main.rs")).expect("code record");
        assert!(code.lines.value().expect("line metrics").raw_words > 0);
        assert_eq!(code.code.expect("code outcome").coverage(), CoverageReason::Analyzed);
        assert!(code.words.and_then(AnalyzerOutcome::value).expect("word metrics").paragraphs > 0);

        let prose = content.file(std::path::Path::new("notes.md")).expect("prose record");
        assert!(prose.lines.value().expect("line metrics").raw_words > 0);
        assert_eq!(prose.code.expect("code outcome").coverage(), CoverageReason::Unsupported);
        assert!(prose.words.and_then(AnalyzerOutcome::value).expect("word metrics").paragraphs > 0);
    }

    #[test]
    fn every_metric_is_independent_of_other_requested_units_and_grouping_is_name_only() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(root.path().join("generated")).expect("generated directory");
        for (path, bytes) in [
            ("main.rs", b"// comment\nfn main() { println!(\"hello world\"); }\n".as_slice()),
            ("tool.py", b"# comment\nprint('hello world')\n"),
            ("Main.hs", b"-- comment\nmain = putStrLn \"hello world\"\n"),
            ("guide.md", b"# Hello\n\nVisible [words](https://example.test).\n"),
            ("notes.txt", b"first paragraph words\n\nsecond paragraph words\n"),
            ("ambiguous.h", b"// generated fixture\nnamespace demo { int value; }\n"),
            ("script", b"#!/usr/bin/env python3\nprint('from shebang')\n"),
            ("document", b"%PDF-1.7\nfixture"),
            ("nul.unknown", b"text before\0binary"),
            ("invalid.unknown", &[b't', b'e', b'x', b't', 0xff]),
            ("generated/output.rs", b"// Code generated; DO NOT EDIT.\nfn output() {}\n"),
        ] {
            fs::write(root.path().join(path), bytes).expect("write fixture");
        }
        let (baseline, scan) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        assert!(scan.is_complete());

        let profiles = [
            AnalysisSet::LINES_ONLY,
            AnalysisSet::CODE_ONLY,
            AnalysisSet::WORDS_ONLY,
            AnalysisSet::ALL,
        ];
        let mut observed = Vec::new();
        for profile in profiles {
            let mut index = baseline.clone();
            let analysis = analyze_index(&mut index, AnalysisRequest { profile, workers: 2 });
            assert!(analysis.is_complete(), "{profile:?}: {analysis:?}");
            let query = crate::query::Query {
                views: vec![crate::query::ViewSpec::Types],
                ..crate::query::Query::default()
            };
            let report = crate::query::report(
                &index,
                &crate::test_support::read_of(&index, query),
                std::time::UNIX_EPOCH,
                None,
            )
            .expect("report");
            let crate::query::Section::Metrics { summary, .. } = &report.sections[0] else {
                panic!("expected type metrics")
            };
            let mut groups: Vec<_> = summary.rows.iter().map(|row| row.id.clone()).collect();
            groups.sort();
            let values: std::collections::BTreeMap<_, _> = std::iter::once(&summary.total)
                .chain(&summary.rows)
                .map(|row| {
                    let metrics: Vec<_> = crate::content::METRICS
                        .iter()
                        .map(|metric| row.metric_value(metric))
                        .collect();
                    (row.id.clone(), metrics)
                })
                .collect();
            observed.push((profile, groups, values));
        }

        for (_, groups, _) in &observed[1..] {
            assert_eq!(groups, &observed[0].1, "requested analyzers must not change type groups");
        }
        for (metric_index, metric) in crate::content::METRICS.iter().enumerate() {
            let (_, _, baseline) = observed
                .iter()
                .find(|(profile, _, _)| profile.contains(metric.owner))
                .expect("an owning profile exists");
            for (profile, _, rows) in &observed {
                assert_eq!(rows.keys().collect::<Vec<_>>(), baseline.keys().collect::<Vec<_>>());
                for (id, values) in rows {
                    let expected = if profile.contains(metric.owner) {
                        Some(baseline[id][metric_index].expect("owning profile exposes metric"))
                    } else {
                        None
                    };
                    assert_eq!(
                        values[metric_index], expected,
                        "{} changed or leaked in row {id} under {profile:?}",
                        metric.name
                    );
                }
            }
        }
    }

    #[test]
    fn prefix_classification_handoff_neither_drops_nor_double_counts_large_files() {
        let root = tempfile::tempdir().expect("tempdir");
        for size in [20 * 1024, 80 * 1024] {
            let mut python = b"#!/usr/bin/env python3\n".to_vec();
            while python.len() < size {
                python.extend_from_slice(b"value = 1  # one comment\n");
            }
            fs::write(root.path().join(format!("script-{size}")), &python).expect("shebang");
            fs::write(root.path().join(format!("script-{size}.py")), &python).expect("python");

            let mut plain = Vec::new();
            while plain.len() < size {
                plain.extend_from_slice(b"ordinary words in a plain text line\n");
            }
            fs::write(root.path().join(format!("plain-{size}.unknown")), &plain)
                .expect("unknown text");
            fs::write(root.path().join(format!("plain-{size}.txt")), &plain).expect("text");
        }
        let (baseline, scan) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        assert!(scan.is_complete());

        for profile in [AnalysisSet::CODE_ONLY, AnalysisSet::WORDS_ONLY, AnalysisSet::ALL] {
            let mut index = baseline.clone();
            let report = analyze_index(&mut index, AnalysisRequest { profile, workers: 1 });
            assert!(report.is_complete(), "{profile:?}: {report:?}");
            let content = index.content().expect("content");
            for size in [20 * 1024, 80 * 1024] {
                let script = content
                    .file(Path::new(&format!("script-{size}")))
                    .expect("extensionless script");
                let python =
                    content.file(Path::new(&format!("script-{size}.py"))).expect("named Python");
                assert_eq!(script.lines.value(), python.lines.value(), "{profile:?}, {size} bytes");
                if profile.includes_code() {
                    assert_eq!(script.code, python.code, "code handoff at {size} bytes");
                }
                if profile.includes_words() {
                    assert_eq!(script.words, python.words, "word handoff at {size} bytes");
                }

                let unknown = content
                    .file(Path::new(&format!("plain-{size}.unknown")))
                    .expect("unknown text");
                let text =
                    content.file(Path::new(&format!("plain-{size}.txt"))).expect("named text");
                assert_eq!(unknown.lines.value(), text.lines.value(), "plain lines at {size}");
                if profile.includes_words() {
                    assert_eq!(unknown.words, text.words, "plain words at {size}");
                }
            }
        }
    }

    #[test]
    fn pool_analyzes_text_and_skips_known_binary_files() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("notes.md"), "one two\n\nthree\n").expect("write text");
        fs::write(root.path().join("image.png"), b"not opened as text").expect("write binary");
        let (mut index, scan) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        assert!(scan.is_complete());

        let report = analyze_index(
            &mut index,
            AnalysisRequest { profile: super::super::AnalysisSet::NONE.with_lines(), workers: 2 },
        );

        assert_eq!(report.candidates, 2);
        assert_eq!(report.lines.analyzed, 1);
        assert_eq!(report.lines.binary, 1);
        assert_eq!(report.bytes_read, 15, "known binary files must not be opened");
        assert!(report.elapsed_ns > 0);
        let root_rollup = index.content_rollup(std::path::Path::new("")).expect("content root");
        assert_eq!(root_rollup.total.files, 2);
        assert_eq!(root_rollup.total.lines.metrics.physical_lines, 3);
        assert_eq!(root_rollup.total.lines.metrics.raw_words, 3);
    }

    #[test]
    fn content_workers_publish_their_file_io_counters() {
        let _serial = crate::counters::test_serial();
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("notes.md"), "one two\n\nthree\n").expect("write text");
        let (mut index, scan) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        assert!(scan.is_complete());

        crate::counters::enable(true);
        crate::counters::reset();
        let report = analyze_index(
            &mut index,
            AnalysisRequest { profile: super::super::AnalysisSet::NONE.with_lines(), workers: 2 },
        );
        crate::counters::flush_thread();
        let counts = crate::counters::snapshot();
        crate::counters::reset();
        crate::counters::enable(false);

        assert_eq!(report.lines.analyzed, 1);
        assert!(counts.file_opens >= 1, "content worker file open was folded: {counts:?}");
        assert!(counts.file_reads >= 2, "data and EOF reads were folded: {counts:?}");
        assert!(counts.bytes_read >= 15, "content bytes were folded: {counts:?}");
    }

    #[test]
    fn large_generated_code_is_analyzed_through_eof() {
        let root = tempfile::tempdir().expect("tempdir");
        let mut source = b"/* generated */\n".to_vec();
        source.resize(LARGE_CODE_FILE_BYTES - 1, b'x');
        source.push(b'\n');
        fs::write(root.path().join("generated.c"), source).expect("write generated C");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");

        let report = analyze_index(
            &mut index,
            AnalysisRequest { profile: super::super::AnalysisSet::NONE.with_code(), workers: 1 },
        );

        assert_eq!(report.lines.analyzed, 1);
        assert_eq!(report.bytes_read, LARGE_CODE_FILE_BYTES as u64);
        assert!(report.elapsed_ns > 0);
        assert!(report.is_complete());
        let metrics = &index.content_rollup(std::path::Path::new("")).expect("content root").total;
        assert_eq!(metrics.bytes, LARGE_CODE_FILE_BYTES as u64);
        assert_eq!(metrics.lines.metrics.physical_lines, 2);
        assert_eq!(metrics.code.metrics.code_lines, 1);
        assert_eq!(metrics.code.metrics.comment_lines, 1);
    }

    #[test]
    fn nul_and_invalid_utf8_are_coverage_not_provisional_metrics() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("nul.unknown"), b"line\nlate\0nul").expect("write nul");
        fs::write(root.path().join("bad.unknown"), [b'a', 0xff]).expect("write invalid");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");

        let report = analyze_index(
            &mut index,
            AnalysisRequest {
                profile: super::super::AnalysisSet::NONE.with_lines(),
                ..AnalysisRequest::default()
            },
        );
        assert_eq!(report.lines.binary, 1);
        assert_eq!(report.lines.invalid_utf8, 1);
        let metrics = &index.content_rollup(std::path::Path::new("")).expect("root").total.lines;
        assert_eq!(metrics.metrics, BasicMetrics::default());
    }

    #[test]
    fn deep_detection_drives_named_consumers_and_report_evidence() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(root.path().join("vendor/docs")).expect("directories");
        fs::write(
            root.path().join("vendor/docs/generated.h"),
            "// Code generated by fixture; DO NOT EDIT.\nnamespace demo { int value; }\n",
        )
        .expect("write header");
        fs::write(
            root.path().join("script.inc"),
            "# vim: set filetype=rust:\n// comment\nfn main() {}\n",
        )
        .expect("write modeline");
        fs::write(root.path().join("download"), b"%PDF-1.7\nfixture payload")
            .expect("write signature");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");

        let report = analyze_index(
            &mut index,
            AnalysisRequest {
                profile: super::super::AnalysisSet::NONE.with_code(),
                ..AnalysisRequest::default()
            },
        );
        assert_eq!(report.lines.analyzed, 2);
        assert_eq!(report.lines.binary, 1);

        let content = index.content().expect("content");
        let header = content.file(std::path::Path::new("vendor/docs/generated.h")).expect("header");
        assert_eq!(header.detection.file_type.as_str(), "cpp");
        assert_eq!(header.detection.source, crate::classify::DetectionSource::AmbiguousContent);
        assert!(header.detection.flags.generated);
        assert!(header.detection.flags.vendored);
        assert!(header.detection.flags.documentation);

        let script = content.file(std::path::Path::new("script.inc")).expect("script");
        assert_eq!(script.detection.file_type.as_str(), "rust");
        let script_code = script.code.and_then(AnalyzerOutcome::value).expect("code metrics");
        assert_eq!(script_code.comment_lines, 1);
        assert_eq!(script_code.code_lines, 2);

        let pdf = content.file(std::path::Path::new("download")).expect("pdf");
        assert_eq!(pdf.detection.file_type.as_str(), "pdf");
        assert_eq!(pdf.lines.coverage(), CoverageReason::Binary);

        let query = crate::query::Query {
            views: vec![crate::query::ViewSpec::Types],
            ..crate::query::Query::default()
        };
        let report = crate::query::report(
            &index,
            &crate::test_support::read_of(&index, query),
            std::time::UNIX_EPOCH,
            None,
        )
        .expect("report");
        let crate::query::Section::Metrics { summary, .. } = &report.sections[0] else {
            panic!("expected metric summary")
        };
        assert_eq!(summary.total.generated_files, 1);
        assert_eq!(summary.total.vendored_files, 1);
        assert_eq!(summary.total.documentation_files, 1);
        assert_eq!(
            summary.total.detection_sources.get(&crate::classify::DetectionSource::FormatSignature),
            Some(&1)
        );
        let header_row = summary.rows.iter().find(|row| row.id == "c").expect("name group");
        assert_eq!(
            header_row.detection_sources.get(&crate::classify::DetectionSource::AmbiguousContent),
            Some(&1),
            "content evidence remains visible without reassigning the .h name group"
        );
        let script_row = summary
            .rows
            .iter()
            .find(|row| row.id == "unknown:.inc")
            .expect("unresolved name group");
        assert_eq!(
            script_row.detection_sources.get(&crate::classify::DetectionSource::Modeline),
            Some(&1),
            "the modeline is evidence even though grouping follows the filename"
        );
    }

    #[test]
    fn code_profile_partitions_supported_languages_and_marks_others_unsupported() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("main.rs"), "// comment\nfn main() {} // mixed\n\n")
            .expect("write rust");
        fs::write(root.path().join("Main.hs"), "-- not claimed\nmain = pure ()\n")
            .expect("write haskell");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");

        let report = analyze_index(
            &mut index,
            AnalysisRequest {
                profile: super::super::AnalysisSet::NONE.with_code(),
                ..AnalysisRequest::default()
            },
        );

        assert_eq!(report.lines.analyzed, 2);
        assert_eq!(report.code.expect("code coverage").unsupported, 1);
        let rust = index.content().expect("content").file(std::path::Path::new("main.rs"));
        let rust = rust.expect("rust record");
        let lines = rust.lines.value().expect("line metrics");
        let metrics = rust.code.and_then(AnalyzerOutcome::value).expect("code metrics");
        assert_eq!(lines.physical_lines, 3);
        assert_eq!(metrics.code_lines, 1);
        assert_eq!(metrics.comment_lines, 1);
        assert_eq!(metrics.code_blank_lines, 1);
        assert_eq!(
            lines.physical_lines,
            metrics.code_lines + metrics.comment_lines + metrics.code_blank_lines
        );
        let haskell = index.content().expect("content").file(std::path::Path::new("Main.hs"));
        let haskell = haskell.expect("haskell record");
        assert_eq!(haskell.lines.coverage(), CoverageReason::Analyzed);
        assert_eq!(haskell.code.expect("code outcome").coverage(), CoverageReason::Unsupported);

        let query = crate::query::Query {
            views: vec![crate::query::ViewSpec::Languages],
            ..crate::query::Query::default()
        };
        let rendered = crate::query::report(
            &index,
            &crate::test_support::read_of(&index, query),
            std::time::UNIX_EPOCH,
            None,
        )
        .expect("report");
        let crate::query::Section::Metrics { summary, .. } = &rendered.sections[0] else {
            panic!("expected language metrics")
        };
        assert_eq!(summary.share_metric, crate::query::ShareMetric::CodeLines);
        assert_eq!((summary.total.share.numerator, summary.total.share.denominator), (1, 1));
        assert_eq!(summary.total.coverage.get(&CoverageReason::Unsupported), Some(&1));
    }

    #[test]
    fn unicode_boms_are_nonoperational_unsupported_encoding_outcomes_per_unit() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("little.rs"), [0xff, 0xfe, b'f', 0, b'n', 0])
            .expect("UTF-16 LE");
        fs::write(root.path().join("big.txt"), [0xfe, 0xff, 0, b'w']).expect("UTF-16 BE");
        fs::write(root.path().join("wide"), [0, 0, 0xfe, 0xff, 0, 0, 0, b'w']).expect("UTF-32 BE");
        fs::write(root.path().join("notes.md"), b"ordinary words\n").expect("UTF-8");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");

        let report = analyze_index(
            &mut index,
            AnalysisRequest { profile: AnalysisSet::ALL, ..AnalysisRequest::default() },
        );

        assert!(report.is_complete(), "unsupported encodings are not operational failures");
        assert_eq!(report.lines.unsupported_encoding, 3);
        assert_eq!(report.code.expect("code coverage").unsupported_encoding, 3);
        assert_eq!(report.words.expect("word coverage").unsupported_encoding, 3);
        assert_eq!(report.lines.binary, 0);
        assert_eq!(report.lines.invalid_utf8, 0);
        let query = crate::query::Query {
            views: vec![crate::query::ViewSpec::Types],
            ..crate::query::Query::default()
        };
        let rendered = crate::query::report(
            &index,
            &crate::test_support::read_of(&index, query),
            std::time::UNIX_EPOCH,
            None,
        )
        .expect("report");
        for format in [crate::report_format::Format::Json, crate::report_format::Format::Yaml] {
            let output = crate::report_format::render(&rendered, format, false)
                .expect("compatible report format");
            let total = match format {
                crate::report_format::Format::Json => {
                    output.split("\"rows\":").next().expect("metrics total")
                }
                crate::report_format::Format::Yaml => {
                    output.split("\n      rows:").next().expect("metrics total")
                }
                _ => unreachable!("only machine document formats are tested"),
            };
            assert_eq!(
                total.matches("unsupported_encoding").count(),
                3,
                "each requested analyzer unit has its own total coverage map: {output}"
            );
        }
        let text =
            crate::report_format::render(&rendered, crate::report_format::Format::Text, false)
                .expect("compatible report format");
        // A grouped row stacks each measure on a line of its own below the file count.
        let measures = text.lines().map(str::trim_start).collect::<Vec<_>>();
        assert!(
            measures.windows(2).any(|pair| {
                pair[0] == "1 lines (1 nonblank, 0 blank)" && pair[1].starts_with("2 words")
            }),
            "unsupported code coverage cannot turn prose lines into a zero code partition: {text}"
        );
        let content = index.content().expect("content");
        for path in ["little.rs", "big.txt", "wide"] {
            let record = content.file(Path::new(path)).expect("encoding record");
            assert_eq!(record.lines.coverage(), CoverageReason::UnsupportedEncoding);
            assert_eq!(
                record.code.expect("code outcome").coverage(),
                CoverageReason::UnsupportedEncoding
            );
            assert_eq!(
                record.words.expect("word outcome").coverage(),
                CoverageReason::UnsupportedEncoding
            );
            assert!(record.error.is_none());
        }
        assert_eq!(
            content
                .file(Path::new("notes.md"))
                .expect("markdown record")
                .code
                .expect("code outcome")
                .coverage(),
            CoverageReason::Unsupported,
            "an unsupported analyzer remains distinct from an unsupported encoding"
        );
    }

    #[test]
    fn unsupported_encoding_boms_are_recognized_from_progressive_prefixes() {
        for (bom, recognized_at) in [
            (&[0xff, 0xfe][..], 2_usize),
            (&[0xfe, 0xff][..], 2_usize),
            (&[0xff, 0xfe, 0, 0][..], 2_usize),
            (&[0, 0, 0xfe, 0xff][..], 4_usize),
        ] {
            for length in 0..=bom.len() {
                assert_eq!(
                    has_unsupported_encoding_bom(&bom[..length]),
                    length >= recognized_at,
                    "{length} byte prefix of {bom:?}"
                );
            }
        }
        assert!(!has_unsupported_encoding_bom(&[0xef, 0xbb, 0xbf, b'x']));
    }

    #[test]
    fn document_profile_uses_visible_markdown_and_logical_plain_text() {
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(
            root.path().join("guide.md"),
            "# Read [the label](https://example.test)\n\n`hidden code` 中文\n",
        )
        .expect("write markdown");
        fs::write(root.path().join("notes.txt"), "oneverylongtoken\n\nplain words\n")
            .expect("write text");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");

        let report = analyze_index(
            &mut index,
            AnalysisRequest {
                profile: super::super::AnalysisSet::NONE.with_words(),
                ..AnalysisRequest::default()
            },
        );
        assert!(report.is_complete());

        let query = crate::query::Query {
            views: vec![crate::query::ViewSpec::Documents],
            ..crate::query::Query::default()
        };
        let rendered = crate::query::report(
            &index,
            &crate::test_support::read_of(&index, query),
            std::time::UNIX_EPOCH,
            None,
        )
        .expect("report");
        let crate::query::Section::Metrics { summary, .. } = &rendered.sections[0] else {
            panic!("expected document metrics")
        };
        assert_eq!(summary.share_metric, crate::query::ShareMetric::DocumentWords);
        let rows =
            summary.rows.iter().map(|row| (row.id.as_str(), row)).collect::<BTreeMap<_, _>>();
        let markdown = rows["markdown"];
        assert!(markdown.metrics.raw_words > markdown.metrics.visible_words);
        assert_eq!(markdown.metrics.visible_words, Some(4));
        assert_eq!(markdown.metrics.paragraphs, Some(2));
        let text = rows["text"];
        assert!(text.metrics.logical_words > text.metrics.raw_words);
        assert_eq!(crate::query::document_words(&summary.total), Some(7));
    }

    #[test]
    fn document_word_shares_sum_to_their_denominator_when_pooling_is_not_additive() {
        // Ordinary prose counts its tokens; ten 30-character tokens are clamped up to
        // characters / 6. Pooled, the long tokens pull the whole section into the
        // characters / 6 regime, so the total's own document words (142) are below the
        // rows' sum (125 + 50). Dividing by that total gave 88.0% + 35.2% (fdu-ij5n).
        let root = tempfile::tempdir().expect("tempdir");
        fs::write(root.path().join("guide.md"), "This prose has four words. ".repeat(25))
            .expect("write markdown");
        fs::write(root.path().join("tokens.txt"), "abcdefghijklmnopqrstuvwxyz0123 ".repeat(10))
            .expect("write text");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        analyze_index(
            &mut index,
            AnalysisRequest {
                profile: super::super::AnalysisSet::NONE.with_words(),
                ..AnalysisRequest::default()
            },
        );
        let query = crate::query::Query {
            views: vec![crate::query::ViewSpec::Documents],
            ..crate::query::Query::default()
        };
        let rendered = crate::query::report(
            &index,
            &crate::test_support::read_of(&index, query),
            std::time::UNIX_EPOCH,
            None,
        )
        .expect("report");
        let crate::query::Section::Metrics { summary, .. } = &rendered.sections[0] else {
            panic!("expected document metrics")
        };
        assert_eq!(summary.share_metric, crate::query::ShareMetric::DocumentWords);
        assert_eq!((summary.rows.len(), summary.total_rows, summary.share_omitted), (2, 2, 0));
        let words = summary
            .rows
            .iter()
            .map(|row| (row.id.as_str(), crate::query::document_words(row)))
            .collect::<Vec<_>>();
        assert_eq!(words, [("markdown", Some(125)), ("text", Some(50))]);
        assert_eq!(
            crate::query::document_words(&summary.total),
            Some(142),
            "the fixture must keep the pooled total below the rows' sum to test anything"
        );

        let denominator = summary.total.share.denominator;
        assert_eq!((summary.total.share.numerator, denominator), (175, 175));
        for row in &summary.rows {
            assert_eq!(row.share.denominator, denominator, "{} shares one denominator", row.id);
            assert_eq!(
                Some(row.share.numerator),
                crate::query::document_words(row),
                "{} divides the words it shows",
                row.id
            );
        }
        let numerators =
            summary.rows.iter().map(|row| row.share.numerator).fold(0_u64, u64::saturating_add);
        assert_eq!(numerators, denominator, "unbounded rows partition the denominator");

        let text =
            crate::report_format::render(&rendered, crate::report_format::Format::Text, false)
                .expect("compatible report format");
        assert!(text.contains("71.4%") && text.contains("28.6%"), "{text}");
    }

    #[test]
    fn an_empty_analysis_still_retains_the_requested_identity() {
        let root = tempfile::tempdir().expect("tempdir");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        let request = AnalysisRequest {
            profile: super::super::AnalysisSet::NONE.with_lines(),
            ..AnalysisRequest::default()
        };

        let analysis = analyze_index(&mut index, request);

        assert_eq!(analysis.candidates, 0);
        let content = index.content().expect("the requested derived tier remains explicit");
        assert_eq!(content.profile(), Some(request.profile));
        assert_eq!(
            content.provenance(),
            Some(ContentProvenance::for_request(request, crate::classify::type_rule_fingerprint()))
        );
    }

    #[test]
    fn content_reports_preserve_empty_profiles_and_unavailable_shares() {
        let empty = tempfile::tempdir().expect("empty tempdir");
        let (mut empty_index, _) =
            crate::scan::scan_into_index(empty.path(), &ScanConfig::default()).expect("scan");
        analyze_index(
            &mut empty_index,
            AnalysisRequest {
                profile: super::super::AnalysisSet::NONE.with_lines(),
                ..AnalysisRequest::default()
            },
        );
        let summary = crate::query::report(
            &empty_index,
            &crate::test_support::read_of(
                &empty_index,
                crate::query::Query {
                    views: vec![crate::query::ViewSpec::Summary],
                    ..crate::query::Query::default()
                },
            ),
            std::time::UNIX_EPOCH,
            None,
        )
        .expect("report");
        let json =
            crate::report_format::render(&summary, crate::report_format::Format::Json, false)
                .expect("compatible report format");
        assert!(json.contains("\"schema\": \"fdu.report/14\""), "{json}");
        assert!(json.contains("\"analyze\": [\"lines\"]"), "{json}");

        let unsupported = tempfile::tempdir().expect("unsupported tempdir");
        fs::write(unsupported.path().join("Main.hs"), "main = pure ()\n").expect("write");
        let (mut unsupported_index, _) =
            crate::scan::scan_into_index(unsupported.path(), &ScanConfig::default()).expect("scan");
        analyze_index(
            &mut unsupported_index,
            AnalysisRequest {
                profile: super::super::AnalysisSet::NONE.with_code(),
                ..AnalysisRequest::default()
            },
        );
        let languages = crate::query::report(
            &unsupported_index,
            &crate::test_support::read_of(
                &unsupported_index,
                crate::query::Query {
                    views: vec![crate::query::ViewSpec::Languages],
                    ..crate::query::Query::default()
                },
            ),
            std::time::UNIX_EPOCH,
            None,
        )
        .expect("report");
        let text =
            crate::report_format::render(&languages, crate::report_format::Format::Text, false)
                .expect("compatible report format");
        assert!(text.contains("—"), "an unavailable 0/0 share needs a distinct marker: {text}");
        let measures = text.lines().map(str::trim_start).collect::<Vec<_>>();
        assert!(
            measures
                .windows(2)
                .any(|pair| pair == ["1 lines (1 nonblank, 0 blank)", "1 unsupported"]),
            "unsupported code falls back to the valid line partition: {text}"
        );
        assert!(!text.contains("0.0%"), "unmeasured is not a zero percentage: {text}");
    }

    #[test]
    fn early_exit_stops_reading_large_nul_and_invalid_utf8_files_after_first_chunk() {
        let dir = tempfile::tempdir().expect("tempdir");
        // Write >256 KiB files with NUL and invalid UTF-8 in the first chunk; early exit
        // must classify them accurately without reading the remaining tail.
        let mut nul_payload = vec![b'a'; READ_CHUNK_BYTES * 4];
        nul_payload[100] = 0;
        std::fs::write(dir.path().join("big_nul.txt"), &nul_payload).expect("write nul");

        let mut invalid_payload = vec![b'b'; READ_CHUNK_BYTES * 4];
        invalid_payload[100] = 0xff;
        std::fs::write(dir.path().join("big_bad.txt"), &invalid_payload).expect("write invalid");

        let mut unknown_shebang = b"#!/usr/bin/env python3\n".to_vec();
        unknown_shebang.resize(READ_CHUNK_BYTES * 4, b'x');
        // Place NUL after the 16 KiB classification prefix (still inside the first 64 KiB chunk)
        // so prefix detection resolves Python while BasicAccumulator still early-exits on chunk 1.
        unknown_shebang[CLASSIFICATION_PREFIX_BYTES + 100] = 0;
        std::fs::write(dir.path().join("unknown_script"), &unknown_shebang)
            .expect("write unknown shebang");

        let (mut index, _) =
            crate::scan::scan_into_index(dir.path(), &crate::ScanConfig::default()).expect("scan");
        let report =
            analyze_index(&mut index, AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 });
        // Each file stops after a single 64 KiB read (192 KiB total instead of 768 KiB).
        assert_eq!(report.bytes_read, (READ_CHUNK_BYTES * 3) as u64);
        let content = index.content().expect("content");
        let nul_record = content
            .records()
            .find(|(path, _)| *path == Path::new("big_nul.txt"))
            .expect("nul record")
            .1;
        let bad_record = content
            .records()
            .find(|(path, _)| *path == Path::new("big_bad.txt"))
            .expect("invalid record")
            .1;
        let unknown_record = content
            .records()
            .find(|(path, _)| *path == Path::new("unknown_script"))
            .expect("unknown record")
            .1;
        assert_eq!(nul_record.lines, AnalyzerOutcome::unavailable(CoverageReason::Binary));
        assert_eq!(bad_record.lines, AnalyzerOutcome::unavailable(CoverageReason::InvalidUtf8));
        assert_eq!(unknown_record.detection.file_type.as_str(), "python");
        assert_eq!(unknown_record.lines, AnalyzerOutcome::unavailable(CoverageReason::Binary));
        assert_eq!(unknown_record.code, Some(AnalyzerOutcome::unavailable(CoverageReason::Binary)));
    }

    #[test]
    fn read_verified_source_into_enforces_binary_bom_nul_utf8_empty_and_limit_checks() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("ok.rs"), b"pub fn hi() {}\n").expect("write ok");
        std::fs::write(dir.path().join("empty.rs"), b"").expect("write empty");
        std::fs::write(dir.path().join("big.rs"), vec![b'a'; 64]).expect("write big");
        std::fs::write(dir.path().join("bom.rs"), [0xff, 0xfe, b'a', 0]).expect("write bom");
        std::fs::write(dir.path().join("nul.rs"), b"fn a() {\x00}\n").expect("write nul");
        std::fs::write(dir.path().join("bad.rs"), [0xff, 0xfe]).expect("write bad");
        std::fs::write(dir.path().join("invalid_utf8.rs"), [0x80, 0x81, b'\n'])
            .expect("write invalid utf8");
        std::fs::write(dir.path().join("bin.png"), b"plain utf8 bytes in binary type\n")
            .expect("write bin");

        let (index, _) =
            crate::scan::scan_into_index(dir.path(), &crate::ScanConfig::default()).expect("scan");
        let types = index.types();
        let mut buf = Vec::new();

        let candidate_for = |name: &str| {
            let id = index.lookup(Path::new(name)).expect("entry exists");
            index.graph_source_candidate(id, Path::new(name)).expect("candidate")
        };

        let (res, _) = read_verified_source_into(types, &candidate_for("ok.rs"), 32, &mut buf);
        assert_eq!(res, Ok(()));
        assert_eq!(buf, b"pub fn hi() {}\n");

        let (res, _) = read_verified_source_into(types, &candidate_for("empty.rs"), 32, &mut buf);
        assert_eq!(res, Ok(()));
        assert_eq!(buf, b"");

        let (res, _) = read_verified_source_into(types, &candidate_for("big.rs"), 32, &mut buf);
        assert_eq!(res, Err(VerifiedSourceRefusal::ByteLimit));

        let (res, _) = read_verified_source_into(types, &candidate_for("bom.rs"), 32, &mut buf);
        assert_eq!(
            res,
            Err(VerifiedSourceRefusal::Unavailable(CoverageReason::UnsupportedEncoding))
        );

        let (res, _) = read_verified_source_into(types, &candidate_for("nul.rs"), 32, &mut buf);
        assert_eq!(res, Err(VerifiedSourceRefusal::Unavailable(CoverageReason::Binary)));

        let (res, _) =
            read_verified_source_into(types, &candidate_for("invalid_utf8.rs"), 32, &mut buf);
        assert_eq!(res, Err(VerifiedSourceRefusal::Unavailable(CoverageReason::InvalidUtf8)));

        let (res, _) = read_verified_source_into(types, &candidate_for("bin.png"), 64, &mut buf);
        assert_eq!(res, Err(VerifiedSourceRefusal::Unavailable(CoverageReason::Binary)));
        assert_eq!(buf, b"", "refused reads must leave caller buffer empty");

        // Mutating file after capture triggers TOCTOU ChangedDuringRead.
        let stale_candidate = candidate_for("ok.rs");
        std::fs::write(dir.path().join("ok.rs"), b"pub fn changed_longer() {}\n")
            .expect("mutate ok.rs");
        let (res, _) = read_verified_source_into(types, &stale_candidate, 64, &mut buf);
        assert_eq!(res, Err(VerifiedSourceRefusal::Unavailable(CoverageReason::ChangedDuringRead)));
    }
}
