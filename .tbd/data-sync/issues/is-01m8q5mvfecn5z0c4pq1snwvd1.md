---
type: is
id: is-01m8q5mvfecn5z0c4pq1snwvd1
title: Free-threaded CPython wheels (cp313t/cp314t), after a thread-safety review of fdu-py
kind: feature
status: open
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-08-14-fdu-release-packaging-python-api-polish.md
labels:
  - packaging
dependencies: []
parent_id: is-01m8q5m9wy9q5mes2t4rzzd8bx
created_at: 2026-11-30T21:26:48.045Z
updated_at: 2026-12-30T15:54:45.009Z
---
The cp312-abi3 wheel cannot load on free-threaded CPython; a 3.14t source build with Rust 1.97 already ran with the GIL disabled (PyO3 0.29 declares the module free-threaded-safe). Review crates/fdu-py for thread safety, then add cp313t/cp314t wheel builds with a test that runs under 3.14t with the GIL disabled, or write down exactly what blocks it. Update the README's statement that free-threaded Python is unsupported. Branch claude/fdu-packaging-3-free-threaded.

## Notes

2026-12-30 (#516 Track C): Free-threaded cp313t/cp314t wheel coverage gates default-on embedder adoption across all Python runtimes (see plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md).
