---
type: is
id: is-01m940yjbey6a7w67a1y0brcz2
title: Qualify Lean declaration source positions on CRLF originals
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041py4wz2r8j3f43ncngbp
hold: null
hold_until: null
created_at: 2026-12-05T21:14:51.117Z
updated_at: 2026-12-05T21:15:02.047Z
started_at: 2026-12-05T21:15:02.046Z
---
Independent exact PR #455 review found a Lean 4.36.0 compiler-accepted CRLF declaration source that the current byte-preserving adapter reports unavailable with isolated carriage returns. Keep CRLF outside parity claims until a pinned independent oracle verifies original byte spans rather than normalized offsets across LF/CRLF pairs, mixed endings, lone CR, BOM and Unicode names. Record parser eligibility, diagnostics and mapping independently. Keep ordinary reports and qualified LF results unchanged. Plan: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md.
