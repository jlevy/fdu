---
type: is
id: is-01m97254q54kkaj3aexet1qgqf
title: Eliminate Linux ETXTBSY race in graph_python_worker_compiler_tests lifecycle fixtures
kind: bug
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
created_at: 2026-12-07T01:33:38.381Z
updated_at: 2026-12-07T01:33:38.381Z
---
Observed live twice in hosted Linux CI (Native frontend corpus runs 47726840486 on PR #469 and 47726953475 on PR #470): parallel tests in crates/fdu-core/src/graph/graph_python_worker/graph_python_worker_compiler/graph_python_worker_compiler_tests.rs::lifecycle write executable #!/bin/sh scripts via fixture() while sibling threads fork()/spawn() child processes, triggering Linux ETXTBSY (ExecutableFileBusy) on spawn. Serialize fixture script creation and execution in lifecycle tests (or use RwLock/Mutex) so hosted Linux CI never flakes on ETXTBSY. Forward fix lands on Stack #458.
