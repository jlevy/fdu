---
type: is
id: is-01m8qg4xd8cwrtdgdxkv9g31t3
title: Raise fdu's minimum Rust version to 1.100
kind: task
status: open
priority: 2
version: 4
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w3b40gpyej8z0r9htgzd
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-01T00:30:20.060Z
updated_at: 2026-12-01T00:31:27.435Z
---
Maintainer decision, 2026-11-30: fdu moves its declared minimum Rust from 1.85 to 1.100, for reasons beyond the code-structure work; that work relies on it. Update rust-version in the workspace manifest, MSRV in the Makefile, the CI minimum-Rust job and its Windows leg, rust-toolchain.toml (pinned at 1.97.1, below the new floor), and the toolchain-install commands in AGENTS.md; check the 1.100 deprecations already noted in fdu-470s (Atomic::fetch_update). At 1.100 the native front ends (oxc, the ruff parser, ra_ap_syntax, all at 1.98), tree-sitter 0.27 (1.90), and tsrs (1.100) fit the minimum. See docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md.
