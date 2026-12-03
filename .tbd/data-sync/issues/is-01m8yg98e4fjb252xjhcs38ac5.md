---
type: is
id: is-01m8yg98e4fjb252xjhcs38ac5
title: Package the FDU row-metrics handoff for Metabrowser
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-12-03T17:47:23.458Z
updated_at: 2026-12-03T18:08:35.661Z
started_at: 2026-12-03T18:08:35.658Z
---
Prepare a handoff after the FDU row-metrics layer (#247) lands. Include the fdu.report/14 row contract, a paired all/unignored example with separately pooled estimates, separate classification and exact others, and Rust/Python/CLI parity evidence tied to the landed ref. Compare it to the provider semantics exercised in Metabrowser #1009 (open draft at bf82342e, 13 passed and 2 skipped on 2026-12-03). Keep graph export and the opened-root content lifecycle on their existing downstream beads. The handoff is for the Metabrowser provider maintainers.
