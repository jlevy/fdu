---
type: is
id: is-01m91be6kw8hpswnsz27wszzxg
title: Qualify canonical Python module identities and prerequisite roles
kind: task
status: in_progress
priority: 1
version: 7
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
updated_at: 2026-12-04T21:23:08.274Z
started_at: 2026-12-04T20:22:51.043Z
---
Build the private module graph input from the exact #368 written-load records. Identify each vertex by qualified module name and verified captured source key. An initializer loaded under pkg and the same bytes loaded under pkg.__init__ have distinct identities. Preserve the written lookup anchor, explicit target, known initializer prefixes and conditional from-member choices before deduplicating adjacency.

Classify an implicit regular ancestor already required by the importer's canonical package separately. Keep explicit ancestor/self requests and prefixes before terminal refusal. Never discard a back edge solely because a traversal has visited or entered its node. Keep unsupported aliases, invalid canonical identities, parser refusals and local coverage explicit. Qualify the graph input on the two pinned roots and controlled namespace, alias, ancestor and from-import cases.

## Notes

Starting from the green #368 written-load evidence. The read-only preflight identified canonical import identities for all 273 pinned source files. It encountered 23 FDU and 2,480 Metabrowser initializer occurrences classed as importer ancestors, and no original alternate identity selecting the same module file. Use the held-out pkg and pkg.__init__ pair to verify identity separation. Keep that evidence distinct from source graph runtime activation claims.

Retained the checksum-verified #368 JSON Lines and qualification receipts from GitHub artifact 15883650222. An independent prerequisite-role reference consumed all 9,528 hosted records. It classified 23 FDU and 2,480 Metabrowser initializer occurrences as already introduced ancestors, and 399 Metabrowser occurrences as other prerequisites. The held-out oracle preserves two logical module identities for pkg and pkg.__init__ despite the same path, plus the earlier prefix of a failed terminal. Use the saved module-prerequisite-reference.py and its pinned digest summaries to test the Rust role projection.

Draft #371 (4805505a) adds the private import-prerequisites projection and its exact hosted checks. The independent CPython original projection and 13 tests passed. Review A checked 9,528 hosted legacy rows and rejected 259 corruptions. It identified a Windows path-key mismatch, fixed using the captured index's native path. The initial hosted Clippy failure is addressed; current native replay and Review B are pending. The cycle pass is fdu-ubow.

PR #371 head 4805505a passed all 23 hosted checks plus two conditional skips. Hosted Rust compared all 9,528 original lookups for identity, file key and ordered prerequisites. Astra reviews A and B are posted. Continue at fdu-ubow.
