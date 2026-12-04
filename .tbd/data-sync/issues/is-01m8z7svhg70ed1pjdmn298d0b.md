---
type: is
id: is-01m8z7svhg70ed1pjdmn298d0b
title: Pin native nested-template boundaries before changing shared JS lexing
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8s31xnyv4k0d8tybz9ytyk4
hold: null
hold_until: null
created_at: 2026-12-04T00:38:24.559Z
updated_at: 2026-12-04T00:39:06.291Z
started_at: 2026-12-04T00:39:06.290Z
---
Compare exact nested-template and replacement-comment bytes against pinned Oxc for JavaScript, TypeScript, and JSX/TSX extension variants. Demonstrate how the current shared lexer differs, including the comment-only line, without changing runtime counts. Use the fixture for the follow-up shared lexing fix and version-impact review.
