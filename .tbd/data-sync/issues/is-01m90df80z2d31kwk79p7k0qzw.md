---
type: is
id: is-01m90df80z2d31kwk79p7k0qzw
title: Exercise guarded Rust parser facts at the index commit boundary
kind: task
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m90b4m10ygr27d3b4vjab2jg
created_at: 2026-12-04T11:36:42.782Z
updated_at: 2026-12-04T11:36:42.782Z
---
Connect an isolated native parser to the real FDU verification callback using a bounded Rust client. Stage a correlated source-fact witness and release it only after the matching index observation is accepted. Prove request timeout/child failure recovery and stale-revision rejection. Production record ownership and artifact packaging remain separate acceptance.
