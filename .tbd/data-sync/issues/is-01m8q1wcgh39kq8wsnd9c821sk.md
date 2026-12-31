---
type: is
id: is-01m8q1wcgh39kq8wsnd9c821sk
title: Bounded and impact-only change polls
kind: task
status: in_progress
priority: 2
version: 13
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels:
  - performance
dependencies:
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:21:00.560Z
updated_at: 2026-12-31T08:57:39.516Z
started_at: 2026-11-30T23:08:56.914Z
---
Plan A item 6 (A9). ChangeRequest gains max_commits: Option<NonZeroU32> and detail: Commits (default) | Impact; Python changes() takes both. A bounded poll returns the oldest commits up to the bound and a cursor after the last; an impact poll returns the version range, union impact and bounded dirty paths, and state, without commit bodies. Journal unchanged. Verified: concatenated bounded polls equal one unbounded poll; impact union equals the full commits' union. Measured motivation: following discovery decodes 26 us per change, 2.6 s at 301k.

## Notes

2026-12-30 (#516 3.2; PR #519 Review A, A8): Iterate borrowed journal through requested max_commits cut without cloning unselected tail; fold impact in place for ChangeDetail::Impact; retain/reconstruct (cursor, version, state) AT THE LAST INCLUDED COMMIT (never leaking a newer head's Ready state onto a Discovering cut) and expose later head separately.

2026-12-31 (Stack #521 Layer 3): Implemented on branch feat/roadmap-3-live-paging-and-changes, PR #523, commit b27a4a9d7. Passed local make check + make cross-lint; awaiting PR #523 CI and merge before closing.
