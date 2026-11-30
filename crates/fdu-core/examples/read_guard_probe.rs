//! Repository-only probe: what a walking read costs every other caller of an opened root.
//!
//! The measurements in `plan-2026-11-30-fdu-pinned-reads.md` come from this probe. It
//! opens ROOT with observation off, waits for discovery to finish, and runs five phases:
//!
//! - `idle`: a writer appends one byte to a probe file and refreshes it every
//!   `--commit-ms`, while a looker reads a `Lookup` of the file every `--lookup-ms`.
//! - `walk`: the same, while a walker loops the `--shape` read.
//! - `burst-idle` and `burst-walk`: the writer commits as fast as it can, without and
//!   with the walker.
//! - `cheap`: an unfiltered summary report, which reads only maintained state, and an
//!   unfiltered tree one level deep, which is charged as a walk but reads only maintained
//!   roll-ups for its few rows, each timed alone, so what a read pays before it walks shows
//!   on its own.
//! - `solo`: the walker alone, with nothing else reading or writing, so the walk's own
//!   cost shows apart from what the other threads take from it.
//!
//! The probe file, `zz-read-guard-probe.txt` at ROOT, is the only thing it writes, and it
//! creates it, so the probe never changes a file it did not create. Run it on a copy
//! (`cp -al`) of a shared corpus anyway, since the file adds an entry to the tree.
//!
//! Live heap bytes come from a counting allocator: the bytes every allocation still held
//! asked for, which counts a vector's spare capacity where resident memory would not.
//! Where the kernel reports it (`/proc/thread-self/schedstat` on Linux), each walk also
//! records its thread's time on a CPU and waiting in a run queue, so a walk that took
//! longer because other threads had the CPU reads apart from one that did more work.
//!
//! `--walks N` runs only N walks after discovery and exits, so an instruction counter
//! (`valgrind --tool=callgrind --toggle-collect='*report_projection*'`) sees the walks
//! alone.
//!
//! Usage: `read_guard_probe ROOT [--seconds S] [--shape nav|recent|tree] [--commit-ms N]
//! [--lookup-ms N] [--walks N]`

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use fdu_core::query::{
    Bound, Delivery, IgnoredEntries, Pattern, Query, Selection, ShareThreshold, SizeMetric,
    TimeBasis, TimeWindow, ViewSpec,
};
use fdu_core::{
    CachePolicy, Coverage, EntryKind, LifecyclePhase, OpenOptions, OpenedIndex, ProjectionResult,
    ReadProjection, ReadRequest, ReportRequest,
};

/// Bytes every live allocation asked for, and the most they have reached since a reset.
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// The system allocator, counting live bytes.
struct LiveBytes;

fn grew(bytes: usize) {
    let live = LIVE.fetch_add(bytes, Ordering::Relaxed).saturating_add(bytes);
    PEAK.fetch_max(live, Ordering::Relaxed);
}

fn shrank(bytes: usize) {
    LIVE.fetch_sub(bytes, Ordering::Relaxed);
}

// Measurement scaffolding, kept out of the library so the engine stays free of unsafe
// code: counting live bytes needs a global allocator.
#[allow(unsafe_code)]
// SAFETY: every method forwards its request to the system allocator unchanged, and the
// counters are relaxed atomics, which neither allocate, lock, nor unwind.
unsafe impl GlobalAlloc for LiveBytes {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc` is passed through unchanged.
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            grew(layout.size());
        }
        pointer
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc_zeroed` is passed through unchanged.
        let pointer = unsafe { System.alloc_zeroed(layout) };
        if !pointer.is_null() {
            grew(layout.size());
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract for `dealloc` is passed through unchanged.
        unsafe { System.dealloc(pointer, layout) };
        shrank(layout.size());
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller's contract for `realloc` is passed through unchanged.
        let moved = unsafe { System.realloc(pointer, layout, size) };
        if !moved.is_null() {
            if size >= layout.size() {
                grew(size - layout.size());
            } else {
                shrank(layout.size() - size);
            }
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: LiveBytes = LiveBytes;

const PROBE_FILE: &str = "zz-read-guard-probe.txt";

/// Windows the navigation shape counts files in, in seconds before now.
const WINDOWS: [i64; 5] = [3_600, 86_400, 604_800, 2_592_000, 31_536_000];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// The bundle a navigation screen reads at once: summary, extensions, and types; types
    /// without ignored files; the oldest file; and five windowed file counts.
    Nav,
    /// Fifty newest files outside ignored folders, and fifty inside them.
    Recent,
    /// A tree of Python files two levels deep.
    Tree,
}

struct Arguments {
    root: PathBuf,
    seconds: f64,
    shape: Shape,
    commit_every: Duration,
    lookup_every: Duration,
    walks: Option<u64>,
}

impl Arguments {
    fn parse() -> Result<Self, String> {
        let mut arguments = std::env::args_os().skip(1);
        let root = PathBuf::from(arguments.next().ok_or("usage: read_guard_probe ROOT ...")?);
        let mut parsed = Self {
            root,
            seconds: 8.0,
            shape: Shape::Nav,
            commit_every: Duration::from_millis(20),
            lookup_every: Duration::from_millis(5),
            walks: None,
        };
        while let Some(flag) = arguments.next() {
            let value = arguments
                .next()
                .and_then(|value| value.into_string().ok())
                .ok_or_else(|| format!("{} needs a value", flag.to_string_lossy()))?;
            let number = || value.parse::<u64>().map_err(|error| format!("{value}: {error}"));
            match flag.to_str() {
                Some("--seconds") => {
                    parsed.seconds = value.parse().map_err(|error| format!("{value}: {error}"))?;
                }
                Some("--shape") => {
                    parsed.shape = match value.as_str() {
                        "nav" => Shape::Nav,
                        "recent" => Shape::Recent,
                        "tree" => Shape::Tree,
                        other => return Err(format!("unknown shape {other}")),
                    };
                }
                Some("--commit-ms") => parsed.commit_every = Duration::from_millis(number()?),
                Some("--lookup-ms") => parsed.lookup_every = Duration::from_millis(number()?),
                Some("--walks") => parsed.walks = Some(number()?),
                _ => return Err(format!("unknown flag {}", flag.to_string_lossy())),
            }
        }
        Ok(parsed)
    }
}

fn nanos(time: SystemTime) -> i64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_nanos()).ok())
        .unwrap_or(0)
}

