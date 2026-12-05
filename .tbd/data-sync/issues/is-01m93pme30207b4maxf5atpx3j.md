---
type: is
id: is-01m93pme30207b4maxf5atpx3j
title: Reject contradictory prepared graph fixture evidence and terminal-LF identities
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m92bc57fg8cqepmsbyb6a03e
hold: null
hold_until: null
created_at: 2026-12-05T18:14:33.310Z
updated_at: 2026-12-05T18:23:00.223Z
started_at: 2026-12-05T18:15:07.682Z
---

## Notes

Implemented local commit 7ef12ad2b89eaa8470a704f0774b5d9812153349 on codex/prepared-graph-qualification-review-fixes, based on 52de4d055c145a7fbfd9b9b9bb0cee61ff4d1fac. Three intentional files only: qualifier, shared graph schema, and existing test_graph_schema module. Fixes finding beads fdu-n2gs (#420 A1), fdu-nl17 (#420 A2), and fdu-092a (#424 A1): pin the refused-control original paths/sizes/root/parents; reconcile root status/control evidence with declared phase; reject terminal LF in native hex and snapshot through both schema roots. Durable evidence: /Volumes/spud-ext3/agent-evidence/fdu-exact-parity-01a234c4/prepared-graph-qualification-review-fixes/7ef12ad2b89eaa8470a704f0774b5d9812153349/evidence.json with sha256.json, original mutation inputs, source patch, red/green tests, and four old-pass/new-fail CLI receipts preserving prior output. Pinned CPython 3.12.13/jsonschema 4.26.0: 13 schema/qualifier tests, 13 verifier tests, 8 revision tests, 30 both-root lexical controls passed with no skips. Ruff check and qualifier format check passed. No heavy build or remote code mutation. Root took over clean worktree for ledger merge, plan references, independent review, focused rerun and draft publication. Keep this bead and finding beads open through review/CI.
