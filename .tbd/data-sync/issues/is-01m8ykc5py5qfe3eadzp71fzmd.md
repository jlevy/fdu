---
type: is
id: is-01m8ykc5py5qfe3eadzp71fzmd
title: Qualify scanner performance against code-only and native frontend baselines
kind: task
status: in_progress
priority: 2
version: 25
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
parent_id: is-01m8q1w3b40gpyej8z0r9htgzd
child_order_hints:
  - is-01m8z2v6e25rznw0cfyvqk9naf
  - is-01m91hzsznydzs0zp1paytv6py
  - is-01m91j4y1ec0m12wzevj700dqz
  - is-01m91j4yf9w2yf1trcrmb5d6dk
  - is-01m91j4ywcz6djdjaj2rac8288
  - is-01m91j4z98vgkc0mc7x7dbjjay
  - is-01m91qp9dsk1b5pwh6fbcd0zpd
  - is-01m91qp9vz2tmrzh37rxtxr3mp
  - is-01m91rnvax70ad9eqy4h393psy
  - is-01m91wxzaebhhb18m6wv4vh1sa
  - is-01m920d575zk4cgajrgvqarmx4
  - is-01m924nzxf878fbw2rxkm4mm6a
  - is-01m93s9c4k9w9ktw0sfn322qqm
  - is-01m93xf369e6bj0qra6yhyem1c
hold: null
hold_until: null
created_at: 2026-12-03T18:41:24.701Z
updated_at: 2026-12-05T20:13:58.343Z
started_at: 2026-12-04T20:59:50.374Z
---
Measure each language on the same pinned bytes and projected work. Compare FDU lexer and scanner stage CPU, throughput, allocations, memory and storage to code-only and a comparable native frontend. Use the standard paired FDU performance loop, register comparable measurements and margins first, and publish positive, negative and inconclusive evidence. Keep the +3% unrequested-path gate separate from provisional 2x cold code-only CPU and the comparable-frontend screen. Report warm-cache reuse, edit and rewrite costs, and protective limits. Start with Python and extend as each scanner becomes runnable.

## Notes

PR #374 (e3abbb66) extends the guided parity stack with the reusable per-language benchmark matrix, hosted Lean header smoke, and adapter and graph-validator timing commands. Python, JavaScript, TypeScript and Rust pilots completed on the pinned original cohorts with exact output checks. Lean native replay and whole-worktree checks are pending hosted CI. Baseline FDU 0.7.0 summary and code CLI runs on three frozen cohorts and structural vs graph integrity validation on the retained JS output are recorded separately. The public graph end-to-end, warm-cache/edit behavior, and controlled non-regression gates remain open. Keep each run’s identity, resource scope and raw pairs with the performance evidence.

Benchmark layer at a0d230fa on PR #374. Astra Review A signed off on the resolved scope, CPU, provenance and marker issues. Hosted single-thread Lean smoke is run 47427760883. Local 12 graph integrity tests passed. Installed FDU CLI, Rust adapter, Python, JavaScript, TypeScript and graph validation pilots are retained. Repeat on a controlled host at the exact production graph build when that request is available.

PR #374 now ec2f0e4b, with benchmark source unchanged since reviewed a0d230fa. Raw pilot receipts and observed tool/argv provenance are committed and linked. Astra Reviews A and B are posted and all findings are resolved. Native Lean single-thread smoke 47428556161 and required CI are queued on this exact head. Python, JavaScript and TypeScript parity drafts #371–#373 passed all 23 hosted checks each. The lower-layer TypeScript grammar difference remains separately tracked in fdu-g3fy.

Hosted Lean run 47428556161 at ec2f0e4b passed, including single-thread smoke, 508 pinned files and 2,782 exact imports. GitHub merge-build commit 471683f1 has ec2f0e4b as its second parent. Archive 15893710731 verified; raw receipt and exact run provenance committed to #374. Median of two shared-runner pairs was 116.3 ms for the full-source FDU classifier adapter and 920.4 ms for the official Lean header command including startup and syntax-tree JSON. The atomic manifest audit repair is now #374 at 5befaca8 and passed locally. Exact-host retest is 47434138877; controlled selected-graph and production ordinary-request performance remain open.

Exact Lean hosted rerun 47434138877 at 5befaca8 passed with 508 sources and 2,782 exact header records. Artifact 15895093783 verified. Draft #379 now runs qualification-bound timing smokes for four additional languages and retains new paired measurements. Track SWC Next at fdu-4v6u, controlled old/new at fdu-ey84, Rust parser-core at fdu-hio8 and equivalent graph validators at fdu-5yww. Production graph performance follows public parity fdu-23kl.

At stack head c61e51ce, verified all seven archive-bound timing receipts from hosted run 47444409152, artifact 15900815096. Two-pair adapter medians in ms: Python Ruff/CPython FDU 74.1/1628.4 and Metabrowser 100.1/1911.0; JavaScript Oxc/TypeScript 259.7/2078.1; TypeScript Oxc/TypeScript 78.2/436.2; Rust Syn/rust-analyzer with rustfmt and full-tree transport 1506.4/16371.2. Separate Lean 47434138877 adapter pair medians 96.0/758.6 over 508 originals. The pinned workloads have exact records and executable smoke replays. Treat shared hosts and unequal work boundaries as adapter engineering evidence. Compare independently qualified stage-equivalent native tools before setting a speed target. Register separate syntax-only, exact projection, and complete command cells. Record wall, CPU, throughput, memory and raw paired trials. Recheck ordinary-request overhead against the +3% guard separately.

Performance-loop integration: register public cold graph, warm reuse, one-edit and streamed export in the existing realtree measure registry and bench probe when production routes exist. Reuse the verified source/answer binding, ordinary aggregate-summary and content jobs, paired invalid-sample logic and experiment artifact generator. Preserve raw pair and tool provenance for all five equivalent native comparison stages. Adapt the qualified parser and validator receipts into experiment evidence through a typed validation boundary. Do not copy shared-runner medians into the controlled performance ledger. Verify make perf-record, perf-ledger, and perf-report accept and regenerate the evidence.

Final #386 head f4a49020 passes all 23 hosted checks and scope/lock audits. Exact native run 47455456506 artifact 15905940350: verified archive, build parent and matching source/executable/full Oxc qualification digests. Shared runner parser ns summed over same preloaded bytes and two alternating raw pairs per language. JS 538 files 15,260,935 bytes medians Oxc/SWC 84.580/70.131 ms parse and 84.759/71.298 through drop; TS 391 files 4,755,522 bytes Oxc/SWC 18.662/12.298 and 18.697/12.326 ms. Raw pairs and process RSS are saved in swc-native-parser-pair-provenance.json. Scope is exact-input parser timing, with full SWC entity projection, controlled host and end-to-end graph gates outstanding.
