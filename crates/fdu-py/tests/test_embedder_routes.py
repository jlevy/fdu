"""Route-by-route interactive embedder conformance suite (`fdu-35uw`, `A12`).

Verifies that generic ``fdu`` primitives satisfy every interactive file-browser route
against the built wheel without host workarounds, including >4,096-row catalogs, wide
high-churn trees, 14/16 navigation projection reads, path collision matrices, live
``ContinuePolicy.RESUME`` convergence, cut-accurate bounded/impact polls, structured
``Impact`` tombstones + ``LookupMany``, and durable ``ObservationState``.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from datetime import UTC, datetime
from pathlib import Path

import fdu
from fdu import (
    EntryKind,
    ExtensionLevel,
    ExtensionsSection,
    FilesSection,
    Filter,
    Format,
    IgnoredFromState,
    PortablePath,
    Query,
    Selection,
    SubtreeScope,
    SummarySection,
    TreeSection,
    View,
    opened,
)

FIVE_GROUP_REGISTRY = """\
schema_version = 3
registry_revision = 1
max_extension_components = 2

[[group]]
id = "code"
label = "Code"
order = 10

[[group]]
id = "docs"
label = "Docs"
order = 20

[[group]]
id = "data"
label = "Data"
order = 30

[[group]]
id = "media"
label = "Media"
order = 40

[[group]]
id = "other"
label = "Other"
order = 50

[[family]]
id = "programming"
label = "Programming"
group = "code"
order = 100
hue = 210.0

[[family]]
id = "prose"
label = "Prose"
group = "docs"
order = 200
hue = 120.0

[[family]]
id = "structured"
label = "Structured"
group = "data"
order = 300
hue = 45.0

[[family]]
id = "images"
label = "Images"
group = "media"
order = 400
hue = 300.0

[[kind]]
id = "python"
family = "programming"
content_family = "code"
extensions = ["py"]
filenames = []
shebangs = []
priority = 100

[[kind]]
id = "markdown"
family = "prose"
content_family = "prose"
extensions = ["md"]
filenames = []
shebangs = []
priority = 100

[[kind]]
id = "json"
family = "structured"
content_family = "data"
extensions = ["json"]
filenames = []
shebangs = []
priority = 100

