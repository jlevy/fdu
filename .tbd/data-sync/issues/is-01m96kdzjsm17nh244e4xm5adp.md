---
type: is
id: is-01m96kdzjsm17nh244e4xm5adp
title: "Close supply-chain checker bypasses and harden native-frontend/lean CI workflows (PR #306 B1-B4, #403 B1-B3, #303 F1, #409 D1-D2, #287 D1, #318 C1)"
kind: bug
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
created_at: 2026-12-06T21:16:19.414Z
updated_at: 2026-12-06T21:16:19.414Z
---
Tracked from dedicated security reviews surviving at stack tip b484a258e: (1) High (#306 B1 / #403 B1, scripts/check-supply-chain.mjs:18-21,262,1520-1528): fail closed on file:/non-registry entries in FRONTEND_REFERENCE_LOCKS + negative test. (2) Medium (#306 B2 / #403 B2, check-supply-chain.mjs:749): scan multi-line run:| blocks for npm ci --ignore-scripts + negative test. (3) Medium (#306 B3, native-frontend-corpus.yml:147-151,162 & check-supply-chain.mjs:230): run cargo-deny --all-features on native-frontends/Cargo.toml, add npm audit on references/, fail closed on non-crates.io source= in parseCargoLock. (4) Medium (#303 F1 / #306 B4, supply-chain-policy.json:135-167): register python-structure-corpus.yml, native-frontend-corpus.yml, and lean-native.yml in rustToolchains/nodeRuntimes. (5) Medium (#409 D1, native-frontend-corpus.yml:191-201): validate 64-hex SHA and reject newlines before appending to GITHUB_ENV; Low (#409 D2, native_build.py:343): pass newline='\n'. (6) Low (#287 D1 / #318 C1): add --proto '=https' --tlsv1.2 --connect-timeout 15 --max-time 300 to curl; (#403 B3): add npm audit signatures --prefix aligned. Forward fix lands on Stack #458.
