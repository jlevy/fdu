---
type: is
id: is-01m8qryaktcwsyxgqtxtqwvw9w
title: "PR #235 E3: recent is its own ranked view, not a preset of files --sort time"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qry7ew5vh6xb49spfayavb
hold: null
hold_until: null
created_at: 2026-12-01T03:04:01.402Z
updated_at: 2026-12-01T03:04:12.800Z
started_at: 2026-12-01T03:04:12.800Z
---
Medium. Coordinator decision: recent is its own ranked view; files --sort time stays pure. query_report.rs:65, fdu-design-principles.md:639-642, SKILL.md:302-305, usage.md:153, cli.rs:261. Review: https://github.com/jlevy/fdu/pull/235#issuecomment-7299157528
