---
type: is
id: is-01maj4g7b3w3mjwcp61wj6ffhe
title: "Tier 2 Phase C.2 (H177): Per-listing name arena for Linux getdents64 detached listings"
kind: task
status: open
priority: 1
version: 1
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
labels:
  - performance
  - linux
  - campaign-3
dependencies: []
parent_id: is-01maj4g19tta17r73q5fysx3wk
created_at: 2026-12-23T19:01:59.258Z
updated_at: 2026-12-23T19:01:59.258Z
---
Execute Section 5 Priority 2 (H177) of docs/project/guides/performance-tier-2-linux-handoff.md: replace per-entry owned OsString allocations in Linux getdents64 detached listings (linux_dents.rs / scan.rs) with a per-listing Vec<u8> name arena plus fixed-size child records (offset, len, kind, attrs, position), allocating owned names only for consumer-retained entries (Linux counterpart to macOS Block 6 H221). Bound scratch retention and trim after each directory (per H221 RSS lesson). Target default-tree --no-controls wall -5% to -8% / user CPU -15% to -20% on node-modules-dense and linux-v6.12, aggregate-summary non-inferior, Two-Commit Protocol + make check + make cross-lint.
