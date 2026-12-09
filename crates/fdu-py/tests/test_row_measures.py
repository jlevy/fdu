"""Every requested metric on every row reaches Python as the engine measured it."""

from __future__ import annotations

import contextlib
import copy
import os
import pickle
from dataclasses import asdict, replace
from pathlib import Path
from types import MappingProxyType

import fdu
import pytest
from fdu._models import _FrozenMeasureMap, _row_metrics, _type_mix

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
        assert row.metrics is not None
        assert row in {row}
        assert asdict(row)["metrics"]["all"]["values"]["code_lines"] == 1
        shallow = copy.copy(row)
        assert shallow == row and hash(shallow) == hash(row)
        deep_a, deep_b = copy.deepcopy((row, row))
        assert deep_a == row and deep_a is deep_b and hash(deep_a) == hash(row)
        updated_metrics = replace(
            row.metrics,
            all=replace(row.metrics.all, values={"code_lines": 99}),
        )
        updated_row = replace(row, metrics=updated_metrics)
        assert updated_row.metrics is not None
        assert isinstance(updated_row.metrics.all.values, _FrozenMeasureMap)
        assert updated_row.metrics.all.values["code_lines"] == 99
        assert updated_row.metrics.all.coverage is row.metrics.all.coverage
        assert updated_row in {updated_row}
        assert asdict(updated_row)["metrics"]["all"]["values"]["code_lines"] == 99
        for protocol in range(pickle.HIGHEST_PROTOCOL + 1):
            restored = pickle.loads(pickle.dumps(row, protocol=protocol))
            assert restored == row
            assert hash(restored) == hash(row)
            restored_updated = pickle.loads(pickle.dumps(updated_row, protocol=protocol))
            assert restored_updated == updated_row
            assert hash(restored_updated) == hash(updated_row)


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


def test_frozen_measure_map_equality_immutability_copy_and_pickle_protocols() -> None:
    first = _FrozenMeasureMap({"a": 1, "b": 2})
    reordered = _FrozenMeasureMap({"b": 2, "a": 1})
    assert first == reordered
    assert hash(first) == hash(reordered)
    seen = {first}
    assert reordered in seen

    # Equality against dict, MappingProxyType, and unhashable-value dicts (without raising).
    expected_dict = {"a": 1, "b": 2}
    assert first == expected_dict
    assert expected_dict == first
    assert first != {"a": 1}
    proxy = MappingProxyType({"a": 1, "b": 2})
    assert first == proxy
    assert proxy == first
    unhashable_dict = {"a": [1, 2], "b": {"nested": 3}}
    assert (first == unhashable_dict) is False
    assert (unhashable_dict == first) is False
    assert first != unhashable_dict
    assert unhashable_dict != first
    assert (first == [("a", 1), ("b", 2)]) is False

    # Mutation guards: item assignment, attribute mutation/deletion, and direct __init__.
    with pytest.raises(TypeError):
        first["a"] = 99  # type: ignore[index]
    with pytest.raises(TypeError):
        del first["a"]  # type: ignore[attr-defined]
    with pytest.raises(AttributeError):
        first._data = MappingProxyType({})
    with pytest.raises(AttributeError):
        del first._data
    with pytest.raises(AttributeError):
        first.extra = 1  # type: ignore[attr-defined]

    assert _FrozenMeasureMap.__init__ is object.__init__
    before_hash = hash(first)
    with contextlib.suppress(TypeError):
        first.__init__({"a": 99})  # type: ignore[misc]
    assert dict(first) == {"a": 1, "b": 2}
    assert hash(first) == before_hash
    assert first in seen

    # Shallow copy and deepcopy with shared-reference memo preservation.
    shallow = copy.copy(first)
    assert isinstance(shallow, _FrozenMeasureMap)
    assert shallow == first
    assert hash(shallow) == before_hash

    shared_list = [1, 2]
    with_shared = _FrozenMeasureMap({"x": shared_list, "y": shared_list})
    copied_a, copied_b, copied_list = copy.deepcopy((with_shared, with_shared, shared_list))
    assert copied_a is copied_b
    assert copied_a["x"] is copied_a["y"] is copied_list
    assert copied_list == shared_list and copied_list is not shared_list

    # Pickle round-trips across all protocols.
    for protocol in range(pickle.HIGHEST_PROTOCOL + 1):
        restored = pickle.loads(pickle.dumps(first, protocol=protocol))
        assert isinstance(restored, _FrozenMeasureMap)
        assert restored == first
        assert hash(restored) == before_hash


