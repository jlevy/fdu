---
type: is
id: is-01m8qn1rhqeakhs9znm4fqrzpn
title: "PR #223 B3: Q3 covers three structs; the plans extend eleven exhaustive public types and no step implements it (High)"
kind: bug
status: closed
priority: 1
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qn1684qn1p5wcc0vz11rck
hold: null
hold_until: null
created_at: 2026-12-01T01:55:59.671Z
updated_at: 2026-12-01T02:13:13.823Z
started_at: 2026-12-01T01:56:10.546Z
closed_at: 2026-12-01T02:13:13.823Z
close_reason: "Fixed in 90afb777 and a3567689 on jlevy/fdu#223 (head a3567689); dispositions: https://github.com/jlevy/fdu/pull/223#issuecomment-7298370067"
resolution: null
duplicate_of: null
---
High. Plan 2 Q3 (1003-1012) and Rollout (891-896) name ChangeRequest, ReportRequest, RollUpSummary, Lookup; the plans also extend ReadProjection::Lookup and ::Continue, RowShape, EntryValue, FileRow, TreeNode, Impact, the one-shot Selection, and Section::Files (#235). No Recommended Order step applies the decision; Why This Order (965-966) is stale. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
