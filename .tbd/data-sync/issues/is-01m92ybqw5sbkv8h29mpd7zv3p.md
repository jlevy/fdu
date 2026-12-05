---
type: is
id: is-01m92ybqw5sbkv8h29mpd7zv3p
title: Bound compression buffers for raw benchmark evidence
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92tra0e48smsvfrrpqaxw5j
hold: null
hold_until: null
review: null
created_at: 2026-12-05T11:10:22.596Z
updated_at: 2026-12-05T17:47:09.669Z
started_at: 2026-12-05T11:13:38.826Z
closed_at: 2026-12-05T17:47:09.668Z
close_reason: "All four findings were independently verified and given marked fixed dispositions on PR #441 at db10c7ed. Full local make check and all 23 applicable hosted checks passed."
resolution: null
duplicate_of: null
---
PR #441 Review A1 pinned 3f6899bf. One-shot zlib input and duplicate gzip verification create additional memory proportional to graph output size. Use fixed-size memoryview input and chunked verification against original bytes. Retain a deterministic large-output allocation guard without using traced Python allocation as a production RSS claim. https://github.com/jlevy/fdu/pull/441#issuecomment-7436975918

## Notes

Corrected at 035a7cb7 on #441. Compression and existing-blob verification use 128 KiB slices. The 8 MiB synthetic allocation control measures extra peaks of 802,045 and 452,934 bytes versus 22,680,500 and 16,967,556 pre-fix. All 81 targeted tests pass. Exact-head full checks and independent performance review in progress.
