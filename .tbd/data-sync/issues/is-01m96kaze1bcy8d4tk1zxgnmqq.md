---
type: is
id: is-01m96kaze1bcy8d4tk1zxgnmqq
title: "Skip discarded row-measure work on text reports and avoid eager per-file lookups/clones (PR #247 J1/J2/J3)"
kind: task
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041rg2sx73ekzwac6fx577
review: null
created_at: 2026-12-06T21:14:40.957Z
updated_at: 2026-12-07T08:02:09.310Z
closed_at: 2026-12-07T08:02:09.310Z
close_reason: "Resolved on Stack #458 in PR #482 (1d254dfe0): additive PrepareReportOptions + Report.row_measures_omitted guard for machine formats, finish_tree_rows after cap_tree_forest, lazy RowTallies::add_file + retained-record classify skip, stack-only RankKey, and compile-time metric bitmasks; full local make check exit 0, 27/27 CI green, Round-2 Review D approved."
resolution: null
duplicate_of: null
---
PR #247 Review J (performance, https://github.com/jlevy/fdu/pull/247#issuecomment-7465022729), surviving unmodified at stack tip b484a258e: J1 (Medium) skip RowMeasuring/every_entry/count_members on text/tree/paths/long formats and cap multi-root forest before finish_tree_rows; J2 (Medium) check displayed-ancestor membership before held.file() lookup and avoid redundant index.classify; J3 (Low) avoid FileTypeId clones, per-sort Vec<Share> allocations, and full 12-slot scans. Forward fix lands on Stack #458.
