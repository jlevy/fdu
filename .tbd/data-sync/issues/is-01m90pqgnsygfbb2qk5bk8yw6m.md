---
type: is
id: is-01m90pqgnsygfbb2qk5bk8yw6m
title: Qualify JavaScript ESM relative module targets against Node
kind: task
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels: []
dependencies: []
parent_id: is-01m8qmzzmx32305jyrv2spz2m6
hold: null
hold_until: null
review: null
created_at: 2026-12-04T14:18:30.968Z
updated_at: 2026-12-04T15:08:30.810Z
started_at: 2026-12-04T14:21:14.329Z
closed_at: 2026-12-04T15:08:30.809Z
close_reason: "Draft #336 7b8e1970 passed independent follow-up and all hosted checks. With both boundary fixes, Node v24.18.0 and the candidate match all 1,140 in-scope targets across 540 original files. Production/alias/package linking remains separate."
resolution: null
duplicate_of: null
---
Compare an inventory-only resolver with pinned Node ESM relative-file resolution on original JavaScript corpora. Check URL percent encoding, exact extensions, directory refusal and nonexistent files without importing modules. Account for CJS, JSX/build-tool policies, package exports and unsupported spellings separately. Require exact source inventories and positive witnesses in realistic repositories.

## Notes

Review A follow-up 7b8e1970 above 51ddc162 enforces outside-inventory exclusion before paths can re-enter a named scratch mirror. JavaScript URL lookup now replaces lone surrogates before decoding percent escapes. Native Node v24.18.0 controls cover original and renamed mirrors, literal/percent-encoded dot segments, surrogate replacement and invalid percent bytes. Four Node groups and 686 ad hoc boundary decisions passed. The full Metabrowser 1,139/1,139 and yocto 1/1 replays passed twice with byte-identical receipts and the same target records and denominators as before. Awaiting integration and hosted follow-up.
