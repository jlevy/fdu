"""Every requested metric on every row reaches Python as the engine measured it."""

from __future__ import annotations

import os
import pickle
from dataclasses import asdict
from pathlib import Path

import fdu
import pytest
from fdu._models import _row_metrics, _type_mix

ANALYSIS = fdu.AnalysisOptions(analyze=fdu.Analysis.ALL)


def fixture(root: Path) -> None:
    (root / "src").mkdir(parents=True)
    (root / "src" / "main.rs").write_text("fn main() {\n}\n// comment\n")
    (root / "src" / "lib.rs").write_text("pub fn f() {}\n")
    (root / "README.md").write_text("# Guide\n\nSome words here.\n")
    (root / "notes.txt").write_text("plain words\n")


def nodes(tree: fdu.TreeNode) -> list[fdu.TreeNode]:
    found = [tree]
    for child in tree.children:
        found.extend(nodes(child))
    return found


def test_tree_rows_carry_measures_estimates_classification_and_a_type_mix(
    tmp_path: Path,
) -> None:
    fixture(tmp_path)
    selection = fdu.Selection(type_mix=1, min_share="0%")
    query = fdu.Query(views=(fdu.View.TREE,), selection=selection)
    report = fdu.report(tmp_path, query, analysis=ANALYSIS, cache=fdu.CachePolicy.OFF)
    assert report.schema == "fdu.report/14"
    assert report.request.type_mix == 1
    section = report.sections[0]
    assert isinstance(section, fdu.TreeSection) and section.tree is not None
    for node in nodes(section.tree):
        assert node.metrics is not None and node.estimates is not None
        assert (node.metrics.all.files, node.metrics.all.bytes) == (node.files, node.bytes)
        assert "code_lines" in node.metrics.all.values
        assert "logical_words" not in node.metrics.all.values, "a pooled metric is no measure"
        assert "document_words" in node.estimates.all.values
        if node.kind is fdu.EntryKind.FILE:
            assert node.classification is not None and node.type_mix is None
        else:
            assert node.classification is None and node.type_mix is not None
    root = section.tree
    assert root.metrics is not None and root.metrics.all.values["code_lines"] == 3
    assert root.type_mix is not None and root.type_mix.others is not None
    assert [share.file_type for share in root.type_mix.types] == ["rust"]
    kept = sum(share.metrics.all.files for share in root.type_mix.types)
    assert kept + root.type_mix.others.metrics.all.files == root.files


def test_list_rows_measure_what_the_sort_ranks(tmp_path: Path) -> None:
    fixture(tmp_path)
    selection = fdu.Selection(sort=fdu.SortKey.CODE_LINES)
    query = fdu.Query(views=(fdu.View.LIST,), selection=selection, format=fdu.Format.JSON)
    report = fdu.report(tmp_path, query, analysis=ANALYSIS, cache=fdu.CachePolicy.OFF)
    section = report.sections[0]
    assert isinstance(section, fdu.FilesSection)
    for row in section.files:
        assert row.metrics is not None
        assert row.metrics.all.values.get("code_lines") == row.sort_value
        assert row.type_mix is None, "no type mix was asked for"


def test_partial_coverage_survives_hidden_children_and_the_type_remainder(tmp_path: Path) -> None:
    (tmp_path / "src" / "hidden").mkdir(parents=True)
    (tmp_path / "src" / "good.rs").write_text("fn main() {}\n")
    (tmp_path / "src" / "hidden" / "bad.rs").write_bytes(b"invalid \xff\n")
    query = fdu.Query(
        views=(fdu.View.LIST, fdu.View.TREE),
        selection=fdu.Selection(depth=1, type_mix=0, min_share="0%"),
        format=fdu.Format.JSON,
    )
    report = fdu.report(tmp_path, query, analysis=ANALYSIS, cache=fdu.CachePolicy.OFF)
    assert report.status.complete
    listed, tree = report.sections
    assert isinstance(listed, fdu.FilesSection)
    assert isinstance(tree, fdu.TreeSection) and tree.tree is not None
    src = next(row for row in listed.files if row.path == Path("src"))
    node = next(node for node in nodes(tree.tree) if node.path == Path("src"))
    assert node.children == (), "both contributing files are hidden by depth"
    assert src.metrics == node.metrics and src.estimates == node.estimates
    assert src.metrics is not None
    assert src.metrics.all.files == 2 and src.metrics.all.values["code_lines"] == 1
    assert src.metrics.all == src.metrics.unignored
    for unit in ("lines", "code", "words"):
        coverage = src.metrics.all.coverage[unit]
        assert coverage.measured_files == 1 and coverage.missing_records == 0
        assert dict(coverage.outcomes) == {"analyzed": 1, "invalid_utf8": 1}
    assert src.estimates is not None and src.estimates.all.values["logical_words"] is not None
    assert src.type_mix is not None and src.type_mix.others is not None
    assert src.type_mix.others.metrics == src.metrics
    assert src.type_mix == node.type_mix

    for row in (src, node):
        assert row in {row}
        assert asdict(row)["metrics"]["all"]["values"]["code_lines"] == 1
        restored = pickle.loads(pickle.dumps(row))
        assert restored == row
        assert hash(restored) == hash(row)


