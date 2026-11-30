//! Allocation guard for selected opened-root reads.
//!
//! A flat or aggregate read decides whether a selection admits an entry from its portable
//! key and retained facts, before building anything for it, so an entry the selection
//! rejects, or one an aggregate only counts, costs no allocation. Before that order, every
//! entry a read looked at built its whole row first -- a native path, a re-escaped portable
//! path, and for a file a classification. Here that was four allocations for each skipped
//! directory, 709 against 1,221 for 128 more of them, and one count of a 51,107-entry
//! tree made 345,643.
//!
//! Each case compares two fixtures that differ only in entries the read looks at without
//! returning, so fixed costs cancel and any growth is per-entry work the read should not
//! do. The counting allocator is process-global and these counts are per thread, but the
//! cases still take one lock so their enable/reset/snapshot sequences cannot interleave.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use fdu_core::query::{EntrySelection, Selection};
use fdu_core::{
    CountResult, EntryKind, LifecyclePhase, OpenOptions, OpenedIndex, PageRequest,
    ProjectionResult, ReadProjection, ReadRequest, RowShape,
};

#[global_allocator]
static ALLOCATOR: fdu_core::counters::alloc::CountingAlloc<std::alloc::System> =
    fdu_core::counters::system_allocator();

static COUNTER_LOCK: Mutex<()> = Mutex::new(());

const FILES: usize = 64;
const SMALL_DIRECTORIES: usize = 64;
const LARGE_DIRECTORIES: usize = 192;

struct DisableCounters;

impl Drop for DisableCounters {
    fn drop(&mut self) {
        fdu_core::counters::enable(false);
        fdu_core::counters::reset();
    }
}

/// `FILES` regular files under one directory, beside `directories` empty directories.
fn fixture(directories: usize) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("fixture root");
    std::fs::create_dir(root.path().join("files")).expect("file directory");
    for number in 0..FILES {
        std::fs::write(root.path().join(format!("files/file-{number:03}.rs")), b"x")
            .expect("fixture file");
    }
    for number in 0..directories {
        std::fs::create_dir(root.path().join(format!("empty-{number:03}")))
            .expect("fixture directory");
    }
    root
}

fn open_settled(root: &Path) -> OpenedIndex {
    let options = OpenOptions::default();
    let mut delivery = fdu_core::query::Delivery::new(fdu_core::CachePolicy::Off, None);
    delivery.batch_size = options.batch_size;
    let plan = options.plan(root, &delivery).expect("plan");
    let opened = OpenedIndex::open(&plan, options).expect("open");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let state = opened.read(ReadRequest::default()).expect("state").state;
        if state.phase != LifecyclePhase::Discovering {
            assert_eq!(state.coverage, fdu_core::Coverage::Complete, "fixture discovered whole");
            return opened;
        }
        assert!(std::time::Instant::now() < deadline, "discovery did not settle");
        std::thread::yield_now();
    }
}

fn files_only() -> EntrySelection {
    EntrySelection::from(Selection { kinds: vec![EntryKind::File], ..Selection::default() })
}

/// Allocations one read makes on this thread, beside what it returned.
fn allocations_of(opened: &OpenedIndex, projection: ReadProjection) -> (u64, ProjectionResult) {
    let request = ReadRequest { projections: vec![projection], expected: None };
    // Warm anything a first read initializes once, so it is not charged to either size.
    opened.read(request.clone()).expect("warm read");
    let _guard = COUNTER_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let _disable = DisableCounters;
    fdu_core::counters::reset();
    fdu_core::counters::enable(true);
    let response = opened.read(request).expect("measured read");
    let allocations = fdu_core::counters::thread_snapshot().allocs;
    fdu_core::counters::enable(false);
    let [result] = <[ProjectionResult; 1]>::try_from(response.results).expect("one result");
    (allocations, result)
}

fn small_and_large(projection: &ReadProjection) -> [(u64, ProjectionResult); 2] {
    [SMALL_DIRECTORIES, LARGE_DIRECTORIES].map(|directories| {
        let root = fixture(directories);
        let opened = open_settled(root.path());
        let measured = allocations_of(&opened, projection.clone());
        opened.close().expect("close");
        measured
    })
}

#[test]
fn a_selected_count_allocates_nothing_per_entry() {
    let projection = ReadProjection::Aggregate {
        selection: files_only(),
        count_cap: fdu_core::MAX_COUNT_CAP,
        max_work: fdu_core::MAX_PAGE_WORK,
    };
    let [(small, small_count), (large, large_count)] = small_and_large(&projection);
    for count in [small_count, large_count] {
        assert!(
            matches!(count, ProjectionResult::Aggregate(CountResult::Exact(n)) if n == FILES as u64),
            "both fixtures hold {FILES} files: {count:?}"
        );
    }
    // Counting reads only retained facts, so the larger fixture's extra directories, each
    // looked at and rejected, add nothing.
    assert_eq!(
        large,
        small,
        "{} more rejected entries changed a count's allocations from {small} to {large}",
        LARGE_DIRECTORIES - SMALL_DIRECTORIES
    );
}

#[test]
fn a_selected_page_allocates_only_for_the_rows_it_returns() {
    let projection = ReadProjection::Flat {
        selection: files_only(),
        shape: RowShape::Full,
        page: PageRequest { limit: fdu_core::MAX_PAGE_ROWS, max_work: fdu_core::MAX_PAGE_WORK },
    };
    let [(small, small_page), (large, large_page)] = small_and_large(&projection);
    let rows = |page: &ProjectionResult| match page {
        ProjectionResult::Flat(page) => {
            assert!(page.next.is_none(), "one page holds the fixture");
            page.rows.iter().map(|row| row.portable_path.as_str().to_owned()).collect::<Vec<_>>()
        }
        other => panic!("a flat page: {other:?}"),
    };
    assert_eq!(rows(&small_page), rows(&large_page), "both fixtures return the same files");
    assert_eq!(rows(&small_page).len(), FILES);
    // The same rows cost the same however many directories the read skipped on the way.
    assert_eq!(
        large,
        small,
        "{} more rejected entries changed a page's allocations from {small} to {large}",
        LARGE_DIRECTORIES - SMALL_DIRECTORIES
    );
}
