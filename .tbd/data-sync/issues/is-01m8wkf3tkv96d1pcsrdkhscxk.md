---
type: is
id: is-01m8wkf3tkv96d1pcsrdkhscxk
title: "PR #244 B1: preserve control characters in attributed differential witnesses"
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8t6sxwt9ykj21bh33jqpqgc
hold: null
hold_until: null
created_at: 2026-12-03T00:04:32.200Z
updated_at: 2026-12-03T00:05:22.549Z
started_at: 2026-12-03T00:05:22.536Z
---
The follow-up review showed that valid CRLF and form-feed witness lines are rejected during TSV round trip. Preserve record framing and encode special characters.
