---
type: is
id: is-01m4e1xxp8ftzhgs45mwm3sjk5
title: "Performance index Phase 2: time the Linux cells and project the full index"
kind: task
status: open
priority: 2
version: 3
labels:
  - performance
  - linux
dependencies:
  - type: blocks
    target: is-01maj4g8y8sr9ecwsfdjeqej4f
created_at: 2026-10-08T15:25:53.735Z
updated_at: 2026-12-23T19:02:08.798Z
---
Phase 2 of docs/project/specs/active/plan-2026-10-05-fdu-performance-index.md: hand the same 13 milestone builds, explorations/benchmarks/index-suite.json (v1) and the history driver (explorations/benchmarks/realtree/history.py) to a Linux host; time one cell per job (cold cache, default tree, summary, code, documents, both warm-content, multi-view, both warm-metadata jobs, both opened-root jobs on K; scale on G) interleaved against v0.3.0; commit them under docs/project/reports/performance-evidence/history/ and regenerate the page so the full index (both platforms, 50% each) replaces the macOS-only score. Quote-grade cells need quiet or controlled-interactive, 20 rounds, and a non-exploratory --stage (perf_index.evidence_regime).

## Notes

Campaign 3 Tier 2 Phase B.3 (docs/project/guides/performance-tier-2-linux-handoff.md#b3--linux-performance-index-phase-2-fdu-iwmq): time all 13 Linux history cells (including v0.8.0 and post-tier1 alongside the 13 historical milestones anchored on v0.3.0; --trials 20 --warmups 3 --stage discovery --host-regime quiet; --probe/--without-probe for probe components; update explorations/benchmarks/index-known-answers.json for the 3 Linux code cells) and add the combined 50/50 cross-platform composite projection in perf_index.py/report_html.py/report_md.py.
