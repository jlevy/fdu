//! Phase 2 witness tests (`A1`, `A2`, `A8`, `A9`, `A10`): live position-resumable
//! continuations, transactional rollback, batched `LookupMany`, cut-accurate bounded and
//! impact-only change polls, and authoritative structured `Impact` convergence.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::num::NonZeroU32;
use std::path::Path;
use std::time::{Duration, Instant};

use fdu_core::query::{Bound, Delivery, Filter, NamePredicate};
use fdu_core::{
    CachePolicy, ChangeCancel, ChangeDetail, ChangeOutcome, ChangeRequest, ContinuePolicy,
    Coverage, EntryKind, EntryPath, EntryValue, Error, Impact, Knowledge, LifecyclePhase,
    LimitedProjection, MAX_ANCESTOR_PATHS, MAX_CHANGED_PATHS, MAX_CONTINUATIONS, MAX_LOOKUP_PATHS,
    MAX_REMOVED_SUBTREES, ObservationState, OpenOptions, OpenedIndex, PageRequest, PortablePath,
    ProjectionRefusal, ProjectionResult, QueryLimit, ReadProjection, ReadRequest, RowShape,
};

fn open_and_wait(root: &Path, options: OpenOptions) -> OpenedIndex {
    let mut delivery = Delivery::new(CachePolicy::Off, None);
    delivery.batch_size = options.batch_size;
    let plan = options.plan(root, &delivery).expect("plan");
    let opened = OpenedIndex::open(&plan, options).expect("open");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let resp = opened.read(ReadRequest::default()).expect("state");
        if resp.state.phase != LifecyclePhase::Discovering {
            assert_eq!(resp.state.coverage, Coverage::Complete);
            return opened;
        }
        assert!(Instant::now() < deadline, "discovery did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn read_all_flat(opened: &OpenedIndex, filter: Filter) -> BTreeMap<PortablePath, (EntryKind, u64)> {
    let resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Flat {
                filter,
                shape: RowShape::Compact,
                page: PageRequest { limit: fdu_core::MAX_PAGE_ROWS, max_work: 1_000_000 },
            }],
            expected: None,
        })
        .expect("flat cold read");
    let ProjectionResult::Flat(page) = &resp.results[0] else {
        panic!("expected flat page");
    };
    assert!(page.next.is_none(), "fixture fits in one page");
    page.rows.iter().map(|row| (row.portable_path.clone(), (row.kind, row.attrs.size))).collect()
}

/// Apply one live `Impact` + `LookupMany` step to a client's portable-path catalog,
/// strictly following `A9` rules: prefix tombstones first, then exact upserts (evicting
/// prior file records when an exact path becomes a non-file), then ancestor rollups.
fn apply_impact_delta(
    opened: &OpenedIndex,
    catalog: &mut BTreeMap<PortablePath, (EntryKind, u64)>,
    impact: &Impact,
) {
    if impact.all_dirty {
        *catalog = read_all_flat(opened, Filter::default());
        return;
    }
    // 1. Prefix tombstones FIRST.
    for prefix in &impact.removed_subtrees {
        catalog.retain(|path, _| !Impact::is_subtree_prefix(prefix, path));
    }
    // 2. Single batched LookupMany for exact changes + ancestors (proven <= MAX_LOOKUP_PATHS).
    let mut to_lookup: Vec<EntryPath> =
        Vec::with_capacity(impact.changed_paths.len().saturating_add(impact.ancestor_paths.len()));
    for p in &impact.changed_paths {
        to_lookup.push(EntryPath::portable(p.clone()));
    }
    for p in &impact.ancestor_paths {
        to_lookup.push(EntryPath::portable(p.clone()));
    }
    assert!(to_lookup.len() <= MAX_LOOKUP_PATHS);
    if to_lookup.is_empty() {
        return;
    }
    let resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::lookup_many(to_lookup, RowShape::Full)],
            expected: None,
        })
        .expect("lookup_many");
    let ProjectionResult::LookupMany(values) = &resp.results[0] else {
        panic!("expected LookupMany result");
    };
    for (idx, p) in impact.changed_paths.iter().enumerate() {
        match &values[idx] {
            Knowledge::Present(entry) => {
                if !entry.portable_path.as_str().is_empty() {
                    // Replace prior entry unconditionally (handles file <-> dir kind swaps).
                    catalog.insert(entry.portable_path.clone(), (entry.kind, entry.attrs.size));
                }
            }
            Knowledge::Absent => {
                catalog.remove(p);
            }
            Knowledge::Unknown { .. } => {
                *catalog = read_all_flat(opened, Filter::default());
                return;
            }
        }
    }
}

