---
type: is
id: is-01m8yffqk35b52fx94drgjgccw
title: Verify scanner-ready lexer events before framework approval
kind: task
status: closed
priority: 2
version: 13
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8x2g7xndnecanw9j1yazjq7
  - type: blocks
    target: is-01m8ykc588h9rr35hnvgqwtyff
parent_id: is-01m8x2g7xndnecanw9j1yazjq7
child_order_hints:
  - is-01m8yhpphyndr05qr5gqhsapzm
  - is-01m8ywy0f7zvxjfchx1pqe49xt
  - is-01m8yxebvffkfdzz86132xpeh3
  - is-01m8yy71b2hh24j0zgwzh7bza0
  - is-01m8yy71s6mk0ptdf61wqky5f5
hold: null
hold_until: null
review: null
created_at: 2026-12-03T17:33:27.009Z
updated_at: 2026-12-04T00:35:47.928Z
started_at: 2026-12-03T17:50:29.347Z
closed_at: 2026-12-04T00:35:47.927Z
close_reason: "The bounded token, literal and logical-layout contracts now replay over the shared Python lexer with native spans, byte-split stability, coverage limits, and empty-sink count equality. The final layout layer #284 is exact-head CI and independently reviewed. Production structure registration, extraction recovery, and timed empty-sink noninferiority remain separately tracked."
resolution: null
duplicate_of: null
---
Specify which shared lexer events the first Python scanner will consume, including declaration boundaries, logical newlines, indentation and lexical modes. Establish a bounded handoff, source byte offsets and chunk-invariant replay. Committed lexical fragments are a mechanical starting point; show the scanner-facing events can support the initial language fixtures without reconstructing independent string/comment lexing. Keep production entity recognition in fdu-7osi.

## Notes

Draft #271 at 0c830092 defines required Python token spans, literal boundaries, logical lines, indentation, and recovery. Five independent CPython 3.12 tests pass. This is acceptance preparation. The production lexer event stream and every-byte-split replay are still required to close the bead. https://github.com/jlevy/fdu/pull/271

Latest #271 contract head 0775a02a passes six CPython 3.12.13 tests. Tests cover LF, CRLF, lone CR, and a UTF-8 BOM, with negative controls for raw character columns, raw lone-CR tokenization and incorrect BOM text or offsets. Production capture and every-split replay remain open.

Draft #276 exposes ordinary quote delimiters and f-string field transitions at committed byte offsets. The same literal fixture replays against CPython and FDU at every byte split. On ae6e2e2e, all 31 focused Rust tests, eight CPython tests, and Rust Clippy with all build features passed. Reviewer A1 identified an escaped ordinary triple delimiter; the follow-up explicitly reports uncertain context at that point until the counter can verify the span. The pending ordinary quote corrections are fdu-qoav and fdu-t2sz. Normal-code tokens, logical lines, and suites still need production replay.
https://github.com/jlevy/fdu/pull/276
