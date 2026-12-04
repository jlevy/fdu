---
type: is
id: is-01m91bfa7py5kb8cdqqzkxtydw
title: Qualify bounded SCC and coverage outcomes for Python imports
kind: task
status: closed
priority: 1
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m91jww1b766j13qrj0cn07mx
parent_id: is-01m9175v31y4931a3apfs975m5
hold: null
hold_until: null
review: null
created_at: 2026-12-04T20:21:02.325Z
updated_at: 2026-12-04T22:59:55.563Z
started_at: 2026-12-04T21:29:13.285Z
closed_at: 2026-12-04T22:59:55.562Z
close_reason: "Draft #376 exact head 4dcc6881 passed all 23 hosted checks. Native workflow 47434216819 and verified artifact 15896605184 match all pinned module occurrences and both SCC relations. Imported authored base qualification continues in fdu-wo2a."
resolution: null
duplicate_of: null
---
Build two adjacency projections from the qualified occurrence records. Primary contains explicit source destinations and unsuppressed known initializer prerequisites. Possible adds qualified conditional member choices. Keep lexical occurrence roles and coverage separate from topology. Neither graph claims runtime order or execution of conditional or deferred imports.

Compute strongly connected components iteratively with checked vertex, occurrence, adjacency and traversal memory bounds. Include explicit self-loops. Compare the complete graph and its component membership with an independent mutual-reachability oracle on both pinned roots. Cover an acyclic diamond, self-loop, mutual cycle, conditional-member-only back edge, unavailable facts that would complete a cycle, and exactly-at-limit and one-over-limit requests. Require mutations and partial data to fail qualification.

Report cycle membership of the proposed class edge, endpoint cycles, another reachable cycle, and incomplete local coverage separately. Tentative policy withholds a class target when possible-relation closure is incomplete or exposes a reachable cycle. Reconcile the dispositions of all 22 preflight candidates before adopting the policy. In the current topology-only rehearsal, eight occurrences share an SCC while the FDU opened-to-_api candidate merely targets a cyclic component.

## Notes

Draft #376 at 73d8bda3 adds primary and possible relations, bounded iterative SCC, and a separately attested mutual-reachability oracle. Historical #371 captures from artifact 15889199304 were downloaded in memory, archive hash verified, and only four raw/qualification files retained with checksums. The reference reattests all 273 originals and 9,528 lookups. FDU has 4 vertices, 10 edges in either relation, 3 cyclic vertices. Metabrowser has 269 vertices, 1,435 primary edges and 1,504 possible edges, with 48 and 56 cyclic vertices. Astra reviews independently reproduced counts, exercised 531 small directed graphs and 1,045 invalid receipts, and verified the reviewed platform-gate restoration. Native Rust and full hosted gates remain pending. Reachability dispositions for all 22 imported class candidate links are still future work; this draft has static adjacency and SCC output only.

The saved class-candidate-topology-preflight.json joins all 22 prior candidates to their exact captured module keys. All 22 correspond to direct primary and possible source edges. Eight Metabrowser links have endpoints in the same cyclic component. The FDU opened-to-_api candidate enters a cyclic component from outside and both closures include incomplete coverage. A blanket possible-relation rule withholding on a source cycle, another reachable cyclic component, or incomplete source closure would flag 21 of 22 candidates. The corresponding target-closure rule flags 15. These are topology diagnostics from pinned captures, not a decision about which authored class identities to withhold. Finish native cycle qualification, then decide the imported-class outcome using the declared claim and evaluate all 22 dispositions.
