---
type: is
id: is-01m92qenj3agkh303bz2mckqxa
title: Qualify the authored async flag on JavaScript class-expression methods
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92kywpjdyp0vp36cfwreqva
hold: null
hold_until: null
created_at: 2026-12-05T09:09:38.496Z
updated_at: 2026-12-05T09:10:45.374Z
started_at: 2026-12-05T09:10:45.373Z
---
Compare immediate authored method facts with TypeScript 5.9.3 and Oxc 0.95 over the 945 existing pinned JS and JSX originals, preserving source keys, spans, lexical owners, admission and zero results. Two independent references found 2325 written immediate methods and 43 async positives in the existing population. Qualify misleading async names, fields, nested and private methods, and invalid suffixes. Keep probe output compatible for existing requests. Generator flags need additional pinned positive originals before qualification.
