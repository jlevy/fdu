---
type: is
id: is-01m8x6wm871gq1gf764eyzgqdc
title: Pin the renamed vidtk-cli source package for demo verification
kind: chore
status: closed
priority: 2
version: 3
delegate: codex@spud10
labels:
  - demo
dependencies: []
hold: null
hold_until: null
review: null
created_at: 2026-12-03T05:43:57.958Z
updated_at: 2026-12-03T08:06:55.143Z
started_at: 2026-12-03T05:44:37.498Z
closed_at: 2026-12-03T08:06:55.142Z
close_reason: "Merged FDU PRs #261 and #264. Fetched main 5b07a11a pins a8793853; package name, binary, and first-party policy were verified. All 21 jobs passed on both reviewed heads and their merges; the final recorded demo verified 38/38 changes across 171 frames and left no Chrome profiles. The future registry adoption remains fdu-zt2x."
resolution: null
duplicate_of: null
---
Align the vendored Git commit with the corrected Metabrowser pin, use the vidtk-cli package identity in the development lock and first-party provenance policy, and verify a real FDU demo. The future registry transition remains tracked by fdu-zt2x.
