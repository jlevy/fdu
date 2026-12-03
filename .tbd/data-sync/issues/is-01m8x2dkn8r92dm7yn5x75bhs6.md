---
type: is
id: is-01m8x2dkn8r92dm7yn5x75bhs6
title: Compare a bounded TypeScript scanner prototype against oxc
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
created_at: 2026-12-03T04:25:51.527Z
updated_at: 2026-12-03T05:11:22.570Z
started_at: 2026-12-03T04:26:04.818Z
closed_at: 2026-12-03T05:11:22.566Z
close_reason: "Draft #258 on e00d5982 passed hosted CI 47038741383. Five Rust tests and pinned oxc matched 8 TSX cases, rejected 9 corrupted outputs, and handled 14 unsupported or capped cases explicitly. Astra Review C approved. The shared scanner framework and corpus qualification remain tracked separately."
resolution: null
duplicate_of: null
---
Before the framework freezes, compare a standalone scanner prototype to pinned oxc on the shared TSX fixtures. Cover or explicitly report gaps for overloads, UTF-8 spans, generic arrows, JSX text, regex versus division, and nested interpolation. Keep the prototype outside the product runtime and retain the limits and negative tests.

## Notes

Draft #258 at e00d5982 has an independently reviewed bounded TypeScript feasibility probe. Five Rust tests and the pinned oxc comparison on 8 inputs passed, with 9 corrupted outputs rejected and 14 unsupported or capped inputs failing explicitly. Astra Review C closed B1. Hosted CI 47038741383 tracks this exact head. The experiment leaves the framework decision, broader syntax, and corpus qualification in their own beads.
