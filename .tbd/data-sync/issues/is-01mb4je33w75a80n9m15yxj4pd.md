---
type: is
id: is-01mb4je33w75a80n9m15yxj4pd
title: "PR #519 A3: Returned portable paths must identify the same file on input"
kind: bug
status: closed
priority: 0
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:51:49.243Z
updated_at: 2026-12-30T23:13:22.623Z
closed_at: 2026-12-30T23:13:22.623Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: Blocker. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:252-278, 383-394; crates/fdu-core/src/engine_contract.rs:939-951; opened.py:888-891. Add explicit validated PortablePath input beside explicit literal native input across Rust and Python; distinguish Subtree from lexical Prefix; round-trip %, %25, backslash, %5C, non-UTF-8, surrogates, NFC/NFD, globs.
