---
type: is
id: is-01m940cnn4m5cpxbx02xqhv94f
title: Preserve returned Python reference errors in compiler QA
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93ywgrv7tvt1px4ae30xfn0
hold: null
hold_until: null
created_at: 2026-12-05T21:05:04.675Z
updated_at: 2026-12-05T22:04:30.967Z
started_at: 2026-12-05T22:04:30.960Z
---
Independent #454 follow-up at b1d153f1 found that the declaration reference returns a projection or AST RecursionError instead of raising. The combined audit can hide it behind a compiler refusal or classify it as a projection mismatch. Preserve the raw reference failure and mark combined unavailable regardless of compiler outcome. Two real compiler control variants now pass locally, along with eight focused tests. Evidence review-454-astra/followup-b1d153f1 and python-compiler-admission-qa. Keep current exact PR pins until review publication.
