---
type: is
id: is-01m92qenj3agkh303bz2mckqxa
title: Qualify the authored async flag on JavaScript class-expression methods
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92kywpjdyp0vp36cfwreqva
hold: null
hold_until: null
review: null
created_at: 2026-12-05T09:09:38.496Z
updated_at: 2026-12-05T09:56:04.896Z
started_at: 2026-12-05T09:10:45.373Z
closed_at: 2026-12-05T09:56:04.895Z
close_reason: "Draft #438 at 201afa3a passed local make check and hosted CI. Exact original JavaScript and JSX replay matched 2,325 methods and 43 authored async flags in 945 files. Prior outputs stayed byte-compatible in all 945 originals and 48 controls. Astra senior review A verified the exact headed comparison with no findings."
resolution: null
duplicate_of: null
---
Compare immediate authored method facts with TypeScript 5.9.3 and Oxc 0.95 over the 945 existing pinned JS and JSX originals, preserving source keys, spans, lexical owners, admission and zero results. Two independent references found 2325 written immediate methods and 43 async positives in the existing population. Qualify misleading async names, fields, nested and private methods, and invalid suffixes. Keep probe output compatible for existing requests. Generator flags need additional pinned positive originals before qualification.
