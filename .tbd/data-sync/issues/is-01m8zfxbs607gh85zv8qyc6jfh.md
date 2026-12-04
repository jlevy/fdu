---
type: is
id: is-01m8zfxbs607gh85zv8qyc6jfh
title: Replay complete bounded Rust function envelopes
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
created_at: 2026-12-04T03:00:08.101Z
updated_at: 2026-12-04T03:01:47.254Z
started_at: 2026-12-04T03:01:47.252Z
---
Retain complete original Rust item, name, parameter and body ranges only after the shared lexer proves the bounded envelope closes. Compare the supported slice, including a function in a real FDU file, with rust-analyzer and rustfmt across splits. Preserve the separate whole-file name observer.
