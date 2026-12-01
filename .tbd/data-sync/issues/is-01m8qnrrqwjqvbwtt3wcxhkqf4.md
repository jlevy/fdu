---
type: is
id: is-01m8qnrrqwjqvbwtt3wcxhkqf4
title: Measure the CI dependency cache's benefit after main first saves it; remove it if it does not pay
kind: task
status: open
priority: 2
version: 1
labels:
  - ci
dependencies: []
created_at: 2026-12-01T02:08:33.532Z
updated_at: 2026-12-01T02:08:33.532Z
---
The engineering-quality plan (docs/project/specs/active/plan-2026-08-09-fdu-rust-engineering-quality.md, Trust and Reproducibility) allows a trusted-branch cache write only when the measured benefit justifies it. Before the cache, successful jobs since 2026-11-01 took (p50 min): Test windows 9.1, macOS 7.3, ubuntu 5.3; test-lib-only 6.0; Python wheel windows 5.7, macOS 4.2, ubuntu 2.5; parity 3.7; arm64 3.0; clippy 1.1; docs 1.0 (cold builds, no cache). Locally, dependency builds were 31 of 69 s of a cold all-features test build. After the first push to main saves the caches, compare 20+ successful PR runs' job durations against these, including the restore step's own cost on Windows and macOS, and check the repository's cache usage against the 10 GB limit (gh api repos/jlevy/fdu/actions/cache/usage). Remove the cache step from any job where it does not save time.
