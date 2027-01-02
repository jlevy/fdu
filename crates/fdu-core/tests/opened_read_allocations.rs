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

use fdu_core::query::Filter;
use fdu_core::{
    CountResult, EntryKind, LifecyclePhase, OpenOptions, OpenedIndex, PageRequest,
    ProjectionResult, ReadProjection, ReadRequest, RowShape,
};

#[global_allocator]
static ALLOCATOR: fdu_core::counters::alloc::CountingAlloc<std::alloc::System> =
    fdu_core::counters::system_allocator();

static COUNTER_LOCK: Mutex<()> = Mutex::new(());

const FILES: usize = 64;
const MORE_FILES: usize = 192;
const SMALL_DIRECTORIES: usize = 64;
const LARGE_DIRECTORIES: usize = 192;

struct DisableCounters;

impl Drop for DisableCounters {
    fn drop(&mut self) {
        fdu_core::counters::enable(false);
        fdu_core::counters::reset();
    }
}

/// `files` regular files under one directory, beside `directories` empty directories.
fn fixture(files: usize, directories: usize) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("fixture root");
    std::fs::create_dir(root.path().join("files")).expect("file directory");
    for number in 0..files {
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

fn files_only() -> Filter {
    let mut filter = Filter::default();
    filter.kinds = vec![EntryKind::File];
    filter
}

/// Allocations and reallocations one read makes on this thread, beside what it returned.
fn allocations_of(
    opened: &OpenedIndex,
    projection: ReadProjection,
) -> ((u64, u64), ProjectionResult) {
    let request = ReadRequest { projections: vec![projection], expected: None };
    // Warm anything a first read initializes once, so it is not charged to either size.
    opened.read(request.clone()).expect("warm read");
    let _guard = COUNTER_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let _disable = DisableCounters;
    fdu_core::counters::reset();
    fdu_core::counters::enable(true);
    let response = opened.read(request).expect("measured read");
    let counts = fdu_core::counters::thread_snapshot();
    fdu_core::counters::enable(false);
    let allocations = (counts.allocs, counts.reallocs);
    let [result] = <[ProjectionResult; 1]>::try_from(response.results).expect("one result");
    (allocations, result)
}

fn measure(
    files: usize,
    directories: usize,
    projection: &ReadProjection,
) -> ((u64, u64), ProjectionResult) {
    let root = fixture(files, directories);
    let opened = open_settled(root.path());
    let measured = allocations_of(&opened, projection.clone());
    opened.close().expect("close");
    measured
}

/// Allocations alone, for the fixtures that differ only in rejected directories.
fn small_and_large(projection: &ReadProjection) -> [(u64, ProjectionResult); 2] {
    [SMALL_DIRECTORIES, LARGE_DIRECTORIES].map(|directories| {
        let ((allocations, _), result) = measure(FILES, directories, projection);
        (allocations, result)
    })
}

fn full_page_of_files() -> ReadProjection {
    ReadProjection::Flat {
        filter: files_only(),
        shape: RowShape::Full,
        page: PageRequest { limit: fdu_core::MAX_PAGE_ROWS, max_work: fdu_core::MAX_PAGE_WORK },
    }
}

#[test]
fn a_selected_count_allocates_nothing_per_entry() {
    let projection = ReadProjection::Aggregate {
        filter: files_only(),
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
    let [(small, small_page), (large, large_page)] = small_and_large(&full_page_of_files());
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

#[test]
fn a_returned_file_row_allocates_its_two_paths_and_nothing_else() {
    let projection = full_page_of_files();
    let ((small, small_reallocs), small_page) = measure(FILES, 0, &projection);
    let ((large, large_reallocs), large_page) = measure(MORE_FILES, 0, &projection);
    for (page, files) in [(&small_page, FILES), (&large_page, MORE_FILES)] {
        let ProjectionResult::Flat(page) = page else { panic!("a flat page: {page:?}") };
        assert_eq!(page.rows.len(), files);
        for row in &page.rows {
            let classification = row.classification.as_ref().expect("a file is classified");
            assert_eq!(classification.logical_extension(), Some(".rs"));
            assert_eq!(classification.kind_id(), Some("rust"));
        }
    }
    // A row owns its native path, sized before it is filled, and its portable path, the
    // key the page iterated. Its classification is the registry's own strings: `.rs` is a
    // declared extension, so even its logical extension is shared. Growing either path,
    // or copying any registry string, adds to these.
    let added = (MORE_FILES - FILES) as u64;
    assert_eq!(
        (large - small, large_reallocs - small_reallocs),
        (2 * added, 0),
        "{added} more returned rows cost {} allocations and {} reallocations",
        large - small,
        large_reallocs - small_reallocs
    );
}

#[test]
fn logical_extension_kind_id_and_exclude_counts_allocate_nothing_per_entry() {
    use fdu_core::query::{NamePredicate, Pattern};

    // Fixture with undeclared compound extensions and nested subdirectories to exercise
    // LogicalExtension (K=20), kind_ids (undeclared fallback), and exclude traversal.
    let build = |extra_files: usize, extra_excluded_dirs: usize| {
        let root = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(root.path().join("src")).expect("src");
        for i in 0..FILES {
            std::fs::write(root.path().join(format!("src/item-{i:03}.rs")), b"fn f() {}")
                .expect("rs");
        }
        for i in 0..extra_files {
            std::fs::write(root.path().join(format!("src/undecl-{i:03}.v2.foo")), b"data")
                .expect("undecl");
        }
        for d in 0..extra_excluded_dirs {
            let dir = root.path().join(format!("skip/dir-{d:03}"));
            std::fs::create_dir_all(&dir).expect("skip dir");
            for f in 0..4 {
                std::fs::write(dir.join(format!("ignored-{f}.rs")), b"x").expect("skip file");
            }
        }
        let opened = open_settled(root.path());
        (root, opened)
    };

    let (_small_root, small_opened) = build(32, 0);
    let (_large_root, large_opened) = build(160, 0);

    // C2: K=20 LogicalExtension predicates allocate 0 per file.
    let mut logical_filter = Filter::default();
    logical_filter.names = (0..20)
        .map(|i| NamePredicate::LogicalExtension(format!(".ext{i:02}")))
        .chain(std::iter::once(NamePredicate::LogicalExtension(".rs".to_owned())))
        .collect();
    let logical_proj = ReadProjection::Aggregate {
        filter: logical_filter,
        count_cap: fdu_core::MAX_COUNT_CAP,
        max_work: fdu_core::MAX_PAGE_WORK,
    };
    let ((small_logical, _), small_logical_res) =
        allocations_of(&small_opened, logical_proj.clone());
    let ((large_logical, _), large_logical_res) = allocations_of(&large_opened, logical_proj);
    assert!(
        matches!(small_logical_res, ProjectionResult::Aggregate(CountResult::Exact(n)) if n == FILES as u64)
    );
    assert!(
        matches!(large_logical_res, ProjectionResult::Aggregate(CountResult::Exact(n)) if n == FILES as u64)
    );
    assert_eq!(
        large_logical, small_logical,
        "LogicalExtension leaked per-entry allocs: {small_logical} -> {large_logical}"
    );

    // C4: kind_ids over undeclared files allocate 0 per file.
    let mut kind_filter = Filter::default();
    kind_filter.kind_ids = vec!["rust".to_owned()];
    let kind_proj = ReadProjection::Aggregate {
        filter: kind_filter,
        count_cap: fdu_core::MAX_COUNT_CAP,
        max_work: fdu_core::MAX_PAGE_WORK,
    };
    let ((small_kind, _), small_kind_res) = allocations_of(&small_opened, kind_proj.clone());
    let ((large_kind, _), large_kind_res) = allocations_of(&large_opened, kind_proj);
    assert!(
        matches!(small_kind_res, ProjectionResult::Aggregate(CountResult::Exact(n)) if n == FILES as u64)
    );
    assert!(
        matches!(large_kind_res, ProjectionResult::Aggregate(CountResult::Exact(n)) if n == FILES as u64)
    );
    assert_eq!(
        large_kind, small_kind,
        "kind_ids leaked per-entry allocs: {small_kind} -> {large_kind}"
    );

    // C3: exclude *.tmp allocates 0 per directory/file.
    let mut tmp_excl = Filter::default();
    tmp_excl.kinds = vec![EntryKind::File];
    tmp_excl.exclude = vec![Pattern::parse("*.tmp").expect("glob")];
    let tmp_proj = ReadProjection::Aggregate {
        filter: tmp_excl,
        count_cap: fdu_core::MAX_COUNT_CAP,
        max_work: fdu_core::MAX_PAGE_WORK,
    };
    let ((small_excl, _), _) = allocations_of(&small_opened, tmp_proj.clone());
    let ((large_excl, _), _) = allocations_of(&large_opened, tmp_proj);
    assert_eq!(
        large_excl, small_excl,
        "exclude *.tmp leaked per-entry allocs: {small_excl} -> {large_excl}"
    );

    // C3: excluding a large directory skips [skip/, skip0) in BTreeMap without exhausting max_work.
    let (_skip_root, skip_opened) = build(0, 60);
    let mut dir_excl = Filter::default();
    dir_excl.kinds = vec![EntryKind::File];
    dir_excl.exclude = vec![Pattern::parse("skip").expect("glob")];
    let skip_resp = skip_opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Aggregate {
                filter: dir_excl,
                count_cap: fdu_core::MAX_COUNT_CAP,
                max_work: (FILES as u64) + 20,
            }],
            expected: None,
        })
        .expect("read");
    assert!(
        matches!(
            skip_resp.results[0],
            ProjectionResult::Aggregate(CountResult::Exact(n)) if n == FILES as u64
        ),
        "excluded directory skip should answer Exact({FILES}) within tight max_work, got {:?}",
        skip_resp.results[0]
    );

    small_opened.close().expect("close");
    large_opened.close().expect("close");
    skip_opened.close().expect("close");
}
