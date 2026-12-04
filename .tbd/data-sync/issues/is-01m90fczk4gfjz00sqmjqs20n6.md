---
type: is
id: is-01m90fczk4gfjz00sqmjqs20n6
title: Freeze the clock in CLI tree alias equivalence tests
kind: bug
status: open
priority: 2
version: 1
labels:
  - testing
dependencies: []
created_at: 2026-12-04T12:10:25.762Z
updated_at: 2026-12-04T12:10:25.762Z
---
Local make check on PR #315 reached directory_queries. The alias comparison byte-for-byte failed solely because subprocesses crossed one second (0s versus 1s for the same 16 files and 136 bytes). Keep the alias and threshold assertions and make the fixture or time assertion deterministic across process scheduling. Reproduce with delayed invocations and compare against standard hosted checks.
