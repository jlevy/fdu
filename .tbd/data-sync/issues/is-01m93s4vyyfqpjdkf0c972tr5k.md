---
type: is
id: is-01m93s4vyyfqpjdkf0c972tr5k
title: Bound TypeScript empty argument diagnostic lookahead at the source offset limit
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m930wkg63a34xzjszmr201y3
hold: null
hold_until: null
created_at: 2026-12-05T18:58:28.956Z
updated_at: 2026-12-05T19:00:34.575Z
started_at: 2026-12-05T19:00:34.573Z
---
Independent review on #448 identified unchecked u32 addition when generating small closing-token candidate spans. The compiler-profile probe permits source lengths through the u32 limit. Before requesting a source slice, stop when the offset calculation overflows. Preserve all valid scoped admission and source refusal behavior. Prove the boundary without creating a multi-gigabyte fixture, then run exact native, corpus, repository and hosted gates.
