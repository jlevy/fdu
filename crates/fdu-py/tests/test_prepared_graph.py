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

    # Contradictory export filter widening ignored mode -> InvalidArgumentError (`B2`).
    with pytest.raises(fdu.InvalidArgumentError):
        prepared.write_graph(
            tmp_path / "bad_ignored_only.jsonl",
            filter=fdu.Filter(ignored=fdu.IgnoredEntries.ONLY),
        )
    with pytest.raises(fdu.InvalidArgumentError):
        prepared.write_graph(
            tmp_path / "bad_ignored_include.jsonl",
            filter=fdu.Filter(ignored=fdu.IgnoredEntries.INCLUDE),
        )

    # Regression for A3: `write_metadata` on a filtered capture honors the capture's filter
    # and negotiates `fdu.graph/2` instead of writing all-retained `fdu.graph/1`.
    meta_out = tmp_path / "filtered_meta.json"
    prepared.write_metadata(meta_out, format=fdu.Format.JSON)
    meta_doc = json.loads(meta_out.read_text(encoding="utf-8"))
    assert meta_doc["schema"] == "fdu.graph/2"
    assert meta_doc["inventory"]["scope"]["population"] == "exclude"
    meta_files = {n["portable_path"] for n in meta_doc["nodes"] if n["kind"] == "file"}
    assert "ignored_dir/gen.py" not in meta_files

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
    assert caps["graph_extract_modes"] == ["metadata-graph", "graph"]
    assert caps["graph_metrics"] is True
    assert "max_total_files" in caps["extraction_defaults"]
    # Shared CLI vocabularies stay in lockstep with `_native.contract()`.
    contract = fdu._native.contract()
    for key in ("cache_policies", "analysis", "views", "formats"):
        assert caps[key] == contract[key], f"capabilities[{key!r}] diverged from contract()"


