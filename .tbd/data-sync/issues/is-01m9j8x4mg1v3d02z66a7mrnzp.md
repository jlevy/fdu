---
type: is
id: is-01m9j8x4mg1v3d02z66a7mrnzp
title: Integrate 5-language registry, polyglot goldens/parity, and refresh 0.8.0 release candidate
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: antigravity-69bbc30a@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041rzknkemge2y5dqct3e6
hold: null
hold_until: null
review: null
created_at: 2026-12-11T10:03:14.955Z
updated_at: 2026-12-15T11:24:15.926Z
started_at: 2026-12-11T11:05:17.698Z
closed_at: 2026-12-15T11:24:15.925Z
close_reason: "Merged PRs #493 (tbd 0.14.0), #492 (5-language pure-Rust structure framework + prototype cleanup), #494 (end-to-end 0.8.0 docs/help/skill/CHANGELOG), and #495 (15/15 2026-12-15 stability pass records, merge 016c41dde). Release candidate refreshed at COMMIT=d580ec93c9fa81cc705735321f45ef3ebf95540f (tree 3d12386817d5d035a7b9cc26f348082b48ca708c), rehearsed in run 49327099144 with all 8 artifacts verified, installed locally and smoke-tested end to end. Stopped before tag/demo/publish."
resolution: null
duplicate_of: null
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Register all 5 language extractors in StructureRegistry, add polyglot end-to-end golden and Python parity tests (.py, .js, .jsx, .ts, .tsx, .rs, .lean), update docs and 0.8.0 release notes, verify make check / make cross-lint / make audit / make supply-chain, and re-run release rehearsal and stability pass (stop before tag/publish).

## Notes

2026-12-14: PRs #493 (tbd 0.14.0), #492 (5-language pure-Rust structure framework + prototype cleanup), and #494 (end-to-end 0.8.0 docs, --help/--docs, skill, decisions: tentative, CHANGELOG) merged to main. Release candidate refreshed at COMMIT=d580ec93c9fa81cc705735321f45ef3ebf95540f (tree 3d12386817d5d035a7b9cc26f348082b48ca708c), pinned on origin/release/v0.8.0. Hosted CI 100% green (https://github.com/jlevy/fdu/actions/runs/49326818079). GitHub release rehearsal (publish=false) 100% green (https://github.com/jlevy/fdu/actions/runs/49327099144), all 8 artifacts downloaded and SHA-256 verified in /Volumes/spud-ext3/agent-scratch/fdu-exact-parity-01a234c4/release-0.8.0-r2/rehearsal/files/. Local make release-stability passed 14/15 steps against verified macOS arm64 wheel; only [1/15] check failed locally due to host root volume near-full (247 MiB free) and wedged macOS fseventsd (pid 467, ~100% CPU, 5.5-8.8 GiB RSS). Every non-root-FSEvents sub-target of make check also passed locally on d580ec93c (including test-golden, docs, perf-test 636/636, perf-evidence-check 222 records, audit, npm-audit, python-check 122/122, python-concurrency 9/9, test-path-independence 54/54, release-test 405/405, test-terminal 3/3, python-sdist-smoke). Verified arm64 wheel installed locally to /Users/levy/.local/bin/fdu, user-scope skills refreshed, and 5-language/7-dialect --extract=graph smoke test passed. Stopped before Step 6 Tag / Step 7 Demo / Step 8 Publish.
