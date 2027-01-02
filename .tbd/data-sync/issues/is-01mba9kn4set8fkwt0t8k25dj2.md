---
type: is
id: is-01mba9kn4set8fkwt0t8k25dj2
title: Producer-level vanished-entry handling (#250) and three-surface reference time (#252)
kind: epic
status: open
priority: 2
version: 10
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
labels: []
dependencies: []
child_order_hints:
  - is-01mba9m71rqrhy5p195awy63y9
  - is-01mba9m9wjtmt0wv3560e66b8t
  - is-01mbab7wk3b3y64t9bx65pff0q
  - is-01mbae3atn5pg3vww9b7zrxs2b
  - is-01mbaf9ysnt553dbextwgp1e3n
  - is-01mbb8tfwpcr7eysd9fr17wbpj
  - is-01mbb8tgkrt673qn2gn42g1jkt
  - is-01mbb8thbb6jxyvpnh0yr3tqyk
created_at: 2027-01-02T04:13:00.952Z
updated_at: 2027-01-02T13:32:02.028Z
---
Two focused 0.8.x fixes without schema or SemVer breaks, incorporating design motivation from @Jhon-L-Smith (#517, #518): (1) producer-level vanished-entry retraction and ENOTDIR re-stat across all walk/reconcile/opened routes with Counts.vanished_entries, and (2) three-surface reference time (--now / ReadSpec.now / Query.now) validated once in fdu-core.

## Notes

2027-01-02: End-to-end delivery complete across 3 independent, merge-ready PRs (63/63 CI checks green; awaiting maintainer merge confirmation per github-merge: confirm-session):
- Plan PR #531 (plan/vanished-entries-and-now-reference, head 071621189): Reviews A, B, C approved; 21/21 CI green; fdu-htq8 closed.
- Phase 1 PR #532 (#250, fix/vanished-entries-producer, head c7302296e): Reviews A, B, C addressed + Review D Approve; 21/21 CI green; fdu-3hha ready.
- Phase 2 PR #533 (#252, feat/three-surface-now-reference, head 8bade229c): Review A addressed + Review B Approve; 21/21 CI green; fdu-e62s ready.
- Tentative decision beads in pending review: fdu-c275 (Decision 1: keep vanished_entries internal to Counts), fdu-xm5w (Decision 2: keep --extract --now refused until #525), fdu-ta9i (Decision 3: supersede #517/#518 with Co-authored-by attribution).
