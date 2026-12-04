---
type: is
id: is-01m91hzsznydzs0zp1paytv6py
title: Replay pinned language benchmark baselines in hosted smoke runs
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
review: null
created_at: 2026-12-04T22:14:54.196Z
updated_at: 2026-12-04T22:42:29.795Z
started_at: 2026-12-04T22:15:00.745Z
closed_at: 2026-12-04T22:42:29.794Z
close_reason: "Draft #379 exact head e0f8703a passed all 23 checks and both Astra reviews. Hosted native run 47438205804 uploaded all seven timing receipts and build provenance. Artifact 15898510873 and each receipt SHA256 were verified. The existing Lean workflow passed separately. Keep fdu-fsan open for controlled runs, production graph performance and additional native comparators."
resolution: null
duplicate_of: null
---
Reuse pinned source and executable qualification to run the independent reference comparison for each language. Run Python with Ruff and CPython, JavaScript and TypeScript separately with Oxc and the TypeScript compiler API, Rust with Syn and the pinned rust-analyzer adapter, and keep the existing Lean header smoke. Upload raw trials and document their measurement boundaries. Require exact same-scope outcomes before using timing. Reserve performance decisions and production graph timing for registered controlled runs.

## Notes

Draft #379 at e0f8703a adds hosted Python, JavaScript, TypeScript and Rust timing smokes after original parity and keeps Lean’s existing smoke. The manifest binds the seven native-frontend timing receipts to the exact hosted build. Python 181/269 files, JS 538 files and TS 391 files all passed two alternating pairs using matching freshly qualified preserved probes. The raw traces are committed. Astra Review A found no actionable issue in the implementation; Review B and hosted run 47438205804 are pending. SWC Next, old/new, in-process Rust, and validator comparisons are tracked separately.
