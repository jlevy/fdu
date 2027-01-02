# Code-Structure Graph Extraction

A filesystem report answers how much is under a directory.
Graph extraction gives a batch consumer the file identities, containment, declarations,
and source-declared relationships behind that inventory.
Both views share one prepared capture and `snapshot` token, so a consumer can join
declarations and edges to report rows without reconstructing paths or reading different
filesystem states.

fdu ships language-extensible, in-process batch graph extraction across all three
surfaces (`fdu --extract=graph`, Python `fdu.prepare_graph()`, and Rust
`prepare_capture` and `PreparedCapture::write_graph`) in `fdu.graph/1` (unfiltered
all-retained) and negotiated `fdu.graph/2` (filtered or single-pass metric-enriched)
JSON and JSON Lines formats.

## Supported Languages and Architecture

Every language implements one shared `fdu_core::structure::StructureExtractor` trait and
registers in `StructureRegistry`, emitting one uniform entity vocabulary (`namespace`,
`class`, `interface`, `trait`, `struct`, `enum`, `union`, `type_alias`, `impl`,
`function`, `method`, `constructor`, `field`, `constant`) and relationship vocabulary
(`imports`, `inherits`, `implements`, plus `type_ref` reserved for future or custom
extractors) with exact original byte spans, 1-based inclusive line spans, lexical parent
keys, and modifiers.

| Language / Dialects | Built-in Backend | Producer ID |
| --- | --- | --- |
| Python (`.py`, `.pyi`) | Pure-Rust `ruff_python_parser` | `ruff-python` |
| JavaScript / JSX / TypeScript / TSX (`.js`, `.mjs`, `.cjs`, `.jsx`, `.ts`, `.mts`, `.cts`, `.tsx`) | Pure-Rust `oxc_parser` | `oxc-js-ts` |
| Rust (`.rs`) | Pure-Rust `syn` | `syn-rust` |
| Lean 4 (`.lean`, `.hlean`) | In-tree pure-Rust Lean 4 scanner | `fdu-lean` |

Built-in parsers are gated behind the `structure` Cargo build feature in `fdu-core`
(enabled by default in the `fdu` CLI and `fdu-py` wheels, off in minimal
`fdu-core --no-default-features` builds).
No external worker binaries or C toolchains are required.

## Usage

### Command Line

```shell
# Extract directory/file metadata plus code structure for all supported languages (JSONL)
fdu --extract=graph ./src > graph.jsonl

# Emit a standalone JSON document for specific dialects only (`jsx`/`tsx` are separate from `javascript`/`typescript`)
fdu --extract=graph --graph-lang=python,typescript,tsx,rust --format=json ./src > graph.json

# Single-pass filtered fdu.graph/2 with per-file metrics and cumulative file limit
fdu --extract=graph --graph-metrics --ignored=exclude --subtree=src --graph-max-files=5000 ./repo > graph-v2.jsonl

# Discover schemas, build features, dialects, and default extraction limits without scanning
fdu --capabilities --format=json

# Export directory and regular-file metadata only (reads no file contents)
fdu --extract=metadata-graph ./src > inventory.jsonl
```

Accepted `--graph-lang` dialects are `python` (`py`), `javascript` (`js`), `jsx`,
`typescript` (`ts`), `tsx`, `rust` (`rs`), and `lean` (`lean4`). Because `jsx` and `tsx`
are distinct dialects, filtering to `--graph-lang=typescript` leaves `.tsx` files
inapplicable unless `tsx` is also named.

Optional protective bounds use engine-owned defaults (`--graph-max-file-bytes`, default
4 MiB per file; `--graph-max-files`, default 100,000 files; full per-file and cumulative
`ExtractionLimits` are also configurable from Rust and Python).
Every stream ends with a terminal `summary` record reporting exact `nodes`, `edges`, and
per-file `coverage` (`admitted_files`, `inapplicable_files`, `unsupported_files`,
`capped_files`, `unreliable_files`, `unread_files`, `truncated_files`,
`inventory_complete`, `controls_complete`, `unseen_files`, `units`, and `links`; plus
`selected_dirs`, `structural_context_dirs`, and `selected_files` on `fdu.graph/2`). Wire
`unreliable_files` and `unread_files` correspond to `parse_error_files` and
`io_error_files` on Rust `StructureCoverage` and Python `GraphExportReport`.

### Python

```python
import io
import fdu

prepared = fdu.prepare_graph(
    "./repo",
    ignored=fdu.IgnoredEntries.EXCLUDE,
    analysis=fdu.AnalysisOptions(analyze="metrics"),
)
report = prepared.report()  # ordinary report sharing prepared.snapshot
summary = prepared.write_graph("graph.jsonl", include_metrics=True)  # negotiated fdu.graph/2
filtered = prepared.write_graph(
    "rust-lean.json",
    format=fdu.Format.JSON,
    languages=("rust", "lean"),
    filter=fdu.Filter(include=("*.rs", "*.lean")),
)

# Stream directly to any BinaryWritable sink (BytesIO, pipe, socket) without a staging file
buf = io.BytesIO()
stream_summary = prepared.write_graph_to(buf, format=fdu.Format.JSONL, include_metrics=True)
```

### Rust

```rust
use fdu_core::graph::{GraphEncoding, GraphExportOptions};

// Enable `fdu-core`'s optional `structure` build feature for `StructureRegistry::builtin()`
// (or pass a custom `StructureRegistry` with `write_graph_with_registry`).
let report = capture.write_graph(
    &GraphExportOptions::structure().with_metrics(true),
    GraphEncoding::JsonLines,
    &mut out,
)?;
```

## Remaining Roadmap

Opt-in `ContentUnit::Structure` sidecar caching (deferred to `0.9.x` pending measured
warm-parse vs decode/RSS benchmarks), `--analyze=graph` and
`--view=graph,symbols,imports`, cross-file import resolution, and compact columnar or
adapter exports build additively on this same `StructureRegistry` in subsequent
releases; see the
[code structure plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
