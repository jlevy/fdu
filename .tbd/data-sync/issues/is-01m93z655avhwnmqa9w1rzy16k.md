---
type: is
id: is-01m93z655avhwnmqa9w1rzy16k
title: Distinguish a foreign Rust type declaration from an invalid foreign RHS
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93v505j8wwssf333jpv9f4g
hold: null
hold_until: null
created_at: 2026-12-05T20:44:02.601Z
updated_at: 2026-12-05T22:29:23.650Z
started_at: 2026-12-05T22:29:23.650Z
---
Independent exact #452 follow-up reproduces raw rustfmt/rust-analyzer acceptance of unsafe extern "C" { type X = u16; }, and Syn refusal. Pinned rustc 1.100.0 reports that a foreign type cannot have a body, in addition to the unstable extern_types diagnostic also present for a well-formed RHS-less declaration. Cover zero-record legal foreign syntax, invalid RHS and neighboring alias preservation separately. Evidence review-452-astra/followup-e5c1d660/additional-boundaries.json. Inherited before A repairs.
