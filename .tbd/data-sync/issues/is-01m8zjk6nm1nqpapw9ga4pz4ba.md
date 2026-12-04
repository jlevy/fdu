---
type: is
id: is-01m8zjk6nm1nqpapw9ga4pz4ba
title: Extend Python declaration coverage at frequent parameter header stops
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041mvsdka6k0gpw8tbg00c
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
created_at: 2026-12-04T03:47:00.914Z
updated_at: 2026-12-04T09:23:36.475Z
started_at: 2026-12-04T08:52:06.505Z
---
Whole-source pass in #302 found 131 first stops at a bare keyword-only separator, 66 simple default literals, 46 ellipses, and 26 variadic parameter markers across pinned FDU and Metabrowser. Pin CPython byte-span controls, then extend supported syntax in bounded increments and rerun both exact corpora with full denominators. Keep false facts at zero and verify results across chunk schedules.

## Notes

Current draft head 36a22da5, tested as stack merge b4fd828f in hosted run 47305149036, matched 5,335/9,646 declarations in the original 450 files. 4,311 missing, 0 false or mismatched, 296 complete. Source manifests are unchanged. The strict projection remains below target.
