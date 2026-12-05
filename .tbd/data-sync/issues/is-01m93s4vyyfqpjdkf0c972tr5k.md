---
type: is
id: is-01m93s4vyyfqpjdkf0c972tr5k
title: Bound TypeScript empty argument diagnostic lookahead at the source offset limit
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m930wkg63a34xzjszmr201y3
hold: null
hold_until: null
created_at: 2026-12-05T18:58:28.956Z
updated_at: 2026-12-05T19:00:40.176Z
started_at: 2026-12-05T19:00:34.573Z
---
Independent review on #448 identified unchecked u32 addition when generating small closing-token candidate spans. The compiler-profile probe permits source lengths through the u32 limit. Before requesting a source slice, stop when the offset calculation overflows. Preserve all valid scoped admission and source refusal behavior. Prove the boundary without creating a multi-gigabyte fixture, then run exact native, corpus, repository and hosted gates.

## Notes

Exact #448 security review C1 at 16d59bef is published at https://github.com/jlevy/fdu/pull/448#issuecomment-7443615173. The checked-add repair is committed as 755aec2e385989475aea5a7a25b087ff5ea5edae in the detached external repair worktree. Independent and author Rust controls confirmed the offset boundary without a multi-gigabyte parse. Ordinary and maximum-offset guard controls pass. Focused native and projection reruns, exact publication, guide pin refresh and independent disposition remain pending.
