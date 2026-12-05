---
type: is
id: is-01m931qnkjp4fnk790y9p2mgnt
title: Qualify bare TypeScript generator methods named constructor
kind: bug
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
child_order_hints:
  - is-01m943y2dwbt1bj9m8r6sj86s7
hold: null
hold_until: null
created_at: 2026-12-05T12:09:19.217Z
updated_at: 2026-12-05T22:07:00.539Z
started_at: 2026-12-05T21:50:29.917Z
---
Astra’s exact #442 dedicated pass found eight pre-existing conservative refusals in plain/public nonstatic generator methods spelled *constructor. TypeScript 5.9.3 syntactic admission treats these as methods; all three retained native generations refuse. Static and escaped counterparts agree. Verify original written member role, range and ownership before broadening admission, and keep this distinct from the already verified escaped constructor case.

## Notes

Draft #459 cb97365983f3db2b31b79d7ba0714b2fb067611b above #457 in stack #458. The original typed key/role/generator witness fixes both compiler-profile projections on the same 120 of 406 held-out sources. Strict output identical on 406 controls and both ordinary entity modes on all 945 JavaScript and JSX originals (1,890 exact comparisons). TypeScript corpus remains 606 exact and 16 matching refusals across all 622 originals, plus 409 strict exact. 67 Rust and 28 Node test groups, Clippy and docs formatting pass. Remaining 159 ambient-file composites and 24 nonambient accessor/private-name cases are tracked by fdu-abeq, fdu-miyi and fdu-ptwa. Exact hosted/local gates and Astra review remain open.
