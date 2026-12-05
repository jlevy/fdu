---
type: is
id: is-01m91j4y1ec0m12wzevj700dqz
title: Qualify SWC Next as an independent JavaScript and TypeScript speed challenger
kind: task
status: in_progress
priority: 1
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
child_order_hints:
  - is-01m91xd1vsedb10w6ases78tna
hold: null
hold_until: null
created_at: 2026-12-04T22:17:42.181Z
updated_at: 2026-12-05T01:34:22.584Z
started_at: 2026-12-04T22:40:47.223Z
---
Use the SWC Next 0.7.0 upstream speed result as a reason to test on FDU originals, not as FDU evidence. Pin a reviewed version outside the engine. Qualify separate JS/JSX and TS/TSX/declaration cohorts against exact name, kind, ordered UTF-8 range, owner, and refusal records before timing. Separate native AST lifetime, lazy Node decoding, admission, and output projections. Compare against the exact Oxc data and preserve raw pairs.

## Notes

Reviewed candidate pin: SWC Next v0.7.0, released 2026-11-16, source commit f34d2b07073935432d68ffc04b066c39fc4f2196. The November 17 Oxc sweep is commit 9dc757153c416f39b6350ce68b44a0f26bcee287. It pins allocator, AST and parser at 0.7.0, with swc_next_ecma_parser checksum 626309b3c4f6147ff57ce04b3965013283eef35475769b2e865b3f9a9b90febb. Try the separate benchmark workspace first using the public Parser and AST traversal; production has no dependency on this comparison. Match toolchain, allocator, dialects, AST destruction and output timing boundary. Qualify the complete named entity records through the same worker protocol independently of the in-process parser-only timer. The direct pin clears the 14-day cool-off; the complete lock, provenance checks and executable benchmark remain open.

Verified package provenance at the exact published SWC Next 0.7.0 archive revision 719aedcf069a4ed4b29caae862c38b4600aa8f6b. The upstream release tag f34d2b07 refers to a distinct commit. The lock adds five swc_next crates at 0.7.0 and bumpalo 3.20.4. Use the standalone native-frontends workspace and its optional challenger mode. The implementation can stage parsing first and then equal ordered named entities across the same 538 JS/14,916 and 391 TS/2,260 originals. Separate parsing, allocator/AST drop and extraction on preloaded bytes. Keep actual dialect and source mode equal. Target separate pinned JSX, TSX and declaration strata and propagate any refused input into the receipt. The upstream timing recipe has differing flags and supplies motivation only. Audit the isolated lock with its own cargo-deny invocation in addition to make supply-chain.

Opened focused draft #386. Both parsers accept each file before recording paired parse and parse-through-drop samples, use identical preloaded bytes and explicit dialect and source modes, and report executable and corpus checksums. Hosted smoke is split by JavaScript and TypeScript. Initial exact audit exposed hashbrown optional default edges. Fixed by pinning foldhash 0.2.0 (Zlib, existing allowed license) and adding equivalent/foldhash edges, matching upstream Cargo resolution. Local make supply-chain passes on 195 Cargo packages. Repaired head 6c86fbb6, exact native audit/build/smoke run 47455103020, regular CI 47455102950. No comparative speed claim before receiving exact raw pairs, and no worker/entity performance claim until equal independent output and refusal scope are established.

Second hosted attempt verified Cargo had no lock changes, then the newly added broad audit rejected the pre-existing private probe manifest without a license and existing Ruff Unicode-DFS-2016. At f4a49020 the probe declares its existing MIT license; isolate Cargo audit to --no-default-features --features swc-next-benchmark while using the existing FDU license policy. Native Clippy, tests and release-mode build keep all probe build features. Exact native run 47455456506 and general CI 47455456368. Prior benchmark timing pilot host remains shared-runner only.

Final #386 head f4a49020 passes all 23 hosted checks and scope/lock audits. Exact native run 47455456506 artifact 15905940350: verified archive, build parent and matching source/executable/full Oxc qualification digests. Shared runner parser ns summed over same preloaded bytes and two alternating raw pairs per language. JS 538 files 15,260,935 bytes medians Oxc/SWC 84.580/70.131 ms parse and 84.759/71.298 through drop; TS 391 files 4,755,522 bytes Oxc/SWC 18.662/12.298 and 18.697/12.326 ms. Raw pairs and process RSS are saved in swc-native-parser-pair-provenance.json. Scope is exact-input parser timing, with full SWC entity projection, controlled host and end-to-end graph gates outstanding.
