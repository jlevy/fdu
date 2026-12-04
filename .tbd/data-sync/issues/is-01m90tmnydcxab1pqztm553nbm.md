---
type: is
id: is-01m90tmnydcxab1pqztm553nbm
title: Qualify written references in TypeScript type-alias RHS
kind: task
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
child_order_hints:
  - is-01m90wkp2v2m7akk6sdk38t4s9
hold: null
hold_until: null
review: null
created_at: 2026-12-04T15:26:52.354Z
updated_at: 2026-12-04T16:08:34.229Z
started_at: 2026-12-04T15:27:16.198Z
closed_at: 2026-12-04T16:08:34.228Z
close_reason: null
resolution: null
duplicate_of: null
---
Compare TypeScript 5.9.3 and Oxc 0.95.0 TypeReference occurrences in named alias right-hand sides across pinned tbd and TSX originals. Preserve alias owner, occurrence and qualified-name byte ranges, written generic argument envelope and argument items. Account explicitly for typeof and import-type carrier exclusions and unresolved local generic uses. Keep whole-file admission, byte identity and held-out labelled controls visible.

## Notes

Proof 335cfd6a and hosted wiring 24a27db0. Local replays count 1,618 written TypeReference occurrences in 402 original files, with 443 qualified names, 146 argument envelopes, 165 top-level items, and zero disagreements. A separate VS Code original is expected to have zero alias references. Original compiler test blobs witness two import and two typeof-import carriers; their targets use separate scope. Node controls, manifest checks, and real hosted dialect rehearsal passed. Await independent review and GitHub CI before closing.
