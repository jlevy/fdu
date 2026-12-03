---
type: is
id: is-01m8yxebvffkfdzz86132xpeh3
title: Preserve escaped quotes inside ordinary Python triple strings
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
created_at: 2026-12-03T21:37:22.286Z
updated_at: 2026-12-03T22:07:59.623Z
started_at: 2026-12-03T21:37:23.373Z
closed_at: 2026-12-03T22:07:59.623Z
close_reason: "Implemented and independently reviewed in #277 at 1edb6866. Exact hosted CI passed. Rust and CPython replay, 275 CLI goldens, repository self-check, and a real selective v5-to-v6 cache migration passed."
resolution: null
duplicate_of: null
---
A triple-quoted ordinary Python string stops only at an unescaped run of three matching quotes. CPython accepts the fixture python-escaped-triple-quote.py as one literal spanning from byte 4 to byte 36. Its opening occupies bytes 4–7, and its verified closing delimiter occupies 33–36. An escaped run starts at byte 13.

The preexisting line counter can close on the escaped run. Review A of #276 found that its initial observer could therefore report a false LiteralEnd at byte 13. The observer needs to declare loss at the untrusted boundary until classification is corrected.

Carry backslash parity across bounded windows, consume an escaped quote as literal text, and test even backslashes and valid triple closes, all original newline forms, escaped quote runs, real comments after the close, and a terminal unterminated literal. Verify counts and source boundaries against CPython. The code analyzer identity can advance once together with the related ordinary short-string continuation correction in fdu-qoav.
