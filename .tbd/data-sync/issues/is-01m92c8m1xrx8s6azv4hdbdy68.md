---
type: is
id: is-01m92c8m1xrx8s6azv4hdbdy68
title: Define the prepared metadata envelope in the graph soft schema
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m92bc57fg8cqepmsbyb6a03e
hold: null
hold_until: null
created_at: 2026-12-05T05:54:06.012Z
updated_at: 2026-12-05T06:04:36.042Z
started_at: 2026-12-05T05:54:23.483Z
---
Type the capture token, root status and provenance, retained file attributes and explicit completeness fields for the opt-in metadata writer in the existing permissive fdu.graph/1 document and record schemas. Keep earlier diagnostic graph payloads valid, and document which fields the shared verifier compares across the stream.

## Notes

Implemented locally on codex/prepared-graph-softschema at ae431cf65cca28c1b3057b6b3e3a4da5668a7f56, based on exact #422 991ff365b60c1cf4aafc176ffcdc67948ec189ce. Three owned files only: shared draft graph schema, new source-only schema tests/metadata fixtures, and concise existing plan guide text. Both document and JSONL record roots now type capture tokens, root native identities/report positions/status/provenance/control coverage, retained node attrs, and explicit summary completeness and nullable unseen counts. Only scope.projection=retained-directories-and-regular-files activates required production inventory fields and empty producer/analyzer lists. Diagnostic scope remains permissive. Unit and link entries remain unmodeled; no semantic producer is admitted and no draft version is bumped. Identity/count equality and complete-evidence conditions remain stateful replay checks.

Validation used /Users/levy/.local/share/uv/tools/softschema/bin/python -IB with installed cached jsonschema 4.26.0. Both Draft202012Validator schema roots pass check_schema. The 25 selected tests (test_graph_schema, test_graph_verify, test_qualify_captured_python_graph_revisions) pass with no skips. New tests reject 54 malformed/missing-field variants through both roots and accept modeled complete, partial, refused-control, stale and diagnostic payloads. Retained hosted-pr-415-checked-negative-links cold/warm/edited/deleted/frozen archives validate as 5 documents plus 53 JSONL records and pass the existing graph verifier. The plan guide passed pinned Flowmark 0.3.2 --auto/--check with --no-cache, retained its single standard footer, and git diff --check passed. Working tree is clean. No heavy build, code push or PR was made. Root owns stack/CI and gate wiring for the new test_graph_schema.py; real prepared writer export qualification remains under the parent bead.
