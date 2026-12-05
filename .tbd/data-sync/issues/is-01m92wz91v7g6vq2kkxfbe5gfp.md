---
type: is
id: is-01m92wz91v7g6vq2kkxfbe5gfp
title: Qualify compiler binding checks around written Python aliases
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92rwkq53srwzvpnt8t5azst
hold: null
hold_until: null
created_at: 2026-12-05T10:46:05.625Z
updated_at: 2026-12-05T11:57:58.921Z
started_at: 2026-12-05T11:57:58.920Z
---
Follow the isolated async/annotation admission and future-directive fixes. Independent controls still reproduce CPython refusals where the candidate admits comprehension iteration-variable rebinding inside a nested lambda, an assignment to __debug__, duplicate lambda parameters, and module-level return elsewhere in the source. Keep exact whole-file admission distinct from written alias facts. Evaluate the pinned Ruff semantic syntax checker and CPython symtable as reusable paths, and replay the full retained populations without hiding mismatch rows.

## Notes

Open design decision: reuse pinned Ruff SemanticSyntaxChecker with a scope/binding adapter, or use CPython compile admission in an explicit qualified worker. Ruff exposes the rule machinery but expects a traversal context for namespaces and bindings. Compare both routes on the same corpus, construct separate pinned symbol-table controls for iteration rebinding, duplicate parameters, writes to __debug__, and module return, and measure full compile/transport cost before choosing. Keep ordinary FDU scans independent of either optional path.
