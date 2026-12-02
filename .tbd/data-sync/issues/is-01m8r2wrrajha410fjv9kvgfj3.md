---
type: is
id: is-01m8r2wrrajha410fjv9kvgfj3
title: "Entity metrics: per-entity lines, complexity, and rollups"
kind: task
status: open
priority: 4
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-01T05:57:56.104Z
updated_at: 2026-12-02T00:29:08.179Z
---
Later work designed for by the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, section Entity Tallies and Entity Metrics). The first version fills only metrics.lines on entity nodes. Add further entity metrics through the entity-metric registry (name, owner, analyzer identity and version, inputs, applies_to kinds, rollup sum, max, or none): code_lines and comment_lines within an entity, parameters, statements, max_nesting, and cyclomatic and cognitive complexity, each a lexical count over a callable's body. All share one requestable unit, entity-metrics, with one AnalysisSet bit and one record set: AnalysisSet is a u8 whose bits are persisted, and lines, code, words, structure, and this unit use five of eight. The unit declares code-structure-v1 and code-sloc-v1 as inputs, whose identities, versions, and options join its identity under the plan's declared-input rule, so lifting a structure cap misses this set too. Adding a metric moves the unit's version, which re-analyzes its set once and no other unit's; an unrequested metric is absent, never zero. sum rollups appear among each row's measures; max rollups, such as the longest function per directory, appear beside them, since a maximum does not partition.
