---
type: is
id: is-01m90fhe8hg1xcnny60k3ft2yq
title: Bound native worker processes on every supported host
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90b4m10ygr27d3b4vjab2jg
hold: null
hold_until: null
created_at: 2026-12-04T12:12:51.856Z
updated_at: 2026-12-04T12:41:37.319Z
started_at: 2026-12-04T12:30:33.497Z
---
Qualify child and aggregate memory, CPU and wall limits, bounded framing, parent-loss cleanup and following-file recovery on Linux, macOS and Windows at the released worker concurrency. Exercise actual allocations, output amplification, stack abort, parent failure and timeout using the real supervised program. Measure resident peaks and cap outcomes. Retain honest per-file coverage for every refusal, without turning it into an exact empty result.

## Notes

Scratch macOS allocator proof complete; keep this bead open for full host and aggregate containment. Executable-only global allocator enforced a 16 MiB requested-live-byte ceiling including realloc overlap. Actual Oxc/Ruff workers denied allocations on 720,000/660,000-byte flat sources, exited 86 with zero stdout, and passed three good/failure/good supervisor cycles each with exactly one restart and unchanged following facts. Peak RSS was 12,451,840/19,267,584 bytes, explicitly separate from the tracked Rust ceiling. A direct-System 20 MiB allocation bypassed the counter, so this does not prove hard RSS containment. Pinned Oxc default arena and Ruff container paths use global allocation; Oxc fixed_size/System bypass is disabled. Twenty-six audited source files matched checksum-verified locked crate archives. Standalone zeroing/alignment, free accounting, realloc overlap and concurrent controls passed. Source roots pinned to 9baa4a5e9357d968ed10d2d7019165eca2b01381; no repository or dependency edits. Durable private evidence: fdu-native-frontends-overnight/heap-bound-proof/report.md with sources, commands, hashes and receipts. Production allocator review, real corpus budget qualification, RSS/aggregate bounds, parent-loss/CPU limits and Linux/Windows remain open.
