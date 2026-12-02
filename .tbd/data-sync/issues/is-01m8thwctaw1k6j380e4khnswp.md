---
type: is
id: is-01m8thwctaw1k6j380e4khnswp
title: Paired timings for row measures and type mix (fdu-ew7q)
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
  - performance
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-02T04:58:21.383Z
updated_at: 2026-12-02T04:58:21.383Z
---
Paired timings for row measures (fdu-ew7q), deferred to a quiet host.

fdu-ew7q (branch claude/structure-3-row-metrics) gives list rows and tree nodes their measure objects, pooled estimates, and an optional type mix, and gives every tree file node its classification. The zero-cost-when-off argument is from the code (RowMeasuring::for_request returns None unless content analysis or a type mix is requested; FileRow stays at 192 bytes behind one Option<Box<RowMeasures>>), but no paired timing was taken: the host was shared with other agents' builds at the time.

Run each comparison with `make perf-compare`, interleaved and paired, release builds of the base (the branch's merge base with claude/structure-e2e-differential) and the layer's head, on a real tree on the internal drive, and record each with `make perf-record` per docs/project/guides/performance-loop.md:

1. Unrequested path, must show paired no-regression: `fdu <tree> --cache off` (default tree, text) and `fdu <tree> --view list --cache off`.
2. Unrequested path, JSON: `fdu <tree> --format json --cache off`. The one always-on addition is a type-rule lookup per displayed tree file node for `classification`, bounded by the display limits; confirm it is in the noise.
3. Enabled analysis, warm cache: `fdu <tree> --analyze code` (tree, text) base vs head. The head measures every displayed row from the walked members; the cost is allowed but should be recorded.
4. Enabled analysis, list JSON: `fdu <tree> --analyze words --view list --format json`.
5. Type mix: `fdu <tree> --view tree --format json` vs `fdu <tree> --view tree --format json --type-mix 8` on the head, and `--type-mix all`.

Open question 18 in the plan (rows measured under text output, which prints no measures) is decided by comparison 3: if text output pays visibly, guard the measuring on a machine format.
