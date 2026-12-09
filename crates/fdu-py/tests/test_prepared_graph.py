"""Installed Python controls for native retained graph captures and publication."""

from __future__ import annotations

import json
import os
from dataclasses import replace
from pathlib import Path
from typing import Any, cast

import fdu
import pytest

_LIMITS = fdu.PythonAdmissionLimits(
    source_bytes=4096,
    declarations=64,
    retained_bytes=32_768,
    retained_files=16,
    retained_declarations=128,
)


def _file_rows(report: fdu.Report) -> dict[tuple[int, str], int]:
    [section] = report.sections
    assert isinstance(section, fdu.FilesSection)
    return {
        (row.root or 0, row.path.as_posix()): row.bytes
        for row in section.files
        if row.kind is fdu.EntryKind.FILE
    }


def _document(destination: Path) -> dict[str, Any]:
    return cast(dict[str, Any], json.loads(destination.read_bytes()))


def _file_nodes(graph: dict[str, Any]) -> dict[tuple[int, str], int]:
    root_positions = {
        root["key"]: root["report_position"]
        for root in cast(list[dict[str, Any]], graph["inventory"]["roots"])
    }
    return {
        (root_positions[node["root"]], node["path"]): node["attrs"]["size"]
        for node in cast(list[dict[str, Any]], graph["nodes"])
        if node["kind"] == "file"
    }


def test_complete_report_and_metadata_share_one_held_multi_root_inventory(tmp_path: Path) -> None:
    z_root = tmp_path / "z" / "same-name"
    a_root = tmp_path / "a" / "same-name"
    z_root.mkdir(parents=True)
    a_root.mkdir(parents=True)
    (z_root / "shared.txt").write_bytes(b"older")
    (a_root / "shared.txt").write_bytes(b"earlier root")
    expected = {(0, "shared.txt"): 5, (1, "shared.txt"): 12}
    for index in range(128):
        (a_root / f"file-{index:03}.txt").write_bytes(b"x" * index)
        expected[(1, f"file-{index:03}.txt")] = index

    capture = fdu.prepare_graph(
        (z_root, a_root),
        cache=fdu.CachePolicy.ON,
        cache_dir=tmp_path / "cache",
        scan=fdu.ScanOptions(read_controls=False),
    )
    assert isinstance(capture, fdu.PreparedGraph)
    for root in (z_root, a_root):
        persisted = fdu.cache_path(root, cache_dir=tmp_path / "cache")
        assert persisted is not None and persisted.is_file()

    (z_root / "shared.txt").write_bytes(b"new contents after capture")
    (a_root / "later.txt").write_bytes(b"not part of the retained inventory")
    report = capture.report()
    assert report.root is None and report.roots is not None
    assert [root.path for root in report.roots] == [z_root.resolve(), a_root.resolve()]
    assert report.request.scope.read_controls is False
    assert report.analysis is None
    assert _file_rows(report) == expected

    destination = tmp_path / "metadata.json"
    assert capture.write_metadata(destination, format="json") is None
    graph = _document(destination)
    assert graph["schema"] == "fdu.graph/1"
    assert graph["inventory"]["snapshot"] == capture.snapshot
    assert graph["inventory"]["producers"] == []
    assert _file_nodes(graph) == expected
    assert _file_rows(capture.report()) == expected


def test_explicit_limits_and_native_errors_leave_existing_or_missing_outputs(
    tmp_path: Path,
) -> None:
    root = tmp_path / "source"
    root.mkdir()
    (root / "main.py").write_bytes(b"def yes(): pass\n")
    capture = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)
    existing = tmp_path / "existing.json"
    existing.write_bytes(b"prior data")
    with pytest.raises(fdu.FilesystemError) as existing_error:
        capture.write_metadata(existing, format="json")
    assert existing_error.value.filename == str(existing)
    assert existing.read_bytes() == b"prior data"

    target = tmp_path / "not-created.json"
    with pytest.raises(fdu.InvalidArgumentError, match="graph format"):
        capture.write_metadata(target, format=cast(Any, "text"))
    with pytest.raises(fdu.InvalidArgumentError, match="absolute"):
        capture.write_python(target, worker="python-probe", limits=_LIMITS, format="json")
    absent = tmp_path / "no-such-worker"
    with pytest.raises(fdu.FilesystemError) as unavailable:
        capture.write_python(target, worker=absent, limits=_LIMITS, format="json")
    assert unavailable.value.filename == str(absent)
    assert not target.exists()
    with pytest.raises(ValueError, match="source_bytes"):
        replace(_LIMITS, source_bytes=-1)


