---
type: is
id: is-01m8q1tb0ce7hwzwzk1svfbcqv
title: "Pinned reads phase 3: shallow chunk copies and other pin holders"
kind: task
status: open
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - concurrency
dependencies: []
parent_id: is-01m8q1t083167h6gfxpj45rm8b
created_at: 2026-11-30T20:19:53.484Z
updated_at: 2026-12-30T15:54:39.685Z
---
Put each directory payload behind its own Arc in shared storage so a chunk copy never deep-copies a child map and the copy budget bounds bytes exactly; build IndexHandle::snapshot from a pin for shared indexes; offer pins to IndexHandle callers outside an opened root if one needs them. Whether a continuation may hold a pin (U9) is a separate product decision recorded in the plan.
