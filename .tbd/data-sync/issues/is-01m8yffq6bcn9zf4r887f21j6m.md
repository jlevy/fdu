---
type: is
id: is-01m8yffq6bcn9zf4r887f21j6m
title: Measure empty-sink noninferiority on ordinary scans
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8x2g7xndnecanw9j1yazjq7
parent_id: is-01m8x2g7xndnecanw9j1yazjq7
hold: null
hold_until: null
created_at: 2026-12-03T17:33:26.602Z
updated_at: 2026-12-03T17:39:23.545Z
started_at: 2026-12-03T17:39:19.685Z
---
Pre-register quiet bare-metal macOS measurements before any timing. Control is the exact parent of the isolated lexer-machine diff, excluding independent source deltas; freeze candidate and both build hashes before sampling. Export tracked files from FDU commit 6973c3e4c8545b05bee536f44f5ba91fd32bd595 to a fixed real source tree, fingerprint it before and after, and keep probes and results outside it. Run 20 paired interleaved trials per job for default-tree-first, default-tree, code-sloc, code-sloc-cache-hit, text-prose, markdown-prose and all-units-cache-hit under warm-steady OS page cache. Require exact answers and wall-time paired 95% upper bound at most +3% for every job. Preserve inconclusive or invalid results and take a separate registered round if needed. Record counters, host regime, toolchain and durable evidence using the existing performance ledger process. Never time alongside builds.

## Notes

Prepared the preregistered source-only FDU archive at 6973c3e4c8545b05bee536f44f5ba91fd32bd595. The tree baseline observed 1307 files, 226 directories and 42944094 apparent file bytes, engine digest 5ad17797cf38a5ce26bf772eaa01c452cd190a0d50ec7ffd0e8bf90f0ada454c. The retained baseline JSON SHA-256 is 82577f6f529428feb9483650d1d758ff4bbda2b3f037fb845e6e6ae84b56b16d. No timed samples. Build immutable release probes only after the comparison has exact source pins, then drain local gates and run the registered job matrix.
