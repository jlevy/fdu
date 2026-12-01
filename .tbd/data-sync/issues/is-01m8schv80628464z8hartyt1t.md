---
type: is
id: is-01m8schv80628464z8hartyt1t
title: "Decide release.yml concurrency: queue: max or document single release at a time"
kind: task
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-01T18:05:58.400Z
updated_at: 2026-12-01T18:05:58.400Z
---
Raised by review C, C4 on jlevy/tbd#351 (https://github.com/jlevy/tbd/pull/351#issuecomment-7320317843), from fdu's release workflow; pre-existing, not part of jlevy/fdu#237.

.github/workflows/release.yml sets `concurrency: group: release-${{ github.ref }}` with `cancel-in-progress: false` and no `queue:` key, so it takes GitHub's default `queue: single`. GitHub's workflow syntax (read 2026-12-01) says of `single`: "At most one job or workflow run can be pending in the concurrency group. When a new job or workflow run is queued, any existing pending job or workflow run in the same group is canceled and replaced." `max` lets up to 100 runs wait, and cannot be combined with `cancel-in-progress: true`.

So `cancel-in-progress: false` keeps a running release from being cancelled, but a second dispatch on the same ref while one run is pending would cancel the pending run in favour of the newer one. AGENTS.md ("`release.yml` never cancels a run in progress") is true as written, but a reader can take it as "never cancels a release run".

Decide between:
- `queue: max` on release.yml's group, so every dispatch on a ref runs in order; or
- documenting single-release-at-a-time (a newer dispatch on the same ref replaces a pending one) in release-process.md and the workflow comment, if replacing a superseded pending rehearsal is the wanted behaviour.

Either way, pin the choice in tests/release (which already pins the release workflow's authority) so it cannot change unnoticed. release.yml can only be exercised by a dispatch, so verify on the next rehearsal.
