---
type: is
id: is-01m92xdpj8y481ex102cq0qhce
title: Investigate intermittent macOS opened allocation-slope failure
kind: bug
status: open
priority: 2
version: 1
labels: []
dependencies: []
parent_id: is-01m32f649ymyw0htpyrs3b1rhw
created_at: 2026-12-05T10:53:58.215Z
updated_at: 2026-12-05T10:53:58.215Z
---
On macOS/APFS, the unchanged detached_performance_invariants binary reported opened allocation growth of 52,663 for 2,080 added entries against 52,000, during a full gate. The identical executable passed five immediate isolated retries. Preserve this as a candidate nondeterministic measurement issue, reproduce with exact source and host state, and quantify allocator/walker scheduling before changing the ceiling.
