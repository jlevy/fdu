---
type: is
id: is-01m98tmswtt3ja65r7zs1033ss
title: Keep standalone packaged fdu-core tests independent of repository-only fixtures
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
created_at: 2026-12-07T18:00:51.858Z
updated_at: 2026-12-07T18:00:51.858Z
---
Several new cfg(test) include macros reference exploration captures outside the published fdu-core crate. Normal crate builds exclude the test modules. Move shared fixtures to the packaged crate or make out-of-tree corpora runtime inputs for qualified test lanes.
