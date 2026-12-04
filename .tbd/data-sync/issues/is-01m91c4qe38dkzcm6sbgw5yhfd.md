---
type: is
id: is-01m91c4qe38dkzcm6sbgw5yhfd
title: Qualify authored TypeScript enum members
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-04T20:32:43.969Z
updated_at: 2026-12-04T21:23:14.436Z
started_at: 2026-12-04T20:35:13.671Z
---
Compare immediate written TypeScript enum member occurrences keyed to their owning enum declaration and ordinal. Retain original byte anchors, name spelling and optional initializer range. Use pinned whole compiler originals and independent TypeScript/Oxc projection and tests for grammar refusals and repeat declarations. Keep evaluated values and merged symbols out of this authored fact projection.

## Notes

Draft #373 (67f301f4) is on formal stack 357. The authored enum member probe and independent references keep owner, ordinal, original member and key ranges and spelling, and optional initializer range. Reference agreement covers 399 pinned originals, including 1,483 compiler members with 1,012 initializers and both zero-member cohorts. Seven enum and 13 inherited interface test groups passed. The current exploratory admission performs a second parse. Hosted native replay and independent reviews are pending. The QA runbook and extraction reference document the scope.

PR #373 head cd1810f7 passed all 23 hosted checks plus two conditional skips. Native original replay qualified 1,483 enum members over 399 TypeScript inputs. Astra correctness found inherited whole-file diagnostic admission cases, now tracked with examples in fdu-g3fy.
