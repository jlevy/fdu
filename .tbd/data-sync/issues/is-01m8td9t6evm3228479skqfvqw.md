---
type: is
id: is-01m8td9t6evm3228479skqfvqw
title: Prepare the 0.7.0 stability release before semantic analysis
kind: task
status: in_progress
priority: 1
version: 4
delegate: claude-code@spud10
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-02T03:38:18.189Z
updated_at: 2026-12-02T04:22:45.064Z
started_at: 2026-12-02T03:46:09.599Z
---
Start from the verified main merge of fdu #242 and #245, e2064e8dcaaad9303f46b27e73d371dbd236989c. Scope: opened-root correctness and performance, CI and toolchain, the Rust API transition and setup docs. Keep #229, #239, #241, #244 and later semantic scanners, symbols and graph work out of this release. Prepare the release commit and migration notes, run the full release-stability suite on the mounted scratch volume or an approved host with the QA trees, and complete preflight and rehearsal before seeking release-specific approval to tag or publish.

## Notes

Release prep merged in #246 at 6a0d9af2815c22357b1f7f2f74c2fff927e4324b. Main CI run 46806999646, preflight, generated release body, release-script unit tests, and packaging rehearsal 46807136333 passed. Verified rehearsal files were retained. The staged stability pass without the drive passed all 11 installed-wheel steps, cross-lint on all five targets, and semver-check. The remaining build gates are check and release-rehearse, running separately to reclaim space after each. Tag and publication follow the complete pass.
