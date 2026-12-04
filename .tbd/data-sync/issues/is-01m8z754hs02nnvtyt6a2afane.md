---
type: is
id: is-01m8z754hs02nnvtyt6a2afane
title: Verify the first Python declaration consumer on shared lexer events
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
  - python
dependencies: []
parent_id: is-01m8q1w4q81cxzr1g2532p2ct0
hold: null
hold_until: null
review: null
created_at: 2026-12-04T00:27:05.656Z
updated_at: 2026-12-04T01:44:03.732Z
started_at: 2026-12-04T00:27:39.722Z
closed_at: 2026-12-04T01:44:03.732Z
close_reason: "Draft #288 passed independent Astra review and standard CI 47240742981 on e2011257. Private consumer checks CPython declarations and source spelling across byte splits."
resolution: null
duplicate_of: null
---
Exercise plain classes and simple def or async def headers in a test-only Rust consumer. Compare original declaration and name spans, header ends and lexical parents with CPython on the committed fixtures. Verify protective limits, deliberate loss, and the exact supported prefix in the pinned FDU project example. Keep production integration, additional Python syntax, and recovery in fdu-7osi.
