---
type: is
id: is-01m8qaqgsh9xqyeywkyaqzah86
title: "Ignore rules at the repository boundary: fdu's rule stated (Q7, #230); implement caller-named ancestor rules (G14)"
kind: task
status: open
priority: 3
version: 9
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:38.289Z
updated_at: 2026-12-30T15:54:17.996Z
started_at: 2026-11-30T23:34:23.577Z
---
Gaps G13 and G14 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F21 and decision 8 (the embedder's D2). fdu applies every .gitignore at or below the root and none above it, with no repository detection (control.rs 9-19 at ffe42586); outside a repository git applies none (probe P7), and for a repository subdirectory git also applies rules above the root (probe P8).

Decided 2026-11-30 (Q7), as recommended:
- G13: fdu's rule stands outside a repository and is stated as a contract; fdu never guesses a repository boundary. PR #230 (claude/fdu-up-e1-documented-contracts) states it.
- G14: designed, not implemented. The caller names a base, such as a repository root, whose .gitignore files between it and the root apply, with .git/info/exclude, global excludes, and core.ignorecase decided together. The named base joins scope identity, so answers stay path-independent and nothing is guessed. fdu reads the ancestor files itself rather than taking their text from the caller, so their content joins scope identity and stays current without a second watcher. The command-line spelling is chosen with the implementation.

Remaining on this bead: implement G14.

## Notes

2026-12-30 (#516 Track C, Q7/G14): Cleared stale delegate claude-code@vm. G13 rule documentation shipped in #230 (0.7.0). Remaining scope is opt-in caller-supplied ignore_base: Option<PathBuf> hashed into scope identity (never guessed).
