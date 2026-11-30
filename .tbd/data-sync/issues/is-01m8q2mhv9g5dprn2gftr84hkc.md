---
type: is
id: is-01m8q2mhv9g5dprn2gftr84hkc
title: "Slot diet: u32 generation and revision, niche EntryId, boxed name"
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-08-31-fdu-streaming-performance-parity.md
delegate: claude-code@vm
labels:
  - performance
  - memory
dependencies: []
parent_id: is-01kzwk20wzb7qcahfa3hq6mn4f
hold: null
hold_until: null
created_at: 2026-11-30T20:34:12.457Z
updated_at: 2026-11-30T20:34:21.293Z
started_at: 2026-11-30T20:34:21.293Z
---
H22 and the slot items of finding 6: size_of::<Slot>() is 136. Store the arena generation and entry revision in u32 without weakening ABA guards (retire an exhausted slot; carry a revision epoch so stamps never repeat), give EntryId a niche so Option<EntryId> is 8 B, and box each name. No persisted format holds these fields. Target 96 B per slot.
