---
type: is
id: is-01mb4jf0j3wp3mzs5bt6jpemet
title: "PR #519 A20: Define structure sidecar payload bounds, pre-allocation checks, safe merge, and clearing"
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:52:19.393Z
updated_at: 2026-12-30T23:13:22.738Z
closed_at: 2026-12-30T23:13:22.738Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: Medium. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:482-499; content_model.rs:189-198, 379-410; cli_graph_extraction.rs:157-164. Bound nested counts, string lengths, and decoded bytes before allocating; validate spans/refs; safe filtered merge without dropping unrelated valid records; late save/join on cancel; private storage and clearing; measure before enabling by default.
