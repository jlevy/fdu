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
@pytest.mark.parametrize("with_compiler", [False, True])
def test_no_worker_discovery_and_no_launch_for_unadmitted_source_or_existing_output(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, with_compiler: bool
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
        capture.write_python(
            existing,
            worker=worker,
            compiler=worker if with_compiler else None,
            limits=_LIMITS,
            format="json",
        )
    assert existing.read_bytes() == before
    assert not marker.exists()

    destination = tmp_path / "capped.json"
    limits = replace(_LIMITS, source_bytes=0)
    summary = capture.write_python(
        destination,
        worker=worker,
        compiler=worker if with_compiler else None,
        limits=limits,
        format="json",
    )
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
    assert summary.producer == "ruff-python-parser-0.0.23/py312/declarations"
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


def test_compiler_selection_requires_absolute_existing_paths_before_publication(
    tmp_path: Path,
) -> None:
    root = tmp_path / "source"
    root.mkdir()
    (root / "main.py").write_bytes(b"def yes(): pass\n")
    capture = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)
    worker = tmp_path / "selected-worker"
    worker.write_bytes(b"not launched")
    target = tmp_path / "not-created.json"
    with pytest.raises(fdu.InvalidArgumentError, match=r"compiler.*absolute"):
        capture.write_python(target, worker=worker, compiler="python3", limits=_LIMITS)
    absent = tmp_path / "no-such-executable"
    for selected_worker, compiler, failing_path in [
        (worker, absent, absent),
        (absent, worker, absent),
        (worker, root, root),
    ]:
        with pytest.raises(fdu.FilesystemError) as unavailable:
            capture.write_python(target, worker=selected_worker, compiler=compiler, limits=_LIMITS)
        assert unavailable.value.strerror
        assert unavailable.value.filename == str(failing_path)
        assert not target.exists()


