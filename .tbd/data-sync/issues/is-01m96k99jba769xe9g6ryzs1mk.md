---
type: is
id: is-01m96k99jba769xe9g6ryzs1mk
title: "Add O_NOFOLLOW to snapshot open_regular_file/touch and check sidecar magic header before 512 MiB read (PR #241 K1/K2)"
kind: bug
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
created_at: 2026-12-06T21:13:45.799Z
updated_at: 2026-12-06T21:13:45.799Z
---
PR #241 Review K (security, https://github.com/jlevy/fdu/pull/241#issuecomment-7465019116), surviving unmodified at stack tip b484a258e: (1) K1 (Medium, snapshot.rs:1257-1277,1302-1317, content_cache.rs:471,729,792): open_regular_file and touch pass O_NONBLOCK but omit O_NOFOLLOW, allowing symlink following on touch/readback and symlink-swap TOCTOU. (2) K2 (Low, content_cache.rs:477-493,355-364): read_unit_bytes pre-allocates up to 512 MiB before parse_header checks the 8-byte MAGIC/version/identity; check header first and use saturating_add(1). Forward fix lands on Stack #458.
