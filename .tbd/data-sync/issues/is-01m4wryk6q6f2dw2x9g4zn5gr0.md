---
type: is
id: is-01m4wryk6q6f2dw2x9g4zn5gr0
title: Evaluate optional bulk buffer or columnar Python export
kind: task
status: open
priority: 3
version: 9
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: null
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-10-14T08:37:35.051Z
updated_at: 2026-12-01T02:11:34.886Z
started_at: 2026-11-30T23:08:56.912Z
---
Future improvement from PR205 boundary review: measure whether full-inventory consumers benefit from owned immutable numeric/path buffers, memoryview/NumPy or Arrow record batches. Distinguish native packing copies from zero-copy sharing into Python; no current buffer export is claimed. Define lossless path encoding, nullability/coverage/version/order schema, lifetime across refresh/close, and release ownership. Avoid pinning mutable index locks or unbounded old snapshots. Benchmark against selected/paged current API before adding dependencies; preserve convenient models and explicit complete-result use.

## Notes

2026-11-30, Review A on jlevy/fdu#223 (https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912) finding A6: the core plan's columnar page accessor waits for a second caller. Its motivation was a host materializing a 50,000-row catalog on every read, which is host-side work, and rows as tuples (#226, fdu-6cmy) removed the decoding layer. Comes back when a second caller or an fdu surface processes whole pages in bulk and an installed-wheel job (fdu-88o1) shows per-row objects dominate (Q18); then plain columns before packed buffers.

2026-12-01: parked by decision (Q18, as recommended) until a second caller, or an fdu surface, processes whole pages in bulk; then plain columns before packed buffers.
