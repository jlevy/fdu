---
type: is
id: is-01m9413wm3zqg25k5rzc1hhr2c
title: Qualify supervised Rust connection to the private CPython admission endpoint
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
hold: null
hold_until: null
created_at: 2026-12-05T21:17:45.474Z
updated_at: 2026-12-05T21:34:49.933Z
started_at: 2026-12-05T21:34:49.932Z
---
Connect the standalone, pinned CPython compile-only endpoint to a private Rust QA client using the existing direct-child WorkerProcess. Select an explicit absolute trusted runtime, clear environment, require the exact hello, frame the request over original bytes with checked length and ID, enforce the smaller reply cap at read time, and validate typed accepted/refused/unavailable replies plus matching source size and ID. Retain crash, timeout, incoherent reply, restart and no-publication controls. Keep the existing declaration-worker limit, explicit graph/default execution behavior, encoding eligibility, and unavailability reporting separate. Evaluate Rust digest verification and trusted runtime proof before public selection; do not add unreviewed always-on dependencies.
