---
type: is
id: is-01m8ywy0f7zvxjfchx1pqe49xt
title: Preserve Python short strings across escaped physical newlines
kind: bug
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8yffqk35b52fx94drgjgccw
  - type: blocks
    target: is-01m8yy71b2hh24j0zgwzh7bza0
parent_id: is-01m8yffqk35b52fx94drgjgccw
hold: null
hold_until: null
review: null
created_at: 2026-12-03T21:28:26.342Z
updated_at: 2026-12-03T22:07:59.612Z
started_at: 2026-12-03T21:32:17.889Z
closed_at: 2026-12-03T22:07:59.612Z
close_reason: "Implemented and independently reviewed in #277 at 1edb6866. Exact hosted CI passed. Rust and CPython replay, 275 CLI goldens, repository self-check, and a real selective v5-to-v6 cache migration passed."
resolution: null
duplicate_of: null
---
A valid short Python string with a backslash followed by a physical newline stays in string context. CPython 3.12.13 parses and tokenizes the following as one string and reports no comment token.

```python
part = 'continued\
# literal'
```

The verified FDU code-analyzer-v5 CLI currently reports two physical lines, one code line, and one comment line. The shared classifier drops the ordinary short-quote mode at the physical newline. The initial lexer-boundary observer records a quote-context loss for this case, so structure can avoid asserting later statements from uncertain context.

Preserve the ordinary Python short-string mode across a continued LF, CRLF, or lone CR. Verify escapes, matching quotes, raw and bytes prefixes, real comments after the close, a dangling final backslash, byte splits and bounded source windows. Confirm the physical/code/comment counts in the CLI and the original literal spans in both the lexer and CPython. Decide the code analyzer identity based on changed counts and selective cache invalidation, then sync any affected report assertions and release notes.
