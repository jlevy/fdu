---
type: is
id: is-01m8t8arjvrbpqqpdf9vecbenc
title: Release stability pass on top of stack 240
kind: task
status: open
priority: 2
version: 1
labels: []
dependencies: []
created_at: 2026-12-02T02:11:26.424Z
updated_at: 2026-12-02T02:11:26.424Z
---
After stack 240 (#229 -> #239 -> #241 -> #244) settles, run make release-stability on the top layer per docs/project/guides/release-process.md Release Checklist. Needs FDU_QA_SMALL/MEDIUM/LARGE/PEER_TREES, cargo-semver-checks 0.50.0, and every CROSS_TARGETS target. Report anything that is not a strict improvement on the current fdu release. Merging any layer needs the maintainer explicit go-ahead (github-merge: confirm-session).
