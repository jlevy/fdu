# fdu Engine Architecture

## Overview

This document defines how `fdu-core` turns filesystem observations into coherent,
queryable directory inventory.
It covers the engine’s retained state, mutation boundary, serving lifecycles, trust
model, bounded reads, persistence, observation, and shutdown.

The engine has one fact model and two additive serving lifecycles:

- a detached lifecycle for blocking opens, one-shot reports, snapshots, and callers that
  own an `Index` value;
- an opened lifecycle for progressive discovery, repeated reads, change polling,
  explicit refresh, scheduling hints, optional observation, and joined shutdown.

Opened roots are therefore one part of the engine architecture, not a parallel
subsystem.
Both lifecycles use the same entry facts, reducer semantics, query vocabulary,
and public mutation contract.
Private construction of an unpublished baseline need not materialize a change stream.
A streaming feature that needs a second authoritative inventory or query algebra is
misplaced.

This is the durable authority for engine structure and behavior.
[The design principles](fdu-design-principles.md) own the reasons and non-negotiable
rules; [the surface architecture](fdu-surface-architecture.md) owns Rust-package,
command-line, Python, and client-adapter boundaries.
Dated plans and reports record sequencing, prototype reuse, and implementation history.
They do not redefine the architecture.

## Goals and Non-Goals

### Goals

- Keep one authoritative representation of filesystem facts and derived roll-ups.
- Make every observable transition exact, atomic, ordered, and explainable.
- Support complete one-shot answers and useful progressive answers without changing
  their meaning.
- Make every limit, uncertainty, stale value, recovery boundary, and shutdown outcome
  explicit.
- Give embedded clients bounded synchronous operations without imposing an async
  runtime, transport, or application vocabulary on the engine.
- Keep observation removable, keep content analysis and persistence dormant until
  requested, and perform no control-file read for a request that turns `read_controls`
  off.
- Make a complete causal behavior session recordable from production values, so a small
  transparent-box golden corpus can exercise the orchestration end to end.

### Non-Goals

- Owning command-line presentation, Python event-loop policy, HTTP, SSE, browser state,
  or application caches.
- Defining application-specific query names when they can be composed from fdu-native
  projections.
- Adding a network protocol, portable signed continuation format, generic tag algebra,
  or reducer plug-in framework without a demonstrated second use.
- Treating a resource budget as semantic scope or a partial answer as complete.
- Mixing cached and newly verified facts in one progressive answer until trust can be
  represented and composed without ambiguity.
- Recording implementation phases, branch history, or PR-specific compatibility in this
  document.

## System Context

The filesystem and compatible snapshots supply evidence.
Producers verify and normalize that evidence.
The index alone arbitrates observable mutations, updates derived state, and creates
exact commits.
Private baseline construction establishes the same facts and derived state
before publishing an index, without constructing unobservable history.
Serving lifecycles decide how long to retain that state; query and formatting layers
only read it.

~~~text
filesystem --------------------+
                               |
snapshot ---- load/validate ---+--> verified producers
                                      |
                                      v
                             Index + reducers
                                      |
                           baseline or atomic Commit
                                      |
                     +----------------+----------------+
                     |                                 |
                     v                                 v
          detached / one-shot lifecycle       opened / live lifecycle
          prepared Index or Report            OpenedIndex + shared state
                     |                                 |
                     +----------------+----------------+
                                      |
                                      v
                         pure queries and projections
                                      |
                                      v
                        Rust, CLI, Python, applications
~~~

The command line and Python package are sibling consumers.
Neither is an internal stage of the engine, and an application adapter never becomes a
second source of filesystem truth.

## Design

### Architectural Commitments

#### One Fact Model Serves Every Lifecycle

`Index` is the authoritative in-memory representation of retained filesystem facts,
control state, classification, directory completeness, and roll-ups.
Snapshot reconciliation, explicit refresh, and optional observer-backed updates submit
evidence to the same mutation boundary.
Detached cold scans may use a private builder that shares admission, classification, and
reducer rules and returns an ordinary `Index`. Subsequent public mutations use the exact
reducer without a separate engine or a caller-asserted trust flag.

One-shot execution retains less state only when the request proves it needs less, with
no content analysis, under a delivery that neither answers from the snapshot
(`stale_ok`) nor asks to keep one (`CachePolicy::On`). One unfiltered summary retains no
index (`RetainedState::Summary`); when it reads `.gitignore`, it keeps only the control
table and the directories that head an ignored subtree, which is enough to classify each
entry as it counts it.
An unfiltered tree with a positive share threshold builds a folded index: every
directory, but only the files large enough to be shown as rows, the rest counted in
their directory’s roll-ups and in a folded tally its share omission reads
(`RetainedState::Tree`). The planner reports from a folded index and frees it; it is
never returned, persisted, or mutated.
Each derived-report optimization must produce the same `Report` contract; it is not a
second engine or a user-selectable fast mode.
Neither writes a snapshot, so a later `stale_ok` read finds none.

Persistence is the plan’s decision too (`Plan::persists`). Under `CachePolicy::Auto` a
one-shot metadata report writes nothing, since no later one-shot report reads it;
content analysis, retained sessions, watches, and refreshes write, because a later
reader exists.

#### Retained State Changes Cost, Never Answers

