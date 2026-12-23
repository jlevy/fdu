---
type: is
id: is-01majcc100s8kf21rs35e3sqy3
title: Add comprehensive mathlib4 multi-granularity & layered ThemeRiver visual suite
kind: feature
status: in_progress
priority: 2
version: 2
delegate: antigravity-c080debd@spud10.local
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-23T21:19:30.302Z
updated_at: 2026-12-23T23:34:24.373Z
started_at: 2026-12-23T23:34:24.372Z
---
After stabilizing VizDoc (fdu-3h35), build a custom visual suite targeting https://github.com/leanprover-community/mathlib4 as a real-world extreme-scale Lean 4 case study (thousands of merged PRs, thousands of files/modules across multi-level namespace hierarchies, and dense mathematical dependency graphs).

Key design goals:
1. Reusable Code River / ThemeRiver storyline layer: show repository composition and evolution over time across entity types (theorems, lemmas, defs, structures, classes, instances, tactics, docs/blueprints) and mathematical domains, designed so other analytical layers (PR merge waves, dependency shocks, namespace splits, milestone markers, sorry frontiers) can composite cleanly on top.
2. Multi-granularity package & namespace interdependencies: drill smoothly from macro mathematical areas (Algebra, Analysis, Topology, CategoryTheory, MeasureTheory, NumberTheory, LinearAlgebra, etc.) through intermediate package tiers down to individual Lean modules and declarations, powered by VizDoc for Retina code inspection.
3. Multi-plate comprehensive view: combine several specialized views so a reader can grasp overall complexity, coupling hubs, PR-driven historical waves, and mathematical stratification across thousands of modules without losing clarity.
