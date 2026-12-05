---
type: is
id: is-01m949q6ad6rayy0vszxxazww5
title: Preserve typed Python declaration encoding refusal in the selected graph
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
hold: null
hold_until: null
created_at: 2026-12-05T23:48:06.602Z
updated_at: 2026-12-05T23:48:07.439Z
started_at: 2026-12-05T23:48:07.438Z
---
Replaying all 1,807 pinned CPython Lib originals through the installed compiler-backed graph matches every declaration in 1,787 eligible files and withholds all 20 ineligible files. A compile-accepted ASCII original declaring latin1, Lib/test/tokenizedata/coding20731.py (Git blob b0e227ad110e94554194adf031619c7a174e4b4f), is explicitly excluded by the UTF-8 Ruff projection but the selected graph reports an operational provider failure. Carry the known encoding cause as a typed unsupported outcome, preserving actual compiler decisions, original source identities, valid neighboring files, low limits, and genuine operational failure. Preserve default graph and worker behavior. Reproduce both encodings on original files and installed/native surfaces. Use compiler and Ruff reference receipt classifications rather than relabeling the discrepancy. Raw replay E/python-compiler-cpython-lib-candidate/replay-1/report.json.
