---
type: is
id: is-01m8q9zx06ahhd7107aaazp9g9
title: Register the opened-read probe modes as realtree ledger jobs and record the perf stack's timings
kind: task
status: open
priority: 2
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: null
labels:
  - performance
dependencies:
  - type: blocks
    target: is-01m8q1wb0gy358w8fc70nxpgrp
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T22:42:44.358Z
updated_at: 2026-12-01T02:03:36.076Z
started_at: 2026-11-30T23:08:56.917Z
---
The perf stack's wall-time effects are unrecorded: every timing in #222, #225, #226, and #227 came from synthetic trees on a loaded four-core VM in cells of 7 or 15 pairs, so the changelog entries now state only allocation and instruction counts (reviews #222 B1, #225 B1, #226 A2, #227 A1).

Register perf_probe's opened-flat-selected, opened-aggregate-selected (added on #222), and opened-overview-reports (added on #227) as jobs in explorations/benchmarks/realtree/measure.py, following opened-second-report (measure.py:441). Then on a claim-grade host, with a nominated real tree in the set and at least 12 interleaved pairs on a release build, run make perf-compare for each layer against the layer below, record with make perf-record, and republish with make perf-ledger and make perf-report. Python row decoding (#226) needs an installed-wheel job, which fdu-88o1 covers. Cite the recorded paired changes in the changelog only after that.

## Notes

2026-11-30, Review A on jlevy/fdu#223 (https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912) finding A5: define the deciding jobs from fdu's own surfaces rather than one host's read mix: a command-line filtered report and a --watch repaint, Python's Index.report, an opened root's paged listing, a change follower that rereads each commit's impact, and opened discovery (which also measures fdu-5ymf on macOS). perf_probe's opened-overview-reports (#227's eight-report mix) is screening only. Lands before or with A3 (fdu-6wo3); the stack's pull requests claim only test-guarded figures until these jobs record their effects.
