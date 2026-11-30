---
type: is
id: is-01m8q9zjaasff5xqvhw7vsv0ef
title: "PR #225 B2: PR text misstates the base per-row allocation cost"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q9z2ptjeyeknr4c6asnajb
hold: null
hold_until: null
created_at: 2026-11-30T22:42:33.418Z
updated_at: 2026-11-30T23:39:27.802Z
started_at: 2026-11-30T22:43:27.934Z
closed_at: 2026-11-30T23:39:27.802Z
close_reason: "Fixed in the #225 description: measured slope 896 allocations and 256 reallocations for 128 rows on 08acaf37 (7 and 2 per row, debug build with layer 1's assertion). Reply https://github.com/jlevy/fdu/pull/225#issuecomment-7295375070"
resolution: null
duplicate_of: null
---
Low. PR body Tests section says 3 per row on layer 1 and about 6 before the assertion was removed; the test measured on base 08acaf37 gives 896 allocations and 256 reallocations for 128 rows (7 and 2 per row). Review: https://github.com/jlevy/fdu/pull/225#issuecomment-7293861389
