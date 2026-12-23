---
type: is
id: is-01m01pwz9zn8qedryq786y5ygh
title: Hardware CRC32C behind runtime detection (ARMv8 / SSE 4.2)
kind: task
status: closed
priority: 3
version: 4
spec_path: docs/project/research/research-2026-08-15-consumer-structural-headroom.md
labels:
  - perf
  - macos
  - campaign-2
  - macos-agenda
dependencies: []
review: null
created_at: 2026-08-15T03:19:27.807Z
updated_at: 2026-12-23T15:59:18.698Z
closed_at: 2026-12-23T15:59:18.698Z
close_reason: "Shipped runtime-dispatched ARMv8 CRC32 and x86_64 SSE4.2 CRC-32C in PR #500 (1e7fe56d4 / 23dfb6084, H212, exp-244): warm-snapshot-load component -5.42% [-8.06%, -3.83%], cold-snapshot-save component -11.79% [-16.14%, -6.04%], clearing the pre-registered >=3% H88 bar with 2 unsafe call sites to safe target_feature helpers."
resolution: null
duplicate_of: null
---
Follow-up split out of fdu-e446 (closed with the accepted slicing-by-8 form): the polynomial is a hardware instruction on both target ISAs, reachable with core::arch intrinsics plus runtime feature detection and counters-style unsafe confinement. The ARMv8 half is the macOS-measurable one (Apple Silicon), so this belongs to a macOS agent first; screen only if the digest becomes a larger share again (e.g. after H92 grows snapshot payloads). Pre-registered signal unchanged from H88: snapshot save/load component down >=3% over the slicing baseline.
