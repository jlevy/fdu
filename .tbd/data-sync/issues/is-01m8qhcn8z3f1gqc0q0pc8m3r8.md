---
type: is
id: is-01m8qhcn8z3f1gqc0q0pc8m3r8
title: "PR #220 B4: docs say notify's watch-limit error names no scope; 8.2 names where it stopped"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qhckrwxma9cj42zs1q8qhs
hold: null
hold_until: null
created_at: 2026-12-01T00:52:02.463Z
updated_at: 2026-12-01T02:28:55.474Z
started_at: 2026-12-01T02:28:52.766Z
closed_at: 2026-12-01T02:28:55.474Z
close_reason: "Fixed in 43c0ae32 (docs): notify's limit error names where its walk stopped; the rest of the walk and the other arrivals are unnamed, hence the root. https://github.com/jlevy/fdu/pull/220#issuecomment-7298655200"
resolution: null
duplicate_of: null
---
Low. crates/fdu-core/src/watch.rs:254-257, :1371-1373; fdu-engine-architecture.md:792-794. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7296680741
