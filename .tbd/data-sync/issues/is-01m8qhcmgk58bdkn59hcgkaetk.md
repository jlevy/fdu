---
type: is
id: is-01m8qhcmgk58bdkn59hcgkaetk
title: "PR #220 B2: a failed retry leaves a pending create that verification relists as WatchSetupRace, retiring the gap"
kind: bug
status: closed
priority: 1
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qhckrwxma9cj42zs1q8qhs
hold: null
hold_until: null
created_at: 2026-12-01T00:52:01.683Z
updated_at: 2026-12-01T02:28:54.290Z
started_at: 2026-12-01T02:28:51.184Z
closed_at: 2026-12-01T02:28:54.290Z
close_reason: "Fixed in 43c0ae32: a create pending at a directory whose retry fails again becomes Escalate(WatchRegistrationFailed). Test a_failed_directory_made_again_while_it_still_fails_keeps_its_gap. https://github.com/jlevy/fdu/pull/220#issuecomment-7298655200"
resolution: null
duplicate_of: null
---
High. crates/fdu-core/src/watch.rs:636-640, :1863-1869; crates/fdu-core/src/index.rs:2998-3000. Fix: rewrite that pending create to Escalate(WatchRegistrationFailed), with a test. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7296680741
