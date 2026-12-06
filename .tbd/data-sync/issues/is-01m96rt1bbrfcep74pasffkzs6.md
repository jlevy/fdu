---
type: is
id: is-01m96rt1bbrfcep74pasffkzs6
title: "Optimize Python f-string hot-path check, reuse PythonContext, and coalesce CodeMachine sink flushes (PR #273 E1/E2, #269 D1)"
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041rg2sx73ekzwac6fx577
created_at: 2026-12-06T22:50:17.321Z
updated_at: 2026-12-06T22:50:17.321Z
---
Tracked from dedicated P1 shipped-runtime performance reviews surviving at stack tip b484a258e: (1) PR #273 Review E (https://github.com/jlevy/fdu/pull/273#issuecomment-7466402053) E1 (Medium, content_code_metrics.rs:1050-1068): Python f-string prefix check runs in State::Normal before byte.is_ascii_whitespace() for all non-Lean languages; move below whitespace or specialize Python and cheap-reject on rest[1], verified with paired make perf-compare. (2) E2 (Medium, content_code_metrics.rs:1062, python.rs:163-170): reuse persistent Option<Box<python::FString>> on CodeMachine instead of heap-allocating Box+Vecs per f-string. (3) PR #269 Review D (https://github.com/jlevy/fdu/pull/269#issuecomment-7466401162) D1 (Low, content_code_metrics.rs:847-853): coalesce sink.fragment flushes on LexicalContext transitions when S::ENABLED is true. Forward fix lands on Stack #458.
