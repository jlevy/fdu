---
type: is
id: is-01m9695j0y3pf9nfnks8ggzc3g
title: "#428 G1: Use a native path in the graph lexical-parent fixture"
kind: bug
status: closed
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m92g10vfcp8pchpxgk3bg3sc
hold: null
hold_until: null
review: null
created_at: 2026-12-06T18:16:57.627Z
updated_at: 2026-12-06T18:19:50.776Z
started_at: 2026-12-06T18:17:01.474Z
closed_at: 2026-12-06T18:19:50.776Z
close_reason: "Exact #428 hosted guards and all seven Windows writer tests passed. Independent G/H and current marked owner dispositions verify the conventional test module path and native path fixture."
resolution: null
duplicate_of: null
---
Astra #428 G1 found a Unix-only test path in the lexical-parent fixture. Commit cdf08b675207fd5c33bb1785829260192f0eaa0a joins native path segments. Exact independent H and Windows test job 145597706054 confirm the fixture passes. Track the marked owner disposition on the exact current draft.