def test_write_graph_to_and_write_metadata_to_binary_sinks(tmp_path: Path) -> None:
    import io
    import re
    from concurrent.futures import ThreadPoolExecutor

    def strip_generated_at(raw: bytes) -> bytes:
        return re.sub(rb'"generated_at": "[^"]+"', b'"generated_at": "<TS>"', raw)

    root = tmp_path / "repo"
    root.mkdir()
    for i in range(40):
        (root / f"mod_{i:02d}.py").write_text(
            f"def func_{i}(x):\n    return x + {i}\n" * 20,
            encoding="utf-8",
        )
    prepared = fdu.prepare_graph(
        root,
        analysis=fdu.AnalysisOptions(analyze="metrics"),
        cache=fdu.CachePolicy.OFF,
    )

    # 1. Byte-identical parity (modulo per-write generated_at timestamp) between
    # file-based write_graph/write_metadata and BytesIO sinks.
    file_graph = tmp_path / "graph.jsonl"
    file_rep = prepared.write_graph(file_graph, format="jsonl", include_metrics=True)
    stream_buf = io.BytesIO()
    stream_rep = prepared.write_graph_to(stream_buf, format="jsonl", include_metrics=True)
    assert stream_rep == file_rep
    assert strip_generated_at(stream_buf.getvalue()) == strip_generated_at(file_graph.read_bytes())
    assert not stream_buf.closed

    file_meta = tmp_path / "meta.json"
    prepared.write_metadata(file_meta, format="json")
    meta_buf = io.BytesIO()
    prepared.write_metadata_to(meta_buf, format="json")
    assert strip_generated_at(meta_buf.getvalue()) == strip_generated_at(file_meta.read_bytes())
    assert not meta_buf.closed

    # 2. Short-write retry, bounded <= 64 KiB chunks, flush called, never closed.
    class ShortWriteSink:
        def __init__(self) -> None:
            self.out = bytearray()
            self.max_chunk = 0
            self.flushed = 0
            self.closed = False

        def write(self, data: bytes) -> int:
            self.max_chunk = max(self.max_chunk, len(data))
            step = min(len(data), 113)
            self.out.extend(data[:step])
            return step

        def flush(self) -> None:
            self.flushed += 1

        def close(self) -> None:
            self.closed = True

    short_sink = ShortWriteSink()
    rep_short = prepared.write_graph_to(short_sink, format="jsonl", include_metrics=True)
    assert rep_short == file_rep
    assert strip_generated_at(bytes(short_sink.out)) == strip_generated_at(file_graph.read_bytes())
    assert short_sink.max_chunk <= 64 * 1024
    assert short_sink.flushed >= 1
    assert short_sink.closed is False

    # 3. Reject text streams and non-writable objects with TypeError.
    with pytest.raises(TypeError, match="text stream"):
        prepared.write_graph_to(io.StringIO(), format="jsonl")  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="text stream"):
        prepared.write_metadata_to(io.StringIO(), format="jsonl")  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="write"):
        prepared.write_graph_to(object(), format="jsonl")  # type: ignore[arg-type]

    # 4. Sink-setup property exceptions propagate unmodified past `_call()` (`#526 A4`, `B7`).
    class CustomSetupError(RuntimeError):
        pass

    class BadWritePropertySink:
        @property
        def write(self) -> object:
            raise CustomSetupError("write property boom")

    class BadFlushPropertySink:
        def write(self, data: bytes) -> int:
            return len(data)

        @property
        def flush(self) -> object:
            raise CustomSetupError("flush property boom")

    with pytest.raises(CustomSetupError, match="write property boom"):
        prepared.write_graph_to(BadWritePropertySink(), format="jsonl")  # type: ignore[arg-type]
    with pytest.raises(CustomSetupError, match="flush property boom"):
        prepared.write_metadata_to(BadFlushPropertySink(), format="jsonl")  # type: ignore[arg-type]

    # 5. Invalid write() return values: None, bool, str, negative, 0, over-length, and huge int (`A4`).
    small_root = tmp_path / "small"
    small_root.mkdir()
    (small_root / "a.py").write_text("x = 1\n", encoding="utf-8")
    small_prep = fdu.prepare_graph(small_root, cache=fdu.CachePolicy.OFF)

    class BadReturnSink:
        def __init__(self, value: object) -> None:
            self.value = value

        def write(self, data: bytes) -> int:
            return self.value  # type: ignore[return-value]

    with pytest.raises(BlockingIOError):
        small_prep.write_graph_to(BadReturnSink(None), format="jsonl")
    with pytest.raises(TypeError, match="bool"):
        small_prep.write_graph_to(BadReturnSink(True), format="jsonl")
    with pytest.raises(TypeError, match="integer"):
        small_prep.write_graph_to(BadReturnSink("7"), format="jsonl")
    with pytest.raises(ValueError, match="negative"):
        small_prep.write_graph_to(BadReturnSink(-1), format="jsonl")
    with pytest.raises(OSError, match="0 bytes"):
        small_prep.write_graph_to(BadReturnSink(0), format="jsonl")
    with pytest.raises(ValueError, match="chunk"):
        small_prep.write_graph_to(BadReturnSink(999_999), format="jsonl")
    with pytest.raises(ValueError, match="out-of-range"):
        small_prep.write_graph_to(BadReturnSink(1 << 100), format="jsonl")

    # 6. Mid-stream exception, flush exception, and BrokenPipeError propagate unmodified
    #    after joining parallel workers cleanly, while invalid graph options still raise
    #    fdu.InvalidArgumentError.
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

    recovery = io.BytesIO()
    rep_after = prepared.write_graph_to(recovery, format="jsonl")
    assert rep_after.complete is True
    assert rep_after.admitted_files == 40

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

    # 7. Concurrent multi-threaded streaming exports over one frozen PreparedGraph.
    def run_export() -> bytes:
        buf = io.BytesIO()
        rep = prepared.write_graph_to(buf, format="jsonl", include_metrics=True)
        assert rep.complete is True
        return buf.getvalue()

    with ThreadPoolExecutor(max_workers=4) as pool:
        outputs = list(pool.map(lambda _: run_export(), range(4)))
    expected = strip_generated_at(file_graph.read_bytes())
    for data in outputs:
        assert strip_generated_at(data) == expected
