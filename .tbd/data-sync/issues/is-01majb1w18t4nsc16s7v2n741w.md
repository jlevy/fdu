---
type: is
id: is-01majb1w18t4nsc16s7v2n741w
title: "Automount tests cannot run in cloud sessions or CI: run them as root on a machine with autofs for Stack #505"
kind: task
status: open
priority: 1
version: 3
labels:
  - linux
dependencies:
  - type: blocks
    target: is-01majav6wgshjs43cwk5jhjdjs
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-23T20:56:28.967Z
updated_at: 2026-12-23T21:08:50.237Z
---
linux-host-gate.md step 3 needs 0 skipped. The cloud VM kernel lacks CONFIG_AUTOFS_FS, so 5 of 7 tests in volumes_automount skip (also on main), and CI runs them unprivileged, where they skip as well. Stack #505 refactors the walk code carrying the automount bit. Needs a run as root on a kernel with autofs at the final head, or the maintainer's explicit acceptance.

## Notes

Maintainer accepted this gap for merging Stack #505 and the fixes PR (2026-12-23). Left open: the tests should still run as root on a kernel with autofs before the next release.
