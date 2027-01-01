# fdu Documentation

Start with the [usage guide](usage.md) when you want to run fdu.
It covers the default report, every view and analyzer, `.gitignore` selection, cache
behavior, watch, and stable machine-output contracts.
The repository [README](../README.md) is the landing page: install, the command, the
live change feed, the Rust and Python libraries, speed, and comparison with other tools.
`fdu --docs` is the offline guide and `fdu --help` is the complete flag reference.

## Use fdu

- [Command-line usage](usage.md)
- [Machine output and schemas](machine-output.md): `fdu.report/14`, `fdu.stream/3`,
  `fdu.cache/4`, and `fdu.graph/1`
- [Code-structure graph extraction](project/guides/graph-extraction.md): Python,
  JavaScript/JSX, TypeScript/TSX, Rust, Lean 4, and C/C++ across CLI, Python, and Rust
- [Find what was written recently](usage.md#find-what-was-written-recently): where disk
  space went over a window, from one scan with no saved state
- [Performance measurements](performance-measurements.md): run times and throughput
  against pdu, diskus, dust, du, scc, and others on Linux and macOS
- [Comparison to alternatives](../README.md#comparison-to-alternatives)
- [Live updates](../README.md#live-updates)
- [Rust library examples](../README.md#as-a-rust-library)
- [Python package examples](../README.md#as-a-python-module)
- Release notes: [0.8.1](project/release-notes/0.8.1.md),
  [0.8.0](project/release-notes/0.8.0.md), [0.7.0](project/release-notes/0.7.0.md),
  [0.6.0](project/release-notes/0.6.0.md), [0.5.0](project/release-notes/0.5.0.md),
  [0.4.0](project/release-notes/0.4.0.md), [0.3.0](project/release-notes/0.3.0.md),
  [0.2.1](project/release-notes/0.2.1.md), [0.2.0](project/release-notes/0.2.0.md), and
  [0.1.0](project/release-notes/0.1.0.md)

## Understand the Design

- [Design principles](project/architecture/fdu-design-principles.md): the invariants
  behind defaults, ordering, output shapes, and resource bounds
- [Engine architecture](project/architecture/fdu-engine-architecture.md): retained
  state, commits, serving, paging, observation, and shutdown
- [Surface architecture](project/architecture/fdu-surface-architecture.md): how the
  engine, command line, and Python package stay in parity
- [Graph extraction overview](project/guides/graph-extraction.md): shared capture,
  `StructureExtractor` and `StructureRegistry`, and multi-language batch export
- [Python and Rust boundary review](project/reviews/review-2026-10-13-python-rust-boundary.md):
  materialization costs, bounded reads, integration choices, and measurement gaps
- [Cache design](project/guides/cache-design.md): metadata snapshots, content sidecars,
  verification costs, and cache policies
- [Architecture index](project/architecture/README.md)

## Research

- [Cache economics and default plans](project/research/research-2026-09-27-cache-economics-and-default-plans.md)
- [Codebase analysis: accuracy and incremental improvements](project/research/research-2026-09-26-codebase-analysis.md)
- [Presentation design and composable display limits](project/research/research-2026-09-26-presentation-design.md)
- [File-type and content metrics](project/research/research-2026-08-12-fast-file-content-metrics.md)
- [Source-line counters compared](project/research/research-2026-09-29-sloc-tools-survey.md)
- [Code structure, symbols, and semantic indexes](project/research/research-2026-11-30-code-structure-and-semantic-indexes.md)
- [Research index](project/research/README.md): every brief, grouped by line of work

## Work Status

- [Current workstreams and tracking](../TODO.md)
- [Completed work](../TODO.archive.md)
- [Tracking consistency review](project/reviews/review-2026-09-27-tracking-consistency.md)

## Active Implementation Plans

- [Code structure and graph extraction](project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md):
  code-structure extraction architecture and roadmap for sidecar caching,
  `--analyze=graph`, and cross-file links
- [C and C++ code-structure graph extraction](project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md):
  pure-Rust `fdu-c-cpp` extractor, verified-source `.h` disambiguation, and
  multi-codebase Clang AST qualification

## Completed Implementation Plans

- [Codebase analysis and consistent presentation](project/specs/done/plan-2026-09-26-code-analysis-presentation.md)

## Performance Evidence

- [Performance progress report](project/reports/performance-progress.md) (CI-gated
  summary of release milestones, floors, peers, and the 248-experiment corpus)
- [Interactive performance charts](project/reports/performance-evidence/index.html)
- [Experiment ledger](project/reports/report-2026-08-10-fdu-performance-experiments.md)
- [Performance loop](project/guides/performance-loop.md)
- [Performance evidence report (historical snapshot through exp-223)](project/reports/report-2026-08-20-fdu-performance-evidence.md)
- [Performance loop history](project/reports/report-2026-08-14-performance-campaign-status.md)
- [macOS tool comparison](project/reports/report-2026-09-26-fdu-live-tool-comparison.md)
- [Linux tool comparison](project/reports/report-2026-09-27-fdu-linux-tool-comparison.md)
- [pdu and the Linux peer gap](project/research/research-2026-09-28-pdu-and-the-linux-peer-gap.md)

## Build, Test, and Release

- [Agent and contributor instructions](../AGENTS.md)
- [Supply-chain policy](../SUPPLY-CHAIN-SECURITY.md)
- [Integration runbook](project/guides/integration-runbook.md)
- [Correctness runbook](project/guides/correctness-runbook.md): warm-against-cold cache
  verification over real directory trees
- [Parser qualification runbook](project/guides/parser-qualification.md): mandatory
  multi-codebase independent-oracle qualification standard for all built-in
  code-structure parsers (with
  [C and C++ evidence](project/research/evidence/parser-qualification-c-cpp-2027-01-01.md))
- [Installed CLI QA playbook](../tests/qa/cli-installed-e2e.qa.md): sequential
  PATH-binary views, cache × analyze timings, and bounded large-tree checks
- [Release process](project/guides/release-process.md)
- [Demo videos](project/guides/demo-videos.md): making and checking the README demo with
  vidtk, and the vendored-vidtk transition
- [First-release verification](project/specs/active/plan-2026-09-18-fdu-first-release-verification.md)
- [Changelog](../CHANGELOG.md)

Plans, research notes, experiment records, and generated evidence live under
[`docs/project`](project/). They preserve engineering decisions and measurements; they
are not the shortest route to learning the command line.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
