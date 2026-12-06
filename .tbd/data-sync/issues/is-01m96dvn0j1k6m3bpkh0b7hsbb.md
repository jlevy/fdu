---
type: is
id: is-01m96dvn0j1k6m3bpkh0b7hsbb
title: Reject foreign type where clauses in the Rust scanner profile
kind: bug
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93z65gzwth88nx6jzspxn1s
hold: null
hold_until: null
created_at: 2026-12-06T19:38:55.888Z
updated_at: 2026-12-06T19:46:02.181Z
started_at: 2026-12-06T19:38:57.025Z
---
Align both native Rust declaration projections and independent rust-analyzer oracles with compiler refusal of typed foreign type declarations that contain a where clause. Preserve raw syntax observations and surrounding valid original projections. Three focused cases close this part of fdu-d7gm. Preserve the independent dual associated where discrepancy as open. Review and run exact upstream stack gates before landing.

## Notes

Exact combined tree fbb69422c63424005627e04a18b0fb1b3f0da429, patch SHA 052821bdbd8c99feb23d556ec70332179f6debde7fcb10ab9b0f60f2a64fd852. All three typed foreign where inputs refuse through both native and independent compiler-profile projections, with raw CST observations unchanged. Both projections match all 149 registered originals, 39 aliases and 5,195 functions. 54 alias controls and 33 function controls pass. 36 dual-clause legal false refusals remain under fdu-d7gm. Exact forward tree afae7e9a11a4cb5afdcee348513f37d7a5c1185b after Lean. Independent review and full hosted integration remain active. E/rust-foreign-where-profile/combined-receipt.json.

Independent reviews approve the exact native and combined oracle trees. Native replay freshly matched all 149 original blobs and complete 39 alias and 5,195 function records, plus 17 held-out controls in both modes. The independent combined-tree check reran all 54 alias controls, reverified unchanged raw CST bytes and exact whole-file refusal for the three targeted regressions, and reproduced the separately open 36 valid dual-associated-clause false refusals. E/astra-rust-foreign-where-review. Prepared sequence now has 12 candidate layers with 41 verified source anchors; integrated gates and publication remain.
