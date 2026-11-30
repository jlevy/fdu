---
type: is
id: is-01m8q15n6aybnje70nj8ggft1r
title: "Research code structure extraction: SLOC treemap rollups, symbol extraction, LSP and semantic indexers"
kind: task
status: in_progress
priority: 2
version: 2
delegate: claude-code@spud10
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-11-30T20:08:35.776Z
updated_at: 2026-11-30T20:08:41.838Z
started_at: 2026-11-30T20:08:41.836Z
---
Research how fdu should go beyond file/byte/code-line rollups: treemap-ready rollups by files, bytes, and code lines; extraction of structural elements (types, classes, functions, docstrings) and edges (imports, calls, type references) for Python, TypeScript, Rust, and Lean 4, extensible; a concise normalized JSON export for visualizers; and what to build on fdu versus delegate to LSP servers, SCIP indexers, tree-sitter, or Rust-native front ends. Speed and per-file incremental update are the governing constraints. Also refresh the existing code-analysis research docs and cross-link them.
