---
type: is
id: is-01majqcvf58we8n8jahqm5vfvb
title: "Balanced 1M tree: warm revalidate is slower than a cold index"
kind: task
status: open
priority: 2
version: 1
labels:
  - performance
  - linux
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-24T00:32:11.749Z
updated_at: 2026-12-24T00:32:11.749Z
---
Linux screen, indicative: revalidate 3,003 ms against 2,870 ms cold index. Check whether v0.8.0 behaves the same; the design principles call a warm path slower than cold a defect.
