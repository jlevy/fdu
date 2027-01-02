//! Phase 1 witnesses for unified compiled `Filter`, subtree work scoping, honest roll-ups,
//! strict `U3` symlink trees, extension levels, opt-in `ignored_from`, and `fdu.report/15`
//! `section_versions` parity with `docs/machine-output.md`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use fdu_core::classify::TypeRegistry;
use fdu_core::content::AnalysisSet;
use fdu_core::control::ControlLimits;
use fdu_core::query::{
    Basis, Candidate, Delivery, DirectoryMetricBasis, ExtensionLevel, Filter, FilterEvaluationMode,
    IgnoredEntries, NameIdentity, NamePredicate, Pattern, Query, Request, Scope, Section,
    ShareThreshold, SizeMetric, SubtreeScope, TimeWindow, Times, ViewSpec,
};
use fdu_core::report_format::{
    Format, REPORT_ENVELOPE_VERSION, REPORT_SCHEMA, RenderOptions, render_with_options,
    report_section_version,
};
use fdu_core::{
    CachePolicy, CountResult, Coverage, EntryKind, IgnoredFrom, LifecyclePhase, OpenOptions,
    OpenedIndex, PageRequest, PortablePath, ProjectionResult, ReadProjection, ReadRequest,
    ReportRequest, RowShape,
};

const CUSTOM_REGISTRY: &str = r#"
schema_version = 3
registry_revision = 1
max_extension_components = 2

[[group]]
id = "archives"
label = "Archives"
order = 10

[[group]]
id = "code"
label = "Code"
order = 20

[[group]]
id = "other"
label = "Other"
order = 30

[[family]]
id = "compressed"
label = "Compressed"
group = "archives"
order = 100
hue = 30.0

[[family]]
id = "systems"
label = "Systems"
group = "code"
order = 200
hue = 210.0

[[kind]]
id = "zip-archive"
family = "compressed"
content_family = "binary"
extensions = ["zip"]
filenames = []
shebangs = []
priority = 100

[[kind]]
id = "rust-src"
family = "systems"
content_family = "code"
extensions = ["rs"]
filenames = ["makefile"]
shebangs = []
priority = 100
"#;

fn open_settled(root: &Path, options: OpenOptions, expect_complete: bool) -> OpenedIndex {
    let mut delivery = Delivery::new(CachePolicy::Off, None);
    delivery.batch_size = options.batch_size;
    let plan = options.plan(root, &delivery).expect("plan");
    let opened = OpenedIndex::open(&plan, options).expect("open");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let state = opened.read(ReadRequest::default()).expect("state").state;
        if state.phase != LifecyclePhase::Discovering {
            if expect_complete {
                assert_eq!(state.coverage, Coverage::Complete, "fixture discovered whole");
            }
            return opened;
        }
        assert!(Instant::now() < deadline, "discovery did not settle: {state:?}");
        std::thread::yield_now();
    }
}

fn count_value(result: &CountResult) -> u64 {
    match *result {
        CountResult::Exact(value) | CountResult::AtLeast(value) => value,
    }
}

#[test]
fn a5_filter_agreement_across_flat_aggregate_and_report() {
    let root = tempfile::tempdir().expect("tempdir");
    fs::create_dir(root.path().join("big")).expect("big dir");
    fs::create_dir(root.path().join("small")).expect("small dir");
    fs::write(root.path().join("big/child.bin"), vec![b'x'; 20_480]).expect("big child");
    fs::write(root.path().join("small/note.txt"), b"hello world!").expect("small child");

    let opened = open_settled(root.path(), OpenOptions::default(), true);
    let now = SystemTime::now();

    // Witness 1: `kind=dir, min_size=10_000` under explicit DirectoryMetricBasis::Own.
    // Flat, Aggregate, and Report(List) must all agree (none admits `big`).
    let mut own_dir_filter = Filter::default();
    own_dir_filter.kinds = vec![EntryKind::Dir];
    own_dir_filter.min_size = Some(10_000);
    own_dir_filter.size = SizeMetric::Apparent;
    own_dir_filter.directory_metrics = DirectoryMetricBasis::Own;

    let mut report_query =
        Query { views: vec![ViewSpec::List], format: Format::Json, ..Query::default() };
    report_query.selection.filter = own_dir_filter.clone();

    let response = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::Flat {
                    filter: own_dir_filter.clone(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 64, max_work: 10_000 },
                },
                ReadProjection::Aggregate {
                    filter: own_dir_filter.clone(),
                    count_cap: 64,
                    max_work: 10_000,
                },
                ReadProjection::Report(ReportRequest::new(report_query, now, 10_000)),
            ],
            expected: None,
        })
        .expect("coherent read");

    let ProjectionResult::Flat(flat) = &response.results[0] else {
        panic!("expected flat result");
    };
    let ProjectionResult::Aggregate(agg) = &response.results[1] else {
        panic!("expected aggregate result");
    };
    let ProjectionResult::Report(rep) = &response.results[2] else {
        panic!("expected report result");
    };
    let Section::Files { rows, .. } = &rep.sections[0] else {
        panic!("expected list section");
    };
    assert_eq!(flat.rows.len(), 0);
    assert_eq!(count_value(agg), 0);
    assert_eq!(rows.len(), 0);

    // DirectoryMetricBasis::Subtree is rejected on entry-own Flat/Aggregate, and admits `big`
    // on Report(List).
    let mut subtree_dir_filter = own_dir_filter.clone();
    subtree_dir_filter.directory_metrics = DirectoryMetricBasis::Subtree;
    assert!(
        opened
            .read(ReadRequest {
                projections: vec![ReadProjection::Flat {
                    filter: subtree_dir_filter.clone(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 64, max_work: 10_000 },
                }],
                expected: None,
            })
            .is_err(),
        "Flat must refuse DirectoryMetricBasis::Subtree"
    );
    let mut subtree_query =
        Query { views: vec![ViewSpec::List], format: Format::Json, ..Query::default() };
    subtree_query.selection.filter = subtree_dir_filter;
    let subtree_resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Report(ReportRequest::new(
                subtree_query,
                now,
                10_000,
            ))],
            expected: None,
        })
        .expect("subtree report");
    let ProjectionResult::Report(subtree_report) = &subtree_resp.results[0] else {
        panic!("expected report");
    };
    let Section::Files { rows, .. } = &subtree_report.sections[0] else {
        panic!("expected list");
    };
    assert_eq!(
        rows.iter().map(|r| r.portable_path().as_str().to_owned()).collect::<Vec<_>>(),
        vec!["big".to_owned()]
    );

    // Witness 2: `kind=file, exclude=["big"]` — excluded directory prunes `big/child.bin`
    // consistently across Flat, Aggregate, and Report(Files).
    let mut exclude_filter = Filter::default();
    exclude_filter.kinds = vec![EntryKind::File];
    exclude_filter.exclude = vec![Pattern::parse("big").expect("pattern")];

    let mut exclude_query =
        Query { views: vec![ViewSpec::Files], format: Format::Json, ..Query::default() };
    exclude_query.selection.filter = exclude_filter.clone();

    let excl_resp = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::Flat {
                    filter: exclude_filter.clone(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 64, max_work: 10_000 },
                },
                ReadProjection::Aggregate {
                    filter: exclude_filter,
                    count_cap: 64,
                    max_work: 10_000,
                },
                ReadProjection::Report(ReportRequest::new(exclude_query, now, 10_000)),
            ],
            expected: None,
        })
        .expect("exclude read");
    let ProjectionResult::Flat(flat) = &excl_resp.results[0] else {
        panic!("expected flat");
    };
    let ProjectionResult::Aggregate(agg) = &excl_resp.results[1] else {
        panic!("expected agg");
    };
    let ProjectionResult::Report(rep) = &excl_resp.results[2] else {
        panic!("expected rep");
    };
    let Section::Files { rows, .. } = &rep.sections[0] else {
        panic!("expected files");
    };
    assert_eq!(
        flat.rows.iter().map(|r| r.portable_path.as_str()).collect::<Vec<_>>(),
        vec!["small/note.txt"]
    );
    assert_eq!(count_value(agg), 1);
    assert_eq!(
        rows.iter().map(|r| r.portable_path().as_str().to_owned()).collect::<Vec<_>>(),
        vec!["small/note.txt".to_owned()]
    );
    opened.close().expect("close");
}

