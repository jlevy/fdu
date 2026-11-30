---
type: is
id: is-01m8q21h38xn9vbmccahbc1n5f
title: Relist a directory made readable, on every backend
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
created_at: 2026-11-30T20:23:49.096Z
updated_at: 2026-11-30T20:23:49.096Z
---
Plan B observation item. When verification updates a directory whose retained listing is incomplete because it was unreadable, and finds it readable, reconcile it on every backend. Today on macOS its contents wait for a change inside it. Verified by a session scenario (mode-000 directory made readable, contents and complete coverage arrive without a write inside it).