#[test]
fn continue_policy_fail_restores_token_and_resume_converges_to_cold_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"] {
        std::fs::write(dir.path().join(name), name.as_bytes()).expect("write");
    }
    let opened = open_and_wait(dir.path(), OpenOptions::default());

    let page1_resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Flat {
                filter: Filter::default(),
                shape: RowShape::Compact,
                page: PageRequest { limit: 2, max_work: 100 },
            }],
            expected: None,
        })
        .expect("page 1");
    let ProjectionResult::Flat(page1) = &page1_resp.results[0] else {
        panic!("flat page 1");
    };
    assert_eq!(page1.first_version, page1_resp.version);
    assert_eq!(page1.page_version, page1_resp.version);
    assert!(!page1.mixed_versions);
    let token = page1.next.expect("continuation");
    let mut catalog: BTreeMap<PortablePath, (EntryKind, u64)> =
        page1.rows.iter().map(|r| (r.portable_path.clone(), (r.kind, r.attrs.size))).collect();

    // Mutate behind and ahead of the cursor: edit a.txt, delete c.txt, add f.txt.
    std::fs::write(dir.path().join("a.txt"), b"updated-a").expect("edit a");
    std::fs::remove_file(dir.path().join("c.txt")).expect("remove c");
    std::fs::write(dir.path().join("f.txt"), b"new-f").expect("add f");
    opened
        .refresh(&[
            EntryPath::native("a.txt"),
            EntryPath::native("c.txt"),
            EntryPath::native("f.txt"),
        ])
        .expect("refresh");

    // Default ContinuePolicy::Fail rejects with ContinuationStale AND restores the token.
    let err = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::continue_from(
                token,
                PageRequest { limit: 2, max_work: 100 },
            )],
            expected: None,
        })
        .expect_err("fail policy rejects moved version");
    assert!(matches!(err, Error::ContinuationStale { .. }), "{err:?}");

    // Immediately retrying the exact same token with ContinuePolicy::Resume succeeds!
    let mut next_tok = Some(token);
    while let Some(tok) = next_tok {
        let resp = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::continue_with_policy(
                    tok,
                    PageRequest { limit: 2, max_work: 100 },
                    ContinuePolicy::Resume,
                )],
                expected: None,
            })
            .expect("resume page");
        let ProjectionResult::Flat(page) = &resp.results[0] else {
            panic!("flat resumed page");
        };
        assert_eq!(page.first_version, page1.first_version);
        assert_eq!(page.page_version, resp.version);
        assert!(page.mixed_versions, "mixed_versions stays true for remainder of chain");
        for row in &page.rows {
            catalog.insert(row.portable_path.clone(), (row.kind, row.attrs.size));
        }
        next_tok = page.next;
    }

    // Reconcile from page1.first_version via changes(detail=Impact) + LookupMany -> exact match!
    let poll = opened
        .changes(
            ChangeRequest::new(page1.first_version, Duration::ZERO)
                .with_detail(ChangeDetail::Impact),
        )
        .expect("impact poll");
    let ChangeOutcome::ImpactOnly { impact, .. } = poll.outcome else {
        panic!("expected impact only, got {:?}", poll.outcome);
    };
    apply_impact_delta(&opened, &mut catalog, &impact);
    assert_eq!(catalog, read_all_flat(&opened, Filter::default()));
    opened.close().expect("close");
}

