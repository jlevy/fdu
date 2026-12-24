---
type: is
id: is-01mampres7w46ras8ptjrq1r14
title: Release fdu 0.8.1 (Campaign 3 performance patch release)
kind: task
status: closed
priority: 1
version: 2
labels: []
dependencies: []
review: null
created_at: 2026-12-24T18:59:32.262Z
updated_at: 2026-12-24T18:59:33.022Z
closed_at: 2026-12-24T18:59:33.022Z
close_reason: "Shipped in fdu 0.8.1 (commit 49e64a57c, tag v0.8.1, Stack #505 #496-#511 + PRs #514/#515; verified on crates.io, PyPI, docs.rs, and GitHub Release)"
resolution: null
duplicate_of: null
---
Published fdu 0.8.1 end-to-end on 2026-12-24:
- Stack #505 (#496-#511): merged atomically via merge commits (687577073), guided review live on #511 (13/13 steps ready)
- Release prep PR: #514 (merged 49e64a57c12e572ed531d774304876e55bc1837b, tree 029e009679b4cc92f87a0df9247581e2f5ffc4a2)
- Annotated tag: v0.8.1 (ba867a99d23324b320520f67b99283abccdfa3a9 -> 49e64a57c12e572ed531d774304876e55bc1837b)
- GitHub rehearsal run: https://github.com/jlevy/fdu/actions/runs/51636750820 (all 8 artifacts + semver + notes passed)
- Stability pass records PR: #515 (merged; 4/4 gates, 49/49 QA checks 0 warn/0 fail, 39/39 peer readings, 38/38 PTY, 3/3 terminal, 30/30 refusals, 30/30 served, 90/90 cross-warm, both breaks caught)
- Publishing run: https://github.com/jlevy/fdu/actions/runs/51645701471 (crates.io fdu-core & fdu + PyPI sdist & 5 wheels via OIDC + automatic Announce on GitHub)
- GitHub release: https://github.com/jlevy/fdu/releases/tag/v0.8.1 (12 verified assets including fdu-demo.mp4)
- Post-publish checks: make release-published (identical on crates.io & PyPI), make release-announced (12 assets verified, docs.rs built for fdu-core & fdu, uvx fdu@0.8.1 & fdu@latest printed fdu 0.8.1), fdu@0.8.1 --install-skill verified, make release-cleanup deleted release/v0.8.1.
- Standing non-blocking follow-ups: fdu-wmim (deep nesting >=400), fdu-iwmq (Linux perf index cells), fdu-9lxg/fdu-bkj2 (macOS perf index refresh through v0.8.1), fdu-9hdc (macOS floor scoreboard), fdu-tk1b (Linux cold worker sweep).
