# Plan: Pinned Reads for Opened Roots

**Date:** 2026-11-30

**Author:** fdu project, with LLM assistance

**Status:** Draft (`fdu-dmcv`). Phase 1 is in progress on `claude/fdu-read-guard`;
phases 2 and 3 are proposed.
Measurements marked *pending* are filled in by phase 1 before review.

## Overview

An opened root answers reads while discovery, refresh, and observation commit changes to
it. Each `read()` holds the index’s read guard while it projects, which is how every
projection in one read answers at one version.
That is the right cost for a read the size of a page: a lookup, a roll-up, a tree page,
a flat page. It is the wrong cost for a read that walks the index, such as a `Report`
with a selection, a `recent` report, or a bundle of reports that a navigation screen
asks for at once. While such a walk runs, no commit can land, and because the standard
library’s `RwLock` makes a newly arriving reader wait behind a waiting writer, every
other read waits behind that commit.

This plan makes the opened index’s retained state structurally shared, so a read can
**pin** one version, at a cost proportional to the index divided by the chunk size, and
walk the pin without holding any lock.
Commits go on against the live index and copy only what they touch.
One version per read, the continuation contract, the journal, and every detached caller
stay as they are.

The plan is written for any caller of an opened root: an interactive browser, an agent
polling a tree, or a service answering several clients.
Each wants the same three things at once: walks that may take as long as they need, a
watcher whose commits land in milliseconds, and point reads that never queue behind a
walk.

## Goals

- A commit never waits for a walking read to finish, and a point read never waits for a
  commit that is waiting for one.
- Every projection of one read still answers at one engine version.
- No caller is worse off in latency, consistency, or memory: walks cost what they cost
  today, detached indexes and the command line are unchanged, and an opened root’s
  steady-state memory does not grow.
- The transient memory a pinned walk causes is bounded, and the bound states itself.
- No second fact model, no per-view incremental maintenance, no `unsafe` code, and no
  new dependency.

## Non-Goals

- **Faster walks.** Selecting before materializing, maintained recency and type orders,
  and allocation-free classification shorten walks (the performance layers’ A1 to A7,
  and the audit’s U5 and U7). This plan makes a walk’s length nobody else’s cost; those
  make it shorter. Neither substitutes for the other.
