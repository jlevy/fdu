---
type: is
id: is-01m8pvvmsg2pb2yg4nnvsej53y
title: Name classification allocates up to five strings per file row
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T18:35:44.816Z
updated_at: 2026-11-30T20:21:13.829Z
started_at: 2026-11-30T18:44:50.648Z
---
classify.rs NameClassification copies five Option<String> per classified file from immutable registry strings, and Index::path_of grows a Vec and a PathBuf per row. Share registry strings and resolve declared extensions without allocating; build the native path in one sized allocation. Public accessors unchanged.