fn report(views: Vec<ViewSpec>, selection: Selection, now: SystemTime) -> ReadProjection {
    ReadProjection::Report(ReportRequest {
        query: Query { views, selection, ..Query::default() },
        now,
        max_work: fdu_core::MAX_PAGE_WORK,
    })
}

fn walking_read(shape: Shape, now: SystemTime) -> Vec<ReadProjection> {
    match shape {
        Shape::Nav => {
            let base = Selection {
                size: SizeMetric::Apparent,
                time: TimeBasis::Modified,
                ..Selection::default()
            };
            let all = Selection {
                limit: Some(Bound::All),
                min_share: ShareThreshold::parse("0%"),
                ..base.clone()
            };
            let mut projections = vec![
                report(
                    vec![ViewSpec::Summary, ViewSpec::Extensions, ViewSpec::Types],
                    all.clone(),
                    now,
                ),
                report(
                    vec![ViewSpec::Types],
                    Selection { ignored: IgnoredEntries::Exclude, ..all },
                    now,
                ),
                report(
                    vec![ViewSpec::Recent],
                    Selection {
                        limit: Some(Bound::Limit(1)),
                        reverse: true,
                        kinds: vec![EntryKind::File],
                        ..base.clone()
                    },
                    now,
                ),
            ];
            for seconds in WINDOWS {
                let since = nanos(now).saturating_sub(seconds.saturating_mul(1_000_000_000));
                projections.push(report(
                    vec![ViewSpec::Summary],
                    Selection {
                        window: TimeWindow { since: Some(since), before: None },
                        kinds: vec![EntryKind::File],
                        ..base.clone()
                    },
                    now,
                ));
            }
            projections
        }
        Shape::Recent => [IgnoredEntries::Exclude, IgnoredEntries::Only]
            .into_iter()
            .map(|ignored| {
                report(
                    vec![ViewSpec::Recent],
                    Selection { limit: Some(Bound::Limit(50)), ignored, ..Selection::default() },
                    now,
                )
            })
            .collect(),
        Shape::Tree => vec![report(
            vec![ViewSpec::Tree],
            Selection {
                include: vec![Pattern::parse("*.py").expect("a valid pattern")],
                depth: Some(Bound::Limit(2)),
                ..Selection::default()
            },
            now,
        )],
    }
}

/// This thread's time on a CPU and waiting in a run queue, where the kernel reports them.
fn thread_cpu() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    let mut fields = text.split_whitespace().map(str::parse::<u64>);
    Some((fields.next()?.ok()?, fields.next()?.ok()?))
}

/// One walking read: its wall time, and its thread's CPU and run-queue time.
struct Walk {
    wall: Duration,
    cpu: Option<(Duration, Duration)>,
}

fn walk(opened: &OpenedIndex, shape: Shape) -> Walk {
    let before = thread_cpu();
    let wall = read(opened, walking_read(shape, SystemTime::now()));
    let after = thread_cpu();
    let cpu = before.zip(after).map(|((run, queued), (run_after, queued_after))| {
        (
            Duration::from_nanos(run_after.saturating_sub(run)),
            Duration::from_nanos(queued_after.saturating_sub(queued)),
        )
    });
    Walk { wall, cpu }
}

