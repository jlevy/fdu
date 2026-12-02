---
type: is
id: is-01m4ppd9j28xdn96t9pw9ngeve
title: Explain live Library peer discrepancies on macOS (post-0.5.0)
kind: bug
status: in_progress
priority: 2
version: 10
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m4pfhrrvbd19h3wwrqte3zan
hold: null
hold_until: null
created_at: 2026-10-11T23:57:44.386Z
updated_at: 2026-12-02T06:54:39.359Z
started_at: 2026-10-11T23:58:18.320Z
---
The required five-tree macOS peer pass at candidate d0862487 passed the repository, Rust toolchains, Applications, and Linux source tree, but failed four checks on the live home Library. GNU du -l was about 5.9 MiB higher than bracketed fdu allocated readings, localized to Application Support (6,205,440 unexplained bytes at the top level); BSD du had a smaller allocated discrepancy; one fdu reading reported Interrupted. The tree was about 68.9 GiB allocated and 144.9 GiB apparent with 511 denied or unstatted entries. Preserve raw private readings and investigate live churn versus a counting bug. Do not claim peer QA passed or tag while unexplained. All 15 narrower automated stability stages had passed beforehand.

## Notes

Both required five-tree runs failed on the live Library; four quieter trees had all 52 readings exact both times. First run GNU du allocated/top-level 6,205,440-byte discrepancy and small BSD difference cleared on the second; two focused Application Support brackets also did not reproduce a stable bias. The second run instead had pdu apparent 29,232 bytes above the following fdu reading after measured directory/symlink correction. Both runs had one Interrupted on an otherwise refused path. Four alternating reads each of published 0.4.0 and candidate 0.5.0 then reproduced Interrupted in published 0.4.0; that exact path was permission denied in all seven other reads. This demonstrates the transient diagnostic predates 0.5.0, but does not explain the peer size discrepancy or prove the original interrupted path identity (the earlier helper retained only path sets). All raw paths remain private; no thresholds changed. PR #197 merged at 33a3a890, identical tested tree, with this tag blocker explicit. Release evidence documentation and non-publishing rehearsal are underway.

2026-10-12 bounded metadata diagnostic: preserved two incomplete full-inventory attempts (first phase timed out at 123.8 s and 181.1 s; neither reached its peer readings), then completed one correction-only Library experiment in 76.1 s using the verified current native binary with cache off. Order: directory/symlink inventory, fdu, pdu apparent, fdu, inventory. The pdu total was 155,670,462,753 B; fdu apparent readings were 155,640,904,953 and 155,640,925,321 B. Corrections were 29,547,802 and 29,548,090 B. Thus corrected pdu was inside both endpoint brackets (residuals +9,998/-10,370 with the earlier correction, +9,710/-10,658 with the later one). The old +29,232 B excess did not reproduce. Exactly four directories changed their correction sizes by +96, +128, +32 and +32 B, totaling +288 B; symlink totals were unchanged. This is insufficient to explain the historical discrepancy.

Error attribution from saved private identities: pdu reported 510 permission failures and one Interrupted; all 507 correction-inventory error paths were in pdu's 511-path set. The exact Interrupted path was permission denied (OS error 1) in both inventories and both detailed fdu error lists. All 64 detailed fdu paths appeared in pdu's error set, but 447 omitted fdu details prevent a full path-set comparison. Regular files were not inventoried in the completed run and live snapshots are not atomic, so this does not prove intervening churn or an engine counting defect. Historical aggregates lack contemporaneous per-path metadata needed for exact attribution. Evidence: durable private library-churn-diagnostic-disposition.json and library-churn-pdu-corrections-01; partial attempts and original scripts retained. No source changes, builds, tolerance changes, or further scans. Gate stays open. Next useful work is one scheduled, bounded per-path metadata capture on the implicated subtree when a residual reproduces, followed by exact identity/error reconciliation; a clean retry alone cannot close this issue.


