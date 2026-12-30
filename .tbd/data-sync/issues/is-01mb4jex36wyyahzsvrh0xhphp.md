---
type: is
id: is-01mb4jex36wyyahzsvrh0xhphp
title: "PR #519 A14: Filtered and enriched graph exports need a versioned wire contract"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:52:15.845Z
updated_at: 2026-12-30T23:13:22.697Z
closed_at: 2026-12-30T23:13:22.697Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:469-471; docs/machine-output.md:442-470; release-process.md:494-495. Do not mutate fdu.graph/1 inventory.scope without an extension point; negotiate fdu.graph/2 for filtered/enriched exports while keeping unfiltered fdu.graph/1 unchanged, with old-reader fixtures and machine-checked delta table.
