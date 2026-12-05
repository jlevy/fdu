---
type: is
id: is-01m8yffq6bcn9zf4r887f21j6m
title: Measure empty-sink noninferiority on ordinary scans
kind: task
status: in_progress
priority: 2
version: 23
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8x2g7xndnecanw9j1yazjq7
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
parent_id: is-01m8x2g7xndnecanw9j1yazjq7
child_order_hints:
  - is-01m90xqr8pqzxwz6ee2ftj2efy
hold: null
hold_until: null
created_at: 2026-12-03T17:33:26.602Z
updated_at: 2026-12-05T01:17:17.539Z
started_at: 2026-12-03T17:39:19.685Z
---
Pre-register quiet bare-metal macOS measurements before any timing. Control is the exact parent of the isolated lexer-machine diff, excluding independent source deltas; freeze candidate and both build hashes before sampling. Export tracked files from FDU commit 6973c3e4c8545b05bee536f44f5ba91fd32bd595 to a fixed real source tree, fingerprint it before and after, and keep probes and results outside it. Run 20 paired interleaved trials per job for default-tree-first, default-tree, code-sloc, code-sloc-cache-hit, text-prose, markdown-prose and all-units-cache-hit under warm-steady OS page cache. Require exact answers and wall-time paired 95% upper bound at most +3% for every job. Preserve inconclusive or invalid results and take a separate registered round if needed. Record counters, host regime, toolchain and durable evidence using the existing performance ledger process. Never time alongside builds.

## Notes

Preregistered corpus fdu-6973c3e4 has 1307 files, 226 directories, 42944094 bytes, engine digest 5ad17797cf38a5ce26bf772eaa01c452cd190a0d50ec7ffd0e8bf90f0ada454c and baseline JSON SHA-256 82577f6f529428feb9483650d1d758ff4bbda2b3f037fb845e6e6ae84b56b16d. Before taking any samples, built immutable release probes with rustc 1.100.0 aarch64-apple-darwin: control 6973c3e4 at SHA-256 27b8d9bbe0f1463d2414a03797725b5f22d9896ea35c02ec366c913d439f9221 and candidate #269 6de5a87e at SHA-256 a773297352de9d465affe62140c3a4f3edc4b25d26a62b33fc54e060ed25d789. Claim-grade manifest f4008c269561876a647458f844005faf50558c988b0d4ad557bbcd146cbb456f captures clean pins/lockfile/build argument and AC, normal thermal, solid-state APFS. Only the lexer Rust diff affects the probes. Both builds have completed before sampling.

First held-out quiet-host attempt refused before any timed samples: 47.7% CPU busy against the 25% preflight limit. No claimed performance result. Both immutable release binaries and the claim-grade manifest are available for a quiet retry; #269 was subsequently merged forward with no Rust diff change.

Full local make check on ba3fd283 completed. Before retrying, a second host check still showed 89.75% CPU busy in a steady top interval and another active Make job. Both exceed the conditions for starting the quiet cell; no timed samples were taken. Probe pins and accepted timing threshold are unchanged.

After the full local make check passed at 9a1e8795, the two steady host intervals still showed 52.81% and 38.55% CPU busy, above the 25% preflight limit, with backup and background build activity. AC power and no thermal warning were observed. No timed samples were taken in this preflight. The same registered binaries and corpus are available for a quiet retry.

After the exact-pin local build was stopped for the reproducible scratch storage stalls in fdu-at80, a fresh bare-metal preflight reported 32.17% and 32.41% busy in steady intervals, with backupd active. The 25% threshold was exceeded. No FDU performance samples were taken and the registered probes, corpus and acceptance criterion still apply.

A fresh preflight after the focused local compiler was stopped showed steady intervals of 38.09% and 19.62% CPU busy, with the first displayed sample at 23.05%. The steady interval above 25% and the recurring scratch stall precluded quiet measurement. No performance samples taken.

After the native smoke probes drained, a second preflight was still above the 25% threshold in both steady intervals (64.65% and 56.73% CPU busy). No FDU timing samples were taken. Current delivery comparison is tracked separately under fdu-i15j.

Quiet-host retry on December 3 began after steady intervals of 18.74% and 20.37% CPU busy, on AC without a thermal warning. The registered control and candidate were unchanged. The first job reported 6 warm-ups and 39 timed observations, 16 invalidated by pre- or post-sample host CPU pressure over 25%. The timing acceptance rejects any such invalidation, so the run was stopped in the final sample of the first cell. No eligible experiment or speed verdict was produced. Raw terminal output is preserved in the current task scratch record empty-sink-quiet-run-dec03.log. Both checked-out probe branches were restored unchanged. Rerun the preregistered cell on a consistently quiet host.

