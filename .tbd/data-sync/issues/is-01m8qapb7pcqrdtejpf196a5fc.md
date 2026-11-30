---
type: is
id: is-01m8qapb7pcqrdtejpf196a5fc
title: Opened discovery on macOS lists directories through the bulk metadata reader
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
created_at: 2026-11-30T22:54:59.830Z
updated_at: 2026-11-30T22:54:59.830Z
---
Gap G34 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. Opened discovery lists through portable read_dir and a stat per entry everywhere except glibc Linux (scan.rs 1664-1714 at ffe42586 uses linux_dents only there); the getattrlistbulk reader (scan/macos_bulk.rs) serves one-shot scans only. Route opened discovery's listings through the bulk reader on macOS, with identical facts, partial-coverage behavior, and session goldens. Unmeasured today: register an opened-discovery job (fdu-u9mr) and record macOS cells under the performance loop before and after. #215 F16.
