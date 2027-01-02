# fdu Surface Architecture

## Overview

fdu answers directory-inventory questions through three surfaces.
This document owns their package boundaries, public responsibilities, parity contract,
and the boundary between the synchronous engine and an interactive application.

The rules themselves are stated in [the design principles](fdu-design-principles.md)
under *One Engine, and Surfaces That Cannot Disagree With It*.
[The engine architecture](fdu-engine-architecture.md) owns retained facts, commits,
serving lifecycles, paging, and shutdown.
This document explains how those engine capabilities reach users without acquiring a
second implementation.

## Choose a Python API

The Python package exposes four entry-point groups over one Rust engine.
They describe how a caller obtains and retains answers, separately from the three
distribution surfaces below:

| API | Choose it for |
| --- | --- |
| Report API: `fdu.report()` | One answer per invocation or job, from a summary to a detailed report |
| Graph API: `fdu.prepare_graph()` | Reuse a prepared inventory for a file report and metadata or multi-language code structure (Python, JavaScript/JSX, TypeScript/TSX, Rust, Lean 4) in `fdu.graph/1` JSON or JSON Lines |
| Index API: `fdu.open()` / `fdu.scan()` | Prepare an index once, reuse queries, and control refresh; supports content analysis and cache policy on open |
| Progressive API: `fdu.opened.OpenedIndex.open()` | Read during discovery, consume bounded pages, or follow changes; useful for offline jobs and interactive applications |

Keep discovery, analysis, reconciliation, observation, querying, and shutdown in Rust.
Python should own application policy, send coarse control/query requests, and receive
selected answers. New per-file capabilities belong in `fdu-core`, not Python traversal,
aggregation, or per-entry callback loops.
Minimize both boundary frequency and returned volume; a giant export is not justified
merely by making one call.
The graph API prepares an immutable inventory even when the same input could answer a
stand-alone report without retaining it.
The caller can join a report and several exports against one capture.
Its file output methods stream from Rust into a new destination, so large graph exports
avoid a Python object per record.
A metadata export reads the retained facts.
A structure export runs pure-Rust `StructureExtractor` implementations from
`StructureRegistry` (gated behind the `structure` build feature) over verified source
bytes, emitting declarations, written relationships, and per-file coverage.

Complete Python materialization remains a supported deliberate choice for custom logic
or small datasets.

## The Three Surfaces

| Crate or package | What it is | Who uses it |
| --- | --- | --- |
| `fdu-core` | The engine. Scanning, the index, the cache, queries, and rendering. | Rust callers, and the other two surfaces |
| `fdu` | The command line, plus a re-export of the engine | Anyone running `fdu`, and `cargo add fdu` |
| `fdu` (PyPI) | The Python binding, over the same engine | Python callers, and `uvx --from fdu fdu` |

`fdu-core` is authoritative.
The other two present it; neither may know something it does not.

The engine has two additive serving lifecycles:

- The index API (`Index`) waits for the requested scan, reconciliation, and analysis
  work before returning an owned native index.
  Its status records any incomplete coverage.
  Repeated queries and manual refresh operate on that retained value.
- The progressive API (`OpenedIndex`) returns shared native state while cold discovery
  proceeds and exposes bounded reads, change polling, refresh, prioritization, optional
  observation workers, and joined close.

One-shot `report()` prepares an answer without promising to retain an index.
Query-bound watch (`Watch`) starts an independent live session from a copy of an
`Index`. Iteration applies verified updates and drives persistence; `Watch.report()`
reads only the latest applied state and does not drain pending events or update the
original `Index`. The Rust CLI’s `--watch` uses the same `watch_session::Session`.

These paths use the same facts, reducers, mutation rules, query vocabulary, and runtime
type registry. The ownership and concurrency rules are in
[the engine architecture](fdu-engine-architecture.md).

### Why the Packages Are Shaped This Way

`fdu` is the package a user installs with `cargo install fdu`. It carries the binary and
re-exports the engine, which means `cargo add fdu` also gives a library caller the whole
API: one name to know either way.
`fdu-core` exists so that the command line can depend on the engine *as an external
crate*, which is what makes the boundary real.

