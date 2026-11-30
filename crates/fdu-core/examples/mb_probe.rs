//! fdu-perf measurement probe (private worktree; not upstream).
//!
//! Opens one root as an `OpenedIndex`, waits for it to settle, attributes retained heap
//! to components with a live-byte counting allocator, and times the native read paths a
//! Metabrowser catalog/image/directory read uses, in pure Rust (no Python, no PyO3).
//!
//! Usage: mb_probe ROOT [--observe] [--journal BYTES] [--detached] [--repeats N]
#![allow(unsafe_code, missing_docs, clippy::pedantic)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use fdu_core::query::{EntrySelection, Selection, SizeMetric};
use fdu_core::{
    Coverage, EntryKind, LifecyclePhase, OpenOptions, OpenedIndex, PageRequest, ProjectionResult,
    ReadProjection, ReadRequest, RowShape,
};

struct Live;
static REQUESTED: AtomicUsize = AtomicUsize::new(0);
static CHUNKED: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

/// glibc malloc chunk size for a request: 8-byte header, 16-byte alignment, 32 minimum.
const fn chunk(size: usize) -> usize {
    let padded = (size + 8 + 15) & !15;
    if padded < 32 { 32 } else { padded }
}

unsafe impl GlobalAlloc for Live {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = REQUESTED.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        CHUNKED.fetch_add(chunk(layout.size()), Ordering::Relaxed);
        COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        PEAK.fetch_max(now, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        REQUESTED.fetch_sub(layout.size(), Ordering::Relaxed);
        CHUNKED.fetch_sub(chunk(layout.size()), Ordering::Relaxed);
        COUNT.fetch_sub(1, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REQUESTED.fetch_sub(layout.size(), Ordering::Relaxed);
        CHUNKED.fetch_sub(chunk(layout.size()), Ordering::Relaxed);
        let now = REQUESTED.fetch_add(new_size, Ordering::Relaxed) + new_size;
        CHUNKED.fetch_add(chunk(new_size), Ordering::Relaxed);
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        PEAK.fetch_max(now, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Live = Live;

fn live() -> (usize, usize) {
    (REQUESTED.load(Ordering::Relaxed), CHUNKED.load(Ordering::Relaxed))
}

fn rss_kib() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let grab = |key: &str| {
        text.lines()
            .find(|line| line.starts_with(key))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    };
    (grab("VmRSS:"), grab("VmHWM:"))
}

fn cpu_ms() -> f64 {
    let text = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let fields: Vec<&str> = text.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let ticks: f64 = fields.get(11).and_then(|v| v.parse().ok()).unwrap_or(0.0)
        + fields.get(12).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    ticks * 10.0
}

fn open_planned(root: &std::path::Path, options: OpenOptions) -> fdu_core::Result<OpenedIndex> {
    let mut delivery = fdu_core::query::Delivery::new(fdu_core::CachePolicy::Off, None);
    delivery.batch_size = options.batch_size;
    let plan = options.plan(root, &delivery)?;
    OpenedIndex::open(&plan, options)
}

fn timed<T>(label: &str, repeats: usize, mut run: impl FnMut() -> T) -> T {
    let mut samples = Vec::new();
    let mut allocs = 0;
    let mut out = None;
    for _ in 0..repeats {
        let before = ALLOCS.load(Ordering::Relaxed);
        let started = Instant::now();
        out = Some(run());
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
        allocs = ALLOCS.load(Ordering::Relaxed) - before;
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "time {label}: median_ms={:.3} min_ms={:.3} max_ms={:.3} n={} allocs_per_run={}",
        samples[samples.len() / 2],
        samples[0],
        samples[samples.len() - 1],
        samples.len(),
        allocs
    );
    out.unwrap()
}

fn files_selection() -> EntrySelection {
    EntrySelection {
        query: Selection {
            kinds: vec![EntryKind::File],
            size: SizeMetric::Apparent,
            ..Selection::default()
        },
        exclude_ignored: true,
        ..EntrySelection::default()
    }
}

fn chain(opened: &OpenedIndex, selection: &EntrySelection, shape: RowShape, keep: bool) -> (usize, usize) {
    let page = PageRequest { limit: 4096, max_work: 1_000_000 };
    let mut projection = ReadProjection::Flat { selection: selection.clone(), shape, page };
    let mut rows = 0;
    let mut pages = 0;
    let mut kept = Vec::new();
    loop {
        let response = opened.read(ReadRequest { projections: vec![projection], expected: None }).unwrap();
        pages += 1;
        let ProjectionResult::Flat(flat) = response.results.into_iter().next().unwrap() else {
            panic!("not flat")
        };
        rows += flat.rows.len();
        let next = flat.next;
        if keep {
            kept.push(flat.rows);
        }
        match next {
            Some(continuation) => projection = ReadProjection::Continue { continuation, page },
            None => break,
        }
    }
    (rows, pages)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = PathBuf::from(&args[0]);
    let observe = args.iter().any(|a| a == "--observe");
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let repeats: usize = value("--repeats").and_then(|v| v.parse().ok()).unwrap_or(7);
    let journal: usize = value("--journal").and_then(|v| v.parse().ok()).unwrap_or(4 * 1024 * 1024);
    println!("root={} observe={observe} journal_capacity={journal}", root.display());
    println!("baseline live={:?} rss/hwm_kib={:?}", live(), rss_kib());

    if args.iter().any(|a| a == "--detached") {
        let before = live();
        let started = Instant::now();
        let scan = fdu_core::ScanConfig::default();
        let (index, _report) = fdu_core::scan::scan_into_index(&root, &scan).unwrap();
        let after = live();
        println!(
            "detached scan_into_index: ms={:.1} live_requested={} live_chunked={} peak_requested={} live_allocs={} rss/hwm_kib={:?}",
            started.elapsed().as_secs_f64() * 1000.0,
            after.0 - before.0,
            after.1 - before.1,
            PEAK.load(Ordering::Relaxed),
            COUNT.load(Ordering::Relaxed),
            rss_kib()
        );
        for (name, requested, chunked) in index.perf_memory_breakdown(&live) {
            println!("mem {name}: requested={requested} chunked={chunked}");
        }
        return;
    }

    let mut options = OpenOptions::default();
    options.exclude_special = true;
    options.hidden = Some(std::sync::Arc::new(fdu_core::HiddenPolicy::prune_hidden(Vec::<std::ffi::OsString>::new())));
    options.journal_capacity_bytes = journal;
    if observe {
        options.observation = Some(fdu_core::watch::WatchConfig::default());
    }
    let before = live();
    let cpu0 = cpu_ms();
    let started = Instant::now();
    let opened = open_planned(&root, options).unwrap();
    let mut settled_at = None;
    loop {
        let response = opened.read(ReadRequest::default()).unwrap();
        let state = response.state;
        let done = state.coverage == Coverage::Complete
            && matches!(state.phase, LifecyclePhase::Ready | LifecyclePhase::Watching);
        if done && settled_at.is_none() {
            settled_at = Some(started.elapsed());
            println!(
                "first complete: ms={:.1} cpu_ms={:.0} phase={:?} live={:?} peak_requested={} rss/hwm_kib={:?}",
                started.elapsed().as_secs_f64() * 1000.0,
                cpu_ms() - cpu0,
                state.phase,
                live(),
                PEAK.load(Ordering::Relaxed),
                rss_kib()
            );
        }
        let want = if observe { LifecyclePhase::Watching } else { LifecyclePhase::Ready };
        if done && state.phase == want {
            break;
        }
        if started.elapsed() > Duration::from_secs(600) {
            println!("timeout waiting for {want:?}; phase={:?}", state.phase);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(1500));
    let after = live();
    println!(
        "settled: ms={:.1} cpu_ms={:.0} live_requested={} live_chunked={} peak_requested={} live_allocs={} rss/hwm_kib={:?}",
        started.elapsed().as_secs_f64() * 1000.0,
        cpu_ms() - cpu0,
        after.0 - before.0,
        after.1 - before.1,
        PEAK.load(Ordering::Relaxed),
        COUNT.load(Ordering::Relaxed),
        rss_kib()
    );
    for (name, requested, chunked) in opened.perf_memory_breakdown(&live).unwrap() {
        println!("mem {name}: requested={requested} chunked={chunked}");
    }

    // Read paths, pure Rust.
    let files = files_selection();
    let none = EntrySelection { terminal_extensions: vec![".zzzznotanext".to_string()], ..files_selection() };
    let all = EntrySelection::default();
    let agg = |selection: &EntrySelection| {
        opened
            .read(ReadRequest {
                projections: vec![ReadProjection::Aggregate {
                    selection: selection.clone(),
                    count_cap: 1_000_000,
                    max_work: 1_000_000,
                }],
                expected: None,
            })
            .unwrap()
            .work
            .rows_visited
    };
    if std::env::var_os("MB_SKIP_FLAT").is_none() {
    let visited = timed("aggregate_none (traverse+select only)", repeats, || agg(&none));
    println!("rows_visited={visited}");
    timed("aggregate_files", repeats, || agg(&files));
    timed("aggregate_unfiltered (maintained)", repeats, || agg(&all));
    let r = timed("flat_compact_files chained (drop rows per page)", repeats, || chain(&opened, &files, RowShape::Compact, false));
    println!("catalog rows,pages={r:?}");
    let r = timed("flat_full_all chained (drop rows per page)", repeats, || chain(&opened, &all, RowShape::Full, false));
    println!("image rows,pages={r:?}");
    let peak_before = live().0;
    PEAK.store(peak_before, Ordering::Relaxed);
    chain(&opened, &all, RowShape::Full, true);
    println!("flat_full_all holding every row: extra_peak_requested={}", PEAK.load(Ordering::Relaxed) - peak_before);
    let tree = || {
        let response = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::Tree {
                    path: PathBuf::new(),
                    depth: fdu_core::query::Bound::Limit(1),
                    include_ignored: true,
                    page: PageRequest { limit: 4096, max_work: 1_000_000 },
                }],
                expected: None,
            })
            .unwrap();
        match &response.results[0] {
            ProjectionResult::Tree(fdu_core::Knowledge::Present(page)) => page.rows.len(),
            _ => 0,
        }
    };
    let rows = timed("tree_depth1_root", repeats * 20, tree);
    println!("tree rows={rows}");
    timed("lookup_root", repeats * 50, || {
        opened
            .read(ReadRequest { projections: vec![ReadProjection::Lookup { path: PathBuf::new() }], expected: None })
            .unwrap()
            .results
            .len()
    });

    }
    // Report projections.
    if std::env::var_os("MB_REPORTS").is_some() {
        use fdu_core::query::{IgnoredEntries, Pattern, Query, ShareThreshold, TimeBasis, TimeWindow, ViewSpec};
        let now = std::time::SystemTime::now();
        let now_ns = now.duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as i64;
        let base = || Selection { size: SizeMetric::Apparent, time: TimeBasis::Modified, ..Selection::default() };
        let all = Some(fdu_core::query::Bound::All);
        let zero = ShareThreshold::parse("0%");
        let cases: Vec<(&str, ViewSpec, Selection)> = vec![
            ("summary", ViewSpec::Summary, base()),
            ("summary since=7d kinds=file", ViewSpec::Summary, Selection {
                kinds: vec![EntryKind::File],
                window: TimeWindow { since: Some(now_ns - 7 * 86_400_000_000_000), before: None },
                ..base()
            }),
            ("types", ViewSpec::Types, Selection { limit: all, min_share: zero.clone(), ..base() }),
            ("types ignored=exclude", ViewSpec::Types, Selection {
                limit: all, min_share: zero.clone(), ignored: IgnoredEntries::Exclude, ..base()
            }),
            ("extensions", ViewSpec::Extensions, Selection { limit: all, min_share: zero.clone(), ..base() }),
            ("ages", ViewSpec::Ages, base()),
            ("recent limit=50", ViewSpec::Recent, Selection { limit: Some(fdu_core::query::Bound::Limit(50)), ..base() }),
            ("recent limit=50 ignored=exclude", ViewSpec::Recent, Selection {
                limit: Some(fdu_core::query::Bound::Limit(50)),
                ignored: IgnoredEntries::Exclude,
                kinds: vec![EntryKind::File],
                ..base()
            }),
            ("tree depth=2", ViewSpec::Tree, Selection {
                depth: Some(fdu_core::query::Bound::Limit(2)), limit: all, breadth: all, min_share: zero.clone(), ..base()
            }),
            ("tree depth=2 include **/*.py", ViewSpec::Tree, Selection {
                depth: Some(fdu_core::query::Bound::Limit(2)), limit: all, breadth: all, min_share: zero.clone(),
                include: vec![Pattern::parse("**/*.py").unwrap()], kinds: vec![EntryKind::File], ..base()
            }),
            ("tree depth=2 ignored=exclude", ViewSpec::Tree, Selection {
                depth: Some(fdu_core::query::Bound::Limit(2)), limit: all, breadth: all, min_share: zero.clone(),
                ignored: IgnoredEntries::Exclude, ..base()
            }),
        ];
        let only = std::env::var("MB_REPORT_ONLY").ok();
        for (name, view, selection) in cases {
            if only.as_deref().is_some_and(|wanted| wanted != name) {
                continue;
            }
            let request = || ReadRequest {
                projections: vec![ReadProjection::Report(fdu_core::ReportRequest {
                    query: Query { views: vec![view], selection: selection.clone(), ..Query::default() },
                    now,
                    max_work: fdu_core::MAX_PAGE_WORK,
                })],
                expected: None,
            };
            let work = timed(&format!("report {name}"), repeats, || {
                let response = opened.read(request()).unwrap();
                let kind = match &response.results[0] {
                    ProjectionResult::Report(_) => "report",
                    ProjectionResult::Limit(_) => "LIMIT",
                    ProjectionResult::Refused(_) => "REFUSED",
                    _ => "other",
                };
                (kind, response.work.rows_visited, response.work.maintained_index_work, response.work.rows_returned)
            });
            println!("  -> {work:?}");
        }
    }
    println!("end rss/hwm_kib={:?} live={:?}", rss_kib(), live());
    opened.close().unwrap();
}
