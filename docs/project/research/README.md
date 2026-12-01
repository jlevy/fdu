# fdu Research

Research briefs record questions, evidence, and the options weighed before a decision.
They are dated and keep their findings as written; a later brief that changes a
conclusion says so at the top of the earlier one.

## Before Starting a Brief

1. Find the line of work below that your question belongs to, and read its latest brief
   first. Most questions extend an existing line.
2. If an existing brief answers part of the question, cite it and build on its evidence
   rather than repeating the survey or measurement.
3. Name the predecessor in your brief’s overview and its references, and add a dated
   status note at the top of the predecessor pointing to yours.
4. Add the new brief to this index.

Durable conclusions graduate into the
[architecture documents](../architecture/README.md); performance verdicts belong in the
[experiment ledger](../reports/report-2026-08-10-fdu-performance-experiments.md).

## Lines of Work

### Content and Code Analysis

What fdu measures inside files, how accurately, and what comes next.
Read in order:

1. [Fast file-type and content metrics](research-2026-08-12-fast-file-content-metrics.md):
   classification, the analyzer ladder, and prose metrics.
2. [Accurate, concise codebase analysis](research-2026-09-26-codebase-analysis.md):
   counter accuracy, ignored populations, and the code overview, all shipped.
3. [Source-line counters survey](research-2026-09-29-sloc-tools-survey.md): scc, tokei,
   and cloc against fdu on the Linux kernel; language coverage and cold-path speed gaps.
4. [Code structure, symbols, and semantic indexes](research-2026-11-30-code-structure-and-semantic-indexes.md):
   treemap-ready rollups, symbol extraction, language servers, SCIP, and an export
   format. Carried by the
   [code structure plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md).

Related reports: the
[SLOC engine decision](../reports/report-2026-08-13-code-sloc-engine-decision.md),
[fixture comparison](../reports/report-2026-08-13-code-sloc-fixture-comparison.md),
[SLOC performance](../reports/report-2026-08-13-code-sloc-performance.md),
[document metrics performance](../reports/report-2026-08-13-document-metrics-performance.md),
and
[code analysis paired costs](../reports/report-2026-09-26-code-analysis-paired-costs.md).

### Engine Foundations

- [File roll-up engine](research-2026-08-06-file-rollup-engine.md): the founding design
  study.
- [Portable `DirEntry` metadata](research-2026-08-09-portable-direntry-metadata.md)
- [Reconciliation index fast path](research-2026-08-09-reconciliation-index-fast-path.md)
- [Interactive browser use case](research-2026-08-11-interactive-browser-use-case.md):
  progressive results, warm opens, and FSEvents.

### Caching and Change Sources

- [Cache economics and default plans](research-2026-09-27-cache-economics-and-default-plans.md)
- [Disk growth change sources](research-2026-09-27-disk-growth-change-sources.md)
- [Persistent change prior art](research-2026-09-27-persistent-change-prior-art.md)

### Performance Method and Evidence

The current strategy is the
[campaign-2 plan](../specs/active/plan-2026-08-23-fdu-performance-campaign-2.md); these
briefs are its background.

- [End-to-end performance evidence](research-2026-08-09-end-to-end-performance-evidence.md)
- [Performance frontier](research-2026-08-10-performance-frontier.md)
- [Instrumentation ecosystem survey](research-2026-08-14-instrumentation-ecosystem-survey.md)
- [Structural performance review](research-2026-08-14-structural-performance-review.md)
- [Systems performance optimization in Rust](research-2026-08-14-systems-performance-optimization-rust.md)
- [Consumer structural headroom](research-2026-08-15-consumer-structural-headroom.md)

### Linux Peers

- [First Linux measurements](research-2026-08-13-linux-first-measurements.md) and the
  [three-tier baseline](research-2026-08-13-linux-three-tier-baseline.md)
- [Linux floor cell for H86](research-2026-09-02-linux-floor-cell-for-h86.md)
- [pdu and the Linux peer gap](research-2026-09-28-pdu-and-the-linux-peer-gap.md)
- [Linux default tree point solution](research-2026-09-29-linux-default-tree-point-solution.md)
- [Linux peers, matchers, and the hot path](research-2026-09-29-linux-peers-matchers-and-hot-path.md)
- [Platform review of the Linux round](research-2026-09-29-platform-review-of-the-linux-round.md)
- [Uniformly faster than pdu](research-2026-09-29-uniformly-faster-than-pdu.md)

### Presentation

- [Presentation design and composable display limits](research-2026-09-26-presentation-design.md)

Supporting data for these briefs is in [evidence](evidence/).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
