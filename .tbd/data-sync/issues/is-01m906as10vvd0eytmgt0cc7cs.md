---
type: is
id: is-01m906as10vvd0eytmgt0cc7cs
title: Separate Python corpus qualification from the observer cap
kind: task
status: open
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041mvsdka6k0gpw8tbg00c
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
created_at: 2026-12-04T09:31:56.319Z
updated_at: 2026-12-04T09:32:16.523Z
---
Ten files in the pinned Python corpus contain more than 128 declarations and the largest contains 210. One file already stops at the prototype record cap. Make the effective corpus-only capacity explicit and attest it in the receipt. Exercise a separate low-cap witness for an incomplete result. Preserve strict rejection of an in-scope stop and use production limits for production qualification.