2026-10-13 maintainer disposition (given in the Claude Code session finishing the 0.5.0 release): accepted as live-tree churn for 0.5.0 and not a tag blocker. Basis: four quieter trees agreed on all 52 readings in both five-subject runs; the Library is a live, permission-limited tree whose discrepancies moved between runs (GNU/BSD allocated in the first, pdu apparent +29,232 B in the repeat) and did not reproduce under focused brackets; the recurring Interrupted symptom also occurs on published 0.4.0. Retitled and lowered to P2: it stays open as a post-release macOS investigation of the residual. No thresholds or code were changed.


The parent of this bead is:
---
type: is
id: is-01m4pfhrrvbd19h3wwrqte3zan
title: Prepare the 0.5.0 release identity, notes, demo, and stability evidence
kind: task
status: closed
priority: PNaN
version: 21
delegate: claude-code@spud10
labels: []
dependencies: []
child_order_hints:
  - is-01m4pgz5p91v6x7v1yx3eafq0j
  - is-01m4phmzw6t4vc86hpgmkspfef
  - is-01m4ppd9j28xdn96t9pw9ngeve
  - is-01m4ps2pk8vt2j5kqhvrtnazec
  - is-01m4pszg95306272ng2aq96vjy
  - is-01m4q9ea978cq5yqvswrpksbyc
  - is-01m4qd8phf7xrm86zsnymre3ft
  - is-01m4swms8xg4h4r2x9trvgptkq
  - is-01m4t5mgqyj857ap8je2mzsbss
  - is-01m4t5r6f12yjxnpyq8nd7chy5
hold: null
hold_until: null
created_at: 2026-10-11T21:57:50.991Z
updated_at: 2026-10-14T01:24:20.407Z
started_at: 2026-10-11T21:58:48.661Z
closed_at: 2026-10-14T01:24:20.406Z
close_reason: "fdu 0.5.0 released 2026-10-14 from 4a513b00 (tag v0.5.0): publishing run 38493673234 green, every registry identical (make release-published), make release-announced --cargo all ok; README rewrite merged in #202; records in PR #203"
resolution: null
duplicate_of: null
---
Follow the release checklist after merging stack #193. Prepare the version bump and changelog, update the approved demo asset declaration and GIF, document current Linux evidence without unsupported lead claims, run release stability and rehearsal, and stop before tagging or publishing pending explicit release authorization. Parent stabilization fdu-6uwu. Include fdu-eruq citation and fdu-8k4k claim qualification.

## Notes

Release preparation merged in #197 at 33a3a890, identical tree to d0862487 and rechecked 6117ae41. Preflight and release-body passed. Non-publishing rehearsal38187708393 passed; eight files downloaded and checksum-verified, all platform install smoke checks passed. Evidence and procedure records merged in #198 at 3d296c15, exactly the independently reviewed abcb4e29 tree; complete make check passed in1313s and all20 PR CI jobs passed. All20 merged-main CI jobs passed in38192001461. Earlier disk-full documentation gate is explicitly incomplete and superseded by this complete run. Correctness-runbook issue fdu-6iqp closed with merged evidence; review corrections fdu-uibg/fdu-53y2 closed. Tag remains blocked by fdu-wo7c live Library peer discrepancy, fdu-4arl Linux performance disposition, and human terminal-window QA. No tag or publishing dispatch.

2026-10-12: Corrected immediate-start 26.4s video and matching README GIF/declaration merged in PR #200 at 924007e477eab2ffc2ee9daaaa73fc0645751e92, tree identical to reviewed/gated a0f8796. Independent strong review B and review A found no issues; all20 PR checks passed. All local make check components passed across the disk-guarded run and exact preserved-binary terminal continuation; not an uninterrupted exit0. Demo tasks fdu-op78 and fdu-ztv6 closed. Previous untagged candidate33a3a890 retired with documented exact-commit release-cleanup --abandon; evidence preserved. Fresh final-candidate directory release-0.5.0-924007e4 under durable external release evidence. Preflight passed; body generated; non-publishing rehearsal38295552345 and main CI38295432083 running. Final stability preflight refused3.5GB free against12GB requirement; no waiver. Bounded Library diagnosis did not reproduce the historical29232B residual and attributed288B correction drift; fdu-wo7c remains unresolved. No quiet Linux host route available for fdu-4arl, and human/Windows terminal QA remains pending. No tag or publication.