def test_public_measure_dataclasses_normalize_mappings_and_isolate_aliases() -> None:
    for use_proxy in (False, True):
        raw_outcomes = {"analyzed": 2}
        cov = fdu.MeasureCoverage(
            measured_files=2,
            missing_records=0,
            outcomes=MappingProxyType(raw_outcomes) if use_proxy else raw_outcomes,
        )
        raw_values: dict[str, int | None] = {"code_lines": 10, "blank_lines": None}
        raw_coverage = {"lines": cov, "code": cov}
        measure = fdu.Measure(
            files=2,
            bytes=128,
            allocated_bytes=4096,
            values=MappingProxyType(raw_values) if use_proxy else raw_values,
            coverage=MappingProxyType(raw_coverage) if use_proxy else raw_coverage,
        )
        raw_est: dict[str, int | None] = {"document_words": 50, "logical_words": None}
        estimate = fdu.Estimate(
            values=MappingProxyType(raw_est) if use_proxy else raw_est,
        )

        assert isinstance(cov.outcomes, _FrozenMeasureMap)
        assert isinstance(measure.values, _FrozenMeasureMap)
        assert isinstance(measure.coverage, _FrozenMeasureMap)
        assert isinstance(estimate.values, _FrozenMeasureMap)

        cov_hash = hash(cov)
        measure_hash = hash(measure)
        estimate_hash = hash(estimate)

        # Mutating caller-owned backing dicts after construction must not affect dataclasses.
        raw_outcomes["analyzed"] = 999
        raw_outcomes["binary"] = 1
        raw_values["code_lines"] = 999
        raw_values["extra"] = 1
        raw_coverage["words"] = fdu.MeasureCoverage(0, 2, {})
        raw_est["document_words"] = 999

        assert dict(cov.outcomes) == {"analyzed": 2}
        assert dict(measure.values) == {"code_lines": 10, "blank_lines": None}
        assert set(measure.coverage) == {"lines", "code"}
        assert dict(estimate.values) == {"document_words": 50, "logical_words": None}
        assert hash(cov) == cov_hash
        assert hash(measure) == measure_hash
        assert hash(estimate) == estimate_hash

        for obj in (cov, measure, estimate):
            assert obj in {obj}
            shallow = copy.copy(obj)
            assert shallow == obj and hash(shallow) == hash(obj)
            deep_a, deep_b = copy.deepcopy((obj, obj))
            assert deep_a == obj and deep_a is deep_b and hash(deep_a) == hash(obj)
            for protocol in range(pickle.HIGHEST_PROTOCOL + 1):
                restored = pickle.loads(pickle.dumps(obj, protocol=protocol))
                assert restored == obj
                assert hash(restored) == hash(obj)

        deep_measure = copy.deepcopy(measure)
        assert deep_measure.coverage["lines"] is deep_measure.coverage["code"]

        assert asdict(cov)["outcomes"] == {"analyzed": 2}
        assert asdict(measure)["values"] == {"code_lines": 10, "blank_lines": None}
        assert asdict(estimate)["values"] == {"document_words": 50, "logical_words": None}

        # Read-only mapping guards on normalized fields.
        with pytest.raises(TypeError):
            cov.outcomes["analyzed"] = 3  # type: ignore[index]
        with pytest.raises(TypeError):
            measure.values["code_lines"] = 3  # type: ignore[index]
        with pytest.raises(TypeError):
            measure.coverage["lines"] = cov  # type: ignore[index]
        with pytest.raises(TypeError):
            estimate.values["document_words"] = 3  # type: ignore[index]

        # dataclasses.replace normalizes new mappings and reuses existing _FrozenMeasureMap.
        cov_same_map = replace(cov, measured_files=3)
        assert cov_same_map.outcomes is cov.outcomes
        new_outcomes = {"binary": 1}
        cov_new_map = replace(
            cov,
            outcomes=MappingProxyType(new_outcomes) if use_proxy else new_outcomes,
        )
        new_outcomes["binary"] = 99
        assert isinstance(cov_new_map.outcomes, _FrozenMeasureMap)
        assert dict(cov_new_map.outcomes) == {"binary": 1}
        assert cov_new_map in {cov_new_map}

        new_vals: dict[str, int | None] = {"code_lines": 20}
        measure_new_vals = replace(
            measure,
            values=MappingProxyType(new_vals) if use_proxy else new_vals,
        )
        new_vals["code_lines"] = 99
        assert isinstance(measure_new_vals.values, _FrozenMeasureMap)
        assert dict(measure_new_vals.values) == {"code_lines": 20}
        assert measure_new_vals.coverage is measure.coverage
        assert measure_new_vals in {measure_new_vals}

        new_cov_map = {"words": cov_new_map}
        measure_new_cov = replace(
            measure,
            coverage=MappingProxyType(new_cov_map) if use_proxy else new_cov_map,
        )
        new_cov_map["lines"] = cov
        assert isinstance(measure_new_cov.coverage, _FrozenMeasureMap)
        assert dict(measure_new_cov.coverage) == {"words": cov_new_map}
        assert measure_new_cov.values is measure.values

        new_est_vals: dict[str, int | None] = {"document_words": 77}
        estimate_replaced = replace(
            estimate,
            values=MappingProxyType(new_est_vals) if use_proxy else new_est_vals,
        )
        new_est_vals["document_words"] = 99
        assert isinstance(estimate_replaced.values, _FrozenMeasureMap)
        assert dict(estimate_replaced.values) == {"document_words": 77}
        assert estimate_replaced in {estimate_replaced}

    # Default-constructed Measure and Estimate remain normalized, hashable, and picklable.
    empty_measure = fdu.Measure(files=0, bytes=0, allocated_bytes=0)
    empty_estimate = fdu.Estimate()
    assert isinstance(empty_measure.values, _FrozenMeasureMap)
    assert isinstance(empty_measure.coverage, _FrozenMeasureMap)
    assert isinstance(empty_estimate.values, _FrozenMeasureMap)
    for empty in (empty_measure, empty_estimate):
        assert empty in {empty}
        assert asdict(empty) is not None
        for protocol in range(pickle.HIGHEST_PROTOCOL + 1):
            assert pickle.loads(pickle.dumps(empty, protocol=protocol)) == empty
