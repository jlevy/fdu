---
type: is
id: is-01m93zmt3jg6f8ew77j39spqk5
title: Qualify Lean imported parser context beyond fixed Init
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041py4wz2r8j3f43ncngbp
created_at: 2026-12-05T20:52:02.801Z
updated_at: 2026-12-05T20:52:02.801Z
---
The native declaration candidate rejects 21 pinned Init/Data files with fixed-Init parser diagnostics after scope handling was corrected. Independently identify grammar extensions supplied by imported modules and test a trusted, explicitly selected parser environment. Preserve native diagnostic and source denominators, especially parser-extension controls and the Mathlib holdout. Keep no-execution of input and packaging decisions explicit. Evidence lean-native-scope-corrections.
