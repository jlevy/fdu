---
type: is
id: is-01m8sd3qhs7gptt80sqzdkre1c
title: "Make --sort strict on recent: rank gitignored files last only when no sort is chosen"
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qaqf9sqh9x79em6a34dj8j
hold: null
hold_until: null
created_at: 2026-12-01T18:15:44.441Z
updated_at: 2026-12-01T18:15:53.708Z
started_at: 2026-12-01T18:15:53.708Z
---
Maintainer decision 2026-12-01 on PR #235 (option A): --sort is strict on every view, recent included; recent is a heuristic ranked view that ranks gitignored files last only when the caller chooses no sort. Change ViewSpec::ranks_ignored_last so --view=recent --sort=time is strict time order with no note and no ignored_demoted; add Rust, CLI golden, and Python tests; state the rule the same way in usage, help, skill, design principles, engine architecture, machine output, output design, Python README and docstrings, Rust docs, and CHANGELOG.
