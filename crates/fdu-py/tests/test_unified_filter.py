"""End-to-end Python tests for unified Filter, extension levels, ignored_from, and /15 schema."""

from __future__ import annotations

import json
import os
from pathlib import Path

import fdu
import pytest
from fdu import (
    CachePolicy,
    DirectoryMetricBasis,
    EntryKind,
    ExtensionLevel,
    ExtensionsSection,
    FilesSection,
    Filter,
    Format,
    IgnoredEntries,
    IgnoredFrom,
    InvalidArgumentError,
    NamePredicate,
    PortablePath,
    Query,
    ScanOptions,
    Selection,
    SizeMetric,
    SubtreeScope,
    SummarySection,
    View,
    opened,
    validate_report_schema,
)

CUSTOM_REGISTRY = """\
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
"""


def _settle(index: opened.OpenedIndex) -> None:
    state = index.state()
    for _ in range(80):
        if state.state.coverage.kind is opened.CoverageKind.COMPLETE:
            return
        index.changes(state.change_cursor, timeout=0.1)
        state = index.state()
    raise AssertionError("opened index did not settle")


def test_python_flat_aggregate_and_report_agree_on_unified_filter(tmp_path: Path) -> None:
    (tmp_path / "big").mkdir()
    (tmp_path / "small").mkdir()
    (tmp_path / "big" / "child.bin").write_bytes(b"x" * 20_480)
    (tmp_path / "small" / "note.txt").write_text("hello world!", encoding="utf-8")

    with opened.OpenedIndex.open(tmp_path) as index:
        _settle(index)
        page = opened.Page(limit=64, max_work=10_000)

        own_dir = Filter(
            kinds=(EntryKind.DIR,),
            min_size=10_000,
            size=SizeMetric.APPARENT,
            directory_metrics=DirectoryMetricBasis.OWN,
        )
        res = index.read(
            opened.Flat(filter=own_dir, page=page),
            opened.Aggregate(filter=own_dir),
            opened.ReportProjection(
                query=Query(
                    views=(View.LIST,),
                    selection=Selection(filter=own_dir),
                    format=Format.JSON,
                )
            ),
        ).results
        flat_res, agg_res, rep_res = res
        assert isinstance(flat_res, opened.FlatResult)
        assert isinstance(agg_res, opened.AggregateResult)
        assert isinstance(rep_res, opened.ReportResult)
        files_sec = rep_res.value.sections[0]
        assert isinstance(files_sec, FilesSection)
        assert len(flat_res.value.rows) == 0
        assert agg_res.value.value == 0
        assert len(files_sec.files) == 0

        # Subtree directory metrics rejected on Flat, accepted on Report.
        subtree_dir = Filter(
            kinds=(EntryKind.DIR,),
            min_size=10_000,
            size=SizeMetric.APPARENT,
            directory_metrics=DirectoryMetricBasis.SUBTREE,
        )
        with pytest.raises(InvalidArgumentError):
            index.read(opened.Flat(filter=subtree_dir, page=page))
        subtree_rep = index.read(
            opened.ReportProjection(
                query=Query(
                    views=(View.LIST,),
                    selection=Selection(filter=subtree_dir),
                    format=Format.JSON,
                )
            )
        ).results[0]
        assert isinstance(subtree_rep, opened.ReportResult)
        subtree_sec = subtree_rep.value.sections[0]
        assert isinstance(subtree_sec, FilesSection)
        assert [row.portable_path for row in subtree_sec.files] == [PortablePath.parse("big")]

        # Excluded ancestor directory prunes children across Flat, Aggregate, and Report.
        excl = Filter(kinds=(EntryKind.FILE,), exclude=("big",))
        excl_res = index.read(
            opened.Flat(filter=excl, page=page),
            opened.Aggregate(filter=excl),
            opened.ReportProjection(
                query=Query(views=(View.FILES,), selection=Selection(filter=excl))
            ),
        ).results
        e_flat, e_agg, e_rep = excl_res
        assert isinstance(e_flat, opened.FlatResult)
        assert isinstance(e_agg, opened.AggregateResult)
        assert isinstance(e_rep, opened.ReportResult)
        e_sec = e_rep.value.sections[0]
        assert isinstance(e_sec, FilesSection)
        assert [row.portable_path for row in e_flat.value.rows] == ["small/note.txt"]
        assert e_agg.value.value == 1
        assert [row.portable_path for row in e_sec.files] == [PortablePath.parse("small/note.txt")]


