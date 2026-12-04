---
type: is
id: is-01m8z7svhg70ed1pjdmn298d0b
title: Pin native nested-template boundaries before changing shared JS lexing
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8s31xnyv4k0d8tybz9ytyk4
hold: null
hold_until: null
review: null
created_at: 2026-12-04T00:38:24.559Z
updated_at: 2026-12-04T01:44:04.017Z
started_at: 2026-12-04T00:39:06.290Z
closed_at: 2026-12-04T01:44:04.016Z
close_reason: "Draft #289 passed independent Astra review and standard CI 47240691635 on 81aa1df0, including Windows. Pinned Oxc verifies 13 original-byte facts in 48 dialect and byte-form cases; fdu-zipf owns the remaining lexer work."
resolution: null
duplicate_of: null
---
Compare exact nested-template and replacement-comment bytes against pinned Oxc for JavaScript, TypeScript, and JSX/TSX extension variants. Demonstrate how the current shared lexer differs, including the comment-only line, without changing runtime counts. Use the fixture for the follow-up shared lexing fix and version-impact review.
