---
type: is
id: is-01m90xnwqsqt3dcx04jqw11jeh
title: Qualify relative JavaScript ESM import declaration targets
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
created_at: 2026-12-04T16:19:57.816Z
updated_at: 2026-12-04T16:44:55.067Z
started_at: 2026-12-04T16:20:11.302Z
---
Bind named and default static import anchors to authored module declarations under the already qualified Node relative source path scope. Re-derive pinned inputs and candidate and TypeScript facts before matching. Account explicitly for namespace, side effects, remote re-exports, star propagation and unavailable targets without running originals.

## Notes

Proof ce652b60 has exact original replay on 538 Metabrowser and 2 yocto-queue files. Metabrowser supplies 1,594 named declaration links, 557 function and 1,037 variable targets. Yocto supplies a direct named class through a default import. Both upstream written and path receipts regenerate byte for byte and forged receipts are refused. A pinned native read found three compiler expando bindings; the oracle now restricts symbol declarations to written lexical declarations and imports. Eight focused groups passed. Independent review and hosted CI remain open.
