---
type: is
id: is-01m8t5ymt6a29betxv3qmp5239
title: "End-to-end code-analysis differential: fdu vs tokei/scc on fdu, Metabrowser, tbd, Mathlib"
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10.local
labels:
  - code-analysis
  - structure
dependencies:
  - type: blocks
    target: is-01m8t6sxwt9ykj21bh33jqpqgc
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
review: null
created_at: 2026-12-02T01:29:52.196Z
updated_at: 2026-12-02T01:46:13.937Z
started_at: 2026-12-02T01:29:57.984Z
closed_at: 2026-12-02T01:46:13.936Z
close_reason: "Checkpoint: PR #244 (stack 240, on #241) carries the runbook draft, differential.py with --self-test, a tbd smoke run, and the plan tier pointers. No recorded run yet; remaining steps are fdu-54v2."
resolution: null
duplicate_of: null
---
Maintainer request: test code extraction end to end on fdu, Metabrowser (JS/TS/Python), and Lean (Mathlib), compare against third-party counters through a repeatable manual runbook, and confirm per-language stats sit within stated margins. Deliver docs/project/guides/code-analysis-differential-runbook.md, a script under explorations/code-analysis-differential/, and evidence docs/project/research/evidence/code-analysis-differential-2026-12-01.md with margins met or missed and every divergence attributed to a named class. Also: cached equals cold, --analyze=all leaves code numbers unchanged, and the Python package returns the same per-language totals. Stacked on #241 (claude/structure-2-cache-units).
