//! Deterministic structural guards for one-shot and progressive index construction.
//!
//! This is a separate test binary so its counting allocator observes no concurrent test
//! traffic. Allocation growth is measured between two fixture sizes, which cancels
//! platform-specific fixed costs while constraining per-entry ownership without a
//! shared-runner timing threshold.

fn open_planned(root: &std::path::Path, options: OpenOptions) -> fdu_core::Result<OpenedIndex> {
    let mut delivery = fdu_core::query::Delivery::new(fdu_core::CachePolicy::Off, None);
    delivery.batch_size = options.batch_size;
    let plan = options.plan(root, &delivery)?;
    OpenedIndex::open(&plan, options)
}

use std::fs;
use std::path::Path;
use std::time::Duration;

use fdu_core::counters::Counts;
use fdu_core::scan::{ScanConfig, scan_into_index};
use fdu_core::{
    ChangeOutcome, ChangeRequest, Clock, EngineVersion, LifecyclePhase, OpenOptions, OpenedIndex,
    ReadRequest,
};

#[global_allocator]
static ALLOCATOR: fdu_core::counters::alloc::CountingAlloc<std::alloc::System> =
    fdu_core::counters::system_allocator();

const SMALL_DIRECTORY_COUNT: u64 = 32;
const LARGE_DIRECTORY_COUNT: u64 = 64;
const FILES_PER_DIRECTORY: u64 = 64;

// Directory enumeration and fresh metadata use different native ownership on each
// supported platform. These are measured *slopes*, not total-allocation allowances.
// Compact detached storage lowers macOS from 7.x to 5.13 allocations per added entry;
// the Linux and Windows ceilings subtract the same two removed representation
// allocations from their last measured 8.26 and 14.33 slopes. These are upper bounds:
// a lower slope is an improvement, not a reason for the test to fail. Tighten a ceiling
// only after measuring a new baseline on the corresponding platform.
#[cfg(target_os = "macos")]
const DETACHED_ALLOCATIONS_PER_ADDED_ENTRY: u64 = 6;
#[cfg(target_os = "linux")]
const DETACHED_ALLOCATIONS_PER_ADDED_ENTRY: u64 = 7;
#[cfg(target_os = "windows")]
const DETACHED_ALLOCATIONS_PER_ADDED_ENTRY: u64 = 13;
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
const DETACHED_ALLOCATIONS_PER_ADDED_ENTRY: u64 = 7;

// Progressive discovery keeps keyed child topology but still benefits from inline arena
// entries: macOS falls from 25.x to 24.24 allocations per added entry. The Linux and
// Windows ceilings remove the same one arena allocation from their last measured 26.29
// and 34.43 slopes. Lower allocation counts remain valid here too.
//
// A ceiling has to stay within one allocation per entry of the measured slope, or it
// stops rejecting the regression it exists to reject. Linux sat at 26 against a measured
// 24.331 — 1.669 of headroom — so inserting one heap allocation per admitted entry in
// `prepare_walk_entry` moved the slope to 25.33 and still passed. The slope had improved
// past the value the ceiling was derived from, and nothing said so. Re-measure and
// re-tighten when a route gets faster, because the slack is where a regression hides.
//
// The rule is not asserted yet, and the reason is narrower than "the other platforms
// are unknown". macOS 24.24 was measured, and against its ceiling of 25 it is already
// tight at 0.76. Windows is the derived one: 34 comes from a predicted 33.43, and Linux
// is the precedent for a derived ceiling drifting loose once the route got faster than
// the prediction, so the same hole may well be open there. What is missing is a
// measurement on Windows, not an argument: CI runs this exact test on macos-latest and
// windows-latest, so both slopes are an eprintln and --nocapture away. fdu-hb2t tracks
// taking them and then asserting the rule here.
//
// The fallback below stays at 26 deliberately. No CI platform reaches it, and tightening
// a ceiling on a platform nobody has measured would fail a port for the wrong reason.
#[cfg(target_os = "macos")]
const OPENED_ALLOCATIONS_PER_ADDED_ENTRY: u64 = 25;
#[cfg(target_os = "linux")]
const OPENED_ALLOCATIONS_PER_ADDED_ENTRY: u64 = 25;
#[cfg(target_os = "windows")]
const OPENED_ALLOCATIONS_PER_ADDED_ENTRY: u64 = 34;
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
const OPENED_ALLOCATIONS_PER_ADDED_ENTRY: u64 = 26;
const OPENED_JOURNAL_CAPACITY_BYTES: usize = 4 * 1024 * 1024;

struct DisableCounters;

impl Drop for DisableCounters {
    fn drop(&mut self) {
        fdu_core::counters::enable(false);
        fdu_core::counters::reset();
    }
}

