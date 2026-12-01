---
type: is
id: is-01m8q21tt18ec7s67ehmh547db
title: extensions view level (raw, logical, canonical); maintained keys by measurement, decided as Q15
kind: task
status: open
priority: 2
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:59.040Z
updated_at: 2026-12-01T23:02:35.656Z
started_at: 2026-12-01T02:10:36.219Z
---
Plan B U4, decided 2026-12-01 as Q15 (as recommended): ship the view level now; maintain canonical keys, and logical keys only if their measured cardinality is bounded. The extensions view gains level: raw | logical | canonical (raw default; --extension-level; a Python field), answered by the walk first. Maintaining canonical keys is bounded by the registry; logical keys (kind id plus logical extension) only if measured cardinality on real trees bounds them. Corresponds to jlevy/fdu#215 F10. Extends ViewSpec after the public-types step (fdu-o7xt).

## Notes

2026-12-01, Q24 (decided by the maintainer on review A of jlevy/metabrowser#1003, https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255): U4's view level (raw | logical | canonical, answered by the walk) moves into Must Land Before an Embedder Integration Is Rebuilt (step 13), so P2. Maintaining keys stays a cost item and can follow, per Q15. Need verified against Metabrowser at f5cc74682: its navigation tallies the logical (extensions) and canonical (canonical_extensions) levels and is read at shell startup by the root /api/tree (server.py:3326-3341), /api/index/meta, and /api/capabilities (events_route.py:1049-1064, 1591); its filter matches logical extensions, so raw rows would disagree with it. Recorded on jlevy/fdu#223 at 48825b68.
