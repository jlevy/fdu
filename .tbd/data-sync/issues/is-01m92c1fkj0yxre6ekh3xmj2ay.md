---
type: is
id: is-01m92c1fkj0yxre6ekh3xmj2ay
title: Mint independent capture identities after fork and PID reuse
kind: bug
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m92a7q0n4gh6tb1kryjgrsbz
hold: null
hold_until: null
created_at: 2026-12-05T05:50:12.081Z
updated_at: 2026-12-06T18:19:19.279Z
started_at: 2026-12-06T18:19:19.279Z
---
Review A2 on #419. Mint each explicit capture identity from system entropy without inherited process state. Validate the existing locked entropy crate and retain a typed failure if entropy is unavailable.
