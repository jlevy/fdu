---
type: is
id: is-01m91rnsjxr31dab6g6wgwpejt
title: Qualify TypeScript namespace export declaration restrictions
kind: task
status: in_progress
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91mtb4m6y494pvj63et68n9
child_order_hints:
  - is-01m91w2vdffxp8rdbdp266f2ty
  - is-01m91wcden82c51f0kv4a27qn0
  - is-01m91x82yak142kvm2qxvrecee
hold: null
hold_until: null
created_at: 2026-12-05T00:11:46.140Z
updated_at: 2026-12-05T01:31:39.849Z
started_at: 2026-12-05T00:39:25.801Z
---
Exact pinned preflight found 45 TS1063 export assignments and 45 TS1316 export-as-namespace declarations in named namespace contexts accepted by at least one reference but refused by Oxc 0.159. Validate each reference independently and reproduce native admission, including quoted/global blocks, nested scopes, declaration filenames, and legitimate top-level forms. Preserve exact frozen member denominators.

## Notes

Draft #388 at be846cc9 mirrors native check_namespace_body_statement independently in TypeScript AST and Oxc ESTree. It qualifies internal namespace export assignment/default/re-export, global namespace exports and external import forms, and preserves local aliases and named exports. Quoted modules and global scopes retain their grammar. 38 focused tests passed including preserved native syntax probes. Both member providers reproduce all 1,647 prior native admission controls in 6,588 projection checks. Independent full source replay preserved 5,863 interface members across 400 originals and 1,483 enum members across 399 originals. Exact run 47456902409 pending.

Draft #388 at 1579581e addresses Review B's two inherited syntax findings. The native Oxc 0.159 probe agrees with both reference projectors on all 8,640 decisions from 2,160 tests and all 6,588 older decisions from 1,647 cases. All 44 focused tests passed. Exact native run 47459502415 is active. A3 remains fixed. Follow-ups fdu-mec6 and fdu-6vu2 cover the newly verified field, generator, abstract member and rest-parameter boundaries.
