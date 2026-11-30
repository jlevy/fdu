---
type: is
id: is-01m8q1w5qs5sk1hgmyj4xky3ka
title: "Spike: import SCIP indexes as semantic joins"
kind: task
status: open
priority: 3
version: 4
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
  - type: blocks
    target: is-01m8qbdbgeqndxjz34yt7wa2eg
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:53.622Z
updated_at: 2026-11-30T23:09:23.417Z
---
SCIP only; Lean's .ilean reader is fdu-3nno (PR #229 review A6, A11, A17). Read SCIP (scip crate 0.10.0, Rust 1.81, which pins protobuf =3.7.2) from rust-analyzer scip, Pyrefly --report-scip, and scip-typescript, and join to fdu's file table in a throwaway script before any schema is fixed. Join by document path and definition range, not by symbol string (SCIP symbols use package and module descriptors). Convert positions per document: SCIP's encoding is UTF-8, UTF-16, or UTF-32 code units, set by the indexer. Derive call edges from reference occurrences inside a definition's enclosing range; SCIP has no call edge. SCIP records no project identity, so staleness needs an achievable rule: index time against file times, a spot check that each definition range still holds the symbol's name, or a caller-supplied revision; label joined edges with it. Measure on this repository: rust-analyzer scip time, peak memory, index size, and whether enclosing ranges are present; and one pipelined documentSymbol pass for comparison (LSP forbids batch arrays, not pipelining). Batch and opt-in.
