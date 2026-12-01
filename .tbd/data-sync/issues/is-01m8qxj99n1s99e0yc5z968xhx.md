---
type: is
id: is-01m8qxj99n1s99e0yc5z968xhx
title: Supply-chain check misses action uses in flow-style steps or under quoted keys
kind: bug
status: open
priority: 2
version: 1
labels:
  - ci
dependencies: []
created_at: 2026-12-01T04:24:49.717Z
updated_at: 2026-12-01T04:24:49.717Z
---
Found while addressing PR #237 review A1. parseActionUses (scripts/check-supply-chain.mjs) matches only ^\s*-?\s*uses:\s*(...) lines, so '- { uses: owner/action@v1 }' and '- "uses": owner/action@v1' (and 'uses :' with a space) are valid YAML that GitHub runs but the pin, signature and age checks never see. usesGeneralCache's actions/cache and cache: tests have the same gap for quoted keys. PR #237 closes it for rust-cache only (any non-comment mention must be a validated block-style uses: line). Fix: fail closed on any non-comment line that mentions uses in a form other than a block-style 'uses: <value>' entry (quoted key, spaced key, flow mapping), or parse workflow YAML; add negative tests. Pre-existing on main f7e82cf1.
