---
type: is
id: is-01m96fngzcsecmq09r6tv56c80
title: "Fix Python token observer truncated-UTF-8 continuation and stale-name recovery (PR #279 C1/C2)"
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
created_at: 2026-12-06T20:10:32.299Z
updated_at: 2026-12-06T20:10:32.299Z
---
PR #279 Review C (https://github.com/jlevy/fdu/pull/279#issuecomment-7464022055) found two unaddressed bugs still present at stack tip 6cf13f7fb in crates/fdu-core/src/content/structure/python/tokens.rs (or current module path): C1 (Medium) tokens.rs:318-324 LexicalContext::LineEnding emits fabricated Kind::Continuation over \\\xC3 before finish_pending detects utf8_len != 0 and emits out-of-order ContextLost; C2 (Low) tokens.rs:274-294 ordinary_start reads stale self.name bytes and defers ContextLost when truncated UTF-8 precedes a quote (also exposing fabricated Ordinary.start to layout.begin). Track forward fix on top of Stack #458 to preserve lower-layer history.
