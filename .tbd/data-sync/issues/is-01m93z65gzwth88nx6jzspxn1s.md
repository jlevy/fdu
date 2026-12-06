---
type: is
id: is-01m93z65gzwth88nx6jzspxn1s
title: Qualify stable pre-RHS associated type admission in whole-file Rust probes
kind: bug
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93v505j8wwssf333jpv9f4g
child_order_hints:
  - is-01m96dvn0j1k6m3bpkh0b7hsbb
hold: null
hold_until: null
created_at: 2026-12-05T20:44:02.974Z
updated_at: 2026-12-06T19:38:55.888Z
started_at: 2026-12-05T21:26:51.610Z
---
Independent exact #452 follow-up confirms associated impl type with a pre-RHS where clause compiles under rustc 1.100.0 with a deprecation warning, and rustfmt/rust-analyzer accept. Syn refuses in both opt-in alias and default function modes. Post-RHS associated syntax passes. Associated types remain outside this projection, but a valid excluded kind should not erase neighboring supported whole-file records. Evaluate a parser or grammar fallback precisely with original ranges, independently scoped from fdu-em6w. Evidence review-452-astra/followup-e5c1d660/additional-boundaries.json.

## Notes

Pinned Syn 3.0.10 upgraded only in an isolated offline scratch copy: 10/10 pre-RHS cases still refuse and 10/10 post-RHS cases remain exact in both projections. A one-line whole-file Syn 2.0.119 parser overlay chooses the existing Both clause mode for associated implementation type definitions. The unchanged twenty original-byte controls all match rustc/rust-analyzer and preserve 60 neighboring alias records and 40 function records; 149 registered original files still match 39 complete aliases, 128 zero files, 26 separately counted associated types and all 5,195 original function records. Probe receipts in rust-syn3-compatibility. No FDU dependency or source-text rewrite. Open decision: qualify a maintained parser fix or available native backend before production selection; require negative whole-file controls and bounded equal-work profiling.

Prepared the upstream Syn issue packet and bounded backend decision, with six exact source attachments and both public APIs. Independently reverified 48 retained artifacts, all 106 audited Syn inputs and six binaries, replaying 414 native calls across 69 supplemental sources with exact results. Dual associated clause forms remain unresolved (36); typed foreign-where admission guard implementation is in progress. Evidence E/rust-parity-next-step/manifest.json. Draft has not been submitted.