@pytest.mark.skipif(os.name != "posix", reason="executable marker fixture uses a POSIX shell")
def test_no_worker_discovery_and_no_launch_for_unadmitted_source_or_existing_output(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "root"
    root.mkdir()
    (root / "existing.py").write_bytes(b"def found(): pass\n")
    worker = tmp_path / "python-probe"
    worker.write_text('#!/bin/sh\nprintf ran > "$0.marker"\nexit 9\n', encoding="utf-8")
    worker.chmod(0o700)
    marker = tmp_path / "python-probe.marker"
    monkeypatch.setenv("PATH", str(tmp_path))
    monkeypatch.setenv("FDU_VERIFIED_PYTHON_PROBE", str(worker))

    ordinary = fdu.report(root, cache=fdu.CachePolicy.OFF, analysis=fdu.AnalysisOptions("metrics"))
    assert ordinary.analysis is not None
    capture = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)
    assert capture.report().analysis is None
    existing = tmp_path / "metadata.json"
    capture.write_metadata(existing, format="json")
    before = existing.read_bytes()
    with pytest.raises(fdu.FilesystemError):
        capture.write_python(existing, worker=worker, limits=_LIMITS, format="json")
    assert existing.read_bytes() == before
    assert not marker.exists()

    destination = tmp_path / "capped.json"
    limits = replace(_LIMITS, source_bytes=0)
    summary = capture.write_python(destination, worker=worker, limits=limits, format="json")
    assert summary.snapshot == capture.snapshot
    assert summary.limits == limits
    assert (summary.files, summary.prepared, summary.refused, summary.declarations) == (1, 0, 1, 0)
    assert summary.bytes_read == 0
    graph = _document(destination)
    [file] = [node for node in cast(list[dict[str, Any]], graph["nodes"]) if node["kind"] == "file"]
    [coverage] = file["coverage"]
    assert (coverage["outcome"], coverage["stage"], coverage["reason"]) == (
        "capped",
        "admission",
        "source_bytes",
    )
    assert not marker.exists()


