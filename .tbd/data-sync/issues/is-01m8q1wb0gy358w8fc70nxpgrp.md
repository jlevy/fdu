---
type: is
id: is-01m8q1wb0gy358w8fc70nxpgrp
title: Serve types, families, and recent from retained state; retire serving structures no read uses
kind: task
status: open
priority: 2
version: 13
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:20:59.023Z
updated_at: 2026-12-01T18:22:14.542Z
started_at: 2026-11-30T23:08:56.894Z
---
Plan A item 5 (A3), the remainder of fdu-a0cf's first item and the audit's U5. Unfiltered types and families read the root's maintained semantic tally, and their ignored=exclude and ignored=only forms its partitions; ranked recent descends best-first over the newest-file maxima every directory already maintains on both clocks and both partitions, so recent_files (keyed by mtime only, read by no projection, 125 B/entry) stops being maintained unless the descent's measured worst case misses the bound. exact_name_by_directory is retired unless a view needs a key the type tally cannot give. The walk stays the definition: an opened and a detached index return equal reports with different work. Work moves to maintained_index_work.

## Notes

2026-11-30, Review A on jlevy/fdu#223 (https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912) finding A1: the recent descent reproduces the view's order today (time descending, then path, whatever an entry's ignored state), so A3 changes no answer. Visiting unignored bounds first happens only if the semantics plan's Q2 (fdu-lzxo, G9) adopts ignored-last ranking, and ships with that decision's golden review. A3 also charges unfiltered views (extensions among them) their maintained reads (ledger G28). Lands after the opened-root ledger jobs (fdu-u9mr).

2026-12-01: Q2 decided ranked recency (G9, #235) and Q13 decided the best-first descent, retiring recent_files unless its measured worst case exceeds the bound (as recommended). Review B6 on jlevy/fdu#223 (https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222): #235's ignored_demoted counts every ignored file ordering ahead of the page's last row, which the roll-ups cannot answer without visiting them, so the descent also visits every ignored file newer than the last row (at worst one pass over the ignored partition). The opened-root ledger jobs (fdu-u9mr) measure it beside the wide-directory worst case.

2026-12-01, Q2's scope decided by the maintainer: --sort is strict, and recent is the heuristic view (review C's C4 and C6 on jlevy/fdu#223, plan commit 6c232756). The descent also serves an explicit newest-first time sort over regular files (recent --sort time, or files --sort time --kind file) in time order alone: it reads the all partition's maxima and counts no demotion, so only the wide-directory worst case applies. Two kinds of request keep the walk with bounded selection: a reversed read, of recent or of a time sort, lists oldest first (row_order in query_report.rs reverses the sorted rows), which newest-file maxima do not bound; and a time sort that lists directories or other kinds needs times RollUp leaves out (it covers descendant files, not directories' own times).
