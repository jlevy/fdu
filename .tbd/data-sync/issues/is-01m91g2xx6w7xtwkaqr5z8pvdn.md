---
type: is
id: is-01m91g2xx6w7xtwkaqr5z8pvdn
title: Qualify authored JavaScript function expression occurrences
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
created_at: 2026-12-04T21:41:39.365Z
updated_at: 2026-12-04T21:59:45.775Z
started_at: 2026-12-04T21:59:45.773Z
---
Add an opt-in private occurrence comparison for written JavaScript and JSX function expressions, including anonymous, named, async and generator forms. Keep written name, direct lexical binding and enclosing declaration anchors separate. Treat parser-synthesized functions for methods, getter/setter syntax and arrows as distinct forms. Register unchanged Metabrowser, ESLint, Preact and Node source inventories, controlled positives and exclusions, and exact independent anchors before emitting graph nodes. No public graph behavior or existing scanner performance changes.
