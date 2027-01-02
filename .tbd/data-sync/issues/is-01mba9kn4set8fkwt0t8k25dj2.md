---
type: is
id: is-01mba9kn4set8fkwt0t8k25dj2
title: Producer-level vanished-entry handling (#250) and three-surface reference time (#252)
kind: epic
status: closed
priority: 2
version: 12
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
review: null
created_at: 2027-01-02T04:13:00.952Z
updated_at: 2027-01-02T18:44:54.574Z
closed_at: 2027-01-02T18:44:54.574Z
close_reason: "All planned PRs (#531, #532, #533) merged to main, issues #250/#252 closed, contributor drafts #517/#518 closed with attribution, and decisions fdu-c275/fdu-xm5w/fdu-ta9i confirmed and closed"
resolution: null
duplicate_of: null
---
Two focused 0.8.x fixes without schema or SemVer breaks, incorporating design motivation from @Jhon-L-Smith (#517, #518): (1) producer-level vanished-entry retraction and ENOTDIR re-stat across all walk/reconcile/opened routes with Counts.vanished_entries, and (2) three-surface reference time (--now / ReadSpec.now / Query.now) validated once in fdu-core.

## Notes

2027-01-02: All 3 PRs merged to main via merge commits with 21/21 CI green on every merge:
- PR #531 (plan spec): merged to main
- PR #532 (#250 vanished entries + Counts.vanished_entries): merged to main; Issue #250 closed; PR #517 closed with Co-authored-by credit to @Jhon-L-Smith
- PR #533 (#252 three-surface --now / ReadSpec.now / Query.now): merged to main after clean main merge (fe53202de, 21/21 CI green); Issue #252 closed; PR #518 closed with Co-authored-by credit to @Jhon-L-Smith
- Confirmed decisions closed: fdu-c275 (Decision 1A), fdu-xm5w (Decision 2A), fdu-ta9i (Decision 3A).
