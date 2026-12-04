---
type: is
id: is-01m918kne667abxv2n8ar4nj9t
title: Qualify JavaScript module-statement arrow bindings
kind: task
status: in_progress
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
created_at: 2026-12-04T19:30:59.141Z
updated_at: 2026-12-04T20:09:03.214Z
started_at: 2026-12-04T19:32:52.143Z
---
Add a finite record for an authored arrow that directly initializes a simple identifier in a module-level variable statement, including named export wrappers and explicitly agreed transparent parentheses. Keep declaration kind, binding identity, original byte ranges and written async status. Define JSX and module admission before promoting the projection. Keep nested closures, destructured bindings, callback arguments and assignment-created bindings outside this scope and visible in the qualification census.

An independent TypeScript 5.9.3 and Oxc 0.95.0 scouting replay matched all 945 pinned Metabrowser, ESLint, Node and Preact originals. It found 319 module-statement arrow bindings among 1,729 directly bound arrows, with 314 module positives outside vendor paths. Register the frozen manifests and make a dropped, wrong or extra record fail. Include held-out exported, multiple-binding, parenthesized, comment, Unicode and JSX cases. Preserve the existing declaration and empty-sink outputs.

## Notes

Implemented on codex/native-js-module-arrow-bindings at 2761777490c2e3575a5ed6ea72eb8ad17ac757f2. Adds isolated native --module-arrows mode, independent TS oracle, Oxc reference and frozen corpus driver, controls, and hosted wiring for Metabrowser/ESLint/Node/Preact. Session instruction keeps initializer parentheses excluded; no transparent wrapper admission was added. Existing modes and public CLI unchanged. Records preserve const/let/var, name and original UTF-8 ranges, arrow/body ranges, async and named-export status. Census retains total arrows and all direct identifier bindings. Node 24.18.0, TS 5.9.3 and Oxc 0.95.0 agree on all 945 original files: 319 module bindings, 1729 direct identifier bindings, 17746 arrows. Five focused Node test groups pass, including dropped/extra/reordered/wrong-span/wrong-census fault checks. Rustfmt, shell/JS syntax, atomic-write and module-name checks pass. No Rust build or make check ran because the required spud-ext2 scratch volume is unmounted; native candidate comparison and hosted review remain pending. JSX controls are positive, but the pinned Preact cohort has zero module-binding witnesses and 35 excluded direct bindings; no corpus-positive JSX module admission claim. No branch push or GitHub mutation performed. Coordinator owns documentation and publication.

Review A2: c9fcc55ebb6b5ec68feaf69ed6f1b22f305fdd43 adds scoped TypeScript await/yield/using checks with function-body, parameter, class-field and static-block boundaries, plus an independent Oxc ESTree check for static import/export placement. Coordinator A1/A3 changes at dee54e638387d5ea715c1f47c4a44725e19dbd09 are preserved. Nine Node test groups pass, including 16 shared refusal cases, 10 positive context cases, and three adjacent disagreements that remain visible (Oxc 0.95 admits static-block await and await/yield in parameter defaults). A fresh in-memory replay retains all 945 original-file denominators and 319 admitted bindings. General early-error equivalence remains unqualified; both references still admit arrow new.target and top-level break, which Node SourceTextModule rejects. Native/Rust validation remains pending; no builds ran.

Positive original JSX witness: 2a4c706a414f1b4f206f99d54dfead45beed564e adds a separate preact-demo cohort for complete demo/mobx.jsx at Preact 05d9e9bfbf89fd0e9d2121f7b8eb92982fcc1295. Independently fetched and verified 1373 bytes, Git blob 035717ebe7888eddc15e1f3ac6328811a053c3c0, SHA256 f91bc036d32958ca26b88542f47d91312b9c6d809fe4d433a0fbb4495ae0ccc5, and manifest 855f359d7d543dc25856e2586735c6bfcd6708ce486cd4959b90692e0f679bce. Current TS/Oxc references agree on HookView, one module/direct binding and five total arrows. Existing Preact test cohort remains 12 files with zero module bindings; coordinator owns demo staging and docs. Commits are local, no push or GitHub mutation.

PR #369 at c11fc484 carries the finite native module-arrow mode. Hosted replay passed across 946 pinned originals and 320 admitted bindings. The separate Preact demo verifies a direct module binding in a JSX file. Its block body contains JSX in a nested callback. Both independent reviews are posted, with general early-error equivalence kept outside the qualification scope.
