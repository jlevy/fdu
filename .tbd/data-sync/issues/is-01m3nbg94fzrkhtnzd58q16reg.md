---
type: is
id: is-01m3nbg94fzrkhtnzd58q16reg
title: Re-derive the Linux x-floor scoreboard on the current stack
kind: task
status: open
priority: 2
version: 3
labels: []
dependencies:
  - type: blocks
    target: is-01maj4g8y8sr9ecwsfdjeqej4f
created_at: 2026-09-29T01:12:11.662Z
updated_at: 2026-12-23T19:02:05.799Z
---
Last derived 2026-09-20 (exp-141), before H147, H72, H156, H159, H160, H161, H162, H163. Run make perf-floor on a quiet host.

## Notes

Campaign 3 Tier 2 Phase B.1 (docs/project/guides/performance-tier-2-linux-handoff.md#b1--fresh-linux-floor-scoreboard-fdu-z2h6): run make perf-floor (TRIALS=30, PERF_HOST_REGIME=quiet) on node-modules-dense, linux-v6.12, and $BALANCED_1M_CORPUS after Phase A (fdu-39qp). Commit both JSON and Markdown outputs, register in explorations/benchmarks/standing-evidence.json under floor_scoreboards, and run make perf-report.
