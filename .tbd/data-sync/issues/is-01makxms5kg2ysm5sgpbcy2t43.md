---
type: is
id: is-01makxms5kg2ysm5sgpbcy2t43
title: "Deep nesting: analyzing a tree 400 or more directories deep is slower than v0.8.0"
kind: task
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-24T11:40:37.425Z
updated_at: 2026-12-24T11:40:37.425Z
---
Quiet Linux VM, 2026-12-24, 3f3bb646 vs v0.8.0, one file per level: --analyze code at depth 25 1.01x wall, 100 0.95x, 400 1.04x (78.8 to 81.9 ms), 800 1.13x (439 to 497 ms, user CPU). Without analysis 1.01x at 800. Real trees measured so far are at most 17 deep. Something in the analysis path costs more per level than before; find it before treating it as a bug worth a release.
