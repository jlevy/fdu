---
type: is
id: is-01m8qvhjzv227hddybdwrt7g3n
title: "PR #236 B2: release inspector refuses only warnings, not deprecated, lint groups, or deny attributes"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qvhhjxkgaa2px475f9ejt1
hold: null
hold_until: null
created_at: 2026-12-01T03:49:29.723Z
updated_at: 2026-12-01T04:51:45.808Z
started_at: 2026-12-01T03:49:35.998Z
closed_at: 2026-12-01T04:51:45.808Z
close_reason: "Fixed in 2056b4c6: DENIABLE_RUST_LINTS {missing_docs, unsafe_code} for manifests and deny/forbid attributes in every shipped .rs; tests + repo-consistency test; reviewer probes refused on a real sdist. Disposition: https://github.com/jlevy/fdu/pull/236#issuecomment-7301170850"
resolution: null
duplicate_of: null
---
Low. scripts/release/inspect_artifacts.py:37, :116-117, :133-141. deprecated = deny, future_incompatible = deny, and an inner deny(warnings) attribute in a crate root all pass inspect_sdist. Fix: refuse deny/forbid for every [lints.rust] key except an allowlist; refuse deny/forbid attributes outside it; tests. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7300015807
