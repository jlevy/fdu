---
type: is
id: is-01m90scmq0hceq5n3xrgy7p67b
title: Retain verified Python declaration results at the core content commit boundary
kind: task
status: in_progress
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8q1w4q81cxzr1g2532p2ct0
child_order_hints:
  - is-01m90w2znpc7hh6xh68wj8hd60
  - is-01m96kbgwt2whx9wzj1e5w7hen
hold: null
hold_until: null
created_at: 2026-12-04T15:05:00.383Z
updated_at: 2026-12-06T21:14:58.840Z
started_at: 2026-12-04T15:05:19.049Z
---
Implement private optional retained producer admission in the real Index content tier, sharing candidate validity checks and binding exact verified source, producer identity and explicit admission limits. Exercise the exact Python worker with atomic stale/revision/rename refusal and unchanged ordinary metrics. No public graph request, sidecar schema, production worker launch, or performance qualification; fdu-rf5d and public design gates stay open. Local commit and independent review required before closing.

## Notes

Local implementation committed as 9bb712d91a2707f3c530bceec3d404253517bd8c on codex/native-retained-producer-admission, based on 6e4b89fd6b3c69aa2cda5ba016e58056e0735cb6. No source push. Private optional Python declaration retention now uses the real shared content commit boundary and invalidation, with exact verified source bytes, typed rows, producer/limit/preparation identity and whole-result bound refusal. Metrics remain independent. Ordinary AnalysisObservation is unchanged at 744 bytes on Darwin arm64; preparation/capture/native worker entry are test-only until request and launcher work.

Validation: full no-default core unit suite 1235 passed / 8 declared external tests ignored; source controls 21 passed / 4 ignored; both exact Python worker cases separately passed; strict all-build-features core Clippy passed; atomic gate 29 tests and 259-file audit passed; fmt/diff checks passed. Final native probe SHA256 3e91901cc31b4eb3a145b1780fbaa84449c393c0e59bb30ea52d49e6c2d816fe. Durable receipt and source/executable/log hashes: visualization fdu-native-frontends-overnight/retained-python-admission/validation.json.

Keep in progress for independent review and exact hosted CI. Full workspace make check, production worker/request/persistence exposure, production limits/digest choice, public design approval and fdu-rf5d performance qualification remain open. Payload byte bounds are not allocator metadata, RSS or aggregate child/snapshot memory bounds. Parent owns spec disposition and publication.
