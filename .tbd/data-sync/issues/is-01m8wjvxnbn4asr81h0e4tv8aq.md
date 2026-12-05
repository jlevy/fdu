---
type: is
id: is-01m8wjvxnbn4asr81h0e4tv8aq
title: "PR #247 B1: Specify shared report and export file keys and inventory revision"
kind: task
status: in_progress
priority: 2
version: 6
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8we1wqjwbpnvgrd0px7eeqf
parent_id: is-01m8we1wqjwbpnvgrd0px7eeqf
child_order_hints:
  - is-01m90ke9m5z0xvw754zh6k393x
  - is-01m91yc95tyxg0w23vf6mh7sn0
hold: null
hold_until: null
created_at: 2026-12-02T23:54:03.306Z
updated_at: 2026-12-05T01:51:25.881Z
started_at: 2026-12-03T00:27:29.745Z
---
Track independent Astra finding B1. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/247#issuecomment-7362480355.

## Notes

Tentative Astra design response: deterministic lossless file keys in a root manifest plus an opaque prepared-state token. An exact join requires the same immutable capture, including analyzer state. Compare totals only across equal normalized selections. Test reordered roots, path encodings, hydration without a metadata commit and independent opens. [Decision memo](https://github.com/jlevy/fdu/pull/247#issuecomment-7363193254)
