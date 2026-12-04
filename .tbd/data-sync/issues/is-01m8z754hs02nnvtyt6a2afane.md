---
type: is
id: is-01m8z754hs02nnvtyt6a2afane
title: Verify the first Python declaration consumer on shared lexer events
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
  - python
dependencies: []
parent_id: is-01m8q1w4q81cxzr1g2532p2ct0
hold: null
hold_until: null
created_at: 2026-12-04T00:27:05.656Z
updated_at: 2026-12-04T00:27:39.723Z
started_at: 2026-12-04T00:27:39.722Z
---
Exercise plain classes and simple def or async def headers in a test-only Rust consumer. Compare original declaration and name spans, header ends and lexical parents with CPython on the committed fixtures. Verify protective limits, deliberate loss, and the exact supported prefix in the pinned FDU project example. Keep production integration, additional Python syntax, and recovery in fdu-7osi.
