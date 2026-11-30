---
type: is
id: is-01m8qaqjbhfwx2rs3bcv7990kp
title: Observation degrades instead of failing (decision 7)
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
created_at: 2026-11-30T22:55:39.889Z
updated_at: 2026-11-30T22:55:39.889Z
---
Gaps G19 and G20 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F3 and decision 7. Observer loss sets LifecyclePhase::Failed (index.rs 3263-3268, opened.rs 574-586 at ffe42586) though discovery completed and the data is valid as of its version; an observed open fails on any non-refusal watch error (ENOSPC, EMFILE, kqueue or link-following refusals; opened.rs 713 and 755, watch.rs 303-313). Proposal: after discovery an observer loss gives ready with stale freshness and a typed issue, an open whose observation cannot start discovers and reports observation unavailable the same way, and failed stays for engine failure. Awaits the maintainer's decision.
