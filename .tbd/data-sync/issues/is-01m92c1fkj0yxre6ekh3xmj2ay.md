---
type: is
id: is-01m92c1fkj0yxre6ekh3xmj2ay
title: Mint independent capture identities after fork and PID reuse
kind: bug
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m92a7q0n4gh6tb1kryjgrsbz
hold: null
hold_until: null
review: null
created_at: 2026-12-05T05:50:12.081Z
updated_at: 2026-12-07T03:39:21.163Z
started_at: 2026-12-06T18:19:19.279Z
closed_at: 2026-12-07T03:39:21.163Z
close_reason: "Already implemented and verified in PR #419 (crates/fdu-core/src/graph/graph_capture_token.rs:14-20): CaptureToken::new() mints 16 bytes directly via getrandom::fill(&mut bytes) with no inherited process state and maps failures to Error::CaptureIdentity; verified clean in dedicated security review on #419."
resolution: null
duplicate_of: null
---
Review A2 on #419. Mint each explicit capture identity from system entropy without inherited process state. Validate the existing locked entropy crate and retain a typed failure if entropy is unavailable.
