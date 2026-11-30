---
type: is
id: is-01m8q9zmrt7vt1seh5tb90ykhf
title: "PR #227 A3: fdu-q5e0 noted fixed although two listed causes remain"
kind: bug
status: in_progress
priority: 3
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q9z3c2z2s1dn0qm27m5em0
hold: null
hold_until: null
created_at: 2026-11-30T22:42:35.930Z
updated_at: 2026-11-30T22:43:30.235Z
started_at: 2026-11-30T22:43:30.235Z
---
Low. query_glob::match_tokens still collects a Vec<char> per component (query_glob.rs:377-379) and ignored=exclude passes are unchanged. Review: https://github.com/jlevy/fdu/pull/227#issuecomment-7294021611
