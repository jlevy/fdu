---
type: is
id: is-01m4kjcrqhyg5h35x1gkf9d8bm
title: Land H197, parent-relative directory opens, through a reviewed pull request
kind: task
status: open
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-10-09-fdu-multiple-paths-and-tree-age.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m4fxa1r9zx7yxe0a8phqm82x
hold: null
hold_until: null
created_at: 2026-10-10T18:49:49.553Z
updated_at: 2026-12-23T19:02:15.023Z
started_at: 2026-10-11T05:29:24.815Z
---
exp-219: on claude/h197-relative-opens (d7cbfc71, on 0d6011da), opening each directory relative to its parent's descriptor takes 3.35% [-6.18%, -0.93%] off the default tree and 5.06% off the summary on node-modules-dense (accepted), unresolved on linux-v6.12, -2.34% on linux-balanced-1m. Before review: a walk-level test that the fd budget holds (and falls back by path) under a small RLIMIT_NOFILE, a test of a subtree renamed mid-walk, Windows/macOS builds unaffected (glibc Linux only), the serial walk and reconciliation still by path. Decide whether it ships in 0.5.0 or after.

## Notes

Campaign 3 Tier 2 Phase C Priority 1 (docs/project/guides/performance-tier-2-linux-handoff.md#5-phase-c--linux-only-optimization-queue-1-hour-blocks-h224): port H197 (claude/h197-relative-opens d7cbfc71, accepted on arithmetic in exp-219: -3.35% default-tree / -5.06% summary on node-modules-dense) onto post-Tier-1 head after Phase A (fdu-39qp). Required before shipping: walk-level small RLIMIT_NOFILE fallback test, mid-walk rename test, make cross-lint clean, quiet 20-100 pair re-measurement, and explicit complexity/unsafe review judgment (403 lines, 3 unsafe blocks, held fds, rename semantics).