#[test]
fn a6_filter_truth_table_custom_registry_names_and_time_boundaries() {
    let registry = Arc::new(TypeRegistry::from_manifest(CUSTOM_REGISTRY).expect("custom registry"));

    // Unknown classification IDs fail at compile validation.
    for make_bad in [
        || {
            let mut f = Filter::default();
            f.kind_ids = vec!["nonexistent-kind".to_owned()];
            f
        },
        || {
            let mut f = Filter::default();
            f.family_ids = vec!["nonexistent-family".to_owned()];
            f
        },
        || {
            let mut f = Filter::default();
            f.group_ids = vec!["nonexistent-group".to_owned()];
            f
        },
    ] {
        assert!(
            make_bad()
                .compile(
                    FilterEvaluationMode::EntryOwn,
                    true,
                    registry.as_ref(),
                    NameIdentity::Portable,
                )
                .is_err()
        );
    }

    // Impossible bounds fail at compile validation.
    let mut bad_size = Filter::default();
    bad_size.min_size = Some(100);
    bad_size.max_size = Some(99);
    assert!(
        bad_size
            .compile(FilterEvaluationMode::EntryOwn, true, &registry, NameIdentity::Portable)
            .is_err()
    );

    let mut bad_window = Filter::default();
    bad_window.window = TimeWindow { since: Some(500), before: Some(500) };
    assert!(
        bad_window
            .compile(FilterEvaluationMode::EntryOwn, true, &registry, NameIdentity::Portable)
            .is_err()
    );

    let mut bad_kind_name = Filter::default();
    bad_kind_name.kinds = vec![EntryKind::Dir];
    bad_kind_name.names = vec![NamePredicate::ExactName("Makefile".to_owned())];
    assert!(
        bad_kind_name
            .compile(FilterEvaluationMode::EntryOwn, true, &registry, NameIdentity::Portable)
            .is_err()
    );

    let mut bad_controls = Filter::default();
    bad_controls.ignored = IgnoredEntries::Exclude;
    assert!(
        bad_controls
            .compile(FilterEvaluationMode::EntryOwn, false, &registry, NameIdentity::Portable)
            .is_err()
    );

    // Cross-classification OR (`kind_ids` | `family_ids` | `group_ids`) including fallback "other",
    // admitting regular files only (Q25).
    let mut class_filter = Filter::default();
    class_filter.kind_ids = vec!["rust-src".to_owned()];
    class_filter.group_ids = vec!["other".to_owned()];
    let compiled = class_filter
        .compile(FilterEvaluationMode::EntryOwn, true, &registry, NameIdentity::Portable)
        .expect("compile classification union");

    let eval = |path: &str, kind: EntryKind, size: u64, time_ns: i64| -> bool {
        let name = path.rsplit('/').next().unwrap_or(path);
        compiled.admits(
            &Candidate {
                relative: Path::new(path),
                name,
                kind,
                bytes: size,
                allocated: size,
                times: Times { modified: time_ns, changed: time_ns },
                ignored: false,
            },
            &registry,
        )
    };
    assert!(eval("src/lib.rs", EntryKind::File, 10, 0), "matches kind_id rust-src");
    assert!(eval("Makefile", EntryKind::File, 10, 0), "matches exact filename kind_id rust-src");
    assert!(eval("notes.unknownext", EntryKind::File, 10, 0), "matches fallback group 'other'");
    assert!(!eval("release.v2.zip", EntryKind::File, 10, 0), "archives group excluded");
    assert!(!eval("src", EntryKind::Dir, 10, 0), "classification filters admit regular files only");

    // Edge file names: .d.ts, .min.js, .tar.gz, .c++, extensionless, uppercase.
    let mut name_filter = Filter::default();
    name_filter.names = vec![
        NamePredicate::LogicalExtension(".d.ts".to_owned()),
        NamePredicate::LogicalExtension(".min.js".to_owned()),
        NamePredicate::LogicalExtension(".tar.gz".to_owned()),
        NamePredicate::TerminalSuffix(".c++".to_owned()),
        NamePredicate::ExactName("makefile".to_owned()),
    ];
    let compiled_names = name_filter
        .compile(FilterEvaluationMode::EntryOwn, true, &registry, NameIdentity::Portable)
        .expect("compile names");
    for (name, expected) in [
        ("types.d.ts", true),
        ("app.MIN.JS", true),
        ("bundle.tar.gz", true),
        ("math.c++", true),
        ("Makefile", true),
        ("plain.ts", false),
        ("README", false),
    ] {
        assert_eq!(
            compiled_names.admits(
                &Candidate {
                    relative: Path::new(name),
                    name,
                    kind: EntryKind::File,
                    bytes: 1,
                    allocated: 1,
                    times: Times { modified: 0, changed: 0 },
                    ignored: false,
                },
                &registry,
            ),
            expected,
            "name={name}"
        );
    }

    // Half-open [since, before) exact ±1 ns including negative pre-epoch timestamps.
    let mut pre_epoch = Filter::default();
    pre_epoch.window = TimeWindow { since: Some(-10_000_000_000), before: Some(-1) };
    let compiled_time = pre_epoch
        .compile(FilterEvaluationMode::EntryOwn, true, &registry, NameIdentity::Portable)
        .expect("compile pre-epoch");
    for (ts, expected) in
        [(-10_000_000_001, false), (-10_000_000_000, true), (-2, true), (-1, false), (0, false)]
    {
        assert_eq!(
            compiled_time.admits(
                &Candidate {
                    relative: Path::new("f.txt"),
                    name: "f.txt",
                    kind: EntryKind::File,
                    bytes: 1,
                    allocated: 1,
                    times: Times { modified: ts, changed: ts },
                    ignored: false,
                },
                &registry,
            ),
            expected,
            "ts={ts}"
        );
    }
}

