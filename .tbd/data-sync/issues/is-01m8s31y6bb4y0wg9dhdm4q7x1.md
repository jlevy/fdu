---
type: is
id: is-01m8s31y6bb4y0wg9dhdm4q7x1
title: Rust structure scanner
kind: task
status: in_progress
priority: 3
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8r2wr8mmtbk9qp4y1jqg7vy
  - type: blocks
    target: is-01m9041p4e7tc34td3rt75bmar
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8z7svxxhpk1ny1nphzw1qkx
hold: null
hold_until: null
created_at: 2026-12-01T15:19:59.946Z
updated_at: 2026-12-04T09:20:39.920Z
started_at: 2026-12-04T09:20:33.921Z
---
Implement layer 7 of the code-structure scanner plan in the shared framework from fdu-7osi. Emit modules, structs, enums and variants, unions, traits, impls, functions and methods, fields, type aliases, constants, statics, and source macros. Preserve supported Rust doc comments and doc attributes. Collect imports from use trees, external module declarations and extern crate. Collect supertrait, implementation, derive, and signature type occurrences. Call edges are later semantic work. Test raw strings, raw identifiers, nested generic where clauses, block comments, lifetime versus character tokens, closures, and macro bodies. Freeze syntax fixture and original-file evidence first. Resolve crate modules and dependency aliases under fdu-qkpq and fdu-rfl4.
