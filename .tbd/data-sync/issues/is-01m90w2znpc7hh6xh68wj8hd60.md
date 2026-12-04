---
type: is
id: is-01m90w2znpc7hh6xh68wj8hd60
title: Qualify retained Python declarations on complete pinned original corpora
kind: task
status: closed
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90scmq0hceq5n3xrgy7p67b
hold: null
hold_until: null
review: null
created_at: 2026-12-04T15:52:09.654Z
updated_at: 2026-12-04T17:16:39.321Z
started_at: 2026-12-04T15:52:32.936Z
closed_at: 2026-12-04T17:16:39.320Z
close_reason: null
resolution: null
duplicate_of: null
---
Replay one real retained Index per pinned FDU and Metabrowser Python request through the existing verified content reader, exact Python worker and private producer commit. Compare all retained declaration ownership and byte ranges against independent CPython and existing full-source receipts; enforce exact original file/blob/record denominators, explicit test-scope source/retention budgets, refusals and a deterministic rerun. Reuse existing staging/oracle helpers. No public route, untrusted source execution or production defaults. Parent owns shared workflow/docs coordination and publication. Builds, source staging and replay wait for the registered timing attempt to finish.

## Notes

Implemented as local authored commit 5537a2e11a043175e81c1aca5df6b8d9a635b27c; tested merge head 157ea7a1d0c38cc605fad64f7086df5441b77d63 above f79b0561f2b99c23ecc7b515824cba76f16faaad. No source push. Parent authorized minimal hosted workflow and QA runbook wiring; both included.

Exact retained replay: FDU 181 originals / 3901 declarations / 3369032 source bytes / 3510006 charged retained bytes; Metabrowser 269 / 5745 / 5188292 / 5392980. One actual Index and one reused worker per request; export occurs only after the entire cohort is admitted. Two fresh requests per cohort produce byte-identical captures; all eight declaration fields equal independently recomputed CPython 3.12.13 and current full-source native output. A one-byte retention request explicitly refuses without publishing a capture. Prior receipts are checked against fixed Git inventory, original blob bytes, per-file counts and totals, not accepted as self-authenticating facts.

Test allowance: 2 MiB source and 32768 declarations per file, 8 MiB charged retained payload per request, file/record caps equal the pinned cohort. Actual accounting includes source, rows and path spellings; excludes allocator metadata, transient validation, worker memory and RSS. No ordinary metrics, public request, report, sidecar or worker launch changes. Ordinary observation remains 744 bytes.

Validation after merge: 21 Rust source controls passed / 5 external tests ignored; both real Python worker controls passed separately; 4 new comparator and 3 existing source controls passed; strict all-build-features core Clippy, 29 atomic tests / 273-file audit, six workflow Bash blocks and fmt/diff checks passed. Full workspace make check remains outside this scoped local run. Final core test executable SHA256 4f356ba77b523172178e21ae73baa8df3b4a3dc1e9454ab453ca3449efc67413; preserved exact Python worker SHA256 3e91901cc31b4eb3a145b1780fbaa84449c393c0e59bb30ea52d49e6c2d816fe.

Durable commands, per-file reports, source/executable/log hashes: visualization fdu-native-frontends-overnight/retained-python-corpus/{commands,validation,fdu,metabrowser}.json. Keep in progress for independent review, forthcoming preceding #347 correction, and exact hosted CI. Parent owns publication and broader production/performance disposition.

Draft #348 exact 11c1f5fa93bbcb19f7afa1e3ec934f1bc6a21a4c passed all 23 hosted checks after the existing macOS progress-ticker job was rerun. Independent Astra senior review cleared. This closes the private real-index corpus proof; public graph admission remains separate.
