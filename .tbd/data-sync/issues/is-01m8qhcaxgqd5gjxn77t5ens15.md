---
type: is
id: is-01m8qhcaxgqd5gjxn77t5ens15
title: "PR #219 B2: a directory created unreadable and made readable before the probe is never watched"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qhca4bj4nxv8srpad8e0g1
hold: null
hold_until: null
created_at: 2026-12-01T00:51:51.855Z
updated_at: 2026-12-01T01:56:21.018Z
started_at: 2026-12-01T01:56:19.589Z
closed_at: 2026-12-01T01:56:21.018Z
close_reason: "Fixed in 3f7ef43f: a create named by an attribute change in the same batch is registered. Residual window documented; follow-up recorded on fdu-ytra. Disposition: https://github.com/jlevy/fdu/pull/219#issuecomment-7298055294"
resolution: null
duplicate_of: null
---
Medium. crates/fdu-core/src/watch.rs:509-510, :555; CHANGELOG.md:101; fdu-engine-architecture.md:748-753. Since A3 a create under a recursive watch is only probed; notify drops EACCES; a chmod in the same batch leaves it unwatched. Also add the reviewer's clause that covers run on notify's thread and widen the A3 window. Review: https://github.com/jlevy/fdu/pull/219#issuecomment-7296680351
