# The fdu Performance Loop

How we make fdu faster without fooling ourselves.

This is a development workflow, not a CI gate.
Nothing here runs in `make check`, and nothing here blocks a merge.
It exists so that any contributor — human or agent — can pick the loop up months later,
re-run it, and get numbers comparable to the ones already recorded.

New here? To run the next iteration, start at
[the runbook’s Current Pickup](performance-loop-runbook.md#current-pickup).
[The campaign status report](../reports/report-2026-08-14-performance-campaign-status.md)
is the history of how the loop has been run, through exp-202. This document is the
protocol.

The companion documents are the
[experiment ledger](../reports/report-2026-08-10-fdu-performance-experiments.md), which
records every experiment and its verdict, the
[platform tuning guide](platform-tuning.md), which records which regime each tuning
constant was measured in and therefore where it is evidence, and the
[end-to-end performance plan](../specs/active/plan-2026-08-09-fdu-end-to-end-performance-testing.md),
which owns the generated-corpus evidence harness this loop borrows from.

The division between them is that this guide owns the protocol, the ledger owns the
results and is regenerated from artifacts rather than edited, and the platform guide
owns the mapping from a shipped constant back to the run that chose it.

## Why a loop and not a list of optimizations

Two failure modes make performance work worthless, and both are easy to fall into.

The first is optimizing what is not slow.
Intuition about where a filesystem walker spends its time is reliably wrong; the
baseline profile for this project found 20% of the time in `open`, which nobody
predicted. So the loop never begins with a change.
It begins with a profile.

The second is believing an improvement that is not there.
A laptop’s timings drift by several percent over the course of a few minutes as thermal
state, background processes, and page-cache warmth move around.
Measuring all of the old build and then all of the new one measures that drift as much
as it measures the code.
So the loop interleaves variants trial by trial and decides on *paired* differences, and
it treats anything under 3% as noise regardless of how good the story is.

## What we measure

A single number cannot tell you whether a change is good.
A change that halves wall time by burning four cores is a different thing from one that
halves wall time by doing less work, and only one of them is still a win on a busy
machine. Every run therefore records all of these, per trial:

| Dimension | Field | What it tells you |
| --- | --- | --- |
| Wall time | `wall_ns` | What the user waits for, including process spawn |
| Component time | `component_ns` | The engine’s own timer around just the measured work |
| Total CPU | `cpu_ns` | user + system; the real cost of the work |
| User CPU | `user_cpu_ns` | Time in our code: allocation, hashing, tree building |
| System CPU | `system_cpu_ns` | Time in the kernel: `getdirentries`, `stat`, `open` |
| Blocked | `blocked_ns` | `wall - cpu`; I/O waits and scheduler delay |
| Tail spread | `*_p95_over_median` | The right tail as a multiple of the median: what a user waits through on a bad run |
| Peak RSS | `peak_rss_bytes` | Whether a speedup was bought with memory |
| Page faults | `minor_faults`, `major_faults` | Allocation churn; major faults mean real disk |
| Context switches | `voluntary_*`, `involuntary_*` | Contention, and whether threads are thrashing |

`cpu_ns / wall_ns` is the parallelism actually achieved, and it is the number that
explains most surprises.

The tail is the number the accept rule cannot see.
Every verdict rests on a paired median, which is right — it controls for host drift —
and it is silent about a distribution with a heavy right side.
The index tier ran 456 ms to 1,489 ms across fifteen consecutive samples on a quiet
host, a 3.3× spread, while the aggregate tier over the same fifteen spread 1.04×; the
difference is allocation and page faults, and it is latency a user notices.
So each arm reports `p95_over_median` alongside its median, the ledger prints it beside
a verdict once it reaches 1.5×, and a structural experiment may pre-register a target on
it. At twelve trials the p95 index is the second-largest sample — a real order statistic
of that run rather than an estimate of a population quantile, and it should be read that
way.

Two axes cross these dimensions:

- **Cold start** — no fdu snapshot exists.
  Everything must come from the filesystem.
  This is `cold-scan-index` (walk plus index build) and `cold-scan-producer` (walk only,
  which isolates the syscall layer from the index).
- **Warm start** — a compatible snapshot exists and is revalidated against the tree.
  This is `warm-revalidate` (load plus reconcile) and `warm-snapshot-load` (load only).

The names “cold scan” and “warm start” describe **fdu snapshot state**, not the
operating-system filesystem cache.
Disk-usage tools read directory and inode/vnode metadata rather than file payloads, so
“disk-cache warmth” here mostly means namespace and metadata state, not cached file
contents.

The local optimization loop and published M1 comparison use `os_cache: warm-steady`. The
comparison establishes that state with one complete independent fingerprint walk, then
at least one full-tree warmup per tool; the definitive run used three.
It means a repeated workload after explicit warmup.
It does **not** claim every metadata object remains resident: the near-million-entry
subject is larger than the host’s vnode target, and macOS may recycle metadata while a
scan is in progress.
That capacity-pressured steady state is representative of rerunning a CLI over a large
working tree and is the right primary regime for judging user-space and syscall
overhead.

Controlled-cold results answer a separate question: first access after boot or eviction,
cache pressure beyond RAM, and remote or provisioned storage.
They may change both absolute time and relative rankings, so no warm result is
extrapolated into a cold claim.
The future Linux product matrix measures both states because Linux offers a repeatable
privileged control. Following the useful part of
[diskus’s published protocol](https://github.com/sharkdp/diskus/blob/90196e950017d25b2940e8e0fda51a321ca66e1a/README.md#benchmark),
each controlled-cold sample runs `sync` and writes `3` to `/proc/sys/vm/drop_caches`; a
separate verified-warm job performs explicit warmups.
Those labels remain invalid unless the runner records preparation success per sample.
The paired schedule, exact oracle, immutable fingerprint, work classes, binary and host
provenance, and raw resource metrics still apply in both regimes.

On macOS, `/usr/sbin/purge` only promises to *approximate* initial-boot buffer-cache
conditions. A purge-cold run is therefore a separately labeled diagnostic, not
controlled-cold release evidence; a dedicated APFS test volume remounted between samples
is the stronger future protocol.

A third axis crosses these two: whether the host is bare metal or virtualized, recorded
as `host_virtualization`. It changes what a *cold* sample can mean and nothing else.
Virtualization has not been measured to distort user-space cost, syscall cost,
allocation, or thread scheduling, so a **warm** result from a VM is ordinary evidence
about the environment most fdu runs happen in — a container, a CI job, a cloud instance,
a WSL session — and is not second-class for being virtual.
What a hypervisor does distort is the storage beneath the guest: its page cache sits
under the guest’s, so writing `3` to `drop_caches` inside the guest does not reach the
disk.
That makes exactly one class of claim untestable on a VM — anything whose mechanism
is device latency or I/O ordering, which is why H73 and the queue-depth hypotheses are
marked as needing bare metal and the io_uring results were not treated as settling the
cold question. All three axes belong in every recorded result; the ledger counts them
into its regime coverage table.

### Host-pressure regimes

Scheduling and release claims also declare one host-pressure regime before measurement:

| Regime | Contract | What it can support |
| --- | --- | --- |
| `quiet` | At most 25% instantaneous CPU busy before and after every sample | Quiet-host confirmation |
| `controlled-interactive` | A declared number of synthetic CPU workers, with at most 25 percentage points of unexplained busy time | Reproducible interactive-load evidence |
| `uncontrolled` | Pressure is recorded but does not invalidate timing | Exploration and discovery only |

On macOS the decision gate uses a one-second delta of Mach host CPU counters.
Load average remains descriptive because it remembers the benchmark’s own worker threads
after a sample exits.
AC power, normal thermal pressure, the synthetic load process, and the boundary
observations must all remain available.
Missing or out-of-envelope data invalidates the sample; a later clean sample does not
replace it inside the fixed-N cell.

### Per-layer counters

Wall time says how long a run took; it does not say what the run *did*. Two results in
this ledger were hard to read for exactly that reason — the allocator turned out to be
about 35% of a cold scan’s engine work and only callgrind could see it, and `exp-051`
predicted a component and was scored on a wall.

The probe and shipped CLI always contain thread-local tallies at the filesystem, index,
and allocation layers.
`FDU_COUNTERS=1` records and prints them to stderr after the run; the probe’s JSON on
stdout is unchanged, because counters describe an implementation rather than the
measurement contract.

```shell
make perf-probe-release  # the probe lives in fdu-core; control handling is always compiled in
PROBE="$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')/release/examples/perf_probe"
FDU_COUNTERS=1 "$PROBE" scan-index --root TREE 2>&1 >/dev/null
```

A 450k-entry cold scan reports, per entry: 15.4 allocations, 11.0 reallocations, 11.9
roll-up merges, and a 93.6% parent-memo hit rate.
That last number is `exp-051`’s mechanism, which previously took a callgrind run to see.

The counters are cheap enough to leave on — `exp-052` measured the overhead at +0.03%
[−3.31%, +3.76%] cold and −1.06% [−1.96%, +0.31%] warm, both spanning zero, which bounds
it below about 3.3% rather than establishing zero.
Three choices buy that: counters are thread-local and non-atomic, per-entry paths are
counted rather than timed, and allocation counting rides on an operation that already
costs tens of nanoseconds.

They localize cost to a layer without attributing it to a call site — no stack sampling,
no live-byte tracking, both of which cost enough to change what they measure.
When a counter raises a question it cannot answer, the answer is a callgrind caller
tree, read as a tree and not as a flat profile.
The 11.0 reallocations per entry above were such a question (`fdu-zgxd`): a heap profile
attributed most of them to the probe’s own verification oracle, so an attribution run
passes the probe’s `--no-oracle` flag to keep harness allocations out of the counters.

## The reference tree

Timings against a generated corpus answer a different question than timings against a
real one.
Generated corpora are uniform; real trees have a `node_modules` with 6,800 tiny
JavaScript files at depth 12 next to a `.git` with a handful of large packs, and the
distribution is what stresses a walker.

The size of that difference is now measured rather than asserted, and it is larger than
the accept gate. Against a syscall floor, on subjects matched for entry count and
directory width, replacing generated filenames with a real tree’s moves fdu from 1.35×
to 1.42× and `/usr` itself sits at 1.59×, while the same substitution moves a peer
walker barely at all.
Roughly 15 percentage points of fdu’s distance from the floor is invisible on a uniform
corpus — enough to reverse a peer ranking, which
[the floor report](../reports/report-2026-08-23-metadata-walk-floor.md) records
happening to its own first draft.
Treat a generated-corpus figure as a lower bound on real-tree cost, and never let one
establish an ordering between tools.

The content tier has its own version of this, and it cuts the other way — a generated
corpus can make a change look *better* than it is.
`gen_tree.py` writes anything over 256 bytes with `os.truncate`, so its files are holes:
595.7 MB apparent against 26.3 MB allocated on the 15,977-file subject, a factor of
22.6. Reading a hole costs nothing, so per-file bookkeeping is most of a cold content
job there and a corner of one on real source.
exp-064 measured a change at −13.40% on that tree; exp-065 measured the same binaries at
−2.38% on 10,703 files of real Rust source, both correct, the same absolute saving
against denominators that are not comparable.
Depth compounds it: the generated tree is depth 16 against the real tree’s 10, and a
per-file ancestor walk pays for every level.

The recorded CPU tells you which half of that gap is the mechanism and which is the
regime, and it is worth reading before concluding anything about transfer.
Per-file *user-CPU* saving moved only 1.31× between those two subjects, close to what
depth alone predicts; per-file *wall* saving moved 4.36×. The difference is conversion:
0.95 of each saved CPU microsecond became wall on the tree of holes and 0.29 did on
dense source, where the reader threads had real work to hide the saving behind.
So a result carries two questions, not one — what was the denominator, and **was the
saving on the critical path of the regime it will ship into?** A change that deletes
consumer CPU is worth its full measured wall where the consumer is the bottleneck and
almost none of it where the kernel or the reader is, with the mechanism unchanged
throughout.

Two fields in the subject record predict this before a run happens, and both were
sitting in exp-064 unread.
`tree_apparent_bytes` far above `tree_allocated_bytes` means sparse files and therefore
a flattered content-tier percentage; `tree_max_depth` sets how much a per-file ancestor
walk costs. The ledger now prints the ratio whenever it reaches 2×, so a reader meets it
beside the number rather than after being surprised by one.

### The nominated set

One real tree retires a generated-corpus ranking and cannot establish a real-tree one.
Real trees differ from each other along exactly the axes that decided every recorded
transfer failure — name shape, directory width, depth, file density — so a set spread
across characters is what makes “this transfers” a claim about more than one accident.

A host nominates its own set, because `root_id` hashes an absolute path:

```shell
make perf-subjects        # observe this host's set and write the redacted document
make perf-subjects-check  # re-observe and report what has moved since
```

The nominations file (`explorations/benchmarks/subjects.local.json`) is local and
gitignored — it holds paths, which the loop never records.
The document `perf-subjects` writes is redacted and committable: labels, characters,
shapes, `root_id`s and provenance, which is everything a reader needs to know what a
claim rests on and nothing that says where it lives.

Two rules, answering two questions.
A *subject* can decide an accept when it is dense and holds at least 50,000 entries —
that is the campaign’s “at least one nominated real tree in the paired set”, and one
such subject is enough.
A sparse tree is a generated tree wearing a real one’s clothes whatever its provenance
says: reading a hole costs nothing, which is precisely the property that inflated
exp-064’s cold figure from −2.38% to −13.40%. A small tree fails differently: the
smallest subject ever to resolve a verdict at the 3% gate on this record is 60k, and on
a 5,838-entry tree the gate is a single millisecond of spawn jitter.
Below either bar a subject still screens; it just cannot decide.
A *set* can carry a ranking or transfer claim when its deciding subjects span at least
three of `source-checkout`, `package-cache`, `system-prefix` and `media-tree` — one real
tree retires a generated-corpus ranking and cannot establish a real-tree one.
`perf-subjects` prints both verdicts, and says which subjects decide.

Each host commits its own document, named by host class
(`nominated-subjects-darwin-arm64.json`), because a set is a fact about one machine.

Drift is expected — a nominated tree is somebody’s live working directory — and
`perf-subjects-check` exists to make it visible rather than to forbid it.
What matters is that a reader is told before comparing last month’s number with today’s.
The Darwin/arm64 set was re-nominated on 2026-09-18: rustup is 77k (was 175k), and the
source-checkout is the live metabrowser clone (the 2026-08 corpus path is gone).
Current sizes are in [the runbook standing](performance-loop-runbook.md#current-pickup);
the action order is in [Current Pickup](performance-loop-runbook.md#current-pickup).

### Say where the tree came from

Every experiment must record `tree_provenance`: the generator command with its
arguments, the clone source and revision, or the reason no recipe exists.
Set `tree_reconstructible` when following it yields a tree of the same shape.
`make perf-record` takes `--tree-provenance` and `--tree-reconstructible`, which is the
moment to write it — the run itself cannot know.

The digest is not a substitute, and the two answer different questions.
`tree_engine_digest` binds inode, device, mtime and ctime, so it tells you whether the
tree in front of you is the one that was measured, and a regenerated tree never matches
it: re-running `gen_tree.py` reproduced exp-064’s subject on all eight shape fields and
produced a different digest.
Shape is what a timing rests on and what provenance can promise.

A generator recipe names the generator’s revision, because the generator decides the
shape and an edit to it changes the tree while the command stays identical.
`gen_tree.py` hard-codes its seed, so its command plus its blob hash is a complete
recipe and its command alone is not.

Where no recipe exists — a live workspace, an unpinned clone — say so in the field
rather than leaving it empty.
A result whose subject cannot be obtained is still evidence, but only its author can
ever re-run it, and the reader is entitled to know that before building on it.
Of the 65 artifacts recorded before this rule, exactly one named how its subject was
built, and that one omitted the argument that determined the tree.

The fields above are the first slice of a larger fix.
Recording provenance stops a subject being unobtainable; it does not stop a number
measured on one subject being quoted as a general claim, which has happened three times
on the record.
[The evidence-scope plan](../specs/active/plan-2026-08-23-experiment-evidence-scope.md)
owns that work — a derived subject profile, a required `verdict.scope`, and the
qualifier rendered inline wherever a figure is — and supersedes this section once it
lands.

The loop therefore runs against a real directory the operator nominates, and treats it
as immutable and confidential:

- It is never written to.
  Snapshots go to a scratch directory outside it.
- No path from it is ever recorded.
  The tree is identified by `root_id`, the SHA-256 of its absolute path, plus counts,
  byte totals, a depth histogram, and an extension histogram.
- Every trial is checked against an independent oracle.
  A Python walk computes the same `fdu-index-record-v1` digest the engine computes; if a
  trial’s digest disagrees, the sample is marked invalid and kept, never silently
  dropped. A faster number that came from skipping entries is not a faster number.
- The tree is fingerprinted before and after every run.
  If it changed, the run says so and exits nonzero, because timings taken against two
  different trees are not comparable.

The repository’s `explorations/benchmarks/` subtree is the standard self-contained large
local testbed.
Its 2026-08-13 comparison fingerprint contained 901,963 entries across the
ignored generated corpus, benchmark environment, harness, schemas, and result fixtures.
It excludes volatile Git and Rust build state while retaining realistic language,
dependency, and generated-file distributions.
Generated state moves the exact count, so the protocol fingerprints every run rather
than treating one million as an eligibility cliff.
It is not a committed reproducible corpus and must never be compared by path or assumed
count across machines.
The inactive `cache-pressure-12x` tree under the ignored benchmark corpus is the stable
720,805-entry replication subject on this checkout.
Use it when background builds make the live workspace mutate, and fingerprint it afresh
because it is generated state, not a committed fixture.

Clean up generated replication subjects after an experiment unless the next planned run
needs them. `explorations/benchmarks/corpus/realtree-scratch/` is ignored, can grow to
tens of gigabytes and hundreds of thousands of entries, and is reproducible from the
retained base tree. First confirm that no benchmark process is using it, then move that
scratch directory to Trash on macOS or use the platform’s equivalent recoverable
cleanup. Keep `explorations/benchmarks/corpus/realtree/` unless the base tree itself is
intentionally being rebuilt.
Moving data to Trash does not guarantee physical space is reclaimed until the user
empties Trash.

### Temporary volumes on macOS

A RAM disk is not the default place for builds, temporary files, or claim-grade
benchmarks. It can isolate a named synthetic experiment from device latency, but that is
also why its result does not describe a normal APFS or HFS+ volume backed by storage.
Use the ordinary filesystem for real-tree evidence and ordinary task-scoped scratch
space for Cargo targets, virtual environments, package caches, and test output.

If a synthetic experiment specifically requires a RAM-backed filesystem, use one image
at a time and no larger than the measured need.
Record its purpose, capacity, mount point, and cleanup owner in the active bead.
Keep the primary checkout and every unique result outside the image.
An experimental linked worktree may live on the image only while the experiment runs; it
must be clean or have its changes committed or stashed before the experiment ends.

Audit before creating an image so an interrupted agent does not leave a second one:

```shell
hdiutil info
git worktree list --porcelain
df -h /System/Volumes/Data
```

For every existing `ram://` image, map the image to its exact device and mount point
from `hdiutil info`, then inspect the mount before deciding it is disposable:

```shell
diskutil info /Volumes/FDUPerfExperiment
lsof +D /Volumes/FDUPerfExperiment
git -C /Volumes/FDUPerfExperiment/fdu-worktree status --short --branch
df -h /Volumes/FDUPerfExperiment
```

Do not interpret moving a file to Trash on the image as reclamation.
macOS moves it to that volume’s `.Trashes` directory, so it still occupies the
RAM-backed filesystem.
APFS clones can also make Trash’s logical total exceed the physical blocks in `df`.
Detaching destroys everything left on the RAM disk and is the reclamation step only
after the preservation checks below.

Before handoff, stop every writer, preserve dirty source and unique results outside the
image, and verify `lsof` reports no open paths.
Resolve the exact mount point again and detach without `-force`:

```shell
hdiutil info
lsof +D /Volumes/FDUPerfExperiment
hdiutil detach /Volumes/FDUPerfExperiment
git worktree prune --dry-run --verbose
```

Run `git worktree prune --verbose` only when the dry run names the now-absent temporary
worktree and no other entry.
Then verify that `hdiutil info` no longer lists the image, the mount is gone, and system
pressure has fallen:

```shell
hdiutil info
git worktree list --porcelain
df -h /System/Volumes/Data
memory_pressure
```

If detach reports that the resource is busy, do not force it.
Find the remaining process with `lsof`, stop that work normally, and repeat the
preservation checks.
A new agent must perform this audit before starting another performance run; an
unexplained RAM disk is cleanup work, not a shared cache.

For a publishable `explorations/benchmarks/` run, first finish every benchmark-harness,
environment, corpus, schema, and result-fixture change.
Copy immutable release binaries outside the root; write scratch snapshots, immediate
baselines, JSON, Markdown, and command output outside the root too.
The Make defaults use `/tmp/fdu-realtree`, and the harness rejects explicit state paths
inside the measured root.
Then run no benchmark test, environment update, corpus mutation, or other writer until
the post-run fingerprint completes.
The v3 fingerprint records redacted counts, depth, byte totals, and in-tree hard-link
duplication.
A precomputed baseline is optional: the tool-comparison harness always takes
its own immediate pre-run fingerprint, and any pre/post drift makes the run
non-publishable.

## The loop

```
1. PROFILE   — profiling build, symbols, --repeat, sampling profiler.
               Produces self-time by layer. No timing claim.
2. HYPOTHESIS— write down what you think is slow, why, and what you expect
               to happen to which metric. Before the change.
3. CHANGE    — smallest diff that tests the hypothesis. One idea per experiment.
4. MEASURE   — release build, --repeat 1, interleaved against the control,
               >= 12 paired trials.
5. DECIDE    — the accept rule below. Record the verdict either way.
6. COMMIT    — accepted changes commit alone, with their numbers in the message.
               Rejected changes are reverted and recorded in the ledger.
```

Steps 1 and 4 use different builds on purpose.
Profiling needs symbols and thousands of stacks, which means a `profiling` build
repeating the work in one warm process.
Timing needs the artifact a user actually gets, which means an unmodified `release`
build doing the work exactly once.
Mixing them produces numbers that describe neither.

### The accept rule

A candidate is accepted when, on paired wall-time differences at equal ordinals:

- the median change is at least **3% faster**, and
- the 95% bootstrap interval of that change lies entirely below zero, and
- no sample was invalidated by the oracle, and
- the complexity is worth it.

The first three are arithmetic and live in
[`explorations/benchmarks/realtree/ledger.py`](../../../explorations/benchmarks/realtree/ledger.py).
The fourth is a judgment and is written down as one.

The accept metric is wall time by default, with one narrow exception: when a hypothesis
*pre-registered* a different signal in the registry before any measurement ran (as the
research backlog does for several), acceptance may be taken on that declared metric,
with the reasoning stated in the record.
A post-hoc metric switch — measuring on wall, missing, and then finding a metric that
passes — is never an accept.
exp-009 is the worked example: its registry row predicted the load *component*, the
component cleared decisively while wall was diluted by probe overhead, and the record
says exactly that.
A 4% win that adds a lock, a thread pool, and two new failure modes is
not automatically worth taking, and the ledger records the reasoning when we decline it.

### The denominator, and when the loop is done

The accept rule compares a candidate against yesterday’s binary, which can say a change
paid and can never say how much is left.
[The floor report](../reports/report-2026-08-23-metadata-walk-floor.md) supplies the
missing denominator — the parallel syscall floor per tier per subject — and three rules
follow from having one:

- **A hypothesis states its budget.** Alongside tier and platform, it names the tier’s
  current ×floor and the share of the remaining gap its mechanism can reach.
  On a tier at or under 1.25× the floor, that statement is the justification for running
  the experiment at all, and “the profile shows a hot symbol” does not meet it — the
  floor gap is the budget every hypothesis on that tier shares.
- **Re-screening is floor-aware.** After an accepted change, re-derive the tier’s ×floor
  (`make perf-floor`, `fdu-33ri`) before trusting any queued number: two hypotheses
  aimed at the same µs/entry divide one budget, which this record has confirmed three
  times (H13/H18, H74/`fdu-91ts`, H89/H86).
- **A tier can close.** A tier in a regime is closed when its ×floor on the nominated
  real subjects reaches its threshold — 1.25× aggregate, 1.4× index, stat-floor-bound
  warm open, sidecar-load-bound warm content — or when two consecutive re-screens
  produce no hypothesis naming at least 3% of the remaining gap.
  Closure is a recorded result in this registry, not a fade-out, and it is what lets the
  campaign end somewhere other than exhaustion.

Two tracks run under one accept rule.
A **tuning** experiment changes one variable and faces the gate as always.
A **structural** experiment changes a representation, runs once as a composite —
exp-022’s 542-line precedent, restated for H86 by
[the headroom review](../research/research-2026-08-15-consumer-structural-headroom.md) —
and is gated on the differential oracle plus pre-registered targets that must include
tail spread, because a 3.3× wall spread is user-visible latency the paired median cannot
see.
Forcing a representation change through per-piece 3% gates measures conversion costs
the end state deletes; the composite is the honest unit of decision.

Accept evidence also names its subject class: at least one nominated real tree in the
paired set, with generated corpora as screening — the reference-tree section above
carries the measured reason.
Current prioritization across tiers lives in
[the campaign-2 plan](../specs/active/plan-2026-08-23-fdu-performance-campaign-2.md),
not here; this document owns the protocol and the registry.

### Qualifying a scheduling policy takes one extra step

A change to *how much work runs concurrently* — worker counts, scaling triggers, opener
pools — has a failure mode the accept rule above cannot see.
Its behavior can depend on the order work completes in, and completion order is not a
property of the tree.
When it does, two runs over the same corpus are not repeated samples of one thing; they
are samples of whichever policy path each run happened to take.
A paired interval computed across them describes the mixture, and it will look like
ordinary noise.

So a scheduling policy is qualified in three stages, in this order:

1. **Characterize the policy deterministically.** Replay explicit completion orders
   through the real decision code and assert what it concludes.
   This needs no host and no quiet machine, it runs on every platform in CI, and it is
   what distinguishes a policy defect from ambient variance.
   `scan::tests::completion_order` is the worked example; it holds a tree constant,
   varies only completion order, and shows the shipped calibration reaching opposite
   decisions.
2. **Screen on discovery samples.** Verify every real phase from the bounded runtime
   trace rather than from generation order.
   Discovery may eliminate candidates and select one arm, but it cannot confirm that
   arm.
3. **Confirm a survivor on held-out samples.** Use a disjoint paired/interleaved matrix
   in the required quiet and controlled-interactive regimes.
   For paired percent change where positive is slower, the 95% interval’s upper bound
   must be at most +3% for noninferiority; a lower bound above +3% establishes
   inferiority. CPU, system CPU, RSS, faults, context switches, exactness, and policy
   stability have independent pre-registered gates.

Running these in the other order wastes the measurement.
A sweep over a trigger constant whose decision window still closes on an
unrepresentative prefix is partly measuring the prefix, and a heterogeneous corpus will
not reproduce its own result.

The first stage is not a substitute for the second.
Determinism establishes that a policy asks a well-posed question; it says nothing about
what the answer is worth, and a candidate that is only order-robust is screening output
rather than a confirmed winner.
[The adaptive-worker gap-closure report](../reports/report-2026-08-15-adaptive-worker-gap-closure.md)
is the worked example: repeated and staged controllers corrected the late-window
sensitivity but regressed wall time by about 59–61%, so no arm survived discovery and
there was nothing legitimate to confirm.

Policy claims consume `fdu-scan-diagnostics-v1`. The trace is bounded by policy events,
not entries, and records decision ordinals, service windows, ready and in-flight work,
worker counts, handoff backlog, and backend usage.
An outcome difference is recorded as completion-order sensitivity; it is structural harm
only when the history itself is impossible or violates a pre-registered invariant.
Missing or truncated fields, an unverified generated phase, stale binary provenance,
corpus mutation, baseline drift, or fewer than the fixed number of valid pairs makes the
dependent decision inconclusive.

Release comparisons add two more proofs.
A claim-grade provenance manifest binds a clean source revision, lockfiles, build argv,
artifact hashes, host, filesystem, and collectors.
For a cross-revision comparison, supply `--artifact-source control=$CONTROL_SOURCE` to
provenance capture, provenance verification, and `realtree measure`, using the manifest
artifact’s label and the checkout that built it.
Repeat the option for each artifact built outside the primary checkout.
The primary checkout identifies the harness and any artifact without an override; each
explicit checkout must remain clean and match its binary’s recorded revision, lockfiles,
and toolchain throughout verification.
Checkout paths stay local and are not serialized into the manifest.
Control semantics are always compiled in, so every performance build measures the
shipped matcher, including on a tree with no control files.
The default-command and summary probes run through the one-shot report planner, which
observes `.gitignore` as the caller says, so by default they measure what `fdu PATH` and
`fdu --view summary PATH` do, and `--no-controls` measures `--no-gitignore`; an
observing summary falls closed to the index rather than the aggregate-only plan.
Artifacts recorded before that change measured the command line’s controls-off scope, so
compare them with `--no-controls` runs of later revisions.
Index-returning cold scans and opened discovery keep control discovery enabled.
Per-request scope is the part of the work contract that decides control observation.
The `watch` build feature is unnecessary for these jobs: opened discovery does not
attach an OS watcher.
Record each artifact’s exact build arguments.
A historical revision that still had the `gitignore` build feature needs
`--features gitignore` to keep control semantics, and one built without it must be
identified as such, not presented as a controls-enabled control.
An installation attestation then proves the native Cargo or wheel-installed command, its
effective bash/zsh resolution, its native payload, and a real cache-off scan.
The competitor adapter must establish exact work before any timing is accepted.

## The record is a soft-schema artifact

Every turn of the loop leaves one Markdown file in
[docs/project/experiments/](../experiments/), and the split inside that file is what
makes the loop cumulative rather than a pile of session notes.
The YAML frontmatter carries what a tool reads: the tree fingerprint and host, the
paired medians and bootstrap intervals per job and metric, the complexity cost, and a
`decision` drawn from a fixed set.
It is validated against
[`experiment.schema.yaml`](../experiments/experiment.schema.yaml) at `status: enforced`.
The Markdown body carries what no schema can hold: what the profile suggested, what was
actually tried, and why the number meant what we said it meant.
Neither half has to pretend to be the other, so a refuted hypothesis costs one file and
stays findable months later.
That is what lets the ledger lead with its failures.

- **The contract is compiled, not hand-written.** `make perf-schema` compiles the schema
  from the Pydantic model in
  [`explorations/benchmarks/realtree/experiment.py`](../../../explorations/benchmarks/realtree/experiment.py),
  and `make perf-schema-check` fails on drift.
  The model is the source of truth, and its field descriptions are the documentation
  every artifact ships with.
- **The measured half is never retyped.** `make perf-record` lifts the medians and
  intervals straight out of the run JSON and asks the operator only for what a
  measurement cannot supply: the hypothesis, the change being tested, the complexity,
  the verdict, and one sentence of reasoning.
- **The ledger is a view, not a document.** `make perf-ledger` regenerates it from the
  validated artifacts, so the report cannot drift from the record; an artifact that
  stopped matching the contract fails the build instead of quietly contributing a wrong
  row. Even the regime-coverage table is counted from artifacts rather than maintained by
  hand.
- **The record has to agree with itself.** The compiled schema checks shape; the model
  also checks that `verdict.change_pct` is the paired `primary_metric` change in the
  results entry for `primary_job`, within 0.01 points (one unit in the last digit the
  ledger prints), and that `verdict.kept` names an arm the decision can keep.
  It runs on every read — recording, the ledger, the projection, and
  `make perf-evidence-check` — because the drift gates cannot see this defect: they
  prove the generated views match the record, and regenerating makes them match a wrong
  record just as well.
  exp-116 and exp-119 each shipped a cross-job ratio as their headline and were green
  through every gate until a person read them.
  The gate also refuses to pass over zero records, or over records none of which stated
  a headline, so an empty or mis-pointed run cannot look clean.

Structure earns its place here only because something reads it: the accept rule and the
ledger tables. Any loop that proposes something, measures it, and decides can keep its
record the same way; [softschema](https://github.com/jlevy/softschema) documents the
format, the CLI, and this pattern as a playbook.
Extracting this whole loop — the contract, the statistics, the generated views, and the
protocol — into a framework other campaigns can adopt is planned in
[the framework extraction spec](../specs/active/plan-2026-08-22-experiment-loop-framework-extraction.md),
which also records what metabrowser’s independent re-implementation of the method
confirmed about which parts are invariant.

## Publishing the evidence

Two documents are generated from the artifacts, and neither is ever edited by hand.
`make perf-ledger` builds the per-experiment ledger; `make perf-report` builds
[the charted page](../reports/performance-evidence/index.html), which is what a reader
outside the project is given.
[The evidence report](../reports/report-2026-08-20-fdu-performance-evidence.md) is the
hand-written record over both: every round, what it found, and where each platform
stands.

Adding an experiment is therefore three commands and one judgement.

1. `make perf-record ARGS="..."` writes the artifact from the run JSON.
2. `make perf-ledger` regenerates the ledger.
3. `make perf-report` regenerates the projection and the page.
4. Commit all of it together.
   `make check` runs `perf-report-check`, which re-derives both generated files and
   fails if the committed copies no longer match the artifacts, so a new experiment that
   is not published is caught before it is merged rather than after.
   It also runs `perf-evidence-check`, which is the gate regeneration cannot satisfy: a
   record whose headline is not its own measurement fails there whether or not the views
   were regenerated from it.

The judgement is the preparation date.
It lives in the projection rather than being read from the clock, so regenerating
without changing an artifact changes nothing and the drift check does not fail at
midnight for reasons unrelated to the evidence.
Stamp a new one when the page is republished for people to read:

```
make perf-report PREPARED=2026-09-01
```

Commit the run beside its record as `evidence/exp-NNN/run.json.gz`, and record from that
path so `run_artifact` names it.
A run is hundreds of kilobytes of JSON that no reviewer reads line by line; fifteen of
them committed plain were most of one pull request’s diff.
`make perf-store RUN=<run.json> OUT=docs/project/experiments/evidence/exp-NNN/run.json.gz`
compresses it deterministically, as
`gzip.GzipFile(filename="", mode="wb", fileobj=out, compresslevel=9, mtime=0)` does:
with an `mtime` of 0 and no file name, nothing about when or where it was written lands
in the file. It also writes the file whole, so a crash cannot leave a truncated artifact
for a record to name.
Every reader of a run goes through one loader that accepts both forms, which is why the
plain `.json` artifacts recorded earlier stay as they are, and `perf-test` fails if a
committed `run_artifact` does not load.

Three properties of the page are worth preserving deliberately, because each was got
wrong once and each fails silently.

- **The paired change and the two medians are different numbers.** `change_pct` is the
  median of the paired differences; `control_median` and `candidate_median` are marginal
  medians of each arm.
  Under host drift they disagree, and in this record they differ by more than two
  percentage points on 20.3% of measurements (435 of 2,146 metric comparisons through
  exp-191). Anything new that reports a change must take it from the paired figure, and
  must not invite a reader to divide the absolute values into it.
- **Absolute values only mean something against their own subject.** A new figure that
  puts two subjects on one axis has to normalise, and has to keep synthetic subjects
  visibly apart. [`timeline.py`](../../../explorations/benchmarks/realtree/timeline.py)
  marks a subject generated when its `tree_provenance` names a generator in
  `TREE_GENERATORS` (`gen_tree.py` or `benchmarks.generate`), and otherwise by the
  hand-maintained `SYNTHETIC_SUBJECTS` labels; a constructed tree whose provenance names
  neither generator, adversarial or not, must be added to that label set or it will be
  averaged in with ordinary work.
  The million-entry `balanced` tree both tool comparisons use was drawn as a real
  subject until the corpus generator joined that list.
- **A rejected candidate is not the product’s state.** Anything plotting “where we are
  now” must read the kept arm, and the record says which that is: `verdict.kept` is
  `candidate`, `control`, or `neither`, and when it is omitted the decision implies it —
  an accepted candidate is kept, anything else leaves the control.
  `perf-record` writes it on every new artifact so the claim sits in the diff under the
  decision. State it whenever the decision implies the wrong arm: an accepted
  build-profile screen the release profile never adopted is `control` (the page once
  reported its candidate as the product’s latest cost), a rejected change that shipped
  anyway is `candidate`, and an evidence stage that decided a claim about code which
  ships regardless is `neither` — exp-103 rejected H86’s Linux floor claim while the
  candidate stayed in the stack, and neither arm it measured is the shipped binary.
  This used to be a hand-maintained list in `timeline.py`, and seven experiments were
  mislabelled across two branches while it was.
  A bar-only re-decision of one run (exp-150 / exp-151) carries the original
  `run_artifact` and does not count as a second measurement.

A new figure belongs in `report_html.py` beside the others, drawn as inline SVG from the
projection.
It must not fetch anything: the page is a single file that has to render from
a `file://` URL, offline, on a machine that has never opened it.
Its stylesheet and script must be ASCII, because the output is emitted with character
references and neither `<style>` nor `<script>` decodes them; the tests in
[`test_timeline.py`](../../../explorations/benchmarks/realtree/tests/test_timeline.py)
enforce this along with the standalone document shape.

## Hypotheses

Kept as a live list; the *ordering* — which of these to run next and why — is in
[Current Pickup](performance-loop-runbook.md#current-pickup).
[The post-H115 headroom block](../specs/active/plan-2026-09-19-post-h115-remaining-headroom.md)
records the earlier Darwin queue, not current priorities.
[The campaign-2 plan](../specs/active/plan-2026-08-23-fdu-performance-campaign-2.md) is
the floor-anchored strategy, not the live queue.
Numbering is shared with the
[performance-frontier research](../research/research-2026-08-10-performance-frontier.md),
whose backlog owns H12–H46; new hypotheses from any source take the next free number
(H139–H143 used on
[Linux parallel validation](../specs/done/plan-2026-09-19-linux-parallel-validation.md)
on [#94](https://github.com/jlevy/fdu/pull/94); H144–H146 reserved on
[Linux performance iteration](../specs/done/plan-2026-09-20-linux-performance-iteration.md);
H147 used for the Linux transient recycle keep; H148 recorded on
[the Linux PGO screen](../specs/done/plan-2026-09-20-linux-pgo-screen.md) (folded onto
[#97](https://github.com/jlevy/fdu/pull/97)); H149 is the leftover-timer restore mix on
[#105](https://github.com/jlevy/fdu/pull/105); H150 and H151 are the progress handle’s
cost on [#120](https://github.com/jlevy/fdu/pull/120); H152 and H153 are the exact
`content-query` oracle and shared-resolution keep; H154 and H155 are the Linux
replication and post-H153 profile follow-ups; H156–H159 are the Linux tool comparison of
[2026-09-27](../reports/report-2026-09-27-fdu-linux-tool-comparison.md); H160 is the
cache-policy default that followed it; H161 is the ignore-aware transient summary;
H162–H170 come from the pdu comparison on a real Linux tree; H171–H173 are the 0.2.2
design study’s; H174–H180 come from
[the overnight plan of 2026-09-29](../specs/active/plan-2026-09-29-linux-overnight-performance-loop.md);
H191 and H192 are the tree age column’s two designs on
[#191](https://github.com/jlevy/fdu/pull/191), H193 is its Linux give-back, and H194 is
its machine-output instant written into a fixed buffer; H195 is the single-root guard
for several roots on [#192](https://github.com/jlevy/fdu/pull/192), H196 their per-root
fixed cost, and H197 H169’s third phase, parent-relative directory opens, measured
against the age column’s Linux price, and H199 the restore join of the per-unit sidecars
on [#241](https://github.com/jlevy/fdu/pull/241)) so no id ever means two things.
The next free ids, and any blocks reserved for parallel work, are in
[Current Pickup](performance-loop-runbook.md#current-pickup).
Each hypothesis is stated so it can be wrong, with the metric that would show it.
Status is updated as experiments resolve them; see the ledger for results.

The 2026-09-18 honesty pass (`fdu-p0nc`) reconciled this table with the engine that
shipped in 0.1.0 and with artifacts through exp-104. Two bookkeeping failures had made
the queue untrustworthy: several ids were reused, and H86 was still marked queued after
thirty experiments had already run it.

### Numbering collisions

Artifact ids are stable, so the collisions stay.
The table below keeps the first meaning assigned in this registry; the ledger row is the
record of what that later experiment actually tested.

| Id | First meaning here | Reused as |
| --- | --- | --- |
| H91 | Bounded observation channel (`fdu-0pzh`) | exp-077: select detached consequences (accepted) |
| H92 | Persist snapshot roll-ups (`fdu-yr23`) | exp-078: remove the eager compatibility projection (accepted) |
| H93 | Profile-guided optimization (`fdu-pdne`) | exp-079: resolve scanner parents before mutation (accepted) |
| H94 | Content `merge_ancestors` as a `HashMap` (confirmed, exp-064/065) | exp-080: skip oversized journal clones (accepted) |
| H95 | Indexed type-rule tiers (confirmed warm, exp-064/065) | exp-081: borrow impact paths (rejected) |
| H96 | Fixed-worker APFS knee (refuted, exp-059) | exp-082: move scanner commits into the journal (rejected) |
| H97 | Diagnostics overhead (confirmed, exp-056/090) | exp-083: skip unignored roll-up maintenance (rejected) |
| H98 | Repeated adaptive windows (refuted, exp-057) | exp-084: compact optional fixed partitions (rejected) |
| H99 | Staged adaptive expansion (refuted, exp-058) | exp-085: compact scanner batches (rejected) |
| H103 | Content roll-up `PathKey` and FxHash (refuted, exp-104) | exp-086: scanner phase counters (baseline) |
| H104–H106 | (unused here when assigned) | exp-087–089: fuse / coalesce / suppress causal scan (all rejected) |

The post-0.1.0 registry began at **H107**. Do not mint another meaning for H91–H106; the
current next-free id is in [Current Pickup](performance-loop-runbook.md#current-pickup).

### Active Queue (Campaign 3, H203+)

Active Campaign 3 hypotheses (`v0.8.0`+, `H203`+) live here as they are pre-registered
and resolved. Historical rows H1–H202 are preserved verbatim in
[the hypotheses archive](../reports/performance-hypotheses-archive.md) so this protocol
guide stays readable and fast to scan.

| # | Hypothesis | Predicted effect | Status |
| --- | --- | --- | --- |
| H203 | Replace per-char heap allocations in `flat_path` with bulk-run `write_flat_path<W: fmt::Write>` streaming through `IoFmt`, and format `human_bytes`, `human_age`, and `human_count_u128` via stack buffers (`report_format.rs`). | `render-paths` / `render-long` component −85% to −95%, wall −15% to −30%, 0 B/row allocated | **Accepted (`exp-239`, 2026-12-23, `114ce88f7`)** — `render-paths` component −94.11% (211.4 → 12.2 ms, 17.3×), wall −23.35% [−25.80%, −19.28%]; `render-long` component −92.79% (232.3 → 17.5 ms, 13.2×), wall −28.46% [−31.40%, −24.82%] |
| H204 | Add a 4 KiB write buffer to `IoFmt`, zero-alloc case-insensitive `is_yaml11_reserved`, bulk-run `write_json_string`, chunked `write_indent`, and stack integer formatters (`emit.rs`, `emit_scalar.rs`, `emit_json.rs`, `emit_yaml.rs`). | `render-json` / `render-yaml` component −15% to −30%, eliminate 880k YAML allocations | **Accepted (`exp-239`, 2026-12-23, `114ce88f7`)** — `render-yaml` component −28.24% [−31.20%, −21.80%] (412.4 → 296.6 ms), user CPU −7.43%; `render-json` component −21.08% [−24.94%, −15.50%] (340.2 → 273.1 ms), wall −5.72% [−7.25%, −3.66%] |
| H205 | Direct `InternedPartitionRollUp::add_file_direct` in `TreeFold` (`index.rs`) + pre-sized `snapshot::save` buffers + inverted `BufReader(Crc32cReader)`, bulk 48-byte `read_attrs`, and Unix `OsStringExt::from_vec` in `snapshot::load` (`snapshot.rs`). | `warm-snapshot-load` CPU −3% to −10% and fewer syscalls; `cold-snapshot-save` lower RSS; noninferior walk | **Accepted (`exp-239`, 2026-12-23, `114ce88f7`)** — `warm-snapshot-load` system CPU −13.70% [−23.31%, −4.10%], total CPU −3.52% [−4.99%, −1.49%], component −6.50% (n.s.); `cold-snapshot-save` peak RSS −3.16% (n.s.); walk guardrails `user_cpu_ns` noninferior (wall/RSS inconclusive under uncontrolled load) |
| H206 | Reuse one 80 KiB `WorkerScratch` (`chunk` + `prefix`) per analysis worker thread, break out of the read loop once `BasicAccumulator` rejects binary/invalid UTF-8 and the 16 KiB prefix is filled, and short-circuit downstream accumulators (`content_analysis.rs`). | Cut cold-content allocated bytes by >90%, reduce wall/user CPU on `content-basic`/`content-binary-gate`/`code-sloc` | **Accepted (`exp-240`, 2026-12-23, `669402b3a`)** — allocated bytes −91.7% to −95.2% (`2.35 GB → 113 MB` on `content-basic`, separate `FDU_COUNTERS=1` probe); `basic_request()` replicates on source-heavy `cargo-registry-src-frozen` cut user CPU −40.17%/−40.14% (wall −0.69% noninferior / −6.84%); binary early-exit branch verified by unit test rather than isolated on a binary-heavy corpus |
| H207 | Zero-dependency 8-byte SWAR `has_nul_byte`, monomorphized `BasicAccumulator::push_text_inner<const LOGICAL: bool>` with register-local counters and contiguous ASCII run scanning, plus zero-revalidation `push_admitted_str` for Markdown events (`content_basic_metrics.rs`, `content_markdown_metrics.rs`). | User CPU −30% to −50% across `content-basic`/`text-prose`/`markdown-prose`; wall −5% to −15% | **Accepted (`exp-240`, 2026-12-23, `669402b3a`)** — `document_request()` replicates: `markdown-prose` wall −10.20% [−11.77%, −8.61%], user CPU −46.55%; `text-prose` wall −7.72% [−9.67%, −2.68%], user CPU −46.76%; `basic_request()` replicates: user CPU −40.17%/−40.14% |
| H208 | Zero-dependency 8-byte SWAR `find_line_break` and borrowed-slice line scanning (`finish_borrowed_line` / `scan_borrowed_final`) in `CodeMachine` to skip per-byte `self.window` copies/reallocations on normal lines (`content_code_metrics.rs`). | `code-sloc` wall −5% to −15%, user CPU −15% to −25%, eliminate `window` reallocs | **Accepted (`exp-240`, 2026-12-23, `669402b3a`)** — `code-sloc` wall −8.79% [−13.25%, −1.48%], component −10.81% [−14.77%, −3.33%], user CPU −21.37% [−22.19%, −20.72%], total CPU −11.23% |
| H209 | Continuous bounded sliding-window parallel pipeline (`std::thread::scope`, ≤8 workers, barrier-free ring window `16..=48`, `MAX_WINDOW_METADATA_ITEMS = 1024`) with extension pre-filtering and zero-alloc entity/edge key buffers (`graph_structure_export.rs`). | `graph-extract` wall −65% to −80% (3.5×–4.5×) with exact canonical order, sequential cap semantics, and zero `graph-metadata` regression | **Accepted (`exp-241` / `exp-242`, 2026-12-23, `dd7b440ba`)** — `fdu-v0.8.0-source` wall −76.64% [−77.15%, −75.85%] (`861.2 → 201.9 ms`, 4.27×), `graph-metadata` noninferior; `cargo-registry-src-frozen` (16,724 source files) wall −73.09% [−79.12%, −71.59%] (`32,316 → 8,944 ms`, 3.61×), total CPU flat (+1.03%) **Amended (`fdu-2v1u`):** the window now holds up to 128 files and 4 MiB of their source. Linux against v0.8.0: `exp-252` and `exp-257`; macOS against v0.8.0: `exp-260` and `exp-261`. |
| H210 | Internal `BuiltinExtractor` dispatch preserving custom overrides, 2 MiB recycled 8 MiB `RustParserWorker` helper threads, resettable `JsTsWorker` `oxc_allocator::Allocator` (4 MiB cap), and SWAR `LineIndex`/Lean comment scanning (`structure.rs`, `structure_rust.rs`, `structure_js_ts.rs`, `structure_lean.rs`). | Amortize ~16.5k Rust 8 MiB thread spawns ~100× while keeping `proc-macro2` TLS `SOURCE_MAP` bounded, cut minor faults, and eliminate per-file `oxc` arena churn | **Accepted (`exp-241` / `exp-242`, 2026-12-23, `dd7b440ba`)** — `cargo-registry-src-frozen` minor page faults −39.33% [−42.01%, −37.51%] (`95,970 → 58,460`), peak RSS bounded at `508.7 MiB` (+56.0% vs 1-thread `325.0 MiB`; down >540 MiB from 16 MiB unrecycled prototype) **Amended (`fdu-2v1u`):** the Rust parser thread now lives as long as its worker and clears its span table after every file, and a shared queue bounds the sum of the workers’ largest parses. Linux against v0.8.0: `exp-252` and `exp-257`; macOS against v0.8.0: `exp-260` and `exp-261`. |
| H211 | Direct single-pass `read_verified_source_into` reusing a worker-local buffer (256 KiB retention cap) instead of `read_verified_source`’s `BasicAccumulator` + 80 KiB scratch, preserving `O_NONBLOCK`/`O_NOFOLLOW`/TOCTOU/BOM/NUL/UTF-8 checks (`content_analysis.rs`). | Cut graph-read syscalls and eliminate ~2.5 GB of redundant read scratch allocations on 16.7k-file trees | **Accepted (`exp-241` / `exp-242`, 2026-12-23, `dd7b440ba`)** — `fdu-v0.8.0-source` file read calls −10.4% (`846 → 758`) and bytes allocated −6.1% (`736.3 → 691.4 MB`); `cargo-registry-src-frozen` bytes allocated `27.3 → 24.79 GB` (separate `FDU_COUNTERS=1` probe) |
| H212 | Runtime-dispatched hardware CRC-32C (`aarch64` `crc` and `x86_64` `sse4.2` intrinsics with slice-bounded `as_chunks::<8>()` and slicing-by-8 fallback) plus upfront `index.try_reserve_entries` in `snapshot::parse_stream` (`snapshot.rs`, `index.rs`, `fdu-6kyn`). | `warm-snapshot-load` and `cold-snapshot-save` component −3%+ over slicing-by-8, lower snapshot-load RSS/faults, and faster sidecar verification | **Accepted (`exp-243` / `exp-244`, 2026-12-23, `1e7fe56d4`)** — `rustup-toolchains` `warm-snapshot-load` component −5.42% [−8.06%, −3.83%] (`58.9 → 55.0 ms`), peak RSS −3.83%, minor faults −3.46%; `cold-snapshot-save` component −11.79% [−16.14%, −6.04%] (`26.5 → 23.3 ms`); `warm-revalidate` wall −0.41% inconclusive under load, user CPU −1.46% noninferior |
| H213 | Store `FileTypeId` as `Cow<'static, str>` backed by an O(1) `STATIC_TYPE_IDS` table for compiled rules and `"unknown"`, and decode sidecar file types via zero-allocation `reader.slice(...)` + `FileTypeId::from_cache_str` (`classify.rs`, `content_cache.rs`). | Eliminate 27k+ per-file `String` heap allocations during sidecar restore and classification | **Accepted (`exp-243`, 2026-12-23, `1e7fe56d4`)** — part of Block 4 composite cutting `sidecar parse` −52.6% (`13.5 → 6.4 ms`, separate `FDU_COUNTERS=1` probe) and warm sidecar peak RSS −6.03% to −7.00% across all five jobs |
| H214 | Replace cloned `HashMap<PathBuf, usize>` in `RestoreCandidates::by_path` with zero-clone byte-keyed `PathSlotMap` (`Vec<u32>` open addressing on Unix, `HashMap` on non-Unix), fast Unix relative-path validation (`unix_path_bytes_stay_inside_root`), and concurrent multi-unit `save_units_within` (`content_model.rs`, `content_cache.rs`, `index.rs`). | Cut `sidecar candidate-map` and `sidecar parse` overhead and eliminate 27k+ `PathBuf` clones per warm content open (`fdu-j5jh`) | **Accepted (`exp-243`, 2026-12-23, `1e7fe56d4`)** — `sidecar candidate-map` −11.8% and total allocations −61,968 (`all-units-cache-hit`) / −123,937 (`content-alternating-units`, separate `FDU_COUNTERS=1` probe); contributes to −7.70% to −11.97% paired wall reductions across all five warm sidecar jobs |
| H215 | Bulk-load admitted sidecar records into `ContentIndex` via single-`Vec` in-place normalization + deterministic stable sort + O(N) sorted `BTreeMap::from_iter`, single-lookup `BTreeMap::entry` in incremental `insert_record`, and O(D) reverse-index `rebuild_rollups` using stack-allocated `[u64; 8]` `FastMetricTally` + byte-keyed `dir_index` + adjacent-sibling parent cache (`content_index.rs`, `content_cache.rs`). | Cut `sidecar apply` 25%–35% and recover the ~10% per-unit sidecar warm-open cost (`fdu-j5jh`) | **Accepted (`exp-243`, 2026-12-23, `1e7fe56d4`)** — `sidecar apply` −29.6% (`38.0 → 26.8 ms`, separate probe); paired `all-units-cache-hit` wall −9.21% [−9.34%, −8.16%] / component −11.60%, `content-alternating-units` wall −11.97% [−13.42%, −10.65%] / component −14.02%, single-unit cache hits wall −7.70% to −8.60% / component −8.65% to −10.93% |
| H216 | Integrate arena fitting (`ARENA_HEADROOM_DIVISOR = 32`, `fit_storage` at end of detached build and opened discovery, fallible `try_reserve_exact` on snapshot load, `fdu-5d6e`) and the 96-byte arena `Slot` (`EntryId` 8 B with `NonZeroU32` niche, `u32` generation inside `Entry` with slot retirement, `u32` revision + `revision_epoch`, 4 B `PackedExtId`, `Box<OsStr>` name, `fdu-xp09`) (`index.rs`, `opened.rs`, `snapshot.rs`). | Shrink arena slots 136 → 96 B (−29%), cut retained RSS 15%–30% across detached, loaded, and opened indexes with exact ABA guards | **Accepted (`exp-245` / `exp-246`, 2026-12-23, `a2e154b00`)** — part of Block 5 composite cutting peak RSS −48.26% on `warm-snapshot-load`, −35.84% on `warm-revalidate`, −22.93% on `opened-discovery`, −19.77% / −23.25% on `cold-scan-index`, and −13.59% on `all-units-cache-hit` |
| H217 | Store `InternedPartitionRollUp.unignored` lazily as `Option<Box<InternedRollUp>>` (`None` = identical to `all`, shrinking `InternedPartitionRollUp` 160 → 96 B with manual `PartialEq` and collapse on `rebuild_unignored_rollups`) and fold regular files, new dirs, and non-files directly without allocating temporary `InternedPartitionRollUp`s (`index.rs`). | Cut directory roll-up size −40%, halve clean-subtree roll-up merge work, and eliminate ~150k temporary per-file extension-map allocations | **Accepted (`exp-245` / `exp-246`, 2026-12-23, `a2e154b00`)** — `snapshot-load` bytes allocated dropped 101.9 → 40.8 MB (12.1 MB pure without oracle, separate `FDU_COUNTERS=1` probe) and user CPU dropped −5.5% to −21.3% across all measured jobs |
| H218 | Replace `BTreeMap<ExtId, ExtTally>` in `InternedRollUp::by_ext` with sorted contiguous `ExtTallyMap(Vec<(ExtId, ExtTally)>)`, use compact `DirectoryChildren::Sorted` + single reverse-arena bottom-up `finish_snapshot_load` in `snapshot::parse_stream`, and add stack-buffered 64-byte `classify::ext_bucket_with` (`index.rs`, `snapshot.rs`, `classify.rs`). | Eliminate per-directory B-tree nodes, duplicate snapshot child name clones, 90% of snapshot roll-up merges, and per-file `ext_bucket` `String` allocs | **Accepted (`exp-245` / `exp-246`, 2026-12-23, `a2e154b00`)** — `rustup-toolchains` `warm-snapshot-load` component −69.27% [−71.86%, −64.31%] (`66.5 → 21.0 ms`, 3.17×), wall −18.73%, peak RSS −48.26% (`29.7 → 15.4 MiB`); `warm-revalidate` wall −10.02%, RSS −35.84%; `cargo-registry-src-frozen` `all-units-cache-hit` wall −7.17% / RSS −13.59%, `warm-snapshot-load` wall −10.88% / RSS −40.01% |
| H219 | Retire write-only `ServingIndexes::{recent_files, exact_name_by_directory}` and unused `TypeRegistry::exact_filenames` per Q13 (`fdu-6wo3`), store `InternedSemanticPartitions.unignored` lazily (`Option<BTreeMap>`), borrow `FileTypeId` without `.to_string()`, and skip `PathBuf` allocation on existing `portable_children` parents (`index.rs`, `classify.rs`). | Cut `opened-discovery` peak RSS by ~20%+ (retiring 125 B/entry `recent_files` and duplicate maps) and reduce commit CPU/allocations | **Accepted (`exp-245`, 2026-12-23, `a2e154b00`)** — `opened-discovery` peak RSS −22.93% [−24.05%, −22.28%] (`104.5 → 80.4 MiB`), minor faults −22.22%, total CPU −5.51%, user CPU −5.73%, invol. ctx switches −11.94% (wall −6.38% median, noninferior under load) |
| H220 | Replace `every_entry` + `path.ancestors()` hash-table lookups on unfiltered row-measure queries with an `EntryId`-keyed iterative DFS (`count_unfiltered_index` + `RowTallies::add_file_to_slots` + `needed_dirs` subtree pruning + `TypeRegistry::classify_type_and_family`), and move non-directory `PathBuf`s in `every_entry` (`query_report.rs`, `query_measures.rs`, `index.rs`, `classify.rs`). | Cut `row-measures-type-mix` component time 3×–5×, eliminate >90% of query allocations and peak RSS spike with bit-identical row measures | **Accepted (`exp-247`, 2026-12-23, `93bd69e5a`)** — `rustup-toolchains` `row-measures-type-mix` component −74.97% [−75.45%, −74.67%] (`100.7 → 25.2 ms`, 4.00×), wall −18.68% [−23.76%, −16.05%] (`355.1 → 288.2 ms`), peak RSS −43.36% (`51.1 → 29.3 MiB`), minor faults −40.37%, user CPU −28.04%, total CPU −9.86% (separate `FDU_COUNTERS=1` probe: allocs `160,722 → 4,133`, bytes `48.65 → 5.04 MB`) |
| H221 | Refactor `macos_bulk::Reader` to return a borrowed `Listing<'_>` backed by reusable bounded scratch (`8 KiB` name buffer + `256` 64-byte `BulkEntry` records + `trim_scratch()` after each directory) and borrow `&OsStr` in reconcile `process_entry` (`scan/macos_bulk.rs`, `scan.rs`). | Eliminate ~78k per-entry `OsString` and per-dir `Vec` allocations per macOS walk without pinning worker RSS | **Accepted (`exp-247`, 2026-12-23, `93bd69e5a`)** — `rustup-toolchains` user CPU −16.91% on `aggregate-summary`, −13.21% on `default-tree`, and total CPU −5.79% / user CPU −2.84% / sys CPU −6.86% on `cold-scan-index`, with noninferior/flat peak RSS (`-0.43%` / `+3.40%` / `+1.85%`) after tightening retention caps from 256 KiB/4096 entries to 8 KiB/256 entries. Full-stack macOS validation (`exp-258`, [macos-cli-shapes.txt](../experiments/evidence/exp-262/macos-cli-shapes.txt)) also observed that on a single 200,000-entry flat directory (`1x200k`), concurrent `self.entries`/`self.names` doubling before `trim_scratch()` raises peak RSS by +6.3–7.3 MiB (+13.5% tree / +25.8% summary / +21.5% alone) despite halving allocations (`401k → 201k`) and allocating 28 KB fewer cumulative bytes, while `4x50k --view summary` drops peak RSS −18.8% |
| H222 | Execute multi-root reports with `count >= pool_workers` across one bounded worker pool (`run_roots_parallel` with `scan = Some(1)`, `analysis = 1`, strict request-order assembly & first-error semantics) paired with an inline single-worker walk (`walk_inline_with` reusing `DirectoryQueueState` with zero OS thread spawns or walk channels) (`execution.rs`, `scan.rs`, `fdu-ich9`). | Cut 520-root `roots-default-tree` and `roots-summary` wall time >2× by collapsing ~3,100 thread spawns to 6 while preserving deterministic order, saves, and overlap refusals | **Accepted (`exp-248`, 2026-12-23, `93bd69e5a`)** — `cargo-crates-520-frozen` (`--child-roots`, 520 crate dirs): `roots-default-tree` wall −52.12% [−54.76%, −43.54%] (`327.9 → 152.3 ms`, 2.15×) / component −53.54% / user CPU −48.68% / minor faults −65.25% / invol. ctx switches −91.27%; `roots-summary` wall −54.67% [−55.53%, −54.26%] (`305.5 → 137.2 ms`, 2.23×) / component −56.28% / user CPU −56.44% / peak RSS −0.16% / invol. ctx switches −93.35%. **Amended (`fdu-ngqy`):** one worker per root slowed a large root beside small ones (about 2.4× on Linux); `attempt_roots` replaces `run_roots_parallel`, runs only from 8 roots per worker, and gives a root back to the caller’s own workers once its listings pass 256 entries, inside a listing too, or its analysis would read more than 1 MiB; it attempts one root at a time until one is kept and stops once more are given back than kept, or one per worker in a row, so a large root costs at most one bounded attempt and a turn from small roots to large about two per worker (idle 4-CPU Linux VM against v0.8.0: `exp-253`, 586 crates as roots, tree 0.26× and summary 0.25×; `exp-254`, one large root beside five small, level. Shapes that give roots back, from the first of two agreeing 30-pair runs in `evidence/exp-253/pool-shapes.txt`: small and large alternating 0.84× [0.83, 0.85] in the tree and 0.87× [0.86, 0.88] in the summary; a large root first beside 39 tiny ones 0.98× [0.96, 1.00]; 4 tiny roots then 28 just past the cap 1.00× [0.99, 1.01], for 1.04× of the CPU time; 1 tiny then 31, without `.gitignore`, 1.05× [1.03, 1.06], `14.1 → 14.6 ms`, for 1.10× of the CPU time, the one shape found slower; a large root early among 400 small ones 0.47×, with a summary peak of `10.7 → 13.2 MiB`, accepted because pausing the pool there cost cold analysis of the crates 0.74× instead of 0.63× in one three-way run. On an uncontrolled host, 25 pairs: 586 crates with `--analyze code` cold 0.68× [0.64, 0.69] and warm 0.25×; 32 roots just past the cap 1.01× [0.96, 1.07]. On M1 Pro macOS against v0.8.0 (`exp-262`, [macos-cli-shapes.txt](../experiments/evidence/exp-262/macos-cli-shapes.txt)): 520 crate roots −46.22% tree / −45.59% summary; 1 tiny + 47 past cap (8×6 default pool worst case) +2.32% wall (`29.4 → 30.2 ms`) and +15.65% CPU; 80 past cap −3.31% wall) |
| H223 | Project `watch_session::Session::report` directly under `self.index.read_with(...)` (with lock-released `observe_entries` when `ViewSpec::Volumes` is requested, mirroring `OpenedIndex`) instead of cloning the full `Index` via `self.index.snapshot()` on every watch repaint (`watch_session.rs`, `fdu-xhge`). | Eliminate full-index `Index::clone()` copy and 2× RSS transient spike on every watch repaint with identical reports | **Accepted (`exp-247`, unit-verified 2026-12-23, `93bd69e5a`)** — removes full `Index::clone()` on every `Session::report` / `changed_report` repaint; exact JSON parity with snapshot path verified for both `Tree` and `[Tree, Volumes]` views (`session_report_without_index_clone_matches_snapshot_report_including_volumes`) |
| H224+ | Next free id — pre-register here before timing (`exp-263`+). See [Current Pickup](performance-loop-runbook.md#current-pickup) and [the Tier 2 Linux cloud handoff](performance-tier-2-linux-handoff.md) (`fdu-8d8o`). | Declared per block before running `make perf-compare` | **Open** |

### Current engine (0.1.0)

Historical post-0.1.0 rows (H107–H202) moved to
[the hypotheses archive](../reports/performance-hypotheses-archive.md#current-engine-010).

### Traversal and syscalls

Historical Campaign 1–2 traversal rows (H1–H4, H31, H52–H58, H71–H77, H96–H99) moved to
[the hypotheses archive](../reports/performance-hypotheses-archive.md#traversal-and-syscalls).

### Index and allocation

Historical index and allocation rows (H5–H22, H32, H51, H59–H66, H74, H78, H85–H93)
moved to
[the hypotheses archive](../reports/performance-hypotheses-archive.md#index-and-allocation).

### Content analysis

Historical content-analysis rows (H79–H82, H94–H95, H102–H103) moved to
[the hypotheses archive](../reports/performance-hypotheses-archive.md#content-analysis).

### Warm start

Historical warm-start rows (H9–H12, H53, H56, H75, H83–H84, S1–S4) moved to
[the hypotheses archive](../reports/performance-hypotheses-archive.md#warm-start).

### Rejected or superseded

Recorded in
[the experiment ledger](../reports/report-2026-08-10-fdu-performance-experiments.md)
with the numbers that killed them.

## Running it

Prerequisites: a release probe, a profiling probe, and a nominated tree.

```shell
# One-time per subject: record what the tree looked like, so later runs can prove it is
# the same. PERF_LABEL must be the subject's nominated label.
make perf-baseline PERF_TREE=/path/to/tree PERF_LABEL=mytree

# Profile: where does the time actually go?
make perf-probe-profiling
make perf-profile PERF_TREE=/path/to/tree PERF_LABEL=mytree

# Measure: is the candidate faster than the control? CONTROL is the probe built from the
# control commit and copied outside the tree before the change was made.
make perf-compare PERF_TREE=/path/to/tree PERF_LABEL=mytree \
  CONTROL=/tmp/fdu-realtree/perf_probe.control \
  JOBS="cold-scan-index warm-revalidate" TRIALS=12 NAME=exp-067-parallel-producer
```

The candidate is the probe `perf-probe-release` just built, found where cargo put it
(`CARGO_TARGET_DIR` and `build.target-dir` move it).
A target directory shared with another worktree could hand that build a probe compiled
from the other worktree’s sources: cargo judges freshness by modification time, and
nothing prints `Compiling` (`fdu-8whh`). The build’s `target-owner` step prevents that
by removing the workspace crates’ build units whenever another checkout built there
last, so a candidate built through Make is always this checkout’s. Build a control by
hand with `cargo` and the guard does not run; give it its own target and build
directories, as [AGENTS.md](../../../AGENTS.md#build-and-test) says, or confirm it
recompiled.

The targets run `python -m benchmarks.realtree` through
`uv run --project explorations/benchmarks` with `PYTHONPATH=explorations`; invoking the
module any other way does not resolve the package.
`PERF_TREE` selects the tree, `JOBS` the jobs (all six metadata jobs by default), and
`NAME` the run, which becomes `run-<NAME>.json` under `PERF_RESULTS`.
[The runbook](performance-loop-runbook.md) is one round of this on the nominated
subjects, start to finish, including the record and the handoff.
Its [current standing](performance-loop-runbook.md#current-pickup) records standing
best, regime, and subjects; [Current Pickup](performance-loop-runbook.md#current-pickup)
owns the next-up order.
Evidence qualification is explicit: `PERF_STAGE`, `PERF_HOST_REGIME`,
`PERF_BACKGROUND_LOAD_WORKERS`, `PERF_PROVENANCE`, and `PERF_CORPUS_MANIFEST` map
directly to the harness contracts.
The defaults are exploratory and uncontrolled, so an omitted variable cannot
accidentally create a held-out claim.

Results land under `/tmp/fdu-realtree/results/` by default because the standard measured
tree contains `explorations/benchmarks/results/`; writing evidence into the subject
would invalidate the run.
Host-specific raw artifacts remain outside the repository.
What gets committed is the ledger entry: the numbers that mattered, the verdict, and the
reasoning.

### The aggregate tier

`--job aggregate-summary` measures `fdu --view summary` as shipped: five exact tallies
and no snapshot. By default that request observes `.gitignore`. Since `fdu-1ovb` the
transient aggregate plan answers it anyway: the reducer keeps the control table and
classifies each entry as it folds it, so a bare run of a revision with that change
measures the transient plan with classification, and a bare run of an earlier revision
measures the index it used to retain for the ignored share.
The transient plan without classification — no retained index, no control file read, and
the tier the floor report puts closest to the machine floor at 1.20× synthetic and 1.59×
on `/usr` — is reached with the probe’s `--no-controls`, its spelling of
`--no-gitignore`, passed in the variant:

```shell
PYTHONPATH=explorations uv run --project explorations/benchmarks --frozen \
  python -m benchmarks.realtree measure --root /path/to/tree --label mytree \
  --job aggregate-summary \
  --variant "control=/tmp/fdu-realtree/perf_probe.control --no-controls" \
  --variant "candidate=$PROBE --no-controls" \
  --trials 12 --name exp-NNN-aggregate
```

`make perf-compare` supports this directly via `PERF_PROBE_ARGS="--no-controls"`, which
appends `--no-controls` to both control and candidate variants.
Without `PERF_PROBE_ARGS`, an `aggregate-summary` round measures the default
`.gitignore`-observing transient plan.
The floor scoreboard’s `aggregate` instrument passes `--no-controls` itself, so a floor
round measures the transient plan.
An aggregate-tier experiment recorded before `.gitignore` became the default measured
the transient plan with the bare job; compare it with `--no-controls` runs of later
revisions.

It was the last tier with no probe mode, so every number about it came from the command
line and carried process spawn, argument parsing and rendering: exp-043 and exp-044 both
resolved on wall changes of +0.67% and −1.15% with no component timer to tell dilution
from a real effect. On a 5,838-entry subject the gap between wall and component is about
5 ms, which is most of what those experiments were arguing over.

Its oracle is different, and has to be.
Every other job compares `engine_digest`, a multiset hash over every retained entry; a
tier that retains nothing has none to offer.
`Job.oracle` selects `tallies` instead — the five numbers the tier exists to produce,
checked against an independent walk, which is the same check the tool comparison applies
to third-party walkers.
That is weaker than a digest and named rather than waived: two trees with the same five
tallies and different contents would pass.
The alternative on offer was no oracle at all.

### Comparing against other tools

`make perf-compare-tools` runs each competitor immediately beside an immutable fdu
anchor, alternates pair order, and reports paired bootstrap intervals.
`PERF_TOOL_LABEL` and `PERF_TOOL_CONTRACT` identify that anchor in its provenance
manifest; held-out installed-command cells also set `PERF_INSTALLATION_ATTESTATION` and,
for a wheel, pass its native extension through `PERF_TOOL_SUPPORTING_ARGS`. The
immediate pre/post v3 fingerprints must agree; results and the baseline live outside the
measured root. Each artifact retains binary hashes, versions, command templates, work
classes, resource use, and redacted output hashes.
When fdu summary contracts are measured, the harness hashes the stable report payload
after removing only generator, absolute root, and timestamps.
It also checks all five summary tallies against the independent v3 tree fingerprint:
files, descendant directories, apparent bytes, allocated bytes, and newest regular-file
mtime. Partial, stale, cached, or error-bearing reports are invalid.
A semantic or oracle mismatch invalidates the sample; a timing for a changed answer is
not performance evidence.

Which anchor contract to use is a real choice, because the contracts measure different
questions. `fdu-index-summary` isolates engine work with `--cache off`, which is what a
change to the walker or the index should be judged on.
`fdu-transient-summary` adds `--no-gitignore` so the request stays on the transient plan
and records the `transient-summary` work class.
`PERF_TOOL_CONTRACT` defaults to that transient contract.
`fdu-default-tree` is the bare `fdu PATH` invocation — cache `auto`, tree view, and,
since `auto` stopped persisting one-shot metadata reports, no snapshot write — and is
the only contract that measures what a user gets by typing nothing else.

Prefer `fdu-index-summary` for engine work and the default contract for user-visible
claims; a change can move one and not the other, and for three campaigns nothing
measured the second, which is how a default-path regression stayed invisible while every
`--cache off` cell looked healthy.
The default contract may write a snapshot (every binary before that change did), so the
harness gives it an isolated cache directory for the run: measuring against the
operator’s own cache would let an unrelated earlier run set this one’s starting state,
and would leave a snapshot of the subject tree behind.
It is a legal anchor but not a summary contract, so it cannot carry a held-out release
claim.

The default comparison should include rendered-tree peers (`dust`, `gdu`, `pdu`) and
fast total-only lower bounds (`dua`, `diskus`, and macOS `dumac`). `ncdu` is a useful
indexed-tree peer; BSD/GNU `du` are serial floors.
These numbers never enter an fdu experiment verdict because the jobs differ.
In particular, fdu builds a reusable exact metadata index and roll-ups; total-only tools
retain much less state, and tools differ in hard-link attribution.
The fingerprint quantifies that semantic difference rather than pretending byte totals
are interchangeable.

Source review is part of calibration.
Pin each ignored `attic/` checkout to the exact revision whose binary is measured,
record its license, and describe transferable mechanisms rather than copying
implementation. Current findings are reflected in the queue: `dua`’s portable
wide-directory chunks motivate H58; `pdu`’s bounded retention motivates the design-gated
H59 and its local aggregation helps motivate H60. H59 is now confirmed by exp-040.
`dumac` confirms fdu’s existing `getattrlistbulk` mechanism and motivated H62
worker-local reduction, H63 report-derived macOS metadata, H64 a selected-total matched
workload, and H65 reduction-only worker calibration.
Exp-041 through exp-044 rejected all four additional layers for wall time.
Their decisive CPU and memory reductions show that the remaining elapsed-time floor is
directory-open and kernel work, not the rich summary representation.
The 2026-08-13 dut refresh adds H66, an exact directory-only transient tree, and
strengthens the Linux proof gates: distinguish verified warm, dut-style
pagecache-drop-only, and `sync` plus `echo 3` controlled cold; reject partial scans even
when dut exits zero; and exercise multi-buffer directories, hard-link-table growth, and
sparse/preallocated size ordering before timing.
`dust`, `gdu`, and `diskus` mainly reinforce work already measured: recursive high
concurrency is not a new hypothesis after H52/H57 rejected over-threading on APFS.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
