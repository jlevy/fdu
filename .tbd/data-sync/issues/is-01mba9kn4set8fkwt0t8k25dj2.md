---
type: is
id: is-01mba9kn4set8fkwt0t8k25dj2
title: Producer-level vanished-entry handling (#250) and three-surface reference time (#252)
kind: epic
status: open
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
labels: []
dependencies: []
child_order_hints:
  - is-01mba9m71rqrhy5p195awy63y9
  - is-01mba9m9wjtmt0wv3560e66b8t
  - is-01mbab7wk3b3y64t9bx65pff0q
  - is-01mbae3atn5pg3vww9b7zrxs2b
  - is-01mbaf9ysnt553dbextwgp1e3n
created_at: 2027-01-02T04:13:00.952Z
updated_at: 2027-01-02T05:52:34.611Z
---
Two focused 0.8.x fixes without schema or SemVer breaks, incorporating design motivation from @Jhon-L-Smith (#517, #518): (1) producer-level vanished-entry retraction and ENOTDIR re-stat across all walk/reconcile/opened routes with Counts.vanished_entries, and (2) three-surface reference time (--now / ReadSpec.now / Query.now) validated once in fdu-core.
