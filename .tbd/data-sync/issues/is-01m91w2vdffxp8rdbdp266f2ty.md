---
type: is
id: is-01m91w2vdffxp8rdbdp266f2ty
title: Qualify TypeScript ambient class fields and generators
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m91rnsjxr31dab6g6wgwpejt
hold: null
hold_until: null
review: null
created_at: 2026-12-05T01:11:19.725Z
updated_at: 2026-12-05T01:49:11.363Z
started_at: 2026-12-05T01:12:23.804Z
closed_at: 2026-12-05T01:49:11.362Z
close_reason: "Exact PR #388 head 672b5c2a passed all 23 hosted checks. Native artifact 15908171770 verifies ordered 400 interface and 399 enum originals. B1/B2 and staged field/generator controls pass. Review C confirms no introduced regression; remaining distinct syntax is fdu-l12i."
resolution: null
duplicate_of: null
---
Pinned Oxc 0.159 refuses selected initializers on ambient class fields (TS1039) and generator declarations and expressions (TS1221 and related TS1222) that both member comparators currently admit. Independently mirror the native rules and ordering with positive and refused source and filename controls. Replay the archived admission matrices and complete pinned member corpora. These gaps are separate from Review B initializers and implementations already fixed in draft #388.

## Notes

Local successor 2aedbb25 adds ambient TS1039 field initializers and TS1221/TS1222 generator checks, retaining ordinary bodies and valid auto-accessor controls. 47 focused tests passed with the native probe. All 15,228 admission decisions from the two older matrices agree. Expanded 2,688-case matrix has 76 remaining abstract-member cases isolated to the TypeScript reference, separately tracked in fdu-6vu2. Exact atomically stacked delivery waits for the currently running hosted receipts.
