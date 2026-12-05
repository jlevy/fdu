---
type: is
id: is-01m944s5kgemqbr10a803t5bth
title: Expose deliberate compiler-backed Python graph selection across CLI and Python
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m944s6fjeennjcrxs14gcynw
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
hold: null
hold_until: null
created_at: 2026-12-05T22:21:48.526Z
updated_at: 2026-12-05T22:37:43.757Z
started_at: 2026-12-05T22:37:39.289Z
---
Expose deliberate CLI and Python selection of the same core Python provider with a trusted absolute CPython executable argument. Package and verify the fixed embedded compiler endpoint in Rust crates, Python sdist and wheel from an unrelated CWD. Check missing or mismatched runtime, supported OS/runtime pairs, existing ordinary report operations without a compiler, and no fallback. No new wire version is needed for explicit producer identity or supported outcome values.

## Notes

Tentative additive selection: optional explicit absolute --graph-python-compiler PATH alongside --graph-unit=python-declarations, and optional compiler keyword on PreparedGraph.write_python. Reuse the established worker-selection boundary, preserve missing-option behavior and existing producer identity, and refuse relative or missing paths before publication. Verify both graph encodings, valid input, compiler refusal, unavailable runtime, identity, no fallback and unchanged ordinary CLI/Python paths. Installed parity tracks fdu-scty.
