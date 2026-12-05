---
type: is
id: is-01m9041npr2dnnm5zcq82rsccb
title: Reach exact TypeScript and TSX entities and relationships
kind: task
status: in_progress
priority: 1
version: 16
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m90jtq88pxaq868zqtrs1rmz
  - is-01m90rwerxbprxftk3qvxakz3g
  - is-01m90tmnydcxab1pqztm553nbm
  - is-01m90zfqz5z9fqck8ghz3a3jj6
  - is-01m911f8c82ztxvktv9kn2n8xr
  - is-01m914txtfvf325byrzh14vzth
  - is-01m918knw410zfws1c4863fae1
  - is-01m91c4qe38dkzcm6sbgw5yhfd
  - is-01m92shcr6c4a0mmqbq5vnf276
  - is-01m92shd48w6j2pdy5z5pkpzbx
  - is-01m930wkg63a34xzjszmr201y3
  - is-01m931qnkjp4fnk790y9p2mgnt
hold: null
hold_until: null
created_at: 2026-12-04T08:52:00.851Z
updated_at: 2026-12-05T12:09:19.217Z
started_at: 2026-12-04T09:20:34.021Z
---
Preserve grouping and distinguish type/value space, cover generic arrows, signatures, JSX contexts and required source/edge properties. Verify tbd, compiler and TSX strata with independent frontend.

## Notes

The TypeScript 5.9.3 and Oxc 0.95.0 frontends agree on 1,491 top-level declaration records across all 391 original TS files. The bounded probe still misses 706. Keep TSX and JS dialect decisions explicit and qualify nested declarations, attributes and links independently.