Final update: rehearsal38295552345 completed successfully; all8 packages downloaded and checksum-verified, all platform smoke installs passed, publishing and announcement skipped. Main CI38295432083 passed all20 jobs. release/v0.5.0 names924007e477eab2ffc2ee9daaaa73fc0645751e92; v0.5.0 tag absent. Final readiness recorded under durable evidence/release-0.5.0-924007e4/readiness.json; prior candidate record preserved. Independent preparation complete; remaining stability disk capacity, fdu-wo7c, fdu-4arl, and human/Windows terminal gates are not waived. Heartbeat paused pending required host capacity and maintainer input.

2026-10-13 final documentation refinement: PR #201 merged at e6b8850b287785fbea38f2b89fed643b5846ef6f, tree identical to independently reviewed head 06f3fb4e. Complete local make check exited 0; all 20 PR checks and all 20 merged-main checks passed (main run 38359485996). All independent review findings resolved. Bead fdu-sbjn closed. No open fdu PRs remain; local checkout is clean main.

Previous untagged 924007e4 candidate retired with exact-commit lease; evidence preserved. New release directory release-0.5.0-e6b8850b has passing preflight, derived/inspected release body, and successful non-publishing rehearsal 38359873752. All eight files downloaded and checksum-verified; platform install and API compatibility checks passed; publication and announcement skipped. Exact rehearsed Mac arm64 wheel installed through uv as fdu 0.5.0, installed public-API smoke passed, existing .agents and .claude skills refreshed.

Cleanup removed three fully merged owned worktrees, obsolete fdu build/demo artifacts, and the completed validation target/cache after preserving its exact tested binary and complete evidence. Other-project cleanup was rejected by automatic approval review; an additional explicit authorization question is pending, and no such data was removed. Last physical free space was about 9.8 GiB (10.5 GB), below final stability's 12 GB floor. Final candidate stability preflight refused 9.6 GB at its observation; no override. Library fdu-wo7c, Linux performance fdu-4arl, and human/Windows terminal QA remain open. User has authorized end-to-end publication after gates, but no tag or registry publication occurred. Heartbeat remains paused. Final readiness is preserved under release-0.5.0-e6b8850b/readiness.json.

2026-10-13 final macOS completion: exact merged release candidate e6b8850b287785fbea38f2b89fed643b5846ef6f passed all 15 automated stability stages. Full make check, all five cross-lint targets, semver policy and local release rehearsal passed. Exact wheel from GitHub rehearsal 38359873752 installed; 49/49 CLI, 38/38 PTY, three terminal tests, full correctness/negative controls passed. All 65 peer readings on five trees explained: 52 exact, Library 13 within measured movement; no UNEXPLAINED. Original too-fast Linux source PTY preflight preserved; rerun on Applications passed. Executable/source/timed caches internal; shared Mac remained loaded, so no quiet final-candidate non-inferiority claim. All run-specific worktrees, targets, environments, fixtures and internal runtime removed; evidence remains in release-0.5.0-e6b8850b/stability. Closed fdu-fd5a. Release still blocked by fdu-4arl Linux disposition, historical fdu-wo7c disposition and human/Windows Phase 6. No tag or publication. Linux handoff requested; corrected media and self-doc changes already merged in PRs 200/201. Main CI 38359485996 passed all20; rehearsal all8artifact checks passed. Latest macOS full evidence is private local storage, not committed; Linux agent must not assume those absolute paths are accessible.

… [6 lines omitted]

0.7.0 candidate 6a0d9af2: all 39 real-tree readings matched on the checkout, Cargo registry sources, and Applications. The separate live Library pass exited 1 with three unexplained apparent-size comparisons (dust, pdu, dua) and one interrupted fdu read. Direct 0.6.0 and candidate reads returned partial status 2 with 64 detailed permission errors and 451 omitted details. In a focused alternation around the three peers, the comparison still marked all three unexplained with either version using the earlier counting corrections. The largest difference across paired fdu endpoints was 12,654 B. No interruption recurred in that focused follow-up. The full record and limitations are in fdu PR #248. Raw paths stay local. This confirms the same three residuals against both fdu versions in that focused comparison. Exact attribution on the live Library remains open.


