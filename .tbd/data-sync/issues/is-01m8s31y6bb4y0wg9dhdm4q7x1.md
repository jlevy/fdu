---
type: is
id: is-01m8s31y6bb4y0wg9dhdm4q7x1
title: Rust structure scanner
kind: task
status: in_progress
priority: 3
version: 6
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
updated_at: 2026-12-04T09:20:33.923Z
started_at: 2026-12-04T09:20:33.921Z
---
Layer 7 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md). The Rust scanner in the framework from fdu-7osi, emitting the plan's entity model and relationships for Rust: mod, struct, enum and variants, union, trait, impl named by trait and type, fn and methods, fields, type, const, static, macro_rules and macro; ///, //!, /** */, and #[doc]; use trees, mod name;, and extern crate; supertraits, impl Trait for Type, derive lists, uses_type, and calls. The look-ahead buffer names `impl<T: A<B>> Trait for Type where ...` at its {. Hazards: raw strings, r# identifiers, where clauses, nested block comments, lifetimes against char literals, closures, macro bodies. Tier 1 fixtures under structure-project/rust with .entities goldens written first, including the crate/ multi-file project; accuracy through fdu-mxr2 on this repository, Rust library/, and ripgrep, with public items and docs checked against ra_ap_syntax. The tier 2 mod-reachability check needs the link pass and lands with fdu-qkpq.
