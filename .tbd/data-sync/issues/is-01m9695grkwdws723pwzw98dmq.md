---
type: is
id: is-01m9695grkwdws723pwzw98dmq
title: "#428 F1: Preserve conventional graph writer test module linkage"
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
created_at: 2026-12-06T18:16:56.332Z
updated_at: 2026-12-06T18:19:50.759Z
started_at: 2026-12-06T18:17:01.406Z
closed_at: 2026-12-06T18:19:50.759Z
close_reason: "Exact #428 hosted guards and all seven Windows writer tests passed. Independent G/H and current marked owner dispositions verify the conventional test module path and native path fixture."
resolution: null
duplicate_of: null
---
Astra #428 F1 found unconventional Rust test module/file linkage after a unique-basename fix. Commit 4b607140f5e4dbef907293c75ab3cb9edfe64b17 adopts the conventional graph_python_export module path. Exact independent G/H and hosted module/layout and atomic-write checks verified it. Track the marked owner disposition on the exact current draft.
