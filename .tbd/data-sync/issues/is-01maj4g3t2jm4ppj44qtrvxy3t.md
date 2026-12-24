---
type: is
id: is-01maj4g3t2jm4ppj44qtrvxy3t
title: "Tier 2 Phase A (exp-249..exp-253): Paired quiet Linux validation of v0.8.0 -> post-Tier-1 (H203-H223)"
kind: task
status: closed
priority: 1
version: 12
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
delegate: claude-code@vm
labels:
  - performance
  - linux
  - campaign-3
dependencies:
  - type: blocks
    target: is-01maj4g5jacs2h82a484fm77pg
  - type: blocks
    target: is-01maj4g7b3w3mjwcp61wj6ffhe
  - type: blocks
    target: is-01m3nbg94fzrkhtnzd58q16reg
  - type: blocks
    target: is-01m4e1xxp8ftzhgs45mwm3sjk5
  - type: blocks
    target: is-01m8svqvrseeh9016drj2dybxc
  - type: blocks
    target: is-01m4kjcrqhyg5h35x1gkf9d8bm
  - type: blocks
    target: is-01m3n1xw8pn6ns13f6sv7chv36
  - type: blocks
    target: is-01kzysa79temyc45zjn2v98kpw
  - type: blocks
    target: is-01maj4fz26s5fnxt9k64qvjw8a
parent_id: is-01maj4g19tta17r73q5fysx3wk
hold: null
hold_until: null
review: null
created_at: 2026-12-23T19:01:55.613Z
updated_at: 2026-12-24T12:59:41.873Z
started_at: 2026-12-23T19:28:13.226Z
closed_at: 2026-12-24T12:59:41.873Z
close_reason: "exp-249 to exp-257: nine quiet 20-trial Linux sets against v0.8.0, no job slower in wall time, no invalid samples. Give-back and deep-nesting shapes are in evidence/exp-253/pool-shapes.txt."
resolution: null
duplicate_of: null
---
Execute Section 3 (Phase A) of docs/project/guides/performance-tier-2-linux-handoff.md on a dedicated quiet Linux host (local ext4/xfs NVMe, TRIALS=20, PERF_HOST_REGIME=quiet, PERF_STAGE=discovery). Build immutable control probes from 0ea0f9518 with post-Tier-1 perf_probe.rs overlay (d0ae84431 + 120d2c7ab). Run 5 paired cells: (A.2.1) linux-v6.12 metadata/snapshots/opened/row-measures confirming x86_64 SSE4.2 CRC-32C (H212) and glibc 96 B Slot RSS (H216-H219); (A.2.2) rendering (H203-H204); (A.2.3) cold & warm content including per-unit sidecars (H206-H208, H213-H215); (A.2.4) graph-extract with --features structure (H209-H211); (A.2.5) multi-root --child-roots with linux_dents (H222). Run Step A.3 FDU_COUNTERS=1 --no-oracle warm sidecar breakdown to gate fdu-j5jh and fdu-78q6. Archive via make perf-store into docs/project/experiments/evidence/exp-NNN/run.json.gz, record via make perf-record, and republish ledger + progress report.
