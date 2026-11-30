---
type: is
id: is-01m8q9zjaasff5xqvhw7vsv0ef
title: "PR #225 B2: PR text misstates the base per-row allocation cost"
kind: bug
status: open
priority: 3
version: 1
labels: []
dependencies: []
parent_id: is-01m8q9z2ptjeyeknr4c6asnajb
created_at: 2026-11-30T22:42:33.418Z
updated_at: 2026-11-30T22:42:33.418Z
---
Low. PR body Tests section says 3 per row on layer 1 and about 6 before the assertion was removed; the test measured on base 08acaf37 gives 896 allocations and 256 reallocations for 128 rows (7 and 2 per row). Review: https://github.com/jlevy/fdu/pull/225#issuecomment-7293861389
