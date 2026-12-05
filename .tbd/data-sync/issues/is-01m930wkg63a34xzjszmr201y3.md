---
type: is
id: is-01m930wkg63a34xzjszmr201y3
title: Qualify non-JSX empty TypeScript type-argument admission
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-05T11:54:32.320Z
updated_at: 2026-12-05T18:34:53.808Z
started_at: 2026-12-05T18:28:14.985Z
---
The frozen TypeScript 5.9.3 syntactic profile admits four retained type-reference and call-context controls with empty type arguments which the native candidate refuses. Keep the resolved JSX spelling exception separate. Compare complete native AST records for type references, calls and new expressions under the pinned compiler, and retain disagreement for any form whose authored entity or ownership differs.

## Notes

Pinned TypeScript 5.9.3 replay expanded to 203 outcome controls. The baseline produced 33 exact projections, 44 matching refusals and 126 false refusals. A scoped native AST-witnessed prototype recovers all 117 empty type-argument cases across 13 non-JSX contexts and retains all 44 original refusals. The nine empty declaration type-parameter cases have a different diagnostic and are tracked separately. Draft publication depends on adversarial controls, exact replay of the registered source corpora, and independent review. Raw baseline, prototype and replay script are retained in the task evidence directory typescript-empty-non-jsx-type-arguments.
