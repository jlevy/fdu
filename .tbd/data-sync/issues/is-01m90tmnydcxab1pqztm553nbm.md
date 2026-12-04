---
type: is
id: is-01m90tmnydcxab1pqztm553nbm
title: Qualify written references in TypeScript type-alias RHS
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-04T15:26:52.354Z
updated_at: 2026-12-04T15:27:16.199Z
started_at: 2026-12-04T15:27:16.198Z
---
Compare TypeScript 5.9.3 and Oxc 0.95.0 TypeReference occurrences in named alias right-hand sides across pinned tbd and TSX originals. Preserve alias owner, occurrence and qualified-name byte ranges, written generic argument envelope and argument items. Account explicitly for typeof and import-type carrier exclusions and unresolved local generic uses. Keep whole-file admission, byte identity and held-out labelled controls visible.
