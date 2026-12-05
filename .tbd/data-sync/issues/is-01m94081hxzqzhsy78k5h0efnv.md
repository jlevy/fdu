---
type: is
id: is-01m94081hxzqzhsy78k5h0efnv
title: "PR #454 A1: Keep per-file evidence on Python reference extraction failure"
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m93ywgrv7tvt1px4ae30xfn0
created_at: 2026-12-05T21:02:33.020Z
updated_at: 2026-12-05T21:02:33.020Z
---
The first QA comparator aborts on a compiler-accepted 2,017-byte expression whose AST alias traversal raises RecursionError. The native projection accepts and emits its alias. Preserve the independent compiler/encoding/candidate decisions, mark the raw reference path unavailable, and finish surrounding rows without changing the legacy comparator. Fixed at 3e413f16 as part of published b1d153f1; actual three-file Git replay proved before/failure/after and seven controls pass. Await exact independent follow-up. Review https://github.com/jlevy/fdu/pull/454#issuecomment-7445263374.
