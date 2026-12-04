---
type: is
id: is-01m90zewfd4kj5stqpvzddd387
title: Qualify Python class bases linked to imported source classes
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
hold: null
hold_until: null
review: null
created_at: 2026-12-04T16:51:05.324Z
updated_at: 2026-12-04T17:18:36.170Z
started_at: 2026-12-04T16:51:06.782Z
closed_at: 2026-12-04T17:18:36.169Z
close_reason: null
resolution: null
duplicate_of: null
---
Compare simple bases on direct module classes that refer to a uniquely written preceding explicit from-import. Preserve original importer, import and target anchors. Run independent source admissibility and path lookup on the complete pinned FDU, Metabrowser and Pydantic originals. Expose duplicate, opaque and unavailable targets without evaluating project code.

## Notes

Exact #352 head 4f4ae0dd has 23 green hosted checks and both independent reviews clear. All 377 pinned originals, 832 base outcomes, 1,460 eligible class anchors and 36 cross-file links agree. This closes only the direct authored from-import facet.
