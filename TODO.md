# fdu TODO

Current work is tracked in tbd.
This page maps workstreams to their plans; bead status, dependencies, and evidence are
authoritative. Completed work is in [TODO.archive.md](TODO.archive.md).
The latest
[tracking review](docs/project/reviews/review-2026-09-27-tracking-consistency.md)
records the status reconciliation and remaining evidence gaps.

## Delivery and Release

fdu 0.1.0 is published on crates.io, PyPI, and GitHub.
Publication does not complete every first-user verification exercise.
The analysis and inventory work (#130, #133, #135, and the #136 tracking follow-up) and
stack 141 (#137, #138, #139, and #142) landed for 0.2.0, whose
[release notes](docs/project/release-notes/0.2.0.md) and CHANGELOG entry are written.
0.2.0 is tagged and published on crates.io, PyPI, and GitHub (2026-09-28). 0.2.1 is
tagged and published (2026-09-29); its
[release notes](docs/project/release-notes/0.2.1.md) say what it changed.
0.3.0 is tagged and published (2026-09-30); its
[release notes](docs/project/release-notes/0.3.0.md) say what it changed.
0.4.0 (notes after the result; content views imply their analysis; grouped rows stack
their measures) is tagged and published (2026-10-09), the first release with the demo
video attached; its [release notes](docs/project/release-notes/0.4.0.md) say what it
changed, and its
[release record](docs/project/reports/report-2026-10-09-release-0.4.0-stability-pass.md)
holds the stability pass and the checks after publishing.
0.5.0 (an age column in the tree; several paths in one report) is tagged and published
(2026-10-14); its [release notes](docs/project/release-notes/0.5.0.md) say what it
changed, and its
[release record](docs/project/reports/report-2026-10-14-release-0.5.0-stability-pass.md)
holds the stability pass and the checks after publishing.
0.6.0 (change-time clock, `ages` and `volumes` views) and 0.7.0 (installed skill refresh
and stability updates) are tagged and published; their
[release notes](docs/project/release-notes/0.6.0.md) and
[0.7.0 notes](docs/project/release-notes/0.7.0.md) record what changed.
0.8.0 (Lean/Lake support, per-row metrics and type-mix rollups, per-unit content
sidecars, and language-extensible 5-language code-structure graph extraction) is tagged
and published (2026-12-15); its [release notes](docs/project/release-notes/0.8.0.md)
summarize the release.
0.8.1 (Campaign 3 performance and memory improvements across graph extraction, warm
snapshots, content analysis, rendering, and multi-root scans) is tagged and published
(2026-12-24); its [release notes](docs/project/release-notes/0.8.1.md) summarize the
release.

| Workstream | Owner | Remaining work / governing document |
| --- | --- | --- |
| 0.2.0 release | `fdu-0gqc`, maintainer | `fdu-0gqc` owns post-merge verification of the landed work and does not tag or publish. The maintainer then runs the [installed-CLI QA playbook](tests/qa/cli-installed-e2e.qa.md) and its peer-agreement phase on the release commit, and the [release process](docs/project/guides/release-process.md): rehearse, tag, and publish. |
| 0.4.0 follow-ups | `fdu-chcx`, `fdu-ep8f` | The 0.4.1 patch epic, `fdu-chcx`: totals that do not match first (`fdu-x3pq`, `fdu-ao6i`; hard-link attribution, `fdu-579b`, is larger), then the 0.4.0 review residue and the report path’s recorded non-regression against 0.3.0 (`fdu-vl8a`). Fitting human reports to narrower terminals is `fdu-ep8f`. |
| Output-design manual acceptance | `fdu-kwjc` | [Recorded candidate checks](docs/project/reports/report-2026-09-27-manual-acceptance.md): 30 of 33 passed or corrected; light/dark visual judgment, fresh-session skill discovery, and upgrade after this increment publishes remain open. |
| Published 0.1.0 verification | `fdu-gjc2`, `fdu-yfej`, `fdu-vxvm` | Record the remaining [published-channel first-user checks](docs/project/specs/active/plan-2026-09-18-fdu-first-release-verification.md). |
| Release automation | `fdu-zr73` | [Packaging follow-ups](docs/project/specs/active/plan-2026-08-14-fdu-release-packaging-python-api-polish.md), including registry propagation retry (`fdu-zx9y`). |
| Stabilization review residue | `fdu-82h4`, `fdu-6wvb`, `fdu-fhde` | Operational review/handoff parents retain their open findings; their bead descriptions own that scope. A merged PR alone does not close a finding. |

Current behavior is documented in the [usage guide](docs/usage.md),
[machine-output reference](docs/machine-output.md), and emitted `fdu --skill`. Research
and completed plans preserve decisions; their older examples do not override these
references.

## Engine and Product Follow-Ups

| Workstream | Owner | Remaining work / plan |
| --- | --- | --- |
| Core contracts | `fdu-h7xy`, `fdu-azz3` | [Explicit core models](docs/project/specs/active/plan-2026-09-17-fdu-explicit-core-models.md): per-analyzer records and remaining model decisions. |
| Alpha acceptance evidence | `fdu-yi1a` | [Alpha correctness stack](docs/project/specs/active/plan-2026-09-22-fdu-alpha-correctness-stack.md): final matrix/evidence reconciliation; bounded long-line memory remains `fdu-1zb6`. |
| Opened-root and graph roadmap (post-v0.8.1) | `fdu-ekx9`, `fdu-jwor`, `fdu-dmcv`, `fdu-360v` | [Post-v0.8.1 opened-root and graph roadmap](docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md) (tracks GitHub #516 and #251): reader-first `fdu.report/15` with `section_versions` (`fdu-9pxh`), unambiguous portable vs native path inputs, compiled unified `Filter` across opened/CLI/graph, honest roll-ups with owner completeness and strict tree symlinks, extension levels, ignore provenance, honest live paging, cut-accurate change polls, authoritative structured `Impact`, durable `ObservationState`, validated pinned reads with shallow per-directory `Arc` sharing (`fdu-p7q1`, `fdu-rztb`, `fdu-5ao5`), and independent CLI/Python code-analysis enablers (`fdu-x6ls`, `fdu-z4v5`, `fdu-uikj`, `fdu-fydz`; `fdu-61hn` deferred to `0.9.x`). |
| Opened-root engine and integration | `fdu-snej`, `fdu-u7vo`, `fdu-2lkf` | [Opened-root inventory](docs/project/specs/active/plan-2026-08-25-fdu-opened-root-inventory-engine.md): measured indexes/continuations, MetaBrowser adoption, composed acceptance, home-directory scale. |
| Streaming performance acceptance | `fdu-748k` | [Streaming parity](docs/project/specs/active/plan-2026-08-31-fdu-streaming-performance-parity.md): remaining parity proof and regression gates after #52. |
| Warm progressive serving | `fdu-wpa0` | [Progressive results](docs/project/specs/active/plan-2026-08-11-fdu-progressive-results.md): post-0.1 lazy warm open, persisted roll-ups and mixed-source provenance. |
| Directory queries | `fdu-65x1` | [Directory formats](docs/project/specs/active/plan-2026-09-20-directory-query-formats.md): predicate decisions (`fdu-2udc`), flat-read cost (`fdu-uea9`), benchmark naming (`fdu-afc4`). |
| CLI and skill distribution | `fdu-pxeb`, `fdu-8e1b` | [Follow-up plan](docs/project/specs/active/plan-2026-09-27-cli-and-skill-followups.md): cache retention, Windows coverage, output/clock decisions, benchmark/tracking gaps, committed skill and foreign-repository sdist verification. |
| Progress indicator | `fdu-vngp`, `fdu-2e8o` | [Progress plan](docs/project/specs/active/plan-2026-09-23-fdu-progress-indicator.md): shipped indicator; remaining acceptance is recorded in the plan and linked beads. |
| Rust quality | `fdu-dxee` | [Quality plan](docs/project/specs/active/plan-2026-08-09-fdu-rust-engineering-quality.md): parser/commit-failure state-machine coverage (`fdu-471a`). |
| Disk checkpoints and allocation | `fdu-uwhl`, `fdu-8ybz`, `fdu-579b` | [Disk checkpoints](docs/project/specs/active/plan-2026-09-13-fdu-disk-usage-checkpoints.md): probe and store design; unique hard-link accounting remains separate. Current allocation counts paths, not reclaimable bytes. |
| Recent growth without a baseline | `fdu-tjsi` | [Recent growth, age profiles, and volume capacity](docs/project/specs/active/plan-2026-11-08-fdu-recent-growth-and-volumes.md): change time as the report’s clock, the `ages` view, and the `volumes` view are implemented for 0.6.0. Open follow-ups: a paired timing of the both-clock roll-ups (`fdu-3dci`), counting entries timed by a stand-in change time (`fdu-mufo`), change-time moves that come only from hard links (`fdu-yl8u`), the macOS and hard-link recency measurements (`fdu-42ms`), and two automount cases (`fdu-kle7`, `fdu-vxji`). |
| Code structure tier | `fdu-0dc4` | [Code structure plan](docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md), from the [research](docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md): per-unit content sidecars, per-row metrics and type-mix rollups, Lean classification/SLOC, and the language-extensible in-process `StructureExtractor` / `StructureRegistry` framework with built-in Python, JavaScript/JSX, TypeScript/TSX, Rust, and Lean 4 extractors (`--extract=graph`, `fdu.prepare_graph()`, `fdu.graph/1`) are implemented for 0.8.0; see the [graph extraction guide](docs/project/guides/graph-extraction.md). Follow-ups such as entity complexity metrics, cross-file link resolution, and custom extractors stay tracked as beads. |
| Lean 4 support | `fdu-2h8m` | Lean classification, Lake build-artifact classification, SLOC counting, and the built-in Lean 4 structure extractor (`structure_lean`) are implemented for 0.8.0; an `.ilean` reader spike (`fdu-3nno`) sits outside the 0.8.0 scope. |
| Deferred extensions | `fdu-x746` | [Post-phase-1 roadmap](docs/project/specs/future/plan-2026-08-09-fdu-post-phase-1-roadmap.md). |

## Performance and Evidence

| Workstream | Owner | Remaining work / plan |
| --- | --- | --- |
| Original walker acceptance | `fdu-qfz6` | [Phase 1](docs/project/specs/active/plan-2026-08-08-fdu-phase-1.md): shipped increments do not satisfy every original benchmark exit criterion. |
| Evidence harness and Linux coverage | `fdu-d5e1`, `fdu-0myw` | [End-to-end evidence](docs/project/specs/active/plan-2026-08-09-fdu-end-to-end-performance-testing.md): reproducible regimes, comparator contracts and coverage. |
| Campaign 2 | `fdu-j2ka`, `fdu-xde5`, `fdu-d4kg` | [Campaign plan](docs/project/specs/active/plan-2026-08-23-fdu-performance-campaign-2.md): consumer representation, measured floor and platform priorities; PGO adoption (`fdu-pdne`) remains distinct from the completed screen. |
| Remaining hypotheses | `fdu-8ya1`, `fdu-4sg3` | [Post-H115 headroom](docs/project/specs/active/plan-2026-09-19-post-h115-remaining-headroom.md) and Linux handoff. `fdu-4sg3` is an undecomposed handoff referencing existing tasks, not a completed empty epic. |
| Performance record | `fdu-j5k6` | [Record/report plan](docs/project/specs/active/plan-2026-08-15-fdu-performance-record-and-report.md): artifact backfill (`fdu-1dtd`), cross-platform matrix (`fdu-uxl0`), per-platform report sections (`fdu-72bn`), harness lint (`fdu-tt49`). |
| Evidence scope | `fdu-ug4y` | [Scope enforcement](docs/project/specs/active/plan-2026-08-23-experiment-evidence-scope.md): partially implemented, with transfer/provenance enforcement outstanding. |
| FSEvents scoped revalidation | `fdu-7w9a` | [Replay/revalidation plan](docs/project/specs/active/plan-2026-08-10-fdu-fsevents-scoped-revalidation.md): the #131 probe and the change-source review (#142) record the evidence; production replay is not implemented, and the review recommends fixing the watcher first (epic `fdu-tawn`). |
| Reusable experiment framework | `fdu-7yx4` | [Framework extraction](docs/project/specs/active/plan-2026-08-22-experiment-loop-framework-extraction.md): reusable skill landed; remaining framework scope stays open. |

The merged #132 comparisons are qualified exploratory measurements on an uncontrolled
host. The quiet native/wheel release cell (`fdu-ow8y`) remains unresolved.
`fdu-s234` owns reconciling the claim policy across these two evidence classes; the
tracking cleanup does not waive a measurement gate.

Stack 141 landed in 0.2.0. #137 reused per-file work across multi-view reports
(H152–H155; the quiet-host confirmation is `fdu-9e9d`) and integrated #133 and #136.
#138 recorded the 2026-09-27
[Linux tool comparison](docs/project/reports/report-2026-09-27-fdu-linux-tool-comparison.md)
and the
[cache economics brief](docs/project/research/research-2026-09-27-cache-economics-and-default-plans.md)
(H156–H159). #139 stopped one-shot metadata runs writing a snapshot (`fdu-0t1v`). #142
compared disk-growth change sources, research only; its ranked experiments are under
`fdu-tawn`. The Linux comparison is a quiet cell on a virtualized host and advances
`fdu-nffc`. It does not resolve `fdu-ow8y`, and `fdu-s234` covers its README table as
well. Its follow-ups are `fdu-578e` (index-tier allocator contention), `fdu-o6um` (H157
rerun), and `fdu-1ovb` (ignore-aware summary), all under `fdu-0myw`. The stack’s
regression review left `fdu-hf20`, `fdu-t869`, `fdu-3l71`, and `fdu-9lgu` open as
follow-ups, and the macOS regression check is `fdu-nr2y`.

Other standalone findings remain discoverable through `tbd ready` and `tbd list`. They
need not acquire an invented spec or parent: the bead itself can own a narrow bug,
decision, or operational task.
Closed parents can retain open review follow-ups when the child’s scope is explicitly
separate from the parent’s completed increment.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