[[kind]]
id = "png"
family = "images"
content_family = "binary"
extensions = ["png"]
filenames = []
shebangs = []
priority = 100
"""


def _settle(index: opened.OpenedIndex, *, timeout_s: float = 15.0) -> opened.ReadResponse:
    deadline = time.monotonic() + timeout_s
    while True:
        state = index.state()
        if state.state.phase is not opened.LifecyclePhase.DISCOVERING:
            return state
        assert time.monotonic() < deadline, "opened index discovery did not settle"
        index.changes(state.change_cursor, timeout=0.05)


def _cold_flat_catalog(index: opened.OpenedIndex) -> dict[PortablePath, tuple[EntryKind, int]]:
    catalog: dict[PortablePath, tuple[EntryKind, int]] = {}
    resp = index.read(
        opened.Flat(
            shape=opened.RowShape.COMPACT,
            page=opened.Page(limit=opened.MAX_PAGE_ROWS, max_work=opened.MAX_PAGE_WORK),
        )
    )
    first_result = resp.results[0]
    assert isinstance(first_result, opened.FlatResult)
    page = first_result.value
    while True:
        for row in page.rows:
            catalog[row.portable_path] = (row.kind, row.attrs.size)
        if page.next is None:
            return catalog
        cont = index.read(
            opened.Continue(
                page.next,
                page=opened.Page(limit=opened.MAX_PAGE_ROWS, max_work=opened.MAX_PAGE_WORK),
                on_moved=opened.ContinuePolicy.FAIL,
            )
        )
        cont_result = cont.results[0]
        assert isinstance(cont_result, opened.FlatResult)
        page = cont_result.value


def _is_subtree_prefix(prefix: PortablePath, path: PortablePath) -> bool:
    p = str(prefix)
    t = str(path)
    if p == "":
        return True
    return t == p or (len(t) > len(p) and t.startswith(p) and t[len(p)] == "/")


def _apply_impact_with_lookup_many(
    index: opened.OpenedIndex,
    catalog: dict[PortablePath, tuple[EntryKind, int]],
    impact: opened.Impact,
    *,
    files_only: bool = False,
) -> None:
    if impact.all_dirty:
        catalog.clear()
        cold = _cold_flat_catalog(index)
        if files_only:
            cold = {k: v for k, v in cold.items() if v[0] is EntryKind.FILE}
        catalog.update(cold)
        return
    # 1. Apply prefix tombstones strictly BEFORE exact upserts (`A9`).
    for prefix in impact.removed_subtrees:
        for existing in [k for k in catalog if _is_subtree_prefix(prefix, k)]:
            del catalog[existing]
    # 2. Single batched LookupMany for exact changes + ancestors (`A10`).
    paths = tuple(impact.changed_paths) + tuple(impact.ancestor_paths)
    assert len(paths) <= opened.MAX_LOOKUP_PATHS
    if not paths:
        return
    resp = index.read(opened.LookupMany(paths, shape=opened.RowShape.FULL))
    res = resp.results[0]
    assert isinstance(res, opened.LookupManyResult)
    for idx, p in enumerate(impact.changed_paths):
        k = res.values[idx]
        if k.kind is opened.KnowledgeKind.PRESENT and k.value is not None:
            if str(k.value.portable_path) != "":
                if files_only and k.value.kind is not EntryKind.FILE:
                    catalog.pop(k.value.portable_path, None)
                else:
                    catalog[k.value.portable_path] = (k.value.kind, k.value.attrs.size)
        elif k.kind is opened.KnowledgeKind.ABSENT:
            catalog.pop(p, None)
        else:
            catalog.clear()
            cold = _cold_flat_catalog(index)
            if files_only:
                cold = {k: v for k, v in cold.items() if v[0] is EntryKind.FILE}
            catalog.update(cold)
            return


def test_route_lookup_and_lookup_many_with_collision_matrix(tmp_path: Path) -> None:
    """Route 1: Lookup / LookupMany at one version over colliding `%`, `%25`, `\\`, `src` vs `src-old`."""

    (tmp_path / "src").mkdir()
    (tmp_path / "src-old").mkdir()
    (tmp_path / "src" / "main.py").write_bytes(b"print(1)")
    (tmp_path / "src-old" / "legacy.py").write_bytes(b"print(0)")
    (tmp_path / "a%b.py").write_bytes(b"111")
    (tmp_path / "a%25b.py").write_bytes(b"2222")
    has_backslash = os.name != "nt"
    if has_backslash:
        (tmp_path / "a\\b.py").write_bytes(b"33333")
        (tmp_path / "a%5Cb.py").write_bytes(b"444444")

    with opened.OpenedIndex.open(tmp_path) as index:
        _settle(index)
        targets: list[PortablePath | Path | str] = [
            PortablePath.parse("a%25b.py"),
            PortablePath.parse("a%2525b.py"),
            Path("a%b.py"),
            Path("a%25b.py"),
            PortablePath.parse("src"),
            PortablePath.parse("src-old"),
            "missing.txt",
        ]
        if has_backslash:
            targets.extend(
                [
                    PortablePath.parse("a%5Cb.py"),
                    PortablePath.parse("a%255Cb.py"),
                    Path("a\\b.py"),
                    Path("a%5Cb.py"),
                ]
            )
        resp = index.read(
            opened.LookupMany(targets, shape=opened.RowShape.FULL_WITH_IGNORED_FROM),
            opened.LookupMany((PortablePath.parse("src"),), shape=opened.RowShape.COMPACT),
        )
        batch = resp.results[0]
        compact = resp.results[1]
        assert isinstance(batch, opened.LookupManyResult)
        assert isinstance(compact, opened.LookupManyResult)
        assert len(batch.values) == len(targets)

        # Portable `a%25b.py` -> native `a%b.py` (3 bytes); portable `a%2525b.py` -> `a%25b.py` (4 bytes).
        assert batch.values[0].value is not None and batch.values[0].value.attrs.size == 3
        assert batch.values[1].value is not None and batch.values[1].value.attrs.size == 4
        # Literal native paths never percent-unescape.
        assert batch.values[2].value is not None and batch.values[2].value.attrs.size == 3
        assert batch.values[3].value is not None and batch.values[3].value.attrs.size == 4
        # Full shape includes directory rollups and ignored_from; Compact omits rollups.
        src_full = batch.values[4].value
        assert src_full is not None and src_full.rollup is not None
        assert src_full.children_complete is True
        assert src_full.ignored_from is not None
        assert src_full.ignored_from.state is IgnoredFromState.NOT_IGNORED
        assert batch.values[6].kind is opened.KnowledgeKind.ABSENT
        src_compact = compact.values[0].value
        assert src_compact is not None and src_compact.rollup is None
        assert src_compact.children_complete is None

        if has_backslash:
            assert batch.values[7].value is not None and batch.values[7].value.attrs.size == 5
            assert batch.values[8].value is not None and batch.values[8].value.attrs.size == 6
            assert batch.values[9].value is not None and batch.values[9].value.attrs.size == 5
            assert batch.values[10].value is not None and batch.values[10].value.attrs.size == 6


def test_route_landing_folder_and_lazy_expansion(tmp_path: Path) -> None:
    """Route 2: Tree(depth=1) + DirectoryRollUp + ReadDiagnostics.controls."""

    (tmp_path / ".gitignore").write_text("ignored_dir/\n", encoding="utf-8")
    (tmp_path / "pkg").mkdir()
    (tmp_path / "pkg" / "mod.py").write_bytes(b"abc")
    (tmp_path / "ignored_dir").mkdir()
    (tmp_path / "ignored_dir" / "junk.log").write_bytes(b"12345")
    if os.name != "nt":
        os.symlink("pkg/mod.py", tmp_path / "link.py")

    with opened.OpenedIndex.open(tmp_path) as index:
        _settle(index)
        resp = index.read(
            opened.Tree("", depth=1, include_ignored=True, include_ignored_from=True),
            opened.DirectoryRollUp(""),
            opened.Diagnostics(),
        )
        tree_res, rollup_res, diag_res = resp.results
        assert isinstance(tree_res, opened.TreeResult)
        assert isinstance(rollup_res, opened.RollUpResult)
        assert isinstance(diag_res, opened.DiagnosticsResult)

        assert tree_res.value.value is not None
        page = tree_res.value.value
        assert page.complete is True
        assert page.directory.children_complete is True
        assert page.first_version == resp.version
        assert page.page_version == resp.version
        assert page.mixed_versions is False

        assert rollup_res.value.value is not None
        summary = rollup_res.value.value
        assert summary.all.incomplete_dirs == 0
        assert summary.all.files >= 3
        assert summary.unignored.files < summary.all.files
        if os.name != "nt":
            assert summary.all.symlinks == 1
        assert diag_res.value.controls.applied == 1


def test_route_filtered_and_grouped_folder_trees_with_symlinks(tmp_path: Path) -> None:
    """Routes 3 & 4: Subtree-scoped Report(Tree, Filter) with symlinks and group_ids (`Q25`)."""

    (tmp_path / "focus").mkdir()
    (tmp_path / "focus" / "app.py").write_bytes(b"print(42)")
    (tmp_path / "focus" / "readme.md").write_bytes(b"# hi")
    if os.name != "nt":
        os.symlink("app.py", tmp_path / "focus" / "app_link.py")
    (tmp_path / "bulk").mkdir()
    for i in range(60):
        (tmp_path / "bulk" / f"f{i:02}.bin").write_bytes(b"0")

    with opened.OpenedIndex.open(
        tmp_path, opened.OpenedOptions(type_rules=FIVE_GROUP_REGISTRY)
    ) as index:
        _settle(index)
        # Subtree scope bounds work preflight well below whole-root entry count (~65 entries).
        subtree_filter = Filter(
            subtree=SubtreeScope(PortablePath.parse("focus"), include_self=True),
            kinds=(EntryKind.FILE, EntryKind.SYMLINK),
        )
        group_filter = Filter(
            subtree=SubtreeScope(PortablePath.parse("focus"), include_self=False),
            group_ids=("code",),
        )
        resp = index.read(
            opened.ReportProjection(
                Query(
                    views=(View.TREE,),
                    selection=Selection(filter=subtree_filter, min_share="0%"),
                    format=Format.JSON,
                ),
                max_work=25,
            ),
            opened.ReportProjection(
                Query(
                    views=(View.TREE,),
                    selection=Selection(filter=group_filter, min_share="0%"),
                    format=Format.JSON,
                ),
                max_work=25,
            ),
        )
        r_sub, r_grp = resp.results
        assert isinstance(r_sub, opened.ReportResult)
        assert isinstance(r_grp, opened.ReportResult)

        sub_tree = r_sub.value.sections[0]
        assert isinstance(sub_tree, TreeSection) and sub_tree.tree is not None
        sub_names = {child.name for child in sub_tree.tree.children}
        assert "app.py" in sub_names and "readme.md" in sub_names
        if os.name != "nt":
            assert "app_link.py" in sub_names

        # Type-group filter admits regular files only (`Q25`), excluding symlink `app_link.py`.
        grp_tree = r_grp.value.sections[0]
        assert isinstance(grp_tree, TreeSection) and grp_tree.tree is not None
        grp_names = {child.name for child in grp_tree.tree.children}
        assert grp_names == {"app.py"}


def test_route_navigation_sidebar_breakdowns_within_projection_cap(tmp_path: Path) -> None:
    """Route 5: 14-projection navigation read at one fixed `now` inside `MAX_READ_PROJECTIONS = 16`."""

    (tmp_path / "src").mkdir()
    (tmp_path / "src" / "main.py").write_bytes(b"def f(): pass\n")
    (tmp_path / "src" / "notes.md").write_bytes(b"# notes\n")
    (tmp_path / "src" / "data.min.json").write_bytes(b"{}\n")
    (tmp_path / "src" / "logo.png").write_bytes(b"\x89PNG")
    (tmp_path / "src" / "raw.unknown").write_bytes(b"xyz")

    now = datetime.now(UTC)
    now_ns = int(now.timestamp() * 1_000_000_000)
    hour_ns = 3_600 * 1_000_000_000
    day_ns = 24 * hour_ns

    with opened.OpenedIndex.open(
        tmp_path, opened.OpenedOptions(type_rules=FIVE_GROUP_REGISTRY)
    ) as index:
        _settle(index)
        projections: list[opened.Projection] = [
            # 1-4: Types, Families, Logical Extensions, Canonical Extensions
            opened.ReportProjection(
                Query(views=(View.TYPES, View.FAMILIES), format=Format.JSON),
                generated_at=now,
            ),
            opened.ReportProjection(
                Query(
                    views=(View.EXTENSIONS,),
                    selection=Selection(extension_level=ExtensionLevel.LOGICAL),
                    format=Format.JSON,
                ),
                generated_at=now,
            ),
            opened.ReportProjection(
                Query(
                    views=(View.EXTENSIONS,),
                    selection=Selection(extension_level=ExtensionLevel.CANONICAL),
                    format=Format.JSON,
                ),
                generated_at=now,
            ),
            # 5-9: Five preset group summaries
            *[
                opened.ReportProjection(
                    Query(
                        views=(View.SUMMARY,),
                        selection=Selection(filter=Filter(group_ids=(gid,))),
                        format=Format.JSON,
                    ),
                    generated_at=now,
                )
                for gid in ("code", "docs", "data", "media", "other")
            ],
            # 10-13: Four time-window summaries at the same fixed `now`
            *[
                opened.ReportProjection(
                    Query(
                        views=(View.SUMMARY,),
                        selection=Selection(filter=Filter(since=since_ns)),
                        format=Format.JSON,
                    ),
                    generated_at=now,
                )
                for since_ns in (now_ns - hour_ns, now_ns - day_ns, now_ns - 7 * day_ns, 0)
            ],
            # 14: Parent lookup + 15: Filtered tree = 14 projections total (<= 16 cap!)
            opened.Lookup("src"),
            opened.Tree("src", depth=1),
        ]
        assert len(projections) == 14
        assert len(projections) <= opened.MAX_READ_PROJECTIONS

        resp = index.read(*projections)
        assert len(resp.results) == 14
        # Every section answered coherently at one version!
        logical_res = resp.results[1]
        canonical_res = resp.results[2]
        assert isinstance(logical_res, opened.ReportResult)
        assert isinstance(canonical_res, opened.ReportResult)
        logical_sec = logical_res.value.sections[0]
        canonical_sec = canonical_res.value.sections[0]
        assert isinstance(logical_sec, ExtensionsSection)
        assert isinstance(canonical_sec, ExtensionsSection)
        assert logical_sec.level is ExtensionLevel.LOGICAL
        assert canonical_sec.level is ExtensionLevel.CANONICAL
        assert any(r.extension == ".min.json" for r in logical_sec.extensions)
        assert any(r.extension == ".json" for r in canonical_sec.extensions)

        # Group summaries each reflect their exact regular-file match count.
        for idx in range(3, 8):
            grp_res = resp.results[idx]
            assert isinstance(grp_res, opened.ReportResult)
            sec = grp_res.value.sections[0]
            assert isinstance(sec, SummarySection)
            assert sec.summary.files == 1


def test_route_recent_files_with_opt_in_ignore_badges(tmp_path: Path) -> None:
    """Route 6: Report(View.RECENT) with opt-in 0-based `ignored_from` in one read."""

    (tmp_path / ".gitignore").write_text("build/\n*.log\n", encoding="utf-8")
    (tmp_path / "build").mkdir()
    (tmp_path / "build" / "out.txt").write_bytes(b"out")
    (tmp_path / "debug.log").write_bytes(b"log")
    (tmp_path / "keep.py").write_bytes(b"keep")

    with opened.OpenedIndex.open(tmp_path) as index:
        _settle(index)
        resp = index.read(
            opened.ReportProjection(
                Query(
                    views=(View.RECENT,),
                    selection=Selection(include_ignored_from=True, limit=10),
                    format=Format.JSON,
                )
            )
        )
        res = resp.results[0]
        assert isinstance(res, opened.ReportResult)
        files_sec = res.value.sections[0]
        assert isinstance(files_sec, FilesSection)
        by_path = {str(r.portable_path): r.ignored_from for r in files_sec.files}
        assert by_path["build/out.txt"] is not None
        assert by_path["build/out.txt"].depth == 0
        assert by_path["debug.log"] is not None
        assert by_path["debug.log"].depth == 0
        assert by_path["keep.py"] is not None
        assert by_path["keep.py"].state is IgnoredFromState.NOT_IGNORED


def test_route_large_catalog_over_4096_rows_with_live_resume_and_reconcile(
    tmp_path: Path,
) -> None:
    """Route 7: >4,096-row catalog: Flat + Aggregate page 1, Continue(RESUME), and live reconcile."""

    total_files = 4_500
    for bucket in range(45):
        sub = tmp_path / f"b{bucket:02}"
        sub.mkdir()
        for item in range(100):
            (sub / f"f{item:03}.txt").write_bytes(b"x")

    with opened.OpenedIndex.open(tmp_path) as index:
        _settle(index)
        file_filter = Filter(kinds=(EntryKind.FILE,))
        page_req = opened.Page(limit=1_024, max_work=opened.MAX_PAGE_WORK)

        # Page 1 pairs Flat + Aggregate once without repeating Aggregate on continuations.
        r1 = index.read(
            opened.Flat(filter=file_filter, shape=opened.RowShape.COMPACT, page=page_req),
            opened.Aggregate(filter=file_filter, count_cap=10_000, max_work=opened.MAX_PAGE_WORK),
        )
        flat1, agg1 = r1.results
        assert isinstance(flat1, opened.FlatResult)
        assert isinstance(agg1, opened.AggregateResult)
        assert agg1.value.kind is opened.CountKind.EXACT
        assert agg1.value.value == total_files
        assert len(flat1.value.rows) == 1_024
        assert flat1.value.next is not None
        first_version = flat1.value.first_version
        assert not flat1.value.mixed_versions

        catalog: dict[PortablePath, tuple[EntryKind, int]] = {
            row.portable_path: (row.kind, row.attrs.size) for row in flat1.value.rows
        }

        # Mutate mid-enumeration: edit one already-emitted file, delete one ahead, add a new one.
        (tmp_path / "b00" / "f000.txt").write_bytes(b"updated-0")
        (tmp_path / "b44" / "f099.txt").unlink()
        (tmp_path / "b44" / "zzz_added.txt").write_bytes(b"added")
        index.refresh(("b00/f000.txt", "b44/f099.txt", "b44/zzz_added.txt"))

        token: opened.Continuation | None = flat1.value.next
        pages = 1
        while token is not None:
            rn = index.read(
                opened.Continue(
                    token,
                    page=page_req,
                    on_moved=opened.ContinuePolicy.RESUME,
                )
            )
            res = rn.results[0]
            assert isinstance(res, opened.FlatResult)
            assert res.value.first_version == first_version
            assert res.value.page_version == rn.version
            assert res.value.mixed_versions is True
            for row in res.value.rows:
                catalog[row.portable_path] = (row.kind, row.attrs.size)
            token = res.value.next
            pages += 1
        assert pages >= 5

        # Reconcile from first_version via changes(detail=IMPACT) + LookupMany -> exact match!
        poll = index.changes(first_version, detail=opened.ChangeDetail.IMPACT)
        assert poll.outcome.kind is opened.ChangeOutcomeKind.IMPACT_ONLY
        assert poll.outcome.impact is not None
        _apply_impact_with_lookup_many(index, catalog, poll.outcome.impact, files_only=True)

        cold = _cold_flat_catalog(index)
        cold_files = {k: v for k, v in cold.items() if v[0] is EntryKind.FILE}
        assert catalog == cold_files
        assert len(catalog) == total_files


def test_route_wide_high_churn_tree_live_resume(tmp_path: Path) -> None:
    """Route 8: Wide tree (200 dirs) under live deletions and dir->file swaps with Continue(RESUME)."""

    for i in range(200):
        d = tmp_path / f"d{i:03}"
        d.mkdir()
        (d / "leaf.txt").write_bytes(b"1")

    with opened.OpenedIndex.open(tmp_path) as index:
        _settle(index)
        r1 = index.read(
            opened.Tree("", depth=opened.Bound.ALL, page=opened.Page(limit=50, max_work=10_000))
        )
        t1 = r1.results[0]
        assert isinstance(t1, opened.TreeResult) and t1.value.value is not None
        page = t1.value.value
        assert page.next is not None
        first_version = page.first_version
        tree_map: dict[PortablePath, EntryKind] = {r.portable_path: r.kind for r in page.rows}

        # Churn: delete d050..d059, convert d010 from dir -> file, add d200.
        for i in range(50, 60):
            (tmp_path / f"d{i:03}" / "leaf.txt").unlink()
            (tmp_path / f"d{i:03}").rmdir()
        (tmp_path / "d010" / "leaf.txt").unlink()
        (tmp_path / "d010").rmdir()
        (tmp_path / "d010").write_bytes(b"now-file")
        (tmp_path / "d200").mkdir()
        (tmp_path / "d200" / "leaf.txt").write_bytes(b"2")
        index.refresh([*(f"d{i:03}" for i in range(50, 60)), "d010", "d200"])

        token = page.next
        while token is not None:
            rn = index.read(
                opened.Continue(
                    token,
                    page=opened.Page(limit=100, max_work=10_000),
                    on_moved=opened.ContinuePolicy.RESUME,
                )
            )
            tn = rn.results[0]
            assert isinstance(tn, opened.TreeResult) and tn.value.value is not None
            assert tn.value.value.first_version == first_version
            assert tn.value.value.mixed_versions is True
            for row in tn.value.value.rows:
                tree_map[row.portable_path] = row.kind
            token = tn.value.value.next

        # Cross-partition path-keyed replacement recorded d010 as FILE, and d200/leaf.txt arrived.
        assert tree_map[PortablePath.parse("d010")] is EntryKind.FILE
        assert PortablePath.parse("d200/leaf.txt") in tree_map
        assert PortablePath.parse("d055/leaf.txt") not in tree_map


def test_route_live_incremental_delta_loop_and_cut_accurate_polls(tmp_path: Path) -> None:
    """Route 9: Cut-accurate `max_commits=1`, `detail=IMPACT`, 500-file delete, remove+recreate."""

    big = tmp_path / "big"
    for s in range(25):
        sub = big / f"s{s:02}"
        sub.mkdir(parents=True)
        for f in range(20):
            (sub / f"f{f:02}.txt").write_bytes(b"v")
    (tmp_path / "dir_x").mkdir()
    (tmp_path / "dir_x" / "old.py").write_bytes(b"old")
    (tmp_path / "swap").write_bytes(b"file")

    with opened.OpenedIndex.open(tmp_path, opened.OpenedOptions(batch_size=32)) as index:
        settled = _settle(index)
        # Step from sequence 0 with max_commits=1: verify cut-accurate state and head_version.
        zero_cursor = opened.EngineVersion(
            session=settled.version.session,
            sequence=0,
            scope=settled.version.scope,
            semantics=settled.version.semantics,
        )
        first_cut = index.changes(zero_cursor, max_commits=1)
        assert first_cut.outcome.kind is opened.ChangeOutcomeKind.CHANGES
        assert len(first_cut.outcome.commits) == 1
        assert first_cut.version.sequence < first_cut.head_version.sequence
        assert first_cut.state.phase is opened.LifecyclePhase.DISCOVERING

        catalog = _cold_flat_catalog(index)
        cursor = settled.change_cursor

        # 500-file subtree deletion collapses to ONE removed_subtrees entry without all_dirty!
        for sub in sorted(big.iterdir()):
            for f in sub.iterdir():
                f.unlink()
            sub.rmdir()
        big.rmdir()
        receipt = index.refresh(("big",))
        assert not receipt.impact.all_dirty
        assert receipt.impact.removed_subtrees == (PortablePath.parse("big"),)

        # Remove-and-recreate + file-to-dir swap across two commits, consumed in one Impact poll!
        (tmp_path / "dir_x" / "old.py").unlink()
        (tmp_path / "dir_x").rmdir()
        index.refresh(("dir_x",))
        (tmp_path / "dir_x").mkdir()
        (tmp_path / "dir_x" / "new.py").write_bytes(b"new")
        (tmp_path / "swap").unlink()
        (tmp_path / "swap").mkdir()
        (tmp_path / "swap" / "child.rs").write_bytes(b"rs")
        index.refresh(("dir_x", "swap"))

        poll = index.changes(cursor, detail=opened.ChangeDetail.IMPACT)
        assert poll.outcome.kind is opened.ChangeOutcomeKind.IMPACT_ONLY
        assert poll.outcome.impact is not None
        assert poll.outcome.commit_count is not None and poll.outcome.commit_count >= 3
        assert poll.work.commits_returned == 0
        assert not poll.outcome.impact.all_dirty
        assert PortablePath.parse("big") in poll.outcome.impact.removed_subtrees
        assert PortablePath.parse("dir_x") in poll.outcome.impact.removed_subtrees
        assert PortablePath.parse("dir_x/new.py") in poll.outcome.impact.changed_paths

        _apply_impact_with_lookup_many(index, catalog, poll.outcome.impact)
        assert catalog == _cold_flat_catalog(index)
        assert PortablePath.parse("dir_x/old.py") not in catalog
        assert PortablePath.parse("dir_x/new.py") in catalog
        assert catalog[PortablePath.parse("swap")][0] is EntryKind.DIR


def test_route_diagnostics_open_time_config_and_observation_state(tmp_path: Path) -> None:
    """Route 10: Open-time options (`type_rules`, `hidden_allow`, `max_files`, `prioritize`, `observation`)."""

    (tmp_path / ".keep").write_bytes(b"k")
    (tmp_path / ".secret").write_bytes(b"s")
    (tmp_path / "a.py").write_bytes(b"a")
    (tmp_path / "b.py").write_bytes(b"b")
    (tmp_path / "c.py").write_bytes(b"c")

    # 1. Hidden allowlist + custom type_rules + Disabled observation
    opts = opened.OpenedOptions(
        prune_hidden=True,
        hidden_allow=(".keep",),
        one_filesystem=True,
        follow_symlinks=False,
        type_rules=FIVE_GROUP_REGISTRY,
    )
    with opened.OpenedIndex.open(tmp_path, opts) as index:
        settled = _settle(index)
        assert settled.state.observation.kind is opened.ObservationStateKind.DISABLED
        assert settled.state.observation.reason is None
        index.prioritize(("a.py",))
        index.prioritize(())  # Replace semantics: clears previous priority set cleanly
        res = index.read(
            opened.LookupMany((".keep", ".secret", "a.py")),
            opened.Diagnostics(),
        )
        many, diag = res.results
        assert isinstance(many, opened.LookupManyResult)
        assert isinstance(diag, opened.DiagnosticsResult)
        assert many.values[0].kind is opened.KnowledgeKind.PRESENT
        assert many.values[1].kind is opened.KnowledgeKind.ABSENT
        assert many.values[2].value is not None
        assert many.values[2].value.classification is not None
        assert many.values[2].value.classification.kind_id == "python"

    # 2. Discovery budget stop (`max_files=1`)
    with opened.OpenedIndex.open(tmp_path, opened.OpenedOptions(max_files=1)) as budgeted:
        settled_b = _settle(budgeted)
        assert settled_b.state.phase is opened.LifecyclePhase.STOPPED
        assert settled_b.state.coverage.reason is opened.CoverageReason.BUDGET

    # 3. Live observation (`observe=True`) reaches ACTIVE (or durably UNAVAILABLE on restricted hosts)
    with opened.OpenedIndex.open(tmp_path, opened.OpenedOptions(observe=True)) as live:
        deadline = time.monotonic() + 10.0
        obs = live.state().state.observation
        while obs.kind is opened.ObservationStateKind.STARTING and time.monotonic() < deadline:
            time.sleep(0.02)
            obs = live.state().state.observation
        assert obs.kind in (
            opened.ObservationStateKind.ACTIVE,
            opened.ObservationStateKind.UNAVAILABLE,
        )


def test_route_independent_code_tab_graph_extraction(tmp_path: Path) -> None:
    """Route 11: Independent Code tab via `fdu --capabilities` and single-pass `fdu.graph/2`."""

    (tmp_path / ".gitignore").write_text("ignored/\n", encoding="utf-8")
    (tmp_path / "ignored").mkdir()
    (tmp_path / "ignored" / "skip.py").write_text("def skip(): pass\n", encoding="utf-8")
    (tmp_path / "pkg").mkdir()
    (tmp_path / "pkg" / "mod.py").write_text(
        "def greet(name: str) -> str:\n    return name\n", encoding="utf-8"
    )
    (tmp_path / "pkg" / "Spec.hlean").write_text("def zero : Nat := 0\n", encoding="utf-8")

    # 1. Scan-free CLI capabilities matches Python `fdu.capabilities()`.
    caps_proc = subprocess.run(
        [
            sys.executable,
            "-c",
            "import sys, fdu; sys.argv = sys.argv[1:]; sys.exit(fdu._main())",
            "fdu",
            "--capabilities",
            "--format=json",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert caps_proc.returncode == 0, caps_proc.stderr
    cli_caps = json.loads(caps_proc.stdout)
    py_caps = fdu.capabilities()
    assert cli_caps["schema"] == "fdu.capabilities/1"
    assert cli_caps["schemas"] == py_caps["schemas"]
    assert cli_caps["structure_dialects"] == py_caps["structure_dialects"]
    assert "fdu.graph/2" in cli_caps["schemas"]["graph"]
    assert "lean" in cli_caps["structure_dialects"]

    # 2. Single-pass filtered CLI fdu.graph/2 stream with per-file metrics and cumulative cap.
    graph_proc = subprocess.run(
        [
            sys.executable,
            "-c",
            "import sys, fdu; sys.argv = sys.argv[1:]; sys.exit(fdu._main())",
            "fdu",
            str(tmp_path),
            "--extract=graph",
            "--graph-metrics",
            "--ignored=exclude",
            "--include=*.py",
            "--include=*.hlean",
            "--graph-max-entities=500",
            "--format=jsonl",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert graph_proc.returncode == 0, graph_proc.stderr
    records = [json.loads(line) for line in graph_proc.stdout.splitlines() if line.strip()]
    assert records[0]["record"] == "header"
    assert records[0]["schema"] == "fdu.graph/2"
    assert records[-1]["record"] == "summary"
    nodes = [r["node"] for r in records if r["record"] == "node"]
    edges = [r["edge"] for r in records if r["record"] == "edge"]
    summary = records[-1]["summary"]
    assert summary["complete"] is True
    assert summary["nodes"] == len(nodes)
    assert summary["edges"] == len(edges)

    seen: set[str] = set()
    for node in nodes:
        parent = node.get("parent")
        if parent is not None:
            assert parent in seen
        seen.add(node["key"])
    for edge in edges:
        assert edge["source"] in seen

    files = {n["portable_path"]: n for n in nodes if n["kind"] == "file"}
    assert set(files) == {"pkg/mod.py", "pkg/Spec.hlean"}
    assert files["pkg/mod.py"]["language"] == "python"
    assert files["pkg/mod.py"]["extraction"]["disposition"] == "admitted"
    assert files["pkg/mod.py"]["metrics"]["code"]["code_lines"] == 2
    assert files["pkg/Spec.hlean"]["language"] == "lean"
    assert files["pkg/Spec.hlean"]["extraction"]["disposition"] == "admitted"
    assert summary["coverage"]["selected_files"] == 2
    assert summary["coverage"]["admitted_files"] == 2

    # 3. Python PreparedGraph also works standalone without OpenedIndex.
    prepared = fdu.prepare_graph([tmp_path], ignored=fdu.IgnoredEntries.EXCLUDE)
    out = tmp_path / "graph.jsonl"
    report = prepared.write_graph(out, format=Format.JSONL, languages=("python",))
    assert report.schema == "fdu.graph/2"
    assert report.complete is True
    assert report.entities >= 1