#[test]
fn a7_subtree_scope_bounds_work_before_walk_and_distinguishes_prefix() {
    let root = tempfile::tempdir().expect("tempdir");
    fs::create_dir(root.path().join("bulk")).expect("bulk");
    for idx in 0..60 {
        fs::write(root.path().join(format!("bulk/f{idx:02}.txt")), b"bulk").expect("bulk file");
    }
    fs::create_dir(root.path().join("src")).expect("src");
    fs::write(root.path().join("src/a.rs"), b"fn a() {}").expect("src a");
    fs::write(root.path().join("src/b.rs"), b"fn b() {}").expect("src b");
    fs::create_dir(root.path().join("src-old")).expect("src-old");
    fs::write(root.path().join("src-old/legacy.rs"), b"fn old() {}").expect("src-old file");

    let opened = open_settled(root.path(), OpenOptions::default(), true);
    let now = SystemTime::now();

    // Whole root has >60 entries, so max_work=12 must still succeed when scoped to `src`.
    let mut subtree_filter = Filter::default();
    subtree_filter.subtree = Some(SubtreeScope::new(PortablePath::parse("src").expect("src")));

    let mut rep_query =
        Query { views: vec![ViewSpec::List], format: Format::Json, ..Query::default() };
    rep_query.selection.filter = subtree_filter.clone();

    let response = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::Flat {
                    filter: subtree_filter.clone(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 16, max_work: 12 },
                },
                ReadProjection::Aggregate { filter: subtree_filter, count_cap: 16, max_work: 12 },
                ReadProjection::Report(ReportRequest::new(rep_query, now, 12)),
            ],
            expected: None,
        })
        .expect("subtree scoped read");

    let ProjectionResult::Flat(flat) = &response.results[0] else {
        panic!("expected flat, got {:?}", response.results[0]);
    };
    let ProjectionResult::Aggregate(agg) = &response.results[1] else {
        panic!("expected aggregate, got {:?}", response.results[1]);
    };
    let ProjectionResult::Report(rep) = &response.results[2] else {
        panic!("expected report, got {:?}", response.results[2]);
    };
    let Section::Files { rows, .. } = &rep.sections[0] else {
        panic!("expected list section");
    };
    // SubtreeScope("src", include_self=false) excludes `src-old` AND `src` itself.
    let expected = vec!["src/a.rs", "src/b.rs"];
    assert_eq!(flat.rows.iter().map(|r| r.portable_path.as_str()).collect::<Vec<_>>(), expected);
    assert_eq!(count_value(agg), 2);
    assert_eq!(
        rows.iter().map(|r| r.portable_path().as_str().to_owned()).collect::<Vec<_>>(),
        vec!["src/a.rs".to_owned(), "src/b.rs".to_owned()]
    );

    // include_self=true with kinds=[Dir] admits `src` itself (still excluding `src-old`).
    let mut self_filter = Filter::default();
    self_filter.kinds = vec![EntryKind::Dir];
    self_filter.subtree =
        Some(SubtreeScope::including_self(PortablePath::parse("src").expect("src")));
    let self_resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Flat {
                filter: self_filter,
                shape: RowShape::Compact,
                page: PageRequest { limit: 16, max_work: 12 },
            }],
            expected: None,
        })
        .expect("include_self read");
    let ProjectionResult::Flat(self_flat) = &self_resp.results[0] else {
        panic!("expected flat");
    };
    assert_eq!(
        self_flat.rows.iter().map(|r| r.portable_path.as_str()).collect::<Vec<_>>(),
        vec!["src"]
    );

    opened.close().expect("close");
}

#[cfg(unix)]
#[test]
fn a7_u3_symlinks_others_and_owner_completeness_recovery() {
    use fdu_core::{EntryPath, Knowledge};
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;

    let outside = tempfile::tempdir().expect("outside");
    fs::write(outside.path().join("external.txt"), b"outside data").expect("outside file");

    let root = tempfile::tempdir().expect("root");
    fs::write(root.path().join(".gitignore"), b"ignored-link\n").expect("gitignore");
    fs::create_dir(root.path().join("sub")).expect("sub");
    fs::write(root.path().join("sub/real.txt"), b"12345").expect("real file");
    symlink(outside.path().join("external.txt"), root.path().join("sub/live-link"))
        .expect("live symlink");
    symlink(outside.path().join("external.txt"), root.path().join("sub/ignored-link"))
        .expect("ignored symlink");

    // Verify symlinks in both `all` and `unignored` roll-ups + strict U3 tree symlink leaf.
    let opened = open_settled(root.path(), OpenOptions::default(), true);
    let resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::rollup(PathBuf::from("sub"))],
            expected: None,
        })
        .expect("rollup");
    let ProjectionResult::RollUp(Knowledge::Present(rollup)) = &resp.results[0] else {
        panic!("expected present rollup");
    };
    assert_eq!(rollup.all.files, 1);
    assert_eq!(rollup.all.symlinks, 2);
    assert_eq!(rollup.unignored.files, 1);
    assert_eq!(rollup.unignored.symlinks, 1);

    // Strict U3: default (empty kinds) tree omits symlinks; explicit kinds=[Symlink] emits them
    // as leaves without following outside root and keeps directory byte sums regular-file-only.
    let basis = Basis::new(root.path().into(), Scope::default(), AnalysisSet::NONE);
    let (index, _) = fdu_core::open(&basis, &Delivery::new(CachePolicy::Off, None)).expect("open");
    let now = SystemTime::now();

    let default_tree_req = Request::new(
        basis.clone(),
        Query { views: vec![ViewSpec::Tree], format: Format::Json, ..Query::default() },
        now,
    );
    let default_tree = fdu_core::query::report(&index, &default_tree_req, now, None).expect("tree");
    let Section::Tree { root: Some(root_node), .. } = &default_tree.sections[0] else {
        panic!("expected tree");
    };
    let sub_node = root_node.children.iter().find(|n| n.name == "sub").expect("sub");
    assert_eq!(sub_node.symlinks, 2);
    assert!(sub_node.children.iter().all(|c| c.kind != EntryKind::Symlink));

    let mut symlink_query =
        Query { views: vec![ViewSpec::Tree], format: Format::Json, ..Query::default() };
    symlink_query.selection.filter.kinds = vec![EntryKind::Symlink];
    symlink_query.selection.min_share = Some(ShareThreshold::parse("0%").expect("0%"));
    let symlink_req = Request::new(basis, symlink_query, now);
    let symlink_tree =
        fdu_core::query::report(&index, &symlink_req, now, None).expect("symlink tree");
    let Section::Tree { root: Some(sym_root), .. } = &symlink_tree.sections[0] else {
        panic!("expected symlink tree");
    };
    let sym_sub = sym_root.children.iter().find(|n| n.name == "sub").expect("sub");
    assert_eq!(sym_sub.bytes, 0, "directory byte sums remain regular-file-only");
    let leaf_names: Vec<&str> = sym_sub
        .children
        .iter()
        .filter(|c| c.kind == EntryKind::Symlink)
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(leaf_names.len(), 2, "both symlinks listed as leaves: {leaf_names:?}");
    opened.close().expect("close");

    // Unreadable owner (000) -> children_complete=false with incomplete_dirs=0, parent has
    // incomplete_dirs=1, then 000 -> 755 + refresh recovers both!
    let perm_root = tempfile::tempdir().expect("perm root");
    let locked = perm_root.path().join("parent/locked");
    fs::create_dir_all(&locked).expect("locked dir");
    fs::write(locked.join("secret.txt"), b"secret").expect("secret");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod 000");
    if fs::read_dir(&locked).is_ok() {
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("restore");
        if std::env::var_os("FDU_TEST_ALLOW_NO_PERMISSION_BITS").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            return;
        }
        panic!("permission fixture precondition failed: host permits mode-000 directory listing");
    }

    let perm_opened = open_settled(perm_root.path(), OpenOptions::default(), false);
    let before = perm_opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::lookup(PathBuf::from("parent/locked")),
                ReadProjection::lookup(PathBuf::from("parent")),
            ],
            expected: None,
        })
        .expect("before recovery");
    let ProjectionResult::Lookup(Knowledge::Present(locked_entry)) = &before.results[0] else {
        panic!("expected locked entry");
    };
    let ProjectionResult::Lookup(Knowledge::Present(parent_entry)) = &before.results[1] else {
        panic!("expected parent entry");
    };
    assert_eq!(locked_entry.children_complete, Some(false));
    assert_eq!(locked_entry.rollup.as_ref().expect("rollup").all.incomplete_dirs, 0);
    assert_eq!(parent_entry.children_complete, Some(true));
    assert_eq!(parent_entry.rollup.as_ref().expect("rollup").all.incomplete_dirs, 1);

    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("chmod 755");
    perm_opened.refresh(&[EntryPath::native(PathBuf::from("parent/locked"))]).expect("refresh");

    let after = perm_opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::lookup(PathBuf::from("parent/locked")),
                ReadProjection::lookup(PathBuf::from("parent")),
            ],
            expected: None,
        })
        .expect("after recovery");
    let ProjectionResult::Lookup(Knowledge::Present(locked_after)) = &after.results[0] else {
        panic!("expected locked entry");
    };
    let ProjectionResult::Lookup(Knowledge::Present(parent_after)) = &after.results[1] else {
        panic!("expected parent entry");
    };
    assert_eq!(locked_after.children_complete, Some(true));
    assert_eq!(locked_after.rollup.as_ref().expect("rollup").all.incomplete_dirs, 0);
    assert_eq!(locked_after.rollup.as_ref().expect("rollup").all.files, 1);
    assert_eq!(parent_after.rollup.as_ref().expect("rollup").all.incomplete_dirs, 0);
    perm_opened.close().expect("close");
}

