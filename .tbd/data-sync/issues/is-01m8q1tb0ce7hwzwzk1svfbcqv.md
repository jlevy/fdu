---
type: is
id: is-01m8q1tb0ce7hwzwzk1svfbcqv
title: "Pinned reads phase 3: shallow chunk copies and other pin holders"
kind: task
status: in_progress
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels:
  - concurrency
dependencies: []
parent_id: is-01m8q1t083167h6gfxpj45rm8b
hold: null
hold_until: null
created_at: 2026-11-30T20:19:53.484Z
updated_at: 2027-01-02T03:42:00.880Z
started_at: 2027-01-02T03:41:59.373Z
---
Put each directory payload behind its own Arc in shared storage so a chunk copy never deep-copies a child map and the copy budget bounds bytes exactly; build IndexHandle::snapshot from a pin for shared indexes; offer pins to IndexHandle callers outside an opened root if one needs them. Whether a continuation may hold a pin (U9) is a separate product decision recorded in the plan.

## Notes

2027-01-01 (Decision 2A — Pulled forward into 0.9.0 Layer 4 / PR #524): PR #524 Review C (C1) measured 1.2-7.2 ms / 1.15-5.77 MiB Chunk-0 deep-clone stalls on 1-file pinned commits because Box<DirectoryEntry> held BTreeMap children inline. Pulling Entry::directory: Option<Arc<DirectoryEntry>> and DirectoryEntry::children: Arc<DirectoryChildren> forward into Layer 4 alongside plain Arc::make_mut + PinGate cuts 1-file pinned commits ~100-200x to ~30-40 KiB / <50 us.
