---
type: is
id: is-01m93yfdzqxw5096jsyneq39ae
title: "PR #453 A1: Require original Lean declaration order in strict replay"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93x78cs9sd34tes8wf9pped
hold: null
hold_until: null
review: null
created_at: 2026-12-05T20:31:37.973Z
updated_at: 2026-12-05T22:44:35.609Z
started_at: 2026-12-05T20:32:27.579Z
closed_at: 2026-12-05T22:44:35.608Z
close_reason: "Lean declaration order and persistent input provenance repairs confirmed independently at #453 current 19d06076; exact full make check and successful current general, Lean, and native workflows. Marked owner A disposition published."
resolution: null
duplicate_of: null
---
Independent comparator review reverses every FDU result while preserving the same 90 records; the initial strict gate succeeds because Counter equality ignores order. Keep missing and extra counts as diagnostics, but report source ordering differences and fail strict qualification. Add a committed reversed-order control.