Two published Rust crates, and no more; `fdu-py` is built only into the Python package.
The Python binding needs the command line reachable as a library: its console script
compiles `run_process` into the extension module, so `fdu` is a library as well as a
binary.

## How the Boundary Is Enforced

The command line cannot reach a private item, because `crate::` does not resolve across
a crate boundary. That converts a reviewer’s diligence into a compile error.

`make lib-only` adds the dependency half:

```shell
tree="$(cargo tree -p fdu-core --all-features --prefix none)" || exit 1
! printf '%s\n' "$tree" | grep -qE '^(clap|anyhow) '
```

`--prefix none` is required here: without it `cargo tree` indents dependencies with
`├── `, so `^clap` matches nothing and the check can never fire.
Capturing the dependency tree before testing its contents preserves a failing
`cargo tree` status.
A pipeline’s status is its last command’s, so piping that failure straight into `grep`
would report success having checked nothing.

The engine must not acquire the command line’s dependencies, including argument parsing
or its styling types.
Rendering is an engine capability available to library callers.

## How Public Rust Types Evolve

A capability reaches the other surfaces through `fdu-core`’s public types, so how those
types grow decides whether each new capability is a breaking release.
A public type that a planned change will extend is `#[non_exhaustive]` from its first
release, with a constructor where callers build it.
Adding a field to an exhaustive struct, or a variant to an exhaustive enum, breaks every
caller that builds or matches it, so each later item would break callers again.
fdu took that break once, for every type a planned item names a new field or variant
for, in the release that carries the `recent` ranking (decision Q3, `fdu-o7xt`); a type
born non-exhaustive never needs it.

- A request type gets a constructor for its required fields, or `Default` when every
  field is optional, and callers set its other public fields after it.
  A variant callers build is non-exhaustive only with a constructor function, since
  nothing outside the crate can build it otherwise; a non-exhaustive enum still lets
  callers build each of its variants.
  A field added later to such a variant is set through a new constructor that takes it:
  outside the crate a built variant’s field is reached only through a pattern
  (`if let … = &mut`), never assigned by name as a request struct’s is.
- A returned value, and an enum that gains variants, is non-exhaustive, as is each of
  its variants with named fields that a later field may extend.
- A list of an enum’s values is a slice (`ViewSpec::ALL`), not an array, whose length is
  part of its type, and `make semver-check` does not report that break.
- A wire label lives on the engine type (`IssueKind::as_str`), and so does a class a
  binding maps by (`Error::is_request_bound`), written as a match with no wildcard so a
  new variant does not compile until it is classified.
  A binding that decodes labels by value is held to the engine’s list by a test
  (`IssueKind::ALL` through `contract()`), because a wildcard arm compiles whether or
  not the binding is behind; the list is declared with the enum, so it cannot miss a
  variant. The binding’s own wildcard arms raise rather than guess, and a test in the
  engine matches each such enum without one and names the binding function a new variant
  must reach.
- An option goes where adding it is additive: a per-view or per-query setting, such as
  an extension level or a tree’s node budget, goes on `query::Selection`, not on a
  `ViewSpec` variant callers build, nor on `query::Query`.

