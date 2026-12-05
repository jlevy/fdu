---
type: is
id: is-01m91wxzaebhhb18m6wv4vh1sa
title: Pre-validate scanner timing receipts against exact qualified inputs
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - performance
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-05T01:26:08.461Z
updated_at: 2026-12-05T01:32:12.206Z
started_at: 2026-12-05T01:32:07.824Z
---
Draft PR #390 validates Python declaration pilot receipts against the complete original Git file inventory, ordered CPython reference facts, executable and adapter digests, and alternating raw pairs. Version 1 receipts remain exploratory. Verify independent review and hosted tests. Keep the controlled-host collector, ordinary path noninferiority, and performance ledger admission distinct.

## Notes

Draft #390 at e7d385b5. Original FDU and Metabrowser receipts pass with 181/269 files and 3901/5745 declarations, and remain exploratory. Astra A found a transport byte-count integrity gap, corrected and replayed on both old receipts with one-arm and both-arm constant false lengths, all refused. Five focused tests pass. Exact follow-up review and hosted runs pending; controlled producer/host receipts and ledger measurements remain separate.
