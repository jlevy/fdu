---
type: is
id: is-01m8q21tt18ec7s67ehmh547db
title: extensions view level (raw, logical, canonical); maintained keys by measurement, decided as Q15
kind: task
status: in_progress
priority: 2
version: 20
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mb3tesn2q957p4tq30z4fnck
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:59.040Z
updated_at: 2026-12-31T01:27:51.887Z
started_at: 2026-12-01T02:10:36.219Z
---
Plan B U4, decided 2026-12-01 as Q15 (as recommended): ship the view level now; maintain canonical keys, and logical keys only if their measured cardinality is bounded. The extensions view gains level: raw | logical | canonical (raw default; --extension-level; a Python field), answered by the walk first. Maintaining canonical keys is bounded by the registry; logical keys (kind id plus logical extension) only if measured cardinality on real trees bounds them. Corresponds to jlevy/fdu#215 F10. Extends ViewSpec after the public-types step (fdu-o7xt).

## Notes

2026-12-01 (#242 review A4): ExtensionLevel lives on Selection (additive on #[non_exhaustive] Selection), reported on Section::Extensions, not as a field on unit variant ViewSpec::Extensions.

2026-12-02 (maintainer confirmation on Q24/Q15): View level (walk-answered Raw/Logical/Canonical) ships in the embedder gate; maintained canonical/logical keys follow as a measured Track C cost item.

2026-12-30 (#516 Track A 2.4): Cleared stale delegate claude-code@vm. Unblocked (fdu-o7xt shipped in 0.7.0). Verified on v0.8.1: ViewSpec::Extensions still aggregates raw terminal extensions only. Ship ExtensionLevel on Selection, CLI --extension-level, Python, and Section::Extensions in 0.9.0 (fdu.report/15).
