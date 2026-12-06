---
type: is
id: is-01m96dvn0j1k6m3bpkh0b7hsbb
title: Reject foreign type where clauses in the Rust scanner profile
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93z65gzwth88nx6jzspxn1s
hold: null
hold_until: null
created_at: 2026-12-06T19:38:55.888Z
updated_at: 2026-12-06T19:38:57.027Z
started_at: 2026-12-06T19:38:57.025Z
---
Align both native Rust declaration projections and independent rust-analyzer oracles with compiler refusal of typed foreign type declarations that contain a where clause. Preserve raw syntax observations and surrounding valid original projections. Three focused cases close this part of fdu-d7gm. Preserve the independent dual associated where discrepancy as open. Review and run exact upstream stack gates before landing.
