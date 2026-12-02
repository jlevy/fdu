---
type: is
id: is-01m8tfg88zq561jmc3wxt1cnaa
title: "PR #239 C2: CHANGELOG upgrade note understates what the moved fingerprint rebuilds"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8tfg3fsdhmdpxrx8axeg733
hold: null
hold_until: null
review: null
created_at: 2026-12-02T04:16:46.365Z
updated_at: 2026-12-02T04:59:45.198Z
started_at: 2026-12-02T04:16:57.799Z
closed_at: 2026-12-02T04:59:45.196Z
close_reason: "fixed in d3a016bd on #239; disposition https://github.com/jlevy/fdu/pull/239#issuecomment-7335427800"
resolution: null
duplicate_of: null
---
Low. CHANGELOG.md code-sloc v4 entry. With the compiled rules the new fingerprint refuses the snapshot and every lines/words record too; a release rebuilds everything anyway; only a supplied registry naming .lean limits it to code records. State each case. PR #239, https://github.com/jlevy/fdu/pull/239#issuecomment-7334420351
