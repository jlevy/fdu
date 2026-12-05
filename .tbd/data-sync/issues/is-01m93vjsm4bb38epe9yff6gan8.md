---
type: is
id: is-01m93vjsm4bb38epe9yff6gan8
title: Archive hosted installed graph replay inputs and outputs
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
hold: null
hold_until: null
review: null
created_at: 2026-12-05T19:41:02.467Z
updated_at: 2026-12-05T20:19:02.684Z
started_at: 2026-12-05T19:48:41.567Z
closed_at: 2026-12-05T20:19:02.683Z
close_reason: "Exact #451 workflow CI and native corpus passed. Both hosted artifacts checked by independent senior A, correctness B and security C, including full raw inventory, hashes, diagnostics and wheel integrity: https://github.com/jlevy/fdu/pull/451#issuecomment-7444694761 and https://github.com/jlevy/fdu/pull/451#issuecomment-7444697802."
resolution: null
duplicate_of: null
---
Hosted exact #449 installed API and native/installed CLI graph qualification passed on 450 originals, but the native corpus artifact omits all 62 mode files named by the six digest-bearing receipts, and the actual wheel. Add a dedicated upload of the wheel, raw graph encodings, reports, mode receipts and stderr so qualification can be audited independently. Preserve partial failed-run evidence, keep the current compact corpus artifact usable, and verify the result on a live exact hosted run.

## Notes

Published as #451 at 61ec8706d76c77cbca2f9ee37c51b86a4b5b93c4 above #450. The dedicated installed-graph artifact covers the actual wheel, six receipts, all 62 named mode files and root report/metadata and diagnostics. 85 expected paths match and 63 workflow-policy tests passed. Independent archive audit rejects the prior digest-only upload. Confirm fresh hosted exact artifact, run the external verifier on actual raw output and wheel, and obtain independent review before closing.
