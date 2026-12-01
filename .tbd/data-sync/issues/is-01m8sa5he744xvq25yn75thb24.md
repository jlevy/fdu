---
type: is
id: is-01m8sa5he744xvq25yn75thb24
title: "check-supply-chain trigger test misses `on: pull_request` and `on: [push, pull_request]`"
kind: bug
status: open
priority: 2
version: 3
labels: []
dependencies: []
created_at: 2026-12-01T17:24:17.991Z
updated_at: 2026-12-01T18:21:06.022Z
---
Found by review C on jlevy/fdu#237 (https://github.com/jlevy/fdu/pull/237#issuecomment-7319032606), Outside this PR.

`validateWorkflowSecurity` in scripts/check-supply-chain.mjs decides whether a workflow is a pull-request workflow with `/^\s{2}pull_request:\s*$/m`. That reads only the block-mapping form at two-space indentation, so these spellings take the non-pull-request path, which checks only caches (and, from #237, job timeouts):

- `on: pull_request`
- `on: [push, pull_request]` (any flow sequence)
- `on:` with its children at another indentation, such as `    pull_request:` under `on:` while the jobs stay at two spaces (four-space jobs are refused by #237's job reader)

Reproduced on main at 1161690d: a workflow with `on: pull_request`, `permissions: contents: write`, no supply-chain job, a checkout without `persist-credentials: false`, and `npm ci` without `--ignore-scripts` is accepted. The same holds for `on: [push, pull_request]` and for `on:` indented four spaces. At #237's head 533a96a2 those are refused only for lacking a job timeout, and accepted once a job has one. At ea9c073d, which addresses review C, the non-pull-request path also requires top-level `cache-mode: none`, so such a workflow is refused unless it sets that and a job timeout; with both, it is still accepted (reproduced for `on: pull_request` and for `on:` indented four spaces).

Caches stay refused on that path, so #237's cache claims hold; the pull-request rules (contents: read only, supply-chain gate first, npm ci without lifecycle scripts, checkout without persisted credentials) do not.

Fix: read every `on:` form (scalar, flow sequence, block mapping at any indentation), or refuse any `on:` that is not a two-space block mapping, with a negative test per spelling. Related to fdu-uy18 (parser-grade checks), which would also fix it; this one is not a deliberate respelling, so it does not need to wait for that.

## Notes

2026-12-01 (#237 review D, D3): the trigger test (scripts/check-supply-chain.mjs:657 at ea9c073d) also misses a trailing comment ('  pull_request: # every PR'), 'pull_request: {}', and routes pull_request_target down the non-pull-request path. Such a workflow passes with contents: write, no supply-chain job and bare npm ci once it sets cache-mode: none and a timeout. Refusing any on: that is not a two-space block mapping can still miss the trailing comment. Reviewer's fail-closed probe closed all six spellings: on the non-pull-request path, refuse any non-comment line containing 'pull_request' (42/42 tests still pass, repo accepted). https://github.com/jlevy/fdu/pull/237#issuecomment-7320777416
