---
type: is
id: is-01m8wkf3tkv96d1pcsrdkhscxk
title: "PR #244 B1: preserve control characters in attributed differential witnesses"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8t6sxwt9ykj21bh33jqpqgc
hold: null
hold_until: null
review: null
created_at: 2026-12-03T00:04:32.200Z
updated_at: 2026-12-03T00:38:43.187Z
started_at: 2026-12-03T00:05:22.536Z
closed_at: 2026-12-03T00:38:43.187Z
close_reason: "PR #244 Astra A/B repairs covered by Python 3.12/3.14 self-tests and 21 passing exact-head CI jobs at 3d0e07a7. The hardened corpus run retains the existing Metabrowser JavaScript issue as separate work under fdu-x189."
resolution: null
duplicate_of: null
---
The follow-up review showed that valid CRLF and form-feed witness lines are rejected during TSV round trip. Preserve record framing and encode special characters.
