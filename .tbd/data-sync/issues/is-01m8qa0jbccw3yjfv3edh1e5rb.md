---
type: is
id: is-01m8qa0jbccw3yjfv3edh1e5rb
title: "Filtered report walks: glob matching allocates per component, and ignored=exclude adds passes"
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
created_at: 2026-11-30T22:43:06.220Z
updated_at: 2026-11-30T22:43:06.220Z
---
Split from fdu-q5e0 (review A3 on #227): two causes that bead listed are not changed by #227 (efe7489f).

- query_glob::match_tokens collects a Vec<char> for every path component it matches (crates/fdu-core/src/query/query_glob.rs:377-379), so a glob selection allocates once per component of every candidate.
- A report with ignored=exclude was measured adding passes over the walk. Confirm under callgrind where those passes are before changing anything.

Keep every answer and Work counter identical. Measure with make perf-compare on a nominated real tree and record with make perf-record before stating any speed change.