def test_python_subtree_prefix_custom_registry_and_extension_levels(tmp_path: Path) -> None:
    (tmp_path / ".gitignore").write_text("build/\n*.log\n", encoding="utf-8")
    (tmp_path / "src").mkdir()
    (tmp_path / "src-old").mkdir()
    (tmp_path / "build" / "sub").mkdir(parents=True)
    (tmp_path / "src" / "release.v2.zip").write_bytes(b"zip12")
    (tmp_path / "src" / "lib.rs").write_text("fn x() {}\n", encoding="utf-8")
    (tmp_path / "src" / "debug.log").write_text("log\n", encoding="utf-8")
    (tmp_path / "src" / "other.unknownext").write_text("unknown\n", encoding="utf-8")
    (tmp_path / "src-old" / "old.rs").write_text("fn old() {}\n", encoding="utf-8")
    (tmp_path / "build" / "sub" / "out.o").write_bytes(b"obj")

    with opened.OpenedIndex.open(tmp_path, opened.OpenedOptions(type_rules=CUSTOM_REGISTRY)) as idx:
        _settle(idx)
        page = opened.Page(limit=64, max_work=10_000)

        # SubtreeScope("src") excludes src-old.
        sub_filt = Filter(subtree=SubtreeScope.portable("src"), kinds=(EntryKind.FILE,))
        sub_res = idx.read(opened.Flat(filter=sub_filt, page=page)).results[0]
        assert isinstance(sub_res, opened.FlatResult)
        sub_paths = {row.portable_path for row in sub_res.value.rows}
        assert sub_paths == {
            "src/release.v2.zip",
            "src/lib.rs",
            "src/debug.log",
            "src/other.unknownext",
        }

        # Custom File Rollup classification OR across kind_ids + fallback "other" group
        # works identically across Flat, Aggregate, and ReportProjection (B1 regression).
        cls_filt = Filter(
            subtree=SubtreeScope.portable("src"),
            kind_ids=("rust-src",),
            group_ids=("other",),
        )
        cls_flat, cls_agg, cls_rep = idx.read(
            opened.Flat(filter=cls_filt, page=page),
            opened.Aggregate(filter=cls_filt),
            opened.ReportProjection(
                query=Query(views=(View.FILES,), selection=Selection(filter=cls_filt))
            ),
        ).results
        assert isinstance(cls_flat, opened.FlatResult)
        assert isinstance(cls_agg, opened.AggregateResult)
        assert isinstance(cls_rep, opened.ReportResult)
        cls_sec = cls_rep.value.sections[0]
        assert isinstance(cls_sec, FilesSection)
        expected_cls = {
            "src/lib.rs",
            "src/debug.log",
            "src/other.unknownext",
        }
        assert {row.portable_path for row in cls_flat.value.rows} == expected_cls
        assert cls_agg.value.value == len(expected_cls)
        assert {str(row.portable_path) for row in cls_sec.files} == expected_cls

        # Unknown / default-only registry ID rejected consistently on Flat and ReportProjection.
        with pytest.raises(InvalidArgumentError, match="kind_id"):
            idx.read(opened.Flat(filter=Filter(kind_ids=("does-not-exist",)), page=page))
        with pytest.raises(InvalidArgumentError, match="kind_id"):
            idx.read(
                opened.ReportProjection(
                    query=Query(
                        views=(View.FILES,),
                        selection=Selection(filter=Filter(kind_ids=("rust",))),
                    )
                )
            )

        # ExtensionLevel logical vs canonical on opened ReportProjection.
        logical_rep = idx.read(
            opened.ReportProjection(
                query=Query(
                    views=(View.EXTENSIONS,),
                    selection=Selection(
                        extension_level=ExtensionLevel.LOGICAL,
                        min_share="0%",
                    ),
                )
            )
        ).results[0]
        assert isinstance(logical_rep, opened.ReportResult)
        ext_sec = logical_rep.value.sections[0]
        assert isinstance(ext_sec, ExtensionsSection)
        assert ext_sec.level is ExtensionLevel.LOGICAL
        assert ".v2.zip" in {row.extension for row in ext_sec.extensions}

        canon_rep = idx.read(
            opened.ReportProjection(
                query=Query(
                    views=(View.EXTENSIONS,),
                    selection=Selection(
                        extension_level=ExtensionLevel.CANONICAL,
                        min_share="0%",
                    ),
                )
            )
        ).results[0]
        assert isinstance(canon_rep, opened.ReportResult)
        canon_sec = canon_rep.value.sections[0]
        assert isinstance(canon_sec, ExtensionsSection)
        assert canon_sec.level is ExtensionLevel.CANONICAL
        assert ".zip" in {row.extension for row in canon_sec.extensions}
        assert ".v2.zip" not in {row.extension for row in canon_sec.extensions}

        # Opt-in ignored_from on Tree and ReportProjection.
        tree_res = idx.read(
            opened.Tree(
                "",
                depth=fdu.Bound.ALL,
                include_ignored_from=True,
                page=page,
            )
        ).results[0]
        assert isinstance(tree_res, opened.TreeResult) and tree_res.value.value is not None
        by_path = {row.portable_path: row.ignored_from for row in tree_res.value.value.rows}
        assert by_path["src/lib.rs"] == IgnoredFrom.not_ignored()
        assert by_path["src/debug.log"] == IgnoredFrom.at_depth(1)
        assert by_path["build/sub/out.o"] == IgnoredFrom.at_depth(0)


