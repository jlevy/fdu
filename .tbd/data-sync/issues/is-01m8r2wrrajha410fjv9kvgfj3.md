---
type: is
id: is-01m8r2wrrajha410fjv9kvgfj3
title: "Entity metrics: per-entity lines, complexity, and rollups"
kind: task
status: open
priority: 4
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-01T05:57:56.104Z
updated_at: 2026-12-01T05:57:56.104Z
---
Later work designed for by the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, section Entity tallies and entity metrics). The first version fills only metrics.lines on entity nodes. Add further entity metrics through the entity-metric registry (name, owner unit, analyzer identity and version, applies_to kinds, rollup sum or max): code_lines and comment_lines within an entity, parameters, statements, max_nesting, cyclomatic and cognitive complexity, each a lexical count over a callable's body. Each is its own requestable unit with its own content record set, so adding one invalidates no existing cache and costs nothing unless requested; an unrequested metric is absent, never zero. Rolled-up forms appear on file and directory rows.
