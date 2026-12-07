---
type: is
id: is-01m97254q54kkaj3aexet1qgqf
title: Eliminate Linux ETXTBSY race in graph_python_worker_compiler_tests lifecycle fixtures
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-07T01:33:38.381Z
updated_at: 2026-12-07T03:18:53.258Z
closed_at: 2026-12-07T03:18:53.258Z
close_reason: "Resolved and verified in PR #475 (51119fc8 on Stack #458): eliminated parent-process writable FDs on executable test scripts via child /bin/sh write_executable_fixture + serialized Unix worker fixture tests via lock_fixture_lifecycle(). Independent Reviews A (senior, #issuecomment-7470612433) and B (correctness, #issuecomment-7470612788) approved with 0 findings; 23/23 hosted CI checks passed including Native frontend corpus."
resolution: null
duplicate_of: null
---
Observed live twice in hosted Linux CI (Native frontend corpus runs 47726840486 on PR #469 and 47726953475 on PR #470): parallel tests in crates/fdu-core/src/graph/graph_python_worker/graph_python_worker_compiler/graph_python_worker_compiler_tests.rs::lifecycle write executable #!/bin/sh scripts via fixture() while sibling threads fork()/spawn() child processes, triggering Linux ETXTBSY (ExecutableFileBusy) on spawn. Serialize fixture script creation and execution in lifecycle tests (or use RwLock/Mutex) so hosted Linux CI never flakes on ETXTBSY. Forward fix lands on Stack #458.
