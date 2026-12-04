---
type: is
id: is-01m90wkp2v2m7akk6sdk38t4s9
title: Qualify isolated TypeScript alias-reference bindings
kind: task
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90tmnydcxab1pqztm553nbm
child_order_hints:
  - is-01m90yrd1g6h1bfm2aq60d2jbw
hold: null
hold_until: null
review: null
created_at: 2026-12-04T16:01:16.890Z
updated_at: 2026-12-04T17:16:45.228Z
started_at: 2026-12-04T16:01:30.975Z
closed_at: 2026-12-04T17:16:45.227Z
close_reason: null
resolution: null
duplicate_of: null
---
Use the pinned public TypeScript Program and TypeChecker in a single-file noLib/noResolve host to classify all 1,618 authored alias RHS references already qualified by PR #345. Preserve each exact original anchor, in-file declaration and type-parameter identities, source import bindings, qualified-name segment evidence, and explicit unavailable results. Replay all registered original cohorts and the separate zero witness, with independent labeled controls. Keep module, project, and runtime target resolution outside this proof. Branch codex/native-ts-alias-binding-oracle.

## Notes

Local-only commit ae571440dbfcff14fb127d9f0db249662a4acfda on codex/native-ts-alias-binding-oracle, based on #345 fca7d603. Six new binding control groups and four inherited alias-reference groups pass with Node 24.18.0, TypeScript 5.9.3, and Oxc 0.95.0. All 403 originals retain 1,618 qualified references and 2,061 name segments. Terminal observations: 1,471 in-file declarations, 39 alias type parameters, 14 source import bindings, 94 unavailable (69 beyond import boundaries, 25 without authored compiler symbols). Exact tbd CLI/count gate and the full dialect harness passed with the later existing CommonJS probe. An initial rehearsal used an older worker that lacked --member-keys; it was replaced with the existing current binary without building. Atomic-write audit, syntax checks, pinned Flowmark docs-format, and diff check pass. Durable evidence is typescript-alias-bindings/summary.json and five hashed receipts in the task evidence directory. Scope decision: preserve all compiler-returned named declaration sites, including mixed type/value declarations and the labeled semantically invalid duplicate-alias observation; production graph admission remains separate. Await coordinator merge-up, independent review, push and fresh CI. Full make check was outside the delegated no-build scope. No push, dependency installation, or engine build performed.

Draft #349 exact 327c74f946eb75e9aca4ff58e4ca860a1b6278d0 passed all 23 hosted checks. Independent senior plus correctness review and follow-up cleared the mixed import boundary. Five original receipts stayed byte-identical. The independent Oxc candidate is separately tracked in fdu-68tl.
