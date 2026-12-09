---
type: is
id: is-01m9d3yf524aknr5cccg0pjmf2
title: State (or recover) the cold --analyze lines/code cost since 0.7.0 before 0.8.0
kind: task
status: open
priority: 1
version: 1
labels: []
dependencies: []
created_at: 2026-12-09T10:00:23.457Z
updated_at: 2026-12-09T10:00:23.457Z
---
Release stability pass follow-up on main 26aa9666 (Linux 4-vCPU Firecracker VM, uncontrolled, screening grade). Paired interleaved runs, published fdu 0.7.0 vs the main candidate wheel, --cache off, tree = cargo registry source copy (29k files, 378 MB, mostly Rust):
- analysis off, 1.2M-entry hardlinked tree, 60 pairs: wall +0.73% [-0.64%, +2.12%], CPU +0.88% [-0.45%, +2.26%] (non-inferior at the +3% margin).
- --analyze lines, 40 pairs: wall +4.31% [+2.13%, +6.54%], CPU +4.51% [+2.26%, +6.82%].
- --analyze code, 40 pairs: wall +2.88% [+0.49%, +5.13%], CPU +2.75% [+0.22%, +5.12%] (20-pair run: +5.45% [+2.09%, +8.81%]).
- --analyze all, 20 pairs: wall +2.38% [-0.43%, +5.18%] (unresolved).
The CHANGELOG [Unreleased] states only the warm --analyze=all sidecar cost (fdu-j5jh). Per the perf bar, an enabled analysis may cost runtime but the cost must be stated honestly in the CHANGELOG. Do: measure cold lines/code/all on a quiet host with make perf-compare (0.7.0 vs release candidate), record with make perf-record, attribute it (callgrind instruction counts distinguish real work from placement, as in #239 review B1), and either recover it or add a CHANGELOG line with the measured cost. Raw pairs: paired.py and perf-*.json from the stability pass host.
