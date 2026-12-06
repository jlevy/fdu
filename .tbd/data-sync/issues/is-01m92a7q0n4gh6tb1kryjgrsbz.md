---
type: is
id: is-01m92a7q0n4gh6tb1kryjgrsbz
title: Stream the prepared metadata graph in both wire encodings
kind: task
status: in_progress
priority: 1
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
child_order_hints:
  - is-01m92bc57fg8cqepmsbyb6a03e
  - is-01m92c1f5kqnmy1gyfrhvgh0d4
  - is-01m92c1fkj0yxre6ekh3xmj2ay
  - is-01m969a50vxd1c9wvj0nnhq3wf
hold: null
hold_until: null
created_at: 2026-12-05T05:18:39.124Z
updated_at: 2026-12-06T18:19:28.150Z
started_at: 2026-12-05T05:18:49.130Z
---
Move the graph record envelope out of the test probe into the engine. Prove a metadata-only document and stream over the immutable prepared inventory, using one opaque capture identifier, lossless root and file keys, real captured completeness and provenance, and a terminal summary. Stop on a failed sink. Keep source producers and public CLI and Python wiring separate.

## Notes

Local source-only implementation on codex/prepared-metadata-graph-writer at 1544b983d076b78dc31f2dfe16e4fc122d2220b5, based exactly on #418 commit 319d1d966adbfcf779a1fb0145dc4eca4f1e35b2. Added PreparedCapture::write_metadata_graph for document and JSON Lines, typed per-preparation CaptureToken with randomized process namespace and unique ordinal, and shared envelope reused unchanged by previous probes. Existing typed tree status, metadata provenance, and controls serialize per manifest root; summary requires complete inventory and observed controls, preserves unknown unseen-file counts, and has no language producers/units/links. Seven focused tests authored for encoding equivalence, empty/frozen output, distinct tokens at equal metadata clocks, synthetic native Unix/Windows labels and paths plus real POSIX backslash, refused/unobserved controls, inaccessible inventory, stale complete cache, and first/last sink and flush failures. Passed rustfmt --check, git diff --check, module names (135 files), admission routing, atomic writes (349 files), warning policy; static comparison confirms unchanged generic envelope body and preexisting probe payload/test bytes. No compilation, Rust test execution, make check, cross-lint, schema/verifier replay, push, or PR; spud-ext2 remains unavailable. Parent owns parent merges, hosted validation and wiring. Keep in progress pending validation.
