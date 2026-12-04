---
type: is
id: is-01m8zjk715qdyykzt9w2w6bmtc
title: Verify Lean import lines with trailing comments
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
created_at: 2026-12-04T03:47:01.284Z
updated_at: 2026-12-04T08:22:13.516Z
started_at: 2026-12-04T04:18:54.576Z
---
Native Lean 4.36.0 whole-source pass in #302 found same-line comments before four discarded import commits. Add pinned controls for safe trailing line comments and continued observation, keep block/doc comment cases separate, and rescan exactly the same Init/Data corpus with original byte spans.

## Notes

Hosted Lean 4.36.0 native run 47296443918 at 152a7547eec3e19978e3f19ceac87e5082ceb57b confirmed 1,891/2,782 import spans across 508 original files, up 16 with no extra spans. 64 complete header-only sources, 316 additional exact headers, 128 partial headers. No production solver or resolution involved. Final docs-only delta leaves scanner source unchanged.
