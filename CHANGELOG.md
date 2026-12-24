# Changelog

All notable changes to this project are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.8.1] - 2026-12-24

fdu 0.8.1 is a patch release delivering broad performance and memory improvements across
graph extraction, warm snapshots, content analysis, report rendering, and multi-root
scans, with no public API or schema changes.
See the [release notes](docs/project/release-notes/0.8.1.md) for Linux and macOS
measurements.

### Changed

- **Parallel sliding-window graph extraction.** Code-structure graph extraction parses
  admitted source files in parallel on recycled workers with 8 MiB stacks, bounded
  in-flight window and per-worker parse allowances, and deterministic input-order
  emission, cutting graph extraction wall time 64–72% on Linux (`exp-252`, `exp-257`)
  and 77–79% on macOS (`exp-260`, `exp-261`) with higher concurrent parser RSS.
- **Shared multi-root worker pool.** Multi-root requests with at least eight roots per
  worker walk small roots inline on a shared worker pool and hand roots exceeding 256
  entries or 1 MiB of analyzed content back to the multi-worker path in original order,
  cutting 520–586 separate-root tree scans 74% on Linux (`exp-253`) and 46% on macOS
  (`exp-262`) while keeping mixed large-plus-small roots level (`exp-254`).
- **Compact index, hardware CRC-32C snapshots, and bulk content restore.** A 96-byte
  `Slot` layout, tag-free complemented `NonZeroU32` `EntryId`, sorted inline
  `ExtTallyMap`, lazy `unignored` roll-ups, buffered snapshot streams,
  runtime-dispatched hardware CRC-32C (`aarch64` CRC and `x86_64` SSE4.2),
  zero-allocation `FileTypeId`, byte-keyed `PathSlotMap`, and O(D) bulk `ContentIndex`
  restore cut warm snapshot loads up to 61%, cached content analysis 40–57%, and peak
  index/snapshot memory up to 52% (`exp-249`, `exp-251`, `exp-255`, `exp-256`,
  `exp-258`, `exp-259`).
- **Zero-allocation rendering, SWAR content metrics, and scan fast paths.** Direct
  buffered flat, JSON, and YAML emission cuts `--long`/paths/JSON/YAML rendering 14–36%
  (`exp-250`, `exp-258`); `EntryId`-indexed unfiltered row measures cut type-mix rollups
  21–29%; worker-local 80 KiB scratch, binary early exit, and SWAR basic/code loops cut
  cold content analysis 22–36% on Linux (`exp-251`); and borrowed `macos_bulk` listings,
  byte-keyed Unix `.gitignore` lookups, single-pass subtree reclassification, and
  zero-clone watch reports trim per-entry overhead.
- **Agent skill and CLI `--docs`.** Updated multi-root guidance in `fdu --skill`,
  `fdu --docs`, and `docs/usage.md` to reflect the shared multi-root pool.

### Fixed

- **`ControlTable` mixed path spellings.** `ControlTable::detach` and `release_charge`
  remove and charge the stored directory key spelling on every platform so public Rust
  callers mixing equivalent spellings (`a/b`, `a//b`, or Windows `a\b`) never leak
  byte-key entries or underflow `retained_cost`.

## [0.8.0] - 2026-12-14

fdu 0.8.0 adds Lean and Lake support, per-row metrics and type-mix rollups, per-unit
content sidecars, and language-extensible multi-language batch graph extraction.
See the [release notes](docs/project/release-notes/0.8.0.md) for upgrade details.

### Added

- `--analyze=metrics` is an alias for `--analyze=all`, requesting the `lines`, `code`,
  and `words` analyzer units together.

- Language-extensible in-process batch graph extraction (`fdu --extract=graph`,
  `fdu --extract=metadata-graph`, Python `fdu.prepare_graph()` /
  `PreparedGraph.write_graph()`, and Rust `prepare_capture` /
  `PreparedCapture::write_graph` with `fdu_core::structure::StructureExtractor` and
  `StructureRegistry`) emits `fdu.graph/1` JSON or JSON Lines across Python,
  JavaScript/JSX, TypeScript/TSX, Rust, and Lean 4 using pure-Rust parsers gated behind
  the `structure` build feature (default-on in `fdu` and `fdu-py`, optional in
  `fdu-core`). See the
  [graph extraction guide](docs/project/guides/graph-extraction.md).

- Lean is a code language.
  `.lean` files, and `.hlean` files from Lean 3’s HoTT library, are the `lean` type, and
  `--analyze code` counts their code, comment, and blank lines.
  The counter follows Lean’s own tokenizer for `--` comments; nested `/- -/` comments,
  whose `/--` and `/-!` documentation forms count as comments; strings that span lines,
  raw strings such as `r#"…"#`, and character literals such as `'"'`, none of which a
  comment marker inside can open or close; a prime in an identifier, as in `h'`, which
  opens no literal; Mathlib’s `''` image notation, one token whose second quote opens no
  literal; a dotted name such as `x.r`, whose `r` opens no raw string; and `«»` names,
  which may hold any text.
  The counter for every other language carries none of Lean’s rules.
  An interpolated string such as `s!"…{…}…"` is read as a plain string.
  `lean-toolchain` is not Lean.
  On Mathlib, fdu and tokei 14.0.0 agree on 8,846 of 9,356 files.
  The [differential](docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md)
  traces the other 510 to three constructs: tokei counts a line on which a comment
  closes as a comment even with code after it, reads no Lean strings, and counts a blank
  line inside a string as blank, where fdu, like Mathlib’s own line-count linter, counts
  it as code. tokei 15.0.0 counts as 14.0.0 does; scc 4.1.0 counts code after a close as
  fdu does and agrees on 9,341 files.

- Lake’s compiled modules, `.olean` and the `.olean.server` and `.olean.private` parts
  the module system splits off, are `bytecode`, and its `.ilean` reference indexes are
  `json`, so the build output under a Lean project’s `.lake/` is named rather than
  unknown. Lake’s `.trace`, `.hash`, `.ir`, `.ir.sig`, and `.extra` files stay
  unclassified, because their names do not decide their format.

