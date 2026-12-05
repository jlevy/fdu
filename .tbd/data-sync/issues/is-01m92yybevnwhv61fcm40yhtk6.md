---
type: is
id: is-01m92yybevnwhv61fcm40yhtk6
title: Keep fixed-size duplicate verification on the fast byte comparison path
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m92tra0e48smsvfrrpqaxw5j
review: null
created_at: 2026-12-05T11:20:32.474Z
updated_at: 2026-12-05T17:47:09.683Z
closed_at: 2026-12-05T17:47:09.683Z
close_reason: "All four findings were independently verified and given marked fixed dispositions on PR #441 at db10c7ed. Full local make check and all 23 applicable hosted checks passed."
resolution: null
duplicate_of: null
---
PR #441 Review B1 at 035a7cb7. bytes-to-memoryview equality uses about fourteen times more process CPU than bounded bytes-to-bytes comparison on 8 MiB and 32 MiB controls. Compare two byte strings while retaining the 128 KiB chunks, exact decompressed equality and corruption checks. https://github.com/jlevy/fdu/pull/441#issuecomment-7437102167
