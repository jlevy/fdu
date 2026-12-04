---
type: is
id: is-01m90fhe8hg1xcnny60k3ft2yq
title: Bound native worker processes on every supported host
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90b4m10ygr27d3b4vjab2jg
hold: null
hold_until: null
created_at: 2026-12-04T12:12:51.856Z
updated_at: 2026-12-04T12:30:33.498Z
started_at: 2026-12-04T12:30:33.497Z
---
Qualify child and aggregate memory, CPU and wall limits, bounded framing, parent-loss cleanup and following-file recovery on Linux, macOS and Windows at the released worker concurrency. Exercise actual allocations, output amplification, stack abort, parent failure and timeout using the real supervised program. Measure resident peaks and cap outcomes. Retain honest per-file coverage for every refusal, without turning it into an exact empty result.
