---
type: is
id: is-01m8wjvyxfnwayh1p1jqyha5pv
title: "PR #247 B4: Define ownership and deterministic merge for extraction producers"
kind: task
status: in_progress
priority: 2
version: 7
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
  - type: blocks
    target: is-01m8we1wqjwbpnvgrd0px7eeqf
parent_id: is-01m8we1wqjwbpnvgrd0px7eeqf
child_order_hints:
  - is-01m8zdxqr77d6hecjte2jj788f
  - is-01m90ns63np1fxjy90jadkpvmv
hold: null
hold_until: null
created_at: 2026-12-02T23:54:04.590Z
updated_at: 2026-12-04T14:01:57.108Z
started_at: 2026-12-03T00:27:29.823Z
---
Track independent Astra finding B4. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/247#issuecomment-7362480355.

## Notes

Tentative Astra design response: assign one declaration owner per dialect and one edge owner per relationship kind. Reject overlaps before scanning. Apply caps in canonical producer order and encode dependency identities. Test duplicate claims and replay, worker order independence and scoped invalidation. [Decision memo](https://github.com/jlevy/fdu/pull/247#issuecomment-7363193254)
