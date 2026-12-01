---
type: is
id: is-01m8qvhj6qhcsjcf5wnmeg0kx6
title: "PR #236 B1: toolchain cool-off and digest check the policy's manifest URL, not the pinned release"
kind: bug
status: closed
priority: 1
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qvhhjxkgaa2px475f9ejt1
hold: null
hold_until: null
created_at: 2026-12-01T03:49:28.919Z
updated_at: 2026-12-01T04:51:45.432Z
started_at: 2026-12-01T03:49:35.467Z
closed_at: 2026-12-01T04:51:45.432Z
close_reason: "Fixed in 5df8fee7: manifest URL derived from version, entry must agree, rustc version and beta date checked; tests + reviewer probe replayed (exit 1). Disposition: https://github.com/jlevy/fdu/pull/236#issuecomment-7301170850"
resolution: null
duplicate_of: null
---
Medium (security). scripts/check-supply-chain.mjs:885-905 (verifyBootstrap), supply-chain-policy.json:101-120, AGENTS.md:193-196. verifyBootstrap fetches the free-form manifest URL; nothing ties it to version. Reviewer moved pin to 1.100.1 everywhere incl. policy version, left manifest/sha256 at 1.100.0: exit 0 though 1.100.1 (2026-11-27) is inside the cool-off. Fix: derive URL from version, require manifest to agree, check [pkg.rustc] version equals the pin. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7300015807
