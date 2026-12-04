---
type: is
id: is-01m8zjk715qdyykzt9w2w6bmtc
title: Verify Lean import lines with trailing comments
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
created_at: 2026-12-04T03:47:01.284Z
updated_at: 2026-12-04T04:18:54.577Z
started_at: 2026-12-04T04:18:54.576Z
---
Native Lean 4.36.0 whole-source pass in #302 found same-line comments before four discarded import commits. Add pinned controls for safe trailing line comments and continued observation, keep block/doc comment cases separate, and rescan exactly the same Init/Data corpus with original byte spans.
