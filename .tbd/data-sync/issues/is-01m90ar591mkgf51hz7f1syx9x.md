---
type: is
id: is-01m90ar591mkgf51hz7f1syx9x
title: Measure in-process parser and projection cost on the exact corpora
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041rg2sx73ekzwac6fx577
hold: null
hold_until: null
created_at: 2026-12-04T10:49:09.152Z
updated_at: 2026-12-04T11:17:59.882Z
started_at: 2026-12-04T10:52:44.638Z
---
Alternate preloaded parse-only and parse-plus-structure arms with independently qualified facts, retaining per-pair time, per-file corpus identity, native parser resource probes, peak process RSS and outcome. This supplies the parser cost denominator; production timing and recoverable depth/worker/range limits have separate acceptance.

## Notes

Draft #310 measures paired in-process parser and projection work with identical preloaded registered bytes. Independent Astra review verified source checksum binding, per-file count controls and aligned timer boundaries. Final probes passed 19 tests and exact qualification. Four local five-pair busy-host smoke receipts completed. No production throughput or noninferiority decision is made from these smoke measurements.
