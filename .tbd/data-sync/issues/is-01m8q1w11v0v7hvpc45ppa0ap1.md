---
type: is
id: is-01m8q1w11v0v7hvpc45ppa0ap1
title: Metrics-bearing columnar rollup export (fdu.rollup/1)
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:48.823Z
updated_at: 2026-11-30T20:20:48.823Z
---
One export carrying, for every directory and file, parent, name, rolled-up files, bytes, allocated bytes, and every requested content metric per population (code, comment, blank lines; words), with file types and optional per-directory language breakdowns. Columnar tables with a parent-id directory table; .json, .json.zst, .json.gz by extension; a heaviest-first node budget with exact remainders, as Metabrowser's treemap uses. Emit File Rollup Format v0.1 populations and measures so Metabrowser can adopt it directly. Engine first, presented by the CLI and Python, in surface parity. Today's list JSON gives one metric (sort_value) per run at about 761 bytes per row; a columnar encoding measured about 84.
