---
type: is
id: is-01m8sha446w91yhepn1tj950c6
title: CI rust-cache keys rotate with each runner-image rollout
kind: task
status: open
priority: 2
version: 1
labels: []
dependencies: []
created_at: 2026-12-01T19:29:08.230Z
updated_at: 2026-12-01T19:29:08.230Z
---
Post-merge check of #237 (main 6f90fac0, PR runs after it): rust-cache's environment hash includes the runner image's preinstalled Rust (e.g. ubuntu-26.04 20261129.15.1 lists 1.100.0 and 1.100.1), so a PR job on a newer image than main's last push gets a different key (…-b5b437cc vs …-2a50fba8) and misses: 8 of 165 restores in the first 11 PR runs (jobs 142896445278, 142897659676, 142897659375, 142897101935, 142897102221, 142897102802, 142897743212, 142911908497). Self-heals after the next main push on the new image but recurs at each rollout. Options: uninstall preinstalled toolchains before the rust-cache step, or set add-rust-environment-hash-key: false and rely on rust-toolchain.toml (already hashed); either needs scripts/check-supply-chain.mjs to accept the new cache-step shape. Performance only, not correctness.
