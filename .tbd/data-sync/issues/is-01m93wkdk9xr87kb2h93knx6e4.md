---
type: is
id: is-01m93wkdk9xr87kb2h93knx6e4
title: Finish native refusal for duplicated decorated export orders
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
created_at: 2026-12-05T19:58:51.489Z
updated_at: 2026-12-05T19:58:51.489Z
---
The #377 inherited replay at #451 61ec8706 shows native Oxc and the Oxc adapter refusing while the TypeScript adapter admits @dec export default @decorate(...) class and export @dec export declare class in both interface and enum projections. Three neighboring malformed sources now jointly refuse after #381. Preserve those controls and the qualified valid uses. Scope overlaps fdu-r37w but these exact original bytes still disagree. Evidence is review-377-astra/inherited-controls-at-451.json.
