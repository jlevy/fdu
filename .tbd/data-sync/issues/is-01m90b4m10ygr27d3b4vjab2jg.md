---
type: is
id: is-01m90b4m10ygr27d3b4vjab2jg
title: Prove recoverable parser depth and memory limits for structure workers
kind: task
status: in_progress
priority: 1
version: 9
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
  - is-01m96gksk09wxmmxc1zm773f7c
hold: null
hold_until: null
created_at: 2026-12-04T10:55:57.471Z
updated_at: 2026-12-06T20:27:04.157Z
started_at: 2026-12-04T11:07:30.232Z
---
Verify stack, work and memory bounds independently for native parsing, AST traversal, teardown and output. Measure explicit refusal at the actual engine worker stack and concurrency. Oxc 0.159 exposes no recoverable parser depth option and its visitor recurses through long AST chains. Ruff 0.0.23 can recurse without stacker. A byte limit alone cannot qualify the host. Compare a verified guarded frontend or isolated execution, with honest per-file coverage, pinned corpus replay and platform/linkage evidence.

## Notes

The isolated #312 prototype reproduced SIGABRT at 2 MiB in both native parsers, discarded both active results, restarted once per backend and returned unchanged following facts. Reused workers independently matched all 1,379 original files, with 14,916 JavaScript entities, 2,260 TypeScript entities and 9,646 Python declarations. Draft #315 exercises the verified Rust read and revision-gated commit boundary under fdu-x71m.

Tentative architecture is a separately packaged native executable, with an explicit trusted provider path and lazy launch when graph analysis is requested. An offline arm64 macOS proof used the pinned maturin to build a wheel containing an abi3 extension and package-relative worker, run it through a fresh install and uvx, rebuild the same worker from the standalone source distribution, and verify mode and hashes. The proof worker contains no real parser. A negative control showed that maturin's audit still accepted an invalid worker payload. Track the real parser artifact and package matrix under fdu-jn03. Track per-platform process/aggregate memory, timeouts, restarts and cleanup under fdu-yjmg. Retain separate quiet-host performance requirements.
