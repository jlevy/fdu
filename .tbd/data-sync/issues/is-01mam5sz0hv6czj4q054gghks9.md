---
type: is
id: is-01mam5sz0hv6czj4q054gghks9
title: "Capped refresh: stop before the removal loop when a listing hits its entry cap"
kind: task
status: in_progress
priority: 3
version: 2
delegate: antigravity-69bbc30a@spud10.local
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-24T14:03:15.857Z
updated_at: 2026-12-24T15:30:29.076Z
started_at: 2026-12-24T15:30:29.075Z
---
reconcile_target_inner (scan.rs) runs on into its removal loop after an EntryCap stops a listing, so it queues false removals before within_entry_cap fails the pass. Reachable: a pooled root that grew past 256 entries since its snapshot. Harmless today because the pool discards the whole attempt, index included. 40 warm roots, 20 grown past the cap: 5 of 5 runs matched the cold answer but for ages. Reported by the macOS review on PR #506, planned as Layer 11.
