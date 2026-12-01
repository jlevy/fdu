---
type: is
id: is-01m8qbdec21n9qppdhfjy5hgyh
title: Entity tallies per kind on every row
kind: task
status: open
priority: 3
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:36.694Z
updated_at: 2026-12-01T05:58:19.161Z
---
With --analyze=structure, every file and directory row carries entity counts the way it carries code lines: entities, entities.<kind> for each kind present (class, function, method, interface, struct, trait, enum, and the rest of the plan's entity model), the groupings types, callables, and documented, and doc_comment_lines (fdu-a51g). Registered in METRICS, owned by the structure unit, additive, rolled up by directory and partitioned by population, each a --sort key. The command line shows types, callables, and documented beside line counts in list, tree, and languages views; JSON and Python carry every per-kind count. Plan: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, section Entity tallies and entity metrics, phase 2.
