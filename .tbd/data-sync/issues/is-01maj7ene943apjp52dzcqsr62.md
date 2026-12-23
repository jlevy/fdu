---
type: is
id: is-01maj7ene943apjp52dzcqsr62
title: Recursion preflight admits combined nesting that overflows the parser stack (also in v0.8.0)
kind: bug
status: open
priority: 1
version: 1
labels:
  - structure
dependencies: []
created_at: 2026-12-23T19:53:33.897Z
updated_at: 2026-12-23T19:53:33.897Z
---
structure_preflight limits nesting, unary runs and chains separately (256 each), so their product can reach tens of thousands of parser frames. Graph extraction of a small source file combining them aborts the process on v0.8.0 and on Stack #505 alike. Needs a combined depth budget. Pre-existing; not a stack regression.
