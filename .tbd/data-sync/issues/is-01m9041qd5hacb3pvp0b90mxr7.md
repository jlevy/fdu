---
type: is
id: is-01m9041qd5hacb3pvp0b90mxr7
title: Choose an exact extraction implementation per dialect
kind: task
status: closed
priority: 1
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m90b4m10ygr27d3b4vjab2jg
hold: null
hold_until: null
review: null
created_at: 2026-12-04T08:52:02.594Z
updated_at: 2026-12-11T10:03:33.552Z
started_at: 2026-12-04T09:07:38.921Z
closed_at: 2026-12-11T10:03:33.552Z
close_reason: "Decided 2026-12-11: ship pure-Rust in-process parser backends behind Cargo 'structure' build feature (ruff_python_parser 0.0.23 for Python, oxc_parser 0.159.0 for JS/JSX/TS/TSX, syn 2.0.119 for Rust, and in-tree lean_declarations.rs for Lean 4), default-on in fdu CLI and fdu-py, optional in fdu-core. Replaces external Python subprocess worker with one language-extensible StructureExtractor registry. Tracked in fdu-evl2, fdu-ddzz, fdu-vcip, fdu-44qi, fdu-sa2o, fdu-2g3n."
resolution: null
duplicate_of: null
---
Compare scanner continuation, verified fallback and parser-backed extraction where a partial prototype cannot meet the same contract. Keep parser/tooling dependencies optional or out of the runtime unless justified by portability, memory and performance evidence.

## Notes

Backend selection stays open under the release resource and platform gates. On the frozen top-level denominator the old JS/TS probe missed 4,429 declarations. Oxc and TypeScript agree on those original files. The existing JavaScript profile explicitly allows JSX on all registered extensions. The `.cjs` candidate selects script mode, whereas TypeScript’s syntax-only check accepts static imports there. The admission control keeps that difference visible and strict replay fails any observed disagreement.

- [#306](https://github.com/jlevy/fdu/pull/306) at `101003a2` passed independent review, hosted whole-file replay and standard CI. Exact comparison covers 9,646 Python declarations and 5,166 written imports, 6,448 JS/TS top-level declarations, 3,832 JS/TS written imports, and 29,039 JS/TS raw template spans.
- [#307](https://github.com/jlevy/fdu/pull/307) at `a51da7fa` passed independent review and local strict replay over 1,379 original files. It adds 14,916 exact JS entities, 2,260 exact TS entities, and 9,646 exact Python attribute records containing 4,685 docstrings, 1,043 decorators, and 716 positional bases. The pinned tbd corpus has no enums, so enum evidence is fixture-only until the real-dialect cohort replays. Hosted results are separate.

Production admission remains tentative. Both candidate dependencies fit the current Rust 1.100 floor. Actual release-target, dependency provenance, peak memory and quiet-host measurements are still required. Neither parser choice has a validated recoverable recursion bound for FDU’s in-process worker. Oxc’s generated recursive visitor can also overflow independently of parser nesting. Require safe refusal with explicit coverage before exposing either candidate through the engine, and replay the exact measured scope through the actual production owner.
