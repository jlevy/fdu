"""Tests for language-extensible PreparedGraph exports in Python."""

from __future__ import annotations

import json
from pathlib import Path

import fdu
import pytest


def test_prepare_graph_polyglot_writes_metadata_and_all_supported_languages(
    tmp_path: Path,
) -> None:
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
    (root / "core.c").write_text(
        "#include <stdint.h>\ntypedef struct { int x; } Point;\nint sum(Point p) { return p.x; }\n",
        encoding="utf-8",
    )
    (root / "c_api.h").write_text(
        '#ifdef __cplusplus\nextern "C" {\n#endif\nint c_init(void);\n#ifdef __cplusplus\n}\n#endif\n',
        encoding="utf-8",
    )
    (root / "cpp_api.h").write_text(
        "#include <string>\nnamespace svc {\nclass Runner : public Base {\n"
        "public:\n  void start() override;\n};\n}\n",
        encoding="utf-8",
    )
    (root / "runner.cpp").write_text(
        '#include "cpp_api.h"\nnamespace svc {\nvoid Runner::start() {}\n}\n',
        encoding="utf-8",
    )
    (root / "notes.txt").write_text("hello\n", encoding="utf-8")

    prepared = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)
    assert prepared.snapshot
    report = prepared.report()
    assert report.scanned.files == 12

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
    assert summary.admitted_files == 11
    assert summary.inapplicable_files == 1
    assert summary.entities > 18
    assert summary.relations >= 8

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
        "c",
        "cpp",
    }

    # Language filter narrows extraction cleanly, including .h C-vs-C++ disambiguation.
    rust_lean_out = tmp_path / "rust-lean.jsonl"
    filtered = prepared.write_graph(rust_lean_out, languages=("rust", "lean"))
    assert filtered.admitted_files == 2
    assert filtered.inapplicable_files == 10
    lines = [json.loads(line) for line in rust_lean_out.read_text(encoding="utf-8").splitlines()]
    assert lines[0]["record"] == "header"
    assert lines[-1]["record"] == "summary"
    assert lines[-1]["summary"]["complete"] is True

    c_only_out = tmp_path / "c-only.jsonl"
    c_only = prepared.write_graph(c_only_out, languages=("c",))
    assert c_only.admitted_files == 2
    assert c_only.inapplicable_files == 10

    cpp_only_out = tmp_path / "cpp-only.jsonl"
    cpp_only = prepared.write_graph(cpp_only_out, languages=("c++",))
    assert cpp_only.admitted_files == 2
    assert cpp_only.inapplicable_files == 10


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