#[test]
fn fdu_dkrn_extension_levels_raw_logical_canonical_filtered_and_unfiltered() {
    let root = tempfile::tempdir().expect("tempdir");
    fs::write(root.path().join(".gitignore"), b"ignored.rs\n").expect("gitignore");
    fs::write(root.path().join("release.v2.zip"), b"zip12").expect("zip");
    fs::write(root.path().join("bundle.tar.gz"), b"targz1").expect("targz");
    fs::write(root.path().join("types.d.ts"), b"export {}").expect("dts");
    fs::write(root.path().join("lib.rs"), b"fn x() {}").expect("rs");
    fs::write(root.path().join("ignored.rs"), b"fn y() {}").expect("ignored rs");
    fs::write(root.path().join("Makefile"), b"all:\n").expect("makefile");

    let registry = Arc::new(TypeRegistry::from_manifest(CUSTOM_REGISTRY).expect("registry"));
    let opened = open_settled(
        root.path(),
        OpenOptions { types: Some(registry), ..OpenOptions::default() },
        true,
    );
    let now = SystemTime::now();

    let run_level = |level: ExtensionLevel,
                     ignored: IgnoredEntries|
     -> (BTreeMap<String, u64>, String) {
        let mut query =
            Query { views: vec![ViewSpec::Extensions], format: Format::Json, ..Query::default() };
        query.selection.extension_level = level;
        query.selection.filter.ignored = ignored;
        query.selection.min_share = Some(ShareThreshold::parse("0%").expect("0%"));
        let resp = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::Report(ReportRequest::new(query, now, 10_000))],
                expected: None,
            })
            .expect("extensions report");
        let ProjectionResult::Report(report) = &resp.results[0] else {
            panic!("expected report");
        };
        let Section::Extensions { level: emitted_level, rows, .. } = &report.sections[0] else {
            panic!("expected extensions section");
        };
        assert_eq!(*emitted_level, level);
        let json =
            render_with_options(report, Format::Json, RenderOptions::default()).expect("json");
        let map = rows.iter().map(|r| (r.extension.clone(), r.files)).collect();
        (map, json)
    };

    let (raw_all, raw_json) = run_level(ExtensionLevel::Raw, IgnoredEntries::Include);
    assert!(raw_json.contains("\"level\": \"raw\""));
    assert_eq!(raw_all.get(".zip"), Some(&1));
    assert_eq!(raw_all.get(".tar.gz"), Some(&1));
    assert_eq!(raw_all.get(".ts"), Some(&1));
    assert_eq!(raw_all.get(".rs"), Some(&2));

    let (logical_all, logical_json) = run_level(ExtensionLevel::Logical, IgnoredEntries::Include);
    assert!(logical_json.contains("\"level\": \"logical\""));
    assert_eq!(logical_all.get(".v2.zip"), Some(&1));
    assert_eq!(logical_all.get(".tar.gz"), Some(&1));
    assert_eq!(logical_all.get(".d.ts"), Some(&1));
    assert_eq!(logical_all.get(".rs"), Some(&2));

    let (canon_excl, canon_json) = run_level(ExtensionLevel::Canonical, IgnoredEntries::Exclude);
    assert!(canon_json.contains("\"level\": \"canonical\""));
    assert_eq!(canon_excl.get(".zip"), Some(&1));
    assert_eq!(canon_excl.get(".rs"), Some(&1), "ignored.rs excluded");
    assert_eq!(canon_excl.get(".d.ts"), None, "undeclared in custom registry -> no canonical ext");

    opened.close().expect("close");
}

