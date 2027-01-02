# Plan: Producer-Level Vanished-Entry Handling and Three-Surface Reference Time

**Date:** 2027-01-01

**Author:** fdu project, incorporating design motivation from `@Jhon-L-Smith` (#517,
#518)

**Status:** In Review (Review A addressed)

## Overview

This plan addresses two focused issues without breaking `0.8.x` Rust public SemVer or
bumping the `fdu.report/14` machine-output schema:

1. **Mid-scan vanished entries (#250):** Handle non-root directories and `.gitignore`
   files that disappear or change kind between parent enumeration and open at the scan,
   reconcile, and revalidate producer boundary across every execution route, and record
   absorbed vanishes in `FDU_COUNTERS=1` diagnostics (`Counts.vanished_entries`).
2. **Pinned reference time (#252):** Surface `fdu-core`’s existing `Request.now` instant
   across all three surfaces—`fdu-core` (`ReadSpec.now`, `parse_instant`, and
   `ReportRequest.age_reference`), the CLI (`--now <TIMESTAMP>`), and Python
   (`Query.now: str | None = None`, including `OpenedIndex` `ReportProjection`)—with
   representability validation and `--watch` refusal owned once in `fdu-core`.

Both items are independent and ship as separate, focused pull requests, coordinated
explicitly with the concurrent Stack `#521` (`#519`–`#526`) roadmap work.

## Goals

- Live-tree scans, reconciliations, and revalidations no longer mark a report
  incomplete, exit `1`, or suppress snapshot writes when a transient non-root directory
  or `.gitignore` vanishes between parent listing and open.
- Every route (`Summary`, `Tree`/`FoldedIndex`, `FullIndex`, `reconcile`/`refresh`,
  `revalidate`, and `OpenedIndex`) produces truthful totals with zero phantom empty
  directories or phantom `.gitignore` entries retained in `Index` or persisted to
  snapshots.
- A directory replaced by a non-directory (`NotADirectory` or a dangling symlink
  returning `NotFound` from `read_dir`) between parent listing and directory open is
  re-statted once via `observe_path_entering` so its replacement file or symlink is
  recorded according to admission and population rules rather than silently dropped or
  miscounted as an empty directory.
- Absorbed mid-walk vanishes across files, directories, and `.gitignore` files increment
  a single `FDU_COUNTERS=1` counter (`Counts.vanished_entries`) for debugging without
  changing the report wire schema.
- Callers on all three surfaces (`fdu-core`, CLI, and Python, including `OpenedIndex`
  `ReportProjection`) can pin the request’s reference instant (`now`) for deterministic
  tests, drift-free multi-query pipelines, and stale-snapshot capture-time inspection.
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
  (`scan_started_at`, `generated_at`) stay real wall-clock instants (or, on
  `OpenedIndex` `ReportProjection`, the caller-supplied `projection.generated_at`).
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
3. For a directory `X`, a worker later probes `<parent/X>/.gitignore` (on narrowed
   populations) and runs `read_dir(parent/X)` (or opens `.gitignore` via
   `read_control_source`).

`fdu` already handles mid-walk `ENOENT` in two of those places: listed-child `stat`
returns `Ok(None)` in `missing_as_none` and `linux_dents::observe` (`fdu-k2l5`), and
progressive discovery ignores non-root `NotFound` and `NotADirectory` in
`OpenedIndex::discover_directory` (`fdu-g2uj`). One-shot walks, `reconcile`, and
`revalidate` still record `read_dir` `NotFound`/`NotADirectory` and
`read_control_source` `NotFound` as hard walk errors, turning transient build or test
directories (such as `.tmpAbC123`) into incomplete reports that exit `1` and skip
snapshot persistence.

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
3. **Cross-route drift, SemVer break, and schema churn:** `reconcile`, `refresh`, and
   `revalidate` did not apply the filter, `Index.vanished` stayed stale across
   `refresh()`, vanished files were never counted because `missing_as_none` swallowed
   them, `walk_issue_kind_rank` collided `NotADirectory` with generic I/O errors at rank
   `5`, and adding public fields to exhaustive `ScanReport` and `TreeStatus` broke
   `0.8.x` SemVer.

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
walk, reconcile, and revalidate producer boundary, never by deleting errors after the
walk:

- **Root failures stay fatal and incomplete.** An `ENOENT` or `ENOTDIR` on the scan root
  itself (`rel_dir.as_os_str().is_empty()`) remains an ordinary error and never triggers
  vanish handling.
- **Narrowed-population control probes (`look_up_control`):**
  - Narrowed-population walks (`--ignored=exclude` and `--ignored=only`) in
    `scan_internal`, `revalidate`, and `reconcile_target_inner` probe
    `<abs_dir>/.gitignore` via `read_directory_control` and `look_up_control` before
    calling `list_directory(&abs_dir)`.
  - Update `look_up_control` (`crates/fdu-core/src/scan.rs`) to treat
    `ErrorKind::NotADirectory` identically to `ErrorKind::NotFound` by returning
    `Ok(None)`. When `abs_dir` is replaced by a file, the control probe no longer marks
    the report incomplete or inserts `rel_dir` into `unreadable_controls` before
    `list_directory` handles the replacement.
- **Unified non-root `list_directory` / `fs::read_dir` `NotFound` and `NotADirectory`
  handling:**
  - On any non-root `NotFound` or `NotADirectory` from `list_directory` /
    `fs::read_dir`, run a single non-following `observe_path_entering(&abs_dir)` check:
    - **`Err(NotFound | NotADirectory)` (vanished directory or vanished/file-replaced
      parent):** Do not push an error to `report.errors`, increment
      `Counts.vanished_entries`, and retract the phantom directory along the active
      consumer route below.
      Treating `Err(NotADirectory)` as vanished avoids recording a hard `Error::io` when
      an ancestor `parent` was replaced by a file while `parent/sub` was queued.
    - **`Ok((kind, attrs, _))` with `!kind.is_dir()` (replacement entry):** Handles both
      `NotADirectory` file/symlink replacements and dangling symlink replacements (where
      `fs::read_dir` follows the symlink and returns `NotFound`). Increment
      `Counts.vanished_entries`, evaluate `admission::decide` (without non-directory
      `one_filesystem` filtering, which governs directory descent only), and apply
      `population_prunes` on narrowed-population walks so unignored replacement files
      are not inserted under `--ignored=only`. If admitted as `Retain`, record the
      replacement entry; if `Reject` or `ControlOnly`, retract the phantom directory
      without inserting an entry.
      If the replacement is a `.gitignore` file (`Retain` or `ControlOnly`), read its
      control state as usual.
    - **`Ok((EntryKind::Dir, ..))` or any other error (`PermissionDenied`, `EIO`,
      etc.):** Record the real `Error::io` so genuine failures or directories that raced
      back into existence are never masked.
- **Route-specific retraction and replacement mechanics:**
  - **Streaming walks and `SummaryFold` (`scan_internal` serial walk,
    `StreamingEmission`, `Index::prepare_scanner_batch`, and `SummaryFold`):**
    - Ensure `StreamingEmission::publish_before_discovery` flushes parent `Op::Upsert`
      batches before enqueueing child directories on all streaming modes so a child
      worker’s `Op::Remove` never outruns its parent’s `Op::Upsert`.
    - Clean up `begin_directory` framing on `read_walk_directory` error paths so
      `StreamingEmission` preserves `send_if_full` and `finish_directory` framing and
      `DetachedEmission` never pushes an empty `DetachedDirectory`.
    - In `Index::prepare_scanner_batch` (`crates/fdu-core/src/index.rs`), fall back to
      `prepare_observation` whenever a `ScannerBatch` contains `Op::Remove` (matching
      the existing `replaces_kind` fallback).
      Narrowed-population cold scans (`scan_into_index_with_scanner` to
      `Index::apply_scanner_baseline`) and all streaming index consumers then accept
      vanish retractions without hitting `Error::UnsupportedScanConfig` or
      `unreachable!` in `reduce_prepared`.
    - In `SummaryFold::observe` (`crates/fdu-core/src/execution.rs`), handle
      `Op::Remove` for a previously counted directory using a non-mutating
      `SummaryControls::is_ignored_dir` check (or
      `ignored_heads.remove(path) || parent_ignored(parent)` without calling mutating
      `SummaryControls::classify`), clear `controls.parent = None` whenever removing
      from `ignored_heads`, and decrement `self.all.dirs` (and `controls.unignored.dirs`
      when unignored) with `saturating_sub(1)`. When an `ENOTDIR` replacement turns a
      directory named `.gitignore` into a `.gitignore` file after siblings in its parent
      were already folded, mark `ignored_unverified = true` in `SummaryFold` because
      `SummaryFold` retains no per-entry records to reclassify.
  - **Detached cold walks (`scan_into_index` and `scan_into_folded_index` via
    `DetachedEmission` and `DetachedIndexBuilder`):**
    - Send a typed
      `WalkMessage::DirectoryVanished { path: PathBuf, replacement: Option<(EntryKind, Attrs)> }`
      message to `DetachedIndexBuilder`.
    - Make `DirectoryVanished` idempotent when `directory_ids.remove(path)` returns
      `None`, safely handling `repeated_directories`.
    - Do not recycle freed arena slots during detached builds (preserving
      `debug_assert!(parent.idx() < child.idx())` in `merge_detached_descendants`).
      Update `DetachedIndexBuilder::finish()` and `keep_largest_files()` to skip
      `Slot::Free` and read each live entry’s actual `generation` instead of hardcoding
      `EntryId::at(slot, 0)`.
    - When retracting a directory, remove it from its parent’s `Sorted` children (in
      both full mode and folded mode where `self.tree.is_some()` and replacement regular
      files go through `TreeFold::offer` rather than immediate entry allocation),
      decrement parent direct `dirs` while respecting lazy `unignored`, and record the
      retracted parent ID. Before bottom-up propagation, recompute every retracted
      parent’s `newest_activity` from its surviving direct children plus
      `TreeFold.folded[parent.idx()]`.
    - On `ENOTDIR` replacements, reclassify the replacement entry using its new
      `kind.is_dir()` (so directory-only `.gitignore` rules such as `tmp/` no longer
      match a replacement file or symlink), and update `total_bytes`, `total_allocated`,
      `ext_id`, `TreeFold::offer`, and parent direct roll-ups.
      On late `.gitignore` `ENOTDIR` control upserts (when a directory named
      `.gitignore` is replaced by a `.gitignore` file), reclassify the parent subtree
      and refresh pending `directory_ids` `Arc<ControlChain>` entries so siblings
      reflect the new rules and
      `debug_assert!(chain.same_as(&self.index.controls.chain_for(path)))` holds.
  - **Reconciliation and revalidation (`reconcile_target_inner`,
    `reconcile_direct_parallel`, and `pub fn revalidate` in
    `crates/fdu-core/src/scan.rs`):**
    - Include `pub fn revalidate` (`crates/fdu-core/src/scan.rs:5872-6060`) alongside
      `reconcile_target_inner` and `reconcile_direct_parallel` (`reconcile_wave_worker`)
      in unified vanish and replacement handling.
    - For `Retain` `ENOTDIR` replacements on reconcile, revalidate, and opened paths,
      emit **only** `Op::Upsert` (never `Op::Remove` followed by `Op::Upsert`).
      `Index::apply` already replaces an existing `Dir`, drops its subtree, and calls
      `projected.remove_subtree(path)` on a non-`Dir` `Op::Upsert`, whereas
      `apply_deferred_reconcile` sorts `Op::Upsert` before `Op::Remove` and would delete
      the newly inserted replacement file if both operations were emitted.
      Emit `Op::Remove` (plus `Op::ControlRemove` if `had_control`) only on vanish or
      when a replacement is `Reject` or `ControlOnly`.
    - Preserve each lane’s actual commit shape: `reconcile_target_inner` emits
      conditional `ObservationOp::if_state` operations, whereas
      `reconcile_direct_parallel` (`reconcile_wave_worker`) emits unconditional
      `Vec<Op>` operations.
      In `reconcile_wave_worker`, short-circuit `NotFound` and `NotADirectory`
      immediately before the post-listing `listed_incomplete` and `known` cleanup tail
      so vanished directories are neither marked complete in `listed_incomplete` nor
      followed by redundant child removals.
  - **Progressive discovery (`OpenedIndex::discover_directory` in
    `crates/fdu-core/src/opened.rs`):**
    - On non-root `NotFound` or `NotADirectory` from `list_directory`, run the unified
      `observe_path_entering` check and bump `Counts.vanished_entries`.
    - Commit vanish retractions (`Op::Remove`, plus `Op::ControlRemove` if needed) and
      `ENOTDIR` replacements (`Op::Upsert` alone for `Retain`; `Op::Remove` for `Reject`
      or `ControlOnly`) as conditional `ObservationOp::if_state` operations via
      `IndexHandle::apply_discovery` / `apply` against the expected state of
      `directory.path` (never unconditionally via `apply_scanner_discovery_bounded`),
      treating precondition mismatch as `DiscoveryAnswer::Stale` and handling
      `DiscoveryAnswer::Stopped` cleanly so a concurrently recreated directory is never
      overwritten.
- **Control file `NotFound` in `read_control_source`:**
  - When `open_control_file(absolute)` in `crates/fdu-core/src/scan.rs` returns
    `ErrorKind::NotFound`, increment `Counts.vanished_entries` and return a distinct
    vanished outcome rather than an ambiguous `Ok(Some(Op::ControlRemove))`.
  - Remove the `ControlSpelling::Variant`-only guard on `Op::ControlRemove` in
    `reconcile_wave_worker` (`crates/fdu-core/src/scan.rs:7349`) and retract or avoid
    emitting the phantom `.gitignore` file `Op::Upsert` across cold walks
    (`scan_internal`, `record_walk_entry`), reconciliation (`reconcile_target_inner`,
    `reconcile_wave_worker`), and `revalidate`, while emitting `Op::ControlRemove`
    whenever a prior control existed so neither a phantom `.gitignore` file entry nor
    stale ignore rules survive.
- **`ScanReport` accounting:**
  - `ScanReport.entries` remains a monotonic observation counter (counting directories
    observed during parent enumeration plus replacement entries re-statted on
    `ENOTDIR`), while `Index` totals and `ScanReport.files_walked`, `bytes_walked`, and
    `allocated_walked` reflect surviving and replacement entries (calling
    `report.observe(kind, attrs)` for admitted replacements).
- **Unified `FDU_COUNTERS=1` diagnostic counter:**
  - Add `pub vanished_entries: u64` to `#[non_exhaustive] pub struct Counts` in
    `crates/fdu-core/src/counters.rs`, rendered under `"filesystem operations"` as
    `"vanished entries skipped"`, and update `Counts::ZERO`, `Counts::rows()`,
    `Counts::add`, and `GlobalCounts::{new, add, snapshot, reset}`.
  - Buffer `vanished_entries: u64` inside `linux_dents::Counts`
    (`crates/fdu-core/src/scan/linux_dents.rs`) and flush it in `Reader::read` only on
    complete native success (never bumping `crate::counters` inside
    `linux_dents::observe`, preserving the no-double-count invariant on portable retry).
  - Bump `vanished_entries` at every other vanish-absorption point: `missing_as_none`,
    non-root `list_directory` `NotFound` and `NotADirectory` handling across cold walks,
    `reconcile`, `revalidate`, and `OpenedIndex`, and `read_control_source` `NotFound`.

#### Components and API Changes (Part 1)

- `crates/fdu-core/src/counters.rs`: add `pub vanished_entries: u64` to
  `#[non_exhaustive] Counts` and update `Counts::ZERO`, `Counts::rows()`, `Counts::add`,
  and `GlobalCounts::{new, add, snapshot, reset}`.
- `crates/fdu-core/src/scan/linux_dents.rs`: buffer `vanished_entries: u64` inside
  `linux_dents::Counts` and flush in `Reader::read` on complete native success only.
- `crates/fdu-core/src/scan.rs`: unify non-root `NotFound` and `NotADirectory` handling
  via `observe_path_entering`, treat `NotADirectory` as `Ok(None)` in `look_up_control`,
  flush parent batches in `StreamingEmission::publish_before_discovery`, clean up
  `begin_directory` framing on error paths, short-circuit `reconcile_wave_worker`, emit
  single-`Op::Upsert` `ENOTDIR` replacements on reconcile and revalidate paths, cover
  `pub fn revalidate`, return a distinct vanished outcome from `read_control_source`
  (removing the `Variant`-only guard at `scan.rs:7349` and preventing phantom
  `.gitignore` upserts), and bump `vanished_entries` in `missing_as_none`.
- `crates/fdu-core/src/index.rs`: fall back to `prepare_observation` in
  `Index::prepare_scanner_batch` when a `ScannerBatch` contains `Op::Remove`; add
  retraction and replacement support on `DetachedIndexBuilder` (no slot recycling during
  detached builds, `Slot::Free` and actual-generation reads in `finish()` and
  `keep_largest_files()`, retracted-parent `newest_activity` repair across surviving
  children and `TreeFold.folded`, `kind.is_dir()` reclassification, late `.gitignore`
  subtree reclassification and `directory_ids` `Arc<ControlChain>` refresh, and
  idempotent handling of `repeated_directories`).
- `crates/fdu-core/src/execution.rs`: handle `Op::Remove` in `SummaryFold::observe` via
  a non-mutating `SummaryControls::is_ignored_dir` check, clear `controls.parent = None`
  on `ignored_heads` removal, use `saturating_sub(1)`, and set
  `ignored_unverified = true` on late `.gitignore` `ENOTDIR` replacement when siblings
  were already folded.
- `crates/fdu-core/src/opened.rs`: handle non-root `NotFound` and `NotADirectory` in
  `OpenedIndex::discover_directory` via conditional `ObservationOp::if_state` commits
  through `IndexHandle::apply_discovery` / `apply` (treating precondition mismatch as
  `DiscoveryAnswer::Stale` and handling `DiscoveryAnswer::Stopped` cleanly) and bump
  `vanished_entries`.
- **SemVer and schema impact:** Strictly additive (`Counts` is `#[non_exhaustive]`);
  `ScanReport`, `TreeStatus`, and `fdu.report/14` are unchanged.

### Part 2: Three-Surface Reference Time `--now` / `Query.now` (#252)

#### Approach

Expose `fdu-core`’s existing `Request.now` cleanly through the shared `ReadSpec` grammar
and validate all boundaries once inside `fdu-core`:

- **Single strict absolute-instant parser (`parse_instant`):**
  - Add `pub fn parse_instant(input: &str) -> Result<SystemTime>` alongside `parse_when`
    in `crates/fdu-core/src/query/query_values.rs`, and re-export `parse_instant`
    publicly from `crates/fdu-core/src/query.rs`.
  - Accepts the exact absolute timestamp forms `parse_when` already accepts: RFC 3339
    with explicit UTC offset (`2026-08-10T18:22:31Z`, `2026-08-10T18:22:31.123+02:00`)
    and `@<seconds>[.<nanos>]` Unix epoch timestamps.
  - Rejects empty strings, relative ages (`7d`, `2h`), `"now"`, and malformed timestamps
    with instant-specific error hints naming RFC 3339 and `@epoch` (never delegating raw
    `parse_timestamp` hints that suggest `2h` or `now`).
  - Unifies the representable `i64`-nanosecond range check across Unix and Windows
    (checking `i64`-nanos bounds directly rather than relying on Windows `FILETIME`
    failing inside `UNIX_EPOCH.checked_sub` with a different message) so out-of-range
    years such as `1600-01-01T00:00:00Z` and `2300-01-01T00:00:00Z` produce the same
    error hint on every OS runner, rejected at parse time on the `--now` / `now` axis
    rather than producing `age_reference_ns: null` or blaming `--view ages` or
    `--since`.
  - Fixes the confirmed UTF-8 byte-slice panic in `parse_timestamp`
    (`crates/fdu-core/src/query/query_values.rs:444-454`, where `&value[8..10]` and
    neighboring fixed-offset byte slices panic on multi-byte UTF-8 input) by checking
    `value.is_ascii()` before slicing.
- **Shared `ReadSpec`, `Request`, and `ReportRequest` integration (`fdu-core`):**
  - Add `pub now: Option<&'a str>` to `#[non_exhaustive] pub struct ReadSpec<'a>`
    (defaulting to `None` in `ReadSpec::new()`).
  - Add `pub const fn now_axis(&self) -> &'static str` on `AxisNames` (returning
    `"--now"` for flag-style `AxisNames` and `"now"` for field-style `AxisNames`) so
    exhaustive `AxisNames` preserves `0.8.x` SemVer compatibility.
  - Add private `now_pinned: bool` on `Request` (beside private `origin: Origin`), set
    to `true` when `ReadSpec.now.is_some()` (and via additive
    `Request::with_pinned_now(self) -> Self` for Rust callers using `Request::new`).
  - In `Request::build` and `Request::read_held`: parse `spec.now` with `parse_instant`
    and route failures through `named_refusal(..., axes.now_axis())` (never
    `grammar_refusal`, which hardcodes `"time"`) before calling
    `build_query(..., effective_now, axes)` so `--since`, `--before`, `age_ns`,
    `--view ages`, and `age_reference_ns` all use the single resolved instant.
  - Add `RequestError::WatchNow` to `#[non_exhaustive] pub enum RequestError` and refuse
    `self.now_pinned` inside `Request::validate_delivery` when
    `delivery.watch.is_some()`, so Rust, CLI, and Python emit the same refusal in each
    surface’s own axis vocabulary.
  - Add additive `pub age_reference: Option<SystemTime>` (defaulting to `None` in
    `ReportRequest::new`) on `#[non_exhaustive] pub struct ReportRequest`
    (`crates/fdu-core/src/engine_contract.rs:1215`). In
    `crates/fdu-core/src/opened/read.rs::read_request`, resolve `Request.now` from
    `request.age_reference.unwrap_or(request.now)` while keeping `request.now` as
    `generated_at`, eliminating split-brain between `since`/`before` and
    `age_reference_ns`/`age_ns` on opened-root reports.
- **CLI surface (`crates/fdu/src/cli.rs` and
  `crates/fdu/src/cli/cli_graph_extraction.rs`):**
  - Add `--now <TIMESTAMP>` on `pub struct Cli`, pass `now: self.now.as_deref()` into
    `ReadSpec` in `Cli::spec`, and remove any CLI-local duplication of watch or parsing
    rules.
  - On `main`, `crates/fdu/src/cli/cli_graph_extraction.rs::ALLOWED` rejects `--now`
    cleanly alongside `--since`, `--before`, and `--time`, and `--capabilities` keeps
    refusing `--now`. Once `#525` adds `"since"`, `"before"`, and `"time"` to
    `cli_graph_extraction.rs::ALLOWED`, `"now"` is also added to `ALLOWED` and
    `spec.read.now` is forwarded (matching
    `crates/fdu-core/src/graph/graph_export.rs:280`, which emits `age_reference_ns` from
    `request.now`), while `--capabilities` continues refusing `--now`.
  - Update `--help`, `--docs`, `crates/fdu/src/skills/SKILL.md`, `docs/usage.md`
    (documenting the `ctime` versus `--time=modified` and `--now` testing caveat),
    `docs/machine-output.md` (updating the `age_reference_ns` reference), and the Six
    Axes table in `docs/project/architecture/fdu-design-principles.md` (placing `--now`
    under the **Selection** axis alongside `--since`, `--before`, and `--time`).
- **Python surface (`crates/fdu-py`):**
  - Add `now: str | None = None` to `Query` in `crates/fdu-py/python/fdu/_models.py`.
  - Forward `"now": query.now` in `_query_kwargs(query)` in
    `crates/fdu-py/python/fdu/_api.py` and thread `now: Option<&str>` into `ReadSpec` in
    `crates/fdu-py/src/lib.rs` (`report_once`, `Index.report_handle`, and `Watch`
    setup).
  - In `crates/fdu-py/python/fdu/opened.py`, pop `"now"` from `_query_kwargs` into the
    `ReportProjection` wire dict (beside `views`, `words_per_page`, and `format`), and
    in `crates/fdu-py/src/opened_binding.rs::parse_report`, propagate the resolved
    `request.now` into `ReportRequest.age_reference` when `Query.now` was supplied while
    keeping `projection.generated_at` as `ReportRequest.now` (`generated_at`).
  - Wire `--now` in `tests/parity/py/parity_cli.py` so the shared golden corpus replays
    `--now` identically through both CLI and Python with zero new unclassified parity
    deviations.

#### Components and API Changes (Part 2)

- `crates/fdu-core/src/query/query_values.rs` and `crates/fdu-core/src/query.rs`: add
  `pub fn parse_instant(&str) -> Result<SystemTime>` with instant-specific hints and
  cross-platform `i64`-nanos range validation, fix non-ASCII slicing in
  `parse_timestamp`, and publicly re-export `parse_instant`.
- `crates/fdu-core/src/query/query_request.rs`: add `ReadSpec.now`, private
  `Request.now_pinned`, `Request::with_pinned_now`, `RequestError::WatchNow`,
  `named_refusal(..., axes.now_axis())` error routing, and delivery refusal in
  `Request::validate_delivery`.
- `crates/fdu-core/src/query/query_report.rs`: add `AxisNames::now_axis(&self)`.
- `crates/fdu-core/src/engine_contract.rs` and `crates/fdu-core/src/opened/read.rs`: add
  additive `ReportRequest.age_reference: Option<SystemTime>` and resolve `Request.now`
  from `request.age_reference.unwrap_or(request.now)` in `read_request` while preserving
  `request.now` as `generated_at`.
- `crates/fdu/src/cli.rs`, `crates/fdu/src/cli/cli_graph_extraction.rs`, and
  `crates/fdu/src/skills/SKILL.md`: add `--now` on `Cli` (`self.now.as_deref()` in
  `Cli::spec`), coordinate `ALLOWED` with `#525`, and update help, docs, and skill text.
- `crates/fdu-py/python/fdu/_models.py`, `crates/fdu-py/python/fdu/_api.py`,
  `crates/fdu-py/python/fdu/opened.py`, `crates/fdu-py/src/lib.rs`, and
  `crates/fdu-py/src/opened_binding.rs`: add `Query.now: str | None = None`, native
  `ReadSpec.now` wiring, and `ReportProjection` `age_reference` propagation.
- `docs/usage.md`, `docs/machine-output.md`, and
  `docs/project/architecture/fdu-design-principles.md`: document `--now` under
  **Selection** in the Six Axes table, document `age_reference_ns`, and note the `ctime`
  versus `--time=modified` fixture caveat.
- `tests/parity/py/parity_cli.py` and `tests/golden/`: add `--now` golden coverage
  (using `--time=modified` with fixed fixture mtimes) and Python parity support.
- **SemVer and schema impact:** Strictly additive (`ReadSpec`, `ReportRequest`, and
  `RequestError` are `#[non_exhaustive]`; `AxisNames` gains a method rather than a
  field; `Query.now` defaults to `None`); `fdu.report/14` is unchanged.

## Backward Compatibility Requirements

- **Internal code:** **DO NOT MAINTAIN.** Internal walk messages, `DetachedIndexBuilder`
  retraction structures, `SummaryControls` helpers, `reconcile_wave_worker` control
  handling, and private `Request` fields update together across producers, consumers,
  and tests in one change.
- **Library APIs:** **SUPPORT BOTH** (strictly additive within `0.8.x`). Released
  `fdu-core` and Python `fdu` `0.8.x` callers update independently of the repository.
  Keep exhaustive structs (`ScanReport`, `TreeStatus`, `AxisNames`) unchanged in field
  layout (adding `AxisNames::now_axis(&self)` as a method), add fields only to
  `#[non_exhaustive]` types (`Counts.vanished_entries`, `ReadSpec.now`,
  `ReportRequest.age_reference`, `RequestError::WatchNow`), default
  `Query.now: str | None = None` in Python, and gate every PR with `make semver-check`
  until the planned `0.9.0` minor release boundary.
- **Server APIs:** **N/A.** Neither change defines or alters a server protocol.
- **Plugin and extension APIs:** **N/A.** Neither change alters plugin or extension
  contracts.
- **File formats:** **SUPPORT BOTH** (keep `fdu.report/14` unchanged).
  Existing JSON and JSONL consumers of `fdu.report/14` continue parsing reports without
  a schema bump; `age_reference_ns`, `age_reference_at`, and `age_ns` already exist in
  `fdu.report/14`, and no `status.vanished` field is added.
- **Persisted client state:** **SUPPORT BOTH.** Cache snapshots written by released
  `0.8.x` versions reload without migration; Phase 1 stops persisting phantom vanished
  directories into newly written snapshots while keeping the snapshot format unchanged.
- **Database schemas:** **N/A.** `fdu` has no database schema.

## Coordination with Stack #521 (`#519`–`#526`)

Under the repository’s `decisions: tentative` policy, this plan sets an explicit landing
order and touchpoint contract against the concurrent `#519`–`#526` roadmap stack:

- **Phase 1 (`#250` / `fdu-3hha`) lands first on `main` (`0.8.x`) ahead of
  `#519`–`#526`:**
  - Phase 1 has zero CLI, Python, golden, schema, or parity overlap with `#519`–`#526`,
    and landing it first prevents vanished directories from inflating `#522`’s
    `incomplete_dirs`.
  - Three small rebase touchpoints exist when `#519`–`#526` rebases onto Phase 1:
    `crates/fdu-core/src/index.rs` (`add_nonfile_own(kind, &attrs, ignored)`),
    `crates/fdu-core/src/execution.rs` (`SummaryFold`), and
    `crates/fdu-core/src/opened.rs`.
- **Phase 2 (`#252` / `fdu-e62s`) stays `0.8.x` SemVer-safe
  (`AxisNames::now_axis(&self)`), with a tentative default of landing after
  `#519`–`#526`:**
  - Twelve files overlap between Phase 2 and `#519`–`#526`:
    `crates/fdu-core/src/index.rs`, `crates/fdu-core/src/opened.rs`,
    `crates/fdu-core/src/query/query_report.rs`, `crates/fdu-py/src/opened_binding.rs`,
    `crates/fdu-py/python/fdu/_models.py`, `crates/fdu-py/src/lib.rs`,
    `crates/fdu-py/python/fdu/_api.py`, `crates/fdu-core/src/query/query_request.rs`,
    `crates/fdu/src/cli/cli_graph_extraction.rs`, `crates/fdu-core/src/execution.rs`,
    `crates/fdu/src/cli.rs`, and `tests/parity/py/parity_cli.py` (plus the
    Linux-recorded `deviations-python.diff`).
  - Landing Phase 2 after `#519`–`#526` touches those 12 files and
    `deviations-python.diff` once.
    If a `0.8.2` release requires `--now` first, Phase 2 remains `0.8.x` SemVer-safe and
    can land ahead of `#519`–`#526` instead.
- **`--extract` and `--now` contract with `#525`:**
  - On `main`, `crates/fdu/src/cli/cli_graph_extraction.rs::ALLOWED` rejects `--now`
    alongside `--since`, `--before`, and `--time`.
  - Once `#525` adds `"since"`, `"before"`, and `"time"` to
    `cli_graph_extraction.rs::ALLOWED`, `"now"` is also added to `ALLOWED` and
    `spec.read.now` is forwarded (matching
    `crates/fdu-core/src/graph/graph_export.rs:280`, which emits `age_reference_ns` from
    `request.now`), while `--capabilities` continues refusing `--now`.

## Implementation Plan

Two independent phases, one focused PR each:

### Phase 1: Producer-Level Vanished-Entry Handling (#250, `fdu-3hha`)

- [ ] Add `Counts.vanished_entries` to `crates/fdu-core/src/counters.rs` (`ZERO`,
  `rows()`, `Counts::add`, and `GlobalCounts::{new, add, snapshot, reset}`), wire CLI
  `FDU_COUNTERS=1` output, and buffer `vanished_entries` inside `linux_dents::Counts`
  (flushing in `Reader::read` on complete native success only).
- [ ] Implement unified non-root `NotFound` and `NotADirectory` `observe_path_entering`
  handling, `look_up_control` `NotADirectory` suppression, `StreamingEmission` flush
  ordering and `begin_directory` cleanup, `prepare_scanner_batch` `Op::Remove` fallback,
  `DetachedIndexBuilder` retraction and replacement invariants (no slot recycling,
  `Slot::Free` and actual-generation handling, `newest_activity` repair, `kind.is_dir()`
  reclassification, late `.gitignore` subtree reclassification and `ControlChain`
  refresh, and idempotent `repeated_directories`), `SummaryFold` non-mutating ignore
  checks and late `.gitignore` `ignored_unverified`, `reconcile_target_inner`,
  `reconcile_direct_parallel` (short-circuiting `reconcile_wave_worker` and emitting
  single-`Op::Upsert` `Retain` replacements), `pub fn revalidate`, distinct vanished
  outcomes in `read_control_source` (removing the `Variant`-only guard and phantom
  `.gitignore` upserts), and conditional `ObservationOp::if_state` commits in
  `OpenedIndex::discover_directory`.
- [ ] Add unit and integration tests covering vanished directories (1 and N workers),
  narrowed-population cold walks (`--ignored=exclude` and `--ignored=only`), `ENOTDIR`
  directory-replaced-by-file, dangling-symlink `NotFound` replacement, vanished-parent
  `ENOTDIR`, vanished `.gitignore` and directory-named-`.gitignore` replacement, root
  disappearance still failing, `Summary`/`Tree`/`FullIndex` equivalence, warm
  `reconcile`, `refresh()`, `revalidate`, `OpenedIndex` concurrent recreation
  (`DiscoveryAnswer::Stale`), snapshot persistence without phantom directories, and
  `FDU_COUNTERS=1` reporting.
- [ ] Run `make check`, `make cross-lint`, and `make semver-check`; open PR crediting
  `@Jhon-L-Smith` (`Co-authored-by:`) and referencing `#250` and `#517`.

### Phase 2: Three-Surface Reference Time `--now` / `Query.now` (#252, `fdu-e62s`)

- [ ] Add `parse_instant` (with instant-specific hints, unified cross-platform
  `i64`-nanos range validation, non-ASCII `parse_timestamp` fix, and public re-export in
  `crates/fdu-core/src/query.rs`), `ReadSpec.now`, `AxisNames::now_axis`,
  `Request.now_pinned` and `Request::with_pinned_now`,
  `named_refusal(..., axes.now_axis())`, `RequestError::WatchNow`, and
  `ReportRequest.age_reference` with `opened/read.rs` resolution in `fdu-core`.
- [ ] Wire `--now` on `Cli` (`self.now.as_deref()` in `Cli::spec`) in
  `crates/fdu/src/cli.rs` (and coordinate `cli_graph_extraction.rs::ALLOWED` with
  `#525`) and `Query.now: str | None = None` in `crates/fdu-py` (`_models.py`,
  `_api.py`, `opened.py`, `src/lib.rs`, `src/opened_binding.rs`) plus
  `tests/parity/py/parity_cli.py`.
- [ ] Update CLI `--help`, `--docs`, `crates/fdu/src/skills/SKILL.md`, `docs/usage.md`,
  `docs/machine-output.md`, and `docs/project/architecture/fdu-design-principles.md`
  (Selection axis in the Six Axes table); add Rust, Python, `OpenedIndex`, and golden
  tests (RFC 3339, `@epoch`, relative `--since`/`--before`, `--view ages` including
  `future` band, wall-clock provenance invariants, stale-snapshot capture-time query,
  out-of-range and relative-age rejections, and `--watch --now` refusal across CLI and
  Python).
- [ ] Run `make check`, `make cross-lint`, and `make semver-check`; open PR crediting
  `@Jhon-L-Smith` (`Co-authored-by:`) and referencing `#252` and `#518`.

## Testing Strategy

- **Part 1 (#250):**
  - Hook-driven tests in `crates/fdu-core/src/scan.rs` simulating real directory
    disappearance (`NotFound`), atomic directory-to-file replacement (`NotADirectory`),
    dangling-symlink replacement (`NotFound` on `read_dir` with `Symlink` on re-stat),
    and vanished-parent `ENOTDIR` between parent listing and `read_dir` on:
    - cold `scan_into_index` (1 worker and 4 workers, including `--ignored=exclude` and
      `--ignored=only` exercising `prepare_scanner_batch` fallback and
      `look_up_control`),
    - `scan_into_folded_index` (`RetainedState::Tree`),
    - `scan_summary_fold` (`RetainedState::Summary`),
    - `reconcile` and `fdu::refresh` (serial `reconcile_target_inner` and parallel
      `reconcile_direct_parallel`, verifying `ENOTDIR` replacement survives
      `apply_deferred_reconcile` sorting),
    - `pub fn revalidate`,
    - `OpenedIndex` progressive discovery (including concurrent recreation of
      `directory.path` returning `DiscoveryAnswer::Stale` without overwriting the newer
      directory).
  - Test vanished `.gitignore` files (exact `.gitignore` and case variants) across cold,
    reconcile, and revalidate paths verifying zero phantom `.gitignore` entries and no
    stale rules, plus a directory named `.gitignore` replaced by a `.gitignore` file
    (`DetachedIndexBuilder` `ControlChain` refresh and `SummaryFold`
    `ignored_unverified`).
  - Assert `status.complete == true`, exact `dirs`/`files`/`bytes` and `newest_activity`
    (zero phantom directories; replacement file bytes counted on `ENOTDIR`; `Slot::Free`
    and generation handling across `FullIndex` and `FoldedIndex`), monotonic
    `ScanReport.entries` with exact `files_walked`/`bytes_walked`/`allocated_walked`,
    clean snapshot write and `--stale-ok` reload without phantom directories, root
    `NotFound`/`NotADirectory` still failing, and `Counts.vanished_entries` incremented
    without double-counting on `linux_dents` retry.
  - Verify existing `tests/path_independence` matrix stays green.
- **Part 2 (#252):**
  - Rust unit tests for `parse_instant` (valid RFC 3339 offsets, fractional `@epoch`,
    pre-1970 epoch, rejection of `"now"`, `"7d"`, malformed inputs with instant-specific
    hints that never mention `2h` or `now`, multi-byte UTF-8 inputs exercising the
    `&value[8..10]` slice path in `parse_timestamp`, and identical cross-platform error
    hints on Unix and Windows for out-of-`i64`-nanos years such as
    `1600-01-01T00:00:00Z` and `2300-01-01T00:00:00Z`).
  - `Request::build`, `Request::read_held`, and `Request::validate_delivery` tests
    verifying `named_refusal(..., axes.now_axis())` diagnostics and
    `RequestError::WatchNow` on Rust, CLI, and Python.
  - `OpenedIndex` `ReportProjection` tests in Rust and Python verifying `Query(now=...)`
    drives `since`/`before`, `age_reference_ns`, `age_ns`, and `--view ages` together
    while `provenance.generated_at` stays equal to `projection.generated_at`.
  - Explicit assertions across CLI, Python (`fdu.report()`, `Index.report()`), and
    `OpenedIndex` `ReportProjection` that `provenance.generated_at` and
    `provenance.scan_started_at` remain real wall-clock instants (or the caller’s
    `projection.generated_at`) when `--now` or `Query.now` pins a past or future
    timestamp.
  - Deterministic golden test (`tests/golden/`) using `--time=modified` and fixed file
    mtimes verifying exact `age_reference_ns`, `age_reference_at`, `age_ns`, `--since`,
    `--before`, and `--view ages` buckets (including `future` when `file_time >= now`),
    replayed cleanly through `make parity-check`.
  - Python tests (`crates/fdu-py/tests/`) covering `Query(now=...)` on `fdu.report()`,
    `Index.report()`, `OpenedIndex.read(ReportProjection(...))`, `--stale-ok`
    capture-time query, and `WatchOptions(query=Query(now=...))` raising
    `InvalidArgumentError`.
- **Handoff gates for both PRs:** `make check`, `make cross-lint`, and
  `make semver-check` in dedicated per-worktree Cargo target directories.

## Rollout Plan

- Land this plan spec PR first to align scope and coordination with Stack `#521`.
- Ship Phase 1 (`#250` / `fdu-3hha`) on `main` (`0.8.x`) ahead of `#519`–`#526`.
- Ship Phase 2 (`#252` / `fdu-e62s`) as a separate, self-contained PR following the
  Stack `#521` landing order above (tentative default: after `#519`–`#526`, or ahead of
  it if a `0.8.2` release requires `--now` first), including `"now"` in
  `cli_graph_extraction.rs::ALLOWED` once `#525` lands.
- Credit `@Jhon-L-Smith` via
  `Co-authored-by: Jhon-L-Smith <Jhon-L-Smith@users.noreply.github.com>` and link `#517`
  and `#518` so those draft PRs can be closed cleanly once superseded.

## References

- [fdu Design Principles](../../architecture/fdu-design-principles.md)
- [fdu Engine Architecture](../../architecture/fdu-engine-architecture.md)
- [fdu Surface Architecture](../../architecture/fdu-surface-architecture.md)
- [Using fdu](../../../usage.md)
- [Machine Output](../../../machine-output.md)
- [Release Process](../../guides/release-process.md)
- Issues `#250` and `#252`; draft PRs `#517` and `#518` by `@Jhon-L-Smith`
- Tracking beads: epic `fdu-bl80` (`fdu-3hha`, `fdu-e62s`)
- Prior mid-walk vanish beads: `fdu-k2l5`, `fdu-g2uj`, `fdu-2q40`, `fdu-39m3`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
