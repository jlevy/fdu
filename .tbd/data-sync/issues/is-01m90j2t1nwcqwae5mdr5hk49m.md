---
type: is
id: is-01m90j2t1nwcqwae5mdr5hk49m
title: Qualify nested absolute paths inside grouped Rust use trees
kind: task
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m9041p4e7tc34td3rt75bmar
created_at: 2026-12-04T12:57:18.132Z
updated_at: 2026-12-04T12:57:18.132Z
---
The independent native use-leaf fixture admits use {::a::B}; but pinned Syn 2.0.119 retains it as Item::Verbatim. Initial candidate correctly refuses the entire source, including any earlier supported use rows. Qualify a native AST representation or explicit parser-backed adapter for this form, add collision and mixed-prefix controls, then rerun the exact 149-original denominator and held-out fixtures. Do not silently skip the use or treat native-only acceptance as candidate parity.
