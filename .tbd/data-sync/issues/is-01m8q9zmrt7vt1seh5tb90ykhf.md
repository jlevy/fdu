---
type: is
id: is-01m8q9zmrt7vt1seh5tb90ykhf
title: "PR #227 A3: fdu-q5e0 noted fixed although two listed causes remain"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q9z3c2z2s1dn0qm27m5em0
hold: null
hold_until: null
created_at: 2026-11-30T22:42:35.930Z
updated_at: 2026-11-30T23:04:31.108Z
started_at: 2026-11-30T22:43:30.235Z
closed_at: 2026-11-30T23:04:31.108Z
close_reason: "Fixed: fdu-q5e0 narrowed and its note corrected; remaining causes moved to fdu-uat2; #227 description says so. Reply https://github.com/jlevy/fdu/pull/227#issuecomment-7294670719"
resolution: null
duplicate_of: null
---
Low. query_glob::match_tokens still collects a Vec<char> per component (query_glob.rs:377-379) and ignored=exclude passes are unchanged. Review: https://github.com/jlevy/fdu/pull/227#issuecomment-7294021611
