---
type: is
id: is-01mba9m9wjtmt0wv3560e66b8t
title: "Phase 2: three-surface reference time --now / ReadSpec.now / Query.now (#252)"
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
delegate: antigravity-36c26c3e@spud10.local
labels: []
dependencies: []
parent_id: is-01mba9kn4set8fkwt0t8k25dj2
child_order_hints:
  - is-01mbazspnp95z0yx2pg042qzha
hold: null
hold_until: null
created_at: 2027-01-02T04:13:22.191Z
updated_at: 2027-01-02T10:40:47.797Z
started_at: 2027-01-02T06:35:47.986Z
---
Add parse_instant (with i64-nanos bounds check and non-ASCII parse_timestamp fix), ReadSpec.now, AxisNames::now_axis, Request.now_pinned / RequestError::WatchNow, CLI --now, Python Query.now: str | None = None, parity_cli wiring, honest ctime docs, and golden/unit tests. Zero schema or SemVer break. Credit @Jhon-L-Smith (#518).
