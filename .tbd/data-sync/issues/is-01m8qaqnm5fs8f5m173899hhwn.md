---
type: is
id: is-01m8qaqnm5fs8f5m173899hhwn
title: "Public types evolve per Q3: mark every extended exhaustive public type #[non_exhaustive], with constructors, once, before item 6, U1, U8, G16, and G1"
kind: task
status: closed
priority: 1
version: 26
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies:
  - type: blocks
    target: is-01m8q1wcgh39kq8wsnd9c821sk
  - type: blocks
    target: is-01m8q21catxk6sbceg9wr1hetq
  - type: blocks
    target: is-01m8q21f1rnvdh5n0f8d32gq5a
  - type: blocks
    target: is-01m8qaqhvdnsdy3s3jpp1mw1t1
  - type: blocks
    target: is-01m8qaqd90a6gza2c6tb22j3n1
  - type: blocks
    target: is-01m8qaqe1xz4h52p7b74bf5fq8
  - type: blocks
    target: is-01m8q21t39tfrsxmbpmwprpfr6
  - type: blocks
    target: is-01m8qaqfs1cr6j3t4k0c3ysbba
  - type: blocks
    target: is-01m8qaqdmxyy08rsvxgw9vjqx7
  - type: blocks
    target: is-01m8qaqha5f2h7r0ceb24skemz
  - type: blocks
    target: is-01m8q21tt18ec7s67ehmh547db
  - type: blocks
    target: is-01m8q21wdyrr4ef51514vjmcaj
  - type: blocks
    target: is-01m8qaqjbhfwx2rs3bcv7990kp
  - type: blocks
    target: is-01m8qaqjw0es4s6hxf7jcv9647
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:43.237Z
updated_at: 2026-12-02T02:11:16.786Z
started_at: 2026-12-01T02:02:31.221Z
closed_at: 2026-12-01T21:03:51.178Z
close_reason: "Done in jlevy/fdu#242 (draft, base #235; head 19db3736, CI run 46742918771 green). Every Q3 type is #[non_exhaustive]: ChangeRequest::new, ReportRequest::new, Selection via Default; ReadProjection::lookup and ::continue_from for the Lookup and Continue variants; RowShape, ViewSpec, IssueKind, Section (and its named-field variants); RollUpSummary, EntryValue, FileRow, TreeNode, TreeDisplayLimits, Impact. IssueKind::as_str replaces three exhaustive label copies. Changelog entry written. make semver-check on a trial field in each request struct reports no new finding, check-release against the change's commit passes 196/196, and the same trial on #235's head fails constructible_struct_adds_field. The A6 note is confirmed: no cancel field on ChangeRequest. Open for a decision: ViewSpec::ALL is [Self; 14], so a new view still changes a public constant's type. Adding #242 to stack 228 failed (REST 422: missing key pull_requests)."
resolution: null
duplicate_of: null
---
Implement Q3 of the query-semantics plan (decided 2026-11-30, as recommended; type list completed after review B on jlevy/fdu#223): take the break for every exhaustive public type the two plans extend once, in one step of the recommended order, in the minor release that carries #235 (a layer under #235, or #235 itself for Section), before item 6, U1, U8, G16, G1, G2, G11, U9, G15, U4, the node budget, G19, G20, or G25 extends any of them. The items decided on 2026-12-01 (Q10-Q23) added ViewSpec, IssueKind, and TreeDisplayLimits to the list.

Types (crates/fdu-core/src/ at the stack top 43c0ae32):
- Request structs callers build: ChangeRequest (engine_contract.rs:1197, item 6), ReportRequest (engine_contract.rs:1065, U1 and G11), the one-shot Selection (query/query_selection.rs:309, U1's one-shot adoption under Q1).
- Caller-built enum variants: ReadProjection::Lookup (engine_contract.rs:943, G1 and G5), ReadProjection::Continue (engine_contract.rs:991, U9).
- Enums that gain variants or options: RowShape (engine_contract.rs:1033, G11), ViewSpec (query/query_report.rs:39, G15's groups view and U4's level), IssueKind (engine_contract.rs:591, wherever G19, G20, and G25 add a cause), Section (query/query_report.rs:1417; #235 extends Section::Files with ignored_demoted, and G15 adds a groups section).
- Returned values: RollUpSummary (index.rs:216, U8 and G16), EntryValue (engine_contract.rs:903), FileRow (query/query_report.rs:1344), TreeNode (query/query_report.rs:761), TreeDisplayLimits (query/query_report.rs:947, the node budget), Impact (engine_contract.rs:1709, G2).

Rule: request structs become #[non_exhaustive] with constructors for their required fields (callers build with a constructor or Default, then set public fields); a caller-built variant gets a constructor function and becomes #[non_exhaustive]; returned values, their variants, and enums that gain variants become #[non_exhaustive]. The changelog names the change once; make semver-check confirms later fields are additive. Python: dataclass fields appended with defaults, unchanged by this step.

Done when every listed type follows the rule, the changelog entry is written, and make semver-check shows a trial field addition to each request struct as non-breaking.

## Notes

G7 and changes_cancellable at this step (PR #232 review A6, recorded 2026-12-01): #232 adds OpenedIndex::changes_cancellable(request, &ChangeCancel) beside changes(request) and leaves ChangeRequest alone. Once this bead makes ChangeRequest #[non_exhaustive], a cancel field would look additive and would give two ways to make one call. Recommendation: keep changes_cancellable as the single way and add no field. A ChangeCancel is shared state (an Arc'd flag and waiter list, Clone but not Copy or Eq), so a field would cost ChangeRequest its Copy and Eq derives, a break #[non_exhaustive] does not make additive. Whoever takes the Q3 step confirms or reverses this; the Python changes(..., cancel=) keyword is unaffected either way.

Review A on jlevy/fdu#242 (round 1, recorded 2026-12-02), addressed in e7e744d5, 91085309, and 3c100e9b (pushed head 3c100e9b). The bead listed the types Q3 named; review A and a sweep of both plans (#223 at 48825b68) found more that planned items extend, now also #[non_exhaustive]: query::SummaryRow, query::TreeTotal, query::MetricGroup (A1: U8, G15); ReadProjection and ProjectionResult at the enum level (A2: G1 adds a list lookup and its result as new variants; the Python binding has one wildcard arm that raises OpenedIndexError); ChangeOutcome with its Changes and Reset variants, and ChangePoll (item 6); RollUp (U8, G16); query::TreeOmissionReason (the node budget); query::TreeOmission, query::TreeRemainder, query::IgnoredTally, query::EntryTotals (U8, U3); and Error (G1 path bound, U1 filter refusal). ViewSpec::ALL is &'static [Self] (A3). IssueKind::ALL feeds _native.contract()["issue_kinds"], which public_smoke holds to fdu.opened.IssueKind (A5). The changelog now says only these types are additive and any other change still breaks; Impact, RollUp, RollUpSummary, SummaryRow, IgnoredTally, and EntryTotals are built outside the engine only from Default, then by field (A6). The rule is in docs/project/architecture/fdu-surface-architecture.md, How Public Rust Types Evolve (A8).

Left exhaustive, with reasons in the PR description: query::Query (options go on Selection or ReportRequest; U1 replaces its selection either way), PageRequest, ReadRequest, LimitedProjection, ProjectionRefusal, TreePage, FlatPage, the partition pairs, IndexState and its enums, InvalidateReason (its Python label is still an exhaustive match), TypeRow, MetricRow, ExtTally, Work, Commit, EffectiveChange, ImpactDomain, StateTransition. Breaks this step does not cover: U1 replacing EntrySelection and Selection's admission fields; G14's ignore base, which may extend OpenOptions, ScanConfig, query::Scope, ScanScope, or ControlObservation; G37's prioritize depth unless it is a new method.

U4 (A4): its level goes on query::Selection, reported on Section::Extensions, not on the ViewSpec::Extensions unit variant, which callers build.

A7, for whoever merges stack 228: land #235 only in the same stack merge as #242 (target #242), so no release carries Section::Files's change without the rest of Q3.

CI at 3c100e9b: run 46776621350 success (21 check runs passed, 2 skipped by condition). Dispositions: https://github.com/jlevy/fdu/pull/242#issuecomment-7330497628

Review B on jlevy/fdu#242 (round 2, recorded 2026-12-02), addressed in 72c18c31, ee43bf70, 0e3be1bb, 84b42ac8, and 4a75b3d5 (pushed head 4a75b3d5). Newly #[non_exhaustive]: ReadProjection::Tree, built outside the engine with ReadProjection::tree(path, depth, include_ignored, page), so G11's row shape on tree pages is additive (B1); and TreePage and FlatPage, built only by the engine, so U9's version is additive however the plan words it (B6). Both pages leave the round-A left-exhaustive list. Error::is_request_bound classifies every error in a match with no wildcard, and the Python binding's opened_py_err maps by it first. A later request bound, such as G1's path bound, does not compile until it is classified, and then raises OpenedIndexLimitError with no binding change (B2). IssueKind and TimeBasis are declared through enum_with_declared_variants!, and each ALL is the declared list, so neither can miss a variant (B3). A test in the engine matches ProjectionResult and ChangeOutcome with no wildcard and names projection_result_dict and change_poll_dict (B4). The surface-architecture rule now says the break covered every type a planned item names a new field or variant for, and points to the plan's Q3 for the breaks left out (B5). It also says a later field on a non-exhaustive variant is set through a new constructor, since outside the crate such a field is reached only through a pattern (B7).

Semver at 4a75b3d5: a field on ReadProjection::Tree and on TreePage, and a new Error bound classified as one, pass cargo semver-checks against 4a75b3d5 on both build-feature sets (196 of 196). The control field on PageRequest fails constructible_struct_adds_field. End to end, the trial bound raised fdu.opened.OpenedIndexLimitError from a Python read. make semver-check against 0.6.0 now reports 19 structs, 10 enums, and 9 variants marked non-exhaustive, plus the stack's InvalidateReason findings.

Gates at 4a75b3d5: make check (all of it, through path-independence) and make cross-lint passed. CI run 46790093494 success (21 check runs passed, 2 skipped by condition). Dispositions: https://github.com/jlevy/fdu/pull/242#issuecomment-7332535681
