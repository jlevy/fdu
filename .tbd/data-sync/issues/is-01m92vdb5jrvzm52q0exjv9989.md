---
type: is
id: is-01m92vdb5jrvzm52q0exjv9989
title: Honor generator annotation scopes in written Python alias validation
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92rwkq53srwzvpnt8t5azst
hold: null
hold_until: null
created_at: 2026-12-05T10:18:49.393Z
updated_at: 2026-12-05T10:23:34.957Z
started_at: 2026-12-05T10:23:34.956Z
---
PR #439 Review B1 at ca112847. Match pinned CPython admission for await in generator body, filters and later iterables in alias RHS, bounds and constraints. The first iterable inherits the outer scope. Retain rejection of walrus and yield where required and cover nested scopes. https://github.com/jlevy/fdu/pull/439#issuecomment-7436346921
