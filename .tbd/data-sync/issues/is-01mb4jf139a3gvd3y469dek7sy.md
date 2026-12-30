---
type: is
id: is-01mb4jf139a3gvd3y469dek7sy
title: "PR #519 A21: Narrow Python streaming (B.3) to borrowed binary writable sink with explicit ownership and failure contract"
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:52:19.944Z
updated_at: 2026-12-30T23:13:22.744Z
closed_at: 2026-12-30T23:13:22.744Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: Medium. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:501-512, 700-701. Start with borrowed binary writable sink returning GraphExportReport; specify short/zero writes, exceptions, flushing, backpressure, worker cleanup, callbacks outside locks; defer text sinks and threaded iterators until needed.
