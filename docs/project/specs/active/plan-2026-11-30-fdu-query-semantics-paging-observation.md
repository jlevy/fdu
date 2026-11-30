# Plan: Query Semantics, Paging, and Observation for Opened Roots

**Date:** 2026-11-30

**Author:** fdu project, with Claude Opus 5.5

**Status:** Draft, for the maintainer’s review.
Phase 1 is strict improvements: what a read can select and what its rows say.
Phase 2 is five proposals that each need the maintainer’s decision before work starts.
Stack #228 already carries the three correctness and observation fixes below as open
draft pull requests.
[Item States](#item-states) records where each item stands.
The companion plan,
[core efficiency and concurrency](plan-2026-11-30-fdu-core-efficiency-and-concurrency.md),
owns the changes that keep answers identical and make them cheaper.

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
3. **Trees that hide symlinks silently.** The tree lists no symlink under any `kinds`, a
   selection of only symlinks returns nothing, and a folder holding only links reads as
   empty, because the roll-up counts files and directories only.
4. **Paging that cannot finish on a live tree.** A continuation fails when the version
   moves, discovery commits once per directory, so a large paged listing during
   discovery or churn never completes.
5. **Observation that stalls around an unreadable directory.** Fixed on Linux in stack
   #228; elsewhere, a directory made readable waits for an unrelated change inside it.

Phase 1 closes the first three and the last.
Phase 2 proposes designs for paging, tallies at the registry’s own extension level, a
dominant key per folder, a node-budgeted tree, and watch registrations derived from
listings; each changes a stated rule or adds a maintained structure, so each waits for a
decision.

## Use Case

An interactive file browser is the motivating case: a host that opens a root and serves
a filtered folder tree, folder breakdowns, recent files, and a quick-open list from it,
while discovery and observation commit.
Metabrowser is such a host; its audit of fdu 0.6.0 mapped each of its queries to native
reads and found the gaps above.

What such a host needs is what any caller of an opened root needs:

- One filter vocabulary, so a question asked of a page can be asked of a report, and a
  path from any row can be passed back into a lookup or a filter unchanged.
- Selection by the classification fdu already computes.
- Trees and counts that say what they omit.
- A complete listing of a changing tree, without fdu retaining old versions.
- Observation that converges when a directory becomes readable.

Changes that would serve only that host are [out of scope](#non-goals), with the reason.

## Goals

- One selection type for every opened projection, and one row identity across them.
- Selection by registry kind, family, and group on the surfaces that read selections.
- A report on a subtree costs that subtree.
- A directory’s aggregate says whether it holds symlinks or other leaves, and the tree
  never drops a selected leaf silently.
- Nanosecond instants are typed values on every surface.
- A directory made readable is listed again on every backend.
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
  - a list of each row’s ignored ancestors: a lookup of those ancestors answers it, and
    the journal lets a caller validate unpinned follow-up reads;
  - arbitrary preset filters as `(id, values)` pairs: registry groups (item U2) are the
    general form;
  - a fixed count of selections per read: one walk per read for many report projections
    is the general form, in the companion plan (U11).
- **jlevy/fdu#215’s other items.** Its decisions and proposed changes that neither this
  plan nor the companion plan names stay with that issue; dirty-path semantics (decision
  9), for one, changes what a commit names and is decided there.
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
  Review found that the first version could silently lose events through symlink
  aliasing and that its refusal handling was dead code against the backend library; the
  rework narrows the plan to inotify, to scopes that follow no link, and to fdu
  registering every arriving directory itself, and the reviewer’s probes pass after it.
- **#220** retires an observation gap once its scope is read again (`fdu-vcr1`), so
  reconciled gaps stop crowding real issues out of the 64-issue bound and `fdu --watch`
  repaints stop reporting a gap that no longer exists.

### What the audit found

Measured against an independent reference implementation on corpora from 36 to 500,521
entries, fdu 0.6.0’s report projection answered ranked recency, symlink-rejecting
filtered trees, age-grouped trees without symlinks, most navigation tallies, and every
roll-up node fact identically, from one read at one version.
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

## Design

Each item states its general API shape across `fdu-core`, the command line, and Python;
why any caller gains; what is retained and how it is updated; and how it is verified.

### Phase 1 Items

#### U1: One Selection and One Row Identity for Every Opened Projection

**Core:** `ReportRequest` takes an `EntrySelection` where it took the query’s
`Selection`; the rest of the query (views, sort, bounds) is unchanged.
Since `EntrySelection` composes `Selection`, there is one selection value, never two.
Inside an opened read, report file rows and tree nodes carry `portable_path`, and file
rows carry their `NameClassification` when the requested `RowShape` asks for it, as
`Flat` rows already do.

**Python:** `ReportProjection` takes an `EntrySelection`. `Selection.since` and `before`
also accept an `int` of nanoseconds since the epoch, beside `datetime` and the
`@seconds.nanoseconds` string.

**Command line:** no change.
One-shot reports keep native names, and a field a one-shot report does not produce is
absent, never empty.

**Why any caller gains:** one root has one filter vocabulary, as
[Model Every Key Concept Explicitly, in One Place](../../architecture/fdu-design-principles.md#model-every-key-concept-explicitly-in-one-place)
asks; a path from a report row passes into `Lookup` or a filter unchanged; a nanosecond
window needs no string formatting.

**Retained:** nothing; reports are pure readers.

**Verified:** a report under an `EntrySelection` agrees with `Flat` and `Aggregate` over
the same selection on every row both return; each row’s `portable_path` resolves through
`Lookup` to the same entry; window edges at 0 and ±1 ns around an instant that is not a
whole microsecond select the same entries from Rust and Python.

#### U2: Selection by Classification

**Core:** `EntrySelection.kind_ids`, `family_ids`, and `group_ids`, registry ids as
`NameClassification` names them.
The three lists form one classification filter: a file whose kind, family, or group is
listed in any of them is admitted, so “Python files and all data files” is one
selection. Only a file has a classification, so a nonempty filter admits no directory,
symlink, or other entry.

**Python:** the same three fields, in `fdu.opened`. `Flat` and `Aggregate` evaluate the
filter on `claude/fdu-classification-selection`; reports reach it with U1.

**Command line:** depends on [open question 1](#open-questions): the predicate reaches
one-shot reports, and so `--type`, `--family`, and `--group`, when `Selection` carries
it.

**Why any caller gains:** the selection matches the `types` and `families` views that
already report these identities.

**Retained:** nothing; evaluated from each file’s classification.

**Verified:** one query, one answer: a `summary` under `kind_ids = [k]` equals the
`types` row for `k`, and a family equals the sum of its kinds; ids are validated as the
registry spells them.

#### U6: Subtree Scope

**Core:** `EntrySelection.under: Option<PortablePath>`. `Flat` and `Aggregate` seek the
subtree’s key range in path order; a report starts its walk at that directory; an
unfiltered summary or tally reads that directory’s maintained roll-up.

**Python:** the same field.
**Command line:** none needed: a path argument already scopes a report.

**Why any caller gains:** a report on a folder of an opened root costs that folder, not
the root; a 13-node roll-up below a deep folder walked 4,216 rows of the whole root
before.

**Retained:** nothing; path order and roll-ups are maintained already.

**Verified:** results equal the same selection with an ancestor predicate over the whole
root; work is proportional to the subtree.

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

#### U3: The Tree Accounts for Symlinks

**Core, a strict fix:** a selection that names leaf kinds lists those kinds.
`kinds = [Symlink]` lists symlink leaves instead of nothing, and `[File, Symlink]` lists
both. With no kinds named, the tree lists directories and files, so default output is
unchanged. With U8, every node carries its symlink and other-leaf counts in machine
output.

**Core, versioned (needs the maintainer’s agreement):** list every admitted leaf when no
kinds are named. This changes the default tree wherever a symlink exists, so it ships
only with a report-schema bump and re-read goldens, and `--kind file,dir` reproduces
today’s listing exactly.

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

### Phase 2 Proposals

Each changes a stated rule, adds a maintained structure, or crosses a module boundary,
so each needs the maintainer’s decision, recorded under
[Open Questions](#open-questions), before work begins.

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

**Recommendation:** ship the view level; measure logical-key cardinality on real trees;
maintain canonical keys, and logical keys only if the measurement bounds them.

#### U10: A Folder’s Dominant Key

**Proposal:** a `RowShape` option on `Lookup` and tree rows: a directory row carries its
largest key by bytes at a requested level, with its share, read from the directory’s
maintained tallies (raw in every index; kind or canonical in an opened root, after U4).
Nothing new is retained.

**Case for:** “what is this folder mostly made of” is a one-row question any tree
presentation can show, a terminal column as well as a color.
**Case against:** one consumer so far, and it composes from one `extensions` report per
row; the field saves round trips, not capability.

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
**Case against:** a fourth tree bound to document, and its expansion order must be total
(ties by canonical name bytes).
**Verified:** at most N nodes, rows partition totals, the order is total.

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

## Item States

States as of this plan.
Nothing listed has merged.

| Item | Bead | Branch or PR | State |
| --- | --- | --- | --- |
| Schema 5 registries | `fdu-qz8h` | jlevy/fdu#218 | Open draft pull request |
| Refused watch keeps path and errno | `fdu-b827` | jlevy/fdu#218 | Open draft pull request |
| Observe around an unreadable directory | `fdu-idcf` | jlevy/fdu#219 | Open draft pull request, reworked after review |
| Retire reconciled gaps | `fdu-vcr1` | jlevy/fdu#220 | Open draft pull request, after #219 |
| U1 | `fdu-2lvx` | None | Proposed |
| U2 | `fdu-ab6j` | `claude/fdu-classification-selection` | In progress: committed for `Flat` and `Aggregate`, no pull request yet |
| U6 | `fdu-uan9` | None | Proposed |
| U8 | `fdu-faqv` | None | Proposed |
| U3 | `fdu-15ie` | None | Proposed; the default listing needs agreement |
| Relist a directory made readable | `fdu-e5z2` | None | Proposed |
| U9 | `fdu-ciw9` | None | Proposal, awaiting decision |
| U4 | `fdu-dkrn` | None | Proposal, awaiting decision |
| U10 | `fdu-v6cq` | None | Proposal, awaiting decision |
| Tree node budget | `fdu-g27f` | None | Proposal, awaiting decision |
| Listed-directory registrations | `fdu-eru0` | None | Proposal, awaiting decision |

## Implementation Plan

This plan’s epic is `fdu-jwor`; the correctness fixes in stack #228 are `fdu-wytt`. Two
phases, each one stack of reviewable pull requests above stack #228.

### Phase 1: One Selection Vocabulary and Honest Trees

- [ ] U1: reports take `EntrySelection`; rows carry `portable_path` and classification;
  nanosecond instants in Python.
- [ ] U2: selection by kind, family, and group.
- [ ] U6: subtree scope.
- [ ] U8: symlink and other-leaf counts in the roll-up.
- [ ] U3: the tree lists the leaf kinds a selection names; the default listing only if
  agreed.
- [ ] Relist a directory made readable, on every backend.

### Phase 2: Decided Proposals

Each starts only once its open question records a decision.

- [ ] U9: continuations that resume by position, with the paging rules amended.
- [ ] U4: the `extensions` view’s level; maintained keys by measurement.
- [ ] U10: a folder’s dominant key.
- [ ] A tree under a node budget.
- [ ] Watch registrations derived from listings (`fdu-eru0`).

## Testing Strategy

- **Goldens and parity:** every new field, flag, and view option goes through the shared
  golden corpus and Python parity; changed goldens are read, not regenerated blind.
- **One query, one answer:** each new predicate is held to an existing view or
  projection that answers the same question (U1, U2, U6), and each new count to a walk
  (U8).
- **Opened-root sessions:** U1’s rows, U9’s resumed chains, and the relist scenario are
  canonical sessions.
- **Observation:** the relist and registration changes run against real backends and the
  scripted backend; they change what a walk records and which system calls a watch
  makes, so they pass [the Linux host gate](../../guides/linux-host-gate.md) before
  merge.
- **Path independence:** unchanged registry of known violations: empty.

## Rollout Plan

The report schema moves once per release, so Phase 1’s new fields share one bump.
U1 changes `ReportRequest`, a public `fdu-core` type, so it ships in a minor release
with a changelog entry, and Python’s `ReportProjection` changes with it.
The command line’s default output is unchanged unless U3’s versioned change is agreed.
Phase 2 items each amend this plan with their decision first.

## Open Questions

1. **One selection type.** Should `Selection` and `EntrySelection` become one type, so
   the command line and one-shot reports gain the predicates only opened reads have
   (classification, subtree, suffix, exact name, ancestor, maximum size)?
   Recommendation: yes, as the end state; it changes `Selection`, a released public
   struct, so it is decided on its own.
   [The CLI invents nothing](../../architecture/fdu-design-principles.md#same-concepts-at-every-level-the-cli-invents-nothing),
   and a capability in one surface but not the others is unfinished.
2. **U3’s default.** List every admitted leaf in the default tree, under a schema bump?
   Recommendation: yes, with `--kind file,dir` as the composition that restores today’s
   output.
3. **U9.** Amend the paging rules as proposed?
   Recommendation: yes; the default stays version-pinned.
4. **U4.** Ship the view level now and decide maintenance by measurement?
   Recommendation: yes.
5. **U10.** Adopt the dominant-key row shape, or leave it composed?
6. **Node budget.** Adopt it, and under what name?
7. **Listed-directory registrations.** Adopt as the end state after #219?

## References

- [Core efficiency and concurrency](plan-2026-11-30-fdu-core-efficiency-and-concurrency.md)
- [Opened-root inventory engine](plan-2026-08-25-fdu-opened-root-inventory-engine.md),
  especially Coherent reads and Paging and continuations
- [Engine architecture](../../architecture/fdu-engine-architecture.md), Reads, Queries,
  and Paging; Native Observation; Classification and Extension Levels
- [Surface architecture](../../architecture/fdu-surface-architecture.md)
- [Design principles](../../architecture/fdu-design-principles.md)
- jlevy/fdu#215, the embedder’s decisions and proposed changes: decision 1, F6, F8, F10,
  F12, F15, F26
- Stack #228, bottom to top: jlevy/fdu#218, #222, #224, #225, #226, #227, #219, #220
- Beads: `fdu-jwor` (epic), `fdu-wytt` (correctness fixes in stack #228), `fdu-eru0`,
  `fdu-dmcv` (pinned reads), `fdu-2ig2`, `fdu-knyw`, `fdu-5hip`, `fdu-or38`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
