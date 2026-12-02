---
type: is
id: is-01m8q1w11v0v7hvpc45ppa0ap1
title: Every requested metric on every row (report answer model)
kind: task
status: in_progress
priority: 2
version: 11
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10.local
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
  - type: blocks
    target: is-01m8q1w2gmt73w027g1g8w0q8e
  - type: blocks
    target: is-01m8qbdbgeqndxjz34yt7wa2eg
  - type: blocks
    target: is-01m8qbdd52r4cy045e1b79bqfx
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-11-30T20:20:48.823Z
updated_at: 2026-12-02T04:01:20.721Z
started_at: 2026-12-02T04:01:20.720Z
---
Treemap use case, first step (PR #229 review A3, A10, A19, A23). List and tree rows carry every requested metric -- files, bytes, allocated bytes, and each requested content metric per population (code, comment, blank lines; words) -- not one sort_value; tree file nodes carry their classification so a tree consumer can color by language; optional per-directory language breakdowns. This is the next report schema version, presented by the CLI and Python in parity. It is new roll-up state, not only output: ContentRollUp holds one total today, and per-population content metrics and a per-directory language mix are new. Measure objects hold additive metrics only; pooled estimates (document_words, pages) go beside them, since they do not partition. Name populations and measures as File Rollup Format v0.1 does. The compact columnar serialization and the row-field projection are split out as fdu-1blp; the Metabrowser path at an opened root is fdu-77wc.
