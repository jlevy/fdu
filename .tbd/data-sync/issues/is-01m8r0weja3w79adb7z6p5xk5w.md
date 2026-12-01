---
type: is
id: is-01m8r0weja3w79adb7z6p5xk5w
title: Make the supply-chain and release-artifact checks parser-grade, not text patterns
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
labels: []
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
created_at: 2026-12-01T05:22:48.522Z
updated_at: 2026-12-01T05:22:48.522Z
---
Deferred from review C on jlevy/fdu#236 (C1-C3, comment 7301688165) and review B on #237 (B1, comment 7301688421). The checks in scripts/check-supply-chain.mjs (toolchain pins, rust-cache step shape) and scripts/release/inspect_artifacts.py (deny/forbid lints) read text patterns; they catch accidental regressions but not deliberate respellings. Reviewed bypasses: flow-style with: {toolchain: ...}, quoted toolchain key, step-level RUSTUP_TOOLCHAIN, an uninventoried workflow; maturin [tool.maturin] rustc-args/config in the sdist pyproject.toml; #/**/[deny], #[deny/**/(...)], macro :meta/:ident fragments, #[path = non-.rs], include! of non-.rs; a quoted uses key with escapes, escaped line breaks, a local composite action. Fix by parsing (YAML for workflows, TOML for pyproject, a token-level Rust scan or rustc itself for lint levels), and by enumerating every workflow and composite action. Code review stays the defense against deliberate bypass until then.
