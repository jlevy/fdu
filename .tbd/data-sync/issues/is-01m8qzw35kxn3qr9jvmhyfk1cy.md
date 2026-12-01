---
type: is
id: is-01m8qzw35kxn3qr9jvmhyfk1cy
title: "PR #220 D1: late-creates test reads once-settled before the gap-retiring reconciliation (test race)"
kind: bug
status: closed
priority: 1
version: 4
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qzv9jasvpp1cmd2btgtsqg
hold: null
hold_until: null
created_at: 2026-12-01T05:05:08.275Z
updated_at: 2026-12-01T16:53:03.363Z
started_at: 2026-12-01T05:05:15.270Z
closed_at: 2026-12-01T16:53:03.363Z
close_reason: "Fixed in b5622094 (PR #220); review E confirms root cause, 360/360 runs; CI 46677650158 green."
resolution: null
duplicate_of: null
---
High. crates/fdu-core/src/opened.rs:7683-7699 at #220 head 600167d3 (opened.rs:~8309 in upper layers): late_creates_over_an_unreadable_directory_leave_only_its_permission_issue. observe_then_settle returns once its marker is indexed, but the observer applies the marker batch before reconcile_pending_handle_controlled retires the WatchSetupRace gaps (watch.rs:1085-1096). Failed 12/35 locally and in CI at #220, #230, #231, #232, #233, #235, including Test library build-feature boundaries. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7300776567

## Notes

Fixed locally in b5622094 on claude/metabrowser-up-3-reconciled-gaps (observe_then_settle waits at the observer's BeforeObservationPoll gate after the marker). Branch head 2a764155 after merging #219 e81ae70b (main 6deb48af, Rust 1.100). Verified: 860/860 DAC-dropped runs on 1.97.1 and 860/860 on 1.100.0; mutation still fails at Watching. NOT PUSHED: the push of the stack was refused by the session's permission classifier; awaiting the user. Close once pushed and the disposition reply (draft in the session scratchpad, disp-220.md) is posted.
