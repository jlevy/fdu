---
type: is
id: is-01m8q1v7jbt6r79yba4eytvbcy
title: Separate documentation-comment lines in code counts
kind: task
status: open
priority: 3
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:22.729Z
updated_at: 2026-12-01T23:55:39.914Z
---
Count documentation-comment lines (Python docstrings, /** */ JSDoc, Rust ///, //! and #[doc], Lean /-- and /-!) separately from other comments, as an additive metric, doc_comment_lines. The plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, layer 4) places it in the structure unit so code-sloc-v1's identity does not move; open question 2 asks whether it belongs in the code unit instead. It uses the scanners' doc attachment, so it waits on the framework (fdu-7osi) and lands with the entity tallies (fdu-kxnb).
