---
type: is
id: is-01m8qhcaxgqd5gjxn77t5ens15
title: "PR #219 B2: a directory created unreadable and made readable before the probe is never watched"
kind: bug
status: open
priority: 2
version: 1
labels: []
dependencies: []
parent_id: is-01m8qhca4bj4nxv8srpad8e0g1
created_at: 2026-12-01T00:51:51.855Z
updated_at: 2026-12-01T00:51:51.855Z
---
Medium. crates/fdu-core/src/watch.rs:509-510, :555; CHANGELOG.md:101; fdu-engine-architecture.md:748-753. Since A3 a create under a recursive watch is only probed; notify drops EACCES; a chmod in the same batch leaves it unwatched. Also add the reviewer's clause that covers run on notify's thread and widen the A3 window. Review: https://github.com/jlevy/fdu/pull/219#issuecomment-7296680351
