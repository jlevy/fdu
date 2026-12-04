---
type: is
id: is-01m90df80z2d31kwk79p7k0qzw
title: Exercise guarded Rust parser facts at the index commit boundary
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90b4m10ygr27d3b4vjab2jg
hold: null
hold_until: null
review: null
created_at: 2026-12-04T11:36:42.782Z
updated_at: 2026-12-04T12:14:45.025Z
started_at: 2026-12-04T11:39:01.954Z
closed_at: 2026-12-04T12:14:45.024Z
close_reason: "Test-only verified parser handoff implemented and independently reviewed in draft #315 at beb8d4c2. Both native workers and the typed/revision controls passed. The full hosted check set passed. The production packaging and resource tasks remain active."
resolution: null
duplicate_of: null
---
Connect an isolated native parser to the real FDU verification callback using a bounded Rust client. Stage a correlated source-fact witness and release it only after the matching index observation is accepted. Prove request timeout/child failure recovery and stale-revision rejection. Production record ownership and artifact packaging remain separate acceptance.

## Notes

Draft #315 at beb8d4c2 exercises the real verified reader callback, typed Rust parser client, and Index::apply_analysis admission. It passed three negative-control/unit checks, both live native-worker checks and strict Clippy. Astra rechecked fix A1 for forward owners and fix A2 for escaped spellings and pinned the atomic-write follow-up. The hosted native corpus run 47330613958 passed. Local make check hit fdu-5b2p when the tree alias test crossed a second boundary. Keep this bead open through standard CI at this head. Production process limits, wheel/package provenance and retained graph storage remain separate work.
