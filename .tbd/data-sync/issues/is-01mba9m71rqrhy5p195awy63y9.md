---
type: is
id: is-01mba9m71rqrhy5p195awy63y9
title: "Phase 1: producer-level vanished-entry handling and Counts.vanished_entries (#250)"
kind: task
status: closed
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
delegate: antigravity-36c26c3e@spud10.local
labels: []
dependencies: []
parent_id: is-01mba9kn4set8fkwt0t8k25dj2
child_order_hints:
  - is-01mbate327vp4ffk08z2346kqk
  - is-01mbate4ea1se7pmfgkjw6tpte
  - is-01mbb422jmsy83vz4kd9v2ndgc
hold: null
hold_until: null
review: null
created_at: 2027-01-02T04:13:19.259Z
updated_at: 2027-01-02T18:31:10.065Z
started_at: 2027-01-02T05:51:01.903Z
closed_at: 2027-01-02T18:31:10.065Z
close_reason: "Merged to main via PR #532 (Closes #250, superseded #517)"
resolution: null
duplicate_of: null
---
Handle non-root NotFound retraction, NotADirectory re-stat replacement, and control NotFound at the scan/reconcile/opened producer boundary across Summary, Tree, FullIndex, reconcile/refresh, and OpenedIndex; add Counts.vanished_entries to FDU_COUNTERS=1 diagnostics. Zero schema or SemVer break. Credit @Jhon-L-Smith (#517).

## Notes

PR #532 (https://github.com/jlevy/fdu/pull/532, branch fix/vanished-entries-producer, head c7302296e7514d4b91925bc91acaaee4e9faca1b) — READY FOR MERGE (awaiting confirm-session). Local make check + make cross-lint + make semver-check + unprivileged macOS correctness runbook green; CI 21/21 green. Reviews A (senior, #pullrequestreview-6589136279), B (correctness, #pullrequestreview-6589150638), and C (follow-up round 2, #pullrequestreview-6589875638) all addressed with marked dispositions; Review D (follow-up round 3, #pullrequestreview-6590266638) verdict: Approve (0 findings).
