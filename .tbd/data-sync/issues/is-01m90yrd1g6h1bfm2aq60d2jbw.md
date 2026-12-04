---
type: is
id: is-01m90yrd1g6h1bfm2aq60d2jbw
title: Preserve import boundaries in mixed TypeScript symbols
kind: bug
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m90wkp2v2m7akk6sdk38t4s9
hold: null
hold_until: null
created_at: 2026-12-04T16:38:48.623Z
updated_at: 2026-12-04T16:39:10.388Z
started_at: 2026-12-04T16:39:10.387Z
---
Dedicated correctness review of PR #349 at eacd7b190fcda36726268f10572993b67f64c5b8 found that a symbol with both source-import and local-namespace declarations is unavailable mixed_source_bindings at its root, but a later qualified segment is incorrectly admitted as in_file_declaration. Preserve a private import-presence flag and propagate qualified_import_target_out_of_scope to later segments. Add held-out namespace import, named import, and import-equals cases; replay every registered original receipt without changing the public schema or evidence scope. Review supplied by coordinator in chat.