def test_real_worker_exports_original_entities_and_typed_refusals_in_both_encodings(
    tmp_path: Path,
) -> None:
    configured = os.environ.get("FDU_VERIFIED_PYTHON_PROBE")
    if not configured:
        pytest.skip("set FDU_VERIFIED_PYTHON_PROBE to the built declaration worker")
    worker = Path(configured)
    assert worker.is_absolute() and worker.is_file(), worker
    root = tmp_path / "source"
    root.mkdir()
    good = "\ufeff# coding: UTF-8\r\nclass Owner:\r\n    async def \u212a(self): pass\r\n".encode()
    broken = b"def incomplete("
    prior = b"def prior(): pass\n"
    (root / "tést.py").write_bytes(good)
    (root / "broken.py").write_bytes(broken)
    change = root / "change.py"
    change.write_bytes(prior)
    (root / "notes.txt").write_bytes(b"notes")
    cache_dir = tmp_path / "cache"
    analysis = fdu.AnalysisOptions("metrics")
    cold = fdu.prepare_graph(root, cache=fdu.CachePolicy.ON, cache_dir=cache_dir, analysis=analysis)
    cold_report = cold.report()
    assert cold_report.provenance.source is fdu.ReportSource.COLD_SCAN
    capture = fdu.prepare_graph(
        root, cache=fdu.CachePolicy.ON, cache_dir=cache_dir, analysis=analysis
    )
    baseline = capture.report()
    assert baseline.analysis is not None
    assert baseline.provenance.source is fdu.ReportSource.WARM_REVALIDATE
    content_tier = baseline.provenance.tiers.content
    assert content_tier is not None and content_tier.source is fdu.ValueSource.REVALIDATED
    [cold_files] = cold_report.sections
    [warm_files] = baseline.sections
    assert isinstance(cold_files, fdu.FilesSection) and isinstance(warm_files, fdu.FilesSection)
    assert [replace(row, age_ns=None) for row in warm_files.files] == [
        replace(row, age_ns=None) for row in cold_files.files
    ]
    replacement = b"def replacement_with_a_different_size(): pass\n"
    change.write_bytes(replacement)
    destination = tmp_path / "python.json"
    summary = capture.write_python(destination, worker=worker, limits=_LIMITS, format="json")
    streamed = tmp_path / "python.jsonl"
    assert capture.write_python(streamed, worker=worker, limits=_LIMITS) == summary

    assert isinstance(summary, fdu.PythonPreparationReport)
    assert (summary.prepared, summary.refused, summary.inapplicable, summary.files) == (1, 2, 1, 4)
    assert summary.declarations == 2 and summary.snapshot == capture.snapshot
    assert summary.options_fingerprint == 0 and summary.producer_version == 1
    assert summary.bytes_read == len(good) + len(broken)
    graph = _document(destination)
    assert graph["inventory"]["snapshot"] == capture.snapshot
    [producer] = graph["inventory"]["producers"]
    assert producer["id"] == summary.producer
    assert producer["version"] == summary.producer_version
    assert producer["options_fingerprint"] == summary.options_fingerprint
    assert graph["summary"]["complete"] is False
    with streamed.open(encoding="utf-8") as input_file:
        records = [cast(dict[str, Any], json.loads(line)) for line in input_file]
    assert records[0]["inventory"]["snapshot"] == capture.snapshot
    assert [row["node"] for row in records if row["record"] == "node"] == graph["nodes"]
    assert records[-1]["summary"] == graph["summary"]

    nodes = cast(list[dict[str, Any]], graph["nodes"])
    classes = [node for node in nodes if node.get("entity_kind") == "class"]
    [owner] = classes
    [method] = [node for node in nodes if node.get("entity_kind") == "method"]
    assert (owner["name"], method["name"], method["async"], method["parent"]) == (
        "Owner",
        "\u212a",
        True,
        owner["key"],
    )
    assert good[method["name_start"] : method["name_end"]] == "\u212a".encode()
    file_coverages = {node["path"]: node["coverage"][0] for node in nodes if node["kind"] == "file"}
    assert (
        file_coverages["broken.py"]["stage"],
        file_coverages["broken.py"]["reason"],
    ) == ("provider", "failed")
    assert (
        file_coverages["change.py"]["stage"],
        file_coverages["change.py"]["reason"],
    ) == ("source", "changed_during_read")
    assert file_coverages["notes.txt"]["outcome"] == "inapplicable"
    assert _file_nodes(graph) == _file_rows(baseline) == _file_rows(capture.report())
    assert capture.report().sections == baseline.sections

    fresh = fdu.prepare_graph(
        root, cache=fdu.CachePolicy.ON, cache_dir=cache_dir, analysis=analysis
    )
    assert fresh.snapshot != capture.snapshot
    fresh_destination = tmp_path / "after-change.json"
    updated = fresh.write_python(fresh_destination, worker=worker, limits=_LIMITS, format="json")
    assert (updated.prepared, updated.refused, updated.declarations) == (2, 1, 3)
    assert updated.snapshot == fresh.snapshot
    fresh_document = _document(fresh_destination)
    fresh_nodes = cast(list[dict[str, Any]], fresh_document["nodes"])
    [current_file] = [
        node for node in fresh_nodes if node["kind"] == "file" and node["path"] == "change.py"
    ]
    [current_declaration] = [
        node for node in fresh_nodes if node.get("file") == current_file["key"]
    ]
    assert current_declaration["name"] == "replacement_with_a_different_size"
    assert replacement[current_declaration["name_start"] : current_declaration["name_end"]] == (
        b"replacement_with_a_different_size"
    )
    assert _file_rows(fresh.report())[(0, "change.py")] == len(replacement)
    assert _file_rows(capture.report())[(0, "change.py")] == len(prior)
