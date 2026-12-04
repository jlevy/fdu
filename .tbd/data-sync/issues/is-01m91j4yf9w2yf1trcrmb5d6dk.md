---
type: is
id: is-01m91j4yf9w2yf1trcrmb5d6dk
title: Pair old and new scanner builds on the same qualified workload
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-04T22:17:42.632Z
updated_at: 2026-12-04T22:35:16.552Z
started_at: 2026-12-04T22:35:12.693Z
---
Compare accepted exact builds of the same projection, corpus, toolchain and allocator, using the same runner and interleaved order. Retain tool identity and per-arm process-tree resource samples. Keep the independent language speed reference in a separate comparison.

## Notes

Start with the existing in-process Python and Oxc probe reports. Require each build’s own complete oracle qualification, identical source manifest, source bytes, ordered facts and projection, and a declared treatment of allocator, diagnostics, parser destruction, and build profile. Preflight and postflight checks stay outside the measured pair. Alternate baseline and candidate starts on one controlled host and retain both arm digests, per-stage samples, and the pair order. Add adapter comparators only when both arms expose the same stage. Keep independent vendor speed targets and the ordinary-request non-regression gate separate from old/new optimization decisions.
