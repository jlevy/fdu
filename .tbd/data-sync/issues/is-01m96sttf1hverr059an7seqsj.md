---
type: is
id: is-01m96sttf1hverr059an7seqsj
title: "Optimize compiler_admission.py read_exact/warnings and check terminal CompilerWorker state before frame allocation (PR #456 D1/D2, #457 D1)"
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041rg2sx73ekzwac6fx577
review: null
created_at: 2026-12-06T23:08:11.608Z
updated_at: 2026-12-07T06:21:02.222Z
closed_at: 2026-12-07T06:21:02.222Z
close_reason: "Resolved on Stack #458 in PR #478 (6f380df79): compiler_admission.py bounded read_exact + hoisted warnings.catch_warnings(), launch-before-frame, and compile_started pre-frame terminal/size/deadline checks; 23/23 CI green, Round-2 Review D approved."
resolution: null
duplicate_of: null
---
Tracked from P2 performance reviews surviving at stack tip b484a258e: (1) PR #456 Review D (https://github.com/jlevy/fdu/pull/456#issuecomment-7466682747) D1 (Low, compiler_admission.py:59-66,111-118): avoid triple-alloc/double-copy in read_exact (use readinto/memoryview or fast single-read path) and combine header reads; D2 (Low, compiler_admission.py:71-72): hoist warnings.catch_warnings() once around serve() instead of per-request. (2) PR #457 Review D (https://github.com/jlevy/fdu/pull/457#issuecomment-7466683984) D1 (Low, graph_python_worker_compiler.rs:245-250): check self.process.is_none() && (self.incompatible || self.attempts == STARTS) before allocating up to 2 MiB in frame(id, source)?. Forward fix lands on Stack #458.