#[test]
fn fdu_u5x5_opt_in_ignored_from_provenance_all_states() {
    let root = tempfile::tempdir().expect("tempdir");
    fs::write(root.path().join(".gitignore"), b"build/\n*.log\n").expect("gitignore");
    fs::create_dir_all(root.path().join("build/sub")).expect("build/sub");
    fs::write(root.path().join("build/sub/out.o"), b"obj").expect("out.o");
    fs::create_dir_all(root.path().join("src")).expect("src");
    fs::write(root.path().join("src/debug.log"), b"log").expect("debug.log");
    fs::write(root.path().join("src/main.rs"), b"fn main() {}").expect("main.rs");

    // 1. Controls disabled: every requested row reports IgnoredFrom::Unknown.
    let no_ctrl_scope = Scope { read_controls: false, ..Scope::default() };
    let no_ctrl_basis = Basis::new(root.path().into(), no_ctrl_scope, AnalysisSet::NONE);
    let (no_ctrl_idx, _) =
        fdu_core::open(&no_ctrl_basis, &Delivery::new(CachePolicy::Off, None)).expect("open");
    let now = SystemTime::now();
    let mut query =
        Query { views: vec![ViewSpec::Files], format: Format::Json, ..Query::default() };
    query.selection.include_ignored_from = true;
    let req = Request::new(no_ctrl_basis, query.clone(), now);
    let rep = fdu_core::query::report(&no_ctrl_idx, &req, now, None).expect("report");
    let Section::Files { rows, .. } = &rep.sections[0] else {
        panic!("expected files");
    };
    assert!(rows.iter().all(|r| r.ignored_from() == Some(IgnoredFrom::Unknown)));

    // 2. Controls enabled: unrequested omits field; requested yields NotIgnored / Depth(0) / Depth(1).
    let basis = Basis::new(root.path().into(), Scope::default(), AnalysisSet::NONE);
    let (index, _) = fdu_core::open(&basis, &Delivery::new(CachePolicy::Off, None)).expect("open");

    let without_request = Request::new(
        basis.clone(),
        Query { views: vec![ViewSpec::Files], format: Format::Json, ..Query::default() },
        now,
    );
    let without_report =
        fdu_core::query::report(&index, &without_request, now, None).expect("unreq report");
    let unreq_json =
        render_with_options(&without_report, Format::Json, RenderOptions::default()).expect("json");
    assert!(!unreq_json.contains("\"ignored_from\""));

    let with_request = Request::new(basis, query, now);
    let with_report =
        fdu_core::query::report(&index, &with_request, now, None).expect("with report");
    let Section::Files { rows, .. } = &with_report.sections[0] else {
        panic!("expected files");
    };
    let by_path: BTreeMap<String, Option<IgnoredFrom>> =
        rows.iter().map(|r| (r.portable_path().as_str().to_owned(), r.ignored_from())).collect();
    assert_eq!(by_path["src/main.rs"], Some(IgnoredFrom::NotIgnored));
    assert_eq!(by_path["src/debug.log"], Some(IgnoredFrom::Depth(1)));
    assert_eq!(by_path["build/sub/out.o"], Some(IgnoredFrom::Depth(0)));

    // 3. Refused .gitignore (line limit too small) makes entries beneath it Unknown while
    // leaving unaffected siblings exact.
    let refused_root = tempfile::tempdir().expect("refused");
    fs::create_dir_all(refused_root.path().join("bad/sub")).expect("bad");
    fs::write(refused_root.path().join("bad/.gitignore"), b"this-line-exceeds-ten-bytes.tmp\n")
        .expect("refused gitignore");
    fs::write(refused_root.path().join("bad/sub/x.txt"), b"x").expect("x");
    fs::create_dir_all(refused_root.path().join("good")).expect("good");
    fs::write(refused_root.path().join("good/.gitignore"), b"*.log\n").expect("good gitignore");
    fs::write(refused_root.path().join("good/a.log"), b"log").expect("a.log");
    fs::write(refused_root.path().join("good/ok.txt"), b"ok").expect("ok");

    let refused_scope = Scope {
        control_limits: ControlLimits { budget: Some(1024), line_limit: Some(10) },
        ..Scope::default()
    };
    let refused_basis = Basis::new(refused_root.path().into(), refused_scope, AnalysisSet::NONE);
    let (refused_idx, _) =
        fdu_core::open(&refused_basis, &Delivery::new(CachePolicy::Off, None)).expect("open");
    let mut refused_query =
        Query { views: vec![ViewSpec::Files], format: Format::Json, ..Query::default() };
    refused_query.selection.include_ignored_from = true;
    let refused_request = Request::new(refused_basis, refused_query, now);
    let refused_report =
        fdu_core::query::report(&refused_idx, &refused_request, now, None).expect("refused report");
    let Section::Files { rows, .. } = &refused_report.sections[0] else {
        panic!("expected files");
    };
    let refused_map: BTreeMap<String, Option<IgnoredFrom>> =
        rows.iter().map(|r| (r.portable_path().as_str().to_owned(), r.ignored_from())).collect();
    assert_eq!(refused_map["bad/sub/x.txt"], Some(IgnoredFrom::Unknown));
    assert_eq!(refused_map["good/a.log"], Some(IgnoredFrom::Depth(1)));
    assert_eq!(refused_map["good/ok.txt"], Some(IgnoredFrom::NotIgnored));
}

#[test]
fn fdu_9pxh_report_v15_section_versions_and_machine_output_doc_table() {
    // 1. Verify JSON, YAML, and JSONL emit schema fdu.report/15 and section_versions.
    let root = tempfile::tempdir().expect("tempdir");
    fs::write(root.path().join("a.rs"), b"fn main() {}\n").expect("a.rs");
    let basis = Basis::new(root.path().into(), Scope::default(), AnalysisSet::NONE);
    let (index, _) = fdu_core::open(&basis, &Delivery::new(CachePolicy::Off, None)).expect("open");
    let now = SystemTime::now();
    let req = Request::new(
        basis,
        Query {
            views: vec![ViewSpec::Summary, ViewSpec::Tree, ViewSpec::Extensions, ViewSpec::Ages],
            format: Format::Json,
            ..Query::default()
        },
        now,
    );
    let report = fdu_core::query::report(&index, &req, now, None).expect("report");

    let json_text =
        render_with_options(&report, Format::Json, RenderOptions::default()).expect("json");
    let json_doc: serde_json::Value = serde_json::from_str(&json_text).expect("valid json");
    assert_eq!(json_doc["schema"], REPORT_SCHEMA);
    let sv = json_doc["section_versions"].as_object().expect("section_versions map");
    assert_eq!(sv["envelope"], u64::from(REPORT_ENVELOPE_VERSION));
    assert_eq!(sv["summary"], u64::from(report_section_version(ViewSpec::Summary)));
    assert_eq!(sv["tree"], u64::from(report_section_version(ViewSpec::Tree)));
    assert_eq!(sv["extensions"], u64::from(report_section_version(ViewSpec::Extensions)));
    assert_eq!(sv["ages"], u64::from(report_section_version(ViewSpec::Ages)));

    let lines_text =
        render_with_options(&report, Format::Jsonl, RenderOptions::default()).expect("jsonl");
    let header: serde_json::Value =
        serde_json::from_str(lines_text.lines().next().expect("jsonl header")).expect("valid");
    assert_eq!(header["schema"], REPORT_SCHEMA);
    assert_eq!(header["section_versions"], json_doc["section_versions"]);

    let yaml_text =
        render_with_options(&report, Format::Yaml, RenderOptions::default()).expect("yaml");
    assert!(yaml_text.contains(&format!("schema: {REPORT_SCHEMA}")));
    assert!(
        yaml_text.contains(&format!(
            "section_versions: {{envelope: {REPORT_ENVELOPE_VERSION}, summary: 15, tree: 15, extensions: 15, ages: 14}}"
        )),
        "unexpected yaml section_versions:\n{yaml_text}"
    );

    // 2. Machine-checked section-delta table in docs/machine-output.md must match every
    // component in REPORT_ENVELOPE_VERSION and ViewSpec::ALL.
    let doc_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/machine-output.md");
    let doc = fs::read_to_string(&doc_path).expect("read docs/machine-output.md");
    let mut table_versions: BTreeMap<String, u32> = BTreeMap::new();
    let mut in_table = false;
    for line in doc.lines() {
        let trimmed = line.trim();
        if trimmed == "| Component | Version | Last change |" {
            in_table = true;
            continue;
        }
        if in_table {
            if !trimmed.starts_with('|') {
                break;
            }
            if trimmed.starts_with("| ---") {
                continue;
            }
            let cells: Vec<&str> =
                trimmed.trim_matches('|').split('|').map(|c| c.trim().trim_matches('`')).collect();
            assert!(cells.len() >= 2, "malformed table row: {line}");
            let ver: u32 = cells[1].parse().expect("numeric version in section table");
            assert!(
                table_versions.insert(cells[0].to_owned(), ver).is_none(),
                "duplicate component in docs/machine-output.md table: {}",
                cells[0]
            );
        }
    }
    assert!(
        !table_versions.is_empty(),
        "docs/machine-output.md must contain the `| Component | Version | Last change |` table"
    );

    let mut expected_table: BTreeMap<String, u32> = BTreeMap::new();
    expected_table.insert("envelope".to_owned(), REPORT_ENVELOPE_VERSION);
    for &view in ViewSpec::ALL {
        expected_table.insert(view.label().to_owned(), report_section_version(view));
    }
    assert_eq!(
        table_versions, expected_table,
        "docs/machine-output.md section-delta table drifted from report_section_version()"
    );
}

