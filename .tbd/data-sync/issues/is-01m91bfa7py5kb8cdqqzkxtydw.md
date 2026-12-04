---
type: is
id: is-01m91bfa7py5kb8cdqqzkxtydw
title: Qualify bounded SCC and coverage outcomes for Python imports
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9175v31y4931a3apfs975m5
hold: null
hold_until: null
created_at: 2026-12-04T20:21:02.325Z
updated_at: 2026-12-04T21:29:13.287Z
started_at: 2026-12-04T21:29:13.285Z
---
Build two adjacency projections from the qualified occurrence records. Primary contains explicit source destinations and unsuppressed known initializer prerequisites. Possible adds qualified conditional member choices. Keep lexical occurrence roles and coverage separate from topology. Neither graph claims runtime order or execution of conditional or deferred imports.

Compute strongly connected components iteratively with checked vertex, occurrence, adjacency and traversal memory bounds. Include explicit self-loops. Compare the complete graph and its component membership with an independent mutual-reachability oracle on both pinned roots. Cover an acyclic diamond, self-loop, mutual cycle, conditional-member-only back edge, unavailable facts that would complete a cycle, and exactly-at-limit and one-over-limit requests. Require mutations and partial data to fail qualification.

Report cycle membership of the proposed class edge, endpoint cycles, another reachable cycle, and incomplete local coverage separately. Tentative policy withholds a class target when possible-relation closure is incomplete or exposes a reachable cycle. Reconcile the dispositions of all 22 preflight candidates before adopting the policy. In the current topology-only rehearsal, eight occurrences share an SCC while the FDU opened-to-_api candidate merely targets a cyclic component.
