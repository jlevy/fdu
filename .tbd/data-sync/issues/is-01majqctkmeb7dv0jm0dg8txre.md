---
type: is
id: is-01majqctkmeb7dv0jm0dg8txre
title: Produce restore candidates already in byte order to drop the restored-batch sort
kind: task
status: open
priority: 3
version: 1
labels:
  - performance
  - linux
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-24T00:32:10.867Z
updated_at: 2026-12-24T00:32:10.867Z
---
Follow-up from the Linux screen. The stable sort in ContentIndex::commit_restored_batch is about 38% of all-units-cache-hit instructions after the .gitignore change. Sorting variants were screened and rejected; emit candidates in order instead.
