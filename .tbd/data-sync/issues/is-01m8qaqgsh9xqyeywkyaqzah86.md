---
type: is
id: is-01m8qaqgsh9xqyeywkyaqzah86
title: "Ignore rules at the repository boundary: record fdu's rule; design caller-named ancestor rules (decision 8)"
kind: task
status: in_progress
priority: 3
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:38.289Z
updated_at: 2026-11-30T23:34:23.577Z
started_at: 2026-11-30T23:34:23.577Z
---
Gaps G13 and G14 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F21 and decision 8 (the embedder's D2). fdu applies every .gitignore at or below the root and none above it, with no repository detection (control.rs 9-19 at ffe42586); outside a repository git applies none (probe P7), and for a repository subdirectory git also applies rules above the root (probe P8). Decide that fdu's rule stands for the outside-a-repository case and document it as a contract; then design an explicit caller-named base (for example a repository root) whose ancestor .gitignore files, with .git/info/exclude, global excludes, and core.ignorecase decided together, join scope identity, so answers stay path-independent and nothing is guessed. Design work awaits the decision.
