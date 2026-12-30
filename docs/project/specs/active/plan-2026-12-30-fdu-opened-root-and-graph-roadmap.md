# Plan: Post-v0.8.1 Opened-Root and Graph-Extraction Roadmap

**Date:** 2026-12-30 (last updated 2026-12-30)

**Author:** fdu project, with LLM assistance

**Status:** Draft, revised for PR #519 Review A (epic `fdu-ekx9`; tracks
[jlevy/fdu#516](https://github.com/jlevy/fdu/issues/516), superseding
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
natively on `PreparedCapture`, the CLI graph stream, and `fdu.prepare_graph()`, with no
host-side mirrors, retry loops, re-escaping shims, or post-hoc filtering.

Every item is designed as a composable `fdu-core` primitive that serves all three
surfaces (`fdu-core`, `fdu` CLI, and `fdu` Python) under
[fdu Design Principles](../../architecture/fdu-design-principles.md),
[fdu Engine Architecture](../../architecture/fdu-engine-architecture.md), and
[fdu Surface Architecture](../../architecture/fdu-surface-architecture.md).
Where multiple narrow requirements collapse into one cleaner abstraction—most notably
one compiled admission `Filter` shared by opened `Flat`, `Aggregate`, `Report`, one-shot
CLI/Python queries, and graph extraction—this plan chooses the unified model.
Host-specific presentation policies stay out of `fdu`.

### Independent Consumer Qualification

This roadmap qualifies two independent consumer shapes so neither blocks the other:

| Consumer shape | Smallest useful contract | Qualification gate |
| --- | --- | --- |
| Interactive swappable inventory (for example, Metabrowser’s optional `fdu` backend) | Optional pinned Python wheel, one `OpenedIndex` per root, one `read()` per provider request, versioned invalidations, durable observation state, and explicit limits | Shared provider conformance suite, goldens, and full route matrix run against both reference provider and installed wheel; existing provider stays default until a separate adoption decision |
| Optional CLI code-analysis consumer (for example, Metabrowser’s Code tab) | Independently installed `fdu` executable, scan-free capability discovery, reader-first versioned reports, and a single-pass filtered graph JSONL stream with canonical file identity, optional per-file metrics, and complete-envelope verification | Works with any inventory provider and requires no wheel; missing CLI leaves browsing untouched; unsupported graph capabilities leave supported reports usable |

This document consolidates the remaining unimplemented scope from
[query semantics, change following, paging, and observation](plan-2026-11-30-fdu-query-semantics-paging-observation.md)
and
[core efficiency and concurrency](plan-2026-11-30-fdu-core-efficiency-and-concurrency.md)
onto the `v0.8.1` codebase, preserves every recorded maintainer decision (`Q1`–`Q25`),
adds post-`0.8.0` graph-extraction and CLI enablers (Track B: `B.1`–`B.5`) and
reader-first report-schema section compatibility (`#251`), and sequences implementation
by consumer risk.

## Goals

- **Lossless, unambiguous path identity:** Escape backslashes as `%5C` in
  `PortablePath`, provide explicit validated portable path inputs alongside explicit
  literal native path inputs across Rust and Python so no returned path can alias a
  different file on input, and publish the same root-relative portable identity on
  one-shot file rows and graph file records.
- **One compiled admission model with consistent semantics:** Replace `EntrySelection`
  and `Selection`’s admission fields with one `Filter` compiled once in `fdu-core`
  against `(scope, registry, time, size, path_identity)`, explicitly separating entry
  admission, traversal pruning, structural context, and directory metric semantics so
  `Flat`, `Aggregate`, `Report`, CLI, and graph extraction cannot silently disagree.
- **Honest aggregates, scoped work, and trees:** `RollUp` and `RollUpSummary` report
  descendant `symlinks`, `others`, and `incomplete_dirs` in both partitions combined
  with owner `children_complete`, depth frontiers, and `ControlCoverage`; subtree scope
  bounds work prediction before walking; `Report(Tree)` lists leaf kinds named in
  `Filter::kinds`; `ViewSpec::Extensions` supports `Raw`, `Logical`, and `Canonical`
  levels; rows can opt into 0-based `ignored_from` provenance.
- **Honest live paging, cut-accurate change polls, and durable observation state:** Keep
  strict `Fail` as the default continuation policy and specify opt-in `Resume` as
  ordered live enumeration from `first_version` with explicit mixed-chain reporting;
  provide `LookupMany`, borrowed-journal bounded/impact-only polls returning
  `(cursor, version, state)` at the cut, authoritative structured `Impact` with
  source-collapsed `removed_subtrees` prefix tombstones, and a durable typed
  `ObservationState` separate from `Freshness` and bounded `issues`.
- **Measurable non-blocking concurrency under bounded memory:** Move `Report` walks off
  the index write-blocking `RwLock` onto chunked CoW `PinnedIndex` snapshots with
  transitive byte accounting, an explicit pressure policy, and off-lock live capacity
  observation over a pinned mount list.
- **Single-pass filtered, cached, and capability-discoverable graph extraction:** Bind
  `Filter` at capture time (`Scope.population` pushdown before analyzers run), negotiate
  a versioned wire contract (`fdu.graph/2`) for filtered and metric-enriched single-pass
  CLI graph streams while keeping unfiltered `fdu.graph/1` stable, expose scan-free CLI
  capability discovery (`fdu --capabilities`), add verified-read bounded
  `ContentUnit::Structure` sidecars, and add a borrowed binary writable sink in Python.
- **Reader-first schema stability:** Ship `fdu.report/15` reader fixtures and migrate
  strict consumers to `section_versions` (`#251`) before releasing the `0.9.0` writer.

## Non-Goals

- **Host-specific wire types or query names:** `fdu` does not define
  application-specific query vocabularies, treemap layouts, HTTP/SSE relays, or async
  runtimes. Interactive hosts compose their routes over `fdu`’s generic projections.
- **Host-specific presentation fields:** Per-directory dominant extension coloring
  (`U10` / `fdu-v6cq`, declined in `Q18`) remains parked out of scope.
- **Speculative optimizations without a second caller or measurement:** Multi-report
  fused walks (`U11` / `fdu-9zjw`, `Q14`), columnar page accessors (`fdu-g20s`, `Q18`),
  maintained logical-extension indexes (`Q15`), Python text sinks and threaded graph
  iterators, and arena-packed storage rewrites (`B1`–`B3`) stay deferred until measured
  demand or a second caller justifies them.
- **Public panic-injection or internal test seams in `fdu-py` (`#215` F18):**
  Unnecessary once observation degrades natively and `fdu-core` tests engine invariants
  directly.
- **Content analysis inside `OpenedIndex`:** Opened roots remain metadata-only
  (`fdu-77wc` tracks any future opened-root content/treemap rollup design separately).
- **Retained historical index snapshots for client page lifetimes:**
  `ContinuePolicy::Resume` is live enumeration over advancing versions, never historical
  snapshot retention.

## Background

### Verified `v0.8.1` State and Gaps

Audit of `main` at `4ea422ae4` (`v0.8.1` plus stability records) and live consumer
codebases confirms that the opened-root lifecycle, `#[non_exhaustive]` public types
(`#242`), and compact 96-byte `Slot` storage (`#501`) are in place, while the following
gaps remain:

| Area | Verified `v0.8.1` state | Consequence |
| --- | --- | --- |
| Path input aliasing | `push_text` (`crates/fdu-core/src/opened/read.rs`) escapes only `%` to `%25`, leaving POSIX backslashes unescaped; `PortablePath::new` (`engine_contract.rs:942`) is `pub(crate)`; `Lookup`, `Tree`, `RollUp`, `refresh`, `prioritize`, and `Impact` take native `PathBuf` | With `a%b.py` and `a%25b.py` both present, passing `a%b.py`’s returned `portable_path="a%25b.py"` into `Lookup` selects `a%25b.py` instead; backslashes also fail ancestor-name validation |
| Filter disagreement | `Selection` (`query_selection.rs`) and `EntrySelection` are separate types; `opened/read.rs` evaluates `Flat`/`Aggregate` on entry-own attributes without ancestor pruning, while `query_subtrees.rs:80` prunes excluded ancestor directories and measures directory subtrees | Running `read(Flat, Aggregate, Report(files))` at one version with equivalent predicates returns different entries for `kind=dir, min_size=10_000` (directory `big` with a 20 KiB child) and for `kind=file, exclude=big` |
| Work prediction and owner completeness | `opened/read.rs` `report_work` preflight charges whole-root entry count before subtree seeking; `RollUp` and `RollUpSummary` (`index.rs`) omit `symlinks`, `others`, and `incomplete_dirs` and exclude their owner directory; `query_report.rs` skips `Symlink \| Other` in trees | Small subtree queries under huge roots are pre-refused; symlink-only folders appear empty; `incomplete_dirs == 0` alone cannot distinguish an empty folder from an unreadable owner; filtered trees drop symlinks |
| Extension levels and ignore provenance | `ViewSpec::Extensions` tallies raw extensions only (`classify.rs:355` already computes `logical_extension()` and `canonical_extension()`); rows expose only `ignored: bool` | Callers needing logical/canonical tallies or ignored-ancestor badges must walk rows or issue second reads |
| Live paging | `opened/read.rs` fails `Continue` whenever `record.version != version`, though `ContinuationRecord` holds `ChildPosition` and `PortablePath`; directory-first tree order can re-emit a path replaced from dir to file across pages | Listings over `MAX_PAGE_ROWS` (4,096) fail during discovery or churn; naive resumption can duplicate entries or loop under churn |
| Bounded polls and invalidation | `index.rs:4816` `since()` clones the entire retained tail and returns current `IndexState`; `Lookup` is single-path under `MAX_READ_PROJECTIONS = 16`; `Impact::dirty_paths` mixes exact entries and ancestors under `MAX_DIRTY_PATHS = 256` with no prefix tombstone | Bounded truncation leaks newer `Ready` state onto `Discovering` batches; >16 dirty paths split versions; deleting ~250 files overflows to `all_dirty`; remove-and-recreate or file-to-dir transitions leave stale leaves cached |
| Observation failure | `Watcher::for_scope(...)?` (`opened.rs:778`) fails `open()` on watch errors; `ObservationTransition::Failed` (`index.rs:3756`) sets `LifecyclePhase::Failed` | Watch exhaustion (`ENOSPC`/`EMFILE`) or observer loss destroys readability; bounded `issues` cannot durably record lost observation across refreshes |
| Read concurrency | `IndexHandle` (`index.rs:1927`) is `Arc<RwLock<Index>>`; `opened::read` holds `read_with` across `Report`, `Flat`, and `Aggregate` (up to 1M rows each) | Walking reports stall commits and queue point reads behind waiting writers |
| Schema migration and CLI code analysis | `fdu.report/14` has one whole-document schema string (`#251`) verified verbatim by live CLI plugins (`fdu_runner.py`); `cli_graph_extraction.rs` rejects `--ignored` and selection flags; `GraphInventory::visit` walks unconditionally after capture; `fdu.graph/1` has no `scope.filter` extension; `ContentUnit` has `Lines`/`Code`/`Words` only; Python `write_graph` writes only to a new file | Writer-first `/15` bump breaks live Code routes; graph extraction parses `.venv/`/`node_modules/` and requires a second `--view=files --analyze=code` scan whose membership and extension allowlist can drift (for example, `.hlean`); empty or summary-stripped exit-2 streams can be misread without complete-envelope checks |

### Relationship to Earlier Plans and Maintainer Decisions

All 25 joint design questions (`Q1`–`Q25`) resolved by the maintainer in
[plan-2026-11-30-fdu-query-semantics-paging-observation.md](plan-2026-11-30-fdu-query-semantics-paging-observation.md#decisions-both-plans)
remain binding here:

- **One filter from first principles (`Q1`):** Design `Filter` from fdu’s predicates
  rather than promoting `EntrySelection`.
- **Single public-type break (`Q3`):** Paid in `0.7.0` (`#242`). This plan consolidates
  the remaining planned breaking changes (`PortablePath` escaping, `EntrySelection` →
  `Filter`, authoritative structured `Impact`, and `fdu.report/15`) into one coordinated
  minor release (`0.9.0`), gated by a reader-first migration order.
- **Symlinks and type groups (`Q25`):** Type groups classify regular files only;
  symlinks belong to no type group and are listed and counted on their own.
- **Embedder gate boundary (`Q24`):** `U9` (live position-resumable continuations), `U4`
  (walk-answered extension levels), `G11` (`ignored_from`), and `U3`’s strict fix
  (explicit `Filter::kinds` lists symlinks) are in the gate; `U4` maintained keys, `G15`
  (`groups` view), `U3` default tree symlinks (`Q11`), and `Q16` node-budgeted trees
  follow in Track C.

## Design

### Approach

The design preserves fdu’s core invariant—one authoritative `Index`, one atomic `Commit`
boundary, pure read projections, and three agreeing surfaces—while closing all Review A
and `#516` gaps through five concrete contracts:

1. **Unambiguous path identity on every input and output.** `PortablePath` escapes both
   `%` (`%25`) and backslashes (`%5C`), and every API accepting a path distinguishes a
   validated `PortablePath` from a literal native `PathBuf` without ever guessing from
   `%` characters. One-shot file rows and graph file records share the same canonical
   root-relative portable identity alongside lossless native keys.
2. **One compiled admission model.** `Filter` is compiled once in `fdu-core` against
   `(scope, registry, time, size, path_identity)` with explicit, unified rules for
   admission, ancestor pruning, structural context, subtree vs lexical prefix scope, and
   directory metric evaluation.
3. **Honest live-session semantics.** `ContinuePolicy::Resume` is specified honestly as
   ordered live enumeration with explicit mixed-chain metadata and `(key, eligibility)`
   persistence; bounded change polls cut the borrowed journal cleanly with state at the
   cut; structured `Impact` is authoritative with source-collapsed `removed_subtrees`
   prefix tombstones; `ObservationState` is a durable typed state on `IndexState`.
4. **Measurable non-blocking reads with transitive accounting.** `OpenedIndex` uses a
   chunked CoW `Arena<Slot>` with transitive byte accounting (beyond the 96-byte
   `Slot`), an explicit pressure policy, one shared read-only query interface across
   owned and pinned storage, and off-lock live capacity observation over a pinned mount
   list.
5. **Reader-first wire evolution and independent single-pass CLI graph streams.** Strict
   consumers migrate to `/14` plus `/15+` `section_versions` before the `0.9.0` writer
   ships; filtered and metric-enriched graph streams negotiate `fdu.graph/2` (pushing
   eligible filters into `Scope.population` before capture/analysis and exposing
   `fdu --capabilities`) while unfiltered `fdu.graph/1` remains stable;
   `ContentUnit::Structure` sidecars enforce full `Fingerprint` (including `dev`),
   verified-read preservation on cache hits, and bounded pre-allocation decoding.

### Components

#### 1. Unambiguous Path Identity and Unified Compiled Filtering (Phase 1)

- **Separator-free `PortablePath` and explicit portable vs native inputs (`fdu-q4qg`,
  `A3`, `Q9`):**
  - Update `push_text` (`crates/fdu-core/src/opened/read.rs`) to escape both `%` as
    `%25` and a backslash as `%5C` on every platform (fast path checks
    `!text.contains(['%', '\\'])`).
  - Expose a validated public constructor `PortablePath::parse(&str) -> Result<Self>` in
    `fdu-core` (and typed `fdu.opened.PortablePath` / `fdu.PortablePath` in Python)
    validating canonical spelling, no raw backslashes, no empty/`..`/`.` traversal
    segments, valid uppercase hex escapes, and platform byte rules once in core.
  - Introduce
    `#[non_exhaustive] pub enum EntryPath { Portable(PortablePath), Native(PathBuf) }`
    (mirrored in Python as explicit `PortablePath` vs `Path` / native `str`, or explicit
    `portable_path=` / `native_path=` constructors—never guessing from `%` characters).
  - Accept `EntryPath` on `Lookup`, `LookupMany`, `Tree`, `RollUp`, `refresh`,
    `prioritize`, and literal path filters, and emit `PortablePath` (not native
    `PathBuf`) on opened-root `Impact` paths so every path returned by an opened read or
    change poll round-trips straight back to the exact same entry even when `a%b.py` and
    `a%25b.py` coexist.
  - Keep native inputs strictly literal.
    Preserve `Q1`’s native path matching for one-shot CLI invocations, documenting how
    canonical portable literals bind onto native paths when supplied.
  - Explicitly distinguish a **subtree scope** from a **lexical path prefix** as two
    typed values on `Filter`:
    - `pub subtree: Option<SubtreeScope>` (a validated directory `EntryPath`, matching
      descendants of that directory, with an explicit `include_self: bool` policy: root
      is always a traversal boundary, and a non-root subtree directory is a selectable
      directory candidate when `kinds` admits directories and `include_self` is set);
    - `pub path_prefix: Option<PortablePathPrefix>` (a lexical portable-path prefix
      matching any entry whose `portable_path` starts with that string, rejecting
      prefixes truncated inside a `%XX` escape—distinct from `SubtreeScope` so `src`
      never accidentally aliases `src-old`).

- **Compiled unified admission `Filter` (`fdu-2lvx`, `fdu-ab6j`, `fdu-uan9`, `A5`, `A6`,
  `A7`, `Q1`, `Q25`):**
  - Define `#[non_exhaustive] pub struct Filter` (with `Default`, `Clone`, `Debug`,
    `PartialEq`, `Eq`) owning all admission predicates and one effective clock/metric
    pair (tentative decision 1):
    - `pub ignored: IgnoredEntries` (`Include`, `Exclude`, `Only`—single axis, dropping
      `EntrySelection::exclude_ignored`);
    - `pub min_size: Option<u64>`, `pub max_size: Option<u64>`, `pub size: SizeMetric`
      (inclusive range in `size` metric; callers with strict upper bounds `size < n`
      translate to `max_size = n - 1`, with `n == 0` treated as an empty filter);
    - `pub kinds: Vec<EntryKind>` (empty means all kinds);
    - `pub window: TimeWindow`, `pub time: TimeBasis` (inclusive lower bound `since`,
      exclusive upper bound `before`, on `time` clock; Python accepts `int` epoch
      nanoseconds including pre-epoch negative values alongside `datetime` and
      RFC3339/`@sec.nsec` strings, explicitly rejecting `bool` instances and `i64`/`u64`
      overflow);
    - `pub include: Vec<Pattern>`, `pub exclude: Vec<Pattern>` (globs evaluated against
      root-relative paths; exclude always wins over include);
    - `pub subtree: Option<SubtreeScope>`,
      `pub path_prefix: Option<PortablePathPrefix>`, and
      `pub ancestor_names: Vec<String>` (literal portable component names; empty, `.`,
      `..`, `/`, or a backslash refused);
    - `pub names: Vec<NamePredicate>` where
      `#[non_exhaustive] pub enum NamePredicate { LogicalExtension(String), TerminalSuffix(String), ExactName(String) }`;
    - `pub kind_ids: Vec<String>`, `pub family_ids: Vec<String>`,
      `pub group_ids: Vec<String>` (evaluated via `TypeRegistry`, regular files only per
      `Q25`).
  - **Exact composition truth table (`A6`):**
    - Within each list (`include`, `ancestor_names`, `names`, `kinds`): logical **OR**
      (any element matches; empty list means unconstrained).
    - Across classification lists (`kind_ids`, `family_ids`, `group_ids`): one combined
      classification predicate—logical **OR** across all supplied IDs, admitting regular
      files only (`Q25`); fallback group IDs (`other` / registry fallback) match files
      whose resolved group is that fallback; unknown classification IDs not present in
      the active `TypeRegistry` are rejected at `Filter::compile` validation rather than
      silently returning empty results (unless an explicit allow-unknown mode is ever
      added).
    - Across distinct axes (`ignored`, `size`, `kinds`, `window`, `include`, `subtree`,
      `path_prefix`, `ancestor_names`, `names`, classification): logical **AND**
      (intersection).
    - Exclusions (`exclude` globs): always win over `include` and every other axis.
    - Name matching: `LogicalExtension` compares against
      `NameClassification::logical_extension()` (`crates/fdu-core/src/classify.rs:355`),
      `Canonical` view grouping compares against
      `NameClassification::canonical_extension()` (`classify.rs:360`), `TerminalSuffix`
      compares lowercase final dotted suffix (`.rs`, never `.tar.gz`), and `ExactName`
      compares ASCII case-folded exact basename (covering `.d.ts`, `.min.js`, `.tar.gz`,
      `.c++`, extensionless names, and custom registries).
      Name classification stays strictly name-based, independent of content-body
      analysis.
  - **Unified compilation and three-part evaluation contract (`A5`):**
    - `Filter::compile(scope, registry, identity)` validates and compiles the filter
      once in `fdu-core` before any projection runs, rejecting impossible/contradictory
      filters once (`min_size > max_size`, empty time window, name or classification
      predicates when `kinds` excludes `EntryKind::File`, `ignored != Include` when
      `read_controls == false`, unknown registry IDs, invalid literal grammar).
    - Separate three distinct concepts explicitly in the compiled evaluator:
      1. **Traversal pruning:** Excluded directories (`exclude` globs matching a
         directory, or `ignored == Exclude` on an ignored directory) prune their entire
         descendant subtree on **every** projection (`Flat`, `Aggregate`, `Report`, and
         graph capture/export), eliminating the `v0.8.1` disagreement where `Flat`
         admitted `big/child.py` under `exclude = ["big"]` while `Report` skipped it.
      2. **Directory size and time policy:** Make entry-own vs subtree-measured
         evaluation explicit on `Filter` (for example,
         `pub directory_metrics: DirectoryMetricBasis` with `Own` vs `Subtree`,
         defaulting to `Own` on entry-level `Flat`/`Aggregate` and `Subtree` on
         aggregate/tree `Report`, and explicitly rejecting `Subtree` on
         `Flat`/`Aggregate` unless a subtree measurement pass is requested, or using
         `Own` uniformly when comparing `Flat`/`Aggregate`/`Report` membership).
         Every projection then agrees bit-for-bit on the eligible population **before**
         ranking, grouping, and presentation.
      3. **Structural context:** Tree views and graph exports may emit non-matching
         ancestor directories strictly as hierarchy containers, explicitly distinguished
         from matched entries (never counted as matched rows).
  - **Subtree scope resolves before work prediction (`A7`):**
    - `opened::read` resolves `Filter::subtree` and `Filter::path_prefix` **before**
      calling `report_work` preflight, walking, shaping, totals, or omission reporting,
      charging work proportional to the resolved subtree rather than the whole root.
    - Seeking to a subtree preserves root-relative glob and `ancestor_names` evaluation,
      inherited `.gitignore` ancestry from root to subtree, and relative display
      `depth`. Maintained summaries are read only when partition, clock, size metric,
      and extension level all match.
  - **Report and cross-surface integration (`A16`):**
    - `Selection` composes `pub filter: Filter` beside presentation fields (`depth`,
      `min_share`, `breadth`, `limit`, `sort`, `reverse`, `type_mix`,
      `extension_level`), inheriting `size` and `time` from `Selection::filter`.
    - Inside opened reads, `Report` evaluates `Filter` against portable identities and
      populates `portable_path` (and optional `NameClassification`) on `FileRow` and
      `TreeNode`.
    - Publish the same canonical root-relative `portable_path` on one-shot report file
      rows and graph file records (alongside existing lossless native path keys,
      `report_position`, and `snapshot` token), keeping display paths separate and never
      leaking absolute root paths into client payloads.

- **Honest subtree aggregates and kind-respecting trees (`fdu-faqv`, `fdu-0gyj`,
  `fdu-15ie`, `A7`, `Q24`):**
  - Extend `InternedRollUp`, `RollUp`, and `RollUpSummary` (all `#[non_exhaustive]`)
    with `pub symlinks: u64`, `pub others: u64`, and `pub incomplete_dirs: u64` in both
    `all` and lazy `unignored` partitions (preserving `#501`’s zero-allocation `Option`
    optimization when a subtree has no ignored entries).
  - Explicitly combine **owner directory completeness** (`children_complete`, exposed on
    `EntryValue` and `TreeNode` and `SummaryRow`) with descendant `incomplete_dirs`,
    scan-depth frontiers, and `ControlCoverage`—because a roll-up counts descendants
    only, `incomplete_dirs == 0` alone never distinguishes an empty directory from an
    unreadable owner. Preserve three-valued `Unknown` vs `Absent` everywhere.
  - **Strict `U3` fix (`fdu-15ie`):** When `Filter::kinds` is non-empty and names
    `EntryKind::Symlink` or `EntryKind::Other`, emit those entries as tree leaves with
    their own attributes (`bytes`, `allocated`, `times`) without following links out of
    scope, keep directory byte sums regular-file-only as documented, and account for
    omitted leaves in `TreeRemainder`. Keep empty-`kinds` default CLI tree behavior
    unchanged until `Q11` is decided separately in Track C.

- **Classifier extension levels (`fdu-dkrn`, `A6`, `Q15`, `Q24`):**
  - Add `#[non_exhaustive] pub enum ExtensionLevel { Raw, Logical, Canonical }` (default
    `Raw`) on `Selection`, CLI `--extension-level raw|logical|canonical`, Python
    `Selection(extension_level=...)`, and `Section::Extensions`.
  - Answer `Logical` via `NameClassification::logical_extension()` and `Canonical` via
    `NameClassification::canonical_extension()`
    (`crates/fdu-core/src/classify.rs:355-362`) by walking admitted files; default `Raw`
    keeps the existing interned-tally path.

- **Opt-in ignore provenance (`fdu-u5x5`, `Q12`, `Q24`, tentative decision 7):**
  - Add an opt-in `RowShape` / report option computing `ignored_from` lazily during row
    emission (zero retained memory and zero cost when disabled).
  - Distinguish three states explicitly: unrequested (omitted / `NotRequested`), unknown
    (control rules disabled or an ancestor `.gitignore` was unreadable/refused),
    known-unignored, and ignored at 0-based component depth `d` of the first effectively
    ignored component (including the entry itself when matched directly, so
    `portable_path.split('/')[..=d]` yields the exact governing path).
    Keep rule-file and line provenance out of this field as a separate concern.

- **Reader-first report schema `fdu.report/15` and `#251` (`fdu-9pxh`, `A13`):**
  - Batch all Phase 1 wire additions into `fdu.report/15` and emit an additive
    `section_versions` map in the JSON/YAML envelope and JSONL header record covering
    `"envelope"` (common status, provenance, coverage, bounds, units, and row-measure
    contract) plus every emitted section name (`summary`, `tree`, `files`, `recent`,
    `extensions`, `types`, `families`, `languages`, `code`, `documents`, `ages`,
    `volumes`).
  - **Mandatory reader-first migration order (`A13`):** Because live strict CLI
    consumers (including Metabrowser’s Code plugin, which validates `fdu.report/14`
    verbatim on both its files/metrics and graph routes) break if the writer flips
    first:
    1. Publish committed `fdu.report/15` and `section_versions` golden fixtures (JSON,
       YAML, JSONL, partial, and simulated unrelated future section bump) and the
       machine-checked section-delta table in `docs/machine-output.md`.
    2. Update strict readers and `fdu --skill` guidance first so readers accept both
       strict `fdu.report/14` and `fdu.report/15+` envelopes by validating `"envelope"`
       and every section actually consumed (rejecting missing or incompatible required
       versions while tolerating unrelated new sections or higher versions on unconsumed
       sections).
    3. Only after downstream readers accept the dual `/14` and `/15+` contract, ship the
       `fdu 0.9.0` writer emitting `fdu.report/15`.

#### 2. Live Enumeration, Cut-Accurate Journal, Structured Impact, and Durable Observation State (Phase 2)

- **Position-resumable continuations as honest live enumeration (`fdu-ciw9`, `A1`, `A2`,
  `Q5`, `Q24`):**
  - Keep strict `ContinuePolicy::Fail` as the default (`ReadProjection::continue_from`).
  - Add `#[non_exhaustive] pub enum ContinuePolicy { Fail, Resume }` and
    `ReadProjection::continue_with_policy(continuation, page, on_moved)` (Python
    `opened.Continue(..., on_moved="fail"|"resume")`).
  - **Honest live-enumeration semantics (`A1`):** Drop any claim that replaying
    `changes(first..last)` reconstructs the exact snapshot at `last` (a subsequent edit
    at `v4 > last`, journal eviction, `all_dirty`, or partial discovery makes exact
    past-snapshot reconstruction impossible).
    Instead:
    - `ContinuationRecord` retains `first_version` (page 1’s version) and `version`
      (previous page’s version).
    - Every `TreePage` and `FlatPage` reports `page_version: EngineVersion`,
      `first_version: EngineVersion`, and an explicit `mixed_versions: bool` flag
      (`page_version != first_version` or any prior page in the chain crossed a
      version).
    - Live clients subscribe to `changes(after = first_version)`, reread affected paths
      at the **current** version (reporting the reread’s own version rather than pinning
      `expected = last`), and resync via a fresh listing on `Reset`, `all_dirty`,
      `Unknown` presence, or `ContinuationUnavailable`. Mixed chains are never cached as
      an exact single-version snapshot; callers requiring an exact export use one
      bounded read or a separate bounded snapshot lifetime.
  - **Ordering, partition-move, and termination rules (`A2`):**
    - Define persistence by **(stable ordering key AND continuous filter eligibility)**
      across `[first_version..last_version]`.
    - For `Tree` continuations, directory-first partitioning means replacing directory
      `a` with file `a` after page 1 emitted `a` as a directory would otherwise visit
      `a` again in the non-directory partition.
      Handle cross-partition transitions explicitly: either carry a per-directory
      partition-change invalidation or define path-keyed replacement semantics (evicting
      any prior entry for that path when the consumer applies a non-matching kind),
      documented explicitly in Rust and Python.
    - For removed parents or replaced `next_level_first`, bound ancestor/successor
      search work against `page.max_work` (returning `QueryLimit` rather than scanning
      unboundedly) and document that progress is guaranteed under finite churn while
      unbounded insertions ahead of the cursor can prevent termination.
    - Specify continuation token consumption timing explicitly: a token is consumed only
      when its page returns a valid page result; if a later projection in a mixed
      `ReadRequest` fails the whole read, or if the continuation’s own projection hits
      `Limit` or `Refused`, restore the record (subject to table capacity).
    - Include retained `Filter` heap bytes in `ContinuationRecord::retained_bytes()`
      against `MAX_CONTINUATION_RECORD_BYTES`.

- **Batched path lookups (`fdu-x510`, `A3`, `A10`):**
  - Export `pub const MAX_LOOKUP_PATHS: usize = 1_024;` (test candidate; verified
    against the maximum rereadable `Impact` set before freezing) from `fdu-core` and
    `fdu.opened`.
  - Add `ReadProjection::LookupMany { paths: Vec<EntryPath>, shape: RowShape }`
    (constructed via `ReadProjection::lookup_many(paths, shape)`) and
    `ProjectionResult::LookupMany(Vec<Knowledge<EntryValue>>)`.
  - Enforce `paths.len() <= MAX_LOOKUP_PATHS` with `Error::LookupPathLimit`, classified
    in `Error::is_request_bound` → Python `OpenedIndexLimitError`. Charge `Work` per
    path identically to single-path `Lookup` at the read’s single `EngineVersion`.

- **Cut-accurate bounded and impact-only change polls (`fdu-bxrr`, `A8`):**
  - Add `#[non_exhaustive] pub enum ChangeDetail { Commits, Impact }` (default
    `Commits`), plus additive `pub max_commits: Option<NonZeroU32>` and
    `pub detail: ChangeDetail` on `ChangeRequest` (mirrored on Python
    `OpenedIndex.changes()`).
  - Iterate the borrowed journal up to `max_commits` **without cloning the unselected
    tail**; for `ChangeDetail::Impact`, fold impacts directly in place without cloning
    commit bodies.
  - **State at the cut (`A8`):** Retain or reconstruct `(cursor, version, state)` at the
    **last included commit** so a bounded poll stopping inside a `Discovering` prefix
    never leaks a later `Ready` or `Unavailable` state onto that batch.
    Expose `head_version: EngineVersion` (the index’s current head at poll time)
    separately on `ChangePoll` so callers can tell whether more commits remain queued.
  - Define exact behavior at the cut for `Idle`, `Reset`, `ChangeCancel`, and state-only
    transitions (such as discovery finish or observation loss).

- **Authoritative structured `Impact` with deletion semantics (`fdu-toux`, `A9`, `A10`,
  `Q4`, tentative decisions 2 and 3):**
  - Replace the single mixed `dirty_paths` list at the coordinated `0.9.0` breaking
    boundary with three independently bounded `Vec<PortablePath>` lists on `Impact`
    (retiring `dirty_paths` as authoritative; if a compatibility helper is provided, it
    must be an explicit conservative conversion that escalates to `all_dirty` whenever
    combined unique paths exceed 256 or `removed_subtrees` is non-empty):
    - `pub removed_subtrees: Vec<PortablePath>` (candidate bound
      `MAX_REMOVED_SUBTREES = 256`): **ordered prefix tombstones** naming removed or
      moved-away roots, collapsed at the mutation source *before* checking overflow so
      deleting a 500-file directory emits one root entry instead of overflowing;
    - `pub changed_paths: Vec<PortablePath>` (candidate bound
      `MAX_CHANGED_PATHS = 256`): exact inserted, modified, reclassified, or
      kind-changed entries;
    - `pub ancestor_paths: Vec<PortablePath>` (candidate bound
      `MAX_ANCESTOR_PATHS = 256`): ancestor directories whose roll-ups changed
      (aggregate-only, distinct from exact leaf/kind edits).
  - **End-to-end deletion and coalescing semantics (`A9`):**
    - Consumers apply `removed_subtrees` prefix tombstones **before** applying surviving
      upserts from `changed_paths` (re-read via `LookupMany`), so removing `a/old.py`
      and recreating `a/new.py` in one poll evicts stale descendants under `a/` before
      inserting `a` and `a/new.py` (or escalates to `all_dirty` if recreated descendants
      exceed the bound). `Impact::merge` preserves this ordering across coalesced
      commits.
    - When `LookupMany` returns a non-file entry (directory, symlink, or other) for an
      exact path in `changed_paths`, file-catalog consumers evict any prior file record
      at that path unconditionally; aggregate-only `ancestor_paths` update directory
      roll-ups without triggering leaf eviction.
  - Keep `ChangeOutcome::Reset` strictly distinct from `Impact::all_dirty`, preserve
    affected `ImpactDomain`s on overflow, charge all retained path bytes against
    `journal_capacity_bytes`, and prove by compile-time/unit invariant that the maximum
    non-`all_dirty` reread set fits inside `MAX_LOOKUP_PATHS`. Benchmark `git checkout`
    and package-install churn before freezing the `256` / `1,024` candidate bounds.

- **Durable typed `ObservationState` and graceful degradation (`fdu-61o0`, `A11`,
  `Q6`):**
  - Add a durable
    `#[non_exhaustive] pub enum ObservationState { Disabled, Starting, Active, Unavailable { reason: IssueKind } }`
    field on `IndexState`, completely independent of `LifecyclePhase`, `Coverage`,
    `Freshness`, and the bounded `issues` ring—so a manual `refresh()` can report
    `Freshness::Fresh` at an instant and `issues` ring eviction can rotate old entries
    without ever erasing the fact that live observation is `Unavailable`.
  - Classify recoverable backend/watch errors (`ENOSPC`, `EMFILE`, kqueue limits,
    unsupported watch scope, mid-session observer exit) separately from fatal errors
    (invalid open configuration, lock poisoning, engine panics, fatal discovery
    failure).
  - At `open()`, a recoverable `Watcher::for_scope` failure sets
    `observation = ObservationState::Unavailable`, records an `ObservationGap` issue,
    and continues normal discovery (`Discovering` → `Ready`,
    `Freshness::Stale`/`Partial`).
  - During discovery or after `Ready`, recoverable observer death preserves the current
    `LifecyclePhase` (`Discovering`, `Ready`, or `Stopped`), transitions `observation`
    to `Unavailable`, marks `freshness = Freshness::Stale`, publishes one observable
    state-transition commit on `changes()`, tears down the dead watcher worker cleanly,
    keeps reads and manual `refresh()` functional, and lets `close()` succeed cleanly
    without propagating the already-handled observer error.

#### 3. Validated Non-Blocking Pinned Reads (Phase 3)

- **Chunked CoW `Arena<Slot>` with honest pressure policy and transitive accounting
  (`fdu-p7q1`, `fdu-5ao5`, `A4`):**
  - Build cleanly on `v0.8.1`’s `#501` 96-byte `Slot` layout (`index/index_arena.rs`),
    with `Owned(Vec<Slot>)` for detached/CLI indexes and `Shared(ChunkedArena<Slot>)`
    for `OpenedIndex`. Expose one shared read-only query trait/interface over both owned
    `Index` and `PinnedIndex` so report/query logic is never duplicated.
  - **Measurable normal-load guarantee and explicit pressure policy (`A4`):** Do not
    claim unconditional zero-wait liveness alongside a blocking copy budget.
    Instead:
    - Under normal load (copy bytes within budget and active pins within cap), commits
      and point reads proceed without waiting on in-flight `Report` walks.
    - Under memory pressure (when transitive CoW copy bytes reach the configured
      budget), bound transient memory cleanly by preferring read-side admission control
      (bounding concurrent active pins or refusing/deferring new expensive report walks
      before publication).
      Where a writer must wait on active pins, reserve budget **before** mutating live
      state, never hold any lock required by readers, pin drop, or `close()`, and honor
      shutdown/cancellation wakeups so deadlock is impossible.
  - **Transitive byte accounting (`A4`):** Charge copied bytes across all concurrent
    pinned versions using actual transitive heap size—not just `CHUNK_SLOTS * 96`
    bytes—accounting for cloned `Box<OsStr>` names, `Box<DirectoryEntry>`, child
    `BTreeMap`s, `ExtTallyMap`s, `ControlTable` snapshots, and extension interners.
  - **Long page walks and wide roots (`A4`):** Because `Flat` and `Aggregate` can each
    inspect up to `MAX_PAGE_WORK` (1,000,000 rows) under the read guard—including in
    mixed `ReadRequest`s—measure wide roots, long names, and maximum mixed requests
    during Phase 3 validation.
    If `DirectoryEntry` chunk cloning or long page-guard holds violate tail-latency
    budgets, pull shallow per-directory `Arc` sharing (`fdu-rztb`) or pinned serving
    orders (`fdu-v19o`) forward ahead of freezing Phase 3.
  - **Live capacity observation off the lock:** When a `ReadRequest` includes a
    `volumes` report, extract the listed mount candidates from `PinnedIndex` and perform
    `statfs` / `GetDiskFreeSpaceExW` capacity observation completely outside the index
    guard, resolving `fdu-5ao5`’s capacity-pass version skew while keeping capacity an
    unpinned live host observation.

#### 4. Independent CLI Code-Analysis Track and Graph Extraction Enablers (Phase 4 / Track B)

Track B runs independently on top of Phase 1’s shared `Filter` and canonical portable
identity so CLI code-analysis consumers can ship without waiting on the Swappable
Inventory Python wheel.

- **Capture-time filtered graph extraction and versioned wire contract (`fdu-x6ls`,
  `A14`, `A15`, `A16`, `A18`, Track B.1):**
  - **Bind `Filter` once at capture time (`A15`):** Push eligible restrictions (such as
    `ignored == Exclude | Only` via existing `Scope.population` and `Request::validate`)
    into `prepare_capture()` **before** any content analyzers run.
    Export-time `GraphExportOptions::with_filter(Filter)` may only narrow within the
    capture’s retained facts; attempting to widen beyond capture scope or pass
    contradictory flags (`--ignored=exclude` with `--no-gitignore`) fails at validation
    before scanning. Document control-file/metadata work separately from source opens and
    parses. For navigating inside a served root, pass the served root plus
    `Filter::subtree` (above-root ancestor `.gitignore` rules remain Track C `G14`).
  - **Versioned wire contract (`A14`):** Do not mutate `fdu.graph/1`’s `inventory.scope`
    object silently. Keep unfiltered `fdu.graph/1` byte-compatible for existing readers
    and introduce an explicitly negotiated revision **`fdu.graph/2`** for filtered
    (`B.1`) and metric-enriched (`B.4`) exports, specifying canonical effective scope,
    roots, structural ancestor closure (distinguishing context directories from selected
    entries), limits, and coverage, backed by old-reader fixtures and a machine-checked
    delta table in `docs/machine-output.md`.
  - **Lossless file-to-symbol identity (`A16`):** Emit canonical root-relative
    `portable_path` on graph file records matching one-shot report file rows, alongside
    existing lossless path keys, manifest `report_position` mapping, and `snapshot`
    token, keeping display strings separate and never leaking absolute root paths.
  - **Complete-envelope consumer verification contract (`A18`):** Specify and test
    complete-stream validation across JSON and JSONL: exactly one compatible header,
    ordered records with referential integrity, exact node/edge counts, one terminal
    summary, coverage fields, and process exit status evaluated together.
    Never treat an empty stream or summary-stripped stream (for example, CLI exit 2) as
    complete; distinguish valid empty, explicitly partial, truncated, cancelled, and
    failed runs; require every fallback batch to finish before aggregate success; keep
    source coverage separate from UI display truncation.

- **Single-pass filtered CLI graph projection with optional per-file metrics
  (`fdu-z4v5`, `A17`, Track B.4):**
  - Provide one optional CLI/engine graph projection (negotiated on `fdu.graph/2`,
    backed by one `PreparedCapture` and verified file identity) that combines
    `--analyze=code` / `--analyze=metrics` per-file metric outcomes, detected dialect,
    and extraction disposition directly onto graph file nodes alongside code-structure
    entities and edges—eliminating the two-scan revision skew and host extension
    allowlist drift (such as `.hlean`).
  - Reuse existing metrics and `StructureRegistry` producers with no duplicated
    scanners; mark changed or unavailable observations explicitly; distinguish
    structural ancestor context nodes from selected nodes; reconcile selected,
    inapplicable, capped, unread, and parsed counts accurately.
  - Expose existing cumulative `ExtractionLimits` (`--graph-max-files`,
    `--graph-max-entities`, `--graph-max-relations`, `--graph-max-entities-per-file`,
    `--graph-max-relations-per-file`) to CLI callers, strictly separate from UI display
    limits. Keep dependency inference and visual layout in the host.

- **Scan-free machine-readable CLI capability descriptor (`fdu-uikj`, `A22`, Track
  B.5):**
  - Add a scan-free CLI option (for example, `fdu --capabilities --format json`)
    generated from the exact same `fdu-core` declarations as Python `contract()`.
  - Report supported report/graph/stream/cache schema versions (including
    `section_versions` support), graph projections, ignore modes, registered structure
    dialects, engine limits, and compiled build features (`watch`, `structure`),
    enabling independent CLI consumers to cache capabilities by executable identity
    without version-floor guessing or error-probing.

- **Verified-read, bounded `ContentUnit::Structure` sidecar caching (`fdu-61hn`, `A19`,
  `A20`, Track B.2):**
  - Add `ContentUnit::Structure` (`label() == "structure"`) to `#[non_exhaustive]`
    `ContentUnit` and `ContentUnit::ALL`, storing an independently versioned payload in
    `<key>.structure.analysis.bin` inside `0.8.0`’s `fdu.cache/4` per-unit store.
  - **Correctness and cache key (`A19`):** Cache deterministic per-file facts only
    (initially built-in extractors or custom extractors explicitly declaring
    cacheability, since custom `StructureExtractor`s receive full `ExtractionLimits`).
    Key each cached record by full native identity, **full `Fingerprint` (including
    `dev`, inode, size, mtime, ctime)**, dialect, relevant registry/detection semantics,
    producer `(id, version)`, and per-file policy (`max_file_bytes`,
    `max_entities_per_file`, `max_relations_per_file`).
  - **Verified-read preservation on hits (`A19`):** Preserve the verified-read contract
    when files change, are replaced, or lose permissions between `prepare_capture()` and
    `write_graph()`; never serve stale cached declarations for an edited or removed file
    as current. Exclude transient I/O errors and run-level cumulative truncation from
    caching, and apply filters, file-attempt caps, and ordered cumulative
    entity/relation caps identically across hits and misses.
  - **Bounded decoding, safe merge, and clearing (`A20`):** Check nested entity/relation
    counts, string lengths, and total decoded byte budgets **before allocating**;
    validate spans and entity references; merge updates safely so a filtered export
    never discards unrelated valid cached records; define late save/join on
    cancellation, fail-closed corruption recovery, owner-only private storage, and full
    clearing of symbol names and import targets.
    Keep `--cache=off`, metadata-only runs, and `--analyze=metrics` unchanged, and
    measure warm parse savings vs decode/write/RSS cost before enabling by default.

- **Python streaming graph sink (`fdu-fydz`, `A21`, Track B.3, tentative decision 6):**
  - Start with **one borrowed binary writable sink**:
    `PreparedGraph.write_graph_to(binary_writable, ...)` (and `write_metadata_to`),
    returning the exact same `GraphExportReport` (status and coverage) as
    `write_graph()`.
  - Specify and test short writes, zero writes, sink exceptions, flushing, ownership,
    bounded chunk buffering / backpressure, and extraction worker cleanup; execute all
    Python callbacks strictly outside engine locks (releasing the GIL during Rust
    formatting/extraction and reacquiring only to write bounded chunks).
  - Defer text sinks (incremental UTF-8 handling) and threaded line iterators (explicit
    cancellation and drop-join) until a caller demonstrates a need.

### Route-by-Route Interactive Embedder Proof Matrix (`A12`)

To verify that generic `fdu` primitives satisfy every interactive file-browser route in
one coherent `OpenedIndex.read()` without host workarounds, installed-wheel conformance
tests exercise each concrete route shape and verify projection, view, row, work, path
byte, and count-cap budgets separately:

| Route / interactive operation | Generic `fdu` composition | Budget and contract notes |
| --- | --- | --- |
| Entry lookup and dirty reread | `Lookup(EntryPath)` / `LookupMany(Vec<EntryPath>)` | One `EngineVersion`; `LookupMany <= MAX_LOOKUP_PATHS` |
| Landing folder / lazy directory expansion | `Tree(EntryPath, depth, include_ignored, page)` and `RollUp(EntryPath)` | Combines owner `children_complete` with descendant `incomplete_dirs`, `symlinks`, `others`; respects `ControlCoverage` |
| Filtered folder tree (with symlinks) | `Report(Tree, Filter)` with `subtree`, `kinds`, `group_ids`, `ignored`, `names` | Subtree scope bounds work preflight; returns complete tree or typed `QueryLimit`; `Q16` node budget documented as initially unsupported until Track C |
| Grouped tree (by type group / age) | `Report(Tree, Filter)` per group or age view | Regular files only in type groups (`Q25`); symlinks listed/counted separately; per-folder dominant coloring dropped (`Q18`) |
| Navigation / sidebar breakdowns | `Report(Types, Families, Extensions[Logical\|Canonical])` and `Summary` per preset `group_ids` / time window at one fixed `now` | Explicitly verified against `MAX_READ_PROJECTIONS = 16` (current 5 presets + 5 windows + parent lookup + filtered tree = 12–14 projections; headroom documented; Track C `G15` reduces preset summaries to 1 view) |
| Recent files with ignore badges | `Report(Recent)` (no explicit `sort`, opt-in 0-based `ignored_from`) | Strict `--sort` vs heuristic `recent` preserved (`Q2`); `ignored_from` eliminates second read |
| Full / quick-open catalog | `Flat(Filter, page)` and `Aggregate(Filter)` on page 1, then `Continue(on_moved=Resume)` without recounting the whole population on every continuation page | Mixed chains flagged explicitly; live client follows `changes(after = first_version)` and resyncs on reset/overflow |
| Live incremental delta loop | `changes(detail=Impact, max_commits=...)` reading `(cursor, version, state)` at cut with `removed_subtrees` / `changed_paths` / `ancestor_paths`, followed by one `LookupMany` | Prefix tombstones applied before upserts; non-file exact upserts evict prior leaves |
| Diagnostics and open-time config | `Diagnostics` and `IndexState.observation` | Verifies runtime `TypeRegistry`, hidden allowlist, `one_filesystem`, `follow_symlinks=false`, discovery budget, `prioritize` replace semantics, and `Disabled`/`Active`/`Unavailable` observation; `G14` ancestor ignore base documented as known difference until Track C |
| Independent Code tab (CLI) | `fdu --capabilities --format json` and single-pass `fdu --extract=graph` (`fdu.graph/2`, filtered with optional per-file metrics) | Independent executable; complete-envelope verification (header, summary, and exit); works with any inventory provider |

### API Changes

| Phase | Rust (`fdu-core`) | CLI (`fdu`) | Python (`fdu` / `fdu.opened`) | SemVer impact |
| --- | --- | --- | --- | --- |
| Phase 1 | `PortablePath::parse`, `EntryPath::{Portable, Native}`, backslash `%5C` escaping; `Filter`, `SubtreeScope`, `PortablePathPrefix`, `NamePredicate`, `DirectoryMetricBasis`, `ExtensionLevel`; replace `EntrySelection` with `Filter`; `symlinks`/`others`/`incomplete_dirs` on roll-ups; `ignored_from`; `fdu.report/15` with `section_versions` (`#251`) | `--extension-level`, `--max-size`, `--subtree`/`--prefix`, classification filter flags; `fdu.report/15` with `section_versions` (after reader-first migration) | `PortablePath`, explicit portable vs native inputs, `Filter`, `NamePredicate`, `ExtensionLevel` (replacing `EntrySelection`); `int` ns on `since`/`before` (rejecting `bool`); new fields with defaults on dataclasses | Breaking minor (`0.9.0`), consolidated once |
| Phase 2 | `ContinuePolicy::{Fail, Resume}`, `ReadProjection::continue_with_policy`, `page_version`/`first_version`/`mixed_versions`; `MAX_LOOKUP_PATHS`, `LookupMany`; `ChangeDetail::{Commits, Impact}`, cut-accurate `ChangePoll` with `head_version`; authoritative structured `Impact` (`removed_subtrees`, `changed_paths`, `ancestor_paths`, retiring `dirty_paths`); `ObservationState` on `IndexState` | Unchanged | `opened.Continue(..., on_moved=...)`, `MAX_LOOKUP_PATHS`, `LookupMany`, `OpenedIndexLimitError`, cut-accurate `changes(..., max_commits=..., detail=...)`, structured `Impact`, `ObservationState` | Authoritative `Impact` bundled in `0.9.0`; rest additive |
| Phase 3 | Internal `Arena<Slot>` (`Owned` / chunked CoW `Shared`), `PinnedIndex`, shared read-only query interface, off-lock capacity pass on pinned mount list | Unchanged | Unchanged | Additive / internal |
| Phase 4 | Capture-time `Filter` pushdown (`Scope.population`), negotiated `fdu.graph/2` filtered and optional per-file metric projection, core capability descriptor, `ContentUnit::Structure` | `--ignored` and filter flags on `--extract=graph`, cumulative `--graph-max-*` flags, single-pass metric-enriched `fdu.graph/2`, `fdu --capabilities --format json`, `fdu.cache/4` `structure` unit | `filter`/`ignored` on `prepare_graph()` / `write_graph()`, `ContentUnit.STRUCTURE`, borrowed binary writable `write_graph_to()` | Additive |

## Implementation Plan

Work is sequenced by **consumer risk (`A23`)** into four phases so cross-project
conformance fixtures and reader-first compatibility lead, breaking semantics land
cleanly once, and the Code CLI track proceeds independently on the shared admission
model.

### Phase 1: Compatibility Fixtures, Portable Path Identity, and Unified Admission (`0.9.0` Semantic Core)

- [ ] **1.0 Conformance fixtures and reader-first `#251` compatibility (`fdu-9pxh`,
  `A13`, `A23`):** Publish `fdu.report/15` and `section_versions` golden fixtures (JSON,
  YAML, JSONL, partial, simulated unrelated bump), add the machine-checked section-delta
  table to `docs/machine-output.md`, update `fdu --skill`, and coordinate reader-first
  migration of strict CLI consumers (accepting `/14` and `/15+` section-versioned
  envelopes) before shipping the `0.9.0` writer.
  Add failing cross-project conformance fixtures covering >4,096-row catalogs, wide
  high-churn trees, path identity collisions (`%`, `%25`, backslash, `%5C`), and mixed
  ignored trees.
- [ ] **1.1 Separator-free `PortablePath` and explicit portable vs native inputs
  (`fdu-q4qg`, `A3`, `Q9`):** Escape backslashes as `%5C` in `push_text`; expose
  `PortablePath::parse` and `EntryPath::{Portable, Native}` across Rust and Python for
  lookups, tree/roll-up reads, refresh, prioritize, impact paths, and literal filters;
  distinguish `SubtreeScope` from `PortablePathPrefix`.
- [ ] **1.2 Compiled unified `Filter`, classification predicates, and scoped work
  prediction (`fdu-2lvx`, `fdu-ab6j`, `fdu-uan9`, `A5`, `A6`, `A7`, `A16`, `Q1`,
  `Q25`):** Implement single compiled `Filter` in `fdu-core` with exact truth table,
  unified excluded-ancestor pruning, explicit `DirectoryMetricBasis`, subtree scope
  resolved ahead of `report_work` preflight, canonical root-relative `portable_path` on
  opened and one-shot file rows, and Python `int` nanosecond bounds (rejecting `bool`).
- [ ] **1.3 Honest subtree aggregates, owner completeness, and strict `U3` trees
  (`fdu-faqv`, `fdu-0gyj`, `fdu-15ie`, `A7`, `Q24`):** Add `symlinks`, `others`, and
  `incomplete_dirs` in `all` and lazy `unignored` roll-up partitions, explicitly
  combined with owner `children_complete`, depth frontiers, and `ControlCoverage`; emit
  `Symlink`/`Other` tree leaves when `Filter::kinds` names them.
- [ ] **1.4 Classifier extension levels (`fdu-dkrn`, `A6`, `Q15`, `Q24`):** Add
  `ExtensionLevel::{Raw, Logical, Canonical}` on `Selection`, CLI `--extension-level`,
  Python, and `Section::Extensions`, using `logical_extension()` and
  `canonical_extension()`.
- [ ] **1.5 Opt-in ignore provenance (`fdu-u5x5`, `Q12`, `Q24`):** Add opt-in 0-based
  `ignored_from` on `EntryValue`, `FileRow`, and `TreeNode` distinguishing unrequested,
  unknown, known-unignored, and ignored depth.

### Phase 2: Live Enumeration, Cut-Accurate Journal, Structured Impact, and Durable Observation State

- [ ] **2.1 Live position-resumable continuations (`fdu-ciw9`, `A1`, `A2`, `Q5`,
  `Q24`):** Add `ContinuePolicy::{Fail, Resume}`, `first_version`, `page_version`, and
  `mixed_versions`; specify `(key, continuous eligibility)` persistence, cross-partition
  move handling, bounded successor search, explicit token consumption and restore on
  late errors, and `Filter`-inclusive continuation record byte bounds.
- [ ] **2.2 Batched path lookups (`fdu-x510`, `A3`, `A10`):** Add `MAX_LOOKUP_PATHS`
  (candidate `1,024`), `ReadProjection::LookupMany(Vec<EntryPath>, RowShape)`,
  `ProjectionResult::LookupMany`, `Error::LookupPathLimit`, and Python exports.
- [ ] **2.3 Cut-accurate bounded and impact-only change polls (`fdu-bxrr`, `A8`):**
  Iterate borrowed journal through `max_commits` without cloning the tail; fold impact
  in place for `ChangeDetail::Impact`; return `(cursor, version, state)` at the last
  included commit plus separate `head_version`.
- [ ] **2.4 Authoritative structured `Impact` (`fdu-toux`, `A9`, `A10`, `Q4`):** Replace
  `dirty_paths` with independently bounded `removed_subtrees` (ordered prefix tombstones
  collapsed at the mutation source before overflow), `changed_paths` (exact edits and
  kind transitions), and `ancestor_paths` (aggregate-only); preserve tombstone ordering
  through `Impact::merge` and assert reread set `<= MAX_LOOKUP_PATHS`.
- [ ] **2.5 Durable `ObservationState` and graceful degradation (`fdu-61o0`, `A11`,
  `Q6`):** Add `ObservationState::{Disabled, Starting, Active, Unavailable}` on
  `IndexState`; separate recoverable watch/observer loss from fatal failures; preserve
  actual lifecycle phase, emit one state transition, tear down dead workers, and keep
  reads, manual `refresh()`, and `close()` clean.

### Phase 3: Validated Non-Blocking Pinned Reads

- [ ] **3.1 Chunked CoW `Arena<Slot>` and `PinnedIndex` (`fdu-p7q1`, `fdu-5ao5`, epic
  `fdu-dmcv`, `A4`):** Implement `index/index_arena.rs` on `#501`’s 96-byte `Slot` with
  transitive byte accounting, measurable normal-load guarantee, explicit pressure policy
  (lock-free reserve/cancellation if waiting), one read-only query interface over
  `Owned` and `PinnedIndex`, and off-lock live capacity observation over a pinned mount
  list. Measure wide roots, long names, and 1M-row `Flat`/`Aggregate` guard holds,
  pulling `fdu-rztb` or `fdu-v19o` forward if measurements show contention.

### Phase 4: Independent CLI Code-Analysis Track and Graph Extraction Enablers (Track B)

- [ ] **B.1 Capture-time filtered graph extraction and `fdu.graph/2` (`fdu-x6ls`, `A14`,
  `A15`, `A16`, `A18`):** Push eligible `Filter` restrictions into `prepare_capture()`
  via `Scope.population` before analyzers run; allow narrow-only export filters;
  negotiate `fdu.graph/2` for filtered/enriched exports while keeping unfiltered
  `fdu.graph/1` stable; emit canonical root-relative `portable_path` aligned with
  one-shot rows and manifest `report_position`/`snapshot`; enforce complete-envelope
  stream validation.
- [ ] **B.4 Single-pass filtered CLI graph with optional per-file metrics (`fdu-z4v5`,
  `A17`):** Add optional `fdu.graph/2` projection backed by one `PreparedCapture`
  combining per-file metric outcomes, detected dialect, and extraction disposition onto
  graph file nodes, marking structural context ancestors distinctly from selected nodes,
  and exposing cumulative `--graph-max-*` limits on the CLI.
- [ ] **B.5 Scan-free CLI capability descriptor (`fdu-uikj`, `A22`):** Add
  `fdu --capabilities --format json` generated from the same `fdu-core` declarations as
  Python `contract()`.
- [ ] **B.2 Verified-read, bounded `ContentUnit::Structure` sidecar caching (`fdu-61hn`,
  `A19`, `A20`):** Add `ContentUnit::Structure` (`fdu.cache/4`) for deterministic
  per-file facts keyed by full native identity, full `Fingerprint` (including `dev`),
  dialect, registry/detection semantics, producer `(id, version)`, and per-file limits;
  preserve verified-read checks on hits; enforce pre-allocation bounds, span/reference
  validation, safe filtered merge, private storage/clearing, and measured default-enable
  gating.
- [ ] **B.3 Python borrowed binary writable graph sink (`fdu-fydz`, `A21`):** Add
  `PreparedGraph.write_graph_to(binary_writable, ...)` returning `GraphExportReport`
  with defined short/zero-write, exception, flush, backpressure, cleanup, and lock-free
  callback semantics.

### Post-Gate Follow-Up Horizon (Track C — Non-Blocking for Opt-In, Required Before Default-On)

- **Default-on wheel matrix:** `musllinux` (`x86_64`, `aarch64`) and `win_arm64` wheels
  (`fdu-qwjo`), plus free-threaded CPython `cp313t`/`cp314t` wheels after thread-safety
  review (`fdu-8fu0`).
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
  (`fdu-1hva`), default tree symlink inclusion (`fdu-15ie`, `Q11` under a separately
  documented compatibility decision), macOS/Windows relisting of directories made
  readable (`fdu-e5z2`), remote-filesystem degraded observation (`fdu-njx8`, `Q20`),
  listing-derived watch registrations (`fdu-eru0`, `Q17`), `prioritize` optional depth
  (`fdu-4oti`, `Q22`), `notify` 9 migration (`fdu-ytra`), and registry classification
  profile (`fdu-3j0w`, `Q23`).

## Detailed Implementation Map (PR Stack, Files, Types, and Verification)

The roadmap executes as one 7-layer formal GitHub PR stack managed by `gh stack` (Layer
0 is PR #519 on `main`; Layers 1 through 6 each stand alone, compile cleanly under all
build-feature combinations, and pass `make check` and `make cross-lint`). Beads track
individual concerns and real blockers; PR layers group cohesive, independently
revertible units of review.

| Stack layer | Branch | Beads covered | Core files and surfaces touched | Verification gate |
| --- | --- | --- | --- | --- |
| Layer 0 (PR #519) | `plan/opened-root-graph-roadmap` | `fdu-ekx9`, `fdu-a1zy`, `fdu-ebul`, `fdu-5pn1`, `fdu-pptw`, `fdu-gmrw`, `fdu-uei0`, `fdu-km4w` | `docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md`, `TODO.md` | `make docs-format-check`, CI 21/21 |
| Layer 1 | `feat/roadmap-1-portable-identity` | `fdu-q4qg` | `crates/fdu-core/src/{engine_contract.rs, opened/read.rs, opened.rs, path_identity.rs, query/query_report.rs, report_format.rs, graph/graph_export.rs, graph/graph_writer.rs, lib.rs}`, `crates/fdu-py/src/{opened_binding.rs, lib.rs}`, `crates/fdu-py/python/fdu/{opened.py, _models.py, _native.pyi}` | Backslash `%5C` and `%25` collision round-trips, `PortablePath::parse`, `EntryPath::{Portable, Native}`, canonical `portable_path` on opened/one-shot/graph rows, `make check`, `make cross-lint` |
| Layer 2 | `feat/roadmap-2-unified-filter` | `fdu-2lvx`, `fdu-ab6j`, `fdu-uan9`, `fdu-faqv`, `fdu-0gyj`, `fdu-15ie`, `fdu-dkrn`, `fdu-u5x5`, `fdu-9pxh` | `crates/fdu-core/src/{query/query_selection.rs, query/query_subtrees.rs, query/query_report.rs, query/query_request.rs, index.rs, opened/read.rs, opened/continuation.rs, engine_contract.rs, report_format.rs, classify.rs}`, `crates/fdu/src/{cli.rs, skills/SKILL.md}`, `crates/fdu-py/src/{opened_binding.rs, lib.rs}`, `crates/fdu-py/python/fdu/{opened.py, _api.py, _models.py, _native.pyi}`, `docs/machine-output.md`, `tests/golden/`, `tests/parity/` | Unified `Filter` agreement across `Flat`/`Aggregate`/`Report`, `SubtreeScope` vs `PortablePathPrefix` before `report_work`, `RollUp`/`RollUpSummary` counts and owner `children_complete`, strict `U3` tree symlinks, `ExtensionLevel`, 0-based `ignored_from`, `fdu.report/15` with `section_versions` fixtures and change table, `make check`, `make cross-lint` |
| Layer 3 | `feat/roadmap-3-live-paging-and-changes` | `fdu-ciw9`, `fdu-x510`, `fdu-bxrr`, `fdu-toux`, `fdu-61o0`, `fdu-35uw` | `crates/fdu-core/src/{engine_contract.rs, index.rs, opened.rs, opened/read.rs, opened/continuation.rs, opened/journal.rs, opened/golden_support.rs, opened/golden_tests.rs, watch.rs}`, `crates/fdu-py/src/{opened_binding.rs, lib.rs}`, `crates/fdu-py/python/fdu/{opened.py, _native.pyi}`, `crates/fdu-py/tests/` | `ContinuePolicy::{Fail, Resume}` live enumeration and cross-partition moves, `LookupMany` and `MAX_LOOKUP_PATHS`, borrowed-journal cut-accurate `ChangePoll` with `head_version`, structured `Impact` retiring `dirty_paths`, durable `ObservationState` fault matrix, full installed-wheel route proof suite (`fdu-35uw`), `make check`, `make cross-lint` |
| Layer 4 | `feat/roadmap-4-pinned-reads` | `fdu-p7q1`, `fdu-5ao5` | `crates/fdu-core/src/{index/index_arena.rs, index.rs, opened.rs, opened/read.rs, query/query_report.rs, query/query_subtrees.rs, query/query_volumes.rs, engine_contract.rs}` | Chunked CoW `Arena<Slot>` on 96-byte `Slot`, transitive byte accounting, lock-free budget reserve and cancellation, shared read-only query interface over owned `Index` and `PinnedIndex`, off-lock live capacity observation over pinned mount list, concurrency and tail-latency stress tests, `make check`, `make cross-lint` |
| Layer 5 | `feat/roadmap-5-graph-filter-and-cli` | `fdu-x6ls`, `fdu-z4v5`, `fdu-uikj` | `crates/fdu-core/src/{execution.rs, graph.rs, graph/graph_export.rs, graph/graph_structure_export.rs, graph/graph_writer.rs, engine_contract.rs, lib.rs}`, `crates/fdu/src/{cli.rs, cli/cli_graph_extraction.rs, skills/SKILL.md}`, `crates/fdu-py/src/{prepared_graph_binding.rs, lib.rs}`, `crates/fdu-py/python/fdu/{_api.py, _models.py, _native.pyi}`, `docs/machine-output.md`, `tests/golden/` | Capture-time `Filter` pushdown (`Scope.population`) and narrow-only export filter, negotiated `fdu.graph/2` preserving unfiltered `fdu.graph/1`, single-pass per-file metrics/dialect/disposition and `--graph-max-*` CLI flags, complete-envelope stream failure tests, scan-free `fdu --capabilities --format json`, `make check`, `make cross-lint` |
| Layer 6 | `feat/roadmap-6-graph-cache-and-stream` | `fdu-61hn`, `fdu-fydz` | `crates/fdu-core/src/{content/content_model.rs, content/content_cache.rs, content/content_index.rs, graph/graph_structure_export.rs, stored_state.rs, report_format.rs}`, `crates/fdu-py/src/{prepared_graph_binding.rs, lib.rs}`, `crates/fdu-py/python/fdu/{_api.py, _models.py, _native.pyi}`, `crates/fdu-py/tests/` | `ContentUnit::Structure` (`fdu.cache/4`, `<key>.structure.analysis.bin`) with full `Fingerprint` (including `dev`), verified-read hit checks, pre-allocation nested/decoded bounds, safe filtered merges, Python borrowed binary writable `write_graph_to`/`write_metadata_to` short/zero-write and exception tests, `make check`, `make cross-lint` |

### Layer-by-Layer Type and Module Boundaries

- **Layer 1 (`feat/roadmap-1-portable-identity` — `fdu-q4qg`):**
  - `crates/fdu-core/src/opened/read.rs` (`push_text`, `encode_portable_path`): escape
    both `%` as `%25` and backslashes as `%5C` on every platform; move shared portable
    path encoder/decoder helpers into `crates/fdu-core/src/path_identity.rs` so opened
    reads, one-shot reports, and graph exports use one implementation.
  - `crates/fdu-core/src/engine_contract.rs`: add `PortablePath::parse(&str)` and
    `#[non_exhaustive] pub enum EntryPath { Portable(PortablePath), Native(PathBuf) }`
    with `From<PortablePath>`, `From<PathBuf>`, and explicit `EntryPath::portable` /
    `EntryPath::native` constructors; accept `EntryPath` on `ReadProjection::Lookup`,
    `ReadProjection::Tree`, `ReadProjection::RollUp`, `OpenedIndex::refresh`, and
    `OpenedIndex::prioritize`.
  - `crates/fdu-core/src/query/query_report.rs`, `report_format.rs`, and
    `graph/graph_writer.rs`: attach canonical root-relative `portable_path` on opened
    and one-shot `FileRow`, `TreeNode`, and graph file records alongside native lossless
    path keys.
  - `crates/fdu-py/src/opened_binding.rs` and `python/fdu/opened.py`: expose
    `PortablePath` class with strict validation and explicit `EntryPath` coercion that
    never infers portable escaping from `%` in a native `str`/`Path`.
- **Layer 2 (`feat/roadmap-2-unified-filter` — `fdu-2lvx`, `fdu-ab6j`, `fdu-uan9`,
  `fdu-faqv`, `fdu-0gyj`, `fdu-15ie`, `fdu-dkrn`, `fdu-u5x5`, `fdu-9pxh`):**
  - `crates/fdu-core/src/query/query_selection.rs`: introduce compiled `Filter`,
    `CompiledFilter`, `SubtreeScope`, `PortablePathPrefix`, `NamePredicate`,
    `DirectoryMetricBasis`, and `ExtensionLevel`; replace `EntrySelection` with `Filter`
    and embed `pub filter: Filter` inside `Selection` (inheriting `size` and `time`).
  - `crates/fdu-core/src/query/query_subtrees.rs` and `opened/read.rs`: share
    `CompiledFilter` traversal pruning (excluded directories prune entire subtrees on
    `Flat`, `Aggregate`, and `Report`), resolve `subtree` / `path_prefix` before
    `report_work`, compute opt-in 0-based `ignored_from` on row emission, and emit
    explicit `Filter::kinds` `Symlink`/`Other` tree leaves.
  - `crates/fdu-core/src/index.rs`: extend `InternedRollUp`, `RollUp`, and
    `RollUpSummary` with `symlinks`, `others`, and `incomplete_dirs` in `all` and lazy
    `unignored` partitions; surface owner `children_complete` on `EntryValue`,
    `TreeNode`, and `SummaryRow`.
  - `crates/fdu-core/src/report_format.rs`, `docs/machine-output.md`, and
    `crates/fdu/src/skills/SKILL.md`: advance `REPORT_SCHEMA` to `"fdu.report/15"` with
    `section_versions` across JSON, YAML, and JSONL headers, publish reader-first
    compatibility fixtures and the machine-checked section-delta table, and expose
    `--extension-level` and new filter flags on CLI and Python with parity verification.
- **Layer 3 (`feat/roadmap-3-live-paging-and-changes` — `fdu-ciw9`, `fdu-x510`,
  `fdu-bxrr`, `fdu-toux`, `fdu-61o0`, `fdu-35uw`):**
  - `crates/fdu-core/src/opened/continuation.rs` and `opened/read.rs`: add
    `ContinuePolicy::{Fail, Resume}`, `first_version`, `page_version`, and
    `mixed_versions` on `TreePage`/`FlatPage`, `(key, continuous eligibility)`
    persistence, cross-partition kind-replacement handling, bounded successor search,
    transactional continuation consume/restore on late errors, and `Filter` heap bytes
    in `retained_bytes()`.
  - `crates/fdu-core/src/engine_contract.rs` and `opened/read.rs`: add
    `MAX_LOOKUP_PATHS = 1_024`, `ReadProjection::LookupMany`,
    `ProjectionResult::LookupMany`, `Error::LookupPathLimit`, and Python
    `OpenedIndexLimitError` mapping.
  - `crates/fdu-core/src/opened/journal.rs`, `index.rs`, and `engine_contract.rs`:
    iterate borrowed journal slices without cloning unselected tails, return
    `(cursor, version, state)` at the cut with separate `head_version` on `ChangePoll`,
    support `ChangeDetail::{Commits, Impact}`, and replace `Impact::dirty_paths` with
    independently bounded `removed_subtrees` (source-collapsed prefix tombstones),
    `changed_paths`, and `ancestor_paths` (`Vec<PortablePath>`), preserving tombstone
    order across `Impact::merge`.
  - `crates/fdu-core/src/opened.rs`, `index.rs`, and `watch.rs`: add durable
    `ObservationState::{Disabled, Starting, Active, Unavailable { reason }}` on
    `IndexState`; degrade recoverable watch init and runtime failures without changing
    `LifecyclePhase` to `Failed`; emit one observable state transition and ensure clean
    `refresh()` and `close()`.
  - `crates/fdu-py/tests/`: add the full installed-wheel route-by-route proof suite
    (`fdu-35uw`) exercising every interactive route in the proof matrix above.
- **Layer 4 (`feat/roadmap-4-pinned-reads` — `fdu-p7q1`, `fdu-5ao5`):**
  - `crates/fdu-core/src/index/index_arena.rs` (named to satisfy
    `make rust-module-names`): implement `Arena<Slot>` with `Owned(Vec<Slot>)` and
    chunked CoW `Shared(ChunkedArena<Slot>)`, transitive heap byte accounting, pressure
    policy with lock-free reservation and shutdown/cancellation wakeups, and
    `Index::pin() -> PinnedIndex`.
  - `crates/fdu-core/src/index.rs`, `query/query_report.rs`, `query/query_subtrees.rs`,
    `query/query_volumes.rs`, and `opened/read.rs`: share one read-only storage trait
    across owned `Index` and `PinnedIndex`, run `Report` walks off the `RwLock`, and
    observe `volumes` live capacity off-lock over the pinned mount list counted at its
    own version (`fdu-5ao5`).
- **Layer 5 (`feat/roadmap-5-graph-filter-and-cli` — `fdu-x6ls`, `fdu-z4v5`,
  `fdu-uikj`):**
  - `crates/fdu-core/src/execution.rs`, `graph/graph_export.rs`,
    `graph/graph_structure_export.rs`, and `graph/graph_writer.rs`: push eligible
    `Filter` clauses (`ignored`, globs, kinds, subtree) into `prepare_capture()` before
    analyzers run; validate narrow-only export filters; emit `fdu.graph/2`
    (`GRAPH_SCHEMA_V2`) for filtered or metric-enriched exports while preserving
    unfiltered `fdu.graph/1` byte-for-byte; attach optional single-pass per-file
    metrics, dialect, disposition, and structural-context markers onto graph file nodes.
  - `crates/fdu-core/src/engine_contract.rs` and `crates/fdu/src/cli.rs` and
    `cli/cli_graph_extraction.rs`: add shared `Capabilities` descriptor powering both
    Python `contract()` and scan-free `fdu --capabilities --format json`; expose filter
    flags, `--graph-metrics`, and cumulative `--graph-max-*` flags on `--extract=graph`;
    add complete-envelope stream validation tests across JSON and JSONL.
- **Layer 6 (`feat/roadmap-6-graph-cache-and-stream` — `fdu-61hn`, `fdu-fydz`):**
  - `crates/fdu-core/src/content/{content_model.rs, content_cache.rs, content_index.rs}`
    and `graph/graph_structure_export.rs`: add `ContentUnit::Structure` (`"structure"`)
    stored in `<key>.structure.analysis.bin` under `fdu.cache/4`, keyed by native
    identity, full `Fingerprint` (including `dev`), dialect, registry/detection
    semantics, producer `(id, version)`, and per-file limits; preserve verified-read
    checks on hits; enforce pre-allocation bounds, span/reference validation, safe
    filtered merge, and full clearing.
  - `crates/fdu-py/src/prepared_graph_binding.rs` and `python/fdu/_api.py`: add
    `PreparedGraph.write_graph_to(binary_writable, ...)` and
    `write_metadata_to(binary_writable, ...)` returning `GraphExportReport` with GIL
    release during extraction/formatting, bounded chunked writes, short/zero-write
    handling, exception propagation, flush semantics, and clean worker teardown.

## Testing Strategy

Every phase must pass `make check`, `make cross-lint` (all `CROSS_TARGETS`), and
dedicated correctness, performance, and security reviews on implementation PRs
(especially paging/change histories, pinning/cache behavior, and native
path/source/sidecar decoding):

- **Phase 1 (Path identity, unified admission, aggregates, reader-first schema):**
  - Path round-trip matrix across Rust, CLI, Python, and graph outputs: `%`, literal
    `%25`, backslash, `%5C`, non-UTF-8 bytes, Windows unpaired surrogates, NFC/NFD
    names, `src` vs `src-old`, and glob metacharacters (`A3`, `A16`).
  - Filter agreement witness tests across `Flat`, `Aggregate`, and `Report`: directory
    `big` containing a 20,480-byte child under `kind=dir, min_size=10_000`;
    `kind=file, exclude=big`; `.d.ts`/`.min.js`/`.tar.gz`/`.c++`/extensionless/custom
    registries; `size < n`, inclusive/exclusive `±1 ns`, pre-epoch timestamps, Python
    `bool` rejection, and integer overflow (`A5`, `A6`).
  - Subtree and aggregate tests: unreadable owner (`children_complete=false` with
    `incomplete_dirs=0`), filtered symlink-only tree, permission recovery (`000` ↔
    `755`), budget stop, and tiny subtree with `max_work` below whole-root entry count
    (`A7`).
  - Reader-first `/14` and `/15+` `section_versions` fixtures across JSON, YAML, JSONL,
    repeated sections, partial data, and simulated future unrelated section bumps
    (`A13`).
- **Phase 2 (Live paging, cut-accurate polls, deletion impact, observation state):**
  - Separate tests for exact single-version reads (`Fail`), live progress under churn
    (`Resume`), and convergence to a cold read after writes quiesce (`A1`).
  - Tree cursor edge cases: deleted parent, directory-to-file cross-partition
    replacement, newly ignored parent, no eligible successor, token eviction, late error
    in mixed continuation/report request, and `Filter`-inclusive byte cap (`A2`).
  - Bounded poll tests with `max_commits = 1` over queued discovery, ready, and observer
    loss commits verifying `(cursor, version, state)` at each cut against unbounded
    reference (`A8`).
  - End-to-end invalidation convergence tests: rename destinations, remove-and-recreate
    in one poll and across polls, file-to-dir kind transitions, ignore retagging,
    500-file subtree removal collapsing before overflow, lookup newer than poll, and
    proven `max_reread_paths <= MAX_LOOKUP_PATHS` (`A9`, `A10`).
  - Durable `ObservationState` fault matrix: init failure (`ENOSPC`/kqueue), loss during
    discovery, issue-ring eviction, manual `refresh()` followed by another edit,
    cancellation, and concurrent `close()` (`A11`).
  - Full route-by-route installed-wheel conformance matrix covering every interactive
    route shape, including >4,096-row catalog, wide high-churn tree, and 12–14/16
    navigation projection accounting (`A12`, `A23`).
- **Phase 3 (Pinned reads):**
  - `Arena<Slot>` CoW, zero-copy unpinned mutation, transitive byte budget, lock-free
    reserve/cancellation, and cross-thread pin-drop wakeup tests; wide root, long names,
    overlapping pins, stalled capacity I/O, maximum mixed `Flat` and `Report` reads,
    failure, and concurrent `close()`, recording peak retained bytes and writer/lookup
    tail latency (`A4`).
- **Phase 4 (Independent CLI Code track and graph caching/streaming):**
  - Capture-time filter tests across all three ignore modes, unavailable/incomplete
    controls, include globs under non-matching directories, stale captures,
    metadata-only exports, serial and parallel paths, counting actual file opens,
    submitted parses, and cap consumption (`A15`).
  - Negotiated `fdu.graph/2` and old-reader `fdu.graph/1` fixtures, same-capture
    fixed-time byte comparison, colliding names (`a/b.py`, `a\b.py`, `a%5Cb.py`),
    reversed multi-root arguments (`src, aaa`), single-pass metric, dialect, and
    disposition checks (including `.hlean`), and complete-envelope stream failure tests
    (empty exit-2 stream, missing summary, malformed line, broken pipe, timeout, byte
    limit, late failing batch) (`A14`, `A16`, `A17`, `A18`).
  - `ContentUnit::Structure` cache tests: cold/warm/mixed runs with edits between
    `prepare_capture` and `write_graph`, `dev`/inode changes, revoked permissions,
    changed cumulative caps, custom non-cacheable extractor, filtered save preserving
    unrelated valid records, corrupt/oversized pre-allocation refusal, and
    non-interference with `--analyze=metrics` (`A19`, `A20`).
  - Python binary sink tests: 1-byte writer, short/zero writes, early reader exit, sink
    exception, bounded peak buffering, and clean worker join (`A21`).
  - Capability descriptor tests: CLI-only, wheel-only, mismatched CLI/wheel versions,
    neither installed, and builds without `structure` or `watch` build features (`A22`).
- **Release gates:** Run the [correctness runbook](../../guides/correctness-runbook.md)
  and `make semver-check` before tagging `0.9.0`.

## Rollout Plan

1. **Step 0 — Reader-first compatibility and cross-project fixtures (`A13`, `A23`):**
   Publish `fdu.report/15` and `section_versions` fixtures, the `docs/machine-output.md`
   section-delta table, and cross-project conformance fixtures first.
   Ship dual `/14` and `/15+` section-versioned reader support in strict downstream CLI
   consumers (including Metabrowser’s Code plugin) before releasing the `0.9.0` writer.
2. **Step 1 — Qualifying Release (`fdu 0.9.0`, single consolidated breaking minor):**
   Ships Phases 1–3 together with `B.1`, `B.4`, and `B.5` (negotiated `fdu.graph/2`,
   single-pass filtered CLI graph with optional per-file metrics, and
   `fdu --capabilities`):
   - Consolidated Rust/Python/wire breaks documented once: `PortablePath` escaping
     backslashes as `%5C` with explicit `EntryPath` inputs; `EntrySelection` replaced by
     compiled `Filter`; authoritative structured `Impact` retiring `dirty_paths`;
     `fdu.report/15` emitting `section_versions`.
   - **Independent Consumer Qualification:**
     - *Swappable Inventory wheel:* Qualified against installed `fdu 0.9.0` wheels
       through the shared provider conformance suite and full route matrix (opt-in;
       Python reference provider remains default).
     - *Optional CLI Code tab:* Qualified against an independently installed `fdu 0.9.0`
       executable via `fdu --capabilities` and single-pass `fdu.graph/2` streams (works
       with either inventory provider and requires no wheel).
3. **Step 2 — Additive `0.9.x` releases:** Ship `B.2` (`ContentUnit::Structure`
   sidecars, enabled by default only after measured warm-parse vs decode/write/RSS
   proof), `B.3` (Python borrowed binary writable sink), and Track C
   performance/observation follow-ups with zero breaking changes.
4. **Step 3 — Separate Default-On Adoption Decision (`A12`):** Promoting `fdu` from
   opt-in to default in downstream embedders is a separate gate requiring green
   conformance, zero unsupported or known differences (`Q16`, `G14`), complete Track C
   wheel coverage (`fdu-qwjo` `musllinux` and `win_arm64`; `fdu-8fu0`
   `cp313t`/`cp314t`), and measured serving parity.

## Tentative Decisions (Pending Final Maintainer Sign-Off)

The seven open questions raised in the initial draft are resolved provisionally per PR
#519 Review A (under project policy `decisions: tentative`; each is tracked as an open
review-pending decision bead under `fdu-ekx9` until final maintainer sign-off):

| # | Bead | Topic | Tentative decision |
| --- | --- | --- | --- |
| 1 | `fdu-a1zy` | `SizeMetric` and `TimeBasis` ownership | Carry one effective `(size, time)` pair on `Filter`, inherited by report display and sorting. Do not add independent display overrides unless a caller demonstrates a need. |
| 2 | `fdu-ebul` | `LookupMany` and `Impact` bounds | Start with `MAX_LOOKUP_PATHS = 1,024` and `256` per structured `Impact` category (`removed_subtrees`, `changed_paths`, `ancestor_paths`) as test candidates. Prove fit, retained byte costs, overflow behavior, and `max_reread_paths <= MAX_LOOKUP_PATHS` under checkout/install churn before freezing. |
| 3 | `fdu-5pn1` | Legacy `Impact::dirty_paths` | Retire `dirty_paths` at the coordinated `0.9.0` breaking boundary (`A10`). If a temporary compatibility helper is retained, expose it only as an explicit conservative conversion that escalates to `all_dirty` whenever combined entries exceed 256 or `removed_subtrees` is non-empty. |
| 4 | `fdu-pptw` | `fdu.report/15`, `#251`, and `Q11` default links | Pair `fdu.report/15` with `#251` `section_versions` and migrate strict readers first (`A13`). Keep explicit `Filter::kinds` symlink listing (`U3` strict) in `0.9.0`; leave `Q11` default tree symlink inclusion for a separately documented compatibility decision in Track C. |
| 5 | `fdu-gmrw` | Early graph ignore filtering (`B.1`) | Prioritize `B.1` for live CLI Code consumers (`A15`). Deliver it early in `0.9.0` on the shared `Filter` and negotiated `fdu.graph/2` contract (an interim `0.8.x` patch is worthwhile only if existing `Scope.population` handling and `fdu.graph/1` require no wire change). |
| 6 | `fdu-uei0` | Python graph streaming (`B.3`) | Ship the borrowed binary writable sink (`write_graph_to`) first with explicit ownership/failure semantics (`A21`). Defer text sinks and threaded iterators until a caller needs them; CLI Code integration ships independently. |
| 7 | `fdu-km4w` | `ignored_from` component depth basis | Use 0-based index of the first effectively ignored component, including the entry itself. Distinguish unrequested, unknown (controls disabled/refused), and known-unignored explicitly; keep rule-file and line provenance separate. |

## References

- [jlevy/fdu#516](https://github.com/jlevy/fdu/issues/516): Post-v0.8.1 opened-root and
  graph-extraction roadmap (supersedes
  [jlevy/fdu#215](https://github.com/jlevy/fdu/issues/215))
- [jlevy/fdu#251](https://github.com/jlevy/fdu/issues/251): Schema bumps break consumers
  whose sections did not change
- [PR #519 Review A](https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428):
  Senior engineering review (`A1`–`A23`) and cross-project consumer verification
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
- Beads: `fdu-ekx9` (roadmap epic), `fdu-2fme` (PR #519 Review A tracker), `fdu-a1zy`,
  `fdu-ebul`, `fdu-5pn1`, `fdu-pptw`, `fdu-gmrw`, `fdu-uei0`, `fdu-km4w` (tentative
  decisions 1–7), `fdu-35uw` (route-by-route conformance suite), `fdu-dmcv` (`fdu-p7q1`,
  `fdu-5ao5`), `fdu-jwor`, `fdu-360v`, `fdu-9pxh`, `fdu-q4qg`, `fdu-2lvx`, `fdu-ab6j`,
  `fdu-uan9`, `fdu-faqv`, `fdu-0gyj`, `fdu-15ie`, `fdu-dkrn`, `fdu-u5x5`, `fdu-ciw9`,
  `fdu-x510`, `fdu-bxrr`, `fdu-toux`, `fdu-61o0`, `fdu-x6ls`, `fdu-z4v5`, `fdu-uikj`,
  `fdu-61hn`, `fdu-fydz`, `fdu-qwjo`, `fdu-8fu0`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
