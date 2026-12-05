---
type: is
id: is-01m930wkg63a34xzjszmr201y3
title: Qualify non-JSX empty TypeScript type-argument admission
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-05T11:54:32.320Z
updated_at: 2026-12-05T18:28:14.987Z
started_at: 2026-12-05T18:28:14.985Z
---
The frozen TypeScript 5.9.3 syntactic profile admits four retained type-reference and call-context controls with empty type arguments which the native candidate refuses. Keep the resolved JSX spelling exception separate. Compare complete native AST records for type references, calls and new expressions under the pinned compiler, and retain disagreement for any form whose authored entity or ownership differs.
