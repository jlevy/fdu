---
type: is
id: is-01m8qmzzmx32305jyrv2spz2m6
title: Configuration records, cross-file link pass, and imports preset
kind: task
status: in_progress
priority: 3
version: 10
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8qbdbgeqndxjz34yt7wa2eg
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-12-01T01:55:01.403Z
updated_at: 2026-12-03T03:25:53.403Z
started_at: 2026-12-03T03:22:58.179Z
---
Layer 10 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, sections Relationships and Link Pass).

- Configuration records: in the content pass, the structure unit extracts the keys resolution needs, cached and fingerprinted like any record: pyproject.toml source roots (setuptools package-dir and packages.find.where, maturin python-source, Hatch wheel packages, Poetry packages); tsconfig.json, tsconfig.*.json, and jsconfig.json compilerOptions.baseUrl, paths, and extends, plus package.json workspace names; Cargo.toml [package] name, [lib] path, [[bin]] path; lakefile.toml srcDir and roots; from lakefile.lean only the package root, with a coverage note. Use bounded lexical readers for the names and patterns registered in the current configuration table. extends chains are followed across records, at most eight levels and never round a cycle. Adding the extractors moves code-structure-v1's version.
- Link pass: at report time, from per-file records only, configuration included, never cached. Resolve imports (Python name.py, name/__init__.py, name.pyi, name/__init__.pyi, then compiled extensions, so from . import _native resolves to _native.pyi; JS/TS relative specifiers with extension and index rules, then paths and baseUrl; Rust mod, use crate::, and in-tree crates by package name; Lean module names under the source directories), then each pending relationship edge to an entity in the target file. Ambiguous method calls record their candidate count. Report resolved, ambiguous, external, unresolved, or budget_exhausted outcomes with the applicable evidence.
- Resolve edges for kept sources and bound direct and transitive import visits and candidate work per requested root. Report budget_exhausted when the bound prevents resolution.
- Adds the imports preset (graph --entity-depth 0 --edges imports, restricted to files) on every surface, with goldens and Python parity, and the tier 2 resolution checks on this repository (every .rs file reached through mod edges; every relative and fdu. import resolved).
