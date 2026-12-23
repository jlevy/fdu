---
type: is
id: is-01m8q2mhv9g5dprn2gftr84hkc
title: "Slot diet: u32 generation and revision, niche EntryId, boxed name"
kind: task
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-08-31-fdu-streaming-performance-parity.md
delegate: claude-code@vm
labels:
  - performance
  - memory
dependencies: []
parent_id: is-01kzwk20wzb7qcahfa3hq6mn4f
hold: null
hold_until: null
review: null
created_at: 2026-11-30T20:34:12.457Z
updated_at: 2026-12-23T16:53:30.911Z
started_at: 2026-11-30T20:34:21.293Z
closed_at: 2026-12-23T16:53:30.911Z
close_reason: "Integrated 96-byte Slot diet (8-byte niche EntryId, u32 gen/rev + u32 revision_epoch, PackedExtId, Box<OsStr>) in Block 5 PR #501 (a2e154b00, 60cbbf736); measured in exp-245 & exp-246; 21/21 CI green."
resolution: null
duplicate_of: null
---
H22 and the slot items of finding 6: size_of::<Slot>() is 136. Store the arena generation and entry revision in u32 without weakening ABA guards (retire an exhausted slot; carry a revision epoch so stamps never repeat), give EntryId a niche so Option<EntryId> is 8 B, and box each name. No persisted format holds these fields. Target 96 B per slot.
