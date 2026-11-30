---
type: is
id: is-01m8q20x6qazp6bqz7d4na16d7
title: Opened-root query semantics, paging, and observation (#215 follow-up)
kind: epic
status: open
priority: 2
version: 12
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
labels: []
dependencies: []
child_order_hints:
  - is-01m8q21catxk6sbceg9wr1hetq
  - is-01m8q21d6x5kqsbkcdf8m1gk5v
  - is-01m8q21e1n591wqaard2tyshph
  - is-01m8q21f1rnvdh5n0f8d32gq5a
  - is-01m8q21fyhp8nptgj2v17mj6v1
  - is-01m8q21h38xn9vbmccahbc1n5f
  - is-01m8q21t39tfrsxmbpmwprpfr6
  - is-01m8q21tt18ec7s67ehmh547db
  - is-01m8q21vjerkkgwd1g2sgsmaht
  - is-01m8q21wdyrr4ef51514vjmcaj
created_at: 2026-11-30T20:23:28.727Z
updated_at: 2026-11-30T20:32:15.600Z
---
General improvements to what an opened-root read can select and what its rows and trees say, plus decision-gated proposals for paging, extension-level tallies, a folder's dominant key, a node-budgeted tree, and listing-derived watch registrations. Motivated by an embedder's audit (jlevy/fdu#215); every item is framed for any fdu caller. The observation fixes already in review are layers of stack #228 (#218, #219, #220; epic fdu-wytt).
