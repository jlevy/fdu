---
type: is
id: is-01m8qryaktcwsyxgqtxtqwvw9w
title: "PR #235 E3: recent is its own ranked view, not a preset of files --sort time"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qry7ew5vh6xb49spfayavb
hold: null
hold_until: null
created_at: 2026-12-01T03:04:01.402Z
updated_at: 2026-12-01T04:00:44.984Z
started_at: 2026-12-01T03:04:12.800Z
closed_at: 2026-12-01T04:00:44.984Z
close_reason: "Fixed in 0cf3a8ad and 749724c5 (PR #235 E3): recent is its own ranked view everywhere; plan update deferred to fdu-oabb."
resolution: null
duplicate_of: null
---
Medium. Coordinator decision: recent is its own ranked view; files --sort time stays pure. query_report.rs:65, fdu-design-principles.md:639-642, SKILL.md:302-305, usage.md:153, cli.rs:261. Review: https://github.com/jlevy/fdu/pull/235#issuecomment-7299157528
