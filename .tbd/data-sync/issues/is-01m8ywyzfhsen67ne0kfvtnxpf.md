---
type: is
id: is-01m8ywyzfhsen67ne0kfvtnxpf
title: Validate the current vidtk release candidate through FDU
kind: task
status: closed
priority: 2
version: 4
refs:
  - kind: pr
    url: https://github.com/jlevy/fdu/pull/275
    at: 2026-12-03T21:28:59.032Z
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8w2mvbq6xxs25jyb0vjbvb9
hold: null
hold_until: null
review: null
created_at: 2026-12-03T21:28:58.096Z
updated_at: 2026-12-03T21:37:13.196Z
started_at: 2026-12-03T21:28:58.696Z
closed_at: 2026-12-03T21:37:13.195Z
close_reason: "FDU draft #275 validates vidtk f9db30f with all 21 CI jobs, the supply-chain and runtime npm gates, and a real CPython recording with all 191 expected frame changes. Evidence is saved under fdu/release-validation-75f7baf9. The official npm migration remains on fdu-zt2x."
resolution: null
duplicate_of: null
---
Test the exact current vidtk main source through the FDU submodule and lockfile integration before switching to the official npm release.