- Every list row and tree node carries every metric the request asked for, not only the
  one `sort_value` ranks by.
  Under content analysis a row has `metrics`, a measure object for each of two
  populations, `all` and `unignored`, as File Rollup Format v0.1 writes a rollup:
  `files`, `bytes`, `allocated_bytes`, and every additive metric the analyzers own, such
  as `code_lines`, null where no file measured it.
  `unignored` is null where the row’s ignored share is unknown.
  Under words a row also has `estimates`, the pooled `logical_words`,
  `visible_logical_words`, and `document_words`, which do not add up across files and so
  sit beside the measures.
  A row’s `sort_value` is unchanged and equals its measure.
  `--type-mix N` (Python `Selection(type_mix=N)`) breaks each directory row of a list,
  files, or tree view down by file type, ranked by share, with the rest summed exactly
  in `others`; it is refused without such a view.
  Text output shows none of this, and a report that asks for neither computes none of
  it. Each analyzed population carries coverage per enabled unit: measured-file counts,
  missing records, and sparse outcomes, retained in type shares and their remainder.
  Partial sums and pooled estimates describe the measured subset.
  Type mixtures use the same retained detection as file rows; existing grouped type
  views stay name-based.
  See [Row Measures](docs/machine-output.md#row-measures).

### Changed

- **Breaking, Rust API.** The content request, coverage, provenance and rollup types
  planned for extension are non-exhaustive.
  Use `Basis::new` or `AnalysisRequest::new` to construct a basis or analysis request.
  Start with `RequestSpec::new` or `ReadSpec::new` and assign the public option fields.
  Match content `CoverageReason` with a fallback for future outcomes.

- **Breaking:** Machine reports are `fdu.report/14`. Besides the row measures above,
  every tree node has `classification`, the object a list row carries, null on a
  directory, and the request echoes `type_mix` when set, null meaning `all`. In Rust,
  `FileRow` and `TreeNode` gain one `measures` field, an `Option<Box<RowMeasures>>` read
  through their new `metrics()`, `estimates()`, and `type_mix()` methods.
  Rows allocate measures only when the request asks for them.
  `TreeNode` gains `classification`, and the measure types `RowMeasures`, `RowMetrics`,
  `Measure`, `MeasureCoverage`, `RowEstimates`, `Estimate`, `TypeMix`, `TypeShare`, and
  `TypeOthers` are new and `#[non_exhaustive]`, so the entity tallies the code-structure
  plan adds next are additive.
  `MetricDef` gains `rollup` (`MetricRollup::Sum` or `Pooled`) and is now
  `#[non_exhaustive]`; `content::metric_def` looks one up by name.
  `Selection`, `ReadSpec`, `AxisNames`, and `Report` gain `type_mix`, and `Report` is
  now `#[non_exhaustive]` (breaking external struct literals and exhaustive pattern
  matching on `Report`). Use `ReadSpec::new` and request a report from the engine.
  A custom `AxisNames` literal needs the new field.
  In Python, `FileRow` and `TreeNode` gain `metrics`, `estimates`, and `type_mix`
  fields, `TreeNode` gains `classification`, `ReportRequest` gains `type_mix`, and
  `Measure`, `MeasureCoverage`, `RowMetrics`, `Estimate`, `RowEstimates`, `TypeMix`,
  `TypeShare`, and `TypeOthers` are new, a measure’s content metrics in its `values`
  mapping and enabled-unit coverage in its `coverage` mapping.

- `code-sloc-v1` is version 6, and the compiled file-type rules have a new fingerprint.
  Neither adds to the cost of upgrading from a release: the crate version moves the
  engine fingerprint, so each cached tree’s first run after upgrading scans cold anyway,
  and its first analyzed run reads every file again.
  A build of the same version with the compiled rules, such as one from a branch, pays
  that cost once too: the new fingerprint refuses the snapshot and every cached content
  record, line and word records included.
  Under a supplied registry that already named `.lean`, whose fingerprint did not move
  and whose version-3 records call Lean unsupported, only code records are counted
  again, once, in every language.
  A build with version-4 or version-5 code records also recounts them to pick up the
  Python fixes below. Machine output names version 6 in `analysis.analyzers`.

- **Breaking:** Content analysis is cached in one sidecar per analyzer unit,
  `<key>.lines.analysis.bin`, `<key>.code.analysis.bin`, and `<key>.words.analysis.bin`
  (content format 9), where one sidecar held one analyzer set and any other set replaced
  it. A request loads only the sets of the units it names, reads a file only for the
  units whose set has no current record of it, and writes back only the sets it changed.
  So alternating `--analyze=code` and `--analyze=words` reads each file once per unit
  rather than once per run, and a code or words analyzer version or option change misses
  only its own unit’s set.
  Every unit’s record is composed onto the file’s lines record, so a lines change reads
  each file again for every unit.
  Each set has its own bound of 512 MiB and 5,000,000 records, and a run reads the sets
  it needs one at a time, so it holds one set’s image at most.
  A set over its bound is not written, and the warning names its unit and says that the
  next run reads those files again for that unit or, when the set is lines, for every
  unit. No answer changed: cached and cold reports are identical for every combination of
  units and history, which the path-independence harness now checks in its `units`
  phase. The first analyzed run after upgrading reads every file once; it removes the
  earlier format’s single `<key>.analysis.bin`, which cache status reports as stale
  until then. An older build knows only that name: it reports each unit’s sidecar as
  unrecognized and leaves it in place, even under `--cache-clear=all`, so clear the
  cache before downgrading.
  Measured over this repository’s tracked files and its `node_modules` (3,200 files, 86
  MiB read per analyzed run), with release builds of this change and of the one before
  it, and the binaries, tree, and cache on the internal SSD of an Apple M1 Pro under
  macOS with a warm page cache: `--analyze=code`, `words`, `code`, `words` in turn
  opened 3,077 files and read 91,010,653 bytes on every run before (`FDU_COUNTERS=1`);
  now the third and fourth runs open and read nothing and took 27 ms each instead of 180
  and 153 ms (medians of 7 runs).
  A warm `--analyze=all` run opens nothing either way, but now parses three sidecars
  where it parsed one, which makes it about 10% slower in proportion to the number of
  files, roughly 1 to 1.3 microseconds per file on this host: 0.6 ms more at 1,265
  files, 3.4 ms more at 3,200 (32.4 ms instead of 30.5 ms, medians of 21 interleaved
  pairs), and 6.7 ms more at 5,060. Recovering it is tracked as fdu-j5jh. The three sets
  take 1.3 MiB where the one set of the last run took 0.7 MiB.

- **Breaking:** Cache status is `fdu.cache/4`. A row’s `content` is a list with one
  entry per sidecar, each naming its `unit` (`lines`, `code`, `words`, or `null` for the
  earlier format’s single sidecar), and is empty where `fdu.cache/3` had `null`. A
  sidecar of a unit only a later build knows is listed under its label as `stale`, and a
  clear removes it with its snapshot.
  Text status totals the sidecars, as `2.2 MiB content`, `1.1 MiB stale content`, or
  both. Python `CacheStatus.content` is a tuple of `ContentStatus`, each with a `unit`
  (`ContentUnit | str | None`, the `str` a later build’s label), where it was one
  `ContentStatus` or `None`; `ContentUnit` (`LINES`, `CODE`, `WORDS`) is new.
  In Rust, `CacheStatus::content` is a `Vec<ContentStatus>`, `ContentStatus` gains
  `unit: Option<SidecarUnit>`, and `ContentUnit` and `SidecarUnit` are public.
  Both enums are `#[non_exhaustive]` from this first release, so the code-structure
  plan’s `structure` unit, and a shard should a unit’s set be split, are additive; a
  match over either outside the engine needs a wildcard arm, and each variant is still
  built as written. `ContentUnit::label` is each unit’s stable label, and
  `ContentUnit::ALL`, a `&'static [ContentUnit]`, lists every unit and is the list
  Python’s `ContentUnit` is held to.
  `content_cache_path` takes the unit, `load_content_cache` and `save_content_cache`
  take the metadata snapshot path where they took the sidecar path, and
  `CachePaths::analysis` is a method taking the unit; `CachePaths` keeps `metadata` as
  its one public field.

### Fixed

- A `#` line inside a nested string in a Python f-string counts as code even when the
  two strings use the same quote delimiter.
  A comment-only line in a replacement expression still counts as a comment.

- A backslash followed by a physical newline continues a short Python string.
  A `#` on the following line stays inside the string up to its closing quote.
  An escaped quote stays inside a triple-quoted string.

- A content sidecar fdu may not read no longer fails an analyzed run, `--cache-status`,
  or `--cache-clear`, and a directory or other special file at a sidecar’s name no
  longer fails the run.
  The run takes either as a miss for that unit alone and analyzes the unit’s files
  again; the set it then writes replaces an unreadable file, and a directory, which
  nothing replaces, gets the warning any failed cache write gets.
  Status lists an unreadable sidecar beside its snapshot as `stale`, with the reason
  `unreadable`. A clear removes everything else, names each file it left (Rust
  `clear_snapshot` and Python `fdu.clear_snapshot` / `SnapshotClear` return them;
  `clear_cache` still returns whether the snapshot went), and a status then lists it as
  unrecognized, because fdu cannot tell an unreadable file is its own.

## [0.7.0] - 2026-12-01

fdu 0.7.0 improves live inventory recovery, filtered report performance, and recent-file
ranking. See the [release notes](docs/project/release-notes/0.7.0.md) for upgrade
details.

### Added

- A blocked change wait over an opened root can be ended without closing the root: Rust
  `OpenedIndex::changes_cancellable` takes a `ChangeCancel`, and Python
  `OpenedIndex.changes(..., cancel=opened.ChangeCancel())` does the same.
  Cancelling the handle from any thread returns that poll idle with its cursor unmoved,
  as a timeout would, while the root, its other waiters, and later polls are unaffected,
  so an async bridge stops a cancelled task’s poll without waiting out its timeout.
  A cancel ends waiting, never an answer: a poll still returns commits already retained,
  and a handle stays cancelled, so a cancel issued before the poll begins is not lost.
  Tests place the cancel at the wait boundary, where a wakeup could be lost, and check
  that other waiters keep waiting and return only for the next commit.

- `fdu.opened` exports every opened-root bound under the engine’s own name and value:
  `MAX_READ_PROJECTIONS`, `MAX_PAGE_ROWS`, `MAX_PAGE_WORK`, `MAX_REPORT_VIEWS`,
  `DEFAULT_COUNT_CAP`, `MAX_COUNT_CAP`, `MAX_CONTINUATIONS`,
  `MAX_CONTINUATION_RECORD_BYTES`, `MAX_REFRESH_PATHS`, `MAX_PRIORITY_PATHS`,
  `MAX_DIRTY_PATHS`, `MAX_RETAINED_ISSUES`, `MAX_ISSUE_MESSAGE_BYTES`,
  `MAX_ISSUE_PATH_BYTES`, `MIN_JOURNAL_CAPACITY_BYTES`, and
  `DEFAULT_JOURNAL_CAPACITY_BYTES`, so a caller sizes requests from them instead of
  copying numbers. `Aggregate.count_cap` now defaults to `DEFAULT_COUNT_CAP`, the same
  10,000. In Rust the retained-continuation bound, 128, is public as
  `fdu_core::MAX_CONTINUATIONS`, and `OpenedIndex` documents every bound in one table.
  Tests hold each Python value to the Rust constant and, where a request can reach it,
  to the engine’s refusal one past it.

- A custom file-type registry may be File Rollup registry schema 5, the schema of the
  current recommended registry, as well as 3 or 4 (Rust `TypeRegistry::from_manifest`,
  Python `OpenedOptions(type_rules=...)`). Schema 5 adds one family field,
  `chroma_ratio`, a presentation value like `hue` and `lightness_rank`: it is checked by
  shape (a number in `[0, 1]`, beside a `deviation`) and never retained, so a registry
  written in schema 3, 4, or 5 is one classification identity and a snapshot recorded
  under one is served under the others.
  A `chroma_ratio` in a document that declares schema 3 or 4 is refused, as an `icon` is
  under schema 3.

### Changed

- **Breaking:** the report schema is `fdu.report/13`. `recent` is now a heuristic ranked
  view for what you changed lately, rather than a preset of
  `files --sort time --limit 20`: with no sort chosen, it ranks gitignored files last on
  every route (the command line’s `--view recent`, Rust `query::report` and opened
  `ReportProjection`, Python `fdu.report`, `Index.report`, and
  `opened.ReportProjection`), as the engine architecture’s ranked-recency contract
  requires: a bound is filled with files no rule ignores, newest first, before any
  ignored one, and the rows chosen are shown newest first.
  A dependency install newer than your own work no longer fills the page.
  Where an ignored file is newer than the last row shown, output changes: a note says
  `gitignored files rank last: 2 newer not shown`, and machine output counts them in the
  section’s new `ignored_demoted` field, present only when nonzero (Rust
  `Section::Files::ignored_demoted`, Python `FilesSection.ignored_demoted`). `--sort` is
  strict: an explicit key gives exactly that order on every view, `recent` included, so
  `--view recent --sort time` is time order alone, as is a report that reads no rules
  (`--no-gitignore`, `read_controls=False`). Tests check the ranking against an
  independent selection over one root and several, in both directions, and through
  Python and an opened root, and check that an explicit time sort ranks nothing last.

- A panic inside the native engine during an opened-root call in Python now raises
  `fdu.opened.OpenedIndexPanicError`, a subclass of `OpenedIndexError`, with the panic’s
  message and chained from PyO3’s `PanicException`, where it raised that
  `PanicException`, a `BaseException` that neither `except Exception` nor
  `except OpenedIndexError` caught.
  The root still fails closed after a panic under its index write lock, so every later
  call raises `OpenedIndexError` as before; only the first call’s exception type
  changes. Code that caught `BaseException` to survive a panic still catches it.

- A refresh over an opened root (Rust `OpenedIndex::refresh`, Python
  `OpenedIndex.refresh`) that walks no directory and finds nothing changed moves the
  version once, recording only that its paths were verified, where it moved it twice per
  path: each path was bracketed by a commit marking it reconciling and one marking it
  fresh again, which invalidated every version-keyed cache and pin downstream twice.
  A refresh now closes all its paths in one commit and announces only a directory walk
  as reconciling, because only a directory walk can commit in several steps: directories
  the root holds in one commit at the start, and a new directory, or one that replaced a
  file, once its walk finds it, unless a newer verification of it or an ancestor has
  already finished. A refresh that finds a change still commits it first.
  Journal followers see fewer commits and no `Freshness` transitions for a file refresh;
  the opened-session goldens record the new sequences.

- Three contracts that were unstated are now documented, and only a resumed tree page
  changed behavior, to keep the one stated for it (under Fixed).
  Ignore rules come from the `.gitignore` files at or below the root and none above it,
  with no repository detection: a root outside any repository applies its files, where
  git applies none; a repository subdirectory does not apply the files above it, where
  git does; and a repository nested below the root still gets the rules above it, where
  git in that repository applies none (the usage guide, `fdu --skill`, the
  `fdu_core::control` documentation, and Python `ScanOptions.read_controls`). An opened
  root’s work allowance, `max_work` on Rust `PageRequest`, `ReadProjection::Aggregate`,
  and `ReportRequest` and on Python `Page`, `Aggregate`, and `ReportProjection`, is
  inclusive: a projection that needs exactly its allowance answers whole.
  A flat page, a count, or a report that needs more stops; a tree page, which never
  stops before its first row, can read past its allowance, and a page with no
  continuation omits nothing either way.
  And each `OpenedIndex.prioritize` call replaces the priority set, of at most 64 paths,
  so a longer list cannot be chunked across calls.
  New tests pin the first two.

- A selected flat page or count over an opened root (Rust `ReadProjection::Flat` and
  `ReadProjection::Aggregate`, Python `Flat` and `Aggregate`) no longer builds a row for
  an entry it does not return.
  It decides from the entry’s portable path and retained facts, which are everything a
  selection reads, whether the selection admits it, and builds a native path, a portable
  path, and a classification only for the rows it returns.
  An entry such a read skips no longer allocates: counting the 300,002 files of a
  301,107-entry synthetic tree allocates 3 times on the reading thread, where it
  allocated 2,044,678 times.
  No answer, `Work` counter, or public API changed.

- A row an opened root returns, in a flat or tree page, now costs two allocations, its
  native path and its portable path, and no reallocation.
  Its classification shares the registry’s strings instead of copying up to five of
  them, so a name copies only a logical extension the registry does not declare; its
  native path is built in one buffer sized before it is filled; and a File Rollup
  registry folds a capitalized basename on the stack rather than in a copy.
  Listing the 50,002 files of a 51,107-entry synthetic tree as full rows fell from
  290,120 allocations and 99,949 reallocations to 105,139 and none.
  No answer or public API changed.

- Python decodes an opened root’s rows with less work (`OpenedIndex.read` of `Flat`,
  `Tree`, and `Lookup`). Each row crosses from the native module as a positional tuple
  and becomes the same frozen `Entry`, `Attributes`, `NameClassification`, and
  `PartitionRollUpSummary` without its fields being looked up by name and checked again,
  where it crossed as three dictionaries.
  No public type or value changed.

- A filtered report does less work per entry on every route that walks a retained index:
  the command line’s filtered reports and `--watch` repaints, Rust `query::report`,
  Python `Index.report`, and an opened root’s `ReportProjection`. The walk asks once per
  directory, not once per entry, whether its children’s ignore classification is known.
  It spells each child’s path into reused buffers, extending an opened read’s escaped
  path from its parent’s rather than escaping the whole path again, and builds a row
  only for an entry it lists or counts.
  It files each counted file under the extension bucket the index already interned for
  it. A bounded `files`, `largest`, or `recent` view picks its rows without copying and
  sorting every candidate.
  On an opened root, one read of eight filtered reports (summary, extensions, and types
  together; unignored types; the oldest file; and five windowed file summaries) made
  1,123,419 allocations instead of 2,246,548 over a 51,107-entry synthetic tree and
  6,590,258 instead of 13,213,387 over 301,107 entries, and ran 790,486,376 instructions
  instead of 1,419,457,683 over 21,107 entries.
  No answer changed.

- **Breaking (Rust):** `InvalidateReason` gains `WatchRegistrationFailed`, so an
  exhaustive match over it needs the new arm.

- **Breaking (Rust):** the public types that planned opened-root and query work extends
  are now `#[non_exhaustive]`, taking that break once, so a field or variant added later
  to one of the types named here is an additive change.
  A change to any other public type, or one that replaces a type, is still a break that
  the release making it names.
  Code outside the engine crate builds the request types with a constructor or `Default`
  and then sets public fields: `ChangeRequest::new(after, timeout)`,
  `ReportRequest::new(query, now, max_work)`, and `query::Selection::default()`. An
  exhaustive match over `Error`, `ReadProjection`, `ProjectionResult`, `ChangeOutcome`,
  `RowShape`, `IssueKind`, `query::ViewSpec`, `query::Section`, `query::MetricGroup`, or
  `query::TreeOmissionReason` needs a wildcard arm.
  Every `ReadProjection` is still built as written except `Lookup`, `Tree`, and
  `Continue`, which are built with `ReadProjection::lookup(path)`,
  `ReadProjection::tree(path, depth, include_ignored, page)`, and
  `ReadProjection::continue_from(continuation, page)`; those three, `ChangeOutcome`’s
  `Changes` and `Reset`, and `Section`’s `Tree`, `Extensions`, `Metrics`, and `Files`
  are matched with `..`. `EntryValue`, `TreePage`, `FlatPage`, `ChangePoll`,
  `query::FileRow`, `query::TreeNode`, `query::TreeTotal`, `query::TreeOmission`, and
  `query::TreeDisplayLimits` are read outside the engine and built only by it, and
  `query::TreeRemainder` only by it or `TreeRemainder::from_tree`. `Impact`, `RollUp`,
  `RollUpSummary`, `query::SummaryRow`, `query::IgnoredTally`, and `query::EntryTotals`
  derive `Default`, and outside the engine are built only from it, then by field.
  `query::ViewSpec::ALL` is now a `&'static [ViewSpec]` rather than a 14-element array,
  so a later view changes its length and not its type, a break `cargo-semver-checks`
  does not report; iterate it by reference, or with `.iter().copied()` for values.
  `IssueKind::as_str` is each cause’s stable label, the one every surface prints, and
  `IssueKind::ALL` lists every cause.
  `Error::is_request_bound` says whether an error refuses a request outside one of the
  engine’s `MAX_*` bounds, so a caller that maps errors can map a later bound without
  naming it. Python is unchanged.

- **Build and packaging.** The minimum supported Rust is now 1.100 (`rust-version`), the
  release `rust-toolchain.toml` pins and every CI job builds with.
  The floor now moves with that pin, to each stable Rust release once it has been public
  for 14 days. Wheels need no Rust, so this concerns only source builds.
  The lock takes notify 8.2.2 and notify-types 2.3.1, which the old 1.85 floor held
  back.

### Fixed

- A resumed tree page over an opened root (Rust `ReadProjection::Continue`, Python
  `Continue`) no longer comes back with no rows and a continuation when the parents it
  resumes at are empty or hold only ignored children it skips.
  It reads on to its first row, or to the end of the tree, as a page that stops among
  one parent’s children already did, so a tree page with a continuation always has a
  row.

- A filtered report over an opened root (Rust `ReadProjection::Report`, Python
  `ReportProjection`) is charged the rows it reads: its walk, then the rows each view
  shapes from what the walk kept, where each view was charged a full pass over every
  entry. At the largest work allowance, one million, a filtered files listing was refused
  above about 333,000 entries and a tree with extensions above 250,000; a listing now
  answers until its walk and its matches exceed the allowance.
  A tree is admitted when the children of every directory its walk kept fit the
  allowance, and charged the children it examined, which its share, depth, and breadth
  bounds can make fewer; either is at most one pass.
  A tree over a root still discovering, or one whose scan depth left a subtree unlisted,
  is also charged the pass that measures its subtrees, which it always made.
  `Work.rows_visited` reports the rows a report read, and no report reads past its
  allowance: one refused before it reads anything reports none, where it claimed its
  whole allowance, and one whose views could shape more than its walk leaves is refused
  after the walk, before any view shapes it, and reports the walk, with the capacity
  pass a `volumes` view made before the read when it made one.

- A watch the operating system refuses (`fdu --watch`, Python `Index.watch()`, or an
  observing opened root) fails naming the path it refused, which for a backend that
  registers each directory may be one below the root, with the system’s error as its
  source: Python’s `FilesystemError.errno` is the error number (13 for a permission
  refusal, 2 for a path that vanished) and `filename` is that path.
  It used to name the root, carry no error number, and mention the refused path only in
  the message, as `about ["…"]`.

- On Linux, one directory the process cannot read no longer refuses observation of the
  whole tree. `fdu --watch --allow-partial`, Python `Index.watch()`, and an observing
  opened root failed to start, because inotify registers every directory and notify
  stops at the first it may not read, where a one-shot report skips that directory and
  reports it. The watch now goes around it: the directory is reported as a permission
  issue with partial coverage, as a walk reports it, everything else is observed, and
  the directory is watched and relisted once it becomes readable.
  The same holds for a directory created or moved in while the watch runs: notify
  stopped there too but kept the error to itself, so everything its registration had not
  reached, such as the rest of a moved-in tree, went unwatched, silently.
  Two narrow cases are still missed, both refusals notify keeps to itself: a directory
  made unreadable inside a newly created one before notify registers the new one, and a
  directory created unreadable and made readable after the watch batched its creation
  but before it checked it.
  This applies to inotify where the scan scope follows no symbolic link; under a scope
  that follows links, a refusal still fails the watch, as before.

- The native watch behind `fdu --watch`, Python `Index.watch()`, and an observing opened
  root follows a symbolic link only where the scan scope does.
  It used to follow every link to a directory, so on Linux, where one watch serves every
  path to a directory, that directory’s events could be reported under the link, which
  the index does not read through.
  Rust `Watcher::for_scope` makes such a watch for a library caller; `Watcher::new`
  keeps notify’s default.

- An observation gap leaves a watched answer’s tree status once the reconciliation it
  requested has read its path again (`fdu --watch`, Python `Index.watch()`, and an
  observing opened root).
  Every directory created under observation added an `observation_gap` error
  (`WatchSetupRace`) that never cleared, even after the relist that closed it and after
  the directory was deleted, so a watched answer reported errors a cold run of the same
  tree does not; and once 64 had accumulated, a later issue that explains a partial
  answer, such as a permission refusal, was counted as omitted instead of shown.
  The change stream still carries each gap as its `invalidate` record.
  A gap whose cause a read does not repair stays: when a directory’s watch cannot be
  registered, as at the system’s inotify watch limit, the new reason
  `WatchRegistrationFailed` (Python `watch_registration_failed`) keeps its
  `observation_gap` error, and its subtree `stale`, until the directory is watched or
  removed. Such a failure was reported as `WatchOverflow`, and its subtree read fresh
  again once it was reconciled.

- **Build and packaging.** Source builds work on every stable Rust from the floor up.
  fdu 0.6.0’s Python source distribution failed to build on Rust 1.100, the first
  release after it, as did a build of its source tree: the published manifests turned
  every compiler warning into an error, and fdu called `fetch_update`, which Rust 1.100
  deprecates. `cargo install fdu` was unaffected, because Cargo caps the lints of a crate
  it downloads. The manifests now leave warnings as warnings (the repository still denies
  them in its own builds and CI), fdu calls `update` and `try_update` instead, and CI
  builds the source distribution as an installer does on the newest stable Rust and on a
  beta.

## [0.6.0] - 2026-11-12

fdu 0.6.0 finds what was written recently and puts the disk beside the tree.
Every time a report reads is on one clock, change time by default, selected by
`--since`, `--before`, and `--time`; `--view ages` profiles a selection by age, and
`--view volumes` shows each filesystem’s capacity beside what the report counted.
It renames the time flags and machine-output fields, changes the report schema to
`fdu.report/12` and the watch stream to `fdu.stream/3`, and includes Rust and Python API
changes. See the [release notes](docs/project/release-notes/0.6.0.md) for upgrade
details.

### Added

- One time for every report: `--time changed|modified` (Python
  `Selection(time=TimeBasis.MODIFIED)`, Rust `Selection::time`) chooses the clock that
  every time window, `--sort time`, the tree’s age column, `recent`, `ages`, and every
  row’s age reads, so one report never mixes two.
  The default is **change time**, the newer of modification and status change, which
  catches data that arrived carrying an older modification time: `cp -p`, `rsync -a`,
  Finder and Explorer copies, `mv` from another filesystem, extracted archives, and
  Cargo’s crate sources.
  Asked what is new, it over-includes (a `chmod` looks new) rather than omits; asked
  what is old, it does not call a just-restored backup stale.
  `modified` is content age, as `ls -l` shows, and the clock to use after a bulk
  `chmod`, `chown`, or relabel moved every status change, and in a tree whose files are
  hard-linked from elsewhere: a link count is the file’s own metadata, so making or
  removing any link moves the change time of every other name of the file, which package
  managers that link from a shared store (`uv`, `pnpm`), `cp -l`, and
  `git clone --local` do routinely.
  A watch or an observing opened root reads a name again only where an event names it,
  so a link made outside its tree, or to another name inside it, leaves the file’s other
  names with their old change time until they are next read.
  A file whose status change was not observed (on Windows, one fdu could list but not
  open) is timed by its modification time, a lower bound, and a note counts such files
  wherever a window or `ages` counted one.
- `--since` and `--before` (Python `Selection(since=, before=)`) select entries by their
  time on that clock, inclusive and exclusive, in the grammar the `--modified-*` flags
  had.
- `--sort time` (Python `SortKey.TIME`, Rust `SortKey::Time`) orders tree, list, files,
  largest, recent, and code rows newest first on the report’s clock, trees included.
  Types, extensions, families, languages, and documents carry no time: beside a view
  that does, as in `--view full`, they keep size order under
  `note: type and extension rows carry no time, so they keep size order`. Summary, ages,
  and volumes have a fixed order, which no sort changes.
  A request with only these views refuses the sort.
  Rust `SortKey::label` gives a key’s spelling, the inverse of `query::parse_sort`.
- Machine output: the request echo names its `time`; every list row, tree node, and
  total gives its time as `time_ns`, `time_at`, and `age_ns`; summary and tree rows give
  `newest_file_time_ns`; and list rows also give both raw clocks, `mtime_ns` and
  `changed_ns` (null where an entry’s status change was not observed), so an arrival
  that carries old content is a row with a recent `changed_ns` and an old `mtime_ns`.
  Python `FileRow`, `TreeNode`, `TreeTotal`, `SummaryRow`, and `ReportRequest` carry the
  same names, and Rust `FileRow` has `status_observed` and `FileRow::changed_ns`.
- Watch change records (`fdu.stream/3`) give an upsert’s `changed_ns` beside its
  `mtime_ns`, absent where the status change was not observed, so a `--since --watch`
  tail shows the time that admitted an entry.
  Rust `Change::changed_ns`; Python `Change.changed_ns`, on a watch’s records and on
  `Index.since()` upserts alike.
- The index maintains each directory’s newest time on both clocks, so either value of
  `--time` reads the same fast paths.
  Public `RollUp` and `RollUpSummary`, and Python `RollUp` and opened-root
  `RollUpSummary`, gain `newest_changed_ns` beside `newest_mtime_ns`. Rust: `TimeBasis`,
  `Times`, `Attrs::times`, `Attrs::change_time_ns`, and `query::parse_time_basis`.
- `--view ages` (Python `View.AGES`, Rust `ViewSpec::Ages`) profiles the selected
  regular files by age on the report’s clock in nine fixed bands, newest first:
  `future`, `under 1h`, `1h to 1d`, `1d to 7d`, `7d to 30d`, `30d to 90d`, `90d to 1y`,
  `1y to 3y`, and `over 3y`. The bands add up to `--view summary`, and where the
  selection admits files alone each is what `--kind file` with the `--since`/`--before`
  window it names selects over the same selection, clock, and instant; a size, pattern,
  or kind a directory satisfies covers its contents, in the bands as in `summary`.
  `future` holds a time at or after the report’s instant, taken before the walk, so a
  file written while the walk runs lands there too.
  Text keeps the grouped-row layout, leaving empty bands out.
  Machine output keeps every band, with its edges as ages and as instants, its tallies
  and ignored part, and a `cumulative` tally of it and every newer band.
  The view is metadata only, composes with every selection and several roots, shares one
  walk with other views, and is part of `--view full`. A watch re-bands at each repaint
  and repaints when the tree changes, so in an idle tree a file keeps its band until
  something else changes.
- `--view volumes` (Python `View.VOLUMES`, Rust `ViewSpec::Volumes`) puts the disk
  beside the tree: each filesystem the report touches, its capacity, the share in use,
  what is available, and what the report counted there, in three lines per filesystem.
  - **Rows** come from the walk’s own device changes, so a walk without
    `--one-filesystem` shows each mount below the root; the mount table never names a
    row. A row names where the report entered the filesystem as every other row is named,
    relative to its root and `.` for the root itself, never by the canonical path the
    capacity call used (`\\?\C:\…` on Windows, `/private/var` for `/var` on macOS). A
    filesystem entered at several paths is one row, named by the first, with a note
    naming up to three of the others, or counting them when there are more; machine
    output lists every one in the row’s `also_entered`. Each row names its filesystem’s
    type: on Linux, which gives a number, the common ones by the name `mount` gives them
    (`ext2/3/4`, `xfs`, `tmpfs`, `overlay`, `nfs`, `fuse`, and others), and any other by
    its number. An APFS, btrfs, or ZFS row says its available space is shared within its
    pool.
  - **Capacity** is observed when the report is read, by one `statfs` per filesystem on
    Linux and macOS and `GetDiskFreeSpaceExW` on Windows, and never stored, so
    `--stale-ok` shows current capacity.
    `fdu PATH --view volumes --scan-depth 0` reads capacity alone.
  - **What a report never mounts.** A capacity call mounts an unmounted automount
    trigger and waits for it, as a listing does, and so does any path through one, or a
    name an indirect map no longer holds; a stat with `AT_NO_AUTOMOUNT` covers only a
    path’s last component, where it exists.
    So below a root the call is made only where the walk listed and the operating
    system’s mount table (`/proc/self/mountinfo`, or `getfsstat` without waiting on
    macOS), read without resolving any path, lists a mount at exactly that path whose
    topmost filesystem is not autofs, and only once the stat, safe there, finds the
    device the walk recorded.
    A directory kept at the scan depth, an expired automount, a filesystem unmounted or
    numbered afresh, or a device boundary that is no mount point (a btrfs subvolume)
    keeps its row with its counts, capacity unknown, and the reason; a mount the table
    lists below one is still asked.
    So `--stale-ok`, a watch’s repaint, a retained index, and an opened root’s read
    never mount what the tree view would not, on indirect maps such as `/home` and
    `/net` and kernel automounts such as NFS nested exports too, as far as the table
    read for the report can tell: an automount that expires between that read and the
    call there is asked for again, and the window is as long as the calls before it, so
    a slow network filesystem in the same report stretches it.
  - **The root’s device.** Every walk records the device it read its root on, and the
    snapshot keeps it, so a report keys the root by the number its walk counted it on:
    under `--stale-ok` after a remount or a reboot gave the root a new number, the tree
    beneath it is still one filesystem, not a mount point per directory, and the root’s
    capacity, like any row’s, reads unknown until a fresh walk.
    Rust `Index::root_device` returns it.
  - The view describes the host rather than the tree, so `--view full` leaves it out;
    ask for it by name, alone or beside other views (`--view tree,volumes`).
- Rust: `observe_capacity`, `CapacityObservation`, and `VolumeCapacity` in
  `fdu_core::capacity`; `query::observe_volumes` observes what a request needs, and
  `report` and `report_roots` take that observation as their last argument, reporting
  capacity as unknown, with a note, when given `None`. The sections and their parts are
  `AgeProfile`, `AgeBand`, and `AgeTally`, and `VolumesSection`, `VolumeRow`, and
  `VolumeCounted`; `observe_volumes` returns a `VolumesObservation`, `volume_entries`
  lists the `VolumeEntry` values it observes, each saying whether the walk listed it,
  and `CapacityObservation` holds one `ObservedVolume` per filesystem.
- Python: `View.AGES` reports an `AgesSection` of `AgeBand` values with `AgeTally`
  tallies, and `View.VOLUMES` a `VolumesSection` of `VolumeRow` values, each with what
  the report counted there as a `VolumeCounted` and the other paths it entered the
  filesystem at as `VolumeEntered` values.
- Selection coverage: a report whose selection narrows the scanned files ends with
  `note: selected 2,951 of 27,060 files, 704 MiB of 1.8 GiB`, so a filtered root’s 100%
  is not read as the whole tree.
  A time-bounded selection that admitted every file says so, as
  `note: selected all 2 files, 98 KiB`, since a window without `--kind file` admits a
  directory, and everything in it, whenever anything in it is recent.
  Every report’s envelope carries `selected` and `scanned`, each
  `{files, dirs, bytes, allocated}`; Python `Report.selected` and `Report.scanned` are
  `EntryTotals`, and Rust `Report::selection` is a `SelectionCoverage` of two
  `EntryTotals`. Under `--ignored=exclude` or `--ignored=only` the population is the
  scan’s scope: `scanned` is what that scan retained of it (under `--ignored=only`, the
  ignored entries, not the directories walked to reach them or the `.gitignore` files
  read), selecting by the same ignored state narrows nothing, so `selected` equals
  `scanned`, and a narrower selection’s note names the scope, as in
  `note: selected 12 of the 4,296 files an --ignored=exclude scan retained, …`.
- Python: `Index.freshness` reads a retained index’s `Freshness` without building a
  report.

### Changed

- **Breaking:** every time is change time unless `--time modified` is given, so the
  tree’s age column, `--view recent`, `--long`, and every age read change time: a tree
  copied in yesterday reads `1d` however old its files.
  `--time modified` gives the modification-time answers 0.5.0 gave.
- **Breaking:** `--modified-since` and `--modified-before` are `--since` and `--before`,
  and `--sort mtime` is `--sort time`; Python
  `Selection(modified_since=, modified_before=)` is `Selection(since=, before=)` and
  `SortKey.MTIME` is `SortKey.TIME`. No old spelling is an alias or in `--help`. On the
  command line, each exits 2 with one line naming the new spelling and the clock that
  changed with it:
  `fdu: --modified-since was renamed --since in 0.6.0, and the window reads change time unless --time=modified is given`,
  the same for `--modified-before` and `--before`, and
  `fdu: invalid --sort "mtime": mtime was renamed time in 0.6.0, and it orders by change time unless --time=modified is given`.
  Python `SortKey("mtime")` raises `InvalidArgumentError`, a `ValueError`, with that
  sentence in the library’s names
  (`invalid sort "mtime": … unless time=modified is given`), as does a query whose
  `Selection` holds that string in `sort`, and Rust `query::parse_sort` refuses `mtime`
  with it too, in the flag or field names of the axis it is given.
  `SortKey.MTIME` and `Selection(modified_since=, modified_before=)` fail with Python’s
  own `AttributeError` and `TypeError`, which do not say that the clock changed with the
  name.
- **Breaking:** a time sort is refused where no sorted view carries a time:
  `--sort time` with only `types`, `extensions`, `families`, `languages`, `documents`,
  `summary`, `ages`, or `volumes` exits 2, naming the views that do.
  `--sort mtime` was accepted there and ordered those rows by name.
  Python raises `InvalidArgumentError` for the same request.
- **Breaking:** the report schema is `fdu.report/12`, for the time fields and envelope
  fields here and the `ages` and `volumes` sections.
- **Breaking:** machine output names every time by the report’s clock: a tree node’s and
  total’s `mtime_ns`, `newest_mtime_ns`, and `modified_at` are `time_ns`,
  `newest_file_time_ns`, and `time_at`, a summary’s `newest_mtime_ns` is
  `newest_file_time_ns`, and a list row’s `modified_at` is `time_at`, beside its new
  `time_ns` (its `mtime_ns` stays, as one of the two raw clocks).
  The Python models follow: `FileRow.modified_at`, `TreeNode.mtime_ns`,
  `TreeNode.newest_mtime_ns`, `TreeNode.modified_at`, the same `TreeTotal` fields, and
  `SummaryRow.newest_mtime_ns`.
- **Breaking:** the watch change-record schema is `fdu.stream/3`, for the upsert’s
  `changed_ns` above; a consumer pinned to `fdu.stream/2` moves to `fdu.stream/3`.
- **Breaking:** `--view full` holds `ages` right after `summary`, so every later section
  of a full report moves one place in machine output: read sections by their `view`, not
  their position.
- **Breaking:** the metadata snapshot is format 7, which keeps the device each walk read
  its root on. A snapshot 0.5.0 wrote is not read: `--cache-status` reports it as
  `stale`, `--stale-ok` fails until a run writes a new one, and `--cache-clear` removes
  it.
- **Breaking (Rust):** `ViewSpec` gains `Ages` and `Volumes` and `Section` gains `Ages`
  and `Volumes`, so an exhaustive match over either needs the new arms; `ViewSpec::ALL`
  has 14 views. `Report` gains `selection` and `time`.
- **Breaking (Rust):** `query::report` and `query::report_roots` take a capacity
  observation as their last argument, `None` for a request without `volumes`.
- **Breaking (Rust):** `report_format::CONTENT_REPORT_SCHEMA`, an alias of
  `REPORT_SCHEMA` since every report shares one schema, is gone.
- **Breaking (Rust):** `Selection::modified` is `Selection::window`, beside the new
  `Selection::time`, and `ModifiedWindow` is `TimeWindow`; `SortKey::Mtime` is
  `SortKey::Time`; `Candidate::mtime_ns` and `FileRow::mtime_ns` are `times: Times`;
  `TreeNode` and `TreeTotal` carry `time` and `newest_file` as `Times`, and `SummaryRow`
  carries `newest_file`; `ReadSpec::modified_since` and `modified_before` are `since`
  and `before`, beside `time`, and `AxisNames` names the same three.
  `FileRow` gains `status_observed`, `Change` gains `changed_ns`, and `RollUp` and
  `RollUpSummary` gain `newest_changed_ns`, so a struct literal of any of them needs the
  new field.
- **Breaking (Python):** a hand-built value takes the new fields: `FileRow` takes
  `time_ns`, `mtime_ns`, and `changed_ns` after `allocated`, `Report` takes `selected`
  and `scanned`, `ReportRequest` takes `time`, and `RollUp` and the opened-root
  `RollUpSummary` take `newest_changed_ns` after `newest_mtime_ns`.
- Every walk’s first record is its root, carrying the device the walk read it on.
  Rust `scan::scan` emits it first, as an upsert of the empty path whose attributes hold
  only that device, so a consumer that tallies entries from the stream skips it.
  A refresh or reconciliation of the whole root records it again, so its counts include
  the root: Python `Index.refresh()` counts it among `unchanged`.
- Python: `SortKey` reads a value that is not one of its members through the library’s
  sort grammar. A spelling the grammar accepts, such as `SortKey(" Time ")` or
  `SortKey("CODE_LINES")`, is the member it names, and an unknown key raises
  `InvalidArgumentError`, a `ValueError`, with the grammar’s refusal; 0.5.0 raised a
  plain `ValueError`, `'…' is not a valid SortKey`, for both.
  A `Selection` whose `sort` holds a string is read the same way when the query is read,
  where 0.5.0 raised `AttributeError`, and the new `time` field reads a string through
  `TimeBasis`, so `Selection(sort="time", time="modified")` works.
- The agent skill, the usage guide, `fdu --docs`, and the README show how to find what
  was written recently from one scan with no saved state, and `fdu --help` lists the
  command among its examples.
  They say why `--kind file` is required, and that the answer is data written, not net
  growth: modified files count in full and deleted files do not appear.
  - The skill, the usage guide, and the README give one command,
    `fdu PATH --kind file --since 24h --view tree,summary,largest`, whose one walk shows
    the folders, their total, and the largest files; `--docs` shows
    `fdu PATH --kind file --since 24h` by folder, and `--view largest` for the files.
  - The skill and the usage guide say how to read the result: rows overlap and
    `--view summary` is the total; allocation is counted per path, so hard links and
    clones can make a total exceed the space the writes took; `--min-size` drops the
    small files that add up; a window whose note reads `selected all` separates nothing,
    so narrow it or read `--view ages`; and a window can be asked again only with both
    bounds as RFC 3339 instants, `--before now` leaving out files written during the
    walk.
  - The skill and the usage guide show one walk answering later questions on the command
    line: a `--cache on` run leaves a snapshot, and `--stale-ok` then answers any kind,
    window, or metadata view of the same scope from it without a walk, labelled stale.
    They recommend absolute bounds for the later windows and give every command the same
    `--cache-dir` outside the scanned path, since the default cache directory is inside
    `~`, and on macOS and Linux inside `~/.cache`, and a snapshot left there is itself a
    file written in the window; a measured snapshot size, about 57 bytes plus the name
    for each entry, says when to use another volume.
  - The skill’s saved-report recipe for exact net change asks for `--view tree,volumes`,
    so the file also holds the filesystem’s capacity and available space when it was
    written.
- The skill and the usage guide state three existing behaviors; no command changes.
  - `--no-gitignore` is its own snapshot scope: its snapshot cannot answer a default
    request, a default snapshot can answer it, and each root keeps one.
    What it saves is the reading: no `.gitignore` is opened and no rule is matched.
  - `--workers` bounds content-analysis readers only; the metadata walk sizes its own
    thread pool, which no flag sets.
  - A snapshot is written only from a complete scan, so `--allow-partial` over a partly
    unreadable tree leaves nothing for `--stale-ok`.
- A tree row’s age is described as how long ago anything it counts last changed, on the
  report’s clock.
- The locked dependency set takes pulldown-cmark 0.13.6, which fixes RUSTSEC-2026-0414
  and RUSTSEC-2026-0433. fdu never enables the wikilink option both need, so 0.5.0 was
  not exposed, and Markdown word counts are unchanged.

### Fixed

- On Linux with glibc, a walk treats a kernel automount point that is not mounted yet
  (`STATX_ATTR_AUTOMOUNT`: an NFS nested export, tracefs under debugfs) as the
  filesystem crossing it is.
  Under `--one-filesystem` it is a boundary the walk never opens.
  It reads as on its parent’s device until something lists it, so a first run listed it,
  which mounted the other filesystem and counted the files at its top, and the next run
  did not.
- A directory a walk enters on another device than its parent is recorded as the
  filesystem its listing found, read from a descriptor the walk opens on it, as the walk
  root already was. An automount trigger the walk mounts then reads on that first run as
  it does once mounted, with the mounted root’s own time and identity; it was recorded
  as the trigger, so two cold runs over an unchanged tree disagreed about that
  directory. An ordinary mount point reads as before.
- Python: `Index.total()` and `Index.rollup()` take a roll-up and its provenance from
  one native read. They made two, so a `refresh` between them could pair a roll-up with
  the provenance of a later state, or with none for a directory removed since.
- Python: `OpenedIndex.read` raises `TypeError` for an argument that is not a
  projection; it was read as `Diagnostics`.
- A watch, an observing opened root, or an index refresh that removes many files from
  one directory rebuilds that directory’s newest times once per batch of changes, not
  once per removal. Removing a wide directory’s files newest first, as `rm -rf` does on
  tmpfs, read every remaining file again for each removal, with the index’s write guard
  held: 2,000 such removals rebuilt directories 8,000 times, and now 32. The counters
  report the work as `maximum repairs` and `maximum repair child reads`, and Rust
  `counters::Counts` gains `maximum_repairs` and `maximum_repair_reads`.
- `note: incomplete subtrees remain visible below the size threshold` is printed only
  when the tree shows such a row.
  It was printed whenever a share threshold applied and some directory was not listed in
  full, so a report whose selection gave that directory no row, such as a `--kind file`
  time window over a tree with an unreadable directory, or whose `--depth`, `--breadth`,
  or `--limit` hid the row, described a row it did not show.
  The `warn:` line and `status.errors` name the directory as before.

## [0.5.0] - 2026-10-11

fdu 0.5.0 adds ages and size colors to the tree and combines several disjoint roots in
one report. It changes the report schema to `fdu.report/11` and includes Rust and Python
API changes. See the [release notes](docs/project/release-notes/0.5.0.md) for upgrade
details.

### Added

- The text tree shows each row’s age, between size and name: how long ago anything the
  row counts last changed, the newest modification among its own entry and every entry
  beneath it that it counts, files, directories, and symlinks alike.
  The scan root’s own time never counts.
  With no filter a directory’s tree age equals its `--long` age; under a filter each row
  ages what it counts.
  An age is gray `unknown` where part of the subtree was not listed, a gray `—` on a row
  that counts nothing, and blank on the `… and N more files` row.
- Machine output: tree nodes carry `mtime_ns`, `complete`, `age_ns`, and `modified_at`;
  list rows carry `modified_at`; the envelope carries `age_reference_at` beside
  `age_reference_ns`. Each `*_at` field is the RFC 3339 UTC rendering of its exact
  nanoseconds, and `modified_at` is null wherever the time is only a lower bound.
- Python: `TreeNode` gains `mtime_ns`, `complete`, `age_ns`, and `modified_at`,
  `FileRow` gains `modified_at`, and `Report` gains `age_reference_at`; each `datetime`
  is timezone-aware UTC, derived from the nanoseconds and floored to the microsecond.
- Rust: `TreeNode` gains `mtime_ns`, `complete`, and `age_ns`.
- Several paths in one report: `fdu docs src` answers what `fdu docs` and `fdu src`
  would, added. Sizes, counts, rows, shares, and display bounds are taken over every root
  together, once. The tree shows a `(total)` row and each root as a row named by how it
  was given, every share of the total; flat listings print each path after its root’s
  label, as `find docs src` does.
  A root equal to or inside another is refused, naming both: by canonical path, which
  sees through a symlink, and on Unix by device and inode, which sees a root whose path
  runs through an alias of another.
  A root that is itself an alias into another’s tree, a bind mount or a macOS firmlink
  such as `/usr/local` beside `/System/Volumes/Data`, is refused on Unix when the other
  root’s walk enters it, with exit status 2 as before the walk; Windows compares paths
  only. Every PATH is a directory; a file is refused naming the command that lists only
  the directories, `fdu */`, which is itself refused where one directory is a symlink to
  another (`lib64 -> lib`). Each root is walked separately and pays a walk’s fixed cost,
  so many small roots are much slower than one walk of their parent: 625 small
  directories took 1.72 s as roots against 0.23 s for their parent, about 7 times as
  long
  ([exp-216](docs/project/experiments/exp-216-macos-h196-several-roots-pay-about-2-4-ms-a-root-625-small-r.md),
  macOS, uncontrolled host); `fdu --depth 1 --min-share 0% .` shows every entry one
  level down in one walk, counting the hidden entries and files `*/` leaves out, and not
  walking the target of a symlink that `*/` names as a root.
  Each root’s snapshot lives where its own would, written once every root has been
  walked, on a bounded number of threads.
  `--watch`, `--cache-status`, and `--cache-clear` take one PATH.
- Machine output over several roots: the envelope’s `root` is null and `roots` lists
  each root’s `label` and canonical `path`; a tree section has `tree: null`, a `total`
  row, and `trees`, one tree per root, each with its own `remainder`; list rows, status
  errors, and `.gitignore` refusals carry `root`, the position of their root in `roots`,
  and keep their paths relative to it.
  A report over one root is unchanged.
- Python: `fdu.report` takes one path or a sequence of them.
  Over several roots `Report.root` is `None` and `Report.roots` is a tuple of
  `ReportRoot`; `TreeSection` gains `total` (`TreeTotal`) and `trees` (`RootTree`);
  `FileRow`, `OperationError`, and `RefusedControl` gain `root`.
- Rust: `Roots` and `NamedRoot` name a report’s roots and validate them before any scan;
  `RootsRequest` shares one request across them, and `RootsRequest::resolve` validates
  paths, request, and delivery in the order one root always failed in; `report_roots`
  reads one report from one index per root, refusing indexes of different scopes and, on
  Unix, an index that entered another root through an alias; and `prepare_roots_report`,
  with its progress and scan-diagnostics variants, runs each root’s plan and returns the
  roots’ pending saves in one handle, with each root’s telemetry (`RootsPrepared`).
  `PerformanceSummary::sum` totals them, `PendingSave::join_all` names each failed
  write, `labelled_path` is the one rule text uses for a path under one of several
  roots, and `ReportSource::weaker` ranks sources.
  `Delivery::cache_dir` names a directory in which each root’s snapshot is named, and
  `Delivery::for_root` resolves it for one root; every route honors it.
  `RequestError` gains `NoRoots`, `RootsOverlap`, `RootsRepeated`, `RootReachedInside`,
  `RootScopesDiffer`, and `CacheLocationTwice`.

### Changed

- **Breaking:** the report schema is `fdu.report/11`, for the fields above.
- **Breaking:** ages past a month read in months of 30.44 days (`11mo`) and past a year
  in years of 365.25 days (`3y`), in `--long` as in the tree; they previously read in
  days (`4,382d`). Time bounds still take days; `--modified-before 2mo` is refused and
  the refusal names the days, as in `use 60d`.
- In a color terminal, the tree’s ages and sizes are colored, after kash’s file
  listings. Ages by recency: under a minute bold bright red, under an hour bold yellow,
  under a day bold bright green, under a month bold cyan, under a year blue, older gray.
  Sizes by magnitude, with kash’s tiers moved up for larger trees: under 16 KiB gray,
  under 1 MiB blue, under 1 GiB plain, under 100 GiB bold bright green, larger bold
  yellow. Nothing else changes style; every other size keeps its style, and `--long`, the
  other flat formats, and output without color are unchanged.
- **Breaking:** `--sort mtime` on a tree orders rows by the age the column shows, their
  newest counted activity of any kind, where it ordered them by their newest regular
  file. `newest_mtime_ns` keeps its files-only meaning.
- A watch measures each repaint’s ages, and `Session::report` and Python’s
  `Watch.report()` theirs, from the instant of that repaint, so a file written during
  the session no longer shows a negative age.
  The windows the query selects by stay the absolute bounds its request resolved when it
  was built. A repaint is still skipped when nothing a reader sees changed: ages rolling
  over repaint nothing, and any change in a row’s activity repaints.
- A watch, an opened root’s observation, and a refresh re-read the directory a created,
  removed, or renamed entry lives in, so that directory’s own time, and with it its age,
  matches a one-shot report: deleting a directory’s newest file, or moving an old file
  in, makes it young there too.
  Under `--view files` the record for such a change is now followed by an `upsert`
  record for its directory, unless it is the scan root or the selection leaves
  directories out; the record shape and `fdu.stream/2` are unchanged.
- Rust: `TreeNode` struct literals need the three new fields.
- **Breaking (Rust):** `Report::root` is `Option<PathBuf>`, `None` over several roots,
  beside the new `Report::roots`; `TreeStatus::errors` holds
  `StatusIssue { root, issue }` rather than `Issue`; `FileRow` and `RefusedControl` gain
  `root`; `Section::Tree` gains `roots`; `ProgressSnapshot` gains `root`, and over
  several roots a run’s phase starts over at each root while its counters keep adding.
- **Breaking (Rust):** `Delivery` gains `cache_dir`, so its struct literals name it.
- **Breaking (Python):** `Report.root` is `Path | None`.
- A PATH that is a file is refused before anything reads its snapshot, naming it as
  given: `fdu README.md --stale-ok` and Python’s
  `fdu.report("README.md", stale_ok=True)` now fail because it is not a directory (exit
  1, `OSError`) rather than because it has no snapshot.
  A delivery no route can carry is still refused first, as before:
  `fdu README.md --cache off --stale-ok` exits 2 for its delivery.
- The `PATH` argument is `PATH...`; help reads `Usage: fdu [OPTIONS] <PATH>...`. The
  progress line names the root being walked and its position, `src (2/3)`, and the
  `perf:` line sums every root’s walk and names each root’s tier when they differ.
- On Linux the default one-shot tree stats each directory and symlink again, as every
  other route does, so a directory’s age there counts its own time and equals its age
  under `--long` or a cached run.
  0.3.0 had stopped those stats because the tree read none of their attributes; the age
  column reads their times.
  This is expected to give back most of that change’s gain, about 3% of the default tree
  on a directory-dense `node_modules` tree and little on the Linux v6.12 source tree:
  [exp-197](docs/project/experiments/exp-197-linux-h185-describes-each-directory-once-on-the-folded-tree-.md)
  measured the gain at 3.6%, and the version that shipped kept 83% of the stats it
  saved. The give-back itself is measured on Linux before this release.
  macOS lists every child’s attributes in bulk and is unaffected, except in a directory
  that falls back to the portable reader, which now stats them too.

## [0.4.0] - 2026-10-09

fdu 0.4.0 is a breaking release about what a report asks for and what it says.
A content view now requests the analysis it shows: `fdu . --view code,documents` counts
lines of code by language and words by document type from one scan, with no `--analyze`.
A human report holds only the result on standard output, and every explanation follows
it on standard error as a consolidated `note:` or `tip:` line, with one runnable tip
that lifts every display limit.
`documents` percentages now add up to 100%. On the command line the breaking changes are
what `--view=documents` and `--view=full` run beside `--analyze=lines` or
`--analyze=code`; in Rust, `Request` gains a private field, `RequestError` becomes
`#[non_exhaustive]` with reshaped analysis refusals, and `AxisNames` gains a field.
No option was removed, and the report, cache, and stream schemas are unchanged.
The GitHub release text is
[docs/project/release-notes/0.4.0.md](docs/project/release-notes/0.4.0.md).

### Added

- Rust: `ViewSpec::implies` and `ViewSpec::shows`, the analyzers a view requests and the
  ones it displays; `ViewSpec::defaults_for`, the views a request shows its analysis in
  when the caller named none; `AnalysisSet::union`, `named`, and `request_label`;
  `Request::implied_by`; `Request::read_opened`, a read of an opened root that refuses
  in its words; and `query::BasisHolder`, which the analysis refusals carry.

### Changed

- **Breaking:** a content view requests the analysis it shows.
  `fdu . --view=code,documents` gives lines of code by language and words by document
  type from one scan, with no `--analyze`; `--view=code` and `--view=documents` give
  either alone. `--analyze` now adds analyzers beyond what the views imply: analysis
  shown in a metadata view (`--analyze=code --view=languages`), analysis run without
  display, or a wider set.
  Views with a metadata meaning (`tree`, `languages`, `types`, `families`, `full`) never
  imply analysis. In Python, `fdu.report(root, Query(views=(View.CODE,)))` runs code
  analysis; an index from `fdu.open` or `fdu.scan` is never widened by a read, and a
  view it cannot answer is refused with the analyzer named.
  `documents` now requires `words` analysis, so `--analyze=lines --view=documents` is
  refused on a held index.
  `request.analyze` in structured output is the enabled set, named or implied; the
  report schema is unchanged.
- **Breaking:** `--view=documents` beside `--analyze=lines` or `--analyze=code` now runs
  words analysis as well, because `documents` implies it.
  `--analyze=lines --view=documents --format=json` reports
  `request.analyze: ["lines", "words"]` and `share_metric: "document_words"` where it
  reported `["lines"]` and `raw_words`; a script that read raw-word shares by document
  type reads `document_words` instead.
- **Breaking:** `--view=full` under `--analyze=lines` or `--analyze=code` no longer
  includes DOCUMENTS, which needs words analysis: the report lists it in `omitted_views`
  and says `note: full omits documents without words analysis` with
  `tip: include them: --analyze all`. A script that read the DOCUMENTS section of such a
  report adds `words` to `--analyze`. In Rust, `ViewSpec::full_report` partitions the
  same way, keeping a view only when the analyzers include everything it implies:
  `full_report(AnalysisSet::LINES_ONLY)` and `full_report(AnalysisSet::CODE_ONLY)` now
  return `Documents` among the omitted views rather than the shown ones.
- **Breaking:** `fdu_core::query::Request` gains a private field recording which
  analyzers the caller named and which views implied the rest.
  Rust code outside the engine crate builds a request with `Request::new`,
  `Request::read`, or `Request::build` rather than a struct literal, and cannot
  destructure it exhaustively; its public fields `basis`, `query`, and `now` are
  unchanged. `Request::implied_by()` returns the views that implied analysis.
- **Breaking:** `fdu_core::query::RequestError` is now `#[non_exhaustive]`, so a later
  refusal is an additive change; code that matches it exhaustively adds a wildcard arm,
  and code that renders it with `message` or `Display` is unaffected.
- **Breaking:** `RequestError`’s analysis refusals change shape.
  `ViewNeedsContent(ViewSpec)` and `NeedsAnalyzer { item, analyzer }` are removed: a
  view the basis cannot answer is `ViewNeedsAnalyzer { view, held, holder }`, and a
  metric sort without its analyzer is
  `SortNeedsAnalyzer { metric, analyzer, held, holder }`, where `analyzer` and `held`
  are `AnalysisSet` values and `holder` is the new `BasisHolder`: whether a request it
  built, a basis supplied whole, a retained index, or an opened root fixed the
  analyzers. `WatchContent` becomes `WatchContent { named, views }`, the analyzers the
  caller named and the views that implied the rest.
  `AnalyzerNamedAsView::suggested_view` is a `ViewSpec` rather than a `&'static str`;
  `suggested_view.label()` is the old string.
  `ViewNeedsAnalyzer`, `SortNeedsAnalyzer`, `WatchContent`, and `AnalyzerNamedAsView`
  are each `#[non_exhaustive]`, so a field one gains later is an additive change: code
  outside the engine crate matches them with `..`, as in
  `ViewNeedsAnalyzer { view, holder, .. }` or `WatchContent { .. }`, and cannot
  construct them.
- The messages around analysis name the exact remedy:
  `note: code analysis not shown by summary` with `tip: show it: --view code`, and
  `note: full omits code, documents without analysis` with
  `tip: include them: --analyze all`. Analysis that some selected view shows and some
  does not is named too: `--analyze=code --view=documents` says
  `note: code analysis not shown by documents` with
  `tip: show it: --view documents,code`. A refusal for missing analysis names a remedy
  its route accepts: an index names what it was opened with, an opened root says it runs
  no analyzer, and only a request that can add an analyzer is told to.
  A watch is the exception for now, because it checks a metric sort, and in Python a
  content view, before it refuses analysis: `fdu . --watch --sort=code_lines` says
  `add --analyze code`, and `Index.watch()` says its index was opened with
  `analyze none`, which sends the caller to reopen it with an analyzer that a watch then
  refuses. A refused watch names every axis that enabled analysis:
  `fdu . --watch --analyze=words --view=code` says
  `--analyze words and --view code need words and code analysis`.
- Human reports hold only the result: rows, column headings, and multi-view section
  headers. Every explanation is a `note:` or `tip:` line on stderr after it, including
  what used to sit inside the result: the percentage denominator
  (`Percentage column: code lines` is now `note: percentages are shares of code lines`),
  share-floor omissions, a single view’s row bound, `Ranked by`, and the code overview’s
  coverage lines.
- Grouped rows stack their measures.
  In `types`, `families`, `languages`, and `documents`, a row’s first line ends at its
  file count, and each further measure is a line of its own indented under it: lines
  with their breakdown, words with pages, the generated and vendored counts, and each
  reason files were not analyzed.
  A row with only a file count is unchanged.
  On the Linux kernel source the standard output of `fdu . --view code,documents` is now
  at most 88 columns wide, where its widest DOCUMENTS row was 154; the `perf:` line on
  standard error is still longer.
  Machine formats are unchanged.
- Human grouped rows no longer show a documentation count (`4,063 documentation`). It
  counts files under a `doc`, `docs`, or `documentation` directory or named like a
  README, CHANGELOG, or CONTRIBUTING file, which in DOCUMENTS is nearly every file, and
  it read as a measure of the documents.
  Machine output keeps it unchanged: each row’s `detection.flags.documentation` count
  and each file’s `classification.flags.documentation`.
- Notes and tips are consolidated: one note for what totals include, one listing every
  display limit that hid something (`note: display limits: below 1% of root, depth 5`),
  and one runnable tip that lifts them all
  (`tip: show more: --min-share=0% --depth=all`; in Python, `min_share=0%, depth=all`).
  Beside other views, a note names the section it is about
  (`note: percentages are shares of code lines (CODE), document words (DOCUMENTS)`;
  `2 rows below min share in TYPES`), and sections that share a denominator are listed
  under it once (`code lines (CODE, LANGUAGES)`). The flat-format notes are shorter
  (`note: result stale, incomplete`).
- **Breaking:** `fdu_core::query::AxisNames` gains a public field, `setting_separator`,
  that joins several settings in one suggestion (`" "` for flags, `", "` for keyword
  arguments).

### Fixed

- `documents` percentages add up to 100%, within display rounding.
  Each row’s share divided its document words by the total’s, but logical words are
  derived after pooling, so a pooled total of mixed formats differed from the sum of its
  rows in either direction: with a long-token format such as HTML beside ordinary prose
  the shares summed past 100% (101.6% on the Linux kernel), and with very short tokens
  they could sum well below it.
  Shares in every grouped view now divide by the sum of the rows’ values, which is what
  `share.denominator` and the total row’s `share` carry in structured output; the total
  row’s own `document_words` and `pages` are still the pooled count.
  Byte, code-line, and raw-word shares are unchanged, since their sums equal the total.

## [0.3.0] - 2026-09-30

fdu 0.3.0 is a breaking release focused on Linux speed and stability.
On Linux the default `fdu PATH` tree is faster, and uses much less memory on a large
tree, and classifying entries against `.gitignore` is faster again.
On Linux a stat of a directory’s child no longer mounts an unmounted autofs trigger, on
any route. Four Rust API changes are breaking: `counters::Counts` gains three public
fields and is non-exhaustive, `Error` gains a variant, `UnrepresentableTotal`,
`scan::ScanBackendDiagnostics` gains three public fields and is non-exhaustive, and
`content::CoverageReason` gains a variant, `TextOnly`. A `.gitignore` that starts with a
byte-order mark, or holds a NUL byte inside a line, now reads as git reads it, which
changes the `.gitignore` semantics version: a snapshot written by an earlier release is
rebuilt rather than served.
A Markdown file over 64 MiB is counted as plain text under the words unit, and its row
and report say so; content analysis of a one-line source or a large Markdown file no
longer holds the file in memory.
No command-line option, report or cache schema, or Python API changed; a report’s
coverage map has one more possible key, `text_only`. The GitHub release text is
[docs/project/release-notes/0.3.0.md](docs/project/release-notes/0.3.0.md).

### Added

- `FDU_COUNTERS=1` reports three more rows in its `control state` group:
  `ignore patterns tested`, the `.gitignore` rules whose glob ran against an entry;
  `ignore bucket probes`, the lookups of an entry’s name in an ignore file’s indexed
  rules; and `ignore bucket hits`, those lookups that found a rule matching the entry.

### Changed

- **Breaking:** `fdu_core::counters::Counts` gains three public fields,
  `ignore_patterns_tested`, `ignore_bucket_probes`, and `ignore_bucket_hits`, which
  carry the rows above, and is now `#[non_exhaustive]`, so a later counter is an
  additive change rather than another breaking one.
  Rust code outside the engine crate that built `Counts` with a struct literal, or
  destructured it exhaustively, must build it with `Counts::default()` and read or
  assign its fields instead; code that only reads its fields is unaffected.
- **Breaking:** `fdu_core::scan::ScanBackendDiagnostics` gains three public fields,
  `linux_dents_attempts`, `linux_dents_successes`, and `linux_dents_fallbacks`, which
  count the Linux native reader’s listings on every route that lists directories; they
  are `None` off Linux and on a Linux build without glibc.
  The `FDU_SCAN_DIAGNOSTICS=1` trace’s `backend` object carries them as
  `linux_dents_attempts`, `linux_dents_fallbacks`, and `linux_dents_successes`, ahead of
  the macOS keys, and `dirs_read` equals the native successes plus
  `portable_directory_reads`; no existing key changes meaning.
  [The platform tuning guide](docs/project/guides/platform-tuning.md) documents them.
  It is now `#[non_exhaustive]` too, for the reason `Counts` is: Rust code outside the
  engine crate can read its fields but can no longer build it with a struct literal or
  destructure it exhaustively, and a later backend field is an additive change.
- **Breaking:** `fdu_core::Error` gains `UnrepresentableTotal { path, counter }`, which
  every route returns for a tree, or `Index::apply` for a batch, whose total no `u64`
  can hold (below); code that matches `Error` exhaustively must name it or use a
  wildcard arm.
- **Breaking:** `fdu_core::content::CoverageReason` gains `TextOnly`, the coverage of a
  words record whose Markdown file was over the exact bound below and was counted as
  plain text; such an outcome carries a value, as `Analyzed` does, and
  `AnalyzerCoverage` counts it as analyzed.
  Code that matches `CoverageReason` exhaustively must name it or use a wildcard arm.
  These are the only public API changes.
- On Linux the default tree is faster again on directory-dense trees: 8.9% faster on a
  `node_modules` tree and 3.1% faster on the Linux v6.12 source tree, on top of the
  gains below, in one paired cell of 20 pairs per tree
  ([exp-201](docs/project/experiments/exp-201-linux-the-pdu-track-end-to-end-the-default-tree-3-and-9-fast.md)).
  A one-shot tree report takes each directory’s and symlink’s kind from its parent’s
  listing and no longer stats it a second time, since the tree reads none of their own
  attributes; `--one-filesystem` keeps the stat for the device number, and a listing
  stats its children until one stat succeeds, which proves the directory searchable (see
  Fixed). That removes the `statx` of every directory and symlink except one a listing
  starts with: 7,886 of the 79,961 on the `node_modules` tree
  ([exp-197](docs/project/experiments/exp-197-linux-h185-describes-each-directory-once-on-the-folded-tree-.md)).
  The tree also decides from each child’s totals whether the child will show before
  building a row for it, and frees its index on a separate thread rather than the one
  that prints the answer
  ([exp-199](docs/project/experiments/exp-199-linux-h186-admits-tree-rows-before-building-them-the-default.md)).
  No answer and no public API changed.
- The default summary is faster on trees with many `.gitignore` files: on Linux, 6.2%
  faster on the Linux v6.12 source tree, which has 358 of them, in one paired cell of 20
  pairs
  ([exp-198](docs/project/experiments/exp-198-linux-h188-byte-wise-summary-fold-and-h189-pre-sized-control.md);
  6.1% stacked with the other changes in exp-201), and unchanged on a tree with none.
  The summary compares each entry’s parent directory by its bytes rather than by path
  components, and finds the ignore files that apply to a directory through an index
  keyed by the directory’s bytes; each `.gitignore` is read into a buffer sized from its
  length rather than grown from 32 bytes.
  No answer and no public API changed.
- On Linux the default tree is 39% faster on the Linux v6.12 source tree (200 to 120 ms)
  and 10% faster on a `node_modules` tree (127 to 114 ms) than on 0.2.1’s engine, and
  the default summary 26% and 7% faster, each in one paired cell of 20 pairs
  ([exp-194](docs/project/experiments/exp-194-linux-the-overnight-round-end-to-end-the-default-tree-39-fas.md),
  [exp-195](docs/project/experiments/exp-195-linux-the-overnight-round-end-to-end-the-default-tree-10-fas.md)).
  The changes below account for it.
- When a one-shot tree report needs nothing but the tree, as the default `fdu PATH`
  does, fdu no longer keeps every file in its index: it keeps every directory and only
  the largest files that could reach the smallest share the tree prints, and folds the
  rest into their directory’s totals.
  The answer is unchanged.
  On a generated million-entry Linux tree the default tree’s peak memory fell 79%, from
  292 to 62 MiB, and its wall time 9% against 0.2.1’s engine, in a 12-pair screen
  (exp-194).
- Classifying entries against `.gitignore` is faster again.
  Each ignore file’s rules are indexed by literal name, extension, and suffix, anchored
  rules are grouped by depth, and the rules left over are ruled out by cheap byte checks
  before any glob runs.
  On the Linux v6.12 source tree full glob evaluations fell from about 110 per entry to
  0.0019
  ([exp-178](docs/project/experiments/exp-178-linux-h171-bucketed-gitignore-matching-cuts-the-default-tree.md)),
  and what `.gitignore` handling adds to the default tree fell from 52% of a walk
  without it to 1.6%. What the rules match is unchanged, and so is
  `IGNORE_RULES_VERSION`; fdu’s ignored set agrees with `git check-ignore` on every path
  of that tree.
- On Linux builds against glibc, every walk, revalidation, reconciliation, and opened
  discovery reads each directory with `getdents64` into a reused buffer and stats its
  entries with `statx` relative to the directory, instead of through the standard
  library. A directory it cannot read that way is read the portable way; musl builds use
  only the portable reader.
  On the Linux v6.12 source tree the default command’s `fstat` calls fell from 5,773 to
  4, and the default summary was 9–10% faster on both real trees
  ([exp-185](docs/project/experiments/exp-185-linux-h169-native-directory-reader-cuts-the-summary-6-10-and.md),
  [exp-186](docs/project/experiments/exp-186-linux-h169-native-directory-reader-cuts-the-summary-8-9-on-l.md)).

### Fixed

- A directory that is readable but not searchable (mode `0400`) is reported the same way
  on every route: each of its children as an error, and none of them as an entry.
  In 0.2.1 the default `--view summary` counted such a directory’s subdirectory as a
  directory and reported it a second time when it failed to open, and reported nothing
  at all for its symlink, because it took both kinds from the parent’s listing without
  the stat that fails there, while the full index reported each child once as an error.
  A listing now takes directory and symlink kinds from itself only once one of its
  children’s stat has succeeded, which proves the directory searchable; the saving above
  keeps all but one stat per listing that starts with directories or symlinks.
- A tree whose apparent or allocated bytes sum past what a `u64` can hold now fails with
  `Error::UnrepresentableTotal` on every route, and `fdu` exits 1 naming the file at
  which the total left the range.
  A filesystem can produce one: tmpfs, XFS, and btrfs let anyone create a sparse file
  that claims 8 EiB apparent and allocates nothing, so three of them in one directory
  are enough. Earlier releases panicked in debug builds and wrapped the total in release
  builds, so `fdu PATH` reported 8,191 PiB for that directory.
  A one-shot report, whether it folds a summary or builds a full or folded index, keeps
  one checked running total at the root, which bounds every directory’s total beneath
  it. `Index::apply`, and every other route that commits a batch of observations, refuses
  a batch that would carry a whole-tree total of files, directories, apparent bytes, or
  allocated bytes out of range before it applies any of the batch: the index, its clock,
  and its journal are as they were.
  A batch is applied in order, so the index must be representable after each of its
  operations; a replacement, a kind change, or a removal that makes room in the same
  batch counts. A snapshot whose recorded sizes sum past `u64` is now refused as corrupt
  when it is loaded rather than summed.
  A `ScanReport`’s `bytes_walked` and `allocated_walked`, which measure the walk rather
  than answer it, saturate at `u64::MAX` rather than wrapping.
- A `.gitignore` that starts with a UTF-8 byte-order mark now applies its first rule,
  and a pattern ends at the first NUL byte inside its line, as git reads both.
  Earlier releases matched the mark as part of the first rule, so it never applied, and
  kept the bytes after a NUL as part of the rule.
  The `.gitignore` semantics version is 4, so a snapshot written under 3 is rebuilt
  rather than served.
- `--analyze code` no longer holds a whole logical line in memory: the line classifier
  now runs in pieces over a 64 KiB window as a line arrives, carrying its lexer state
  and the facts the whole-line classifier read from the line, and a site whose lookahead
  the window’s edge cuts waits for more bytes rather than deciding on a cut token.
  A one-line minified or generated source therefore costs a worker the window, not the
  file. Every count is unchanged: a differential test holds the streaming scan to the
  previous whole-line classifier, kept verbatim as the oracle, for every supported
  language, comparing the cumulative counts after every line rather than only the file’s
  totals. It runs nine window sizes from one byte, which puts a piece edge at every byte,
  to the full 64 KiB; two-way splits of the source at every seventh byte, at windows of
  one and three bytes; and every two- and three-way chunking of a short mixed source, at
  a window of one byte.
  Its sources hold CRLF and lone CR, splices, byte-order marks, invalid UTF-8, Unicode
  whitespace, no trailing newline, and tokens longer than the window.
- `--analyze words` no longer holds a Markdown file of any size in memory to render it:
  a Markdown file over 64 MiB is counted as plain text instead, in the same 64 KiB
  chunks as any other text file, and its record says so.
  The `CommonMark` parser needs the whole source, because list tightness, headings, and
  link references resolve across the document, so an exact rendered count costs a worker
  the file and a parse beside it: a few hundred megabytes at most up to the bound.
  The largest Markdown files in common corpora are a few megabytes, so every real file
  is still rendered exactly, and the bound exists for the generated or concatenated file
  that would otherwise exhaust memory.
  Such a file counts every word as visible and each blank-line run as a paragraph; its
  row carries `counted as text`, machine output carries it under `text_only` in the
  words coverage map, and the report notes how many of the files its views show were
  counted that way and how.
  The bound is fixed: no option lifts it, which makes it the one bound without a flag.
  [The design principles](docs/project/architecture/fdu-design-principles.md) record it
  as a deliberate exception with that reason; lifting it needs an analyzer option in the
  content identity, which the request model does not have yet.
  A Markdown file at or under the bound is rendered exactly, as before, and a file of
  any other type retains at most its 16 KiB classification prefix and one chunk, which a
  test now holds it to.
  The `markdown-prose-v1` analyzer is version 2, so a cached words record from an
  earlier release is analyzed once more; the analysis sidecar’s format is unchanged.
- `--analyze` no longer materializes every candidate file before its first read.
  A candidate holds two paths and a classification, so a million-file tree cost hundreds
  of megabytes of scheduling memory that the bounded worker channel then drained one at
  a time. Candidates are now walked in batches of 4,096 over one resumable walk of the
  index, which resumes a directory’s listing where the last batch stopped, and are read
  by one set of workers for the whole pass, from a queue of at most one batch, so no
  worker waits at a batch’s end for the slowest file in it; the count is taken first,
  without building any, so the progress denominator is exact as before, and every result
  is still applied conditionally on the revision and fingerprint its candidate carried.
  Answers, records, and counts are unchanged.
- `fdu --watch` no longer repaints its aggregate views when nothing a reader sees has
  changed: a touch that leaves a file’s size alone, or a change to an entry the
  selection leaves out, moves the index but printed the same tree again under a new
  timestamp. A repaint’s identity is what the format renders of the answer with its
  generation instant held fixed, plus its tree status, its source and freshness, and the
  notes, tips, and warnings written beside it on stderr, so machine formats still
  repaint when a modification time they carry moves, and a retained observation gap, a
  coverage change, or a new note, such as a `.gitignore` refused for its line limit on
  an otherwise unchanged tree, repaints on every format.
  A session keeps a 128-bit digest of that identity rather than a copy of the rendered
  answer. Change records are never deduplicated.
  The rule is the engine’s, `watch_session::Session::changed_report`, which is new.
- A C header is no longer classified as C++ because a C++ keyword appears inside an
  identifier, a comment, or a string literal: `struct pid_namespace *` holds
  `namespace `, and kernel comments discuss namespaces and templates freely.
  The probe now counts `namespace` and `template` only where they open a line and
  `std::` and `constexpr` only as whole tokens, outside comments and literals.
  On the Linux v6.12 source tree 168 of 25,308 headers (0.66%) were labelled C++; line
  counts are unchanged, only the language breakdown moves.
- A modeline names a language as a whole token: `mode: conf-colon` and `mode: conf` no
  longer classify a file as C, `ft=css` is not `cs`, and `mode: gomod` is not `go`.
  Linux’s `Documentation/docutils.conf` was counted as C code.
  Emacs’s `mode: shell-script`, its documented name for `sh-mode`, is shell, and a Vim
  compound filetype names the language of its first component, as Vim applies it first:
  `ft=c.doxygen` is C.
- On Linux, no stat of a listed child triggers an automount, on any route or with any
  worker count: an unmounted autofs trigger directory (`/net`, `/misc`, a systemd
  automount unit) is reported as the trigger, as `lstat`, GNU `du`, `dut`, and `bfs`
  report it, and a walk no longer mounts, or hangs on, a network filesystem it would not
  descend into. 0.2.1 and earlier mounted the trigger by statting it, because the
  standard library stats with `statx` and without `AT_NO_AUTOMOUNT` on glibc.
  The walk root itself is resolved: listing it mounts it in any case, and
  `--one-filesystem` bounds the walk to the filesystem it finds there.
  musl builds were never affected: the standard library stats with `fstatat` there.
  The answer on a tree without automount triggers is unchanged
  ([exp-196](docs/project/experiments/exp-196-linux-every-route-lists-through-the-native-reader-and-no-sta.md)
  records the non-regression screen).
- `fdu --watch` keeps its progress line up while its first answer is built.
  The line stopped when the initial scan and its save returned, before the answer was
  built, so a heavy view such as `--view full` over a large tree showed nothing for the
  seconds that build takes.
  The build is now drawn as `Summarizing`, as a one-shot report’s is, and the line is
  erased once the answer exists, before it or anything else is written.
  The entry point is the engine’s,
  `watch_session::Session::changed_report_with_progress`, which is new; the answer and
  every later repaint are unchanged.
- Built from the source distribution inside an unrelated git repository, such as a home
  directory kept in git, `fdu --version` and the installed skill’s “Generated by” line
  named that repository’s commit.
  A build now stamps a revision only when the repository tracks fdu’s own manifest.

## [0.2.1] - 2026-09-29

fdu 0.2.1 is a patch release focused on Linux.
The default `fdu PATH` and `--view summary` are about three times faster on source trees
with many `.gitignore` files, the default summary reports its ignored share without
building an index, and building the full index is faster on trees of many small
directories. A `.gitignore` spelled in another case applies where git applies it, and a
`--stale-ok` answer always says it is stale.
No command-line option, schema, or Rust or Python API changed incompatibly.
The GitHub release text is
[docs/project/release-notes/0.2.1.md](docs/project/release-notes/0.2.1.md).

### Added

- Python `Report.warnings` and Rust `report_format::report_warnings` carry what a reader
  must not miss about an answer, between its notes and tips.
  Today that is the stale-answer warning below; a verified answer carries none.

### Changed

- A `--stale-ok` answer now says it is stale on every format, plain text included:
  stderr carries a `warn: stale answer` line that names `--stale-ok` as the way to a
  fresh answer, and `--quiet` keeps it.
  Plain text used to mark it only with `cache only` at the end of the performance
  footer, which `--quiet` removes.
  Paths and long output no longer print a separate `note: cache-only result` line, which
  the warning replaces.
  Machine output is unchanged; `provenance.source` and `freshness` already said so.
- The default `--view summary` no longer builds the full index to report its ignored
  share: it classifies each entry against `.gitignore` as it counts it, keeping only the
  rules and the heads of ignored subtrees.
  The answer is unchanged, on every surface.
  On macOS peak memory fell 69% on a 137k-entry source checkout and 58% on a 77k-entry
  tree with no `.gitignore`, with wall time no worse.
  On Linux it took 19% less time and 97% less peak memory (314 to 8.6 MiB) on a
  million-entry tree with no `.gitignore`, and 7% less time and 23% less memory on the
  Linux v6.12 source tree.
- On Linux, building the full index on a tree of many small directories is 7–11% faster:
  the index builder returns each directory listing to the walker thread that allocated
  it, so glibc no longer frees it across threads.
  Measured on a million-entry generated tree (−10.6%) and a `node_modules` tree (−8.6%);
  trees with few, larger directories are unchanged.
- Classifying entries against `.gitignore` is about three times faster on trees with
  many ignore files, which is what the default `fdu PATH` and `--view summary` do.
  Matching no longer allocates, and each directory’s governing ignore files are resolved
  once for all its entries instead of once per entry.
  On the Linux v6.12 source tree (358 `.gitignore` files) the default tree fell from 590
  to 211 ms and the default summary from 505 to 167 ms; answers are unchanged.

### Fixed

- A `.gitignore` spelled in another case, such as `.GITIGNORE`, now applies where git
  applies it: on a case-insensitive volume (APFS and NTFS by default, an ext4 casefold
  directory), where opening `<dir>/.gitignore` finds it.
  Before, fdu took rules only from a file listed exactly as `.gitignore`, so its
  gitignored shares differed from git’s on such trees.
  On a case-sensitive volume nothing changes: a `.GITIGNORE` there is an ordinary file,
  as it is for git. Every route and surface agrees, including the default summary,
  `--ignored`, `--watch`, opened roots, and refresh; the rules are named `.gitignore`
  wherever they are reported.
  The engine fingerprint now mixes in the version of these rules, so nothing cached
  under the old rule is reused: each cached tree’s first run after upgrading scans cold,
  and its first analyzed run reads every file again.

## [0.2.0] - 2026-09-28

fdu 0.2.0 makes the command people type cheaper and narrows what the cache does by
default. `--cache` takes `auto`, `on`, or `off`: under `auto` a one-shot metadata report
no longer writes a snapshot that no later one-shot report reads, and `--stale-ok`
replaces `--cache only`. Code analysis gains an aligned code table and population
control, tree output gains display bounds, multi-view reports resolve each file once,
and a large one-shot index is freed after the answer instead of before it.
Several flags, the report and cache-status schemas, and the macOS cache location changed
incompatibly; [Upgrading from 0.1.0](#upgrading-from-010) says what to change.
The GitHub release text is
[docs/project/release-notes/0.2.0.md](docs/project/release-notes/0.2.0.md).

### Changed

- On macOS, `--watch` and an opened root report a file held open for writing, such as a
  growing log or a SQLite write-ahead log, as of its last close.
  The kernel emits a content event for descriptor writes only when the last descriptor
  closes, and a watcher now reacts to the events it gets.
  Earlier, the whole-tree reconcile that every rename triggered also re-read such files;
  quiet trees already behaved this way.
  A one-shot report, or an explicit refresh from Rust or Python, still reads their
  current size.
- **Breaking:** `--cache` takes `auto`, `on`, or `off`, and `auto` depends on the kind
  of request. A one-shot metadata report under `auto` no longer writes a snapshot, since
  no later one-shot report reads it; content analysis, `--watch`, and an opened index
  still read, revalidate, and write.
  `--cache on` also writes after a one-shot metadata report.
  Python’s `CachePolicy` is `AUTO`, `ON`, `OFF`; Rust’s `CachePolicy` is `Auto`, `On`,
  `Off`, and `Plan::persists` replaces `CachePolicy::writes`.
  - A default `fdu PATH` therefore no longer leaves a snapshot for a later `open`,
    `--watch`, or `--analyze` run of the same root, and that run starts with a walk
    unless an earlier run used `--cache on` or was itself one of those runs.
    A one-shot metadata report never read the snapshot: revalidating it stats every
    entry anyway, so it cannot make a metadata report cheaper, and on Linux it measured
    slower than a fresh walk ([usage guide](docs/usage.md#understand-the-cache),
    [platform tuning guide](docs/project/guides/platform-tuning.md#snapshot-participation-is-a-cost-decision-and-apfs-reverses-its-conclusion)).
    What the missing snapshot costs the later run is small: on the million-entry Linux
    tree, an `open` or watch that loaded one reached its first answer 0.22 s sooner
    (1.00 s against 1.22 s, one probe), and a repeated `--analyze` keeps its savings in
    the content sidecar, which analysis runs still write.
- **Breaking:** `--cache only` is now `--stale-ok` (Python `stale_ok=True`, Rust
  `Delivery::stale_ok`), which answers from the snapshot without touching the tree.
  Leave a snapshot for it with `--cache on`. Rust callers that build a `Delivery` by
  struct literal must now name `stale_ok`, or build it with
  `Delivery::new(cache, cache_path)` or `Delivery::stale_ok(cache_path)`.
- **Breaking:** `--ignored=include|exclude|only` controls population, replacing
  `--exclude-ignored` and `--only-ignored`. Exclusion prunes safely ignored subtrees and
  skips their content analysis; only analyzes ignored bodies.
- Tree output defaults to depth 5 and a 1% share of the selected root, with significant
  file leaves. `--breadth` bounds children; `--limit` bounds rows per section.
- Code analysis defaults to a source-line overview with language and population totals,
  coverage, and metric sorting.
  The code table aligns per-language counts and a bold TOTAL row; display limits
  preserve complete totals.
  Correct multiline literals, heredocs, Rust lifetimes, and JavaScript regex handling;
  invalidate prior code-analysis records.
- Human output uses consistent names, primary totals, and gray parenthetical details.
  A code overview row’s parenthetical names only its gitignored share, and any share
  whose ignore status is unknown, never the non-ignored remainder.
  Performance includes ignore-file and rule counts plus total files/s and represented
  GiB/s.
- **Breaking:** `--workers` sets content-analysis concurrency (zero selects available
  parallelism), replacing `--analysis-workers`.
- **Breaking:** Cache data uses `<key>.metadata.bin` and `<key>.analysis.bin`. macOS and
  Linux default to `~/.cache/fdu`, so the macOS default moved from
  `~/Library/Caches/fdu`; `--cache-dir` and `FDU_CACHE_DIR` select an exact destination.
- **Breaking:** Report schema is `fdu.report/10`; cache status is `fdu.cache/3`. Python
  exposes matching population, code overview, display limits, and cache destination
  controls.
- A report with two or more unfiltered metric views (`types`, `families`, `languages`,
  `documents`) resolves each regular file’s content record and path classification once
  and feeds every view from one pass, instead of once per view (H153). Output is
  unchanged; an exact oracle compares the combined result with separately built
  single-view reports.
  An exploratory macOS measurement found 100 four-view report constructions about 2.5
  times faster on a 137,085-entry tree
  ([exp-159](docs/project/experiments/exp-159-share-content-metric-resolution-across-views.md)).
  It is not a scan or end-to-end speedup, the default command and single-view reports do
  not take this path, and the change is retained provisionally until a quiet rerun
  settles its inconclusive major-fault gate.
- A one-shot report frees an index of at least 65,536 entries on a detached thread,
  named `fdu-index-release`, after the answer is complete, instead of before returning
  it (H156). On the million-entry Linux tree that release was 95 ms of a 1.39 s
  `--cache off` report, and the default tree job took 3.19% less wall time (95% interval
  1.79% to 4.88% less,
  [exp-160](docs/project/experiments/exp-160-linux-one-shot-index-release-off-the-answer-path-clears-3-on.md)).
  Library callers of `prepare_report` or Python’s `fdu.report` get the answer sooner and
  see the memory return moments after the call rather than before it.
  The release stays inline on Windows, with `FDU_COUNTERS=1`, for smaller indexes, and
  when the thread cannot be started.
- The `fdu` command installed from the Python wheel starts about 44 ms faster:
  `fdu --version` takes 22 ms rather than 65 ms on an Apple silicon Mac.
  The package imports its Python API on first use, so the command, which hands its
  arguments to the native command line, loads only the native module.

### Removed

- **Breaking:** `--cache refresh` and `--cache read-only`, with their Python and Rust
  counterparts. Each retired value is refused with its replacement named.
  `read-only` has no exact replacement: reading a snapshot without ever writing one is
  gone. Under `auto`, a failed snapshot write is reported as a warning, so a read-only
  cache directory still answers; `--cache off` reads nothing.

### Fixed

- A rename no longer makes `--watch` or an opened root reconcile the whole tree.
  The event backends report each side of a rename as its own event, and every one of
  them re-walked the root: on a busy 476k-entry agent-state tree on macOS, where atomic
  temp-file writes rename constantly, that was a full walk every 20 s, 48% of a core,
  and 6.9 GB of snapshot rewrites an hour.
  Each side is now verified as its own path, like a create or a remove: a vanished name
  is removed with its subtree, a present file is updated, and only a directory that
  arrives by rename is relisted, bounded by that directory.
  A rename that changes only case reconciles its parent.
  Kernel event loss, a rename of the root itself, and kqueue renames still reconcile the
  root. The removed root walks also happened to re-read files held open for writing,
  whose writes macOS reports only when they close; on macOS such a file is now current
  as of its last close.

### Upgrading from 0.1.0

- **Command lines.** Replace `--cache only` with `--stale-ok`, `--cache refresh` with
  `--cache on`, and drop `--cache read-only` (see Removed); fdu refuses each retired
  value and names its replacement.
  Replace `--exclude-ignored` with `--ignored=exclude`, `--only-ignored` with
  `--ignored=only`, and `--analysis-workers N` with `--workers N`. These three are
  refused as unknown arguments with exit status 2, and the parser’s suggestion does not
  name the replacement: for `--exclude-ignored` it suggests `--exclude`, a different
  option. A script that relied on a one-shot report to leave a snapshot, for a later
  `--stale-ok` read or a warm `open` or `--watch`, adds `--cache on` to that report.
- **Machine output.** A consumer pinned to `fdu.report/7` moves to `fdu.report/10`, and
  one pinned to `fdu.cache/2` moves to `fdu.cache/3`; `fdu.stream/2` is unchanged.
  [The machine-output reference](docs/machine-output.md) describes the current shapes.
- **Cache files.** 0.2.0 neither reads nor removes the files 0.1.0 wrote.
  Each cached tree’s first 0.2.0 run walks it, as after every upgrade, because the
  engine fingerprint mixes in the crate version.
  On macOS without `XDG_CACHE_HOME`, 0.1.0 wrote to `~/Library/Caches/fdu`, which 0.2.0
  never looks at: delete that directory.
  Elsewhere the old files share 0.2.0’s directory under their old names, `<key>.fdu` and
  `<key>.content`; `fdu --cache-status=all` lists them as unrecognized, and
  `fdu --cache-clear=all` leaves them in place.
  Delete them by hand, or run 0.1.0’s `fdu --cache-clear=all` before upgrading.
- **Rust.** `CachePolicy` is `Auto`, `On`, `Off`: `Only` becomes `Delivery::stale_ok`,
  `Refresh` becomes `On`, and `ReadOnly` is gone.
  `CachePolicy::writes` is replaced by `Plan::persists`. A `Delivery` built by struct
  literal must name `stale_ok`, or use `Delivery::new` or `Delivery::stale_ok`.
- **Python.** `CachePolicy.ONLY` becomes `stale_ok=True` on `fdu.report` and `fdu.open`,
  `CachePolicy.REFRESH` becomes `CachePolicy.ON`, and `CachePolicy.READ_ONLY` is gone.

## [0.1.0] - 2026-09-25

The first release. fdu walks a directory tree once and answers, for every directory at
once, how big it is, how many files it holds, what changed most recently, and what kinds
of files it contains.
It caches that index between runs and can keep it live.
The same engine ships three ways: the `fdu` command line, the `fdu` Python package, and
the `fdu-core` Rust crate, which the `fdu` crate re-exports.
The GitHub release text is
[docs/project/release-notes/0.1.0.md](docs/project/release-notes/0.1.0.md).

### Added

- **Request model.** The command line, the Python package, and the Rust library share
  one typed `Request` (`Basis`, `Query`, `now`), one `Delivery`, the axis grammars, and
  `Request::DEFAULTS`. Allocated size is the default everywhere, including
  `SizeMetric::default` and an opened selection that names no metric.
  A refused request is a usage error: exit status 2 on the command line,
  `InvalidArgumentError` (a `ValueError`) in Python.
  `Query.axes` is `&'static AxisNames`, so a refusal names flags or fields in the
  caller’s vocabulary.
- **Command line.** `fdu PATH` prints a size-sorted tree two levels deep with ten rows
  per directory: the default `list` view in `tree` format.
  Bare `fdu` prints help and scans nothing.
  Sizes are allocated bytes unless `--size apparent` asks for file lengths.
  - Every option belongs to one axis: scope (`PATH`, `--scan-depth`,
    `--one-filesystem`), content (`--analyze`), selection (`--include`, `--exclude`,
    `--min-size`, `--modified-since`, `--modified-before`, `--kind`, `--depth`,
    `--limit`, `--sort`, `--reverse`, `--size`), view, format, and mode (`--cache`,
    `--watch`, `--analysis-workers`). `--depth` and `--limit` bound only what is
    rendered; `--scan-depth` bounds what is scanned.
  - `--view` takes `list`, `summary`, `tree`, `families`, `types`, `extensions`,
    `languages`, `documents`, `largest`, `recent`, `files`, or `full`. Several views in
    one run share one walk.
    `list`, the default when nothing is analyzed, is every matching entry: text draws it
    as the directory tree, and JSON, JSON Lines, and YAML give it as flat rows.
    `tree` is the directory hierarchy, in machine formats too.
    `largest` and `recent` are the 20 largest and most recently modified regular files;
    `files` lists every matching entry in name order; `full` is every view but `list`
    and `files`.
  - Directories are selected like files.
    `--kind dir --include node_modules --modified-before 30d` finds stale build and
    environment directories: a directory’s size is the eligible regular-file bytes below
    it, and its modification time is the newest on it or any eligible descendant,
    directories and symbolic links included.
    Size and modification bounds test that subtree rather than the directory inode, so
    without `--kind` a time bound also matches every directory with activity in range.
    Exclusions win throughout a subtree, nested matching directories are each listed,
    and aggregate totals count covered contents once.
  - `--format text|tree|paths|long|json|jsonl|yaml`, with `--tree` and `--long` as
    shorthands, and color decided by `--color auto|always|never`, `NO_COLOR`, and
    `FORCE_COLOR`. `tree` is the bounded directory tree; `paths` prints every matching
    path, one per line; `long` adds each one’s size and signed modification age,
    measured against one instant for the whole report.
    A flat `list` is complete and size-ranked unless `--limit` or `--sort` says
    otherwise. `tree` applies to the `list`, `files`, and `tree` views, and `paths` and
    `long` to those and to `largest` and `recent`; grouped and mixed views, and `full`,
    use `text` or a machine format.
    Results go to stdout, warnings and errors to stderr, and a one-shot report in `text`
    or `tree` format ends with a gray performance line.
  - A run at an interactive terminal that takes longer than half a second shows one
    progress line on stderr: the root, the phase (`Loading`, `Scanning`, `Revalidating`,
    `Indexing`, `Analyzing`, `Saving`, `Summarizing`), the counts so far in
    right-aligned columns, and elapsed time, erased before any output.
    Its bytes, like the performance line’s, are measured as the answer’s are: allocated
    unless `--size apparent`. It is never drawn when stderr is not a terminal, `TERM` is
    `dumb` (or unset, except on Windows), or `CI` is set to a non-empty value.
    `--progress=auto`, the default, also skips JSON, JSON Lines, and YAML;
    `--progress=always` draws it for those too, and `--progress=never` turns it off.
    Ctrl-C while it is drawn erases it, prints `fdu: interrupted`, and ends the run as
    an unhandled Ctrl-C would: by `SIGINT` on Unix, with `STATUS_CONTROL_C_EXIT` on
    Windows.
  - Exit status 0 means a complete result, 1 a failed command, and 2 a partial result or
    a usage error. `--allow-partial` accepts a partial result as success.
  - `fdu --docs` prints the usage guide and `fdu --skill` prints a portable agent skill,
    both without a `PATH` and without scanning.
    The skill runs an `fdu` on `PATH` and otherwise `uvx fdu@latest`, names the
    persistent installs (`uv tool install fdu`, `uv tool upgrade fdu`,
    `cargo install --locked fdu`), and states the build that wrote it, asking to be
    re-installed when `fdu --version` differs.
  - `fdu --install-skill` writes the skill to `.agents/skills/fdu/SKILL.md` and
    `.claude/skills/fdu/SKILL.md` under the git root of the current directory, or the
    current directory outside a repository; `--agent-base DIR` writes
    `DIR/skills/fdu/SKILL.md` instead, for one agent’s user scope.
    It reports each file as installed, updated, or unchanged, and writes through a
    staged file and a rename.
    It replaces only files carrying its generated-by marker, and refuses a `SKILL.md`
    written by hand with exit status 2 before writing anything.
- **Machine output.** Every report uses `fdu.report/7`, watch changes use
  `fdu.stream/2`, and `--cache-status` uses the separate `fdu.cache/2` document.
  Reports carry the effective `request`, structural `status`, and per-tier `provenance`.
  `status.errors` retains bounded structured details and `status.errors_omitted` counts
  the remaining failures.
  Each requested analyzer has its own coverage counts; metrics from unrequested
  analyzers stay absent.
  JSON, JSON Lines, YAML, and Python models share the answer shape, including lossless
  platform-tagged identities for paths that are not valid Unicode.
  A field change bumps the schema version.
  - Without `--view` or `--analyze`, a machine-format report is the `list` view: a
    `files` array holding every matching entry, unless `--limit` bounds it.
    `--view tree` gives the directory hierarchy instead.
  - A list row carries `path`, `kind`, `bytes`, `allocated`, a directory’s descendant
    `files` and `dirs`, `complete`, `mtime_ns`, `ignored`, and a signed `age_ns`
    measured against the report’s `age_reference_ns`. A directory whose subtree was not
    listed in full, at a `--scan-depth` boundary or where the scan failed inside it, has
    `complete: false`, lower-bound sizes and counts, and a null age, and matches no
    modification bound.
- **Content analysis**, opt-in with `--analyze`, which takes `lines`, `code`, `words`, a
  comma-separated set of them, `none`, or `all`.
  - `lines` counts physical, blank, and nonblank lines and raw words; `code` adds
    `code-sloc-v1` code, comment, and blank lines for Rust, Python, JavaScript,
    TypeScript, Go, Java, C, C++, C#, Ruby, PHP, Swift, Kotlin, shell, and SQL; `words`
    adds normalized words, paragraphs, and derived pages, and reader-visible words for
    Markdown.
  - Binary files, unsupported encodings, invalid UTF-8, and code without a shipped SLOC
    analyzer are reported as coverage and do not make a run partial; an I/O failure or a
    file that changes while it is read does.
  - Classification stays path-only for exact filenames and known extensions.
    Only unresolved paths and `.h` files receive bounded probes for shebangs, modelines,
    binary signatures, and generated-file markers, and every metric row reports how its
    files were detected and with what confidence.
  - A content sidecar keyed by the analyzer set keeps results between runs, so an
    unchanged file is not reopened; it answers only the analyzer set that wrote it.
  - `--view` never turns on an analyzer, and a view that displays none of what was read
    says so.
- **Cache.** By default a report or open saves a snapshot of its index under the user
  cache directory: `$XDG_CACHE_HOME/fdu` when that is set, otherwise
  `~/Library/Caches/fdu` on macOS, `~/.cache/fdu` on other Unix systems, and
  `%LOCALAPPDATA%\fdu` on Windows.
  - `--cache auto|refresh|read-only|only|off` chooses how a run uses it, and
    `--cache-status[=root|all]` and `--cache-clear[=root|all]` inspect and remove
    snapshots without scanning.
  - A snapshot serves only the scan scope that wrote it, and a corrupt, truncated, or
    unrecognized file is treated as absent.
    Unix snapshots are created owner-only (`0600`).
  - Cache status reports every file in the cache directory with a `state`: `current`,
    `stale` for a snapshot another fdu version or format wrote or a header this build
    cannot read, `leftover` for one of fdu’s own files left by an interrupted write,
    `unrecognized` for a file that is not fdu’s, and `absent` for a root with no
    snapshot. A stale row names why (`older_format`, `newer_format`, `other_engine`,
    `unreadable`) and a leftover row what it is.
  - `--cache-clear` and `--cache-clear=all` remove stale snapshots as well as current
    ones, so an upgrade’s invalidated snapshots are reclaimed rather than deleted by
    hand, and `--cache-clear=all` also reclaims fdu’s own leftovers: a staging file a
    killed writer never renamed, once it is older than the age its reaper uses, and a
    content sidecar whose snapshot is gone.
    A file is removed only if its name and its magic both say it is fdu’s; a symbolic
    link or a directory is never followed or removed, and an unrecognized file is always
    left in place and reported.
  - An unfiltered `--no-gitignore --view summary` is the one composition that retains no
    index and writes no snapshot.
    Reading `.gitignore`, which is the default, needs the index to classify entries, so
    an unfiltered `--view summary` retains it and saves a snapshot like any other
    report.
  - Cache-only content restore avoids repeated roll-up, candidate, classification, and
    path work, streams records into the retained index, and repeated unfiltered metric
    views share one entry traversal.
    Individual development comparisons on exploratory, uncontrolled, warm-steady M1
    Pro/APFS runs measured roughly 4% to 13% lower wall time for cache-only restore
    changes and 10% lower peak RSS from streamed restore.
    A separate workload that included setup plus 100 four-view reports measured 19%
    lower wall time. These results are not additive and do not measure an ordinary
    one-shot command or Linux; the
    [performance evidence](docs/project/reports/report-2026-08-20-fdu-performance-evidence.md)
    preserves each workload and interval.
- **Watch.** `fdu --watch` repeats the same query as the tree changes.
  Aggregate views repaint at most every `--interval`, which takes the age grammar,
  including `200ms`; the 2-second default is the engine’s
  `WatchDelivery::DEFAULT_INTERVAL`, which Python `WatchOptions` uses too.
  `--view files --format jsonl` emits one `fdu.stream/2` record per change.
  Events are verified by stat, and a backend overflow or rescan request becomes a
  reconcile of the affected subtree rather than a dropped event.
  An upsert carries `ignored`, and so does a removal a rule edit caused; an ordinary
  removal, an invalidation, and every record of a run that read no rules omit it.
  A watch is metadata-only on every surface: the command line refuses `--analyze` with
  `--watch`, and a Rust `Session` or Python `Index.watch()` refuses an index opened with
  content analysis, as `Error::UnsupportedScanConfig` or `InvalidArgumentError`. The
  request model also refuses a narrowed scan scope and cache-only, so a library or
  Python caller cannot ask for what the command line refuses.
- **`.gitignore` roll-ups**, read by default on every surface.
  An index keeps ignored and unignored roll-ups for every directory beside the totals,
  and every report says how much of each size the tree’s own rules ignore.
  - Every `.gitignore` inside the scanned root governs its own directory and everything
    below it, and deeper files take precedence.
    Negation, anchored and directory-only patterns, `**`, and git’s bracket expressions
    follow git, pinned against verdicts recorded from `git check-ignore`. Matching is
    byte-exact and case-sensitive on every platform.
  - A watch or refresh that sees a `.gitignore` change re-reads its rules.
  - `fdu PATH`, `fdu --watch`, `fdu.report`, `fdu.open`, `fdu.scan`, `fdu_core::open`,
    `prepare_report`, and opened roots all observe control state.
    `--no-gitignore` on the command line, and `read_controls` off on Rust `ScanConfig`
    or Python `ScanOptions`, reads no rules for one request and is a snapshot scope of
    its own.
  - An index that did not observe control state says so rather than guessing:
    `Index::is_ignored`, `controls`, and the partition accessors return
    `Error::ControlStateNotObserved` instead of calling every entry unignored, and a row
    from such a run carries `null` rather than “nothing ignored”.
  - Text summary, tree, and extension rows end with the ignored part of their size, as
    `(128 B ignored)`, and leave it off a row with nothing ignored.
    The performance line counts the rule files read, as `ignore rules 1 file`, or says
    `no ignore rules`.
  - In machine formats summary and tree rows carry an `ignored` object (`files`, `dirs`,
    `bytes`, `allocated`), extension rows one without `dirs` (`files`, `bytes`,
    `allocated`), and file rows an `ignored` flag; each is `null` where no rule was
    read.
  - `--exclude-ignored` and `--only-ignored`, `Selection::ignored` in Rust and
    `Selection(ignored=...)` in Python, report one side; sizes, ordering, and
    `--min-size` follow the entries shown.
    Either filter over a run that read no rules is refused, not answered with an empty
    report: a usage error on the command line, `InvalidArgumentError` in Python, and
    `Error::ControlStateNotObserved` from `prepare_report` and a watch session.
  - A `--watch` stream maintains the entry set its selection names, so a rule edit that
    moves an entry into `--exclude-ignored` or `--only-ignored` streams the upsert that
    draws it and one that moves it out streams the removal, even though nothing about
    the file changed on disk.
  - A `.gitignore` that cannot be read makes the result partial, exit status 2 unless
    `--allow-partial`.
  - **Two independent limits bound the rules an index retains**, each a size or
    unbounded, and each liftable without moving the other.
    `--gitignore-budget SIZE|all` bounds the retained control state, 4 MiB by default;
    `--gitignore-line-limit SIZE|all` bounds one pattern, 16 KiB by default.
    They are `ControlLimits { budget, line_limit }` on `ScanConfig::control_limits` and
    `OpenOptions::control_limits`, and `control_budget` and `control_line_limit` on
    Python `ScanOptions` and `OpenedOptions`. Both are part of the snapshot scope.
  - A `.gitignore` past either limit is refused rather than ending the scan: its rules
    do not apply, every size stays exact, and the result stays complete with exit status
    0\. An opened root completes the directory and keeps watching, and a watch keeps
    applying events. Identical `.gitignore` contents are stored and charged once, so a
    tree of package checkouts spends a fraction of the budget it otherwise would.
  - A refusal is reported, not silent.
    Reports carry `ignore_rules` in every machine format: `null` when the run read no
    rules at all, otherwise `limits` (`budget` and `line_limit`, each bytes or `null`),
    the `applied` and `refused` counts, and `refusals`, each with a `path` and a
    `reason` naming the limit that fired.
    A text note names the refused files’ directories and the flag that lifts each limit
    that fired. `Index::control_coverage` and `ReadDiagnostics::controls` carry the same,
    Python mirrors both, and `EffectiveChange::ControlRefusalUpdated` reports a refusal
    recorded or lifted.
- **Python package.** `import fdu` gives typed, immutable options, reports, roll-ups,
  provenance, cache values, and change feeds.
  - `fdu.report` answers one query while retaining the least state it needs; `fdu.open`
    and `fdu.scan` return an `Index` with `total`, `rollup`, `children`, `provenance`,
    `report`, `refresh`, `since`, and `watch`.
  - Under the default `auto` cache policy, `Index.refresh()` saves the refreshed
    metadata and content, and iterating `Index.watch()` saves verified changes.
    A save that fails during a watch issues a Python warning rather than ending the
    feed.
  - `Report.as_dict()` returns the command line’s JSON. A row’s `ignored` is an
    `IgnoredTally` on `SummaryRow` and `TreeNode`, an `ExtensionTally` on
    `ExtensionRow`, and a `bool` on `FileRow`, each `None` where no rule was read.
    `Status.ignore_rules` reports the limits, what was applied, and what was refused.
  - `Query.format` chooses `Format.TREE`, `PATHS`, or `LONG` before reading, and
    `Report.render()` serializes a report as the command line does.
    Rendering a folded tree as a flat list, or a flat list as a tree, raises
    `InvalidArgumentError`; request another report from the index instead.
    A default `Query` keeps the directory tree, so its `as_dict()` carries a `tree`; set
    `Query.format` to `Format.JSON` for the flat rows `fdu PATH --format json` prints.
  - `cache_path`, `cache_status`, `list_caches`, `clear_cache`, and `clear_all_caches`
    manage snapshots. A `CacheStatus` carries `state`, with `stale_reason`,
    `format_version`, and `leftover_kind` where they apply.
    `clear_cache` returns whether it removed a snapshot, and `clear_all_caches` returns
    a `ClearSummary` counting the snapshots it removed and the leftovers it reclaimed.
  - Native calls are bulk, and open, scan, and refresh release the GIL. A failure that
    stops an operation raises an `FduError` subclass, and one that makes a scan partial
    is reported on `Status`.
  - The wheel installs an `fdu` console script that runs the native command line,
    `--install-skill` and `--progress` included.
    The script restores `SIGINT` to the default disposition before entering the native
    CLI, so Ctrl-C interrupts `--watch` the way it does a `cargo install` binary.
- **Opened roots for interactive clients.** `OpenedIndex::open` in Rust, and
  `fdu.opened.OpenedIndex.open` in Python, return while discovery continues.
  - `read()` answers several projections (`Lookup`, `RollUp`, `Tree`, `Flat`,
    `Aggregate`, `Report`, `Continue`, `Diagnostics`) from one engine version, with
    bounded pages and opaque continuations.
    One projection can be refused, as `ProjectionResult::Refused` or Python
    `RefusedResult`, while the others answer.
  - `changes()` resumes an exact change journal from a cursor.
    `journal_capacity_bytes` bounds it, 8 MiB by default and at least 64 KiB, and a
    consumer that falls further behind receives a reset outcome and re-reads.
  - `refresh()` verifies named paths, `prioritize()` steers discovery, observation keeps
    the root live, and `close()` joins every worker.
    A worker panic surfaces as `Error::OpenedWorkerPanicked` in Rust and as
    `OpenedIndexError` in Python.
  - Selection inside a read matches the portable path, in which `%` is written `%25` and
    a byte that is not UTF-8 is percent-escaped, so `100%.txt` is matched as
    `100%25.txt`. The `portable_path` a `Lookup`, `Tree`, or `Flat` row carries passes
    back as a filter unchanged.
    A `Report` projection’s rows carry only the native path, so a name containing `%` or
    a byte that is not UTF-8, taken from one, does not.
  - Options cover hidden-name pruning with an allow list, special-file exclusion, a file
    budget, and a custom file-type registry (File Rollup registry schema 3 or 4).
- **Rust library.** `fdu-core` is the engine, and `fdu` re-exports it alongside the
  command line.
  - `open` takes a `Basis`, what to scan and read, and a `Delivery`, how to carry it
    out: cache policy and location, partial-answer acceptance, workers, and traversal
    scheduling. `plan` validates a request and delivery for one route into a `Plan`,
    which fixes how much state the run retains, whether it loads a snapshot, and whether
    it verifies the filesystem.
  - `open` returns an `Index` whose per-directory roll-ups come from pre-computed state,
    and `prepare_report` answers one report without retaining an index.
  - A `Progress` handle passed to `prepare_report_with_progress` or
    `Session::start_with_progress` observes the phases and counts the command line’s
    progress line draws.
  - `report_format::render` returns `Result<String>`, refusing a conversion between a
    folded tree and a flat list that the report cannot answer.
  - Producers submit verified observations, and the index commits exact, clocked change
    batches that `Index::since` reads.
  - `watch` is the only build feature: off by default in `fdu-core`, on by default in
    `fdu`. `.gitignore` handling is always compiled in.
  - The minimum supported Rust version is 1.85.
  - Published `fdu-core` requirements are caret ranges of the reviewed minimum.
    `Cargo.lock` still pins exact versions for this workspace and for
    `cargo install --locked`.
- **Packaging.** The `fdu-core` and `fdu` crates; the `fdu` Python source distribution;
  and one CPython 3.12+ `abi3` wheel for each of Linux x86-64 and arm64 (manylinux2014,
  glibc 2.17), macOS x86-64 and arm64 (macOS 11), and Windows x86-64. Wheels carry type
  information, license text, and a CycloneDX SBOM.

### Upgrading from a pre-release build

This applies only to anyone who ran fdu built from a development checkout.

- **A cached tree can scan cold once.** A snapshot serves only the engine and scope that
  wrote it. The engine fingerprint mixes the crate version, the snapshot format (now
  version 5), and the versions of the classification rules and of the per-entry facts
  revalidation checks; the scope adds the type-rule and `.gitignore` settings.
  Development builds already carried version `0.1.0`, but the per-entry facts version
  was raised on every platform, not only Windows, when Windows validation gained change
  time and file identity.
  A snapshot from any development build without that change (anything built from `main`
  before pull request #117 merged on 2026-09-23) therefore does not serve 0.1.0,
  whatever its format, and `--cache-status` lists it as `stale`, with `older_format` or
  `other_engine` as the reason.
  Nor is a snapshot written under other type rules or `.gitignore` limits, or one that
  read no `.gitignore`, for a run that reads it.
  That tree’s first run scans cold and replaces the snapshot when the run saves one.
  The content sidecar, now format 7, carries the same engine fingerprint, so the first
  analyzed run on such a tree reads every file again.
  The crate version moves at every release, so each later upgrade costs one cold run per
  cached tree.
- **`fdu --cache-clear=all` reclaims the rest.** A root that is never scanned again
  keeps a file this build cannot read, and clearing now takes it: `--cache-clear` and
  `--cache-clear=all` remove stale snapshots as well as current ones.
  `fdu --cache-status=all` lists each one as `stale` with the reason first, so you can
  see what a clear would take before running it.
  Files that are not fdu’s are never removed, and are reported as left in place.
- **The `gitignore` build feature is gone.** A dependency declaring
  `features = ["gitignore"]` fails to resolve; remove it.
  `fdu`’s default build features are `["watch"]`.
- **Update names a development build used.** Flags, report schema versions, and Rust and
  Python interfaces were renamed before this release, and `### Added` gives each under
  its released name. A consumer pinned to a development build’s `fdu.report` version
  moves to `fdu.report/7`, and a script that read the directory tree from a machine
  format without `--view` adds `--view tree`, because the default there is the `list`
  view. Rust callers open with a `Basis` and a `Delivery`, and handle the `Result` that
  `report_format::render` returns.

### Compatibility

0.1.x may add fields and variants to public Rust types such as `ReadProjection`,
`ProjectionResult`, `ProjectionRefusal`, `LimitedProjection`, `IssueKind`,
`ImpactDomain`, `Error`, `ReportRequest`, `TreePage`, `ReadResponse`, `RollUp`,
`Provenance`, `StateTransition`, `ReportSource`, `Attrs`, `Query`, `Basis`, `Delivery`,
`WatchDelivery`, `Route`, `ProgressPhase`, `ProgressSnapshot`, and `FileRow`. Those
additions are breaking under Cargo’s semver rules for exhaustive types; they land in 0.2
rather than behind `#[non_exhaustive]` on 0.1.0.

### Known limitations

- **Memory.** fdu builds an exact index that later questions reuse, and every report but
  an unfiltered `--no-gitignore --view summary` retains it, so peak memory grows with
  the entries retained.
  [The 2026-09-16 tool comparison](docs/project/reports/report-2026-09-16-fdu-live-tool-comparison.md),
  run on the release candidate over a generated 1,000,001-entry tree, measured fdu’s
  depth-one tree report, with its cache off, near 285 MiB of peak RSS, against 29 MiB
  for dumac, 21 MiB for dua, and 641 MiB for dust; each tool was invoked under a
  comparison contract that returned only a total.
  `--no-gitignore --view summary` retains no index: on that tree it took 4.876 s at 15.0
  MiB, against 4.942 s at 285.7 MiB for the default `--view summary`, with identical
  totals. The default summary retains the index because classifying entries against
  `.gitignore` needs it.
  On a 328k-file checkout with many `.gitignore` files, four runs of the same command
  peaked at 68, 68, 101 and 128 MiB, against 12 to 14 MiB without the index.
  The cost is the index’s, so it follows the entries retained and how the allocator grew
  on that run, and is a range rather than a fixed multiple.
- **Links.** A symbolic link is listed as an entry but never followed, and adds nothing
  to a directory’s totals; no command-line option follows links, and a `ScanConfig` or
  `OpenOptions` with `follow_symlinks` set is refused.
  A file with several hard links is counted once for each path, where `du` counts it
  once.
- **Cache retention.** Nothing prunes snapshots of roots that are never scanned again,
  or bounds the cache directory’s size.
  `--cache-clear` takes a root or the whole directory, so there is no way to clear only
  the stale snapshots an upgrade left; and because a snapshot in a *newer* format is
  stale to an older build in exactly the way an older one is, running an older build’s
  `--cache-clear=all` removes a newer build’s snapshots.
  Status names every file and its state before anything is removed.
- **Cache scope.** A snapshot that observed `.gitignore` can serve a request with
  `--no-gitignore` by omitting control state.
  A request that needs rules cannot use a snapshot that never observed them.
  Projected reads preserve the stronger snapshot.
  Changing either `.gitignore` limit invalidates a snapshot that observed controls.
- **Content analysis** is one-shot on every surface: the command line refuses
  `--analyze` with `--watch`, a Rust `Session` and Python `Index.watch()` refuse an
  index opened with analysis, and a refresh reanalyzes after reconciling.
  SLOC covers 15 languages, with no embedded-language or syntax-tree metrics.
  Sidecars and coverage are scoped to the analyzer set, so a request for analyzers the
  stored set lacks reads the files again.
- **Analysis memory.** Unknown-type detection uses a bounded prefix.
  Code analysis retains its longest logical line, and Markdown word analysis retains the
  whole input and parser state.
  Extremely long lines or large Markdown files can exhaust memory; these analyzers do
  not truncate input or silently skip it by size.
- **`.gitignore` fidelity.** `.git/info/exclude`, `core.excludesFile`, and `.gitignore`
  files above the scanned root are not read, and a nested repository is not a boundary.
- **`.gitignore` budget.** A `.gitignore` inside a directory an ancestor’s rules already
  ignore is still read and charged against the budget, which git never does.
  Classification stays right, because an ignored parent settles its descendants, but a
  tree whose ignored directories hold most of its rule files can reach the 4 MiB default
  and see refusals for rules that could not have changed a verdict.
  `--gitignore-budget` lifts it.
- **Ignored shares** appear in summary, tree, extension, and file rows only; `types`,
  `families`, `languages`, and `documents` rows do not carry one yet, though
  `--exclude-ignored` and `--only-ignored` do filter those views.
- **Watch backends.** A watch uses the platform’s native event backend on every
  filesystem, with no polling fallback for network filesystems that do not deliver
  events.
- **A watched row’s ignored bit.** Under `--exclude-ignored` or `--only-ignored` a
  stream keeps its entry set exact across rule edits.
  Under the default selection it keeps membership live but does not restate a row’s
  `ignored` bit after a rule edit, so re-read a listing when the bit itself matters.
- **Opened roots.** A `Tree` page can exceed its `max_work` by the width of one
  directory level. The opened-root types (`OpenedIndex` and its `ReadProjection`
  projections, `TreePage`, `ReadResponse`, and the `fdu.opened` types that mirror them)
  are expected to change in 0.2, as the `0.x` rule allows.
- **Roll-up metrics** are a fixed set; there is no interface for custom per-directory
  reducers.
- **JSON integers.** Fingerprints, option hashes, and nanosecond timestamps are JSON
  numbers. Values above 2^53 lose precision in JavaScript `JSON.parse` and any other IEEE
  754 binary64 consumer.
  Read them as strings, or use a parser that preserves integers, if exact identity
  matters.
- **Performance evidence** comes mainly from an M1 Pro MacBook with a local APFS SSD.
  Linux measurements are from virtualized hosts, Windows has none, and CI checks
  behavior rather than timing.
- **Platform coverage.** Linux arm64 wheels are cross-built and inspected, not executed,
  before release. There is no wheel for musl Linux or Windows arm64; those systems build
  from the source distribution with Rust 1.85 or newer.
- **Free-threaded CPython** (such as `3.14t`) is not supported.
  It cannot install the `abi3` wheels, and an installer there falls back to building the
  source distribution; if uv selects a free-threaded interpreter, pass `--python 3.14`
  or `--python 3.12`.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
