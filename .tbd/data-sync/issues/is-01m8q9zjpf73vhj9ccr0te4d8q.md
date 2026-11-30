---
type: is
id: is-01m8q9zjpf73vhj9ccr0te4d8q
title: "PR #225 B3: folding-buffer comment says 255 bytes holds every filename"
kind: bug
status: in_progress
priority: 3
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q9z2ptjeyeknr4c6asnajb
hold: null
hold_until: null
created_at: 2026-11-30T22:42:33.806Z
updated_at: 2026-11-30T22:43:28.261Z
started_at: 2026-11-30T22:43:28.261Z
---
Low. crates/fdu-core/src/classify.rs:693-694 and the PR body: an NTFS name can be 255 UTF-16 units, up to 765 UTF-8 bytes; the code falls back to an allocating fold correctly. Review: https://github.com/jlevy/fdu/pull/225#issuecomment-7293861389
