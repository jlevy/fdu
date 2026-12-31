"""Tests for language-extensible PreparedGraph exports in Python."""

from __future__ import annotations

import json
from pathlib import Path

import fdu
import pytest


def test_prepare_graph_polyglot_writes_metadata_and_all_five_languages(tmp_path: Path) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    (root / "app.py").write_text(
        "import os\nclass Greeter(Base):\n    def __init__(self): pass\n",
        encoding="utf-8",
    )
    (root / "util.js").write_text(
        "import { x } from './dep';\nexport class Box extends Base { open() {} }\n",
        encoding="utf-8",
    )
    (root / "widget.jsx").write_text(
        "export function Widget() { return <div />; }\n",
        encoding="utf-8",
    )
    (root / "types.ts").write_text(
        "export interface Named extends Base { name: string; }\nexport type Alias = string;\n",
        encoding="utf-8",
    )
    (root / "page.tsx").write_text(
        "export const Page = () => <main />;\n",
        encoding="utf-8",
    )
    (root / "lib.rs").write_text(
        "use std::io::Read;\npub struct Engine { pub n: usize }\n"
        "impl Display for Engine { fn fmt(&self) {} }\n",
        encoding="utf-8",
    )
    (root / "Main.lean").write_text(
        "import Init.Data.Nat\nnamespace Demo\ndef origin : Nat := 0\nend Demo\n",
        encoding="utf-8",
    )
    (root / "notes.txt").write_text("hello\n", encoding="utf-8")

    prepared = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)
    assert prepared.snapshot
    report = prepared.report()
    assert report.scanned.files == 8

    meta_out = tmp_path / "meta.json"
    prepared.write_metadata(meta_out, format=fdu.Format.JSON)
    meta_doc = json.loads(meta_out.read_text(encoding="utf-8"))
    assert meta_doc["schema"] == "fdu.graph/1"
    assert meta_doc["inventory"]["snapshot"] == prepared.snapshot
    assert meta_doc["inventory"]["producers"] == []

    graph_out = tmp_path / "graph.json"
    summary = prepared.write_graph(graph_out, format=fdu.Format.JSON)
    assert isinstance(summary, fdu.GraphExportReport)
    assert summary.snapshot == prepared.snapshot
    assert summary.complete is True
    assert summary.admitted_files == 7
    assert summary.inapplicable_files == 1
    assert summary.entities > 10
    assert summary.relations >= 5

    graph_doc = json.loads(graph_out.read_text(encoding="utf-8"))
    assert graph_doc["schema"] == "fdu.graph/1"
    assert graph_doc["inventory"]["snapshot"] == prepared.snapshot
    assert graph_doc["summary"]["complete"] is True
    entity_langs = {
        node["language"] for node in graph_doc["nodes"] if node["kind"] not in ("dir", "file")
    }
    assert entity_langs == {
        "python",
        "javascript",
        "jsx",
        "typescript",
        "tsx",
        "rust",
        "lean",
    }

    # Language filter narrows extraction cleanly.
    rust_lean_out = tmp_path / "rust-lean.jsonl"
    filtered = prepared.write_graph(rust_lean_out, languages=("rust", "lean"))
    assert filtered.admitted_files == 2
    assert filtered.inapplicable_files == 6
    lines = [json.loads(line) for line in rust_lean_out.read_text(encoding="utf-8").splitlines()]
    assert lines[0]["record"] == "header"
    assert lines[-1]["record"] == "summary"
    assert lines[-1]["summary"]["complete"] is True


def test_prepare_graph_rejects_unknown_language_and_invalid_limits(tmp_path: Path) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    (root / "a.py").write_text("x = 1\n", encoding="utf-8")
    prepared = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)

    with pytest.raises(fdu.InvalidArgumentError):
        prepared.write_graph(tmp_path / "out.jsonl", languages=("cobol",))

    with pytest.raises(fdu.InvalidArgumentError, match="empty"):
        prepared.write_graph(tmp_path / "empty.jsonl", languages=())

    with pytest.raises(TypeError, match="not str or bytes"):
        prepared.write_graph(tmp_path / "bare-str.jsonl", languages="rust")

    with pytest.raises(TypeError, match="not str or bytes"):
        prepared.write_graph(tmp_path / "bare-bytes.jsonl", languages=b"rust")  # type: ignore[arg-type]

    with pytest.raises(fdu.InvalidArgumentError, match="include_structure=False"):
        prepared.write_graph(
            tmp_path / "meta-langs.jsonl",
            include_structure=False,
            languages=("python",),
        )

    with pytest.raises(fdu.InvalidArgumentError, match="include_structure=False"):
        prepared.write_graph(
            tmp_path / "meta-limits.jsonl",
            include_structure=False,
            limits=fdu.ExtractionLimits(max_file_bytes=1024),
        )

    meta_only = prepared.write_graph(tmp_path / "meta-ok.jsonl", include_structure=False)
    assert meta_only.complete is True
    assert meta_only.admitted_files == 0

    with pytest.raises(ValueError, match="non-negative integer"):
        fdu.ExtractionLimits(max_file_bytes=-1)


