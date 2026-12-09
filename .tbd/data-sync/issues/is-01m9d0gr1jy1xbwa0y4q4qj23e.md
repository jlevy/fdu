---
type: is
id: is-01m9d0gr1jy1xbwa0y4q4qj23e
title: "QA harness: do not warn when the first cache-on lines run is already warm"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
review: null
created_at: 2026-12-09T09:00:28.082Z
updated_at: 2026-12-09T09:23:26.113Z
started_at: 2026-12-09T09:00:28.814Z
closed_at: 2026-12-09T09:23:26.113Z
close_reason: "Fixed in #489 (head 83e7a8e5): reviews A and B resolved, CI green; awaiting maintainer merge."
resolution: null
duplicate_of: null
---
make release-stability on main 26aa9666 (Linux) recorded one harness warn: cache-analyze on-lines-2 'second run not materially faster (0.040s vs 0.040s)'. on-lines-1 was already warm (0 fresh, 1706 cached) because per-unit content records (#241) let the preceding --analyze=code runs leave lines records warm. Two warm runs cannot show the cold-to-warm saving, so judge_cache_reuse should note it rather than warn.
