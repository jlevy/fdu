---
type: is
id: is-01m8qmzzmx32305jyrv2spz2m6
title: Edges as written, bounded link pass, and imports view
kind: task
status: open
priority: 3
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-01T01:55:01.403Z
updated_at: 2026-12-01T01:55:35.958Z
---
Phase 3 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md). Resolve each cached import as written to a file in the tree at report time: Python relative imports and absolute imports from package roots (__init__.py, pyproject.toml source roots); TypeScript and JavaScript relative specifiers with extension and index rules plus tsconfig baseUrl and paths; Rust mod name; to name.rs or name/mod.rs and use crate:: against that module tree; Lean module names under the Lake source directory. Each edge records resolution (resolved, ambiguous, external, unresolved) and via syntax; calls are matched by name within the importing closure and labelled name_match. The pass is a pure function of current per-file records, never cached, and bounded by an edge budget that counts what it drops. Adds the bounded imports view on every surface, with goldens and Python parity.