#[test]
fn construction_routes_keep_their_allocation_and_work_boundaries() {
    // Exercise the arithmetic before enabling the allocator, in the same test thread:
    // concurrent should-panic tests would contaminate the measured construction runs.
    assert_allocation_slope("one allocation saved per entry", 1_000, 1_000 + 8_591, 2_080, 6);
    assert_allocation_slope("zero growth", 1_000, 1_000, 2_080, 6);
    assert_allocation_slope("lower total", 1_000, 900, 2_080, 6);
    assert_allocation_slope("at ceiling", 1_000, 1_000 + 12_480, 2_080, 6);
    let over_ceiling = std::panic::catch_unwind(|| {
        assert_allocation_slope("over ceiling", 1_000, 1_000 + 12_481, 2_080, 6);
    });
    assert!(over_ceiling.is_err(), "the allocation ceiling must still reject regressions");

    let small = fixture(SMALL_DIRECTORY_COUNT);
    let large = fixture(LARGE_DIRECTORY_COUNT);
    let config = ScanConfig { read_controls: false, threads: Some(1), ..ScanConfig::default() };
    let _disable = DisableCounters;

    let small_entries = fixture_entries(SMALL_DIRECTORY_COUNT);
    let large_entries = fixture_entries(LARGE_DIRECTORY_COUNT);
    let added_entries = large_entries - small_entries;

    let small_detached = measure_detached(small.path(), &config, small_entries);
    let large_detached = measure_detached(large.path(), &config, large_entries);
    assert_route_is_detached(&small_detached, small_entries, 0);
    assert_route_is_detached(&large_detached, large_entries, 0);
    assert_allocation_slope(
        "detached",
        small_detached.allocs,
        large_detached.allocs,
        added_entries,
        DETACHED_ALLOCATIONS_PER_ADDED_ENTRY,
    );

    let small_opened = measure_opened(small.path(), small_entries);
    let large_opened = measure_opened(large.path(), large_entries);
    assert_route_is_opened(&small_opened, small_entries);
    assert_route_is_opened(&large_opened, large_entries);
    assert_allocation_slope(
        "opened",
        small_opened.allocs,
        large_opened.allocs,
        added_entries,
        OPENED_ALLOCATIONS_PER_ADDED_ENTRY,
    );

    // Here rather than in a test of its own: the allocator and counters are process-wide.
    assert_controlled_route_is_detached();
}

/// The controls-enabled detached route keeps the same work boundary.
///
/// Its digest-equality tests would pass just as well if that route silently went back
/// through the streaming reducer; these counters would not. Only the route is asserted:
/// an allocation ceiling for control parsing needs its own measurement on each platform.
fn assert_controlled_route_is_detached() {
    let root = fixture(SMALL_DIRECTORY_COUNT);
    // One root control ignoring a whole directory, so classification and both partitions
    // do real work on every listing.
    fs::write(root.path().join(".gitignore"), "d0/\n").expect("fixture control");
    let config = ScanConfig { read_controls: true, threads: Some(1), ..ScanConfig::default() };
    // The control file is itself a retained entry, and installing it is one accepted op.
    let entries = fixture_entries(SMALL_DIRECTORY_COUNT) + 1;

    let counts = measure_detached(root.path(), &config, entries);
    assert_route_is_detached(&counts, entries, 1);

    let (index, _report) = scan_into_index(root.path(), &config).expect("controlled scan");
    assert_eq!(
        index.is_ignored(Path::new("d0/f0.dat")).expect("control state observed"),
        Some(true)
    );
    assert_eq!(
        index.is_ignored(Path::new("d1/f0.dat")).expect("control state observed"),
        Some(false)
    );
}

fn fixture(directory_count: u64) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("construction invariant root");
    for directory in 0..directory_count {
        let directory = root.path().join(format!("d{directory}"));
        fs::create_dir(&directory).expect("fixture directory");
        for file in 0..FILES_PER_DIRECTORY {
            fs::write(directory.join(format!("f{file}.dat")), []).expect("fixture file");
        }
    }
    root
}

const fn fixture_entries(directory_count: u64) -> u64 {
    directory_count + directory_count * FILES_PER_DIRECTORY
}

fn measure_detached(root: &Path, config: &ScanConfig, expected_entries: u64) -> Counts {
    fdu_core::counters::reset();
    fdu_core::counters::enable(true);
    let (index, report) = scan_into_index(root, config).expect("detached scan");
    fdu_core::counters::flush_thread();
    let counts = fdu_core::counters::snapshot();
    fdu_core::counters::enable(false);

    assert_eq!(report.entries, expected_entries);
    assert_eq!(index.len(), expected_entries + 1);
    drop(index);
    counts
}

