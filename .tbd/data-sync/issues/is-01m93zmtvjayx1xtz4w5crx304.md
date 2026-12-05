---
type: is
id: is-01m93zmtvjayx1xtz4w5crx304
title: Separate written Lean declaration identity from compiler name normalization
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041py4wz2r8j3f43ncngbp
created_at: 2026-12-05T20:52:03.570Z
updated_at: 2026-12-05T20:52:03.570Z
---
Pinned corpus accepted 21,545 direct declarations with exact written names/kinds/byte spans. 675 compiler identities differ literally because of private mangling, _root_ resets, and quoted identifier normalization. Establish if a later semantic target needs compiler identity, preserve written namespace groups separately, and qualify any proposed normalization without calling the lexical field a resolved ID. Evidence lean-native-scope-corrections.
