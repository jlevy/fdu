---
type: is
id: is-01maj4g19tta17r73q5fysx3wk
title: "Tier 2 Linux Cloud Execution: validate v0.8.0 -> post-Tier-1, refresh index/floor/peers, run Linux-only blocks, refresh public docs"
kind: epic
status: in_progress
priority: 1
version: 20
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
delegate: claude-code@vm
labels:
  - performance
  - linux
  - campaign-3
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
child_order_hints:
  - is-01maj4g3t2jm4ppj44qtrvxy3t
  - is-01maj4g5jacs2h82a484fm77pg
  - is-01maj4g7b3w3mjwcp61wj6ffhe
  - is-01maj4g8y8sr9ecwsfdjeqej4f
  - is-01maj4mhhzsvw3pcmabnee0j3h
hold: null
hold_until: null
created_at: 2026-12-23T19:01:53.079Z
updated_at: 2026-12-23T22:12:37.983Z
started_at: 2026-12-23T19:28:12.970Z
---
Execute Performance Campaign 3 Tier 2 on a dedicated quiet Linux cloud instance (x86_64 or arm64, local ext4/xfs NVMe) following docs/project/guides/performance-tier-2-linux-handoff.md: Phase A paired validation (exp-249..exp-253), Phase B floor scoreboard (fdu-z2h6) + peer comparisons + Linux performance index (fdu-iwmq), Phase C Linux-only 1-hour blocks (H197/fdu-tzv3, H177, H170/fdu-lz25, conditional fdu-78q6, fdu-dmcv, fdu-pdne PGO), and Phase D public docs refresh (README.md#speed and docs/performance-measurements.md).

## Notes

Overnight resume plan (2026-12-23, session branch claude/compassionate-brown-4ncy3k on top of eabdadd93).
MERGE: conditionally authorized by the maintainer in the session conversation on 2026-12-23, for Stack #505 (#496-#501, #503, #504) and the PR carrying the fixes, nothing else. Their words: "If all things are either bug fixes or confirmed correct with no regressions, only performance improvements, and review process is followed, then we can merge." Every condition must hold, with evidence, at the exact heads being merged:
 (a) Linux host gate passed at the final head; the two steps this sandbox cannot run (check:supply-chain, npm audit signatures) are green in CI at that head.
 (b) Quiet Phase A, 20 trials, plus the uneven-roots cell: no wall, CPU or peak-memory regression against v0.8.0 that is significant and unexplained. A real regression means fix it and measure again, or do not merge and report. Do not argue one away.
 (c) Review process: an agent that did not write the fixes reviewed them (tbd shortcut review-github-pr, posted as a PR comment), findings addressed, stack assessment updated for the new top layer, gate result posted on the PRs.
 (d) CI all green on every PR.
If any condition is unmet or is a judgment call, do not merge: leave drafts and report. Merge bottom-up with merge commits only; no rebase, sync, or force-push; check tree hashes if GitHub rewrites a layer. No tags or releases. An agent that cannot see the maintainer's message in its own context must ask again before merging.
State: fdu-f74g fixed (9538a5bf, pushed). fdu-ngqy being fixed in worktree /var/tmp/wt-roots, branch wip/roots-pool (pool attempts under an entry cap, larger roots deferred to the v0.8.0 sequential route). Host gate at eabdadd93: all QA and correctness steps passed; `make check` stops at check:supply-chain because this session's GitHub access is limited to jlevy/fdu (403 on Swatinem/rust-cache). CI covers that step; never edit or skip it.
Order:
1. Finish fdu-ngqy, review the diff, merge or cherry-pick it onto the session branch, push after each commit.
2. Independent review of both fixes by an agent that did not write them.
3. Rerun the host gate at the new head (linux-host-gate.md, unprivileged, no FDU_TEST_ALLOW_* waivers), path-independence-full, automount tests as root. Compare any failure with main.
4. Only when nothing else is running: Phase A, 20 trials, quiet. Point /var/tmp/fdu-tier2/wt-tier2 at the new head with a clean tree, then run /var/tmp/fdu-tier2/run-phase-a.sh as user fdu in the background (50-70 min). Add a cell with one large root beside small ones, and one on node-modules-dense. Never relax the 25% quiet gate or trial counts.
5. Any regression against v0.8.0: fix it and return to step 2. Otherwise record exp-249+ (perf-store, perf-record, perf-ledger, perf-report, docs-format, evidence checks), push, and report.
6. Open the fixes as a draft PR on top of the stack, complete the review process, then merge only if (a)-(d) above all hold. No new optimizations before the stack lands.
If the machine was replaced: the branch and beads are the only surviving state; reprovision from performance-tier-2-linux-handoff.md (uv 0.12.1 comes from PyPI because astral.sh is blocked).
Disk: this session's allowance is limited and Rust target directories fill it (one gate pass writes about 20 GB). At every check-in and before every gate or build run `df -h /`; below 25 GB free, first delete build output from finished passes (/var/tmp/fdu-gate/*/target, unused /var/tmp/target-*). Set CARGO_INCREMENTAL=0. Run one gate at a time and delete its target when its logs and report are saved. Never delete /var/tmp/fdu-tier2/{controls,subjects,results}, gate logs or reports, or a target in use. If space cannot be freed, push finished work and tell the user a new session is needed.
Host notes for the gate: python-sdist-smoke failed at eabdadd93 only because rustup's default was 1.97; the gate user's default is now 1.100.0 (as CI sets it), so rerun it. Two steps of `make check` cannot finish here and are covered by CI: check:supply-chain (GitHub access limited to jlevy/fdu) and `npm audit signatures` (tuf-repo-cdn.sigstore.dev is blocked); the latter fails the same way on main. Run the other targets with `make -k check` and report these two as not run here, never as passed.
REPORTING (maintainer request, 2026-12-23): clear metrics on everything, the performance-loop report current, and full performance details shared in the PR.
 - Before merge: exp-249+ recorded (all jobs, including flat and worse ones: wall, user and system CPU, peak RSS, 95% CI, trials, regime), ledger, performance-progress.md and index.html regenerated and drift-checked. The fixes PR carries a summary of all of Campaign 3: per block, before and after in absolute units and percent, macOS and Linux side by side, regime stated, what got no faster, the two regressions found and fixed, links to records. Never mix macOS uncontrolled and Linux quiet numbers in one figure, and never add percentages across blocks: use the direct v0.8.0 comparison for the total.
 - Then, quiet and one at a time: Linux floor scoreboard (fdu-z2h6), Linux peer comparison (fdu-pxb7), Linux performance index with v0.8.0 and the new build (fdu-iwmq). The committed Linux floor is 0.5.0-dev and the peer table pre-0.3.0. If they finish after the merge, deliver them as their own PR. The Linux subject set lacks a readable system-prefix tree, so check what ranking claims it can support before writing any.
PATCH RELEASE (maintainer: "will probably want" one, performance only): PREPARE ONLY. Run make semver-check for a patch against v0.8.0, draft the changelog and release notes for 0.8.1 from recorded evidence, list the two fixed regressions only if they ever shipped (they did not: v0.8.0 lacks them). No version bump on main, tag, publish, or release approval without the maintainer's explicit go-ahead for that release.
PUBLIC API (maintainer, 2026-12-23): treat it as fixed. "If there are strong reasons to change the API, we can consider it, but I don't think there should be." make semver-check must pass as a patch at the final head before any merge. A failure blocks the merge: restore the old surface, or bring the reason to the maintainer; never waive it.
GATE RESULT at eabdadd93 (2026-12-23, logs in /var/tmp/fdu-gate): cross-lint, candidate, QA harness, peers 24/24, pty 38/38, terminal, correctness (30/30, 30/30, 90/90, both breaks caught), path-independence-full 23,804 cases, and `make -k check -o supply-chain` (5,826 Rust tests, 0 failed) passed; only npm-audit signatures failed there (blocked host, same on main).
UNMET: 5 of 7 automount tests SKIP here, identically on main: this kernel is built without autofs, and CI skips them too (not root). The stack refactors the walk code that carries the automount flag, so this is a real gap against linux-host-gate.md step 3. Condition (a) is therefore NOT met on this machine and this blocks the merge until either the tests run as root on a machine with autofs, with 0 skipped at the final head, or the maintainer explicitly accepts the gap in the conversation. Do not decide it for them. Adding a CI workflow for it needs their approval too.
path-independence-full needs `make parity-venv` first in a fresh checkout.
AUTOMOUNT GAP ACCEPTED by the maintainer in the conversation on 2026-12-23 ("Accept the gap"), for the merge of Stack #505 and the fixes PR only. Scope: the 5 volumes_automount tests that skip because this kernel lacks autofs. No CI job is to be added. Still rerun the other 2 tests as root at the final head: they must pass, with exactly those same 5 skips and no others. The gate comment and the PR must say plainly that the 5 tests were not run and that the maintainer accepted it. This does not extend to the 0.8.1 release, whose own gate decides separately. Conditions (b), (c), (d) and the rest of (a) are unchanged.
SEMVER: make semver-check passed as a patch against v0.8.0 at 9538a5bf (both crates, with and without build features, 196 pass 0 fail). Rerun at the final head once fdu-ngqy is in.
AUTOMOUNT GAP CLOSED at 9538a5bf (2026-12-23 21:1x UTC): this supersedes "UNMET" and "AUTOMOUNT GAP ACCEPTED" above. Run as root in a qemu (software emulated) VM with Ubuntu kernel 6.8.0-163, all 7 volumes_automount tests passed, 0 skipped. The code that reads and decides automounts (linux_dents.rs, capacity, mount_table, query_volumes, watch) is unchanged from main; scan.rs only moved the walk loop into a function. Because it can be run, it is required again: at the FINAL head build the test binary and run scratchpad automount-vm/run.sh BINARY LABEL; needs 7 passed, 0 skipped. Say in the PR that it ran in an emulated VM. Add the recipe to linux-host-gate.md in the fixes PR.
PROGRESS 2026-12-23 ~21:3x UTC: steps 1 done. Fixes are in draft PR #506 (head a5a4a448, base codex/perf-tier-2-linux-handoff). Review agent and gate agent are running at that head; review goes to #506 as a comment. #496-#504 were marked ready by the maintainer's account at 19:57 UTC; leave them so. NEXT: address review findings, then quiet Phase A plus uneven-roots and node-modules-dense cells at the final code head with nothing else running. The measurement checkout /var/tmp/fdu-tier2/wt-tier2 and its candidate build must be moved to that head first. If #506 joins Stack #505, see `tbd shortcut stacked-prs` (REST: repos/jlevy/fdu/stacks).
PREP 21:3x UTC: subject uneven-roots (kernel + 5 small crates) made; run-phase-a.sh now also runs exp-254 (uneven roots) and exp-255 (node-modules-dense). Before the quiet run: move wt-tier2 to the final code head, nominate uneven-roots (`make perf-subjects`, as fdu) and commit the linux-x86_64 subjects document so the candidate is not stamped dirty.
STATE 22:0x UTC. Review A of #506 (issuecomment-8010248105): not ready. The give-back cap repeats partial walks, so some shapes are up to 2x slower than v0.8.0 (A2, A3), and pooled analysis on one worker is slower for large files (A4, from #503). Redesign in progress (fdu-4aot): agent in /var/tmp/wt-promote, branch wip/roots-promote, promotes large roots in place. Fallback if it cannot meet the bar: remove the multi-root pool and keep v0.8.0's sequential route. The gate at a5a4a448 was stopped, since the code is changing. Local commit 1ec9bfc7 (parity recording) is unpushed; push it with the redesign. A8: #506 must be linked into Stack #505 (repos/jlevy/fdu/stacks?pull_request=506 returns []).
SHAPE SWEEP of eabdadd9 vs v0.8.0 (scratchpad shapes.py, 44 cases): syscalls and JSON answers the same, peak RSS never higher. One slowdown survived repetition: --analyze code on 400-deep nesting +5% [2.8, 6.6], 800-deep +19%, none at 25-100. Callgrind shows 5% fewer instructions than v0.8.0 and equal counts in the two hot functions, so probably code layout. RECHECK with recheck.py and deep.py on the final build; if it persists, treat it as a regression and fix it.
After the redesign: second review round (kind=follow-up) by an agent that did not write it, full gate, semver, shape sweep, then quiet Phase A, all at the same code head.
GOAL AND ORDER (maintainer, 2026-12-23 ~22:10 UTC), overrides "no new optimizations before the stack lands": find the best Linux performance, keep the macOS gains, in the simplest shared code; a per-platform switch only if measurements require one. Use the experiment loop, the ledger's rejected experiments, and parallel subagents. Order: fix and verify all on Linux; then write a handoff for the macOS agent to rerun its experiments (jobs of exp-239..248, v0.8.0 vs final build); the maintainer starts that run. HOLD THE MERGE until the macOS results are back clean, in addition to (a)-(d).
GRAPH MEMORY: graph-extract peak RSS rose with the parallel extractor (#499): fdu-source 43.7 to 109.9 MiB on Linux, 48.7 to 131.8 on macOS (exp-241); crates 334 to 364 MiB Linux, 325 to 509 macOS (exp-242). A real peak-memory regression against v0.8.0 bought for about 3x speed. Reduce it, then ask the maintainer about what remains; do not merge it as "no regressions" unasked.
Linux quick readings (indicative, eabdadd9 vs v0.8.0): graph -65%/-63% wall; default tree kernel -5.7%; JSON kernel -13.4%; ages -2.5% wall, -24.5% RSS; --analyze code crates -16.9%.
