---
type: is
id: is-01m8t8apa0t3yx3hqttex1cwee
title: Rerun H201's code-off gate for the Lean guard on a quiet host, with an instruction-count arm (#239)
kind: task
status: in_progress
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-02T02:11:24.000Z
updated_at: 2026-12-02T02:46:08.659Z
started_at: 2026-12-02T02:46:08.659Z
---
PR #239 (claude/structure-1-lean). Widened by review B1 (https://github.com/jlevy/fdu/pull/239#issuecomment-7332910188) to what H201 registered.

H201 registered the code-off half of #239's gate as non-inferior at +3% on cpu_ns and wall for three jobs: default-tree (no analysis), content-basic (lines), and text-prose (words). exp-233 (macOS, shared host, 16 pairs, base 6f90fac0 against a36ccf9a) left these inconclusive: default-tree cpu -1.46% [-14.85%, +7.87%], user +0.43% [-2.84%, +4.84%], wall +0.47% [-3.35%, +5.51%]; content-basic cpu +6.78% [-1.51%, +14.53%] (user non-inferior, wall non-inferior); text-prose wall +9.66% [-4.89%, +24.01%] (cpu and user non-inferior). The earlier description said user CPU was non-inferior for all of them; that was wrong for default-tree, and it left out wall.

Review B measured the code-off jobs on Linux x86-64 at about +2% CPU with identical callgrind instruction counts, i.e. code placement rather than Lean work.

Run: make perf-content-compare, control the probe at 6f90fac0, candidate the probe at a36ccf9a (the layer's code head), jobs default-tree, content-basic, text-prose, quiet regime, enough interleaved pairs to resolve +/-3%, plus an instruction-count arm (valgrind; this VM has no hardware PMU) so an interval near +2% can be attributed. Closes when each registered metric's upper bound is at most +3%, or when the result is recorded and a remaining placement-only difference is put to the maintainer. Record as exp-234 onward (exp-234 to exp-239 reserved for this layer; next hypothesis id H203); republish the ledger and report; commit on #239 and merge up the stack after.
