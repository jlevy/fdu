---
type: is
id: is-01mba9m71rqrhy5p195awy63y9
title: "Phase 1: producer-level vanished-entry handling and Counts.vanished_entries (#250)"
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
delegate: antigravity-36c26c3e@spud10.local
labels: []
dependencies: []
parent_id: is-01mba9kn4set8fkwt0t8k25dj2
child_order_hints:
  - is-01mbate327vp4ffk08z2346kqk
  - is-01mbate4ea1se7pmfgkjw6tpte
hold: null
hold_until: null
created_at: 2027-01-02T04:13:19.259Z
updated_at: 2027-01-02T09:07:05.801Z
started_at: 2027-01-02T05:51:01.903Z
---
Handle non-root NotFound retraction, NotADirectory re-stat replacement, and control NotFound at the scan/reconcile/opened producer boundary across Summary, Tree, FullIndex, reconcile/refresh, and OpenedIndex; add Counts.vanished_entries to FDU_COUNTERS=1 diagnostics. Zero schema or SemVer break. Credit @Jhon-L-Smith (#517).