#[test]
fn review_a1_scan_depth_summary_and_tree_tiers_agree() {
    use fdu_core::prepare_report;

    let root = tempfile::tempdir().expect("tempdir");
    for name in ["a", "b", "c"] {
        fs::create_dir_all(root.path().join(format!("{name}/deep"))).expect("dir");
        fs::write(root.path().join(format!("{name}/deep/f.txt")), b"1234").expect("file");
    }

    let now = SystemTime::now();
    let cache_dir = tempfile::tempdir().expect("cache");
    let cache_path = cache_dir.path().join("snap.fdu");

    // --scan-depth 0: SummaryFold (--cache off) and indexed Summary (--cache on) agree.
    let scope0 = Scope { max_depth: Some(0), ..Scope::default() };
    let basis0 = Basis::new(root.path().into(), scope0, AnalysisSet::NONE);
    let sum_query =
        Query { views: vec![ViewSpec::Summary], format: Format::Json, ..Query::default() };
    let req0 = Request::new(basis0.clone(), sum_query.clone(), now);
    let (off0, off0_save, _) =
        prepare_report(&req0, &Delivery::new(CachePolicy::Off, None)).expect("off0");
    off0_save.join().expect("join");
    let (on0, on0_save, _) =
        prepare_report(&req0, &Delivery::new(CachePolicy::On, Some(cache_path.clone())))
            .expect("on0");
    on0_save.join().expect("join");
    let Section::Summary(s_off0) = &off0.sections[0] else { panic!("summary") };
    let Section::Summary(s_on0) = &on0.sections[0] else { panic!("summary") };
    assert_eq!(s_off0.children_complete, Some(false));
    assert_eq!(s_on0.children_complete, Some(false));
    assert_eq!(s_off0.incomplete_dirs, 0);
    assert_eq!(s_on0.incomplete_dirs, 0);

    // --scan-depth 1: SummaryFold, indexed Summary, walked Summary (--min-size 0), and Tree agree.
    let scope1 = Scope { max_depth: Some(1), ..Scope::default() };
    let basis1 = Basis::new(root.path().into(), scope1, AnalysisSet::NONE);
    let req1_sum = Request::new(basis1.clone(), sum_query, now);
    let (off1, off1_save, _) =
        prepare_report(&req1_sum, &Delivery::new(CachePolicy::Off, None)).expect("off1");
    off1_save.join().expect("join");
    let (on1, on1_save, _) =
        prepare_report(&req1_sum, &Delivery::new(CachePolicy::On, Some(cache_path))).expect("on1");
    on1_save.join().expect("join");

    let mut walked_query =
        Query { views: vec![ViewSpec::Summary], format: Format::Json, ..Query::default() };
    walked_query.selection.filter.min_size = Some(0);
    let (walked1, walked1_save, _) = prepare_report(
        &Request::new(basis1.clone(), walked_query, now),
        &Delivery::new(CachePolicy::Off, None),
    )
    .expect("walked1");
    walked1_save.join().expect("join");
    let (tree1, tree1_save, _) = prepare_report(
        &Request::new(
            basis1,
            Query { views: vec![ViewSpec::Tree], format: Format::Json, ..Query::default() },
            now,
        ),
        &Delivery::new(CachePolicy::Off, None),
    )
    .expect("tree1");
    tree1_save.join().expect("join");

    let Section::Summary(s_off1) = &off1.sections[0] else { panic!("summary") };
    let Section::Summary(s_on1) = &on1.sections[0] else { panic!("summary") };
    let Section::Summary(s_walk1) = &walked1.sections[0] else { panic!("summary") };
    let Section::Tree { root: Some(t_root1), .. } = &tree1.sections[0] else { panic!("tree") };
    for (label, dirs, inc, cc) in [
        ("off", s_off1.dirs, s_off1.incomplete_dirs, s_off1.children_complete),
        ("on", s_on1.dirs, s_on1.incomplete_dirs, s_on1.children_complete),
        ("walked", s_walk1.dirs, s_walk1.incomplete_dirs, s_walk1.children_complete),
        ("tree", t_root1.dirs, t_root1.incomplete_dirs, t_root1.children_complete),
    ] {
        assert_eq!((dirs, inc, cc), (3, 3, Some(true)), "tier={label}");
    }
}

