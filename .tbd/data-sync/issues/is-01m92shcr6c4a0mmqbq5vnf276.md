---
type: is
id: is-01m92shcr6c4a0mmqbq5vnf276
title: Qualify TypeScript class-expression carriers and written members
kind: task
status: closed
priority: 1
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
child_order_hints:
  - is-01m92vdac465j372b367hyx4rw
  - is-01m92vdas4z3pq7zpqqad1wsq1
hold: null
hold_until: null
review: null
review_changed_at: 2026-12-05T11:49:20.552Z
created_at: 2026-12-05T09:46:04.933Z
updated_at: 2026-12-05T11:49:20.552Z
started_at: 2026-12-05T09:46:06.896Z
closed_at: 2026-12-05T11:49:20.549Z
close_reason: "Scoped plain TypeScript layer #440 verified on exact 2f57bbc2fe37b8c07928e4ebb33d8eb1e95e6efc: 409 strict files, full local make check, 23 applicable hosted checks and Astra approval. TSX and remaining frontend disagreements stay tracked under fdu-1f90."
resolution: null
duplicate_of: null
---
Verify source-spelled class-expression names, original byte ranges, immediate authored members and lexical ownership. Use the complete pinned TypeScript classExpressions originals (15 files with 22 carriers and 19 members) and existing zero-carrier TypeScript cohorts. Keep the compiler syntax profile explicit and prior probes compatible. Keep the known TSX admission disagreements in the separately tracked gate.

## Notes

Implemented locally in b4b750afa06a8d3170e1af41670bad8fa95ed10b over 201afa3a18cdb7fa312a30abbc2ee236ce074be0. Clean exact replay: all 409 pinned plain-TypeScript originals, 22 carriers, 19 members, 395 zero-carrier files. Existing SWC compiler-profile admission and shared byte materializer; no new admission filters or dependencies. 58 native tests, 49 reference/control tests, strict SWC-enabled and JavaScript-only probe Clippy, architecture and documentation guards pass. Prior JS member and async modes byte-identical on all 945 originals, plus 60 deterministic controls. Durable receipt SHA256 00317eaa83bffda77f9d6f0796fc21d6b3d09457ce9560228e51f07894b25cbb in external agent-evidence/typescript-class-expressions/b4b750afa06a8d3170e1af41670bad8fa95ed10b. Full 191-file TSX matrix remains in fdu-1f90 and durable scout evidence; no TSX claim. Class-field await admission difference remains a failing comparison control. Parent owns stacking, full workspace make check, hosted CI, independent review and PR delivery. No push or PR from implementation worker.