The parent of this bead is:
---
type: is
id: is-01m4pfhrrvbd19h3wwrqte3zan
title: Prepare the 0.5.0 release identity, notes, demo, and stability evidence
kind: task
status: closed
priority: P1
version: 21
delegate: claude-code@spud10
labels: []
dependencies: []
child_order_hints:
  - is-01m4pgz5p91v6x7v1yx3eafq0j
  - is-01m4phmzw6t4vc86hpgmkspfef
  - is-01m4ppd9j28xdn96t9pw9ngeve
  - is-01m4ps2pk8vt2j5kqhvrtnazec
  - is-01m4pszg95306272ng2aq96vjy
  - is-01m4q9ea978cq5yqvswrpksbyc
  - is-01m4qd8phf7xrm86zsnymre3ft
  - is-01m4swms8xg4h4r2x9trvgptkq
  - is-01m4t5mgqyj857ap8je2mzsbss
  - is-01m4t5r6f12yjxnpyq8nd7chy5
hold: null
hold_until: null
created_at: 2026-10-11T21:57:50.991Z
updated_at: 2026-10-14T01:24:20.407Z
started_at: 2026-10-11T21:58:48.661Z
closed_at: 2026-10-14T01:24:20.406Z
close_reason: "fdu 0.5.0 released 2026-10-14 from 4a513b00 (tag v0.5.0): publishing run 38493673234 green, every registry identical (make release-published), make release-announced --cargo all ok; README rewrite merged in #202; records in PR #203"
resolution: null
duplicate_of: null
---
Follow the release checklist after merging stack #193. Prepare the version bump and changelog, update the approved demo asset declaration and GIF, document current Linux evidence without unsupported lead claims, run release stability and rehearsal, and stop before tagging or publishing pending explicit release authorization. Parent stabilization fdu-6uwu. Include fdu-eruq citation and fdu-8k4k claim qualification.

## Notes

Release preparation merged in #197 at 33a3a890, identical tree to d0862487 and rechecked 6117ae41. Preflight and release-body passed. Non-publishing rehearsal38187708393 passed; eight files downloaded and checksum-verified, all platform install smoke checks passed. Evidence and procedure records merged in #198 at 3d296c15, exactly the independently reviewed abcb4e29 tree; complete make check passed in1313s and all20 PR CI jobs passed. All20 merged-main CI jobs passed in38192001461. Earlier disk-full documentation gate is explicitly incomplete and superseded by this complete run. Correctness-runbook issue fdu-6iqp closed with merged evidence; review corrections fdu-uibg/fdu-53y2 closed. Tag remains blocked by fdu-wo7c live Library peer discrepancy, fdu-4arl Linux performance disposition, and human terminal-window QA. No tag or publishing dispatch.

2026-10-12: Corrected immediate-start 26.4s video and matching README GIF/declaration merged in PR #200 at 924007e477eab2ffc2ee9daaaa73fc0645751e92, tree identical to reviewed/gated a0f8796. Independent strong review B and review A found no issues; all20 PR checks passed. All local make check components passed across the disk-guarded run and exact preserved-binary terminal continuation; not an uninterrupted exit0. Demo tasks fdu-op78 and fdu-ztv6 closed. Previous untagged candidate33a3a890 retired with documented exact-commit release-cleanup --abandon; evidence preserved. Fresh final-candidate directory release-0.5.0-924007e4 under durable external release evidence. Preflight passed; body generated; non-publishing rehearsal38295552345 and main CI38295432083 running. Final stability preflight refused3.5GB free against12GB requirement; no waiver. Bounded Library diagnosis did not reproduce the historical29232B residual and attributed288B correction drift; fdu-wo7c remains unresolved. No quiet Linux host route available for fdu-4arl, and human/Windows terminal QA remains pending. No tag or publication.

