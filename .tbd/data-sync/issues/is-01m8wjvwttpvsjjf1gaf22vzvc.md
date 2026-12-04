---
type: is
id: is-01m8wjvwttpvsjjf1gaf22vzvc
title: "PR #229 E5: Resolve Rust imports using library names and dependency aliases"
kind: task
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8qmzzmx32305jyrv2spz2m6
parent_id: is-01m8qbdg4t3baejwn1a0g76sem
hold: null
hold_until: null
review: null
created_at: 2026-12-02T23:54:02.458Z
updated_at: 2026-12-04T12:36:49.127Z
started_at: 2026-12-04T12:02:49.919Z
closed_at: 2026-12-04T12:36:49.126Z
close_reason: "Reviewed bounded Rust dependency-name design and compiler oracle are complete in PR #317 at 90aae4e1, with all hosted checks green. Production resolver and target completeness replay remain under fdu-qkpq."
resolution: null
duplicate_of: null
---
Track independent Astra finding E5. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/229#issuecomment-7362479480.

## Notes

Draft #317 at 90aae4e1 revises the source-visible Rust dependency map and adds the native Cargo oracle. Astra approved the final pin after both issues were repaired: target and build directories are both isolated, and Rust-importability is established independently of a library's source path. Four positive dependency cases and cdylib/staticlib E0432 controls pass. An independent probe also confirmed Cargo normalize-name collisions and verified the ambient paths stay untouched. This closes the design evidence after hosted checks; the production resolver and partial-input comparisons remain in fdu-qkpq.