#[test]
fn tree_resume_handles_deleted_parent_ignored_parent_cross_partition_and_bounded_search() {
    let dir = tempfile::tempdir().expect("tempdir");
    // Level 1 dirs: d1, d2, d3, plus file z.txt. Level 2 children inside each.
    for name in ["d1", "d2", "d3"] {
        std::fs::create_dir(dir.path().join(name)).expect("mkdir");
        std::fs::write(dir.path().join(name).join("f1.txt"), b"1").expect("f1");
        std::fs::write(dir.path().join(name).join("f2.txt"), b"2").expect("f2");
    }
    std::fs::write(dir.path().join("z.txt"), b"z").expect("z");

    let opened = open_and_wait(dir.path(), OpenOptions::default());

    // Page 1: read root depth=All, limit=5 -> emits d1, d2, d3, z.txt, d1/f1.txt, stops at d1/f2.txt.
    let p1_resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::tree(
                EntryPath::native(""),
                Bound::All,
                false,
                PageRequest { limit: 5, max_work: 100 },
            )],
            expected: None,
        })
        .expect("tree p1");
    let ProjectionResult::Tree(Knowledge::Present(p1)) = &p1_resp.results[0] else {
        panic!("expected tree p1");
    };
    let names1: Vec<&str> = p1.rows.iter().map(|r| r.portable_path.as_str()).collect();
    assert_eq!(names1, vec!["d1", "d2", "d3", "z.txt", "d1/f1.txt"]);
    let tok = p1.next.expect("p1 continuation");

    // Mutate: delete parent `d1` completely (would have skipped `d2` with `.range(after..).skip(1)`!),
    // ignore `d2` via `.gitignore`, keep `d3` eligible!
    std::fs::remove_dir_all(dir.path().join("d1")).expect("rm d1");
    std::fs::write(dir.path().join(".gitignore"), b"d2/\n").expect("gitignore");
    opened.refresh(&[EntryPath::native("d1"), EntryPath::native(".gitignore")]).expect("refresh");

    // Resume: must recover past deleted `d1`, skip newly ignored `d2`, and emit `d3/f1.txt` & `d3/f2.txt`!
    let p2_resp = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::continue_with_policy(
                tok,
                PageRequest { limit: 10, max_work: 100 },
                ContinuePolicy::Resume,
            )],
            expected: None,
        })
        .expect("tree p2");
    let ProjectionResult::Tree(Knowledge::Present(p2)) = &p2_resp.results[0] else {
        panic!("expected tree p2, got {:?}", p2_resp.results[0]);
    };
    assert!(p2.mixed_versions);
    assert_eq!(p2.first_version, p1.first_version);
    assert_eq!(p2.page_version, p2_resp.version);
    let names2: Vec<&str> = p2.rows.iter().map(|r| r.portable_path.as_str()).collect();
    assert_eq!(names2, vec!["d3/f1.txt", "d3/f2.txt"]);
    assert!(p2.next.is_none());

    // Cross-partition dir -> file replacement (`A2`):
    // Page 1 emits directory `a` in Directories partition and stops at `b`.
    // Then replace directory `a` with regular file `a`.
    let cp_dir = tempfile::tempdir().expect("cp dir");
    std::fs::create_dir(cp_dir.path().join("a")).expect("dir a");
    std::fs::create_dir(cp_dir.path().join("b")).expect("dir b");
    std::fs::write(cp_dir.path().join("c.txt"), b"c").expect("c");
    let cp_opened = open_and_wait(cp_dir.path(), OpenOptions::default());
    let cp1_resp = cp_opened
        .read(ReadRequest {
            projections: vec![ReadProjection::tree(
                EntryPath::native(""),
                Bound::Limit(1),
                true,
                PageRequest { limit: 1, max_work: 100 },
            )],
            expected: None,
        })
        .expect("cp1");
    let ProjectionResult::Tree(Knowledge::Present(cp1)) = &cp1_resp.results[0] else {
        panic!("cp1 tree");
    };
    assert_eq!(cp1.rows[0].portable_path.as_str(), "a");
    assert_eq!(cp1.rows[0].kind, EntryKind::Dir);
    let mut path_keyed: BTreeMap<PortablePath, EntryKind> =
        cp1.rows.iter().map(|r| (r.portable_path.clone(), r.kind)).collect();

    std::fs::remove_dir(cp_dir.path().join("a")).expect("rm dir a");
    std::fs::write(cp_dir.path().join("a"), b"now-a-file").expect("file a");
    cp_opened.refresh(&[EntryPath::native("a")]).expect("refresh a");

    let mut cur = cp1.next;
    while let Some(t) = cur {
        let r = cp_opened
            .read(ReadRequest {
                projections: vec![ReadProjection::continue_with_policy(
                    t,
                    PageRequest { limit: 10, max_work: 100 },
                    ContinuePolicy::Resume,
                )],
                expected: None,
            })
            .expect("cp resume");
        let ProjectionResult::Tree(Knowledge::Present(pg)) = &r.results[0] else {
            panic!("cp tree");
        };
        for row in &pg.rows {
            // Path-keyed replacement evicts prior Dir kind at "a" with new File kind.
            path_keyed.insert(row.portable_path.clone(), row.kind);
        }
        cur = pg.next;
    }
    assert_eq!(path_keyed.get("a"), Some(&EntryKind::File));
    assert_eq!(path_keyed.get("b"), Some(&EntryKind::Dir));
    assert_eq!(path_keyed.get("c.txt"), Some(&EntryKind::File));
    cp_opened.close().expect("close cp");

    // Bounded successor search (`A2`): deleted parent followed by 80 ignored dirs + 1 live dir.
    let wide_dir = tempfile::tempdir().expect("wide dir");
    std::fs::create_dir(wide_dir.path().join("d000")).expect("d000");
    std::fs::write(wide_dir.path().join("d000/a.txt"), b"a").expect("a");
    std::fs::write(wide_dir.path().join("d000/b.txt"), b"b").expect("b");
    let mut gitignore = String::new();
    for i in 1..=80 {
        let name = format!("d{i:03}");
        std::fs::create_dir(wide_dir.path().join(&name)).expect("mkdir");
        let _ = writeln!(gitignore, "{name}/");
    }
    std::fs::create_dir(wide_dir.path().join("d999")).expect("d999");
    std::fs::write(wide_dir.path().join("d999/end.txt"), b"e").expect("end");
    std::fs::write(wide_dir.path().join(".gitignore"), gitignore).expect("gi");
    let wide_opened = open_and_wait(wide_dir.path(), OpenOptions::default());

    // Emit root children (`d000`, `d999`, `.gitignore`) and `d000/a.txt`, stopping at `d000/b.txt`.
    let w1_resp = wide_opened
        .read(ReadRequest {
            projections: vec![ReadProjection::tree(
                EntryPath::native(""),
                Bound::All,
                false,
                PageRequest { limit: 4, max_work: 500 },
            )],
            expected: None,
        })
        .expect("w1");
    let ProjectionResult::Tree(Knowledge::Present(w1)) = &w1_resp.results[0] else {
        panic!("w1 tree");
    };
    assert_eq!(w1.rows.last().expect("last").portable_path.as_str(), "d000/a.txt");
    let wtok = w1.next.expect("wtok");

    // Delete `d000`: recovering past 80 ignored directories with max_work = 8 must hit QueryLimit
    // (NOT scan all 80!) and restore the token for retry with larger max_work.
    std::fs::remove_dir_all(wide_dir.path().join("d000")).expect("rm d000");
    wide_opened.refresh(&[EntryPath::native("d000")]).expect("refresh d000");

    let limited = wide_opened
        .read(ReadRequest {
            projections: vec![ReadProjection::continue_with_policy(
                wtok,
                PageRequest { limit: 10, max_work: 8 },
                ContinuePolicy::Resume,
            )],
            expected: None,
        })
        .expect("bounded recovery");
    assert!(
        matches!(
            limited.results[0],
            ProjectionResult::Limit(limit)
                if limit.projection == LimitedProjection::Tree && limit.rows_visited <= 8
        ),
        "{:?}",
        limited.results[0]
    );

    // Retry the restored token with sufficient max_work: succeeds and reaches d999/end.txt!
    let resumed = wide_opened
        .read(ReadRequest {
            projections: vec![ReadProjection::continue_with_policy(
                wtok,
                PageRequest { limit: 10, max_work: 500 },
                ContinuePolicy::Resume,
            )],
            expected: None,
        })
        .expect("retry recovery");
    let ProjectionResult::Tree(Knowledge::Present(w2)) = &resumed.results[0] else {
        panic!("expected w2 tree, got {:?}", resumed.results[0]);
    };
    let w2_names: Vec<&str> = w2.rows.iter().map(|r| r.portable_path.as_str()).collect();
    assert_eq!(w2_names, vec!["d999/end.txt"]);
    wide_opened.close().expect("close wide");
    opened.close().expect("close");
}

