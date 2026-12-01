---
type: is
id: is-01m8pvvp6kybrkvakrxszqn3nh
title: Python opened rows cross a dict and a re-validating decode
kind: task
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T18:35:46.258Z
updated_at: 2026-12-01T01:26:10.510Z
started_at: 2026-11-30T19:08:21.596Z
closed_at: 2026-12-01T01:26:10.509Z
close_reason: "Merged in jlevy/fdu #226 (stack #228), main f7e82cf1, after two independent review rounds."
resolution: null
duplicate_of: null
---
fdu-py builds three dicts per row and fdu/opened.py re-validates each into dataclasses: 437 ms of 897 for a 50k catalog in the embedder's measurement. Hand rows over positionally and build the same public dataclasses without re-validation; add a columnar page accessor as a separate additive layer if it is clearly worth it.

## Notes

Fixed in 85a60214 on claude/metabrowser-up-perf-4-python-rows, draft PR #226. Rows half of fdu-1yxw; the additive columnar accessor (fdu-g20s) is a follow-up.
