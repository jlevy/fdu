---
type: is
id: is-01m91be6kw8hpswnsz27wszzxg
title: Qualify canonical Python module identities and prerequisite roles
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m91bfa7py5kb8cdqqzkxtydw
parent_id: is-01m9175v31y4931a3apfs975m5
hold: null
hold_until: null
created_at: 2026-12-04T20:20:25.851Z
updated_at: 2026-12-04T20:22:56.519Z
started_at: 2026-12-04T20:22:51.043Z
---
Build the private module graph input from the exact #368 written-load records. Identify each vertex by qualified module name and verified captured source key. An initializer loaded under pkg and the same bytes loaded under pkg.__init__ have distinct identities. Preserve the written lookup anchor, explicit target, known initializer prefixes and conditional from-member choices before deduplicating adjacency.

Classify an implicit regular ancestor already required by the importer's canonical package separately. Keep explicit ancestor/self requests and prefixes before terminal refusal. Never discard a back edge solely because a traversal has visited or entered its node. Keep unsupported aliases, invalid canonical identities, parser refusals and local coverage explicit. Qualify the graph input on the two pinned roots and controlled namespace, alias, ancestor and from-import cases.

## Notes

Starting from the green #368 written-load evidence. The read-only preflight identified canonical import identities for all 273 pinned source files. It encountered 23 FDU and 2,480 Metabrowser initializer occurrences classed as importer ancestors, and no original alternate identity selecting the same module file. Use the held-out pkg and pkg.__init__ pair to verify identity separation. Keep that evidence distinct from source graph runtime activation claims.
