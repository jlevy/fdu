---
type: is
id: is-01m8wdv1x2qmcyr8m9qzs5rptv
title: Require a compatibility decision for machine-output schema bumps
kind: task
status: closed
priority: 2
version: 4
delegate: claude-code@spud10
labels: []
dependencies: []
hold: null
hold_until: null
review: null
created_at: 2026-12-02T22:26:12.001Z
updated_at: 2026-12-02T22:51:14.165Z
started_at: 2026-12-02T22:26:18.953Z
closed_at: 2026-12-02T22:51:14.164Z
close_reason: null
resolution: null
duplicate_of: null
---
Document when to retain or bump a machine-output schema, how to consolidate changes before publication, how reviewers record the decision, and why fdu.report/14 is proposed in PR #247. Spell each schema identifier in full.

## Notes

PR #247 documents the published-contract comparison, explicit retain/bump decision, one draft number per schema family, full identifiers, and release-preparation review. Existing metadata-only tree fixtures show why fdu.report/14 carries a new contract after fdu.report/13. Checked links, Markdown format, and the canonical identifiers across current and historical plans. Latest guided review and all references verified at 7feaa84e.
