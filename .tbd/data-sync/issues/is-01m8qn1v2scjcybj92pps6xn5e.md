---
type: is
id: is-01m8qn1v2scjcybj92pps6xn5e
title: "PR #223 B9: G12 is ordered after the filter whose spelling it changes (Medium)"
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
created_at: 2026-12-01T01:56:02.264Z
updated_at: 2026-12-01T01:56:10.563Z
started_at: 2026-12-01T01:56:10.563Z
---
Medium. U1's validation (plan 2:231-234), U6's literal prefix (292-295), and literal ancestor components use the portable grammar; G12 at step 10 after U1 at step 4 would change what a stored filter accepts. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
