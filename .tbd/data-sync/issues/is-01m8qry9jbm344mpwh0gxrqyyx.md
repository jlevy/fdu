---
type: is
id: is-01m8qry9jbm344mpwh0gxrqyyx
title: "PR #235 E1: bounded recent builds every row twice"
kind: bug
status: closed
priority: 1
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qry7ew5vh6xb49spfayavb
hold: null
hold_until: null
created_at: 2026-12-01T03:04:00.330Z
updated_at: 2026-12-01T04:00:44.041Z
started_at: 2026-12-01T03:04:11.440Z
closed_at: 2026-12-01T04:00:44.041Z
close_reason: "Fixed in 0cf3a8ad (PR #235 E1): rows built once; Recent held to Largest's allocation bound (2,064 vs 4,114). Reply: https://github.com/jlevy/fdu/pull/235#issuecomment-7300272308"
resolution: null
duplicate_of: null
---
High. query_report.rs:4315-4342, 4444, 2262-2269; add Recent to query_allocations.rs guard. Review: https://github.com/jlevy/fdu/pull/235#issuecomment-7299157528
