---
type: is
id: is-01m944s5kgemqbr10a803t5bth
title: Expose deliberate compiler-backed Python graph selection across CLI and Python
kind: task
status: closed
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m944s6fjeennjcrxs14gcynw
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
hold: null
hold_until: null
review: null
created_at: 2026-12-05T22:21:48.526Z
updated_at: 2026-12-07T05:05:56.170Z
started_at: 2026-12-05T22:37:39.289Z
closed_at: 2026-12-07T05:05:56.170Z
close_reason: "Integrated and verified on Stack #458 in PR #477 (97a0a7e51): 23/23 hosted CI green, 8/8 real-worker CLI + 7/7 wheel + 8/8 cross-surface replay passed, Round-1 Reviews A/B/C resolved and Round-2 Review D approved."
resolution: null
duplicate_of: null
---
Expose deliberate CLI and Python selection of the same core Python provider with a trusted absolute CPython executable argument. Package and verify the fixed embedded compiler endpoint in Rust crates, Python sdist and wheel from an unrelated CWD. Check missing or mismatched runtime, supported OS/runtime pairs, existing ordinary report operations without a compiler, and no fallback. No new wire version is needed for explicit producer identity or supported outcome values.

## Notes

Tentative additive selection: optional explicit absolute --graph-python-compiler PATH alongside --graph-unit=python-declarations, and optional compiler keyword on PreparedGraph.write_python. Reuse the established worker-selection boundary, preserve missing-option behavior and existing producer identity, and refuse relative or missing paths before publication. Verify both graph encodings, valid input, compiler refusal, unavailable runtime, identity, no fallback and unchanged ordinary CLI/Python paths. Installed parity tracks fdu-scty.

Full local check passes on exact 6effe899e0d11552bb2026ea297e7a1594225bd8 over #464; saved as local commit 6c767b79150135585b7d51e3e36232097766e932. Independent review active. Prepared combined post-stability public-surface tree cdcfc2a9d65d9d0f5f0cfa19e667c3a26941c6f4; exact gate queued behind formal lower fixes, followed by installed corpus and encoding layers.

Independent exact P4 review of 6c767b79 reports no actionable findings across all nine files and the adjacent engine contracts. The exact post-check installed wheel and pinned real worker/CPython replay now run 7 CLI tests and 7 wheel tests with zero skips, and all 8 cross-surface scenarios agree with original bytes unchanged. Evidence E/python-compiler-opt-in-surfaces/exact-p4-real-cli-wheel-tests.log and exact-p4-surface-replay. Exact integration repeat is queued behind the lower repairs.
