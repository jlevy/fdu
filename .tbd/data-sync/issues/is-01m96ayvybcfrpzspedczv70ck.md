---
type: is
id: is-01m96ayvybcfrpzspedczv70ck
title: Keep graph staging names bounded for valid long destinations
kind: bug
status: closed
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
hold: null
hold_until: null
review: null
created_at: 2026-12-06T18:48:15.562Z
updated_at: 2026-12-07T03:38:58.677Z
started_at: 2026-12-06T18:48:17.300Z
closed_at: 2026-12-07T03:38:58.677Z
close_reason: "Resolved and verified in PR #467 (672da85d0 on Stack #458, exact gated tree b99019a1): full local make check exit 0, carried-forward Review A posted (#issuecomment-7466470957), marked ready, and 23/23 hosted CI checks passed including Windows/macOS/Ubuntu and Native frontend corpus."
resolution: null
duplicate_of: null
---
Review E1 (https://github.com/jlevy/fdu/pull/434#issuecomment-7462787337) confirmed that valid 230–255 character graph destination basenames fail on a filesystem with NAME_MAX 255 because the private sibling appends suffixes to the full basename. Give new graph outputs a bounded private sibling name, preserve same-parent atomic no-replace publication, and verify cleanup and successful replay through the public writer. Validate and independently review the exact forward PR.

## Notes

The candidate reserves a bounded private staging name that differs from the destination even under case folding. Original snapshot naming, exclusive temporary creation, file sync, hard-link publication, cleanup and no-clobber are preserved. Red reproduction at 230 bytes before the fix. Final source: 56 snapshot tests on native QA, five streaming tests on ext3, one public graph path-writer test. Both scratch volumes verified case-insensitive. Exact tree c7d9202cf3fbe9df92f0ee8a5de48a251ab0c6e7, patch c8460767a7ed648c000cc62c649eabb0236f913458cbf3cadf53ba6389ddb66b. Independent review and full integrated gates open. Evidence E/graph-output-long-name-fix. Owner disposition https://github.com/jlevy/fdu/pull/434#issuecomment-7462857154.

Second Astra review identified Windows short-name aliases stripping a leading period. The revised exact tree 051a5c57d5e658ef3e10ee683ab94b79f3023022 selects a distinct leading digit even if the destination omits that period. The portable short-alias-shaped test and case-folded actual-name cases passed, 57 snapshot tests total. Independent replay passed six streaming tests and one public graph path writer. Patch 80e74584c5a59687ab925ac3c663f81522d537f3c8316a937fca7a46c8f1a220 and bound preflight tree b99019a1e701ee9b6f5c732b7026754f0d095390. Windows alias runtime remains distinct from the source and portable-test evidence.

Windows MSVC cross-lint exit 0. A fresh, pinned CPython 3.12.13 installed wheel passed 10 JSON/JSONL public path-writer cases (230/250/255-byte names and short-alias-shaped destinations), verifying existing-file preservation and no leftover temporary entries. Evidence E/graph-output-long-name-fix/installed-long-alias-output.json. Actual Windows short-alias generation still needs runtime coverage.
