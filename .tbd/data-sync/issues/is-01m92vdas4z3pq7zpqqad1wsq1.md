---
type: is
id: is-01m92vdas4z3pq7zpqqad1wsq1
title: Gate the complete original TypeScript class-root admission audit
kind: task
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m92shcr6c4a0mmqbq5vnf276
child_order_hints:
  - is-01m92xpzs408se63brssghqrey
  - is-01m92xq0hbgb6g1yz2y9s6ejd9
hold: null
hold_until: null
review: null
created_at: 2026-12-05T10:18:48.995Z
updated_at: 2026-12-05T11:39:33.696Z
started_at: 2026-12-05T10:23:41.205Z
closed_at: 2026-12-05T11:39:33.696Z
close_reason: "Verified exact #440 commit 2f57bbc2fe37b8c07928e4ebb33d8eb1e95e6efc with full local make check, 23 applicable hosted checks, and independent Astra follow-up D."
resolution: null
duplicate_of: null
---
PR #440 Review A2 at 28661da42. Pin all 16 direct original class-root TS files. Audit their exact and divergent admission populations separately from the 409-file strict cohort. https://github.com/jlevy/fdu/pull/440#issuecomment-7436318003

## Notes

Implemented locally in bd09a1f54b5f599626b12fae6e1656bb351e0c92. Complete 16-original class-root audit verifies pinned Git tree membership, raw byte/blob/SHA-256 identities, per-frontend status/census, and full compiler records on the admission disagreement. Replayed both retained originals and fresh GitHub-staged originals: 14 exact files, 1 joint refusal, 1 disagreement; exact 10 carriers/9 members, compiler totals 11/13. Twelve changed-observation controls and two inventory refusals pass. Strict 409 originals remain exact with 22 carriers/19 members. Separate audit_matched status is never qualification; TSX gap remains. Workflow trigger, guides and scanner spec updated. Review-A receipt SHA-256: 14bfe2fbfcdfd3537b4dac0411d00a45f72164ac25e5466851f2fff8a5959195. No push or GitHub mutation. Left in progress for coordinator final integration, full gate and closure.
