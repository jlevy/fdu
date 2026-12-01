---
type: is
id: is-01m8qn1tk6yxy7y4fej5s4xphs
title: "PR #223 B8: the ledger baseline sets the old provider as the target, against the recorded rule (Medium)"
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
created_at: 2026-12-01T01:56:01.766Z
updated_at: 2026-12-01T01:56:10.560Z
started_at: 2026-12-01T01:56:10.560Z
---
Medium. Ledger:72-73 says the Python provider is the behavior a rebuilt integration has to match; the recorded rule (plan 2:975-979) is to choose the best design wherever it comes from. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
