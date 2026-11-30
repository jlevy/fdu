---
type: is
id: is-01m8q9zjpf73vhj9ccr0te4d8q
title: "PR #225 B3: folding-buffer comment says 255 bytes holds every filename"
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
created_at: 2026-11-30T22:42:33.806Z
updated_at: 2026-11-30T23:39:28.129Z
started_at: 2026-11-30T22:43:28.261Z
closed_at: 2026-11-30T23:39:28.129Z
close_reason: "Fixed in a04409cb: comment says the buffer holds names of at most 255 bytes and longer ones are folded in a copy; description matches. Reply https://github.com/jlevy/fdu/pull/225#issuecomment-7295375070"
resolution: null
duplicate_of: null
---
Low. crates/fdu-core/src/classify.rs:693-694 and the PR body: an NTFS name can be 255 UTF-16 units, up to 765 UTF-8 bytes; the code falls back to an allocating fold correctly. Review: https://github.com/jlevy/fdu/pull/225#issuecomment-7293861389
