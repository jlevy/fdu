---
type: is
id: is-01m93p2sjdkf3rb92th1xpx3h2
title: Bound directory membership checks in benchmark audit replay
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92xdp5n6648f8c33xhrhycm
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:04:55.243Z
updated_at: 2026-12-05T18:40:06.969Z
started_at: 2026-12-05T18:07:06.508Z
closed_at: 2026-12-05T18:40:06.969Z
close_reason: "Scoped replay and review fixes complete in FDU #444 at daf1d7ae. Full local make check and 21 applicable hosted checks passed with two expected skips. Independent E/D approved the exact head, and marked owner dispositions are posted. Controlled timing and broader measurement qualification are tracked separately."
resolution: null
duplicate_of: null
---
On #444, replay compares private-root, record and blob membership by materializing/sorting entire directory listings. Excess unlisted entries are processed before refusal even under a small observation cap. Stream membership against the bounded expected names and stop on first disagreement. Keep per-file compressed and aggregate uncompressed limits separately documented.
