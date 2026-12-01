---
type: is
id: is-01m8qbdg4t3baejwn1a0g76sem
title: "Plan: code structure from fdu-owned scanners (design review)"
kind: task
status: open
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:38.507Z
updated_at: 2026-12-01T01:55:34.325Z
---
The plan is docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md: fdu-owned streaming structure scanners in fdu-core instead of embedded parsers, per-analyzer cache record sets, a bounded link pass derived from cached per-file records, and three phases. Close this bead when the external design review approves the plan, after its open questions are answered or deferred in the plan itself. Until then, implementation of the structure unit (fdu-7osi) does not start; phase 1 work that needs no structure (fdu-mla0, fdu-ew7q, fdu-e1nf, fdu-l3eo) may.