#[test]
fn mixed_read_rolls_back_continuations_on_late_error_and_caps_filter_bytes() {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(dir.path().join(name), b"x").expect("write");
    }
    let opened = open_and_wait(dir.path(), OpenOptions::default());

    let p1 = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Flat {
                filter: Filter::default(),
                shape: RowShape::Compact,
                page: PageRequest { limit: 1, max_work: 100 },
            }],
            expected: None,
        })
        .expect("p1");
    let ProjectionResult::Flat(flat1) = &p1.results[0] else {
        panic!("flat1");
    };
    let tok = flat1.next.expect("tok");

    // Late error on projection 1 (`PathEscapesRoot`) must roll back consumption of `tok`!
    let err = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::continue_from(tok, PageRequest { limit: 1, max_work: 100 }),
                ReadProjection::lookup(EntryPath::native("../escape")),
            ],
            expected: None,
        })
        .expect_err("escape fails whole read");
    assert!(matches!(err, Error::PathEscapesRoot(_)), "{err:?}");

    // `tok` was restored and still delivers page 2 cleanly!
    let p2 = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::continue_from(
                tok,
                PageRequest { limit: 1, max_work: 100 },
            )],
            expected: None,
        })
        .expect("retried tok after rollback");
    let ProjectionResult::Flat(flat2) = &p2.results[0] else {
        panic!("expected flat2, got {:?}", p2.results[0]);
    };
    assert_eq!(flat2.rows[0].portable_path.as_str(), "b.txt");

    // Large Filter payload in continuation hits ContinuationRecordLimit.
    let huge_names: Vec<NamePredicate> = (0..4_500)
        .map(|i| NamePredicate::ExactName(format!("padding-filter-name-{i:06}.txt")))
        .collect();
    let mut filter = Filter::default();
    filter.names = huge_names;
    filter.names.push(NamePredicate::ExactName("a.txt".to_owned()));
    filter.names.push(NamePredicate::ExactName("b.txt".to_owned()));
    let oversized = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::Flat {
                filter,
                shape: RowShape::Compact,
                page: PageRequest { limit: 1, max_work: 100 },
            }],
            expected: None,
        })
        .expect("oversized continuation refuses single projection");
    assert!(matches!(
        oversized.results[0],
        ProjectionResult::Refused(ProjectionRefusal::ContinuationRecordLimit { .. })
    ));
    opened.close().expect("close");
}

#[test]
fn cut_accurate_bounded_and_impact_only_polls_never_leak_future_state() {
    let dir = tempfile::tempdir().expect("tempdir");
    for i in 0..8 {
        std::fs::write(dir.path().join(format!("f{i}.txt")), b"hello").expect("write");
    }
    let options = OpenOptions { batch_size: 2, ..OpenOptions::default() };
    let opened = open_and_wait(dir.path(), options);
    let head = opened.read(ReadRequest::default()).expect("head");
    assert_eq!(head.state.phase, LifecyclePhase::Ready);
    assert_eq!(head.state.observation, ObservationState::Disabled);

    // Start from Clock::ZERO after discovery already finished: stepping max_commits = 1
    // must report `LifecyclePhase::Discovering` on every discovery commit and `Ready` only
    // at the final `DiscoveryTransition::Finish` commit — never leaking `Ready` early (`A8`)!
    let mut cursor = head.version;
    cursor.sequence = fdu_core::Clock::ZERO;
    let unbounded =
        opened.changes(ChangeRequest::new(cursor, Duration::ZERO)).expect("unbounded reference");
    let ChangeOutcome::Changes { commits: all_commits, impact: all_impact, .. } = unbounded.outcome
    else {
        panic!("expected commits");
    };
    assert!(all_commits.len() >= 3, "expected multiple discovery + finish commits");

    let mut stepped_commits = Vec::new();
    let mut saw_discovering = false;
    let mut saw_ready = false;
    let mut step_cursor = cursor;
    loop {
        let poll = opened
            .changes(
                ChangeRequest::new(step_cursor, Duration::ZERO)
                    .with_max_commits(NonZeroU32::new(1).expect("nonzero")),
            )
            .expect("stepped poll");
        assert_eq!(poll.head_version, head.version);
        match poll.outcome {
            ChangeOutcome::Changes { commits, .. } => {
                assert_eq!(commits.len(), 1);
                assert_eq!(poll.work.commits_visited, 1);
                assert_eq!(poll.work.commits_returned, 1);
                assert_eq!(poll.cursor, poll.version);
                assert_eq!(poll.version.sequence, commits[0].clock);
                if poll.version.sequence < poll.head_version.sequence {
                    assert_eq!(
                        poll.state.phase,
                        LifecyclePhase::Discovering,
                        "earlier cut must not leak later Ready state"
                    );
                    saw_discovering = true;
                } else {
                    assert_eq!(poll.state.phase, LifecyclePhase::Ready);
                    saw_ready = true;
                }
                stepped_commits.extend(commits);
                step_cursor = poll.cursor;
            }
            ChangeOutcome::Idle => break,
            other => panic!("unexpected outcome: {other:?}"),
        }
    }
    assert!(saw_discovering && saw_ready);
    assert_eq!(stepped_commits, all_commits);

    // Impact-only poll over the exact same range folds identical impact with 0 cloned commits.
    let impact_poll = opened
        .changes(ChangeRequest::new(cursor, Duration::ZERO).with_detail(ChangeDetail::Impact))
        .expect("impact only");
    assert_eq!(impact_poll.head_version, head.version);
    assert_eq!(impact_poll.version, head.version);
    assert_eq!(impact_poll.work.commits_returned, 0);
    assert_eq!(impact_poll.work.commits_visited, u64::try_from(all_commits.len()).expect("len"));
    let ChangeOutcome::ImpactOnly { first_version, last_version, commit_count, impact, .. } =
        impact_poll.outcome
    else {
        panic!("expected ImpactOnly");
    };
    assert_eq!(first_version.sequence, all_commits.first().expect("first").clock);
    assert_eq!(last_version.sequence, all_commits.last().expect("last").clock);
    assert_eq!(commit_count, u64::try_from(all_commits.len()).expect("len"));
    assert_eq!(impact, all_impact);

    // ChangeCancel ends waiting immediately even with max_commits + Impact detail.
    let cancel = ChangeCancel::new();
    cancel.cancel();
    let cancelled = opened
        .changes_cancellable(
            ChangeRequest::new(head.version, Duration::from_secs(30))
                .with_max_commits(NonZeroU32::new(4).expect("nonzero"))
                .with_detail(ChangeDetail::Impact),
            &cancel,
        )
        .expect("cancelled poll");
    assert!(matches!(cancelled.outcome, ChangeOutcome::Idle));
    assert_eq!(cancelled.cursor, head.version);
    assert_eq!(cancelled.head_version, head.version);

    opened.close().expect("close");
}

