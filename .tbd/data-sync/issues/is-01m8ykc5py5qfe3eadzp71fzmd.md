---
type: is
id: is-01m8ykc5py5qfe3eadzp71fzmd
title: Qualify scanner performance against code-only and native frontend baselines
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
parent_id: is-01m8q1w3b40gpyej8z0r9htgzd
child_order_hints:
  - is-01m8z2v6e25rznw0cfyvqk9naf
hold: null
hold_until: null
created_at: 2026-12-03T18:41:24.701Z
updated_at: 2026-12-04T20:59:50.375Z
started_at: 2026-12-04T20:59:50.374Z
---
Measure each language on the same pinned bytes and projected work. Compare FDU lexer and scanner stage CPU, throughput, allocations, memory and storage to code-only and a comparable native frontend. Use the standard paired FDU performance loop, register comparable measurements and margins first, and publish positive, negative and inconclusive evidence. Keep the +3% unrequested-path gate separate from provisional 2x cold code-only CPU and the comparable-frontend screen. Report warm-cache reuse, edit and rewrite costs, and protective limits. Start with Python and extend as each scanner becomes runnable.
