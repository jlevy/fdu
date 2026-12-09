---
type: is
id: is-01m9041r0c2sceknnwdtjg9fr7
title: Prove production graph, row and edge equivalence end to end
kind: task
status: in_progress
priority: 1
version: 33
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
  - type: blocks
    target: is-01m9041rzknkemge2y5dqct3e6
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m90ybx595tn5mh15ax6atjdm
  - is-01m91v59k82v6z437agdy6am8e
  - is-01m93vjsm4bb38epe9yff6gan8
  - is-01m969vvfyqtfr1k199gzr1n81
  - is-01m969w5ntk9t89f0znmhzbmbz
  - is-01m969wb7hacmnqte2chffpqrm
  - is-01m969wpha425fhpfe3eekv635
  - is-01m969x0vhyc12r88vd3g4rw8t
  - is-01m96ak4tqbarxf7g7ffjhbbwz
  - is-01m96ayvybcfrpzspedczv70ck
  - is-01m96j7nap1nz56g8f2yjnhn9f
  - is-01m96j88t3c725j1zxtc1zeb6y
  - is-01m96k99jba769xe9g6ryzs1mk
  - is-01m96kdzjsm17nh244e4xm5adp
  - is-01m96kegjr7jhzs6ckpxknz6qk
  - is-01m96rskwt44w7rwj5ws47x7mb
  - is-01m96ssvba0zmvbs5zf1se0ajr
  - is-01m97254q54kkaj3aexet1qgqf
  - is-01m9727602mr26dqfy2c9a526x
  - is-01m9c2mnnnezfrrp0c6bh60gpy
  - is-01m9c2mpzwym4nshnmav5weq72
  - is-01m9c2mr0n270z7fdmbmsn7s7c
  - is-01m9c2xk12kz2mga69xjb2fwkh
  - is-01m9c2xm9by31ghk8kj9j9t208
hold: null
hold_until: null
created_at: 2026-12-04T08:52:03.210Z
updated_at: 2026-12-09T00:23:12.937Z
started_at: 2026-12-05T19:13:59.190Z
---
Exercise actual graph writer, stable source identity/ownership, explicit unsuccessful resolution outcomes, same-capture rows and export, JSON/JSONL equivalence, and cold/warm/one-file edits across CLI, Rust and Python.

## Notes

2026-12-08: Stabilization PRs #466-#487 closed 18/19 child stabilization issues (only native Windows reparse-point runtime verification fdu-vmhe remains open alongside multi-language parity & performance lanes).
