---
type: is
id: is-01m91g2xx6w7xtwkaqr5z8pvdn
title: Qualify authored JavaScript function expression occurrences
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
review: null
created_at: 2026-12-04T21:41:39.365Z
updated_at: 2026-12-04T22:59:55.945Z
started_at: 2026-12-04T21:59:45.773Z
closed_at: 2026-12-04T22:59:55.944Z
close_reason: "Draft #378 exact head 99a28ee7 passed all 23 hosted checks, both Astra rounds and the independent optimization recheck. The four pinned JavaScript cohorts qualify all 10,806 authored function expressions. Public graph activation remains separate."
resolution: null
duplicate_of: null
---
Add an opt-in private occurrence comparison for written JavaScript and JSX function expressions, including anonymous, named, async and generator forms. Keep written name, direct lexical binding and enclosing declaration anchors separate. Treat parser-synthesized functions for methods, getter/setter syntax and arrows as distinct forms. Register unchanged Metabrowser, ESLint, Preact and Node source inventories, controlled positives and exclusions, and exact independent anchors before emitting graph nodes. No public graph behavior or existing scanner performance changes.

## Notes

Draft #378 is at 99a28ee7. Both reviews are posted. The workflow recognizes all new projection and shared admission helper paths. Both providers now reuse the admitted tree without producing discarded arrow records. Full pre/post reference reports match for all 538 Metabrowser originals. Nineteen targeted groups pass. Hosted native replay on the new head is pending.
