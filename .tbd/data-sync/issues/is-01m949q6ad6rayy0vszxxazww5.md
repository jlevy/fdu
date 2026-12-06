---
type: is
id: is-01m949q6ad6rayy0vszxxazww5
title: Preserve typed Python declaration encoding refusal in the selected graph
kind: bug
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
hold: null
hold_until: null
created_at: 2026-12-05T23:48:06.602Z
updated_at: 2026-12-06T18:19:56.207Z
started_at: 2026-12-05T23:48:07.438Z
---
Replaying all 1,807 pinned CPython Lib originals through the installed compiler-backed graph matches every declaration in 1,787 eligible files and withholds all 20 ineligible files. A compile-accepted ASCII original declaring latin1, Lib/test/tokenizedata/coding20731.py (Git blob b0e227ad110e94554194adf031619c7a174e4b4f), is explicitly excluded by the UTF-8 Ruff projection but the selected graph reports an operational provider failure. Carry the known encoding cause as a typed unsupported outcome, preserving actual compiler decisions, original source identities, valid neighboring files, low limits, and genuine operational failure. Preserve default graph and worker behavior. Reproduce both encodings on original files and installed/native surfaces. Use compiler and Ruff reference receipt classifications rather than relabeling the discrepancy. Raw replay E/python-compiler-cpython-lib-candidate/replay-1/report.json.

## Notes

2026-12-05 23:57 UTC. All six installed API/native CLI/installed CLI JSON and JSONL modes agreed on full normalized rows. All 75,455 supported declarations on 1,787 files matched. One typed coverage disagreement on coding20731.py repeats in each mode. Replay digest a065ab337941a7cb725b5e3d269dbd1836ca268fc70aeddd2cbb6549f8d14f62. Candidate on prospective P5 tree carries a typed refusal in the explicitly selected worker mode; it preserves original bytes, the ordinary worker wire behavior and current graph schema. Patch E/python-compiler-cpython-lib-candidate/fdu-61lj-candidate.patch. Scoped and installed replay gates remain pending.

Dec 6 candidate E4EA467D exact source patch (SHA e4ea467d822d660b729267df83f673c7feacecacb76325dc5781401a0361304f) restricts unsupported_encoding to the selected protocol mode. Native 22 tests and targeted Rust graph/legacy decoder and real pinned CPython/Ruff tests passed. Earlier compile errors retained separately. CLI and installed tests running and six-mode CPython Lib replay queued.
