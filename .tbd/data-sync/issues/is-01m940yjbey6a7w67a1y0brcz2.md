---
type: is
id: is-01m940yjbey6a7w67a1y0brcz2
title: Qualify Lean declaration source positions on CRLF originals
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041py4wz2r8j3f43ncngbp
hold: null
hold_until: null
review: null
created_at: 2026-12-05T21:14:51.117Z
updated_at: 2026-12-09T00:12:07.059Z
started_at: 2026-12-05T21:15:02.046Z
closed_at: 2026-12-09T00:12:07.059Z
close_reason: "Delivered and verified on Stack #458 in ready PR #460 (e4a0429d5, Reviews A/B/C, 23/23 CI green); mapping-cost optimization landed in PR #481 (fdu-sgdx)."
resolution: null
duplicate_of: null
---
Independent exact PR #455 review found a Lean 4.36.0 compiler-accepted CRLF declaration source that the current byte-preserving adapter reports unavailable with isolated carriage returns. Keep CRLF outside parity claims until a pinned independent oracle verifies original byte spans rather than normalized offsets across LF/CRLF pairs, mixed endings, lone CR, BOM and Unicode names. Record parser eligibility, diagnostics and mapping independently. Keep ordinary reports and qualified LF results unchanged. Plan: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md.

## Notes

Draft #460 e4a0429d5a0fe51a8f2f79732c0e9c7ccd3be6c9 above #459 in stack #458. FileMap bridge verifies normalized/original UTF-8 positions, slices and EOF while preserving written names and partial namespace prefixes. Coordinator four-file/90-record gate passes. Sealed 508 LF outputs byte-identical (487/21, 21,545 facts), 40 newline controls (21/19, 47 records), six minimizers, 39 prior controls and 21 direct mapping tests pass. Resource and mapping-cost qualification, imported grammar, wrappers and installed Lean remain separately open. See astra-lean-crlf-proof and astra-lean-crlf-patch.