#[test]
fn structured_impact_collapses_large_subtree_delete_and_converges_across_churn() {
    const {
        assert!(MAX_REMOVED_SUBTREES + MAX_CHANGED_PATHS + MAX_ANCESTOR_PATHS <= MAX_LOOKUP_PATHS);
    }

    let dir = tempfile::tempdir().expect("tempdir");
    // Build a 500-file directory (`big`) with 30 nested subdirs plus workspace entries.
    for sub in 0..25 {
        let subdir = dir.path().join("big").join(format!("s{sub:02}"));
        std::fs::create_dir_all(&subdir).expect("mkdir");
        for f in 0..20 {
            std::fs::write(subdir.join(format!("f{f:02}.txt")), b"payload").expect("write");
        }
    }
    std::fs::create_dir_all(dir.path().join("recreate")).expect("recreate");
    std::fs::write(dir.path().join("recreate/old.py"), b"old").expect("old");
    std::fs::write(dir.path().join("swap"), b"was-file").expect("swap");
    std::fs::write(dir.path().join("rename_old.rs"), b"fn a(){}").expect("rename");
    std::fs::write(dir.path().join("debug.log"), b"log").expect("log");

    let opened = open_and_wait(dir.path(), OpenOptions::default());
    let mut catalog = read_all_flat(&opened, Filter::default());
    let mut cursor = opened.read(ReadRequest::default()).expect("cursor").change_cursor;

    // 1. Delete the entire 500-file directory `big`: must collapse to ONE `removed_subtrees`
    //    entry (`"big"`) WITHOUT escalating to `all_dirty` (`A9`)!
    std::fs::remove_dir_all(dir.path().join("big")).expect("rm big");
    let receipt = opened.refresh(&[EntryPath::native("big")]).expect("refresh big");
    assert!(!receipt.impact.all_dirty, "500-file subtree delete must collapse before overflow");
    assert_eq!(
        receipt.impact.removed_subtrees,
        vec![PortablePath::parse("big").expect("portable")]
    );
    assert_eq!(receipt.impact.changed_paths, Vec::<PortablePath>::new());
    assert_eq!(receipt.impact.ancestor_paths, vec![PortablePath::parse("").expect("root")]);

    let poll1 = opened
        .changes(ChangeRequest::new(cursor, Duration::ZERO).with_detail(ChangeDetail::Impact))
        .expect("poll1");
    let ChangeOutcome::ImpactOnly { impact, .. } = poll1.outcome else { panic!("impact1") };
    apply_impact_delta(&opened, &mut catalog, &impact);
    cursor = poll1.cursor;
    assert_eq!(catalog, read_all_flat(&opened, Filter::default()));

    // 2. Remove-and-recreate (`recreate/old.py` -> `recreate/new.py`), file-to-dir swap
    //    (`swap` -> `swap/child.rs`), rename (`rename_old.rs` -> `rename_new.rs`), and
    //    `.gitignore` ignore retagging (`debug.log`) across multiple commits merged in one poll!
    std::fs::remove_dir_all(dir.path().join("recreate")).expect("rm recreate");
    opened.refresh(&[EntryPath::native("recreate")]).expect("refresh rm recreate");

    std::fs::create_dir_all(dir.path().join("recreate")).expect("mkdir recreate");
    std::fs::write(dir.path().join("recreate/new.py"), b"new").expect("new.py");
    std::fs::remove_file(dir.path().join("swap")).expect("rm file swap");
    std::fs::create_dir(dir.path().join("swap")).expect("mkdir swap");
    std::fs::write(dir.path().join("swap/child.rs"), b"child").expect("child");
    std::fs::rename(dir.path().join("rename_old.rs"), dir.path().join("rename_new.rs"))
        .expect("rename");
    std::fs::write(dir.path().join(".gitignore"), b"*.log\n").expect("gitignore");
    opened
        .refresh(&[
            EntryPath::native("recreate"),
            EntryPath::native("swap"),
            EntryPath::native("rename_old.rs"),
            EntryPath::native("rename_new.rs"),
            EntryPath::native(".gitignore"),
        ])
        .expect("refresh mutations");

    // Poll merged Impact across both refreshes!
    let poll2 = opened
        .changes(ChangeRequest::new(cursor, Duration::ZERO).with_detail(ChangeDetail::Impact))
        .expect("poll2");
    let ChangeOutcome::ImpactOnly { impact: impact2, .. } = poll2.outcome else {
        panic!("impact2");
    };
    assert!(!impact2.all_dirty);
    assert!(impact2.removed_subtrees.contains(&PortablePath::parse("recreate").expect("p")));
    assert!(impact2.removed_subtrees.contains(&PortablePath::parse("rename_old.rs").expect("p")));
    assert!(impact2.changed_paths.contains(&PortablePath::parse("recreate/new.py").expect("p")));
    assert!(impact2.changed_paths.contains(&PortablePath::parse("swap").expect("p")));
    assert!(impact2.changed_paths.contains(&PortablePath::parse("swap/child.rs").expect("p")));
    assert!(impact2.changed_paths.contains(&PortablePath::parse("rename_new.rs").expect("p")));
    assert!(impact2.changed_paths.contains(&PortablePath::parse("debug.log").expect("p")));

    apply_impact_delta(&opened, &mut catalog, &impact2);
    assert_eq!(catalog, read_all_flat(&opened, Filter::default()));
    assert!(!catalog.contains_key("recreate/old.py"));
    assert!(catalog.contains_key("recreate/new.py"));
    assert_eq!(catalog.get("swap").map(|(k, _)| *k), Some(EntryKind::Dir));

    // 3. LookupMany enforces MAX_LOOKUP_PATHS and shapes (`Compact`, `Full`, `*WithIgnoredFrom`).
    let lookup_resp = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::lookup_many(
                    [
                        EntryPath::parse_portable("swap").expect("p"),
                        EntryPath::native("debug.log"),
                        EntryPath::native("absent.txt"),
                    ],
                    RowShape::FullWithIgnoredFrom,
                ),
                ReadProjection::lookup_many([EntryPath::native("swap")], RowShape::Compact),
            ],
            expected: None,
        })
        .expect("lookup_many shapes");
    let ProjectionResult::LookupMany(full_rows) = &lookup_resp.results[0] else {
        panic!("full lookup_many");
    };
    let Knowledge::Present(EntryValue { rollup, children_complete, .. }) = &full_rows[0] else {
        panic!("present swap");
    };
    assert!(rollup.is_some() && children_complete == &Some(true));
    let Knowledge::Present(log_row) = &full_rows[1] else { panic!("present debug.log") };
    assert!(log_row.ignored);
    assert!(log_row.ignored_from.is_some());
    assert!(matches!(full_rows[2], Knowledge::Absent));

    let ProjectionResult::LookupMany(compact_rows) = &lookup_resp.results[1] else {
        panic!("compact lookup_many");
    };
    let Knowledge::Present(compact_swap) = &compact_rows[0] else { panic!("compact swap") };
    assert!(compact_swap.rollup.is_none() && compact_swap.children_complete.is_none());

    let too_many: Vec<EntryPath> =
        (0..=MAX_LOOKUP_PATHS).map(|i| EntryPath::native(format!("p{i}"))).collect();
    let limit_err = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::lookup_many(too_many, RowShape::Compact)],
            expected: None,
        })
        .expect_err("exceeds MAX_LOOKUP_PATHS");
    assert!(matches!(
        limit_err,
        Error::LookupPathLimit { attempted, limit }
            if attempted == MAX_LOOKUP_PATHS + 1 && limit == MAX_LOOKUP_PATHS
    ));
    assert!(limit_err.is_request_bound());

    opened.close().expect("close");
}

