---
type: is
id: is-01m8q5ms37tfa8fgw89ggefmgw
title: Publish musllinux x86_64/aarch64 and win_arm64 wheels
kind: feature
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-08-14-fdu-release-packaging-python-api-polish.md
labels:
  - packaging
dependencies: []
parent_id: is-01m8q5m9wy9q5mes2t4rzzd8bx
created_at: 2026-11-30T21:26:45.607Z
updated_at: 2026-11-30T21:26:45.607Z
---
No fdu wheel exists for musl Linux (Alpine, many containers) or Windows ARM64, so installs there build the sdist (needs Rust, ~5 min, ~350 MB). maturin-action builds all three. Add them to release.yml's wheel matrix and to the release inspector's required platform set, the publish gate and the release docs. Branch claude/fdu-packaging-2-musl-winarm.
