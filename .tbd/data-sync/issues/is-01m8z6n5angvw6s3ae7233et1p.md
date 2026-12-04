---
type: is
id: is-01m8z6n5angvw6s3ae7233et1p
title: Run pinned native Lean parser witnesses in hosted CI
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
  - lean
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
review: null
created_at: 2026-12-04T00:18:22.164Z
updated_at: 2026-12-04T01:44:03.453Z
started_at: 2026-12-04T00:19:21.876Z
closed_at: 2026-12-04T01:44:03.452Z
close_reason: "Draft #287 passed standard CI 47240339605 and native Lean 4.36.0 replay 47240339647 on 80a2a6a6. Native checks include both standalone sources, the pinned Mathlib header and refusal controls."
resolution: null
duplicate_of: null
---
Check declaration and namespace positions in the two standalone Lean fixtures and imports in the pinned Mathlib header. Use a final, cooled Lean release with a verified asset in read-only hosted CI. Label header-only and fixture-only coverage. The full pinned Mathlib source and its matching compiled imports, scanner agreement, and performance remain separate.
