---
type: is
id: is-01m8zc765sfxgj2fmvj0b6whym
title: Replay function names in the complete pinned FDU Rust file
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
created_at: 2026-12-04T01:55:35.736Z
updated_at: 2026-12-04T02:13:45.867Z
started_at: 2026-12-04T01:56:13.848Z
closed_at: 2026-12-04T02:13:45.866Z
close_reason: "Draft #294 passed Astra and 21 standard CI jobs on reviewed 2ffca8f4 in 47248518869. The complete pinned FDU file matches 16 native function-name spans, with 4 synthetic cases and 8 oracle controls also checked."
resolution: null
duplicate_of: null
---
Compare the bounded Rust function-name observer with the native reference on the complete pinned admission.rs, including cfg test names. Retain matched name spans and code metric equality across streamed input; full entity ranges and broader corpus coverage stay separate.
