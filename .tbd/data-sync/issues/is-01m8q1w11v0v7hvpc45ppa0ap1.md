---
type: is
id: is-01m8q1w11v0v7hvpc45ppa0ap1
title: Metrics-bearing columnar rollup export (fdu.rollup/1)
kind: task
status: open
priority: 2
version: 4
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
updated_at: 2026-11-30T20:21:18.990Z
---
One export carrying, for every directory and file, parent, name, rolled-up files, bytes, allocated bytes, and every requested content metric per population (code, comment, blank lines; words), with file types and optional per-directory language breakdowns. Columnar tables with a parent-id directory table; .json, .json.zst, .json.gz by extension; a heaviest-first node budget with exact remainders, as Metabrowser's treemap uses. Emit File Rollup Format v0.1 populations and measures so Metabrowser can adopt it directly. Engine first, presented by the CLI and Python, in surface parity. Today's list JSON gives one metric (sort_value) per run at about 761 bytes per row; a columnar encoding measured about 84.