Types nothing plans to extend stay exhaustive, so callers keep building them as struct
literals: `query::Query`, `PageRequest`, and `ReadRequest` among them.
Adding a field to one is a break its release names, and `make semver-check` reports it.
So is replacing a type or changing a signature, which no marking makes additive.
Decision Q3 of [the query-semantics plan](https://github.com/jlevy/fdu/pull/223) lists
the planned breaks the step leaves out, each named by the release that makes it.

## How Agreement Is Enforced

`tests/golden/*.tryscript.md` records complete command-line product sessions.
The same applicable corpus is replayed against the Python surface through a shim
(`tests/parity/py/parity_cli.py`) that serves fdu’s argv using only the public Python
package. A wrapper around the binary would not exercise the Python API.

Cases the Python API cannot own, such as the Rust argument parser’s help or a static
document not shipped in the wheel, are declined explicitly by name in `run-parity.mjs`.
The harness asserts that every other golden participates.
It never relies on a remembered session count, which would become stale as the corpus
grows.

The shim prints through `Report.render`, which calls the same Rust renderer the command
line does. Parity therefore proves that the Python API builds the same request and takes
the same path as the command line.
It does not compare the Python models with the rendered formats, and it does not compare
a warm answer with a cold one.

Parity checks agreement after the fact.
[Model Every Key Concept Explicitly, in One Place](fdu-design-principles.md#model-every-key-concept-explicitly-in-one-place)
asks for it by construction: one request model and one answer shape in the engine, which
each surface parses into and serializes from.
The request half follows that model: both surfaces fill one surface-neutral
`RequestSpec`, `Request::build` parses it, and each renders whatever refusal comes back
through its own `AxisNames`, so a grammar, a default, and a rule that relates one axis
to another are each stated once.
The answer uses one ordered value traversal for JSON, JSON Lines, and YAML, and the
Python models decode that same report shape.
Parser-backed conformance tests compare all machine formats, including adversarial
strings and lossless raw paths.
[The explicit core models plan](../specs/active/plan-2026-09-17-fdu-explicit-core-models.md)
records the model and its acceptance checks.

Differences land in `tests/parity/deviations-python.diff`, committed and reviewed like
any golden.
Each is matched against a named class in `scripts/parity-classes.mjs`, and *a
difference matching none fails the run*.

A class is a claim about the API and needs the same scrutiny as changing behaviour.
When one stops explaining anything it is deleted rather than kept: its matcher would
still match, so it would silently absorb the next real regression.

### What Deviation Classes Mean

- **Each surface names its own parameter.** There is no `--view` in Python, so its
  diagnostics name the parameter: `tip: show it: --view code` is
  `tip: show it: view code`. Everything after the label is byte-identical.
- **Bound and analysis tips name the same setter.** The one bound tip lifts every bound
  that hid something, as flags on one command line (`--depth=all --limit=all`) or as one
  call’s keyword arguments (`depth=all, limit=all`), and `full`’s omitted-views tip is
  `tip: include them: --analyze all` or `analyze all`; the matchers accept exactly those
  translations.
- **Output carrying walk telemetry.** The report envelope deliberately excludes it, so a
  `Report` cannot reproduce the performance footer or a note quoting bytes read.
- **The same rule in each surface’s knob names.** `--scan-depth` against `max_depth`,
  from one constant with the names substituted; `--gitignore-budget` against
  `control_budget`, `--ignored=only` and `--no-gitignore` against `ignored=only` and
  `read_controls`, and the other pairs `KNOBS` in `parity-classes.mjs` elides, from
  `AxisNames`.
- **Discovery surfaces.** `--docs` and `--skill` are static documents, and
  `--install-skill` writes the second to disk; `--version` names the surface
  deliberately, which is what keeps the artifact non-empty.

## One Behavioural Difference Worth Knowing

`fdu.report()` and `fdu.open()` are not the same contract, and the difference is
observable.

`open` retains an index and participates in caching under its delivery policy: useful
for a caller asking many questions.
Snapshot writes depend on cache policy, completeness, and the work performed.
`report` runs the command line’s one-shot contract, retaining the least state the
request needs.
Under the default `CachePolicy.AUTO` a metadata report writes no snapshot,
and an unfiltered summary is answered by a transient tier that retains no index,
classifying each entry against `.gitignore` as it counts it when observation is on.

Choosing `open` for a single question can retain and cache state that a one-shot report
would not retain, which a later `stale_ok` read can see.
Use `report` for the command line’s one-shot policy and `open` when a retained index is
needed.

The two also differ on content views, for the same reason.
`report` builds its own basis, so `Query(views=(View.CODE,))` runs the code analyzer,
exactly as `--view code` does on the command line.
An index holds the analyzers it was opened with for every read it serves, so
`index.report` never adds one: the same query on an index opened without `code` raises
`InvalidArgumentError` naming the analyzer.
The rule is the request model’s (`Request::build` against `Request::read`), not either
surface’s, so a Rust caller meets the same split.

Both observe `.gitignore` by default, as the command line does, and each surface turns
it off its own way: `--no-gitignore`, `ScanOptions(read_controls=False)`, or
`ScanConfig::read_controls`. That keeps one default snapshot scope across all three, and
it is why a selection by ignored state is refused by the same rule everywhere, in each
surface’s names for the two knobs.

## Machine Output Schemas

Machine output names its schema in a `schema` field: at the top of a JSON or YAML
document, in the first record of JSON Lines, and on every watch stream record.
Goldens expose changes in serialized output.
Review those changes against the published contract using the
[schema version rubric](../guides/release-process.md#machine-output-schema-versions).
The engine defines these identifiers so that every surface emits the same string.
Report, watch, and cache identifiers live in
[`report_format`](../../../crates/fdu-core/src/report_format.rs), and the graph
identifier lives in
[`graph_writer`](../../../crates/fdu-core/src/graph/graph_writer.rs).

| Schema | Document | Constant |
| --- | --- | --- |
| `fdu.report/15` | A report over one root or several, including `section_versions`, its request, status, per-tier provenance, honest `symlinks`/`others`/`incomplete_dirs`/`children_complete` roll-ups, canonical `portable_path`, and any requested metric units, which list rows and tree nodes carry as measure objects per population; over several roots, `roots` beside a null `root`, a tree `total` and `trees`, and a `root` position on rows, errors, and refusals | `REPORT_SCHEMA` |
| `fdu.stream/3` | A watch run’s `change` record, with `op` of `upsert`, `remove`, or `invalidate`: one per applied change under the `files` view, and every invalidation | `STREAM_SCHEMA` |
| `fdu.cache/4` | Cache status, a fact about the cache directory rather than about a tree, with the identity of every tier each store holds and one `content` entry per analyzer unit’s sidecar | `CACHE_SCHEMA` |
| `fdu.graph/1` / `fdu.graph/2` | Language-extensible batch metadata and code-structure graph exports (Python, JavaScript/JSX, TypeScript/TSX, Rust, Lean 4) from a prepared capture, as JSON or JSON Lines; unfiltered exports emit `fdu.graph/1`, while filtered or single-pass metric-enriched exports negotiate `fdu.graph/2`. [Graph extraction](../guides/graph-extraction.md) | `GRAPH_SCHEMA`, `GRAPH_SCHEMA_V2` |
| `fdu.capabilities/1` | Scan-free machine-readable engine capability descriptor (`fdu --capabilities --format json\|yaml`, Python `fdu.capabilities()`) declaring supported schemas, build features, graph modes and dialects, core vocabularies, and default extraction limits | `CAPABILITIES_SCHEMA` |

Each schema family versions independently.

One iterative field walk in `report_format.rs` feeds JSON, JSON Lines, and YAML sinks;
the command line writes those sinks directly to its output stream.
Python builds its public models by parsing the same JSON rendering.
Change records and cache status have writers of their own.
The declared field presence rules, renderers, and goldens under `tests/golden/` hold the
wire shape together.

## Python Result Ownership

Python is both a distribution surface and a typed library over the native engine.
The standalone Rust executable requires no Python runtime; the PyPI console script uses
a small Python launcher into the same native command-line implementation.

Both the index API (`Index`) and progressive API (`OpenedIndex`) retain their inventory
in Rust. `Index` returns after the requested preparation and lets the caller control
refresh; incomplete scans remain visible in its status.
`OpenedIndex` allows reads during progressive discovery and owns optional background
observation, coherent reads, paging, and change lifecycles.
Observation runs only when explicitly requested.
Query-bound `Watch` is a convenience for repeating a fixed metadata query with
selection-filtered changes.
Python `Index.watch()` starts an independent copy with its own report/persistence
policy. Iteration applies updates and drives persistence; reports snapshot applied state
without draining pending events or changing the original index.
A watch’s relative-time selection windows stay fixed after query construction, while
report ages use the instant of each report call.

Selection, aggregation, ordering, and reconciliation remain engine operations.
`OpenedIndex` owns ongoing discovery and optional observation: Python submits control
and query requests, reads selected projections, and polls changes.
Per-file traversal and maintenance do not require Python callbacks or exported metadata
objects. The boundary is coarse operations and requested results, rather than one
crossing per indexed file.
A summary or bounded page can therefore keep Python conversion small even when the
native inventory is large; native discovery and query costs still belong to the engine.
Exact change consumption under discovery or heavy churn can return more information, so
the abstraction does not promise low result volume for every workload.

### Choosing an API for a New Application

Use the Report API for one answer per job or invocation.
For one final metadata summary, request only `View.SUMMARY`: under the default cache
policy, an unfiltered full-population request without analyzers can use a compact
reduction that retains aggregates and control information without a per-file index.
Filters, analysis, stale delivery, or snapshot requirements can require retained index
state.
If an appropriate index or session already exists, query it rather than rescan for
a summary.

Use the Index API for repeated queries over explicitly prepared state and
caller-controlled refresh, especially when content analysis or cache policy is required.
Its inventory stays unchanged between explicit refreshes.
An `Index` returned by `fdu.open(..., stale_ok=True)` cannot refresh or start a watch;
reopen with `stale_ok=False` for filesystem verification and subsequent refresh.
Prefer the Progressive API for a long-lived metadata service or when early results,
bounded paging, scoped refresh, or ongoing changes are needed.
Its current delivery is cache-off with no content analysis.
Offline jobs can use `observe=False` (the default), wait for required discovery
coverage, inspect partial/limit outcomes, and consume and release pages.
An early partial aggregate is not a final whole-tree summary, and discovery can
invalidate continuations.

Use the Graph API (`fdu.prepare_graph()` / `PreparedGraph`) when a batch consumer needs
one immutable `snapshot` identity shared across an ordinary report (`report()`) and
streaming `fdu.graph/1` or negotiated `fdu.graph/2` metadata (`write_metadata()`,
`write_metadata_to()`) or multi-language code-structure (`write_graph()`,
`write_graph_to()`) exports over one or several disjoint roots.

Application versus script and summary versus detail do not by themselves select an API.
All four entry-point groups provide useful current contracts; no deprecation is
recommended. Internal consolidation should preserve analysis/cache capabilities,
explicit-refresh behavior, coverage and parity, and avoid measured performance
regressions. Improving conversion, GIL release, and watch copying is independent of
removing a public API.

### Lifecycle and Result Detail

Lifecycle is one choice: request one report, prepare an `Index` before querying it,
prepare an immutable `PreparedGraph` for streaming graph exports, or read from an
`OpenedIndex` while discovery and optional observation proceed.
Result detail and representation are a separate choice.
`Index.total()` and `rollup()` can return small summaries; an `OpenedIndex`
`ReportProjection` can eagerly materialize a large report.
For either API, Python conversion follows the objects, bytes, and representation
returned, while native query preparation has its own cost.

More detailed results give the caller flexibility to process data in Python, at the cost
of allocation, copying, and retention.
Complete exports remain supported when the caller needs them, with no silent truncation.
Native selection and aggregation avoid exporting the input rows to Python, but still
incur engine work. Performance depends on cache state, enabled analyzers, selection,
projection, lifecycle, and the measured workload.

Public reports currently construct a complete JSON rendering of the selected answer,
decode dictionaries and lists, and build typed Python models eagerly.
The returned report retains both the wire graph and an immutable native rendering
handle. `as_dict()` additionally copies its nested containers.
Scalar values can be shared, so these representations do not imply a fixed memory
multiplier. Tree and flat opened pages also allocate a list of rows, each a nested
positional tuple decoded straight into typed Python values without re-checking its
fields. Neither path is a zero-copy export.
Python `Report.render(JSONL)` returns a complete string.

Paging trades more calls and cursor handling for smaller responses.
It can reduce time to the first usable page and peak Python retention when consumed
pages are released; retaining every page accumulates Python memory.
Complete consumption still pays the total conversion cost.
Page row and work caps are operation bounds, not a byte-memory guarantee, and
`ReportProjection` has its own work allowance rather than the page row cap.
Continuations depend on the current engine version and can be invalidated; they do not
preserve a historical inventory for complete export.

The [Python and Rust review](../reviews/review-2026-10-13-python-rust-boundary.md)
records current conversion costs, integration tradeoffs, and measurement gaps.
A supported render-only native handle is proposed there; it is not a current public API.

### Current Copy and Sharing Behavior

There is no public zero-copy inventory, page, or report-data export today.
Moving an owned Rust value into a Python handle or sharing native state through `Arc`
avoids an inventory transfer, but does not expose its storage as a Python buffer.

| Path | Native ownership and copies | Python allocation |
| --- | --- | --- |
| `open()` / `scan()` | Move the owned Rust index into its handle | A handle, without one Python metadata object per file |
| `OpenedIndex` ownership | Shared native authority; native handle clones share state | A native handle, without an exported inventory |
| Opened Tree/Flat/Lookup | Construct owned requested rows and path/attribute values, not borrowed views of live entries | Positional row tuples in a list, then typed models; ordinary models do not retain the temporary tuples |
| Aggregate/state | Owned small answers and envelopes | Small dictionaries and models; no per-inventory-row export |
| Reports | Own the selected projection; opened conversion additionally clones the selected report | Rust JSON string converted to Python string, decoded containers, and models; wire graph and native report remain retained |
| `Report.as_dict()` | No further native report clone | Copies every nested dictionary/list container; immutable keys and scalar values can remain shared |
| Changes | Copy matching retained commits into an owned response | Materialized change dictionaries and typed batches, not views into the journal |
| Query-bound `Index.watch()` / `Watch.report()` | Clone the inventory into an independent session; each report snapshots that inventory before projection; due persistence can snapshot it too | Watch creation returns a handle; its reports then use the eager report pipeline |

The serialized report string is an intermediate, not another permanently retained
representation. Ordinary pages release their raw conversion containers after decoding,
while `Report` deliberately keeps its wire graph.
A native inventory clone copies owned entries and collections but can still share `Arc`
resources. These differences prevent a fixed memory multiplier or a claim that every
returned value is copied byte for byte.

The implementation boundaries are `PyIndex` and `PyOneShot` in
[`lib.rs`](../../../crates/fdu-py/src/lib.rs), page/report conversion in
[`opened_binding.rs`](../../../crates/fdu-py/src/opened_binding.rs), and `_copy_json`
and `Report` in [`_models.py`](../../../crates/fdu-py/python/fdu/_models.py).
Query-bound watch snapshots are explicit in `Session::report` and
`IndexHandle::snapshot`.

Future improvements are tracked independently: native/lazy report ownership
(`fdu-5ve4`), query-bound watch snapshots (`fdu-xhge`), optional bulk buffers or
columnar export (`fdu-g20s`), and public-boundary measurements (`fdu-88o1`). Opened rows
cross as positional tuples rather than dictionaries; change conversion can be simplified
the same way after measuring its temporary containers (`fdu-1yxw`). A packed immutable
batch may copy data once from the index and then share its finished buffers with Python
without another data copy.
That would make that handoff zero-copy, not the entire query.
Any such API needs explicit lifetime after refresh/close, release ownership,
retained-memory accounting, and lossless path/version/coverage semantics.
It must not keep a live index read lock for an arbitrary Python consumer lifetime.

### Rationale and Binding Practice

A coarse language boundary amortizes call overhead and avoids creating Python objects
for facts an application never consumes.
Keeping selection and aggregation beside the native inventory also gives them the
engine’s ordering, coverage, and version semantics without rebuilding those rules in
Python. Zero-copy export is one possible optimization for consumers that need bulk data;
avoiding an unnecessary export is the ordinary goal.

For example, an opened root holding 200,000 files can answer a maintained aggregate or a
100-row page without constructing 200,000 Python metadata objects.
This describes result conversion, not a guarantee that Rust examines only 100 candidates
or finishes within a fixed time.
Projection and selection determine native preparation cost.

When adding or changing a Python capability:

1. Put inventory work and its semantic request/result types in `fdu-core`. Python
   validates and submits a coarse request; it does not walk files, invoke a callback per
   entry, or reconstruct roll-ups from exported rows.
2. Keep retained state behind a native handle.
   Repeated queries can use `Index`; progressive and live clients can use `OpenedIndex`
   projections and state/change polling.
   A caller repeating a fixed metadata query can use `Watch` and consume its iterator to
   apply updates. Handle reset and version invalidation explicitly.
3. Return the information the caller requested: aggregates, selected rows, bounded
   pages, or changes. Release consumed pages when complete enumeration need not remain in
   Python. Do not confuse a row cap with a byte cap or a work estimate with a deadline.
4. Preserve explicit complete-result paths for callers that need Python-side processing.
   State their materialization and retention costs; do not silently truncate an
   enumeration. With the current eager row/model representation, larger results create
   and retain more Python objects.
5. Separate native work from Python-object construction.
   Release the GIL while native computation and blocking waits can run without Python
   objects, preserve borrowing and lock-order rules, and then convert the selected
   answer. Current report exceptions are recorded in the boundary review; synchronous
   calls still need application-owned adaptation when used from an event loop.
6. Verify native/Python answer agreement and installed-wheel behavior.
   Benchmark the complete public call, including conversion and teardown, with inventory
   size and result size varied independently.
   CLI throughput alone cannot validate this boundary.

These rules guide the convenient path; they do not require every caller to minimize
allocations or prohibit complete exports.
The costs should follow a deliberate request.

## Interactive Client Boundary

The Python package mirrors the opened lifecycle with synchronous operations.
Native index scanning/reconciliation, explicit opened operations, and watch waits
release the GIL. Query-bound watch startup, some report preparation and rendering,
implicit final-reference teardown, and Python result construction currently hold it.
The package does not add an async runtime or hide long-lived polls in Python’s shared
executor.

An async application adapts that synchronous surface at its own boundary.
That adapter may own an event-loop bridge, root generations, and application cache
invalidation, but it may not become another inventory engine: it does not walk the
filesystem, retain an entry replica, rebuild roll-ups, or invent fingerprint and paging
semantics. The bridge bounds in-flight polls and native results and joins its worker on
close. Cancelling an executor future does not itself cancel native work; the bridge ends
a blocked change poll by cancelling the `ChangeCancel` it passed to that poll, which
returns it idle. Closing an `OpenedIndex` shuts down its shared root for all aliases,
rather than one request.

An explicitly selected adapter fails visibly when its package or API is unavailable; it
does not silently substitute another provider.
Cross-package conformance installs the exact engine revision under test rather than
using a moving branch or sibling source checkout.

The file-type registry is a value a caller supplies, not a constant the engine hides,
and that makes it a three-surface capability rather than a flag.
The engine parses the shared registry document itself and derives the identity it
reports from the parsed content, so a caller cannot assert one identity beside different
rules. Parsing it costs the standalone command no dependency: the profile has a narrow
reader in the engine rather than a general-purpose configuration library, and the
compiled default registry remains the answer when no document is supplied.

The command line does not need to expose every lifecycle immediately.
“The command line invents nothing” means a CLI capability must come from the engine; it
does not require every additive library capability to become a default flag before a
client has proven it.

## Future Considerations

### Python Boundary Roadmap

Correctness comes first.
Establish installed-wheel measurements alongside API work and before making performance
claims; later optimization depends on that evidence.
Preserve snapshot/version identity, coverage, lossless paths, ownership, close behavior,
and cross-surface parity throughout.
This roadmap improves the supported APIs and does not plan to deprecate Index.

| Priority | Improvement | Acceptance | Tracking |
| --- | --- | --- | --- |
| First | Share deep-tree decoding and move owned opened reports into their handles | Deep reports decode across lifecycles without recursive cloning; immutable report identity and parity hold | `fdu-v80c` |
| First | Detach native report work, watch startup, blocking joins, and implicit final-reference teardown where safe | Competing Python threads progress; borrowing, lock order, and joined shutdown remain correct | `fdu-rlqg` |
| Alongside API work | Establish an installed-wheel public-loop benchmark baseline | Inventory size and result size vary independently; conversion, teardown, memory, and responsiveness are measured on identified artifacts | `fdu-88o1` |
| Next, guided by evidence | Support render-only or lazy immutable reports | Unused models and wire graphs need not be built; requested typed values and independent `as_dict()` copies remain correct | `fdu-5ve4` |
| Conditional on measurement | Reduce query-bound watch inventory copies | Fixed-query, selection-filtered, iteration-driven behavior, report identity, safe persistence, and writer progress remain intact | `fdu-xhge` |
| Conditional on measurement | Simplify page and change conversion | Fewer temporary representations preserve exact ordering, path/coverage/version values, and bounded operation semantics | `fdu-1yxw` |
| Optional, demand and evidence required | Add packed buffers or columnar export | Explicit lifetimes, release ownership, retained-memory accounting, and lossless semantics; consumers do not hold live index locks | `fdu-g20s` |
| Optional API evaluation | Evaluate explicit verification of a cached Python `Index` | Opening stays snapshot-only; verification requires explicit intent; preserve cache policy, immutable prior reports, and truthful partial/failure status; measure reopening and overlapping-inventory costs before choosing an API | `fdu-l9jh` |

There is no public zero-copy data export today.
A future buffer handoff may share finished storage with Python while still requiring
native packing and row/path copies first.
The [boundary review](../reviews/review-2026-10-13-python-rust-boundary.md) owns the
findings, detailed tradeoffs, and measurement matrix.

### Open Questions

- Which opened-lifecycle capabilities should eventually receive an explicit CLI
  presentation, without changing the default one-shot command?
- When another language binding is justified, which parts of the parity harness can be
  replayed unchanged and which differences are intrinsic to that language?
- Which interactive clients, if any, need a stronger bridge than a bounded blocking
  change poll adapted at the application boundary?

### Potential Improvements

- Reduce deviation classes whenever public types can carry the missing information
  directly.
- Expand cross-surface lifecycle conformance beyond the installed-wheel smoke tests that
  already cover opened projections, continuations, refresh, history, and shared close.

## References

- [Architecture index](README.md)
- [Design principles](fdu-design-principles.md): the rules and their rationale
- [Engine architecture](fdu-engine-architecture.md): facts, ownership, commits,
  lifecycles, reads, paging, and shutdown
- [Python CLI parity](../specs/done/plan-2026-08-21-fdu-python-cli-parity.md): the
  harness and what it found
- [The command line on the public API](../specs/done/plan-2026-08-22-fdu-cli-on-the-public-api.md):
  the crate split and the test-shim decision

## List Selection and Presentation

The metadata default view is List, whose automatic human format is the existing bounded
directory tree. Core `ReadSpec.format` and `Query.format` resolve projection before
reading; CLI and Python forward the choice.
Flat Paths/Long and machine List requests materialize matching rows; ordinary unfiltered
Tree keeps its maintained roll-up path.
Full keeps its bounded digest.
The Files preset uses name ordering and the Tree preset presents structured hierarchy
output. Explicit Paths/Long overrides Tree presentation.

Directory report rows measure eligible subtrees before name/kind/size/age selection.
Exclusions win across covered contents; nested matches remain separate rows while
aggregate totals count their union once.
Raw native entries continue to expose inode attributes.
Every flat row carries signed optional age relative to one request instant.
A detached Report owns only its requested projection: serialization cannot recover rows
folded out of a tree, so incompatible re-rendering fails instead of returning a partial
inventory as complete.
The core renderer returns a Result; Python maps it to its existing invalid-argument
boundary.

The [machine-output reference](../../machine-output.md) owns field definitions, formats,
and coverage interpretation.
The [usage guide](../../usage.md) owns command examples.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
