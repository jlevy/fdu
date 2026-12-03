---
type: is
id: is-01m8yy71b2hh24j0zgwzh7bza0
title: Stream scanner-ready Python names and punctuation
kind: task
status: closed
priority: 2
version: 10
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8yy71s6mk0ptdf61wqky5f5
  - type: blocks
    target: is-01m8yffqk35b52fx94drgjgccw
parent_id: is-01m8yffqk35b52fx94drgjgccw
hold: null
hold_until: null
review: null
created_at: 2026-12-03T21:50:50.720Z
updated_at: 2026-12-03T23:27:51.253Z
started_at: 2026-12-03T22:12:38.197Z
closed_at: 2026-12-03T23:27:51.252Z
close_reason: The private bounded lexical-input adapter and native replay are implemented and verified through exact-head CI. Layout and public structure integration have separate beads.
resolution: null
duplicate_of: null
---
Produce bounded Python names and punctuation from the shared classifier’s committed code fragments and literal transitions. Keep half-open offsets in the original bytes and distinguish statement code from replacement expressions. Combine ordinary-string prefixes with their following quote only at a verified token boundary. Keep soft keywords as names until the scanner has statement context.

Replay the same normalized facts against the CPython fixtures and under every byte split, including UTF-8 characters and operator spans. Retain a source range when the spelling exceeds the configured bound, and report incomplete identification without treating a truncated spelling as a name. Keep entity recognition in fdu-7osi.

## Notes

Draft #278 pins 99 CPython token spans for names, numbers, compound punctuation, quotes with prefixes, and nested replacement expressions. The fixture checks all three newline forms with and without a UTF-8 BOM. The next production slice consumes committed code fragments and literal transitions and replays the fixture at every byte split. https://github.com/jlevy/fdu/pull/278

Tentative Unicode policy for that slice: pin identifier classification to the same Unicode revision as the 3.12 oracle and preserve raw source spelling and byte spans. A full-position comparison found that unicode-ident 1.0.24 (Unicode 17.0.0) accepts 9,571 additional starts and 9,758 additional continuations beyond CPython 3.12.13 (Unicode 15.0.0), with zero missing entries. The CPython non-ASCII start and continuation-only tables can be encoded in 1,037 intervals (8,296 bytes before compression). Consider an ASCII fast path and pinned generated ranges as the first candidate. Prove classification and measure scanner cost before choosing the representation. Binding normalization and declaration recognition belong to the consumer.

Use numeric states to avoid false operators inside .125e-2 and false names inside 0xCA_FE. Preserve the second dot in 12..real as the attribute operator. A bounded spelling cap must retain the full span and indicate incomplete identification.

The external-scratch Rust interval prototype matched the pinned CPython start and continuation classifications at all 1,114,112 code-point positions. Classification bitmap SHA-256 9f40c2d1d6da73889efd15982c55dc4ede677584a07bf0aa8908c9124c7fdb72. This confirms the representation can match. It leaves scanner integration and paired performance open.

Draft #279 at ca4f32f593dec4e19a561ff3be907d23b3510100 assembles bounded Python token spans over committed lexer fragments. Native checks cover the 99-span boundary fixture and 238 spans from a byte-identical FDU rollup example. Astra A1 and A2 were corrected and follow-up review passed. The observer is instantiated by tests until the structure analyzer adopts it. Hosted Rust and CI verification are underway. https://github.com/jlevy/fdu/pull/279

All 21 exact-head hosted jobs passed on ca4f32f5. The six Rust token tests ran on Linux arm64, including both CPython witnesses, every byte split of the 99-span fixture, the 238-span FDU example, bounded spelling, continuation and loss. Independent review approved or confirmed each delta. Public structure integration remains in fdu-7osi. https://github.com/jlevy/fdu/actions/runs/47225514796
