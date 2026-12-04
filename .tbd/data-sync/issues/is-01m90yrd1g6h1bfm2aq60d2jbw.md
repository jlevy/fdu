---
type: is
id: is-01m90yrd1g6h1bfm2aq60d2jbw
title: Preserve import boundaries in mixed TypeScript symbols
kind: bug
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m90wkp2v2m7akk6sdk38t4s9
hold: null
hold_until: null
review: null
created_at: 2026-12-04T16:38:48.623Z
updated_at: 2026-12-04T16:44:59.711Z
started_at: 2026-12-04T16:39:10.387Z
closed_at: 2026-12-04T16:44:59.711Z
close_reason: Mixed-import correctness finding fixed, regression confirmed failing before and passing after, and all five original receipts remain byte-identical.
resolution: null
duplicate_of: null
---
Dedicated correctness review of PR #349 at eacd7b190fcda36726268f10572993b67f64c5b8 found that a symbol with both source-import and local-namespace declarations is unavailable mixed_source_bindings at its root, but a later qualified segment is incorrectly admitted as in_file_declaration. Preserve a private import-presence flag and propagate qualified_import_target_out_of_scope to later segments. Add held-out namespace import, named import, and import-equals cases; replay every registered original receipt without changing the public schema or evidence scope. Review supplied by coordinator in chat.

## Notes

Fixed locally in 327c74f946eb75e9aca4ff58e4ca860a1b6278d0 on PR #349 branch, based on eacd7b190fcda36726268f10572993b67f64c5b8. The collector carries a private containsImport flag from mixed source bindings and consumes it before materializing qualified segment records. Later segments now use the existing qualified_import_target_out_of_scope reason. Public schema and scope are unchanged. Held-out namespace import, named import and import-equals controls exercise both one-step and deeper qualified names and assert that the marker does not leak into output. The new test failed before the fix; all seven binding groups plus four inherited alias-reference groups pass. Syntax checks and git diff --check pass. Exact canonical collector replays of tbd (391 files/81 references), Radix (6/48), TypeScript enums (2/1488), TypeScript import-types (3/1), and separate VS Code zero witness (1/0) all pass. Every resulting receipt is byte-identical to its retained original digest: 403 files, 1618 references and 2061 name segments total. Durable evidence under typescript-alias-bindings/mixed-import-fix/summary.json and five sibling receipts. The inherited controls were slow due to external scratch I/O but completed successfully. No build, dependency install or push; coordinator owns review reconfirmation and CI.
