---
type: is
id: is-01m8t22mkbawymcxwx1yj9ekbr
title: Treat Lake's .lake/packages as vendored code
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - lean
  - code-analysis
dependencies: []
parent_id: is-01m8q1v1b1rfe7xawc79a4w5xp
created_at: 2026-12-02T00:22:08.742Z
updated_at: 2026-12-02T00:22:08.742Z
---
Lake clones every dependency of a Lean project, Mathlib included, under .lake/packages/, so a downstream project's --analyze code total counts Mathlib's 1.6 million code lines as its own. classify::file_type_detection::flags marks a path vendored when a component is vendor, vendored, third_party, third-party, or node_modules; .lake/packages is the same thing for Lake and belongs with them. Decide whether the rule is the two-component .lake/packages (preferred: .lake alone also holds the project's own build output, which is not vendored) and add it with a test, a CHANGELOG line, and the classification fingerprint bump that follows. Raised as a suggestion in review A of #239.
