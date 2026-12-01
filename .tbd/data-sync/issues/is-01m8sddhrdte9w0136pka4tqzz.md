---
type: is
id: is-01m8sddhrdte9w0136pka4tqzz
title: "check-supply-chain npm ci rule reads only steps whose first key is run:"
kind: bug
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-01T18:21:06.188Z
updated_at: 2026-12-01T18:21:06.188Z
---
From #237 review D (D4, https://github.com/jlevy/fdu/pull/237#issuecomment-7320777416): the npm ci --ignore-scripts rule (scripts/check-supply-chain.mjs:675 at ea9c073d) matches only a step whose first key is 'run:'. A step with 'name:' first then 'run: npm ci', or npm ci inside a 'run: |' block, is accepted in ci.yml; same on main at 1161690d. The workflow-level NPM_CONFIG_IGNORE_SCRIPTS: "true" keeps lifecycle scripts off today, but nothing requires it. Fix: match npm ci in any run: value (including block scalars), or require the workflow-level env and check it. Related: fdu-uy18, fdu-rxdv.
