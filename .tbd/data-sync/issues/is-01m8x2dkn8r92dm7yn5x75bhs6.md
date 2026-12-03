---
type: is
id: is-01m8x2dkn8r92dm7yn5x75bhs6
title: Compare a bounded TypeScript scanner prototype against oxc
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8qbdg4t3baejwn1a0g76sem
hold: null
hold_until: null
created_at: 2026-12-03T04:25:51.527Z
updated_at: 2026-12-03T04:26:08.971Z
started_at: 2026-12-03T04:26:04.818Z
---
Before the framework freezes, compare a standalone scanner prototype to pinned oxc on the shared TSX fixtures. Cover or explicitly report gaps for overloads, UTF-8 spans, generic arrows, JSX text, regex versus division, and nested interpolation. Keep the prototype outside the product runtime and retain the limits and negative tests.
