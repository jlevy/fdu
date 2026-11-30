# Plan: Core Efficiency and Concurrency for Retained Reads

**Date:** 2026-11-30

**Author:** fdu project, with Claude Opus 5.5

**Status:** Draft, for the maintainer’s review.
Every item keeps each answer identical and makes it cheaper in time, memory, or waiting.
Several items are in progress on branches and none has merged;
[Item States](#item-states) records where each one stands.
The companion plan,
[query semantics, paging, and observation](plan-2026-11-30-fdu-query-semantics-paging-observation.md),
owns the changes that alter what a read can ask for or return.

## Overview

A retained index answers many questions after one walk.
That is fdu’s central bargain, and it holds only while answering a question costs far
less than the walk did.
Measured under a long-lived host, three things break the bargain:

1. **A read holds the index guard for its whole walk.** No commit can land while a
   selected report runs, and a writer-preferring lock then holds back every later read.
   A one-file commit took 1.1 s behind a looping `recent` report at 301,105 entries,
   against 0.15 ms with no reader.
2. **A selected read costs 50 to 160 times the floor per entry.** Rows are built before
   the selection is tested, classification allocates, paths are re-escaped from scratch,
   and `recent` sorts every file to return fifty.
3. **The opened index costs 733 bytes per entry.** Names are stored three times, paths
   twice, the arena holds 74% more slots than entries, and the largest single structure,
   a recency order of 125 bytes per entry, is maintained on every commit and read by
   nothing.

Each is fixed at its cause: reads take a version pin instead of holding the lock (the
pinned-reads plan, `fdu-dmcv`, which this plan composes with), walks stop materializing
what they reject, and retained state stores each fact once.
It also corrects how a read’s work is counted, and bounds the two Python crossings that
cost more than the engine work they carry: row decoding and journal polls.

None of this changes an answer.
It applies to every caller that retains an index: the command line’s one-shot reports
(the walk improvements), the Python `Index` API, and opened roots, whether one-shot jobs
or long-lived services.

## Use Case

An interactive file browser is the motivating case: a host that opens a root once and
serves a lazily expanded folder tree, per-folder breakdowns, recent files, a quick-open
file list, and filtered views from it, while discovery and then observation keep
committing. Metabrowser is such a host, and its integration measured everything below.

What such a host needs from fdu is general:

- A read that answers from one version without stopping the writer.
  Discovery commits once per directory and observation commits continuously, so a read
  that blocks commits stalls the very freshness the host opened the root to get.
- Read cost proportional to what the read returns, or to one pass at worst, so a live
  update does not cost a second per keystroke on a large root.
- Memory proportional to the facts retained, so a host with several roots open is not
  dominated by duplicate strings.
- A language-boundary cost proportional to the rows used, and change polls bounded in
  size.

Nothing here is specific to a browser.
A command-line `--watch`, a Python job polling an opened root, and a service answering
reports over a cached index all pay the same costs today.

## Goals

- With the pinned-reads plan, a commit never waits for a read’s walk, and a read still
  answers from one version.
- A selected report costs at most one pass, pruned where the selection allows, at a
  per-entry cost near the `ages` floor, on every surface that walks.
- Unfiltered `types` and `families` over an opened root cost their output, and ranked
  `recent` over any index costs the directories it must visit, not a pass.
- `Work.rows_visited` reports rows examined, and the work ceiling refuses only reads
  that would examine more than their allowance.
- The opened index retains each fact once: from 733 B/entry toward roughly 350 B/entry,
  with no unread maintained structure.
- A Python page costs its rows, without the decoding that is half a catalog read today,
  and a change poll can be bounded by the caller.
- Each item is a strict improvement: identical answers, goldens, and parity, with every
  speed or memory claim measured under
  [the performance loop](../../guides/performance-loop.md).

## Non-Goals

- **Changing an answer or adding a query.** Selection predicates, row shapes, symlink
  accounting, tallies, paging, and observation are the companion plan’s.
- **A new maintained index.** The opened-root plan admits a maintained structure only
  with measured work it removes; this plan serves from structures that exist and retires
  one that no read uses.
- **An arbitrary-filter index.** A filtered report stays one bounded pass, as
  [the approved index set](plan-2026-08-25-fdu-opened-root-inventory-engine.md#approved-native-index-set)
  decided.
- **Arena-packed entries, a different allocator, or a smaller default journal** (B1–B3
  below). Each is a trade-off, decided after this plan’s strict improvements are
  measured.
- **Host-side work.** A host that mirrors the index, holds every page it reads, or
  memoizes answers by version is the host’s to fix, and fdu should not accommodate it.

## Background

The measurements were taken on fdu 0.6.0 (`4450be7`, whose `crates/` equal `main` at
`9d6dba3`) on a shared 4-CPU Linux host, CPython 3.13, over synthetic trees of 51,105
and 301,105 entries.
Causal claims rest on load-independent counts: allocations, callgrind instructions per
entry, and live heap bytes.
Wall times moved by up to 2× under load and are quoted as ratios.
They locate causes; the performance loop decides what is kept.

### The read guard

`IndexHandle` keeps the index behind one `RwLock`. `opened::read` answers every
projection inside one read guard, which is how a read is coherent at one version.
The lock’s own documentation assumes “reads are field lookups rather than queries that
walk”, and
[the engine architecture](../../architecture/fdu-engine-architecture.md#reads-queries-and-paging)
promises that a read performs “no unbounded scan or sort while holding the guard”.
A report with a selection walks every entry under that guard.

One thread looping a read, a second timing a one-file commit, and a third timing a
`Lookup`:

| Read looping | Entries | Read | Commit, median | `Lookup`, p95 |
| --- | ---: | ---: | ---: | ---: |
| None | 51,105 / 301,105 | n/a | 0.15–0.22 ms | 0.11–0.27 ms |
| Navigation-shaped bundle | 51,105 | 783 ms | 764 ms | 842 ms |
| Navigation-shaped bundle | 301,105 | 6.8 s | 6.8 s | 6.8 s |
| `recent`, limit 50, two reports | 301,105 | 1,130 ms | 1,095 ms | 1,195 ms |

A commit waits out the walk in progress; a `Lookup` stalls when it queues behind that
waiting commit. A committing writer slowed 10 to 23 times while reads looped.
The query-bound watch has the same shape: `IndexHandle::snapshot` clones the whole index
under the guard for each report (`fdu-xhge`).

### Where a selected read spends its time

Instructions per entry on a 21,105-entry tree, against the one-pass `ages` view:

| Report | instr/entry | At 301k | Dominant cost |
| --- | ---: | ---: | --- |
| `ages` (floor) | 120 | 16 ms | One pass over retained facts |
| `types` | 6,400 | 299 ms | Classification from the path (45%), path joins (38%), a control lookup per entry (15%) |
| `summary` with `since` | 8,000 | 450 ms | `RootRead::new` re-escaping each path (94%) |
| `recent`, limit 50 | 4,900 | 359 ms | An owned `FileRow` per file, then a full stable sort |
| `tree` with `include` | 13,700 | 593 ms | Glob matching allocating per call (56%) |
| `tree` with `ignored=exclude` | 15,700 | 721 ms | Three passes |
| `types` with `ignored=exclude` | 19,300 | 820 ms | Three passes plus classification |

Opened `Flat` and `Aggregate` reads built every visited entry’s whole row (a native
path, a re-escaped portable path, and up to five classification strings) before
`EntrySelection::admits`, which reads only the portable key, kind, attributes, and
ignored state. A prototype that admits first took a selected `Aggregate` from 53 ms to
3.4 ms at 51k and from 548,461 allocations to 10.

### Where a Python read spends its time

A repeated 50,000-row catalog read through `fdu.opened`:

| Layer | ms | Share |
| --- | ---: | ---: |
| Engine traversal, selection, and rows | 63 | 7% |
| Binding: three dictionaries per row | 140 | 16% |
| `fdu.opened`: dictionaries re-validated into dataclasses | 437 | 49% |
| Host conversion and accumulation | 258 | 29% |

The engine is 7% of the call.
A prototype handing identical records over as columns returned them in 122 ms.
Change polls have the same shape: a poll returns every retained commit as dictionaries
then dataclasses, 10,000 to 25,000 changes per poll during discovery, at about 26 µs per
change: 775 ms of decoding to follow discovery at 51k and 2.6 s at 301k.

### Where the memory goes

Live heap of an opened index, settled after discovery:

| Component | 51k | 301k | B/entry at 301k |
| --- | ---: | ---: | ---: |
| Arena slots, 136 B × capacity | 8.9 MB | 71.3 MB | 237 (136 if fitted) |
| Entry names | 2.9 MB | 16.9 MB | 56 |
| Per-directory child maps (second name copy) | 5.1 MB | 29.0 MB | 96 |
| `portable_children` (third name copy) | 5.2 MB | 29.1 MB | 97 |
| `portable_entries` (full path) | 5.8 MB | 33.8 MB | 112 |
| `recent_files` (full path again; read by no projection) | 6.4 MB | 37.6 MB | 125 |
| Roll-ups and semantic tallies | 5.4 MB | 5.6 MB | about 5 KB per directory |
| Journal (4 MiB budget) | 3.2 MB | 4.6 MB | constant |
| **Total** | **41.7 MB** | **220.8 MB** | **733** |

The arena’s capacity was 524,288 slots for 301,105 entries.
A detached index of the same tree is about 295 B/entry.
[The performance frontier research](../../research/research-2026-08-10-performance-frontier.md)
(finding 6) measured the detached layout at 490–520 B/entry before later work and placed
an arena-packed floor at 40–60 B/entry.
The opened serving structures were approved with a measured commit cost (1.225× a
detached commit) but no memory price, and three of them are read by no projection:
`recent_files`, `semantic_by_directory`, and `exact_name_by_directory`.

### The work ceiling

A report is refused when its predicted charge exceeds `max_work`, which may not exceed
`MAX_PAGE_WORK`. The prediction charged a filtered report its walk plus one full pass
for each view, although every view shapes the one walk’s retained result, and added that
prediction to `Work.rows_visited`, documented as rows examined.
A refusal reported `rows_visited` equal to `max_work` with no row examined.
In practice a filtered report was charged about twice the root’s entries (102,211 rows
at 50,001 entries), and the ceiling applies per report, so filtered reports were refused
above roughly 500,000 entries, 333,000 for shapes charged three passes, and 250,000 for
a tree with extensions.

## Design

Six items, each stated as its general API shape across `fdu-core`, the command line, and
Python; why any caller gains; what is retained and how it is updated; and how it is
verified.

### 1. Reads Walk a Pinned Version, Not the Lock

This item is its own plan, `plan-2026-11-30-fdu-pinned-reads.md` (epic `fdu-dmcv`), on
branch `claude/fdu-read-guard` until it merges.
That plan owns the options considered, the mechanism, the copy budget, and the tests;
this section records only how it composes with the items here.

In brief: an opened root’s retained state becomes structurally shared, so a read pins
one version under a short guard, at a cost proportional to the index divided by the
chunk size, and walks the pin with no lock held.
A commit copies only what it touches, and only while a pin still shares it; a copy
budget falls back to today’s wait, so transient memory is bounded.
One version per read, continuations, the journal, detached indexes, and the command line
are unchanged. It lands in three phases:

| Phase | Bead | What runs on a pin |
| --- | --- | --- |
| Pinned reports | `fdu-p7q1` | Report projections; paged projections (`Flat`, `Aggregate`, `Tree`, `Continue`) stay under the guard |
| Pinned pages | `fdu-v19o` | The serving orders join the pin, so every projection runs off the guard |
| Shallow copies and other holders | `fdu-rztb` | Directory payloads copy shallowly; `IndexHandle::snapshot` comes from a pin where the index is shared; pins are offered to other `IndexHandle` callers if one needs them |

Three consequences for this plan:

- **Faster walks complement pins; they do not replace them.** Items 2 and 5 shorten the
  common walks, but a glob, a size bound, or a time window over the whole tree still
  visits what it filters.
  Pins make a walk’s length no one else’s latency; items 2 and 5 make it shorter for the
  reader. Until pinned reports land, items 2 and 5 are also the only relief: a read that
  costs a tenth as much holds the guard a tenth as long.
- **Paged projections stay under the guard until pinned pages.** A page is bounded by
  `MAX_PAGE_ROWS` and its work allowance, so the guard it holds is short, but it is not
  pinned until the second phase.
- **Pinned pages follow item 5’s shared strings.** The serving orders are maps keyed by
  portable paths; A4 makes `PortablePath` a shared string and reshapes those maps, which
  is what makes a chunk copy cheap, so `fdu-v19o` lands after A4 (`fdu-moka`).

Pinned reports also replace the single arena vector for opened roots with chunks that
leave at most one chunk spare, which is A6 for opened roots; A6 here covers detached
indexes. This answers `fdu-r27g`, which deferred any change to the single-writer lock
until contention was measured.

### 2. A Walk Costs What It Admits

**A1, select before materializing.** Opened `Flat` and `Aggregate` build a candidate
from the iterated portable key and the retained facts, admit it, and build a row only
for an entry the page returns, reusing the key as the row’s portable path.
No API change. Gains every opened selection read, from any surface.

**A2, classification without allocation.** `NameClassification` and `TypeRule` hold
shared strings, so a row shares its rule’s id, family, group, and declared extension;
the fallback group resolves once per registry; a native path is built in one allocation
sized in advance. Public accessors are unchanged.
Gains every surface that classifies a row: opened rows, report views, and Python.

**A7, selected report walks.** No API change.
Each cost in the table above has its own fix:

- `RootRead::new` reuses the path it already holds (the portable key in an opened root,
  an incrementally built native path in a detached one) instead of rebuilding and
  re-escaping it per entry.
- The control lookup moves from per entry to per directory, where the fact lives.
- `recent` keeps a bounded set of the best `limit` keys and builds rows only for the
  survivors, instead of an owned row per file and a full sort; item 5 then removes the
  walk for unfiltered `recent` altogether.
- Glob matching iterates components without allocating.
- `ignored=exclude` prunes each ignored subtree as the walk reaches it, and
  `ignored=only` walks only below ignored heads, instead of adding passes.

The walk is shared report machinery, so the command line’s `--include`, `--since`, and
`--min-size` reports and Python’s `Index.report` gain wherever they pay the same costs.

**U11, one walk for one read.** When one opened read carries several report projections
that each need a selection walk, they share one traversal and test each selection per
entry. No API change; a read bundling a grouped view of up to `MAX_READ_PROJECTIONS`
selections then costs one pass, not one per selection.

**Retained:** nothing new in any of the four.

**Verified:** generated-selection tests hold each read to its old definition (build
every row, then admit) at every page size; allocation guards in
`tests/opened_read_allocations.rs` hold rejected entries to zero allocations; the golden
corpus, Python parity, and path-independence are unchanged; per-entry instruction counts
and `make perf-compare` verdicts are recorded for every claimed gain.

### 3. Work Counts What Was Read

**Shape:** a filtered report’s prediction is its walk as performed: its passes over
every entry, plus the costs no retained result changes (a summary’s one row, a `volumes`
view’s passes). Each view’s shaping is charged after the walk by the rows it read from
the walk’s result. `Work.rows_visited` is the rows examined.
A report refused on its prediction reports zero rows visited; one that its shaping takes
over its allowance is refused with the rows it read, as a page past its budget is.
Python’s `Work` carries the same values; the command line reports no opened work.

**Why any caller gains:** the ceiling refuses only a read that would exceed its
allowance, raising the largest root a filtered report answers at `MAX_PAGE_WORK` by 1.5
to 2 times, and `Work` becomes a measurement a caller can compare across providers and
versions.

**Retained:** nothing.

**Verified:** a counting walk asserts `rows_visited` equals rows examined for every view
and selection shape; a predicted refusal reports zero; the opened-root session goldens
change only in work values, each reviewed.

Unfiltered reports keep a pass per view until item 5 serves them from maintained state
and charges `maintained_index_work`. Whether reports should keep `MAX_PAGE_WORK` once
reads walk a pin is an [open question](#open-questions).

### 4. A Python Row Costs Its Fields

**Rows as tuples.** The binding hands each opened row across as one nested tuple in the
dataclasses’ field order, and `fdu.opened` builds the same frozen, slotted dataclasses
positionally, without re-validating what the engine produced.
The public types, equality, hashing, `replace`, and `asdict` are unchanged.
This is the row half of `fdu-1yxw`.

**A columnar page accessor.** An additive accessor returns a page’s fields as columns (a
list per field) for callers that process many rows and want no per-row objects.
Rows stay the default.
It needs a lossless path encoding, the page’s version and coverage, and no lock held
while the caller iterates, the conditions `fdu-g20s` sets; whether a packed buffer earns
its place beyond plain columns is that bead’s measurement.
Native row objects (`#[pyclass]`) are adopted only if they keep every dataclass behavior
callers rely on, which `dataclasses.replace` and `asdict` make unlikely; otherwise they
are recorded as rejected.

**Why any caller gains:** decoding is 49% of a catalog read today, and every page of
every opened read pays it.

**Retained:** nothing; pages are owned values.

**Verified:** a field-by-field test against facts each fixture fixed; installed-wheel
tests; the public-loop benchmark (`fdu-88o1`) with inventory size and result size varied
independently; columns equal the rows they replace.

### 5. Retained State Stores Each Fact Once

Four items.

**A3, serve from retained state or stop retaining it** (the remainder of `fdu-a0cf`’s
first item, and the companion audit’s U5). No API change; work moves from `rows_visited`
to `maintained_index_work`.

- Unfiltered `types` and `families` read the root’s maintained semantic tally, and their
  `ignored=exclude` and `ignored=only` forms read its `unignored` partition and the
  difference: work in distinct types, not entries.
  The walk stays the definition, so a detached index, which keeps no serving state,
  answers identically by walking.
- Ranked `recent` descends best-first over the newest-file times every directory already
  maintains, on both clocks and in both partitions: it visits directories in order of
  their newest file, stops once its `limit`-th row is newer than every unvisited
  directory, and visits unignored bounds before ignored ones, as the ranking requires.
  This needs no global order, serves change time and modification time alike (the
  [time basis](../../architecture/fdu-engine-architecture.md#core-models) promises that
  either clock reads the same fast paths), and works over every index, detached ones
  included. `recent_files`, which is keyed by modification time alone and read by
  nothing, is then no longer maintained: 125 B/entry and its commit work.
  If the descent’s measured worst cases (one wide directory of equally recent files)
  miss the bound, the order is kept instead, one per clock, sharing A4’s paths.
- `exact_name_by_directory` is retired unless a view is shown to need a key the semantic
  type tally cannot give; a declared exact name already has its own type identity.
- Window counts and `ages` keep their single pass, which is the floor.

**A6, fit the arena.** When a detached build returns, the arena shrinks to its length
plus bounded headroom.
For opened roots, pinned reports (`fdu-p7q1`) replace the single vector with chunks,
which is the fit. Measured gap: 101 B/entry at 301k.

**A5, a smaller slot.** `EntryId` gains a niche so `Option<EntryId>` stops costing 24
bytes, revisions and generations become `u32` with the wrap argument stated beside them,
and the name moves behind a thin pointer: 136 toward about 96 bytes per slot.
This is H22, with the name half of H19 and H20, from `fdu-prph`, applied to the slot
both lifecycles share.
A compile-time size assertion holds the result.

**A4, one string per name and per path.** `PortablePath` holds `Arc<str>`; one name
allocation is shared by the entry, its parent’s child map, and `portable_children`
whenever the portable spelling equals the native one (valid UTF-8 without `%`); a
recency key, if one survives A3, shares the path.
Estimated 110 to 160 B/entry, more on real trees with longer names than the synthetic
corpus.

**Why any caller gains:** every opened root, and for A5 and A6 every detached index,
holds the same facts in less memory, and a pin (item 1) has less to share and copy.
The component estimates sum to roughly 350 B/entry for the opened index; the measured
result replaces the estimate.

**Retained:** less of what exists; A3’s descent reads maxima every directory already
maintains.

**Verified:** the live-heap probe reports bytes per entry at 51k and 301k beside each
change; the reference model, the opened-root sessions, and path-independence are
unchanged; A3’s served reads equal the walk on an opened and a detached index of the
same tree, with different work, which is `fdu-a0cf`’s oracle; the recency descent is
property-tested against the walk on generated trees, ties and partitions included.

### 6. A Change Poll Is Bounded by Its Caller

**Shape:** `ChangeRequest` gains `max_commits: Option<NonZeroU32>` and
`detail: ChangeDetail` (`Commits`, the default, or `Impact`). A bounded poll returns the
oldest commits up to the bound and a cursor after the last one.
An impact poll returns the version range, the union of the commits’ impact and dirty
paths (already bounded by `MAX_DIRTY_PATHS`), and the resulting state, without commit
bodies. Python’s `changes` takes the same two arguments.
The command line’s watch drives a session, not the journal, and is unaffected.

**Why any caller gains:** a follower that rereads by impact, which is what the journal
is for, stops decoding thousands of change records it discards, and a poll’s GIL hold is
bounded by the caller rather than by journal occupancy.

**Retained:** nothing; the journal is unchanged.

**Verified:** concatenated bounded polls equal one unbounded poll; an impact poll’s
union equals the union of the full commits’ impacts; reset and close behave identically;
the opened-root sessions gain one bounded-poll scenario.

The other parts of jlevy/fdu#215’s F7 (exact changed paths separate from ancestors, and
a removal named by its root) change what a dirty path means, so they await that issue’s
decision 9 and are not in this plan.

### Trade-offs Decided Later

| # | Change | Why later |
| --- | --- | --- |
| B1 | Arena-packed entries with `u32` permutation orders, 40–60 B/entry (`fdu-prph`, `fdu-f67r`) | A storage rewrite with O(n) inserts in huge directories; decide once A3–A6 and pinned reads are measured |
| B2 | A different global allocator in the wheel | glibc kept 150 MiB after a 133 MB transient, but an allocator choice affects every embedder |
| B3 | A smaller default journal | 4.6 MB constant at 301k; a smaller one means more resets for a slow consumer |

## Item States

States as of this plan.
No item has merged, and the measured figures above are evidence of cause, not promised
results.

| Item | Bead | Branch or PR | State |
| --- | --- | --- | --- |
| 1. Pinned reads | `fdu-dmcv`; phases `fdu-p7q1`, `fdu-v19o`, `fdu-rztb` | `claude/fdu-read-guard` | Its own plan: phase 1 in progress, phases 2 and 3 proposed |
| 2. A1, select before materializing | `fdu-pcgd` | `claude/metabrowser-up-perf-1-select-first` | In progress: committed, no pull request yet |
| 3. Work accounting | `fdu-me3z` | `claude/metabrowser-up-perf-2-report-charge` | In progress: committed, no pull request yet |
| 2. A2, classification without allocation | `fdu-qt5b` | `claude/metabrowser-up-perf-3-classify` | In progress: committed, no pull request yet |
| 4. Rows as tuples | `fdu-6cmy` | `claude/metabrowser-up-perf-4-python-rows` | In progress: committed, no pull request yet |
| 2. A7, selected report walks | `fdu-q5e0` | `claude/metabrowser-up-perf-5-report-walks` | In progress: work in progress |
| 2. U11, one walk for one read | `fdu-9zjw` | None | Proposed |
| 5. A3, serve or retire maintained state | `fdu-6wo3` | None | Proposed |
| 6. Bounded change polls | `fdu-bxrr` | None | Proposed |
| 5. A6, fit the arena | `fdu-g24h` | `claude/fdu-memory-1-arena-fit` | In progress: branch started, nothing committed; opened roots covered by `fdu-p7q1` |
| 5. A5, a smaller slot | `fdu-z5ko` | None | Proposed |
| 5. A4, shared strings | `fdu-moka` | None | Proposed |
| 4. Columnar page accessor | `fdu-g20s` | None | Proposed |
| B1–B3 | None | None | Deferred |

The perf branches build on #218’s head.

## Implementation Plan

The epic is `fdu-360v`. Two phases, each one stack of reviewable pull requests.
Phase 1 shortens every walk, which is also the only relief for the lock until pinned
reports land. Phase 2 shrinks retained state.
The pinned-reads plan (`fdu-dmcv`) removes the dependence of commits on reads in its own
stack, interleaved with Phase 2 as stated below.

### Phase 1: Reads Cost What They Admit

- [ ] A1: admit flat and aggregate candidates before building rows (`fdu-pcgd`).
- [ ] Work accounting: charge a filtered report the rows it reads (`fdu-me3z`).
- [ ] A2: rows share registry strings and size their paths once (`fdu-qt5b`).
- [ ] Rows cross the binding as tuples (`fdu-6cmy`).
- [ ] A7: selected report walks near the floor (`fdu-q5e0`).
- [ ] A3: serve `types`, `families`, and `recent` from retained state; retire
  `recent_files` and `exact_name_by_directory` unless measurement keeps them.
- [ ] U11: report projections in one read share one walk.
- [ ] Bounded and impact-only change polls.

### Phase 2: Smaller Retained State

- [ ] A6: fit a detached index’s arena at build return (`fdu-g24h`).
- [ ] A5: a smaller slot (`fdu-z5ko`).
- [ ] A4: one shared string per name and per path (`fdu-moka`).
- [ ] Columnar page accessor, if `fdu-g20s`’s measurement keeps it.

Ordering with the pinned-reads plan:

- Pinned reports (`fdu-p7q1`) depend on nothing here and should land first, because
  stalls are a service failure and the memory items are savings.
  It and A5 both change the arena, so their branches agree on one order and merge, never
  rebase.
- Pinned pages (`fdu-v19o`) land after A4, which reshapes the maps they share.
- Shallow copies (`fdu-rztb`) follow pinned pages.

## Testing Strategy

Every item is held to the four outcomes of
[Caching Improves Performance, Never Semantics](../../architecture/fdu-design-principles.md#caching-improves-performance-never-semantics):
a faster route must give the cold answer.

- **Old definition as oracle.** Each walk change keeps the previous implementation as a
  test oracle over generated selections and trees until it merges; served reads (A3) are
  compared with the walk over the same index.
- **Goldens and parity unchanged.** The command-line corpus and Python parity must not
  move. The opened-root sessions move only in `Work` values (item 3) and gain scenarios;
  each changed line is read.
- **Concurrency.** The pinned-reads plan owns its concurrency tests; the items here keep
  the deterministic concurrency suite and the opened-root sessions green.
- **Memory and allocation.** Allocation guards hold per-row allocation counts; the
  live-heap probe records bytes per entry; compile-time size assertions hold slot sizes.
- **Speed.** Every speed claim goes through `make perf-compare` and `make perf-record`,
  kept only at a median improvement of at least 3% with the 95% interval below zero.
  None of it is in `make check`.

## Rollout Plan

No public API is removed.
Item 6 adds two optional fields to `ChangeRequest` and item 4 adds an accessor; both are
additive in Rust and Python.
`Work` values change meaning to match their documentation, which the changelog states.
Retiring `recent_files` and `exact_name_by_directory` changes no public type.
The command line’s output is unchanged throughout.

## Open Questions

1. **The report ceiling after pinned reads.** `MAX_PAGE_WORK` bounds a page’s rows and
   GIL hold, and a report’s walk under the lock.
   Once a walk runs on a pin, the second reason is gone, and a filtered report on a root
   above roughly one million entries still cannot be answered at all.
   Recommendation: keep the page bound, and give reports their own documented maximum,
   re-derived from what it then protects (a caller’s latency, which the caller chooses).
2. **One recency order or none.** Recommendation: the best-first descent, retiring
   `recent_files`, unless its measured worst case exceeds the bound; the alternative is
   one order per clock sharing A4’s paths.
3. **Columns or buffers.** Plain columns first; packed buffers only if `fdu-g20s` shows
   a caller that needs them.

## References

- Pinned reads: `plan-2026-11-30-fdu-pinned-reads.md`, on branch `claude/fdu-read-guard`
  until it merges
- [Query semantics, paging, and observation](plan-2026-11-30-fdu-query-semantics-paging-observation.md)
- [Opened-root inventory engine](plan-2026-08-25-fdu-opened-root-inventory-engine.md)
- [Engine architecture](../../architecture/fdu-engine-architecture.md)
- [Surface architecture](../../architecture/fdu-surface-architecture.md)
- [Design principles](../../architecture/fdu-design-principles.md)
- [Performance frontier research](../../research/research-2026-08-10-performance-frontier.md)
- jlevy/fdu#215, the embedder’s proposed changes: F7, F9–F11, F14, F17
- Beads: `fdu-360v` (epic), `fdu-dmcv` (pinned reads), `fdu-a0cf`, `fdu-r27g`,
  `fdu-xhge`, `fdu-1yxw`, `fdu-g20s`, `fdu-88o1`, `fdu-prph`, `fdu-f67r`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
