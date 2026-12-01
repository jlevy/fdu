---
type: is
id: is-01m8qaqkc9fpprf23h1tx1zst9
title: "Proposal: a panic in an opened call raises an OpenedIndexError subclass"
kind: task
status: closed
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:40.937Z
updated_at: 2026-12-01T02:16:44.114Z
started_at: 2026-11-30T23:34:23.590Z
closed_at: 2026-12-01T02:16:44.114Z
close_reason: "Done in PR #234 (claude/fdu-up-e5-panic-error, head 7b442f11), decided Q21: a native panic in an opened call raises fdu.opened.OpenedIndexPanicError (an OpenedIndexError); poisoning unchanged. CI green on every completed job at handoff (macOS still queued)."
resolution: null
duplicate_of: null
---
Gap G26 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. A Rust panic in an opened call surfaces in Python as pyo3's PanicException, a BaseException, and poisons the root (fdu-py/python/fdu/opened.py 1450-1456 at ffe42586, documented under fdu-lddk), so a caller's per-root error handling must catch BaseException. Proposal: map PanicException to an OpenedIndexError subclass in _opened_call, since the root fails closed afterwards. Departs from the PyO3 convention, so it awaits the maintainer's decision.
