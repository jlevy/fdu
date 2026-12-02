---
type: is
id: is-01m8ta9yvcqdzvr21dyqz2m6dj
title: "PR #239 B3: exp-231 and H202 order the profiling pass against their own timestamps"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8ta9xte82a1da4508sekw80
hold: null
hold_until: null
review: null
created_at: 2026-12-02T02:45:57.228Z
updated_at: 2026-12-02T04:59:47.518Z
started_at: 2026-12-02T04:17:03.198Z
closed_at: 2026-12-02T04:59:47.508Z
close_reason: "fixed in 846dd316 on #239; disposition https://github.com/jlevy/fdu/pull/239#issuecomment-7335427800"
resolution: null
duplicate_of: null
---
Low. https://github.com/jlevy/fdu/pull/239#issuecomment-7332910188. docs/project/experiments/exp-231-*.md (The profiling pass, Decision) and docs/project/guides/performance-loop.md:946 (H202) present the State::clone profile as exp-231's triggered pass, but exp-231's run starts 00:52:28Z, after a36ccf9a (00:51:40Z) and H202's registration 5559d0ac (00:52:00Z). Fix: say what triggered the profile (likely exp-230).
