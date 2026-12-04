---
type: is
id: is-01m91j4y1ec0m12wzevj700dqz
title: Qualify SWC Next as an independent JavaScript and TypeScript speed challenger
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-04T22:17:42.181Z
updated_at: 2026-12-04T22:40:51.494Z
started_at: 2026-12-04T22:40:47.223Z
---
Use the SWC Next 0.7.0 upstream speed result as a reason to test on FDU originals, not as FDU evidence. Pin a reviewed version outside the engine. Qualify separate JS/JSX and TS/TSX/declaration cohorts against exact name, kind, ordered UTF-8 range, owner, and refusal records before timing. Separate native AST lifetime, lazy Node decoding, admission, and output projections. Compare against the exact Oxc data and preserve raw pairs.

## Notes

Reviewed candidate pin: SWC Next v0.7.0, released 2026-11-16, source commit f34d2b07073935432d68ffc04b066c39fc4f2196. The November 17 Oxc sweep is commit 9dc757153c416f39b6350ce68b44a0f26bcee287. It pins allocator, AST and parser at 0.7.0, with swc_next_ecma_parser checksum 626309b3c4f6147ff57ce04b3965013283eef35475769b2e865b3f9a9b90febb. Try the separate benchmark workspace first using the public Parser and AST traversal; production has no dependency on this comparison. Match toolchain, allocator, dialects, AST destruction and output timing boundary. Qualify the complete named entity records through the same worker protocol independently of the in-process parser-only timer. The direct pin clears the 14-day cool-off; the complete lock, provenance checks and executable benchmark remain open.
