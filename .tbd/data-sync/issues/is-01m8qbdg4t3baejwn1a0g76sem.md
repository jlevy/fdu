---
type: is
id: is-01m8qbdg4t3baejwn1a0g76sem
title: "Plan: code structure from fdu-owned scanners (design review)"
kind: task
status: in_progress
priority: 2
version: 30
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8wjvv7c6ynhdq35trbdcsj1
  - is-01m8wjvvmpwrbm2ak7xnbypgx1
  - is-01m8wjvw1ct3za8cgx4fsgpkaf
  - is-01m8wjvwdxhxh7rg4z405m2nmj
  - is-01m8wjvwttpvsjjf1gaf22vzvc
  - is-01m8wjvx8vxzpea1qwqshw0va4
  - is-01m8x2dkn8r92dm7yn5x75bhs6
  - is-01m8x2g7h1aav08jrmwqmhhwrk
  - is-01m8x2g7xndnecanw9j1yazjq7
  - is-01m90smrk1mn7vatd01at6h9by
  - is-01m969t78md523hbcfp5h4418r
hold: null
hold_until: null
created_at: 2026-11-30T23:07:38.507Z
updated_at: 2026-12-06T18:32:18.400Z
started_at: 2026-12-02T07:37:17.923Z
---
Approve the shared scanner framework after the independent design review. The draft and delivery map live in docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md.

The gate requires explicit disposition of framework-level shadowing, incomplete target evidence, analyzer input qualification, and producer ownership. Finish the API prerequisite, isolated TypeScript oracle comparison, four-language fixture expectations, and empty-sink performance evidence before freezing the framework. The dependency edges record those requirements. Mark the design approved in a separate small change.

Phase 1 work can land independently. The production scanner starts under fdu-7osi after this gate. The accuracy harness, shared graph capture and freshness, linker bounds, final wire delivery, and live Metabrowser retention have their own downstream dependencies in the delivery map.

## Notes

Independent Astra max design passes are published in #229 review E and #247 review B. The active plan record tracks explicit structure requests, a distinct bulk export, finite dialect/backend qualification, shared file identity and producer ownership. Current guided review is formal stack #357, mirrored in #365. Keep the public design gate open for verified production row/export equivalence (fdu-23kl), scope and freshness (fdu-knnm), backend selection (fdu-kako), cache/version decisions, and controlled ordinary-path and graph timings (fdu-rf5d).

2026-12-06. Graph extraction overview and stale-contract fixes now have an independent reviewed candidate under fdu-c1b3. The design approval continues to require broader production graph relationships and controlled performance.
