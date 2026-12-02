# Plan: Core Efficiency and Concurrency for Retained Reads

**Date:** 2026-11-30

**Author:** fdu project, with Claude Opus 5.5

**Status:** Draft, for the maintainer’s review.
Every item keeps each answer identical and makes it cheaper in time, memory, or waiting.
Five items merged into `main` with stack #228’s lower layers at `f7e82cf1` on
2026-12-01, others are in progress on branches, and the rest are not started;
[Item States](#item-states) records where each one stood on 2026-12-02, and the
companion plan’s
[pull request map](plan-2026-11-30-fdu-query-semantics-paging-observation.md#pull-request-map)
which pull request carries each.
Every question this plan raised is decided.
The companion plan,
[query semantics, change following, paging, and observation](plan-2026-11-30-fdu-query-semantics-paging-observation.md),
owns the changes that alter what a read can ask for or return, and holds the
[recommended order](plan-2026-11-30-fdu-query-semantics-paging-observation.md#recommended-order-both-plans)
and the
[decisions](plan-2026-11-30-fdu-query-semantics-paging-observation.md#decisions-both-plans)
for both plans. The evidence behind both is the
[upstream gap ledger](../../reviews/review-2026-11-30-embedder-gap-ledger.md).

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
   twice, the arena holds 74% more slots than entries, and the largest serving
   structure, a recency order of 125 bytes per entry, is maintained on every commit and
   read by nothing.

Each is fixed at its cause: reads take a version pin instead of holding the lock (the
pinned-reads plan, `fdu-dmcv`, which this plan composes with), walks stop materializing
what they reject, and retained state stores each fact once.
It also corrects how a read’s work is counted, bounds the journal polls that cost more
than the engine work they carry, and lists opened discovery on macOS through the bulk
reader one-shot scans already use.

None of this changes an answer.
In particular, A3 serves `recent` in whatever order the view answers.
The companion plan’s G9 decided that order (Q2): when the caller chooses no sort, files
no rule ignores rank first on every route, and any explicit sort is exact order by its
key (2026-12-01). #235 implements it.
The items apply to every caller that retains an index: the command line’s one-shot
reports (the walk improvements), the Python `Index` API, and opened roots, whether
one-shot jobs or long-lived services.

## Use Case

An interactive file browser is the motivating case: a host that opens a root once and
serves a lazily expanded folder tree, per-folder breakdowns, recent files, a quick-open
file list, and filtered views from it, while discovery and then observation keep
committing. Metabrowser is such a host, and its integration measured everything below.
That integration is being closed and will be rebuilt on fdu once the items it depends on
land, as Metabrowser’s plan
([jlevy/metabrowser#1003](https://github.com/jlevy/metabrowser/pull/1003), merged as
`1f362faf`) lays out, so no item here exists for its current composition: each one
stands on its own for any caller, and an item whose only measured demand is that
composition waits under
[Awaiting a Second Caller or a Measurement](#awaiting-a-second-caller-or-a-measurement).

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
- Unfiltered `types` and `families` over an opened root cost their output, and `recent`
  over any index costs the directories it must visit, not a pass.
- `Work.rows_visited` reports rows examined, and the work ceiling refuses only reads
  that would examine more than their allowance.
- The opened index retains each fact once: from 733 B/entry toward roughly 350 B/entry,
  with no unread maintained structure.
- A Python page costs its rows, and a change poll can be bounded by the caller.
- Opened discovery lists through each platform’s fastest reader.
- Each item is a strict improvement: identical answers, goldens, and parity, with every
  speed or memory claim measured under
  [the performance loop](../../guides/performance-loop.md) on a job that reads through
  an fdu surface.

## Non-Goals

- **Changing an answer or adding a query.** Selection predicates, row shapes, symlink
  accounting, tallies, recency ranking, paging, change following, and observation are
  the companion plan’s.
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

The measurements were taken on fdu 0.6.0 (`4450be7`, whose `crates/` differ from `main`
at `9d6dba3` only in pytest configuration) on a shared 4-CPU Linux host, CPython 3.13,
over synthetic trees of 51,105 and 301,105 entries.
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
The read shapes are one host’s, but the stall depends only on how long a walk holds the
guard, which any filtered report on a large root does.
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

The engine is 7% of the call; the binding and decoding rows are fdu’s, and the last row
is the host’s own.
Change polls have the same shape: a poll returns every retained commit
as dictionaries then dataclasses, 10,000 to 25,000 changes per poll during discovery, at
about 26 µs per change: 775 ms of decoding to follow discovery at 51k and 2.6 s at 301k.

### Where the memory goes

Live heap of an opened index, settled after discovery, from the integration
retrospective:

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

The totals are the measured live heap.
The component rows are a separate attribution, structure by structure, and they do not
partition the totals: they sum to 42.9 MB and 227.9 MB, about 757 B/entry, a few percent
above the measured totals, so they are estimates of each structure’s share.
The live-heap probe measures each change against the totals, not the rows.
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

Seven items, each stated as its general API shape across `fdu-core`, the command line,
and Python; why any caller gains; what is retained and how it is updated; and how it is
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

Phase 1’s work is on `claude/wip-wt-fdu-lock`, based on `main`, which now holds stack
#228’s lower layers; it takes later work by merging, never by rebasing.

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
leave at most one chunk spare, which is A6 for opened roots.
This answers `fdu-r27g`, which deferred any change to the single-writer lock until
contention was measured.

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
Each cost in the table above has its own fix; #227, merged, carries the first three, and
the rest are open:

- `RootRead::new` reuses the path it already holds (the portable key in an opened root,
  an incrementally built native path in a detached one) instead of rebuilding and
  re-escaping it per entry (#227).
- The control lookup moves from per entry to per directory, where the fact lives (#227).
- `recent` keeps a bounded set of the best `limit` keys instead of sorting every file
  (#227).
- A filtered `recent` still builds an owned row for every listed entry and copies the
  survivors; it builds rows only for the survivors (`fdu-gz6f`). Item 5 removes the walk
  for unfiltered `recent` altogether.
- Glob matching iterates components without allocating (`fdu-uat2`).
- `ignored=exclude` prunes each ignored subtree as the walk reaches it, and
  `ignored=only` walks only below ignored heads, instead of adding passes (`fdu-uat2`,
  once callgrind shows where the passes are).

The walk is shared report machinery, so the command line’s `--include`, `--since`, and
`--min-size` reports and Python’s `Index.report` gain wherever they pay the same costs.

**Retained:** nothing new in any of the three.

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
#224 carried this item and merged into `main` on 2026-12-01 with its review fixes
(`fdu-izps`): each section’s charge checked before the section is built, a walked tree’s
shaping charged by the rows it reads, and an uncharged measurement pass in a files-only
tree over a partial index.
One follow-up from its last review is open: a `volumes` view’s capacity pass is counted
at the read’s version rather than the one it ran at (`fdu-5ao5`).

**Why any caller gains:** the ceiling refuses only a read that would exceed its
allowance, raising the largest root a filtered report answers at `MAX_PAGE_WORK` by up
to 2 times, and `Work` becomes a measurement a caller can compare across providers and
versions.
A walk that measures subtrees is still charged two passes (`opened/read.rs:434`
at the stack top `43c0ae32`), so for a single filtered tree view the ceiling does not
rise.

**Retained:** nothing.

**Verified:** a counting walk asserts `rows_visited` equals rows examined for every view
and selection shape; a predicted refusal reports zero; the opened-root session goldens
change only in work values, each reviewed.

Unfiltered reports keep a pass per view, and `extensions` is charged its entries though
it reads the interned tally, until item 5 serves them from maintained state and charges
`maintained_index_work`. Once reads walk a pin, pages keep `MAX_PAGE_WORK` and reports
get their own documented maximum, re-derived from what it then protects (Q10, decided
2026-12-01, `fdu-9q1b`).

### 4. A Python Row Costs Its Fields

**Rows as tuples.** The binding hands each opened row across as one nested tuple in the
dataclasses’ field order, and `fdu.opened` builds the same frozen, slotted dataclasses
positionally, without re-validating what the engine produced.
The public types, equality, hashing, `replace`, and `asdict` are unchanged.
The tuple is internal to the wheel: the binding and `fdu.opened` ship together, so a new
row field changes both in one release.
This is the row half of `fdu-1yxw`.

**Why any caller gains:** decoding was most of a Python page’s cost, and every page of
every opened read pays it.

**Retained:** nothing; pages are owned values.

**Verified:** a field-by-field test against facts each fixture fixed; installed-wheel
tests; the public-loop benchmark (`fdu-88o1`) with inventory size and result size varied
independently.

A columnar page accessor waits for a second caller; see
[Awaiting a Second Caller or a Measurement](#awaiting-a-second-caller-or-a-measurement).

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
- `recent` descends best-first over the newest-file times every directory already
  maintains, on both clocks and in both partitions: it visits directories in order of
  their newest file and stops once its `limit`-th row is newer than every unvisited
  directory. It reproduces the view’s order: before #235, time descending then path,
  whatever an entry’s ignored state; after it, the decided ranking (G9, Q2), in which
  files no rule ignores fill the bound first when the caller chooses no sort.
  Under that ranking the descent visits unignored bounds first, which the maintained
  partitions make free, but stating the demotion is not free.
  #235’s `ignored_demoted` counts every ignored file that orders ahead of the page’s
  last row, and the per-directory roll-ups hold newest times and partition counts, not
  counts above a time, so the descent also visits every ignored file newer than the last
  row. After a dependency install that is most of the installed tree; at worst it is one
  pass over the ignored partition, never more than today’s walk.
  The opened-root ledger jobs (`fdu-u9mr`) measure it, and Q13 weighs it.
  The same descent serves an explicit time sort over regular files, which Q2 makes time
  order alone (`recent --sort time`, or `files --sort time --kind file`): it reads the
  `all` partition’s maxima and counts no demotion, so only the first of Q13’s worst
  cases applies. Two kinds of request keep the walk with bounded selection that #227
  left. A reversed one, of `recent` or of a time sort, lists oldest first (`row_order` in
  `query_report.rs` reverses the sorted rows), and newest-file maxima do not bound that
  order. A time sort that lists directories or other kinds needs times the maxima leave
  out: they cover descendant files, not directories’ own times (`RollUp` in `index.rs`).
  The descent needs no global order, serves change time and modification time alike (the
  [time basis](../../architecture/fdu-engine-architecture.md#core-models) promises that
  either clock reads the same fast paths), and works over every index, detached ones
  included. `recent_files`, which is keyed by modification time alone and read by
  nothing, is then no longer maintained: 125 B/entry and its commit work.
  If the descent’s measured worst cases (one wide directory of equally recent files, and
  the ignored files newer than the last row that the demotion count visits) miss the
  bound, the order is kept instead, one per clock, sharing A4’s paths (Q13).
- `exact_name_by_directory` is retired unless a view is shown to need a key the semantic
  type tally cannot give; a declared exact name already has its own type identity.
- Window counts and `ages` keep their single pass, which is the floor.

**A6, fit the arena** (`fdu-5d6e`). Wherever bulk construction ends (a walk, opened
discovery, a snapshot load), the arena shrinks to its length plus bounded headroom, or
is reserved once from a known count.
Measured gap: 101 B/entry at 301k. For opened roots, pinned reports (`fdu-p7q1`) then
replace the single vector with chunks.

**A5, a smaller slot** (`fdu-xp09`). `EntryId` gains a niche so `Option<EntryId>` stops
costing 24 bytes, revisions and generations become `u32` with the wrap argument stated
beside them, and the name moves behind a thin pointer: 136 toward about 96 bytes per
slot. This is H22, with the name half of H19 and H20, from `fdu-prph`, applied to the
slot both lifecycles share.
A compile-time size assertion holds the result.

**A4, one string per name and per path** (`fdu-moka`). `PortablePath` holds `Arc<str>`;
one name allocation is shared by the entry, its parent’s child map, and
`portable_children` whenever the portable spelling equals the native one (valid UTF-8
without `%`); a recency key, if one survives A3, shares the path.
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

An impact poll loses nothing a reread cannot recover: a path whose kind changed is in
its commit’s impact, and its `Lookup` answers the new kind.
Exact changed paths separate from ancestors, and a removal named by its root, change
what a dirty path means; they are the companion plan’s G2, decided on 2026-11-30 (Q4,
jlevy/fdu#215’s decision 9), and extend the impact detail.

**Why any caller gains:** a follower that rereads by impact, which is what the journal
is for, stops decoding thousands of change records it discards, and a poll’s GIL hold is
bounded by the caller rather than by journal occupancy.

**Retained:** nothing; the journal is unchanged.

**Compatibility:** `ChangeRequest` is an exhaustive struct with public fields that
callers build as struct literals, so adding a field is a breaking Rust change
(`cargo-semver-checks` reports `constructible_struct_adds_field`). Q3 decided
(2026-11-30) to take that break once: the public-types step in the
[recommended order](plan-2026-11-30-fdu-query-semantics-paging-observation.md#recommended-order-both-plans)
makes `ChangeRequest` `#[non_exhaustive]` with a constructor before this item, so its
two fields, and later ones, are additive.
The same step marks what a poll returns, `ChangeOutcome` with its `Changes` and `Reset`
variants and `ChangePoll` (#242 at `3c100e9b`), so an impact poll’s answer, whether a
new outcome or a new field, is additive too.
In Python the two keyword arguments with defaults are additive.

**Verified:** concatenated bounded polls equal one unbounded poll; an impact poll’s
union equals the union of the full commits’ impacts; reset and close behave identically;
the opened-root sessions gain one bounded-poll scenario.

### 7. Opened Discovery Lists Through the Platform’s Bulk Reader

**Shape:** no API change.
Opened discovery lists each directory through the reader a one-shot scan uses on the
same platform: `linux_dents` on glibc Linux, as today, and the `getattrlistbulk` reader
(`scan/macos_bulk.rs`) on macOS, where opened discovery today reads a directory and then
stats each entry (`fdu-5ymf`, jlevy/fdu#215’s F16).

**Why any caller gains:** every surface that opens a root on macOS reads each
directory’s entries and metadata in bulk, as one-shot scans already do, so it should
reach complete coverage sooner; the measurement below decides whether it does.

**Retained:** nothing.

**Verified:** identical facts, partial-coverage results, and opened-root session goldens
on macOS; an opened-discovery ledger job records the effect in macOS cells under the
performance loop, since nothing measures opened discovery on macOS today.

### Awaiting a Second Caller or a Measurement

Two items rest on measurements of one host’s read pattern.
Each comes back only under the condition stated, which the maintainer decided on
2026-12-01 (Q14, Q18).

**U11, one walk for one read** (`fdu-9zjw`). When one opened read carries several report
projections that each need a selection walk, they would share one traversal and test
each selection per entry, with no API change.
The cost U11 removes is fdu’s own: a read bundles up to `MAX_READ_PROJECTIONS`
projections so they answer at one version, and each filtered report among them walks the
root. But its only measured demand is one host’s grouped and navigation reads, no fdu
surface sends several differently selected reports in one read, and cheaper general
items remove most of that cost first: pinned reports take the walks off the writer, A3
serves the unfiltered tallies, U6 scopes a report to its subtree, and a group tally (the
companion plan’s G15) answers a grouped breakdown in one walk.
**Comes back when** the opened-root ledger jobs show a read of several filtered reports
still dominated by repeated walks after those land (Q14).

**A columnar page accessor** (`fdu-g20s`). An additive accessor would return a page’s
fields as columns for callers that process many rows and want no per-row objects.
Its motivation was a host materializing a 50,000-row catalog on every read, which is
host-side work by this plan’s non-goals, and rows as tuples (item 4) already removed the
decoding layer. **Comes back when** a second caller, or an fdu surface, processes whole
pages in bulk and an installed-wheel job (`fdu-88o1`) shows per-row objects dominate its
cost (Q18). It then needs a lossless path encoding, the page’s version and coverage, and
no lock held while the caller iterates, as `fdu-g20s` sets out, with plain columns
before packed buffers.

### Trade-offs Decided Later

| # | Change | Why later |
| --- | --- | --- |
| B1 | Arena-packed entries with `u32` permutation orders, 40–60 B/entry (`fdu-prph`, `fdu-f67r`) | A storage rewrite with O(n) inserts in huge directories; decide once A3–A6 and pinned reads are measured |
| B2 | A different global allocator in the wheel | glibc kept 150 MiB after a 133 MB transient, but an allocator choice affects every embedder |
| B3 | A smaller default journal | 4.6 MB constant at 301k; a smaller one means more resets for a slow consumer |

## Item States

A snapshot as of 2026-12-02, with `main` at `e5f51285`, where #243 upgraded tbd to
0.12.1, which changes no item; stack #228’s lower six layers merged into `main` on
2026-12-01 at `f7e82cf1`. Each bead carries the live state.
The measured figures above are evidence of cause, not promised results.
Wall-time effects of the merged layers are unrecorded (see
[Testing Strategy](#testing-strategy)).

| Item | Bead | Branch or PR | State |
| --- | --- | --- | --- |
| 1. Pinned reads | `fdu-dmcv`; phases `fdu-p7q1`, `fdu-v19o`, `fdu-rztb` | Plan on `claude/fdu-read-guard`; phase 1 work on `claude/wip-wt-fdu-lock`, based on `main` | Its own plan: phase 1 in progress, phases 2 and 3 not started |
| 2. A1, select before materializing | `fdu-pcgd` | jlevy/fdu#222 | Merged into `main` |
| 3. Work accounting | `fdu-me3z`; review fixes `fdu-izps` | jlevy/fdu#224 | Merged into `main`, review fixes included |
| 3. Volumes capacity pass counted at its own version | `fdu-5ao5` | None | Not started; from #224’s last review |
| 2. A2, classification without allocation | `fdu-qt5b` | jlevy/fdu#225 | Merged into `main` |
| 4. Rows as tuples | `fdu-6cmy` | jlevy/fdu#226 | Merged into `main` |
| 2. A7, selected report walks | `fdu-q5e0` | jlevy/fdu#227 | Partial: #227, merged into `main`, carries three of six fixes |
| 2. A7, glob matching and ignored passes | `fdu-uat2` | None | Not started |
| 2. A7, rows only for `recent` survivors | `fdu-gz6f` | None | Not started |
| Ledger jobs for opened roots | `fdu-u9mr` | None | Not started; lands before or with A3 |
| 5. A3, serve or retire maintained state | `fdu-6wo3` | None | Decided (Q13); not started |
| 6. Bounded change polls | `fdu-bxrr` | None | Not started; after the public-types step (Q3, `fdu-o7xt`, open as #242) |
| 5. A6, fit the arena | `fdu-5d6e` | `claude/fdu-memory-1-arena-fit` (`8ef2db2d`) | In progress; opened roots also covered by `fdu-p7q1` |
| 5. A5, a smaller slot | `fdu-xp09` | `claude/fdu-memory-2-slot-diet` (`a20034c3`) | In progress |
| 5. A4, shared strings | `fdu-moka` | `claude/wip-wt-fdu-mem` (`39b5d892`, unreviewed snapshot) | In progress |
| 3. A report maximum once reads walk a pin (Q10) | `fdu-9q1b` | None | Decided; after pinned reports |
| 7. Opened discovery on macOS | `fdu-5ymf` | None | Not started |
| U11, one walk for one read | `fdu-9zjw` | None | Parked by decision (Q14) until a measurement |
| Columnar page accessor | `fdu-g20s` | None | Parked by decision (Q18) until a second caller |
| B1–B3 | None | None | Deferred |

Those five pull requests were layers of stack #228 above #218, and merged with it.
Work found beside them belongs to other plans:

- The release-packaging plan owns the Python packaging gaps (`fdu-q81h`, `fdu-8fu0`).
  #236, merged into `main` at `6deb48af`, fixed the sdist that failed on new Rust
  (`fdu-470s`) and made the pinned Rust 1.100 the toolchain floor; with that floor it
  also adopted let chains, under the Rust engineering quality plan (`fdu-hs34`). A
  free-threaded wheel is `fdu-8fu0`.
- `fdu-ytra` moves the watch layer to notify 9 after it clears the cool-off on
  2026-12-05, keeping what #219 and #220 still need.

## Implementation Plan

The epic is `fdu-360v`. Two phases, each one stack of reviewable pull requests.
Phase 1 shortens every walk, which is also the only relief for the lock until pinned
reports land. Phase 2 shrinks retained state and speeds opened discovery on macOS. The
pinned-reads plan (`fdu-dmcv`) removes the dependence of commits on reads in its own
stack, interleaved with Phase 2 as stated below.
The companion plan’s
[recommended order](plan-2026-11-30-fdu-query-semantics-paging-observation.md#recommended-order-both-plans)
places these items among the other plan’s.

### Phase 1: Reads Cost What They Admit

- [x] A1: admit flat and aggregate candidates before building rows (`fdu-pcgd`, #222).
- [x] Work accounting: charge a filtered report the rows it reads (`fdu-me3z`, #224),
  with its review fixes (`fdu-izps`).
- [ ] Count a `volumes` capacity pass at the version it ran (`fdu-5ao5`).
- [x] A2: rows share registry strings and size their paths once (`fdu-qt5b`, #225).
- [x] Rows cross the binding as tuples (`fdu-6cmy`, #226).
- [x] A7, first part: paths in place, per-directory control lookups, bounded `recent`
  selection (`fdu-q5e0`, #227).
- [ ] Ledger jobs that read an opened root through fdu’s surfaces (`fdu-u9mr`), before
  or with A3.
- [ ] A7, rest: glob matching without allocation and ignored pruning (`fdu-uat2`); rows
  only for `recent` survivors (`fdu-gz6f`).
- [ ] A3: serve `types`, `families`, and `recent` from retained state, in the view’s
  order, counting the demotion Q2 states, and a newest-first time sort over regular
  files in time order alone; retire `recent_files` and `exact_name_by_directory` unless
  measurement keeps them.
- [ ] Bounded and impact-only change polls, after the public-types step (Q3).
- [ ] A report work maximum of its own once reads walk a pin (`fdu-9q1b`, Q10), after
  pinned reports.

### Phase 2: Smaller Retained State

- [ ] A6: fit the arena where bulk construction ends (`fdu-5d6e`).
- [ ] A5: a smaller slot (`fdu-xp09`).
- [ ] A4: one shared string per name and per path (`fdu-moka`).
- [ ] Opened discovery through the bulk reader on macOS (`fdu-5ymf`).

Conditional, as stated under
[Awaiting a Second Caller or a Measurement](#awaiting-a-second-caller-or-a-measurement):
U11 and the columnar accessor.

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
- **Workloads from fdu’s surfaces.** The deciding jobs read through fdu, not through one
  host’s read mix: a command-line filtered report and a `--watch` repaint, Python’s
  `Index.report`, an opened root’s paged listing, a change follower that rereads each
  commit’s impact, and opened discovery (`fdu-u9mr`). No stack layer has recorded such a
  job yet: their timings came from synthetic trees on a loaded four-core VM, so the
  stack’s pull requests claim only the figures their tests guard (allocation and
  instruction counts), and recorded comparisons follow the jobs.

## Rollout Plan

No public API is removed.
Item 6 adds two fields to `ChangeRequest`. Per Q3, the public-types step makes it
`#[non_exhaustive]` with a constructor first, and marks `ChangeOutcome` and
`ChangePoll`, in the minor release that carries #235, whose changelog names that break
once; the two fields and an impact poll’s answer are then additive in Rust, and in
Python its two keyword arguments with defaults are additive.
`Work` values change meaning to match their documentation, which the changelog states.
Retiring `recent_files` and `exact_name_by_directory` changes no public type.
The command line’s output is unchanged throughout.

## Decisions

The decisions both plans depend on are numbered in one list, in the companion plan’s
[Decisions (Both Plans)](plan-2026-11-30-fdu-query-semantics-paging-observation.md#decisions-both-plans),
and every one is decided: Q1 to Q23 each as recommended, Q24 as an embedder’s review
recommended, and Q25 and Q2’s option A chosen among options.
This plan’s items depend on these:

- **Q2, recency ranking (2026-11-30; `--sort` strict, 2026-12-01):** A3’s descent serves
  the ranked order and counts the demotion it states, and serves an explicit
  newest-first time sort over regular files in time order alone.
- **Q3, how public types evolve (2026-11-30):** the public-types step lands before item
  6\.
- **Q10, the report work maximum once reads walk a pin (2026-12-01):** reports get their
  own documented maximum; pages keep `MAX_PAGE_WORK`.
- **Q13, one recency order or none (2026-12-01):** the best-first descent, retiring
  `recent_files`, unless its measured worst case exceeds the bound.
- **Q14, U11 (2026-12-01):** parked until the ledger jobs show repeated walks dominating
  a read.
- **Q18, the columnar accessor (2026-12-01):** parked until a second caller.

## References

- Pinned reads: `plan-2026-11-30-fdu-pinned-reads.md`, on branch `claude/fdu-read-guard`
  until it merges
- [Query semantics, change following, paging, and observation](plan-2026-11-30-fdu-query-semantics-paging-observation.md)
- [Upstream gap ledger](../../reviews/review-2026-11-30-embedder-gap-ledger.md)
- [Opened-root inventory engine](plan-2026-08-25-fdu-opened-root-inventory-engine.md)
- [Engine architecture](../../architecture/fdu-engine-architecture.md)
- [Surface architecture](../../architecture/fdu-surface-architecture.md)
- [Design principles](../../architecture/fdu-design-principles.md)
- [Performance frontier research](../../research/research-2026-08-10-performance-frontier.md)
- jlevy/fdu#215, the embedder’s proposed changes: F7, F9–F11, F14, F16, F17
- Beads: `fdu-360v` (epic), `fdu-dmcv` (pinned reads), `fdu-a0cf`, `fdu-r27g`,
  `fdu-xhge`, `fdu-1yxw`, `fdu-g20s`, `fdu-88o1`, `fdu-u9mr`, `fdu-prph`, `fdu-f67r`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
