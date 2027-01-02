# Plan: Producer-Level Vanished-Entry Handling and Three-Surface Reference Time

**Date:** 2027-01-01

**Author:** fdu project, incorporating design motivation from `@Jhon-L-Smith` (#517,
#518)

**Status:** Draft

## Overview

This plan addresses two focused issues on `main` (`0.8.x`) without breaking Rust public
SemVer or bumping the `fdu.report/14` machine-output schema:

1. **Mid-scan vanished entries (#250):** Handle non-root directories and `.gitignore`
   files that disappear or change kind between parent enumeration and open at the
   scan/reconcile producer boundary across every execution route, and record absorbed
   vanishes in `FDU_COUNTERS=1` diagnostics (`Counts.vanished_entries`).
2. **Pinned reference time (#252):** Surface `fdu-core`’s existing `Request.now` instant
   across all three surfaces—`fdu-core` (`ReadSpec.now` and `parse_instant`), the CLI
   (`--now <TIMESTAMP>`), and Python (`Query.now: str | None = None`)—with
   representability validation and `--watch` refusal owned once in `fdu-core`.

Both items are independent and ship as separate, focused pull requests targeting `main`
(or coordinated cleanly with any concurrent roadmap stack).

## Goals

- Live-tree scans and reconciliations no longer mark a report incomplete, exit `1`, or
  suppress snapshot writes when a transient non-root directory or `.gitignore` vanishes
  between parent listing and open.
- Every route (`Summary`, `Tree`/`FoldedIndex`, `FullIndex`, `reconcile`/`refresh`, and
  `OpenedIndex`) produces truthful totals with zero phantom empty directories retained
  in `Index` or persisted to snapshots.
- A directory replaced by a non-directory (`ENOTDIR`) between parent listing and
  `read_dir` is re-statted so its replacement file or symlink is recorded rather than
  silently dropped or miscounted as an empty directory.
- Absorbed mid-walk vanishes across files, directories, and `.gitignore` files increment
  a single `FDU_COUNTERS=1` counter (`Counts.vanished_entries`) for debugging without
  changing the report wire schema.
- Callers on all three surfaces (`fdu-core`, CLI, and Python) can pin the request’s
  reference instant (`now`) for deterministic tests, drift-free multi-query pipelines,
  and stale-snapshot capture-time inspection.
- Both changes preserve `fdu.report/14`, pass `make semver-check` for `0.8.x`, and pass
  the full `make check` and `make cross-lint` handoff gates.

## Non-Goals

- **No `status.vanished` wire field or `fdu.report/15` schema bump for #250.** Transient
  walk churn depends on how a run walked a live tree rather than describing the
  represented tree state; putting unpersisted walk churn in `status` would contradict
  path-independence across cold and `--stale-ok` routes and break exhaustive
  `ScanReport` and `TreeStatus` structs on `0.8.x`. If users later ask for report-level
  churn telemetry, it belongs in `provenance` alongside a planned minor release that
  marks those structs `#[non_exhaustive]`.
- **No suppression of `--analyze` `NotFound` errors on file open.** If a regular file
  vanishes between metadata scan and content analysis, the index still counts that
  file’s size while its lines, code, or words could not be read; keeping
  `complete: false` there remains truthful.
- **No filesystem time-travel semantics for `--now`.** Pinning `now` changes only the
  reference instant for relative time windows (`--since`, `--before`), `age_ns`, tree
  age columns, `--view ages` buckets, and `age_reference_ns`/`age_reference_at`. Files
  newer than `now` remain in the index with negative `age_ns` and fall in the `future`
  age band unless filtered with `--before now`. Provenance timestamps
  (`scan_started_at`, `generated_at`) stay real wall-clock instants.
- **No environment-variable clock override (`FDU_NOW`).** Hidden global state conflicts
  with `fdu`’s explicit `Request` model.
- **No `datetime` overload on `Query.now` yet.** Keeping Python’s `Query.now` as
  `str | None = None` matches the CLI grammar verbatim and can be widened additively
  later if needed.

## Background

### Issue #250 and Draft PR #517

A POSIX or Windows directory walk has no atomic tree snapshot and runs in stages:

1. `read_dir(parent)` lists child name `X`.
2. `stat(parent/X)` observes metadata.
3. For a directory `X`, a worker later runs `read_dir(parent/X)` (or opens `.gitignore`
   via `read_control_source`).

`fdu` already handles mid-walk `ENOENT` in two of those places: listed-child `stat`
returns `Ok(None)` in `missing_as_none` and `linux_dents::observe` (`fdu-k2l5`), and
progressive discovery ignores non-root `NotFound` and `NotADirectory` in
`OpenedIndex::discover_directory` (`fdu-g2uj`). One-shot walks and `reconcile` still
record `read_dir` `NotFound`/`NotADirectory` and `read_control_source` `NotFound` as
hard walk errors, turning transient build or test directories (such as `.tmpAbC123`)
into incomplete reports that exit `1` and skip snapshot persistence.

Draft PR #517 (`@Jhon-L-Smith`) highlighted the issue and proposed post-walk error
filtering (`finalize_scan_report`) plus `status.vanished` in `fdu.report/15`. Review
identified three structural problems with post-walk filtering:

1. **Phantom empty directories persisted to snapshots:** A subdirectory listed by its
   parent is inserted into `DetachedIndexBuilder`, `SummaryFold`, and `Index` (with
   `children_complete = true`) before descent.
   Stripping its `read_dir` error after the walk leaves a nonexistent empty directory in
   `Index` and `dirs`, marks the index `Complete` and `Fresh`, and writes that phantom
   directory into cached snapshots.
2. **`ENOTDIR` misclassified as vanished:** `ENOTDIR` on `read_dir(sub)` means `sub` was
   replaced by a file or symlink that still exists; dropping the error both keeps a
   phantom directory and silently loses the replacement file’s bytes.
3. **Cross-route drift, SemVer break, and schema churn:** `reconcile`/`refresh` did not
   apply the filter, `Index.vanished` stayed stale across `refresh()`, vanished files
   were never counted because `missing_as_none` swallowed them, `walk_issue_kind_rank`
   collided `NotADirectory` with generic I/O errors at rank `5`, and adding public
   fields to exhaustive `ScanReport` and `TreeStatus` broke `0.8.x` SemVer.

### Issue #252 and Draft PR #518

`fdu-core` already models reference time explicitly as `Request.now: SystemTime`
([fdu-design-principles.md](../../architecture/fdu-design-principles.md), “Caching
Improves Performance, Never Semantics”), and `fdu.report/14` already serializes
`age_reference_ns` and `age_reference_at`. Both the CLI and Python surfaces currently
hardcode `SystemTime::now()`, preventing callers from pinning `now` in deterministic
CLI/Python tests, drift-free multi-command pipelines, or `--stale-ok` inspections of
archived snapshots.

Draft PR #518 (`@Jhon-L-Smith`) proposed a CLI-only `--now` flag.
Review identified three gaps:

1. **Surface parity violation:** Adding `--now` only in `crates/fdu/src/cli.rs` violates
   “the command line invents nothing” and breaks Python parity (`make parity-check`).
2. **Validation gaps:** Out-of-range timestamps silently produced
   `age_reference_ns: null` and `age_ns: null` (or blamed `--view`/`--since`), and
   `--watch --now` was guarded only in `cli.rs` rather than
   `Request::validate_delivery`.
3. **Clock-basis caveat:** `fdu` defaults to `--time=changed` (inode `ctime`), which
   POSIX userspace cannot forge with `touch`. Deterministic fixtures using `--now`
   require `--time=modified` (or computing `--now` relative to fixture creation time).

## Design

### Part 1: Producer-Level Vanished-Entry Handling (#250)

#### Approach

Handle non-root disappearance and directory-to-non-directory replacement directly at the
walk and reconcile producer boundary, never by deleting errors after the walk:

- **Root failures stay fatal/incomplete.** An `ENOENT` or `ENOTDIR` on the scan root
  itself (`rel_dir.as_os_str().is_empty()`) remains an ordinary error and never triggers
  vanish handling.
- **Non-root `list_directory` / `fs::read_dir` returning `NotFound`:**
  - Do not push an error to `report.errors`.
  - Increment `Counts.vanished_entries`.
  - Retract the phantom directory from the consumer:
    - **Streaming and summary walks** (`scan_internal` serial walk, `StreamingEmission`,
      and `SummaryFold`): emit `Op::Remove { path: rel_dir }`. Update
      `SummaryFold::observe` (`crates/fdu-core/src/execution.rs`) so `Op::Remove` for a
      previously counted directory decrements `self.all.dirs` (and
      `controls.unignored.dirs` when unignored, plus removes `path` from
      `controls.ignored_heads`). Because `SummaryFold` processes directory listings
      before descendant listings, tracking only whether an emitted directory was
      classified as ignored (or re-running `controls.classify` on the removed directory
      path before clearing `ignored_heads`) keeps the common case zero-overhead.
    - **Detached cold walks** (`scan_into_index` and `scan_into_folded_index` via
      `DetachedEmission` and `DetachedIndexBuilder`): send a dedicated
      `WalkMessage::DirectoryVanished { path: PathBuf, replacement: Option<(EntryKind, Attrs)> }`
      (or equivalent typed message) to `DetachedIndexBuilder`. Before
      `keep_largest_files()` and the bottom-up roll-up finish pass, the builder retracts
      `path` from its parent’s children, `directory_ids`, and parent direct `dirs`
      roll-up.
    - **Reconciliation** (`reconcile_target_inner` and `reconcile_direct_parallel` in
      `crates/fdu-core/src/scan.rs`): emit
      `ObservationOp::if_state(Op::Remove { path: rel_dir }, baseline)` plus
      `Op::ControlRemove` if `had_control`, and skip pushing a walk error.
    - **Progressive discovery** (`OpenedIndex::discover_directory` in
      `crates/fdu-core/src/opened.rs`): when non-root `list_directory` fails with
      `NotFound`, commit an `Op::Remove` (and `ControlRemove` if needed) rather than
      silently leaving a stale incomplete directory in the opened index, and bump
      `Counts.vanished_entries`.
- **Non-root `list_directory` / `fs::read_dir` returning `NotADirectory`:**
  - Re-stat `abs_dir` using `observe_path_entering` (honoring `follow_symlinks` and
    `one_filesystem` admission rules).
  - If re-stat observes a **non-directory** (`File`, `Symlink`, or `Other`):
    - Run `admission::decide` (and `one_filesystem` checks).
    - Increment `Counts.vanished_entries`.
    - Retract the phantom directory and, if admitted as `Retain`, record the replacement
      entry (`Op::Remove` and `Op::Upsert` on streaming, reconcile, and opened paths;
      `replacement: Some((kind, attrs))` in `DetachedIndexBuilder`, updating
      `total_bytes`, `total_allocated`, `ext_id`, `TreeFold::offer`, and parent direct
      roll-up, and calling `report.observe(kind, attrs)` so `files_walked` and
      `bytes_walked` stay exact).
      If the replacement is a retained `.gitignore` (`ControlOnly` or `Retain`), read
      its control state as usual.
  - If re-stat returns **`NotFound`**: treat identically to `NotFound` above (retract
    the phantom directory, increment `Counts.vanished_entries`, no error).
  - If re-stat observes **`Dir`** (raced back to a directory) or returns **any other
    error** (`PermissionDenied`, `EIO`, etc.): record the real `Error::io` so failures
    are never masked.
- **Control file `NotFound` in `read_control_source`:**
  - When `open_control_file(absolute)` in `crates/fdu-core/src/scan.rs` returns
    `ErrorKind::NotFound`, increment `Counts.vanished_entries` and return
    `Ok(Some(Op::ControlRemove { path }))` (or `Ok(None)` when no prior control
    existed), matching `look_up_control`.
- **Unified `FDU_COUNTERS=1` diagnostic counter:**
  - Add `pub vanished_entries: u64` to `#[non_exhaustive] pub struct Counts` in
    `crates/fdu-core/src/counters.rs`, rendered under `"filesystem operations"` as
    `"vanished entries skipped"`.
  - Bump `vanished_entries` at every vanish-absorption point: `missing_as_none`
    (listed-child stat `NotFound`), `linux_dents::observe` (`ENOENT` on child stat),
    non-root `list_directory` `NotFound`/`NotADirectory` handling across cold walks,
    `reconcile`, and `OpenedIndex`, and `read_control_source` `NotFound`.

#### Components and API Changes (Part 1)

- `crates/fdu-core/src/counters.rs`: add `pub vanished_entries: u64` to
  `#[non_exhaustive] Counts` and its `ZERO`, `rows()`, `add_assign`, and merge helpers.
- `crates/fdu-core/src/scan.rs` and `crates/fdu-core/src/scan/linux_dents.rs`: handle
  non-root `NotFound` and `NotADirectory` (with re-stat) across serial walk, concurrent
  streaming/detached walks, `reconcile_target_inner`, `reconcile_direct_parallel`,
  `read_control_source`, and `missing_as_none`.
- `crates/fdu-core/src/index.rs`: add retraction and replacement support on
  `DetachedIndexBuilder` (for `FullIndex`, `FoldedIndex`, and `TreeFold`).
- `crates/fdu-core/src/execution.rs`: handle `Op::Remove` (and directory-to-entry
  replacement) in `SummaryFold::observe`.
- `crates/fdu-core/src/opened.rs`: retract vanished directories and re-stat `ENOTDIR` in
  `discover_directory`, bumping `vanished_entries`.
- **SemVer and schema impact:** Strictly additive (`Counts` is `#[non_exhaustive]`);
  `ScanReport`, `TreeStatus`, and `fdu.report/14` are unchanged.

### Part 2: Three-Surface Reference Time `--now` / `Query.now` (#252)

#### Approach

Expose `fdu-core`’s existing `Request.now` cleanly through the shared `ReadSpec` grammar
and validate all boundaries once inside `fdu-core`:

- **Single strict absolute-instant parser (`parse_instant`):**
  - Add `pub fn parse_instant(input: &str) -> Result<SystemTime>` alongside `parse_when`
    in `crates/fdu-core/src/query/query_values.rs`.
  - Accepts the exact absolute timestamp forms `parse_when` already accepts: RFC 3339
    with explicit UTC offset (`2026-08-10T18:22:31Z`, `2026-08-10T18:22:31.123+02:00`)
    and `@<seconds>[.<nanos>]` Unix epoch timestamps.
  - Rejects empty strings, relative ages (`7d`, `2h`), and `"now"` with a clear hint
    naming RFC 3339 and `@epoch`.
  - Validates `system_time_to_nanos(instant).is_some()` up front so timestamps outside
    the representable `i64` nanosecond range (roughly years 1677–2262) are rejected at
    parse time on the `--now` / `now` axis rather than producing
    `age_reference_ns: null` or blaming `--view ages` / `--since`.
  - Fix the pre-existing UTF-8 byte-slice panic in `parse_timestamp` (`&value[..4]` on
    multi-byte input containing `-` or `:`) by checking `value.is_ascii()` before
    slicing.
- **Shared `ReadSpec` and `Request` integration (`fdu-core`):**
  - Add `pub now: Option<&'a str>` to `#[non_exhaustive] pub struct ReadSpec<'a>`
    (defaulting to `None` in `ReadSpec::new()`).
  - Add `pub const fn now_axis(&self) -> &'static str` on `AxisNames` (returning
    `"--now"` for flag-style `AxisNames` and `"now"` for field-style `AxisNames`) so
    exhaustive `AxisNames` preserves `0.8.x` SemVer compatibility.
  - Add private `now_pinned: bool` on `Request` (beside private `origin: Origin`), set
    to `true` when `ReadSpec.now.is_some()` (and optionally via a new additive method
    `Request::with_pinned_now(self) -> Self` for Rust callers using `Request::new`).
  - In `Request::build` and `Request::read_held`: resolve
    `let effective_now = match spec.now { Some(raw) => parse_instant(raw)...?, None => now };`
    before calling `build_query(..., effective_now, axes)` so `--since`, `--before`,
    `age_ns`, `--view ages`, and `age_reference_ns` all use the single resolved instant.
  - Add `RequestError::WatchNow` to `#[non_exhaustive] pub enum RequestError` and refuse
    `self.now_pinned` inside `Request::validate_delivery` when
    `delivery.watch.is_some()`, so Rust, CLI, and Python emit the same refusal (in each
    surface’s own axis vocabulary).
- **CLI surface (`crates/fdu/src/cli.rs`):**
  - Add `--now <TIMESTAMP>` under `Args`, pass `now: args.now.as_deref()` into
    `ReadSpec`, and remove any CLI-local duplication of watch or parsing rules.
  - Ensure `--extract` rejects `--now` cleanly if graph extraction does not take report
    age-reference flags (matching how `--extract` validates report-only flags, with no
    unreachable dead branches).
  - Update `--help`, `--docs`, `crates/fdu/src/skills/SKILL.md`, and
    `docs/project/architecture/fdu-surface-architecture.md` (keeping the Six Axes
    description consistent) with two concise caveats: `--now` sets the age and relative
    window reference instant (not filesystem time-travel), and deterministic fixtures
    should pass `--time=modified` because OSes do not let userspace forge inode `ctime`.
- **Python surface (`crates/fdu-py`):**
  - Add `now: str | None = None` to `Query` in `crates/fdu-py/python/fdu/_models.py`.
  - Forward `"now": query.now` in `_query_kwargs(query)` in
    `crates/fdu-py/python/fdu/_api.py` and thread `now: Option<&str>` into `ReadSpec` in
    `crates/fdu-py/src/lib.rs` (`report_once`, `Index.report_handle`, `Watch` setup, and
    `OpenedIndex` report read if it reads `ReadSpec`).
  - Wire `--now` in `tests/parity/py/parity_cli.py` so the shared golden corpus replays
    `--now` identically through both CLI and Python with zero new unclassified parity
    deviations.

#### Components and API Changes (Part 2)

- `crates/fdu-core/src/query/query_values.rs`: add
  `pub fn parse_instant(&str) -> Result<SystemTime>` and fix non-ASCII slicing in
  `parse_timestamp`.
- `crates/fdu-core/src/query/query_request.rs`: add `ReadSpec.now`, private
  `Request.now_pinned`, `Request::with_pinned_now`, `RequestError::WatchNow`, and
  delivery refusal in `Request::validate_delivery`.
- `crates/fdu-core/src/query/query_report.rs`: add `AxisNames::now_axis(&self)`.
- `crates/fdu/src/cli.rs` and `crates/fdu/src/skills/SKILL.md`: add `--now`, update
  help/docs/skill text.
- `crates/fdu-py/python/fdu/_models.py`, `crates/fdu-py/python/fdu/_api.py`,
  `crates/fdu-py/src/lib.rs`: add `Query.now: str | None = None` and native wiring.
- `tests/parity/py/parity_cli.py` and `tests/golden/`: add `--now` golden coverage
  (using `--time=modified` with fixed fixture mtimes) and Python parity support.
- **SemVer and schema impact:** Strictly additive (`ReadSpec` and `RequestError` are
  `#[non_exhaustive]`; `AxisNames` gains a method, not a field; `Query.now` defaults to
  `None`); `fdu.report/14` is unchanged.

## Implementation Plan

Two independent phases, one focused PR each, targeting `main`:

### Phase 1: Producer-Level Vanished-Entry Handling (#250, `fdu-3hha`)

- [ ] Add `Counts.vanished_entries` to `crates/fdu-core/src/counters.rs` and wire
  `rows()`, merge, and CLI `FDU_COUNTERS=1` output.
- [ ] Implement non-root `NotFound` retraction and `NotADirectory` re-stat replacement
  in `DetachedIndexBuilder` (`index.rs`), `SummaryFold` (`execution.rs`), serial and
  concurrent streaming/detached walks (`scan.rs`), `reconcile_target_inner` and
  `reconcile_direct_parallel` (`scan.rs`), `read_control_source` (`scan.rs`), and
  `OpenedIndex::discover_directory` (`opened.rs`), bumping `vanished_entries` (including
  `missing_as_none` and `linux_dents::observe`).
- [ ] Add unit and integration tests covering vanished directories (1 and N workers),
  `ENOTDIR` directory-replaced-by-file, vanished `.gitignore`, root disappearance still
  failing, `Summary`/`Tree`/`FullIndex` equivalence, warm `reconcile` and `refresh()`,
  snapshot persistence without phantom dirs, and `FDU_COUNTERS=1` reporting.
- [ ] Run `make check`, `make cross-lint`, and `make semver-check`; open PR crediting
  `@Jhon-L-Smith` (`Co-authored-by:`) and referencing `#250` and `#517`.

### Phase 2: Three-Surface Reference Time `--now` / `Query.now` (#252, `fdu-e62s`)

- [ ] Add `parse_instant` (with `i64`-nanos validation and non-ASCII `parse_timestamp`
  fix), `ReadSpec.now`, `AxisNames::now_axis`, `Request.now_pinned` /
  `Request::with_pinned_now`, and `RequestError::WatchNow` in `fdu-core`.
- [ ] Wire `--now` in `crates/fdu/src/cli.rs` and `Query.now: str | None = None` in
  `crates/fdu-py` (`_models.py`, `_api.py`, `src/lib.rs`) plus
  `tests/parity/py/parity_cli.py`.
- [ ] Update CLI `--help`, `--docs`, `SKILL.md`, and surface docs; add Rust, Python, and
  golden tests (RFC 3339, `@epoch`, relative `--since`/`--before`, `--view ages`
  including `future` band, stale-snapshot capture-time query, out-of-range and
  relative-age rejections, `--watch --now` refusal across CLI and Python).
- [ ] Run `make check`, `make cross-lint`, and `make semver-check`; open PR crediting
  `@Jhon-L-Smith` (`Co-authored-by:`) and referencing `#252` and `#518`.

## Testing Strategy

- **Part 1 (#250):**
  - Hook-driven tests in `crates/fdu-core/src/scan.rs` simulating real directory
    disappearance (`NotFound`) and atomic directory-to-file replacement
    (`NotADirectory`) between parent listing and `read_dir` on:
    - cold `scan_into_index` (1 worker and 4 workers),
    - `scan_into_folded_index` (`RetainedState::Tree`),
    - `scan_summary_fold` (`RetainedState::Summary`),
    - `reconcile` / `fdu::refresh` (serial and parallel),
    - `OpenedIndex` progressive discovery.
  - Assert `status.complete == true`, exact `dirs`/`files`/`bytes` (zero phantom
    directories; replacement file bytes counted on `ENOTDIR`), clean snapshot write and
    `--stale-ok` reload without phantom directories, root `NotFound`/`NotADirectory`
    still failing, and `Counts.vanished_entries` incremented accurately.
  - Verify existing `tests/path_independence` matrix stays green.
- **Part 2 (#252):**
  - Rust unit tests for `parse_instant` (valid RFC 3339 offsets, fractional `@epoch`,
    pre-1970 epoch, rejection of `"now"`, `"7d"`, malformed inputs, non-ASCII UTF-8
    inputs, and out-of-`i64`-nanos years like `1600-01-01T00:00:00Z` and
    `2300-01-01T00:00:00Z`).
  - `Request::validate_delivery` tests verifying `RequestError::WatchNow` on Rust, CLI,
    and Python.
  - Deterministic golden test (`tests/golden/`) using `--time=modified` and fixed file
    mtimes verifying exact `age_reference_ns`, `age_reference_at`, `age_ns`, `--since`,
    `--before`, and `--view ages` buckets (including `future` when `file_time >= now`),
    replayed cleanly through `make parity-check`.
  - Python tests (`crates/fdu-py/tests/`) covering `Query(now=...)` on `fdu.report()`,
    `Index.report()`, `--stale-ok` capture-time query, and
    `WatchOptions(query=Query(now=...))` raising `InvalidArgumentError`.
- **Handoff gates for both PRs:** `make check`, `make cross-lint`, and
  `make semver-check` in dedicated per-worktree Cargo target directories.

## Rollout Plan

- Land this plan spec PR first to align scope and coordination with concurrent stacks.
- Ship Phase 1 (#250) and Phase 2 (#252) as separate, self-contained PRs on `main` for
  `0.8.x` (no schema or SemVer break).
- Credit `@Jhon-L-Smith` via
  `Co-authored-by: Jhon-L-Smith <Jhon-L-Smith@users.noreply.github.com>` and link `#517`
  and `#518` so those draft PRs can be closed cleanly once superseded.

## Open Questions

- **Coordination with the `#519`–`#526` roadmap stack:** Verify before starting Phase 1
  and Phase 2 whether any file or API surface in `#519`–`#526` (for example `ReadSpec`,
  `Query`, `opened.rs`, or `fdu.report/15` in `#522`) interacts with these two phases
  and whether `#250`/`#252` should land before or independently of that stack.

## References

- [fdu Design Principles](../../architecture/fdu-design-principles.md)
- [fdu Engine Architecture](../../architecture/fdu-engine-architecture.md)
- [fdu Surface Architecture](../../architecture/fdu-surface-architecture.md)
- [Release Process](../../guides/release-process.md)
- Issues `#250` and `#252`; draft PRs `#517` and `#518` by `@Jhon-L-Smith`
- Tracking beads: epic `fdu-bl80` (`fdu-3hha`, `fdu-e62s`)
- Prior mid-walk vanish beads: `fdu-k2l5`, `fdu-g2uj`, `fdu-2q40`, `fdu-39m3`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
