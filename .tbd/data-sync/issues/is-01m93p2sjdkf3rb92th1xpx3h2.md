---
type: is
id: is-01m93p2sjdkf3rb92th1xpx3h2
title: Bound directory membership checks in benchmark audit replay
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m92xdp5n6648f8c33xhrhycm
created_at: 2026-12-05T18:04:55.243Z
updated_at: 2026-12-05T18:04:55.243Z
---
On #444, replay compares private-root, record and blob membership by materializing/sorting entire directory listings. Excess unlisted entries are processed before refusal even under a small observation cap. Stream membership against the bounded expected names and stop on first disagreement. Keep per-file compressed and aggregate uncompressed limits separately documented.
