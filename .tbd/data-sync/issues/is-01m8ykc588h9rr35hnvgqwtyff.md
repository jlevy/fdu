---
type: is
id: is-01m8ykc588h9rr35hnvgqwtyff
title: Replay FDU lexical and fixture metrics against native language frontends
kind: task
status: open
priority: 2
version: 16
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041mekpr7n2p5sqs8sj2pv
parent_id: is-01m8q1w3b40gpyej8z0r9htgzd
child_order_hints:
  - is-01m8z2v62fj45cfqh10s3h1858
  - is-01m8z65f045t0t0hsvyjgx233w
  - is-01m8z6n5angvw6s3ae7233et1p
  - is-01m8zc765sfxgj2fmvj0b6whym
  - is-01m8zcsbpevqw4h6fpezy9bzbd
  - is-01m8ze51ze2g2h3ex6h3vm0kfp
  - is-01m8ze52anzchxh2729dr6xt3j
  - is-01m8zfpx13wp0m43q5msmbn017
  - is-01m8zfvp2kmff6yj8z1cwecc3j
  - is-01m8zfxbs607gh85zv8qyc6jfh
  - is-01m8zh93jbjzmm8w2wmy3p2arp
  - is-01m8zjk6nm1nqpapw9ga4pz4ba
  - is-01m8zjk715qdyykzt9w2w6bmtc
  - is-01m8zk43rk0gb3c0zn4rf3sw7f
created_at: 2026-12-03T18:41:24.229Z
updated_at: 2026-12-04T08:51:59.569Z
---
Build a test-only normalized byte-span and metric projection, starting with CPython and the production Python event stream. Compare identical fixtures through the native reference frontend and FDU. Require exact supported spans, projected counts, and source identities. Pin adapter, frontend, dialect, inputs, encoding and mapping. Run the same check on registered corpus strata and separate agreement from exclusions, unsupported source, and known recovery limits. Extend to JavaScript, TypeScript, Rust and Lean as each scanner arrives, then backfill the existing line-count dialects without claiming coverage before each adapter is validated.
