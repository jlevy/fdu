---
type: is
id: is-01m92azsg7mtaec03bv5vyajxt
title: Keep raw graph path fixtures independent of host filename rules
kind: bug
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m929ed1ebbdx54f0td4h94vf
hold: null
hold_until: null
created_at: 2026-12-05T05:31:48.102Z
updated_at: 2026-12-05T05:32:02.599Z
started_at: 2026-12-05T05:32:02.598Z
---
PR #418 macOS rejects creating the deliberately malformed UTF-8 filename before traversal runs. Inject both lossless native names into the retained index using real observations and compare their graph, parent and report keys. Keep actual filesystem preparation in the other graph inventory tests.
