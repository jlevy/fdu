---
type: is
id: is-01m93www85yjjca0fkrh748855
title: Exclude foreign Rust type declarations from the written alias reference
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93v505j8wwssf333jpv9f4g
hold: null
hold_until: null
review: null
created_at: 2026-12-05T20:04:01.411Z
updated_at: 2026-12-05T22:32:49.613Z
started_at: 2026-12-05T22:29:23.628Z
closed_at: 2026-12-05T22:32:49.612Z
close_reason: "Fixed and independently verified at #452 live 6805a991 with full make check and hosted CI. Marked owner A/C dispositions 7446771498 and 7446771954. Associated pre-RHS fdu-d7gm remains open."
resolution: null
duplicate_of: null
---
The #452 rust-analyzer projection classifies a foreign type inside unsafe extern "C" { type A; } as an alias requiring an RHS. It raises an error while Syn correctly emits zero RHS-bearing non-associated aliases and preserves neighbors. Qualify foreign types as a separate census from trait and impl associated types. Confirm rejected malformed ordinary aliases still refuse the entire source.
