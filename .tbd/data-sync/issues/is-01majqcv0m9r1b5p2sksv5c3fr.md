---
type: is
id: is-01majqcv0m9r1b5p2sksv5c3fr
title: "Speed up --ignored=exclude and only: classify by directory chain, then walk in parallel"
kind: task
status: open
priority: 3
version: 1
labels:
  - performance
  - linux
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-24T00:32:11.284Z
updated_at: 2026-12-24T00:32:11.284Z
---
Follow-up from the Linux screen. Still about 4x the default tree after 59629d49. population_prunes is quadratic in depth, and the narrowed walk is single-worker.
