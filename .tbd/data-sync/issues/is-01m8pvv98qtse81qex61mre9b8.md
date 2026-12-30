---
type: is
id: is-01m8pvv98qtse81qex61mre9b8
title: Performance improvements for every caller found integrating the opened root into an embedder
kind: epic
status: open
priority: 2
version: 27
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels:
  - performance
dependencies: []
child_order_hints:
  - is-01m8pvvkpcmv72xkkja1m60byf
  - is-01m8pvvmsg2pb2yg4nnvsej53y
  - is-01m8pvvp6kybrkvakrxszqn3nh
  - is-01m8pvvqn2brb4dx6y0n62c0ee
  - is-01m8q0y3p7c9m7zcxc58xh9n1x
  - is-01m8q1wb0gy358w8fc70nxpgrp
  - is-01m8q1wbqa1ranatrj55rvrwq5
  - is-01m8q1wcgh39kq8wsnd9c821sk
  - is-01m8q1wyagwa7ftndg509bbx9n
  - is-01m8q1wz483xw2xhkcmqymzxny
  - is-01m8q1x05h5at95aazkjq8x5rv
  - is-01m8q9zx06ahhd7107aaazp9g9
  - is-01m8qa0jbccw3yjfv3edh1e5rb
  - is-01m8qapas0124q4wn36txqf4sh
  - is-01m8qapb7pcqrdtejpf196a5fc
  - is-01m8q9zn41kp8wzhwry1wfanwr
  - is-01m8qew4rds6tq6n11byw1efyx
  - is-01m8qk33bvs13v62xw4xvdvdng
  - is-01m8qny2dshedy38f4j6pxv0rp
  - is-01m8r0weja3w79adb7z6p5xk5w
created_at: 2026-11-30T18:35:33.015Z
updated_at: 2026-12-30T15:53:24.354Z
---
Strict improvements in speed or simplicity for every fdu caller, found by measuring the opened root under an embedder (a 51k- and 301k-entry synthetic tree, Rust probe, callgrind, allocation counts). Each layer keeps every answer and Work counter identical and lands as one draft PR on the embedder stack. Layers: select before materializing (A1), allocation-free name classification (A2), Python rows without the dict round trip (A8), selected Report walks (A7). Planned follow-ups, out of scope here: unread serving indexes (A3), one shared string per name and path (A4), slot diet (A5), fitting the arena at completion (A6), bounded journal polls (A9), arena-packed entries (B1), allocator choice (B2), and reads that walk while holding the index read guard.

## Notes

2026-12-30: Perf stack #222, #224, #225, #226, #227 merged and shipped in fdu 0.7.0; A5 (fdu-z5ko / #501 96-byte Slot), A6 (fdu-g24h / #501), and retirement of unread ServingIndexes::{recent_files, exact_name_by_directory} shipped in fdu 0.8.1. Remaining items map to #516 Track A 3.2 (fdu-bxrr) and Track C (fdu-6wo3, fdu-moka, fdu-uat2, fdu-gz6f, fdu-5ymf, fdu-9q1b, fdu-u9mr, fdu-5ao5, fdu-t3m2), consolidated in plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md.
