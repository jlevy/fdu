---
type: is
id: is-01m8q1vznwtwy1xk310k9zvt3f
title: "Code structure tier: treemap rollup export, symbol extraction, and semantic joins"
kind: epic
status: open
priority: 2
version: 31
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - code-analysis
  - structure
dependencies: []
child_order_hints:
  - is-01m8q1w11v0v7hvpc45ppa0ap1
  - is-01m8q1w2gmt73w027g1g8w0q8e
  - is-01m8q1w3b40gpyej8z0r9htgzd
  - is-01m8q1w4q81cxzr1g2532p2ct0
  - is-01m8q1w5qs5sk1hgmyj4xky3ka
  - is-01m8qbdbgeqndxjz34yt7wa2eg
  - is-01m8qbdcbwya4rh2f1jcj1acs1
  - is-01m8qbdd52r4cy045e1b79bqfx
  - is-01m8qbdec21n9qppdhfjy5hgyh
  - is-01m8qbdg4t3baejwn1a0g76sem
  - is-01m8q1v7jbt6r79yba4eytvbcy
  - is-01m8qg4xd8cwrtdgdxkv9g31t3
  - is-01m8qmzzmx32305jyrv2spz2m6
  - is-01m8r2wr8mmtbk9qp4y1jqg7vy
  - is-01m8r2wrrajha410fjv9kvgfj3
  - is-01m8s31xnyv4k0d8tybz9ytyk4
  - is-01m8s31y6bb4y0wg9dhdm4q7x1
  - is-01m8t5ymt6a29betxv3qmp5239
  - is-01m8t6sxwt9ykj21bh33jqpqgc
  - is-01m8thwctaw1k6j380e4khnswp
  - is-01m8we1wqjwbpnvgrd0px7eeqf
  - is-01m8whtfhvnr7jaket1aa6p113
  - is-01m8wjsdbcjmybxvaxjeffv9wr
  - is-01m8wjsepxv0expnkg0399vkm5
  - is-01m8x2dk7cgcby6jjfd55nb8df
  - is-01m8x2dmek62mj5pkmafe1yxtb
  - is-01m8yfewq4bsh850q5efwvpyyd
  - is-01m8yg98e4fjb252xjhcs38ac5
  - is-01m9040fcwfyqxw307b68kye3y
created_at: 2026-11-30T20:20:47.410Z
updated_at: 2026-12-04T08:51:21.627Z
---
Go beyond file, byte, and code-line rollups for two use cases: treemap-ready rollups sized by files, bytes, or code lines, and extraction of types, classes, functions, docstrings, and edges for Python, TypeScript, Rust, and Lean 4, extensible, exported as concise normalized JSON for visualizers (call graphs, type-dependency graphs, structure views) built elsewhere, Metabrowser first. Per-file facts are computed by fdu and cached like line counts; resolved semantics are imported from SCIP and .ilean, never computed; language servers are left to a later live mode. Rationale and the proposed export shape: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md.

Implementation plan: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md (fdu-owned scanners; per-file facts are computed by fdu-owned streaming scanners, not embedded parsers).
