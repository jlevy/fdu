---
type: is
id: is-01m91e8thnv72hdpvt2qeqqq6z
title: Align TypeScript variable declaration admission across provider oracles
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-04T21:09:55.379Z
updated_at: 2026-12-04T21:29:10.904Z
started_at: 2026-12-04T21:29:10.903Z
---
PR #373 correctness review found 14 held-out cases where the TypeScript syntactic API admits a separate empty or uninitialized const statement while Oxc rejects it. Example: const x; enum E { A } gives TS1155 only in semantic diagnostics. Current interface and enum projections expose the disagreement. Add narrow shared grammar checks, preserving ambient declarations, for-in/of, and legitimate unresolved names. Require positive and negative controls and recheck both original cohorts.
