---
type: is
id: is-01m930wkg63a34xzjszmr201y3
title: Qualify non-JSX empty TypeScript type-argument admission
kind: bug
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
child_order_hints:
  - is-01m93s4vyyfqpjdkf0c972tr5k
hold: null
hold_until: null
review: null
created_at: 2026-12-05T11:54:32.320Z
updated_at: 2026-12-05T20:10:25.521Z
started_at: 2026-12-05T18:28:14.985Z
closed_at: 2026-12-05T20:10:25.521Z
close_reason: "Exact #448 755aec2e full make check, CI, native corpus and Astra follow-up D passed. C1 disposition: https://github.com/jlevy/fdu/pull/448#issuecomment-7444590766"
resolution: null
duplicate_of: null
---
The frozen TypeScript 5.9.3 syntactic profile admits four retained type-reference and call-context controls with empty type arguments which the native candidate refuses. Keep the resolved JSX spelling exception separate. Compare complete native AST records for type references, calls and new expressions under the pinned compiler, and retain disagreement for any form whose authored entity or ownership differs.

## Notes

Published as formal draft FDU #448 at 16d59befa9a85a6617840efab9515925dac1b2d6 over #447. The 203-case TypeScript 5.9.3 replay restores 117 empty argument cases and preserves 44 refusals; nine distinct declaration type-parameter cases remain open under fdu-7t7x. Independent controls also found valid combined closing tokens >=, >>= and >>>= and JSX text starting with equals, now covered. After consolidating the redundant JSX visitor, 63 native tests, 41 Node tests, Clippy, all 622 registered TS/TSX originals, the 409 strict controls, and exact exit/stdout/stderr across 945 JavaScript originals in two modes pass. Full make check and exact hosted/independent review remain pending. Evidence: typescript-empty-non-jsx-type-arguments on ext3.
