---
type: is
id: is-01m8z2c18wtmpprtp2gbtz5p54
title: Preserve the metrics preset when graph analysis ships
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8we1wqjwbpnvgrd0px7eeqf
child_order_hints:
  - is-01m90qbxe98q144cr7w0g57mjw
hold: null
hold_until: null
created_at: 2026-12-03T23:03:28.795Z
updated_at: 2026-12-04T14:29:39.400Z
started_at: 2026-12-03T23:16:08.461Z
---
Keep the released all spelling pinned to lines, code, and words. The proposed metrics spelling is an alias over the same analyzer set and default views. Select graph analysis explicitly. Test equal normalized requests, rendered answers, cache identities and work counters for all and metrics on Rust, CLI and Python, before and after an optional graph request.

Keep ordinary-path equivalence separate from the CPU cost of requested graph work. The isolated empty-sink comparison is fdu-7oxa. The known warm cache regression in the existing sidecar layer is fdu-j5jh and needs paired evidence or a correction before claiming no old-path regressions for the whole delivery.

## Notes

Draft #281 at 4f17cf349a38e6fc0f684434f3aa1d7314bbba6a keeps AnalysisSet::ALL fixed independently of the unit registry and tests its existing normalized meaning. The plan retains the all spelling and proposes metrics as the equivalent alias. Graph work is requested explicitly. Astra follow-up approved the exact diff. Alias implementation and crossed-request acceptance are still open. https://github.com/jlevy/fdu/pull/281

All 21 exact-head hosted jobs passed at 4f17cf34. The compatibility guard and plan are verified. The alias implementation and cold/warm equivalence after graph work remain open. https://github.com/jlevy/fdu/actions/runs/47225852093