def test_explicit_compiler_withholds_whole_refused_file_and_preserves_original_projection(
    tmp_path: Path,
) -> None:
    configured_worker = os.environ.get("FDU_VERIFIED_PYTHON_PROBE")
    configured_compiler = os.environ.get("FDU_QA_CPYTHON312")
    if not configured_worker or not configured_compiler:
        pytest.skip("set FDU_VERIFIED_PYTHON_PROBE and FDU_QA_CPYTHON312 to pinned executables")
    worker, compiler = Path(configured_worker), Path(configured_compiler)
    assert worker.is_absolute() and worker.is_file(), worker
    assert compiler.is_absolute() and compiler.is_file(), compiler
    root = tmp_path / "source"
    root.mkdir()
    good = "\ufeff# coding: UTF-8\r\ndef \u212a(): pass\r\nraise RuntimeError('never run')\r\n".encode()
    refused = b"def withheld(): pass\nreturn\n"
    latin1 = b"#coding:latin1\r\n\r\n\r\n\r\n"
    (root / "good.py").write_bytes(good)
    (root / "refused.py").write_bytes(refused)
    (root / "encoding.py").write_bytes(latin1)
    capture = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)
    baseline = capture.report()
    ordinary_path = tmp_path / "ordinary.json"
    ordinary = capture.write_python(ordinary_path, worker=worker, limits=_LIMITS, format="json")
    assert (ordinary.prepared, ordinary.refused, ordinary.declarations) == (2, 1, 2)
    assert ordinary.producer == "ruff-python-parser-0.0.23/py312/declarations"
    ordinary_graph = _document(ordinary_path)
    assert ordinary_graph["summary"]["complete"] is False
    [ordinary_encoded] = [
        node for node in ordinary_graph["nodes"] if node.get("path") == "encoding.py"
    ]
    [ordinary_coverage] = ordinary_encoded["coverage"]
    assert ordinary_coverage["reason"] == "failed"

    document = tmp_path / "compiled.json"
    summary = capture.write_python(
        document, worker=worker, compiler=compiler, limits=_LIMITS, format="json"
    )
    streamed = tmp_path / "compiled.jsonl"
    assert (
        capture.write_python(streamed, worker=worker, compiler=compiler, limits=_LIMITS) == summary
    )
    assert summary.producer == (
        "ruff-python-parser-0.0.23/py312/declarations+cpython-3.12.13/compile"
    )
    assert (summary.producer_version, summary.options_fingerprint) == (1, 0)
    assert (summary.files, summary.prepared, summary.refused, summary.declarations) == (3, 1, 2, 1)
    assert summary.bytes_read == len(good) + len(refused) + len(latin1)
    assert summary.snapshot == capture.snapshot
    graph = _document(document)
    [producer] = graph["inventory"]["producers"]
    assert (producer["id"], producer["version"], producer["options_fingerprint"]) == (
        summary.producer,
        1,
        0,
    )
    assert graph["summary"]["complete"] is False
    nodes = cast(list[dict[str, Any]], graph["nodes"])
    [declaration] = [node for node in nodes if node.get("entity_kind") == "function"]
    assert declaration["name"] == "\u212a"
    assert good[declaration["name_start"] : declaration["name_end"]] == "\u212a".encode()
    [blocked_file] = [node for node in nodes if node.get("path") == "refused.py"]
    [coverage] = blocked_file["coverage"]
    assert (coverage["outcome"], coverage["stage"], coverage["reason"]) == (
        "unsupported",
        "provider",
        "unsupported",
    )
    assert not any(node.get("file") == blocked_file["key"] for node in nodes)
    [encoded_file] = [node for node in nodes if node.get("path") == "encoding.py"]
    [encoded_coverage] = encoded_file["coverage"]
    assert (encoded_coverage["outcome"], encoded_coverage["stage"], encoded_coverage["reason"]) == (
        "unsupported",
        "source",
        "unsupported_encoding",
    )
    assert not any(node.get("file") == encoded_file["key"] for node in nodes)
    records = [
        cast(dict[str, Any], json.loads(line)) for line in streamed.read_bytes().splitlines()
    ]
    for field in ("snapshot", "revision", "scope", "producers"):
        assert records[0]["inventory"][field] == graph["inventory"][field]
    assert [row["node"] for row in records if row["record"] == "node"] == nodes
    assert records[-1]["summary"] == graph["summary"]
    assert _file_nodes(graph) == _file_rows(baseline)
    assert capture.report().sections == baseline.sections

    # An explicitly wrong runtime keeps the selected producer and refuses every file.
    # It cannot silently fall back to the otherwise successful declaration worker.
    unavailable_path = tmp_path / "unavailable.json"
    unavailable = capture.write_python(
        unavailable_path, worker=worker, compiler=worker, limits=_LIMITS, format="json"
    )
    assert unavailable.producer == summary.producer
    assert (unavailable.prepared, unavailable.refused, unavailable.declarations) == (0, 3, 0)
    unavailable_graph = _document(unavailable_path)
    assert unavailable_graph["summary"]["complete"] is False
    assert [
        (coverage["outcome"], coverage["stage"], coverage["reason"])
        for node in unavailable_graph["nodes"]
        if node["kind"] == "file"
        for coverage in node["coverage"]
    ] == [("unreliable", "provider", "failed")] * 3


def test_prepared_graph_accepts_format_enum_for_metadata_and_python(tmp_path: Path) -> None:
    root = tmp_path / "tree"
    root.mkdir()
    (root / "sample.py").write_bytes(b"def f(): pass\n")
    worker = tmp_path / "stub-worker"
    worker.write_bytes(b"not launched")
    prepared = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)

    meta_json = tmp_path / "meta.json"
    meta_jsonl = tmp_path / "meta.jsonl"
    prepared.write_metadata(meta_json, format=fdu.Format.JSON)
    prepared.write_metadata(meta_jsonl, format=fdu.Format.JSONL)
    assert _document(meta_json)["inventory"]["snapshot"] == prepared.snapshot
    assert json.loads(meta_jsonl.read_text(encoding="utf-8").splitlines()[0])["record"] == "header"

    zero_limits = fdu.PythonAdmissionLimits(
        source_bytes=0,
        declarations=8,
        retained_bytes=1024,
        retained_files=8,
        retained_declarations=16,
    )
    py_json = tmp_path / "py.json"
    py_jsonl = tmp_path / "py.jsonl"
    report_json = prepared.write_python(
        py_json, worker=worker, limits=zero_limits, format=fdu.Format.JSON
    )
    report_jsonl = prepared.write_python(
        py_jsonl, worker=worker, limits=zero_limits, format=fdu.Format.JSONL
    )
    assert report_json == report_jsonl
    assert _document(py_json)["summary"]["complete"] is False
    assert json.loads(py_jsonl.read_text(encoding="utf-8").splitlines()[0])["record"] == "header"