def test_type_mixes_use_the_file_rows_content_detection(tmp_path: Path) -> None:
    (tmp_path / "src").mkdir()
    (tmp_path / "src" / "script.inc").write_text(
        "# vim: set filetype=rust:\n// comment\nfn main() {}\n"
    )
    query = fdu.Query(
        views=(fdu.View.LIST, fdu.View.TREE, fdu.View.TYPES),
        selection=fdu.Selection(type_mix=fdu.Bound.ALL, min_share="0%"),
        format=fdu.Format.JSON,
    )
    report = fdu.report(tmp_path, query, analysis=ANALYSIS, cache=fdu.CachePolicy.OFF)
    listed, tree, grouped = report.sections
    assert isinstance(listed, fdu.FilesSection)
    file = next(row for row in listed.files if row.kind is fdu.EntryKind.FILE)
    assert file.classification is not None and file.classification.file_type == "rust"
    src = next(row for row in listed.files if row.kind is fdu.EntryKind.DIR)
    assert src.type_mix is not None and src.type_mix.types[0].file_type == "rust"
    assert isinstance(tree, fdu.TreeSection) and tree.tree is not None
    assert tree.tree.type_mix is not None and tree.tree.type_mix.types[0].file_type == "rust"
    assert isinstance(grouped, fdu.MetricsSection) and grouped.rows[0].id == "unknown:.inc"


def test_empty_directories_have_unknown_unignored_populations_without_controls(
    tmp_path: Path,
) -> None:
    (tmp_path / "empty").mkdir()
    links = tmp_path / "links"
    links.mkdir()
    if os.name != "nt":
        (links / "link").symlink_to("../empty", target_is_directory=True)
    report = fdu.report(
        tmp_path,
        fdu.Query(
            views=(fdu.View.LIST, fdu.View.TREE),
            format=fdu.Format.JSON,
            selection=fdu.Selection(min_share="0%"),
        ),
        scan=fdu.ScanOptions(read_controls=False),
        analysis=ANALYSIS,
        cache=fdu.CachePolicy.OFF,
    )
    listed, tree = report.sections
    assert isinstance(listed, fdu.FilesSection)
    assert isinstance(tree, fdu.TreeSection) and tree.tree is not None
    directories = [row for row in listed.files if row.kind is fdu.EntryKind.DIR]
    assert len(directories) == 2
    for row in directories:
        node = next(node for node in nodes(tree.tree) if node.path == row.path)
        assert row.ignored is None
        assert row.metrics is not None and row.metrics.all.files == 0
        assert row.metrics.unignored is None
        assert row.estimates is not None and row.estimates.unignored is None
        assert row.metrics == node.metrics and row.estimates == node.estimates


def test_measure_decoder_keeps_coverage_separate_from_future_metric_keys() -> None:
    raw = {
        "files": 3,
        "bytes": 2**63 + 1,
        "allocated_bytes": 4096,
        "physical_lines": 7,
        "future_metric": None,
        "coverage": {
            "lines": {
                "measured_files": 1,
                "missing_records": 1,
                "outcomes": {"analyzed": 1, "invalid_utf8": 1},
            }
        },
    }
    pair = _row_metrics({"all": raw, "unignored": None})
    assert pair is not None and pair.unignored is None
    assert pair.all.bytes == 2**63 + 1
    assert dict(pair.all.values) == {"physical_lines": 7, "future_metric": None}
    coverage = pair.all.coverage["lines"]
    assert coverage.measured_files == 1 and coverage.missing_records == 1
    assert sum(coverage.outcomes.values()) + coverage.missing_records == pair.all.files
    with pytest.raises(TypeError):
        pair.all.coverage["lines"] = coverage  # type: ignore[index]
    with pytest.raises(TypeError):
        coverage.outcomes["analyzed"] = 2  # type: ignore[index]
    mix = _type_mix(
        {
            "types": [],
            "others": {"omitted_distinct_values": 1, "metrics": {"all": raw, "unignored": raw}},
        }
    )
    assert mix is not None and mix.others is not None and mix.others.metrics.all == pair.all
    metadata = _row_metrics(
        {"all": {"files": 0, "bytes": 0, "allocated_bytes": 0}, "unignored": None}
    )
    assert metadata is not None and dict(metadata.all.coverage) == {}


def test_a_metadata_report_carries_no_measures(tmp_path: Path) -> None:
    fixture(tmp_path)
    report = fdu.report(tmp_path, fdu.Query(views=(fdu.View.TREE,)), cache=fdu.CachePolicy.OFF)
    assert report.request.type_mix is None
    section = report.sections[0]
    assert isinstance(section, fdu.TreeSection) and section.tree is not None
    for node in nodes(section.tree):
        assert node.metrics is None and node.estimates is None and node.type_mix is None
        assert (node.classification is not None) == (node.kind is fdu.EntryKind.FILE)


def test_a_type_mix_without_directory_rows_is_refused(tmp_path: Path) -> None:
    fixture(tmp_path)
    query = fdu.Query(views=(fdu.View.SUMMARY,), selection=fdu.Selection(type_mix=fdu.Bound.ALL))
    with pytest.raises(fdu.InvalidArgumentError, match="type_mix"):
        fdu.report(tmp_path, query, cache=fdu.CachePolicy.OFF)


def test_a_negative_type_mix_is_refused_before_the_native_call() -> None:
    with pytest.raises(ValueError, match="type_mix"):
        fdu.Selection(type_mix=-1)
