---
type: is
id: is-01m8sd3qhs7gptt80sqzdkre1c
title: "Make --sort strict on recent: rank gitignored files last only when no sort is chosen"
kind: task
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qaqf9sqh9x79em6a34dj8j
hold: null
hold_until: null
created_at: 2026-12-01T18:15:44.441Z
updated_at: 2026-12-01T19:22:40.898Z
started_at: 2026-12-01T18:15:53.708Z
closed_at: 2026-12-01T19:22:40.897Z
close_reason: "Done in PR #235 (claude/fdu-up-e6-recent-ranking): 50431eb5 makes --sort strict on recent (ranking only when no sort is chosen), with engine, Python, and golden tests and docs on every surface; 436b6082 merges the layer below at 72082000. Local make check exit 0 on 436b6082; CI run 46722595762 green on all 21 jobs. Comment: https://github.com/jlevy/fdu/pull/235#issuecomment-7322714925"
resolution: null
duplicate_of: null
---
Maintainer decision 2026-12-01 on PR #235 (option A): --sort is strict on every view, recent included; recent is a heuristic ranked view that ranks gitignored files last only when the caller chooses no sort. Change ViewSpec::ranks_ignored_last so --view=recent --sort=time is strict time order with no note and no ignored_demoted; add Rust, CLI golden, and Python tests; state the rule the same way in usage, help, skill, design principles, engine architecture, machine output, output design, Python README and docstrings, Rust docs, and CHANGELOG.
