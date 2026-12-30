---
type: is
id: is-01mb4jf01vysr12awez9qz4exm
title: "PR #519 A19: Structure cache hit must preserve current source verification, full Fingerprint (incl. dev), and extractor semantics"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:52:18.874Z
updated_at: 2026-12-30T23:13:22.733Z
closed_at: 2026-12-30T23:13:22.733Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:479-499; content_analysis.rs:667-688; structure.rs:462-478; engine_contract.rs:267-296. Cache deterministic per-file facts only (built-ins or explicitly cacheable extractors); include dev in Fingerprint; preserve verified-read check on cache hits; exclude transient errors/run-level truncation.
