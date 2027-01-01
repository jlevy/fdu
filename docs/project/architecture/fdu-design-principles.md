# fdu Design Principles

## Overview

fdu summarizes directory trees: sizes, counts, recency, and file types, rolled up for
every directory at once.
This document owns the principles that govern the engine and every surface over it: the
questions defaults answer, the truth an output may claim, the evidence a performance
decision needs, and the boundaries that keep optional capability additive.

It deliberately does not inventory components or delivery phases.
[The engine architecture](fdu-engine-architecture.md) explains retained state,
transitions, and serving lifecycles.
[The surface architecture](fdu-surface-architecture.md) explains packages, bindings, and
parity.

Each rule exists because breaking it produces a specific failure: a cache that lies, a
benchmark that measures the wrong job, or a number a consumer cannot calibrate.
The reasoning matters more than the rule, so each one states what goes wrong without it.

Start with [First Principles](#first-principles).
Those six govern the rest, and they are the ones most easily broken by a choice that
looks ordinary; every example in them is a real defect that passed review because it
resembled what other tools do.
The first two are the deepest: model every key concept explicitly, in one place, and as
a consequence, let caching improve performance without ever changing semantics.

Human output follows the [output design](fdu-output-design.md): data and diagnostics use
separate streams, categories have stable prefixes, and omissions explain their
accounting without repeating advice.

For what is built and what comes next, see the dated plans under
[`docs/project/specs`](../specs/). For where the design comes from and which prior art
each piece draws on, see
[the file roll-up engine research](../research/research-2026-08-06-file-rollup-engine.md).

## First Principles

These govern everything below.
Where a later section conflicts with one of them, the principle wins and the section is
wrong.

### Model Every Key Concept Explicitly, in One Place

The concepts every route through fdu depends on each have one explicit, typed model in
the engine: **the request** (what determines an answer), **delivery** (how the caller
asks for it to be carried out: cache policy, workers, partial acceptance, watch), **the
execution plan** (which route answers, and what it reads and writes), **stored state**
(what each retained or cached tier is valid for), **measured values** (what each metric
means, owned by the analyzer that produces it), **provenance** (where a value came from
and how current it is), and **the answer** (what a report, change record, or cache
status contains). Surfaces and routes construct and consume these models.
They never re-derive a rule a model owns.

A concept that is declared imperatively where it is used gets declared again at the next
use, and the copies drift.
Each copy passes its own tests, so the drift stays invisible until two routes answer the
same question differently.
Failing to model the key components explicitly is one of the largest sources of defects
in a system like this one, because it turns every new route into a new definition.

The 0.1.0 release candidate showed each form of that failure:

- The request was assembled separately by the command line and by Python, validated at
  several call sites, and defaulted differently: size was apparent in Rust and allocated
  elsewhere, and watch defaulted to different views.
- The analyzer set was not part of the query, so the report reader could not see what
  was asked for and presented whatever the index held.
- Each cached tier coded its own compatibility rule: exact scope equality for snapshots,
  containment without projection for content analysis.
- Provenance was filled in differently on each route, and watch repaints asserted
  `complete: true` instead of computing it.
- Independent writers rendered one answer with no field schema; JSON Lines rewrote paths
  containing brackets, and YAML flattened rows JSON nested.

So when a behavior cannot be expressed as a property of an existing model, the model is
missing an element: add it to the model, not a branch where it is used.
A rule stated in two places is a model that does not exist yet.

### Caching Improves Performance, Never Semantics

A **request** determines what an answer says: the root, the scope, the content
analyzers, the selection, the views, and the instant relative time windows resolve
against. **Delivery** is how the caller asks for it to be carried out: the cache policy,
worker counts, whether a partial result is accepted, and whether it repeats as a watch.
The route that answers, the surface that asks, and the format that serializes are
choices within those, never inputs to the answer.

An answer has content and **tree status** (`complete`, `errors`, and coverage), which
describe the tree as the run found it; **provenance** (`source`, `freshness`, and
timestamps) describes the delivery.
For any request and any history of earlier requests, cache writes, evictions, and file
changes, a run returns one of four outcomes, compared on content and tree status:

- the cold answer to the same request
- a partial answer containing exactly the part of the tree the run verified, equal to a
  cold answer over that part, with its tree status naming what is missing (retained
  facts under an unverified subtree are never served)
- a failure that names why the delivery cannot answer
- under `--stale-ok`, the cold answer at a recorded earlier state, labelled stale

For one request, delivery, and history, every route and surface returns the same kind of
outcome, and every machine format parses back to the same value.

A filesystem’s capacity is the one part of an answer’s content the request does not
determine: `--view volumes` reports what the host has free when the report is read, an
observation of the host like `generated_at`, never stored in any tier and never served
from one. Every route observes it the same way, on the same filesystems, and the
comparisons that hold routes to the cold answer set its available space aside.

That invariant follows from modeling the request and stored state explicitly, and it has
concrete consequences:

- Every retained or cached tier records its full identity (the engine fingerprint and
  exactly the request parts that shaped it), validates each item with one shared
  fingerprint, and answers a request only through one compatibility rule applied
  identically on every route.
  Equality is the default.
  A tier may serve a different request only through a projection that yields exactly
  what a cold run of that request would, and the path-independence test proves each
  projection.
- Every measured value has one definition that does not depend on what else the request
  asked for. A value nobody requested is absent, not zero.
- A cache miss, an eviction, or a different execution route costs time, never
  correctness.

The failure this prevents is real.
Content-analysis reuse was widened from equality to containment for speed, without
modeling what a narrower request should see.
`--analyze lines` after `--analyze all` then reported metrics nobody requested, changed
the requested ones, and named the stored analyzers as the requested set.
After one file changed, totals matched neither cold answer, and the state persisted.
Metadata-only requests, whose stored state already had one identity and one
compatibility rule, gave the cold answer on every route.

A path-independence test replays requests across histories, deliveries, mutations,
surfaces, and formats against cold answers.
Its registry of known violations is empty, so any disagreement fails it.

### One Engine, and Surfaces That Cannot Disagree with It

fdu answers one question through three surfaces: the `fdu-core` engine, the `fdu`
command line, and the `fdu` Python package.
Two rules hold them together, and both are enforced mechanically because both were
broken while everyone believed they held.

**The command line invents nothing:** Every capability it offers must exist in the
engine, because a capability reachable only by flag is one a library caller cannot have
and a script must shell out for.
This is not checked by review: the command line lives in a separate crate and depends on
the engine the way any consumer does, so `crate::` does not resolve, private items are
unreachable, and the compiler decides on every build.
Anything the command line needs becomes a visible act of making something public rather
than a `pub(crate)` nobody sees.

The rule had been quietly false in both directions.
Five capabilities existed only in the command line: rendering cache status, rendering
watch records, a watch’s live report, the one-shot execution contract, and the note
naming a view that was dropped.
And the engine had come to depend on its own front end, calling into the command line to
format a number.

**Every surface gives the same answer:** One golden corpus is replayed against each
surface. Differences are recorded in a committed artifact, each one classified by a
mechanical matcher, and a difference matching no known cause *fails the build*, so “we
know why these differ” is checked rather than claimed.

Language bindings should keep the engine lifecycle in Rust: native state, discovery,
analysis, reconciliation, observation, queries, and shutdown.
Python should own application policy and coarse control requests, then receive the
summaries, selected rows, or bounded pages it needs.
A new per-file capability belongs in `fdu-core`; Python should not rebuild inventory,
aggregation, or per-entry callback loops.
Minimize both boundary frequency and returned volume; combining work into a giant export
merely to save calls defeats that purpose.
Cross the language boundary through coarse control and query operations rather than
per-file callbacks or an eagerly exported inventory replica.
The Report API (`fdu.report`) serves one answer and retains only the native state that
request requires. The index API (`Index`) provides native ownership for repeated queries
and manual refresh. The progressive API (`OpenedIndex`) adds ongoing discovery, bounded
reads, and optional observation, including offline jobs with observation disabled.
Query-bound watch (`Watch`) supports a fixed metadata query in an independent session,
with iteration driving verified updates.
Native inventory size need not determine the amount of data returned to Python.
Complete Python results remain available when callers need them, with their conversion
and retention costs stated explicitly.
A convenience wrapper must not silently truncate an enumeration or imply that exporting
objects is free. Bounded paging can support complete consumption without retaining every
page in Python.

The corpus is not duplicated and no expected output is written twice, which matters more
than it sounds: two copies of the expected bytes drift, and the drift is invisible
because each copy passes its own test.
The artifact is also non-empty by construction, because a naive parity run treats “no
differences” as success, which is exactly what a harness silently testing the wrong
binary produces, so the most dangerous failure would otherwise look like the best
outcome.

The evidence that this needs enforcing: the Python binding drifted behind the command
line five times, and `make check` was green through every one of them, because no Python
test had ever named a new view.

See [the surface architecture](fdu-surface-architecture.md) for what each surface is and
how the harness works.

### Derive the Choice; Do Not Inherit It

Common practice is evidence about what people expect, not evidence about what is
correct. A convention arrives carrying the assumptions of the tool it came from, and
those assumptions may not hold here.

`--view files` shipped defaulting to name-ascending order (what `ls`, `find`, and `fd`
all do) and to ten rows, which keeps a report readable.
Both are ordinary choices and each is defensible alone.
Together they produced *the ten alphabetically-first entries of a 192,871-entry tree*,
which answers no question anyone asks: not what is large, not what changed, not what is
present.

Name order is right in `ls` and `find` **because those tools list everything**. A
complete listing in name order is stable and diffable, and that stability is the entire
reason for the convention.
Truncate it and the property that justified the order is gone, leaving an arbitrary
prefix. The convention was imported without the condition that made it right.

So state what a choice is *for* before adopting it, and if the reason it works elsewhere
does not hold here, do not take it.
When correctness and common practice disagree, write the disagreement down rather than
following quietly.

### A Default Must Answer a Question You Can State

Every default claims that most callers want this answer.
If you cannot name the question it answers in one sentence, it is not a default; it is
an accident that shipped.

`fdu PATH` answers “which contents account for at least 1% of this root, down to depth
5?” It shows significant directories and files, largest first, without a breadth or
section-row cap. Each display bound is independently adjustable.
The `files` default could not finish the sentence, which is the test it should have
failed at review.

Defaults also compose, so check them together rather than one at a time.
Both `files` defaults passed review individually.
Nothing examined the pair.

The current metadata default is the List view in Tree format, preserving that directory
question and its existing output.
Flat List formats answer “which matching entries are present and largest”: complete by
default, with size ordering and path tie-breaks.
The Files preset provides a complete name-ordered listing.

### Truncate Freely; Never Truncate Silently

Bounding output is legitimate and usually necessary: an unbounded listing of a million
entries is unreadable and rarely what was wanted.
Truncation is not a compromise.

A reader who cannot tell it happened is.
Every bound states itself: the tree view marks where it dropped children, and once the
numbers are large it says how much it dropped, because `…` after ten rows of 192,871
understates the situation by four orders of magnitude.

Every presentation bound is liftable by a flag named where the bound is stated:
`--limit all`, `--depth all`. A truncation the caller cannot remove is a limitation
wearing a default’s clothes.

Opened serving also has explicit operation limits on projections, page rows, work, and
continuation storage.
These protective limits are distinct from display truncation; `--limit all` does not
disable them.
Complete consumption can use successive pages, subject to the lifecycle and
continuation rules in the
[engine architecture](fdu-engine-architecture.md#reads-queries-and-paging).

One bound is a deliberate exception, recorded here so that it reads as a decision rather
than as a flag somebody forgot.
Under `--analyze words`, a Markdown file over 64 MiB is counted as plain text instead of
rendered, and no flag lifts that.
Rendering is exact only over the whole document, because list tightness, headings, and
link references resolve across it, so the parser holds the source and a document-wide
parse beside it: a worker’s memory grows with the file, and one generated or
concatenated file could exhaust it.
Markdown files at or below the bound are rendered exactly.
Larger files are still read whole, every other analyzer counts them as it counts any
file, and the bound states itself: the row says `counted as text`, machine output
carries `text_only` in the words coverage map, and the report’s note names the bound for
the files its selection shows.
Lifting it would take an analyzer option in the request’s content identity, beside the
analyzer set, so that a lifted bound re-analyzes the records counted as text; the
request model has no such option yet.
When it gains one, this bound gets its flag and stops being an exception.

This is the cache’s honesty contract one level up: brevity, like speed, may be traded
for completeness in the open and never in secret.

## Engine Invariants

The component model, ownership graph, and transition flows are in
[the engine architecture](fdu-engine-architecture.md).
The governing principle is shorter: one authoritative index interprets verified facts;
one commit boundary moves facts and every derived consequence; queries only read.
Persistence, content analysis, observation, one-shot planning, and long-lived serving
compose around that model instead of creating variants of it.

### One Fact Model, Two Serving Lifecycles

The index API’s `open()` waits for the scan or reconciliation required by its delivery.
It may load a usable snapshot; a fresh delivery verifies it before returning.
`stale_ok` is the explicit unverified delivery, as described under
[Fastest Answer the Data Allows, Never Silently Stale](#fastest-answer-the-data-allows-never-silently-stale).
A partial result carries incomplete status and never replaces a complete snapshot.

`IndexHandle` and the reconciliation APIs support readers between applied batches, with
explicit `Fresh`, `Reconciling`, `Stale`, and `Partial` state, but an application must
opt into that serving model.

`OpenedIndex` is the additive long-lived serving lifecycle.
It returns while cold discovery is still running, owns discovery through observation as
one lifetime, serves bounded coherent reads, exposes a bounded pull journal, accepts
verified refresh and scheduling hints, and closes by cancelling and joining everything
it owns. Its clones share one live state; a detached `Index` or snapshot never shares
that live identity.

The watcher is an adapter and driver.
The existing one-shot `open()` and one-shot Python API never start one implicitly; the
wheel compiles the watch layer so an explicit `Index.watch()` is available, and the core
crate still builds without it.
An `OpenedIndex` starts observation only when its explicit options request the supported
live scope. The applying driver re-verifies queued samples at a clock-stable commit
boundary and accepts only an unbounded, cross-filesystem scope; bounded-depth and
one-filesystem event filtering fail explicitly rather than indexing excluded paths.

A watch sample is valid at its filesystem `stat` point.
The process does not pretend it can freeze external mutation until the in-memory commit.
Backend events arriving during or after verification stay queued for the next batch,
while reported loss or ambiguity invalidates and reconciles the affected scope.
The logical-clock check prevents an older sample from overwriting a newer commit; it is
not a filesystem transaction.

Verification reads one thing besides the paths the events name.
Creating, removing, or renaming an entry moves its directory’s own modification time,
and no backend names the directory in that event, so each batch also re-reads the
attributes of the directory each verified path lives in, once per directory and without
listing it. A refresh or a reconciliation of one path re-reads its directory the same
way. Without that, a watch kept a directory aged as it was before its newest file was
deleted or an old file was moved in, where a one-shot report read it as just changed.
Every maintenance test had compared the index with itself or with a model fed the same
operations, which cannot see a fact no operation carried, so a property test now holds a
watched tree to a cold walk of the same tree after every generated step.

One fact moves that no event carries and no directory re-read finds: a hard link.
A link count is the file’s own metadata, so making or removing any name of a file moves
the status change of every other name it has, while the backend names only the name made
or removed.
A link made inside the tree updates that name and its directory and no other,
and one made outside the tree sends no event at all.
So under the default clock, change time, a watch and an observing opened root keep a
linked file’s other names at their old change time until something reads them again (a
change to them, a refresh, or a cold walk), where a cold report reads the new one.
Package stores that install by linking (`uv`, `pnpm`), `cp -l`, and `git clone --local`
do this routinely; `--time modified` reads a clock no link moves.
Reading every other name of a linked file would need an index by inode the engine does
not keep, so the limit is documented, pinned by a test that holds it as it is
(`a_hard_link_moves_a_change_time_the_watch_reads_only_where_an_event_names_it`), and
tracked as a design question.

### Concurrency Guards

Conditional observations carry generation and revision guards.
Present-state ABA, parent replacement, and absent create and remove races are rejected
at one batch boundary, without making changes in unrelated subtrees conflict.

Cold scans and every warm mutation path enforce the same semantic scope.
Depth zero is root-only, and subtree reconciliation refuses paths below depth or
filesystem boundaries, or through symlink ancestors.

### A Stat Never Mounts; Only a Listing Does

On Linux the kernel mounts an unmounted autofs trigger directory for a `statx` of it
unless the call passes `AT_NO_AUTOMOUNT`, and never for `fstatat` or `lstat`. The
standard library stats with `statx` and without the flag on glibc, so a walker that
merely observes a directory’s children can mount, and hang on, a network filesystem it
would never descend into, and report the mounted root’s identity where `lstat` and GNU
`du` report the trigger’s.

fdu’s stat of a listed child never mounts, on any route or delivery: the native reader
and the portable fallback, the serial and concurrent walks, revalidation and
reconciliation, and opened discovery all pass the flag, and a musl build never had the
problem. The flag says less than its name, though: it governs a path’s last component,
and only where that component exists.
Every earlier component is resolved as any lookup is, through whatever trigger lies on
the way, and a name an indirect map does not hold (an expired key, whose directory
automount(8) removed) is looked up, which asks the automounter.
A listed child exists and is looked up by name beside its listing, so its stat is safe;
a path a route stats by itself is safe only where nothing on the way is an unmounted
trigger. Watch verification and control lookups pass the flag, and verifying a name that
has just been removed from an indirect map asks for it all the same (fdu-kle7). The walk
root alone is resolved: the user named it, listing it mounts it in any case, and
`--one-filesystem` must bound the walk to the filesystem the listing finds, so its
device is read from an opened descriptor rather than from a stat that might have
answered for the trigger.
This is a consequence of the rule above that every route returns the same answer: when
one route’s stat mounted and another’s did not, the same request answered differently by
worker count, and by whether a directory happened to be read natively or portably.
The mechanism is in `scan/linux_dents.rs` and at `scan::root_device`.

A directory the walk descends into is listed next, which mounts a trigger as it mounts
the root, so where a mount can be, the walk reads its attributes again from a descriptor
it opens on it, as it does for the root.
That is where the stat put a directory on another device than its parent, and where the
stat flagged a kernel automount point (`STATX_ATTR_AUTOMOUNT`: tracefs under debugfs, an
NFS nested export or referral), which is on its parent’s device until something resolves
through it. The directory then carries the filesystem its listing found.
Recorded as the stat found it, a trigger the walk mounted was on the trigger’s own
device and everything beneath it on the filesystem’s: one filesystem reported as two,
and two cold runs over an unchanged tree disagreeing on which held what, because the
second found the filesystem already mounted.
An ordinary mount point reads the same either way, and a boundary the walk does not
descend into, under `--one-filesystem` or at the scan depth, is never opened; a
one-filesystem walk keeps a kernel automount point as such a boundary.
The rule is `scan::entered_directory_attrs`, applied on every route that lists, and by a
reconciliation and a watch to the directory above what they verify.
The descriptor is opened in the parent’s listing and closed again, and a key of a
browsable indirect map, which is on its parent’s device and carries no flag, is still
recorded as the stat found it; reading each directory where its own listing opens it
would close both gaps (fdu-vxji).

A capacity observation is the one call that takes no such flag.
`statfs` and `GetDiskFreeSpaceExW` resolve the path they are given, so on Linux a call
on an unmounted trigger, or on a path through one, mounts it and waits for the
automounter, exactly as a listing would; what macOS does for its triggers is untested.
So `volumes` asks only where the walk listed, and below a root only where touching the
path mounts nothing, as far as the mount table read for the report can tell.
Each root is asked: the user named it, and reading its device opens it in any case.
A filesystem the report entered only at a directory the walk kept without listing it, at
the scan depth or not yet reached by an opened root’s discovery, keeps its row with
capacity unknown and the reason that the walk did not list it.
And a listing is a fact about a walk that may be hours old, while the call is made when
the report is read: under `--stale-ok`, at a watch’s repaint, from a retained index, or
by an opened root’s read.
An automounter unmounts what it mounted once it sits idle, and a remount or a reboot
numbers many filesystems afresh, so a directory the walk listed can be an unmounted
trigger, a removed key, or another filesystem by then, and no stat can say so safely.
The operating system’s mount table can, without resolving any path:
`/proc/self/mountinfo` on Linux, and `getfsstat` with `MNT_NOWAIT` on macOS, which
answers from what the kernel holds.
It never names a row; it only decides which paths may be touched.
Every directory other than a root is looked up in it, in path order, and asked only
where the table lists a mount at exactly its path, reachable there and not covered by a
later mount above it, whose topmost filesystem is not autofs; then the stat, safe
because every component resolves through mounted filesystems, must find the device the
walk recorded. One that fails keeps its row with the counts the walk made, capacity
unknown, and the reason: not a mount point now (an expired key or submount, an unmounted
filesystem, or a device boundary that is no mount point, such as a btrfs subvolume),
autofs topmost, or not on the device the walk recorded.
One that fails blocks nothing below it: the lookup is what makes a path safe, so every
listed directory is looked up on its own, one whose filesystem was asked at another path
too, and a mount the table lists below a device boundary that is no mount point (a btrfs
subvolume, or a macOS firmlink such as `/Volumes` seen from `/`) is asked like any
other. What the table lists is reachable through mounted filesystems alone; a mount
covered from above is not visible and is not touched, and below an expired trigger or a
filesystem unmounted since, the table lists nothing.
Where autofs is topmost, nothing is asked there: what the table lists below an indirect
map hangs from it, as a mounted key does.
Windows has no automount and keeps no such table, so there every path passes to the
stat, and where the table cannot be read nothing below a root is asked.
`--view volumes` then mounts nothing a tree of the same request would not, on a route
that walked or one that did not, and `--view full` leaves `volumes` out and makes no
capacity call at all.
That gate is exact for the mount table as it was read when the report was read, and no
further.
The table is read once, and each directory is then checked and asked in turn, by
path, so a mount that expires between that read and its own check or call (an idle
autofs key, an NFS submount) can be asked for again and mounted: the stat and the
capacity call resolve the path afresh, and `statfs` resolves it with automounting on.
The window is as long as the checks and capacity calls made before it, so one slow
network filesystem earlier in the same report stretches it from microseconds to that
server’s latency. Opening each path that passes the table at once and making the check
and the call on that descriptor would hold its mount busy throughout; that is deferred
(fdu-pxd2). The rules are `query_volumes::walk_listed`,
`query_volumes::observe_entries`, and `capacity::MountTable`, and root-only tests mount
real triggers to hold them (`tests/volumes_automount.rs`): a direct trigger whose
automounter refuses every request, one that mounts a filesystem and expires it, one with
a second filesystem mounted below it, an indirect map whose keys are made on request and
removed on expiry, with the report rooted below it and at it, and debugfs’s `tracing`,
which needs no automounter.

A walk records the device it read its root on, as the root entry’s attributes, on every
route, and a snapshot keeps it, so a report keys the root’s filesystem by the number its
walk counted it on. An index served without verification, from a snapshot under
`--stale-ok`, may be older than a remount or a reboot, and many filesystems are numbered
when they are mounted: tmpfs, overlayfs, btrfs subvolumes, NFS, ZFS, and FUSE. Keyed by
the root’s number when the report is read, every directory beneath a renumbered root
read as a mount point, and a one-filesystem report dropped what they held beside a
summary that counted it; inferred from its children’s numbers, the root could take a
mount’s number, a number dealt again at the remount, or the filesystem under an
unplugged disk’s mount point.
The root and every nested row follow one rule: where the device found at its path now
(the root’s live device; a nested row’s, at a mount point the table lists) is not the
one the walk recorded, the row keeps its key and its counts, and its capacity is
unknown, because it was not found on the device the walk recorded.

## Data Structures

### Partial-Friendly as Well as Commit-Friendly

A partially walked tree is a valid, useful answer as long as the boundary of
incompleteness is knowable: roll-ups are correct lower bounds, unvisited subtrees are
identifiable, directory completeness is explicit, and absence below an incomplete
boundary is `unknown`. Queries, opened roots, and reducers accept partial structures as
first-class inputs. Code that requires completeness must demand it explicitly, never
assume it.

The two properties compose: exact commits applied to a partial structure yield another
valid partial structure.
That composition is what progressive results are.

Serialization is the exception, because no format has been designed for it yet, not
because partial snapshots are unwanted.
Saving rejects a non-fresh index: there is no encoding for an unfinished frontier,
unknown children, evicted nodes, or a cancelled walk, and inventing one silently would
produce a snapshot that reloads as if it were complete.
Until a format version carries a completeness boundary, `save` demands a complete index
in its signature and says so in its error.

`Status::Partial` records *coverage*, not direction.
A value is a monotone lower bound only while an additive walk is running; one truncated
by errors can move either way.

### No Mutation Path Bypasses `Commit`

The contract keeps facts, reducers, lifecycle state, version, and the change feed from
drifting apart. A new producer submits a verified observation or state transition; it
does not reach into the index, mint its own clock, or reconstruct impact from what it
requested. Mutation helpers record their exact effects, and the opened lifecycle
publishes them as one atomic commit.

### Never Size an Allocation from Untrusted Input

Snapshot and journal parsers check declared counts against the bytes actually present
before allocating. A corrupt file must fail closed, not abort on an allocation.

### Write Every File Whole

A reader sees the whole old file or the whole new one, never part of either under the
final name. Anything written for something else to read later (a snapshot, a release
manifest, a run artifact, the ledger) goes to a temporary in the same directory, is
flushed and synced, and is renamed over its target, and the temporary is removed if
anything fails. A crash or a container restart mid-write then leaves the previous file,
not a truncated one that parses as something else or fails a later step for a reason
nobody can see.

An append-only file, such as a log or a JSONL stream, cannot be renamed into place one
record at a time, so its reader must detect and drop a torn last record instead.

The engine’s `snapshot::write_atomically` and the helpers in `scripts/atomic_write.py`
and `scripts/atomic-write.mjs` do this.
`make atomic-writes` is a lint over the Rust, Python and Node sources: it fails on a raw
write in any of them, or an open whose mode or flags it cannot read, unless it lists the
site with its reason.
Makefile, shell and workflow writes are reviewed by hand.
A test’s own inputs are exempt, because a crash fails the test that wrote them.

## Trust and the Cache

### The Cache May Never Silently Lie

Fingerprints are size, mtime, ctime, and inode, not mtime alone.
mtime is user-settable and some applications roll it back after writing; ctime is
kernel-controlled. All observed stat fields are still compared when updating stored
state, so allocated-byte or device changes cannot leave query results stale.

Every stored tier records its full identity (the engine fingerprint, its format, and
exactly the request parts that shaped it), so no cache can answer a request it was not
built for, and an upgrade, a rules change, or an analyzer change invalidates every tier
it affects.

A corrupt or unrecognized snapshot is treated as absent, never as data.
Failing closed costs a rescan; failing open silently corrupts every answer built on it.
The bootstrap format verifies its payload checksum before parsing records, and Unix
cache files are created owner-only because they contain a filesystem inventory.

Producers that lose precision escalate with `InvalidateSubtree` rather than guessing.

### Trade Speed for Certainty in the Open, Never in Secret

A verified answer over a huge tree costs minutes and a cached one costs milliseconds, so
the trade is legitimate and often necessary.
It is only honest when every value’s trust can be determined: where its facts came from,
when they were observed, and whether the relevant coverage is complete.

Use the narrowest trust boundary the serving model can prove.
The first cold-progressive opened root has one verified source plus per-directory
completeness, so global state and directory knowledge are sufficient.
A later design that mixes cached and newly verified facts must label trust per subtree
or value and prove that roll-up trust composes under update and deletion before serving
the mixture. Anything that returns a number without enough context to make that decision
is the silent lie the rule above forbids.

### The Journal Bounds Uncertainty; It Does Not Replace Verification

A change journal’s value on a multi-million-entry tree is that it identifies *where the
imprecision could be* in milliseconds, which a full walk can only do in minutes.
That is what makes near-real-time visibility possible at that scale.

It composes with the rule above: the journal narrows what must be checked, the walk
remains the thing that checks it, and provenance records which of the two answered.

A successful history replay does not prove that every change was retained and delivered.
The August FSEvents spike observed missing expected history, but its unrecorded flags
and lack of a known pre-mutation fence do not establish silent history purge as the
cause; see the
[replay findings](../specs/active/plan-2026-08-10-fdu-fsevents-scoped-revalidation.md#phase-0-spike-findings-2026-08-10-run-on-this-host).
Journal-derived values are labelled `Source::JournalScoped`, never verified, and age
bounds and periodic sweeps are risk controls rather than correctness gates.
The proposed opt-in contract is in the
[replay design](../specs/active/plan-2026-08-10-fdu-fsevents-scoped-revalidation.md#verification-policy-and-user-visible-trust);
it does not change the default cold-answer invariant above.

## The Command-Line and Query Surface

The rules the command line, the query layer, and the library hold themselves to, as
actually implemented.
A change that violates one of these needs this document amended first, not a silent
exception.

Distilled from
[the composable CLI and query surface plan](../specs/done/plan-2026-08-10-fdu-composable-cli-surface.md)
after building it. Where implementation forced an amendment, the amendment is recorded
here rather than the original intent.

The governing aspiration: the design should fit the contours of the real problem: no
more complexity, but no less either.
Simple things stay simple (`fdu .` is a good answer) and complex things stay possible,
because any axis composes with any other.
Bare `fdu` is safe discovery: it prints help and never assumes that the current
directory, which may contain millions of entries, was meant to be scanned.
The concrete test for “no more complexity”: before adding a view or a flag, show it
cannot be expressed as a composition of what exists.
`largest` passes that test only as a named preset over `files`
(`files --sort size --limit 20`, restricted to regular files), never as separate
machinery. `recent` passes it as its own view, because it is the one that cannot be
composed: a heuristic ranked view for what you changed lately, which with no sort chosen
fills its rows with files no rule ignores before gitignored ones, so that a dependency
install does not answer “what changed recently?”, a rule no axis expresses.
`--sort` is strict: an explicit key gives exactly that order on every view, `recent`
included, because a heuristic must never override an order the caller asked for.

### Six Axes, No One-Off Flags

Every option belongs to exactly one axis:

| Axis | Question | Options |
| --- | --- | --- |
| Scope | What is scanned and cached? | `PATH...`, `--scan-depth`, `--one-filesystem`, `--no-gitignore`, `--gitignore-budget`, `--gitignore-line-limit` |
| Content | Which file bodies are read beyond what the views imply, and which metrics are measured? | `--analyze` |
| Selection | Which retained entries does this query consider, and how are results shaped? | `--include`, `--exclude`, `--min-size`, `--since`, `--before`, `--time`, `--kind`, `--ignored=exclude`, `--ignored=only`, `--depth`, `--limit`, `--sort`, `--reverse`, `--size`, `--type-mix` |
| View | Which roll-up is reported? | `--view list,summary,volumes,ages,tree,families,types,extensions,languages,code,documents,largest,recent,files` or `--view full`, `--words-per-page` |
| Format | How is it serialized? | `--format`, `--color`, `--progress` |
| Mode | One answer or a live feed, and how is the work performed? | `--watch`, `--interval`, `--cache`, `--workers`, `--allow-partial` |

A proposed flag that fits no axis is a design smell: either it generalizes into an axis
value, or it does not ship.

Scope, content, selection, and view make up the request, so they determine what an
answer says.
Format and mode are delivery: they decide only how an answer is produced and
shown
([Caching Improves Performance, Never Semantics](#caching-improves-performance-never-semantics)).

**Scope versus selection:** Scope decides what is observed and cached, so stored state
for one scope serves every selection and view over that scope; selection filters the
retained index at view time and is never part of the cache key.
That is why narrowing a filter never costs a rescan, and it is the same reasoning as
tagging ignored entries rather than pruning them.

Several paths are one scope with several disjoint roots, not a new axis: `fdu docs src`
answers what `fdu docs` and `fdu src` would, added, with every display bound applied
once to the sum.
Each root keeps its own identity, snapshot, and `.gitignore` reading, so
a root answers the same alone and beside others; a root equal to or inside another is
refused rather than collapsed, because accepting overlap later is additive and changing
what a total means after release is not.

### Intuitive by Default, Everything by Composition

There are no subcommands.
The grammar is always “report on a path”, so a path argument can never be shadowed by a
verb. A report requires that path explicitly; `fdu .` is the short opt-in to the current
directory, while bare `fdu` prints help without touching the filesystem.
`--help` documents each axis, its values, and its defaults plainly enough that the
design is legible from the help text alone.

### One Scan, Many Views

Views are projections over one consistent scanned state.
The views of one request share one basis, and so one scan and one analysis pass over the
analyzers that basis enables.
The reusable form of that state is the in-memory index: reading more views from an index
never adds filesystem work, and two reports over the same index cannot disagree about
when the tree was observed.

A request that builds its own basis is the one place a view can add work.
A content view widens that basis by the analyzer it implies (see *Cost flows one way*
below), so `fdu . --view tree,documents` reads every eligible text file where
`fdu . --view tree` reads none.
A view never widens a basis an index holds.
And every view renders the metrics its basis holds, so a content view can add columns to
a metadata view in the same request: `--analyze code --view languages,documents` shows
words on each LANGUAGES row, and `--analyze code --view languages` does not.
That coupling is intended.
One basis is what gives `--view code` and `--analyze code` one sidecar and one answer,
and a per-view metric projection would undo it, so a change that decouples a view’s
columns from its request’s basis needs this section amended first.

For a one-shot request that proves no snapshot read or rewrite, live session, second
view, filter, or later query can consume hierarchy, an internal execution planner may
retain an exact aggregate instead.
Today that is an unfiltered `--view summary`, with or without `--no-gitignore`: its
ignored share needs each entry classified as it is counted, which takes the rules and
the heads of ignored subtrees rather than the index.
It derives that decision from the complete request, exposes no fast-mode flag, and falls
closed to the full index when any requirement is unproved.

Metadata query cost depends on selection and projection.
Unfiltered summaries and ordinary tree projections can read maintained roll-up state;
selection filters require a traversal that re-aggregates what they admit.
Compatible views share that work.
Flat list and file projections require candidates even without a selection filter, and
ranked file reports collect and sort candidates before truncating their output.
A small returned result therefore does not establish small native preparation cost.
Timing claims require a measured inventory, projection, and cache regime.
The one addition to the unfiltered tier is a tree’s age column: each row’s newest
activity counts directories and symlinks, which the roll-up’s files-only recency leaves
out, so the index maintains that maximum per directory beside its roll-ups and an
unfiltered tree over a complete index reads it per row.
Over an index that may hold an unlisted subtree the tree takes one pass by entry id,
without paths, which also proves completeness.
A test pins that the two tiers answer identically when the filter admits everything.
An additional golden and semantic-hash gate pins that a derived summary serializes
identically to the indexed summary.

Content analysis adds a third, explicit I/O tier without changing either metadata tier.
An empty analyzer set means no regular-file content opens, analyzer workers, sparse
content index, or content-sidecar load.
Any enabled `--analyze` set retains the full metadata index, then streams every eligible
file absent from a satisfying sidecar through EOF. Worker count bounds concurrency,
never per-file coverage.
`languages` is a metadata-only byte and count view by default; the code analyzer adds
standard LOC. `code` needs the code analyzer and `documents` the words analyzer, and
each requests it when a request builds its own basis.

`--analyze` is a set over the analyzer registry, never an ordered level.
The analyzers are independent, the registry and the sidecar provenance already record
which ones ran, and an enum of the combinations can only name the ones somebody thought
to enumerate. Each metric therefore belongs to exactly one analyzer, and its value for a
file depends only on the file and that analyzer, never on which other analyzers ran.
Stored content answers a request the way every other stored tier does: its identity
includes the scope, the type rules, and each analyzer’s identity, version, and options,
and it serves a request with a different analyzer set only by projecting to exactly the
requested analyzers’ results.
That projection is sound only when results and coverage are stored per analyzer, so an
unsupported analyzer can never erase another analyzer’s results.

**Cost flows one way; display follows cost:** A view with a metadata meaning never
enables an analyzer, and no view presents an unmeasured value as zero: a display choice
that has a cheap answer must never quietly turn into a read of every file in the tree.
If `--view languages` read file bodies because it *can* show code lines, a metadata
report on a million-file tree would become a content walk with nothing in the command to
say so. `languages`, `types`, `families`, `full`, and the tree all have such a meaning,
so none of them implies anything.

A view with no metadata meaning is different: `code` and `documents` show nothing
without analysis, so there is no cheap version of them to protect, and naming one is a
request for the analysis it shows.
When a request builds its own basis (the command line, `fdu.report`, a Rust caller of
`Request::build`), it enables the analyzers its views imply (`ViewSpec::implies`, one
table in the request model) in union with the ones `--analyze` names, so `--view code`
and `--analyze code` are one basis with one sidecar and one answer.
A basis an index already holds is never widened: the index holds what it was opened
with, a read can display only what the basis paid for, and a view it cannot answer is
refused with the analyzer named.
A metric sort implies nothing either, because it orders rows rather than saying what the
report is about. Classify the next view by this reason, not by its name: it implies an
analyzer only if, without that analyzer, it has nothing to show.

The reverse direction carries no hazard, because it re-projects state already paid for,
so the analyzer set selects the *default* view, the one each content view implies, and
an explicit `--view` always wins.
What this protects is that a run displays what it paid for.
A request that reads content and renders none of it is a defect, so it says which view
would show the analysis, and a view `full` omitted for lack of analysis is named in the
report rather than silently dropped.

Expected content coverage is distinct from operational completeness.
Binary data, invalid UTF-8, and file types without a requested analyzer remain explicit
coverage outcomes while metadata file and byte totals stay complete.
I/O failures, a file that changes while being read, and stale conditional commits make
the content operation partial and must be surfaced as errors.
An implementation may stop reading once a file is proven binary, but it never truncates
or size-skips an eligible text file.
The one method that changes with size is the rendering of Markdown over 64 MiB, which
the words analyzer counts as plain text, reading the file whole and saying so; it is the
recorded exception under “Truncate Freely; Never Truncate Silently”.

### Views Are Readers

The delta contract stands: `scan` and `watch` produce observations, the index consumes
them, and views only read.
`report()` is a pure reader of an index, a validated request, an explicit generation
instant, and an explicit capacity observation: no filesystem access or mutation, and the
same inputs produce the same report.
The one-shot execution planner sits before that reader boundary: it chooses what state
must be retained, then constructs the same immutable `Report` shape.
It never changes `report(index, request, generated_at, capacity)` or lets a view reach
into the filesystem.

The generation instant is an explicit argument rather than sampled inside the reader;
provenance is derived from retained state and the request.
This keeps the goldens meaningful.
Capacity is an argument for the same reason: it is a fact about the host, not the tree,
so the serving route observes it with `observe_volumes` just before it reads a request
that names `volumes`, and passes `None` otherwise, which a `volumes` view reports as
unknown with a note.
The routes that observe are the one-shot run (`prepare_report` and its several-root
form), each watch repaint, an opened root’s `read`, which observes before it takes its
index guard, and Python’s `Index.report`, with the GIL released.

Purity at this boundary is necessary but not sufficient.
An index is shaped by the requests that built it, so a reader that sees only the index
can present state nobody asked for.
The reader therefore receives the whole request, content axis included, and state the
index retains beyond that request is projected away by the stored-state model before
anything is rendered.

A report over several roots reads several indexes, one per root, and is still one pure
reader: `report_roots(indexes, roots, request, generated_at, capacity)`. Each section
accumulates over every index and finalizes once, so shares and bounds are taken over the
union, and a report over one root is the same reader with one input.
Pooled statistics such as logical words merge as sufficient statistics inside the
reader, which is why two rendered reports cannot simply be added afterwards.

### Fastest Answer the Data Allows, Never Silently Stale

Cache behavior is one explicit policy axis, and every machine-format report carries its
`source`, `freshness`, `complete`, and `errors`; human text reports errors and partial
results on standard error.
The cache policy is the user’s choice: `auto` lets the plan read and write only where
the kind of request gains from it, `on` also keeps a snapshot after every complete scan,
and `off` stays out of the cache.
Within it, the execution plan may pick the cheapest route that can answer, and routes
differ only in cost and provenance, never in the answer.

`--stale-ok` is the one tier that can be stale, and it says so: the loaded index is
marked unverified rather than replaying the freshness it was saved with.
It fails when no usable snapshot exists rather than silently scanning: a fast path that
sometimes performs a full walk without saying so is worse than no fast path.

See [the cache design](../guides/cache-design.md) for the two layers and what
verification costs.

### Same Concepts at Every Level; the CLI Invents Nothing

`Query`, `Selection`, `ViewSpec`, `Report`, and `CachePolicy` are typed values in the
library. The CLI parses flags into them, renders what comes back, and does nothing else.
Python exposes the same types through the same value grammars.

The parity rule is mechanical: a capability reachable by flag must be reachable as one
typed call, with the same defaults.
Defaults, value grammars, and validation belong to the request model, so no surface
holds its own copy of them: a surface that parses a value, fills a default, or rejects a
combination itself has defined a second request.
A capability that exists in one surface and not the others is unfinished, and complexity
that exists only at the CLI layer is misplaced.

What legitimately lives only in `cli.rs`: flag parsing, terminal and colour decisions,
exit-code mapping, and the human text layout.
The progress indicator shows where that line falls: what a run has walked is an engine
fact, a `Progress` handle any library caller can poll, while whether to draw it, when,
and how is a terminal decision the command line owns.
Value grammars, selection semantics, view construction, cache policy, and session
coordination are library code.

### Subsume the Neighbours

Each of these must be one invocation:

| Instead of | Run |
| --- | --- |
| `dust`, `dut` | `fdu PATH` |
| `du -sh`, `diskus` | `fdu --view summary PATH` |
| `du -a --max-depth 3` | `fdu --depth 3 -n all PATH` |
| `fd -e rs`, `find -name` | `fdu --view files --include '*.rs' PATH` |
| biggest files | `fdu --view files --sort size -n 100 PATH` |
| `find -cmin -60` | `fdu --view files --kind file --since 1h PATH` |
| `find -mmin -60` | `fdu --view files --kind file --since 1h --time modified PATH` |
| `du` by type | `fdu --view types PATH` |
| two reports, one scan | `fdu --view types,tree PATH` |
| `tail -f` for a tree | `fdu --watch --view files --format jsonl PATH` |

An interactive TUI is a recorded non-goal, not an omission: it would be a consumer of
the same `Query`/`Report` layer.

### Formats Are Serializations, Not Features

Presentation is selected before report construction.
Supported formats serialize the selected answer; rendering cannot recover rows discarded
by its projection, and incompatible Tree, Paths, or Long re-rendering fails explicitly.
Every format serializes one answer model: JSON, JSON Lines, and YAML parse back to the
same value, Python values are constructed from it, and no writer alters a value, a path
string included. Machine formats are schema-versioned, never colourized, and a schema
change without a version bump fails a golden test.
A schema version describes the shape of an answer, never the history of the cache that
produced it.
[The surface architecture](fdu-surface-architecture.md#machine-output-schemas) lists the
schemas and the constant that defines each.

One-shot human text has one intentional presentation-only suffix: a compact performance
line after the report.
It is transient execution telemetry, not query data, so it stays outside `Report` and
the versioned JSON, JSONL, and YAML schemas.
The line records regular files successfully walked and their bytes in the answer’s size
metric (allocated unless `--size apparent`, since a sparse disk image walked apparent
can read as more than the disk holds), how many `.gitignore` files were applied and
refused (or that none was read), bytes actually returned by fresh content reads,
content-analysis file and byte throughput, content-sidecar hits and the apparent bytes
they represent, the metadata cache tier, and total report time.
A cache-only answer reports zero walked files rather than pretending cached inventory
was filesystem work.
Watch has no final answer and therefore has no footer, which is why a text watch run
draws a gray rule carrying the render instant above each repaint instead: with no footer
and no framing, the last row of one repaint and the first row of the next were adjacent
lines, and a blank line could not distinguish them because it already separates two
views inside one report.
The rule appears between repaints and never above the first, so a watch run’s opening
answer stays byte-identical to the same query run without `--watch`. Machine formats
need none of this: every repaint is a fresh envelope carrying its own `generated_at`.
Terminal text renders the footer in gray; uncolored text contains no escape sequences.

Text carries one more presentation-only element the machine formats do not need: when a
run returns more than one view, each block is introduced by an all-caps header naming
it, blocks separated by a blank line.
Machine formats already tag every report with a `view` field, so only text had lost the
labelling: `types` and `families` render as tables of the same shape, and concatenating
them left the reader to recover which was which from the order they had been requested
in. The header is conditional rather than unconditional for one reason: a single-view
report has nothing to disambiguate, and leaving it bare is what keeps `fdu --view files`
a listing of paths and nothing else.

### Watch Is the Same Query, Repeated

A watch run evaluates the same selection and views as a one-shot run, re-applied as
changes arrive. There is no separate watch grammar to learn.
A watch keeps one root current: several would need a watcher each and one merged stream,
so `--watch` refuses a second PATH (`fdu-ijpo` records the design it would need).

A watch session serves only the tiers it keeps current: a tier it cannot maintain, such
as content analysis without live re-analysis, is refused when the session starts rather
than left to decay while repaints call it fresh.
Each repaint computes its tree status and provenance from the index, as an opened-root
read does; a repaint over a partial index is never labelled complete.

Detection uses the OS notification backend rather than polling, so an idle tree costs no
filesystem work, a property asserted by test rather than described.
`--interval` throttles only how often aggregate views repaint; it plays no part in
detection. Each repaint measures its ages from its own instant, so a file written during
the session is not dated in the future; the windows the query selects by do not slide,
because they were resolved to absolute bounds when the request was built.
A repaint that would show a reader nothing new is skipped: the session compares what the
format renders of the answer, with its generation instant held fixed and its ages
measured from one fixed reference, plus its tree status, source, and freshness, the
notes, tips, and warnings written beside it, and the exact activity of every row whose
age the format shows.
So an idle tree repaints nothing while its ages roll over; a touch repaints a tree,
whose rows show activity, even when the age it shows stays in the same unit, and
repaints no text summary, which shows only sizes, while machine output carrying each
row’s exact time repaints; and a change of status or freshness, or a new note, repaints
on every format. Overflow and subtree invalidation appear explicitly in the stream and
are never dropped, because they say the consumer’s own view may have gaps; change
records are never deduplicated, only repaints.

Two deliberate asymmetries in filtering: a removal is filtered only by path, since
filtering a deletion on a size bound would hide the disappearance of something the
caller was watching; and an escalation is never filtered at all.

### One Query, One Answer, Whichever View Reports It

Views are projections over the same selected set, so two views answering the same
question must return the same number.
A directory is an entry like any other: a selection that rejects it leaves it out of the
`dirs` tally exactly as it leaves it out of a listing.

A previous tally violated this rule without an error or diagnostic.
The tally was folded from the traversal, which visits every directory it descends into,
while the files view filtered entry by entry.
These were two routes to the same number, and only one of them consulted the selection.
`--kind file` reported directories, and `--min-size 1G` reported directories over a tree
with nothing in it that large.
The count reached machine output too, so a scripted consumer got a number that did not
correspond to the filter it had asked for.

Descending and admitting stay separate decisions.
Rejecting a directory removes it from the tally, never the entries beneath it, which is
what makes `--kind file` mean “report files” rather than “look only at the top level”.

### Ignore Rules Are Observed by Default, and Never Guessed

`.gitignore` handling is built in, and every surface observes it by default: `fdu PATH`
and `--watch`, the engine’s `open` and `prepare_report`, and Python’s `fdu.open`,
`fdu.scan`, and `fdu.report`. Each request can turn it off, as `--no-gitignore` or
`read_controls`, and a request that did answers every question about ignored state with
a typed “not observed” (`ControlStateNotObserved`, or `null` in machine output), never
with “not ignored” and never with a zero share.

The default is on because it answers “how much of this is build output and
dependencies?” and because one default leaves one default snapshot scope.
The default went on, off, and on again within one day while it was argued, each time for
a reason that held on its own: off kept one-shot reports cheap and out of reach of the
control bounds, and on made the index answer exactly.
What settled it was checking the defaults together.
A report that read every `.gitignore` and showed nothing would have broken
[display follows cost](#one-scan-many-views), off alone left `open` and the command line
in different cache scopes, and the bounds that made observation risky now degrade
instead of ending the scan.
So the view and the default arrived together: every row shows the ignored share of its
size, and the cost of reading the rules is measured against the default it replaced.

Turning observation off is a scope, not a filter, because what was never read cannot be
selected afterwards.
Selecting by ignored state over such a scan is refused rather than answered with every
entry or none.

Which rules apply is not guessed either.
fdu reads the `.gitignore` files at or below the root and none above it, and it never
detects a repository, so the ignored set depends on the tree under the root and never on
where the root sits.
That departs from git in three places, and the departure is the contract: a root outside
any repository applies its files, where git applies none; a root inside one does not
apply the files above it, where git does; and a repository nested below the root still
gets the rules above it, where git in that repository applies none of them.
Matching git would mean inferring a boundary from a `.git` that may be absent, nested,
or moved, and a tree copied out of a repository would then answer differently from the
same tree in place.

### A Roll-Up Partitions What It Reports On

Every grouped view divides the selected set into buckets, so its rows sum to the total
the same selection reports.
A file that fits no bucket needs one made for it; it never falls out of the tally.
The one exception is the logical-word estimate: `logical_words`,
`visible_logical_words`, and `document_words`, and the `pages` derived from them, come
from statistics pooled across the files measured, so a total over mixed formats is not
the sum of its rows’ estimates.
Shares stay a partition all the same: a section divides by the sum of its rows, not by
the pooled total (fdu-ij5n; whether to make the estimate additive is fdu-x3pq).

The extension view got this wrong by inheriting the answer to a different question.
“What is this name’s extension” is correctly `None` for `Makefile`, and the roll-up used
that verdict directly, so extensionless names (`Makefile`, `README`, `.gitignore`) were
tallied nowhere. The rows reported 235 bytes of a 263-byte tree and said nothing about
the remainder, which is the silent-lie failure the provenance rules exist to prevent,
arrived at through arithmetic instead of caching.
Extensionless names are bucketed under `(none)`; a derived extension always carries a
leading dot, so the label cannot collide with a real one.

A bucketing rule is part of how the engine interprets a tree, so it is versioned into
the snapshot fingerprint rather than left to the on-disk layout version.
A snapshot records the bucket an entry was assigned, not the name it was assigned from,
so a rule change cannot be re-derived on load: the cached entries have to be discarded
and re-walked, which is what the fingerprint mismatch causes.

### Utilities Are Explicit Flags, Never Side Effects

`--cache-status` and `--cache-clear` run before scan validation, need no readable tree,
and suppress the report.
A missing path is allowed only for these lifecycle operations and discovery surfaces; it
never creates an implicit report scan.
A report run never deletes anything.
Clearing a directory echoes it before acting.
Clearing removes only what it can identify as fdu’s own: a snapshot, current or stale,
and, under `--cache-clear=all` alone, a staging temporary older than 24 hours or a
content sidecar whose snapshot is gone, reported as a separate count.
A file whose contents lack the magic its name implies, a file under a name the cache
does not use, a symbolic link, or a directory is `unrecognized` and is never removed.
A snapshot another fdu version wrote is still identifiable, so clearing removes it
rather than stranding it after an upgrade.

### Every Output Surface Is a Benchmark Job

Each output surface becomes a named benchmark job, and flags are part of benchmark
identity: renaming one means updating the job manifests in the same change.
The measurement rules themselves are under [Performance](#performance).

### Golden Tests Are the Text Contract

Each golden is a compact end-to-end product example: **minimal fixture and transcript,
maximum critical surface, realistic enough that a person can judge the experience.**
Every committed row or command must protect a distinct contract, but surgical snippets
are not a substitute for showing the complete output a user sees.
Focused unit and property tests own combinatorial edge cases; a small number of
representative golden sessions own the whole invocation, stdout, stderr, exit status,
and relevant side effects.
This is the project form of the tbd golden-testing guidance: concise, broad, stable, and
reviewable.

Their value depends on one habit: **classify every field as stable or unstable.** Paths
inside the fixture, byte counts, entry counts, kinds, and schema strings are stable and
must match exactly. Sandbox paths, timestamps, allocated sizes, and inode-derived values
are unstable and get a *named pattern*, never a bare line elision, which would hide the
field instead of freeing its value.

Re-recording is normal; **reading the diff is the point.** In this workstream the
goldens caught four defects no unit test did, including JSON that was balanced and
invalid because the fixture had no directory with two children.
The default human report has its own realistic nested-project session so alignment, size
ranking, fixed ten-cell bars, default depth, rolled-up hidden descendants, and the
absence of spurious omission markers move together as one visible product contract.

Two hazards worth remembering, both found the hard way:

- Interned extension ids never cross the public roll-up boundary.
  Ids are assigned in first-seen order, so serial and parallel walks legitimately assign
  them differently; public `RollUp` values resolve their maps to owned names and can be
  retained or compared directly.
- Deep trees must be handled iteratively everywhere: expansion, all three renderers, and
  `Drop`. Derived drop glue recurses per level, so a deep tree overflowed the stack on
  release even after rendering was fixed.

### Parsers Qualify Against Independent Oracles on Real Codebases

Unit fixtures and file-admission rates cannot verify a code-structure parser.
Hand-written fixtures miss real-world preprocessor idioms, macro wrappers, and dialect
overlaps, and a parser that admits 100% of files can still emit impossible parent chains
across nested `#if 0` conditionals, publish truncated EOF state as complete, misclassify
shared extensions such as `.h`, or stall quadratically on malformed attributes.
Even extractors backed by third-party parser crates can misattribute parents or drop
edges in their AST-to-`fdu.graph/1` visitor.

Every built-in `StructureExtractor`—in-tree or third-party-backed—therefore qualifies
against an independent standard parser or reference compiler across pinned real upstream
codebases, checking exact entity, parent, span, and edge tuples, fail-closed EOF
rejection, and O(N) adversarial bounds before a pull request leaves draft.
Reference compilers stay strictly outside production dependencies.
[The parser qualification runbook](../guides/parser-qualification.md) owns the oracle
matrix, convergence gate, and committed evidence format.

## Performance

### Fast without the OS’s Help; Faster with It

Every platform API is an optional accelerator layered on a portable path that is already
fast on its own, and the portable path is what correctness depends on.

Three tiers, in order: an explicit walk that is quick by itself, a cache that is quick
where a cache can help, and OS-specific enhancements that make the first two cheaper
where the platform offers them.

An accelerator that is unavailable, disabled, or degraded falls back to the tier below
it and loses speed, never accuracy.
`getattrlistbulk`, `statx`, `io_uring`, fanotify, and the FSEvents journal are all
optional accelerators; correctness depends on the portable path.

### Claim Only What the Benchmarks Have Shown

The portable walker uses `read_dir` and `symlink_metadata`, which the Rust standard
library already implements on Linux as `getdents64` plus dirfd-relative `statx`. A
strace census on a 450,462-entry tree measured fdu, dut, and diskus issuing the same
counts of each, and a single-threaded harness found raw `getdents64` and narrow `statx`
masks within noise of the standard library, so a hand-rolled syscall layer is not what
remains between here and Goal 1 on Linux; see
[the Linux first measurements](../research/research-2026-08-13-linux-first-measurements.md).
Goal 1 is met when the benchmark gate against dut and gdu passes, which on that rig
means closing the index-consumer gap rather than the enumeration one.

Benchmarks report cold and warm separately, and raw-walk and with-stats separately, or
they compare different jobs.

The cache is not assumed to be a speed-up.
Its benefit depends on platform and on which reducer tiers a view uses, as measured in
[the performance frontier research](../research/research-2026-08-10-performance-frontier.md).
A warm path that loses to a cold scan of the same view is a defect, not a trade-off.

Speed changes are decided by measurement, never by argument.
A change is kept only when the median improves at least 3% *and* the 95% interval lies
entirely below zero.
The protocol is [the performance loop](../guides/performance-loop.md); every verdict,
including the failures, is in
[the experiment ledger](../reports/report-2026-08-10-fdu-performance-experiments.md).

### Optimize Against the Floor, Not Against Yesterday

A relative verdict can say a change paid; it can never say how much is left, so a queue
ordered only by relative wins drifts toward whatever is easiest to improve next.
Each tier’s distance to the measured machine floor (one enumeration and one metadata
read per entry, and nothing else) is the budget every hypothesis on that tier shares,
and a hypothesis states the share of that budget its mechanism can reach before it is
run. A tier close to its floor is a result, recorded and closed, not a place to keep
digging; the denominators and the closure thresholds are in
[the floor report](../reports/report-2026-08-23-metadata-walk-floor.md) and
[the campaign-2 plan](../specs/active/plan-2026-08-23-fdu-performance-campaign-2.md).

### A Measurement Is Evidence About Its Own Regime

A number describes the platform, host, and cache state it was taken in.
Carrying a constant into a regime nothing measured is the same error as accepting a
change on an interval that crosses zero: it asserts more than the evidence supports, and
it is harder to notice because the value looks settled.

So a shared default needs evidence in every regime it claims, and a constant with
evidence in one is a constant the others inherit; its doc comment should say so.
A `cfg(target_os)` branch with a guess on one side is worse than a shared value, because
it looks like evidence.
Which constant rests on which run is in
[the platform tuning guide](../guides/platform-tuning.md); which regimes the ledger’s
evidence spans is counted in the ledger itself.

### Say What Blocked, Not Just How Long It Took

A profile reporting one undifferentiated “blocked” number cannot answer the question
that decides what to optimize.
Measurements attribute time to disk I/O, CPU, lock and coordination wait, consumer
handoff, or idle.

Coordination is measured in chunks, per claimed run of work rather than per file, so the
instrumentation obeys the amortization rule it exists to verify.

User-facing throughput follows the same evidence rule.
Metadata walking counts files whose attributes were actually observed and their apparent
lengths.
Content I/O counts bytes returned by `read`, including partial binary probes and
successful bytes before a read failure; it does not substitute the file’s metadata
length. Fresh-analysis rates use the analyzer phase’s wall time, while cached records
report both hit count and the apparent bytes they represent.
These counters describe one run and are not benchmark claims.

## Boundaries

### Optional Build Features Stay Deletable

Each optional build feature is strictly additive and exists only for a capability with a
real dependency tree to shed:

- `watch` adds OS-native filesystem observation (`notify`); removing it leaves scan,
  index, snapshot, CLI, and Python surfaces working, and the index never learns what a
  filesystem event is.
- `structure` adds the built-in pure-Rust code-structure parsers (`ruff_python_parser`,
  `oxc_parser`, `syn`, and the in-tree Lean 4 and C/C++ extractors); removing it keeps
  `fdu-core` dependency-minimal while preserving the `StructureExtractor` trait and
  metadata-only graph streaming.

`.gitignore` handling has no external dependency tree, so it is always compiled in, and
`ScanConfig::read_controls` is the per-request switch for its filesystem reads, on by
default as [the rule above](#ignore-rules-are-observed-by-default-and-never-guessed)
explains. It was once a build feature as well, which made “observes controls” depend on
the build: in the build without it, every opened roll-up failed.

### Three Crates, Not More

`fdu-core` is the engine.
`fdu` is the command line, and depends on the engine as any consumer does.
`fdu-py` exists only because a cdylib cannot also be the crate Rust consumers depend on.

Module boundaries are free; crate boundaries cost a version number, a publish, and a
semver promise each.
Extract a module into a crate when an external consumer exists, or when the compiler
must enforce a boundary review cannot, as it does for
[the command line](#one-engine-and-surfaces-that-cannot-disagree-with-it); not before.

### GPL-Derived Designs Are Clean Reimplementations

`dut`’s atomic-refcount roll-up and `fsearch`’s record layout are described in
[the file roll-up engine research](../research/research-2026-08-06-file-rollup-engine.md)
and are written from those descriptions, not transliterated from their source.

## Future Considerations

### Open Questions

- What additional behavior can move from reviewer convention into a mechanical parity,
  portability, dependency, or evidence gate?
- Which future client requirements are genuinely new axes, rather than compositions of
  the existing query and serving model?
- What evidence would be sufficient to relax a conservative default without making an
  answer harder to calibrate?

### Potential Improvements

- Convert repeated review findings into narrow automated checks so the principle is
  enforced where the failure occurs.
- Retire mechanism-level explanation from this document when the engine or surface
  architecture can carry it without losing the motivating failure.
- Add a principle only when it names a concrete failure mode; avoid turning current
  implementation taste into permanent doctrine.

## Code

Changed code carries complete type annotations.
Catch only errors the current layer can handle, and preserve exception causes.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
