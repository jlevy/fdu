---
type: is
id: is-01m8qmzzmx32305jyrv2spz2m6
title: Cross-file link pass, relationship edges, and imports view
kind: task
status: open
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-01T01:55:01.403Z
updated_at: 2026-12-01T05:58:20.280Z
---
Phase 3 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, sections Relationships and Link pass). In-file edges are already resolved by the scanners (fdu-7osi) and shown in the graph (fdu-1a5s); this bead resolves the rest at report time. Resolve each cached import to a file in the tree: Python relative imports and absolute imports from package roots (__init__.py, pyproject.toml source roots); JavaScript and TypeScript relative specifiers with extension and index rules plus tsconfig baseUrl and paths; Rust mod name; to name.rs or name/mod.rs and use crate:: against that module tree; Lean module names under the Lake source directory. Then resolve each pending extends, implements, uses_type, calls, and references edge to the named entity in the target file; method calls on values resolve only with exactly one candidate in the importing closure, otherwise ambiguous. Each edge records resolution and via syntax. The pass is a pure function of current per-file records, never cached, runs only when cross-file edge kinds are requested, and is bounded by an edge budget that counts what it drops. Adds the bounded imports view on every surface, with goldens and Python parity.
