---
type: is
id: is-01m8q21tt18ec7s67ehmh547db
title: extensions view level (raw, logical, canonical); maintained keys by measurement, decided as Q15
kind: task
status: open
priority: 2
version: 12
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:59.040Z
updated_at: 2026-12-02T00:35:58.978Z
started_at: 2026-12-01T02:10:36.219Z
---
Plan B U4, decided 2026-12-01 as Q15 (as recommended): ship the view level now; maintain canonical keys, and logical keys only if their measured cardinality is bounded. The extensions view gains level: raw | logical | canonical (raw default; --extension-level; a Python field), answered by the walk first. Maintaining canonical keys is bounded by the registry; logical keys (kind id plus logical extension) only if measured cardinality on real trees bounds them. Corresponds to jlevy/fdu#215 F10. Extends ViewSpec after the public-types step (fdu-o7xt).

## Notes

2026-12-01 (#242 review A4): U4's level cannot extend ViewSpec::Extensions (a field on a unit variant breaks callers; a non_exhaustive variant can't be constructed outside the crate). The level is a field on Selection (additive after #242), reported on Section::Extensions. Supersedes 'Extends ViewSpec' in the description.

2026-12-02 (#223 review E, E1 and E9): Q24 moved U4 before the rebuild as a whole. That only the view level must land, with maintained keys a cost item that can follow, is the plan's reading of Q24, not the maintainer's ruling; the plan (22ffa02f) labels it so and asks the maintainer to confirm. Correction to the note above: a #[non_exhaustive] unit variant with a constructor can be built through the constructor and matched as `Extensions { .. }`, and can later gain a field additively (two-crate rustc probe). The level stays on Selection because the variant route breaks every outside ViewSpec::Extensions expression and pattern once and makes one Copy view constructor-only, while the field on Selection breaks nothing; #242's surface-architecture rule puts per-view options there. Selection keeps the level when U1's filter takes its admission fields.
