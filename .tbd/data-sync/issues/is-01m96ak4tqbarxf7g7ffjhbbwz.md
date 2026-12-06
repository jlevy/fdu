---
type: is
id: is-01m96ak4tqbarxf7g7ffjhbbwz
title: Reject invalid paired metadata in captured graph qualification
kind: bug
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
hold: null
hold_until: null
created_at: 2026-12-06T18:41:51.446Z
updated_at: 2026-12-06T18:42:18.279Z
started_at: 2026-12-06T18:42:18.278Z
---
Exact #429 correctness review D1 (https://github.com/jlevy/fdu/pull/429#issuecomment-7462680714) reproduces successful qualification of invalid metadata.json while the JSON/JSONL graph exports are structurally validated. Validate the metadata document before stateful framing and identity checks, and compare shared JSON facts with value types preserved. Preserve capture-token and generated-at normalization. Replay a valid shared capture and frozen malformed metadata controls, obtain independent review of the forward fix, and verify exact gated PR and release plan linkage.
