---
type: is
id: is-01m8qhcmgk58bdkn59hcgkaetk
title: "PR #220 B2: a failed retry leaves a pending create that verification relists as WatchSetupRace, retiring the gap"
kind: bug
status: open
priority: 1
version: 1
labels: []
dependencies: []
parent_id: is-01m8qhckrwxma9cj42zs1q8qhs
created_at: 2026-12-01T00:52:01.683Z
updated_at: 2026-12-01T00:52:01.683Z
---
High. crates/fdu-core/src/watch.rs:636-640, :1863-1869; crates/fdu-core/src/index.rs:2998-3000. Fix: rewrite that pending create to Escalate(WatchRegistrationFailed), with a test. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7296680741
