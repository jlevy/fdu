---
type: is
id: is-01m90ehpp89az0s7j3k1x40z6x
title: Qualify independent Syn Rust function envelopes on all pinned originals
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041p4e7tc34td3rt75bmar
hold: null
hold_until: null
created_at: 2026-12-04T11:55:31.911Z
updated_at: 2026-12-04T11:55:53.329Z
started_at: 2026-12-04T11:55:53.328Z
---
Exploration-only Syn candidate over original source bytes, with complete item/name/parameter/body-or-semicolon/lexical-owner records. Compare every ordered field independently against the retained rust-analyzer oracle on 149 pinned original files, preserve 5195 names, and reject missing, duplicate, changed, partial or stale evidence. Cover BOM/shebang/CRLF, docs/attributes, nested and associated items, semicolon declarations, large bodies and raw identifiers. No production core dependency or public graph behavior.