#[test]
fn review_a2_b1_b3_b5_report_filter_parity_custom_registry_and_missing_anchor() {
    let root = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(root.path().join("excluded/sub")).expect("excluded");
    fs::write(root.path().join("excluded/sub/file.rs"), b"fn e() {}").expect("e");
    fs::create_dir_all(root.path().join("src")).expect("src");
    fs::write(root.path().join("src/lib.rs"), b"fn lib() {}").expect("lib");
    fs::write(root.path().join("src/pkg.zip"), b"zip!").expect("zip");
    fs::write(root.path().join("src/huge.bin"), vec![b'z'; 20_000]).expect("huge");

    let registry = Arc::new(TypeRegistry::from_manifest(CUSTOM_REGISTRY).expect("custom registry"));
    let opened = open_settled(
        root.path(),
        OpenOptions { types: Some(registry.clone()), ..OpenOptions::default() },
        true,
    );
    let now = SystemTime::now();

    // A2.1: excluded ancestor above `subtree` prunes Report just like Flat/Aggregate.
    for excl in ["excluded", "sub"] {
        let mut f = Filter::default();
        f.subtree = Some(SubtreeScope::new(PortablePath::parse("excluded/sub").expect("p")));
        f.exclude = vec![Pattern::parse(excl).expect("pat")];
        let mut q = Query {
            views: vec![ViewSpec::Summary, ViewSpec::Files],
            format: Format::Json,
            ..Query::default()
        };
        q.selection.filter = f.clone();
        let resp = opened
            .read(ReadRequest {
                projections: vec![
                    ReadProjection::Flat {
                        filter: f.clone(),
                        shape: RowShape::Compact,
                        page: PageRequest { limit: 64, max_work: 10_000 },
                    },
                    ReadProjection::Aggregate { filter: f, count_cap: 64, max_work: 10_000 },
                    ReadProjection::Report(ReportRequest::new(q, now, 10_000)),
                ],
                expected: None,
            })
            .expect("excl subtree read");
        let ProjectionResult::Flat(flat) = &resp.results[0] else { panic!("flat") };
        let ProjectionResult::Aggregate(agg) = &resp.results[1] else { panic!("agg") };
        let ProjectionResult::Report(report_out) = &resp.results[2] else { panic!("rep") };
        let Section::Summary(sum) = &report_out.sections[0] else { panic!("sum") };
        let Section::Files { rows, .. } = &report_out.sections[1] else { panic!("files") };
        assert!(flat.rows.is_empty(), "excl={excl}");
        assert_eq!(count_value(agg), 0, "excl={excl}");
        assert_eq!(sum.files, 0, "excl={excl}");
        assert!(rows.is_empty(), "excl={excl}");
    }

    // A2.2: subtree_include_self=true counts `src` in SummaryRow.dirs.
    let mut self_q = Query {
        views: vec![ViewSpec::Summary, ViewSpec::Files],
        format: Format::Json,
        ..Query::default()
    };
    self_q.selection.filter.subtree =
        Some(SubtreeScope::including_self(PortablePath::parse("src").expect("src")));
    let self_response = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Report(ReportRequest::new(self_q, now, 10_000))],
            expected: None,
        })
        .expect("self read");
    let ProjectionResult::Report(self_report) = &self_response.results[0] else { panic!("rep") };
    let Section::Summary(self_sum) = &self_report.sections[0] else { panic!("sum") };
    let Section::Files { rows: self_rows, .. } = &self_report.sections[1] else { panic!("files") };
    assert_eq!(self_sum.dirs, 1, "subtree_include_self must tally src in SummaryRow.dirs");
    assert_eq!(self_sum.files, 3);
    assert!(self_rows.iter().any(|r| r.portable_path().as_str() == "src"));

    // B1: Custom TypeRegistry works across Flat, Aggregate, and Report (OpenedIndex & retained Index).
    let mut custom_f = Filter::default();
    custom_f.kind_ids = vec!["rust-src".to_owned()];
    custom_f.family_ids = vec!["compressed".to_owned()];
    let mut custom_q =
        Query { views: vec![ViewSpec::Files], format: Format::Json, ..Query::default() };
    custom_q.selection.filter = custom_f.clone();
    let custom_resp = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::Flat {
                    filter: custom_f.clone(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 64, max_work: 10_000 },
                },
                ReadProjection::Aggregate {
                    filter: custom_f.clone(),
                    count_cap: 64,
                    max_work: 10_000,
                },
                ReadProjection::Report(ReportRequest::new(custom_q.clone(), now, 10_000)),
            ],
            expected: None,
        })
        .expect("custom registry read");
    let ProjectionResult::Flat(c_flat) = &custom_resp.results[0] else { panic!("flat") };
    let ProjectionResult::Aggregate(c_agg) = &custom_resp.results[1] else { panic!("agg") };
    let ProjectionResult::Report(c_rep) = &custom_resp.results[2] else { panic!("rep") };
    let Section::Files { rows: c_rows, .. } = &c_rep.sections[0] else { panic!("files") };
    assert_eq!(c_flat.rows.len(), 3);
    assert_eq!(count_value(c_agg), 3);
    assert_eq!(c_rows.len(), 3);

    // Default-only ID ("rust") is refused cleanly as InvalidRequest on custom registry.
    let mut bad_q =
        Query { views: vec![ViewSpec::Files], format: Format::Json, ..Query::default() };
    bad_q.selection.filter.kind_ids = vec!["rust".to_owned()];
    let bad_err = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Report(ReportRequest::new(bad_q, now, 10_000))],
            expected: None,
        })
        .expect_err("default-only kind_id must fail on custom registry");
    assert!(matches!(bad_err, fdu_core::Error::InvalidRequest(_)), "got {bad_err:?}");

    // Direct retained Index query::report also respects custom TypeRegistry (Basis::held_by).
    let custom_scope = Scope { types: Some(registry), ..Scope::default() };
    let custom_basis = Basis::new(root.path().into(), custom_scope, AnalysisSet::NONE);
    let (retained_idx, _) =
        fdu_core::open(&custom_basis, &Delivery::new(CachePolicy::Off, None)).expect("open");
    let retained_request = Request::new(custom_basis, custom_q, now);
    let retained_report = fdu_core::query::report(&retained_idx, &retained_request, now, None)
        .expect("retained custom registry report");
    let Section::Files { rows: r_rows, .. } = &retained_report.sections[0] else { panic!("files") };
    assert_eq!(r_rows.len(), 3);

    // B3: DirectoryMetricBasis::Own with max_size=500 must NOT pull huge.bin into Summary/Tree/Ext.
    let mut own_f = Filter::default();
    own_f.size = SizeMetric::Apparent;
    own_f.max_size = Some(500);
    own_f.directory_metrics = DirectoryMetricBasis::Own;
    let mut own_q = Query {
        views: vec![ViewSpec::Summary, ViewSpec::Files, ViewSpec::Extensions],
        format: Format::Json,
        ..Query::default()
    };
    own_q.selection.filter = own_f.clone();
    let own_resp = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::Flat {
                    filter: own_f.clone(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 64, max_work: 10_000 },
                },
                ReadProjection::Aggregate { filter: own_f, count_cap: 64, max_work: 10_000 },
                ReadProjection::Report(ReportRequest::new(own_q, now, 10_000)),
            ],
            expected: None,
        })
        .expect("own max_size read");
    let ProjectionResult::Flat(o_flat) = &own_resp.results[0] else { panic!("flat") };
    let ProjectionResult::Aggregate(o_agg) = &own_resp.results[1] else { panic!("agg") };
    let ProjectionResult::Report(o_rep) = &own_resp.results[2] else { panic!("rep") };
    let Section::Summary(o_sum) = &o_rep.sections[0] else { panic!("sum") };
    let Section::Files { rows: o_rows, .. } = &o_rep.sections[1] else { panic!("files") };
    let Section::Extensions { rows: o_exts, .. } = &o_rep.sections[2] else { panic!("exts") };
    assert_eq!(o_flat.rows.len(), o_rows.len());
    assert_eq!(count_value(o_agg), o_rows.len() as u64);
    assert_eq!(o_sum.files, 3, "huge.bin (20_000 B) must not be counted under Own max_size=500");
    assert!(o_sum.bytes < 500, "bytes={}", o_sum.bytes);
    assert!(o_exts.iter().all(|e| e.extension != ".bin"), "exts={o_exts:?}");

    opened.close().expect("close");

    // B5: Missing subtree anchor in multi-root report preserves verified ignored share.
    let r1 = tempfile::tempdir().expect("r1");
    let r2 = tempfile::tempdir().expect("r2");
    fs::write(r1.path().join(".gitignore"), b"*.log\n").expect("gi1");
    fs::create_dir(r1.path().join("only_here")).expect("only_here");
    fs::write(r1.path().join("only_here/a.log"), b"12345678").expect("log");
    fs::write(r1.path().join("only_here/b.txt"), b"ok").expect("txt");
    fs::write(r2.path().join(".gitignore"), b"*.log\n").expect("gi2");
    fs::write(r2.path().join("other.txt"), b"other").expect("other");

    let roots = fdu_core::query::Roots::resolve(&[r1.path(), r2.path()]).expect("roots");
    let mut multi_q = Query {
        views: vec![ViewSpec::Summary, ViewSpec::Tree],
        format: Format::Json,
        ..Query::default()
    };
    multi_q.selection.filter.subtree =
        Some(SubtreeScope::new(PortablePath::parse("only_here").expect("only_here")));
    let b1 = Basis::new(r1.path().into(), Scope::default(), AnalysisSet::NONE);
    let b2 = Basis::new(r2.path().into(), Scope::default(), AnalysisSet::NONE);
    let (i1, _) = fdu_core::open(&b1, &Delivery::new(CachePolicy::Off, None)).expect("i1");
    let (i2, _) = fdu_core::open(&b2, &Delivery::new(CachePolicy::Off, None)).expect("i2");
    let multi_request = Request::new(b1, multi_q, now);
    let multi_report =
        fdu_core::query::report_roots(&[&i1, &i2], &roots, &multi_request, now, None)
            .expect("multi");
    let Section::Summary(m_sum) = &multi_report.sections[0] else { panic!("sum") };
    let Section::Tree { roots: Some(m_roots), .. } = &multi_report.sections[1] else {
        panic!("tree roots")
    };
    assert_eq!(m_sum.ignored.expect("verified multi-root summary ignored").files, 1);
    assert_eq!(m_sum.children_complete, Some(true));
    assert_eq!(
        m_roots
            .total
            .expect("total")
            .ignored
            .expect("verified multi-root tree total ignored")
            .files,
        1
    );
}

