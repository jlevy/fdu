---
type: is
id: is-01m8qbdcbwya4rh2f1jcj1acs1
title: Decide how the content cache holds more than one analyzer
kind: task
status: open
priority: 2
version: 3
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:34.650Z
updated_at: 2026-11-30T23:08:59.034Z
---
PR #229 review A2. The content sidecar holds one analyzer set per root and admits a request only on an equal identity (fdu-engine-architecture.md, content sidecar section); --analyze=code then words then code reads every file each time. A cached structure analyzer would evict line counts and be evicted by them, and any analyzer version bump misses the whole sidecar. Before fdu-7osi, choose: per-analyzer content tiers (separate sidecars or sections, each with its own identity), the first proven projection from a wider stored set (with the path-independence test extended to cover it), or no cached symbol tables in v1 with extraction on demand. Check the 512 MiB / 5,000,000-record sidecar caps against structure-record sizes measured in fdu-mxr2.
