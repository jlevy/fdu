---
type: is
id: is-01m8qaqefc0g8bs18vcbm3nm54
title: A change wait can be cancelled without closing the root
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:35.915Z
updated_at: 2026-12-01T02:16:43.303Z
started_at: 2026-11-30T23:34:23.587Z
closed_at: 2026-12-01T02:16:43.303Z
close_reason: "Done in PR #232 (claude/fdu-up-e3-cancel-wait, head 96d7aea8): ChangeCancel + OpenedIndex::changes_cancellable (Python changes(cancel=...)); deterministic tests at the wait boundary, flake fixed in 81c274d1 and stress-checked. CI green on every completed job at handoff (macOS still queued)."
resolution: null
duplicate_of: null
---
Gap G7 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F25. A blocked changes() wakes only on a commit, close, or timeout (opened/journal.rs 121-140 at ffe42586), so a cancelled async bridge waits out its own timeout and callers poll with short timeouts. Add a cancel handle (or wake_waiters returning Idle) for one wait without closing the root, in Rust and Python; measure the idle wakeup rate. Verified: a cancelled wait returns promptly with an idle result and the cursor unmoved; other waiters are unaffected.
