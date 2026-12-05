---
type: is
id: is-01m93xf369e6bj0qra6yhyem1c
title: "Land the #374 benchmark worker repair with its successor change"
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
created_at: 2026-12-05T20:13:58.343Z
updated_at: 2026-12-05T20:13:58.343Z
---
Keep #374 draft until an authorized landing preserves the verified bounded worker cleanup in #449 or an equivalent fix at #374. Independent D1 applies to #374 at 5befaca8. Exact #449 a20c2abd passes full make check, hosted CI and native corpus, with independent senior/performance/correctness/security approval. Do not consider a path that lands the original timeout leak in isolation.
