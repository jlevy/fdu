---
type: is
id: is-01m96kdzjsm17nh244e4xm5adp
title: "Close supply-chain checker bypasses and harden native-frontend/lean CI workflows (PR #306 B1-B4, #403 B1-B3, #303 F1, #409 D1-D2, #287 D1, #318 C1)"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-06T21:16:19.414Z
updated_at: 2026-12-07T02:05:58.483Z
closed_at: 2026-12-07T02:05:58.483Z
close_reason: "Resolved and verified in PR #469 (c849e5e3 on Stack #458): closed file:/non-registry npm lockfile bypasses, multi-line/comment/folded/alias npm ci bypasses, parseCargoLock source whitespace bypass, registered all CI workflows in supply-chain-policy.json, switched cargo-deny to --all-features (with Unicode-DFS-2016), added npm audit & npm audit signatures on references/aligned, validated GITHUB_ENV receipts, hardened curl flags, and unset GH_TOKEN + ordered manifest pin before parsers (#362 C1). Round-2 independent review C approved (#issuecomment-7469397201); 25/25 hosted CI checks passed."
resolution: null
duplicate_of: null
---
Tracked from dedicated security reviews surviving at stack tip b484a258e: (1) High (#306 B1 / #403 B1, scripts/check-supply-chain.mjs:18-21,262,1520-1528): fail closed on file:/non-registry entries in FRONTEND_REFERENCE_LOCKS + negative test. (2) Medium (#306 B2 / #403 B2, check-supply-chain.mjs:749): scan multi-line run:| blocks for npm ci --ignore-scripts + negative test. (3) Medium (#306 B3, native-frontend-corpus.yml:147-151,162 & check-supply-chain.mjs:230): run cargo-deny --all-features on native-frontends/Cargo.toml, add npm audit on references/, fail closed on non-crates.io source= in parseCargoLock. (4) Medium (#303 F1 / #306 B4, supply-chain-policy.json:135-167): register python-structure-corpus.yml, native-frontend-corpus.yml, and lean-native.yml in rustToolchains/nodeRuntimes. (5) Medium (#409 D1, native-frontend-corpus.yml:191-201): validate 64-hex SHA and reject newlines before appending to GITHUB_ENV; Low (#409 D2, native_build.py:343): pass newline='\n'. (6) Low (#287 D1 / #318 C1): add --proto '=https' --tlsv1.2 --connect-timeout 15 --max-time 300 to curl; (#403 B3): add npm audit signatures --prefix aligned. Forward fix lands on Stack #458.
