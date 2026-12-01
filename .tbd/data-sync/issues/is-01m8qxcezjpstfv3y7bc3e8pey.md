---
type: is
id: is-01m8qxcezjpstfv3y7bc3e8pey
title: Adopt the first Swatinem/rust-cache release containing c8037a86 once it clears the cool-off
kind: task
status: open
priority: 3
version: 1
labels:
  - ci
dependencies: []
created_at: 2026-12-01T04:21:38.930Z
updated_at: 2026-12-01T04:21:38.930Z
---
rust-cache v2.9.3 (d1527c8f, pinned in .github/workflows/ci.yml and RUST_CACHE_REVISION in scripts/check-supply-chain.mjs) leaves a virtual workspace's root Cargo.toml out of its cache key, so a [profile] or [workspace.dependencies] edit without a lockfile or toolchain change keeps the key: main gets an exact hit, saves nothing, and every run rebuilds what the edit invalidated. Upstream fixed it in c8037a86dde8214a8310e9f54a8fc61ab362aa31 (2026-10-23, #395), unreleased as of 2026-12-01 (newest tag v2.9.3). When a release containing it is 14+ days old: read its action.yml defaults and src/cleanup.ts as RUST_CACHE_REVISION's comment says, move RUST_CACHE_REVISION and every ci.yml pin together, verify a signed tag, remove the limitation paragraph from the ci.yml cache comment, and expect one cold build on the new key. Do not pin an unreleased commit. From PR #237 review A3 (https://github.com/jlevy/fdu/pull/237#issuecomment-7300432508).
