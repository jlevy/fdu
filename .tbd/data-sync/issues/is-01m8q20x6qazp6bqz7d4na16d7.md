---
type: is
id: is-01m8q20x6qazp6bqz7d4na16d7
title: "Opened-root query semantics, paging, and observation (#516 / #215 follow-up)"
kind: epic
status: open
priority: 2
version: 34
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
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
  - is-01m8qaqd90a6gza2c6tb22j3n1
  - is-01m8qaqdmxyy08rsvxgw9vjqx7
  - is-01m8qaqe1xz4h52p7b74bf5fq8
  - is-01m8qaqefc0g8bs18vcbm3nm54
  - is-01m8qaqew57e5smg5zccn1dw45
  - is-01m8qaqf9sqh9x79em6a34dj8j
  - is-01m8qaqfs1cr6j3t4k0c3ysbba
  - is-01m8qaqg9n5yy2s5zpsmpwn00v
  - is-01m8qaqgsh9xqyeywkyaqzah86
  - is-01m8qaqha5f2h7r0ceb24skemz
  - is-01m8qaqhvdnsdy3s3jpp1mw1t1
  - is-01m8qaqjbhfwx2rs3bcv7990kp
  - is-01m8qaqjw0es4s6hxf7jcv9647
  - is-01m8qaqkc9fpprf23h1tx1zst9
  - is-01m8qaqkynp2y5m6q7z6j7w89z
  - is-01m8qaqmdd3xqjbssc5pcgmnm1
  - is-01m8qaqn4hh9j9xgyx12dwrdrq
  - is-01m8qaqnm5fs8f5m173899hhwn
hold: null
hold_until: null
created_at: 2026-11-30T20:23:28.727Z
updated_at: 2026-12-30T15:53:19.787Z
started_at: 2026-12-01T17:56:44.053Z
---
General improvements to what an opened-root read can select and what its rows and trees say, plus the designs that change a stated rule, each decided by the maintainer on 2026-11-30 or 2026-12-01 (the plan's Decisions section): recency ranking, exact changed paths, observation that degrades instead of failing, backslash escaping, position-resumable continuations, ignore rules at a repository boundary, an ignored-from row field, a groups tally, extension-level tallies, a node-budgeted tree, listing-derived watch registrations, remote-filesystem detection, panic mapping in Python, prioritize's depth, and a registry classification profile. A folder's dominant key (U10) is parked by decision until a second caller. Motivated by an embedder's audit (jlevy/fdu#215); every item is framed for any fdu caller. The plan's Pull Request Map names the pull request that carries each item; the observation fixes are layers of stack #228 (#218, merged; #219 and #220, open; epic fdu-wytt).

## Notes

2026-12-30: GitHub #215 closed and superseded by #516 (umbrella epic fdu-ekx9). Stack #228 (#218-#220, #230-#235, #242) shipped in fdu 0.7.0. Remaining Track A and Track C items are consolidated in plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md against v0.8.1 (4ea422ae4).
