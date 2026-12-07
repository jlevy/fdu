---
type: is
id: is-01m98tj67mb389zrq6fcktjs10
title: Keep npm lifecycle enforcement within actual option boundaries
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
created_at: 2026-12-07T17:59:26.176Z
updated_at: 2026-12-07T18:00:50.741Z
started_at: 2026-12-07T18:00:50.724Z
---
Fresh review of #469 found that the workflow checker treats positional arguments as active npm flags. Respect the option terminator and recognized option operands. Current reviewed workflow invocations explicitly disable scripts.