Final update: rehearsal38295552345 completed successfully; all8 packages downloaded and checksum-verified, all platform smoke installs passed, publishing and announcement skipped. Main CI38295432083 passed all20 jobs. release/v0.5.0 names924007e477eab2ffc2ee9daaaa73fc0645751e92; v0.5.0 tag absent. Final readiness recorded under durable evidence/release-0.5.0-924007e4/readiness.json; prior candidate record preserved. Independent preparation complete; remaining stability disk capacity, fdu-wo7c, fdu-4arl, and human/Windows terminal gates are not waived. Heartbeat paused pending required host capacity and maintainer input.

2026-10-13 final documentation refinement: PR #201 merged at e6b8850b287785fbea38f2b89fed643b5846ef6f, tree identical to independently reviewed head 06f3fb4e. Complete local make check exited 0; all 20 PR checks and all 20 merged-main checks passed (main run 38359485996). All independent review findings resolved. Bead fdu-sbjn closed. No open fdu PRs remain; local checkout is clean main.

Previous untagged 924007e4 candidate retired with exact-commit lease; evidence preserved. New release directory release-0.5.0-e6b8850b has passing preflight, derived/inspected release body, and successful non-publishing rehearsal 38359873752. All eight files downloaded and checksum-verified; platform install and API compatibility checks passed; publication and announcement skipped. Exact rehearsed Mac arm64 wheel installed through uv as fdu 0.5.0, installed public-API smoke passed, existing .agents and .claude skills refreshed.

Cleanup removed three fully merged owned worktrees, obsolete fdu build/demo artifacts, and the completed validation target/cache after preserving its exact tested binary and complete evidence. Other-project cleanup was rejected by automatic approval review; an additional explicit authorization question is pending, and no such data was removed. Last physical free space was about 9.8 GiB (10.5 GB), below final stability's 12 GB floor. Final candidate stability preflight refused 9.6 GB at its observation; no override. Library fdu-wo7c, Linux performance fdu-4arl, and human/Windows terminal QA remain open. User has authorized end-to-end publication after gates, but no tag or registry publication occurred. Heartbeat remains paused. Final readiness is preserved under release-0.5.0-e6b8850b/readiness.json.

2026-10-13 final macOS completion: exact merged release candidate e6b8850b287785fbea38f2b89fed643b5846ef6f passed all 15 automated stability stages. Full make check, all five cross-lint targets, semver policy and local release rehearsal passed. Exact wheel from GitHub rehearsal 38359873752 installed; 49/49 CLI, 38/38 PTY, three terminal tests, full correctness/negative controls passed. All 65 peer readings on five trees explained: 52 exact, Library 13 within measured movement; no UNEXPLAINED. Original too-fast Linux source PTY preflight preserved; rerun on Applications passed. Executable/source/timed caches internal; shared Mac remained loaded, so no quiet final-candidate non-inferiority claim. All run-specific worktrees, targets, environments, fixtures and internal runtime removed; evidence remains in release-0.5.0-e6b8850b/stability. Closed fdu-fd5a. Release still blocked by fdu-4arl Linux disposition, historical fdu-wo7c disposition and human/Windows Phase 6. No tag or publication. Linux handoff requested; corrected media and self-doc changes already merged in PRs 200/201. Main CI 38359485996 passed all20; rehearsal all8artifact checks passed. Latest macOS full evidence is private local storage, not committed; Linux agent must not assume those absolute paths are accessible.

… [6 lines omitted]

The fresh full-Library repeat bracketed each flagged peer read and captured correction inventories before and after. Dust and pdu were within observed filesystem movement, and dua was within 189.0 KiB of measured nearby movement with either inventory. All six focused pdu and GNU du readings across Caches, Mobile Documents, and Application Support were within their brackets. The full-Library comparator still judged one interruption as a failure. Its detailed 64 unreadable paths matched every permission-only reading and the independent walk, with 451 omitted errors in every reading. The original failed comparison is retained and its exact differences remain unattributed. See fdu PR #248. The repeat resolved the size discrepancies at the repeat timestamps and quantified the interruption coverage. The issue remains open for the earlier discrepancy and diagnostic reason.