fn walks_summary(label: &str, walks: &[Walk]) -> String {
    let wall = summary(&format!("{label} read"), walks.iter().map(|walk| walk.wall).collect());
    let cpu: Vec<_> = walks.iter().filter_map(|walk| walk.cpu).collect();
    if cpu.len() < walks.len() || cpu.is_empty() {
        return wall;
    }
    format!(
        "{wall} | {} | {}",
        summary("on-cpu", cpu.iter().map(|(run, _)| *run).collect()),
        summary("run-queue", cpu.iter().map(|(_, queued)| *queued).collect()),
    )
}

fn cheap_read(now: SystemTime) -> Vec<ReadProjection> {
    vec![report(vec![ViewSpec::Summary], Selection::default(), now)]
}

fn shallow_tree(now: SystemTime) -> Vec<ReadProjection> {
    vec![report(
        vec![ViewSpec::Tree],
        Selection { depth: Some(Bound::Limit(1)), ..Selection::default() },
        now,
    )]
}

/// Read, failing the probe on an error or a refused or limited report.
fn read(opened: &OpenedIndex, projections: Vec<ReadProjection>) -> Duration {
    let started = Instant::now();
    let response = opened.read(ReadRequest { projections, expected: None }).expect("read");
    let elapsed = started.elapsed();
    for result in &response.results {
        assert!(
            matches!(result, ProjectionResult::Report(_) | ProjectionResult::Lookup(_)),
            "every projection answers: {result:?}"
        );
    }
    elapsed
}

fn commit(opened: &OpenedIndex, root: &Path) -> Duration {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(root.join(PROBE_FILE))
        .expect("open the probe file");
    file.write_all(b"z").expect("append to the probe file");
    drop(file);
    let started = Instant::now();
    let refreshed = opened.refresh(&[PathBuf::from(PROBE_FILE)]).expect("refresh");
    let elapsed = started.elapsed();
    assert!(refreshed.rejected.is_empty(), "the probe file refreshes: {refreshed:?}");
    elapsed
}

fn lookup(opened: &OpenedIndex) -> Duration {
    read(opened, vec![ReadProjection::Lookup { path: PathBuf::from(PROBE_FILE) }])
}

/// Durations, summarized as a distribution.
fn summary(label: &str, mut samples: Vec<Duration>) -> String {
    if samples.is_empty() {
        return format!("{label} n=0");
    }
    samples.sort();
    // The sample at a share of the sorted run, in thousandths, rounded to the nearest.
    let at = |per_mille: usize| {
        let position = ((samples.len() - 1) * per_mille + 500) / 1_000;
        samples[position].as_secs_f64() * 1_000.0
    };
    format!(
        "{label} n={} median={:.3} p95={:.3} p99={:.3} max={:.3} ms",
        samples.len(),
        at(500),
        at(950),
        at(990),
        at(1_000),
    )
}

fn megabytes(bytes: usize) -> String {
    format!("{}.{}", bytes / 1_000_000, bytes % 1_000_000 / 100_000)
}

struct Phase {
    walks: Vec<Walk>,
    commits: Vec<Duration>,
    lookups: Vec<Duration>,
    elapsed: Duration,
    peak_growth: usize,
}

fn phase(
    opened: &OpenedIndex,
    arguments: &Arguments,
    walker: bool,
    burst: bool,
    seconds: f64,
) -> Phase {
    let stop = AtomicBool::new(false);
    let started_live = LIVE.load(Ordering::Relaxed);
    PEAK.store(started_live, Ordering::Relaxed);
    let started = Instant::now();
    let (walks, commits, lookups) = std::thread::scope(|scope| {
        let walks = scope.spawn(|| {
            let mut walks = Vec::new();
            while walker && !stop.load(Ordering::Relaxed) {
                walks.push(walk(opened, arguments.shape));
            }
            walks
        });
        let commits = scope.spawn(|| {
            let mut commits = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                commits.push(commit(opened, &arguments.root));
                if !burst {
                    std::thread::sleep(arguments.commit_every);
                }
            }
            commits
        });
        let lookups = scope.spawn(|| {
            let mut lookups = Vec::new();
            while !burst && !stop.load(Ordering::Relaxed) {
                lookups.push(lookup(opened));
                std::thread::sleep(arguments.lookup_every);
            }
            lookups
        });
        std::thread::sleep(Duration::from_secs_f64(seconds));
        stop.store(true, Ordering::Relaxed);
        (
            walks.join().expect("walker"),
            commits.join().expect("writer"),
            lookups.join().expect("looker"),
        )
    });
    Phase {
        walks,
        commits,
        lookups,
        elapsed: started.elapsed(),
        peak_growth: PEAK.load(Ordering::Relaxed).saturating_sub(started_live),
    }
}

