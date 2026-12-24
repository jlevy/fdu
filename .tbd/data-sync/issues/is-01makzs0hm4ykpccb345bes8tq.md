---
type: is
id: is-01makzs0hm4ykpccb345bes8tq
title: Graph extraction parses every file after the total definition limit is reached
kind: task
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-24T12:17:53.204Z
updated_at: 2026-12-24T12:17:53.204Z
---
Past max_total_entities (2,000,000) later files are left out and counted in capped_files, but each is still read and parsed: 4 copies of 586 crates (26M lines) keep 26,336 of 65,068 files, yet take 4 times one copy's time, at v0.8.0 (118 s) and at 3f3bb646 (30-34 s). Consider stopping the parse where the order guarantees no later file can fit, and decide whether the command should let a caller raise the total limits. Not a regression. Measured 2026-12-24.
