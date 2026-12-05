---
type: is
id: is-01m92ybqw5sbkv8h29mpd7zv3p
title: Bound compression buffers for raw benchmark evidence
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m92tra0e48smsvfrrpqaxw5j
created_at: 2026-12-05T11:10:22.596Z
updated_at: 2026-12-05T11:10:22.596Z
---
PR #441 Review A1 pinned 3f6899bf. One-shot zlib input and duplicate gzip verification create additional memory proportional to graph output size. Use fixed-size memoryview input and chunked verification against original bytes. Retain a deterministic large-output allocation guard without using traced Python allocation as a production RSS claim. https://github.com/jlevy/fdu/pull/441#issuecomment-7436975918
