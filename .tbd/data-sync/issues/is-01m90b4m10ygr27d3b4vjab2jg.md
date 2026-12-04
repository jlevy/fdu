---
type: is
id: is-01m90b4m10ygr27d3b4vjab2jg
title: Prove recoverable parser depth and memory limits for structure workers
kind: task
status: in_progress
priority: 1
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041qd5hacb3pvp0b90mxr7
child_order_hints:
  - is-01m90df80z2d31kwk79p7k0qzw
  - is-01m90fhdvgy77vkqb3rmh13k9c
  - is-01m90fhe8hg1xcnny60k3ft2yq
hold: null
hold_until: null
created_at: 2026-12-04T10:55:57.471Z
updated_at: 2026-12-04T12:12:51.856Z
started_at: 2026-12-04T11:07:30.232Z
---
Verify stack, work and memory bounds independently for native parsing, AST traversal, teardown and output. Measure explicit refusal at the actual engine worker stack and concurrency. Oxc 0.159 exposes no recoverable parser depth option and its visitor recurses through long AST chains. Ruff 0.0.23 can recurse without stacker. A byte limit alone cannot qualify the host. Compare a verified guarded frontend or isolated execution, with honest per-file coverage, pinned corpus replay and platform/linkage evidence.

## Notes

The isolated #312 prototype reproduced SIGABRT in both native parsers at 2 MiB, discarded both active results, restarted once per backend and returned unchanged following facts. Reused workers independently matched all 1,379 original files, with 14,916 JavaScript entities, 2,260 TypeScript entities and 9,646 Python declarations. Tentative architecture: a separately packaged, trusted native worker under one Rust supervisor. Verify accepted package paths, PEP 517 wheel/sdist build, parent-loss on all native targets, heap and aggregate memory, bounded Rust commit integration and paired timings before choosing it. fdu-x71m covers the direct Rust handoff.
