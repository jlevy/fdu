---
type: is
id: is-01m93qv25k78nzz5tnn7kpcqcc
title: Qualify empty TypeScript declaration type-parameter admission
kind: bug
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:35:39.055Z
updated_at: 2026-12-05T21:32:26.954Z
started_at: 2026-12-05T19:06:07.531Z
closed_at: 2026-12-05T21:32:26.953Z
close_reason: "Scoped TypeScript compiler-profile QA and admission repair published in draft #450 at 4a96c50ce8d553f4e7106216dc22d479c91c6fd4. Exact local make check, CI 47568743513, native corpus 47568743707 and independent D/E/F passed. 622 registered originals matched 606 exact and 16 joint refusals, with original B1/B2 and retained positives confirmed. Marked disposition https://github.com/jlevy/fdu/pull/450#issuecomment-7445729796. Class role, U+200B, ambient bodies, bare generators and release parity remain separately tracked."
resolution: null
duplicate_of: null
---
Pinned TypeScript 5.9.3 admits nine empty function declaration type-parameter controls that native SWC Next refuses. Reproduce the distinct declaration diagnostic and AST witness separately from type arguments (fdu-lkpz). Cover functions, classes, interfaces, aliases, signatures, arrows and TSX grammar ambiguities before establishing scope. Require exact pinned reference records and outcomes and no widening of malformed controls. Preserve file admission and graph owner/range records. Baseline evidence is typescript-empty-non-jsx-type-arguments/baseline.json, context emptyTypeParameterControl.

## Notes

Published #450 at a7f68c695 with 445 newly exact outputs in the retained 1,138-case receipt. Fresh independent composition reveals 43 compiler-refused sources crossing to apparent projection after the change, in both native modes. These exercise 41 contextual computed keys tracked in fdu-01f8 and two bare TSX-arrow controls tracked in fdu-eg8k. The previously recorded tests retain their exact denominators; the PR stays draft pending both composition root causes and grafted whole-file controls. Raw evidence: typescript-empty-declaration-implementation/composition-450/summary-v2.json. Full local and hosted gates also remain open.
