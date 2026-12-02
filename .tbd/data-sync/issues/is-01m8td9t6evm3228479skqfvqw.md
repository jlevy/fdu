---
type: is
id: is-01m8td9t6evm3228479skqfvqw
title: Prepare the 0.7.0 stability release before semantic analysis
kind: task
status: in_progress
priority: 1
version: 3
delegate: claude-code@spud10
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-02T03:38:18.189Z
updated_at: 2026-12-02T03:51:22.066Z
started_at: 2026-12-02T03:46:09.599Z
---
Start from the verified main merge of fdu #242 and #245, e2064e8dcaaad9303f46b27e73d371dbd236989c. Scope: opened-root correctness and performance, CI and toolchain, the Rust API transition and setup docs. Keep #229, #239, #241, #244 and later semantic scanners, symbols and graph work out of this release. Prepare the release commit and migration notes, run the full release-stability suite on the mounted scratch volume or an approved host with the QA trees, and complete preflight and rehearsal before seeking release-specific approval to tag or publish.

## Notes

Stability base e2064e8d contains fdu #242 and #245 and passed post-merge CI. Release prep is draft PR #246 at 4e35b8c4. Nineteen no-write release metadata tests passed; the lockfile changes only the three workspace versions. The release-stability suite still needs writable /Volumes/spud-ext2 and the QA trees, or an authorized Linux runner.
