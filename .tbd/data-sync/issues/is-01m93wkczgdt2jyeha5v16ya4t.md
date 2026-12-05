---
type: is
id: is-01m93wkczgdt2jyeha5v16ya4t
title: "PR #377 B1: Match declared class heritage admission across decorator positions"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m91g2xghb38dtr8jnk5rmkx4
hold: null
hold_until: null
review: null
created_at: 2026-12-05T19:58:50.862Z
updated_at: 2026-12-05T20:00:02.799Z
started_at: 2026-12-05T19:59:56.097Z
closed_at: 2026-12-05T20:00:02.799Z
close_reason: "Verified exact #377 by Astra C and hosted native corpus. Marked dispositions: https://github.com/jlevy/fdu/pull/377#issuecomment-7444444070 https://github.com/jlevy/fdu/pull/377#issuecomment-7444444367"
resolution: null
duplicate_of: null
---
Native Oxc enters the class ambient state when decorators precede export, while direct decorators and decorators after export retain the enclosing state in the heritage expression. Exact Astra C verifies red at a76e712e and green at 644b0f58. See https://github.com/jlevy/fdu/pull/377#issuecomment-7444362231.
