---
type: is
id: is-01m8qaqkc9fpprf23h1tx1zst9
title: "Proposal: a panic in an opened call raises an OpenedIndexError subclass"
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
created_at: 2026-11-30T22:55:40.937Z
updated_at: 2026-11-30T22:55:40.937Z
---
Gap G26 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. A Rust panic in an opened call surfaces in Python as pyo3's PanicException, a BaseException, and poisons the root (fdu-py/python/fdu/opened.py 1450-1456 at ffe42586, documented under fdu-lddk), so a caller's per-root error handling must catch BaseException. Proposal: map PanicException to an OpenedIndexError subclass in _opened_call, since the root fails closed afterwards. Departs from the PyO3 convention, so it awaits the maintainer's decision.
