"""Tests for language-extensible PreparedGraph exports in Python."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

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


def test_write_graph_to_and_write_metadata_to_match_file_output_and_handle_sinks(
    tmp_path: Path,
) -> None:
    import io

    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    # Create enough files to exceed the 64 KiB sink buffer when formatted so chunking is exercised.
    for i in range(40):
        body = "\n".join(f"def fn_{i}_{j}(x):\n    return x + {j}" for j in range(15)) + "\n"
        (root / "src" / f"mod_{i:02d}.py").write_text(body, encoding="utf-8")

    prepared = fdu.prepare_graph(
        root,
        cache=fdu.CachePolicy.OFF,
        analysis=fdu.AnalysisOptions(analyze=fdu.Analysis.METRICS),
    )

    # 1. Exact byte-for-byte parity (after normalizing generated_at) for JSONL & JSON
    #    on both write_metadata_to and write_graph_to (fdu.graph/1 and fdu.graph/2).
    def normalize_inventory(inv: dict[str, Any]) -> None:
        inv.pop("generated_at", None)
        for inv_root in inv.get("roots", []):
            inv_root["provenance"]["generated_at"] = ""

    def strip_generated_at_jsonl(raw: bytes) -> list[dict[str, Any]]:
        records = [json.loads(line) for line in raw.decode("utf-8").splitlines() if line]
        normalize_inventory(records[0]["inventory"])
        return records

    meta_file = tmp_path / "meta.jsonl"
    prepared.write_metadata(meta_file, format="jsonl")
    meta_buf = io.BytesIO()
    prepared.write_metadata_to(meta_buf, format="jsonl")
    assert not meta_buf.closed, "fdu must borrow destination without closing it"
    assert strip_generated_at_jsonl(meta_buf.getvalue()) == strip_generated_at_jsonl(
        meta_file.read_bytes()
    )

    for fmt in ("jsonl", "json"):
        file_out = tmp_path / f"graph.{fmt}"
        rep_file = prepared.write_graph(
            file_out,
            format=fmt,  # type: ignore[arg-type]
            include_structure=True,
            include_metrics=True,
        )
        sink_buf = io.BytesIO()
        rep_sink = prepared.write_graph_to(
            sink_buf,
            format=fmt,  # type: ignore[arg-type]
            include_structure=True,
            include_metrics=True,
        )
        assert not sink_buf.closed
        assert rep_sink == rep_file
        assert rep_sink.schema == "fdu.graph/2"
        assert rep_sink.admitted_files == 40
        if fmt == "jsonl":
            assert strip_generated_at_jsonl(sink_buf.getvalue()) == strip_generated_at_jsonl(
                file_out.read_bytes()
            )
        else:
            d_file = json.loads(file_out.read_text(encoding="utf-8"))
            d_sink = json.loads(sink_buf.getvalue().decode("utf-8"))
            normalize_inventory(d_file["inventory"])
            normalize_inventory(d_sink["inventory"])
            assert d_sink == d_file

    # 2. Bounded chunk size (<= 64 KiB per write call) and flush invocation.
    max_chunk = 0
    flushed = 0
    collected = bytearray()

    class RecordingSink:
        def write(self, data: bytes) -> int:
            nonlocal max_chunk
            assert isinstance(data, bytes)
            max_chunk = max(max_chunk, len(data))
            collected.extend(data)
            return len(data)

        def flush(self) -> None:
            nonlocal flushed
            flushed += 1

    rep_rec = prepared.write_graph_to(RecordingSink(), format="jsonl")
    assert len(collected) > 64 * 1024, "fixture must span multiple 64 KiB chunks"
    assert max_chunk <= 64 * 1024, f"chunk exceeded 64 KiB bound: {max_chunk}"
    assert flushed == 1
    assert rep_rec.complete is True

    # 3. 1-byte short writer completes identically without data loss or duplication.
    small_root = tmp_path / "small"
    small_root.mkdir()
    (small_root / "a.py").write_text("def hello():\n    return 1\n", encoding="utf-8")
    small_prep = fdu.prepare_graph(small_root, cache=fdu.CachePolicy.OFF)
    ref_buf = io.BytesIO()
    ref_rep = small_prep.write_graph_to(ref_buf, format="jsonl")

    short_bytes = bytearray()

    class OneByteSink:
        def write(self, data: bytes) -> int:
            short_bytes.extend(data[:1])
            return 1

    short_rep = small_prep.write_graph_to(OneByteSink(), format="jsonl")
    assert short_rep == ref_rep
    assert strip_generated_at_jsonl(bytes(short_bytes)) == strip_generated_at_jsonl(
        ref_buf.getvalue()
    )

    # 4. Zero-byte write, None return, bool/negative/overlong counts all fail cleanly.
    class ZeroSink:
        def write(self, data: bytes) -> int:
            return 0

    with pytest.raises(OSError):
        small_prep.write_graph_to(ZeroSink(), format="jsonl")

    class NoneSink:
        def write(self, data: bytes) -> None:
            return None

    with pytest.raises(BlockingIOError):
        small_prep.write_graph_to(NoneSink(), format="jsonl")

    class BoolSink:
        def write(self, data: bytes) -> bool:
            return True

    with pytest.raises(TypeError):
        small_prep.write_graph_to(BoolSink(), format="jsonl")

    class OverCountSink:
        def write(self, data: bytes) -> int:
            return len(data) + 1

    with pytest.raises(ValueError):
        small_prep.write_graph_to(OverCountSink(), format="jsonl")

    class NegativeCountSink:
        def write(self, data: bytes) -> int:
            return -1

    with pytest.raises(ValueError):
        small_prep.write_graph_to(NegativeCountSink(), format="jsonl")

    # 5. Text streams and non-writable objects are rejected upfront with TypeError.
    with pytest.raises(TypeError):
        small_prep.write_graph_to(io.StringIO(), format="jsonl")
    with pytest.raises(TypeError):
        small_prep.write_metadata_to(io.StringIO(), format="jsonl")
    with pytest.raises(TypeError):
        small_prep.write_graph_to(object(), format="jsonl")

    # 6. Mid-stream sink exception propagates exact exception type and joins workers cleanly.
    class CustomSinkError(RuntimeError):
        pass

    class FailingMidStreamSink:
        def __init__(self) -> None:
            self.calls = 0

        def write(self, data: bytes) -> int:
            self.calls += 1
            if self.calls >= 2:
                raise CustomSinkError("sink boom mid-stream")
            return len(data)

    with pytest.raises(CustomSinkError, match="sink boom mid-stream"):
        prepared.write_graph_to(FailingMidStreamSink(), format="jsonl")

    # Verify capture remains usable and all workers joined cleanly after early failure.
    recovery = io.BytesIO()
    rep_after = prepared.write_graph_to(recovery, format="jsonl")
    assert rep_after.complete is True
    assert rep_after.admitted_files == 40

    # 7. Flush exception and sink-raised BrokenPipeError/ValueError propagate unmodified,
    #    while invalid graph options still raise fdu.InvalidArgumentError.
    class FailingFlushSink:
        def write(self, data: bytes) -> int:
            return len(data)

        def flush(self) -> None:
            raise CustomSinkError("flush boom")

    with pytest.raises(CustomSinkError, match="flush boom"):
        small_prep.write_graph_to(FailingFlushSink(), format="jsonl")

    class BrokenPipeSink:
        def write(self, data: bytes) -> int:
            raise BrokenPipeError("reader closed pipe")

    with pytest.raises(BrokenPipeError, match="reader closed pipe"):
        small_prep.write_graph_to(BrokenPipeSink(), format="jsonl")

    with pytest.raises(fdu.InvalidArgumentError):
        small_prep.write_graph_to(io.BytesIO(), format="jsonl", include_metrics=True)


def test_python_structure_cache_status_and_clearing(tmp_path: Path) -> None:
    import io

    root = tmp_path / "cached_repo"
    root.mkdir()
    (root / "app.py").write_text("def cached_symbol():\n    return 42\n", encoding="utf-8")
    cache_dir = tmp_path / "cache"

    # Cold run writes `<key>.structure.analysis.bin` when opted in.
    prep1 = fdu.prepare_graph(root, cache=fdu.CachePolicy.ON, cache_dir=cache_dir)
    out1 = io.BytesIO()
    rep1 = prep1.write_graph_to(out1, format="jsonl", use_structure_cache=True)
    assert rep1.complete is True
    assert rep1.admitted_files == 1

    # fdu.cache_status reports ContentUnit.STRUCTURE as CURRENT!
    status = fdu.cache_status(root, cache_dir=cache_dir)
    assert status.state is fdu.CacheState.CURRENT
    units = {c.unit: c for c in status.content}
    assert fdu.ContentUnit.STRUCTURE in units
    struct_status = units[fdu.ContentUnit.STRUCTURE]
    assert struct_status.state is fdu.ContentState.CURRENT
    assert struct_status.records == 1

    # Warm run serves identical graph and clear_cache removes the structure sidecar!
    prep2 = fdu.prepare_graph(root, cache=fdu.CachePolicy.AUTO, cache_dir=cache_dir)
    out2 = io.BytesIO()
    rep2 = prep2.write_graph_to(out2, format="jsonl", use_structure_cache=True)
    assert rep2.admitted_files == 1
    assert rep2.entities == rep1.entities

    assert fdu.clear_cache(root, cache_dir=cache_dir) is True
    status_after = fdu.cache_status(root, cache_dir=cache_dir)
    assert status_after.state is fdu.CacheState.ABSENT
    assert status_after.content == ()
