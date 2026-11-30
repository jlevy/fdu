---
type: is
id: is-01m8q1w11v0v7hvpc45ppa0ap1
title: Every requested metric on every row, and a compact columnar format
kind: task
status: open
priority: 2
version: 5
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
  - type: blocks
    target: is-01m8q1w2gmt73w027g1g8w0q8e
  - type: blocks
    target: is-01m8q1w5qs5sk1hgmyj4xky3ka
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:48.823Z
updated_at: 2026-11-30T20:25:22.022Z
---
Treemap use case. (1) Answer model: list and tree rows carry every requested metric (files, bytes, allocated bytes, and each requested content metric per population: code, comment, blank lines; words), not one sort_value, with optional per-directory language breakdowns; this is the next report schema version. (2) A compact columnar --format that serializes the same answer as named columnar tables with a parent-id directory table, plain, zstd, or gzip, parsing back to the same value as the JSON report (design principle: formats are serializations, not features), and honoring the same display bounds and exact remainders, including a heaviest-first node budget as Metabrowser's treemap uses. Name populations and measures as File Rollup Format v0.1 does so Metabrowser can adopt it directly. Engine first, presented by the CLI and Python in parity. Today's list JSON gives one metric per run at about 761 bytes per row; a columnar encoding measured about 84.
