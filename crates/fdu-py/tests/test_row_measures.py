"""Every requested metric on every row reaches Python as the engine measured it."""

from __future__ import annotations

from pathlib import Path

import fdu
import pytest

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