fn measure_opened(root: &Path, expected_entries: u64) -> Counts {
    fdu_core::counters::reset();
    fdu_core::counters::enable(true);
    let options = OpenOptions {
        journal_capacity_bytes: OPENED_JOURNAL_CAPACITY_BYTES,
        ..OpenOptions::default()
    };
    let opened = open_planned(root, options).expect("opened discovery");
    let initial = opened.read(ReadRequest::default()).expect("initial opened read");
    let mut cursor = EngineVersion { sequence: Clock::ZERO, ..initial.version };
    loop {
        let poll = opened
            .changes(ChangeRequest::new(cursor, Duration::from_secs(30)))
            .expect("opened discovery changes");
        cursor = poll.cursor;
        match poll.outcome {
            ChangeOutcome::Changes { .. } => {}
            ChangeOutcome::Idle => panic!("opened discovery did not settle"),
            ChangeOutcome::Reset { .. } => panic!("opened discovery outran the test journal"),
            _ => panic!("a commits poll returned another outcome"),
        }
        if matches!(
            poll.state.phase,
            LifecyclePhase::Ready
                | LifecyclePhase::Watching
                | LifecyclePhase::Stopped
                | LifecyclePhase::Failed
        ) {
            break;
        }
    }
    opened.close().expect("close opened discovery");
    fdu_core::counters::flush_thread();
    let counts = fdu_core::counters::snapshot();
    fdu_core::counters::enable(false);
    assert_eq!(counts.opened_accepted_ops, expected_entries);
    counts
}

fn assert_allocation_slope(
    route: &str,
    smaller: u64,
    larger: u64,
    added_entries: u64,
    allocations_per_added_entry: u64,
) {
    let growth = larger.saturating_sub(smaller);
    let limit = added_entries.saturating_mul(allocations_per_added_entry);
    assert!(
        growth <= limit,
        "{route} allocations grew by {growth} for {added_entries} entries; limit is {limit}"
    );
}

fn assert_route_is_detached(counts: &Counts, entries: u64, controls: u64) {
    assert_eq!(counts.detached_builds, 1);
    assert_eq!(counts.detached_entries, entries);
    assert_eq!(counts.baseline_batches, 1);
    assert_eq!(counts.baseline_accepted_ops, entries + controls);

    let violations = detached_guard_violations(counts);
    assert!(violations.is_empty(), "detached guard violations: {violations:?}");

    // Prove the zero-work half is active rather than a list of counters that happens to
    // read zero in the current implementation.
    let mut one_exact_consequence = *counts;
    one_exact_consequence.effect_paths = 1;
    assert!(
        detached_guard_violations(&one_exact_consequence).contains(&"exact mutation work"),
        "the zero-work guard must reject an exact consequence"
    );
}

fn assert_route_is_opened(counts: &Counts, entries: u64) {
    assert_eq!(counts.opened_accepted_ops, entries);
    let violations = opened_guard_violations(counts);
    assert!(violations.is_empty(), "opened guard violations: {violations:?}");

    let mut one_detached_build = *counts;
    one_detached_build.detached_builds = 1;
    assert!(
        opened_guard_violations(&one_detached_build).contains(&"detached builder work"),
        "the opened route guard must reject detached-builder work"
    );
}

fn detached_guard_violations(counts: &Counts) -> Vec<&'static str> {
    let mut violations = Vec::new();
    if counts.scanner_prepare_us != 0
        || counts.scanner_control_projection_us != 0
        || counts.scanner_reduce_us != 0
        || counts.ancestry_overlay_inserts != 0
        || counts.ancestry_path_comparisons != 0
        || counts.ancestry_parent_proofs != 0
    {
        violations.push("streaming preparation work");
    }
    if counts.opened_batches != 0
        || counts.public_batches != 0
        || counts.effect_paths != 0
        || counts.effect_path_bytes != 0
        || counts.impact_candidates != 0
        || counts.impact_ancestor_visits != 0
        || counts.impact_retained_dirty_paths != 0
        || counts.impact_all_dirty != 0
        || counts.journal_retained_commits != 0
        || counts.journal_cloned_commits != 0
        || counts.journal_oversized_commits != 0
        || counts.journal_dropped_commits != 0
    {
        violations.push("exact mutation work");
    }
    violations
}

fn opened_guard_violations(counts: &Counts) -> Vec<&'static str> {
    let mut violations = Vec::new();
    if counts.detached_builds != 0
        || counts.detached_entries != 0
        || counts.detached_walk_us != 0
        || counts.detached_finish_us != 0
    {
        violations.push("detached builder work");
    }
    if counts.baseline_batches != 0
        || counts.public_batches != 0
        || counts.ancestry_overlay_inserts != 0
    {
        violations.push("wrong reducer work");
    }
    violations
}
