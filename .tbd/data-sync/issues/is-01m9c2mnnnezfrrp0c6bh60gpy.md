---
type: is
id: is-01m9c2mnnnezfrrp0c6bh60gpy
title: Move draft graph-extraction flags out of top of fdu --help and report worker/compiler handshake failure on stderr
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-09T00:18:19.443Z
updated_at: 2026-12-09T02:23:03.519Z
closed_at: 2026-12-09T02:23:03.519Z
close_reason: "Resolved on Stack #458 in PR #488 (d7bf8d991): moved 9 draft EXTRACTION flags to bottom of fdu --help under EXTRACTION (EXPERIMENTAL) and emitted concise stderr warning on worker/compiler startup handshake refusal; Reviews A/B/C/D approved, 25/25 hosted CI green."
resolution: null
duplicate_of: null
---
In crates/fdu/src/cli.rs:667-708, nine draft EXTRACTION flags (--extract, --graph-unit, --graph-python-worker, --graph-python-compiler, and five --graph-* limits) appear at the very top of fdu --help above SCOPE, SELECTION, and VIEWS. Additionally, when a selected worker or compiler fails its initial protocol/version handshake, fdu exits 2 with empty stderr. Move EXTRACTION below core options (or mark/hide appropriately without breaking contracts) and surface a concise stderr diagnostic on handshake refusal.
