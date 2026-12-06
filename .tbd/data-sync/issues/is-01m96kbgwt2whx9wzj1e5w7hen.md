---
type: is
id: is-01m96kbgwt2whx9wzj1e5w7hen
title: "Normalize PythonDeclarations keys with PathKey, validate detection/size/error, and replace O(R) retain scan (PR #343 B1-B3, C1-C3)"
kind: bug
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m90scmq0hceq5n3xrgy7p67b
created_at: 2026-12-06T21:14:58.840Z
updated_at: 2026-12-06T21:14:58.840Z
---
PR #343 Review B (correctness, https://github.com/jlevy/fdu/pull/343#issuecomment-7465025607) and Review C (performance, https://github.com/jlevy/fdu/pull/343#issuecomment-7465026053), surviving at stack tip b484a258e: B1 (Medium) key PythonDeclarations::files by normalized PathKey (matching ContentIndex/invalidate) and handle overwrite cap counts in release builds; B2 (Medium) validate observation.analysis.detection.file_type, bytes == attrs.size, error.is_none(); B3 (Low) check keyword boundaries and parent.header_end <= row.start; C1 (Medium) replace O(R) retain scan on invalidate with PathKey BTreeMap::range; C2/C3 (Med/Low) avoid full raw source retention, duplicate path/UTF-8 validation, and double Box. Forward fix lands on Stack #458.