/// Review B1 (`Probe 2A` & `Probe 2B`) and Review A7: staged continuation commits keep the
/// live `ContinuationTable` untouched until the entire multi-projection read succeeds, so
/// failed reads never evict unrelated tokens at capacity and earlier projections cannot
/// self-evict a later projection's valid `Continue` token in the same read.
#[test]
fn staged_continuations_never_evict_on_failed_read_or_self_evict_same_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    for i in 0..4 {
        std::fs::write(dir.path().join(format!("f{i}.txt")), b"payload").expect("write");
    }
    let opened = open_and_wait(dir.path(), OpenOptions::default());

    let mint_flat = || {
        let resp = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::Flat {
                    filter: Filter::default(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 1, max_work: 64 },
                }],
                expected: None,
            })
            .expect("mint flat token");
        let ProjectionResult::Flat(page) = &resp.results[0] else { panic!("flat page") };
        page.next.expect("continuation token")
    };

    // Fill the continuation table to exact capacity (`MAX_CONTINUATIONS`).
    let tokens: Vec<_> = (0..MAX_CONTINUATIONS).map(|_| mint_flat()).collect();
    let oldest = tokens[0];
    let second_oldest = tokens[1];

    // Probe 2A (validation failure): failing read at capacity must NOT evict `oldest`.
    let escape_err = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::Flat {
                    filter: Filter::default(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 1, max_work: 64 },
                },
                ReadProjection::lookup(EntryPath::native("../escape")),
            ],
            expected: None,
        })
        .expect_err("path escape fails request");
    assert!(matches!(escape_err, Error::PathEscapesRoot(_)));

    // Probe 2A (post-preflight failure): move version and fail on trailing `Continue(Fail)`,
    // verifying `oldest` is STILL retained in the table and not evicted by projection 0.
    std::fs::write(dir.path().join("bump.txt"), b"x").expect("bump");
    opened.refresh(&[EntryPath::native("bump.txt")]).expect("refresh bump");
    let stale_err = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::Flat {
                    filter: Filter::default(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 1, max_work: 64 },
                },
                ReadProjection::continue_with_policy(
                    tokens[MAX_CONTINUATIONS - 1],
                    PageRequest { limit: 1, max_work: 64 },
                    ContinuePolicy::Fail,
                ),
            ],
            expected: None,
        })
        .expect_err("stale Fail continuation fails request");
    assert!(matches!(stale_err, Error::ContinuationStale { .. }));

    // Probe 2B (same-read self-eviction): at capacity, `[Flat(limit=1), Continue(oldest, Resume)]`
    // must NOT evict `oldest` before projection 1 consumes it.
    let same_read = opened
        .read(ReadRequest {
            projections: vec![
                ReadProjection::Flat {
                    filter: Filter::default(),
                    shape: RowShape::Compact,
                    page: PageRequest { limit: 1, max_work: 64 },
                },
                ReadProjection::continue_with_policy(
                    oldest,
                    PageRequest { limit: 1, max_work: 64 },
                    ContinuePolicy::Resume,
                ),
            ],
            expected: None,
        })
        .expect("same-read Flat + Continue(oldest)");
    assert!(matches!(same_read.results[0], ProjectionResult::Flat(_)));
    assert!(
        matches!(same_read.results[1], ProjectionResult::Flat(_)),
        "oldest token must not be self-evicted: {:?}",
        same_read.results[1]
    );
    // `tokens[MAX_CONTINUATIONS - 1]` was rolled back to the front of the eviction queue by
    // `stale_err`, so committing two new tokens after consuming `oldest` evicts that rolled-back
    // token while leaving `second_oldest` alive until the next net insertion.
    let evicted = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::continue_with_policy(
                tokens[MAX_CONTINUATIONS - 1],
                PageRequest { limit: 1, max_work: 64 },
                ContinuePolicy::Resume,
            )],
            expected: None,
        })
        .expect("read rolled-back token");
    assert!(matches!(
        evicted.results[0],
        ProjectionResult::Refused(ProjectionRefusal::ContinuationUnavailable)
    ));
    let still_alive = opened
        .read(ReadRequest {
            projections: vec![ReadProjection::continue_with_policy(
                second_oldest,
                PageRequest { limit: 1, max_work: 64 },
                ContinuePolicy::Resume,
            )],
            expected: None,
        })
        .expect("read second_oldest");
    assert!(matches!(still_alive.results[0], ProjectionResult::Flat(_)));

    opened.close().expect("close");
}

