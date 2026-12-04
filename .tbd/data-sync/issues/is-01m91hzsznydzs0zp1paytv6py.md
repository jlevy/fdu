---
type: is
id: is-01m91hzsznydzs0zp1paytv6py
title: Replay pinned language benchmark baselines in hosted smoke runs
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-04T22:14:54.196Z
updated_at: 2026-12-04T22:15:00.746Z
started_at: 2026-12-04T22:15:00.745Z
---
Reuse pinned source and executable qualification to run the independent reference comparison for each language. Run Python with Ruff and CPython, JavaScript and TypeScript separately with Oxc and the TypeScript compiler API, Rust with Syn and the pinned rust-analyzer adapter, and keep the existing Lean header smoke. Upload raw trials and document their measurement boundaries. Require exact same-scope outcomes before using timing. Reserve performance decisions and production graph timing for registered controlled runs.
