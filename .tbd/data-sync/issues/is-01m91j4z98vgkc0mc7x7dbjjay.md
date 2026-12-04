---
type: is
id: is-01m91j4z98vgkc0mc7x7dbjjay
title: Benchmark accepted and refused graph exports against comparable schema validators
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-04T22:17:43.463Z
updated_at: 2026-12-04T22:34:18.253Z
started_at: 2026-12-04T22:34:14.434Z
---
Register deterministic schema and integrity faults, first failing record and exact outcomes. Benchmark equivalent schema draft/options in existing Python jsonschema and a pinned compiled validator. Measure graph links, key integrity and summaries separately under the production reader, with immutable receipts.

## Notes

Tentative comparison: CPython jsonschema and the pinned jsonschema-rs Python extension can consume the same Python objects and both support Draft 2020-12. Build both validators once and time schema compilation separately. Run identical strict JSON decode and fail-fast record order, compare accepted and exact first-refusal positions, and include wide integer boundaries, numeric type cases, and local references. Measure graph identity and joins independently using the existing checker. Confirm the wheel version and all artifact hashes satisfy the repository cool-off before adding an exploratory lock. Upstream API and release history: https://pypi.org/project/jsonschema-rs/.
