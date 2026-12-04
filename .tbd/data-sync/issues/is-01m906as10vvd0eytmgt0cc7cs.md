---
type: is
id: is-01m906as10vvd0eytmgt0cc7cs
title: Separate Python corpus qualification from the observer cap
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041mvsdka6k0gpw8tbg00c
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
hold: null
hold_until: null
created_at: 2026-12-04T09:31:56.319Z
updated_at: 2026-12-04T09:45:52.562Z
started_at: 2026-12-04T09:35:23.981Z
---
Ten files in the pinned Python corpus contain more than 128 declarations and the largest contains 210. One file already stops at the prototype record cap. Make the effective corpus-only capacity explicit and attest it in the receipt. Exercise a separate low-cap witness for an incomplete result. Preserve strict rejection of an in-scope stop and use production limits for production qualification.

## Notes

Draft #305 head 0727234a, tested in stack merge cb789756 via hosted run 47308758026, attested 256 in both original manifests and recovered the full 21-record cap omission in Metabrowser inventory_engine/contract.py. All prior matches remain. The separate low-cap witness continues to exercise incomplete coverage.
