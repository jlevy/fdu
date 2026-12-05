---
type: is
id: is-01m93v505j8wwssf333jpv9f4g
title: Qualify written Rust non-associated type alias records
kind: task
status: in_progress
priority: 2
version: 9
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041p4e7tc34td3rt75bmar
child_order_hints:
  - is-01m93wwver849623n3hzgd297g
  - is-01m93www85yjjca0fkrh748855
  - is-01m93x9s3ycp1t0zdgsxs6kpvr
  - is-01m93z655avhwnmqa9w1rzy16k
  - is-01m93z65gzwth88nx6jzspxn1s
hold: null
hold_until: null
created_at: 2026-12-05T19:33:30.416Z
updated_at: 2026-12-05T20:44:02.974Z
started_at: 2026-12-05T19:34:16.701Z
---
Qualify a full authored non-associated type alias item projection with separate pinned rust-analyzer and Syn evidence. A staged native census finds 39 alias records in 21 positive and 128 no-alias originals, with 149 originals total and 5,195 prior function names intact. Preserve item, name, generics, RHS and semicolon spans and lexical source/module/function owner. Keep associated aliases separately counted. Include the hand-labelled fixture, original positive and zero-file evidence, and forged range controls before claiming exactness.

## Notes

Draft #452 99d0d93e over #451 61ec8706 is formally linked in #357. It matches all 149 originals and 39 complete non-associated alias records, including 128 zero-alias originals and 26 associated types counted separately. The same binary retains all 5,195 default function records. Thirty-seven controls, four Rust tests, scoped Clippy, formatting and workflow policy tests passed locally. Exact CI 47562643443 and native corpus 47562643486 are active. An independent review found two additional scope errors in held-out syntax even though every original matches: post-RHS where clauses and RHS-less foreign type declarations. Keep #452 and this bead open for exact repair and gates. Evidence is in rust-authored-type-aliases/patch-650fc580591ffea3.
