---
type: is
id: is-01m8pvvmsg2pb2yg4nnvsej53y
title: Name classification allocates up to five strings per file row
kind: task
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T18:35:44.816Z
updated_at: 2026-12-01T01:26:10.138Z
started_at: 2026-11-30T18:44:50.648Z
closed_at: 2026-12-01T01:26:10.138Z
close_reason: "Merged in jlevy/fdu #225 (stack #228), main f7e82cf1, after two independent review rounds."
resolution: null
duplicate_of: null
---
classify.rs NameClassification copies five Option<String> per classified file from immutable registry strings, and Index::path_of grows a Vec and a PathBuf per row. Share registry strings and resolve declared extensions without allocating; build the native path in one sized allocation. Public accessors unchanged.

## Notes

Fixed in 68b8ec19 on claude/metabrowser-up-perf-3-classify, draft PR #225.
