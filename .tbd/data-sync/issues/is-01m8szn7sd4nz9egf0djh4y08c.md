---
type: is
id: is-01m8szn7sd4nz9egf0djh4y08c
title: "PR #229 B2: The plan's Python and Metabrowser route to the graph exists in no serving lifecycle"
kind: bug
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8szmkz0q619tg1gvhwdgkv5
created_at: 2026-12-01T23:39:52.492Z
updated_at: 2026-12-01T23:39:52.492Z
---
Review B, High. Pages are opened-root continuations, an opened root runs no analyzers, and Metabrowser's provider plan forbids parsing reports or a second inventory. State the Python surface (one-shot report or Index.report, bounded, no pages), move paged graph reads to fdu-77wc, and rewrite How Metabrowser gets it with mb-hej8.
