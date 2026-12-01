---
type: is
id: is-01m8qaqjw0es4s6hxf7jcv9647
title: Detect remote filesystems and report observation degraded; then decide a polling backend (decision 12)
kind: task
status: open
priority: 3
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:40.415Z
updated_at: 2026-12-01T02:11:35.962Z
started_at: 2026-12-01T02:10:36.232Z
---
Gap G25 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F20, F28, and decision 12. On NFS, SMB, FUSE, or bind mounts native events can be silently missing and fdu stays fresh; observation never consults the filesystem type although capacity.rs reads the mount table. Decided 2026-12-01 as Q20 (as recommended): detect a remote or unknown filesystem at open and report observation there as degraded (as decided for G19/G20), then decide a polling backend separately. fdu-rhu3 was closed as implemented (WatchConfig.backend Native or Poll), but neither main nor stack #228 has a polling backend. Overlaps fdu-lka2's backend-selection bullet.
