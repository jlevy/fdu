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
    IgnoredEntries, NameIdentity, NamePredicate, Pattern, PortablePathPrefix, Query, Request,
    Scope, Section, ShareThreshold, SizeMetric, SubtreeScope, TimeWindow, Times, ViewSpec,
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
    own_dir_filter.directory_metrics = Some(DirectoryMetricBasis::Own);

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
    subtree_dir_filter.directory_metrics = Some(DirectoryMetricBasis::Subtree);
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

    // Lexical PortablePathPrefix("src") matches both `src` and `src-old`.
    let mut prefix_filter = Filter::default();
    prefix_filter.path_prefix = Some(PortablePathPrefix::parse("src").expect("prefix"));
    let prefix_resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Flat {
                filter: prefix_filter,
                shape: RowShape::Compact,
                page: PageRequest { limit: 64, max_work: 100 },
            }],
            expected: None,
        })
        .expect("prefix read");
    let ProjectionResult::Flat(prefix_flat) = &prefix_resp.results[0] else {
        panic!("expected flat");
    };
    let paths: Vec<&str> = prefix_flat.rows.iter().map(|r| r.portable_path.as_str()).collect();
    assert!(paths.contains(&"src/a.rs"));
    assert!(paths.contains(&"src-old/legacy.rs"));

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
