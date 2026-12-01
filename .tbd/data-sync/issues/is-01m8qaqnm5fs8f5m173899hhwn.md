---
type: is
id: is-01m8qaqnm5fs8f5m173899hhwn
title: Decide how public request and value structs evolve before item 6, U8, and U1
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:43.237Z
updated_at: 2026-12-01T02:02:31.221Z
started_at: 2026-12-01T02:02:31.221Z
---
Review A3 on #223. ChangeRequest (engine_contract.rs 1195-1202), RollUpSummary (index.rs 208-224), and ReportRequest are exhaustive structs with public fields built by struct literals, so the planned fields (item 6, U8, U1) break callers (cargo-semver-checks constructible_struct_adds_field). Decide once: mark caller-built request structs and returned value structs #[non_exhaustive] with constructors in the minor release that first extends them, so later fields are additive, or accept each addition as a breaking 0.x minor change named in the changelog. Python: new dataclass fields appended with defaults. Plan 2 open question.
