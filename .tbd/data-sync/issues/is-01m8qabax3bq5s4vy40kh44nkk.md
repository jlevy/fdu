---
type: is
id: is-01m8qabax3bq5s4vy40kh44nkk
title: "PR #220 A1: retiring every observation gap silences a persistent watch-registration failure (Blocker)"
kind: bug
status: closed
priority: 1
version: 4
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qab8r1cr8y2jxa0zw1nh2s
hold: null
hold_until: null
created_at: 2026-11-30T22:48:59.042Z
updated_at: 2026-12-01T00:13:29.990Z
started_at: 2026-11-30T22:49:07.138Z
closed_at: 2026-12-01T00:13:29.990Z
close_reason: "Fixed in c676f62d (PR #220); reply https://github.com/jlevy/fdu/pull/220#issuecomment-7296076321"
resolution: null
duplicate_of: null
---
crates/fdu-core/src/index.rs:3492-3500; sources watch.rs:1189-1193 and :505. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7293998837

## Notes

Fixed in c676f62d (PR #220): InvalidateReason::WatchRegistrationFailed; index keeps unobserved scopes Stale with their gap until WatchSetupRace at/above or removal; WatchPlan::failed retried on events/escalations; notify MaxFilesWatch reported for root through Loss/sticky paths. Tests: a_failed_registration_stays_reported_until_the_directory_is_watched, a_registration_failure_outlasts_the_reconciliation_that_reads_it.
