---
type: is
id: is-01m8szng0cd1kabs0mp0rtjnq6
title: "PR #229 B21: Compile the token sink away when structure is not requested, and keep structure tallies out of inline per-unit tallies"
kind: bug
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8szmkz0q619tg1gvhwdgkv5
created_at: 2026-12-01T23:40:00.906Z
updated_at: 2026-12-01T23:40:00.906Z
---
Review B, suggestion. A generic sink compiled to nothing, and structure tallies held out of MetricTally's inline per-unit structs, so --analyze=code pays nothing.
