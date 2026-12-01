---
type: is
id: is-01m8q1wbqa1ranatrj55rvrwq5
title: One opened read shares one selection walk among its report projections
kind: task
status: open
priority: 2
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: null
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:20:59.754Z
updated_at: 2026-12-01T02:11:37.080Z
started_at: 2026-11-30T23:08:56.908Z
---
Plan A item 2 (U11, general form). When one read carries several report projections that each need a selection walk, traverse once and test each selection per entry. No API change. Verified against separate walks per projection, with identical reports and work counted as performed.

## Notes

2026-11-30, Review A on jlevy/fdu#223 (https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912) finding A6: moved to the core plan's 'Awaiting a Second Caller or a Measurement'. The cost is fdu's own (a read bundles up to 16 projections and each filtered report walks), but its only measured demand is one host's grouped and navigation reads, and pinned reports, A3, U6, and a groups tally (G15) remove most of it first. Comes back only if the opened-root ledger jobs (fdu-u9mr) show a read of several filtered reports still dominated by repeated walks after those land (semantics plan Q14).

2026-12-01: parked by decision (Q14, as recommended): start only if the opened-root ledger jobs show repeated walks dominating a read of several filtered reports after pinned reports, A3, U6, and G15 land.
