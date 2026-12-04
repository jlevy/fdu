---
type: is
id: is-01m8wjw0xkmdjqswafk56h8k15
title: "PR #241 G1: Measure the final positional join against the registered baseline"
kind: task
status: in_progress
priority: 2
version: 3
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8svqvrseeh9016drj2dybxc
hold: null
hold_until: null
created_at: 2026-12-02T23:54:06.642Z
updated_at: 2026-12-04T02:40:14.101Z
started_at: 2026-12-04T02:40:09.606Z
---
Track independent Astra finding G1. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/241#issuecomment-7362475774.

## Notes

Recovered the historical #241 review workload, four copies of a tracked FDU tree at 1,265 files per copy. Exported a newly pinned reconstruction from the reviewed head 120e2ab8bd866bdc71ab9b4b1b09c5411b5b60c3 to external APFS scratch, 5,060 files, 917 directories, and 167,483,004 apparent bytes. Engine digest 33d549888b67452622cab079ed10a5faf1b910a888f868ebba86a534ecfad126. Baseline fingerprint SHA-256 81b4cd7bb17ea09480b299dc324eed628395af24eccb78e8b5ae1364637f4545. The old review did not pin the exported tree's bytes; treat this as a new named subject, with external APFS storage disclosed. No timing data yet.

The common stock CLI workloads are warm all, warm code alone, and metadata-only, each seeded separately per commit with normalized answer parity checked before timing. The old format-8 and pre-join revisions do not implement the later internal all-units probe job. Compare original format-8 base d08f3713, pre-join dad0703d, and exact current #241 head 0d5aa22b. Staged builds use the same pinned Rust and standard CLI build features.
