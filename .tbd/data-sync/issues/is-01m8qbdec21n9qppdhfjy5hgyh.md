---
type: is
id: is-01m8qbdec21n9qppdhfjy5hgyh
title: Entity tallies per kind on every row
kind: task
status: open
priority: 3
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:36.694Z
updated_at: 2026-12-02T00:29:07.737Z
---
Layer 4 of the plan, with fdu-7osi (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, section Entity Tallies and Entity Metrics). With --analyze=structure, every file and directory row carries entity counts the way it carries code lines: entities; entities_<kind> for each kind present (entities_class, entities_function, entities_theorem, and so on); the groupings types (class, interface, trait, struct, enum, union, type_alias), callables (function, method, constructor), and documented; and doc_comment_lines (fdu-a51g). Names use underscores, never dots. Registered in METRICS, owned by the structure unit, additive, rolled up by directory and partitioned by population, each a --sort key. Held out of line in each directory's tally and allocated only when structure is requested, so code-only runs keep their size. Tallies count every recognized entity, past the symbol cap too, so a capped file's tallies exceed its entity nodes; the row's structure coverage counts it as capped, which also marks tallies as lower bounds when a protective cap stops recognition. The selection applies to them: under --kind class, entities counts only classes, and with bounds lifted a graph's admitted entity nodes per kind equal the tally except in capped files. The command line shows entities, types, callables, and documented beside line counts in the list, tree, and languages views (entities includes Lean's theorems); JSON and Python carry every per-kind count.
