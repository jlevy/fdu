---
type: is
id: is-01m8qaqg9n5yy2s5zpsmpwn00v
title: Escape a POSIX backslash in portable paths (decision 6), decided as Q9
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies:
  - type: blocks
    target: is-01m8q21catxk6sbceg9wr1hetq
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:37.781Z
updated_at: 2026-12-01T02:03:29.872Z
started_at: 2026-12-01T02:02:31.245Z
---
Gap G12 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F2 and decision 6. Decided 2026-11-30 as Q9 (as recommended). push_text escapes only % (opened/read.rs 1131-1143 at ffe42586), so a POSIX name a\b.txt keeps its backslash (probe P5): a portable path then holds a byte that is a separator on Windows, and fdu's own ancestor-name validation refuses any value holding a backslash, so such a directory cannot be named in a filter. Design: escape a backslash as %5C on every platform, with ordering keys, goldens, Python parity, and the engine architecture's escaping paragraph updated, as a breaking change in one minor release. Lands before U1 (fdu-2lvx) or in the same minor release, so U1's literal validation is final from its first release (review B9 on #223), and before an embedder stores portable identities.
