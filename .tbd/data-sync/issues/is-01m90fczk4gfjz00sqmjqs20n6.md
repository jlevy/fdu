---
type: is
id: is-01m90fczk4gfjz00sqmjqs20n6
title: Freeze the clock in CLI tree alias equivalence tests
kind: bug
status: closed
priority: 2
version: 3
delegate: codex@spud10
labels:
  - testing
dependencies: []
hold: null
hold_until: null
review: null
created_at: 2026-12-04T12:10:25.762Z
updated_at: 2026-12-04T12:54:14.637Z
started_at: 2026-12-04T12:28:48.029Z
closed_at: 2026-12-04T12:54:14.636Z
close_reason: "Detached, independently reviewed test-only fix #320 at 27da3e68 passed the two focused integration tests, strict Clippy, a delayed old/new comparison, and all 23 hosted checks."
resolution: null
duplicate_of: null
---
Local make check on PR #315 reached directory_queries. The alias comparison byte-for-byte failed solely because subprocesses crossed one second (0s versus 1s for the same 16 files and 136 bytes). Keep the alias and threshold assertions and make the fixture or time assertion deterministic across process scheduling. Reproduce with delayed invocations and compare against standard hosted checks.
