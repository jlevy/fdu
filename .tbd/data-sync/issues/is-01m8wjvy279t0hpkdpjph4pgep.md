---
type: is
id: is-01m8wjvy279t0hpkdpjph4pgep
title: "PR #247 B2: Carry inventory freshness and coverage in graph exports"
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8we1wqjwbpnvgrd0px7eeqf
parent_id: is-01m8we1wqjwbpnvgrd0px7eeqf
hold: null
hold_until: null
created_at: 2026-12-02T23:54:03.718Z
updated_at: 2026-12-03T04:26:09.327Z
started_at: 2026-12-03T00:27:29.796Z
---
Track independent Astra finding B2. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/247#issuecomment-7362480355.

## Notes

Tentative Astra design response: reuse inventory status, provenance and control coverage from the prepared state. Report transport completion, requested-unit coverage, freshness and oracle qualification separately. An unreadable directory can have no known failed file open and an unknown unseen-file count. Test missing trailers and incomplete inventories. [Decision memo](https://github.com/jlevy/fdu/pull/247#issuecomment-7363193254)
