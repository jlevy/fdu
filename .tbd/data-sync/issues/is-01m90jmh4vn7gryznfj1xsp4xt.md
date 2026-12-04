---
type: is
id: is-01m90jmh4vn7gryznfj1xsp4xt
title: Qualify authored Python 3.12 type parameter declarations
kind: task
status: in_progress
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
hold: null
hold_until: null
review: null
created_at: 2026-12-04T13:06:58.842Z
updated_at: 2026-12-04T13:27:43.164Z
started_at: 2026-12-04T13:07:13.827Z
closed_at: 2026-12-04T13:27:22.707Z
close_reason: Completed the scoped Python 3.12 type parameter proof and local tested commit f943d58f; positive original-source and negative controls retained.
resolution: null
duplicate_of: null
---
Project PEP 695 class, function and type-alias type parameter declarations from original bytes, compare with CPython 3.12.13, prove positive real-source coverage and reject Python 3.13 defaults. Keep inference and resolution separate. Isolated Python proof lane only; no shared workflow edits.

## Notes

Implemented in local commit f943d58f25f52c601627e06d52a2f58844e4ff50 above 13bdd3d27d915dc06f5db19921f64a6bc339df76. Separate --type-parameters proof keeps original names and spans, owner keyword anchor/kind, parameter order, bound range and constraint tuple/element ranges. Five pinned CPython 3.12.13 originals yield 118 exact facts, covering all three kinds and four owners. Strict labelled controls include BOM/CRLF, NFKC, multiline variadics and nested aliases; Python 3.13 defaults and invalid bounds refused; zero-witness corpus exits 1. Existing signature regression: 629 originals, 12016 signatures and 23389 parameters exact. Scoped Rust tests 18 passed, Clippy -D warnings, Ruff, rustfmt, Flowmark and atomic-write audit passed. Evidence retained in python-native-type-parameter-evidence. No dependency, worker, production or shared workflow changes; full make check and hosted integration remain parent integration work. No remote branch push.
