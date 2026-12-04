---
type: is
id: is-01m8ze51ze2g2h3ex6h3vm0kfp
title: Replay nested generic Python function annotations
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
review: null
created_at: 2026-12-04T02:29:23.053Z
updated_at: 2026-12-04T02:41:26.601Z
started_at: 2026-12-04T02:30:04.278Z
closed_at: 2026-12-04T02:41:26.600Z
close_reason: "Draft #297 passed all 21 exact CI jobs in 47252071357 and independent Astra review at fc3bacf2. Four new CPython declaration spans replay across all splits and three windows with bounds and metric equality; 55 independent grammar controls also passed."
resolution: null
duplicate_of: null
---
Use the shared Python event stream to recognize bounded generic function annotations and preserve actual declaration name and parent spans. Compare against CPython and distinguish unverified grammar or cap from an empty declaration set.