- **Pages that outlive their version.** A continuation still resumes only at the version
  that issued it, and no continuation holds a pin.
  Whether a page may opt into resuming at its own version (the audit’s U9) is a separate
  product decision; [Phase 3](#phase-3-shallow-copies-and-other-holders-fdu-rztb)
  records what pins would make possible.
- **Mixed-version answers.** Nothing here relaxes one version per read.
- **Detached-index concurrency.** `IndexHandle` callers outside an opened root
  (reconciliation and query-bound watch sessions) keep their current guard; phase 3
  extends pins to them if a caller needs it.

## Background

### What a read holds today

`IndexHandle` wraps one `Arc<RwLock<Index>>`. `opened::read::read` evaluates every
projection of a request inside one `read_with` closure, so they share the guard’s
version. The index module’s own note on that lock assumes reads do not walk: “writes are
short (O(depth) applies) and reads are field lookups rather than queries that walk”
(`index.rs`, `# Concurrency`). The
[engine architecture](../../architecture/fdu-engine-architecture.md#reads-queries-and-paging)
says a read “performs no filesystem I/O and no unbounded scan or sort while holding the
guard”. A `Report` projection is bounded only by its `max_work`, up to `MAX_PAGE_WORK`
rows, and one read may carry `MAX_READ_PROJECTIONS` of them, so a read can visit a
multiple of the whole index under one guard.

### What it costs

Two independent reviews of fdu 0.6.0 (whose engine is the same as `main`’s) measured it
through the Python binding, on a shared four-core machine; read the ratios rather than
the absolute times. One thread loops the read; another times a one-file commit every 20
ms, and a third a `Lookup` every 5 ms.

| Read looping | Entries | Read | One-file commit | `Lookup` p95 |
| --- | ---: | ---: | ---: | ---: |
| None | 51,105 | n/a | 0.22 ms | 0.22 ms |
| Navigation bundle | 51,105 | 783 ms | 764 ms median | 842 ms |
| None | 301,105 | n/a | 0.36 ms | 0.27 ms |
| Navigation bundle | 301,105 | 6.8 s | 6.8 s median | 6.8 s |
| Recent 50, ignored shown | 50,001 | 141 ms | 121 ms median, 199 ms p95 | 148 ms |
| Recent 50, ignored shown | 300,001 | 1,130 ms | 1,095 ms median, 1,427 ms p95 | 1,195 ms |

A writer committing as fast as it can slowed by 10 to 23 times while native reads
looped. A commit waits out the walk in progress, and a `Lookup` stalls when it queues
behind that waiting commit, which is what a writer-preferring lock does.

### Why faster walks do not fix it

The performance layers cut what a walk costs, by ten times or more for the common
shapes. They cannot bound it: a glob, a size bound, or a time window over the whole tree
has to visit what it filters, so some walk is always proportional to the index.
While a walk holds the guard, its length is every other caller’s latency.

## Design

### Requirements

The options below are judged on these, in this order:

1. **One version per read.** Every projection of one read answers at one
   `EngineVersion`, as the architecture promises today.
2. **Continuations.** A record pins a version and a native position, resumes only at
   that version, and fails explicitly when stale; no page retains an old index image.
3. **The journal.** Every commit is published once, in order, with its exact changes.
4. **Memory.** No steady-state duplication of retained state, a stated bound on any
   transient cost, and no conflict with the work shrinking per-entry cost.
5. **Simplicity.** One fact model and one query implementation; nothing a reviewer must
   re-derive per view.
6. **[First Principles](../../architecture/fdu-design-principles.md#first-principles).**
   Sharing changes cost and never answers; every bound states itself.
7. **A strict improvement for every caller.** No caller waits longer, sees a weaker
   answer, or pays more memory than today.

### Options Considered

|  | (a) Pinned versions | (b) Chunked walks | (c) Per-directory copy-on-write | (d) Maintained indexes |
| --- | --- | --- | --- | --- |
| Commit waits for a walk | Never (budget fallback: as today) | Up to one chunk while it restarts; a whole walk once restarts give up | Never | For as long as the shortened walk runs |
| One version per read | Yes, by construction | Restart: yes. Continue: only with per-view delta maintenance | Yes | Yes |
| Walk cost under churn | As today | Up to restarts + 1 walks, or never finishes | As today | Lower |
| Steady-state memory | Lower for opened roots (no growth slack) | Unchanged | Unchanged | Higher (each index is maintained state) |
| Transient memory | Copies of touched chunks, bounded | None | Copies of touched directories, unbounded in directory width | None |
| Change size | Arena container, one pin, the read dispatch | Every walking view becomes resumable | Storage rewrite: entries move into directory nodes | One structure per walk shape |
| Bounds every walk | Yes | Yes, but see above | Yes | No |

**(b) Chunked walks** release and retake the guard between chunks and compare versions.
*Restarting* on a change is consistent but cannot finish under a writer that commits
more often than the walk takes: a 0.8 s walk restarts forever under one commit every 20
ms, and discovery commits continuously.
Giving up after a few restarts and holding the guard for the last attempt makes readers
do several walks and leaves writers waiting for one whole walk in the end, so readers
are worse off and writers no better in the worst case.
*Continuing* across a change leaves the walked part at an older version than the rest.
Making that one version means applying the journal’s exact changes to every view’s
partial result: incremental maintenance for the tree, `ages`, `recent` (a top-k, which
removal cannot be subtracted from), `types`, `extensions`, and each view after them.
That is a second implementation of every view, and the journal truncates, which forces a
restart anyway.

**(c) Per-directory copy-on-write** is option (a) at directory granularity.
The arena addresses entries by slot, so entries would move into per-directory nodes: the
storage rewrite that the memory layers are also reshaping.
A commit under a directory of 100,000 entries would copy 100,000 entries while a walk
held the old one, where a fixed chunk bounds the copy whatever the directory’s width.

**(d) Maintained indexes** serve `recent`, `types`, families, and window counts from
orders and tallies that commits keep current.
They shorten those walks and leave every other selection walking, so they bound nothing
in general.
They belong to the performance layers, and pins make them a question of speed
alone.

**(a) is chosen.** It is the only option that bounds every walk without weakening one
version per read, and its cost falls on the rare commit that lands during a walk rather
than on every read or every commit.
The module note quoted above anticipated it: the commit being the only mutation path
“means escalating later to epoch or arc-swap snapshots stays contained rather than
becoming a rewrite.”

### Pins

A **pin** is an immutable `Index` value at one version.
It shares the live index’s arena chunks by reference count, copies the index’s other
retained fields (scope, controls, the extension interner, lifecycle state, issues), and
leaves out the two things a walking read never reads: the serving orders, which only
paged projections use, and the journal, which only change polls use.
A pin’s `since` therefore answers with truncation, since it retains no history.

A read takes a pin under the read guard it already holds, then releases the guard and
answers its walking projections from the pin.
The table of chunks sits behind one more `Arc`, so taking a pin is one reference count
for the slots plus a copy of the small fields, whose size is set by the distinct
extensions, control files, and retained issues rather than by the entries (*pending*:
measured at 50k and 300k entries).
A writer pays for that table once per pinned version, when it first writes after the
pin: it copies the table of pointers, one per chunk, and goes on in place.
The pin is dropped when the read returns.
No page, continuation, or response keeps one, so the architecture’s “no page retains a
historical index image” stays true.

`Index` destructures every field by name when it builds a pin, so a field added later is
a compile error until someone decides whether a pin shares it, copies it, or leaves it
out.

### The Shared Arena

`Index`’s slot arena becomes an `Arena<Slot>` with two storages:

- **Owned** keeps one `Vec<Slot>`, exactly as today.
  Detached indexes, the detached builder, snapshots, one-shot reports, and the command
  line use it. They never pin, so they take no reference count, no atomic operation, and
  no chunk indirection; their one added cost is a predictable branch per slot access
  (*pending*: measured on the cold-scan and report paths).
- **Shared** keeps slots in chunks of `CHUNK_SLOTS`, each behind an `Arc`. An opened
  root’s index uses it from construction.

A writer reaches a slot mutably only through `Arc::make_mut`. When no pin shares the
chunk, that mutates in place.
When one does, it copies the chunk first and mutates the copy, and the pin keeps the
original. There is no other route to a mutable slot and no `unsafe` code, so a pin is
immutable by the type system rather than by convention.
Each chunk is copied at most once per pinned version: a later commit in the same pinned
epoch finds the copy unshared and mutates it in place.

A one-file commit touches the file’s chunk and the chunks holding its ancestors, whose
roll-ups move. `CHUNK_SLOTS` trades the cost of one copy (the chunk’s slots, with each
name and directory payload in it) against the size of the chunk table a writer copies
once per pinned version (one pointer per chunk); its value and the measurement that set
it live beside the constant (*pending*).

**Memory.** Shared storage keeps one pointer and one reference-count header per chunk,
under one byte per entry at 64 slots a chunk, and never holds more than one partly
filled chunk of spare capacity.
A `Vec` keeps up to half its capacity spare: the memory review measured 524,288 slots
allocated for 301,105 entries, about 101 B per entry.
For opened roots the shared arena therefore replaces the memory layer’s arena fit; the
`Arena` keeps `shrink_to` and `capacity` so a fit written against `Vec` compiles against
both storages.

### The Copy Budget

Copies made while a pin is live are held until the pin drops.
Unbounded, a long walk under a writer that touched every chunk would hold a second copy
of the whole arena, and several overlapping walks at different versions more.
So the shared arena counts the chunks it has copied since it last saw no pin live.
When that count reaches the budget, the next copy waits until every live pin has been
released, which is exactly what a commit does today, then resets the count.

Waiting cannot deadlock: the writer holds the write guard, so no new pin can be taken,
and a pinned walk never takes the index guard, so every live pin finishes.
A pin is never held across a call that commits; debug builds assert it.

The budget is a share of the arena, so it scales with the index it protects (*pending*:
the share, and the copy counts measured for one-file churn and for a reconciliation that
touches every directory).
A copied chunk also copies the child maps of the directories in it, so the budget bounds
chunks rather than bytes.
[Phase 3](#phase-3-shallow-copies-and-other-holders-fdu-rztb) makes a chunk copy
shallow, which makes the two the same.

### The Read Path

1. Validate the request and observe capacity as today.
   The capacity pre-pass, which finds where the root enters each filesystem, walks a pin
   instead of the guard and drops the pin before any filesystem call, so a slow mount
   still holds nothing.
2. Under the read guard: fix the version and state, check `expected`, and answer every
   projection in place, as today, except a report that walks: one whose work charge
   visits rows and whose allowance admits them.
   A report that reads only maintained state, such as an unfiltered summary, costs less
   than a pin, and one its allowance refuses reads nothing, so both answer in place.
   Each walking report is set aside with its position and validated where it stands, by
   the rule its answer applies first (`Request::validate_read` against the basis the
   index holds), so a refusal still ends the read before any later projection consumes a
   continuation, as an in-order evaluation would.
   If any report was set aside, take one pin.
3. Release the guard, answer each set-aside report from the pin with the same work
   charge and limit as today, and return the results in request order.
   A pin holds the same basis, so the validation the answer repeats agrees, and the one
   other refusal a report can make, totals past `u64` across several roots, cannot arise
   over one root.

Phase 1 leaves paged projections under the guard.
Each is bounded by its page (`MAX_PAGE_ROWS`) or its `max_work`, and they read the
serving orders a pin does not carry.
A `Flat` page or an `Aggregate` with a sparse selection can still visit up to `max_work`
rows under the guard; [phase 2](#phase-2-pinned-pages-fdu-v19o) moves them.

### Why Every Read Stays at One Version

1. The guarded projections run under one read guard, during which no commit can land.
2. The pin is built under that same guard, so it is the index at that version.
3. Nothing mutates a pin: every chunk it holds is behind an `Arc` the writer can change
   only by copying, its other fields are its own copies, and `Index` has no interior
   mutability outside test-only counters.
4. A report is a pure function of the index, the request, the instant, and the capacity
   observation
   ([Views Are Readers](../../architecture/fdu-design-principles.md#views-are-readers)),
   and the report path reads neither the serving orders nor the journal.
   So a report over the pin equals the report over the live index at that version, which
   a test checks across report shapes.

### Continuations, the Journal, and Close

- **Continuations** are created and resumed by paged projections under the guard, at the
  guard’s version, exactly as before; a stale one still fails with `ContinuationStale`.
- **The journal** is appended under the write guard by each commit, as before.
  Pins carry none, so a pin adds no journal memory.
- **Close** does not wait for a read in progress today, and a read’s pinned phase is
  part of the read. A read that races close finishes on its pin and holds nothing the
  closing root needs.

### What Each Caller Sees

| Caller | Today | With pins |
| --- | --- | --- |
| A commit during a walk | Waits for the walk | Waits for the pin (*pending*) plus its copies |
| A `Lookup` during a walk | Waits for the walk once a commit queues | Waits at most for a commit |
| A walking read | Its walk | Its walk plus one pin |
| A paged read | Its page | Its page |
| An opened root’s memory | One arena with up to half its capacity spare | One arena, at most one chunk spare; copies only during a pinned walk, bounded |
| A detached index, the command line | Unchanged | Unchanged, one predictable branch per slot access |

## Implementation Plan

### Phase 1: Pinned Reports (`fdu-p7q1`)

This layer.

- [ ] `index/index_arena.rs`: `Arena<T>` with owned and shared storage, copy-on-write,
  the copy budget, and the pin registry, with unit tests of each invariant.
- [ ] `Index` stores its slots in an `Arena<Slot>`; the opened constructor selects
  shared storage.
- [ ] `Index::pin` and `PinnedIndex`, built by exhaustive destructuring.
- [ ] `opened::read::read` answers reports from a pin; `observe_report_capacity` walks
  one.
- [ ] Tests, below.
- [ ] Measurements, below, recorded in this plan.
- [ ] The engine architecture and the index module note describe pins.

### Phase 2: Pinned Pages (`fdu-v19o`)

Move the serving orders into the pin, so `Flat`, `Aggregate`, `Tree`, and `Continue` run
off the guard too, after which the guard only publishes versions and takes pins.
The orders are `BTreeMap`s keyed by portable paths, which cannot share structure, so
this phase gives them chunked sorted storage with the same copy-on-write rule.
It follows the memory layer that makes portable paths shared strings, because that layer
reshapes the same maps and makes a chunk copy cheap.

### Phase 3: Shallow Copies and Other Holders (`fdu-rztb`)

- Put each directory payload behind its own `Arc` in shared storage, so copying a chunk
  never copies a child map and the copy budget bounds bytes exactly.
- Build `IndexHandle::snapshot` from a pin where the index is shared, instead of a full
  clone.
- Offer pins to `IndexHandle` callers outside an opened root if one needs them.
- Decide separately whether a continuation may hold a pin and resume at its own version
  (U9): pins make it cheap to build, while its memory cost lasts as long as a client
  takes to page, which is why it stays a product decision.

## Testing Strategy

- **The arena.** Unit tests: a pin sees every value as it was when taken, whatever the
  writer does after; a write with no pin live copies nothing; a chunk is copied at most
  once per pinned version; owned storage never copies; the budget waits for live pins
  and resets once none are live; a pin dropped on another thread wakes a waiting writer.
- **Pins answer as the live index does.** For a matrix of report shapes over a seeded
  opened index, the report over a pin equals the report over the live index at the same
  version.
- **Commits do not wait.** A test gate holds a read in its pinned phase.
  A commit, a `Lookup`, and a tree page each finish while it is held, and the held
  report then answers at the version it pinned, equal to a report taken at that version.
- **One version per read.** A read that mixes a tree page and a report answers both at
  the version it returns, while a commit lands between its guarded and pinned phases.
- **Continuations.** A continuation issued before a commit still fails as stale after
  it, and a failed report restores the continuations consumed after it.
- **Under load.** Writers commit pairs of changes whose sum is invariant while readers
  loop reports and lookups; every report shows the invariant, so none mixes versions.
- **Unchanged surfaces.** `make check`, the golden corpus, and Python parity pass
  without regenerating a golden.

### Measurements

A probe (`crates/fdu-core/examples/read_guard_probe.rs`) opens a root, waits for
discovery, and runs the reviews’ scenario natively: one thread loops a walking read, one
commits a one-file change every 20 ms, one reads a `Lookup` every 5 ms, and a second
pass commits as fast as it can with and without the walker.
It reports commit and lookup latency (median, p95, maximum), walk time, writer
throughput, pin cost, chunk copies, and live heap bytes, before and after, on the 50k
and 300k corpora (*pending*).

## Open Questions

- The copy budget’s share of the arena, set from the measured copy counts.
- `CHUNK_SLOTS`, set from the measured pin and copy costs.
- Whether a detached `IndexHandle` should convert to shared storage on construction,
  once a caller needs pins there.

## References

- [fdu engine architecture](../../architecture/fdu-engine-architecture.md): reads,
  queries, paging, and continuations
- [fdu design principles](../../architecture/fdu-design-principles.md)
- [Opened-root implementation plan](plan-2026-08-25-fdu-opened-root-inventory-engine.md)

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
