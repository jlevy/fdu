---
type: is
id: is-01m8t8apa0t3yx3hqttex1cwee
title: Rerun inconclusive exp-233 cells for the Lean guard on a quiet host (#239)
kind: task
status: open
priority: 2
version: 1
labels: []
dependencies: []
created_at: 2026-12-02T02:11:24.000Z
updated_at: 2026-12-02T02:11:24.000Z
---
PR #239 (claude/structure-1-lean). exp-233 (base 6f90fac0 vs a36ccf9a) left default-tree (no analysis) and content-basic (lines) total CPU inconclusive because system time spread about 10% under host load 17-100; user CPU was non-inferior. H201 registered rule requires a rerun on a quieter host. Run make perf-content-compare for those two jobs, record as exp-234 (ids exp-234 to exp-239 reserved for this layer; next hypothesis id H203), republish perf ledger and report, and commit on #239, merging up the stack after.
