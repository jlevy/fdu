---
type: is
id: is-01mb3te8a43jges9pka9xg3wae
title: "Opened-root and graph-extraction roadmap (post-v0.8.1, #516)"
kind: epic
status: open
priority: 1
version: 19
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - opened-root
  - roadmap
dependencies: []
child_order_hints:
  - is-01mb3tep705k2f8z05mzaed60q
  - is-01mb3teqn624ph973vqwt5fxg1
  - is-01mb3terkre1q5k66zt319xz38
  - is-01mb3tesn2q957p4tq30z4fnck
  - is-01mb4e02r2d9dw5af3ptayxwnw
  - is-01mb4jd5t9fh2v5bvy05gyja0e
  - is-01mb4jd7jgffgxa4q5vp7qh57n
  - is-01mb4m7pswhw1k75bbcvdw8292
  - is-01mb4m7q9jpsppn1zf9n6qmrfe
  - is-01mb4m7qqyk6xbpp3ty37zd5dx
  - is-01mb4m7r65qmfs391cd8as9xs1
  - is-01mb4m7rmz5wrv3216e5nrg2v7
  - is-01mb4m7s65q706grkn0hbgk96f
  - is-01mb4m7snn2mqrfx2e9j3xw41t
  - is-01mb4m7t5z1a3q1vs3157h3z17
  - is-01mb95p8m0mc7g237ka3e3j3vz
created_at: 2026-12-30T15:52:28.619Z
updated_at: 2027-01-02T10:48:35.038Z
---
Consolidates all post-v0.8.1 general-purpose library, CLI, and Python capabilities tracked in GitHub issue #516 (superseding #215, with Q1-Q25 resolved): Track A Core Opened-Root Embedder Gate (Milestones 1-3: pinned lock-free reads, live position-resumable paging, separator-free PortablePath escaping, unified admission Filter across Flat/Aggregate/Report/CLI/graph, honest subtree aggregates and kind-respecting trees with #251 schema compatibility, classifier extension levels, opt-in ignore provenance, batched lookups, bounded/impact-only polls, structured Impact, graceful observation degradation), Track B Graph Extraction Enablers (filtered graph export, ContentUnit::Structure sidecar caching, Python streaming graph output), and Track C non-blocking Phase 2 performance, completeness, and wheel-coverage follow-ups.

## Notes

2026-12-31: All 7 layers of formal GitHub Stack #521 implemented, locally verified (make check + make cross-lint across all 5 CROSS_TARGETS), pushed, and 21/21 CI GREEN on GitHub:
- Layer 0: plan/opened-root-graph-roadmap (PR #519, d72cb0a74) — 21/21 CI green
- Layer 1: feat/roadmap-1-portable-identity (PR #520, 34734d340) — 21/21 CI green
- Layer 2: feat/roadmap-2-unified-filter (PR #522, 16138c0a2) — 21/21 CI green
- Layer 3: feat/roadmap-3-live-paging-and-changes (PR #523, 393475f81) — 21/21 CI green
- Layer 4: feat/roadmap-4-pinned-reads (PR #524, 32058db6f) — 21/21 CI green
- Layer 5: feat/roadmap-5-graph-filter-and-cli (PR #525, 19b3129ae) — 21/21 CI green
- Layer 6: feat/roadmap-6-graph-cache-and-stream (PR #526, 356b05442) — 21/21 CI green
Child beads remain open with branch/PR/SHA recorded until PRs merge; 7 tentative decision beads (fdu-a1zy, fdu-ebul, fdu-5pn1, fdu-pptw, fdu-gmrw, fdu-uei0, fdu-km4w) remain in pending review awaiting maintainer sign-off.

2027-01-02: Full tbd review pass + anti-overengineering simplifications (Decisions 1A, 2A, 3A) completed across Stack #521; all 17 marked disposition replies posted; 126/126 CI checks GREEN across all 6 active PRs; all 6 active PRs marked ready for review (awaiting merge confirmation per github-merge: confirm-session):
- Layer 0: plan/opened-root-graph-roadmap (PR #519, 0a38dfa81) — 21/21 CI green, ready
- Layer 1: feat/roadmap-1-portable-identity (PR #520, 0fc3bd3e6) — 21/21 CI green, ready
- Layer 2: feat/roadmap-2-unified-filter (PR #522, 743b651b6) — 21/21 CI green, ready
- Layer 3: feat/roadmap-3-live-paging-and-changes (PR #523, 90f623f64) — 21/21 CI green, ready
- Layer 4: feat/roadmap-4-pinned-reads (PR #524, 73f8dac89; includes fdu-rztb shallow per-dir Arc sharing + PinGate + 50k/300k benchmarks) — 21/21 CI green, ready
- Layer 5: feat/roadmap-5-graph-filter-and-cli (PR #525, a1eca8645; includes folded B.3 fdu-fydz Python binary streaming sinks + portable cli-graph.tryscript.md golden/parity) — 21/21 CI green, ready
- Layer 6: PR #526 CLOSED (B.2 ContentUnit::Structure sidecar cache deferred to 0.9.x in fdu-61hn pending warm-parse vs decode/RSS benchmarks; B.3 folded into #525). Follow-up perf hygiene tracked in fdu-g5z8 and fdu-v19o.
