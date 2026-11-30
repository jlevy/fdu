---
type: is
id: is-01m8q9zhh7bwe4xrnarmcahqat
title: "PR #222 B1: changelog states wall-time results never recorded in the experiment ledger"
kind: bug
status: closed
priority: 1
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q9z2akh3kpde295j0wytj8
hold: null
hold_until: null
created_at: 2026-11-30T22:42:32.615Z
updated_at: 2026-11-30T23:04:29.118Z
started_at: 2026-11-30T22:43:26.934Z
closed_at: 2026-11-30T23:04:29.117Z
close_reason: "Fixed in 24d761f0 on #222: changelog timing replaced by the allocation count; description says wall time is unrecorded (fdu-u9mr). Reply https://github.com/jlevy/fdu/pull/222#issuecomment-7294670403"
resolution: null
duplicate_of: null
---
High. CHANGELOG.md:29-33 on claude/metabrowser-up-perf-1-select-first quotes 358->48 ms and 447->315 ms from synthetic 7-pair cells, unrecorded with make perf-record. Review: https://github.com/jlevy/fdu/pull/222#issuecomment-7293860575
