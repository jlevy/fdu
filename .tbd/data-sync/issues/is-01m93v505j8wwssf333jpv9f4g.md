---
type: is
id: is-01m93v505j8wwssf333jpv9f4g
title: Qualify written Rust non-associated type alias records
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041p4e7tc34td3rt75bmar
child_order_hints:
  - is-01m93wwver849623n3hzgd297g
  - is-01m93www85yjjca0fkrh748855
hold: null
hold_until: null
created_at: 2026-12-05T19:33:30.416Z
updated_at: 2026-12-05T20:04:01.411Z
started_at: 2026-12-05T19:34:16.701Z
---
Qualify a full authored non-associated type alias item projection with separate pinned rust-analyzer and Syn evidence. A staged native census finds 39 alias records in 21 positive and 128 no-alias originals, with 149 originals total and 5,195 prior function names intact. Preserve item, name, generics, RHS and semicolon spans and lexical source/module/function owner. Keep associated aliases separately counted. Include the hand-labelled fixture, original positive and zero-file evidence, and forged range controls before claiming exactness.

## Notes

Existing pinned tool census finds 39 candidate aliases across 21 positive originals and 128 zero files, with 26 associated aliases separately counted. Two full original files and handlabelled alias fixture have an independent exact sample; no full Syn alias parity claim. Evidence in rust-parity-scope on ext3. Scoped reference/control implementation assigned separately.
