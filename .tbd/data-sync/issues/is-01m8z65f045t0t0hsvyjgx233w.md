---
type: is
id: is-01m8z65f045t0t0hsvyjgx233w
title: Pin a native Rust declaration and token oracle for a real FDU source
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
  - rust
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
review: null
created_at: 2026-12-04T00:09:47.779Z
updated_at: 2026-12-04T00:30:11.663Z
started_at: 2026-12-04T00:10:21.580Z
closed_at: 2026-12-04T00:30:11.662Z
close_reason: "Draft #285 at 8fbad996 passed all 21 CI jobs in run 47234728585 and independent Astra review. The native witness reproduced 2,081 token spans and 28 named declarations, with eight rejected mutations. Production parity stays in fdu-i1ac and fdu-tloq."
resolution: null
duplicate_of: null
---
Run a pinned rust-analyzer and rustfmt on the committed admission.rs witness. Verify exact original token spans and named declaration and parent spans with mutation controls. This creates native reference evidence for the Rust scanner. Production FDU comparison and corpus qualification remain separately tracked.
