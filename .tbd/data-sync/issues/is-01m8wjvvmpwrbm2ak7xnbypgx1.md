---
type: is
id: is-01m8wjvvmpwrbm2ak7xnbypgx1
title: "PR #229 E2: Preserve incomplete target knowledge in relation outcomes"
kind: task
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8qbdg4t3baejwn1a0g76sem
hold: null
hold_until: null
review: null
created_at: 2026-12-02T23:54:01.237Z
updated_at: 2026-12-03T18:15:34.040Z
started_at: 2026-12-03T17:30:33.803Z
closed_at: 2026-12-03T18:15:34.039Z
close_reason: "Incomplete-evidence design in #268 at b4af07d3 distinguishes known omissions, input coverage, and work exhaustion. Astra Review B approved; all 21 hosted CI jobs passed (47167976223). Production linker and final wire validation remain later. https://github.com/jlevy/fdu/pull/268#issuecomment-7387423116"
resolution: null
duplicate_of: null
---
Track independent Astra finding E2. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/229#issuecomment-7362479480.

## Notes

Draft #268 at b4af07d3 separates incomplete inventory, configuration, bindings and identity from work exhaustion. Omitted payload can carry a proven target key. Production lookup and exact wire validation remain downstream. https://github.com/jlevy/fdu/pull/268
