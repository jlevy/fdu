---
type: is
id: is-01m8qbdbgeqndxjz34yt7wa2eg
title: Compact columnar serialization and row-field projection
kind: task
status: open
priority: 3
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w2gmt73w027g1g8w0q8e
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:33.769Z
updated_at: 2026-12-01T23:55:40.984Z
---
Split from fdu-ew7q (PR #229 review A3, A7, A9, A16); layer 11 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md). Two separable pieces:
(1) A field projection for every report in the request model, so a caller asks for the fields it needs; the graph's fields key from an earlier plan draft belongs here. That is the large size lever (about 3.4x on fdu's own list rows), and Metabrowser's positional file entries are one. Metric names use underscores, so a dotted path cannot be ambiguous.
(2) A compact columnar --format that serializes the same answer and parses back to it: the graph's nodes and edges as columns with an intern table, entities and their edges in per-file chunks. On list rows the columnar layout alone saves about 1.8x raw and 13% gzipped against compact JSON, so (2) is justified by stable row IDs for entity and edge tables, not by size.
Settle the container on the graph section's measured tables (fdu-1a5s, fdu-qkpq). The semantic-join spikes (fdu-q4hv, fdu-3nno) no longer block it: the plan fixes the key and positions from the scanners' own output. Compression is left to a pipe and the HTTP layer unless a surface owns a codec. Project nanosecond integers out or encode them as strings for browser consumers. Share one column schema with the optional Python buffer export (fdu-g20s) and cite the 2026-10-13 Python boundary review; interactive clients get tables through bounded reads, not a whole export.
