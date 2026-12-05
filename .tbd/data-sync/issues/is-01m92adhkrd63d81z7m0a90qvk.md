---
type: is
id: is-01m92adhkrd63d81z7m0a90qvk
title: Publish native parser stage pairs and normalized throughput in the performance loop
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - performance
dependencies: []
parent_id: is-01m924nzxf878fbw2rxkm4mm6a
hold: null
hold_until: null
created_at: 2026-12-05T05:21:50.199Z
updated_at: 2026-12-05T05:25:49.429Z
started_at: 2026-12-05T05:25:49.427Z
---
Use replay-validated raw native inner-round observations to report parse, parse plus exact projection, and the through-drop stage from each valid whole-child ordinal. Preserve the outer paired sample count and schedule; inner rounds are repeated work within one sample, not independent trials. Bind rate denominators to the original byte inventory and fixed round count. Publish per-stage wall/throughput with available paired intervals and keep CPU, RSS, transport and validation attributed to their actual scopes. Use the standard recorder and generated reports without changing historic tree measurements. Register explicit workload budgets before confirmatory runs; record incomplete and inconclusive comparisons.