fn settle(opened: &OpenedIndex) -> u64 {
    loop {
        let response = opened
            .read(ReadRequest { projections: vec![ReadProjection::Diagnostics], expected: None })
            .expect("read state");
        let settled = matches!(
            response.state.phase,
            LifecyclePhase::Ready | LifecyclePhase::Watching | LifecyclePhase::Stopped
        );
        if settled {
            assert_eq!(response.state.coverage, Coverage::Complete, "discovery completed");
            let Some(ProjectionResult::Diagnostics(diagnostics)) = response.results.first() else {
                panic!("diagnostics answer");
            };
            return diagnostics.entries;
        }
        assert_ne!(response.state.phase, LifecyclePhase::Failed, "discovery failed");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn main() -> ExitCode {
    let arguments = match Arguments::parse() {
        Ok(arguments) => arguments,
        Err(error) => {
            eprintln!("read_guard_probe: {error}");
            return ExitCode::from(1);
        }
    };
    let probe = arguments.root.join(PROBE_FILE);
    if !probe.exists() {
        std::fs::write(&probe, b"x").expect("create the probe file");
    }
    let before_open = LIVE.load(Ordering::Relaxed);
    let started = Instant::now();
    let options = OpenOptions::default();
    let plan = options
        .plan(&arguments.root, &Delivery::new(CachePolicy::Off, None))
        .expect("plan an opened root");
    let opened = OpenedIndex::open(&plan, options).expect("open");
    let entries = settle(&opened);
    let settled = started.elapsed();
    let held = LIVE.load(Ordering::Relaxed).saturating_sub(before_open);
    println!(
        "root {} entries {entries} shape {:?} projections {} phase {:.1}s",
        arguments.root.display(),
        arguments.shape,
        walking_read(arguments.shape, SystemTime::now()).len(),
        arguments.seconds,
    );
    println!(
        "settled {:.2}s live heap {} MB ({} B/entry)",
        settled.as_secs_f64(),
        megabytes(held),
        u64::try_from(held).unwrap_or(u64::MAX) / entries.max(1),
    );

    if let Some(walks) = arguments.walks {
        let walked: Vec<Walk> = (0..walks).map(|_| walk(&opened, arguments.shape)).collect();
        println!("{}", walks_summary("walks", &walked));
        opened.close().expect("close");
        return ExitCode::SUCCESS;
    }
    let cheap: Vec<Duration> =
        (0..2_000).map(|_| read(&opened, cheap_read(SystemTime::now()))).collect();
    println!("{}", summary("cheap summary report:", cheap));
    let shallow: Vec<Duration> =
        (0..2_000).map(|_| read(&opened, shallow_tree(SystemTime::now()))).collect();
    println!("{}", summary("cheap shallow tree report:", shallow));
    let solo_started = Instant::now();
    let mut solo = Vec::new();
    while solo.len() < 3 || solo_started.elapsed().as_secs_f64() < arguments.seconds {
        solo.push(walk(&opened, arguments.shape));
    }
    println!("{}", walks_summary("solo ", &solo));

    let idle = phase(&opened, &arguments, false, false, arguments.seconds);
    println!("idle  {} | {}", summary("commit", idle.commits), summary("lookup", idle.lookups));
    let walking = phase(&opened, &arguments, true, false, arguments.seconds);
    println!("{}", walks_summary("walk ", &walking.walks));
    println!(
        "walk  {} | {}",
        summary("commit", walking.commits),
        summary("lookup", walking.lookups)
    );
    println!("walk  live heap peak +{} MB over its start", megabytes(walking.peak_growth));
    let burst_seconds = arguments.seconds / 2.0;
    let burst_idle = phase(&opened, &arguments, false, true, burst_seconds);
    let burst_walk = phase(&opened, &arguments, true, true, burst_seconds);
    // Commits per second, and the walk's slowdown of them in tenths.
    let rate = |phase: &Phase| {
        let commits = u128::try_from(phase.commits.len()).unwrap_or(u128::MAX);
        commits * 1_000 / phase.elapsed.as_millis().max(1)
    };
    let slowdown = rate(&burst_idle) * 10 / rate(&burst_walk).max(1);
    println!(
        "burst commits/s idle {} walk {} (slowdown {}.{}x); walk reads n={}",
        rate(&burst_idle),
        rate(&burst_walk),
        slowdown / 10,
        slowdown % 10,
        burst_walk.walks.len(),
    );
    println!("{}", walks_summary("burst", &burst_walk.walks));
    println!("burst live heap peak +{} MB over its start", megabytes(burst_walk.peak_growth));
    opened.close().expect("close");
    ExitCode::SUCCESS
}
