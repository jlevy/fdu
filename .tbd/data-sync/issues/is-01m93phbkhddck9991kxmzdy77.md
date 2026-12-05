---
type: is
id: is-01m93phbkhddck9991kxmzdy77
title: Reject terminal line breaks in graph identity fields
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93nj91092kpyvn64y8yw0bp
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:12:52.464Z
updated_at: 2026-12-05T19:22:58.856Z
started_at: 2026-12-05T18:25:11.157Z
closed_at: 2026-12-05T19:22:58.856Z
close_reason: "Implemented and verified on exact #447 at 0ba089fc, including full local and hosted gates. Lower #420 and #424 landing dependencies remain open in fdu-58td and fdu-cahv."
resolution: null
duplicate_of: null
---
PR #424 Review A1 shows compiled graph and JSONL schema accept a terminal LF in capture snapshots and raw Unix/Windows hex because the regular expression end anchor can match before it. Enforce the full field length/alphabet in shared definitions and test both roots without changing schema identity.

## Notes

Repair published in #447. Shared graph schema tests cover terminal newline variants and original valid native/capture identifiers without a schema version change. Both schema roots pass the controls. Independent review and exact gates running.
