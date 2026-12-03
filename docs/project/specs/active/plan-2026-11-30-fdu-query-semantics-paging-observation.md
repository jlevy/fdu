# Plan: Query Semantics, Change Following, Paging, and Observation for Opened Roots

**Date:** 2026-11-30

**Author:** fdu project, with Claude Opus 5.5

**Status:** Draft, for the maintainer’s review.
Phase 1 is strict improvements: what a read can select, what its rows and aggregates
say, and how a follower rereads a change.
Phase 2 holds the designs that change a stated rule.
Every question both plans raised is decided.
The maintainer decided Q1 to Q9 on 2026-11-30 and Q10 to Q23 on 2026-12-01, each as
recommended, Q11 with the rule for symlinks it states.
The same day the maintainer chose, among options, which requests Q2’s ranking governs,
and, on an embedder’s review, moved U9, U4, G11, and U3’s strict fix before the rebuild,
as that review recommended (Q24), chose among options to keep symlinks out of type
groups (Q25), and kept U10 parked (Q18). On 2026-12-02 the maintainer confirmed that
Q24’s U4 is its view level, with maintained keys left to follow.
Of stack #228’s three correctness and observation fixes below, #218 merged into `main`
on 2026-12-01, and #219 and #220 are approved in review and marked ready for review.
[Item States](#item-states) records where each item stood on 2026-12-02, and the
[pull request map](#pull-request-map) which pull request carries each decision.
This plan also holds the [recommended order](#recommended-order-both-plans) and the
[decisions](#decisions-both-plans) for itself and the companion plan,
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
Phase 2 holds designs for the rest, from ranking and dirty-path semantics to paging,
escaping, ignore rules at a repository boundary, and watch registrations derived from
listings. Each changes a stated rule or adds a maintained structure, so each needed a
recorded decision, and each now has one.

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
- For each Phase 2 design, a decision recorded in this plan before implementation.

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

Three pull requests in stack #228, verified against `main` at `9d6dba3`. #218, the
stack’s bottom layer, merged into `main` with the companion plan’s five performance
layers at `f7e82cf1` on 2026-12-01; #219 and #220, its lowest open layers, are approved
in review and marked ready for review, as are the six layers above them (#230 to #235),
and #242, the public-types step, is an open draft above #235, with its reviews A and B
addressed at `4a75b3d5` and its review C in progress:

- **#218** reads File Rollup registry schema 5, whose presentation field `chroma_ratio`
  stays outside the registry’s fingerprint (`fdu-qz8h`), and makes a refused watch name
  the refused path and keep its OS error, so Python sees `errno` 13, or 2 for a path
  that vanished (`fdu-b827`). An independent review called it a strict improvement.
- **#219** observes around a directory the backend cannot register (`fdu-idcf`). Before
  it, one unreadable directory refused observation of the whole root on inotify.
  The rework narrows it to inotify, to scopes that follow no link, and to fdu
  registering every arriving directory itself, which also stops a link to a directory
  from sharing its target’s watch.
  Its earlier reviews’ fixes are in (`fdu-u7q6`): a directory that vanishes before its
  registration (`fdu-cj9i`), arrivals in a shallow directory, and duplicate
  registration.
- **#220** retires an observation gap once its scope is read again (`fdu-vcr1`), so
  reconciled gaps stop crowding real issues out of the 64-issue bound and `fdu --watch`
  repaints stop reporting a gap that no longer exists.
  Retiring gaps had let a directory that arrives after the watch limit is exhausted be
  relisted once and never watched while the root reports `fresh` (ledger G21); #220
  keeps a failed registration reported until it is watched (`c676f62d`, `fdu-30of`).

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
(G5). What it keeps was decided on 2026-11-30 (Q1), as recommended:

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
  The portable grammar it validates against is the one G12 (Q9) fixes, so U1 ships with
  or after G12 and refuses a literal backslash from its first release.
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

**Command line:** per Q1, the one-shot query adopts the same filter in the same minor
release if its command-line flags are ready, and otherwise in the next, so one
vocabulary remains.
The command line gains flags only for the predicates it lacks, each a
presentation of the engine value, and one-shot reports keep native names.

**Why any caller gains:** one root has one filter vocabulary; a path from any row passes
into `Lookup` or a filter unchanged; a filter that cannot match is an error, not an
empty answer; a nanosecond window needs no string formatting.

**Retained:** nothing; reports are pure readers.

**Verified:** every `EntrySelection` the tests build that uses at most one kind of name
predicate (logical extensions, terminal suffixes, or exact names) maps to one filter
that admits the same set.
One that combines terminal suffixes with logical extensions or exact names admits their
intersection, which Q1’s one-list rule cannot state: the migration maps it to the union,
a test pins that mapping, and the changelog and the Python migration note say so.
A report under a filter agrees with `Flat` and `Aggregate` over it on every row both
return; each row’s `portable_path` resolves through `Lookup` to the same entry; every
refused filter is refused on every surface; window edges at 0 and ±1 ns around an
instant that is not a whole microsecond select the same entries from Rust and Python.

#### U2: Selection by Classification

**Core:** kind, family, and group ids in U1’s filter, registry ids as
`NameClassification` names them.
The three lists form one classification filter: a file whose kind, family, or group is
listed in any of them is admitted, so “Python files and all data files” is one
selection. Only a file has a classification, so a nonempty filter admits no directory,
symlink, or other entry.

**Symlinks and type groups, decided 2026-12-01 (Q25):** this stays.
Type groups classify files only, as the `types` view already counts them, and a symlink
is in no type group: it is listed and counted on its own, by a selection that names its
kind (U3) and by the roll-up’s `symlinks` count (U8). An embedder that grouped links
with files adapts: Metabrowser’s Python provider, whose Group by placed every symlink in
the `other` group, changes to match.

**Python:** the same three fields.
`claude/fdu-classification-selection` implements them on `EntrySelection` for `Flat` and
`Aggregate`; they move to U1’s filter.

**Command line:** with Q1, as `--type`, `--family`, and `--group`.

**Why any caller gains:** the selection matches the `types` and `families` views that
already report these identities.

**Retained:** nothing; evaluated from each file’s classification.

**Verified:** one query, one answer: a `summary` under `kind_ids = [k]` equals the
`types` row for `k`, and a family equals the sum of its kinds; a `summary` under any
group, `other` included, counts no symlink; ids are validated as the registry spells
them.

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

**Core, versioned, decided 2026-12-01 (Q11):** the tree lists a symlink as a leaf entry
when no kinds are named, with the link’s own size, never its target’s. Nothing follows a
symlink out of the scanned tree: whether a link to a directory is followed stays
governed by the scope’s existing `follow_symlinks` setting, which this build refuses to
turn on (`ScanConfig::unsupported_axis`), and following never reaches past the root.
This changes the default tree wherever a symlink exists, so it ships only with a
report-schema bump and re-read goldens, and `--kind file,dir` reproduces today’s listing
exactly.

**When, decided 2026-12-01 (Q24):** the strict fix lands before the rebuild, and the
default listing can follow, because a host can name kinds explicitly, as Metabrowser’s
fdu provider does (review A on jlevy/metabrowser#1003): its tree filter has no kinds
field (`TreeFilter`, `tree_filter.py:16-26` at `f5cc74682`), so the provider chooses
them. A host whose filtered trees keep symlinks, as Metabrowser’s do under a filter that
only hides ignored files, otherwise lists none of them.

**Type groups (Q25):** a classification filter admits no symlink (U2), so a tree under
one lists none. A host that shows links beside its type groups lists them with a
selection that names the `Symlink` kind and no classification.

**Python and command line:** the existing `kinds` and `--kind`.

**Why any caller gains:**
[Truncate Freely; Never Truncate Silently](../../architecture/fdu-design-principles.md#truncate-freely-never-truncate-silently):
today a folder holding only links renders childless with no omission, and a selection of
links answers nothing.

**Retained:** nothing beyond U8.

**Verified:** goldens for `--kind symlink`, a link-only folder, and a link whose target
lies outside the root, listed as a leaf with its own size; node totals still partition
their rows; the default corpus changes only where a symlink exists, and each changed
line is read.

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

**Core:** a batched lookup takes a list of paths and answers each with its three-valued
knowledge at the read’s version, bounded by a documented maximum near 1,024 paths and
charged per path.
It is a new variant of `ReadProjection`, such as `LookupMany`, with its
own `ProjectionResult` variant, and single-path `Lookup` is unchanged.
The public-types step (#242) marks both enums `#[non_exhaustive]` at `3c100e9b`,
[review A2 on #242](https://github.com/jlevy/fdu/pull/242#issuecomment-7328900401)’s
option (a), so the new variants are additive; turning `Lookup`’s one `path` into a list
would remove a field, which no marking makes additive.
G5 later adds a filter to the request and an `admitted` answer for each path, so the
types G1 adds are `#[non_exhaustive]` from G1’s first release, as Q3 requires of every
public type an item adds: the request variant is non-exhaustive and built through a
constructor, as `Lookup` is, and the per-path result type is non-exhaustive and built
only by the engine. G5’s filter is set on either lookup through a new constructor that
takes it, as #242’s surface architecture says of any later field on a non-exhaustive
variant (review B7 on #242), since outside the crate such a field is reached only
through a pattern.

**Python:** the same, as a list of paths; a request past the path bound raises
`OpenedIndexLimitError`, by the engine’s classification of its request bounds
(`Error::is_request_bound`, review B2 on #242). **Command line:** none.

**Why any caller gains:** a follower rereads a commit’s impact in one coherent read.
Today a read holds at most 16 projections, so a reread of 17 paths is refused (ledger
P4), and a larger one splits into reads at different versions or pins and retries.

**Retained:** nothing.

**Verified:** each answer equals a single-path `Lookup` at the same version; the bound
refuses with a typed limit, and Python raises `OpenedIndexLimitError`.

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
Today `fdu.opened` exports no bound at all (ledger P11); the native module exports only
the one-shot watch interval’s, `MIN_WATCH_INTERVAL_SECONDS` and
`MAX_WATCH_INTERVAL_SECONDS`.

**Why any caller gains:** a caller sizes its requests from fdu’s values instead of
copying them.

**Verified:** a test asserts that each Python constant equals its Rust value.

#### G5: A Lookup Can Evaluate a Selection

**Core:** on top of G1 and U1, a lookup, single or batched, takes an optional filter and
reports, per path, whether the filter admits the entry.

**Python:** the same.
**Command line:** none.

**Why any caller gains:** a caller keeps a filtered view current from a commit’s impact
without reimplementing fdu’s selection rules or rerunning a full `Flat` scan per
version.

**Retained:** nothing.

**Verified:** `admitted` equals membership in a `Flat` page under the same filter at the
same version.

### Phase 2: Designs Decided Before the Rebuild

Each Phase 2 design changes a stated rule, adds a maintained structure, or crosses a
module boundary, so each needed a recorded decision before work begins.
The maintainer decided these six on 2026-11-30, each as proposed, and recorded the
decisions under [Decisions](#decisions-both-plans); each states what it chose and, in a
sentence, why not the alternative.

#### G9: One Recency Ranking on Every Route

**The conflict:** the engine architecture’s ranked-recency contract selects by ignored
state, then time descending, then path, and says the demotion “must apply in every
branch”.
That rule is scoped to ranked recency, the `recent` view when the caller chooses
no sort: every route and code path that serves it ranks alike, whether or not a page
overflows. The `recent` report view selects by time and path on every route, so after a
dependency install a newer ignored file outranks a caller’s own work (ledger P10), and a
caller that wants its own work first runs `ignored=exclude` and `ignored=only` and
merges them, paying two walks.
jlevy/fdu#215’s decision 4 preferred the contract’s ranking as a property of the
existing view.

**Decided 2026-11-30 (Q2):** the view adopts the contract on every route: selection by
ignored state, time descending, and path; presentation by time descending and path.
A page that left out a newer ignored row says so in machine output, and the text
report’s epilogue names the demotion, as every bound states itself.
Keeping pure recency and dropping the demotion from the architecture was rejected: the
architecture’s reason, that a dependency install should not answer “what changed
recently”, holds for every caller.

**Decided 2026-12-01 by the maintainer (Q2, option A):** `--sort` is strict, and
`recent` is the heuristic view.
`recent` is its own ranked view, not a preset of `files --sort time`, and it ranks
gitignored files last only when the caller chooses no sort (`Selection::sort` is
`None`). Any explicit sort, on any view and on `recent` too, is exact order by that key,
with no demotion. `--reverse` and `--ignored exclude|include|only` still apply to
`recent`: `--ignored` decides which files the view considers, and the ranking orders
them, oldest first under `--reverse`. Pure recency is therefore one read on every route,
an opened root included: `recent --sort time` for regular files, or `files --sort time`,
which lists every kind.
Not observing ignore rules (`--no-gitignore`, `read_controls=False`) also ranks `recent`
by time alone, as a scope, but not on an opened root, which always observes them.
The accepted cost is that the ranking does not compose with other sorts, so “largest
files, gitignored last” is not available.
[Q2](#decisions-both-plans) records the options and why A was chosen.

**Cost:** the command line’s `--view recent` output with no `--sort` changes wherever an
ignored file is newer than the unignored files it would have shown; goldens are re-read
and the changelog says so.
A3’s descent (companion plan) serves the same order, and stating the demotion as an
exact count adds the cost item 5 there states.

**State:** #235 implements it (`fdu-lzxo`): a `recent` section counts what the ranking
passed over in `ignored_demoted`, the text report notes it, and the report schema moves
to `fdu.report/13`. #235 also states the rule in the engine architecture, beside the
ranked-recency contract.
#235 makes every explicit sort exact in `50431eb5`: `ViewSpec::ranks_ignored_last` ranks
only when `Selection::sort` is `None`, and engine, Python, and command-line tests pin
`--sort time` on `recent` to time order alone.

#### G2: Exact Changed Paths Beside Ancestor Impact

**The conflict:** `MAX_DIRTY_PATHS` (256) counts a change’s ancestors toward the bound,
and a removal names every removed entry, so removing or renaming about 250 entries, or a
`.gitignore` edit that reclassifies them, is one all-dirty commit (ledger P3), and every
follower rebuilds from a snapshot.

**Decided 2026-11-30 (Q4)**, jlevy/fdu#215’s decision 9: a commit’s impact carries exact
changed paths and ancestor paths as separate bounded lists, and a removed or renamed
subtree is named once by its root in a third bounded field, so merged impacts are a
plain union and a directory removed and re-created stays expressible; anything else past
a bound is all-dirty.
A path whose kind changed needs no field of its own: it is an exact changed path, and
its `Lookup` answers the new kind (ledger G4). The companion plan’s impact poll (item 6)
carries these lists.

**Accepted cost:** it changes what a dirty path means for every journal follower, which
the changelog names; the alternative, counting ancestors toward one bound, keeps every
large removal all-dirty.

#### G19 and G20: Observation Degrades Instead of Failing

**The conflict:** an observer loss after discovery sets the lifecycle to `failed`,
though the retained data is valid as of its version and `refresh` still works; an
observed `open` fails on every watch error #219 does not observe around: an inotify
watch limit (`ENOSPC`), `EMFILE`, an unreadable root, or a refusal under kqueue or a
scope that follows links.

**Decided 2026-11-30 (Q6)**, jlevy/fdu#215’s decision 7: after discovery, an observer
loss leaves the root `ready` with stale freshness and a typed issue naming the cause; an
`open` whose observation cannot start discovers and reports observation unavailable the
same way; `failed` stays for engine failure.
A caller that requires observation reads the state and closes the root.

**Why any caller gains:** valid data stays readable, and the loss of observation is
stated in the open rather than taking the root with it, as
[Fastest Answer the Data Allows, Never Silently Stale](../../architecture/fdu-design-principles.md#fastest-answer-the-data-allows-never-silently-stale)
asks of every route.

**Accepted cost:** a caller that treated `failed` as “stop serving” must now read
freshness and issues; keeping `failed` would keep taking valid data with the observer.

#### G12: A Portable Path Never Holds a Backslash

**The conflict:** the portable spelling escapes undecodable bytes and `%` only, so a
POSIX name `a\b.txt` keeps its backslash (ledger P5). A portable path then holds a byte
that is a separator on Windows, and fdu’s own ancestor-name validation refuses any value
holding `\`, so a directory named `a\b` cannot be named in a filter.

**Decided 2026-11-30 (Q9)**, jlevy/fdu#215’s decision 6: escape a backslash as `%5C` on
every platform (it can occur only on POSIX), updating ordering keys, goldens, Python
parity, and the engine architecture’s escaping paragraph, in one breaking minor release.
It lands before or with U1, whose validation, literal prefix (U6), and literal ancestor
components use the portable grammar.
After G12 a literal holding a backslash is refused and `a%5Cb` names the directory, so
U1’s validation is final from its first release.

**Accepted cost:** every stored portable identity that holds a backslash changes, and
such names sort differently, which is why it lands before an embedder stores portable
identities; leaving a backslash unescaped would keep a separator byte in portable paths
and a directory no filter can name.

#### U9: Continuations That Resume by Position

**The conflict:** the opened-root plan’s paging rules say “a later page fails with a
typed stale-version result if the index has changed”, and the engine architecture says a
caller “must restart after version invalidation rather than combine pages from different
versions”. That rule makes one-version assembly safe, and it makes a large listing
impossible while discovery or observation commits.

**Decided 2026-11-30 (Q5):** keep the rule as the default and add one opt-in.
`Continue` gains `on_moved: Fail | Resume`, default `Fail`. Under `Resume`, the record’s
structural position, which tree and flat continuations already store, resumes against
the current version; the page reports the version it read, and the record keeps the
chain’s first version.
A removed position resumes at its successor in the query’s total order.
`on_moved` is set through a new constructor that takes it, and
`ReadProjection::continue_from` keeps building the default, as #242’s surface
architecture says of any later field on a non-exhaustive variant (review B7 on #242).

**The guarantee:** every entry present at every version from the first page to the last
appears exactly once, in order; an entry inserted or removed during the chain appears at
most once; and `changes` from the first version to the last names every path that may
differ, so a caller that needs one version’s answer rereads those paths.
No historical image is retained, and the record bound is unchanged.

**Resolution of the rule:** when U9 is implemented, amend the paging rules in the
opened-root plan and the engine architecture together, to say a continuation is pinned
to its version by default and resumable by position on request.

**Why not a pinned continuation:** the pinned-reads plan (`fdu-dmcv`, phase 3) records
that a continuation could hold a pin and resume at its own version, which keeps one
version per chain but holds copied state for as long as a client takes to page; resuming
by position retains nothing.

**Why any caller gains:** any complete listing of a live root, from Rust or Python,
finishes without retained versions, which jlevy/fdu#215’s decision 1 preferred over
retaining them. **Verified:** the guarantee above as a generated-sequence property with
commits interleaved between pages; the default’s stale-version behavior unchanged.

**When, decided 2026-12-01 (Q24):** the implementation lands before the rebuild.
A host’s whole-catalog listing asks for more rows than `MAX_PAGE_ROWS` (Metabrowser’s
asks for pages of its whole discovery budget, `budget.max_files`), so it spans pages,
and under the default it cannot finish while discovery commits.

#### G13 and G14: Ignore Rules at the Repository Boundary

**The rule today:** fdu applies every `.gitignore` at or below the root and none above
it, with no repository detection, and an opened root always reads them.
Two cases differ from git: outside any repository git applies none (ledger P7), and when
the root is a repository subdirectory git also applies the rules above it (P8).

**Decided 2026-11-30 (Q7):** keep fdu’s rule outside a repository and state it as a
contract in the user-facing documentation: it never guesses a repository boundary, as
[Ignore Rules Are Observed by Default, and Never Guessed](../../architecture/fdu-design-principles.md#ignore-rules-are-observed-by-default-and-never-guessed)
requires, and it keeps an answer independent of where the root sits.
Following git outside a repository was rejected because it needs exactly that guess.
#230 states the rule (G13). For rules above the root (jlevy/fdu#215’s F21 and decision
8), add an explicit input, designed now and implemented later: the caller names a base,
such as a repository root, whose `.gitignore` files between it and the root apply, with
`.git/info/exclude`, global excludes, and `core.ignorecase` decided together.
The named base joins scope identity, so answers stay path-independent and nothing is
guessed.
This departs from decision 8’s preferred form, in which the caller supplies each
ancestor file’s text and watches it: fdu reads the files itself, so their content joins
scope identity and stays current without the caller running a second watcher.
The command-line spelling is chosen with the design.

### Phase 2: Designs Decided as Their Items Came Up

The maintainer decided these on 2026-12-01, each as recommended, and recorded the
decisions under [Decisions](#decisions-both-plans).

#### G11: A Row Says Which Ancestor Makes It Ignored

**Decided 2026-12-01 (Q12):** an opt-in `RowShape` field on report, page, and lookup
rows: the depth of the shallowest ignored component of the row’s path (`ignored_from`),
absent when the row is not ignored.
A tree page takes its shape on `ReadProjection::Tree`, which #242 marks
`#[non_exhaustive]` and builds through `ReadProjection::tree` (review B1 on #242).
Descendants of an ignored directory are ignored, so one integer gives a caller the whole
ignored ancestor set, with no second read to validate against the journal.

**Accepted cost:** one more field on every row route, opt-in; the alternative, a
follow-up lookup, costs a second read and a journal check.
The [non-goals](#non-goals) exclude only an unbounded list of ancestors.

**When, decided 2026-12-01 (Q24):** before the rebuild.
A recent-files view that includes ignored files and marks the folders that make them
ignored, as Metabrowser’s `/api/recent` does by default, otherwise rereads each row’s
ancestors.

#### G15: A Groups Tally

**Decided 2026-12-01 (Q19):** a `groups` view beside `types` and `families`, on every
surface, keyed by registry group, so a caller presenting groups reads a tally instead of
folding `types` rows by parsing the registry.
One query, one answer: a `summary` under `group_ids = [g]` equals the `groups` row for
`g`.

**Accepted cost:** a new view on every surface.
A group column on `types` rows was the smaller alternative; the view was chosen so each
of the registry’s three levels is both a selection (U2) and a tally.

**When (Q24):** a cost item, which can follow the rebuild.
With U2, each group’s tally is one `summary` report under `group_ids = [g]`, several to
a read, and the equality above makes it the same answer, so a host needs no code G15
would remove; G15 saves the walks.

#### U4: Tallies at the Registry’s Own Extension Level

**Decided 2026-12-01 (Q15):** the `extensions` view gains a level,
`raw | logical | canonical`, raw the default so output is unchanged (`--extension-level`
on the command line, a field in Python), answered at first by the walk, which is correct
on every surface.
The level is a field on `Selection`, which the public-types step (#242)
makes additive, and `Section::Extensions`, which #242 marks `#[non_exhaustive]`, reports
it (review A4 on #242). `Selection` keeps the per-report options (the size metric, the
clock, the presentation bounds, the sort, and U4’s level) when U1’s filter takes over
its admission fields, so the level stays on a type U1 does not replace.
A field of `ViewSpec::Extensions` was the alternative.
That unit variant could gain a field additively under Q3’s rule for caller-built
variants: marked `#[non_exhaustive]` with a constructor, as `Lookup`, `Tree`, and
`Continue` are, it is still built through the constructor and matched as
`Extensions { .. }`. The cost is that every `ViewSpec::Extensions` expression and
pattern outside the crate breaks once, and one of the 14 `Copy` views becomes
constructor-only, while the field on `Selection` breaks nothing; #242’s surface
architecture puts every per-view option there for that reason.
Q15 also decided maintenance, by measurement: canonical keys are bounded by the
registry, so they are maintained; logical keys would key the opened root’s per-directory
tally by classifier key (kind id plus logical extension), so they are maintained only if
their measured cardinality is bounded.

**Case against maintaining logical keys:** a logical extension is two free components
(`frame.0001.png` is `.0001.png`), so the key set per directory and per ancestor is
unbounded; the architecture keeps per-directory tallies raw so detached and command-line
answers stay what they were; the opened-root plan admits a new maintained key only with
measurement and an amendment.

**When, decided 2026-12-01 (Q24):** U4 lands before the rebuild.
That is the view level, answered by the walk, with maintained keys a cost item that can
follow, as the maintainer confirmed on 2026-12-02 (Q24). Metabrowser’s navigation
tallies extensions at the logical and canonical levels, and its shell reads that
navigation at startup through the root `/api/tree?depth=0` (`fetchRootSummary`,
`app.js:1963` at `f5cc74682`); `/api/index/meta` and `/api/capabilities` also read it,
for `metab --api` and the smoke probes.
Raw rows would disagree with its filter, which matches logical extensions.

#### A Tree Under a Node Budget

**Decided 2026-12-01 (Q16):** the tree view gains a node budget beside its depth,
breadth, row, and share bounds: expand the heaviest shown node first, across levels,
until the budget is spent.
Each expanded node lists its shown children and an exact remainder for the rest, as
bounded tree nodes already do (`fdu-knyw`). All bounds compose.
An unfiltered tree reads maintained roll-ups at a cost in the budget, not the root; a
filtered one shapes the selection walk’s result.
The command-line spelling is chosen with the design; Python gains a field.

**Why any caller gains:** “the N largest things, at any depth” is a bound a caller can
state in one number and a fixed depth cannot.
A presentation with fixed space, a treemap or a terminal of fixed height, needs it;
today it must fetch the whole tree to a depth (51,097 rows at depth 4 on a 51,105-entry
tree) and rank it itself.
With U6, it is also what makes a roll-up tree over an opened root cost its output rather
than a subtree walk (ledger G29). **Accepted cost:** a fourth tree bound to document,
whose name is chosen beside `--depth`, `--breadth`, and `--limit`, and an expansion
order that must be total (ties by canonical name bytes).
**Verified:** at most N nodes, rows partition totals, the order is total.

Graph previews share the presentation budget.
An explicit
[bulk graph export](plan-2026-11-30-fdu-code-structure-scanners.md#bulk-graph-format)
uses the same inventory and reports its own extraction coverage and protective bounds.

#### Watch Registrations Derived from Listings

**Decided 2026-12-01 (Q17)**, the end state of `fdu-eru0` and jlevy/fdu#215’s F15,
scheduled after the stack’s watch fixes: an observing root registers one non-recursive
watch per directory as it lists it, so what is watched equals what was listed.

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

#### G25: Remote Filesystems Report Observation as Degraded

**Decided 2026-12-01 (Q20)**, jlevy/fdu#215’s F28 and decision 12: at open, observation
consults the mount table `capacity.rs` already reads, and on a remote or unknown
filesystem (NFS, SMB, FUSE) it reports observation degraded, as G19 and G20 decide,
rather than trusting native events that may never arrive.
Detection comes first; a polling backend (F20) is a separate decision, made after
`fdu-rhu3`’s record is corrected: it was closed as implemented, but neither `main` nor
the stack has a polling backend.

**Why any caller gains:** a root on such a filesystem says it may be stale instead of
reporting `fresh`, so a caller can say so, refresh on demand, or close the root.
Keeping such a root current without native events is the polling decision, not a
caller’s own poller feeding `refresh()`, which would be the second watcher the contract
forbids.

#### G26: A Panic Raises an `OpenedIndexError` Subclass

**Decided 2026-12-01 (Q21):** `_opened_call` maps pyo3’s `PanicException` to an
`OpenedIndexError` subclass that carries the panic message.
The root already fails closed after a panic, so every later call raises
`OpenedIndexError`; only the first call’s exception type changes.

**Why the departure is safe:** PyO3 makes a panic a `BaseException` so that broad
handlers do not swallow a bug; the root fails closed, so nothing inconsistent is served
after the exception is caught.

**State:** #234 implements it as `OpenedIndexPanicError`.

#### G37: `prioritize` States Its Replacement Rule and Takes a Depth

**Decided 2026-12-01 (Q22):** document that each call replaces the priority set, so a
caller that chunks a long list keeps only its last chunk, and add an optional depth per
path, so a hint for one folder’s first levels does not pull its whole subtree ahead
(jlevy/fdu#215 F4).

**State:** #230 documents the replacement rule; the depth is not started.

#### G38: A Registry Classification Profile

**Decided 2026-12-01 (Q23)**, jlevy/fdu#215’s F1 and decision 5: the registry parser
accepts a classification profile at schemas 3 to 5, with presentation fields optional
and skipped when present, so a presentation-only registry change needs no fdu release.

**Accepted cost:** a parser that skips fields could skip one it should refuse, so the
profile names exactly the fields it skips.

### Awaiting a Second Caller, by Decision

**U10, a folder’s dominant key** (`fdu-v6cq`). A `RowShape` option on `Lookup` and tree
rows would give a directory row its largest key by bytes at a requested level, with its
share, read from the directory’s maintained tallies, retaining nothing new.
For a few rows it composes from one `extensions` report per row, and the field saves
round trips; for a treemap, one report per node does not fit one read
(`MAX_READ_PROJECTIONS`, 16), so there it is a capability (Q18), and its one caller
declined that need. **Comes back when** a second caller, or an fdu surface such as a
terminal tree column, needs it, as Q18 decided on 2026-12-01.

**Its first caller, examined and declined (2026-12-01, Q18):** Metabrowser’s treemap
colors each directory by its dominant extension, and
[review A on jlevy/metabrowser#1003](https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255)
argued that for a treemap the field is a capability, since one `extensions` report per
node does not fit one read.
The maintainer chose to drop that coloring from Metabrowser under fdu rather than unpark
U10, so U10 stays parked: a host need was examined and declined.
The treemap also orders cells of equal value by type, a folder’s by `dominant_ext`
(`treemap-layout.js:244` colors, `:257` orders, at `f5cc74682`), so equal-sized folders
lose that order too.

## Item States

A snapshot as of 2026-12-02, with `main` at `e5f51285`, where #243 upgraded tbd to
0.12.1, which changes no plan item.
Stack #228’s lower six layers merged into `main` on 2026-12-01 at `f7e82cf1`. Of its
nine open layers, #219 (on `main`), #220, and #230 to #235 are approved in review and
marked ready for review, and #242, the public-types step above #235, is an open draft
whose reviews A and B are addressed at `4a75b3d5` and whose review C is in progress.
Each bead carries the live state.
The five small layers #230 to #234 land when they are ready, ahead of larger items
earlier in the [recommended order](#recommended-order-both-plans); #235 lands with #242.

| Item | Ledger | Bead | Branch or PR | State |
| --- | --- | --- | --- | --- |
| Schema 5 registries | P6 | `fdu-qz8h` | jlevy/fdu#218 | Merged into `main` |
| Refused watch keeps path and errno | — | `fdu-b827` | jlevy/fdu#218 | Merged into `main` |
| Observe around an unreadable directory | G22, G23 | `fdu-idcf`; review fixes `fdu-u7q6`, `fdu-cj9i` | jlevy/fdu#219 | Open pull request, approved in review and marked ready for review; earlier review fixes in |
| Retire reconciled gaps | — | `fdu-vcr1` | jlevy/fdu#220 | Open pull request above #219, approved in review and marked ready for review |
| A directory arriving past the watch limit stays watched | G21 | `fdu-30of` | jlevy/fdu#220 (`c676f62d`) | Fixed on #220 |
| How public types evolve, per Q3 | — | `fdu-o7xt` | jlevy/fdu#242 | Decided; open draft pull request above #235 in stack #228, reviews A and B addressed at `4a75b3d5` and review C in progress; the stack merges through it, never #235 alone, so it ships with #235 |
| U1, one selection model | G18 | `fdu-2lvx` | `claude/wip-wt-fdu-sem` (`20d36b8b`, an unreviewed snapshot built on `EntrySelection`) | Decided (Q1); not started on the decided design, which reworks that snapshot |
| U2 | G18 | `fdu-ab6j` | `claude/fdu-classification-selection` | In progress: committed for `Flat` and `Aggregate` on `EntrySelection`, no pull request yet; moves to U1’s filter |
| U6, subtree and prefix scope | G10 | `fdu-uan9` | None | Decided (Q1); not started; with U1 |
| U8 | G18 | `fdu-faqv` | None | Not started; after the public-types step (Q3) |
| G16, subtree completeness | G16 | `fdu-0gyj` | None | Not started; after the public-types step (Q3) |
| U3 | G18 | `fdu-15ie` | None | Not started; the strict fix lands before the rebuild (Q24), the default listing (Q11) can follow; symlinks in no type group (Q25) |
| Relist a directory made readable | G24 | `fdu-e5z2` | None | Not started |
| G1, batched lookups | G1 | `fdu-x510` | None | Not started; after the public-types step (Q3) |
| G7, cancellable wait | G7 | `fdu-ete1` | jlevy/fdu#232 | Open pull request, approved and marked ready for review: a `changes_cancellable` method and a `ChangeCancel` handle, leaving `ChangeRequest` unchanged |
| G8, no-op refresh | G8 | `fdu-37a3` | jlevy/fdu#233 | Open pull request, approved and marked ready for review |
| G35, exported bounds | G35 | `fdu-bosc` | jlevy/fdu#231 | Open pull request, approved and marked ready for review, `MAX_REFRESH_PATHS` included |
| G5, lookups that evaluate a selection | G5 | `fdu-1hva` | None | Not started; after G1 and U1 |
| G9, recency ranking | G9 | `fdu-lzxo` | jlevy/fdu#235 | Decided (Q2; `--sort` strict, 2026-12-01); open pull request, approved and marked ready for review, report schema 13 |
| G2, exact changed paths | G2, G4 | `fdu-toux` | None | Decided (Q4); not started |
| G19 and G20, observation degrades | G19, G20 | `fdu-61o0` | None | Decided (Q6); not started |
| G12, backslash escaping | G12 | `fdu-q4qg` | None | Decided (Q9); not started; before or with U1 |
| U9 | G6 | `fdu-ciw9` | None | Decided (Q5); not started; lands before the rebuild (Q24) |
| G13 and G14, ignore rules at a repository boundary | G13, G14 | `fdu-qxjo` | jlevy/fdu#230 (G13) | Decided (Q7); #230, approved and marked ready for review, states the rule; G14 not started |
| G17, the work-budget edge | G17 | None | jlevy/fdu#230 | Decided (Q8); #230 states the rule |
| G11, ignored-from field | G11 | `fdu-u5x5` | None | Decided (Q12); not started; lands before the rebuild (Q24) |
| G15, groups tally | G15 | `fdu-xgkg` | None | Decided (Q19); not started; a cost item that can follow (Q24) |
| U4 | G29 | `fdu-dkrn` | None | Decided (Q15); not started; Q24 moves U4 before the rebuild, the view level, with maintained keys to follow (confirmed 2026-12-02) |
| Tree node budget | G29 | `fdu-g27f` | None | Decided (Q16); not started |
| Listed-directory registrations | — | `fdu-eru0` | None | Decided (Q17); not started; after #219 and #220 |
| G25, remote filesystems | G25 | `fdu-njx8` | None | Decided (Q20); not started; polling a separate decision |
| G26, panic mapping | G26 | `fdu-e0dm` | jlevy/fdu#234 | Decided (Q21); open pull request, approved and marked ready for review |
| G37, `prioritize` | G37 | `fdu-4oti` | jlevy/fdu#230 (documentation) | Decided (Q22); #230 states the replacement rule; the depth not started |
| G38, registry profile | G38 | `fdu-3j0w` | None | Decided (Q23); not started |
| U10 | — | `fdu-v6cq` | None | Parked by decision (Q18) until a second caller; its first caller’s need, Metabrowser’s treemap coloring, declined on 2026-12-01 |

## Implementation Plan

This plan’s epic is `fdu-jwor`; the correctness fixes in stack #228 are `fdu-wytt`. Two
phases, each one stack of reviewable pull requests above stack #228, in the order the
[recommended order](#recommended-order-both-plans) gives.

### Phase 1: One Selection Model, Honest Aggregates, and Change Following

- [ ] The public-types step (Q3, `fdu-o7xt`, #242): every exhaustive public type the
  plans extend becomes `#[non_exhaustive]`, with constructors where callers build it,
  once, before any item below extends one.
- [ ] U1: one admission-only filter for every opened projection; report rows carry
  `portable_path` and classification; nanosecond instants in Python (per Q1, with or
  after G12).
- [ ] U2: selection by kind, family, and group, on U1’s filter.
- [ ] U6: subtree and literal prefix scope.
- [ ] U8 and G16: leaf counts and subtree completeness in the roll-up.
- [ ] U3: the tree lists the leaf kinds a selection names, and per Q11 lists a symlink
  as a leaf by default, never following one out of the scanned tree.
- [ ] Relist a directory made readable, on every backend.
- [ ] G1: batched lookups.
- [ ] G7: a cancellable change wait (#232).
- [ ] G8: a no-op refresh commits at most once (#233).
- [ ] G35: exported bounds (#231).
- [ ] G5: lookups that evaluate a selection (after G1 and U1).

### Phase 2: Decided Designs

Decided on 2026-11-30:

- [ ] G9: one recency ranking on every route (Q2, #235).
- [ ] G2: exact changed paths and removals named by their root (Q4).
- [ ] G19 and G20: observation degrades instead of failing (Q6).
- [ ] G12: backslash escaping (Q9), before or with U1.
- [ ] U9: continuations that resume by position, with the paging rules amended (Q5).
- [ ] G13 and G14: fdu’s ignore rule documented (Q7, #230); caller-named ancestor rules.

Decided on 2026-12-01:

- [ ] G11: the ignored-from row field (Q12).
- [ ] G15: a groups tally (Q19).
- [ ] U4: the `extensions` view’s level; maintained keys by measurement (Q15).
- [ ] A tree under a node budget (Q16).
- [ ] Watch registrations derived from listings (`fdu-eru0`, Q17).
- [ ] G25: remote filesystems report observation degraded (Q20).
- [ ] G26: panic mapping in Python (Q21, #234).
- [ ] G37: `prioritize` depth (Q22); #230 documents the replacement rule.
- [ ] G38: a registry classification profile (Q23).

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

The report schema moves once per release, so Phase 1’s new fields share one bump; #235
already moves it to `fdu.report/13` for G9.

Public types break once, per Q3: the public-types step (#242) marks every exhaustive
public type the plans extend `#[non_exhaustive]`, with constructors for request structs
and caller-built variants, in the minor release that carries #235, and that release’s
changelog names the break once.
After it, adding a field or variant to a type Q3 lists is additive in Rust, and a public
type an item adds, such as U1’s filter, G1’s request variant and per-path result, or
G2’s exact-path lists, is `#[non_exhaustive]` from its first release (Q3). Each change
below is named in the changelog of the minor release that carries it:

- U1 replaces `EntrySelection` with its filter and changes what `ReportRequest` takes,
  in Rust and as Python’s `ReportProjection`; per Q1 the one-shot `Selection` follows in
  the same minor release or the next.
  Replacing a type stays a breaking change.
- U8 and G16 add fields to `RollUp`, `RollUpSummary`, and the rows and totals that
  report them (`TreeNode`, `SummaryRow`, and `TreeTotal` among them), and to Python’s
  `RollUpSummary` dataclass.
- G1 adds a batched lookup as new `ReadProjection` and `ProjectionResult` variants, G5
  extends the lookups, U9 extends `Continue` and the pages, G2 extends `Impact`, and G11
  extends `RowShape`, the `Tree` request, and the rows.
- G15 adds a `groups` view, section, and `MetricGroup` dimension, U4 a level on
  `Selection` that `Section::Extensions` reports, and the node budget a tree bound; G19,
  G20, and G25 may add issue causes.
- G14’s ignore base and G37’s `prioritize` depth may change a type or signature that Q3
  does not list, a break the release that makes it names.

In Python, new dataclass fields are appended with defaults; the positional row tuple
between the binding and `fdu.opened` is internal to the wheel.

Three decisions change what the command line prints, and each re-reads its goldens and
is named in its changelog:

- Q2: `--view recent` with no `--sort` ranks ignored files last and states the demotion;
  an explicit `--sort` stays exact (#235).
- Q9: every portable path that holds a backslash changes spelling, wherever a surface
  shows one.
- Q11: the default tree lists symlinks as leaf entries.

## Pull Request Map

Every pull request that carries this work, as of 2026-12-02 with `main` at `e5f51285`,
with the plan items and gaps it implements, the decisions it carries out, its beads, and
its state. Core plan items are numbered (item 1 to item 7, A1 to A7); this plan’s are U
and G items; gaps are the ledger’s. Stack #228’s open layers sit on one another in the
order listed, from #219 on `main` to #242; “approved” means its latest review, posted as
a pull request comment, approves it, and “ready” that it is marked ready for review.

| Pull request | Implements | Decisions | Beads | State |
| --- | --- | --- | --- | --- |
| #218 | Schema 5 registries (probe P6); a refused watch names its path and keeps its errno | — | `fdu-qz8h`, `fdu-b827` | Merged into `main` (`f7e82cf1`) |
| #222 | Core item 2, A1: admit before building rows | — | `fdu-pcgd` | Merged into `main` |
| #224 | Core item 3, work accounting (G28, in part) | — | `fdu-me3z`, `fdu-izps`; follow-up `fdu-5ao5` | Merged into `main` |
| #225 | Core item 2, A2: classification without allocation | — | `fdu-qt5b` | Merged into `main` |
| #226 | Core item 4, rows as tuples (G32, in part) | — | `fdu-6cmy` | Merged into `main` |
| #227 | Core item 2, A7’s first three fixes; G31 is the rest | — | `fdu-q5e0` | Merged into `main` |
| #219 | Observe around a directory the backend cannot register (G22, G23) | — | `fdu-idcf`, `fdu-u7q6`, `fdu-cj9i` | Open, approved, ready |
| #220 | Retire reconciled gaps; a failed registration stays reported (G21) | — | `fdu-vcr1`, `fdu-30of` | Open, approved, ready |
| #230 | G13’s rule, G17’s inclusive bound, and G37’s replacement rule, stated | Q7, Q8, Q22 (documentation) | `fdu-qxjo`, `fdu-4oti` | Open, approved, ready |
| #231 | G35, exported bounds | — | `fdu-bosc` | Open, approved, ready |
| #232 | G7, a cancellable change wait | — | `fdu-ete1` | Open, approved, ready |
| #233 | G8, a refresh that finds nothing changed commits once | — | `fdu-37a3` | Open, approved, ready |
| #234 | G26, `OpenedIndexPanicError` | Q21 | `fdu-e0dm` | Open, approved, ready |
| #235 | G9, ranked recency on every route; report schema 13 | Q2 | `fdu-lzxo` | Open, approved in review J, ready; its release needs the public-types step (Q3, #242) |
| #242 | The public-types step: every type Q3 lists becomes `#[non_exhaustive]`, with constructors; `ViewSpec::ALL` becomes a slice, `IssueKind::ALL` lists every cause, and `Error::is_request_bound` classifies the request bounds | Q3 | `fdu-o7xt` | Open draft above #235; reviews A and B addressed at `4a75b3d5`, review C in progress |
| #236 | G36’s sdist half; the pinned Rust 1.100 as the toolchain floor; let chains | — | `fdu-470s`, under `fdu-q81h`; `fdu-hs34`; follow-up `fdu-ytra` | Merged into `main` (`6deb48af`) |
| #237 | CI: concurrency groups, a Rust build cache, and measured timeouts | — | `fdu-whpk` | Merged into `main` (`6f90fac0`) |
| #238 | #236’s follow-ups: the build guard on cargo 1.100’s layout, and the toolchain setup steps in `AGENTS.md` | — | `fdu-u8r9`, `fdu-zsr4` | Merged into `main` (`1161690d`) |
| #223 | These two plans and the gap ledger | Q1 to Q25, recorded | `fdu-jwor`, `fdu-360v` | Open, ready |

## Recommended Order (Both Plans)

The order serves one test: when an embedder integration is rebuilt on fdu, nothing it
needs should reappear as host code (a translation, a merge, a retry, a remap, or a
hardcoded bound) or as a host contract that differs from fdu’s.

The numbered list is the order of need, not a merge order.
Small independent items land when they are ready, so #230 to #234 (Q7’s, Q8’s, and Q22’s
statements, G35, G7, G8, and G26) are landing ahead of steps 3 to 6, and #235 (G9) lands
with step 3 (#242, the layer above it), which its change to `Section` needs.
[What remains unimplemented](#what-remains-unimplemented) lists every item with no pull
request yet.

### Must Land Before an Embedder Integration Is Rebuilt

1. **Stack #228 through #220.** Its lower six layers (#218, #222, #224, #225, #226,
   #227) merged into `main` at `f7e82cf1` on 2026-12-01, with #224’s charge fixes
   (`fdu-izps`). #219 and #220 are approved in review and marked ready for review, with
   #219’s walk around a directory that vanishes before registration (`fdu-cj9i`) and the
   watch-limit loss (G21, `fdu-30of`, fixed on #220) in.
   The stack’s claims are the figures its tests guard.
2. **Q1 to Q9 decided** (done 2026-11-30, each as recommended; Q10 to Q25 followed on
   2026-12-01). Most need little or no code; deciding them first means a rebuilt host
   adopts fdu’s rules instead of translating them.
   #230 states Q7’s and Q8’s rules.
3. **Public types evolve per Q3** (`fdu-o7xt`), once, in the minor release that carries
   #235: #242, the layer above #235 in stack #228, an open draft whose reviews A and B
   are addressed at `4a75b3d5` and whose review C is in progress.
   The stack merges through #242, never #235 alone, so Q3’s break ships with #235’s
   change to `Section`. Every type Q3 lists becomes `#[non_exhaustive]`, with
   constructors for request structs and caller-built variants, before item 6, U1, U8,
   G16, G1, or any other item extends one.
4. **Pinned reports** (`fdu-p7q1`), brought from `claude/wip-wt-fdu-lock` up to `main`
   by merging. Without them every walking read stalls commits.
5. **Backslash escaping** (G12) per Q9, before U1 or in the same minor release: U1’s
   validation, U6’s literal prefix, and literal ancestor components use the portable
   grammar G12 fixes, and G12 changes every portable identity a host stores.
6. **One selection model:** U1 per Q1, with U2 and U6 in the same layer.
7. **Recency ranking** (G9) per Q2: #235.
8. **Change following:** batched lookups (G1), bounded and impact-only polls (companion
   item 6), exact changed paths per Q4 (G2), a cancellable wait (G7, #232), and a
   refresh that commits at most once (G8, #233).
9. **Observation degrades instead of failing** (G19, G20) per Q6.
10. **Honest trees and aggregates:** subtree completeness (G16) and leaf counts (U8),
    which share one ancestor merge and one report-schema bump, and U3’s strict fix per
    Q24: a selection that names symlinks lists them.
11. **Exported bounds** (G35, #231).
12. **Paging that finishes on a live tree:** continuations that resume by position (U9)
    per Q5, implemented before the rebuild per Q24.
13. **Tallies at the registry’s levels:** the `extensions` view’s level (U4) per Q15 and
    Q24, answered by the walk; Q24 moves the view level, with maintained keys to follow,
    as the maintainer confirmed on 2026-12-02.
14. **Rows that say why they are ignored:** the ignored-from field (G11) per Q12 and
    Q24.

### Can Follow

Cost items add no host code: a slower answer or a typed limit is an expected difference,
not a workaround.

- **Measurement first:** opened-root ledger jobs (`fdu-u9mr`), before A3; they also
  measure the demotion count Q2 adds to A3’s descent (Q13).
- **Cost:** A3 per Q13 (`fdu-6wo3`); the rest of A7 (`fdu-uat2`, `fdu-gz6f`); the
  volumes capacity count (`fdu-5ao5`); memory A6, A5, and A4; pinned pages and shallow
  copies; the report maximum per Q10 (`fdu-9q1b`), once reads walk a pin; macOS opened
  discovery (`fdu-5ymf`); the groups tally (G15) per Q19, which saves the walks of one
  `summary` report per group (Q24); maintained keys for U4’s levels per Q15 and Q24
  (confirmed 2026-12-02).
- **Semantics:** U3’s default listing per Q11, the node budget per Q16, lookups that
  evaluate a selection (G5), and caller-named ancestor ignore rules (G14) per Q7.
- **Observation and platform:** relisting a directory made readable (`fdu-e5z2`),
  remote-filesystem detection (G25) per Q20, listing-derived registrations per Q17, the
  `prioritize` depth (G37) per Q22, panic mapping (G26, #234) per Q21, and notify 9 once
  it clears the cool-off on 2026-12-05 (`fdu-ytra`), which re-examines the watch-around
  code in #219 and #220.
- **Packaging, toolchain, and CI:** the sdist fix, the toolchain floor at the pinned
  Rust 1.100, and let chains, merged in #236 (`fdu-470s` under `fdu-q81h`, and
  `fdu-hs34`) with #238’s follow-ups; faster CI, merged in #237 (`fdu-whpk`);
  free-threaded wheels (`fdu-8fu0`); and the registry profile (G38) per Q23.
- **Parked by decision:** U11 until the ledger jobs show repeated walks dominating a
  read (Q14), and U10 and the columnar accessor until a second caller (Q18); U10’s first
  caller’s need, Metabrowser’s treemap coloring, was declined on 2026-12-01.

### What Remains Unimplemented

As of 2026-12-02, these items have no pull request, in the order above:

- **Before the rebuild:** pinned reports (`fdu-p7q1`, in progress on
  `claude/wip-wt-fdu-lock`); G12 (`fdu-q4qg`); U1 (`fdu-2lvx`), U2 (`fdu-ab6j`,
  committed on `claude/fdu-classification-selection` on `EntrySelection`), and U6
  (`fdu-uan9`); G1 (`fdu-x510`), item 6 (`fdu-bxrr`), and G2 (`fdu-toux`); G19 and G20
  (`fdu-61o0`); G16 (`fdu-0gyj`), U8 (`fdu-faqv`), and U3’s strict fix (`fdu-15ie`); U9
  (`fdu-ciw9`); U4’s view level (`fdu-dkrn`); G11 (`fdu-u5x5`).
- **Can follow, cost:** the ledger jobs (`fdu-u9mr`); A3 (`fdu-6wo3`); the rest of A7
  (`fdu-uat2`, `fdu-gz6f`); the volumes capacity count (`fdu-5ao5`); A6, A5, and A4
  (`fdu-5d6e`, `fdu-xp09`, `fdu-moka`, each in progress on a branch); pinned pages and
  shallow copies (`fdu-v19o`, `fdu-rztb`); the report maximum (`fdu-9q1b`); macOS opened
  discovery (`fdu-5ymf`); G15 (`fdu-xgkg`); U4’s maintained keys (`fdu-dkrn`, confirmed
  2026-12-02).
- **Can follow, semantics:** U3’s default listing (`fdu-15ie`); G5 (`fdu-1hva`); G14
  (`fdu-qxjo`); the node budget (`fdu-g27f`).
- **Can follow, observation and platform:** relisting a directory made readable
  (`fdu-e5z2`); listing-derived registrations (`fdu-eru0`); G25 (`fdu-njx8`); the
  `prioritize` depth (`fdu-4oti`); notify 9 (`fdu-ytra`, not before 2026-12-05).
- **Can follow, packaging:** free-threaded wheels (`fdu-8fu0`) and the registry profile
  (`fdu-3j0w`).
- **Parked by decision:** U11 (`fdu-9zjw`), U10 (`fdu-v6cq`), the columnar accessor
  (`fdu-g20s`), and the core plan’s trade-offs B1 to B3.

### Why This Order

- The public-types step comes before every item that extends a public type, so callers
  break once, in the release that carries #235, whose `Section::Files` is the first
  extension (review A3, then review B3 on #223). #242 sits above #235, and the stack
  merges through #242, never #235 alone, so the two ship together.
- G12 lands before or with U1, so U1’s validation of a literal is final from its first
  release and a stored filter never changes what it admits (review B9).
- U1 is a filter designed from fdu’s predicates, not `EntrySelection` promoted (review
  A2), as Q1 decided.
- G9 was decided (Q2) before any code, and #235 implements it; A3 alone changes no order
  (review A1).
- G16 and U8 land before the rebuild: a lower bound that does not say so is an answer
  fdu’s principles forbid, and the only host-side workaround is walking descendants.
- U9, U4, G11, and U3’s strict fix land before the rebuild (Q24): review A on
  jlevy/metabrowser#1003 checked each need against Metabrowser’s code, and without each
  a rebuilt host writes the code this order’s test forbids or answers differently.
  Its catalog spans pages, which under the default it retries and cannot finish while
  discovery commits (U9). Its navigation, read at shell startup, needs logical and
  canonical extension tallies (U4). Its recent-files view includes ignored files and
  marks the folders that make them ignored, which takes a second read (G11). Its
  filtered trees keep symlinks, which a selection lists only after U3.
- G15 can follow as a cost item: with U2, each group’s tally is one `summary` report in
  the same read, so a groups view saves walks, not host code (Q24).
- G4 and G10 have no items of their own: G4 folds into G2, and G10 into U6.
- U11, U10, and the columnar accessor wait for a measurement or a second caller (review
  A6), now by decision (Q14, Q18). U10’s first caller’s need was examined on 2026-12-01
  and declined: Metabrowser drops its per-directory treemap coloring under fdu (Q18).

## Decisions (Both Plans)

One numbered list for both plans.
Every question is decided.
The maintainer decided Q1 to Q9 on 2026-11-30, because an embedder integration rebuilt
on fdu needs them, and Q10 to Q23 on 2026-12-01, each as recommended, Q11 with the rule
for symlinks it states.
On 2026-12-01 the maintainer also chose which requests Q2’s ranking governs (option A),
and, on an embedder’s review, decided Q24 and Q25 and kept U10 parked (Q18). Each keeps
its question and its recommendation or options, so the reason stays beside the decision.
A decision to wait (Q14, Q18) keeps its item parked until the stated condition holds.

The maintainer’s rule for every decision here: choose the best design, wherever it comes
from, and adapt the other side to it.
fdu does not take an embedder’s behavior because an embedder has it, and an embedder
adapts where fdu’s behavior is better (Q7, Q8); where fdu’s own design is the weaker
one, fdu changes (Q9).

### Needed Before an Embedder Integration Is Rebuilt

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
   Review E3 on #235 found that the ranking left `recent` no longer a preset of
   `files --sort time`, and asked whether it belongs to `recent` alone or to every
   bounded time sort. The options were:
   - A: `recent` is its own ranked view; `files --sort time` stays time order alone, the
     one-read route to pure recency, an opened root included; `--ignored` still applies
     to `recent`.
   - B: every time sort ranks ignored files last.
   - C: an explicit `--ignored-last` option, with `recent` as a preset of it.
   - D: drop the demotion, rejected on 2026-11-30 above.

   **Decided 2026-12-01 by the maintainer:** option A (“option A seems cleanest”),
   documented “cleanly that `--sort` is strict and `recent` is more heuristic”.
   Any explicit sort, on any view and on `recent` too, is exact order by that key, and
   `recent` ranks gitignored files last only when the caller chooses no sort
   ([G9](#g9-one-recency-ranking-on-every-route)). A was chosen because an explicit sort
   means what it says, pure recency is one read everywhere, no interface gains an
   option, and the `--ignored` filter still includes or omits gitignored files.
   Under B, an explicit time sort would mean something other than time order, and pure
   recency over an opened root, which always observes ignore rules, would take two
   reads. C adds an option to every interface.
   The accepted cost is that the ranking does not compose with other sorts, so “largest
   files, gitignored last” is not available.
   C remains a compatible later addition if that need appears.

3. **How public types evolve.** The plans extend these exhaustive public types, so every
   planned field or variant breaks callers (locations under `crates/fdu-core/src/` at
   the stack top `43c0ae32`):
   - request structs callers build: `ChangeRequest` (`engine_contract.rs:1197`, item 6),
     `ReportRequest` (`engine_contract.rs:1065`, U1 and G11), and the one-shot
     `Selection` (`query/query_selection.rs:309`, U1’s one-shot adoption under Q1, U4’s
     level, and the node budget);
   - caller-built enum variants: `ReadProjection::Lookup` (`engine_contract.rs:943`,
     G5), `ReadProjection::Tree` (`engine_contract.rs:953`, G11’s shape on tree pages),
     and `ReadProjection::Continue` (`engine_contract.rs:991`, U9);
   - enums that gain variants or options: `ReadProjection` (`engine_contract.rs:941`)
     and `ProjectionResult` (`engine_contract.rs:1159`), for G1’s batched lookup and its
     answers; `Error` (`engine_contract.rs:1869`), for G1’s path bound and U1’s filter
     refusal, each variant classified for Python inside `fdu-core` (review B2 on #242);
     `ChangeOutcome` (`engine_contract.rs:1206`) and its `Changes` and `Reset` variants,
     for item 6’s impact poll; `RowShape` (`engine_contract.rs:1033`, G11); `IssueKind`
     (`engine_contract.rs:591`, wherever G19, G20, and G25 add a cause); `ViewSpec`
     (`query/query_report.rs:39`) and `MetricGroup` (`query/query_report.rs:1027`), for
     G15’s `groups` view and dimension; `TreeOmissionReason`
     (`query/query_report.rs:825`, the node budget); and `Section`
     (`query/query_report.rs:1417`), whose `Files` variant #235 extends with
     `ignored_demoted`, which G15 extends with a groups section, and whose `Extensions`
     variant reports U4’s level;
   - returned values: `RollUp` (`index.rs:187`) and `RollUpSummary` (`index.rs:216`),
     for U8 and G16; `EntryValue` (`engine_contract.rs:903`, G16 and G11); `FileRow`
     (`query/query_report.rs:1344`, U1 and G11); `TreeNode`
     (`query/query_report.rs:761`, U1, U8, and G16); `SummaryRow`
     (`query/query_report.rs:1399`) and `TreeTotal` (`query/query_report.rs:1507`), for
     U8; `TreeOmission` (`query/query_report.rs:850`), `TreeRemainder`
     (`query/query_report.rs:894`), `IgnoredTally` (`query/query_report.rs:980`), and
     `EntryTotals` (`query/query_report.rs:1650`), for U8 and U3’s strict fix;
     `TreeDisplayLimits` (`query/query_report.rs:947`, the node budget); `ChangePoll`
     (`engine_contract.rs:1225`, item 6); `TreePage` (`engine_contract.rs:1019`) and
     `FlatPage` (`engine_contract.rs:1043`), for U9’s page version; and `Impact`
     (`engine_contract.rs:1709`, G2).

   Recommendation: take the break once, in one step of the recommended order that lands
   in the minor release carrying #235, before any item extends one of these types.
   Request structs become `#[non_exhaustive]` with constructors for their required
   fields; callers build them with a constructor or `Default` and then set public
   fields. A caller-built variant gets a constructor function and becomes
   `#[non_exhaustive]`, which forbids building it outside the crate, so callers build it
   only through the constructor.
   Returned values and their variants, and the enums that gain variants, become
   `#[non_exhaustive]`. The changelog names the change once; later fields are then
   additive, which `make semver-check` confirms.
   Documenting `Default` plus `..` as the way to build them would leave every addition a
   reported breaking change.
   **Decided 2026-11-30:** as recommended.
   The decision named `ChangeRequest`, `ReportRequest`, and `RollUpSummary`. Review B on
   #223 found `Selection`, `Lookup`, `Continue`, `RowShape`, `Section`, `EntryValue`,
   `FileRow`, `TreeNode`, and `Impact`, the items decided on 2026-12-01 added
   `ViewSpec`, `IssueKind`, and `TreeDisplayLimits`, and
   [review A on #242](https://github.com/jlevy/fdu/pull/242#issuecomment-7328900401)
   found `ReadProjection` and `ProjectionResult` (A2), so that G1 adds its lookup of
   many paths as new variants; `SummaryRow`, `TreeTotal`, and `MetricGroup` (A1); and,
   from #242’s sweep of both plans (A9), `ChangeOutcome` with its `Changes` and `Reset`,
   `ChangePoll`, `RollUp`, `TreeOmissionReason`, `TreeOmission`, `TreeRemainder`,
   `IgnoredTally`, `EntryTotals`, and `Error`.
   [Review B on #242](https://github.com/jlevy/fdu/pull/242#issuecomment-7331018714)
   found the rest: `ReadProjection::Tree` (B1) and `TreePage` and `FlatPage` (B6). The
   same rule covers them all, and it covers every public type a later item adds, such as
   U1’s filter, G1’s request variant and per-path result, and G2’s exact-path lists:
   each is `#[non_exhaustive]` from its first release, with a constructor where callers
   build it, as #242 records in the surface architecture (A8).
   [#242](https://github.com/jlevy/fdu/pull/242) carries the decision out: its reviews A
   and B were addressed at `4a75b3d5`
   ([A’s dispositions](https://github.com/jlevy/fdu/pull/242#issuecomment-7330497628),
   [B’s](https://github.com/jlevy/fdu/pull/242#issuecomment-7332535681)), and its review
   C is in progress. At that head every type above is `#[non_exhaustive]`. `Lookup`,
   `Tree`, and `Continue` are built through `ReadProjection::lookup`,
   `ReadProjection::tree`, and `ReadProjection::continue_from`, and a field one of them
   gains later is set through a new constructor that takes it (B7). The request structs
   are built through `ChangeRequest::new`, `ReportRequest::new`, and
   `Selection::default`. `ViewSpec::ALL` is a slice rather than an array, whose type a
   later view would change in a break `make semver-check` does not report (A3).
   `IssueKind::ALL` is declared with the enum, as `TimeBasis::ALL` is, so it lists every
   cause by construction (B3), and a test holds Python’s labels to the engine’s (A5).
   `Error::is_request_bound` classifies every error in a match with no wildcard, so a
   later bound, such as G1’s, does not compile until it is classified, and Python raises
   `OpenedIndexLimitError` by that class (B2). U4’s level goes on `Selection` and is
   reported on `Section::Extensions` (A4; see
   [U4](#u4-tallies-at-the-registrys-own-extension-level)). Types no planned item
   extends stay exhaustive, `Query`, `PageRequest`, and `ReadRequest` among them.
   Three planned breaks stay outside the step, each named by the release that makes it:
   U1’s replacement of `EntrySelection`, of `Selection`’s admission fields, and of the
   selection `Flat` and `Aggregate` take; G14’s caller-named ignore base, which may add
   a field to an exhaustive open or scope type; and G37’s depth, which changes
   `prioritize`’s signature unless it arrives as a new method.

4. **Dirty-path semantics (G2; #215 decision 9).** Recommendation: jlevy/fdu#215’s
   preferred form, as G2 proposes, with kind changes recovered by reread rather than a
   field of their own. **Decided 2026-11-30:** as recommended.

5. **Position-resumable continuations (U9, G6; #215 decision 1).** Recommendation: adopt
   the opt-in `Resume` with `Fail` the default, amending the opened-root plan’s and the
   engine architecture’s paging rules together.
   Decide it before the rebuild so a host designs its assembly around it; the
   implementation can follow, because the default is unchanged.
   **Decided 2026-11-30:** as recommended.
   Q24 moved the implementation before the rebuild on 2026-12-01.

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

### Decided as Their Items Came Up

10. **The report work maximum once reads walk a pin (ledger G28).** `MAX_PAGE_WORK`
    bounds a page’s rows and GIL hold, and a report’s walk under the lock; once a walk
    runs on a pin, the second reason is gone, and a filtered report over about a million
    entries still cannot be answered.
    Recommendation: keep the page bound, and give reports their own documented maximum,
    re-derived from what it then protects (a latency the caller chooses); A3 charges
    unfiltered views their maintained reads.
    **Decided 2026-12-01:** as recommended, once pinned reports land.
11. **U3’s default and symlinks in the tree.** List every admitted leaf in the default
    tree, under a schema bump?
    Recommendation: yes, with `--kind file,dir` as the composition that restores today’s
    output. **Decided 2026-12-01:** as recommended, with the rule for symlinks: the tree
    view lists a symlink as a leaf entry, with its own size, never its target’s, and
    nothing follows a symlink out of the scanned tree.
    Following stays governed by the scope’s existing `follow_symlinks` setting, which
    this build refuses to turn on, and never reaches past the root.
12. **The ignored-from field (G11).** Recommendation: adopt it as an opt-in row-shape
    field; one bounded integer removes a second read and its journal check.
    **Decided 2026-12-01:** as recommended.
13. **One recency order or none (companion A3).** Recommendation: the best-first
    descent, retiring `recent_files`, unless its measured worst case exceeds the bound;
    the alternative is one order per clock sharing A4’s paths.
    The descent has two worst cases: one wide directory of equally recent files, and,
    for the demotion count Q2 requires, every ignored file newer than the page’s last
    row, which after a dependency install is most of the installed tree.
    The opened-root ledger jobs measure both.
    **Decided 2026-12-01:** as recommended.
14. **U11 after the rebuild.** Recommendation: keep it waiting, and start it only if the
    opened-root ledger jobs show repeated walks dominating a read of several filtered
    reports after pinned reports, A3, U6, and G15 land.
    **Decided 2026-12-01:** as recommended; U11 stays parked until that measurement.
15. **U4.** Ship the view level now and decide maintenance by measurement?
    Recommendation: yes; maintain canonical keys, and logical keys only if their
    measured cardinality is bounded.
    **Decided 2026-12-01:** as recommended.
16. **The node budget.** Recommendation: adopt it, as the bound that makes a roll-up
    tree cost its output, with U6 the fix for the ledger’s G29; choose its name beside
    `--depth`, `--breadth`, and `--limit`. **Decided 2026-12-01:** as recommended.
17. **Listed-directory registrations.** Recommendation: adopt as the end state after
    #219, so what is watched equals what was listed and `open` returns before
    registration; schedule it after the stack’s watch fixes.
    **Decided 2026-12-01:** as recommended.
18. **Items awaiting a second caller (U10, the columnar accessor).** Recommendation:
    leave both waiting. A dominant key composes from one `extensions` report per row, and
    columns need a caller that processes whole pages; when one appears, plain columns
    come before packed buffers.
    **Decided 2026-12-01:** as recommended; both stay parked until a second caller.
    The same day,
    [review A on jlevy/metabrowser#1003](https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255)
    named U10’s first caller, Metabrowser’s treemap, which colors each directory by its
    dominant extension (`dominant_ext`), and argued that one `extensions` report per
    node does not fit one read, so for a treemap the field is a capability, not saved
    round trips. **Decided 2026-12-01 by the maintainer:** drop that per-directory
    coloring from Metabrowser under fdu rather than unpark U10, so U10 stays parked: a
    host need was examined and declined.
19. **A groups tally (G15).** Recommendation: adopt a `groups` view, so each of the
    registry’s three levels is both a selection (U2) and a tally.
    **Decided 2026-12-01:** as recommended.
20. **Remote filesystems (G25; #215 decision 12).** Recommendation: detection first,
    reporting observation degraded per Q6; decide a polling backend separately, after
    correcting `fdu-rhu3`’s record.
    **Decided 2026-12-01:** as recommended; the polling backend stays a separate
    decision.
21. **Panic mapping in Python (G26).** Recommendation: map it.
    The root fails closed after a panic, so the departure from PyO3’s convention hides
    no inconsistent state, and per-root error handling stops needing `BaseException`.
    **Decided 2026-12-01:** as recommended; #234 implements it.
22. **`prioritize` (G37).** Recommendation: document the replacement rule now and add an
    optional depth. **Decided 2026-12-01:** as recommended; #230 documents the
    replacement rule.
23. **A registry classification profile (G38; #215 decision 5).** Recommendation: adopt
    it, with the profile naming exactly the fields it skips.
    **Decided 2026-12-01:** as recommended.

### Decided on an Embedder’s Review

[Review A on jlevy/metabrowser#1003](https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255),
on the plan to rebuild Metabrowser’s inventory backend on fdu, checked the items it
needs from [Can Follow](#can-follow) against Metabrowser’s code at `f5cc74682`. The
maintainer decided what it raised on 2026-12-01, choosing among options put to them.
That plan merged into Metabrowser’s `main` as `1f362faf` on 2026-12-02
([jlevy/metabrowser#1003](https://github.com/jlevy/metabrowser/pull/1003)).

24. **What must land before the rebuild (U9, U4, G11, U3, G15).** Review A verified each
    need in Metabrowser’s code:
    - **U9:** `/api/catalog` asks for pages of `budget.max_files` rows, more than
      `MAX_PAGE_ROWS`, so its listing spans pages, and a page chain fails on any commit.
    - **U4:** navigation, which tallies extensions at the logical and canonical levels,
      is read at shell startup through the root `/api/tree`; `/api/index/meta` and
      `/api/capabilities` also read it, though the shell requests neither (review E on
      #223).
    - **G11:** `/api/recent` includes ignored files by default, and the browser reads
      the ignored folders it returns (`gitignored_dirs`).
    - **U3:** filters that keep symlinks, such as one that only hides ignored files.
    - **G15:** not needed, since with U2 each preset’s tally is one `summary` report per
      group in the same read, which G15’s own equality makes the same answer.

    Recommendation (review A): move U9, U4, G11, and U3’s strict fix before the rebuild,
    and leave G15 where it is.
    **Decided 2026-12-01 by the maintainer:** as review A recommends.
    U9, U4, G11, and U3’s strict fix (a selection that names symlinks lists them) join
    [Must Land](#must-land-before-an-embedder-integration-is-rebuilt), and G15 stays a
    cost item. U3’s default listing (Q11) can follow, as before, because the provider
    names kinds explicitly (review A). This plan read U4 in that decision, which moved
    U4 whole, as Q15’s view level, which the walk answers.
    **Confirmed by the maintainer on 2026-12-02:** only the view level must land, and
    maintained keys follow as a cost item.
    Maintaining its keys changes only cost, so by this order’s rule it stays under
    [Can Follow](#can-follow).
    Review E on #223 found the reading sound: Q15 leaves maintenance to measurement, the
    walk gives the rows maintained keys would, and maintaining canonical keys alone
    would not take Metabrowser’s navigation off a walk, since it tallies logical
    extensions too.

25. **Symlinks and type groups.** Metabrowser’s Python provider places every symlink in
    the `other` type group under Group by, while fdu’s classification places a symlink
    in no type group (U2), so an fdu-backed Group by could not give the provider’s
    answer: a union of a kind and a classification is not one U1 filter, and merging two
    reports is composition.
    Review A asked for a decision: adopt fdu’s rule, or name an fdu item.
    **Decided 2026-12-01 by the maintainer:** fdu’s rule stays.
    Type groups classify files only, and symlinks are listed and counted on their own,
    consistent with U3; Metabrowser’s Python backend changes to match.
    A `summary` under a group therefore counts what the `types` view counts for it,
    which is files only.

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
- Stack #228, bottom to top: jlevy/fdu#218, #222, #224, #225, #226, and #227, merged;
  then #219, #220, #230, #231, #232, #233, #234, #235, and #242, open
- [Review A on jlevy/metabrowser#1003](https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255),
  the embedder’s check of what it needs from this plan (Q24, Q25, and Q18’s first
  caller)
- [jlevy/metabrowser#1003](https://github.com/jlevy/metabrowser/pull/1003),
  Metabrowser’s plan to rebuild its inventory backend on fdu, merged into its `main` as
  `1f362faf` on 2026-12-02
- Beads: `fdu-jwor` (epic), `fdu-wytt` (correctness fixes in stack #228), `fdu-eru0`,
  `fdu-dmcv` (pinned reads), `fdu-8w5k` (where `EntrySelection` came from), `fdu-2ig2`,
  `fdu-knyw`, `fdu-5hip`, `fdu-or38`, `fdu-rhu3`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
