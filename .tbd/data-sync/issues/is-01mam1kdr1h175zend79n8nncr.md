---
type: is
id: is-01mam1kdr1h175zend79n8nncr
title: "Phase 3.2: Split plate buckets into registry plugins with memoized layout and pluggable repo profiles"
kind: task
status: open
priority: 2
version: 1
labels: []
dependencies: []
parent_id: is-01mam1kac6s4m4d1ra2cba6nwd
created_at: 2026-12-24T12:49:47.264Z
updated_at: 2026-12-24T12:49:47.264Z
---
Replace arbitrary _a/_b/_c/_d view files and 590-1,127L closures with one-module-per-plate registry plugins separating memoized computeLayout from paintBase/paintOverlay (H19, H20), WeakMap caches, canonical HitResult, and pluggable RepositoryProfile configs removing all hardcoded fdu/Carleson/Mathlib. assumptions (B9).
