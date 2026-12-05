---
type: is
id: is-01m93s4vyyfqpjdkf0c972tr5k
title: Bound TypeScript empty argument diagnostic lookahead at the source offset limit
kind: bug
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m930wkg63a34xzjszmr201y3
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:58:28.956Z
updated_at: 2026-12-05T20:10:25.509Z
started_at: 2026-12-05T19:00:34.573Z
closed_at: 2026-12-05T20:10:25.507Z
close_reason: "Exact #448 755aec2e full make check, CI, native corpus and Astra follow-up D passed. C1 disposition: https://github.com/jlevy/fdu/pull/448#issuecomment-7444590766"
resolution: null
duplicate_of: null
---
Independent review on #448 identified unchecked u32 addition when generating small closing-token candidate spans. The compiler-profile probe permits source lengths through the u32 limit. Before requesting a source slice, stop when the offset calculation overflows. Preserve all valid scoped admission and source refusal behavior. Prove the boundary without creating a multi-gigabyte fixture, then run exact native, corpus, repository and hosted gates.

## Notes

Fix for the published #448 C1 is now on the draft at 755aec2e385989475aea5a7a25b087ff5ea5edae. Small ordinary and maximum offset controls pass, together with 63 native tests, 10 exact Node tests and the 203-case TypeScript matrix. Full original-source replay, repository make check, hosted gates and exact independent follow-up D remain in progress. The guide is repinned; publish the marked disposition at verified head before closure.
