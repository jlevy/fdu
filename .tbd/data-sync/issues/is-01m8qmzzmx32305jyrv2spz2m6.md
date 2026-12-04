---
type: is
id: is-01m8qmzzmx32305jyrv2spz2m6
title: Configuration records, cross-file link pass, and imports preset
kind: task
status: open
priority: 3
version: 18
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: null
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8qbdbgeqndxjz34yt7wa2eg
  - type: blocks
    target: is-01m8x2dmek62mj5pkmafe1yxtb
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m90n2eps8qrz7c8q496dq280
  - is-01m90njzaasmc1mzm57jes3v96
  - is-01m90pqgnsygfbb2qk5bk8yw6m
hold: null
hold_until: null
created_at: 2026-12-01T01:55:01.403Z
updated_at: 2026-12-04T14:18:30.968Z
started_at: 2026-12-03T03:22:58.179Z
---
Implement layer 10 from the Relationships, Link Pass, Bounds and Defaults, and layer 10 delivery sections of the code-structure scanner plan. Extract bounded configuration records and resolve references for kept sources within each requested root. Bound the direct and transitive work and report budget_exhausted when the bound intervenes.

Add the imports section and preset under the shared request model. Use the plan’s static resolver, configuration patterns, test fixtures and per-language qualification. Calls, which need their own evidence and bounds, remain downstream.
