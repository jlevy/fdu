---
type: is
id: is-01m98yt5tztxyd6wj630fe79wg
title: Take serde_json 1.0.157 under approved cool-off exception for RUSTSEC-2026-0649/0650
kind: bug
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
review: null
created_at: 2026-12-07T19:13:42.237Z
updated_at: 2026-12-07T22:41:36.066Z
started_at: 2026-12-07T19:15:45.498Z
closed_at: 2026-12-07T22:41:36.066Z
close_reason: "Resolved in draft PR #487 (head 8d1c5a4a3, independent Review A APPROVE #issuecomment-7494555776); updated serde_json 1.0.151 -> 1.0.157 across workspace and explorations/code-structure/native-frontends under approved cool-off exception expiring 2026-12-22T00:00:00Z (follow-up removal tracked in fdu-ivzi); verified crates.io checksum, dtolnay publisher, upstream v1.0.157 tag byte-identity, zero new transitive crates, and 27/27 hosted CI green including Dependency audit and Native parser probes."
resolution: null
duplicate_of: null
---
cargo deny fails on both main/stack Cargo.lock and explorations/code-structure/native-frontends/Cargo.lock due to RUSTSEC-2026-0649 and RUSTSEC-2026-0650 on serde_json 1.0.151. Maintainer approved taking over and bringing the stack to stability on 2026-12-07; agent provenance review confirmed crates.io checksum debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc, published by dtolnay, not yanked, VCS SHA fb0e0849a5f39efdf2847519d762fd130ec9f290 matching upstream tag v1.0.157, and diff limited to RawValue validation/recursion hardening + versioned private macro module in build.rs with zero new active deps or unsafe code. Also removes expired pulldown-cmark 0.13.6 exception (fdu-yy3g).
