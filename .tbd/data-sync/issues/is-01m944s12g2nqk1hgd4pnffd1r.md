---
type: is
id: is-01m944s12g2nqk1hgd4pnffd1r
title: Qualify the explicit compiler-backed core Python declaration provider
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m944s5kgemqbr10a803t5bth
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
hold: null
hold_until: null
created_at: 2026-12-05T22:21:43.887Z
updated_at: 2026-12-05T22:37:43.316Z
started_at: 2026-12-05T22:21:44.801Z
---
Add and qualify an explicit core provider that first applies pinned CPython compile-only admission, then extracts native Ruff declarations on the same borrowed verified source. Preserve a distinct producer identity, no fallback or implicit runtime discovery, total per-file wait, bounded framing and restart, no partial facts on rejection, zero-record files, and ordinary-provider behavior. Test exact Rust capture and graph writer coverage including non-text, source refusal and operational unavailability. Leave public default selection and every machine schema unchanged.

## Notes

Local candidate staged at tree 9b76d5922f7aa644694763b8374595840ba19805 in the isolated python-composite-provider worktree. Nine core graph tests pass, including both export encodings and a real child incompatible-hello refusal. Strict scoped Clippy and branch Rust 1.100 library-only check pass. Independent review and full check will run after merging forward the portable P2 parent. No installed selector yet.
