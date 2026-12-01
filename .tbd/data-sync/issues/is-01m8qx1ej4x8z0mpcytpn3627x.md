---
type: is
id: is-01m8qx1ej4x8z0mpcytpn3627x
title: "PR #237 A4: no check enforces timeout-minutes on every pull-request workflow job"
kind: bug
status: in_progress
priority: 3
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qx12kxy39wa3784f82pm0m
hold: null
hold_until: null
created_at: 2026-12-01T04:15:38.052Z
updated_at: 2026-12-01T04:15:45.855Z
started_at: 2026-12-01T04:15:45.855Z
---
Low. .github/workflows/ci.yml:237 (msrv) has none; sdist-newer-rust in #236. Enforce in validateWorkflowSecurity with a negative test; lands after #236 deletes msrv. PR #237, review https://github.com/jlevy/fdu/pull/237#issuecomment-7300432508
