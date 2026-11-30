---
type: is
id: is-01m8q1wz483xw2xhkcmqymzxny
title: "Shrink the arena slot: EntryId niche, u32 revisions and generations, thin name"
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
  - memory
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:21:19.624Z
updated_at: 2026-11-30T22:56:13.668Z
started_at: 2026-11-30T22:56:10.009Z
closed_at: 2026-11-30T22:56:13.668Z
close_reason: "Duplicate of fdu-xp09 (in progress, a20034c3 on claude/fdu-memory-2-slot-diet): the same slot diet (u32 generation and revision, EntryId niche, boxed name, 96-byte slot). Merged per review A7 on #223; the core plan's A5 now cites fdu-xp09."
resolution: duplicate
duplicate_of: is-01m8q2mhv9g5dprn2gftr84hkc
---
Plan A item 5 (A5): Slot from 136 toward about 96 bytes. EntryId gains a niche so Option<EntryId> stops costing 24 B; revisions and generations become u32 with the wrap argument documented beside them; the name moves behind a thin pointer. H22 and the name half of H19/H20 from fdu-prph, applied to the slot both lifecycles share. Held by a compile-time size assertion; reference model and sessions unchanged.
