---
type: is
id: is-01m8yz44jr4a14fdbv8x7g891h
title: Record the FDU README demo with published vidtk-cli and credit vidtk
kind: task
status: closed
priority: 2
version: 7
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8w2mvbq6xxs25jyb0vjbvb9
hold: null
hold_until: null
review: null
created_at: 2026-12-03T22:06:44.310Z
updated_at: 2026-12-03T23:42:52.589Z
started_at: 2026-12-03T22:07:19.202Z
closed_at: 2026-12-03T23:42:52.588Z
close_reason: null
resolution: null
duplicate_of: null
---
Record the real representative CPython views using the official vidtk-cli 0.2.0 package after publication, verify frame changes and README-scale legibility, retain local take/master/receipt evidence, and replace the legacy README GIF with a reasonably sized tracked WebP and an accurate caption crediting vidtk. Preserve existing media until the replacement is verified. No new publishing infrastructure or external media upload is required.

## Notes

Completed the real README recording using public FDU 0.7.0 (official wheel matched PyPI and GitHub SHA-256) and freshly installed official npm vidtk-cli 0.2.0. CPython v3.12.12 at 4a5632fbf9bf59477c540e3f53fa7cdbeea3e3f5; four real commands exit 0. Master verification: all 211 expected frame changes observed, none missing/unexpected. Browser decoded all 173 WebP frames; all four report screens reviewed at 800 CSS pixels, with legible commands/labels/numbers and no clipped reports. New tracked README WebP is 221490 bytes, SHA-256 0b55ec94b2e23a6e2d6f58a069bdfe619d6e2ce678f6616bca86ce2477194a81. README caption names FDU 0.7.0, exact CPython revision, and vidtk 0.2.0 credit. Legacy GIF and MP4 declaration remain byte-identical for public link compatibility. PyPI uses the separate Python README; published wheel metadata has no demo media links, and root README paths are not rewritten. Cast/master/MP4/WebP/receipts, verification, four 800px previews and gate logs retained in agent-evidence task archive under fdu/published-package-readme-0.2.0. Final files staged; coordinator owns commit/push/CI.

Delivered in https://github.com/jlevy/fdu/pull/275 at 4ca4716f6febf1122ccf5331a6cd5095e183ae5c. All applicable hosted checks passed and the PR is ready for review.
