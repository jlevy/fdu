---
type: is
id: is-01m8t8c0gzfex9qfd6d7r4jayf
title: Quiet-host paired zero-cost evidence for per-unit content sidecars (#241)
kind: task
status: open
priority: 2
version: 1
labels: []
dependencies: []
created_at: 2026-12-02T02:12:07.322Z
updated_at: 2026-12-02T02:12:07.322Z
---
PR #241 (claude/structure-2-cache-units) argues from code that runs without content analysis pay nothing: content_cache.rs returns ContentCacheLoad::default() before any I/O when analysis is off, and content sidecars are written only when content was requested. The maintainer perf bar requires paired no-regression evidence for unrequested paths. On a quiet host, using binaries and trees on the internal SSD, run paired make perf-compare (or perf-content-compare) base vs #241 head for: plain cold and warm runs (default-tree), --cache-status, --cache-clear, and warm --analyze=lines beside an all-units cache. Record with make perf-record, then make perf-ledger and make perf-report, commit on #241, and update the CHANGELOG cost note and fdu-j5jh. Earlier loaded-host figures (warm --analyze=all after the positional join: -0.37%, +0.22%, -0.55% process wall on three tree sizes) are not in the ledger. Plan: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md on #229.
