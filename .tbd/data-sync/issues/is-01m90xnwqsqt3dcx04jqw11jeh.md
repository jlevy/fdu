---
type: is
id: is-01m90xnwqsqt3dcx04jqw11jeh
title: Qualify relative JavaScript ESM import declaration targets
kind: task
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
review: null
created_at: 2026-12-04T16:19:57.816Z
updated_at: 2026-12-04T17:18:30.408Z
started_at: 2026-12-04T16:20:11.302Z
closed_at: 2026-12-04T17:18:30.407Z
close_reason: null
resolution: null
duplicate_of: null
---
Bind named and default static import anchors to authored module declarations under the already qualified Node relative source path scope. Re-derive pinned inputs and candidate and TypeScript facts before matching. Account explicitly for namespace, side effects, remote re-exports, star propagation and unavailable targets without running originals.

## Notes

Proof ce652b60 has exact original replay on 538 Metabrowser and 2 yocto-queue files. Metabrowser supplies 1,594 named declaration links, 557 function and 1,037 variable targets. Yocto supplies a direct named class through a default import. Both upstream written and path receipts regenerate byte for byte and forged receipts are refused. A pinned native read found three compiler expando bindings; the oracle now restricts symbol declarations to written lexical declarations and imports. Eight focused groups passed. Independent review and hosted CI remain open.

PR #351 Review A1 fixed locally at 72b692be. Both direct export paths now require one authored module declaration. The TypeScript reference counts module-scope symbols and filters synthetic property writes. Oxc counts authored module var occurrences independently. Nine focused groups passed, including a real importer refusing to link a repeated directly exported var. The hosted Metabrowser command and full dialect harness both passed. The two original receipts are byte-identical with 540 exact files and 1,595 links. Independent reconfirmation and hosted CI remain open.

Exact #351 head 98537ce4 has 23 green hosted checks. Independent follow-up cleared A1 duplicate direct exports. Complete 540-original receipts remain byte-identical with 1,595 exact source links.
