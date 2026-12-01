---
type: is
id: is-01m8sa5r0zybn3xpdww49nynde
title: "Address PR #237 review C: timeout reader indentation, reusable-workflow calls, release timings, cache-mode"
kind: task
status: closed
priority: 1
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T17:24:24.735Z
updated_at: 2026-12-01T18:03:15.808Z
started_at: 2026-12-01T17:24:27.065Z
closed_at: 2026-12-01T18:03:15.808Z
close_reason: "Review C on jlevy/fdu#237 addressed at ea9c073d: C1 and C2 fixed in 49ba2f98, C4 fixed in 5e4ec66b, C3 fixed in ea9c073d; CI run 46708052593 passed 21/21. Dispositions: https://github.com/jlevy/fdu/pull/237#issuecomment-7320323048. Outside-PR trigger gap tracked as fdu-rxdv."
resolution: null
duplicate_of: null
---
Review C on jlevy/fdu#237 (https://github.com/jlevy/fdu/pull/237#issuecomment-7319032606), at head 533a96a2, base main 1161690d.

- C1 (Medium): `workflowJobs` in scripts/check-supply-chain.mjs (~562-581) reads jobs only at two-space indentation, so a four-space workflow yields zero jobs and passes the every-job timeout rule. AGENTS.md:333-335 and the PR body claim the gate refuses a job in any workflow without a timeout.
- C2 (Low): a job that calls a reusable workflow (job-level `uses:`) is required to set `timeout-minutes`, which GitHub does not allow on such a job (scripts/check-supply-chain.mjs:590-596).
- C3 (Low suggestion): docs/project/guides/release-process.md:91-94 and :150-151 give open-ended semver timings although the job now stops at its timeout.
- C4 (Low suggestion): set workflow-level `cache-mode: none` in release.yml, if GitHub's workflow syntax defines it.

Outside this PR: the pull-request trigger test misses `on: pull_request` and `on: [push, pull_request]`, tracked as fdu-rxdv.
