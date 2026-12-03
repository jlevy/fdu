---
type: is
id: is-01m8t6sxwt9ykj21bh33jqpqgc
title: "Finish the code-analysis differential: record runs on fdu, Metabrowser, tbd, Mathlib"
kind: task
status: in_progress
priority: 2
version: 8
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10.local
labels:
  - code-analysis
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8w2y9x9b6h7dvbnfhpte9av
  - is-01m8wj73bmtkd2yfqs7hrbk0vr
  - is-01m8wj73v6c38a0crx89nyvfma
  - is-01m8wj749wdanrw9hwkeep9gab
  - is-01m8wkf3tkv96d1pcsrdkhscxk
hold: null
hold_until: null
created_at: 2026-12-02T01:44:46.233Z
updated_at: 2026-12-03T00:24:30.887Z
started_at: 2026-12-02T01:54:48.651Z
---
Continue branch claude/structure-e2e-differential (stacked on #241). The runbook (docs/project/guides/code-analysis-differential-runbook.md), script (explorations/code-analysis-differential/differential.py, --self-test passes, ruff clean), and a smoke run on tbd with a dirty dev build are committed; no recorded run exists. Remaining steps, in order:
1. Merge origin/claude/structure-2-cache-units if it moved (merge, never rebase). Build fdu release from the branch with its own CARGO_TARGET_DIR under the shared perf lock; record the commit.
2. Export corpora with git archive outside the checkout (runbook Corpora section): fdu at that commit; Metabrowser 0047ed0abd7037421d2295b3165a7b24de5b912f; tbd 0006467fa4533d20aed5640b4cb396cb7d7ff204; Mathlib 90d586a3d82a9821cf9b5c784a2743cbe1f65b0f. Tools: tokei 14.0.0 (Homebrew), tokei 15.0.0 and scc 4.1.0 (the layer-1 scratch builds).
3. Per corpus: collect; firstdiff vs scc and tokei15 (narrow with --language/--max-files on Mathlib; layer 1 already attributed all 510 Mathlib files, so confirm rather than redo); compare --json/--markdown. Read every UNATTRIBUTED row; reduce new constructs to minimal files under explorations/code-analysis-differential/minimal/ and count with every tool.
4. Lead to reduce first: tbd packages/tbd/tests/watch-beads-shortcut.test.ts:142 - fdu counts a blank line inside a template literal (holding a shell script with \${1:-}) as blank where scc counts code. If fdu leaves the template literal early, file a bug bead and fix with a fixture.
5. Expected classes to confirm with examples: doc-comment-markdown (tokei, Rust ///), docstring-as-comment (scc, Python) on fdu and Metabrowser.
6. cache subcommand on every corpus (both arms; second cached run must report content tier revalidated; --analyze=all must leave the code section unchanged). python subcommand on at least one corpus via make parity-venv's crates/fdu-py/.venv-parity.
7. Replace the smoke run in docs/project/research/evidence/code-analysis-differential-2026-12-01.md with recorded tables, class counts and examples, margins met/missed; fill in the runbook's Last Recorded Run and drop its draft status; confirm or revise the proposed margins (code 2%, comment/blank 5%, floor 10 lines).
8. Optional: wire --self-test or a unittest into CI (Makefile and ci.yml), since only ruff covers the script today. make docs-format, push, update the PR and its guided review.

## Notes

Hardened hosted run 47000814615 used fdu e6860606 across 14,269 tracked files. FDU, tbd and Mathlib passed attributed comparisons. All 40 cache checks passed and installed-wheel and CLI counts matched across 16 FDU languages. Metabrowser still has comment and blank discrepancies in the four known vendored Mermaid JavaScript files (fdu-x189). The follow-on 3d0e07a7 changed only writes in the self-test fixtures and passes the atomic-write check and Python 3.12 and 3.14 self-tests.
