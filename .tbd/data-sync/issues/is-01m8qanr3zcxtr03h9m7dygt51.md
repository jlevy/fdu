---
type: is
id: is-01m8qanr3zcxtr03h9m7dygt51
title: "PR #223 A4: A7's scope and Item State overstate what #227 delivers (Medium)"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qan6bs7g5b5n6xhaghr22m
hold: null
hold_until: null
created_at: 2026-11-30T22:54:40.255Z
updated_at: 2026-11-30T23:21:19.818Z
started_at: 2026-11-30T22:54:45.937Z
closed_at: 2026-11-30T23:21:19.817Z
close_reason: "Fixed in 452aabe: A7 marked partial (#227 carries three of six fixes); remainder split into fdu-uat2 (glob, ignored passes) and fdu-gz6f (rows only for recent survivors)."
resolution: null
duplicate_of: null
---
Medium. Plan 1 lines 270-285, 459, 486 at ed367083. #227 does not change glob matching (query_glob.rs match_tokens collects a Vec<char> per component) or ignored=exclude's extra passes, and its walk still builds an owned FileRow for every listed entry (query_report.rs 3137-3154 at #227's head). Fix: mark A7 partial and split the remaining bullets into their own beads. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912
