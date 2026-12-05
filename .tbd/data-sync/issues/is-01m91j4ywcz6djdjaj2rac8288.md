---
type: is
id: is-01m91j4ywcz6djdjaj2rac8288
title: Measure Rust syntax in process on the pinned function-record cohort
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-04T22:17:43.051Z
updated_at: 2026-12-05T00:38:05.336Z
started_at: 2026-12-05T00:38:01.024Z
---
Use the pinned rust-analyzer syntax library, check diagnostics under the same edition, and compare Syn parsing and equal function-record projection without Git subprocesses, rustfmt, or full-tree JSON. Register AST-drop boundaries and retain original bytes and raw pairs.

## Notes

Exact rust-analyzer candidate pin ra_ap_syntax 0.0.352, published 2026-09-14, Rust 1.98, MIT OR Apache-2.0, unyanked, archive SHA256 8d9b5c51a7fed9b29b940f3b2d50017892f56bf85666240443b6ef2aa05ad6f2. Its VCS base matches the hosted rust-analyzer syntax oracle 682a84e95b5a52cf06e9822fcaa4f628738554bf. Relevant parser/syntax source matched that revision byte-for-byte despite a package dirty marker. Match Edition::CURRENT (2024) and the 149 originals/5,195 ordered records. Parse::errors adds tree validation. Parse drop uses an asynchronous GreenNode drop worker by default, so an ordinary RA drop timer would measure enqueue. Keep a pre-drop timing cell and qualify a genuinely synchronous or drained teardown cell before comparing with Syn disposal. No executable or timing claim yet.
