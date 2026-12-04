---
type: is
id: is-01m90ehpp89az0s7j3k1x40z6x
title: Qualify independent Syn Rust function envelopes on all pinned originals
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041p4e7tc34td3rt75bmar
hold: null
hold_until: null
review: null
created_at: 2026-12-04T11:55:31.911Z
updated_at: 2026-12-04T12:51:19.237Z
started_at: 2026-12-04T11:55:53.328Z
closed_at: 2026-12-04T12:51:19.236Z
close_reason: "Draft #318 at 9baa4a5e passed independent senior review, the exact 149-file and 5,195-record Linux comparison, all hosted checks and local controls. This closes the specific Rust envelope evidence lane. Broader Rust graph qualification remains active under fdu-qqfp."
resolution: null
duplicate_of: null
---
Exploration-only Syn candidate over original source bytes, with complete item/name/parameter/body-or-semicolon/lexical-owner records. Compare every ordered field independently against the retained rust-analyzer oracle on 149 pinned original files, preserve 5195 names, and reject missing, duplicate, changed, partial or stale evidence. Cover BOM/shebang/CRLF, docs/attributes, nested and associated items, semicolon declarations, large bodies and raw identifiers. No production core dependency or public graph behavior.

## Notes

Implemented exploration-only Syn candidate and strict original-byte comparator in commit 138f5804. Final local replay: 149/149 original files, 6,199,727 bytes, all 5,195 ordered complete function records exact (2,210 methods; 2,985 other functions; 5,098 bodies; 97 semicolon declarations). The independent native facts and original inventory are digest-pinned. Adjusted native-token-delimited ordinary comment attachment after 36 initial item/owner envelope differences; no occurrence, name, parameter or ending differences. All 22 fresh pinned rust-analyzer/rustfmt controls exact. Pinned rust-analyzer rejects UTF-8 BOM at bytes 0:3, so BOM is separately hand-labelled candidate coordinate coverage, not native parity.

Validation: Rust 3 focused tests (11 original fixture cases plus prefix/large-body and trivia controls), Clippy with warnings denied, release build, Python 3 gate tests with negative mutations, Ruff format/lint, supply-chain 63 tests and provenance, Rust module-name 6 tests / 115 files, atomic-write 29 tests / 240 files. No production engine dependency, public graph capability, performance claim or full make check claim. Parent owns hosted integration, final merged-layer gate, independent review and PR; keep this bead open until those complete. Broader Rust entities, imports, relationships and resolution remain in fdu-qqfp.
