---
type: is
id: is-01m8qn1sr4r9re76kg8ce19x07
title: "PR #223 B6: under the decided Q2, A3's descent also pays for the demotion count (Medium)"
kind: bug
status: open
priority: 2
version: 1
labels: []
dependencies: []
parent_id: is-01m8qn1684qn1p5wcc0vz11rck
created_at: 2026-12-01T01:56:00.900Z
updated_at: 2026-12-01T01:56:00.900Z
---
Medium. Plan 1:389-391 and plan 2:514 say ignored-last ranking is free for A3's descent; #235's ignored_demoted counts every ignored file ahead of the page's last row, which the roll-ups cannot answer without visiting them. Q13's worst case (plan 2:1061-1063) omits it. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
