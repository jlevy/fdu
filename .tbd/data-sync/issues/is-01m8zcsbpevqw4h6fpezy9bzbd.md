---
type: is
id: is-01m8zcsbpevqw4h6fpezy9bzbd
title: Run pinned Lean native syntax on full release source files
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
review: null
created_at: 2026-12-04T02:05:31.213Z
updated_at: 2026-12-04T02:18:29.688Z
started_at: 2026-12-04T02:07:20.257Z
closed_at: 2026-12-04T02:18:29.687Z
close_reason: "Draft #295 passed Astra review, 21 standard CI jobs in 47249132481, and provenance plus native Lean 4.36.0 jobs in 47249132372 on 34253914. Both complete release files match all five projected name spans. FDU replay on those sources and full Mathlib remain separate work."
resolution: null
duplicate_of: null
---
Use two complete Lean Core modules already bundled in the checksummed Lean 4.36.0 release. Pin full source identities and compare native original declaration name ranges. Keep this native oracle stage separate from FDU scanner coverage and the full Mathlib toolchain.
