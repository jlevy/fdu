---
type: is
id: is-01m91575q75msnpr0sbdf4zzf2
title: Expose qualified written imports on the private Python dependency worker
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9175v31y4931a3apfs975m5
parent_id: is-01m912d61wsqksmz872k1w6tbd
hold: null
hold_until: null
created_at: 2026-12-04T18:31:44.101Z
updated_at: 2026-12-04T19:05:57.600Z
started_at: 2026-12-04T18:31:55.097Z
---
Project retained declarations, class bases, import resolution facts and all written Python import rows from one verified native parse. Keep existing framed payloads byte-compatible and cover conditional, nested and non-base imports.

## Notes

Native-only local commit 6547abd57081282c4a172bb96a7e4201a41ab412 on exact base 753d94bab3c681feb89655386e6ae325a12e6f71. The private --import-dependency-worker frame appends existing typed written import rows to declarations, bases and retained import facts from the same parse. Added whole-frame tests for BOM/CRLF, conditional and nested imports, a base import, and byte literals for the three prior successful worker shapes. Pinned CPython 3.12.13 independently matched all four labelled original-byte rows and owner ranges. Rustfmt and whitespace gates passed. Native compilation and focused tests are pending the coordinated integration build.
