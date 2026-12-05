---
type: is
id: is-01m921w939h257fbd2xjhgrffj
title: Qualify native TypeScript class index signature grammar
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m91x82yak142kvm2qxvrecee
hold: null
hold_until: null
created_at: 2026-12-05T02:52:35.816Z
updated_at: 2026-12-05T03:38:20.419Z
started_at: 2026-12-05T02:56:23.700Z
---
PR #400 Review A2 found 59 inherited class index signature admission discrepancies among 195 cases. Match the native class-specific count, accessibility, member modifiers, optionality, rest, and initializer rules while preserving readonly/static forms and ordinary keyword names. Keep independently observed lexical refusals outside this fix and record them under fdu-koba or fdu-fxsj. Review A1 introduced list-rule loss is fixed separately at 0d669da3.

## Notes

Draft #404 0174eca4 scopes inherited A2 fixes. Author replay exact all 195 original cases/780 decisions and restores all 59 inherited differences while preserving A1 fixes and accepted controls. Expanded class and prior matrices yield 14,392 inputs/57,568 decisions and retain genuine raw parser refusals by family. Root 94 tests passed on the stacked head with aligned-only test pending hosted package. Review and exact CI open.

Exact #404 native run 47470372110 passed and archive 15912032988 verified against build merge parent 0174eca4. Astra senior A had zero findings (PR #404 comment 7430727398). The 59 inherited rule discrepancies are corrected on the draft. Preserve four raw compiler index-keyword refusals separately under fdu-koba; broader admitted grammar is still under review.
