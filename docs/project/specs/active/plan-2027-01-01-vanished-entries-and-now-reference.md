# Plan: Producer-Level Vanished-Entry Handling and Three-Surface Reference Time

**Date:** 2027-01-01

**Author:** fdu project, incorporating design motivation from `@Jhon-L-Smith` (#517,
#518)

**Status:** Ready for Implementation (Reviews A, B, and C addressed)

## Overview

This plan covers two independent, focused improvements shipped as separate pull
requests, each preserving its landing base’s report schema and Rust/Python API
compatibility:

1. **Mid-scan vanished entries (#250, `fdu-3hha`):** Handle non-root directory and
   `.gitignore` disappearance at the walk, reconcile, revalidate, and opened-discovery
   producer boundary using one local rule—one non-following metadata check, then a local
   correction—and record absorbed vanishes in `FDU_COUNTERS=1`
   (`Counts.vanished_entries`).
2. **Pinned reference time (#252, `fdu-e62s`):** Surface `fdu-core`’s existing
   `Request.now` instant across Rust (`ReadSpec.now`, `parse_instant`,
   `ReportRequest.age_reference`), CLI (`--now <TIMESTAMP>`), and Python
   (`Query.now: str | None = None`, including `OpenedIndex` `ReportProjection`), with
   validation and watch refusal owned once in `fdu-core`.

## Goals

- Transient non-root directories and `.gitignore` files that vanish between parent
  listing and open no longer mark reports incomplete, exit `1`, or suppress snapshot
  writes.
- Every execution route (`Summary`, `Tree`/`FoldedIndex`, `FullIndex`,
  `reconcile`/`refresh`, `revalidate`, and `OpenedIndex`) agrees on one local
  vanish/replacement outcome table with zero phantom empty directories or stale rules
  retained in `Index` or persisted to snapshots.
- Any churn that invalidates already-discarded state (an ancestor replaced by a file, or
  a directory named `.gitignore` replaced by a `.gitignore` file after siblings were
  folded) marks the walk incomplete consistently across all routes and withholds a fresh
  snapshot rather than fabricating completeness.
- Absorbed mid-walk vanishes across files, directories, and `.gitignore` files increment
  a single `FDU_COUNTERS=1` counter (`Counts.vanished_entries`) without changing the
  report schema.
- Callers on Rust, CLI, and Python can pin `Request.now` for deterministic tests,
  drift-free multi-query scripts, and stale-snapshot capture-time inspection, while
  keeping provenance timestamps (`scan_started_at`, `generated_at`) independent.

## Non-Goals

- **No `status.vanished` wire field or schema bump for #250.** Transient walk churn
  depends on how a live walk ran, not on the represented tree state; putting unpersisted
  churn in `status` conflicts with path-independence across cold and `--stale-ok` routes
  and breaks exhaustive `ScanReport` and `TreeStatus` structs on `0.8.x`.
- **No suppression of `--analyze` `NotFound` errors on file open.** When a file vanishes
  between metadata scan and content analysis, the index still counts that file’s bytes
  while its metrics could not be read; keeping `complete: false` remains truthful.
- **No filesystem time-travel semantics for `--now`.** Pinning `now` changes only
  relative window resolution (`--since`, `--before`), `age_ns`, tree age cells,
  `--view ages`, and `age_reference_ns`/`age_reference_at`.
- **No environment-variable clock override (`FDU_NOW`), no `Request::with_pinned_now()`
  helper, and no `datetime` overload on `Query.now`.** Keep the surface minimal and
  explicit; widen later only if a caller needs it.

## Background

Directory walks have no atomic tree snapshot and run in stages: parent `read_dir`, child
`stat`, and (for directories or `.gitignore`) a later open.
`fdu` already absorbs mid-walk `ENOENT` on child `stat` (`missing_as_none` and
`linux_dents::observe`, `fdu-k2l5`) and ignores non-root `NotFound`/`NotADirectory` in
`OpenedIndex::discover_directory` (`fdu-g2uj`), but cold walks, `reconcile`, and
`revalidate` treat directory-open `NotFound`/`NotADirectory` and control-open `NotFound`
as hard failures. Draft PR #517 (`@Jhon-L-Smith`) filtered those errors after the walk
and bumped to `fdu.report/15`, which left phantom empty directories in `Index` and
snapshots, dropped `ENOTDIR` replacement bytes, missed `reconcile`/`refresh`, and broke
`0.8.x` SemVer.

For #252, `fdu-core` already models `Request.now: SystemTime`
([fdu-design-principles.md](../../architecture/fdu-design-principles.md)) and emits
`age_reference_ns`/`age_reference_at`, while CLI and Python hardcode
`SystemTime::now()`. Draft PR #518 (`@Jhon-L-Smith`) added a CLI-only `--now`, breaking
Python parity and skipping `fdu-core` validation for out-of-range instants and
`--watch`.

## Design

### Part 1: Producer-Level Vanished-Entry Handling (#250)

#### Outcome Table

The design draws one clean boundary: **one non-following metadata check
(`observe_path_entering`), then a local correction**. Where a local correction cannot
reconstruct an exact result across all routes, mark the walk incomplete and withhold a
fresh snapshot:

| Failure point and observed state | Outcome across all routes | `complete` and snapshot | Counter |
| --- | --- | --- | --- |
| Root `list_directory` fails (any error) | Keep `Error::io` | Incomplete; no fresh snapshot | Unchanged |
| Non-root `list_directory` fails with other error (`EACCES`, `EIO`, etc.) | Keep `Error::io` | Incomplete; no fresh snapshot | Unchanged |
| Non-root `list_directory` fails with `NotFound` or `NotADirectory`, then `observe_path_entering(&abs_dir)` returns `Err(NotFound)` | Directory vanished: retract phantom directory locally | Complete (if no other error); fresh snapshot eligible | `+1` |
| Same, then `observe_path_entering(&abs_dir)` returns `Err(NotADirectory)` | Ancestor directory became non-directory: keep `Error::io` (earlier ancestor facts are invalid) | Incomplete across all routes; no fresh snapshot | Unchanged |
| Same, then `observe_path_entering(&abs_dir)` returns `Ok((kind, attrs, _))` with `!kind.is_dir()` and `control_spelling(name).is_some()` while `config.read_controls` is true | Directory named `.gitignore` became a control file after siblings may already have been folded or pruned: keep `Error::io` | Incomplete across all routes; no fresh snapshot | Unchanged |
| Same, then `observe_path_entering(&abs_dir)` returns `Ok((kind, attrs, _))` with `!kind.is_dir()` (ordinary file, symlink including dangling symlink, or special entry) | Local replacement: evaluate `admission::decide` and `population_prunes` (no non-directory `one_filesystem` check). If `Retain`, record replacement under new kind; if `Reject`, retract phantom directory | Complete (if no other error); fresh snapshot eligible | `+1` |
| Same, then `observe_path_entering(&abs_dir)` returns `Ok((EntryKind::Dir, ..))` or other `Err(e)` | Raced back to directory or real I/O failure: keep `Error::io` | Incomplete; no fresh snapshot | Unchanged |
| Narrowed-population `look_up_control` probe before `list_directory` hits `NotADirectory` | Return `Ok(None)` so `list_directory` classifies the path via the rows above | Decided by `list_directory` outcome | Unchanged |
| Listed child `stat` hits `NotFound` (`missing_as_none`, `linux_dents::observe`) | Omit listed child (existing `fdu-k2l5` behavior) | Complete | `+1` (buffered in `linux_dents::Counts`) |
| `read_control_source` hits `NotFound` on exact `.gitignore` (`ControlSpelling::Exact`) | First-read miss in the listing: omit/retract the `.gitignore` entry before publishing the row and emit `Op::ControlRemove` if a prior control existed. If the same listing already read and used a control source for this directory, keep `Error::io` (earlier sibling classifications cannot be undone) | Complete on first-read miss; incomplete with no fresh snapshot if contradicting an earlier read in the same listing | `+1` on recoverable first-read miss |
| `read_control_source` hits `NotFound` on a case variant (`ControlSpelling::Variant`, e.g., `.GITIGNORE` probing canonical `.gitignore`) | Decide rule removal and entry retention separately: verify/retain the actual listed variant row without deleting a live `.GITIGNORE` file. On a first-read miss in the listing, drop any prior control rule; if an earlier read in the same listing already used `.gitignore`, keep the live variant row and keep `Error::io` | Complete on first-read miss; incomplete with no fresh snapshot if contradicting an earlier read in the same listing | `+1` on recoverable first-read miss |

#### Route Mechanics

- **Streaming walks and `SummaryFold` (`scan.rs`, `index.rs`, `execution.rs`):**
  - `StreamingEmission::publish_before_discovery` (`scan.rs:4368-4389`) already flushes
    parent batches before enqueueing child directories; guard that invariant with a
    regression test. Clean up `begin_directory` framing on `read_walk_directory` error
    paths without pushing an empty `DetachedDirectory`.
  - In `Index::prepare_scanner_batch` (`index.rs`), fall back to `prepare_observation`
    whenever a `ScannerBatch` contains `Op::Remove` (matching the existing
    `replaces_kind` fallback) so narrowed-population cold scans accept vanish
    retractions without hitting `UnsupportedScanConfig` or `unreachable!` in
    `reduce_prepared`.
  - In `SummaryFold::observe` (`execution.rs`), handle `Op::Remove` for a vanished
    directory via a non-mutating check
    (`ignored_heads.remove(path) || parent_ignored(parent)`—never calling mutating
    `SummaryControls::classify`), clear `controls.parent = None` when removing from
    `ignored_heads`, and decrement `self.all.dirs` (and `controls.unignored.dirs` when
    unignored) with `saturating_sub(1)`. For an admitted non-directory replacement on
    the streaming summary route, retract the old directory contribution (`Op::Remove`)
    once before counting the replacement under its new kind (`Op::Upsert`), while index
    replacement on reconcile, revalidate, and opened routes keeps the
    single-`Op::Upsert` rule below.
- **Detached cold walks (`scan.rs`, `index.rs` — `FullIndex` and `FoldedIndex`):**
  - Send
    `WalkMessage::DirectoryVanished { path: PathBuf, replacement: Option<(EntryKind, Attrs)> }`
    to `DetachedIndexBuilder`; ignore duplicates when `directory_ids.remove(path)`
    returns `None` (`repeated_directories`).
  - Do not recycle freed arena slots during detached builds (preserving
    `parent.idx() < child.idx()` in `merge_detached_descendants`). Update
    `DetachedIndexBuilder::finish()` and `keep_largest_files()` to skip `Slot::Free` and
    read each live entry’s actual `generation`.
  - On retraction, remove the entry from its parent’s `Sorted` children, decrement
    parent direct `dirs` (respecting lazy `unignored`), and record the retracted parent
    ID. Before bottom-up propagation, recompute each retracted parent’s
    `newest_activity` by combining the parent’s existing direct file maxima
    (`parent.rollup.all.newest_mtime_ns` / `newest_changed_ns` when `files > 0`, which
    already includes every offered file, folded or retained) with surviving non-file
    direct children’s `attrs.times()`.
  - On `Retain` replacements, reclassify using the replacement’s `kind.is_dir()` (so
    directory-only `.gitignore` rules no longer match a file or symlink) and fold into
    `total_bytes`, `total_allocated`, `ext_id`, `TreeFold::offer`, and parent direct
    roll-ups.
- **Reconciliation and revalidation (`scan.rs` — `reconcile_target_inner`,
  `reconcile_direct_parallel`, and `pub fn revalidate`):**
  - For `Retain` replacements on reconcile, revalidate, and opened paths, emit **only**
    `Op::Upsert` (never `Op::Remove` plus `Op::Upsert`), since `Index::apply` replaces
    an existing `Dir` and drops its subtree on a non-`Dir` upsert whereas
    `apply_deferred_reconcile` sorts `Op::Upsert` before `Op::Remove` and would delete
    the replacement. Emit `Op::Remove` (plus `Op::ControlRemove` if `had_control`) only
    on vanish or `Reject`.
  - Keep `reconcile_target_inner` on conditional `ObservationOp::if_state` and
    `reconcile_wave_worker` on unconditional `Vec<Op>`. Short-circuit `NotFound` and
    `NotADirectory` in `reconcile_wave_worker` before the `listed_incomplete` and
    `known` cleanup tail.
  - In `pub fn revalidate` (`scan.rs:5868-6085`), which borrows an immutable baseline
    index, defer emitting a descending directory’s `Op::Upsert` until its
    `list_directory` outcome resolves (still strictly before its children).
    Replaying at `batch_size = 1` and at large batch sizes then produces identical
    results with `stale = 0`, without altering live `refresh()` guards.
  - Decide `.gitignore` control removal and listed-row retention separately before
    publishing the row across cold walks (including `DetachedEmission`), reconciliation
    (removing the `ControlSpelling::Variant`-only guard at `scan.rs:7349`),
    `revalidate`, and `OpenedIndex` (`opened.rs:1400-1466`).
- **Progressive discovery (`opened.rs`, `index.rs`):**
  - Capture the queued directory’s expected state before `list_directory`. On non-root
    vanish or replacement, commit the conditional `ObservationOp::if_state` through a
    bounded discovery helper (`commit_prepared_with` carrying both `DiscoveryCommit` and
    `budget.max_files`, preserving journal notification and stop handling at
    `opened.rs:1543-1568`), treating precondition mismatch as `DiscoveryAnswer::Stale`.
- **Monotonic walk accounting and `FDU_COUNTERS=1` (`counters.rs`, `linux_dents.rs`):**
  - Keep `ScanReport` work counters (`entries`, `files_walked`, `bytes_walked`,
    `allocated_walked`) strictly monotonic—count each observation once so
    `ProgressTally` deltas never underflow; assert surviving totals on `Index` and
    rendered reports.
  - Add `pub vanished_entries: u64` to `#[non_exhaustive] Counts` (`counters.rs`,
    rendered under `"filesystem operations"` as `"vanished entries skipped"`), updating
    `Counts::ZERO`, `Counts::rows()`, `Counts::add`, and
    `GlobalCounts::{new, add, snapshot, reset}`.
  - Buffer `vanished_entries: u64` inside `linux_dents::Counts` (`linux_dents.rs`) and
    flush in `Reader::read` only on complete native success so declined listings retried
    by portable `read_dir` never double-count.

### Part 2: Three-Surface Reference Time `--now` / `Query.now` (#252)

#### Clock Contract

| Aspect | Contract |
| --- | --- |
| Grammar (`parse_instant`) | Public `pub fn parse_instant(input: &str) -> Result<SystemTime>` in `query_values.rs`, re-exported from `fdu_core::query`. Accepts RFC 3339 with explicit offset (`2026-08-10T18:22:31Z`) and `@<seconds>[.<nanos>]`. Rejects empty strings, relative ages (`7d`, `2h`), `"now"`, and malformed stamps with instant-specific hints (never mentioning `2h` or `now`). Fixes the `parse_timestamp` UTF-8 slice panic (`query_values.rs:444-454`) with `value.is_ascii()`. |
| Range and tick precision | Rejects any instant whose `SystemTime` fails `system_time_to_nanos(instant).is_some()`, checking signed `i64`-nanosecond bounds uniformly across Unix and Windows before `UNIX_EPOCH.checked_sub` so pre-1677 (`1600-01-01T00:00:00Z`), post-2262 (`2300-01-01T00:00:00Z`), and the `i64::MIN` endpoint (`@-9223372036.854775808` — either handled in `system_time_to_nanos` or rejected cleanly) behave identically on every OS and never yield `age_reference_ns: null`. On Windows, sub-100 ns fractions follow `SystemTime`’s 100 ns `FILETIME` tick resolution (documented and tested at `@0.000000001`). Existing unpinned `Request::new` Rust callers keep their current behavior. |
| Request plumbing (`fdu-core`) | Add `pub now: Option<&'a str>` on `#[non_exhaustive] ReadSpec<'a>`, `pub const fn now_axis(&self) -> &'static str` on `AxisNames` (`"--now"` vs `"now"`), private `now_pinned: bool` on `Request` (set when `ReadSpec.now.is_some()`), and `RequestError::WatchNow` on `#[non_exhaustive] RequestError` refused in `Request::validate_delivery` whenever `delivery.watch.is_some()`. Route `parse_instant` errors through `named_refusal(..., axes.now_axis())`. |
| `OpenedIndex` `ReportRequest` | Add `pub age_reference: Option<SystemTime>` (default `None`) on `#[non_exhaustive] ReportRequest` (`engine_contract.rs:1215`). In `opened/read.rs::read_request`, pass `request.age_reference.unwrap_or(request.now)` as `Request.now` while keeping `request.now` as `generated_at`. During opened projection validation, apply the same `system_time_to_nanos(instant).is_some()` representability check to any explicit `age_reference = Some(instant)` regardless of view (including non-`ages` views), while leaving `age_reference = None` and unpinned `Request::new` unchanged. |
| Provenance separation | `provenance.scan_started_at` and `provenance.generated_at` stay real wall-clock instants (or `projection.generated_at` on `OpenedIndex` `ReportProjection`) regardless of `--now` / `Query.now`. |
| CLI (`crates/fdu`) | Add `--now <TIMESTAMP>` on `pub struct Cli` (`self.now.as_deref()` in `Cli::spec`), placed under **Selection** in the Six Axes table (`docs/project/architecture/fdu-design-principles.md`). Update `--help`, `--docs`, `SKILL.md`, `docs/usage.md` (documenting `ctime` versus `--time=modified` with `--now`), and `docs/machine-output.md` (`age_reference_ns`). On `main`, `cli_graph_extraction.rs::ALLOWED` refuses `--now` alongside `--since`/`--before`/`--time`; once `#525` admits `--since`/`--before`/`--time` on `--extract`, add `"now"` to `ALLOWED` and forward `spec.read.now` (matching `graph_export.rs:280`), while `--capabilities` keeps refusing `--now`. |
| Python (`crates/fdu-py`) | Append `now` (`str` or `None`, default `None`) after the existing positional fields on `Query` (`_models.py`), forward it in `_query_kwargs` (`_api.py`), pop `"now"` into the `ReportProjection` wire dict (`opened.py`), propagate the resolved instant into `ReportRequest.age_reference` (`opened_binding.rs::parse_report`), thread it into `ReadSpec` (`src/lib.rs`), and add `--now` to `tests/parity/py/parity_cli.py`. Test watch refusal at `index.watch(WatchOptions(query=Query(now=...)))`, where `fdu-core` validation runs. |

## Backward Compatibility Requirements

- **Internal code:** **DO NOT MAINTAIN.** Internal walk messages, builder helpers,
  control outcomes, and private `Request` fields update together in one change.
- **Library APIs:** **SUPPORT BOTH** (strictly additive relative to each PR’s landing
  base). Keep exhaustive structs (`ScanReport`, `TreeStatus`, `AxisNames`) unchanged in
  field layout on `0.8.x` (using `AxisNames::now_axis(&self)`), add fields only to
  `#[non_exhaustive]` structs (`Counts.vanished_entries`, `ReadSpec.now`,
  `ReportRequest.age_reference`, `RequestError::WatchNow`), append `Query.now` after
  existing fields with default `None`, and verify with `make semver-check` when
  targeting `0.8.x`.
- **Server, plugin, and database schemas:** **N/A.**
- **File formats:** **SUPPORT BOTH** (preserve each PR’s landing base schema unchanged:
  `fdu.report/14` on `0.8.x`, or `fdu.report/15` if Phase 2 lands after `#522`).
- **Persisted client state:** **VERSION + FAIL FAST** (unchanged snapshot format; normal
  `OtherEngine` invalidation on version upgrade per
  [release-process.md](../../guides/release-process.md), with same-build snapshot reuse
  across different `--now` pins).

## Coordination and Rollout Plan

- Both PRs stay independent and preserve their landing base’s schema and API
  compatibility, following the repository’s merge-only branch update rule (`AGENTS.md`).
- **Phase 1 (`#250` / `fdu-3hha`):** Land on `main` (`0.8.x`) ahead of Stack `#521`
  (`#519`–`#526`). It touches no CLI, Python, golden, schema, or parity files, and
  prevents vanished directories from inflating `#522`’s `incomplete_dirs`. When merging
  from `main` into `#522`, update `DetachedIndexBuilder`’s replacement helper to pass
  `kind` and `ignored` to `add_nonfile_own`.
- **Phase 2 (`#252` / `fdu-e62s`):** Compatible with either landing order:
  - **Before `#519`–`#526` (`0.8.x`):** Ships `--now` / `Query.now` on `fdu.report/14`
    with `make semver-check` green; when `#525` merges from `main`, add `"now"` to
    `cli_graph_extraction.rs::ALLOWED` and forward `spec.read.now`.
  - **After `#519`–`#526` (`0.9.0`):** Preserves `fdu.report/15`, avoids merging CLI,
    Python, and Linux `deviations-python.diff` twice, and includes `#525`’s `--extract`
    `ALLOWED` support in one pass.
- Credit `@Jhon-L-Smith` via
  `Co-authored-by: Jhon-L-Smith <Jhon-L-Smith@users.noreply.github.com>` and reference
  `#517` and `#518` so those draft PRs can be closed once superseded.

## Testing Strategy

Give each distinct failure mode one focused regression test:

- **Part 1 (`#250`):**
  - Cold walks (`scan_into_index` at 1 and 4 workers including `--ignored=exclude` and
    `--ignored=only`, `scan_into_folded_index`, `scan_summary_fold`): directory vanish
    (`NotFound`), ordinary `ENOTDIR` replacement (asserting `dirs == 0` and `files == 1`
    on a single-child replacement fixture across `SummaryFold` and index routes),
    dangling-symlink `NotFound` replacement, vanished-parent `ENOTDIR` (assert
    `complete == false` and no fresh snapshot), directory-named-`.gitignore` replaced by
    `.gitignore` file (assert `complete == false` and no fresh snapshot), root
    `NotFound`/`NotADirectory` failure, folded-tree `newest_activity` repair on both
    clocks when the newest surviving file is outside the retained set, and
    parent-before-discovery flush regression test.
  - `reconcile_target_inner`, `reconcile_direct_parallel` (verifying single-`Op::Upsert`
    replacement survives `apply_deferred_reconcile` sorting), `pub fn revalidate`
    (verifying identical replay at `batch_size = 1` and large `batch_size` with
    `stale = 0`), and `OpenedIndex` discovery (verifying full `max_files` budget refusal
    and concurrent recreation returning `DiscoveryAnswer::Stale`).
  - Control-file races: exact `.gitignore` vanish (zero phantom entry, no stale rules),
    `.gitignore` + `.GITIGNORE` coexistence with canonical `.gitignore` removed before
    being read (first-read miss: complete, `.GITIGNORE` retained), and the order where
    `.gitignore` is read first and then vanishes before `.GITIGNORE` probes it
    (contradicting an earlier read in the same listing: `.GITIGNORE` retained,
    `complete == false`, no fresh snapshot).
  - Monotonic `ScanReport` / `ProgressTally` assertions alongside exact surviving
    `Index` and report totals; clean snapshot write and `--stale-ok` reload without
    phantom dirs.
  - Extend `linux_dents.rs`’s native counter test (`linux_dents.rs:1598-1622`) for
    `vanished_entries` on native success and on declined-listing portable retry (since
    walk hooks bypass `linux_dents`).
  - Run `make check`, `make cross-lint`, `make semver-check`, the
    [correctness runbook](../../guides/correctness-runbook.md), and the
    [Linux host gate](../../guides/linux-host-gate.md#when-it-runs), plus a dedicated
    `correctness` PR review (and `performance` review if hot-path walk costs change).
- **Part 2 (`#252`):**
  - `parse_instant` unit tests: RFC 3339 offsets, fractional `@epoch`, `@0.000000001`
    sub-tick behavior, signed `i64` endpoints (`@-9223372036.854775808`, `i64::MIN + 1`,
    `i64::MAX`), cross-platform identical hints for `1600-01-01T00:00:00Z` and
    `2300-01-01T00:00:00Z`, instant-specific malformed/relative hints (never suggesting
    `2h` or `now`), and multi-byte UTF-8 `parse_timestamp` regression test.
  - `Request::build`, `Request::read_held`, and `Request::validate_delivery` tests
    checking `named_refusal(..., axes.now_axis())`, `RequestError::WatchNow` across
    Rust, CLI, and Python `index.watch(WatchOptions(query=Query(now=...)))`, and
    preserving unpinned `Request::new` behavior.
  - `ReportRequest.age_reference` and Python `OpenedIndex.read(ReportProjection(...))`
    tests confirming unified `since`/`before`/`age_reference_ns`/`age_ns`/`ages` while
    `provenance.generated_at` remains `projection.generated_at` (and wall clock on CLI,
    `fdu.report()`, and `Index.report()`), plus typed
    `ReportRequest.age_reference = Some(...)` refusal on out-of-range instants across
    non-`ages` views while `None` stays unchanged.
  - Same-build snapshot reuse with two different `--now` pins asserting identical scan
    totals alongside shifted ages and windows; deterministic `--time=modified` CLI
    golden replayed cleanly through `make parity-check`.
  - Run `make check`, `make cross-lint`, and `make semver-check`.

## References

- [fdu Design Principles](../../architecture/fdu-design-principles.md)
- [fdu Engine Architecture](../../architecture/fdu-engine-architecture.md)
- [fdu Surface Architecture](../../architecture/fdu-surface-architecture.md)
- [Using fdu](../../../usage.md)
- [Machine Output](../../../machine-output.md)
- [Release Process](../../guides/release-process.md)
- [Correctness Runbook](../../guides/correctness-runbook.md)
- [Linux Host Gate](../../guides/linux-host-gate.md)
- Issues `#250` and `#252`; draft PRs `#517` and `#518` by `@Jhon-L-Smith`
- Tracking beads: epic `fdu-bl80` (`fdu-3hha`, `fdu-e62s`)
- Prior mid-walk vanish beads: `fdu-k2l5`, `fdu-g2uj`, `fdu-2q40`, `fdu-39m3`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