#[cfg(unix)]
#[test]
fn review_a3_a4_b2_b4_unreadable_gitignore_partial_max_size_and_symlink_tree_accounting() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    // A4 + B4: Explicit symlink leaves in Tree never corrupt omission bytes, never print
    // "0 files" or clamped "100%", are not hidden by regular-file share threshold, and
    // emit measures=None under --analyze lines.
    let sym_root = tempfile::tempdir().expect("sym_root");
    fs::write(sym_root.path().join("tiny.txt"), b"0123456789").expect("tiny");
    fs::create_dir(sym_root.path().join("only_links")).expect("only_links");
    let long_target = "a".repeat(80);
    symlink(&long_target, sym_root.path().join("long-link")).expect("long-link");
    symlink(&long_target, sym_root.path().join("only_links/sub-link")).expect("sub-link");

    let now = SystemTime::now();
    let basis_no_ctrl = Basis::new(
        sym_root.path().into(),
        Scope { read_controls: false, ..Scope::default() },
        AnalysisSet::parse("lines").expect("lines"),
    );
    let (idx_no_ctrl, _) =
        fdu_core::open(&basis_no_ctrl, &Delivery::new(CachePolicy::Off, None)).expect("open");

    // depth=0 omission of symlink leaves has 0 bytes and ignored=None under read_controls=false.
    let mut depth0_q =
        Query { views: vec![ViewSpec::Tree], format: Format::Json, ..Query::default() };
    depth0_q.selection.filter.kinds = vec![EntryKind::Symlink];
    depth0_q.selection.depth = Some(fdu_core::query::Bound::Limit(0));
    let depth0_rep = fdu_core::query::report(
        &idx_no_ctrl,
        &Request::new(basis_no_ctrl.clone(), depth0_q, now),
        now,
        None,
    )
    .expect("depth0");
    let Section::Tree { root: Some(d0_root), .. } = &depth0_rep.sections[0] else { panic!("tree") };
    assert_eq!(d0_root.bytes, 0);
    assert_eq!(d0_root.omissions.len(), 1);
    assert_eq!(d0_root.omissions[0].bytes, Some(0));
    assert_eq!(d0_root.omissions[0].ignored, None);

    // kinds=[File, Symlink] with --analyze lines: keeps both long-link and only_links/sub-link,
    // sets measures=None on symlink leaves, and renders "—" without "0 files" in text tree.
    let mut mixed_q =
        Query { views: vec![ViewSpec::Tree], format: Format::Text, ..Query::default() };
    mixed_q.selection.filter.kinds = vec![EntryKind::File, EntryKind::Symlink];
    mixed_q.selection.filter.size = SizeMetric::Apparent;
    let mixed_rep = fdu_core::query::report(
        &idx_no_ctrl,
        &Request::new(basis_no_ctrl, mixed_q, now),
        now,
        None,
    )
    .expect("mixed");
    let Section::Tree { root: Some(m_root), .. } = &mixed_rep.sections[0] else { panic!("tree") };
    let link_node = m_root.children.iter().find(|n| n.name == "long-link").expect("long-link");
    assert!(link_node.measures.is_none(), "symlink leaf must not emit content measures");
    let only_links_node =
        m_root.children.iter().find(|n| n.name == "only_links").expect("only_links not omitted");
    assert!(only_links_node.children.iter().any(|n| n.name == "sub-link"));
    let text =
        render_with_options(&mixed_rep, Format::Text, RenderOptions::default()).expect("txt");
    let link_line = text.lines().find(|line| line.contains("long-link")).expect("long-link line");
    assert!(!link_line.contains("0 files"), "symlink leaf printed 0 files: {link_line}");
    assert!(link_line.contains('—'), "symlink leaf must render dash share: {link_line}");

    // Permission-dependent checks for A3 (chmod 000 .gitignore) and B2 (partial dir max_size).
    let perm_root = tempfile::tempdir().expect("perm_root");
    fs::create_dir_all(perm_root.path().join("bad")).expect("bad");
    let bad_gi = perm_root.path().join("bad/.gitignore");
    fs::write(&bad_gi, b"*.log\n").expect("bad gi");
    fs::write(perm_root.path().join("bad/x.txt"), b"x").expect("x");
    fs::create_dir_all(perm_root.path().join("parent/locked")).expect("locked");
    fs::write(perm_root.path().join("parent/locked/huge.bin"), vec![b'h'; 50_000]).expect("huge");
    fs::write(perm_root.path().join("parent/tiny.txt"), b"0123456789").expect("tiny");

    fs::set_permissions(&bad_gi, fs::Permissions::from_mode(0o000)).expect("chmod 000 gi");
    fs::set_permissions(perm_root.path().join("parent/locked"), fs::Permissions::from_mode(0o000))
        .expect("chmod 000 locked");
    let can_read_000 =
        fs::read(&bad_gi).is_ok() || fs::read_dir(perm_root.path().join("parent/locked")).is_ok();
    if can_read_000 {
        let _ = fs::set_permissions(&bad_gi, fs::Permissions::from_mode(0o644));
        let _ = fs::set_permissions(
            perm_root.path().join("parent/locked"),
            fs::Permissions::from_mode(0o755),
        );
        if std::env::var_os("FDU_TEST_ALLOW_NO_PERMISSION_BITS").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            return;
        }
        panic!("permission fixture precondition failed: host ignores mode-000 permissions");
    }

    let perm_basis = Basis::new(perm_root.path().into(), Scope::default(), AnalysisSet::NONE);
    let (perm_idx, _) =
        fdu_core::open(&perm_basis, &Delivery::new(CachePolicy::Off, None)).expect("open perm");

    // A3: unreadable .gitignore yields ignored=None AND ignored_from=Unknown.
    let mut if_q = Query { views: vec![ViewSpec::Files], format: Format::Json, ..Query::default() };
    if_q.selection.include_ignored_from = true;
    let if_rep =
        fdu_core::query::report(&perm_idx, &Request::new(perm_basis.clone(), if_q, now), now, None)
            .expect("if_rep");
    let Section::Files { rows: if_rows, .. } = &if_rep.sections[0] else { panic!("files") };
    let bad_x = if_rows.iter().find(|r| r.portable_path().as_str() == "bad/x.txt").expect("bad/x");
    assert_eq!(bad_x.ignored, None);
    assert_eq!(bad_x.ignored_from(), Some(IgnoredFrom::Unknown));

    // B2: max_size on Subtree basis must NOT admit incomplete `parent` or `parent/locked`.
    let mut b2_q = Query { views: vec![ViewSpec::Files], format: Format::Json, ..Query::default() };
    b2_q.selection.filter.kinds = vec![EntryKind::Dir];
    b2_q.selection.filter.size = SizeMetric::Apparent;
    b2_q.selection.filter.max_size = Some(100);
    b2_q.selection.filter.directory_metrics = DirectoryMetricBasis::Subtree;
    let b2_rep =
        fdu_core::query::report(&perm_idx, &Request::new(perm_basis, b2_q, now), now, None)
            .expect("b2_rep");
    let Section::Files { rows: b2_rows, .. } = &b2_rep.sections[0] else { panic!("files") };
    let admitted: Vec<String> = b2_rows.iter().map(|r| r.portable_path().into_string()).collect();
    assert!(
        !admitted.iter().any(|p| p == "parent"),
        "incomplete parent admitted under max_size: {admitted:?}"
    );
    assert!(
        !admitted.iter().any(|p| p == "parent/locked"),
        "incomplete parent/locked admitted under max_size: {admitted:?}"
    );

    // Restore permissions so tempdir cleanup succeeds.
    let _ = fs::set_permissions(&bad_gi, fs::Permissions::from_mode(0o644));
    let _ = fs::set_permissions(
        perm_root.path().join("parent/locked"),
        fs::Permissions::from_mode(0o755),
    );
}
