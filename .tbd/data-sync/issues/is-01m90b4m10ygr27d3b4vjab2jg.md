---
type: is
id: is-01m90b4m10ygr27d3b4vjab2jg
title: Prove recoverable parser depth and memory limits for structure workers
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041qd5hacb3pvp0b90mxr7
child_order_hints:
  - is-01m90df80z2d31kwk79p7k0qzw
hold: null
hold_until: null
created_at: 2026-12-04T10:55:57.471Z
updated_at: 2026-12-04T11:36:42.782Z
started_at: 2026-12-04T11:07:30.232Z
---
Verify stack, work and memory bounds independently for native parsing, AST traversal, teardown and output. Measure explicit refusal at the actual engine worker stack and concurrency. Oxc 0.159 exposes no recoverable parser depth option and its visitor recurses through long AST chains. Ruff 0.0.23 can recurse without stacker. A byte limit alone cannot qualify the host. Compare a verified guarded frontend or isolated execution, with honest per-file coverage, pinned corpus replay and platform/linkage evidence.

## Notes

Controlled app-host stack trial: 105 macOS arm64 subprocesses at 2 MiB, largest source 65,614 bytes. 89 exact projections, three expected syntax refusals and 13 stack-overflow aborts. Oxc native backtraces confirmed independent parser and visitor recursion. First failures completed at 8 MiB in the tested cases only. Prototype a bounded reused helper with correlated frames and supervisor restart before selecting a shipping resource policy. Keep per-process heap enforcement and package/API parity open.
