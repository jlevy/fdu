---
type: is
id: is-01m93xxwwsgzn3ar9bc65wktae
title: Qualify an opt-in Lean native declaration projection before production integration
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041py4wz2r8j3f43ncngbp
hold: null
hold_until: null
created_at: 2026-12-05T20:22:03.413Z
updated_at: 2026-12-05T20:32:31.479Z
started_at: 2026-12-05T20:32:27.541Z
---
Use Lean 4.36.0’s parser with the already pinned Init notation environment. Project bounded authored direct definitions and theorems from original syntax without serializing the full tree. Compare whole-file outcomes, written names, owners and byte spans against the independent pinned .ilean cohort and held-out original and malformed controls. Document syntax extensions and scope limitations. Keep the ordinary FDU scanner unchanged. Time equal parse and projection work after exactness.

## Notes

The separate local declaration-corpus mode uses pinned Lean 4.36.0 native syntax, fixed Init notation, structured per-file outcomes, original UTF-8 byte spans and written namespace/name identity. The 4 registered originals/90 records agree with the archived native/.ilean reference; Unicode, empty, invalid UTF-8 and malformed/no-prefix controls pass. Independent 508-file/7,043,301-byte scout under lean-declaration-independent-508 found 444 accepted and 64 unavailable (21 fixed-Init parser diagnostics, 43 scope closure cases), 337 exact files on the old .ilean decls filtering, and 104 omitted selected records mostly caused by command wrappers. Separate 577 semantic identity spelling differences and 19 records found through .ilean definition references from real written name/range mismatches. Broader support is open. Add qualified compound closer and EOF namespace controls and verified metadata-scope normalization before claiming wider parity. No production registration or performance claim.
