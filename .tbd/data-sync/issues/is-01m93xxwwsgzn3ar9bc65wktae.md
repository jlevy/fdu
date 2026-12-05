---
type: is
id: is-01m93xxwwsgzn3ar9bc65wktae
title: Qualify an opt-in Lean native declaration projection before production integration
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041py4wz2r8j3f43ncngbp
hold: null
hold_until: null
created_at: 2026-12-05T20:22:03.413Z
updated_at: 2026-12-05T21:02:37.756Z
started_at: 2026-12-05T20:32:27.541Z
---
Use Lean 4.36.0’s parser with the already pinned Init notation environment. Project bounded authored direct definitions and theorems from original syntax without serializing the full tree. Compare whole-file outcomes, written names, owners and byte spans against the independent pinned .ilean cohort and held-out original and malformed controls. Document syntax extensions and scope limitations. Keep the ordinary FDU scanner unchanged. Time equal parse and projection work after exactness.

## Notes

Native Lean draft #455 a57437fc over #454 b1d153f1 now formally publishes the candidate and documented profile boundaries. Exact merged local body replay passes 4 originals/90 complete ordered records and compiler-checked scope controls. Larger independent 508-file run has 487 accepted, 115 zero, 21 genuine parser-context refusals, and all 21,545 emitted name/kind/span facts match .ilean reference definitions. Parsed scope handling adds 43 originals while preserving all prior arrays. 131 omitted wrapper/mutual records and 675 compiler-vs-written name distinctions remain explicit. Open fdu-juy8, fdu-6zdq, fdu-oarl. Await exact hosted and independent review; no ordinary-scan or installed product change.
