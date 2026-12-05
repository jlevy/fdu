---
type: is
id: is-01m931qnkjp4fnk790y9p2mgnt
title: Qualify bare TypeScript generator methods named constructor
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-05T12:09:19.217Z
updated_at: 2026-12-05T21:50:33.611Z
started_at: 2026-12-05T21:50:29.917Z
---
Astra’s exact #442 dedicated pass found eight pre-existing conservative refusals in plain/public nonstatic generator methods spelled *constructor. TypeScript 5.9.3 syntactic admission treats these as methods; all three retained native generations refuse. Static and escaped counterparts agree. Verify original written member role, range and ownership before broadening admission, and keep this distinct from the already verified escaped constructor case.

## Notes

Exact opt-in SWC generator-constructor candidate on #457 base retains original AST body, key, generator flags, nested owner and raw source span for bare, escaped, quoted and async-generator spellings. Across 406 original-byte controls, both compiler projections correct the same 120 rows and make no other verdict changes; all 406 strict SWC observations remain byte-identical. Registered corpus remains 606 exact, 16 agreed refusals, separate strict 409 exact. Retained 183 other disagreements: 159 declaration-file ambient-body composites (fdu-abeq), eight ordinary-file accessors per get and set plus eight private reserved-name generator rows. Ordinary async constructor and isolated accessor cases belong to fdu-miyi. No output schema change.
