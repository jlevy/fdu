---
type: is
id: is-01m8qaqg9n5yy2s5zpsmpwn00v
title: Escape a POSIX backslash in portable paths (decision 6), decided as Q9
kind: task
status: in_progress
priority: 2
version: 15
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m8q21catxk6sbceg9wr1hetq
  - type: blocks
    target: is-01m8qaqd90a6gza2c6tb22j3n1
  - type: blocks
    target: is-01m8qaqdmxyy08rsvxgw9vjqx7
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
  - type: blocks
    target: is-01mb3tep705k2f8z05mzaed60q
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:37.781Z
updated_at: 2026-12-31T01:16:40.390Z
started_at: 2026-12-01T02:02:31.245Z
---
Gap G12 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F2 and decision 6. Decided 2026-11-30 as Q9 (as recommended). push_text escapes only % (opened/read.rs 1131-1143 at ffe42586), so a POSIX name a\b.txt keeps its backslash (probe P5): a portable path then holds a byte that is a separator on Windows, and fdu's own ancestor-name validation refuses any value holding a backslash, so such a directory cannot be named in a filter. Design: escape a backslash as %5C on every platform, with ordering keys, goldens, Python parity, and the engine architecture's escaping paragraph updated, as a breaking change in one minor release. Lands before U1 (fdu-2lvx) or in the same minor release, so U1's literal validation is final from its first release (review B9 on #223), and before an embedder stores portable identities.

## Notes

2026-12-30 (#516 2.1, Q9; PR #519 Review A, A3): Implemented on Layer 1 branch feat/roadmap-1-portable-identity (PR #520, stack #521, commit 34734d340). Escapes backslash as %5C in path_identity.rs, adds PortablePath::parse & to_native_path, explicit EntryPath::{Portable, Native} across Rust and Python (fdu.PortablePath), on-demand FileRow::portable_path() / TreeNode::portable_path() keeping 192-byte FileRow, and full collision round-trip tests. Passed make check and make cross-lint (all 5 targets). Leaves bead open until PR #520 merges.
