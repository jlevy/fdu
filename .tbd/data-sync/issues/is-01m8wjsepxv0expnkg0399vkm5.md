---
type: is
id: is-01m8wjsepxv0expnkg0399vkm5
title: "PR #239 D2: use Lean's raw-string delimiter grammar"
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels: []
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-02T23:52:42.443Z
updated_at: 2026-12-02T23:52:42.443Z
---
Astra traced a Lean raw string using more than 255 hash marks to Rust's shared opener bound. Separate or explicitly bound the Lean path and test the boundary across chunks. Review D https://github.com/jlevy/fdu/pull/239#issuecomment-7362323973.
