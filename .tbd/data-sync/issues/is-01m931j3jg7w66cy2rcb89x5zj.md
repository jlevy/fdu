---
type: is
id: is-01m931j3jg7w66cy2rcb89x5zj
title: Match class-owned Python type-alias annotation scope
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92wgk4zts22x6tmg2x5zgnp
hold: null
hold_until: null
review: null
created_at: 2026-12-05T12:06:16.896Z
updated_at: 2026-12-05T18:15:50.096Z
started_at: 2026-12-05T12:09:15.446Z
closed_at: 2026-12-05T18:15:50.096Z
close_reason: "Verified exact #443 head 06dac3c4: full local make check, 23 hosted successes, independent follow-up B and correctness C. A1 disposition published; general compiler binding and encoding use separate beads."
resolution: null
duplicate_of: null
---
Direct CPython 3.12.13 refuses a lambda or any comprehension in the value, bound or constraint of a type alias whose nearest lexical body is a class. Current #443 misses that owner context; Barry future-flag handling exposes newly admitted examples, while the basic gap predates it. Preserve module and function scope, nested methods, class-body compound statements, spans and whole-file refusal.
