---
type: is
id: is-01m96ak4tqbarxf7g7ffjhbbwz
title: Reject invalid paired metadata in captured graph qualification
kind: bug
status: closed
priority: 1
version: 6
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
created_at: 2026-12-06T18:41:51.446Z
updated_at: 2026-12-07T03:38:57.419Z
started_at: 2026-12-06T18:42:18.278Z
closed_at: 2026-12-07T03:38:57.419Z
close_reason: "Resolved and verified in PR #466 (b484a258e on Stack #458, exact gated tree f77073f7): full local make check exit 0, carried-forward Review A posted, marked ready, and 23/23 hosted CI checks passed."
resolution: null
duplicate_of: null
---
Exact #429 correctness review D1 (https://github.com/jlevy/fdu/pull/429#issuecomment-7462680714) reproduces successful qualification of invalid metadata.json while the JSON/JSONL graph exports are structurally validated. Validate the metadata document before stateful framing and identity checks, and compare shared JSON facts with value types preserved. Preserve capture-token and generated-at normalization. Replay a valid shared capture and frozen malformed metadata controls, obtain independent review of the forward fix, and verify exact gated PR and release plan linkage.

## Notes

Forward candidate staged on #463, verified independently by coordinator on CPython 3.12.13: 39 tests pass, zero skips. Frozen valid CLI control succeeded and both malformed metadata controls failed without writing receipts. Exact staged patch after pinned Ruff format: 238b531b2c3ee5007f8fb67c56c58cb9000bfb24a454728d5e225e607a6e23f0. Clean forward application over the pending documentation layer gives tree 85cd12e97ce96838ed6b5cab10d6723ab96293a6. Independent review and exact formal gate active. Evidence E/wire-metadata-schema-fix.

The superseding independently reviewed tree ef8b2493e1c616fbb62dd9fe2e7206a5c2ab2238 closes the adjacent installed/native CLI metadata schema path and type-sensitive ordinary size join, and makes CI run the new regressions in the existing locked schema environment. 63 tests, zero skips or failures. Valid frozen capture succeeds; both malformed captures fail without a receipt. Candidate-ci-cli patch SHA 8aec32ad9d6e08c0ab6f04018c26c6c79e94d768a1ed05a4bad86566552586f4. Forward tree f77073f7bf71d280a9431160eb4daf27f7c92cac. Exact full check queued above docs. Owner disposition https://github.com/jlevy/fdu/pull/429#issuecomment-7462856391.
