# Graph Extraction in the Scanner Draft

A filesystem report answers how much is under a directory.
Graph extraction gives a batch consumer the file identities, containment, and available
source facts behind that inventory.
The two answers can share a capture, so a consumer can attach declarations to file rows
without reconstructing paths or joining data from different filesystem states.

FDU v0.7.0 exposes inventory and content reports.
The scanner draft adds a separate batch command and matching Rust and Python APIs for
metadata and explicit Python declaration exports.
The draft also accepts `--analyze=metrics` as an alias for the v0.7.0 `--analyze=all`
preset for lines, code, and words.
The proposed `--analyze=graph` report would use graph facts for bounded views and
rollups.
[Scanner plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#reports-and-extraction)

## From Filesystem to Stream

1. **Prepare one inventory.** Rust `prepare_capture` and Python `fdu.prepare_graph`
   retain the scanned roots and their admitted metadata.
   Repeated reads of that capture share an opaque `snapshot` token.
   A file key preserves root and native path bytes, including paths that look identical
   when displayed. Use the token and key together for an exact join.
   In Python, save `PreparedGraph.snapshot` alongside the ordinary `report()` output.
   The token appears in the graph inventory.
   Comparing totals also requires equal scope and population.
   Independent preparations, such as two CLI invocations, allocate different tokens.
   [Shared identity contract](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#shared-capture-and-file-identity)
2. **Select the facts to export.** A metadata export visits the retained directories and
   regular files. Python declarations add a verified source read for each eligible file
   and pass the original bytes to an explicitly selected, trusted Ruff worker
   (optionally paired with an explicit `--graph-python-compiler` / `compiler=` CPython
   admission executable).
   The engine owns file eligibility, source verification, record validation, and
   admission limits. This keeps discovery and accounting shared across surfaces.
   Traversal uses one child iterator per directory level and one mutable path.
   The capture still holds the full retained index, and the declaration writer holds a
   single file’s payload at a time.
   End-to-end peak memory on large production exports still needs measurement.
   [Prepared writer QA](scanner-qa-runbook.md#prepared-python-graph-export)
3. **Stream the records.** The draft `fdu.graph/1` format has a JSON document and a JSON
   Lines form with a header, node and edge records, and a terminal summary.
   Parent keys express containment.
   The Python writer emits authored classes, functions, direct methods, and `__init__`
   constructors with an async flag, original byte ranges for the declaration and its
   name, and a byte offset for the end of the header.
   The draft schema also describes relationship records for producers as those are
   qualified.
   [Wire format](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#bulk-graph-format)

Capture identity says which inventory supplied a record.
Coverage says what was learned within that inventory.
A file classified as plain text, such as `notes.txt`, is `inapplicable` to Python
declaration extraction.
A Python file the reader identifies as UTF-16 is `unsupported` by this projection.
An admitted file with no declarations is a complete result for that file.
Limits and operational failures have their own outcomes, and file nodes remain available
to join even when declaration extraction is partial.
A valid terminal summary followed by EOF confirms complete framing.
Extra records invalidate the stream.
The writer can still fail during its final flush after the summary bytes arrive.
A consumer checks the writer’s status for successful delivery and the summary’s coverage
for an exact account of what was delivered.
[Coverage and freshness](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#export-coverage-and-freshness)

## Run a Metadata Export

Use a build from the scanner draft.
The following commands create a one-file fixture in an empty directory and inspect its
graph. Put the output beside the scanned root, so redirecting stdout does not add a file
to the inventory. JSON Lines is the default.
Pass `--format=json` for the standalone document.

```shell
mkdir example
printf 'hello\n' > example/notes.txt
fdu --cache=off --extract=graph ./example > graph.jsonl
jq -c 'select(.record == "node") | .node | {kind, path, key, parent}' graph.jsonl
```

```jsonl
{"kind":"dir","path":"","key":"d:r0:u:","parent":null}
{"kind":"file","path":"notes.txt","key":"f:r0:u:6e6f7465732e747874","parent":"d:r0:u:"}
```

These are projected fields from the node records.
The full stream carries the inventory and coverage summary.
To add Python declarations, pass `--graph-unit=python-declarations` with the absolute
worker path and all five admission limits; add `--graph-python-compiler=<PATH>` (or
`compiler=` in `PreparedGraph.write_python`) to require CPython compile-only admission
before declaration extraction.
[CLI commands](scanner-qa-runbook.md#command-line-graph-export)

## Evidence and Remaining Work

The installed Python API, native CLI, and installed console replay agree on 9,646 Python
declarations in 450 pinned FDU and Metabrowser originals against the CPython AST and
tokenizer. The private Rust CPython supervisor separately matches compilation decisions
and byte receipts on 2,257 original Python sources.
Structural validation checks wire shape.
Stateful graph validation checks keys, references, and terminal counts.
Independent replay checks whether the source facts are correct.
[Installed export QA](scanner-qa-runbook.md#installed-wheel-graph-export) ·
[Acceptance evidence](../reports/report-2026-12-05-scanner-acceptance.md)

The production relationship producers, graph-derived row metrics, and bounded graph
report remain design and qualification work.
Backend selection needs exact evidence per language and dialect, including applicable
refusals. Release performance needs controlled comparisons of equivalent parser work,
full graph export, and ordinary requests.
The ordinary metadata, code, and word requests have a `+3%` noninferiority guard.
Metabrowser’s live opened-root path separately needs content retention, refresh, and
bounded reads. Batch export uses a prepared capture and serves offline consumers.
[Open decisions](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#open-decisions)
· [Performance checks](scanner-performance-benchmarks.md) ·
[Guided stack review](https://github.com/jlevy/fdu/pull/365) ·
[Continuation through the Python supervisor](https://github.com/jlevy/fdu/pull/463)

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
