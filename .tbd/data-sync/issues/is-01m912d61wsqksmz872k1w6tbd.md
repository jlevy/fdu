---
type: is
id: is-01m912d61wsqksmz872k1w6tbd
title: Join retained Python imported bases to captured class nodes
kind: task
status: closed
priority: 1
version: 12
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
child_order_hints:
  - is-01m912ypknnqf5d2r1tpp3vvxw
  - is-01m9154ned5ttz9wkjjreqfayp
  - is-01m91575q75msnpr0sbdf4zzf2
  - is-01m9175v31y4931a3apfs975m5
hold: null
hold_until: null
review: null
created_at: 2026-12-04T17:42:35.323Z
updated_at: 2026-12-05T00:26:09.389Z
started_at: 2026-12-04T17:47:55.034Z
closed_at: 2026-12-05T00:26:09.388Z
close_reason: "Draft #383 at 0bd3fb58 passes all 23 hosted checks and both Astra reviews. Exact native run 47451998752 attempt 2 artifact 15903162476 matches 22 authored cross-file links and all 502 edges in the private graph streams. Public route and runtime availability have separate scope."
resolution: null
duplicate_of: null
---
Join direct Python from-import base identities to exported classes from the same immutable capture. Use explicit import roots, qualify source discovery independently with the CPython file finder, require verified file keys and unique class anchors, and keep missing, ambiguous, external, and out-of-scope cases explicit. Start with the exact FDU package and Metabrowser source cohorts whose graphs now preserve every base; preserve ordinary and unlinked graph behavior. Never follow runtime loaders, re-exports, extension modules or imports outside the declared captured scope.

## Notes

Preflight matched each original base range in the existing standalone import and retained graph receipts. There are 22 candidate captured target identities, one from the FDU package and 21 from Metabrowser. This does not yet verify edges emitted by FDU. Independent review is specifying completeness for the declared source import roots, exact captured target qualification, and conservative cycle behavior.

FDU PR #364 is green at ba8e7352 and qualifies 252 source-module lookups over 662 captured inventory entries. FDU PR #366 at fb42b8d0 adds the retained written-dependency projection. CPython matches all 5,166 statements and 8,943 aliases across 450 pinned originals. Astra found no implementation defects. All 23 hosted checks passed on the final head, including the exact native replay and Windows tests. The required local make check is outstanding while spud-ext2 is unmounted. The guide on PR #365 is current through #366.

fdu-e040 owns the next dependency-cycle proof. The 22 preflight class targets are review witnesses pending that proof and exact retained graph emission.

Next private graph gate: consume the typed authored-base values in #382 from the same report-joined Arc<Index>, pass an explicit optional link table into graph_sink_probe::write_edges and write_class_base, keyed by source file key, class start and base ordinal. Emit the target only for a qualified alias, matching original base span and emergent node anchor in the same graph. The captured import root contains non-Python metadata placeholders; keep report/metadata file identities and restrict Python class data to captured Python sources in this opt-in path. Preserve existing same-file graph bytes and unsuccessful outcomes. Require CPython comparison of all 22 cross-file links, one FDU and 21 Metabrowser, with every source/target field and zero extras. The separate qualification identifies authored declarations and leaves runtime availability unassessed. No public fdu.graph/1 field or relation choice has been made.

Draft #383 is the first linked retained class graph replay. At 0bd3fb58 the graph consumes typed proofs from #382, checks the unchanged base span and both captured class endpoints, and writes a private authored_declaration stream. CPython independently recomputed the pinned FDU and Metabrowser sets with 191 and 1,582 nodes, 52 and 450 bases, and one and 21 imported links. Four focused comparator tests and schema checks passed. Review A found a Clippy assertion issue, fixed at 0bd3fb58. Exact native run 47451998752 and CI run 47451999104 were retried once after crates.io timeouts, with no workflow changes. Await Review B and native graph bytes before closing.
