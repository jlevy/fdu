---
type: is
id: is-01m96ayvybcfrpzspedczv70ck
title: Keep graph staging names bounded for valid long destinations
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
hold: null
hold_until: null
created_at: 2026-12-06T18:48:15.562Z
updated_at: 2026-12-06T18:48:25.300Z
started_at: 2026-12-06T18:48:17.300Z
---
Review E1 (https://github.com/jlevy/fdu/pull/434#issuecomment-7462787337) confirmed that valid 230–255 character graph destination basenames fail on a filesystem with NAME_MAX 255 because the private sibling appends suffixes to the full basename. Give new graph outputs a bounded private sibling name, preserve same-parent atomic no-replace publication, and verify cleanup and successful replay through the public writer. Validate and independently review the exact forward PR.
