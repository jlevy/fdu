---
type: is
id: is-01m8qn1t4ef1cew2hkynkjf3k7
title: "PR #223 B7: U1's verification cannot hold under Q1's decided one-list name rule (Medium)"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qn1684qn1p5wcc0vz11rck
hold: null
hold_until: null
created_at: 2026-12-01T01:56:01.294Z
updated_at: 2026-12-01T01:56:10.556Z
started_at: 2026-12-01T01:56:10.556Z
---
Medium. Plan 2:260-261 says every EntrySelection maps to a filter admitting the same set; EntrySelection intersects terminal suffixes with logical extensions and exact names (query_selection.rs:624-655 at 43c0ae32), which one union list cannot state. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
