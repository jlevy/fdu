---
type: is
id: is-01majb1w18t4nsc16s7v2n741w
title: "Automount tests cannot run in cloud sessions or CI: run them as root on a machine with autofs for Stack #505"
kind: task
status: closed
priority: 1
version: 6
labels:
  - linux
dependencies:
  - type: blocks
    target: is-01majav6wgshjs43cwk5jhjdjs
  - type: blocks
    target: is-01maj4fz26s5fnxt9k64qvjw8a
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
review: null
created_at: 2026-12-23T20:56:28.967Z
updated_at: 2026-12-24T12:59:42.126Z
closed_at: 2026-12-24T12:59:42.126Z
close_reason: All 7 automount tests passed with 0 skipped at f7dbdc80, as root in a Linux 6.8 VM with autofs. Adding the VM recipe to linux-host-gate.md is tracked separately.
resolution: null
duplicate_of: null
---
linux-host-gate.md step 3 needs 0 skipped. The cloud VM kernel lacks CONFIG_AUTOFS_FS, so 5 of 7 tests in volumes_automount skip (also on main), and CI runs them unprivileged, where they skip as well. Stack #505 refactors the walk code carrying the automount bit. Needs a run as root on a kernel with autofs at the final head, or the maintainer's explicit acceptance.

## Notes

Solved: qemu VM with Ubuntu kernel 6.8.0-163 has autofs. At 9538a5bf all 7 tests passed as root, 0 skipped. Remaining: rerun at the final head and add the recipe to linux-host-gate.md.
