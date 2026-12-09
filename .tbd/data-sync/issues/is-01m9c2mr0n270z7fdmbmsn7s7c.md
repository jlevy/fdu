---
type: is
id: is-01m9c2mr0n270z7fdmbmsn7s7c
title: Update SKILL.md, README.md, and crates/fdu-py/README.md for type-mix, 16 languages, row measures, and Python PreparedGraph Format typing
kind: task
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-09T00:18:21.843Z
updated_at: 2026-12-09T02:23:04.906Z
closed_at: 2026-12-09T02:23:04.906Z
close_reason: "Resolved on Stack #458 in PR #488 (d7bf8d991): updated SKILL.md (--type-mix, 16 languages), crates/fdu-py/README.md, kept README.md:241 aligned with its 15-row CODE table, and narrowed PreparedGraph format typing to Literal['json', 'jsonl', Format.JSON, Format.JSONL]; basedpyright 0 errors, docs-format-check + 25/25 CI green."
resolution: null
duplicate_of: null
---
Align user-facing docs with current behavior: add --type-mix to SKILL.md Selection row, update 15 languages -> 16 languages in SKILL.md:148 and README.md:241, document Selection(type_mix=...), row measures, clear_snapshot(), and prepare_graph() in crates/fdu-py/README.md, and accept Format in PreparedGraph.write_metadata/write_python type annotations.
