---
type: is
id: is-01m8qapas0124q4wn36txqf4sh
title: A selected recent walk builds an owned row for every listed entry
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
created_at: 2026-11-30T22:54:59.360Z
updated_at: 2026-11-30T22:54:59.360Z
---
Rest of A7 (review A4 on #223; gap G31 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md). At #227's head the filtered recent walk still builds an owned FileRow for every listed entry (query_report.rs 3137-3154) and copies the bounded survivors afterwards. Keep the bounded best-limit key set and build a row only for an entry that survives, reusing the key's path. Answers, Work, goldens, and parity unchanged; an allocation guard holds rejected entries to zero row allocations; A3's served recent (fdu-6wo3) removes the walk only for unfiltered recent, so this remains for filtered recent. Measure with make perf-compare on a ledger job (fdu-u9mr) before claiming a speed change.
