---
type: is
id: is-01mah6pkjhjrpks61d78xfdtrg
title: "[epic] Performance Campaign 3: v0.8.0 loop overhaul, M1 Tier 1 wins, and Linux Tier 2 handoff"
kind: epic
status: closed
priority: 1
version: 29
delegate: antigravity-69bbc30a@spud10.local
labels: []
dependencies: []
child_order_hints:
  - is-01mah6pmg5baz6s2vz5cc1kaaa
  - is-01mah6pnecg8fg5p5qh62b4810
  - is-01mah6ppafmk087ft0rcq32xan
  - is-01mah6pq7vzmpamfgpm3zskapj
  - is-01mah6pr1wh7jv413dfjec2t5a
  - is-01mah6pry5wx3vw0p2dmzkba3h
  - is-01mah6psnv4byh7wqsn2k7nv3m
  - is-01mah6ptd7m2rsxdhh9x0atn09
  - is-01maj4fz26s5fnxt9k64qvjw8a
  - is-01maj4g19tta17r73q5fysx3wk
  - is-01maj4jswet1mm8tfc609f0a8z
  - is-01maj648tc0v396bbfr7x0e0re
  - is-01maj7empz7p25msm7nk4gbswx
  - is-01maj7en2w32vn4x0kpcafvjt7
  - is-01majav6wgshjs43cwk5jhjdjs
  - is-01majb1w18t4nsc16s7v2n741w
  - is-01majec9qw53ewncqyafnj5mva
  - is-01majfda60c6b87p2qw1mbx42d
  - is-01majqct70gp2c1hrwgj9bjpf6
  - is-01majqctkmeb7dv0jm0dg8txre
  - is-01majqcv0m9r1b5p2sksv5c3fr
  - is-01majqcvf58we8n8jahqm5vfvb
hold: null
hold_until: null
review: null
created_at: 2026-12-23T10:21:11.119Z
updated_at: 2026-12-24T18:59:33.030Z
started_at: 2026-12-23T10:21:19.270Z
closed_at: 2026-12-24T18:59:33.030Z
close_reason: "Shipped in fdu 0.8.1 (commit 49e64a57c, tag v0.8.1, Stack #505 #496-#511 + PRs #514/#515; verified on crates.io, PyPI, docs.rs, and GitHub Release)"
resolution: null
duplicate_of: null
---

## Notes

Full cross-OS Campaign 3 validation complete across all 11 layers of formal GitHub Stack #505 (#496, #497, #498, #499, #500, #501, #503, #504, #506, #510, #511): 21/21 CI green on every single PR, Linux host gate + 7/7 automount VM passed on #506 (f7dbdc803), quiet Linux exp-249..exp-257 and M1 Pro macOS exp-258..exp-262 + 20 CLI shapes + 40/40 C1 hang runs archived in #510 (76bc89eeb, Review B APPROVE), and cold-path audit fixes fdu-6hh2 + fdu-6d97 landed in #511 (c0022ecc6, Review B APPROVE, full local macOS make check + 5-target cross-lint passed). Awaiting explicit maintainer merge confirmation (fdu-8cz0 / fdu-zph7).
