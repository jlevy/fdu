---
type: is
id: is-01m8tfg62j246kfxyd2qw961bn
title: "PR #239 C1: Lean '' is one token, but fdu reads its second quote as a literal start"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8tfg3fsdhmdpxrx8axeg733
hold: null
hold_until: null
review: null
created_at: 2026-12-02T04:16:44.112Z
updated_at: 2026-12-02T04:59:44.493Z
started_at: 2026-12-02T04:16:56.256Z
closed_at: 2026-12-02T04:59:44.491Z
close_reason: "fixed in d345e3e0 on #239; both cases failed lean_constructs_partition_as_classified_by_hand before the fix; disposition https://github.com/jlevy/fdu/pull/239#issuecomment-7335427800"
resolution: null
duplicate_of: null
---
Low. crates/fdu-core/src/content/content_code_metrics.rs:819-836 (reference :1704-1711). f '' '"' then -- c counts (2,0,0), Lean (1,1,0); f ''"' then -- c then " counts (2,1,0), Lean (3,0,0). Fix in scan and reference; add both rows to lean_constructs_partition_as_classified_by_hand. PR #239, https://github.com/jlevy/fdu/pull/239#issuecomment-7334420351
