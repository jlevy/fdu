---
type: is
id: is-01mba9m71rqrhy5p195awy63y9
title: "Phase 1: producer-level vanished-entry handling and Counts.vanished_entries (#250)"
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
labels: []
dependencies: []
parent_id: is-01mba9kn4set8fkwt0t8k25dj2
created_at: 2027-01-02T04:13:19.259Z
updated_at: 2027-01-02T04:13:19.259Z
---
Handle non-root NotFound retraction, NotADirectory re-stat replacement, and control NotFound at the scan/reconcile/opened producer boundary across Summary, Tree, FullIndex, reconcile/refresh, and OpenedIndex; add Counts.vanished_entries to FDU_COUNTERS=1 diagnostics. Zero schema or SemVer break. Credit @Jhon-L-Smith (#517).
