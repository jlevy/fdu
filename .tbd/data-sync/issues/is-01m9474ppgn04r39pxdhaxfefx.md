---
type: is
id: is-01m9474ppgn04r39pxdhaxfefx
title: "Resolve local declaration worker deadline failures in the exact #462 gate"
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
created_at: 2026-12-05T23:03:03.631Z
updated_at: 2026-12-05T23:06:19.614Z
started_at: 2026-12-05T23:06:19.613Z
---
Exact f3f10272 local make check final no-default/watch test leg timed out at child hello in incompatible_worker_is_poisoned_without_launching_for_following_files and transient_transport_failure_restarts_only_within_launch_budget. Earlier local build-feature passes and both exact hosted workflows passed. Five serialized reruns of the same exact failed binary in fresh ext3 temp dirs passed both tests each, so cause remains unproven. Preserve exact log and receipt, perform full controlled-concurrency retry, and if reproducible isolate host/temp/transport cause without weakening production bounds.
