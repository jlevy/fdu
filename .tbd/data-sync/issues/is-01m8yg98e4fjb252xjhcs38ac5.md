---
type: is
id: is-01m8yg98e4fjb252xjhcs38ac5
title: Package the FDU row-metrics handoff for Metabrowser
kind: task
status: open
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: null
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-12-03T17:47:23.458Z
updated_at: 2026-12-30T15:54:20.055Z
started_at: 2026-12-03T18:08:35.658Z
---
Prepare a handoff after the FDU row-metrics layer (#247) lands. Include the fdu.report/14 row contract, a paired all/unignored example with separately pooled estimates, separate classification and exact others, and Rust/Python/CLI parity evidence tied to the landed ref. Compare it to the provider semantics exercised in Metabrowser #1009 (open draft at bf82342e, 13 passed and 2 skipped on 2026-12-03). Keep graph export and the opened-root content lifecycle on their existing downstream beads. The handoff is for the Metabrowser provider maintainers.

## Notes

2026-12-30: Cleared stale delegate codex@spud10 and reset to open. fdu-ew7q (#247, fdu.report/14 row measures and --type-mix) shipped in fdu 0.8.0 (verified in v0.8.1). Re-run the 4-file preview fixture against v0.8.1 (or fold into the 0.9.0 #516 embedder handoff) to close.