def test_python_one_shot_int_ns_controls_off_ignored_from_and_jsonl_v15(tmp_path: Path) -> None:
    target = tmp_path / "ancient.txt"
    target.write_text("old", encoding="utf-8")
    # Pre-epoch mtime (-5 seconds before 1970-01-01).
    pre_epoch = -5_000_000_000
    os.utime(target, ns=(pre_epoch, pre_epoch))

    found = fdu.report(
        tmp_path,
        Query(
            views=(View.FILES,),
            selection=Selection(
                filter=Filter(
                    kinds=(EntryKind.FILE,),
                    since=pre_epoch,
                    before=pre_epoch + 1,
                    time=fdu.TimeBasis.MODIFIED,
                    names=(NamePredicate.exact_name("ANCIENT.TXT"),),
                ),
                include_ignored_from=True,
            ),
        ),
        cache=CachePolicy.OFF,
        scan=ScanOptions(read_controls=False),
    )
    assert found.schema == "fdu.report/15"
    assert found.section_versions == {"envelope": 15, "files": 15}
    sec = found.sections[0]
    assert isinstance(sec, FilesSection)
    assert len(sec.files) == 1
    assert sec.files[0].ignored_from == IgnoredFrom.unknown()

    # Exclusive upper bound misses by 1 ns.
    missed = fdu.report(
        tmp_path,
        Query(
            views=(View.FILES,),
            selection=Selection(
                kinds=(EntryKind.FILE,),
                since=pre_epoch - 10,
                before=pre_epoch,
                time=fdu.TimeBasis.MODIFIED,
            ),
        ),
        cache=CachePolicy.OFF,
    )
    missed_sec = missed.sections[0]
    assert isinstance(missed_sec, FilesSection)
    assert len(missed_sec.files) == 0

    # JSONL header carries schema fdu.report/15 and section_versions validated by reader helper.
    jsonl_report = fdu.report(
        tmp_path,
        Query(views=(View.SUMMARY, View.AGES), format=Format.JSONL),
        cache=CachePolicy.OFF,
    )
    header = json.loads(jsonl_report.render(Format.JSONL).splitlines()[0])
    version, versions = validate_report_schema(header, consumed_sections=("summary",))
    assert version == 15
    assert versions == {"envelope": 15, "summary": 15, "ages": 14}
    summary_sec = jsonl_report.sections[0]
    assert isinstance(summary_sec, SummarySection)
    assert summary_sec.summary.children_complete is True
    assert summary_sec.summary.incomplete_dirs == 0
    assert (summary_sec.summary.symlinks, summary_sec.summary.others) == (0, 0)
    assert jsonl_report.request.include_ignored_from is False
    assert found.request.include_ignored_from is True
    assert found.request.extension_level is ExtensionLevel.RAW
    assert IgnoredEntries.INCLUDE.value == "include"
