---
type: is
id: is-01m93z65gzwth88nx6jzspxn1s
title: Qualify stable pre-RHS associated type admission in whole-file Rust probes
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93v505j8wwssf333jpv9f4g
hold: null
hold_until: null
created_at: 2026-12-05T20:44:02.974Z
updated_at: 2026-12-05T21:26:51.612Z
started_at: 2026-12-05T21:26:51.610Z
---
Independent exact #452 follow-up confirms associated impl type with a pre-RHS where clause compiles under rustc 1.100.0 with a deprecation warning, and rustfmt/rust-analyzer accept. Syn refuses in both opt-in alias and default function modes. Post-RHS associated syntax passes. Associated types remain outside this projection, but a valid excluded kind should not erase neighboring supported whole-file records. Evaluate a parser or grammar fallback precisely with original ranges, independently scoped from fdu-em6w. Evidence review-452-astra/followup-e5c1d660/additional-boundaries.json.
