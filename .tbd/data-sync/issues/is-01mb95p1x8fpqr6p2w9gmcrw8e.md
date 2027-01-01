---
type: is
id: is-01mb95p1x8fpqr6p2w9gmcrw8e
title: "PR #530 R1 (https://github.com/jlevy/fdu/pull/530#issuecomment-8287024584): Entity-less/edge-less .h headers carry no resolved language on fdu.graph/1 file nodes"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies: []
parent_id: is-01mb95p0ykntz34zzv80m313ym
hold: null
hold_until: null
review: null
created_at: 2027-01-01T17:45:10.822Z
updated_at: 2027-01-01T20:30:03.582Z
started_at: 2027-01-01T17:45:20.068Z
closed_at: 2027-01-01T20:30:03.582Z
close_reason: "Fixed on Stack #529 (#528 0fa69e912, #530 d0b0ea58c); fdu.graph/1 quirk and inventory.scope.languages contract documented and tested (fdu.graph/2 tracked on fdu-xfcm); disposition posted at https://github.com/jlevy/fdu/pull/530#issuecomment-8290244733"
resolution: null
duplicate_of: null
---
Severity: Low/Medium. File: crates/fdu-core/src/graph/graph_structure_export.rs. Document fdu.graph/1 contract explicitly for consumers and track fdu.graph/2 file-level resolved language follow-up. Review: https://github.com/jlevy/fdu/pull/530#issuecomment-8287024584
