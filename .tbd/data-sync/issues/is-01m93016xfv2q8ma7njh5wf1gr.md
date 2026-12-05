---
type: is
id: is-01m93016xfv2q8ma7njh5wf1gr
title: Match TypeScript JSX scanner admission at adjacent line comments
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92shd48w6j2pdy5z5pkpzbx
hold: null
hold_until: null
created_at: 2026-12-05T11:39:34.702Z
updated_at: 2026-12-05T11:40:14.034Z
started_at: 2026-12-05T11:40:14.034Z
---
Astra review A1 on PR #442 found the optional TypeScript compiler profile wrongly admits an empty JSX type argument list with an immediately adjacent line comment. Preserve permitted spaced comments and separate pre-existing admission gaps.
