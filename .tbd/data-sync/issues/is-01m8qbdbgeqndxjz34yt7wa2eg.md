---
type: is
id: is-01m8qbdbgeqndxjz34yt7wa2eg
title: Compact columnar serialization and row-field projection
kind: task
status: open
priority: 3
version: 2
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w2gmt73w027g1g8w0q8e
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:33.769Z
updated_at: 2026-11-30T23:09:04.381Z
---
Split from fdu-ew7q (PR #229 review A3, A7, A9, A16). Two separable pieces: (1) a row-field projection in the request model, so a caller asks for the fields it needs; that is the large size lever (about 3.4x on fdu's own list rows), and Metabrowser's positional file entries are one; (2) a compact columnar --format that serializes the same answer and parses back to it. On fdu's list rows the columnar layout alone saves about 1.8x raw and 13% gzipped against compact JSON, so (2) is justified by stable row IDs for symbol and edge tables, not by size. Settle the container only after symbol and edge tables are measured (fdu-3nno, fdu-q4hv). Compression is left to a pipe and the HTTP layer unless a surface owns a codec. Project nanosecond integers out or encode them as strings for browser consumers. Share one column schema with the optional Python buffer export (fdu-g20s) and cite the 2026-10-13 Python boundary review; interactive clients get tables through bounded reads, not a whole export.
