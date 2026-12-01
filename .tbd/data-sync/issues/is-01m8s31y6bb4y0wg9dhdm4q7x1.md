---
type: is
id: is-01m8s31y6bb4y0wg9dhdm4q7x1
title: Rust structure scanner
kind: task
status: open
priority: 3
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8r2wr8mmtbk9qp4y1jqg7vy
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-01T15:19:59.946Z
updated_at: 2026-12-01T15:20:02.099Z
---
The Rust scanner in the framework from fdu-7osi, emitting the plan's entity model and relationships for Rust (mod, struct, enum and variants, union, trait, impl named by trait and type, fn and methods, fields, type, const, static, macro_rules and macro; ///, //!, /** */, #[doc]; use trees, mod name;, extern crate; supertraits, impl Trait for Type, derive lists, uses_type, calls). Hazards: raw strings, r# identifiers, where clauses, nested block comments, lifetimes against char literals, closures, macro bodies. Tier 1 fixtures under structure-project/rust with .entities goldens written first, including the crate/ multi-file project; the tier 2 mod-reachability self-check on this repository; accuracy through fdu-mxr2 on this repository, Rust library/, and ripgrep.
