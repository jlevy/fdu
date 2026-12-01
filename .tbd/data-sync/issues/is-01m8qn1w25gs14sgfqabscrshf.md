---
type: is
id: is-01m8qn1w25gs14sgfqabscrshf
title: "PR #223 B11: G14 departs from #215 decision 8 without saying so (Low)"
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
created_at: 2026-12-01T01:56:03.269Z
updated_at: 2026-12-01T02:13:13.832Z
started_at: 2026-12-01T01:56:10.569Z
closed_at: 2026-12-01T02:13:13.832Z
close_reason: "Fixed in 90afb777 and a3567689 on jlevy/fdu#223 (head a3567689); dispositions: https://github.com/jlevy/fdu/pull/223#issuecomment-7298370067"
resolution: null
duplicate_of: null
---
Low. Plan 2:625-629: decision 8 has the caller supply each ancestor .gitignore's text and watch it; G14 has fdu read the files under a caller-named base. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
