---
type: is
id: is-01maj4g5jacs2h82a484fm77pg
title: "Tier 2 Phase B.2: Refresh Linux peer tool comparisons (pdu, diskus, dust, scc, tokei) on post-Tier-1"
kind: task
status: open
priority: 1
version: 2
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
labels:
  - performance
  - linux
  - campaign-3
dependencies:
  - type: blocks
    target: is-01maj4g8y8sr9ecwsfdjeqej4f
parent_id: is-01maj4g19tta17r73q5fysx3wk
created_at: 2026-12-23T19:01:57.447Z
updated_at: 2026-12-23T19:02:00.899Z
---
Execute Section 4 (B.2) of docs/project/guides/performance-tier-2-linux-handoff.md on a quiet Linux host: run make perf-compare-tools with immutable post-Tier-1 release fdu against pdu, pdu-default, diskus (plus dust, gdu, dua, gnu-du, ncdu on $BALANCED_1M_CORPUS) across linux-v6.12, node-modules-dense, and linux-balanced-1m (TRIALS=20, PERF_HOST_REGIME=quiet, PERF_STAGE=discovery), and against scc-no-ignore & tokei-no-ignore on linux-v6.12-nogit (cold fdu-code-no-ignore and warm fdu-code-cached-no-ignore, TRIALS=12..20). Commit .json.gz artifacts and Markdown report, register in explorations/benchmarks/standing-evidence.json under peer_comparisons, and run make perf-report.
