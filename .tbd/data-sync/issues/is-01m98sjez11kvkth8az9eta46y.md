---
type: is
id: is-01m98sjez11kvkth8az9eta46y
title: Restore cache and snapshot behavior found in fresh stack review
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
created_at: 2026-12-07T17:42:06.554Z
updated_at: 2026-12-07T17:45:16.065Z
started_at: 2026-12-07T17:45:16.065Z
---
Validate file kind before and after cache opens, report impossible sidecar counts as stale, preserve legacy storage when all writes exceed bounds, reject duplicate control paths, retain clear identity at deletion, and verify private capture publication. Include Windows reparse handling under fdu-vmhe.
