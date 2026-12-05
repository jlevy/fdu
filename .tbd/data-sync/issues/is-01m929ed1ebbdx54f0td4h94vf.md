---
type: is
id: is-01m929ed1ebbdx54f0td4h94vf
title: Prepare graph inventory keys and a bounded walk over explicit capture
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
child_order_hints:
  - is-01m92azsg7mtaec03bv5vyajxt
hold: null
hold_until: null
created_at: 2026-12-05T05:04:49.709Z
updated_at: 2026-12-05T05:31:48.102Z
started_at: 2026-12-05T05:05:29.198Z
---
Use the same retained PreparedCapture and lossless report path encoding for graph file and directory identity. Establish canonical root keys independent of argument order, preserve root position on report joins, and walk the immutable inventory without a recursive call stack or a second copied tree. Preserve exact metadata across mutations during reads, and explicitly test other filesystem entry kinds, non-UTF-8 names, and short-circuiting output. This is a production graph-inventory foundation; wire publication and language producers follow in separate layers.

## Notes

Local implementation on codex/production-graph-inventory at a2a805bd, based on draft #415 commit 51d9439bcf0207fc752fb75780c9f8610a8165ef. PreparedCapture graph facade borrows retained indexes, maps canonical native-root manifest keys to report positions/labels, and visits directories and regular files iteratively with one depth stack and relative path. Shared path identity helpers now serve report and graph probes. Four focused Rust tests authored for actual-root reorder identity, report-preview independence, frozen nested traversal, visitor first error, mixed Symlink/Other stand-ins, and native report-wire joins. Passed source-only rustfmt --check, git diff --check, Rust module names (132 files), admission routing, atomic writes (344 files), and warning policy. No Rust compilation/tests, make check, cross-lint, docs-format, push, or PR performed: external scratch volume spud-ext2 is unavailable and parent owns hosted wiring/validation. Keep bead in progress pending hosted validation.
