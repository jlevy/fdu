---
type: is
id: is-01m90v5sk0nvpddzr5aka56xs2
title: Qualify CommonJS lexical references through the Node wrapper contract
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m90swrghnyrs209f95c4hhtn
hold: null
hold_until: null
review: null
created_at: 2026-12-04T15:36:13.151Z
updated_at: 2026-12-04T16:08:28.798Z
started_at: 2026-12-04T15:36:39.122Z
closed_at: 2026-12-04T16:08:28.797Z
close_reason: null
resolution: null
duplicate_of: null
---
Establish independent compiler evidence for binding identity of written require calls. Bind each exact source anchor to a virtual CommonJS wrapper’s parameter symbol, another declared binding, or unavailable compiler evidence. Exercise real lexical shadowing, function default scopes, destructuring, var redeclarations, assignment and with. A wrapper symbol alone does not establish the runtime value or a module target.
