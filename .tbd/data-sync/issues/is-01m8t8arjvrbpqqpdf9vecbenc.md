---
type: is
id: is-01m8t8arjvrbpqqpdf9vecbenc
title: Release stability pass on top of stack 240
kind: task
status: closed
priority: 2
version: 2
labels: []
dependencies: []
review: null
created_at: 2026-12-02T02:11:26.424Z
updated_at: 2026-12-09T10:00:38.876Z
closed_at: 2026-12-09T10:00:38.876Z
close_reason: "Ran on main 26aa9666 (stack 240 merged into main 2026-12-09) as an unprivileged Linux user: cross-lint, candidate, QA harness (46 ok, 1 false-positive warn fixed in #489), peer agreement 12/12 and 36/36, pty probe 38/38, terminal, all correctness passes and both breaks passed. make check passed with only the supply-chain recipe skipped (GitHub API scope on this host; CI on 26aa9666 passed it). semver-check: fdu-core breaks API as the CHANGELOG states, so the next release is 0.8.0. release-rehearse not run (no release commit). Enabled-path cost filed as fdu-zrlm."
resolution: null
duplicate_of: null
---
After stack 240 (#229 -> #239 -> #241 -> #244) settles, run make release-stability on the top layer per docs/project/guides/release-process.md Release Checklist. Needs FDU_QA_SMALL/MEDIUM/LARGE/PEER_TREES, cargo-semver-checks 0.50.0, and every CROSS_TARGETS target. Report anything that is not a strict improvement on the current fdu release. Merging any layer needs the maintainer explicit go-ahead (github-merge: confirm-session).
