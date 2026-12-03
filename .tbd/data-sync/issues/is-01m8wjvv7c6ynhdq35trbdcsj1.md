---
type: is
id: is-01m8wjvv7c6ynhdq35trbdcsj1
title: "PR #229 E1: Resolve graph references against non-entity shadowing bindings"
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8qbdg4t3baejwn1a0g76sem
hold: null
hold_until: null
created_at: 2026-12-02T23:54:00.811Z
updated_at: 2026-12-03T17:54:57.505Z
started_at: 2026-12-03T17:30:33.795Z
---
Track independent Astra finding E1. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/229#issuecomment-7362479480.

## Notes

Draft #268 at b4af07d3 keeps scope, namespace, source anchor and visibility with each pending occurrence until lookup. Astra A found merging same-text uses early can confuse a module class with a generic parameter in the same declaration. The correction tests both bindings and incomplete inner coverage. Production proof remains fdu-7osi and fdu-qkpq. https://github.com/jlevy/fdu/pull/268
