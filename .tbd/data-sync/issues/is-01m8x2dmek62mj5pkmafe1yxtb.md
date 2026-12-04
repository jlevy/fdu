---
type: is
id: is-01m8x2dmek62mj5pkmafe1yxtb
title: Implement the full-scope graph writer and export request
kind: feature
status: open
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies:
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8zkfz5c548rjd2k5sp8bxjv
  - is-01m90mdbk58egqf467g010y08q
created_at: 2026-12-03T04:25:52.337Z
updated_at: 2026-12-04T13:38:00.932Z
---
Implement the explicit graph export request over the prepared inventory, with document/stream equivalence, portable joins, complete and partial outcomes, and bounded streaming as specified in the graph contract. Exercise both structural schemas and the cross-record verifier, measure large-dump memory and throughput, and cross-check response keys and totals with Rust, CLI, and Python report requests.
