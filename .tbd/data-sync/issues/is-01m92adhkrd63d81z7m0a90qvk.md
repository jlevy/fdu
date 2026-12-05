---
type: is
id: is-01m92adhkrd63d81z7m0a90qvk
title: Publish native parser stage pairs and normalized throughput in the performance loop
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - performance
dependencies: []
parent_id: is-01m924nzxf878fbw2rxkm4mm6a
hold: null
hold_until: null
created_at: 2026-12-05T05:21:50.199Z
updated_at: 2026-12-05T05:47:56.102Z
started_at: 2026-12-05T05:25:49.427Z
---
Use replay-validated raw native inner-round observations to report parse, parse plus exact projection, and the through-drop stage from each valid whole-child ordinal. Preserve the outer paired sample count and schedule; inner rounds are repeated work within one sample, not independent trials. Bind rate denominators to the original byte inventory and fixed round count. Publish per-stage wall/throughput with available paired intervals and keep CPU, RSS, transport and validation attributed to their actual scopes. Use the standard recorder and generated reports without changing historic tree measurements. Register explicit workload budgets before confirmatory runs; record incomplete and inconclusive comparisons.

## Notes

Implemented locally on codex/native-stage-ledger at 3ad317ef4cc6a610dac1a189842d4662f12fa955, based on exact #418 319d1d966adbfcf779a1fb0145dc4eca4f1e35b2 with reviewed #414 16c552cc1ee5506dc532756c1bfca98ee78ca7da merged as c394b4f59156db2ca4a79c215113e281d9d65226. Additive NativeComponentExperiment/v1 stage evidence aggregates the three cumulative raw wall endpoints as serial totals per valid nonwarmup child ordinal. Paired stage-wall effects and intervals retain the outer sample denominator. MiB/s is the median of individual child rates using original corpus source bytes times fixed inner rounds. CPU, RSS and unmeasured IO/verification remain explicitly outside stage attribution. Standard Markdown and HTML views display stages without changing historical engine artifacts; old compact native records remain replayable without invented stage data. Replay rejects changed stage wall and rate values against archived raw evidence.

Validation: 210 source-only tests passed across native collector, replay, model, standard recorder/ledger, HTML/timeline, experiment and validation suites. Both compiled schema checks report no drift; native schema hash 56067f280a1af5c5a971f67449f352daa8d54079003a500dc864474bcb92a86c. The shared corpus validated 222 historical records (220 verdict figures, 75 kept arms). Existing timeline and HTML --check gates passed, and git diff --check passed. No synthetic evidence was committed. No code push or PR was made, as delegated. Full make check, real controlled timing and confirmatory workload budgets remain pending while spud-ext2 is absent; parent agent owns stack integration and independent review.