/// Review A2, A3, and B2: unchanged depth-3+ `Tree` pages do not inflate work counts with
/// redundant ancestor checks (`A2`), and `ContinuePolicy::Resume` enforces `rows_visited <= max_work`
/// consistently across `collect_children` (`B2` Probe 1) and sibling advancement (`A3`).
#[test]
fn tree_resume_bounds_work_honestly_across_ignored_siblings_and_deep_levels() {
    // Part 1 (A2): unchanged depth-3+ Tree paging must not re-check ancestors redundantly.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        for branch in ["a", "b"] {
            let p = dir.path().join("r").join("m").join(branch);
            std::fs::create_dir_all(&p).expect("mkdir");
            std::fs::write(p.join("leaf.txt"), b"x").expect("write");
        }
        let opened = open_and_wait(dir.path(), OpenOptions::default());
        let p1 = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::tree(
                    EntryPath::native(""),
                    Bound::All,
                    true,
                    PageRequest { limit: 4, max_work: 64 },
                )],
                expected: None,
            })
            .expect("page 1");
        let ProjectionResult::Tree(Knowledge::Present(page1)) = &p1.results[0] else {
            panic!("tree page 1");
        };
        let p2 = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::continue_with_policy(
                    page1.next.expect("next"),
                    PageRequest { limit: 4, max_work: 64 },
                    ContinuePolicy::Fail,
                )],
                expected: None,
            })
            .expect("page 2");
        assert!(
            p2.work.rows_visited <= 8,
            "unchanged depth-3 continuation must not inflate rows_visited: {:?}",
            p2.work
        );
        opened.close().expect("close depth-3");
    }

    // Part 2 (A3): deleting the cursor child while `d000` stays alive ahead of 80 ignored
    // sibling directories must stop within `max_work = 8` on `ContinuePolicy::Resume`.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(".gitignore"), "d0[0-8]*\n!d000/\n").expect("gitignore");
        std::fs::create_dir(dir.path().join("d000")).expect("d000");
        std::fs::write(dir.path().join("d000/a.txt"), b"a").expect("a");
        std::fs::write(dir.path().join("d000/b.txt"), b"b").expect("b");
        for i in 1..=80 {
            let ig = dir.path().join(format!("d{i:03}"));
            std::fs::create_dir(&ig).expect("ig");
            std::fs::write(ig.join("x.txt"), b"x").expect("x");
        }
        std::fs::create_dir(dir.path().join("d999")).expect("d999");
        std::fs::write(dir.path().join("d999/end.txt"), b"e").expect("e");

        let opened = open_and_wait(dir.path(), OpenOptions::default());
        // Page 1 (`include_ignored = false`, `limit = 4`): emits `.gitignore`, `d000`, `d999`,
        // then `d000/a.txt`, stopping at `parent = d000, partition = Nondirectories, name = b.txt`.
        let p1 = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::tree(
                    EntryPath::native(""),
                    Bound::All,
                    false,
                    PageRequest { limit: 4, max_work: 200 },
                )],
                expected: None,
            })
            .expect("a3 page 1");
        let ProjectionResult::Tree(Knowledge::Present(page1)) = &p1.results[0] else {
            panic!("a3 tree 1");
        };
        let tok = page1.next.expect("a3 token");

        std::fs::remove_file(dir.path().join("d000/b.txt")).expect("rm b.txt");
        opened.refresh(&[EntryPath::native("d000/b.txt")]).expect("refresh rm");

        let limited = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::continue_with_policy(
                    tok,
                    PageRequest { limit: 4, max_work: 8 },
                    ContinuePolicy::Resume,
                )],
                expected: None,
            })
            .expect("a3 limited");
        let ProjectionResult::Limit(QueryLimit {
            projection: LimitedProjection::Tree,
            max_work,
            rows_visited,
        }) = limited.results[0]
        else {
            panic!("expected Tree QueryLimit, got {:?}", limited.results[0]);
        };
        assert_eq!(max_work, 8);
        assert!(rows_visited <= max_work, "rows_visited ({rows_visited}) > max_work ({max_work})");

        // Token was restored on Limit and succeeds with adequate budget.
        let resumed = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::continue_with_policy(
                    tok,
                    PageRequest { limit: 16, max_work: 200 },
                    ContinuePolicy::Resume,
                )],
                expected: None,
            })
            .expect("a3 retry");
        let ProjectionResult::Tree(Knowledge::Present(page2)) = &resumed.results[0] else {
            panic!("a3 retry page: {:?}", resumed.results[0]);
        };
        assert!(page2.rows.iter().any(|r| r.portable_path.as_str() == "d999/end.txt"));
        opened.close().expect("close a3");
    }

    // Part 3 (B2 Probe 1): `collect_children` skipping ignored children under `mixed_versions`
    // while `rows.is_empty()` must never exceed `page.max_work`.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(".gitignore"), "a/d0[0-5]*\n!a/d000/\n").expect("gitignore");
        std::fs::create_dir_all(dir.path().join("a/d000")).expect("d000");
        std::fs::write(dir.path().join("a/d000/ok.txt"), b"ok").expect("ok");
        for i in 1..=50 {
            std::fs::create_dir(dir.path().join(format!("a/d{i:03}"))).expect("ig sub");
        }
        std::fs::create_dir(dir.path().join("b")).expect("b");
        std::fs::write(dir.path().join("unrelated.txt"), b"u").expect("unrelated");

        let opened = open_and_wait(dir.path(), OpenOptions::default());
        // Page 1 emits `a`, `b`, `.gitignore`, `unrelated.txt`, `a/d000` (5 rows), stopping
        // at `parent = a, name = d001, next_level_first = Some(a/d000)`.
        let p1 = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::tree(
                    EntryPath::native(""),
                    Bound::All,
                    false,
                    PageRequest { limit: 5, max_work: 200 },
                )],
                expected: None,
            })
            .expect("b2 page 1");
        let ProjectionResult::Tree(Knowledge::Present(page1)) = &p1.results[0] else {
            panic!("b2 tree 1");
        };
        let tok = page1.next.expect("b2 token");

        std::fs::write(dir.path().join("unrelated.txt"), b"updated-unrelated").expect("touch");
        opened.refresh(&[EntryPath::native("unrelated.txt")]).expect("refresh unrelated");

        let limited = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::continue_with_policy(
                    tok,
                    PageRequest { limit: 5, max_work: 8 },
                    ContinuePolicy::Resume,
                )],
                expected: None,
            })
            .expect("b2 limited");
        let ProjectionResult::Limit(QueryLimit {
            projection: LimitedProjection::Tree,
            max_work,
            rows_visited,
        }) = limited.results[0]
        else {
            panic!("expected Tree QueryLimit, got {:?}", limited.results[0]);
        };
        assert_eq!(max_work, 8);
        assert!(rows_visited <= max_work, "rows_visited ({rows_visited}) > max_work ({max_work})");

        let resumed = opened
            .read(ReadRequest {
                projections: vec![ReadProjection::continue_with_policy(
                    tok,
                    PageRequest { limit: 5, max_work: 100 },
                    ContinuePolicy::Resume,
                )],
                expected: None,
            })
            .expect("b2 retry");
        let ProjectionResult::Tree(Knowledge::Present(page2)) = &resumed.results[0] else {
            panic!("b2 retry page: {:?}", resumed.results[0]);
        };
        assert!(page2.rows.iter().any(|r| r.portable_path.as_str() == "a/d000/ok.txt"));
        opened.close().expect("close b2");
    }
}
