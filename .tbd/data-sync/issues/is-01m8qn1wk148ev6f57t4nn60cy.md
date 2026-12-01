---
type: is
id: is-01m8qn1wk148ev6f57t4nn60cy
title: "PR #223 B12: drift in G27, G35, and the work-ceiling claim (Low)"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qn1684qn1p5wcc0vz11rck
hold: null
hold_until: null
created_at: 2026-12-01T01:56:03.808Z
updated_at: 2026-12-01T02:13:13.833Z
started_at: 2026-12-01T01:56:10.571Z
closed_at: 2026-12-01T02:13:13.833Z
close_reason: "Fixed in 90afb777 and a3567689 on jlevy/fdu#223 (head a3567689); dispositions: https://github.com/jlevy/fdu/pull/223#issuecomment-7298370067"
resolution: null
duplicate_of: null
---
Low. Ledger:169 cites read.rs:41 (read_with is at :33 at ffe42586); ledger:182 and plan 2:459 say only MAX_WATCH_INTERVAL_SECONDS is exported (MIN_ too; fdu.opened exports none); plan 1:333-335 says 1.5 to 2 times (a subtree-measuring walk is still charged two passes, opened/read.rs:434). PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
