---
type: is
id: is-01m91yc95tyxg0w23vf6mh7sn0
title: Verify the real private graph and report join for native path identities
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m8wjvxnbn4asr81h0e4tv8aq
hold: null
hold_until: null
review: null
created_at: 2026-12-05T01:51:25.881Z
updated_at: 2026-12-05T02:22:05.341Z
started_at: 2026-12-05T01:54:42.847Z
closed_at: 2026-12-05T02:22:05.340Z
close_reason: "All 23 exact #393 c2e085f2 checks green, no Astra A findings. Verified real private graph/report join test execution on Linux, macOS and Windows, including native raw keys, parent links, literal Unix backslashes and fixture counts. Linux and macOS byte-stable ASCII graph fixture checks passed. Public export contract and production parity remain separate."
resolution: null
duplicate_of: null
---
Draft #393 c2e085f2 uses the real private retained graph writer and ordinary report JSON to check lossless Unix-byte and Windows-wide-unit path collisions, literal Unix backslashes, encoded parent keys and terminal counts. Preserve the existing ASCII fixture exactly. Astra senior A reports no findings. Verify the exact hosted Rust matrix including Windows before closing this private proof. The public graph schema, export request and production graph admission remain separate.

## Notes

Draft #393 exact c2e085f2 adds real private graph and report join for colliding paths. Independent Astra A reviewed the raw-key/parent scope with no findings and verified 19 Python controls. Actual native Windows Rust verification is still in CI; preserve ASCII fixture and public contract boundaries.
