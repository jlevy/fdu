# Plan: Post-v0.8.1 Opened-Root and Graph-Extraction Roadmap

**Date:** 2026-12-30 (last updated 2026-12-30)

**Author:** fdu project, with LLM assistance

**Status:** Draft, for maintainer and downstream embedder review (epic `fdu-ekx9`;
tracks [jlevy/fdu#516](https://github.com/jlevy/fdu/issues/516), superseding
[jlevy/fdu#215](https://github.com/jlevy/fdu/issues/215), and incorporates
[jlevy/fdu#251](https://github.com/jlevy/fdu/issues/251)).

## Overview

Releases `0.7.0` through `0.8.1` landed the bulk of fdu’s foundation for long-lived
library embedders and multi-language code-structure extraction: `#[non_exhaustive]`
public-type evolution (`#242`), exported opened-root bounds (`#231`), cancellable change
waits (`#232`), single-commit no-op refreshes (`#233`), `OpenedIndexPanicError`
(`#234`), ranked `recent` with strict `--sort` (`#235`), Linux inotify observe-around
and reconciled gap retirement (`#219`, `#220`), schema-5 type registries (`#218`), tuple
row decoding (`#226`), select-before-materialize (`#222`), accurate filtered-report work
accounting (`#224`), per-unit content sidecars and `fdu.report/14` row measures (`#241`,
`#247`), 5-language parallel `fdu.graph/1` extraction (`#492`, `#499`), and `#501`’s
96-byte `Slot` and lazy `unignored` roll-up rewrite.

This plan specifies the remaining general-purpose engine, command-line, and Python
capabilities verified against `v0.8.1` (`49e64a57` / `main` at `4ea422ae4`) so any
interactive embedder—file browsers, IDEs, language servers, visualization tools, and
daemons—can run natively on `OpenedIndex`, and any code-analysis consumer can run
natively on `PreparedCapture` and `fdu.prepare_graph()`, with no host-side mirrors,
retry loops, re-escaping shims, or post-hoc filtering.

Every item is designed as a composable `fdu-core` primitive that serves all three
surfaces (`fdu-core`, `fdu` CLI, and `fdu` Python) under
[fdu Design Principles](../../architecture/fdu-design-principles.md),
[fdu Engine Architecture](../../architecture/fdu-engine-architecture.md), and
[fdu Surface Architecture](../../architecture/fdu-surface-architecture.md).
Where multiple narrow requirements collapse into one cleaner abstraction—most notably
one admission-only `Filter` shared by opened `Flat`, `Aggregate`, `Report`, one-shot
CLI/Python queries, and graph extraction—this plan chooses the unified model.
Host-specific presentation policies stay out of `fdu`.

This document consolidates the remaining unimplemented scope from
[query semantics, change following, paging, and observation](plan-2026-11-30-fdu-query-semantics-paging-observation.md)
and
[core efficiency and concurrency](plan-2026-11-30-fdu-core-efficiency-and-concurrency.md)
onto the `v0.8.1` codebase, preserves every recorded maintainer decision (`Q1`–`Q25`),
adds the post-`0.8.0` graph-extraction enablers (Track B) and report-schema section
compatibility (`#251`), and defines a minimal, stable, phased rollout.

## Goals

- **Non-blocking liveness:** Commits and point reads never wait behind an in-flight
  walking `Report`, while every projection in one `ReadRequest` still observes one exact
  `EngineVersion`.
- **Completable live paging:** Multi-page `Tree` and `Flat` enumerations can opt into
  resuming by structural position across commits without retaining historical index
  images.
- **One admission model across every surface:** Replace `EntrySelection` and
  `Selection`’s admission fields with one self-contained, validated `Filter` used by
  `Flat`, `Aggregate`, `Report`, one-shot CLI/Python queries, and `fdu.graph/1` exports,
  over separator-free `PortablePath` values (backslashes escaped as `%5C`).
- **Honest aggregates and trees:** `RollUp` and `RollUpSummary` report descendant
  `symlinks`, `others`, and `incomplete_dirs` in both partitions; `Report(Tree)` lists
  any leaf kind explicitly named in `Filter::kinds`; `ViewSpec::Extensions` supports
  `Raw`, `Logical`, and `Canonical` levels; rows can opt into bounded ignore provenance
  (`ignored_from`).
- **Scalable change following and graceful degradation:** Callers can reread up to
  `MAX_LOOKUP_PATHS` dirty paths in one coherent read, bound change polls or request
  impact-only summaries, distinguish `changed_paths`, `ancestor_paths`, and
  `removed_subtrees` before falling back to `all_dirty`, and keep reading a root when
  native observation fails or cannot initialize.
- **Filtered, cached, streamable graph extraction:** Honor `--ignored` and `Filter`
  before parsing files in `--extract=graph` and `prepare_graph()`, persist per-file
  extracted structures in a `ContentUnit::Structure` sidecar without invalidating
  `lines`/`code`/`words` caches, and allow streaming or in-memory `fdu.graph/1`
  consumption in Python.
- **Stable evolution for strict consumers:** Batch all breaking wire additions into one
  `fdu.report/15` release (`0.9.0`) and add per-section compatibility metadata (`#251`)
  alongside a machine-output change table so future additions in one section stop
  breaking consumers of unchanged sections.

## Non-Goals

- **Host-specific wire types or query names:** `fdu` does not define
  application-specific query vocabularies, treemap layouts, HTTP/SSE relays, or async
  runtimes. Interactive hosts compose their routes over `fdu`’s generic projections.
- **Host-specific presentation fields:** Per-directory dominant extension coloring
  (`U10` / `fdu-v6cq`, declined in `Q18`) remains parked out of scope.
- **Speculative optimizations without a second caller or measurement:** Multi-report
  fused walks (`U11` / `fdu-9zjw`, `Q14`), columnar page accessors (`fdu-g20s`, `Q18`),
  maintained logical-extension indexes (`Q15`), and arena-packed storage rewrites
  (`B1`–`B3`) stay deferred until post-pinning measurements or a second caller justify
  them.
- **Public panic-injection or internal test seams in `fdu-py` (`#215` F18):**
  Unnecessary once observation degrades natively and `fdu-core` tests engine invariants
  directly.
- **Content analysis inside `OpenedIndex`:** Opened roots remain metadata-only
  (`fdu-77wc` tracks any future opened-root content/treemap rollup design separately).
- **Retained historical index versions:** Position-resumable paging advances over live
  versions without pinning old snapshots for client page lifetimes.

## Background

### What `v0.8.1` Already Provides and Where Gaps Remain

Audit of `main` at `4ea422ae4` (`v0.8.1` plus stability records) confirms that the
opened-root lifecycle (`open`, `read`, `changes`, `refresh`, `prioritize`, `close`),
public-type extensibility (`#[non_exhaustive]` on `ReadProjection`, `ProjectionResult`,
`RowShape`, `ReportRequest`, `TreePage`, `FlatPage`, `EntryValue`, `ChangeRequest`,
`ChangeOutcome`, `ChangePoll`, `Impact`, `RollUp`, `RollUpSummary`, `Selection`,
`ViewSpec`, `Section`, `IssueKind`, `Error`, `GraphExportOptions`, `ContentUnit`), and
compact 96-byte `Slot` storage are in place.

Eleven concrete gaps in Track A and three in Track B remain in `v0.8.1`:

| Area | Verified `v0.8.1` state | Consequence for any embedder or caller |
| --- | --- | --- |
| Read concurrency | `IndexHandle` (`crates/fdu-core/src/index.rs`) is `Arc<RwLock<Index>>`; `opened::read` (`crates/fdu-core/src/opened/read.rs`) holds `read_with` across `ReadProjection::Report` | Walking reports stall commits and queue point reads behind waiting writers |
| Multi-page reads | `opened/read.rs` returns `Err(Error::ContinuationStale)` whenever `record.version != version`, although `ContinuationRecord` (`crates/fdu-core/src/opened/continuation.rs`) stores structural positions (`ChildPosition`, `PortablePath`) | Listings exceeding `MAX_PAGE_ROWS` (4,096) cannot complete during discovery or churn |
| Portable path grammar | `push_text` (`crates/fdu-core/src/opened/read.rs`) escapes only `%` to `%25`, leaving POSIX backslashes unescaped | A Windows separator leaks into `PortablePath` and fails fdu’s own ancestor-name validation |
| Selection vocabulary | Two incompatible types: `Selection` (`query_selection.rs`, mixing admission and display bounds) for reports, and `EntrySelection` (redundant `exclude_ignored`, mixed union/intersection name rules) for `Flat`/`Aggregate`; neither filters by classification or literal prefix; Python `since`/`before` reject nanosecond `int` | Callers cannot run one filter across `Flat`, `Aggregate`, and `Report`, cannot scope a report to a subtree without glob escaping, and cannot pass report paths straight back to `Lookup` |
| Aggregates and trees | `RollUp` and `RollUpSummary` (`index.rs`) count `files` and `dirs` only; `query_report.rs` skips `EntryKind::Symlink \| Other` in tree building even when `kinds` names them | Symlink-only folders read as empty, ancestors of unreadable directories look exact, and symlink-including filtered trees drop symlinks silently |
| Extension levels | `ViewSpec::Extensions` tallies raw terminal extensions only | Callers needing File Rollup logical (`.tar.gz`, `.d.ts`, `.min.js`) or canonical levels must walk and re-aggregate rows |
| Ignore provenance | `RowShape` is `Compact \| Full`; rows carry only `ignored: bool` | Showing which ancestor `.gitignore` rule caused a row to be ignored requires a second read and journal validation |
| Change following | `Lookup` takes one path under `MAX_READ_PROJECTIONS = 16`; `ChangeRequest` returns every retained commit body; `Impact::dirty_paths` mixes exact entries and ancestors under `MAX_DIRTY_PATHS = 256` | Rereading >16 dirty paths splits across versions; discovery polling decodes thousands of unused commit bodies; removing ~250 files overflows to `all_dirty` |
| Observation faults | `Watcher::for_scope(...)?` (`opened.rs`) fails `open()` on non-`EACCES` watch errors; `ObservationTransition::Failed` (`index.rs`) sets `LifecyclePhase::Failed` | Watch-limit (`ENOSPC`/`EMFILE`) or observer loss destroys readability of valid retained data |
| Graph filtering and caching | `cli_graph_extraction.rs` rejects `--ignored` and all selection flags; `GraphInventory::visit` (`graph.rs`) walks every retained entry unconditionally; `ContentUnit` (`content_model.rs`) has `Lines`, `Code`, `Words` only; Python `PreparedGraph.write_graph` writes only to a new filesystem path | Graph extraction parses `.venv/`, `node_modules/`, and `target/`, reparses every file on warm runs, and forces temp-file round-trips in Python |
| Report schema stability | `fdu.report/14` carries one whole-document schema string (`#251`) | Adding fields to `tree` or `extensions` breaks strict consumers that only read `summary` or `list` |

### Relationship to Earlier Plans and Decisions

All 25 joint design questions (`Q1`–`Q25`) resolved by the maintainer in
[plan-2026-11-30-fdu-query-semantics-paging-observation.md](plan-2026-11-30-fdu-query-semantics-paging-observation.md#decisions-both-plans)
remain binding here.
In particular:

- **One filter from first principles (`Q1`):** Design `Filter` from fdu’s own predicates
  instead of promoting `EntrySelection`.
- **Single public-type break (`Q3`):** Already paid in `0.7.0` (`#242`); Phase 1, Phase
  3, and Track B are strictly additive.
  Phase 2 consolidates the only remaining planned breaking changes (`PortablePath`
  escaping, `EntrySelection` → `Filter`, and `fdu.report/15`) into one minor release
  (`0.9.0`).
- **Symlinks and type groups (`Q25`):** Type groups classify regular files only;
  symlinks belong to no type group and are listed and counted on their own.
- **Embedder gate boundary (`Q24`):** `U9` (position-resumable continuations), `U4`
  (walk-answered extension levels), `G11` (`ignored_from`), and `U3`’s strict fix
  (explicit `Filter::kinds` lists symlinks) are in the gate; `U4` maintained keys, `G15`
  (`groups` view), `U3` default tree symlinks (`Q11`), and `Q16` node-budgeted trees
  follow in Track C.

## Design

### Approach

The design preserves fdu’s core invariant—one authoritative `Index`, one atomic `Commit`
boundary, pure read projections, and three agreeing surfaces—while closing every gap
through four architectural shifts:

1. **Structurally shared arena pinning for opened roots.** `Index` stores slots in an
   internal `Arena<Slot>` with two private representations: `Owned(Vec<Slot>)` for
   detached indexes, snapshots, and the CLI (zero overhead, one predictable branch), and
   `Shared(ChunkedArena<Slot>)` for `OpenedIndex`. `read()` takes an
   `O(slots / CHUNK_SLOTS)` pin under a microsecond read guard, evaluates short page
   projections under the guard (until Track C’s `fdu-v19o` moves serving orders onto the
   pin), releases the guard, and runs every `Report` walk and `observe_report_capacity`
   pre-pass completely lock-free on the pin.
2. **One self-contained admission `Filter` across every surface.** Admission (which
   entries match) is separated cleanly from presentation (depth, breadth, limit, sort,
   reverse, min-share, type-mix, extension level).
   Every opened projection (`Flat`, `Aggregate`, `Report`), one-shot report
   (`Selection`), CLI flag surface, and graph export (`GraphExportOptions` /
   `prepare_graph`) evaluates the exact same `Filter` model and shares one validation
   error contract in `fdu-core`.
3. **Complete, bounded wire contracts.** Every aggregate, row, lookup, continuation,
   impact, and observation state carries enough typed metadata for a caller to act
   accurately in one round trip: `symlinks`/`others`/`incomplete_dirs` on roll-ups,
   `ignored_from` on opt-in rows, `page_version`/`first_version` on resumed pages,
   `LookupMany` for coherent multi-path rereads, structured
   `changed_paths`/`ancestor_paths`/`removed_subtrees` on `Impact`, degraded-not-failed
   observation state, and per-section compatibility versions on `fdu.report/15`.
4. **Per-unit reuse for code-structure caching.** `ContentUnit::Structure` plugs into
   `0.8.0`’s per-unit sidecar store (`<key>.structure.analysis.bin`, `fdu.cache/4`)
   rather than inventing a second cache mechanism, keeping `lines`, `code`, `words`, and
   `structure` independent and fail-closed.

### Components

#### 1. Non-Blocking Pinned Reads and Live Paging (Phase 1)

- **Chunked copy-on-write arena (`crates/fdu-core/src/index/index_arena.rs`,
  `fdu-p7q1`):**
  - Built fresh on `v0.8.1`’s `#501` 96-byte `Slot` layout (ignoring the obsolete
    `claude/wip-wt-fdu-lock` branch, which predates `#501` by ~1,390 commits).
  - `Arena<Slot>` wraps either `Owned(Vec<Slot>)` or `Shared(SharedArena<Slot>)` where
    `SharedArena` stores `Vec<Arc<[Slot; CHUNK_SLOTS]>>` (or bounded tail chunk, with
    `CHUNK_SLOTS` chosen by measurement, targeting 64 or 128 slots = 6–12 KiB per chunk
    so a 300k-entry pin clones ~2.4–4.7k `Arc` pointers in microseconds).
  - When no pin is active, `Arc::get_mut` mutates chunks in place with zero copies.
    When a pin is live, a commit clones only the chunks it writes, at most once per
    pinned version, charging copied bytes against a bounded copy budget.
    If the budget fills, the writer waits on a condition variable until active pins drop
    (falling back safely to bounded memory, never OOMing).
  - `Index::pin()` constructs `PinnedIndex` via exhaustive destructuring of `Index`
    (excluding journal and serving orders), sharing `Arc<TypeRegistry>`, `Arc` arena
    chunks, and immutable control/interner snapshots required by `query::report`.
    Because `#501` made `unignored` roll-ups lazy (`Option<Box<...>>`) and inlined
    `ExtTallyMap`, chunk copies stay small and predictable.
  - `opened::read::read` splits into: (a) request validation; (b) short guard to
    evaluate non-walking projections (`Lookup`, `LookupMany`, `RollUp`, `Tree`, `Flat`,
    `Aggregate`, `Continue`, `Diagnostics`) and, if any `Report` projection is present,
    capture `PinnedIndex` at the exact same `EngineVersion` and `IndexState`; (c) guard
    release; (d) optional `observe_report_capacity` on the pin and pure lock-free
    evaluation of every `Report` projection in request order; (e) result assembly
    preserving request order and exact `Work` accounting.
  - Note on `volumes` capacity: when a `ReadRequest` includes a `volumes` report,
    `observe_report_capacity` walks the pinned index’s listed mount entries without
    holding the index guard, fixing `fdu-5ao5`’s version skew between capacity pass and
    report read as a direct byproduct.

- **Position-resumable continuations (`crates/fdu-core/src/opened/continuation.rs`,
  `opened/read.rs`, `fdu-ciw9`):**
  - Add `#[non_exhaustive] pub enum ContinuePolicy { Fail, Resume }` (default `Fail`)
    and constructor
    `ReadProjection::continue_with_policy(continuation, page, on_moved)`.
    `ReadProjection::continue_from` keeps `Fail` unchanged.
  - `ContinuationRecord` retains `first_version: EngineVersion` (the version of page 1)
    alongside `version: EngineVersion` (the previous page’s version) and the existing
    structural cursor (`ChildPosition` for `Tree`, `PortablePath` for `Flat`).
  - Under `ContinuePolicy::Resume`, when `record.version != current_version`:
    - Verify `record.version.session == current_version.session`,
      `record.version.scope == current_version.scope`, and
      `record.version.semantics == current_version.semantics` (if scope/semantics
      diverged, fail with `ContinuationStale`).
    - For `Flat`: seek `portable_entries` from `Bound::Included(&record.next)` in
      canonical byte order; if `next` was removed, `BTreeMap::range` naturally resumes
      at its strict successor in total order.
    - For `Tree`: resolve `ChildPosition::parent` against the current index; if `parent`
      or any ancestor was removed, advance to the next surviving sibling/uncle at
      `depth` in canonical breadth-first order, and recompute `next_level_first` if the
      recorded first directory at `depth + 1` was removed.
    - Record `page_version: EngineVersion` and `first_version: EngineVersion` on
      `TreePage` and `FlatPage` (additive fields on `#[non_exhaustive]` structs) and
      carry `first_version` forward into the next `ContinuationRecord`.
  - Guarantee: every entry present throughout `[first_version..last_version]` appears
    once in order; entries inserted or removed mid-chain appear at most once; replaying
    `changes(after = first_version)` up to `last_version` against the assembled pages
    equals one coherent read at `last_version`.

#### 2. Unified Filtering, Honest Aggregates, Extension Levels, and Schema Evolution (Phase 2)

- **Separator-free `PortablePath` escaping (`crates/fdu-core/src/opened/read.rs`,
  `fdu-q4qg`, `Q9`):**
  - Update `push_text` to escape both `%` as `%25` and a backslash as `%5C` on every
    platform (fast path checks `!text.contains(['%', '\\'])`).
  - Update `PortablePath` ordering/validation helpers, engine architecture docs,
    opened-root goldens, and Python parity tests.
  - Because `Filter` validates literal components against separator-free portable
    grammar, `2.1` lands first in the Phase 2 stack before `2.2`.

- **Unified admission `Filter` (`crates/fdu-core/src/query/query_selection.rs`,
  `fdu-2lvx`, `fdu-ab6j`, `fdu-uan9`, `Q1`, `Q25`):**
  - Define one `#[non_exhaustive] pub struct Filter` (implementing `Default`, `Clone`,
    `Debug`, `PartialEq`, `Eq`) owning all admission predicates:
    - `pub ignored: IgnoredEntries` (`Include`, `Exclude`, `Only`—single axis, dropping
      `EntrySelection::exclude_ignored`);
    - `pub min_size: Option<u64>`, `pub max_size: Option<u64>`, `pub size: SizeMetric`
      (inclusive range in `size` metric);
    - `pub kinds: Vec<EntryKind>` (empty means all kinds);
    - `pub window: TimeWindow`, `pub time: TimeBasis` (inclusive/exclusive nanosecond
      bounds on `time` clock);
    - `pub include: Vec<Pattern>`, `pub exclude: Vec<Pattern>` (globs; exclude wins over
      include);
    - `pub prefix: Option<PortablePath>` (literal path scope: trailing `/` names a
      subtree root, seeking range/starting walks at that directory; non-trailing names a
      literal portable-path prefix; ending inside a `%XX` escape is refused);
    - `pub ancestor_names: Vec<String>` (literal portable path-component names; empty,
      `.`, `..`, `/`, or a backslash refused);
    - `pub names: Vec<NamePredicate>` where
      `#[non_exhaustive] pub enum NamePredicate { LogicalExtension(String), TerminalSuffix(String), ExactName(String) }`—one
      list under one rule: any match admits (fixing `EntrySelection`’s asymmetric
      intersection of `terminal_extensions` with union of
      `logical_extensions`/`exact_names`);
    - `pub kind_ids: Vec<String>`, `pub family_ids: Vec<String>`,
      `pub group_ids: Vec<String>` (union across all supplied classification IDs; admits
      regular files only per `Q25`, evaluated against the active `TypeRegistry`).
  - **Model-owned validation (`Filter::validate`):** Refuses contradictory or impossible
    filters once in `fdu-core` (`min_size > max_size`, empty time window, name or
    classification predicates combined with `kinds` excluding `EntryKind::File`, invalid
    literal prefixes/ancestors/suffixes, duplicate or malformed name predicates,
    `ignored != Include` when `read_controls == false`).
  - **Report and one-shot integration:** `Selection` composes `pub filter: Filter`
    alongside presentation fields (`depth`, `min_share`, `breadth`, `limit`, `sort`,
    `reverse`, `type_mix`, `extension_level`), replacing `EntrySelection` on
    `ReadProjection::Flat` and `ReadProjection::Aggregate` and unifying `ReportRequest`
    admission. Inside opened reads, `Report` evaluates `Filter` against portable
    identities, populates `portable_path: Option<PortablePath>` on `FileRow` and
    `TreeNode`, and populates `classification: Option<NameClassification>` on `FileRow`
    when requested via `RowShape` / report options.
  - **Subtree walk scoping (`U6`):** For `Flat` and `Aggregate`, a `prefix` seeks
    directly into `portable_entries` (`BTreeMap::range`) and stops at the first
    non-matching key. For `Report`, a `prefix` naming a directory starts the walk at that
    directory’s `EntryId`, and an unfiltered subtree summary/tally reads that
    directory’s maintained roll-up directly—making subtree-scoped work proportional to
    the subtree rather than the root.
  - **Python and CLI parity:** Python `fdu.opened.Filter` (re-exported as `fdu.Filter`)
    replaces `EntrySelection`; `Filter.since` and `Filter.before` (and
    `Selection.since`/`before`) accept `int` epoch nanoseconds alongside `datetime` and
    RFC3339/`@sec.nsec` strings.
    CLI adopts `--max-size`, `--prefix`, `--kind-id` / `--family-id` / `--group-id` (or
    unified `--type` / `--family` / `--group` flags mapped through `RequestSpec` and
    `AxisNames`), keeping one grammar across CLI and Python.

- **Honest subtree aggregates and kind-respecting trees (`crates/fdu-core/src/index.rs`,
  `query/query_report.rs`, `fdu-faqv`, `fdu-0gyj`, `fdu-15ie`, `Q24`):**
  - Extend `InternedRollUp`, `RollUp`, and `RollUpSummary` (all `#[non_exhaustive]`)
    with `pub symlinks: u64`, `pub others: u64`, and `pub incomplete_dirs: u64` in both
    `all` and `unignored` partitions.
  - Respect `#501`’s lazy `unignored` optimization (`InternedPartitionRollUp` allocates
    `unignored` only when a subtree holds ignored entries, so unchanged non-ignored
    subtrees pay zero extra allocation).
    Update `incomplete_dirs` through the same ancestor-merge path whenever a directory
    transitions between `children_complete = false` and `true` (including inaccessible
    `EACCES` directories, resource-stopped frontiers, and recovery on refresh/watch).
  - Expose `symlinks`, `others`, and `incomplete_dirs` on `TreeNode`, `SummaryRow`,
    `TreeTotal`, `EntryValue` (when `RowShape::Full`), and Python `RollUpSummary` /
    `TreeNode` / `SummaryRow`.
  - **Strict `U3` fix (`fdu-15ie`):** In `query_report.rs`, when `Filter::kinds` is
    non-empty and includes `EntryKind::Symlink` or `EntryKind::Other`, emit those
    entries as tree leaves with their own attributes (`bytes`, `allocated`, `times`)
    without ever following links out of scope, and include them accurately in bounded
    tree remainders (`TreeRemainder`). Default empty `Filter::kinds` preserves today’s
    CLI tree output until `Q11` ships in Track C.

- **Classifier extension levels (`crates/fdu-core/src/query/query_selection.rs`,
  `query_report.rs`, `fdu-dkrn`, `Q15`, `Q24`):**
  - Add `#[non_exhaustive] pub enum ExtensionLevel { Raw, Logical, Canonical }` (default
    `Raw`).
  - Add `pub extension_level: ExtensionLevel` on `Selection` (per `#242` review A4,
    keeping `ViewSpec::Extensions` a unit variant), CLI
    `--extension-level raw|logical|canonical`, Python `Selection(extension_level=...)`,
    and report `extension_level` on `Section::Extensions`.
  - Answer `Logical` and `Canonical` by walking admitted files and classifying via
    `TypeRegistry::classify_name` (`NameClassification::logical_ext` and canonical
    extension). Default `Raw` keeps the existing interned-tally path unchanged.
    Maintained canonical keys remain a measured Track C cost optimization.

- **Opt-in ignore provenance (`crates/fdu-core/src/engine_contract.rs`,
  `opened/read.rs`, `query/query_report.rs`, `fdu-u5x5`, `Q12`, `Q24`):**
  - Extend `RowShape` (or add a bitflag/option field via constructor on
    `ReadProjection::Tree`, `ReadProjection::Flat`,
    `ReadProjection::Lookup`/`LookupMany`, and `ReportRequest`) so callers opt into
    `ignored_from: Option<u32>` on `EntryValue`, `FileRow`, and `TreeNode`.
  - Meaning: `None` when the entry is not ignored (or controls were not read);
    `Some(depth)` giving the 0-based or 1-based component depth of the shallowest
    ignored ancestor (0 = root-level entry matched directly; `k` = ancestor at component
    index `k`, so the caller derives the exact governing path by slicing `portable_path`
    to `k + 1` components).
    Choose 0-based component index (matching `portable_path.split('/')[..=depth]`) and
    document it explicitly in Rust, Python, and `docs/machine-output.md`.
  - Computed lazily during row emission only when opted in (walking parent pointers or
    tracking shallowest ignored depth during DFS traversal—zero retained memory and zero
    cost when disabled).

- **Report schema `fdu.report/15` and per-section compatibility (`#251`, `fdu-9pxh`,
  `crates/fdu-core/src/report_format.rs`, `docs/machine-output.md`):**
  - Batch all Phase 2 wire additions (`symlinks`/`others`/`incomplete_dirs`,
    `extension_level` on `Section::Extensions`, optional `ignored_from`, opened-report
    `portable_path`) into one single schema bump: `fdu.report/14` → `fdu.report/15`.
  - Address `#251` in the same bump by adding an additive `section_versions` object to
    the report envelope (and JSONL header record), mapping each emitted section name
    (plus `"envelope"`) to an integer compatibility version that increments only when
    that section’s own contract changes (for example:
    `{"envelope": 1, "summary": 2, "tree": 2, "extensions": 2, "files": 1, "recent": 2, ...}`).
  - Add a machine-checked section-delta compatibility table to `docs/machine-output.md`
    listing every `fdu.report/N` bump and which sections changed, and update
    `fdu --skill` ("Validate Every Automated Result") to recommend checking `schema`
    family prefix (`fdu.report/`) plus `section_versions` for the sections a script
    actually consumes.

#### 3. Incremental Change Following and Graceful Observation Degradation (Phase 3)

- **Batched path lookups (`crates/fdu-core/src/engine_contract.rs`, `opened/read.rs`,
  `fdu-x510`):**
  - Export `pub const MAX_LOOKUP_PATHS: usize = 1_024;` from `fdu-core` and
    `fdu.opened`.
  - Add `ReadProjection::LookupMany { paths: Vec<PathBuf>, shape: RowShape }`
    (constructed via `ReadProjection::lookup_many(paths, shape)`) and
    `ProjectionResult::LookupMany(Vec<Knowledge<EntryValue>>)`.
  - Validate `paths.len() <= MAX_LOOKUP_PATHS` (refusing with
    `Error::LookupPathLimit { attempted, limit }`, classified in
    `Error::is_request_bound` → Python `OpenedIndexLimitError`). Charge `Work` per path
    identically to single-path `Lookup`, returning results in input order at the read’s
    single `EngineVersion`.

- **Bounded and impact-only change polls (`crates/fdu-core/src/engine_contract.rs`,
  `opened/journal.rs`, `fdu-bxrr`):**
  - Add `#[non_exhaustive] pub enum ChangeDetail { Commits, Impact }` (default
    `Commits`).
  - Add additive fields `pub max_commits: Option<NonZeroU32>` and
    `pub detail: ChangeDetail` to `ChangeRequest` (`ChangeRequest::new` sets `None` and
    `Commits`), mirrored as keyword arguments on Python `OpenedIndex.changes()`.
  - Add
    `ChangeOutcome::Impact { from_version: EngineVersion, commit_count: u64, impact: Impact }`
    (or `impact`-only return without cloning commit bodies) so a follower polling during
    discovery or churn receives one bounded `Impact` union and terminal `IndexState`
    without allocating/decoding thousands of `Commit` records across PyO3.
  - Under `max_commits = Some(n)`, return the oldest `<= n` commits (or union their
    impacts under `ChangeDetail::Impact`) and advance `cursor` to the version of the
    last included commit so consecutive polls partition history exactly.

- **Structured change `Impact` (`crates/fdu-core/src/engine_contract.rs`, `index.rs`,
  `opened/journal.rs`, `fdu-toux`, `Q4`):**
  - Extend `Impact` (already `#[non_exhaustive]`) with three independently bounded path
    lists alongside existing `dirty_paths` and `all_dirty`:
    - `pub changed_paths: Vec<PathBuf>` — exact inserted, modified, reclassified, or
      kind-changed entry paths (bounded by `MAX_CHANGED_PATHS = 256`);
    - `pub ancestor_paths: Vec<PathBuf>` — ancestor directories whose roll-ups changed
      (bounded by `MAX_ANCESTOR_PATHS = 256`);
    - `pub removed_subtrees: Vec<PathBuf>` — root path of each removed or moved-away
      directory/entry, naming a deleted 500-file subtree once instead of listing every
      descendant (bounded by `MAX_REMOVED_SUBTREES = 256`).
  - Keep `dirty_paths` populated as the bounded union for callers not yet reading the
    split fields (or deprecate cleanly in docs while preserving existing behavior until
    the next major break).
  - Overflow on any of the three structured lists sets `all_dirty = true` and clears the
    lists (never returning a silent partial list).
    Merging impacts across commits (`Impact::merge`) performs bounded unions and
    collapses removals beneath an already-listed `removed_subtrees` root.
    A directory removed and recreated in the same poll appears in both
    `removed_subtrees` and `changed_paths`, so a follower clears stale descendants and
    rereads the new entry cleanly via `LookupMany`.

- **Graceful observation degradation (`crates/fdu-core/src/opened.rs`, `index.rs`,
  `fdu-61o0`, `Q6`):**
  - Decouple observer health from index health:
    - At `OpenedIndex::open()`, if `Watcher::for_scope` fails with a watch-limit or
      backend error (`ENOSPC`, `EMFILE`, kqueue descriptor limit, unsupported
      link-following watch scope), do not abort `open()`. Proceed with discovery, keep
      the root open and readable, record a typed `Issue` (`IssueKind::ObservationGap`
      carrying the OS error and path), and transition to
      `phase = LifecyclePhase::Ready`, `freshness = Freshness::Stale` (or `Partial`
      while discovery runs) once discovery completes.
    - After discovery completes, `ObservationTransition::Failed(issue)` transitions the
      root to `phase = LifecyclePhase::Ready`, `freshness = Freshness::Stale`, appends
      the `ObservationGap` issue, and emits a normal state transition on `changes()`
      instead of setting `LifecyclePhase::Failed`.
    - Reserve `LifecyclePhase::Failed` strictly for fatal engine or discovery failures
      where no valid retained baseline exists.
    - Callers requiring guaranteed live observation inspect `state.freshness` /
      `diagnostics.issues` and call `close()`. Explicit `refresh()` remains fully
      functional on a degraded root.

#### 4. Filtered, Cached, and Streamable Graph Extraction (Phase 4 / Track B)

- **Filtered graph extraction (`crates/fdu-core/src/graph.rs`,
  `graph/graph_structure_export.rs`, `graph/graph_export.rs`,
  `cli/cli_graph_extraction.rs`, `crates/fdu-py/src/prepared_graph_binding.rs`, Track
  B.1 / `fdu-x6ls`):**
  - Add `pub filter: Filter` (default `Filter::default()`, admitting all retained
    entries) to `GraphExportOptions` (already `#[non_exhaustive]`, with builder
    `with_filter(Filter)`).
  - Add `GraphInventory::visit_filtered(&self, filter: &Filter, visitor)` so traversal
    prunes excluded subtrees before descending (for example, skipping entire ignored
    directories when `filter.ignored == IgnoredEntries::Exclude`, or seeking straight to
    `filter.prefix` when set).
    Excluded files are never opened, read, or parsed and do not count toward
    `max_total_files` / `max_total_entities` extraction caps.
  - Record the active filter in the `fdu.graph/1` header `inventory.scope` (omitted or
    null when default `Filter::default()`, preserving byte-identical output for existing
    unfiltered `fdu.graph/1` exports).
  - Expose `--ignored`, `--include`, `--exclude`, `--prefix`,
    `--kind-id`/`--family-id`/`--group-id`, and size/time selection flags in
    `cli_graph_extraction.rs::ALLOWED` (validating `--ignored != include` against
    `--no-gitignore` through the shared `Request::validate` rule) and mirror `filter` /
    `ignored` parameters on Python `fdu.prepare_graph()` and
    `PreparedGraph.write_graph()`.

- **Per-unit `ContentUnit::Structure` sidecar caching
  (`crates/fdu-core/src/content/content_model.rs`, `content/content_cache.rs`,
  `graph/graph_structure_export.rs`, Track B.2 / `fdu-61hn`):**
  - Add `ContentUnit::Structure` (`label() == "structure"`) to
    `#[non_exhaustive] ContentUnit` (and `ContentUnit::ALL`, updating Python
    `ContentUnit` parity test).
  - Persist per-file `FileStructure` extraction outcomes in
    `<key>.structure.analysis.bin` using `0.8.0`’s per-unit sidecar layout
    (`fdu.cache/4`), subject to the existing atomic-write and per-unit size/record
    bounds (512 MiB / 5M records, fail-closed on corruption or unreadable file).
  - **Cache identity and validity:** Key each cached `FileStructure` record by relative
    path, file `Fingerprint` (size, mtime, ctime, inode), extractor `(id, version)`, and
    per-file `ExtractionLimits` (`max_file_bytes`, `max_entities_per_file`,
    `max_relations_per_file`). Cumulative run caps (`max_total_files`,
    `max_total_entities`, `max_total_relations`) are applied during deterministic graph
    emission over cached and freshly parsed files, never baked into a per-file cache
    record—preserving
    [Caching Improves Performance, Never Semantics](../../architecture/fdu-design-principles.md#caching-improves-performance-never-semantics).
  - Reading or invalidating `<key>.structure.analysis.bin` never touches `lines`,
    `code`, or `words` sidecars, and upgrading one language extractor’s version
    invalidates only files handled by that extractor.

- **Streaming and in-memory Python graph consumption
  (`crates/fdu-py/src/prepared_graph_binding.rs`, `crates/fdu-py/python/fdu/_api.py`,
  Track B.3 / `fdu-fydz`):**
  - Add `PreparedGraph.write_graph_to(stream, *, format="jsonl", ...)` (and
    `write_metadata_to(stream, ...)`) accepting any Python binary or text writable
    object (such as `io.BytesIO`, `io.StringIO`, or a pipe) and writing buffered chunks
    from Rust (releasing the GIL during extraction/formatting and reacquiring only to
    flush fixed-size 64 KiB chunks into `stream.write(...)`).
  - Optionally provide `PreparedGraph.iter_graph_jsonl(...)` returning an iterator over
    `fdu.graph/1` JSONL record lines backed by a bounded channel between the Rust
    extraction worker and Python consumer, avoiding both temp files and whole-graph RAM
    buffering in Python.

### How Interactive Embedders Compose Over These Primitives

To verify that generic primitives eliminate host-side workarounds completely, every
query of an interactive file browser (using Metabrowser’s swappable inventory contract
as the concrete check) maps one-to-one onto `fdu`’s public API with no host-side
replica, retry loop, or re-escaping shim:

| Interactive host need | Generic `fdu` composition (after Phases 1–3) | Eliminated workaround |
| --- | --- | --- |
| Single entry / dirty-path reread | `ReadProjection::Lookup` and `ReadProjection::LookupMany` (up to 1,024 paths, one `EngineVersion`) | Splitting >16 dirty paths across multiple versions |
| Lazy folder expansion | `ReadProjection::Tree` and `RollUpSummary` (`files`, `dirs`, `symlinks`, `others`, `incomplete_dirs`) | Guessing whether a folder is empty vs symlink-only or truncated by `EACCES` |
| Full / quick-open file catalog | `ReadProjection::Flat(Filter)`, `Continue(..., on_moved=Resume)`, and `changes(first..last)` | Infinite retry loops when discovery commits during a >4,096-row listing |
| Filtered folder tree (including symlinks) | `ReadProjection::Report(Tree)` with unified `Filter` (`prefix`, `kinds`, `group_ids`, `ignored`, `names`) | Translating literal prefixes into escaped globs; missing symlinks; native vs portable path remapping |
| Sidebar / navigation breakdowns | `ReadProjection::Report(Types, Families, Extensions)` with `extension_level=Logical\|Canonical` and `Summary` per `group_ids` | Walking rows in Python to compute `.tar.gz`/`.d.ts` logical/canonical tallies |
| Recent files with ignore badges | `ReadProjection::Report(Recent)` with opt-in `ignored_from` | Second `Lookup` read and journal check to find which ancestor `.gitignore` applied |
| Live incremental updates | `changes(detail=Impact, max_commits=...)` reading `changed_paths`, `ancestor_paths`, `removed_subtrees` followed by one `LookupMany` | Decoding thousands of discarded commit records; full rebuilds on deleting a ~250-file folder |
| Watch exhaustion / observer death | Root stays `Ready`, `Stale`, and `ObservationGap`; host keeps serving reads and schedules manual `refresh()` | Crashing or failing the entire opened root on `ENOSPC` or observer exit |
| Code-structure graph (Track B) | `fdu.prepare_graph(..., ignored=EXCLUDE)` and `write_graph_to(stream)` backed by `ContentUnit::Structure` sidecar | Parsing `.venv/`/`node_modules/`, reparsing unchanged files, temp-file round-trips |

### API Changes

Summary of public API surface changes across all three surfaces:

| Phase | Rust (`fdu-core`) | CLI (`fdu`) | Python (`fdu` / `fdu.opened`) | SemVer impact |
| --- | --- | --- | --- | --- |
| Phase 1 | `ContinuePolicy`, `ReadProjection::continue_with_policy`; `page_version`, `first_version` on `TreePage`/`FlatPage`; internal `Arena<Slot>` and `PinnedIndex` | Unchanged | `opened.Continue(..., on_moved=...)`; `page_version`, `first_version` on `TreePage`/`FlatPage` | Additive |
| Phase 2 | `PortablePath` escapes backslashes as `%5C`; `Filter`, `NamePredicate`, `ExtensionLevel`; replace `EntrySelection` with `Filter` on `Flat`/`Aggregate`/`Report`; `Selection::filter`, `Selection::extension_level`; `symlinks`/`others`/`incomplete_dirs` on `RollUp`/`RollUpSummary`/`TreeNode`/`SummaryRow`; `portable_path` and `ignored_from` on rows; `fdu.report/15` with `section_versions` (`#251`) | `--extension-level`, `--max-size`, `--prefix`, classification filter flags; `fdu.report/15` with `section_versions` | `Filter`, `NamePredicate`, `ExtensionLevel` (replacing `EntrySelection`); `int` ns on `since`/`before`; new fields with defaults on dataclasses | Breaking minor (`0.9.0`), consolidated once |
| Phase 3 | `MAX_LOOKUP_PATHS`, `ReadProjection::LookupMany`, `ProjectionResult::LookupMany`, `Error::LookupPathLimit`; `ChangeDetail`, `ChangeRequest::{max_commits, detail}`, `ChangeOutcome::Impact`; `Impact::{changed_paths, ancestor_paths, removed_subtrees}`; degraded observation state | Unchanged | `opened.MAX_LOOKUP_PATHS`, `opened.LookupMany`, `OpenedIndexLimitError`; `changes(..., max_commits=..., detail=...)`; structured `Impact` fields | Additive |
| Phase 4 | `GraphExportOptions::filter`, `GraphInventory::visit_filtered`, `ContentUnit::Structure` | `--ignored` and filter flags allowed with `--extract=graph` and `--extract=metadata-graph`; `fdu.cache/4` lists `structure` unit | `filter`/`ignored` on `prepare_graph()` / `write_graph()`; `ContentUnit.STRUCTURE`; `write_graph_to()` / `iter_graph_jsonl()` | Additive |

## Implementation Plan

Work is structured into four phases.
Each phase is a clean boundary for one PR stack (linked via `gh stack` where layers
build on one another) and delivers independently testable value.

### Phase 1: Non-Blocking Liveness and Live Paging (Additive Foundation)

- [ ] **1.1 Pinned / lock-free report snapshots (`fdu-p7q1`, epic `fdu-dmcv`):**
  Implement `index/index_arena.rs` (`Arena<Slot>` with `Owned` and chunked CoW `Shared`
  modes, copy budget, wait-for-pins fallback) on `v0.8.1`’s 96-byte `Slot`; add
  `Index::pin()` and `PinnedIndex`; move `Report` projections and
  `observe_report_capacity` off the `RwLock` guard in `opened/read.rs` (also resolving
  `fdu-5ao5`’s capacity version skew).
- [ ] **1.2 Position-resumable continuations (`fdu-ciw9`, `Q5`, `Q24`):** Add
  `ContinuePolicy::{Fail, Resume}` and `ReadProjection::continue_with_policy`; store
  `first_version` on `ContinuationRecord`; implement successor resumption for `Flat` and
  `Tree`; expose `page_version`/`first_version` in Rust and Python `fdu.opened`.

### Phase 2: Unified Filtering, Honest Aggregates, Extension Levels, and Schema Evolution (`0.9.0` Breaking Minor)

- [ ] **2.1 Separator-free `PortablePath` escaping (`fdu-q4qg`, `Q9`):** Escape a
  backslash as `%5C` in `push_text` across all platforms; update ordering, literal
  validation, goldens, Python parity, and engine architecture docs.
- [ ] **2.2 Unified admission `Filter`, classification predicates, and literal
  prefix/subtree scope (`fdu-2lvx`, `fdu-ab6j`, `fdu-uan9`, `Q1`, `Q25`):** Introduce
  `Filter` and `NamePredicate` with model-owned validation; replace `EntrySelection` on
  `Flat`/`Aggregate` and compose `Filter` into `Selection`/`ReportRequest`; implement
  subtree range-seek and subtree-root walks for `prefix`; populate `portable_path` and
  optional `NameClassification` on opened `Report` rows; accept `int` nanoseconds on
  Python `since`/`before`; expose matching CLI flags.
- [ ] **2.3 Honest subtree aggregates and kind-respecting trees (`fdu-faqv`, `fdu-0gyj`,
  `fdu-15ie`, `Q24`):** Add `symlinks`, `others`, and `incomplete_dirs` to
  `InternedRollUp`, `RollUp`, and `RollUpSummary` (preserving lazy `unignored`
  allocation) and report rows; implement strict `U3` symlink/other leaf emission when
  `Filter::kinds` names them.
- [ ] **2.4 Classifier extension levels (`fdu-dkrn`, `Q15`, `Q24`):** Add
  `ExtensionLevel::{Raw, Logical, Canonical}` on `Selection`, CLI `--extension-level`,
  Python, and `Section::Extensions`, walk-answered for `Logical` and `Canonical`.
- [ ] **2.5 Opt-in ignore provenance (`fdu-u5x5`, `Q12`, `Q24`):** Add opt-in
  `ignored_from: Option<u32>` via `RowShape` and report options on `EntryValue`,
  `FileRow`, and `TreeNode` (Rust and Python).
- [ ] **2.6 Report schema `fdu.report/15` and per-section compatibility (`#251`,
  `fdu-9pxh`):** Batch all Phase 2 wire additions into `fdu.report/15`, emit
  `section_versions` in the JSON/YAML/JSONL envelope, add the section-delta table to
  `docs/machine-output.md`, and update `fdu --skill` validation guidance.

### Phase 3: Incremental Change Following and Graceful Observation Degradation (Completes Core Embedder Gate)

- [ ] **3.1 Batched path lookups (`fdu-x510`):** Add `MAX_LOOKUP_PATHS` (1,024),
  `ReadProjection::LookupMany`, `ProjectionResult::LookupMany`,
  `Error::LookupPathLimit`, and Python `fdu.opened` bindings/exports.
- [ ] **3.2 Bounded and impact-only change polls (`fdu-bxrr`):** Add
  `ChangeDetail::{Commits, Impact}`, `ChangeRequest::{max_commits, detail}`, and
  `ChangeOutcome::Impact` in Rust and Python `OpenedIndex.changes()`.
- [ ] **3.3 Structured change `Impact` (`fdu-toux`, `Q4`):** Add independently bounded
  `changed_paths`, `ancestor_paths`, and `removed_subtrees` to `Impact`, updating commit
  recording, `Impact::merge`, overflow-to-`all_dirty` semantics, and Python bindings.
- [ ] **3.4 Graceful observation degradation (`fdu-61o0`, `Q6`):** Convert
  `Watcher::for_scope` startup errors and post-discovery `ObservationTransition::Failed`
  into `LifecyclePhase::Ready`, `Freshness::Stale`/`Partial`, and a typed
  `ObservationGap` issue and change transition, keeping reads and `refresh()`
  functional.

### Phase 4: Filtered, Cached, and Streamable Graph Extraction (Track B)

- [ ] **B.1 Filtered graph extraction (`fdu-x6ls`):** Wire Phase 2’s unified `Filter`
  (including `--ignored`) into `GraphExportOptions`, `GraphInventory::visit_filtered`,
  `cli_graph_extraction.rs`, and Python `prepare_graph()` / `write_graph()`, pruning
  excluded subtrees before file reads/parsing and recording active filters in
  `fdu.graph/1` `inventory.scope`.
- [ ] **B.2 Per-unit `ContentUnit::Structure` sidecar caching (`fdu-61hn`):** Add
  `ContentUnit::Structure`, persist per-file `FileStructure` records in
  `<key>.structure.analysis.bin` keyed by path, `Fingerprint`, extractor
  `(id, version)`, and per-file `ExtractionLimits`, and prove cache-hit parity in
  path-independence tests.
- [ ] **B.3 Streaming and in-memory Python graph consumption (`fdu-fydz`):** Add
  `PreparedGraph.write_graph_to(stream, ...)` (and `iter_graph_jsonl(...)` if confirmed
  in review) so in-process Python callers consume `fdu.graph/1` without temp-file
  round-trips.

### Post-Gate Follow-Up Horizon (Track C — Non-Blocking for Initial Opt-In Adoption)

Tracked separately and sequenced after `0.9.0` ships:

- **Default-on wheel matrix (required before an embedder defaults to `fdu` across all
  platforms):** `musllinux` (`x86_64`, `aarch64`) and `win_arm64` wheels (`fdu-qwjo`),
  plus free-threaded CPython `cp313t`/`cp314t` wheels after thread-safety review
  (`fdu-8fu0`).
- **Measured efficiency and concurrency:** Opened-root ledger jobs (`fdu-u9mr`), serving
  `types`/`families` from `semantic_by_directory` and `recent` via best-first directory
  descent (`fdu-6wo3`, `Q13`), shared `PortablePath(Arc<str>)` and name storage
  (`fdu-moka`), pinned pages and shallow directory copies (`fdu-v19o`, `fdu-rztb`),
  dedicated report work cap (`fdu-9q1b`, `Q10`), remaining `A7` selected-walk
  optimizations (`fdu-uat2`, `fdu-gz6f`, `fdu-t3m2`), `U4` maintained canonical
  extension keys (`fdu-dkrn`), and macOS `getattrlistbulk` opened discovery
  (`fdu-5ymf`).
- **Additional general query and observation primitives:** Heaviest-first node-budgeted
  tree (`fdu-g27f`, `Q16`), opt-in caller-named `ignore_base` (`fdu-qxjo`, `Q7`),
  `groups` tally view (`fdu-xgkg`, `Q19`), `Filter` on `Lookup`/`LookupMany`
  (`fdu-1hva`), default tree symlink inclusion (`fdu-15ie`, `Q11`), macOS/Windows
  relisting of directories made readable (`fdu-e5z2`), remote-filesystem degraded
  observation (`fdu-njx8`, `Q20`), listing-derived watch registrations (`fdu-eru0`,
  `Q17`), `prioritize` optional depth (`fdu-4oti`, `Q22`), `notify` 9 migration
  (`fdu-ytra`), and registry classification profile (`fdu-3j0w`, `Q23`).

## Testing Strategy

Every phase must pass `make check` and `make cross-lint` (on all `CROSS_TARGETS`), plus
phase-specific invariants:

- **Phase 1 (Concurrency and live paging):**
  - Unit tests for `Arena<Slot>` copy-on-write, zero-copy unpinned writes, per-version
    single copy per chunk, copy-budget wait and wakeup on cross-thread pin drop, and
    detached `Owned` invariance.
  - Deterministic concurrency gate tests holding a `Report` in its pinned phase while
    commits, `Lookup`, and `Tree` pages complete; mixed page and report reads observing
    one exact `EngineVersion`; invariant-sum stress tests under continuous writes.
  - Property tests for `ContinuePolicy::Resume` under interleaved insertions, removals,
    directory replacements, and `.gitignore` reclassifications: assert every persistent
    entry appears once in total order, transient entries appear at most once, and
    replaying `changes(first..last)` reproduces one coherent read at `last`.
  - Paired latency/throughput probe (`read_guard_probe`) recording commit and lookup
    latency before and after on 50k and 300k trees.
- **Phase 2 (Unified filtering, aggregates, schema):**
  - Exhaustive membership-agreement property tests asserting `Flat`, `Aggregate`, and
    `Report` admit the exact same entry set for generated `Filter` values (including
    `%`, backslashes, non-UTF-8 bytes, classification IDs, literal prefixes, ancestor
    names, and `±1 ns` boundaries in Rust and Python).
  - Reference-model randomized commit tests holding `symlinks`, `others`, and
    `incomplete_dirs` equal to a cold walk across inserts, removals, kind replacements,
    permission toggles (`000` ↔ `755`), and `.gitignore` changes (both partitions, lazy
    and materialized).
  - Golden corpus, Python parity (`parity-check`), opened-root session goldens, and
    `fdu.report/15` with `section_versions` conformance tests across JSON, JSONL, and
    YAML.
- **Phase 3 (Change following and degradation):**
  - `LookupMany` equivalence tests against single-path `Lookup` at the same version,
    plus `MAX_LOOKUP_PATHS + 1` limit refusal in Rust and Python.
  - Concatenated bounded `changes(max_commits=k)` equivalence against unbounded polls,
    and `ChangeDetail::Impact` union equivalence against `ChangeDetail::Commits`.
  - `Impact` tests verifying deleting a 500-file subtree emits one `removed_subtrees`
    path (not `all_dirty`), remove-and-recreate stays representable, and overflow on any
    list falls back to `all_dirty`.
  - Fault-injection session goldens for `ENOSPC`/kqueue watch-init failure and
    mid-session observer death confirming `Ready`, `Stale`, and `ObservationGap`,
    continued reads, and working `refresh()`.
- **Phase 4 (Graph extraction):**
  - Cross-surface (`fdu-core`, CLI, Python) tests confirming
    `--extract=graph --ignored=exclude` skips `.venv/`/`node_modules/` without reading
    or parsing ignored files, reports accurate `StructureCoverage`, and stays
    byte-identical under default `Filter::default()`.
  - Path-independence tests for `ContentUnit::Structure` sidecars covering warm hits,
    single-file edits, extractor version bumps, per-file limit changes, cumulative cap
    changes, corrupt/unreadable sidecar fail-closed recovery, and non-interference with
    `lines`/`code`/`words` sidecars.
  - Installed-wheel tests for Python streaming graph output matching `create_graph_file`
    byte for byte.
- **Release stability and correctness gates:** Run the
  [correctness runbook](../../guides/correctness-runbook.md) and `make semver-check`
  before tagging `0.9.0`.

## Rollout Plan

1. **Optional additive pre-release (`0.8.2`) or direct integration on `main`:** Phase 1
   (`1.1` pinned reports and `1.2` resumable continuations) is 100% additive and can
   either cut a patch release if early liveness relief is wanted or sit on `main` ahead
   of `0.9.0`.
2. **Qualifying Embedder Release (`fdu 0.9.0`):** Ships Phases 1, 2, 3, and `B.1`
   together so downstream consumers pay **one** coordinated breaking minor upgrade:
   - Rust SemVer breaks documented in `0.9.0` release notes: `PortablePath` escapes
     backslashes as `%5C`; `EntrySelection` is replaced by `Filter`; `Selection`
     admission fields move onto `Selection::filter`.
   - Wire schema bump documented with section-level granularity (`#251`):
     `fdu.report/14` → `fdu.report/15` introducing `section_versions`.
   - Python breaks documented with migration examples: `EntrySelection` → `Filter`
     (preserving dataclass defaults on all additive fields).
   - **Downstream adoption milestone:** `fdu 0.9.0` satisfies the qualifying
     single-release prerequisite for Metabrowser’s opt-in swappable `fdu` inventory
     backend (`plan-2026-12-01-swappable-inventory-backend-on-fdu.md`), qualified
     strictly against installed `fdu 0.9.0` wheels via provider conformance tests.
3. **Additive `0.9.x` releases:** Ship `B.2` (`ContentUnit::Structure` sidecar caching),
   `B.3` (Python streaming graph consumption), and Track C performance/observation
   improvements with zero breaking changes.
4. **Default-on readiness milestone:** Once Track C’s wheel matrix (`fdu-qwjo`
   `musllinux` and `win_arm64`, and `fdu-8fu0` `cp313t`/`cp314t`) and measured
   `A3`/`A4`/pinned-pages improvements ship, downstream embedders can promote `fdu` from
   opt-in to default across supported platforms.

## Open Questions

Feedback from both `fdu` maintainers and interactive embedder maintainers (including
Metabrowser) is specifically requested on these points before implementation begins:

1. **Should `Filter` own `size: SizeMetric` and `time: TimeBasis` directly?** Putting
   `size` and `time` on `Filter` makes `Filter` completely self-contained across `Flat`,
   `Aggregate`, `Report`, and `GraphExportOptions` (because `min_size`/`max_size` depend
   on `SizeMetric` and `window` depends on `TimeBasis`). The tradeoff is that a `Report`
   still needs `size` and `time` for display/sorting when `Filter` has no size/time
   predicate—having `Selection` read them from `Selection::filter.{size, time}` keeps
   one source of truth with zero duplication.
   Confirm whether any caller wants display `size`/`time` to differ from filter
   `size`/`time`.
2. **Exact bounds for `LookupMany` and structured `Impact`:** This plan proposes
   `MAX_LOOKUP_PATHS = 1_024` and independent bounds of `256` each for `changed_paths`,
   `ancestor_paths`, and `removed_subtrees` (keeping `MAX_DIRTY_PATHS = 256`). Do
   interactive embedder churn profiles (such as `git checkout` or package-manager
   installs) benefit from a larger `MAX_CHANGED_PATHS` (for example, `512` or `1_024`)
   before escalating to `all_dirty`?
3. **Keep `Impact::dirty_paths` populated alongside the structured lists in `0.9.0`?**
   Keeping `dirty_paths` populated preserves strict source and behavioral compatibility
   for existing `0.7.0`–`0.8.1` callers at negligible cost (up to 256 paths), or we can
   retire it in `0.9.0` since `0.9.0` is already a breaking minor.
   Confirm preference.
4. **Coordinate `fdu.report/15` with `#251` (`section_versions`) and `Q11`:** This plan
   pairs `fdu.report/15` with `#251` (`section_versions` in the envelope plus a
   `docs/machine-output.md` change table) and keeps `Q11` (default tree symlink
   inclusion when `Filter::kinds` is empty) in Track C so `0.9.0` does not change
   default CLI tree output while still giving embedders strict `U3` symlink listing via
   explicit `Filter::kinds`. Confirm whether `Q11` should stay deferred or move into
   `0.9.0`.
5. **Track `B.1` sequencing:** Landing `B.1` directly on Phase 2’s unified `Filter`
   avoids inventing an interim graph-only filter type and ships in `0.9.0`. Confirm
   whether any code-analysis consumer urgently needs a standalone `--ignored` patch in
   `0.8.2` before `0.9.0`.
6. **Track `B.3` Python streaming shape:** Between
   `PreparedGraph.write_graph_to(writable_stream, ...)` (pushing chunks into a
   caller-supplied file-like object) and `PreparedGraph.iter_graph_jsonl(...)` (yielding
   JSONL record lines lazily), confirm whether one suffices or both are valuable for
   downstream code-graph adapters.
7. **Component index basis for `ignored_from`:** Confirm 0-based component depth (`0` =
   direct top-level child of root, `k` = `portable_path.split('/')[..=k]` is the
   shallowest ignored path) vs 1-based depth so Rust, Python, and embedder badges agree
   without off-by-one translation.

## References

- [jlevy/fdu#516](https://github.com/jlevy/fdu/issues/516): Post-v0.8.1 opened-root and
  graph-extraction roadmap (supersedes
  [jlevy/fdu#215](https://github.com/jlevy/fdu/issues/215))

- [jlevy/fdu#251](https://github.com/jlevy/fdu/issues/251): Schema bumps break consumers
  whose sections did not change

- [fdu Design Principles](../../architecture/fdu-design-principles.md)

- [fdu Engine Architecture](../../architecture/fdu-engine-architecture.md)

- [fdu Surface Architecture](../../architecture/fdu-surface-architecture.md)

- [Query semantics, change following, paging, and observation](plan-2026-11-30-fdu-query-semantics-paging-observation.md)
  (`Q1`–`Q25` decisions and gap ledger mapping)

- [Core efficiency and concurrency](plan-2026-11-30-fdu-core-efficiency-and-concurrency.md)

- [Code structure scanners](plan-2026-11-30-fdu-code-structure-scanners.md)

- [Opened-root inventory engine](plan-2026-08-25-fdu-opened-root-inventory-engine.md)

- [Upstream embedder gap ledger](../../reviews/review-2026-11-30-embedder-gap-ledger.md)

- [Graph extraction guide](../../guides/graph-extraction.md)

- [Machine-output reference](../../../machine-output.md)

- Beads: `fdu-ekx9` (roadmap epic), `fdu-dmcv` (`fdu-p7q1`), `fdu-jwor`, `fdu-360v`,
  `fdu-ciw9`, `fdu-q4qg`, `fdu-2lvx`, `fdu-ab6j`, `fdu-uan9`, `fdu-faqv`, `fdu-0gyj`,
  `fdu-15ie`, `fdu-dkrn`, `fdu-u5x5`, `fdu-9pxh`, `fdu-x510`, `fdu-bxrr`, `fdu-toux`,
  `fdu-61o0`, `fdu-x6ls`, `fdu-61hn`, `fdu-fydz`, `fdu-qwjo`, `fdu-8fu0`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
