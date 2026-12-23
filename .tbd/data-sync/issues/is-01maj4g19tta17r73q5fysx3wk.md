---
type: is
id: is-01maj4g19tta17r73q5fysx3wk
title: "Tier 2 Linux Cloud Execution: validate v0.8.0 -> post-Tier-1, refresh index/floor/peers, run Linux-only blocks, refresh public docs"
kind: epic
status: in_progress
priority: 1
version: 7
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
delegate: claude-code@vm
labels:
  - performance
  - linux
  - campaign-3
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
child_order_hints:
  - is-01maj4g3t2jm4ppj44qtrvxy3t
  - is-01maj4g5jacs2h82a484fm77pg
  - is-01maj4g7b3w3mjwcp61wj6ffhe
  - is-01maj4g8y8sr9ecwsfdjeqej4f
  - is-01maj4mhhzsvw3pcmabnee0j3h
hold: null
hold_until: null
created_at: 2026-12-23T19:01:53.079Z
updated_at: 2026-12-23T19:28:12.970Z
started_at: 2026-12-23T19:28:12.970Z
---
Execute Performance Campaign 3 Tier 2 on a dedicated quiet Linux cloud instance (x86_64 or arm64, local ext4/xfs NVMe) following docs/project/guides/performance-tier-2-linux-handoff.md: Phase A paired validation (exp-249..exp-253), Phase B floor scoreboard (fdu-z2h6) + peer comparisons + Linux performance index (fdu-iwmq), Phase C Linux-only 1-hour blocks (H197/fdu-tzv3, H177, H170/fdu-lz25, conditional fdu-78q6, fdu-dmcv, fdu-pdne PGO), and Phase D public docs refresh (README.md#speed and docs/performance-measurements.md).
