# Code Structure Benchmark Pilots

These pilots establish initial timings for the existing parser and validation adapters
on an arm64 Mac. They used pinned original sources or retained exports.
Use the [language benchmark matrix](../../guides/scanner-performance-benchmarks.md) for
commands and scope. The host was uncontrolled for these runs.
A release performance decision requires the exact candidate, a registered host regime
and the paired decision rule.

| Language or workload | Input | Observed time |
| --- | --- | --- |
| Python declarations | 273 original FDU and Metabrowser files, 5,391,350 bytes, 6,102 identical declarations | Ruff parser 0.0.23 and CPython 3.12.13 respectively took 35.5 ms and 494.1 ms for parsing, 37.2 ms and 2,180.3 ms for parsing and projection, and 94.9 ms and 2,142.8 ms through the framed worker. Eight paired medians. |
| JavaScript named entities | 538 Metabrowser files, 15,260,935 bytes, 14,916 exact named entities | Native Oxc probe took 99.1 ms to parse and 111.9 ms to parse and project. Five paired medians. |
| TypeScript named entities | 391 tbd files, 4,755,522 bytes, 2,260 exact named entities | The same native Oxc probe took 19.2 ms to parse and 22.8 ms to parse and project. Five paired medians. |
| Rust function-record adapters | 149 FDU and eza files, 6,199,727 bytes, 5,195 exact records | Syn took 4.55 s and the rust-analyzer reference adapter took 27.75 s. One adjacent pair after warmup. |
| Lean import headers | 508 original Init/Data files and 2,782 exact header records in the qualification | The FDU observing classifier took 116.3 ms and the Lean 4.36.0 header command took 920.4 ms. Two paired medians on a hosted Linux runner. |
| Graph export validation | 9,794,368 bytes, 16,766 records in the retained JavaScript JSON Lines export | JSON Schema structural validation took 2,367 ms and the graph integrity checker took 87.7 ms. Four paired medians. |

The smaller Python pilot uses all four `crates/fdu-py/python` sources at
`f400fc843e329301ba5c3e252a4afa2762ec5427` and the 269 Metabrowser Python sources under
`src` at `0047ed0abd7037421d2295b3165a7b24de5b912f`. The inventory qualifier identifies
both original sets. The FDU block precedes the Metabrowser block, with paths sorted
within each block. The full declaration benchmark uses the broader FDU inventory in the
matrix.

The Python worker used preloaded source and timed startup, framing, projection and
shutdown.
Its CPython reference includes the AST and tokenizer work needed to recover the
same ranges. The Ruff in-process timer stops before AST destruction.
The JavaScript and TypeScript timers use the earlier qualified named-entity probe and
exclude source reads and serialization.
The JavaScript parse-only arm retained a 232.6 ms sample.
The new class-expression and enum projections need their own native timing receipts.

Separate warm adapter trials read and serialized the same complete JavaScript and
TypeScript named entity outputs.
The native worker and TypeScript Compiler API took 0.586 s and 5.039 s respectively on
the JavaScript originals, and 0.173 s and 0.903 s on the TypeScript originals.
Each is the median of two alternating pairs.
The native arm includes worker transport, and the TypeScript arm includes compiler
syntactic diagnostics.
Both serialize identical normalized JSON Lines in memory.

The Rust reference elapsed time includes 5.30 s for the rustfmt syntax guard and 20.12 s
for rust-analyzer syntax tree output and Python validation and projection.
Both arms include Git blob reads.
This is an adapter workload.
A comparison of parser cores needs an in-process rust-analyzer adapter.

The Lean smoke checked all 2,782 header records in 7,043,301 source bytes.
The FDU classifier consumes each full file and writes TSV. The official Lean adapter
loads its runtime, parses each header prefix, and writes header JSON. Each pair measures
these complete adapters with different work and output formats.
The shared runner timings are exploratory.
[Hosted Lean smoke](https://github.com/jlevy/fdu/actions/runs/47428556161)

The graph checks cover different properties of the same complete export.
Structural validation uses jsonschema 4.26.0 and the record schema.
The integrity checker verifies graph keys, parent links, edges, and the terminal summary
through EOF.

## Raw Trials

- [Python declaration trials](code-structure-benchmark-pilots-2026-12-04/python-declaration-pilot.json)
- [JavaScript and TypeScript entity trials](code-structure-benchmark-pilots-2026-12-04/javascript-typescript-entity-pilots.json)
- [Rust function adapter trial](code-structure-benchmark-pilots-2026-12-04/rust-function-adapter-pilot.json)
- [Lean header adapter trials](code-structure-benchmark-pilots-2026-12-04/lean-header-benchmark-smoke.json)
- [Graph validation trials](code-structure-benchmark-pilots-2026-12-04/graph-validation-javascript-pilot.json)
- [Installed FDU command trials](code-structure-benchmark-pilots-2026-12-04/fdu-0.7.0-ordinary-cli-pilot.json)

## Paired Adapter Replays

The checked-in drivers reran two alternating pairs on the same pinned file bytes after
qualifying the preserved release-mode native probes from
`186e846b4646e8840eeb4ae2503d3ce25e37bec9`. The holdout tests and every timed pass
checked the complete ordered declaration or entity records.
The arm64 Mac was uncontrolled.
These samples exercise the repeatable adapters, with their stated timing boundaries.

| Workload | Exact originals and records | Candidate median | Reference median |
| --- | ---: | ---: | ---: |
| [Python on FDU](code-structure-benchmark-pilots-2026-12-04/python-fdu-paired-preserved-328.json) | 181 files, 3,901 declarations | Ruff 82.5 ms | CPython 1,778.2 ms |
| [Python on Metabrowser](code-structure-benchmark-pilots-2026-12-04/python-metabrowser-paired-preserved-328.json) | 269 files, 5,745 declarations | Ruff 111.3 ms | CPython 2,135.0 ms |
| [JavaScript on Metabrowser](code-structure-benchmark-pilots-2026-12-04/preserved-328-javascript-entity-adapters.json) | 538 files, 14,916 entities | Oxc 274.7 ms | TypeScript 1,907.9 ms |
| [TypeScript on tbd](code-structure-benchmark-pilots-2026-12-04/preserved-328-typescript-entity-adapters.json) | 391 files, 2,260 entities | Oxc 101.6 ms | TypeScript 388.1 ms |

The Python pair includes worker startup and shutdown.
The JavaScript and TypeScript pairs start with both adapters warm.
Throughput comparisons across languages require matching those boundaries first.

The exact hosted rerun of the Lean smoke after the manifest-write repair qualified all
508 originals and 2,782 imports again.
The two adapter medians were 96.0 ms and 758.6 ms for FDU and Lean.
[Hosted Lean rerun](https://github.com/jlevy/fdu/actions/runs/47434138877)

## Installed FDU Command Baseline

The installed FDU 0.7.0 command ran seven alternating pairs with the FDU cache off and
the filesystem warm.
Each pair used the summary and code views on the same frozen input.
The reported content and diagnostics matched each view’s warmup after removing only
wall-clock provenance timestamps.

| Source | Summary median | Code median |
| --- | ---: | ---: |
| Metabrowser JavaScript, 538 files | 29.5 ms | 93.4 ms |
| tbd TypeScript, 391 files | 28.7 ms | 43.4 ms |
| Metabrowser Python, 269 files | 27.7 ms | 42.8 ms |

These workloads leave the public graph request, ordinary-request non-regression, warm
reuse, edit latency, and linked graph export as separate performance work.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