Retained and cached state exists to make answers cheaper.
It lives in stores (the index a lifecycle keeps, the metadata snapshot, and the content
sidecar), each holding one or more tiers: the unit whose identity decides which requests
it may answer, namely entries and roll-ups, `.gitignore` control state, and content
records. The summary-reducer path is neither: it retains nothing.
Under
[Caching Improves Performance, Never Semantics](fdu-design-principles.md#caching-improves-performance-never-semantics),
a cache hit, miss, eviction, cache policy, or execution path may change how fast an
answer arrives and what its provenance fields report, never what the answer says.
The path-independence harness compares request, status, and answer content across
histories and public routes.
Per-tier provenance describes how the answer was obtained;
[the cache design](../guides/cache-design.md) specifies policy and persistence.

#### One Opened Root Has One Authority

`OpenedIndex` is the public authority for one opened root.
Its clones refer to one private shared state containing the index, logical version,
lifecycle, coverage, journal, continuations, discovery frontier, optional observation,
refreshes, and shutdown.
They never clone independently mutable facts while retaining the same session identity,
and a progressive lifecycle never hands authority to a second watch lifecycle.

`close()` closes the shared live state.
The first caller begins cancellation and joined shutdown; concurrent callers wait for
the same terminal result, and every clone immediately observes closing or closed state.
Dropping the last public reference performs joined shutdown as a defensive fallback, but
explicit close is the error-reporting path.
Worker closures hold weak state references or narrower shared state so they cannot keep
the final public handle alive.

#### One Exact Commit Is the Truth Consumers Observe

Every observable fact change and lifecycle transition lands through one atomic commit
path. Constructing an unpublished detached baseline is not an observable transition.
A `Commit` contains its version, exact effective changes, fdu-native impact, resulting
state, and bounded work.

Producers submit verified observations or state transitions.
They do not copy requested operations into a journal, independently advance a clock, or
publish callbacks that reconstruct what changed.
Mutation helpers record the effects they actually applied while facts and reducers move;
impact is derived from those effects.
A no-op does not consume a version or journal slot.

#### Every Answer Is Bounded and Honest

An interactive operation has explicit input, output, and work bounds.
One read returns projections from one coherent engine version and lifecycle state.
A limit that prevents an exact answer returns an explicit capped or lower-bound result;
it never presents partial calculation as exact.

Presence uses three-valued knowledge:

- `present` when the entry is retained
- `absent` only when the relevant directory coverage is complete
- `unknown` when discovery, a resource stop, or an inaccessible boundary prevents an
  absence claim

Trust and coverage are separate.
A complete cached value can be structurally complete but stale; a freshly discovered
partial subtree can be current but incomplete.
Neither axis may be inferred from the other.

#### A Complete Behavior Session Is Inspectable

The engine’s values are complete enough for a client or test recorder to explain one
causal session: options, requests, responses, commits, coherent state, work, recovery,
and shutdown. Tests do not need a parallel mutation log, selected debug counters, or a
second event vocabulary that can drift from public behavior.

If an important effect cannot be explained from operation results, the commit journal,
bounded diagnostics, and a final read, improve those production values first.
Test seams may pause named scheduling boundaries, provide deterministic observer hints,
or trigger named failures.
They control when production behavior runs; they never state filesystem facts, mint
commits, or bypass verification.

#### Optional Mechanisms Remain Removable

The retained index, commit path, explicit refresh, bounded reads, opened lifecycle
state, journal, continuation table, and shutdown use the standard library and build
without native observation.
The `watch` build feature supplies observation hints and their driver, not a second
index or change contract.
The `structure` build feature supplies the built-in pure-Rust code-structure extractors
(Python, JavaScript/JSX, TypeScript/TSX, Rust, and Lean 4) behind `StructureExtractor`
and `StructureRegistry`; leaving it out keeps `fdu-core` dependency-minimal while
preserving the trait and metadata-only `fdu.graph/1` streaming contract.

Ignore handling is a fixed semantic capability, always compiled in.
It adds no dependency, so a compile-time gate would remove only code; what a consumer
may want removed is the control-file reads, and `ScanConfig::read_controls` is the
per-request switch for those.
A compile-time switch as well would give “observes controls” a second meaning that
depends on the build, so the runtime switch is the only one.
Content analysis is opt-in and separately persisted.
Core does not acquire an async runtime, web stack, transport serialization framework, or
token-signing dependency for the live API.

Backend replacement is constrained by facts, queries, scope, and the public causal
contract, not by a particular arena, child container, worker count, or minimum
allocation count.
The command line and language adapters consume these contracts; they do
not choose internal storage or mutation strategies.
Keep implementation choices private until a second backend demonstrates a boundary that
needs an interface.

### Core Models

[Model Every Key Concept Explicitly, in One Place](fdu-design-principles.md#model-every-key-concept-explicitly-in-one-place)
asks that what a request is, and how it is answered, be modeled once rather than
declared imperatively on each path that handles it; the caching commitment above is one
consequence. The table records where each key concept is defined today.
The target models are in
[the explicit core models plan](../specs/active/plan-2026-09-17-fdu-explicit-core-models.md).

| Concept | Covers | Defined today | One explicit model? |
| --- | --- | --- | --- |
| Request | Scope, content axis, selection, views, defaults, validation | `Request { basis: Basis { root, scope, content }, query, now }`, plus a private record of which analyzers the caller named and which views implied the rest, which only refusals read; `RequestSpec`, `RequestError`, `BasisHolder`, and one defaults table (`query/query_request.rs`); `ReportRequest` carries the read half at an opened root; `Roots` and `NamedRoot` name the disjoint roots of one report, validated before any scan, and `RootsRequest` shares one request, `now` included, across them, each root’s a copy rooted at it | Yes. Both surfaces build through `RequestSpec`, `report` and `prepare_report*` take a validated `Request`, every route validates before it reads stored state, and a refusal for missing analysis names the remedy its holder accepts; `prepare_roots_report*` and `report_roots` take one shared request for every root, and `report_roots` one index per root, all of one scope |
| Delivery | Cache policy and location, workers, traversal, batching, partial acceptance, watch | `Delivery`, `Workers`, and `WatchDelivery::DEFAULT_INTERVAL` (`query/query_request.rs`) | Yes. Every route consumes operational choices from delivery; low-level scanner and analyzer configurations are derived executor inputs, outside semantic identity. The cache location is one snapshot file (`cache_path`) or one directory (`cache_dir`), never both, and with neither nothing is cached: every route resolves a directory to its root’s file with `Delivery::for_root`, which names it `default_cache_path_in` that directory. Over several roots only a directory can hold every root’s snapshot, so one file or a watch is refused |
| Execution plan | Which route answers, stored-state admission, verification, writes, and partial acceptance | `Plan`, `Route`, `Load`, `Verify`, `plan`, `Plan::admit`, `Plan::persists`, `Plan::writes`, and `Plan::outcome` (`execution.rs`); `Session::persist_due` owns live throttling | Yes. Executors consume the plan, and the command line and Python share the engine’s persistence policy: `Plan::persists`, derived from cache policy, route, and analysis, authorizes any write, and `Plan::writes` picks the tiers a run owes |
| Stored-state identity | Entry, control, and content tiers and the requests they may serve | `EntryTierIdentity`, `ControlTierIdentity`, `SnapshotIdentity`, `ContentTierIdentity`, `ContentAdmission`, and `ContentProjection` (`stored_state.rs`); `snapshot::load_serving` applies snapshot projection | Yes. Snapshot loading applies the serving relation before returning an index; content reads and restores require admitted identities and records |
| Per-item validity | When a stored entry or record is still current | `Attrs` equality in index upserts; `Fingerprint` checks in content loading, `pending_analysis_candidates`, and `apply_analysis` | Partly. Metadata compares six attributes and content five, each at its own call sites |
| Measured value | What each metric means, and how coverage is decided | The `METRICS` registry and per-unit outcomes in `FileAnalysis`; `ReportMetricValues` and per-unit coverage in `MetricRow`; `document_words` and `pages` in `query_report.rs` | Yes. The registry owns metric names and units, each requested unit records its own outcome, and absent units stay absent from reports |
| Provenance | Source, freshness, observation time, completeness, errors | `TreeStatus` and `ReportProvenance`, including per-tier `TierState`; per-entry `Provenance` in `engine_contract.rs` | Yes. Report status, delivery provenance, and retained-tier provenance are separate values; an unavailable observation time is `None` rather than an invented timestamp |
| Time basis | Which clock every time in one report reads | `TimeBasis` (`Changed` by default, or `Modified`) on `Selection`, `Times` on each entry and tier, and `Attrs::times`, which applies the substitution for an unobserved status change (`engine_contract.rs`); `TimeBasis::ALL` is the vocabulary each surface states | Yes. The clock is applied only where a value leaves the engine: the window predicate, the time sort, the age profile, and the writers; every tier keeps both clocks, so either request reads the same fast paths |
| Capacity observation | How full each filesystem a `volumes` report touches is, at read time | `VolumesObservation`, `CapacityObservation`, and `observe_capacity` (`capacity.rs`, `query/query_volumes.rs`); `observe_volumes` composes the roots’ devices as their walks recorded them (`Index::root_device`), the entries the walk listed (`volume_entries`), the mount table (`capacity::MountTable`), and the calls | Yes. Never stored in any tier or served from one; every serving route observes it with the same step, outside any index guard: on each root still on the device its walk recorded, and below a root only on a directory the walk listed where the mount table, read without resolving any path, lists a reachable mount at exactly that path whose topmost filesystem is not autofs, and the stat that never mounts, safe there, then finds the device the walk recorded. It passes the observation to the pure readers, which report capacity as unknown, with the reason, when given none |
| Answer shape | Report, change-record, cache-status, capability, and graph-export documents | `Report`, `Change`, `CacheStatus`, `Capabilities`, and `PreparedCapture` / `GraphExportOptions` (`capabilities.rs`, `graph/`); schema constants, field-presence rules, and the shared machine-output walk in `report_format.rs` | Yes. JSON, JSON Lines, and YAML consume one field walk, while each document family (`fdu.report/15`, `fdu.stream/3`, `fdu.cache/4`, `fdu.graph/1`, `fdu.graph/2`, `fdu.capabilities/1`) keeps its own schema identity |
| Code structure | Language-extensible declaration and written-relation extraction | `StructureExtractor`, `StructureRegistry`, `StructureLanguage`, `ExtractionLimits`, and `GraphExportOptions::validate` (`structure.rs`, `graph/graph_structure_export.rs`) | Yes. Every surface (`fdu-core`, CLI `--extract=graph`, Python `PreparedGraph.write_graph` / `write_graph_to`) validates options and streams through the same registry and `fdu.graph/1` / `fdu.graph/2` writer; built-in extractors sit behind the optional `structure` build feature |

### Core Values and Ownership

#### Detached Index

`Index` is an independently owned tree image.
It stores platform-native path facts, parent relationships, reducers, classification
state, control state, provenance, directory completeness, and snapshot metadata.

Control state is bounded without ever bounding the answer.
`ScanConfig::control_limits` holds two independent limits, each a size or unbounded.
The budget, 4 MiB by default, bounds retained memory: the table charges each directory’s
key and each distinct `.gitignore` content once against it, and a control file is read
to one byte past it.
The line limit, 16 KiB by default, bounds what one pattern costs to match.
The table refuses a source past either, and the refusal names the limit that fired.
A refusal is recorded state, not an error: the directory keeps no rules, the commit that
carried the source still lands, and `Index::control_coverage` names the refused files
beside an exact count.
Sizes never depend on it; only the ignored and unignored split below a refused file
does. Both limits are part of the scope’s ignore-rules identity.

Control state is keyed by governing directory and named by one canonical path,
`<dir>/.gitignore`. Which file supplies it is a producer’s lookup of that path, as git
opens it, so a `.GITIGNORE` supplies it on a case-insensitive volume and never on a
case-sensitive one. A listed exact name is read through its own path; only a listed case
variant pays for the lookup.
Removing the entry at the canonical path drops the rules it governs, so a producer that
sees another spelling vanish states the directory’s control explicitly, and a
reconciliation that removes a stale `.gitignore` entry after a case-only rename restates
the variant’s rules in the same batch.
The `crate::control` module documentation states the rule.

The rules that apply are the `.gitignore` files at or below the root, and none above it.
The engine never detects a repository: a root outside any repository applies its own
files, where git would apply none; a root inside one does not apply the files above it,
where git would; and a repository nested below the root still gets the rules above it,
where git in that repository applies none.
That is a contract rather than an approximation of git, because guessing a repository
boundary would make the ignored set depend on where the root sits instead of on the tree
under it, which
[Ignore Rules Are Observed by Default, and Never Guessed](fdu-design-principles.md#ignore-rules-are-observed-by-default-and-never-guessed)
forbids.

A detached index may retain bounded exact history for a nonblocking `since` API. That
history has no live session identity, waiter, worker, or continuation authority and is
never persisted. A cloned `Index` is a separate value.

The current storage keeps entries inline and directory payloads separate from file
facts. A detached builder stores each directory’s children as sorted entry identifiers,
borrowing names from those entries.
A structural mutation promotes only the affected directory to keyed mutable children; it
does not rebuild the index or change the public mutation contract.
These are private representation choices, not requirements on callers or future
backends.

`IndexHandle` is a short-write coordination primitive for reconciliation, query-bound
watch sessions, and opened-root coordination.
It is not the live-root API and does not acquire change-poll or shutdown authority.

#### Commit

`Commit` is the atomic public consequence of one accepted mutation batch or lifecycle
transition. It orders changes with a monotonic process-local version and carries:

- exact inserted, removed, replaced, metadata, classification, and control effects
- the derived domains and bounded paths a consumer may need to reread
- lifecycle, coverage, freshness, and recovery state after the transition
- bounded work and issues associated with the transition

For observable mutations, facts, reducers, state, version, and journal publication move
together. There is no route that changes one without the others.

#### Persisted Snapshot

A snapshot is a detached representation, not a dormant opened root.
It contains the complete retained entry facts, the device each walk read its root on
among them (the root entry’s attributes, which a `volumes` report keys the root by), the
engine fingerprint, the validated scope and semantic identities, and the control table
required to interpret them.
It stores no roll-ups and no classification: loading rebuilds roll-ups from the entries,
classification happens on read with the registry in use, and the reducer-set identity it
records is a constant today.
Like every store it may change the cost of an answer, never the answer.
It never contains a live session identity, version sequence, journal history, waiter,
continuation, worker, or discovery frontier.

Saving fails closed when the index is not representable as a complete snapshot.
The current format does not encode an unfinished frontier, unknown children, evicted
nodes, or a resource-stopped baseline, so those states are rejected rather than reloaded
later as complete.

#### Opened Root

`OpenedIndex` is the public API and ownership handle for one live root.
A clone contains only a reference to the same private shared state.
There is no parallel `Owner` service, interface-and-implementation pair, or
method-for-method forwarding layer.
Public operations are implemented directly on `OpenedIndex`; private modules provide
data structures and algorithms rather than a second API surface.
The shared-state indirection exists because discovery workers, change waiters,
concurrent callers, cancellation, and joined shutdown must share one lifetime.
It does not translate or mirror `Index`: `Index` is the detached fact value, while
`OpenedIndex` owns the live lifecycle around that value.

The shared state contains:

- the guarded current `Index`
- one opaque session identity and monotonically increasing version
- validated root, scope, and semantic identities
- lifecycle, coverage, freshness, progress, and bounded issues
- one bounded commit journal and its condition variable
- one bounded continuation table
- the discovery frontier and scheduling hints
- cancellation plus every worker and bridge wakeup it owns

The synchronous Rust boundary has one constructor and five lifecycle operations:

~~~rust
impl OpenedIndex {
    pub fn open(plan: &Plan, options: OpenOptions) -> Result<Self>;
    pub fn read(&self, request: ReadRequest) -> Result<ReadResponse>;
    pub fn changes(&self, request: ChangeRequest) -> Result<ChangePoll>;
    pub fn refresh(&self, paths: &[EntryPath]) -> Result<RefreshResult>;
    pub fn prioritize(&self, paths: &[EntryPath]) -> Result<()>;
    pub fn close(&self) -> Result<()>;
}
~~~

Names may follow established fdu vocabulary, but the responsibilities and shared-state
semantics are stable.
The associated constructor consumes a `Route::Opened` plan and preserves the blocking
free `open(&Basis, &Delivery)` lifecycle.
Progressive discovery accepts cache-off delivery without content analysis; observation
is configured by `OpenOptions`. Unsupported delivery combinations fail before discovery
starts.

#### Reports and Derived Report Plans

`Query` values are immutable requests over retained facts.
`Report` values are immutable, provenance-carrying answers.
The request’s format resolves tree versus flat projection before the reader runs;
formatting serializes that owned projection and never re-queries the index.
Directory report filters use eligible subtree bytes and activity; raw entry projections
retain inode attributes.
Matching directories cover contents once for aggregate views, while flat rows retain
every matching root, including overlapping ones.
Opened report budgets price the subtree-measurement pass, whenever the read measures
subtrees, and the selection walk before the read.
Once the walk has run, what it retained prices each view’s shaping before any view
shapes it: a listing its matches, a grouped view its counted files, extensions its
buckets, and a tree the children of every directory the walk kept, of which it is
charged the ones it examined.
No report reads past its budget: one refused on its prediction visited no row, and one
refused after its walk visited the walk’s rows, with the capacity pass a `volumes` view
made before the read when it made one.
The default unfiltered tree still reads maintained roll-ups without constructing a flat
inventory. Its age column reads each row’s newest activity from a maximum the index
maintains per directory beside the roll-up, on both clocks, so either `--time` reads the
same path and a retained index’s repeated reports cost their rows, not a pass: it counts
directories and symlinks, which the roll-up’s files-only recency leaves out, and in a
folded index, which kept only the largest files as entries, the times of the files it
folded. That read serves a complete index with no scan depth, where every subtree is
complete. An index that may hold an unlisted subtree takes one pass over the index by
entry id instead, without paths, which also proves which subtrees are complete.
A filtered tree folds the same maximum in its selection walk.
See [machine output](../../machine-output.md) for age/reference fields and conversion
rules.

A derived report plan is transient execution state for a provably one-shot request.
It produces the same `Report` shape and values as indexed execution.
It never becomes a hidden cache or alternate query grammar.

Every report row that carries a size also carries the part of it `.gitignore` rules
ignore: `TreeNode`, `SummaryRow`, and `TypeRow` an `IgnoredTally`, and `FileRow` a flag.
The unfiltered tier derives the share from the maintained `all` and `unignored`
partitions; the traversal tier counts it over the entries the selection admits, so a
selection by ignored state (`Selection::ignored`) sizes, sorts, and bounds rows by what
it selected. The share is `None` when the scan observed no control state.
The aggregate-only plan tallies the share as it counts each entry, from the control
table and the ignored directories it keeps, so it serves the default summary as well as
one that turned observation off.

#### Content Index and Sidecar

Content analysis is a derived tier over metadata facts.
The sparse content index and content roll-ups exist only when an analysis profile is
enabled. Workers submit independently fingerprint-checked analysis results through the
index’s derived-data boundary; they do not change metadata truth or advance its clock.

The content sidecar is one record set per analyzer unit, each in a file of its own
beside the snapshot: `lines`, `code`, and `words` today, and any later unit the same
way. Each set has its own identity, admitted on its own: the engine, the entry tier
(which alone holds the type rules), and that unit’s analyzers, versions, and options.
A `lines` record carries the file’s fingerprint, bytes, detection, and lines outcome; a
`code` or `words` record carries the fingerprint and that unit’s outcome alone.
Units are independent: each outcome is a function of the file’s bytes and that unit’s
analyzers and options, and detection, which every unit shares, lives in `lines`. So a
request composes its records from the sets of the units it names, whichever runs wrote
them, and the composition is what a cold run of that request computes.

A request loads only the sets of the units it names.
A file current in every needed set is restored whole.
A file current in `lines` but absent or stale in another needed set is read once,
running only the units that missed; the cached part is joined only when the read agrees
with it on bytes, fingerprint, detection, and lines outcome, and otherwise the file is
analyzed again for every unit the request names.
That comparison is a consistency check on the read, not a guarantee across sets.
The trust boundary is the fingerprint, as it is for every cached record: a set of a unit
the request does not name keeps its record under the live fingerprint, and a later
request composes it whole, so a content change that keeps a file’s size and modification
time can leave sets that describe two contents, as it can leave one stale record.
Write-back rewrites only the sets that gained records or held stale ones, so a version
or option change misses its own unit’s set alone, and `--analyze=code` after
`--analyze=words` leaves the words set in place.
A lines change still reads each file again for every unit, because nothing is restored
or joined without a current lines record.
Each set has its own bound (512 MiB and 5,000,000 records); a set over it is not
written, and the warning names that unit.
The next run reads those files again for that unit, except when the unit is `lines`:
every other unit’s records are composed onto a lines record, so without a new lines set
those files are read again for every unit, and the other units’ sets are rewritten.
The in-memory tier still holds records of one request identity, the composed one:
preparing it for another clears it, and `apply_analysis` refuses a record of another as
stale. Restore inserts records, then rebuilds roll-ups once; live analyze still applies
incrementally through `apply_analysis`. The sidecars are not embedded in the metadata
snapshot and are never loaded by metadata-only work, and an opened root runs no
analyzers.

The rejected alternative was one sidecar file holding a section per unit, each admitted
independently. Every write would rewrite the whole file, copying unchanged sections
through; two runs of different units would race to replace it, and the later one would
drop the other’s fresh section; a per-unit bound would become a section limit inside a
file several bounds large; and loading only the needed units would need a per-section
offset and checksum to skip the rest.
Separate files give each unit its own atomic replace, its own bound, and a load that
opens nothing it does not need, at the price of a few more names in the cache directory.
Format 8 and earlier wrote one sidecar for the whole analyzer set; this build reports it
stale and removes it on its first content write, so the first analyzed run after
upgrading reads every file once.
That unlabelled name can be another metadata path’s unit sidecar (the legacy name of
`foo.lines` is the lines set of `foo`), so a file there counts as the legacy sidecar
only when its format version is 8 or earlier; one of a later format is the other
snapshot’s, and status, save, and clear leave it alone.
A sidecar named for a unit this build does not know, which a later build writes when it
adds one, is still its snapshot’s: status lists it stale under its label, a clear
removes it with the snapshot, and a save leaves it in place.
It is taken for one only at format 9 or later, because that name can be a dotted
sibling’s unlabelled one (that of `tree.backup` is the unit `backup` of `tree`). When
the snapshot’s directory can be entered but not listed, status and clear find no such
unit, and report and remove the units this build knows.
An older build knows only the format-8 name, so it reports every unit’s sidecar as
unrecognized and never clears it: clear the cache before downgrading.

### Serving Lifecycles

#### Detached and One-Shot

The blocking `open()` lifecycle may load a compatible snapshot, but it completes the
required filesystem reconciliation before returning a fresh answer.
It never serves an unverified snapshot as fresh or replaces a complete cached tree with
a partial cold result.

A `stale_ok` delivery is the explicit exception: it performs no filesystem verification,
labels the source as cached, and fails when no usable snapshot exists.
The caller receives a prepared `Index` and an `OpenReport` describing the path taken,
work, and any partial errors.
Coverage remains explicit; returning an index does not promise that every entry was
accessible.

One-shot `report()` may use the derived-report plan when the request proves that
retained state has no consumer.
It observes control state as `ScanConfig::read_controls` says, on by default as for
`open()`, so a default report and a default index share one snapshot scope.
One-shot and retained paths must answer the same request identically.
A one-shot report owns an index nobody else can reach once its answer is built, so the
last reference to a large one (4,096 entries or more) is released on a detached thread
rather than before the call returns; a joined snapshot writer does the same with its
reference. That thread holds no engine state and reports nothing, so nothing joins it:
its only effect is returning memory, and a process that exits first lets the operating
system reclaim it. `query::report` and `report_in` take `&Request` and, after
`validate_read`, use `request.basis.content` for metric sections and the `analysis`
metadata. The report echoes the request, never the store; every report uses the same
schema version.

Query-bound watch uses `watch_session::Session`, the same session the CLI’s `--watch`
drives. Python `Index.watch()` copies its retained index into an independent session
bound to a fixed query.
`Session::next_batch` verifies and applies event hints; Python iteration and the CLI
also call `persist_due`. `Session::report` snapshots only the state already applied.
It does not advance pending events or mutate the originating `Index`. The progressive
API owns its discovery and optional observation workers.
It also serves offline jobs with observation disabled; a final whole-tree answer still
requires the appropriate discovery coverage.

Live paths refuse what they cannot keep current.
`watch_session::Session::start` refuses analyzed content rather than reporting the
metrics it opened with as fresh, and an opened-root read refuses a `documents` view
rather than answering zero words.

#### Opened and Long-Lived

The opened lifecycle returns while cold discovery may still be running.
It owns the root from baseline discovery through optional observation and explicit
refresh, serves coherent bounded reads, exposes a bounded pull journal, accepts
scheduling hints, and closes by cancelling and joining everything it owns.

The live baseline is cold-progressive unless a separately reviewed trust design permits
mixing cached and newly verified facts.
Cold discovery has one explainable source and explicit directory completeness.
It does not publish a cached whole beside newly discovered fragments under one
undifferentiated freshness label.

An opened root starts native observation only when its explicit options request a scope
the backend can support honestly.
Unsupported combinations fail explicitly rather than silently omitting paths.

Interactive serving state is opt-in and belongs to the opened lifecycle alone.
An opened root allocates one optional set of maintained structures (portable path and
per-directory child order, classification and declared-name tallies, and a global file
recency order) and updates them inside the same exact commit that moves the facts.
Paged projections traverse the relevant maintained order instead of rebuilding it per
request. Other projections can still require selection traversal, and `ReportProjection`
uses ordinary report construction after its work estimate passes.
Its allowance is not a wall-clock deadline or a byte-memory budget.
A detached `Index`, a snapshot, a one-shot report, and the command line allocate none of
it, retain none of it, and pay nothing for it.
That isolation is a tested boundary, not an intention: the assertion is that a detached
index’s serving state is absent, and the command line’s existing golden corpus is
required to stay unchanged.

Each maintained structure has to name the measured request work it removes.
None is justified by having existed in an earlier prototype, because a maintained index
is a permanent cost on every commit paid for an intermittent read.

### Configuration, Scope, and Identity

Configuration separates answer semantics from execution policy and query selection.

Scope identity (`EntryScope`, which an opened root’s `EngineVersion` and a store’s entry
tier both record) contains values that change which facts the engine may retain:

- hidden-component admission and any exact-name allowlist
- symlink-following behavior
- filesystem-boundary behavior
- admitted object kinds
- an explicit retained-depth bound, when the serving lifecycle supports one

A query or display depth is selection, not scope.
The live lifecycle’s observation-compatible default is an unbounded-depth retained
scope; an application’s viewport depth never narrows discovery.

Semantic identity (`SemanticIdentity`, whose fields `ScanScope` also carries) covers the
runtime type registry’s fingerprint, whether control files are observed and under which
budget and line limit, and a reducer-set fingerprint that is a constant today.
The compiled classification-rules version is not part of it: `CLASSIFICATION_VERSION`
rides in the snapshot’s engine fingerprint with the crate and format versions.
The fixed `.gitignore` semantics version, `IGNORE_RULES_VERSION`, is in both.
Semantic identity’s ignore-rules fingerprint hashes it, but a snapshot stores only the
control tier’s observation and limits, and a loading build recomputes that fingerprint
from them under its own version, so it is the engine fingerprint that refuses a snapshot
written under other semantics.
The engine derives scope and semantic identities from validated values.
It never accepts a caller-supplied fingerprint as proof that independently supplied
content matches.

Worker count, traversal order, batching, scheduling hints, journal and continuation
capacity, resource budgets, and observation mode are execution policy.
The opened root’s file-retention budget limits resources; it does not promise a
deterministic cross-provider prefix and is not part of semantic scope.
The `.gitignore` control budget and line limit are not resource policy in this sense:
they decide which rules apply, so they ride in the ignore-rules identity, and an index
refuses limits other than the ones its scope was taken under.

The root binding is session-local and platform-native.
Portable cross-provider path identity is a projection and remains separate from the
native root identity.

### Classification and Extension Levels

Classification resolves a file’s type from one validated type registry: the compiled
default, or a registry document a caller supplies once at setup.
A file name has up to three extensions, one per question, and the public API keeps them
apart:

- **Raw**, from `classify::derive_ext` and `classify::ext_bucket`, is any final dotted
  component that is valid Unicode, without a character or length restriction, with a
  `.tar` before it kept.
  An invalid native extension maps to the `(none)` bucket.
  The extension view, per-directory extension tallies, and an unrecognized type’s label
  use it, so detached and command-line answers stay the ones fdu gave before registries
  existed.
- **Logical**, from `classify::logical_ext`, is File Rollup Format’s name-owned
  extension: up to two trailing components, each ASCII alphanumeric and at most twelve
  bytes. A portable entry row reports it.
- **Canonical**, from `TypeRegistry::canonical_ext` and `TypeRegistry::classify_name`,
  is the declared extension the logical one matched, whole or by its final component.
  It is absent when nothing declared matches, or when an exact filename wins first.

With the compiled registry, the levels part at these names:

| Name | Raw | Bucket | Logical | Canonical |
| --- | --- | --- | --- | --- |
| `archive.tar.gz` | `.tar.gz` | `.tar.gz` | `.tar.gz` | `.tar.gz` |
| `release.v2.zip` | `.zip` | `.zip` | `.v2.zip` | `.zip` |
| `file.c++` | `.c++` | `.c++` | none | none |
| `.gitignore` | none | `(none)` | none | none |
| `notes.` | none | `(none)` | none | none |

The same table is in the `classify` module documentation, where the unit test
`module_documentation_extension_table_matches_the_functions` checks every cell.
The `cli-axes` golden pins the command line’s extension view at the raw level with the
`extension-levels` fixture, whose names would bucket differently at the logical level.

### Trust, Coverage, and Lifecycle State

Every returned value carries enough context to calibrate it:

- source records whether facts were scanned, revalidated, journal-scoped, or cached
- coverage records whether the relevant retained scope is complete or partial
- observation time records when the underlying evidence was collected: a report’s
  `scan_started_at` and each entry’s `observed_at_ns`, which for an entry still carrying
  a loaded snapshot’s value is the snapshot file’s modification time rather than its
  capture instant
- lifecycle records whether the opened root is discovering, reconciling, watching,
  resource-stopped, closing, closed, or terminally failed
- bounded issues explain operational conditions that affect the answer

Coverage does not imply direction.
A partial result grows monotonically only while an additive producer is running; a
partial result caused by errors may later move either way.

A change journal narrows where uncertainty may exist but never upgrades unverified
evidence into verified fact.
Provider-reported loss or ambiguity causes explicit reconciliation and trust-state
transition.

### Exact Commit Pipeline

Every producer uses the same transition:

~~~text
verified facts or lifecycle transition
  -> scope, path, precondition, and control validation
  -> normalized prepared input
  -> atomic fact, reducer, control, and state application
  -> exact effective changes and derived impact
  -> Commit { version, changes, impact, state, work }
  -> bounded history and waiter wakeup
~~~

Filesystem I/O and expensive parsing occur outside the write guard where possible.
Prepared input is checked against current facts under the guard, so stale preparation
cannot publish an incorrect effect.
A precondition mismatch is a no-op or retry signal, never a partial commit.

Conditional observations carry generation and revision guards.
They reject present-state ABA, parent replacement, and absent create/remove races at one
batch boundary without making unrelated subtrees conflict.

Mutation helpers report what they actually did.
Verified ancestor creation, kind replacement, a resource refusal after earlier effects,
control-driven reclassification, and a state-only transition are all representable.
The version advances only when the full commit is ready.

The public impact vocabulary remains fdu-native: topology, metadata, classification,
aggregates, content, and trust or lifecycle state, plus bounded dirty paths or
`all_dirty`. Applications may map those domains to their cache vocabulary; core never
stores application query names.

### Producers and State Transitions

#### Cold Scan and Progressive Discovery

A cold scan establishes a historyless baseline through the normal index mutation rules.
The detached builder consumes parent-first directory groups through the shared scanner
and admission rules, then finishes roll-ups before returning the index and its coverage.
It constructs no effective-change paths, impact sets, or journal entries; no consumer
can observe the intermediate state.
Partial scans remain explicitly partial rather than becoming a complete baseline.
A caller that passes a `Progress` handle observes how much the walk has read, not the
index: walkers add their directory, file, and byte counts once per batch they already
hand off (per directory on revalidation and reconciliation), and the phase moves forward
through loading, scanning or revalidating, indexing (the builder finishing listings the
walkers already sent), analysis, saving, and summarizing (building the answer while the
save continues in the background).
The counts measure work, so a reread counts twice; they equal the report’s walked totals
when the route returns, except after a discarded parallel reconcile wave.
A watch start’s closing verification is a second pass that restarts the counts.
The opened lifecycle publishes bounded parent-first commits so a client can render
useful shallow structure while deeper work continues.

Each directory records whether its children are completely known.
Reaching a numerical resource limit remains complete until additional admissible work is
actually refused. After refusal, the opened root reports partial coverage and unknown
absence outside complete directories.
A resource-stopped live root remains readable but does not accept work that would expand
the retained set; the caller reopens with a larger budget.

`prioritize(paths)` may reorder pending discovery.
It never changes scope, retained facts, query semantics, or the engine version.
Each call replaces the whole priority set, of at most `MAX_PRIORITY_PATHS` (64) paths,
so a longer list cannot be chunked across calls, and an empty call clears it.
Progress reports committed counters and coverage, not incidental queue order.

#### Snapshot Reconciliation and Explicit Refresh

Reconciliation conditionally applies verified differences while it walks.
Explicit `refresh(paths)` accepts a bounded set of canonical relative paths, validates
and deduplicates them, collapses descendants covered by an ancestor, and widens when
unknown or invalid ancestry must be verified.

Refresh cannot bypass admission, control files, resource budgets, or commit truth.
Its result reports accepted and rejected paths, terminal version and state, commit range
or exact changes, bounded work, and issues.

A refresh publishes what its walks find, then closes every pass in one commit that
records each verified path.
Every walk of a directory is announced, marking its scope reconciling, before it commits
anything, because a directory walk can commit what it finds in several steps.
A pass over a directory the root holds is announced at the start, and every such pass
shares one announcing commit.
A pass over a file, a symlink, or a path the root does not hold opens unannounced: a
file or a missing path is verified in one step.
If its walk finds a directory there instead, one made since or one that replaced a file,
the pass announces itself then, at its own epoch and before its first commit, so a
reader never sees that directory held but unlisted while the index reads fresh, and the
refresh announces the walk as the observer announces its own.
So a refresh that walks no directory and finds nothing changed moves the version once,
and every version-keyed cache and pin downstream with it.
A walk is not announced when a newer verification of its path or an ancestor has already
superseded its pass, or the pass must be retried, because every fact it finds is then
refused: the announcement would only move the version and read a verified path as
reconciling again.

#### Native Observation

Filesystem events are scheduling hints, not facts.
The observer coalesces hints and verifies affected paths before submitting prepared
input.
A sample is valid at its filesystem observation point; the engine does not pretend
it can freeze external mutation until the in-memory commit.
Logical preconditions prevent an older sample from overwriting newer facts.
A backend reports only what its kernel emits: on macOS, a write through an open
descriptor produces an event only at the last close (and a writable mapping at the last
unmap), so growth in a file held open is observed when it closes.
And no backend names the other names of a file when a hard link to it is made or
removed, which moves the status change they share: a link made outside the observed tree
sends no event at all, so those names keep their old change time until something
verifies them again, where a cold walk reads the new one.

Where the backend permits it, observation starts before baseline discovery and buffers
hints in a bounded queue.
After the baseline, the opened root reconciles buffered hints, overflow, and
registration gaps, then enters watching only after the gap is closed.
Hints arriving during verification remain queued for the next batch.

A directory the process cannot read is skipped and reported by a walk, and observation
treats it the same way.
On Linux, inotify registers every directory of a recursive watch, and notify stops at
the first one it cannot register: at the start it fails the whole watch, and for a
directory created or moved in later it keeps the error to itself and leaves the rest
unwatched. So the observer watches around such a directory: each directory between the
start and the refusal is watched one level deep, and everything else as one recursive
watch would have watched it.
A one-level watch registers nothing created in it, and notify reports no refusal it
meets later, so the consumer completes the plan before it verifies each batch.
It registers each directory moved in, which finds a refusal below it, and each directory
created in a one-level directory.
A directory created anywhere else notify registers as it reads the create, before
anything is made inside it, so the plan only checks that the process can read it and
records it as refused if not.
It registers such a directory itself when an attribute change named it in the same
batch, since that change may have made readable a directory notify met unreadable.
Two refusals notify keeps to itself are left unchecked: a directory made unreadable
inside a new one before notify reads the create, a window the plan’s own registrations
widen because they run on notify’s thread; and a directory created unreadable and made
readable after the batch naming its create was cut but before the consumer checks it.
The plan tries a refused directory again when an event names it (becoming readable is
such an event), and after an escalation registers what a one-level directory gained,
leaving watches in place.
A directory gone before its turn is passed over, and the registration goes on to its
siblings. Each directory the plan newly watches is relisted whatever `relist_new_dirs`
says, because its watch came after the batch settled; a directory moved in is relisted
as such already. The refused directory itself has no watch and no listing; discovery
already reports it as a permission issue with partial coverage, so observation adds
nothing to report. The native watch follows a symbolic link only where the scope does,
because inotify gives every path to a directory one watch, and the plan applies only
where it follows none; kqueue, which registers files too, and a scope that follows links
keep failing on a refusal.
`FSEvents` and Windows make one registration, which nothing below the root refuses.
There nothing relists a directory made readable, so what it holds waits for a change
inside it or a refresh.
The rule is `watch::WatchPlan`.

Provider loss and consumer lag are different recovery boundaries:

- observer loss or ambiguity invalidates and reconciles affected filesystem scope
- a consumer older than the retained commit floor receives a coherent consumer reset

They never share one reset flag.

Observer loss is an `observation_gap` issue only while its scope is unverified.
The reconciliation that reads past it retires it, as that reconciliation retires any
issue it disproves, so a watched answer’s tree status is the cold answer’s once its
scope is read again; the `Invalidated` change in the history records that the gap
happened. A gap opened while a reconciliation runs is not one it read past, and stays.

A failed watch registration is the exception, because a read does not repair it: the
read verifies what the directory holds, and nothing in it reports a change afterwards.
The observer reports it as `WatchRegistrationFailed`, and its gap survives every
reconciliation, with its scope `Stale`, until the observer reports the scope watched (a
`WatchSetupRace` at or above it, which the reconciliation it requests then retires) or
the scope is removed.
The plan tries a directory whose registration failed again when an event names it or an
escalation covers it, and reports it watched when that, or a registration of a directory
above it, succeeds.
A retry that fails again reports the failure again only over a create
of the directory pending in the same batch, which verification would otherwise relist as
a `WatchSetupRace`. notify’s own runtime registrations stop at the watch limit with an
error that names only the directory where that walk stopped, and skip the rest of the
walk and every other arrival read with it unnamed, so the worker reports the limit for
the whole root, which then stays `Stale` for as long as the watch runs.

### Reads, Queries, and Paging

Queries are pure readers.
They do not perform filesystem I/O, mutate facts, or decide serving policy.
The same retained facts, query, and provenance produce the same report.

An opened `read()` captures one index guard, engine version, and lifecycle state.
It returns requested projections in request order with explicit bounds and a cursor that
can resume changes after that version.
It performs no filesystem I/O and no unbounded scan or sort while holding the guard.
When a request includes any `Report` projection, `read()` acquires a bounded pin slot
off-lock (`DEFAULT_MAX_CONCURRENT_PINS = 8`, cancelled immediately by `close()`),
captures one read-only `PinnedIndex` at the exact same `EngineVersion` under the read
guard via `O(len / 256)` chunk-pointer shares, releases the read guard, and runs both
`volumes` capacity observation (`statfs`) and every `Report` walk off-lock over that
pinned version. Because mount discovery and the `volumes` report walk read the same
pinned version, concurrent commits neither skew `volumes` capacity passes nor wait on
slow filesystems or report walks; shallow per-directory `Arc` sharing
(`Entry::directory` and `DirectoryEntry::children`) keeps pinned single-file commits to
the touched slot chunks and ancestor roll-ups without cloning directory child maps or
untouched sibling directories.
`Lookup`, `LookupMany`, `RollUp`, `Tree`, `Flat`, `Aggregate`, and `Diagnostics` execute
inside the `RwLock::read` phase (bounded by `MAX_PAGE_WORK = 1,000,000` rows; full-scan
`Flat`/`Aggregate` requests therefore retain the read guard for the duration of their
bounded scan until serving orders move to pinned snapshots in `fdu-v19o`).

The native projection vocabulary stays smaller than any one application’s algebra:

1. single and batched (`LookupMany`, up to `MAX_LOOKUP_PATHS = 1024`) lookup with
   three-valued knowledge
2. parent-first tree pages with directory completeness
3. portable-path-ordered flat entry pages
4. maintained roll-ups and existing report queries
5. fixed-size diagnostics

Repeated exact aggregates are maintained at commit time only when their read frequency
and measured cost justify mutation and memory overhead.
An unmaintained compound total is `exact(n)` or `at_least(n)` under a request count cap,
or `Limit` when it exhausts its work allowance before reaching either answer.
A work allowance (`max_work`) is inclusive, and reaching it is not exhausting it: as
with the discovery budget, a projection stays complete until admissible work is actually
refused, so one that needs exactly its allowance answers whole.
A tree page’s allowance says where it stops, not how much it reads: it never stops
before its first row, so every page moves, and it counts the row it stops at and
finishes a search for the next parent before checking, so it can read past its allowance
and still answer whole.
Every page keeps the direction a caller relies on: one with no continuation omits
nothing.

A flat page or a count decides whether its selection admits an entry from the entry’s
portable path and retained facts, which are everything a selection reads, before it
builds anything for that entry.
Only a returned row pays for a native path and a classification, so an entry a count
tallies or a page skips costs no allocation;
[`opened_read_allocations.rs`](../../../crates/fdu-core/tests/opened_read_allocations.rs)
holds both routes to that.

Every ordered page has a **total** order: two providers answering one query at one
version return the same rows in the same sequence, with no tie left to insertion order,
hash iteration, or a stable sort’s input order.
An order a provider merely happens to produce is not a contract.
“Parent-first” alone does not distinguish level order from pre-order, which are
different sequences for any tree deeper than one level.

Tree order is **breadth-first level order**: all children of the requested path, then
all children of those directories, to the query’s maximum depth.
Within one parent, directories precede nondirectories and each partition is ordered by
canonical component UTF-8 bytes.
Level order matches parent-first discovery, so a page is served from the knowledge that
exists earliest, and it keeps truncation honest: a pre-order page cut at its row bound
can return one directory and a thousand of its descendants while leaving the caller
unable to tell whether the parent held two entries or two thousand.

Flat and catalog rows are ordered by complete canonical POSIX-relative UTF-8 bytes.
No dedicated paged projection uses the maintained recency order yet; an opened report
can already request a recent-files report.
An opened root maintains a newest-first order of regular files for one, and the page
that serves it must meet this contract.
Ranked recency has a selection order and a presentation order, and they differ.
Rows are selected by ignored state, then time descending, then canonical path ascending;
the page that survives is returned in time descending, then that same path ascending.
The time is the report’s clock (`Selection::time`): change time unless the request asks
for modification time, as the `recent` view reads it on every route.
The maintained order an opened root keeps today is keyed by modification time alone, and
no projection reads it; a page that serves from it must first key it by the request’s
clock, or keep one order per clock.
The path is the final key in both, which is what makes each total.

Ignored entries rank last during selection because installing dependencies writes
thousands of files at once, and pure recency would answer “what changed recently” with a
page of vendored output.
For the `recent` view with no sort chosen, the demotion must apply in every branch:
applying it only when a page overflows gives one query name two ranking contracts.
That view meets this contract on every route, one-shot, retained, and opened, through
the one flat-row reader they share, and states what it costs: a section that passed over
ignored files ordering ahead of its last row counts them (`ignored_demoted`), and the
report notes it, as every bound states itself.
A request that does not observe ignore rules has no ignored state to rank by, so it
ranks by time alone.
An explicit sort is strict on every view, `recent` included, so `--sort time` is time
order alone, not ranked recency.

Excluding ignored entries prunes the excluded directory’s whole subtree, not merely its
row.

Every entry has a canonical portable name, so ordered pages and native roll-ups answer
over one population.
A native path need not be UTF-8, so three kinds of byte are percent-escaped: those that
do not decode, `%` itself (`%25`), whose escaping keeps the mapping injective, and a
backslash (`%5C`), so no portable component contains a separator on any platform.
Nothing else changes, because the result is a JSON string and not a URL. Caller-supplied
relative paths distinguish validated `PortablePath` inputs from literal native paths
explicitly (`EntryPath`), so a returned portable path never aliases a distinct native
filename containing literal `%25` or `%5C`.

A directory whose own name required escaping still lists its children, and a complete
directory that does not hold a name answers `absent` rather than `unknown`, because
nothing can be hiding in a set that cannot be listed.
One completeness value therefore answers for every consumer.

Page continuations are opaque identifiers into a bounded table owned by one opened root.
A record contains the pinned version, normalized query identity, and native resumable
traversal position. The public token contains no trusted path, total, sort key, request,
or signature.

A flat continuation stores the first unvisited portable path; resumption includes that
position. A tree continuation stores one frame containing the native parent path, depth,
child partition, next child position, and the first directory noticed at the following
level. The parent’s ancestor chain supplies traversal ancestry, so the record stores
neither a stack of frames nor a breadth-first frontier.
The frontier is unbounded in directory width; storing it would violate the record bound,
while re-deriving it per page would make paging one wide level quadratic in the number
of pages.

A continuation carries explicit version provenance (`first_version`, `page_version`, and
`mixed_versions`) and honors the caller’s [`ContinuePolicy`]:

- `ContinuePolicy::Fail` (the default) fails explicitly when the index version moved
  (restoring the token so the caller can immediately retry with `Resume`), when the
  token belongs to another opened root, or when its record was evicted or consumed.
- `ContinuePolicy::Resume` resumes across live commits from the saved structural
  position (seeking the next `PortablePath` on `Flat` pages, or performing bounded
  ancestor and successor recovery within `page.max_work` on `Tree` pages) and marks
  `mixed_versions = true` once the chain crosses versions so consumers know to reconcile
  rather than treat the chain as one exact snapshot.

Successful resumption consumes its token; multi-projection reads stage new continuations
and commit them atomically so a failed read never leaks tokens or evicts unrelated
continuations. Close clears the table.
No page retains a historical index image.

### Change History and Observation Degradation

The index retains one bounded exact history storing `(commit, state_after)` entries.
Detached callers may inspect it with the nonblocking `since` API. The opened lifecycle
adds session-aware cursors, condition-variable waiting, cut-accurate bounded and
impact-only polling (`max_commits`, `ChangeDetail::Commits | Impact`, `head_version`),
reset, and close wakeup around that same history; it does not copy commits into a second
store.

`changes(after, timeout)` returns newer commits immediately (or folded structured
`Impact` when `detail = ChangeDetail::Impact`, with zero commit cloning) or waits until
a commit, close, cancellation, or timeout.
Bounded cuts report the exact `(cursor, version, state)` at the last included commit
alongside `head_version` so consumers never observe future state ahead of their cursor.
Structured `Impact` separates `removed_subtrees` (prefix-collapsed before checking
`MAX_REMOVED_SUBTREES`), `changed_paths`, and `ancestor_paths` (all bounded to fit
inside one `LookupMany` reread) with explicit tombstone-before-upsert merge ordering.
Timeout is an idle result and does not advance the cursor.
Cancellation is a `ChangeCancel` handle passed to `changes_cancellable`: cancelling it
from any thread ends that poll’s wait with the same idle result, and the root, its other
waiters, and its later polls are unaffected.
A cancel ends waiting, never an answer, so a poll still returns retained commits, and a
handle stays cancelled, so a cancel issued before the poll begins is not lost.
A cursor below the journal floor receives a coherent consumer reset; a foreign or future
cursor is rejected. State-only commits are observable, and close wakes every waiter.

`IndexState::observation` carries durable `ObservationState` (`Disabled`, `Starting`,
`Active`, `Unavailable { reason }`) independently of `LifecyclePhase`, `Freshness`, and
the bounded issue ring.
Recoverable watch setup or runtime backend losses degrade observation to `Unavailable`
without failing `open()`, `close()`, or manual `refresh()` (while fatal configuration
errors and watch-worker panics remain explicit terminal failures).

The journal carries bounded invalidation and reread guidance, not an application row
replica. There is no per-subscriber queue in core.

### Surface and Client Boundary

The engine API is synchronous and runtime-free.
Blocking or substantial native work is exposed clearly so language bindings can release
their runtime lock. The Python package mirrors engine values; it does not add a
long-lived async executor.

Python keeps the retained inventory native, but constructs Python objects for returned
pages and eagerly decodes selected reports.
Native index scanning/reconciliation, explicit opened operations, and watch waits
release the GIL. Query-bound watch startup, some report preparation and rendering,
implicit final-reference teardown, and result construction currently hold it.
The [surface architecture](fdu-surface-architecture.md#python-result-ownership) owns
those conversion details.
Page bounds do not bound cumulative client retention or the whole native inventory;
optional `max_files` limits retained regular files, not all entries or memory bytes.

An async application owns its bridge from blocking change polls to its event loop.
That bridge may own cancellation, host generations, root replacement, and application
cache invalidation. It may not walk the filesystem, retain an entry replica, rebuild
roll-ups, reproduce scope or fingerprint rules, or invent paging semantics.
Cancelling an executor future does not itself cancel native work; the bridge cancels a
blocked change poll through that poll’s `ChangeCancel`. `OpenedIndex.close()` shuts down
the shared root for all aliases rather than cancelling one request.

The command line presents engine capability and invents none.
An additive embedded API does not need to become a default CLI mode before a client has
proven it, but any later CLI mode must be a presentation of the same operations and
values.

The complete package and adapter boundary is in
[the surface architecture](fdu-surface-architecture.md).

### Testability and Behavioral Evidence

The difficult live behavior is orchestration around index, classification, query, and
rendering logic that already have focused tests.
The primary integration instrument is therefore a controlled session harness over the
real opened-root state and commit path.

A scenario is a compact action script:

- open with validated options and deterministic worker policy
- pause or release a named scheduling boundary
- create, modify, remove, rename, or make a path inaccessible
- deliver a real or scripted observer hint, gap, or overflow
- call read, changes, refresh, prioritize, or close
- record the production response, drained commits, bounded state, and final projection

The recorder normalizes only fields classified as unstable, such as temporary root
paths, wall-clock timestamps, and platform identities.
Versions, actions, paths inside the fixture, changes, impact, coverage, bounds, resets,
work categories, shutdown outcomes, and serialized projection values remain exact.

Each golden is a complete, causal product example rather than a collection of
hand-selected internal assertions.
A small matrix composes lifecycle, producer, recovery, query, and shutdown dimensions so
one session protects many interactions without duplicating setup.
Focused unit and property tests still own algorithms and combinatorial edge cases.
Native-observer smoke tests, installed-wheel tests, and application conformance tests
retain the real platform and packaging boundaries.

The harness controls causality but observes only production values.
A refactor that preserves behavior should not rewrite goldens merely because queue,
mutex, thread, or batching details changed.

## Trade-offs and Alternatives

### Shared Fact Model instead of a Streaming Subsystem

**Chosen approach:** Detached and opened lifecycles use one `Index`, commit path, and
query model.

**Alternatives considered:** A separate streaming inventory can be built quickly around
callbacks, but it duplicates mutation, aggregation, freshness, and query semantics.

**Rationale:** Streaming changes when an answer becomes visible, not what the answer
means. One fact model makes parity structural and keeps the additive cost bounded.

### One Opened Root instead of Progressive and Watch Sessions

**Chosen approach:** One `OpenedIndex` lifetime covers discovery through observation and
close.

**Alternatives considered:** A progressive session handing an `IndexHandle` to a watch
session creates two lifecycles around one identity and a baseline-to-watch gap.
An application-owned live-state coordinator duplicates engine truth and shutdown policy.

**Rationale:** Version, history, continuations, workers, and close need one place to
agree.

### Exact Commits instead of Requested-Operation Deltas

**Chosen approach:** Mutation helpers record exact effects and publish one atomic
commit.

**Alternatives considered:** Copying producer requests into a delta misreports implicit
ancestors, kind replacement, partial refusal, and control-driven reclassification.
Independent callbacks can drift from retained facts.

**Rationale:** Effective changes are already known where reducers move.
Retaining them there removes reconstruction and makes model-based tests decisive.

### Synchronous Core instead of an Async Runtime

**Chosen approach:** Core uses threads, locks, condition variables, cancellation, and
blocking operations; bindings and applications own async adaptation.

**Alternatives considered:** An async runtime in core adds dependencies, binary weight,
executor policy, and shutdown complexity while still being unable to choose an
application’s event loop.

**Rationale:** The filesystem and existing engine are synchronous.
A runtime-free API works from Rust, Python, the CLI, and other runtimes.

### Handle-local Continuations instead of Signed Tokens

**Chosen approach:** An opaque identifier addresses bounded state in one opened root.

**Alternatives considered:** Self-contained tokens require encoding, validation,
signing, and compatibility for data that currently stays in-process.
Offset tokens rescan and repeat work proportional to the index.

**Rationale:** Bounded opened-root-local state is smaller, easy to invalidate, and can
retain the native traversal position needed for proportional paging.

### Cold Progressive Serving before Mixed-Source Serving

**Chosen approach:** A live baseline is cold and carries directory completeness.

**Alternatives considered:** Serving a complete cached tree while replacing pieces from
a cold walk improves first paint but requires composable trust for every aggregate,
move, and deletion.

**Rationale:** Cold progressive facts have one explainable trust source.
Mixed-source serving remains additive once its trust model is proven.

### Fixed Ignore Partition instead of Generic Tags

**Chosen approach:** Maintain the demonstrated `all` and `unignored` partition by
default, and drop it only for a request that turns `read_controls` off.

**Alternatives considered:** Generic tags and promoted roll-up planes multiply reducer,
snapshot, query, and live reclassification paths before a second use establishes the
right abstraction.

**Rationale:** The fixed partition meets the known use case and can be removed or
generalized when evidence demands it.

### Controlled Sessions instead of an Internal Trace Bus

**Chosen approach:** Test-only control drives the real opened-root state and records
public operations, commits, state, work, recovery, and shutdown.

**Alternatives considered:** Real-filesystem-only tests cannot reliably force races,
gaps, overflow, or worker failure.
A pervasive trace bus creates a parallel semantic vocabulary and couples goldens to
internal refactors. A simulated live-root coordinator does not test the orchestration.
Abstracting every clock, filesystem call, scheduler, executor, and queue creates
permanent indirection for test flexibility.

**Rationale:** Controlled sessions expose causal behavior without replacing production
truth or preserving incidental concurrency details.

## Security Considerations

The engine is local and adds no authentication or listener.
Session identities and continuation tokens prevent accidental cross-session use; they
are not credentials and never authorize filesystem access.

Relative paths, registry documents, ignore controls, snapshots, declared counts, request
bounds, and continuation inputs are untrusted at their boundaries.
Path normalization rejects root escape.
Parsers validate lengths and counts before allocation.
Portable diagnostics escape and bound path examples.

Snapshots fail closed on checksum, format, fingerprint, scope, semantic, or root
mismatch and use owner-only permissions where supported.
A controls-on snapshot may serve a controls-off request with the same entry identity on
every route. The loader validates the stored control payload but discards it and
constructs the index directly in the requested blind scope.
That projected index cannot overwrite the stronger snapshot.
A controls-off snapshot cannot serve a controls-on request; that direction scans cold or
misses under `stale_ok`.

## Operational Concerns

### Monitoring

Operations report bounded work categories that distinguish filesystem observation, index
rows visited, rows returned, maintained-index work, waits, and recovery.
Performance evidence records platform, host, filesystem, and cache regime; shared CI
does not impose wall-clock pass/fail thresholds.

### Logging

Core returns typed state and bounded issues rather than logging application policy.
Adapters may log lifecycle and recovery at their boundary, but do not print unbounded
paths, registry or control-file contents, or row data.
Worker panic and joined-shutdown failure remain explicit terminal outcomes.

### Deployment

`fdu-core` retains a no-default-features build.
Native observation is a build feature; ignore handling and content analysis are always
built and requested at runtime.

### Scaling

Discovery commits, refresh inputs, issues, dirty paths, reads, work, history, and
continuations are bounded.
Repeated exact queries gain commit-maintained structures only after measurement
justifies their mutation and memory cost.
No page retains a historical index image, no subscriber owns an engine queue, and an
idle native observer performs no filesystem work.

## Future Considerations

### Open Questions

- What trust representation and measurements would justify progressively serving a warm
  snapshot while it is revalidated?
- Which network filesystems can support native observation honestly, and which should
  remain explicit refresh-only modes?
- Does a later client justify resumable sort orders beyond structural path order?

### Potential Improvements

- Add mixed-source progressive serving after per-subtree trust and deletion semantics
  have a reviewed composition proof.
- Add maintained projections only when recorded read workloads show that bounded
  on-demand work is insufficient.
- Add portable or persistent continuations only if an external trust boundary requires
  them; do not pre-pay the protocol cost for an in-process handle.
- Generalize fixed control partitions only after a second independent use case exposes
  the shared abstraction.

## Architecture Conformance Checklist

An engine change is sound only if these answers remain yes:

- Do detached and opened lifecycles use one fact and query model?
- Is `OpenedIndex` the progressive API, with private shared state rather than a parallel
  service API?
- Does one shared live state retain all authority for one root?
- Does every observable mutation or lifecycle transition produce one exact atomic
  commit?
- Is impact derived from effective changes rather than requested observations?
- Can every operation state its input, output, and work bounds?
- Does every read identify one coherent version, lifecycle state, source, and coverage?
- Are unknown, capped, stale, reset, gap, unavailable, and terminal states explicit?
- Does a page resume from bounded opened-root state without retaining an old index
  image?
- Does filesystem I/O stay outside index read and write guards where possible?
- Can observation and other optional capabilities be removed without breaking the base
  engine?
- Are scope, execution policy, and query selection still separate?
- Does every cache tier, cache policy, and execution path give the cold answer to the
  same request, apart from provenance?
- Does async adaptation remain outside core?
- Does every adapter translate engine values rather than recreate inventory state?
- Can a complete causal session be recorded without a parallel test-only behavior log?
- Do the command line and existing one-shot surfaces retain their behavior unless a
  separately reviewed product change says otherwise?

## References

- [Architecture index](README.md)
- [fdu design principles](fdu-design-principles.md)
- [fdu surface architecture](fdu-surface-architecture.md)
- [Opened-root implementation and integration plan](../specs/active/plan-2026-08-25-fdu-opened-root-inventory-engine.md)
- [PR #47 design and readiness review](../reports/report-2026-08-25-pr-47-design-and-readiness-review.md)

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
