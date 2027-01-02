---
type: is
id: is-01mba9m9wjtmt0wv3560e66b8t
title: "Phase 2: three-surface reference time --now / ReadSpec.now / Query.now (#252)"
kind: task
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
delegate: antigravity-36c26c3e@spud10.local
labels: []
dependencies: []
parent_id: is-01mba9kn4set8fkwt0t8k25dj2
child_order_hints:
  - is-01mbazspnp95z0yx2pg042qzha
hold: null
hold_until: null
review: null
created_at: 2027-01-02T04:13:22.191Z
updated_at: 2027-01-02T18:44:50.930Z
started_at: 2027-01-02T06:35:47.986Z
closed_at: 2027-01-02T18:44:50.930Z
close_reason: "Merged to main via PR #533 (Closes #252, superseded #518)"
resolution: null
duplicate_of: null
---
Add parse_instant (with i64-nanos bounds check and non-ASCII parse_timestamp fix), ReadSpec.now, AxisNames::now_axis, Request.now_pinned / RequestError::WatchNow, CLI --now, Python Query.now: str | None = None, parity_cli wiring, honest ctime docs, and golden/unit tests. Zero schema or SemVer break. Credit @Jhon-L-Smith (#518).

## Notes

PR #533 (https://github.com/jlevy/fdu/pull/533, branch feat/three-surface-now-reference, head 8bade229c65b6653a64afe9fe2dede2c7fb9e2bf) — READY FOR MERGE (awaiting confirm-session). Local make check + make cross-lint + make semver-check green; CI 21/21 green. Review A (senior round 1, #pullrequestreview-6589565440) addressed with marked disposition (#issuecomment-8307110096); Review B (follow-up round 2, #pullrequestreview-6590088857) verdict: Approve (0 findings).