The next session checked the host after the earlier attempt. Steady intervals remained above the registered 25% threshold: approximately 28%, 38%, then 47%, 39%, and 55% across two preflights. The walks were not sampled again. The frozen artifacts remain available for a retry.

Final retry this session: four steady external preflight samples were 18.32%, 18.70%, 16.37%, and 17.80% busy. The registered harness refused to begin timed samples because its own start check then measured 50.2% busy against the 25% ceiling. Both checkouts restored to their original branches. The frozen probes and corpus remain ready; this session has no qualifying timing result.

Follow-up used the harness's own Mach CPU sampler rather than top. The first sets had samples above 25%, including 36.49% and 35.98%. The frozen timing cell did not start. This leaves the isolated timing protocol and its previously registered probes unchanged.

The registry and scanner fixtures left enough room to try the unchanged held-out plan again after all local release builds finished. The harness admitted the cell initially. CPU occupancy exceeded 25% in two warmups and all four timed samples collected, so the run was stopped as invalid. Preserved the sample log and kept the original immutable probes. Interrupting the runner interrupted checkout restoration as well; both indices and worktrees matched their original destination trees exactly and were reattached cleanly without resets.

After the parallel Python, Lean, Rust and JS/TS builds finished, a separate agent used the exact frozen harness sampler while only hosted CI and read-only reviews were active. Eight steady CPU busy readings were 37.26%, 26.68%, 22.80%, 25.15%, 20.38%, 20.93%, 25.90%, and 22.66%. Four exceeded the established 25% ceiling. No timed cell or checkout detachment was attempted. The registered binaries remain pinned.

The registered 2026-12-04T15:50:46Z cell executed all seven jobs (42 warmups and 280 timed samples) and exited 2. The measured engine digest was c832fc0915c9d573a17a15461b0d2c09c246481ac1919c60c38d90acda364f1f at both boundaries, different from the immutable preregistered digest. The corpus itself still matches all 1,307 Git archive file payloads exactly, with no added or missing paths. Every aggregate fingerprint field other than engine digest and its components matched the registration. The digest includes per-entry change times, inode and device identities. The historical aggregate cannot identify the particular entry attribute that changed. All 280 timed observations are invalid, with additional CPU budget failures on 10 before and 11 after checks. The raw terminal log and harness JSON/Markdown are retained as run-isolated-empty-sink-20261204T155046Z in the overnight evidence. Preserve this rejected cell. A new registered cell requires a fresh frozen metadata fingerprint of byte-verified source and an independently quiet run using the same exact binaries, jobs, paired sample count, and +3% criterion.

Separate preregistration isolated-empty-sink-reregistered-20261204T1621Z uses the same byte-verified corpus and frozen probes, with re-registered actual metadata baseline SHA 112e3b7688bb8f54bcf20b6aee61ec04fdcc945a19a04eddb5033c066950111d. It executed all 322 invocations from 16:27:28Z and exited 3. Metadata matched before and after, with no tree drift or mutation. The quiet-host CPU limit invalidated 81 of 280 timed observations across all seven jobs. No speed verdict. Both full raw runs are durably preserved. The new recorder handles a blocked experiment with no valid metrics, and ledger artifacts are in progress.

Third full held-out cell started 17:05:21Z against the same registered metadata and immutable probes. It executed all 322 observations, with no baseline drift or mutation. CPU occupancy exceeded 25% on 26 of 280 timed samples and the harness exited 3. The original JSON, Markdown and terminal log are retained under run-isolated-empty-sink-reregistered-20261204T1621Z-at-170521Z. No timing claim.

New read-only preflight verified both immutable release probes and all 1,307 files against the original Git archive, with zero byte, missing or extra-path differences. The APFS engine metadata fingerprint changed again (770d9279 versus exp-236 c832fc09) and the previous host fingerprint does not match. Fresh claim-grade provenance also refused battery power. Four consecutive harness CPU samples were 49.50%, 49.04%, 45.36% and 35.40%, above 25%. No FDU timings were collected. Reregister the byte-verified corpus metadata and host provenance on AC once sustained quiet conditions pass. Preserve exp-234–236 as rejected attempts. Exact current delivery still requires distinct fdu-i15j artifacts.