def test_prepare_graph_filtered_and_metrics_negotiates_v2_and_enforces_narrow_only(
    tmp_path: Path,
) -> None:
    root = tmp_path / "repo"
    (root / "src" / "sub").mkdir(parents=True)
    (root / "ignored_dir").mkdir()
    (root / ".gitignore").write_text("ignored_dir/\n", encoding="utf-8")
    (root / "src" / "app.py").write_text("def greet():\n    return 'hi'\n", encoding="utf-8")
    (root / "src" / "sub" / "Spec.hlean").write_text("def zero : Nat := 0\n", encoding="utf-8")
    (root / "ignored_dir" / "gen.py").write_text("def ignored(): pass\n", encoding="utf-8")

    # Capture with ignored=EXCLUDE and metrics analysis enabled.
    prepared = fdu.prepare_graph(
        root,
        ignored=fdu.IgnoredEntries.EXCLUDE,
        analysis=fdu.AnalysisOptions(analyze="metrics"),
        cache=fdu.CachePolicy.OFF,
    )

    # Narrow-only export filter with include_metrics=True -> fdu.graph/2.
    out = tmp_path / "filtered_metrics.json"
    export_filter = fdu.Filter(include=("*.py", "*.hlean"))
    report = prepared.write_graph(
        out,
        format=fdu.Format.JSON,
        include_metrics=True,
        filter=export_filter,
    )
    assert report.schema == "fdu.graph/2"
    assert report.complete is True
    assert report.selected_files == 2
    assert report.admitted_files == 2

    doc = json.loads(out.read_text(encoding="utf-8"))
    assert doc["schema"] == "fdu.graph/2"
    assert doc["inventory"]["scope"]["population"] == "exclude"
    assert doc["inventory"]["scope"]["include_metrics"] is True
    files = {n["portable_path"]: n for n in doc["nodes"] if n["kind"] == "file"}
    assert set(files) == {"src/app.py", "src/sub/Spec.hlean"}
    assert files["src/app.py"]["language"] == "python"
    assert files["src/app.py"]["metrics"]["code"]["code_lines"] == 2
    assert files["src/app.py"]["extraction"]["disposition"] == "admitted"
    assert files["src/sub/Spec.hlean"]["language"] == "lean"
    assert files["src/sub/Spec.hlean"]["extraction"]["disposition"] == "admitted"

    # Structural ancestor dirs marked distinctly from selected nodes.
    dirs = {n["portable_path"]: n for n in doc["nodes"] if n["kind"] == "dir"}
    assert dirs["src"]["selected"] is False
    assert dirs["src"]["structural_context"] is True

    # Contradictory export filter widening ignored mode -> InvalidArgumentError.
    with pytest.raises(fdu.InvalidArgumentError):
        prepared.write_graph(
            tmp_path / "bad_ignored.jsonl",
            filter=fdu.Filter(ignored=fdu.IgnoredEntries.ONLY),
        )

    # Explicit fdu.graph/1 on filtered capture -> InvalidArgumentError.
    with pytest.raises(fdu.InvalidArgumentError):
        prepared.write_graph(tmp_path / "bad_v1.jsonl", schema="fdu.graph/1")

    # include_metrics=True on capture prepared without analysis -> InvalidArgumentError.
    no_analysis = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)
    with pytest.raises(fdu.InvalidArgumentError):
        no_analysis.write_graph(tmp_path / "bad_metrics.jsonl", include_metrics=True)


def test_capabilities_matches_contract_and_schemas() -> None:
    caps = fdu.capabilities()
    assert caps["schema"] == "fdu.capabilities/1"
    assert caps["schemas"]["report"] == "fdu.report/15"
    assert caps["schemas"]["graph"] == ["fdu.graph/1", "fdu.graph/2"]
    assert caps["schemas"]["cache"] == "fdu.cache/4"
    assert caps["schemas"]["stream"] == "fdu.stream/3"
    assert caps["build_features"]["structure"] is True
    assert "lean" in caps["structure_dialects"]
    assert "graph-metrics" in caps["graph_projections"]
    contract = fdu._native.contract()
    for key, values in contract.items():
        assert caps[key] == values, f"capabilities[{key!r}] diverged from contract()"
