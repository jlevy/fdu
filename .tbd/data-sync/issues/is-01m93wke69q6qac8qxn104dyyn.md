---
type: is
id: is-01m93wke69q6qac8qxn104dyyn
title: Qualify top-level for await with a using binding
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
created_at: 2026-12-05T19:58:52.104Z
updated_at: 2026-12-05T19:58:52.104Z
---
In the #377 inherited control, pinned native Oxc refuses top-level for await (using resource of values) {} with surrounding .ts interface and enum declarations. Exact #451 61ec8706 TypeScript and Oxc reference adapters both admit it in each projection. Compare module, async and function contexts, explicit await using and positive ordinary resource for-of neighbors. Evidence is review-377-astra/inherited-controls-at-451.json.
