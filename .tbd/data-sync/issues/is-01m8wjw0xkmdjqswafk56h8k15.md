---
type: is
id: is-01m8wjw0xkmdjqswafk56h8k15
title: "PR #241 G1: Measure the final positional join against the registered baseline"
kind: task
status: in_progress
priority: 2
version: 4
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8svqvrseeh9016drj2dybxc
hold: null
hold_until: null
created_at: 2026-12-02T23:54:06.642Z
updated_at: 2026-12-04T02:47:12.590Z
started_at: 2026-12-04T02:40:09.606Z
---
Track independent Astra finding G1. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/241#issuecomment-7362475774.

## Notes

Recovered the historical #241 review workload, four copies of a tracked FDU tree at 1,265 files per copy. Exported a newly pinned reconstruction from the reviewed head 120e2ab8bd866bdc71ab9b4b1b09c5411b5b60c3 to external APFS scratch, 5,060 files, 917 directories, and 167,483,004 apparent bytes. Engine digest 33d549888b67452622cab079ed10a5faf1b910a888f868ebba86a534ecfad126. Baseline fingerprint SHA-256 81b4cd7bb17ea09480b299dc324eed628395af24eccb78e8b5ae1364637f4545. The old review did not pin the exported tree's bytes; treat this as a new named subject, with external APFS storage disclosed. No timing data yet.

The common stock CLI workloads are warm all, warm code alone, and metadata-only, each seeded separately per commit with normalized answer parity checked before timing. The old format-8 and pre-join revisions do not implement the later internal all-units probe job. Compare original format-8 base d08f3713, pre-join dad0703d, and exact current #241 head 0d5aa22b. Staged builds use the same pinned Rust and standard CLI build features.

All three exact builds are staged with pinned rustc 1.100.0 aarch64-apple-darwin, `cargo build --locked --offline --release -p fdu --bin fdu`, and version stamps verified. SHA-256 format 8 d08f37130: ea6b680b38e23aebc2f175ecd756183efa408ebe097c18a2b7d6417465fe7bd9. Pre-join dad0703d2: 9a7841bf2cfa7a636dfac4b7817f60c7d3fdf3148a62b3c3402a3c8ba9e4bdbd. Current 0d5aa22bb: 892d77abb1814d1c94e8b397ffc5f76b29eb1f5758135d28af40f324898cb8b9. Each uses its own isolated cache for each request. All nine cold/warm comparisons and all three cross-revision comparisons matched the reports, selected population and analysis JSON byte-for-byte. All warm analyzer commands opened zero source files.

Warm all allocations on these stock CLI requests were 155,510 format 8, 175,608 pre-join, and 145,357 current. Warm code allocations were 145,392, 155,354, and 135,233. These are separate instrumented functional checks, with no wall-time conclusion. The staged discovery runner uses the existing compare_tools harness, 20 adjacent pairs per control and mode, three warmups, per-build cache scopes, a quiet host, and the fingerprinted external APFS subject. The evidence can inform a later claim-grade H199 run. Mac pressure still prevented the registered ordinary scan cell.
