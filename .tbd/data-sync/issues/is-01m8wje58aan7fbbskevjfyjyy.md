---
type: is
id: is-01m8wje58aan7fbbskevjfyjyy
title: "PR #254 A1: share the coverage label with the external performance probe"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8whtfhvnr7jaket1aa6p113
hold: null
hold_until: null
review: null
created_at: 2026-12-02T23:46:32.329Z
updated_at: 2026-12-03T00:50:42.968Z
started_at: 2026-12-02T23:53:03.121Z
closed_at: 2026-12-03T00:50:42.968Z
close_reason: "Migrated the probe and both report paths to the shared stable CoverageReason identifiers. Astra verified all eight identifiers and the probe digest. Exact-head PR #254 CI passed at 7ea82f08 (run 47003570769)."
resolution: null
duplicate_of: null
---
Fix the non-exhaustive coverage enum's external match by using a stable label owned by the enum, shared with report rendering.
