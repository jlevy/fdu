---
type: is
id: is-01m8z65f045t0t0hsvyjgx233w
title: Pin a native Rust declaration and token oracle for a real FDU source
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
  - rust
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
created_at: 2026-12-04T00:09:47.779Z
updated_at: 2026-12-04T00:10:21.581Z
started_at: 2026-12-04T00:10:21.580Z
---
Run a pinned rust-analyzer and rustfmt on the committed admission.rs witness. Verify exact original token spans and named declaration and parent spans with mutation controls. This creates native reference evidence for the Rust scanner. Production FDU comparison and corpus qualification remain separately tracked.
