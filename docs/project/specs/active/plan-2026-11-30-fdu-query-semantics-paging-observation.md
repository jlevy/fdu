# Plan: Query Semantics, Change Following, Paging, and Observation for Opened Roots

**Date:** 2026-11-30

**Author:** fdu project, with Claude Opus 5.5

**Status:** Draft, for the maintainer’s review.
Phase 1 is strict improvements: what a read can select, what its rows and aggregates
say, and how a follower rereads a change.
Phase 2 is proposals that each need the maintainer’s decision before work starts.
Stack #228 already carries the three correctness and observation fixes below as open
draft pull requests, with their review fixes in progress.
[Item States](#item-states) records where each item stands.
This plan also holds the [recommended order](#recommended-order-both-plans) and the
[open questions](#open-questions-both-plans) for itself and the companion plan,
[core efficiency and concurrency](plan-2026-11-30-fdu-core-efficiency-and-concurrency.md),
which owns the changes that keep answers identical and make them cheaper.
The evidence behind both is the
[upstream gap ledger](../../reviews/review-2026-11-30-embedder-gap-ledger.md), whose gap
numbers (G1–G38) the items below keep.

## Overview

An opened root answers through a small native vocabulary (lookup, tree page, flat page,
report, diagnostics), and a host translates its own questions into it.
That is the design
[the opened-root plan](plan-2026-08-25-fdu-opened-root-inventory-engine.md) chose, and
an integration audit confirmed it: most of a file browser’s questions are answered
identically by one coherent read.

Where the vocabulary falls short, a host either works around it or gives a different
answer. The gaps are general:

1. **Two selection vocabularies on one root.** `Flat` and `Aggregate` take
   `EntrySelection`; a report takes the one-shot `Selection`, so a report cannot filter
   by suffix, exact name, ancestor, or maximum size, and its rows carry native paths
   where every other opened row carries a portable one.
2. **No selection by classification.** The `types` view reports “Python” as a row, and
   no selection can ask for the Python files.
3. **Trees and totals that do not say what they omit.** The tree lists no symlink under
   any `kinds`, a folder holding only links reads as empty, and a directory’s totals
   over an unreadable descendant are lower bounds that do not say so.
4. **Change following that splits and over-invalidates.** A reread of more than 16 paths
   cannot be one read, a removal of about 250 entries is all-dirty, a change wait cannot
   be cancelled, and a refresh that finds nothing moves the version twice.
5. **Paging that cannot finish on a live tree.** A continuation fails when the version
   moves, discovery commits once per directory, so a large paged listing during
   discovery or churn never completes.
6. **One query name, two ranking contracts.** The `recent` view ranks by time alone,
   while the engine architecture’s ranked-recency contract ranks ignored entries last.
7. **Observation failures that take the data with them, or stall.** An observer loss
   fails a root whose data is valid, a watch limit fails `open`, and a directory made
   readable outside Linux waits for an unrelated change inside it.

Phase 1 closes what needs no stated rule changed: one selection model, classification
predicates, subtree scope, honest trees and totals, batched and cancellable change
following, relisting, and exported bounds.
Phase 2 proposes designs for the rest, from ranking and dirty-path semantics to paging,
escaping, ignore rules at a repository boundary, and watch registrations derived from
listings; each changes a stated rule or adds a maintained structure, so each waits for a
decision.

## Use Case

An interactive file browser is the motivating case: a host that opens a root and serves
a filtered folder tree, folder breakdowns, recent files, and a quick-open list from it,
while discovery and observation commit.
Metabrowser is such a host; its audit of fdu 0.6.0 mapped each of its queries to native
reads and found the gaps above, and the gap ledger verified them on stack #228. That
integration is being closed and will be rebuilt on fdu once the items it depends on
land, so nothing here exists to serve its current composition.

What such a host needs is what any caller of an opened root needs:

- One filter vocabulary, so a question asked of a page can be asked of a report, and a
  path from any row can be passed back into a lookup or a filter unchanged.
- Selection by the classification fdu already computes.
- Trees and totals that say what they omit.
- A change reread in one read, and an invalidation proportional to what changed.
- A complete listing of a changing tree, without fdu retaining old versions.
- Observation that degrades in the open and converges when its cause clears.

Changes that would serve only that host are [out of scope](#non-goals), with the reason.

## Goals

- One selection model for every opened projection, designed from fdu’s own predicates,
  and one row identity across them.
- Selection by registry kind, family, and group on the surfaces that read selections.
- A report on a subtree costs that subtree.
- A directory’s aggregate says whether it holds symlinks or other leaves and whether its
  totals are exact, and the tree never drops a selected leaf silently.
- A follower rereads a change in one read, can cancel a wait, and sees one version
  change per real change.
- Nanosecond instants are typed values on every surface.
- A directory made readable is listed again on every backend.
- Every bound a caller must respect is exported.
- For each Phase 2 proposal, a decision recorded in this plan before implementation.

## Non-Goals

- **Cost.** Every speed, memory, and lock item is the companion plan’s.
- **Host presentation and policy.** fdu returns facts in its own vocabulary; it does not
  carry a host’s wire models.
  Specifically excluded, each because it serves one host’s presentation and has a
  general form already here or in fdu today:
  - a tree that pages under a filter: a host that assembles every page before answering
    gains nothing from paging; the report is complete-or-limit;
  - a per-basename tally of every extensionless file: unbounded per directory, and
    registry-declared names already have type identities;
  - an unbounded list of each row’s ignored ancestors: G11 proposes the bounded form;
  - arbitrary preset filters as `(id, values)` pairs: registry groups (item U2) are the
    general form;
  - a fixed count of selections per read: its general form, one walk per read (U11),
    waits in the companion plan for a measurement.
- **jlevy/fdu#215’s unprobed items.** F18 (test seams in `fdu-py`), F19 (the conformance
  packet, `fdu-ekga`), F22 (retained versions, a fallback only), F23 (a wheel SBOM), and
  F27 (case aliasing) stay with that issue.
  F27 should be probed on a case-insensitive volume before a host refreshes by path
  there.
- **Retained historical versions.** Phase 2’s paging proposal keeps the opened-root
  plan’s non-goal: no historical index image.

## Background

### What stack #228 already fixes

Three draft pull requests in stack #228, verified against `main` at `9d6dba3`. #218 is
the stack’s bottom layer; #219 and #220 are its top two, above the companion plan’s
performance layers:

- **#218** reads File Rollup registry schema 5, whose presentation field `chroma_ratio`
  stays outside the registry’s fingerprint (`fdu-qz8h`), and makes a refused watch name
  the refused path and keep its OS error, so Python sees `errno` 13, or 2 for a path
  that vanished (`fdu-b827`). An independent review called it a strict improvement.
- **#219** observes around a directory the backend cannot register (`fdu-idcf`). Before
  it, one unreadable directory refused observation of the whole root on inotify.
  The rework narrows it to inotify, to scopes that follow no link, and to fdu
  registering every arriving directory itself, which also stops a link to a directory
  from sharing its target’s watch.
  Fixes from its latest review are in progress (`fdu-u7q6`): a directory that vanishes
  before its registration (`fdu-cj9i`), arrivals in a shallow directory, and duplicate
  registration.
- **#220** retires an observation gap once its scope is read again (`fdu-vcr1`), so
  reconciled gaps stop crowding real issues out of the 64-issue bound and `fdu --watch`
  repaints stop reporting a gap that no longer exists.
  A directory that arrives after the watch limit is exhausted is then relisted once and
  never watched while the root reports `fresh` (ledger G21); that is being fixed inside
  #219 and #220 (`fdu-30of`).

### What the audit found

Measured against an independent reference implementation on corpora from 36 to 500,521
entries, fdu 0.6.0’s report projection answered ranked recency (as two reports,
unignored then ignored, merged by the host), symlink-rejecting filtered trees,
age-grouped trees without symlinks, most navigation tallies, and every roll-up node fact
identically, from one read at one version.
Where it did not, the causes were these:

- `ReportRequest` holds a `Query` with `Selection`, while `Flat` and `Aggregate` take
  `EntrySelection`, which composes `Selection` and adds suffix, exact-name, ancestor,
  maximum-size, and ignored predicates.
  A report row inside an opened read carries the native relative path; only its
  selection matches portable names.
- `Selection` has no classification predicate.
- `RollUpSummary` counts `files` and `dirs`, and the tree view lists no symlink:
  `kinds=(symlink,)` returns no child and zero files.
  An earlier non-file leaf count (`fdu-5hip`, `fdu-or38`) is not in the roll-up on
  `main`.
- Python’s `Selection.since` and `before` take `datetime`, which is microseconds, or the
  engine’s `@seconds.nanoseconds` string, which is exact; an integer of nanoseconds, the
  form rows report, is not accepted.
- A continuation fails with a stale-version result as soon as any commit lands, so a
  148,441-entry listing at 4,096 rows per page, 37 reads, never sees one version during
  discovery.
- The `extensions` view and the maintained per-directory tallies are at the raw
  extension level; File Rollup’s logical and canonical levels are reachable only by
  walking and classifying.
  On a corpus with `.min.js`, `.d.ts`, and `.test.ts` names, 14 of 46 logical rows
  differed from raw, covering 747 of 3,791 files.

### What the gap ledger found

The [gap ledger](../../reviews/review-2026-11-30-embedder-gap-ledger.md) repeated the
audit against the top of stack #228 (`ffe42586`) with eleven probes and recorded 38
gaps. Besides the audit’s, it found the change-following gaps (G1, G2, G5, G7, G8), the
missing subtree completeness (G16), the recency-ranking conflict (G9), observation that
fails rather than degrades (G19, G20), the unescaped backslash (G12), ignore rules at a
repository boundary (G13, G14), and unexported bounds (G35). Each has an item below or
in the companion plan.

## Design

Each item states its general API shape across `fdu-core`, the command line, and Python;
why any caller gains; what is retained and how it is updated; and how it is verified.

### Phase 1 Items

#### U1: One Selection Model for Every Opened Projection

**Why not promote `EntrySelection`:** it was built to reproduce one host’s catalog
predicates (`fdu-8w5k`), and it shows.
Its validation refuses “the same set the MetaBrowser `CatalogQuery` contract refuses”,
in that contract’s order.
It states the ignored filter twice (`exclude_ignored` beside `query.ignored`, both
checked by `admits`), so `ignored = Only` with `exclude_ignored` is representable and
admits nothing. It combines its name lists by two rules: logical extensions and exact
names admit on either, while terminal suffixes intersect.
And it embeds the whole `Selection`, display bounds included, which a page never reads.
Making it the report selection, and then the one-shot one, would carry that vocabulary
into every surface; a rule stated twice is what
[Model Every Key Concept Explicitly, in One Place](../../architecture/fdu-design-principles.md#model-every-key-concept-explicitly-in-one-place)
forbids.

**Core:** one admission-only filter value, designed from fdu’s own predicates, taken by
`Flat`, `Aggregate`, and `Report` inside an opened read and by `Lookup` with a selection
(G5). What it keeps is Q1; the recommendation:

- **One ignored axis:** `ignored: IgnoredEntries` (`include`, `exclude`, `only`), with
  no second flag.
- **One size range:** an inclusive minimum and maximum in the request’s size metric.
- **Path predicates:** include and exclude globs; a literal subtree or path prefix (U6,
  absorbing G10); literal ancestor components.
  A literal is matched as given and never needs glob escaping.
- **Name predicates in one list under one rule:** each entry is a logical extension, a
  terminal suffix, or an exact name, and a name matching any entry is admitted.
  They stay apart from globs because each is a case-folded literal comparison or the
  classifier’s own derivation, which a glob states only approximately or with escaping.
- **Classification:** kind, family, and group ids (U2).
- **Kinds, and a time window** on the request’s clock, as today.
- **Validation in the model:** a filter that admits nothing by construction is refused
  where it is built and again where a read receives it: a minimum above a maximum, an
  empty window, name or classification predicates under `kinds` that exclude files, and
  a spelling no portable component can have.
  Each message is stated once, in fdu.
- **Presentation off the filter:** depth, breadth, limit, sort, and share bounds belong
  to the view or page that presents rows.

Inside an opened read every axis sees the portable spelling, as today, and one-shot
reports keep native names.
Report file rows and tree nodes inside an opened read carry `portable_path`, and file
rows carry their `NameClassification` when the requested `RowShape` asks for it, as
`Flat` rows already do.

**Python:** the same filter in `fdu.opened`, replacing `EntrySelection`;
`ReportProjection` takes it.
`Selection.since` and `before` also accept an `int` of nanoseconds since the epoch,
beside `datetime` and the `@seconds.nanoseconds` string.

**Command line:** per Q1, whether the one-shot query adopts the filter in the same
release. When it does, the command line gains flags only for the predicates it lacks,
each a presentation of the engine value, and one-shot reports keep native names.

**Why any caller gains:** one root has one filter vocabulary; a path from any row passes
into `Lookup` or a filter unchanged; a filter that cannot match is an error, not an
empty answer; a nanosecond window needs no string formatting.

**Retained:** nothing; reports are pure readers.

**Verified:** every `EntrySelection` the tests build maps to one filter that admits the
same set; a report under a filter agrees with `Flat` and `Aggregate` over it on every
row both return; each row’s `portable_path` resolves through `Lookup` to the same entry;
every refused filter is refused on every surface; window edges at 0 and ±1 ns around an
instant that is not a whole microsecond select the same entries from Rust and Python.

#### U2: Selection by Classification

**Core:** kind, family, and group ids in U1’s filter, registry ids as
`NameClassification` names them.
The three lists form one classification filter: a file whose kind, family, or group is
listed in any of them is admitted, so “Python files and all data files” is one
selection. Only a file has a classification, so a nonempty filter admits no directory,
symlink, or other entry.

**Python:** the same three fields.
`claude/fdu-classification-selection` implements them on `EntrySelection` for `Flat` and
`Aggregate`; they move to U1’s filter.

**Command line:** with Q1, as `--type`, `--family`, and `--group`.

**Why any caller gains:** the selection matches the `types` and `families` views that
already report these identities.

**Retained:** nothing; evaluated from each file’s classification.

**Verified:** one query, one answer: a `summary` under `kind_ids = [k]` equals the
`types` row for `k`, and a family equals the sum of its kinds; ids are validated as the
registry spells them.

#### U6: Subtree and Prefix Scope

**Core:** a literal portable-path prefix in U1’s filter.
A prefix ending in `/` names a subtree; any other prefix admits every entry whose
portable path continues it (`src/ma` admits `src/main.rs`, `src/map/`, and everything
under `src/map/`). A prefix that ends inside a percent escape is refused.
`Flat` and `Aggregate` seek the prefix’s key range in path order; a report starts its
walk at the deepest directory the prefix names; an unfiltered summary or tally of a
subtree reads that directory’s maintained roll-up.

**Python:** the same field.
**Command line:** none needed: a path argument already scopes a report.

**Why any caller gains:** a report on a folder of an opened root costs that folder, not
the root (a 13-node roll-up below a deep folder walked 4,216 rows of the whole root
before), and a caller holding a path prefix as a string no longer translates it into
escaped, anchored globs (ledger G10).

**Retained:** nothing; path order and roll-ups are maintained already.

**Verified:** results equal the same selection written as an anchored glob over the
whole root; work is proportional to the subtree.

#### U8: Leaf Counts in the Roll-Up

**Core:** `RollUpSummary` gains `symlinks` and `others` beside `files` and `dirs`, in
both partitions, maintained by the same ancestor merge as `files`. Report summary rows
and tree nodes carry them in machine output.

**Python:** two fields on `RollUpSummary`. **Command line:** machine output only; text
is unchanged.

**Why any caller gains:** whether a folder is empty is decidable from its aggregate,
without probing a page, and a folder of symlinks no longer reads like an empty one.

**Retained:** two counters per partition per directory, updated in the same commit as
the facts. `fdu-2ig2` records that the earlier leaf count shipped unpriced, so this one
is priced on the ancestor-merge path before it merges.

**Verified:** the reference model and generated sequences hold the counts to a walk
after every step; the report schema version moves with the new fields.

#### G16: Subtree Completeness in the Roll-Up

**Core:** `RollUpSummary` gains the count of descendant directories whose listing is
incomplete, in both partitions, maintained by U8’s ancestor merge.
A directory’s totals are exact when the count is zero and a lower bound otherwise.
`Lookup` and `Tree` rows carry it, so a caller can tell a complete subtree from a
partial one without walking it.

**Python:** a field on `RollUpSummary`. **Command line:** none: report rows already
carry `complete`, computed by their walk.

**Why any caller gains:** today `RollUp("a")` reports one file, and the `Tree("a")` page
says complete, while `a/locked` is unreadable (ledger P9). A caller must either withhold
every total until the whole root completes, which never happens with one unreadable
directory, or show lower bounds as exact, which
[The Cache May Never Silently Lie](../../architecture/fdu-design-principles.md#the-cache-may-never-silently-lie)
and
[Truncate Freely; Never Truncate Silently](../../architecture/fdu-design-principles.md#truncate-freely-never-truncate-silently)
forbid.

**Retained:** one counter per partition per directory, updated in the commit that
changes a directory’s completeness, and priced with U8.

**Verified:** the reference model holds the count to a walk after every step; a session
opens a root with a mode-000 directory and sees the count fall to zero when it is made
readable.

#### U3: The Tree Accounts for Symlinks

**Core, a strict fix:** a selection that names leaf kinds lists those kinds.
`kinds = [Symlink]` lists symlink leaves instead of nothing, and `[File, Symlink]` lists
both. With no kinds named, the tree lists directories and files, so default output is
unchanged. With U8, every node carries its symlink and other-leaf counts in machine
output.

**Core, versioned (Q11):** list every admitted leaf when no kinds are named.
This changes the default tree wherever a symlink exists, so it ships only with a
report-schema bump and re-read goldens, and `--kind file,dir` reproduces today’s listing
exactly.

**Python and command line:** the existing `kinds` and `--kind`.

**Why any caller gains:**
[Truncate Freely; Never Truncate Silently](../../architecture/fdu-design-principles.md#truncate-freely-never-truncate-silently):
today a folder holding only links renders childless with no omission, and a selection of
links answers nothing.

**Retained:** nothing beyond U8.

**Verified:** goldens for `--kind symlink` and a link-only folder; node totals still
partition their rows; the default corpus is unchanged unless the versioned change is
agreed.

#### A Directory Made Readable Is Listed Again, on Every Backend

**Core:** when verification updates a directory whose retained listing is incomplete
because it could not be read, and finds it readable, it reconciles that directory on
every backend. No API change.

**Why any caller gains:** partial coverage converges when its cause clears.
On macOS today, nothing relists a directory after it becomes readable, so its contents
wait for a change inside it; the coverage stays honestly partial, but it need not stay
partial.

**Retained:** nothing; directory completeness is already recorded.

**Verified:** a session scenario that opens a root with a mode-000 directory, makes it
readable, and sees its contents and complete coverage arrive without a write inside it,
on each backend CI runs; the root-only permission preconditions apply as they do to the
existing fixtures.

#### G1: One Lookup Reads Many Paths

**Core:** `Lookup` takes a list of paths and answers each with its three-valued
knowledge at the read’s version, bounded by a documented maximum near 1,024 paths and
charged per path.

**Python:** the same, as a list of paths.
**Command line:** none.

**Why any caller gains:** a follower rereads a commit’s impact in one coherent read.
Today a read holds at most 16 projections, so a reread of 17 paths is refused (ledger
P4), and a larger one splits into reads at different versions or pins and retries.

**Retained:** nothing.

**Verified:** each answer equals a single-path `Lookup` at the same version; the bound
refuses with a typed limit.

#### G7: A Change Wait Can Be Cancelled

**Core:** a cancel handle for one blocked `changes` call, which then returns an idle
result with its cursor unmoved; the root and other waiters are unaffected.
The engine architecture already lists cancellation among a wait’s outcomes; today a wait
wakes only on a commit, close, or timeout.

**Python:** the handle, so an async bridge cancels its own poll when its task is
cancelled.

**Why any caller gains:** a cancelled bridge stops waiting at once instead of waiting
out its timeout, so callers no longer poll with short timeouts to stay responsive.

**Retained:** nothing.

**Verified:** a cancelled wait returns promptly and idle; concurrent waiters and close
behave as before; the idle wakeup rate is measured.

#### G8: A Refresh That Finds Nothing Changed Commits at Most Once

**Core:** when every refreshed path verifies unchanged in one step, the refresh commits
nothing, or one `Verified` state; the freshness bracket (`fresh` to `reconciling` and
back) applies only to refreshes that walk directories.

**Why any caller gains:** today every refresh hint that finds nothing changed moves the
version twice (ledger P1), invalidating every version-keyed cache and pin downstream
twice. The existing test checks only that no fact commit happens.

**Retained:** nothing.

**Verified:** the unchanged-refresh scenario moves the version by at most one; a changed
refresh commits as today; opened-session goldens change, and each changed line is read.

#### G35: The Opened-Root Bounds Are Exported

**Python:** `fdu.opened` exports each bound `fdu-core` defines (projections per read,
page rows, page work, dirty paths, issues, continuations, and priority paths), with each
value taken from Rust.
Today only `MAX_WATCH_INTERVAL_SECONDS` is exported (ledger P11).

**Why any caller gains:** a caller sizes its requests from fdu’s values instead of
copying them.

**Verified:** a test asserts that each Python constant equals its Rust value.

#### G5: A Lookup Can Evaluate a Selection

**Core:** on top of G1 and U1, `Lookup` takes an optional filter and reports, per path,
whether the filter admits the entry.

**Python:** the same.
**Command line:** none.

**Why any caller gains:** a caller keeps a filtered view current from a commit’s impact
without reimplementing fdu’s selection rules or rerunning a full `Flat` scan per
version.

**Retained:** nothing.

**Verified:** `admitted` equals membership in a `Flat` page under the same filter at the
same version.

### Phase 2 Proposals

Each changes a stated rule, adds a maintained structure, or crosses a module boundary,
so each needs the maintainer’s decision, recorded under
[Open Questions](#open-questions-both-plans), before work begins.

#### G9: One Recency Ranking on Every Route

**The conflict:** the engine architecture’s ranked-recency contract selects by ignored
state, then time descending, then path, and says the demotion “must apply in every
branch”. The `recent` report view selects by time and path on every route, so after a
dependency install a newer ignored file outranks a caller’s own work (ledger P10), and a
caller that wants its own work first runs `ignored=exclude` and `ignored=only` and
merges them, paying two walks.
jlevy/fdu#215’s decision 4 preferred the contract’s ranking as a property of the
existing view.

**Proposal (a):** the view adopts the contract on every route: selection by ignored
state, time descending, and path; presentation by time descending and path.
A page that left out a newer ignored row says so in machine output, and the text
report’s epilogue names the demotion, as every bound states itself.
Pure recency over every entry stays reachable by not observing ignore rules
(`--no-gitignore`, `read_controls=False`), which is a scope; over an opened root, which
always observes them, it takes two reads.

**Alternative (b):** the view keeps pure recency on every route and the architecture
drops the demotion; a caller states `ignored=exclude` to see its own work and merges two
reports to see both.

**Cost of (a):** the command line’s `--view recent` output changes wherever an ignored
file is newer than the unignored files it would have shown; goldens are re-read and the
changelog says so. A3’s descent (companion plan) serves either order at no extra cost.

**Decision:** Q2.

#### G2: Exact Changed Paths Beside Ancestor Impact

**The conflict:** `MAX_DIRTY_PATHS` (256) counts a change’s ancestors toward the bound,
and a removal names every removed entry, so removing or renaming about 250 entries, or a
`.gitignore` edit that reclassifies them, is one all-dirty commit (ledger P3), and every
follower rebuilds from a snapshot.

**Proposal**, jlevy/fdu#215’s decision 9: a commit’s impact carries exact changed paths
and ancestor paths as separate bounded lists, and a removed or renamed subtree is named
once by its root in a third bounded field, so merged impacts are a plain union and a
directory removed and re-created stays expressible; anything else past a bound is
all-dirty. A path whose kind changed needs no field of its own: it is an exact changed
path, and its `Lookup` answers the new kind (ledger G4). The companion plan’s impact
poll (item 6) carries these lists once decided.

**Case against:** it changes what a dirty path means for every journal follower.

**Decision:** Q4.

#### G19 and G20: Observation Degrades Instead of Failing

**The conflict:** an observer loss after discovery sets the lifecycle to `failed`,
though the retained data is valid as of its version and `refresh` still works; an
observed `open` fails on every watch error #219 does not observe around: an inotify
watch limit (`ENOSPC`), `EMFILE`, an unreadable root, or a refusal under kqueue or a
scope that follows links.

**Proposal**, jlevy/fdu#215’s decision 7: after discovery, an observer loss leaves the
root `ready` with stale freshness and a typed issue naming the cause; an `open` whose
observation cannot start discovers and reports observation unavailable the same way;
`failed` stays for engine failure.
A caller that requires observation reads the state and closes the root.

**Why any caller gains:** valid data stays readable, and the loss of observation is
stated in the open rather than taking the root with it, as
[Fastest Answer the Data Allows, Never Silently Stale](../../architecture/fdu-design-principles.md#fastest-answer-the-data-allows-never-silently-stale)
asks of every route.

**Case against:** a caller that treated `failed` as “stop serving” must now read
freshness and issues.

**Decision:** Q6.

#### G12: A Portable Path Never Holds a Backslash

**The conflict:** the portable spelling escapes undecodable bytes and `%` only, so a
POSIX name `a\b.txt` keeps its backslash (ledger P5). A portable path then holds a byte
that is a separator on Windows, and fdu’s own ancestor-name validation refuses any value
holding `\`, so a directory named `a\b` cannot be named in a filter.

**Proposal**, jlevy/fdu#215’s decision 6: escape `\` as `%5C` on every platform (it can
occur only on POSIX), updating ordering keys, goldens, Python parity, and the engine
architecture’s escaping paragraph, in one breaking minor release.

**Case against:** every stored portable identity that holds a backslash changes, and
such names sort differently.

**Decision:** Q9.

#### U9: Continuations That Resume by Position

**The conflict:** the opened-root plan’s paging rules say “a later page fails with a
typed stale-version result if the index has changed”, and the engine architecture says a
caller “must restart after version invalidation rather than combine pages from different
versions”. That rule makes one-version assembly safe, and it makes a large listing
impossible while discovery or observation commits.

**Proposal:** keep the rule as the default and add one opt-in.
`Continue` gains `on_moved: Fail | Resume`, default `Fail`. Under `Resume`, the record’s
structural position, which tree and flat continuations already store, resumes against
the current version; the page reports the version it read, and the record keeps the
chain’s first version.
A removed position resumes at its successor in the query’s total order.

**The guarantee:** every entry present at every version from the first page to the last
appears exactly once, in order; an entry inserted or removed during the chain appears at
most once; and `changes` from the first version to the last names every path that may
differ, so a caller that needs one version’s answer rereads those paths.
No historical image is retained, and the record bound is unchanged.

**Resolution of the rule:** amend the paging rules in the opened-root plan and the
engine architecture together, to say a continuation is pinned to its version by default
and resumable by position on request.

**Alternative:** the pinned-reads plan (`fdu-dmcv`, phase 3) records that a continuation
could hold a pin and resume at its own version, which keeps one version per chain but
holds copied state for as long as a client takes to page.
Resuming by position retains nothing, so it is the proposal here.

**Why any caller gains:** any complete listing of a live root, from Rust or Python,
finishes without retained versions, which jlevy/fdu#215’s decision 1 preferred over
retaining them. **Verified:** the guarantee above as a generated-sequence property with
commits interleaved between pages; the default’s stale-version behavior unchanged.

**Decision:** Q5.

#### G13 and G14: Ignore Rules at the Repository Boundary

**The rule today:** fdu applies every `.gitignore` at or below the root and none above
it, with no repository detection, and an opened root always reads them.
Two cases differ from git: outside any repository git applies none (ledger P7), and when
the root is a repository subdirectory git also applies the rules above it (P8).

**Proposal:** keep fdu’s rule outside a repository and state it as a contract in the
user-facing documentation: it never guesses a repository boundary, as
[Ignore Rules Are Observed by Default, and Never Guessed](../../architecture/fdu-design-principles.md#ignore-rules-are-observed-by-default-and-never-guessed)
requires, and it keeps an answer independent of where the root sits.
For rules above the root (jlevy/fdu#215’s F21 and decision 8), add an explicit input:
the caller names a base, such as a repository root, whose `.gitignore` files between it
and the root apply, with `.git/info/exclude`, global excludes, and `core.ignorecase`
decided together. The named base joins scope identity, so answers stay path-independent
and nothing is guessed.
The command-line spelling is chosen with the design.

**Decision:** Q7.

#### G11: A Row Says Which Ancestor Makes It Ignored

**Proposal:** an opt-in `RowShape` field on report, page, and lookup rows: the depth of
the shallowest ignored component of the row’s path (`ignored_from`), absent when the row
is not ignored. Descendants of an ignored directory are ignored, so one integer gives a
caller the whole ignored ancestor set, with no second read to validate against the
journal.

**Case against:** one more field on every row route; a follow-up lookup answers it
today.

**Decision:** Q12. The [non-goals](#non-goals) exclude only an unbounded list of
ancestors.

#### G15: A Groups Tally

**Proposal:** a `groups` view beside `types` and `families`, on every surface, keyed by
registry group, so a caller presenting groups reads a tally instead of folding `types`
rows by parsing the registry.
One query, one answer: a `summary` under `group_ids = [g]` equals the `groups` row for
`g`.

**Case against:** a new view on every surface; a group column on `types` rows is the
smaller alternative.

**Decision:** Q19.

#### U4: Tallies at the Registry’s Own Extension Level

**Proposal:** the `extensions` view gains `level: raw | logical | canonical`, raw the
default so output is unchanged (`--extension-level` on the command line, a field in
Python), answered at first by the walk, which is correct on every surface.
Maintaining a level is a separate decision, by measurement: canonical keys are bounded
by the registry and can be maintained; logical keys would key the opened root’s
per-directory tally by classifier key (kind id plus logical extension).

**Case against maintaining logical keys:** a logical extension is two free components
(`frame.0001.png` is `.0001.png`), so the key set per directory and per ancestor is
unbounded; the architecture keeps per-directory tallies raw so detached and command-line
answers stay what they were; the opened-root plan admits a new maintained key only with
measurement and an amendment.

**Decision:** Q15.

#### A Tree Under a Node Budget

**Proposal:** the tree view gains a node budget beside its depth, breadth, row, and
share bounds: expand the heaviest shown node first, across levels, until the budget is
spent. Each expanded node lists its shown children and an exact remainder for the rest,
as bounded tree nodes already do (`fdu-knyw`). All bounds compose.
An unfiltered tree reads maintained roll-ups at a cost in the budget, not the root; a
filtered one shapes the selection walk’s result.
The command-line spelling is chosen with the design; Python gains a field.

**Why any caller gains:** “the N largest things, at any depth” is a bound a caller can
state in one number and a fixed depth cannot.
A presentation with fixed space, a treemap or a terminal of fixed height, needs it;
today it must fetch the whole tree to a depth (51,097 rows at depth 4 on a 51,105-entry
tree) and rank it itself.
With U6, it is also what makes a roll-up tree over an opened root cost its output rather
than a subtree walk (ledger G29). **Case against:** a fourth tree bound to document, and
its expansion order must be total (ties by canonical name bytes).
**Verified:** at most N nodes, rows partition totals, the order is total.

**Decision:** Q16.

#### Watch Registrations Derived from Listings

**Proposal**, the end state of `fdu-eru0` and jlevy/fdu#215’s F15: an observing root
registers one non-recursive watch per directory as it lists it, so what is watched
equals what was listed.

- Refusals arrive at listing time, as partial coverage with an issue, and observation
  continues around them.
- Links are followed exactly where the scope follows them.
- An overflow tears no registration down.
- Nothing relies on the backend library’s recursive walk.
- `open` returns without waiting for registration, and the serial revalidation walk
  after a cold scan (37 s on a 476,000-entry root) can be scoped to buffered hints,
  since no directory is listed unwatched.

**Costs:** every walker (cold discovery, the parallel scanner, reconciliation) calls a
registration hook before listing, concurrently; fdu owns registrations across rename and
removal; the watch session’s handoff changes shape; a new directory is registered at
batch latency. The watch layer must stay deletable, so the hook is a core trait with a
no-op default, implemented only under the `watch` build feature.
#219’s narrower plan is the interim.

**Decision:** Q17.

#### G25: Remote Filesystems Report Observation as Degraded

**Proposal**, jlevy/fdu#215’s F28 and decision 12: at open, observation consults the
mount table `capacity.rs` already reads, and on a remote or unknown filesystem (NFS,
SMB, FUSE) it reports observation degraded, as G19 and G20 decide, rather than trusting
native events that may never arrive.
A polling backend (F20) is a separate decision.
`fdu-rhu3` was closed as implemented, but neither `main` nor the stack has a polling
backend, so its record needs correcting first.

**Why any caller gains:** a root on such a filesystem says it may be stale instead of
reporting `fresh`, so a caller can say so, refresh on demand, or close the root.
Keeping such a root current without native events is the polling decision, not a
caller’s own poller feeding `refresh()`, which would be the second watcher the contract
forbids.

**Decision:** Q20.

#### G26: A Panic Raises an `OpenedIndexError` Subclass

**Proposal:** `_opened_call` maps pyo3’s `PanicException` to an `OpenedIndexError`
subclass that carries the panic message.
The root already fails closed after a panic, so every later call raises
`OpenedIndexError`; only the first call’s exception type changes.

**Case against:** PyO3 makes a panic a `BaseException` so that broad handlers do not
swallow a bug.

**Decision:** Q21.

#### G37: `prioritize` States Its Replacement Rule and Takes a Depth

**Proposal:** document that each call replaces the priority set, so a caller that chunks
a long list keeps only its last chunk, and add an optional depth per path, so a hint for
one folder’s first levels does not pull its whole subtree ahead (jlevy/fdu#215 F4).

**Decision:** Q22.

#### G38: A Registry Classification Profile

**Proposal**, jlevy/fdu#215’s F1 and decision 5: the registry parser accepts a
classification profile at schemas 3 to 5, with presentation fields optional and skipped
when present, so a presentation-only registry change needs no fdu release.

**Case against:** a parser that skips fields could skip one it should refuse, so the
profile names exactly the fields it skips.

**Decision:** Q23.

### Awaiting a Second Caller

**U10, a folder’s dominant key** (`fdu-v6cq`). A `RowShape` option on `Lookup` and tree
rows would give a directory row its largest key by bytes at a requested level, with its
share, read from the directory’s maintained tallies, retaining nothing new.
It has one consumer, and it composes from one `extensions` report per row: the field
saves round trips, not capability.
**Comes back when** a second caller, or an fdu surface such as a terminal tree column,
needs it (Q18).

## Item States

States as of this plan.
Nothing listed has merged.

| Item | Ledger | Bead | Branch or PR | State |
| --- | --- | --- | --- | --- |
| Schema 5 registries | P6 | `fdu-qz8h` | jlevy/fdu#218 | Open draft pull request |
| Refused watch keeps path and errno | — | `fdu-b827` | jlevy/fdu#218 | Open draft pull request |
| Observe around an unreadable directory | G22, G23 | `fdu-idcf`; review fixes `fdu-u7q6` | jlevy/fdu#219 | Open draft pull request; review fixes in progress |
| Retire reconciled gaps | — | `fdu-vcr1` | jlevy/fdu#220 | Open draft pull request, after #219 |
| A directory arriving past the watch limit stays watched | G21 | `fdu-30of` | jlevy/fdu#219, #220 | In progress |
| U1, one selection model | G18 | `fdu-2lvx` | `claude/wip-wt-fdu-sem` (`20d36b8b`, an unreviewed snapshot built on `EntrySelection`) | Proposed; waits for Q1, which reworks that snapshot |
| U2 | G18 | `fdu-ab6j` | `claude/fdu-classification-selection` | In progress: committed for `Flat` and `Aggregate` on `EntrySelection`, no pull request yet |
| U6, subtree and prefix scope | G10 | `fdu-uan9` | None | Proposed |
| U8 | G18 | `fdu-faqv` | None | Proposed; waits for Q3 |
| G16, subtree completeness | G16 | `fdu-0gyj` | None | Proposed; waits for Q3 |
| U3 | G18 | `fdu-15ie` | None | Proposed; the default listing waits for Q11 |
| Relist a directory made readable | G24 | `fdu-e5z2` | None | Proposed |
| G1, batched lookups | G1 | `fdu-x510` | None | Proposed |
| G7, cancellable wait | G7 | `fdu-ete1` | None | Proposed |
| G8, no-op refresh | G8 | `fdu-37a3` | None | Proposed |
| G35, exported bounds | G35 | `fdu-bosc` | None | Proposed |
| G5, lookups that evaluate a selection | G5 | `fdu-1hva` | None | Proposed, after G1 and U1 |
| G9, recency ranking | G9 | `fdu-lzxo` | None | Proposal; Q2 |
| G2, exact changed paths | G2, G4 | `fdu-toux` | None | Proposal; Q4 |
| G19 and G20, observation degrades | G19, G20 | `fdu-61o0` | None | Proposal; Q6 |
| G12, backslash escaping | G12 | `fdu-q4qg` | None | Proposal; Q9 |
| U9 | G6 | `fdu-ciw9` | None | Proposal; Q5 |
| G13 and G14, ignore rules at a repository boundary | G13, G14 | `fdu-qxjo` | None | Proposal; Q7 |
| G11, ignored-from field | G11 | `fdu-u5x5` | None | Proposal; Q12 |
| G15, groups tally | G15 | `fdu-xgkg` | None | Proposal; Q19 |
| U4 | G29 | `fdu-dkrn` | None | Proposal; Q15 |
| Tree node budget | G29 | `fdu-g27f` | None | Proposal; Q16 |
| Listed-directory registrations | — | `fdu-eru0` | None | Proposal; Q17 |
| G25, remote filesystems | G25 | `fdu-njx8` | None | Proposal; Q20 |
| G26, panic mapping | G26 | `fdu-e0dm` | None | Proposal; Q21 |
| G37, `prioritize` | G37 | `fdu-4oti` | None | Proposal; Q22 |
| G38, registry profile | G38 | `fdu-3j0w` | None | Proposal; Q23 |
| How public structs evolve | — | `fdu-o7xt` | None | Decision; Q3 |
| U10 | — | `fdu-v6cq` | None | Awaiting a second caller; Q18 |

## Implementation Plan

This plan’s epic is `fdu-jwor`; the correctness fixes in stack #228 are `fdu-wytt`. Two
phases, each one stack of reviewable pull requests above stack #228, in the order the
[recommended order](#recommended-order-both-plans) gives.

### Phase 1: One Selection Model, Honest Aggregates, and Change Following

- [ ] U1: one admission-only filter for every opened projection; report rows carry
  `portable_path` and classification; nanosecond instants in Python (after Q1).
- [ ] U2: selection by kind, family, and group, on U1’s filter.
- [ ] U6: subtree and literal prefix scope.
- [ ] U8 and G16: leaf counts and subtree completeness in the roll-up (after Q3).
- [ ] U3: the tree lists the leaf kinds a selection names; the default listing only if
  Q11 agrees.
- [ ] Relist a directory made readable, on every backend.
- [ ] G1: batched lookups.
- [ ] G7: a cancellable change wait.
- [ ] G8: a no-op refresh commits at most once.
- [ ] G35: exported bounds.
- [ ] G5: lookups that evaluate a selection (after G1 and U1).

### Phase 2: Decided Proposals

Each starts only once its open question records a decision.

- [ ] G9: one recency ranking on every route.
- [ ] G2: exact changed paths and removals named by their root.
- [ ] G19 and G20: observation degrades instead of failing.
- [ ] G12: backslash escaping.
- [ ] U9: continuations that resume by position, with the paging rules amended.
- [ ] G13 and G14: fdu’s ignore rule documented; caller-named ancestor rules.
- [ ] G11: the ignored-from row field.
- [ ] G15: a groups tally.
- [ ] U4: the `extensions` view’s level; maintained keys by measurement.
- [ ] A tree under a node budget.
- [ ] Watch registrations derived from listings (`fdu-eru0`).
- [ ] G25: remote filesystems report observation degraded.
- [ ] G26: panic mapping in Python.
- [ ] G37: `prioritize` depth and replacement rule.
- [ ] G38: a registry classification profile.

## Testing Strategy

- **Goldens and parity:** every new field, flag, and view option goes through the shared
  golden corpus and Python parity; changed goldens are read, not regenerated blind.
- **One query, one answer:** each new predicate is held to an existing view or
  projection that answers the same question (U1, U2, U6, G15), and each new count to a
  walk (U8, G16).
- **Opened-root sessions:** U1’s rows, U9’s resumed chains, the relist scenario, and the
  ledger’s probes P1, P3, P4, and P9 become canonical sessions.
- **Change following:** a batched lookup equals single lookups at one version; a
  cancelled wait returns idle with its cursor unmoved; under G2, merged impacts equal
  the union of their commits’ impacts and a large removal stays below all-dirty.
- **Observation:** the relist, degrade, and registration changes run against real
  backends and the scripted backend; they change what a walk records and which system
  calls a watch makes, so they pass
  [the Linux host gate](../../guides/linux-host-gate.md) before merge.
- **Path independence:** unchanged registry of known violations: empty.
  G14’s named base joins scope identity, so it is tested there too.

## Rollout Plan

The report schema moves once per release, so Phase 1’s new fields share one bump.
Public type changes, each named in the changelog of the minor release that carries it:

- U1 replaces `EntrySelection` and changes `ReportRequest`, in Rust and as Python’s
  `ReportProjection`.
- U8 and G16 add fields to `RollUpSummary`, an exhaustive public struct, and to Python’s
  `RollUpSummary` dataclass.
- G1 changes the `Lookup` projection.

Each is a breaking Rust change under the `0.x` minor rule, so Q3 decides, before the
first of them starts, whether that release also makes such structs `#[non_exhaustive]`
with constructors so later fields are additive.
In Python, new dataclass fields are appended with defaults; the positional row tuple
between the binding and `fdu.opened` is internal to the wheel.
The command line’s default output is unchanged unless Q2 (recency ranking), Q9
(escaping), or Q11 (U3’s default) is adopted; each such change re-reads its goldens.
Phase 2 items each amend this plan with their decision first.

## Recommended Order (Both Plans)

The order serves one test: when an embedder integration is rebuilt on fdu, nothing it
needs should reappear as host code (a translation, a merge, a retry, a remap, or a
hardcoded bound) or as a host contract that differs from fdu’s.

### Must Land Before an Embedder Integration Is Rebuilt

1. **Stack #228, as revised:** #218, #222, #224, #225, #226, #227, #219, #220, with the
   fixes in progress: #224’s work charge (`fdu-izps`), #219’s walk around a directory
   that vanishes before registration (`fdu-cj9i`), and the watch-limit loss inside #219
   and #220 (G21, `fdu-30of`). The stack’s claims are the figures its tests guard.
2. **Q1 to Q9 decided** (done 2026-11-30, each as recommended).
   Most need little or no code; deciding them first means a rebuilt host adopts fdu’s
   rules instead of translating them.
3. **Pinned reports** (`fdu-p7q1`), merged forward from `claude/wip-wt-fdu-lock` onto
   the stack. Without them every walking read stalls commits.
4. **One selection model:** U1 per Q1, with U2 and U6 in the same layer.
5. **Recency ranking** (G9) per Q2, on the walked view.
6. **Change following:** batched lookups (G1), bounded and impact-only polls (companion
   item 6, after Q3), exact changed paths per Q4 (G2), a cancellable wait (G7), and a
   refresh that commits at most once (G8).
7. **Observation degrades instead of failing** (G19, G20) per Q6.
8. **Honest aggregates:** subtree completeness (G16) and leaf counts (U8), which share
   one ancestor merge and one report-schema bump.
9. **Exported bounds** (G35).
10. **Backslash escaping** (G12), if Q9 adopts it, because it changes every portable
    identity a host stores.

### Can Follow

Cost items add no host code: a slower answer or a typed limit is an expected difference,
not a workaround.

- **Measurement first:** opened-root ledger jobs (`fdu-u9mr`), before A3.
- **Cost:** A3 (`fdu-6wo3`); the rest of A7 (`fdu-uat2`, `fdu-gz6f`); memory A6, A5, and
  A4; pinned pages and shallow copies; the report maximum (Q10); macOS opened discovery
  (`fdu-5ymf`); U11 if Q14 brings it back.
- **Semantics:** U3’s default (Q11), U4 (Q15), the node budget (Q16), the groups tally
  (G15, Q19), the ignored-from field (G11, Q12), lookups that evaluate a selection (G5),
  caller-named ancestor ignore rules (G14, Q7), and U9’s implementation (Q5), whose
  default is unchanged.
- **Observation and platform:** relisting a directory made readable (`fdu-e5z2`),
  remote-filesystem detection (G25, Q20), listing-derived registrations (Q17),
  `prioritize` (G37, Q22), and panic mapping (G26, Q21).
- **Packaging:** the sdist fix (`fdu-q81h`), free-threaded wheels (`fdu-8fu0`), and the
  registry profile (G38, Q23).
- **Awaiting a second caller:** U10 and the columnar accessor (Q18).

### Why This Order

- U1 is a filter designed from fdu’s predicates, not `EntrySelection` promoted, so it
  waits for Q1 (review A2 on #223).
- G9 is decided before any code, and A3 alone changes no order (review A1).
- G16 and U8 land before the rebuild: a lower bound that does not say so is an answer
  fdu’s principles forbid, and the only host-side workaround is walking descendants.
- G4 and G10 have no items of their own: G4 folds into G2, and G10 into U6.
- U11, U10, and the columnar accessor wait for a measurement or a second caller (review
  A6).
- Item 6, U1, U8, and G16 wait for Q3, which settles how public structs evolve (review
  A3).

## Open Questions (Both Plans)

One numbered list for both plans.
Q1 to Q9 were needed before an embedder integration is rebuilt, and the maintainer
decided all nine on 2026-11-30, each as recommended; the rest can be decided as their
items come up.

The maintainer’s rule for every decision here: choose the best design, wherever it comes
from, and adapt the other side to it.
fdu does not take an embedder’s behavior because an embedder has it, and an embedder
adapts where fdu’s behavior is better (Q7, Q8); where fdu’s own design is the weaker
one, fdu changes (Q9).

### Decided Before an Embedder Integration Is Rebuilt

1. **What the selection model keeps (U1, G10).** Promote `EntrySelection`, or design one
   filter from fdu’s predicates?
   Recommendation: design it, as U1 sets out: one ignored axis, with `exclude_ignored`
   dropped; one inclusive size range; globs, a literal subtree or prefix, and literal
   ancestor components for paths; name predicates in one list under one rule, kept apart
   from globs; classification ids; kinds and a time window; validation in fdu that
   refuses every filter that admits nothing; presentation bounds off the filter.
   The one-shot query adopts the same filter in the same minor release if the
   command-line flags are ready, otherwise the next, so one vocabulary remains.
   **Decided 2026-11-30:** as recommended.

2. **Recency ranking (G9).** Rank ignored entries last on every route, or keep pure
   recency and drop the demotion from the architecture?
   Recommendation: rank ignored entries last on every route, stating the demotion in the
   report. The architecture’s reason, that a dependency install should not answer “what
   changed recently”, holds for every caller, and one contract on every route is what it
   requires. The command line’s `--view recent` output changes where ignored files are
   newer, and its goldens are re-read.
   **Decided 2026-11-30:** as recommended.

3. **How public structs evolve.** `ChangeRequest`, `ReportRequest`, and `RollUpSummary`
   are exhaustive structs with public fields, so every planned field breaks callers.
   Recommendation: in the minor release that first extends them (companion item 6, U1,
   U8), mark caller-built request structs and returned value structs
   `#[non_exhaustive]`, give request structs constructors for their required fields, and
   name the change once in the changelog; later fields are then additive, which
   `make semver-check` confirms.
   Documenting `Default` plus `..` as the way to build them would leave every addition a
   reported breaking change.
   **Decided 2026-11-30:** as recommended.

4. **Dirty-path semantics (G2; #215 decision 9).** Recommendation: jlevy/fdu#215’s
   preferred form, as G2 proposes, with kind changes recovered by reread rather than a
   field of their own. **Decided 2026-11-30:** as recommended.

5. **Position-resumable continuations (U9, G6; #215 decision 1).** Recommendation: adopt
   the opt-in `Resume` with `Fail` the default, amending the opened-root plan’s and the
   engine architecture’s paging rules together.
   Decide it before the rebuild so a host designs its assembly around it; the
   implementation can follow, because the default is unchanged.
   **Decided 2026-11-30:** as recommended.

6. **Observation degrades instead of failing (G19, G20; #215 decision 7).**
   Recommendation: yes, as proposed, with `failed` kept for engine failure.
   **Decided 2026-11-30:** as recommended.

7. **Ignore rules at the repository boundary (G13, G14; #215 decision 8, the embedder’s
   D2).** Recommendation: keep fdu’s rule outside a repository and document it as a
   contract, with no code; design caller-named ancestor rules as G14 proposes, which can
   follow. **Decided 2026-11-30:** as recommended.

8. **The work-budget edge (ledger G17; the embedder’s `mb-8lc3`).** fdu keeps a
   projection complete until admissible work is actually refused; a provider that stops
   at `>=` reports incompleteness at the same budget.
   Recommendation: keep fdu’s rule, which claims absence only when coverage is complete,
   and state it beside `max_work`; no code.
   **Decided 2026-11-30:** as recommended.

9. **Backslash escaping (G12; #215 decision 6, the embedder’s D10 and F2).**
   Recommendation: escape, in one breaking minor release before an embedder stores
   portable identities, so a portable path holds no byte a supported platform treats as
   a separator and every entry can be named in a filter.
   **Decided 2026-11-30:** as recommended.

### Can Be Decided Later

10. **The report work maximum once reads walk a pin (ledger G28).** `MAX_PAGE_WORK`
    bounds a page’s rows and GIL hold, and a report’s walk under the lock; once a walk
    runs on a pin, the second reason is gone, and a filtered report over about a million
    entries still cannot be answered.
    Recommendation: keep the page bound, and give reports their own documented maximum,
    re-derived from what it then protects (a latency the caller chooses); A3 charges
    unfiltered views their maintained reads.
11. **U3’s default.** List every admitted leaf in the default tree, under a schema bump?
    Recommendation: yes, with `--kind file,dir` as the composition that restores today’s
    output.
12. **The ignored-from field (G11).** Recommendation: adopt it as an opt-in row-shape
    field; one bounded integer removes a second read and its journal check.
13. **One recency order or none (companion A3).** Recommendation: the best-first
    descent, retiring `recent_files`, unless its measured worst case exceeds the bound;
    the alternative is one order per clock sharing A4’s paths.
14. **U11 after the rebuild.** Recommendation: keep it waiting, and start it only if the
    opened-root ledger jobs show repeated walks dominating a read of several filtered
    reports after pinned reports, A3, U6, and G15 land.
15. **U4.** Ship the view level now and decide maintenance by measurement?
    Recommendation: yes; maintain canonical keys, and logical keys only if their
    measured cardinality is bounded.
16. **The node budget.** Recommendation: adopt it, as the bound that makes a roll-up
    tree cost its output, with U6 the fix for the ledger’s G29; choose its name beside
    `--depth`, `--breadth`, and `--limit`.
17. **Listed-directory registrations.** Recommendation: adopt as the end state after
    #219, so what is watched equals what was listed and `open` returns before
    registration; schedule it after the stack’s watch fixes.
18. **Items awaiting a second caller (U10, the columnar accessor).** Recommendation:
    leave both waiting. A dominant key composes from one `extensions` report per row, and
    columns need a caller that processes whole pages; when one appears, plain columns
    come before packed buffers.
19. **A groups tally (G15).** Recommendation: adopt a `groups` view, so each of the
    registry’s three levels is both a selection (U2) and a tally.
20. **Remote filesystems (G25; #215 decision 12).** Recommendation: detection first,
    reporting observation degraded per Q6; decide a polling backend separately, after
    correcting `fdu-rhu3`’s record.
21. **Panic mapping in Python (G26).** Recommendation: map it.
    The root fails closed after a panic, so the departure from PyO3’s convention hides
    no inconsistent state, and per-root error handling stops needing `BaseException`.
22. **`prioritize` (G37).** Recommendation: document the replacement rule now and add an
    optional depth.
23. **A registry classification profile (G38; #215 decision 5).** Recommendation: adopt
    it, with the profile naming exactly the fields it skips.

## References

- [Core efficiency and concurrency](plan-2026-11-30-fdu-core-efficiency-and-concurrency.md)
- [Upstream gap ledger](../../reviews/review-2026-11-30-embedder-gap-ledger.md)
- [Opened-root inventory engine](plan-2026-08-25-fdu-opened-root-inventory-engine.md),
  especially Coherent reads and Paging and continuations
- [Engine architecture](../../architecture/fdu-engine-architecture.md), Reads, Queries,
  and Paging; Change History; Native Observation; Classification and Extension Levels
- [Surface architecture](../../architecture/fdu-surface-architecture.md)
- [Design principles](../../architecture/fdu-design-principles.md)
- jlevy/fdu#215, the embedder’s decisions and proposed changes: decisions 1 and 4 to 12;
  F1 to F8, F12, F15, F20, F21, F24 to F26, F28
- Stack #228, bottom to top: jlevy/fdu#218, #222, #224, #225, #226, #227, #219, #220
- Beads: `fdu-jwor` (epic), `fdu-wytt` (correctness fixes in stack #228), `fdu-eru0`,
  `fdu-dmcv` (pinned reads), `fdu-8w5k` (where `EntrySelection` came from), `fdu-2ig2`,
  `fdu-knyw`, `fdu-5hip`, `fdu-or38`, `fdu-rhu3`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
