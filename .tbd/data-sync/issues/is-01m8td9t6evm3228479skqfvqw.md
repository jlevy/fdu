---
type: is
id: is-01m8td9t6evm3228479skqfvqw
title: Prepare the 0.7.0 stability release before semantic analysis
kind: task
status: closed
priority: 1
version: 11
delegate: claude-code@spud10
labels: []
dependencies: []
hold: null
hold_until: null
review: null
created_at: 2026-12-02T03:38:18.189Z
updated_at: 2026-12-02T07:35:50.697Z
started_at: 2026-12-02T03:46:09.599Z
closed_at: 2026-12-02T07:35:50.696Z
close_reason: v0.7.0 published to both registries and GitHub, verified installed tooling, docs, checksums, twelve assets, and rehearsal cleanup.
resolution: null
duplicate_of: null
---
Start from the verified main merge of fdu #242 and #245, e2064e8dcaaad9303f46b27e73d371dbd236989c. Scope: opened-root correctness and performance, CI and toolchain, the Rust API transition and setup docs. Keep #229, #239, #241, #244 and later semantic scanners, symbols and graph work out of this release. Prepare the release commit and migration notes, run the full release-stability suite on the mounted scratch volume or an approved host with the QA trees, and complete preflight and rehearsal before seeking release-specific approval to tag or publish.

## Notes

Release prep #246 merged at 6a0d9af2815c22357b1f7f2f74c2fff927e4324b. Main CI 46806999646, final preflight, release body render, release-script unit tests, and packaging rehearsal 46807136333 passed. All eight rehearsal files were verified. Staged stability evidence: 11 installed-wheel QA/correctness steps passed, all five cross-lint targets passed, semver-check passed, and local release-rehearse passed. The first make check attempt timed out with no test failure reported; its log was retained. Retrying with the existing build cache and a longer timeout. The release remains untagged.

The cached 60-minute make check rerun passed on the internal APFS volume using a 3 GB preflight floor, completing all 15 automated stability steps. The gate removed its own Cargo target and worktree and preserved the results. Final preflight passed again. Documentation PR #248 records the actual run and the two manual terminal checks as pending. A supplemental /Applications peer comparison matched all 13 readings, and the separately bounded home Library pass is in progress. No tag or publication.

0.7.0 candidate 6a0d9af2: all 39 real-tree readings matched on the checkout, Cargo registry sources, and Applications. The separate live Library pass exited 1 with three unexplained apparent-size comparisons (dust, pdu, dua) and one interrupted fdu read. Direct 0.6.0 and candidate reads returned partial status 2 with 64 detailed permission errors and 451 omitted details. In a focused alternation around the three peers, the comparison still marked all three unexplained with either version using the earlier counting corrections. The largest difference across paired fdu endpoints was 12,654 B. No interruption recurred in that focused follow-up. The full record and limitations are in fdu PR #248. Raw paths stay local. The release is still untagged. Full Library peer QA and the two manual terminal checks remain open. The 15 automated stages and hosted rehearsal are green.

The fresh full-Library repeat bracketed each flagged peer read and captured correction inventories before and after. Dust and pdu were within observed filesystem movement, and dua was within 189.0 KiB of measured nearby movement with either inventory. All six focused pdu and GNU du readings across Caches, Mobile Documents, and Application Support were within their brackets. The full-Library comparator still judged one interruption as a failure. Its detailed 64 unreadable paths matched every permission-only reading and the independent walk, with 451 omitted errors in every reading. The original failed comparison is retained and its exact differences remain unattributed. See fdu PR #248. All 15 automated release stages, the packaging rehearsal and a refreshed protected release preflight passed. The version remains untagged pending explicit release disposition and authorization with manual terminal checks open.

The maintainer gave the 0.7.0 release go-ahead after the automated testing and pending manual terminal checks were recorded. Pre-tag disposition: https://github.com/jlevy/fdu/pull/248#issuecomment-7337847847. Annotated tag v0.7.0 verified on commit 6a0d9af2815c22357b1f7f2f74c2fff927e4324b. The draft holds the matching demo digest. Publishing workflow https://github.com/jlevy/fdu/actions/runs/46830736536 dispatched on the exact tag. The protected deployment is pending the workflow gates.

Published v0.7.0 on commit 6a0d9af2815c22357b1f7f2f74c2fff927e4324b. Publishing run https://github.com/jlevy/fdu/actions/runs/46830736536 passed on attempt 2 after a connection reset in the read-only registry check on attempt 1. Both crates and PyPI independently matched all published hashes. The GitHub announcement https://github.com/jlevy/fdu/releases/tag/v0.7.0 matched the rendered body and all twelve assets. Both docs.rs builds passed. Fresh pinned and latest uv installs reported 0.7.0, and the published wheel installed its skill in an isolated directory. Rendered crate and PyPI READMEs and PyPI’s six file links checked in the browser. The manual terminal checks stay pending as recorded. The protected deployment completed; the release rehearsal branch was removed with its lease. Retained local Library evidence for fdu-wo7c.
