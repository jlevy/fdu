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

    assert set(graph_doc["inventory"]["scope"]["languages"]) == {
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

    def extract_tuples(
        nodes: list[dict[str, object]],
        edges: list[dict[str, object]],
    ) -> tuple[list[tuple[str, str, str, str, bool]], list[tuple[str, str, str, str]]]:
        file_by_key = {str(n["key"]): str(n["path"]) for n in nodes if n["kind"] == "file"}
        path_by_source = dict(file_by_key)
        for n in nodes:
            if n["kind"] not in ("dir", "file"):
                fk = str(n["file"])
                if fk in file_by_key:
                    path_by_source[str(n["key"])] = file_by_key[fk]
        ent = sorted(
            (
                file_by_key.get(str(n["file"]), ""),
                str(n["kind"]),
                str(n["name"]),
                str(n["language"]),
                str(n["parent"]) != str(n["file"]),
            )
            for n in nodes
            if n["kind"] not in ("dir", "file")
        )
        ed = sorted(
            (
                path_by_source.get(str(e["source"]), ""),
                str(e["kind"]),
                str(e["target"]),
                str(e["language"]),
            )
            for e in edges
        )
        return ent, ed

    def load_jsonl_tuples(
        path: Path,
    ) -> tuple[list[tuple[str, str, str, str, bool]], list[tuple[str, str, str, str]]]:
        records = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
        nodes = [r["node"] for r in records if r["record"] == "node"]
        edges = [r["edge"] for r in records if r["record"] == "edge"]
        return extract_tuples(nodes, edges)

    # Language filter narrows extraction cleanly, including .h C-vs-C++ disambiguation,
    # verified by exact file/entity/parent/language/edge tuples in both JSON and JSONL.
    rust_lean_out = tmp_path / "rust-lean.jsonl"
    filtered = prepared.write_graph(rust_lean_out, languages=("rust", "lean"))
    assert filtered.admitted_files == 2
    assert filtered.inapplicable_files == 10
    lines = [json.loads(line) for line in rust_lean_out.read_text(encoding="utf-8").splitlines()]
    assert lines[0]["record"] == "header"
    assert lines[-1]["record"] == "summary"
    assert lines[-1]["summary"]["complete"] is True

    c_only_jsonl = tmp_path / "c-only.jsonl"
    c_only = prepared.write_graph(c_only_jsonl, languages=("c",))
    assert c_only.admitted_files == 2
    assert c_only.inapplicable_files == 10
    c_only_json = tmp_path / "c-only.json"
    prepared.write_graph(c_only_json, format=fdu.Format.JSON, languages=("c",))
    c_doc = json.loads(c_only_json.read_text(encoding="utf-8"))
    expected_c_ents = [
        ("c_api.h", "function", "c_init", "c", False),
        ("core.c", "field", "x", "c", True),
        ("core.c", "function", "sum", "c", False),
        ("core.c", "struct", "Point", "c", False),
    ]
    expected_c_edges = [("core.c", "imports", "<stdint.h>", "c")]
    assert extract_tuples(c_doc["nodes"], c_doc["edges"]) == (expected_c_ents, expected_c_edges)
    assert load_jsonl_tuples(c_only_jsonl) == (expected_c_ents, expected_c_edges)

    cpp_only_jsonl = tmp_path / "cpp-only.jsonl"
    cpp_only = prepared.write_graph(cpp_only_jsonl, languages=("c++",))
    assert cpp_only.admitted_files == 2
    assert cpp_only.inapplicable_files == 10
    cpp_only_json = tmp_path / "cpp-only.json"
    prepared.write_graph(cpp_only_json, format=fdu.Format.JSON, languages=("c++",))
    cpp_doc = json.loads(cpp_only_json.read_text(encoding="utf-8"))
    expected_cpp_ents = [
        ("cpp_api.h", "class", "Runner", "cpp", True),
        ("cpp_api.h", "method", "start", "cpp", True),
        ("cpp_api.h", "namespace", "svc", "cpp", False),
        ("runner.cpp", "method", "Runner::start", "cpp", True),
        ("runner.cpp", "namespace", "svc", "cpp", False),
    ]
    expected_cpp_edges = [
        ("cpp_api.h", "imports", "<string>", "cpp"),
        ("cpp_api.h", "inherits", "Base", "cpp"),
        ("runner.cpp", "imports", "cpp_api.h", "cpp"),
    ]
    assert extract_tuples(cpp_doc["nodes"], cpp_doc["edges"]) == (
        expected_cpp_ents,
        expected_cpp_edges,
    )
    assert load_jsonl_tuples(cpp_only_jsonl) == (expected_cpp_ents, expected_cpp_edges)


def test_prepare_graph_fails_closed_on_malformed_c_and_cpp_eof(tmp_path: Path) -> None:
    root = tmp_path / "malformed"
    root.mkdir()
    (root / "truncated.h").write_text("typedef struct { int x;", encoding="utf-8")
    (root / "open_fn.c").write_text("int f(void) {", encoding="utf-8")
    (root / "ok.cpp").write_text("namespace ok { int live() { return 1; } }\n", encoding="utf-8")

    prepared = fdu.prepare_graph(root, cache=fdu.CachePolicy.OFF)
    out_json = tmp_path / "malformed.json"
    rep = prepared.write_graph(out_json, format=fdu.Format.JSON)
    assert rep.complete is False
    assert rep.admitted_files == 1
    assert rep.parse_error_files == 2
    doc = json.loads(out_json.read_text(encoding="utf-8"))
    assert doc["summary"]["complete"] is False
    assert doc["summary"]["coverage"]["unreliable_files"] == 2
    entity_names = sorted(n["name"] for n in doc["nodes"] if n["kind"] not in ("dir", "file"))
    assert entity_names == ["live", "ok"]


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
