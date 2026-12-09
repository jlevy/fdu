---
type: is
id: is-01m98v1r89efhvfvcyhx00sn54
title: Update serde_json for the two RustSec advisories before landing
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m96cg9j79hqgq5n3swxk67mz
review: null
created_at: 2026-12-07T18:07:56.163Z
updated_at: 2026-12-09T00:12:04.520Z
closed_at: 2026-12-09T00:12:04.520Z
close_reason: "Duplicate of closed fdu-lhht; resolved on Stack #458 in PR #487 (8d1c5a4a3, serde_json 1.0.157 under approved exception with 27/27 hosted CI green; follow-up removal tracked in fdu-ivzi)."
resolution: null
duplicate_of: null
---
RUSTSEC-2026-0649 and RUSTSEC-2026-0650 caused current hosted dependency audits to fail on the affected serde_json pin. Update the Rust workspace and native frontend locks to 1.0.157 and verify all source and integrity checks. The 14-day registry threshold is 2026-12-21T03:08:15.108Z. A one-version age exception requires prior maintainer approval. Finish exact integration and native corpus gates after the dependency fix.
