---
type: is
id: is-01maj4g8y8sr9ecwsfdjeqej4f
title: "Tier 2 Phase D: Refresh README.md#speed and docs/performance-measurements.md from quote-grade Linux evidence"
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
labels:
  - performance
  - docs
  - campaign-3
dependencies: []
parent_id: is-01maj4g19tta17r73q5fysx3wk
created_at: 2026-12-23T19:02:00.899Z
updated_at: 2026-12-23T19:02:00.899Z
---
Execute Section 6 (Phase D) of docs/project/guides/performance-tier-2-linux-handoff.md once quote-grade Linux evidence lands (quiet or controlled-interactive, TRIALS>=20, non-exploratory, zero semantic mismatches): update docs/performance-measurements.md throughput/SLOC/peer/strace tables and README.md#speed. Keep README.md lines 31-37 sync surfaces aligned (crates/fdu/README.md, crates/fdu-py/README.md, crates/fdu/src/skills/SKILL.md, crates/fdu/src/cli.rs --docs, tests/golden/cli-surface.tryscript.md, tests/parity/deviations-python.diff, plus Cargo.toml/pyproject.toml/GitHub description if tagline changes) and verify make test-golden + make parity-check.
