# The fdu Performance Loop

How we make fdu faster without fooling ourselves.

This is a development workflow, not a CI gate.
Nothing here runs in `make check`, and nothing here blocks a merge.
It exists so that any contributor — human or agent — can pick the loop up months later,
re-run it, and get numbers comparable to the ones already recorded.

New here? To run the next iteration, start at
[the runbook’s Current Pickup](performance-loop-runbook.md#current-pickup-2026-09-30).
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
FDU_COUNTERS=1 ./target/release/examples/perf_probe scan-index --root TREE 2>&1 >/dev/null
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
Current sizes are in
[the runbook standing](performance-loop-runbook.md#current-standing-2026-09-18); the
action order is in
[Current Pickup](performance-loop-runbook.md#current-pickup-2026-09-30).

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
[Current Pickup](performance-loop-runbook.md#current-pickup-2026-09-30).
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
[Current Pickup](performance-loop-runbook.md#current-pickup-2026-09-30). Each hypothesis
is stated so it can be wrong, with the metric that would show it.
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
current next-free id is in
[Current Pickup](performance-loop-runbook.md#current-pickup-2026-09-30).

### Current engine (0.1.0)

The request, delivery, execution plan, and stored-state models now sit in one place.
`.gitignore` observation is on by default on every surface.
A metadata-only one-shot under `--cache auto` may skip a snapshot that cannot cheapen
the walk. Opened-root serving, watch, and the content sidecar are first-class paths.

Campaign-1 numbers that assumed `read_controls = false`, a one-shot that always loaded a
snapshot, or a consumer that was still the boxed `BTreeMap` index describe a different
engine. Revisit a prior result only when that difference touches its mechanism.

| # | Hypothesis | Predicted effect | Status |
| --- | --- | --- | --- |
| H107 | On a tree that carries control files, the shipped default (`read_controls` on) does more work than the historical no-controls probe: it reads `.gitignore` and retains ignored-share state. Exclusion can also *remove* work. | `default-tree` with controls on differs from `--no-gitignore` / probe `read_controls=false` by at least 3% wall in either direction on a git-heavy deciding subject; exact tallies differ by the ignored set | **Open only where ignore *is* the walk.** Refuted on metabrowser (exp-106, uncontrolled): +1.64% [−4.00%, +4.37%]. 2026-09-19 hunt (exp-122): rustup and frameworks have no `.gitignore`; cargo-registry screens only; tbd and urollup keep the same `dir_opens` with controls on and off. `should_descend` does not consult ignore, so a large ignored subtree cannot be the walk. Do not retry metabrowser. Do not invent a subject. |
| H108 | A metadata-only one-shot under `--cache auto` does not load a snapshot, because a metadata snapshot cannot cheapen a full walk. The second `fdu PATH` on an unchanged tree stays a cold scan. | Repeated default-command wall within 3% of the first after warmup; footer remains `cold scan`; content `--analyze` still shows `cached` on the second run | **Confirmed** (exp-107, uncontrolled): all 12 second installed-CLI runs stayed `cold scan` on immutable `system-private-frameworks` (158,705 entries). Wall −0.63% [−4.97%, +4.05%]. Content `--analyze=code` on a 667-file subtree showed `cached` / warm revalidation. No engine change: the second run repeats the walk. Supersedes reading H9 as a claim about `fdu PATH`. |
| H109 | On a controls-bearing tree, `install_controls` → `reclassify_controlled_subtrees` is about a quarter of the warm content engine, almost all `Path` component comparison (`fdu-hzyb`). A byte-keyed lookup that preserves gitignore precedence and negation should cut wall only if it changes the memory-access pattern the way H102 did, not if it only drops instructions (exp-104). | `content-cache-hit` wall down at least 3% with the interval below zero on a deciding subject that has control files; content digest and control goldens identical | **Screened; Path rewrite not justified** (exp-108). On deciding-scale `metabrowser-clone` (145,931 entries) `install_controls` is 7.2% of the profile / 7.5% of the engine, down from 19.43%/25.5% on the 3k screening subject. `compare_components` under `is_ignored` is about 1% of the profile. The hit path is `load_content` (60.5% of engine) and snapshot parse (25.6%). A control-matcher Path rewrite cannot clear 3% wall after exp-104. No engine change. |
| H110 | After the streaming-parity work, residual opened-discovery cost is the journal and control path, not the cold walk. exp-079/080 accepted parent resolution and journal-clone skips; exp-081/082/087–089 rejected the next scanner-shape guesses. | A further `opened-discovery` win of at least 3% requires a new named mechanism | **Needs a new mechanism.** Do not retry H104–H106. |
| H111 | H86’s remaining gap is the Linux floor and RSS claim, not “start the structural rewrite.” Darwin has a landed composite (exp-091–102); the Linux floor stage failed (exp-103). | On the 450k Linux subject: index ≤1.4× floor, aggregate ≤1.25× on nominated real subjects, RSS ≤3× `arena_spike`, as pre-registered. Quiet Darwin `default-tree` vs the pre-H86 control is a validation, not that claim. | **Failed on this virtualized host** (exp-141). 450k index 1.78× `parfloor` vs 1.4×; RSS 5.20× `arena_spike` vs 3× (`arena_spike` spread 1.11, ratios may reject). Aggregate on nominated reals 1.59× (`linux-v6.12`) and 1.86× (`usr-prefix`) vs 1.25×. p95/median passes. Quiet requested; 121/150 first-subject trials breached 0.25/core; table uncontrolled. Leftover is the Darwin composite (H140 walk floor + retained-index RSS). Do not restart H86. H143 names that leftover. |
| H112 | On the deciding-scale `content-cache-hit` path, sidecar restore (`load_content`, 60.5% of engine in exp-108) is not one cost. One named stage among read, parse (integrity + decode), candidate install (`analysis_candidates` + HashMap), and apply (`apply_analysis` / `commit` / `merge_ancestors`) accounts for a majority of restore time and a wall ceiling of at least 3%. | Determination: a stage dominates if it is ≥50% of restore phase time and ≥3% of claim-grade wall. Attachment is a 12-pair `content-cache-hit` of the current best versus off-by-default phase timers, digest identical, counters off for wall. | **Confirmed** (exp-109, uncontrolled): apply dominates. Timers 63.3% of restore / sample 53.6% of `load_content` when apply still wrapped the whole restore loop. Candidates 25.4%; parse 8.5%. Wall +0.31% [−0.81%, +1.63%] non-inferior; timers kept. Parse-speed cannot clear the bar. |
| H113 | After a cache-only sidecar restore, `open_for_report` walks `analysis_candidates` again only to compare `hits` to `len()`. exp-109 sampled that walk at 12.6% of `content_open`. Completeness can use a count already known from restore (or the index file count when the profile is all files) and still refuse an incomplete sidecar. | `content-cache-hit` wall down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical; incomplete sidecar still refused | **Superseded by H125.** File-count heuristic rejected on wall uncontrolled (exp-110) and never quietly confirmed. Leftover still 16.0% of `content_open` after H115+H120 (exp-123). Quiet gates 46.7%, 69.4%, 43.79%, 85.17%, then 45.48% this tick; exp-113 unused. H125 kept the restore-count form of the same skip. Do not retry file-count. |
| H114 | `ContentRollUp::add` allocates a type-id `String` on every ancestor merge through `entry(to_string())`, even when that type is already in the map. `get_mut` before `entry` is the same pattern `merge_ancestors` already uses for `PathBuf`. This is the smallest apply/install increment after H112 that is not an instruction-only trim and not the EntryId composite. | `content-cache-hit` wall down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical | **Rejected on wall** (exp-111): −0.56% [−17.92%, +4.79%]. Component and user CPU also include zero. Type-id alloc trim reverted. Do not retry another alloc-trim on this map. |
| H115 | Sidecar restore still rebuilds roll-ups per file times depth (exp-108: 1,121,963 merges on metabrowser). One bottom-up pass after all restore inserts does the same work in O(files + dirs). That is the remaining named apply/install cut (`fdu-wx15` / `fdu-jxhk`), not another per-merge alloc trim. | `content-cache-hit` wall down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical; intermediate directory roll-ups unchanged | **Accepted** (exp-112, uncontrolled): wall −9.69% [−26.02%, −7.13%] on deciding-scale metabrowser. User CPU −8.23% [−11.11%, −7.73%]. Digest identical. Engine kept (`7798fdc1`). The 1.12M counter is metadata `merge_upward`; the content ancestor walk still cleared the bar. Do not retry. `fdu-jxhk` remains the EntryId composite. |
| H116 | After H115, candidate install is the largest remaining named restore stage (exp-109: 25.4% of restore / 20.2% of `load_content`). Cache-only restore can match sidecar records to the live index by path without allocating a `Vec`+`HashMap` of every `AnalysisCandidate` (and the classify-every-file walk that builds it). Not H113, which only skipped the second completeness `len()` walk. | `content-cache-hit` wall down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical; incomplete sidecar still refused | **Rejected on wall** (exp-114, uncontrolled): +8.70% [−19.33%, +63.90%]. Quiet start gate refused at 85.6% busy. User CPU −15.65% [−16.12%, −14.32%] and RSS −11.27% [−11.65%, −10.98%] moved; wall did not. Engine reverted. Do not retry uncontrolled. |
| H117 | A metadata one-shot throws the index away (H108). An opened root retains it. On Darwin, a second opened-root report on an unchanged tree is at least 3% faster than a one-shot of the same request (expected several-fold). Determination, not a license to load a snapshot on `fdu PATH`. | Opened-root second-report wall below one-shot `default-tree` / `fdu PATH` wall by at least 3% on `system-private-frameworks` or `metabrowser-clone`; one-shot footer stays `cold scan` | **Confirmed** (exp-116, uncontrolled): second retained tree report 1.6 ms versus `default-tree` 2,612.2 ms on `system-private-frameworks` (~1,630×). Paired same-job `default-tree` wall −2.158% (does not pass acceptance). Probe mode `opened-second-report` kept. Not a snapshot load on `fdu PATH`. Do not retry as a one-shot cache patch. |
| H118 | First-pass `analyze_index` still `commit`s with `merge_ancestors` per file. H115 deleted that shape on restore only. The same insert-then-`rebuild_rollups` after the receive loop is the leftover apply cut on `content-basic`. | `content-basic` component down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical | **Rejected** (exp-115, uncontrolled): component −2.60% [−12.00%, +23.86%]. Quiet gate 39.7%. User CPU −4.53% [−5.21%, −3.31%] moved; the predicted apply cut did not. File I/O hid the ancestor walk. Engine reverted. Do not retry uncontrolled. |
| H119 | First-pass analyze opens every admitted file by absolute path after the metadata walk finishes. Submitting analysis from the walk, or `openat` from a retained parent dirfd, overlaps I/O with enumeration. Do not serialize workers (H79). | `content-basic` wall (or product `--analyze=lines`) down at least 3% with the interval below zero on deciding-scale metabrowser; digest identical; worker parallelism retained | **Screened; walk overlap cannot clear 3%** (`fdu-9g54`). 12 s `sample` on deciding-scale `content-basic` (76,605 stacks): `read` 59.06%, `__open` 17.44%, `fdu::scan` 0.13%, `getattrlistbulk` 0.48%. Overlapping I/O with the walk cannot move 3% wall. The leftover is `__open` via `openat`; that needs a new `unsafe` block (person-gated). No engine change. Do not retry walk-overlap. |
| H120 | Cache-only restore holds the decoded sidecar records `Vec` and the files map together. Streaming parse-into-apply drops the transient copy. Content-hit peak RSS is about 380 MiB on 146k files, the product constraint on `--analyze` trees. | `content-cache-hit` peak RSS down at least 10% on deciding-scale metabrowser; wall non-inferior (interval upper bound at most +3%); digest identical | **Accepted** (exp-117, uncontrolled): peak RSS −10.13% [−10.49%, −10.03%]. Wall −0.59% [−1.63%, +0.51%] non-inferior. Digest identical. Streaming restore kept. Quiet gate 28.1%. |
| H121 | After H115 (restore rebuild) and H120 (streaming parse-into-apply), the exp-109 restore mix is stale. A same-subject `content-cache-hit` re-profile names whether apply still dominates. Profile first. A named apply/install cut follows only if it does (that leftover is H83). Not another alloc trim. Not a retry of H116. | Determination: a named restore stage is ≥50% of restore phase time and ≥3% of claim-grade wall on deciding-scale metabrowser, timers off for the wall pair | **Confirmed** (exp-120, uncontrolled): apply 42.7% of restore / ~12.8% of wall under the narrower apply-only timer introduced in `e667b739` (apply itself; HashMap remove + fingerprint sat between decode and apply). That bucket is not “post-H112”: H112 is exp-109, which measured with the wide bucket. Candidates 47.6% / ~14.2%; parse 7.3%. No stage ≥50% of restore. No apply cut. Do not retry H116. Quiet gate 100% busy. Live metabrowser had concurrent writers; cell used an APFS clone. 2026-09-21: apply now starts at `candidates.remove` so the four restore rows can sum to the load. exp-109’s 63.3% wrapped the whole loop and is not that later apply bucket. Re-profile before another apply cut. |
| H122 | H108 left the default command as a cold walk (~96% of instrumented `fdu PATH` wall). Overnight optimized cache-hit restore and RSS, not that job. A deciding-scale installed-CLI / `default-tree` profile after the current engine names whether the walk is still ≥90% of wall and which stage owns the leftover. Not H86. Not a snapshot load. | Determination: walk share ≥90% of deciding-scale `fdu PATH` / `default-tree` wall on an immutable tree (`system-private-frameworks` or equivalent); the named leftover stage is not a rejected hypothesis | **Confirmed** (exp-118, uncontrolled): walk 96.6–97.5% of deciding-scale `default-tree` component. Tighter leftover (exp-122): 77,509 `getattrlistbulk` calls / 55,256 opens = 1.403 per directory; 20 s sample `__open` 50.36% / `getattrlistbulk` 18.95%; `fdu::scan` 3.02% (largest symbol 0.94%). No userspace walk cut ≥3%. That leftover did not take an id; H125 was later restore-count completeness. `dir_enumeration_calls` kept. Quiet gates 40.3% then 30.3%. Do not retry as a snapshot load or consume trim. |
| H123 | H117 confirmed a second retained tree report is ~1,630× a one-shot. The product path that uses that — opened root, watch, or refresh that retains the index — is at least 3% faster than repeating `fdu PATH` for the same request. Not a license to load a snapshot on one-shot `fdu PATH` (H108 / H9). | Product opened-root or refresh wall below one-shot `fdu PATH` / `default-tree` wall by at least 3% on `system-private-frameworks` or `metabrowser-clone`; one-shot footer stays `cold scan` | **Confirmed** (exp-119, uncontrolled): product `query::report` 1.7 ms versus `default-tree` 2,078.3 ms on `system-private-frameworks` (~1,222×). Probe mode `index-second-report` kept. Not a snapshot load on `fdu PATH`. Quiet gate 100% busy. |
| H124 | First-pass analyze wall is file I/O (`read` 59%, `__open` 17% on deciding-scale `content-basic`). Fewer opens via a type/size gate (do not open files that cannot contribute to the requested analyzer set) or read-ahead on admitted files cuts that wall at least 3%. Not H118 (apply shape). Not H119 (walk overlap / `openat`). | `content-basic` wall or product `--analyze` wall down at least 3% with the interval below zero on deciding-scale metabrowser; digest identical; worker parallelism retained | **Rejected** (exp-121, uncontrolled): every admitted open is required for lines. Path-binary already skipped (8,022 / 133,708). Empty files 0.58% of opens; discovered-binary opens 4.9%; combined skippable share under 1% of wall. Read calls 249,533 / 125,686 opens (~2/file). A larger chunk or `fcntl` read-ahead cannot clear 3%. `F_RDADVISE` is person-gated `unsafe`. No engine change. Quiet gate 29.6%. Do not retry type/size or a safe read-ahead. |
| H125 | After a cache-only sidecar restore, completeness is `hits` versus the candidate count restore already materialized, so `open_for_report` does not walk `analysis_candidates` again. Not H113’s file-count heuristic. Not H116 (the first candidates walk stays). | `content-cache-hit` wall down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical; incomplete sidecar still refused | **Accepted** (exp-124, uncontrolled): wall −8.03% [−10.79%, −7.79%] on frozen `metabrowser-clone`. Component −11.48% [−14.77%, −11.04%]. Digest `3be19a3e…`. Engine kept (`be8d4d69`). Incomplete quiet pair (13 invalid) was not a verdict. H113 quiet this tick refused at 45.48%; file-count not compiled. H113 superseded. H129 later skipped classify on that remaining walk. |
| H126 | After H125, a deciding-scale `content-cache-hit` leftover profile names whether the completeness walk is gone from `content_open` and whether any remaining userspace stage ≥3% is not already rejected. | Determination: completeness node <3% of `content_open`; named leftover is or is not a new ≥3% userspace cut | **Confirmed** (exp-125, uncontrolled): completeness 1 sample / 15,296 (0.007%). `load_content` 63.5%; snapshot 36.4%; first `analysis_candidates` walk 15.7%. Restore mix unchanged (candidates ~48%, apply ~43%). No new cut at record time. H129 later took the classify half of that walk. Do not retry H116. |
| H127 | After H125/H126, first-pass metadata walk I/O and opened-root discovery I/O on deciding-scale file-heavy metabrowser have not been paired. The leftover is or is not still journal/control (H110) versus the first-pass walk leftover (H122). Not content on opened-root (opened roots run no analyzers). Not H123. | Determination: opened-discovery component versus `cold-scan-index` on frozen metabrowser; named leftover is or is not a new ≥3% userspace cut | **Confirmed** (exp-126, uncontrolled): opened component 2,761 ms versus first-pass 315 ms (~8.8×). Same 11,517 dir opens. First-pass 1.952 `getattrlistbulk`/dir. Opened uses `read_dir`+`fstatat` (enum 0); 11,524 journal clones; 1.12M live roll-up merges. No smallest cut. Do not port `macos_bulk` or apply H115 rebuild to progressive commits. |
| H128 | After H122 (frameworks, walk 96%, 1.403 `getattrlistbulk`/dir), a deciding-scale `default-tree` leftover on file-heavy metabrowser names whether the walk is still ≥90% of component and whether snapshot write or controls appear. Not H86. Not a snapshot load (H108). Not H127. | Determination: walk share ≥90% of `default-tree` component on frozen metabrowser, or a named leftover ≥3% that is not already rejected | **Confirmed** (exp-127, uncontrolled): pair component 343 ms; walk 92.9% on the matching counters-on hit. `snapshot_written` false; `source=scan`. 1.952 `getattrlistbulk`/dir. No new cut. H122 holds on this tree. |
| H129 | Cache-only restore classifies every file twice (candidate walk, then the apply-path self-check) and then commits the sidecar classification. Omitting both classifies, while keeping the HashMap and `path_of`, cuts `content-cache-hit` wall at least 3%. Not H116 (HashMap stays). Not H113/H125 (completeness). Not a threaded `path_of`. | `content-cache-hit` wall down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical; incomplete sidecar still refused | **Accepted** (exp-128, uncontrolled): wall −13.11% [−20.22%, −12.67%] on frozen `metabrowser-clone`. Component −19.19% [−28.14%, −18.46%]. Peak RSS −11.83% [−13.75%, −11.58%]. Digest `3be19a3e…`. Engine kept (`6887a864`). Quiet this tick refused at 31.53%. `path_of` remains. Do not retry H116. |
| H130 | After H129, a deciding-scale `content-cache-hit` leftover profile names whether restore classify is gone from `content_open` and whether any remaining userspace stage ≥3% is not already rejected. | Determination: `Index::classify` / `classify_with` <3% of `content_open`; named leftover is or is not a new ≥3% userspace cut | **Confirmed** (exp-129, uncontrolled): classify 0. Completeness 0. `load_content` 56.7%; snapshot 43.3%; `path_of` 11.85% of `content_open`. No engine patch. Quiet this tick 34.97%; pair 66.8%. Do not retry H116. H131 later took the ancestor-walk half of `path_of`. |
| H131 | Cache-only restore reconstructs every file path with `path_of` (ancestor walk per file). The analysis-file DFS already holds the parent, so joining the child name keeps path identity and completeness. Not H116 (HashMap stays). Not H129 (classify already gone). Not a public `path_of` change. | `content-cache-hit` wall down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical; incomplete sidecar still refused | **Accepted** (exp-130, uncontrolled): wall −4.07% [−4.54%, −3.28%] on frozen `metabrowser-clone`. Component −6.05% [−6.47%, −4.65%]. Digest `3be19a3e…`. Engine kept (`7840ce9b`). Quiet this tick refused at 27.23%. Public `path_of` stays. Do not retry H116. |
| H132 | After H131, a deciding-scale `content-cache-hit` leftover profile names whether restore-walk `path_of` is gone from `content_open` and whether any remaining userspace stage ≥3% is not already rejected. | Determination: restore-walk `path_of` <3% of `content_open`; named leftover is or is not a new ≥3% userspace cut | **Confirmed** (exp-131, uncontrolled): restore-walk `path_of` 0. Completeness 0. Snapshot 42.78%. Remaining `path_of` 9.89% of `content_open`, all under snapshot `insert_loaded_child`; one-shot load has `serving = None`, so `insert_serving_entry` discards that path. No engine patch. Quiet this tick refused after a 24.38% pre-check; pair 26.27%. Do not retry H116. Do not retry H131. Do not retry H109. H133 later skipped that unused path. |
| H133 | One-shot snapshot load constructs the index with `serving = None`, so `insert_loaded_child` reconstructs a path `insert_serving_entry` discards. Skipping `path_of` when serving is off keeps path identity and completeness. Not H131 (restore DFS join stays). Not H109 (no Path rewrite). Not a snapshot-parse cut. | `content-cache-hit` wall down at least 3% with the interval below zero on deciding-scale metabrowser; content digest identical; opened-root serving insert still filled | **Accepted** (exp-132, uncontrolled): wall −6.37% [−18.23%, −5.66%] on frozen `metabrowser-clone`. Component −10.14% [−24.22%, −9.57%]. Digest `3be19a3e…`. Engine kept (`143a1c73`). Quiet this tick refused at 27.87%. Public `path_of` stays. Opened-root serving insert stays. Do not retry H116. Do not retry H131. Do not retry H109. |
| H134 | After H133, a deciding-scale `content-cache-hit` leftover profile names whether snapshot `path_of` is gone from `content_open` and whether any remaining userspace stage ≥3% is not already rejected. | Determination: snapshot `path_of` <3% of `content_open`; named leftover is or is not a new ≥3% userspace cut | **Confirmed** (exp-133, uncontrolled): snapshot `path_of` 0. Completeness 0. Restore-walk `path_of` 0. Classify 0. Snapshot 37.94%. `rebuild_content_rollups` 18.72%. `insert_loaded_child` 16.33%. `reclassify_controlled_subtrees` 12.07%. `commit_record` 12.01%. `Path::__join` under `load_content` 7.21% (H131 leftover construction). HashMap 4.67%. No new cut. No engine patch. Quiet this tick 28.07%; pair 29.36%. Do not retry H116. Do not retry H131. Do not retry H133. Do not retry H109. |
| H135 | After H124, a deciding-scale first-pass `content-basic` leftover profile names whether apply-path classify / `apply_analysis` / candidate install is a userspace stage ≥3% of wall that is not already rejected. | Determination: named leftover is or is not a new ≥3% userspace cut | **Confirmed** (exp-134, uncontrolled): first-pass leftover is still file I/O (`read` 58.87%, `__open` 16.09%). `classify_with` 2.02% of process. `commit_record` 0.59%. `merge_ancestors` 0.43%. No skippable ≥3% userspace cut. No engine patch. Quiet this tick 56.4%; pair initial 35.75% final 82.48%. Do not retry H118. Do not retry H119. Do not retry H124. Do not invent a first-pass classify skip. |
| H136 | After H128, a deciding-scale first-run `default-tree-first` leftover profile names whether snapshot encode/write/render is ≥3% of first-run wall and not already rejected. | Determination: named leftover is or is not a new skippable ≥3% cut | **Confirmed** (exp-135, uncontrolled): first-run leftover is still the walk (83–88% of component). Isolated `snapshot-save` 45.3 ms (~11–16% of first-run). Write is ≥3% and not skippable (H100 identical-rewrite does not apply; H78/H92 format; `fdu-n75m` fsync). No engine patch. Quiet this tick 75.4%; pair initial 46.59% final 88.11%. Do not retry H100. Do not load a snapshot on `fdu PATH`. |
| H137 | After H123, a deciding-scale `content-query` leftover profile names whether four-view content aggregation is a userspace stage ≥3% of that job that is not already rejected. Not a cache-hit skip. Not `insert_loaded_child` / `rebuild_content_rollups` / opened-root journal (those three named slices have no discardable ≥3% mechanism after H133/H115/H127). | Determination: named leftover is or is not a new skippable ≥3% cut | **Confirmed** (exp-136, uncontrolled): ~278 ms per four-view report. `report_in` 56% of a 20 s sample. Unfiltered Types / Families / Languages / Documents each call `every_entry` independently. Filtered views already share one walk. No engine patch. Quiet this tick 76.8%; pair initial 64.19% final 54.35%. Do not invent a cache-hit skip. Sharing one walk is the leftover cut, not compiled here. |
| H138 | Unfiltered Types / Families / Languages / Documents (and file views) share one `every_entry` `FileRow` walk. Filtered views already share one traversal. Summary / Tree / Extensions keep roll-ups and must not see a partial `Walked`. | `content-query` wall down at least 3% with the interval below zero on deciding-scale metabrowser; report identity unchanged | **Accepted** (exp-137, uncontrolled): wall −18.76% [−22.86%, −13.69%] on frozen `metabrowser-clone`. Component −24.61% [−29.82%, −20.56%]. User CPU −17.17%. Peak RSS +1.03% non-inferior. Engine kept (`a5c98d59`). Quiet this tick 93.2%; pair initial 69.09% final 70.06%. Do not invent a cache-hit skip. |
| H139 | The landed H125+H129+H131+H133 cache-hit stack still clears 3% wall on Linux versus the #91 (H115+H120) control. Replication, not a new cut. | Linux `content-cache-hit` wall down at least 3% with the interval below zero on a named reconstructible subject; digest identical | **Same on Linux** (exp-138, quiet). Wall −22.48% [−23.46%, −21.39%] on reconstructible `linux-v6.12` (92,474 entries / 86,643 files). Component −25.05%. Peak RSS −10.24%. Digest `06260f6c…` identical; 86,643 cache hits / 0 applied. Load/core 0.115–0.153 held the 0.25 quiet gate. No engine patch. Darwin compounded ~−28% uncontrolled on metabrowser; do not subtract the percentages. Do not retry H125/H129/H131/H133. |
| H140 | After the current engine, a Linux `default-tree` leftover is still the `getdents64`+`statx` floor (H71 / H122 analog), not a new userspace stage ≥3%. | Determination: walk share ≥90% of component, or a named leftover ≥3% Darwin did not see | **Same leftover identity** (exp-139, uncontrolled). Walk 95.7–96.1% of `default-tree` component on `linux-v6.12`. One open/dir, one stat/entry, `dir_enumeration_calls` 0 (portable path). Quiet attempt invalidated 23/24 timed samples (load average remembered the walk). No userspace cut ≥3%. No engine patch. Do not compile a walk trim. Do not retry H71. **Caveat (2026-09-29):** the job ran with `.gitignore` on and no `.gitignore`-off arm, and the walk-phase timer spans the classification the consumer does during the walk. On a later engine and another host (Firecracker, Linux 6.18.44, quiet), exp-173 measured the same `default-tree` job at 590 ms with `.gitignore` and 82 ms with `--no-controls`, so most of what this row attributed to the syscall floor was classification; H162 and H163 then took the job to 211 ms (exp-174). The floor reading holds for the `--no-controls` walk only, and a leftover determination on a tree with ignore rules needs a `--no-controls` arm. |
| H141 | The landed H138 shared `every_entry` walk still clears 3% wall on Linux `content-query` versus the #91 control. | Linux `content-query` wall down at least 3% with the interval below zero; report identity unchanged | **Same on Linux** (exp-140, uncontrolled). Wall −17.60% [−18.07%, −17.17%] on reconstructible `linux-v6.12`. Component −21.32%. Peak RSS +0.24% non-inferior. Digest `06260f6c…` identical. Quiet start 0.185/core did not hold. No engine patch. Darwin −18.76% uncontrolled on metabrowser; do not subtract the percentages. Do not retry H138. |
| H142 | After H124, a Linux first-pass `content-basic` leftover is still file I/O, not a skippable userspace stage ≥3%. | Determination: named leftover is or is not a new ≥3% userspace cut | **Same leftover identity** (exp-143, uncontrolled). 86,634 opens / 86,643 files; 184,057 reads (~2.12/file); 1.48 GiB. Digest `06260f6c…`. Quiet start 0.036/core did not hold (24/30 invalid). No skippable ≥3% userspace cut. No engine patch. Do not retry H118. Do not retry H119. Do not retry H124. |
| H143 | After H111 failed on a virtualized Linux host, the leftover is still the Darwin composite: portable `getdents64`+`statx` walk (H140) plus retained-index RSS above `arena_spike`. Not a rewrite of H19–H22 / H60 / H7. Not a restart of H86. | A new named mechanism that can close the 1.4× index or 3× RSS gate on 450k, or a bare-metal remeasure of H111 | **Confirmed leftover identity** (exp-142, quiet). Walk 94.7–94.8% of `cold-scan-index` component on reconstructible `linux-450k` (450,001 entries). Detached finish 4.3% of component is the H86 consume, not a new cut. Peak RSS ~150 MiB, same class as exp-141. No new userspace ≥3% that is not H86. No engine patch. Do not compile a walk trim. Do not restart H86. Do not retry H71. Bare-metal H111 remeasure still open. |
| H144 | After the landed H125+H129+H131+H133 cache-hit stack, a Linux `content-cache-hit` leftover still has a userspace stage ≥3% that Darwin H134 did not name. Not a retry of those accepts. | Determination: named leftover is or is not a new ≥3% userspace cut on reconstructible `linux-v6.12` | **Same leftover identity** (exp-144, quiet). Apply ~80–84 ms; parse and candidates ~27 ms each; read ~9 ms. 438,021 roll-up merges. Digest `06260f6c…`. Load/core 0.180–0.200 held. No new userspace cut ≥3%. No engine patch. Do not retry H125/H129/H131/H133. Do not retry H116. |
| H145 | After the current engine, a Linux `opened-discovery` leftover is or is not still H127’s journal clones / `read_dir`+`fstatat` / live merges, and a userspace stage ≥3% remains or does not. Not a `macos_bulk` port. | Determination: named leftover is or is not a new ≥3% userspace cut | **Same leftover identity** (exp-145, uncontrolled). 5,772 journal clones; 438,021 live roll-up merges; opened ~2.75× first-pass because both jobs pay `statx`. Quiet start 0.151/core did not hold. No smallest cut ≥3%. No engine patch. Do not port `macos_bulk`. Do not apply H115 rebuild to progressive commits. |
| H146 | After H140, a Linux first-run `default-tree-first` leftover names whether snapshot encode/write/render is a skippable ≥3% cut. H136 analog. Not H100. Not a snapshot load on `fdu PATH`. | Determination: named leftover is or is not a new skippable ≥3% cut | **Same leftover identity** (exp-147, quiet). Walk 92.7–93.5% of first-run component. Isolated `snapshot-save` 23.6 ms (~5% of first-run) is ≥3% and not skippable. Load/core 0.082–0.119 held. No engine patch. Do not retry H100. Do not load a snapshot on `fdu PATH`. **Caveat (2026-09-29):** as for H140, the job ran with `.gitignore` on and no off arm, so the 93% walk share includes consumer-side classification (exp-173: `default-tree` 590 ms with `.gitignore`, 82 ms without). The snapshot-save measurement stands; H160 later stopped the default command writing that snapshot (exp-163). |
| H147 | After H85 missed its 20% mimalloc bar, returning drained transient-summary batches to the producing worker still clears 3% wall on a reconstructible deciding subject without moving the gitignore-on index path or peak RSS. Not H85. Not a `PORTABLE` constant. | `--no-controls` `aggregate-summary` wall down at least 3% with the interval below zero on reconstructible `linux-v6.12`; peak RSS no worse; default gitignore-on aggregate interval includes zero | **Accepted** (exp-151, quiet). Wall −4.98% [−5.92%, −4.33%] on reconstructible `linux-v6.12`. Component −5.12%. Peak RSS flat (24.4 MiB). Load/core 0.127 held. Default gitignore-on placebo +0.91% [−1.18%, +2.68%]. Engine kept (`5c6e6394`). H85 / exp-150 stays rejected. Unmeasured on macOS. Do not retry H85’s 20% bar. |
| H148 | Profile-guided optimization of the current fat-LTO / one-codegen-unit release probe cuts Linux `cold-scan-index` and `warm-revalidate` wall at least 3% on reconstructible `linux-v6.12`. Screen only: do not change the release profile unless both jobs clear. Not H93 (that id was reused). Not a `PORTABLE` constant. Not an engine source change. | `cold-scan-index` and `warm-revalidate` wall down at least 3% with both intervals below zero on reconstructible `linux-v6.12`; peak RSS no worse | **Accepted as a screen** (exp-154, quiet). `cold-scan-index` wall −8.35% [−10.35%, −6.92%] and component −8.91%. `warm-revalidate` wall −8.15% [−8.64%, −7.07%]; component −0.43% includes zero (reconcile still ~41 ms; that wall win is spawn). Peak RSS no worse. Load/core 0.179–0.204 held. `[profile.release]` unchanged: profdata is host-specific and is not checked in. Adoption into shipped release builds is a pipeline decision. Unmeasured on macOS. `fdu-pdne` stays the standing bead for that pipeline. |
| H149 | After leftover apply-timer expansion (`fdu-2pct`: apply starts at `candidates.remove`), a Linux `content-cache-hit` restore mix names whether apply is ≥50% of restore and ≥3% of wall, or the leftover is still H144. Not a retry of H144, H116, H125, H129, H131, or H133. | Determination: named leftover is or is not a new compileable ≥3% userspace cut on reconstructible `linux-v6.12` | **Same leftover identity** (exp-155, quiet). Apply 60–62% of the four restore rows (89–99 ms) because HashMap remove + fingerprint now sit in apply. That clears the H121 restore-share bar as an instrument change, not a new mechanism. Parse and candidates ~24–26 ms; read ~8–9 ms. Digest `06260f6c…`. Load/core 0.059–0.102 held. No new compileable cut. No further engine patch. Do not retry H116. Do not retry H125/H129/H131/H133. H83 remains format, not another apply/install increment. |
| H150 | The progress indicator’s engine handle costs nothing measurable when no handle is attached: walkers pay one `Option` check per chunk of directories (per directory on revalidation), which is every non-interactive run. Not an optimization; a cost bound for `fdu-2e8o`. | Branch probe versus `main` probe: every metadata job’s paired wall interval includes zero, and `default-tree`’s upper bound is at most +3%, on a deciding immutable subject | **Confirmed, uncontrolled** (exp-156). `default-tree` −1.78% [−6.33%, +2.90%] on `system-private-frameworks`, 20 pairs; all seven job intervals include zero, three noninferior, four too wide to bound at +3% (busy host, quiet refused at 84.6%). Peak RSS +1.58% [+0.90%, +2.23%] with identical allocation counts; within the 5% limit, cause not isolated. |
| H151 | With a handle attached and polled every 80 ms (the ticker’s cadence), the default command stays within noise: shared counters are added once per chunk of at most four directories, never per entry. | Same probe with and without `--progress`: `default-tree` paired wall upper bound at most +3% | **Open** (exp-157, uncontrolled, in progress). +5.75% [−5.34%, +10.91%], 12 pairs, host 100% to 72% busy: neither noninferiority nor a cost established. Pairs split by time (first six +8% to +37%, last six −18% to +3%); user CPU −0.63%. Needs a quiet cell on `default-tree`, with `summary` and the `--no-controls` fold. |
| H152 | Before another report-path change, make `content-query` validate the exact combined report outside its timer and profile the current path. Advance only a named repeated operation; a whole-process sample dominated by setup is not a query-path percentage. | Determination: exact combined-versus-independent report oracle passes; current `content-query` absolute component and profile limitation recorded; one bounded mechanism named or the tier stops | **Accepted as an instrumentation and selection milestone** (exp-158, uncontrolled). The oracle landed in `1ba06b19`. A byte-identical 12-pair attachment measured ~29.5–29.6 s component for 100 reports (~295 ms/report); its +1.02% [0.05%, 15.62%] wall statistic is host noise, not a code delta. The 8 s sample was setup-skewed (`read` 62.97%, `open` 17.22%). Code inspection named four repeated content lookups and current path classifications after H138’s shared row walk. H153 is the bounded follow-up. |
| H153 | For an unfiltered report with multiple Types / Families / Languages / Documents sections, resolve `ContentIndex::file` and current `Index::classify` once per file and feed every metric accumulator in one streaming pass. Keep filtered and single-view paths unchanged. Do not substitute cached detection. | `content-query` wall down at least 3% with the interval below zero on deciding-scale metabrowser; exact combined-versus-independent report identity; RSS and faults non-inferior | **In progress; provisionally retained** (exp-159, uncontrolled). Wall −47.01% [−47.49%, −45.23%], component −59.94%, user CPU −50.75% over 12 valid pairs on 137,085-entry `metabrowser-clone`. Peak RSS −0.17% and minor faults −0.05%, both non-inferior; major-fault non-regression is inconclusive. A first retained-resolution vector was rejected before commit because minor faults rose 29.58%; the provisional one-pass form (`d0902cfd`) drops each classification immediately. Quiet confirmation remains open: the 2026-09-28 attempt on `a5c0ab46` failed to qualify (20 of 24 timed samples invalidated by the 25% gate), and its major faults tracked run position, not arm. Pure Rust and expected to transfer, but Linux is unmeasured. |
| H156 | A one-shot report frees its whole index on the caller’s thread after the answer is complete, and the joined snapshot writer frees it before its join returns: 95 ms of a 1.39 s million-entry Linux `--cache off` run. Handing the last reference of a large one-shot index to a detached release thread removes that wait without changing the answer. | `default-tree` wall down at least 3% with the interval below zero; `cold-scan-index`, which drops its own index inside the timed region, includes zero | **Accepted** (exp-160, quiet). `default-tree` −3.19% [−4.88%, −1.79%]; `default-tree-first` −5.41% [−6.94%, +0.79%]; placebo `cold-scan-index` +0.00% [−2.24%, +2.15%]. Product CLI `--cache off` indexed tree, paired in the tool harness: −4.31% [−5.99%, −3.25%], peak RSS within 1%. macOS (exp-164, uncontrolled): no wall change and no regression, `default-tree` −1.00% [−5.13%, +6.11%], placebo +2.09% [−0.72%, +3.62%], user CPU −2.4%. Windows keeps the inline release: `ExitProcess` can end the thread holding the heap lock, and the saving is unmeasured there. Accepted on the generated tree only, where the loop asks for a real tree in any accept; confirmation on `linux-v6.12` or `usr-prefix` is `fdu-b9ga`. |
| H157 | After H156, the detached consumer allocates two one-element extension maps per file only to merge and free them, and walkers allocate every name twice. Folding a file straight into its parent and moving the owned name removes 39% of allocations and should cut the index tier. | `cold-scan-index` wall down at least 3% with the interval below zero | **Rejected** (exp-161, quiet). −2.22% [−4.04%, +0.04%]; component −4.12% [−7.40%, +1.25%]. Allocations 7.03M → 4.28M. The product CLI job, paired in the tool harness, measured −3.71% [−4.71%, −1.97%]; that is a lead for a pre-registered product-job rerun (`fdu-o6um`), not a keep. **Rerun rejected** (exp-191, quiet, on H159): reimplemented as `4c283de0`, allocations −40% on `/usr`; pre-registered primary, the product indexed-tree contract, `main`-side control +3% [−1%, +10%] on `linux-v6.12` and +1% [−3%, +6%] on `linux-balanced-1m`; probe `cold-scan-index` −5.51% [−12.12%, −1.29%] secondary. H159 took the shared allocator budget. Kept off the stack for a re-screen after H166/H167. |
| H158 | The detached walker publishes after every chunk, even one that makes nothing claimable, so the parked consumer is woken on nearly every send (105,732 `futex` calls per million entries). Holding leaf-only chunks until a batch fills keeps parent-first causality and removes the wakes. | `cold-scan-index` wall down at least 3% with the interval below zero | **Rejected** (exp-162, quiet). +0.88% [−0.17%, +1.94%] with `futex` calls down to 17,938. The wakes are real but off the critical path on four cores. |
| H159 | On Linux the remaining index-tier gap to pdu and diskus is glibc arena contention from cross-thread frees in the detached builder, not allocation volume. A different allocator, or a builder whose buffers are freed on the thread that allocated them, closes it. Not H74’s index result, which predates the detached builder. | Screen: CLI indexed tree and transient summary under `LD_PRELOAD` mimalloc, jemalloc, tcmalloc. Keep only a dependency-free structural change measured under the accept rule. Structural change: `default-tree` wall down at least 3% with the interval below zero on Linux `linux-v6.12`, peak RSS non-inferior | **Accepted on a real directory-dense tree** (exp-190, quiet, `fdu-578e`): `node-modules-dense` (8.5 entries per directory) `default-tree` −8.61% [−19.47%, −5.04%], `cold-scan-index` −6.79%, peak RSS −6.89%. The saving is per directory (about 1.25 µs each on the generated tree), so the directory-sparse `linux-v6.12` (16 per directory) could not show it: exp-188 −2.19% [−4.50%, +1.08%] and, on the H162+H163 base, exp-189 +2.26% [−5.33%, +12.96%] with `cold-scan-index` +3.22% [+1.21%, +12.87%]. Screening `linux-balanced-1m` −10.63%; product `fdu-default-tree` `main` +10% [+8%, +15%]. jemalloc screen: H159 recovers about half the allocator share on the generated tree. Change `b1f57ecd` on [#150](https://github.com/jlevy/fdu/pull/150); macOS non-regression (exp-167) and the unbounded-pool cost (exp-166) stand. |
| H160 | A one-shot metadata report never reads the snapshot (H108), and no later one-shot report reads what it writes, yet under `auto` it encodes, checksums, writes, and syncs a full image every run. Letting `auto` decide per analysis, and skip persistence for one-shot metadata reports, removes that work without changing any answer; `--cache on` keeps it for callers who want a snapshot. | `default-tree` wall down at least 3% with the interval below zero; `cold-scan-index`, which writes nothing on either arm, includes zero | **Accepted** (exp-163, quiet). `default-tree` −13.81% [−15.99%, −10.65%]; `default-tree-first` −32.74% [−33.57%, −24.41%]; placebo `cold-scan-index` −1.32% [−3.54%, +1.25%]. CLI screen: `fdu .` 1.51 → 1.25 s, equal to `--cache off`. macOS (exp-165, uncontrolled): `default-tree` −3.09% [−6.75%, +2.00%] and `default-tree-first` −2.98% [−7.12%, +5.12%] miss the accept rule there; peak RSS −26.29% (381 → 281 MiB) and user CPU −9.65%. Accepted on the generated tree only, where the loop asks for a real tree in any accept; confirmation on `linux-v6.12` or `usr-prefix` is `fdu-b9ga`. |
| H161 | The default `--view summary` retains the full index only because the transient reducer kept no control table and so could not classify the ignored share (fdu-elnn): 0.32 s and 309 MiB on the million-entry Linux tree, which holds no `.gitignore`. Classifying each entry on the reducer’s one consumer as the detached builder does — every directory’s control delivered ahead of its entries, and only the heads of ignored subtrees kept — answers exactly what the index answers while retaining none of it. | Pre-registered 2026-09-28, before any timing. **macOS**: `aggregate-summary`, bare (controls on), against `a5c0ab46`, 12 interleaved pairs on `metabrowser-clone` (59 `.gitignore`) and `rustup-toolchains` (none): primary peak RSS down at least 50% with the interval below zero; wall non-inferior, the interval’s upper bound under +3%; placebo, both arms `--no-controls`, includes zero. **Linux** (deciding for wall): the same job, quiet, `linux-v6.12` deciding and balanced-1M screening; wall −3% with the interval below zero and peak RSS down at least 50%; placebos both arms `--no-controls` and `default-tree` | **Accepted on macOS** (exp-170, exp-171; uncontrolled, bare-metal M1 Pro). `metabrowser-clone`: peak RSS −69.12% [−71.09%, −68.71%], wall −4.28% [−11.33%, −0.21%]; `rustup-toolchains`: peak RSS −57.86% [−58.98%, −53.96%], wall −3.87% [−10.86%, +0.01%], user CPU −32.25%; both placebos include zero. The first cut, which held whole listings, kept only −17.07% on the wide-directory tree (exp-172, superseded). The differential test compares the whole transient report with the indexed one over negation, nesting, self-ignoring and non-file control files, rules below ignored directories, line-limit and budget refusals, and an unreadable control file, across worker counts, batch sizes, and orders. `fdu-1ovb`. **Linux: accepted on wall, one of its two Linux bars** (exp-187, quiet). The Linux cell was registered as deciding for wall, and that bar was met: `linux-v6.12` `aggregate-summary` −6.93% [−11.29%, −0.17%], placebos include zero. The 50% peak-RSS bar was missed on the deciding `linux-v6.12`, −22.86% (35.8 → 27.6 MiB; classification holds about 20 MiB more than a walk without it, unexplained, `fdu-nyj8`), and met on the screening `linux-balanced-1m`, 314 → 8.6 MiB (C launcher), with wall −19.27% [−22.68%, −17.34%]. The verdict therefore rests on RSS on macOS and on wall on Linux; whether the RSS bar was meant to bind on Linux is left to the maintainer (exp-187). With controls on, both arms spent about 0.5 s of user CPU classifying on one thread, which H162 and H163 then removed. |
| H162 | On a source tree with many `.gitignore` files, the default summary and tree are bound by ignore classification on their one classifying thread, and most of that cost is allocation: each entry’s match collected its path into a `Vec` and allocated DP rows per anchored or path pattern, once per control file on its path. Found comparing fdu with pdu on a real tree ([pdu brief](../research/research-2026-09-28-pdu-and-the-linux-peer-gap.md)). | `aggregate-summary` (controls on) wall down at least 3% with the interval below zero on reconstructible `linux-v6.12`; peak RSS non-inferior; placebos `--no-controls` both arms and `linux-balanced-1m` | **Accepted** (exp-173, quiet). `aggregate-summary` −47.02% [−52.43%, −44.35%], `default-tree` −46.19% [−48.68%, −44.96%]; allocations 7.2M → 402k per 92k entries; both placebos include zero. Change `892cef40`: stack-buffered components, fixed-length fast path for patterns without `**`, stack DP rows. `fdu-oltm`. Unmeasured on macOS. |
| H163 | After H162, each entry still walks its ancestors through the control table’s `BTreeMap<PathBuf>`; a listing’s children share them, so resolving the governing chain once per directory removes the per-entry lookups. | `aggregate-summary` wall down at least 3% with the interval below zero on `linux-v6.12` against H162; peak RSS non-inferior; `--no-controls` placebo | **Accepted** (exp-174, quiet). `aggregate-summary` −36.43% [−38.58%, −28.98%], `default-tree` −35.86% [−39.14%, −21.50%]; placebo includes zero. Change `a15b20f4`: `ControlTable::chain_for`, used per listing by the detached builder and per parent by the transient fold. With H162: summary 505 → 167 ms, tree 590 → 211 ms; pdu takes 70 ms. `fdu-356n`. |
| H164 | After H162–H163, classification is still serial on one consumer (about 100 ms above the `--no-controls` walk on `linux-v6.12`). Carrying each directory’s governing chain and ignored state down the walk queue lets walkers classify their own listings in parallel, as pdu and dut carry context down their recursion. | `aggregate-summary` and `default-tree` wall down at least 3% with the interval below zero on `linux-v6.12`; answers identical under the route differential tests; peak RSS non-inferior | **Proposed** (pdu brief). Sequenced after H171 (`fdu-emqf` depends on `fdu-sdul`): the [design study](../research/research-2026-09-29-linux-default-tree-point-solution.md) found classification is 81% of the consumer’s instructions, a linear scan H171 removes; H164 then targets the residual of about 0.5G instructions. It needs a public `Op::Upsert` field for the summary route and walker-side budget admission. **Amended (2026-09-29, overnight plan):** split. The tree route’s `DetachedDirectory` is crate-private, so walker-side classification there is 0.2.2-eligible (Q9, only if the consumer still sets the wall after H171 and H172); the summary route needs a public `Op::Upsert` field, which is not `#[non_exhaustive]`, and waits for 0.3.0. |
| H165 | With classification no longer binding the consumer, the Linux walker count that H84 left at four can move: a probe sweep on `linux-balanced-1m` put `default-tree` at 1.42 s with 4 walkers and 1.28 s with 8, while H84’s regression on `/usr` came from the gitignore-on default H162–H163 have since cut. | `default-tree` and `aggregate-summary` on `linux-v6.12` and a nominated real tree, `--threads` 4/6/8, no regression on the gitignore-on default; a `PORTABLE` change only with Linux evidence | **Proposed** (pdu brief). Not a retry of H84. **Amended (2026-09-29, overnight plan):** run as a screen after H171 (Q3: `--threads` 3, 4, 6 and 8), read against `starved_ns` first; with the consumer no longer critical, `cores − 1` is predicted to lose. A `PORTABLE` change needs both real subjects to clear the accept rule and a formulation that does not also change hosts with other core counts, since one 4-vCPU guest is one regime. **Screened (exp-182, 2026-09-29, quiet, 12 pairs, H172 head):** three walkers regress (+10.25% `linux-v6.12`, +21.95% `node-modules-dense`); six and eight do not clear on both real subjects. `PORTABLE` unchanged. |
| H166 | fdu’s walkers block on one `Mutex`+`Condvar` queue with `notify_all` per extend and an unbounded channel: 14.7k voluntary switches per million entries against pdu’s 17. Worker-local deques with stealing, or a lock-free queue, keep walkers running without oversubscription. | `default-tree` wall down at least 3% on `linux-balanced-1m` and not worse on `linux-v6.12`; voluntary switches down by an order of magnitude | **Proposed** (pdu brief). dua’s injector (H58) is related. **Amended (2026-09-29, overnight plan):** gated on `starved_ns` from `FDU_SCAN_DIAGNOSTICS=1`: under 2% of walker time closes it without a build (Q7). Deciding re-pointed from the generated tree to `aggregate-summary --no-controls` on `node-modules-dense`. **Closed by its gate without a build (2026-09-29):** walkers starved 2.2% (`linux-v6.12`) and 0.6% (`node-modules-dense`) of their time; `fdu-i6nk` closed; recorded in `f05d1405`. |
| H167 | The detached builder keys directories by `PathBuf` in a SipHash map, inserting and removing a path per directory. Walker-assigned directory tokens carried in the queue claim remove the map and its cross-thread frees. | `cold-scan-index` and `default-tree` wall down at least 3% on `linux-balanced-1m`; allocations down by about two per directory | **Proposed** (from `fdu-578e`’s candidate list). **Amended (2026-09-29, overnight plan):** the generated tree screens only; the deciding subjects are `node-modules-dense` and `linux-v6.12`. Under H172 the directory map holds directories only, so re-measure after Q4. |
| H168 | The consumer allocates a `String` per file for its extension bucket before interning it. Interning from the name’s bytes without the intermediate `String` removes one allocation per file. | `cold-scan-index` wall down at least 3% on `linux-balanced-1m`; allocations down by about one per file | **Proposed** (pdu brief). Measure after H157’s rerun, which shares the budget. |
| H169 | Every tool pays glibc `opendir`’s `fstat` per directory, and fdu also `statx`es each directory from its parent. Opening directories relative to the parent fd, reading `getdents64` into a reused buffer, and taking directory metadata from the opened fd collapses two calls into one (125k fewer on `linux-balanced-1m`). | `default-tree` wall down at least 3% on `linux-balanced-1m`; syscall counts per `strace -c`; identical answers | **Proposed** (pdu brief). Linux only; the macOS path already uses `getattrlistbulk`. **Amended (2026-09-29, overnight plan):** phase 1 (Q6) keeps absolute-path opens and adds raw `getdents64` into a reused 64 KiB buffer, names used in place, and `statx(dirfd, d_name, AT_SYMLINK_NOFOLLOW \| AT_NO_AUTOMOUNT)`, which closes `fdu-puk7` on the native reader’s path (glibc); musl, serial and reconciliation routes remain (`fdu-d2fn`); parent-relative opens are deferred (their fd budget is the breadth-first frontier) and directory attributes from the opened fd move to H179. Deciding re-pointed from the generated tree to `aggregate-summary --no-controls` on `node-modules-dense` and `linux-v6.12` at 20 pairs, `default-tree` non-inferior; against H71 the new mechanism is user-space per-entry cost, glibc’s `fstat`, and the automount flag. **Pre-registered for the Q6 cell (2026-09-29, before any timed sample):** candidate `20933081` (the reader merged on the H180 head, without the deferred public diagnostics fields, `fdu-q7hf`) against the H180 head; deciding `aggregate-summary --no-controls` on `node-modules-dense` and `linux-v6.12`, 20 pairs, predicted −8% to −12%; co-secondaries `default-tree` on both trees, predicted −6% to −8% (the mid-night sweep’s estimate for the tree route, which lacks H72’s `d_type` skip); placebo `aggregate-summary --no-controls --threads 1`, which stays on the portable serial walk; secondary `strace -c` `fstat` 5,773 → about 4. **Accepted, phase 1 (exp-185, exp-186, 2026-09-29, quiet, 20 pairs):** deciding `aggregate-summary --no-controls` −6.25% [−14.02%, −1.23%] on `node-modules-dense` and −7.90% [−9.55%, −4.74%] on `linux-v6.12`; default summary −9.7% and −9.4%; `default-tree` −4.29% on `node-modules-dense` but −2.06% (does not clear) on `linux-v6.12`, below its −6% to −8% co-secondary prediction; serial-portable placebos at zero; `fstat` 5,773 → 4; `AT_NO_AUTOMOUNT` on every `statx` (`fdu-puk7`). Four `unsafe` expressions behind `cfg(all(target_os = "linux", target_env = "gnu"))`. Public diagnostics fields deferred (`fdu-q7hf`). Change `20933081`, merged `217861c1`. **Amended (2026-09-29, review of #161):** the routes that remained (`fdu-d2fn`) followed under H184. |
| H170 | The transient summary still sends per-entry owned paths across threads; a jemalloc screen cut it 1.21 → 1.01 s on `linux-balanced-1m`. Folding tallies per worker, sending only control-relevant facts, removes that allocator traffic, as pdu and diskus effectively do. | `--no-controls` `aggregate-summary` wall down at least 3% on `linux-v6.12` and `linux-balanced-1m`; peak RSS non-inferior | **Proposed** (pdu brief). Not H85’s 20% bar. |
| H171 | After H162–H163, 81% of the default tree’s consumer instructions on `linux-v6.12` (1.68G of 2.07G) are `.gitignore` classification: a linear scan of about 111 governing patterns per entry at about 140 instructions each, though 1,118 of the tree’s 1,593 rules are literal names and 88 are `*.suffix`. Precompiling each source into a literal-name map, a suffix map, anchored patterns grouped by segment count, and a residual list, and answering with the highest matching index (so last-match-wins, negation, and `directory_only` hold), answers most entries in two probes per source. `ControlChain::is_ignored_within` takes each listing’s directory split once. | `default-tree` (deciding) and `aggregate-summary`, controls on, `linux-v6.12`: wall down at least 3% with the interval below zero; consumer instructions down at least 50%; placebos (both arms `--no-controls` on `linux-v6.12`, `default-tree` on `linux-balanced-1m`) include zero; peak RSS non-inferior; answers identical under a property test against the linear matcher and a real-tree differential against `git check-ignore` | **Proposed** (`fdu-sdul`, [design study](../research/research-2026-09-29-linux-default-tree-point-solution.md)). Prototype without anchored grouping: consumer instructions 2,067M → 761M (−63%), summary 1,918M → 660M, 0 differences across 1,629,566 JSON leaves, 93 control tests pass; screen under load −27% to −31% on the tree. Predicted default tree 211 → about 85–95 ms against pdu’s 70 ms. The `.gitignore` matching survey (`fdu-p6vc`: ripgrep, git, gitoxide, Sapling, Mercurial, jj, libgit2, against `git check-ignore`) runs first and may revise the buckets. Prototype diff in the bead’s notes. **Amended (2026-09-29, overnight plan):** revised per the matcher survey ([brief](../research/research-2026-09-29-linux-peers-matchers-and-hot-path.md)): git’s ends-with form for every `*tail`, anchored rules grouped by segment count as a required step, cheap pre-checks on a residual scanned in descending index order, arena indices instead of copied keys so `content_cost` stays an honest bound, and an in-crate FNV hash instead of SipHash. Predicted: the controls-on `default-tree` at most 1.15 times its own `--no-controls` arm (the prototype 1.45 times); H175 is measured stacked on it in the same cell. **Accepted (exp-178, 2026-09-29, quiet, 20 pairs):** `linux-v6.12` `default-tree` −29.62% [−33.58%, −26.11%], `aggregate-summary` −25.45% [−28.15%, −21.74%]; placebos include zero; glob evaluations 110 → 0.0019 per entry; answers identical to the base and to `git check-ignore` (also on a 324k-path built overlay). Change `7c69e88a`, merged `2379233a`. |
| H172 | A one-shot tree reads only directory roll-ups and at most ⌊100/min-share⌋ files as rows, yet the default `fdu .` retains every entry in a full index no reader reuses: 2.6k consumer instructions and 7 allocations per entry, 322 MiB at 1M entries. A transient `Tree` retained state keeps directories plus the K = ⌈100/pct⌉ largest files by the request’s size metric, and folds every other file into its parent’s roll-ups and a `folded` omission tally, with an unchanged answer. | `default-tree` on `linux-balanced-1m` (deciding): wall down at least 3% with the interval below zero and peak RSS down at least 50%; `default-tree` on `linux-v6.12` non-inferior; placebos `aggregate-summary --no-controls` and `cold-scan-index` include zero; goldens and parity unchanged; a transient-versus-indexed differential across bounds, sort keys, metrics, ties at K, and zero-size trees | **Proposed** (`fdu-dp98`, [design study](../research/research-2026-09-29-linux-default-tree-point-solution.md)). Proxy at 200k entries: consumer instructions 523M → 195M, peak RSS 66 → 20 MB; wall unresolved under load. Predicted 1.25 → about 1.03–1.10 s against pdu’s 1.02 s. Open: pruned `Index` with a folded tally or tree nodes outside the index; K’s ceiling; whether name, mtime, and count sorts keep the tier. **Amended (2026-09-29, overnight plan):** carrier A decided: a pruned `Index` with a `folded: FoldedChildren` tally per directory (entries, files, bytes, allocated, ignored) that never escapes the one-shot route, with H176 and the fused post-walk passes inside the tier; name, mtime and count sorts, depth, breadth and ties at K keep it exact. Deciding re-pointed from the generated tree to `default-tree` on `linux-v6.12` and `node-modules-dense` as co-primaries, with `linux-balanced-1m` screening peak RSS. **Accepted (exp-180, exp-181, 2026-09-29, quiet, 20 pairs):** `default-tree` −13.48% [−18.85%, −6.31%] on `linux-v6.12` and −10.30% [−15.09%, −7.20%] on `node-modules-dense`; placebos include zero; `linux-balanced-1m` screen −3.20% wall and peak RSS −79% (306 → 64 MB). Carrier A, with H176 and F6e inside. Change `956659de`, merged `0228ea42`. |
| H173 | If, after H171, the residual (anchored and wildcard patterns) still sets the wall time, each directory can carry, per governing source, the patterns whose leading segments still match its path, the NFA state after consuming the directory. A child file then tests only live patterns with one segment left, and an empty set leaves only H171’s hash probes below that directory. | Same jobs and placebos as H171, on `linux-v6.12` and a nominated real tree heavy with wildcard rules; consumer residual-scan instructions down at least 50% | **Conditional** on H171’s counters ([design study](../research/research-2026-09-29-linux-default-tree-point-solution.md)). No dependency. A single automaton over full paths was considered and not proposed: git’s precedence is deepest source then last match, anchoring is per source, and subset construction can grow large. **Amended (2026-09-29, overnight plan):** demoted: after the revised H171 a live set saves 0.46 pattern touches per entry on `linux-v6.12` (10.97 → 10.51; one `**` rule, and 96.9% of entries see no live anchored rule). Re-scoped as a stateless per-listing subset in `chain_for`, justified only by a subject heavy with `**` or deep anchored rules ([brief](../research/research-2026-09-29-linux-peers-matchers-and-hot-path.md)). |
| H174 | With `.gitignore` off, the tree route’s consumer still spends 2.6–2.8k instructions and 7 allocations per entry, and all of it except the merge into the parent is a pure function of one listing: the name sort and dedup, each file’s extension bucket, and the listing’s per-extension and total tallies. Computing that digest on the walker that read the listing, before it is sent, leaves the consumer interning a few extensions per listing and merging one pre-folded contribution into the parent, still as the single writer. Not dut’s walker-side roll-up, and not H157’s in-place allocation trims. | `default-tree` on `node-modules-dense` and `linux-v6.12`, on top of H172: wall down at least 3% with the interval below zero; consumer instructions down at least 30% and total instructions across all threads non-increasing; placebo `aggregate-summary` (a route it does not touch) includes zero; answers identical | **Proposed (overnight plan 2026-09-29)**, conditional (`fdu-sfse`): it runs only if, after H172, the consumer is busy for more than 80% of the walk on the deciding subject. Once the consumer is off the critical path, wall follows total CPU, and moving work to walkers removes none ([brief](../research/research-2026-09-29-linux-peers-matchers-and-hot-path.md#6-two-regimes-of-wall-time)). Open: whether it also carries each listing’s classification, which would fold H164’s tree route into it. |
| H175 | `ControlTable::chain_for` resolves each listing’s governing chain by probing a `BTreeMap<PathBuf, _>` once per ancestor with component-wise ordering: about 104M consumer instructions on `linux-v6.12`, about a quarter of the consumer after H171. A child’s chain is its parent’s plus its own source, so storing `Arc<ControlChain>` beside the `EntryId` in the builder’s directory map derives it in O(1), and `chain_for` runs once per control-bearing directory (358) instead of once per listing (5.8k). | `default-tree`, controls on, `linux-v6.12`, as a separate commit stacked on H171 in the same cell: consumer instructions down about 100M; wall −2% to −4% alone, so it is judged inside H171’s cell; placebo both arms `--no-controls` includes zero; answers identical | **Queued in Q2** (`fdu-hb0u`, overnight plan 2026-09-29), from the Fable plan review. **Accepted (exp-179, quiet, 20 pairs, stacked on H171):** `default-tree` −3.31% [−7.43%, −0.84%] as predicted; `aggregate-summary` unchanged as predicted; placebo includes zero. Change `a1a4a568`. |
| H176 | On the tree route with `.gitignore` off, extension interning (66M instructions), the `ExtTally` insert (43M), `contribution` plus `merge` (52M) and most of the `malloc`/`free` (48M) of the 257M consumer exist only to maintain `by_ext`, which only the `Types` and `Families` views read. Those views make H172’s one-shot tree tier ineligible, so the tier can intern no extension and build or merge no per-extension map: it maintains exactly the reducers the requested views read (H59’s rule). | Inside H172’s cell: `default-tree` on `linux-v6.12` and `node-modules-dense`; consumer build instructions down about 60% on the blind tree, allocations per file from 7 to at most 2, and `finish()` free of `BTreeMap` merges; placebo `aggregate-summary`, whose fold never held `by_ext`; `fdu PATH --view types` byte-identical | **Queued in Q4** (`fdu-dnfs`, overnight plan 2026-09-29): part of H172’s tier definition, not a separate verdict. **Accepted inside H172 (exp-180):** not separately claimed. |
| H177 | Each detached listing carries one owned `OsString` per child, allocated on the walker and freed or recycled later. A per-listing name arena, one `Vec<u8>` of names plus fixed-size child records `(offset, len, kind, attrs, position)`, copies each name once (from the `getdents64` buffer under H169), and the consumer allocates a name only for entries it retains. | `default-tree --no-controls` on `node-modules-dense` and `linux-v6.12`, 20 pairs: wall down 5–8%; walker allocations down one per entry, consumer allocations down one per folded file, user CPU down 15–20%; placebo `aggregate-summary` (the streaming route) includes zero | **Proposed (overnight plan 2026-09-29)**, for the next night. It follows H169 and touches the same listing format as H172 and H174. |
| H178 | With four walkers and one consumer on four vCPUs, the best walker count depends on whether the consumer is critical, which H171 and H172 change. If the consumer uses `try_recv` and, on an empty channel, claims one directory from `DirectoryQueue` and pushes its listing straight into the builder (the same thread, so the single writer holds), the pool is `cores − 1` walkers plus a consumer that walks when idle, and the count adjusts itself as the consumer’s share moves. | `default-tree`, controls on, `linux-v6.12` and `node-modules-dense`: wall equal to the better of H165’s `--threads 3` and `--threads 4` arms on each subject; `aggregate-summary --no-controls` non-inferior; `--threads 1` unchanged; no placebo applies | **Proposed (overnight plan 2026-09-29)**, for the next night: a `scan.rs` change that conflicts with H169’s. The consumer claims one directory at a time, not `DIR_CLAIM`, so a large listing cannot hold up the channel. |
| H179 | The index route describes each directory twice: a `statx` from its parent’s listing, and glibc’s `fstat` when it is opened, which H169’s phase 1 removes. Taking the directory’s own attributes from `fstat` on the fd the reader opened, sent as a `self_attrs` field and patched onto the already-allocated entry, removes the parent-side `statx`; the parent-side call stays for any directory whose open fails. | `cold-scan-index` (index digest identical) and `default-tree` on `node-modules-dense`: about 9.4k fewer `statx` there, about 2 ms of wall | **Proposed (overnight plan 2026-09-29)**, as H169’s phase 2, for the next night. It runs only if H169’s phase 1 and `strace -c` leave the directory `statx` as a named share of at least 3%. The summary route never stats directories (H72), so it cannot show there. **Re-scoped (2026-10-09, review C2 on [#191](https://github.com/jlevy/fdu/pull/191)):** its premise is gone. H169’s phase 1 removed glibc’s `fstat` (exp-185, exp-196: 5,773 → 4), so the native reader describes a directory with exactly one call, the parent-side `statx`; taking the attributes from the listing fd swaps that call for another and keeps the parent-side one wherever the open fails. Expected below 1% of `default-tree` wall, the floor report’s price for syscall-shaped wins, so it runs only as a cell registered with that prediction; it is not the remedy for the age column’s give-back (H193). |
| H180 | The summary route’s walkers execute about twice the default route’s user-space instructions per entry (2,602–3,087 against 1,237–1,483 in the side-by-side profile), with or without `.gitignore`. `prepare_walk_entry_reading` joins a relative `PathBuf` for every entry (`scan.rs:3717`), `record_walk_entry` clones it into `Op::Upsert` and drops the original for files (`scan.rs:3797`), and `read_control_op` finds the control spelling by parsing `Path::file_name()` of the joined path (`path_control_spelling`, `control.rs:834`): about 270 instructions per entry even on a tree with no `.gitignore`, where the detached route tests the name bytes it already holds for 15. Testing the spelling on the name bytes, and moving the path into the op when the entry does not descend, removes both. | `aggregate-summary --no-controls` and `aggregate-summary` on `node-modules-dense` and `linux-v6.12`, 20 pairs: wall down at least 3% with the interval below zero; walker instructions down 15–25% on the summary route (callgrind, `--separate-threads=yes`); placebo `default-tree` (the detached route, untouched) includes zero; answers identical | **Proposed (overnight plan 2026-09-29, side-by-side profile).** The path-clone piece overlaps H51, refuted on macOS (exp-016); the Linux mechanism differs, because glibc frees a walker’s allocation on another thread and the route is CPU-bound with `.gitignore` off (3.4 cores busy in exp-174), so walker instructions reach wall. The controls-on arm on `linux-v6.12` can show it only once H171 takes classification off the critical path. H170 would remove the per-entry paths entirely ([brief](../research/research-2026-09-29-linux-peers-matchers-and-hot-path.md#4-side-by-side-profile-fdu-pdu-diskus-and-dut)). Bead `fdu-cfbf`. **Accepted (exp-183, exp-184, 2026-09-29, quiet, 20 pairs):** `aggregate-summary` −8.68% [−11.49%, −4.66%] on `node-modules-dense` and −5.63% [−15.15%, −2.75%] on `linux-v6.12` (`--no-controls` −12.76% there); `default-tree` placebos include zero; walker instructions −28% to −33%. Change `70c2725c`, merged `c2a75fe4`. |
| H181 | `DirectoryQueue::extend` calls `notify_all` unconditionally, and std’s futex condvar issues a `futex(WAKE)` syscall whether or not a walker waits. Counting waiters under the queue’s lock and notifying only when one waits removes those syscalls with no scheduling change (not H166, not H158). From the 2026-09-29 mid-night sweep. | Bundle cell with H182 against the H169 head: `default-tree` wall −3% with the interval below zero on `linux-v6.12` and `node-modules-dense`, 20 pairs; placebo `aggregate-summary --no-controls`; secondary `strace -c --threads 4` futex count down | **Proposed (overnight plan 2026-09-29).** Predicted −0.5 to −1 ms on the real trees and −10 to −15 ms on `linux-balanced-1m`. Bead `fdu-uk0u`. **Rejected (exp-192, bundle with H182, quiet, 20 pairs):** `default-tree` +0.20% [−2.04%, +1.91%] on `linux-v6.12`, −1.40% [−7.42%, +3.42%] on `node-modules-dense`. The queue’s condvar wakes fell 1,426 → 3–10 per run and `futex` calls 14%, but wall did not move on four vCPUs (the H158 lesson). Not merged. |
| H182 | Under the H172 tier the consumer still sorts each listing by name with byte comparisons (308 and 259 instructions per entry on the real trees). Sorting by `(fnv32(name), position)`, deduplicating by hash then bytes, and restoring name order once per directory in `finish` is exact because a folded index never leaves the one-shot route. | Bundle cell with H181 (same accept rule) | **Proposed (overnight plan 2026-09-29).** Predicted −1.5 to −2 ms on `linux-v6.12`, −1 to −1.5 ms on `node-modules-dense`. Bead `fdu-sp4m`. **Rejected (exp-192, bundle with H181):** about 3% fewer consumer instructions, no wall change. Not merged. |
| H183 | After H171, the residual rules’ pre-checks are the consumer’s largest `.gitignore` cost on `linux-v6.12`: callgrind of the default tree at `217861c1` shows 436M consumer instructions with `.gitignore` against 103M without, of which `memcmp` is 114M and `Checks::admit` about 97M, because `admit` compares prefix and suffix through slice equality and `contains` calls `memcmp` at every window of the name, for each wildcard rule on every entry. A 256-bit set of the name’s bytes computed once per entry, each rule’s required-byte set checked before any comparison, first and last bytes compared inline, and the inner run searched by its first byte remove almost all of it; every check stays a necessary condition. | `default-tree` wall −3% with the interval below zero on `linux-v6.12`, 20 pairs; placebos: both arms `--no-controls` on `linux-v6.12`, and `default-tree` on `node-modules-dense` (no `.gitignore`); secondary: consumer instructions −150M or more (callgrind); answers identical and H171’s property test against the linear matcher unchanged | **Accepted (exp-193, 2026-09-29, quiet, 20 pairs):** `default-tree` −7.62% [−10.41%, −5.28%] on `linux-v6.12`; both placebos include zero (`--no-controls` +0.20%, `node-modules-dense` +1.43%); consumer instructions 436M → 238M, matching `memcmp` 101M → 0. As built, the byte set is folded to 32 classes rather than the 256 bits registered, and the length fields narrowed to 8 bits with saturation, so the per-rule record stays 16 bytes and `content_cost` is unchanged; both can only weaken a check. Change `e2ef8bcb`, review nits `b3123002`, merged `a5dbac0f`. |
| H184 | `fdu-d2fn`, a correctness change measured for non-regression. On glibc every route that lists a directory (the serial and concurrent walks, revalidation, reconciliation, opened discovery) lists through the native reader, and the directories it declines, the paths a reconciliation or the watch verifies by itself, and control lookups are stated by path with the same `AT_NO_AUTOMOUNT` flags, so no stat of a listed child triggers an automount on any route or delivery; the walk root alone is resolved, through an opened descriptor (`root_device`). The mechanism that could move wall on the changed routes is the reader’s saving on them (no `opendir` `fstat`, names in place, one fewer allocation per entry) against one more `open` of the root per scan. | Non-regression screen on `linux-v6.12`, 20 pairs, candidate `17874dd6` against the layer head `4bc9b738`: `warm-revalidate` and `opened-discovery` wall non-inferior, predicted −2% to −8% (the reader’s saving on routes that took the portable listing); `default-tree` non-inferior, predicted 0 (one extra `open`); the serial walk as exp-185’s placebo, `aggregate-summary --no-controls --threads 1`, predicted −5% to −10% (it was the portable walk and is now the reader). Nothing is accepted on speed: the change ships on correctness, and the cell records that it regressed nothing. Secondary: `strace` of every route shows every tree-entry `statx` carrying `AT_NO_AUTOMOUNT`. | **Pre-registered (2026-09-29, before any timed sample).** Bead `fdu-d2fn`. **Recorded (exp-196, 2026-09-29, quiet, 20 pairs, not a speed decision):** `warm-revalidate` −2.74% [−3.96%, +0.28%], its reconciliation component −3.56% and user CPU −3.23% [−6.23%, −1.34%]; `opened-discovery` wall +1.19% [+0.56%, +3.51%] with its discovery component +0.06% [−0.38%, +1.70%] non-inferior; `default-tree` +0.42% [−2.67%, +4.11%]; the serial walk −5.14% [−6.63%, −2.44%] against the control’s serial walk (user CPU −26.9%), the concurrent summary −0.04%; `fstat` 5,773 → 4 on every moved route; every tree-entry `statx` carries `AT_NO_AUTOMOUNT` on every route; the first attempt was invalidated whole by subject drift (`.git/index` touched after the morning fingerprint) and rerun against a fresh baseline. Shipped on correctness, `17874dd6`. |
| H185 | The tree route stats every directory twice: a `statx` from its parent’s listing and the listing itself, 5,829 `statx` on `linux-v6.12` (6.3% of all) and 9,544 on `node-modules-dense` (11.9%), where the summary route already takes directory and symlink kinds from `d_type` (H72). The one-shot tree report reads no directory’s or symlink’s own attributes: rows carry roll-ups, `newest_mtime_ns` is the files', symlinks and other kinds contribute nothing, and `dev` is read only under `--one-filesystem`, where the policy keeps the stat. The folded index applies H72’s `StatPolicy`, so each directory is described once, by its own listing. | `default-tree` on `node-modules-dense` and `linux-v6.12`, 20 pairs: wall −3% with the interval below zero (predicted −4% to −6% and −2% to −4%); `linux-balanced-1m` screen; secondary `strace -c` `statx` down by the directory and symlink count; placebos `aggregate-summary --no-controls` (already skipping) and `cold-scan-index` (full index, unchanged) include zero; answers identical under H172’s transient-versus-indexed differential and the three-format answer diff; `--one-filesystem` unchanged | **Proposed** ([uniformly-faster brief](../research/research-2026-09-29-uniformly-faster-than-pdu.md), `fdu-n3yx` under `fdu-faqa`). Linux in effect; a no-op on macOS, whose bulk listing carries every child’s attributes (M11 placebo). Supersedes H179 on the tree route. **Built** (`c0da65ae`): `strace -c` `statx` 92,836 → 87,006 on `linux-v6.12` and 79,961 → 70,416 on `node-modules-dense`; 54 answer comparisons identical; the differential gains a `--one-filesystem` case. **Accepted on `node-modules-dense`** (exp-197, 2026-09-30, quiet, 20 pairs): `default-tree` −3.55% [−7.85%, −2.57%], the `--no-controls` replicate −7.28% [−9.16%, −5.43%], the `linux-balanced-1m` screen −4.45% [−6.36%, −2.71%] at 12 pairs; placebos (`aggregate-summary --no-controls`, `cold-scan-index`) include zero on both trees. On `linux-v6.12` not resolvable and no regression: +2.13% [−3.19%, +5.30%] with `.gitignore` on, −1.25% [−4.46%, +0.25%] off, against −2% to −4% predicted; the saving is one `statx` per directory, so the directory-sparse tree shows less of it, as with H159 (exp-190). The first `linux-v6.12` cell was invalidated (7 samples) and rerun whole. Change `c0da65ae`. **Amended after review** (R163-1, `fdu-wigy`): a stat is also an observation of failure, and on a directory that lists but refuses search (mode `0400`) the `d_type` skip admitted a subdirectory and a symlink the full index reports as errors, on this route and on H72’s summary route since 0.2.1. The shipped policy (`0e59c387`) stats each listing’s children until one stat succeeds, which proves the directory searchable, and only then takes kinds from `d_type`; `strace -c` `statx` 72,075 on `node-modules-dense` and 87,656 on `linux-v6.12` against 70,416 and 87,006 as measured, so 83% and 89% of the saving is kept. Not re-measured on wall: 1,659 and 650 `statx` are below what a 20-pair cell resolves. **Superseded by the age column** ([#191](https://github.com/jlevy/fdu/pull/191), 2026-10-09): a tree row’s age counts each directory’s and symlink’s own time, so the premise that the one-shot tree reads none of their attributes no longer holds, and the folded index stats every child again so its ages equal the full index’s. The gain is given back on purpose, and exp-197 is recorded as superseded with the control kept. Route-equal ages need one metadata read per directory and per symlink, which is [the floor report](../reports/report-2026-08-23-metadata-walk-floor.md)’s interface floor (“per entry, exactly one metadata call”); H185 had taken the tree tier below it. H179 cannot win it back under today’s reader (re-scoped above); what scales with the directory count is H169’s phase 3, opening each directory relative to its parent’s fd. `fdu-088k` measures the give-back on Linux as H193, and the tier’s ×floor is re-derived (`make perf-floor`) after it rather than inherited from 0.3.0. The transient summary keeps H72. |
| H186 | After the walk, the default tree’s serial tail is 2.8 ms on `linux-v6.12` and 4.5 ms on `node-modules-dense` (3.5–6% of the run): the tree query builds a row with a `PathBuf` and a `String` for every child of every expanded directory, sorts them with a comparator that clones two `String`s per comparison, and only then applies the share threshold (9.1M and 16.3M instructions); and the folded index, below H156’s 64Ki-entry threshold, is freed inline (3M and 5.3M). Applying the threshold to the roll-up scalars before building rows, comparing borrowed names, and releasing a folded index on the detached thread cut the tail at par with wall. | `default-tree` on `node-modules-dense` and `linux-v6.12`, 20 pairs: wall −3% with the interval below zero (predicted −2.5% to −4% and −1.5% to −2.5%); placebo `aggregate-summary --no-controls` includes zero; goldens, parity and the answer diff unchanged; screen: `--format json` with the List view on `node-modules-dense`, whose sort is 4.6G instructions today | **Proposed** (`fdu-1xa5` under `fdu-faqa`). Portable: M12 on macOS. **Built** (`a356d456`): consumer thread 239.3M → 228.5M on `linux-v6.12` and 120.6M → 103.1M on `node-modules-dense`, the release now on its own thread; 212 goldens pass. The List view’s JSON fell only 6.18G → 5.76G: its sort costs more than the two `String` clones (open). **Accepted on `node-modules-dense`** (exp-199, 2026-09-30, quiet, 20 pairs): `default-tree` −4.91% [−6.94%, −2.86%] by the pre-registered comparison; both placebos include zero. This row named both real trees under one bar while predicting −1.5% to −2.5% on `linux-v6.12`, below it, so the kernel tree could not have cleared the bar by its own prediction and the decision rests on the tree the mechanism targets, as H159’s did (exp-190); on `linux-v6.12` the change is in the predicted range, not resolvable, and no regression (−1.24% [−6.47%, +1.45%]). The replicate on the dense tree, the `--no-controls` arm doing the same work where there are no rules, measured −0.93% [−3.60%, +3.07%], so the effect is most likely near the top of the predicted range, about −2.5% to −4%, rather than −4.9%; the stacked end-to-end cell (exp-201) confirms it. Change `a356d456`. |
| H187 | With `.gitignore` off, the tree tier’s consumer still runs 1,100–1,500 instructions per entry building a tree pdu’s worker builds in fewer: a name sort of every listing (28M on `linux-v6.12`) although the tier keeps only directories, symlinks, others and K files; two empty extension maps built, cloned and dropped per folded file (21M); and a `HashMap<PathBuf>` directory map hashed and compared by component (19M). Sorting only the kept kinds with a per-listing hash set for the repeated-name dedup of folded files, a scalar roll-up for the tier that keeps no `by_ext`, and a byte-keyed map (or H167’s tokens) remove 60–75M consumer instructions, which on four saturated vCPUs is wall at a quarter. | Structural composite: `default-tree` on `node-modules-dense` and `linux-v6.12`, 20 pairs: wall −3% with the interval below zero (predicted −3% to −5% and −2% to −4%); secondary consumer instructions −35% or more (callgrind); `cold-scan-index` non-inferior (the full-index builder shares the map); placebo `aggregate-summary --no-controls` includes zero; answers identical under the parallel-equivalence and transient-versus-indexed differentials, including repeated names in a listing | **Proposed** (`fdu-427s` under `fdu-faqa`). Portable: M13 on macOS. Absorbs H167 and H182’s target; H182’s hash sort alone showed no wall change (exp-192). **Built** (`cfae174e`) as an open-addressed table of listed names for the repeated-name dedup, a sort of the kept kinds only, a scalar `add_file` on the roll-up, and a byte-keyed directory map: consumer thread 228.5M → 182.2M on `linux-v6.12` and 103.1M → 64.2M on `node-modules-dense` (−47% from the H185 head); 54 answer comparisons identical; 212 goldens pass. **Rejected** (exp-200, 2026-09-30, quiet, 20 pairs): `default-tree` −0.35% [−3.61%, +2.19%] on `linux-v6.12` and +0.64% [−2.38%, +3.46%] on `node-modules-dense`, the `--no-controls` replicates agreeing (−0.65%, −1.62%); placebos at zero, `cold-scan-index` non-inferior. The consumer’s instructions fell 20% and 38% and none of it reached wall: on four vCPUs the tree route’s consumer has slack (the H174 gate’s finding), so consumer instructions are no longer a wall lever there, where H188’s were because the summary consumer was the longest thread. Reverted from the branch, not merged. |
| H188 | The summary route’s consumer costs 373M instructions on `linux-v6.12`, more than the tree route’s 241M, and 180M of it is `std::path`: `SummaryFold` compares each op’s parent with its cached parent by `Path` equality, which walks components (`compare_components`, 94M), parses `parent()` and `file_name()` from each op’s owned path (150M), and hashes ignored heads by component. The quiet cells put the controls-on summary at 116.0 ms against 104.4 ms blind, 77 ms of user CPU against 32. Comparing the parent’s bytes, splitting the path once per op, and keying ignored heads by bytes leave the classification (111M) and remove most of the rest. **As built:** those three took 70M; the profile of that build showed the other 90M in `ControlTable::chain_for`, inlined into the fold, probing its `BTreeMap<PathBuf>` once per ancestor of every new parent with component-wise comparisons (234k of them), so the table also keeps its sources by the bytes of their directory, and `chain_for` and `chain_below` probe that index. | `aggregate-summary` on `linux-v6.12`, 20 pairs: wall −3% with the interval below zero (predicted −5% to −9%); secondary consumer instructions −120M or more; placebos `aggregate-summary` on `node-modules-dense` (no rules) and `default-tree` on both trees include zero; the summary’s ignored share identical to the index’s under the existing compact-equals-indexed differential | **Proposed** (`fdu-54jm` under `fdu-faqa`), bundled with H189 in one cell. Portable: M14 on macOS. The route pdu’s `--max-depth 1` is compared with. **Built** (`a0666bf0`, `7a3a7058`): summary consumer 361.7M → 202.7M on `linux-v6.12` (−44%, beyond the −120M predicted); 54 answer comparisons identical; the compact-equals-indexed differential passes. **Accepted** (exp-198, 2026-09-30, quiet, 20 pairs): `aggregate-summary` −6.15% [−7.94%, −1.80%] on `linux-v6.12`, within the −5% to −9% predicted; the `--no-controls` arms there (+0.17%) and both jobs on `node-modules-dense` (−2.07%, −1.70%) include zero. The controls-on summary is now 1.116 times its `--no-controls` arm, from 1.144. The cell’s qualification block classifies the deciding job `inferior` on context switches (voluntary 153 → 328, involuntary 43 → 176, medians of 20, against about 760 and 630 on the `--no-controls` arms): the consumer, no longer the longest thread, waits on its channel as the blind arm’s does; the switch gate was not pre-registered here and the accept overrides it on that reasoning, as exp-198 records (R163-2). Changes `a0666bf0` and `7a3a7058`. |
| H189 | Each `.gitignore` is read in eight `read` calls (32, 32, 64, 128, 256, 512, 1,024, 2,048 bytes) because `read_to_end` behind `take` cannot see the length the preceding `statx` returned: 11 system calls per control file, 3,938 on `linux-v6.12`, 3.2% of the run’s, on the walkers. Reserving the smaller of the length and the read limit, plus one byte for the end-of-file read, makes it 4. | In H188’s cell: `default-tree` on `linux-v6.12` as its secondary (predicted −0.5% to −1%); `strace -c` `read` 1,261 → about 720; placebo `default-tree` on `node-modules-dense` | **Proposed** (`fdu-54jm` under `fdu-faqa`). Portable. Too small to clear alone; recorded as the bundle’s secondary. **Built** (`a0666bf0`): `read` 1,261 → 729 on `linux-v6.12`, two per control file. **Secondary in exp-198** (2026-09-30): `default-tree` +0.20% [−1.43%, +3.27%] on `linux-v6.12`, below the cell’s resolution as the −0.5% to −1% prediction allowed; the `read` cut is load-independent and ships with H188. |
| H190 | After H171 and H183, `Gitignore::decide` costs about 400 instructions per governing source call and 111M in all on `linux-v6.12`: the literal and extension probes, the tails list, and the basename residual with its pre-checks. A per-source fast path for a name whose hash and byte classes rule out every bucket and candidate at once (the common case: 99.2% of entries match no rule) could halve it. | `default-tree` on `linux-v6.12`, 20 pairs: wall −3% with the interval below zero (predicted −1.5% to −3%, so likely short of the rule alone); secondary consumer instructions −40M or more; placebos `--no-controls` arms and `node-modules-dense`; answers identical under H171’s property test | **Proposed** (`fdu-glh5` under `fdu-faqa`), conditional on H187 landing and a fresh profile naming it at 3% of wall. Portable. **Profiled on the H187 head (2026-09-29, unbuilt):** `.gitignore` matching is about 100M of the consumer’s 182M instructions on `linux-v6.12` (about 25 ms of CPU, 6 ms of wall at four saturated vCPUs); `decide` costs 545 instructions per source call, spread over `Name::new` (8M), the literal and extension probes (10M), the residual candidates’ pre-checks (25M, about nine candidates per call), `holds_literals` for the 7% that pass them (14M) and the tails loop (5M). No single exact cut is worth more than 10M; the one 2× lever, a per-source memo of basename verdicts by name, needs the names stored for exactness, and its predicted −2% on one subject does not pay for that memory and complexity. Left unbuilt. |
| H191 | The tree’s age column (the 0.5.0 plan) needs each row’s newest modification among every entry it counts, of any kind. One post-order pass per report over the index, beside `measure`, by entry id and depth with no paths, is a linear walk of the arena: small beside the filesystem walk of a one-shot report, and within noise beside a retained report’s existing work. Not an optimization; the plan’s goal that the default report get no measurably slower in either regime. | Pre-age `main` against the column, paired on `rustup` (macOS): `default-tree` wall non-inferior at +3%; `index-second-report` and `opened-second-report` component unchanged within noise | **Refuted** (exp-209, 2026-10-09, uncontrolled, load 91 to 127 on 10 cores). A second tree report over a retained `Index` 0.128 → 0.789 ms, +496.23% [+451.68%, +964.74%], and over an opened root 0.252 → 4.92 ms, +1,544.52% [+251.98%, +4,579.65%]: the pass is work per entry on every retained report, and an opened root’s name-keyed child maps scatter it. `default-tree` peak RSS +10.41% [+4.18%, +14.03%] is unattributed: the folded index’s per-slot table is about 85 KB, under 1% of that peak (review C5 on #191). Replaced by H192 wherever every subtree is complete; the pass stays for an index that may hold an unlisted subtree. |
| H192 | Keeping each directory’s newest activity of any kind beside `newest_mtime_ns`, absorbed in O(depth) and rebuilt by the stale-maximum repair `recompute_newest_upward` already runs, lets a tree over a complete index read only the rows it shows, so the age column costs a retained report per-row work and nothing per entry. | Bar set by review A on [#191](https://github.com/jlevy/fdu/pull/191) after exp-209: a retained report’s cost grows with the rows it shows, never with the entries beneath them; `cold-scan-index` and `warm-snapshot-load` within +3% | **Recorded (exp-210, exp-211, exp-212; not a speed decision)**, macOS, uncontrolled. First recorded as accepted; review C3 on #191 noted that the accept rule cannot produce an accept from regressions judged against a bar set after the run, so the three carry exp-196’s fields. exp-210 and exp-211 (a binary built before `10ae731f` existed, without `1b3ac793` and `e25f12e3`): second report over a retained `Index` +5.79% [+2.66%, +7.52%], 7.5 µs; over an opened root +13.70% [+11.68%, +14.69%], 18.5 µs, and +17.79% [+15.06%, +21.38%], 23 µs; `cold-scan-index` and `warm-snapshot-load` wall non-inferior; `default-tree` not resolved. exp-212 (the shipped head `ae90aef4`, each binary tied to its commit): over a retained `Index` +0.21% [−2.36%, +1.61%], over an opened root +11.49% [+8.42%, +14.22%], 17 µs; `cold-scan-index` and `warm-snapshot-load` wall non-inferior; `default-tree` wall +2.33% [−2.99%, +4.64%] not resolved and its peak RSS +4.90% [+0.32%, +9.99%] unattributed; `render-json` wall +4.27% and `render-yaml` +5.98%, about 0.23 µs a machine row from the new fields (`fdu-oiuc`), about half of which H194 removed (exp-213). Linux unmeasured: H193. |
| H193 | Route-equal ages make the folded one-shot tree stat every directory and symlink again (`1b3ac793`, [#191](https://github.com/jlevy/fdu/pull/191)), giving back H185 (exp-197). The cost is one `statx` per directory and per symlink: +7,886 on `node-modules-dense`, +5,180 on `linux-v6.12`, and about +125k on `linux-balanced-1m` (125,001 directories, no symlinks), each priced at exp-197’s rate of about 0.35 µs of wall per call on four vCPUs. Not an optimization: the release gate that measures what the age column costs the default tree on Linux. | Pre-registered 2026-10-09, before any timed sample (review C1 on #191): quiet regime, 20 pairs, the v0.4.0 control against the 0.5.0 candidate. Deciding `default-tree` wall on `node-modules-dense`, predicted +2% to +4% (about 2.8 ms, about 3%); `linux-v6.12` 0 to +2%; `linux-balanced-1m` screen +3.5% to +5.5% (about 44 ms, about 4.5%) with peak RSS +0.75 to +2 MB (8 bytes a directory after review C12, 16 if the allocator rounds each directory up a size class); `strace -c` `statx` up by exactly the counts above on `default-tree`, unchanged on `aggregate-summary`; placebo `aggregate-summary --no-controls` on `node-modules-dense` includes zero; tool cells `pdu --max-depth 2`, `pdu`, and `diskus` on all three subjects, the leads shrinking by the give-back; callgrind instructions for `cold-scan-index`, `warm-snapshot-load`, and `opened-discovery` below +0.5%, +1%, and +1% | **Recorded (exp-217, exp-218, 2026-10-10; not a speed decision)**, Linux, quiet. The give-back is about twice the prediction on the dense tree: `default-tree` on `node-modules-dense` +5.72% [+3.53%, +10.46%] against v0.4.0 at 100 pairs, and +5.63% [+4.07%, +9.27%] against the no-ages arm, so the column is all of it; `linux-v6.12` +0.42% [−1.28%, +2.97%] against the no-ages arm; the screen +10.40% [+4.20%, +11.86%] from a middle slot, where an unresolved A/A cell of the session put one binary about 3% to 5% above the outer slots. `statx` +7,887, +5,181 and +116,391 (predicted +7,886, +5,180, about +125k), `openat`, `getdents64`, and `close` equal to within one, `aggregate-summary` unchanged; the placebo includes zero; callgrind `cold-scan-index` +0.07%, `warm-snapshot-load` +0.30%, `opened-discovery` −0.002%, the column’s own user-space instructions +0.26%; peak RSS +0.2 MiB on the screen. Tool cells, after a container restart: no resolved lead over `pdu --max-depth 2` or diskus on the real trees, with 0.4.0 level with them too, and every lead held on the generated tree. The tree tier sits at 1.21× to 1.26× the floor (`scoreboard-2026-10-10-linux-tree-floor`, screening-grade). Machine-format renders +15% to +18% in component, about 0.14 µs a row; Python’s `modified_at` 1.45 µs a row, 1.4% of a 100,000-row `fdu.report` (`fdu-fy0l`). **Pre-registered** (`fdu-088k`, which gates 0.5.0), before the record above. Not a speed decision: the age column ships regardless, and the cell records its price. If host time is scarce, the minimal set is `default-tree` on `node-modules-dense`, the `strace` counts, the `pdu --max-depth 2` tool cells on both real trees, and the callgrind counts for `cold-scan-index` and `warm-snapshot-load`. If the tool cells move the published standing, the README speed table and `performance-measurements.md` change in the release PR. **Amended (2026-10-10, before any timed sample; the maintainer asked whether the tree can tally sizes with ages at the price of sizes alone):** each `default-tree` cell runs four arms in one interleaved schedule: the v0.4.0 control (`148ef78e`), the age column’s head (`23d11b19`), the shipped head (`0d6011da`), and a measurement-only no-ages arm, the shipped head with `1b3ac793`’s `scan.rs` reversed so the folded tree takes H185’s policy again (`61968412` on a scratch branch; its directory ages are wrong by construction and it never ships). The shipped head against the no-ages arm is the column’s price on one codebase, separated from everything else the stack changed: predicted the same +2% to +4% on `node-modules-dense`, 0 to +2% on `linux-v6.12`, and +3.5% to +5.5% on the screen; the no-ages arm against v0.4.0 is everything else, predicted to include zero; `strace -c` and per-thread instruction counts attribute the price to the walkers’ kernel time, not the fold’s maximum or the rendered cells. **Amended again (2026-10-10, after the first two four-arm cells and before any replicate):** on this host 20 pairs resolve the default tree to about ±8% on `node-modules-dense` and ±5% to ±9% on `linux-v6.12`, too wide to see the predicted 1% to 4%, so the deciding comparisons are replicated in two-arm cells of 100 pairs each, fixed in advance, 3 warmups, quiet: v0.4.0 against the shipped head (H193’s deciding pair) and the no-ages arm against the shipped head (the column’s price), on `node-modules-dense`, and the price again on `linux-v6.12`. Two arms because the harness alternates the order of each ordinal, so in a cell of three or four arms the middle arms never run first or last. The four-arm cells are recorded with the replicates, not replaced by them. |
| H194 | Every machine-format row carries `modified_at` since the age column, and `format_rfc3339_nanos` built each one as a new `String` with a seven-field zero-padded `format!`, which exp-212 put inside the new fields’ 0.23 µs a row in JSON and 0.25 µs in YAML. Writing the thirty RFC 3339 bytes into a fixed stack buffer handed to the sink, with the general spelling kept for a year outside 0 to 9999, removes the allocation and the formatting machinery and leaves the cost of writing the new data itself. Review C7’s remedy on [#191](https://github.com/jlevy/fdu/pull/191) (`fdu-oiuc`). | `render-json` (deciding), `render-jsonl`, and `render-yaml` on `rustup`, paired against the pre-age control `148ef78e` and read against exp-212, whose control binary is the same: the added render component falls. Registered with its record, after the run: `fdu-oiuc` named the remedy and the jobs before the change, but no number, so nothing here is an accept | **Recorded (exp-213, 2026-10-09; not a speed decision)**, macOS, uncontrolled, 12 pairs, `b2968074`. Against the pre-age control, `render-json` wall +1.30% [+0.57%, +1.78%] with component 128.4 → 146.5 ms, `render-jsonl` wall +1.73% [+0.59%, +3.84%] (113.7 → 130.5 ms), and `render-yaml` wall +2.15% [+0.97%, +2.55%] (118.7 → 136.8 ms). Read across runs against exp-212 (+4.27% and +5.98% wall, an added 34.3 and 38.0 ms of component), the buffer removes about half the added render cost, 47% in JSON and 52% in YAML. The residual, 1% to 2% of wall and about 0.12 µs a row, is the new per-row data itself (four fields on every tree node and an instant on every row), accepted as the price of the machine-output timestamps. Python’s eager `datetime` derivation (review C7’s third step) is unmeasured. |
| H195 | The several-roots refactor on [#192](https://github.com/jlevy/fdu/pull/192) adds no per-entry work for one root. Every one-shot and retained read now goes through a per-root `RootRead`, three merges, and a sort comparator that ranks by root (a constant for one root since review C8); the command line and Python enter through `RootsRequest::resolve` and `prepare_roots_report`; `FileRow` gains `root` within its padding (176 bytes, pinned); and machine renderers test `root` on every row. Review C1 on #192 (`fdu-xnp9`). | Pre-registered 2026-10-09, before the timed run: macOS, `rustup` (77,355 entries), uncontrolled host, 12 pairs; control the probe built from `23d11b19`, the age column’s head and #192’s base; candidate the probe at #192’s final head. Wall non-inferior at +3% on every job: `cold-scan-index` (the placebo, since the walk and the index build are untouched), `default-tree`, `aggregate-summary`, `index-second-report`, `opened-second-report`, `content-query`, `render-json`, and `render-yaml`. An interval that crosses +3% on this host is inconclusive rather than a regression, and is rerun quieter. Not a speed decision: several roots ship regardless | **Recorded (exp-214, 2026-10-09; not a speed decision)**, macOS, uncontrolled (load 26 to 34 on 10 cores), 12 pairs, `3f195a2b` against the `23d11b19` probe. Wall non-inferior at +3% on five jobs: `cold-scan-index` −2.25% [−11.46%, +2.73%], `default-tree` −7.18% [−11.59%, −0.12%], `index-second-report` +0.10% [−0.93%, +2.27%], `content-query` −7.86% [−20.62%, −3.06%], and `render-json` −8.38% [−14.07%, +0.76%]; the two intervals below zero are read as host noise, not speedups, since the placebo itself moved by −2%. Both retained reads are flat in component. Unresolved on three: `aggregate-summary` +1.84% [−4.54%, +25.24%] (user CPU +4.44% [+0.68%, +7.95%]), `opened-second-report` −2.08% [−16.49%, +11.30%], and `render-yaml` +7.67% [−10.31%, +24.99%]; those rerun on a quiet host with H193 (`fdu-088k`). An exploratory run before this registration, `d0621141` against the `b2968074` probe, is exp-215: the host was too loaded to resolve anything, and every wall interval spans zero. **Wording corrected** (review D4 on #192): the candidate exp-214 measured did add one per-entry test on one root’s summary tier, the alias watch the A3 fix put inside `SummaryFold`, so the claim held there of every route but that one, the one whose user CPU interval lies above zero. `8eb0e780` moved the watch beside the fold, for several roots only, so one root’s fold is again what it was at `23d11b19` and the claim holds from that commit; the quiet `fdu-088k` rerun measures `aggregate-summary` at a head without it. **Linux rerun registered (2026-10-10, `fdu-088k`, before it ran):** the quiet three-arm cells (v0.4.0, `23d11b19`, `0d6011da`) put `23d11b19`, H195’s control, in the middle slot of every ordinal, and callgrind shows that slot carried a render-yaml difference the two heads’ instruction counts do not have (9.772G against 9.777G), so H195’s three unresolved jobs, `aggregate-summary`, `opened-second-report`, and `render-yaml`, are rerun in two-arm cells, `23d11b19` against `0d6011da`, 40 pairs fixed in advance, quiet, on `node-modules-dense` and `linux-v6.12`, with the registered prediction unchanged (wall non-inferior at +3%). A three-arm A/A cell of one binary under three names (`default-tree` and `render-yaml`, 20 pairs, `node-modules-dense`) sizes the middle slot’s effect for reading every three- and four-arm cell of this session. **Linux rerun recorded (exp-220, 2026-10-10; not a speed decision)**, two-arm, 40 pairs, quiet: `render-yaml` −5.48% and −6.35%, faster at #192’s head; `opened-second-report` +0.16% [−1.63%, +3.71%] and +0.72% [−2.70%, +4.27%], inconclusive; `aggregate-summary` +0.92% [−2.75%, +5.38%] on `linux-v6.12`, and on `node-modules-dense` **slower at #192’s head, with the paired interval above zero (+5.28% [+2.27%, +7.62%]); non-inferiority at +3% is neither shown nor refuted, so it is inconclusive under the registered rule**. That figure depends on the estimator (mean +3.53%, Hodges–Lehmann +3.97%, marginal medians −0.68%) and, by means, on run order (an order effect of about +3.8%, against +1.9% by medians); exp-217’s outer-arm comparison of the shipped head with v0.4.0, +5.45% [+1.99%, +7.20%], corroborates a slower summary. Instructions +0.3% and the traced system calls equal: the cause is unattributed on a guest with no hardware counters (`fdu-4arl`). |
| H196 | A report over several roots runs each root’s plan one after another, so each root pays a plan’s fixed costs before it reads an entry: planning, a walker pool spawned and calibrated from its first worker count, the walk’s drain tail, and a folded index built and freed. Review C2 on [#192](https://github.com/jlevy/fdu/pull/192) put that at a few hundred microseconds a root on macOS, which for `fdu */` over many small directories could rival one walk of their parent. | Registered 2026-10-09, before the run, as an exploratory screen, not a speed decision: macOS, the `cargo-registry-src` store (625 crate directories, 36,526 entries, nothing but directories at its top), uncontrolled host, 12 pairs, one probe at #192’s final head under two configurations: `roots-default-tree` and `roots-summary` over the store as one root (control) and over its 625 children (`--child-roots`, candidate). Predicted: the children cost about 625 × 0.3 ms ≈ 190 ms more wall than the parent. If the added wall exceeds 10% of the parent’s on `roots-default-tree`, one walker pool across roots (`fdu-ich9`) is worth a hypothesis of its own | **Recorded (exp-216, 2026-10-09; not a speed decision)**, macOS, uncontrolled (load 33 to 36 on 10 cores), 12 pairs, `3f195a2b` in both configurations. The cost is about eight times the prediction: `roots-default-tree` 234.5 → 1,719.5 ms, +570% [+507%, +732%], about 2.4 ms a root, with peak RSS 9.1 → 20.8 MB; `roots-summary` 201.2 → 762.4 ms, +313% [+137%, +391%], about 0.9 ms a root. User CPU (+209% and +188%) and minor faults (+993% and +1,098%) grow with the roots, not the entries, pointing at fixed costs paid per root; unattributed. Far past the 10% bar, so one walker pool across roots (`fdu-ich9`) earns a hypothesis. **Linux (exp-221, 2026-10-10; not a speed decision)**, quiet, 20 pairs, a 272-crate copy of this host’s cargo registry store (17,089 entries): `roots-default-tree` 31.8 to 162.3 ms, +425.5% [+383.1%, +479.0%], about 0.48 ms a root; `roots-summary` 27.7 to 139.5 ms, +417.9%, about 0.41 ms a root. About a fifth of macOS’s per-root cost on the tree and half on the summary, and still far past `fdu-ich9`’s 10% bar. |
| H197 | H169’s third phase, aimed at the age column’s price. Since `1b3ac793` the default tree states every directory and symlink once (H193), on top of opening every directory by its absolute path, which makes the kernel resolve every component of the path again for every directory: on `node-modules-dense` 9,440 opens of paths about seven components deep. A walker that lists a directory keeps the listing’s descriptor while the subdirectories it queued wait, and each opens relative to it (`openat(parent, name)`), resolving one component; the descriptor closes when the last of them has opened, and at most a quarter of the soft `RLIMIT_NOFILE` (at most 1,024) are kept at once, past which a subdirectory opens by path as before; any relative open that fails is retried by path, so it never decides an answer. The call count does not change: what it removes is the path walk inside each directory open, on every route the concurrent walk serves (the summary, the folded tree, the full index). The phase’s other half, taking a directory’s attributes from its opened descriptor instead of the parent-side `statx`, swaps one call for another and saves one component lookup (H179’s re-scoping), so it is built only if this half leaves a gap one lookup per directory could close. Not a change to the age definition: directories and symlinks still count. | Registered 2026-10-10, before any timed sample of it, with the maintainer’s question as its bar: can the tree tally sizes with ages at the price of sizes alone? Quiet, two-arm cells of 100 pairs each, fixed in advance (20 pairs resolve about ±8% on this host, H193’s second amendment), each arm paired with one other: H197 against the shipped head (`0d6011da`) and H197 against the no-ages arm (`61968412`, H193’s amendment), the arms being H197 on the shipped head (`4df4e590`, branch `claude/h197-relative-opens`). `default-tree` on `node-modules-dense` (deciding), `linux-v6.12`, and the `linux-balanced-1m` screen. Predicted, at a few tens of nanoseconds a component on four vCPUs: H197 against the shipped head −0.5% to −1.5% on `node-modules-dense` and about −1% on the screen (short of the accept rule’s −3%); so H197 against the no-ages arm +1.5% to +3%, that is, ages still not at the price of sizes alone on this host. `aggregate-summary`, whose walk opens every directory the same way, −0.5% to −1.5%. Answers identical (the folded tree equals the full index and 0.4.0’s sizes on all three subjects); `strace -c` counts identical to the shipped head, every directory open but the root’s relative. | **Accepted on `node-modules-dense` (exp-219, 2026-10-10), not shipped**: two-arm, 100 pairs, quiet. Against the shipped head `default-tree` −3.35% [−6.18%, −0.93%] and `aggregate-summary` −5.06% [−6.10%, −1.76%] on `node-modules-dense`, beyond the prediction; −1.22% and −1.11% on `linux-v6.12`, unresolved; −2.34% [−4.47%, −0.94%] on the screen, under the bar. Against the no-ages arm +4.01% [+1.19%, +6.66%] on the dense tree, +2.52% [−1.64%, +6.02%] on the kernel tree and +1.60% [+0.45%, +2.58%] on the screen, as predicted: relative opens win back part of the column’s price, and ages still cost one metadata call per directory and symlink. Answers identical; 182 scan tests and two new reader tests pass. Accepted on the accept rule’s arithmetic; its complexity judgment (403 lines, three new `unsafe` blocks, held descriptors, and the rename case below) is owed to the review that lands it (`fdu-tzv3`). The kept arm is the control: the change is on `claude/h197-relative-opens`, outside the 0.5.0 stack, and ships only through a reviewed pull request. **Pre-registered** (`fdu-088k`) before any timed sample; a prototype was built and checked for answers before the registration and first timed in exp-219. **Wording corrected** (review A5 on [#194](https://github.com/jlevy/fdu/pull/194)): a relative open that fails is retried by path, so a failure is always the one the absolute open reports, but “it never decides an answer” overstates it. On a tree renamed during the walk a relative open lists the child of the directory whose listing named it, where the absolute path may by then name another directory or none (`d7cbfc71`’s comment on `read_at`). |
| H198 | The 0.5.0 release candidate on Linux: its standing against v0.4.0, and whether one root’s summary on a directory-dense tree is slower than at the age column’s base (`fdu-4arl`). Not an optimization: the release gate the [#202](https://github.com/jlevy/fdu/pull/202) handoff names (items 3 and 4). Since exp-217 to exp-221, the production changes up to the candidate concern report formatting, colors, and the command line’s documentation, and the Linux reader’s changes in that interval are test-only. So the candidate should reproduce exp-217’s `default-tree` give-back, one `statx` per directory and per symlink, and exp-220’s unattributed summary result at the several-roots head: +5.28% [+2.27%, +7.62%] at 40 pairs, inconclusive at H195’s +3% margin. | Registered 2026-10-13, before any timed sample. Quiet regime: each cell starts only after one-second CPU busy stays under 15% and load per core at most 0.25 for ten seconds, and the harness holds CPU busy under 25% around every sample. Every cell has two arms, 3 warmups, and 100 pairs fixed in advance, exploratory stage. Binaries are built and hashed before any timing, and no build, scan, or encoder overlaps a cell. Arms: v0.4.0 (`c041ed1c`), the age column’s base (`23d11b19`), and the candidate, #202’s head `1c42c91f`, whose tree differs from `e6b8850b` in `README.md` alone. **(A) Standing**, v0.4.0 against the candidate, one run per tree with `default-tree` and `aggregate-summary`: `default-tree` +3% to +7% on `node-modules-dense` and −2% to +3% on `linux-v6.12`; `aggregate-summary` 0 to +6% on `node-modules-dense` and −2% to +3% on `linux-v6.12`. Reported as the release’s standing, not a decision. **(B) The deciding cell** (`fdu-4arl`), the age column’s base against the candidate, `aggregate-summary` on `node-modules-dense`, with `default-tree` alongside as a secondary job: predicted +2% to +6%. Decided by H195’s rule on the paired median. An upper bound at most +3% is non-inferior, and `fdu-4arl` closes as not reproduced. A lower bound above +3% is inferior, a summary regression on one root: the tag waits and the maintainer decides. An interval crossing +3% is inconclusive, which that rule does not count as a regression: the tag proceeds and `fdu-4arl` stays open for attribution on a host with hardware counters. Secondary, reported and not deciding: the bootstrap mean, Hodges–Lehmann, and the run-order split of exp-220’s `order.py.txt`; a secondary estimator that classifies differently is stated beside the verdict. **(C) Only if (B) is not non-inferior**: the same cell with the several-roots measured head `0d6011da` against the candidate, which attributes any change to #192 or to the later commits. | **Recorded (exp-222, exp-223, 2026-10-13; not a speed decision)**, quiet, two arms, 100 pairs, no invalid sample. (B) `aggregate-summary` on `node-modules-dense`, the age column’s base against the candidate: −0.22% [−3.50%, +3.89%], inconclusive at +3% by the registered rule. The bootstrap mean, +1.70% [−1.49%, +4.93%], classifies the same way, and the order effect is −0.21%. So the tag proceeds, `fdu-4arl` stays open, and exp-220’s +5.28% does not reproduce. (C) The several-roots head against the candidate: −3.77% [−7.44%, +0.91%], with a +3.59% order effect. (A) Against v0.4.0, `default-tree` is +7.91% [+5.46%, +12.97%] on `node-modules-dense`, above the predicted range but inside exp-217’s interval, and +3.83% [−1.64%, +8.48%] on `linux-v6.12`, above the range and unresolved. `aggregate-summary` is −2.07% [−4.62%, +2.28%] and −2.06% [−4.47%, +1.82%], non-inferior on both trees by the paired median, though the bootstrap mean’s intervals cross +3% on both. Registered 2026-10-13 (`871bc6bd`), before any timed sample |
| H200 | Review A1 on [#239](https://github.com/jlevy/fdu/pull/239): the Lean counter’s identifier flag was maintained for every language, recomputed at every code byte and cleared at every whitespace byte and quote, and every byte in normal state passed a `Language::Lean` test, though only Lean reads the flag. The review measured the command line’s code count at +10.4% [+9.0%, +12.0%] CPU over its base at one worker. Monomorphizing the piece scan on `const LEAN: bool` (`da7644c9`) compiles every Lean site, and every read and write of the flag, out of the other languages’ instance, which is then the base’s loop. | Registered 2026-12-01, before any timed sample: macOS, `cargo-registry-src-clone`, an APFS clone of this host’s cargo registry source taken so no build can change it mid-run (16,921 files, 20,138 entries; 10,383 Rust files, 577 Python, 107 C sources and headers, 15 shell scripts, and no Lean); 16 pairs, 3 warmups; control the probe at #239’s head `d08f3713`, candidate the probe at `2547851d` (the restructure, with A2 to A4’s Lean-only fixes on top). `code-sloc`, primary metric `cpu_ns`, declared here because the host is shared: other agents’ builds keep the load between 15 and 35 on 10 cores, and every timed command takes a shared lock, so the process’s own CPU is the steadier signal. Predicted −7% to −10% CPU, the review’s regression with the metadata scan diluting it. Accept rule otherwise as written. | **Accepted (exp-230, 2026-12-01)**, uncontrolled (load 30 to 87 on 10 cores), 16 pairs: `code-sloc` CPU −3.54% [−5.57%, −2.13%], user −4.21% [−4.92%, −3.93%], half the prediction. H201’s profiling pass found why: the split left `State::clone` out of line, a call per byte, which H202 removes. |
| H201 | [#239](https://github.com/jlevy/fdu/pull/239)’s gate against its base `6f90fac0`, by the maintainer’s bar of 2026-12-01: code analysis may cost more only when it runs, and Lean’s rules cost non-Lean files nothing. With the counter off, the layer’s only change on the path is three more file-type rules (`.lean`, the Lake outputs). | Registered 2026-12-01, before any timed sample; subject, host, pairs, and lock as H200; control the probe at `6f90fac0`, candidate the probe at `2547851d`. Jobs `default-tree` (no analysis), `content-basic` (lines), `text-prose` (words), and `code-sloc`. Predicted non-inferior at +3% on `cpu_ns` and wall for the first three, and on `cpu_ns` for `code-sloc`, whose non-Lean instance is the base’s loop. Not a speed decision: the layer ships regardless. An inconclusive interval is rerun; an inferior one gets one profiling pass, and a remainder that is general counter cost rather than Lean’s is recorded in the PR, as the maintainer’s item 3 allows. | **Recorded (exp-231, exp-233, 2026-12-01; not a speed decision)**, uncontrolled, 16 pairs. At `2547851d` (exp-231, superseded) `code-sloc` was inferior, CPU +5.97% [+4.52%, +6.98%]; a profiling pass taken before that run had found the out-of-line `State::clone` (H202). At the shipped `a36ccf9a` (exp-233): `code-sloc` CPU +0.40% [−2.06%, +1.50%], non-inferior, with user CPU −3.30% [−4.37%, −2.36%]; `text-prose` CPU +1.31% [−2.45%, +1.76%], non-inferior, but wall +9.66% [−4.89%, +24.01%] inconclusive; `content-basic` user CPU +0.00% [−0.58%, +0.30%] and wall non-inferior, but total CPU +6.78% [−1.51%, +14.53%] is inconclusive on system time; `default-tree` CPU −1.46% [−14.85%, +7.87%], user +0.43% [−2.84%, +4.84%], and wall +0.47% [−3.35%, +5.51%], inconclusive. **Corrected** (review B1 on #239): with code analysis off the head executes the same instructions as the base, since the counter and every Lean site are reachable only when code is analyzed, and review B’s callgrind counts on Linux x86-64 agree (lines at one worker +0.004%; no analysis between the base’s two runs). CPU time there was about +2% with those identical instructions, a placement effect, not Lean work. The timing cells stay open: the rerun of all three code-off jobs on `cpu_ns` and wall, with an instruction-count arm, is `fdu-h6c4`. |
| H202 | Found by a profiling pass taken before H201’s recorded gate run began, so not one that run’s result triggered (review B3 on #239): exp-231 started at 00:52:28Z on 2026-12-02, after this fix (`a36ccf9a`, 00:51:40Z) and this registration (`5559d0ac`, 00:52:00Z). The last timed result before the fix was exp-230 (00:45:17Z to 00:48:10Z), which found half H200’s predicted saving. No earlier timed gate attempt is among the committed artifacts, and none was found on the host. What the pass found: the piece scan matches `state.clone()` at every byte. In the base’s single instance the derived clone is inlined; in `2547851d`’s two instances the compiler keeps `State::clone` out of line, a call per byte at 4.75% of the code count’s samples on `cargo-registry-src-clone` (`sample`, 10 s, profiling build), where neither the base’s nor #239’s head’s profile has the symbol. Matching the place (`match *state`, `a36ccf9a`) copies the `Copy` fields the arms bind and clones nothing; the two variants that own a buffer are handled before the match or never reach it. | Registered 2026-12-01, before any timed sample of `a36ccf9a`; subject, host, pairs, lock, and primary metric as H200. Control the probe at `2547851d`, candidate the probe at `a36ccf9a`; `code-sloc`. Predicted −2% to −5% CPU. Accept rule as written. H201’s gate is then rerun with `a36ccf9a` as the candidate, since it is what ships. | **Accepted (exp-232, 2026-12-01)**, uncontrolled (load 24 to 70 on 10 cores), 16 pairs: `code-sloc` CPU −7.18% [−8.02%, −5.26%], user −9.96% [−10.45%, −9.09%], past the prediction; system CPU unchanged. `a36ccf9a`’s profiling build has no `State::clone` symbol. Its own profile was not taken: under load 55 the 40-repeat run outlived the profiler’s wait. |

The ordered pickup — metric, subject, what would falsify, what not to retry — is
[the runbook standing](performance-loop-runbook.md#current-standing-2026-09-18). Quiet
H153 confirmation, H154 Linux replication, and H155 post-H153 profiling are the current
next-up work. Earlier H116–H120 planning is in
[the historical post-H115 queue](../specs/active/plan-2026-09-19-post-h115-remaining-headroom.md).
Linux replication and H111 are recorded in
[the Linux parallel-validation block](../specs/done/plan-2026-09-19-linux-parallel-validation.md).
Linux leftover iteration after that block lives in
[Linux performance iteration](../specs/done/plan-2026-09-20-linux-performance-iteration.md).
Do not take `macos-agenda` beads in 2026-08-23 plan order without reading those.

### Traversal and syscalls

| # | Hypothesis | Predicted effect | Status |
| --- | --- | --- | --- |
| H1 | The walk is serial, so it uses one core while the machine has ten. A bounded parallel producer feeding a single index consumer will cut wall time several-fold. | `wall_ns` down 3–4×, `cpu_ns` roughly flat or slightly up, `cpu_ns/wall_ns` from 1.0 to 4+ | **Confirmed** (exp-001, −50.0%) |
| H2 | `fs::read_dir` opens each directory by absolute path, so the kernel re-resolves every component from the root. Opening relative to a retained dirfd (`openat`) removes repeated prefix resolution. After H26 landed, `open` is the largest remaining cold cost at **33.86%** of self time. | `system_cpu_ns` down, biggest effect on deep trees | **Refuted in both measured forms.** One retained root fd was neutral at 720k (exp-024); a bounded parent-relative frontier changed 1M indexed wall by −0.69% [−1.49%, +0.49%] and regressed RSS/faults (exp-038). |
| H3 | One `fstatat` per entry (20.08% of post-adaptive self time) is the floor for a portable walker, but macOS `getattrlistbulk` batches enumeration and complete stat-tier metadata per directory. | `system_cpu_ns` down substantially | **Confirmed on macOS** (exp-022): 720k cold-index wall −30.13%, producer wall −41.60%, system CPU −46.62%/−61.40%; 60k wall −5.22%/−9.25%. Linux `statx` remains open. |
| H4 | Depth-first traversal order has worse locality than breadth-first for a tree whose directories were written breadth-first. | indexed wall, component, `system_cpu_ns`, `minor_faults` | **Confirmed for breadth-first** (exp-037): depth-first regressed 1M indexed wall 3.57% [2.42%, 5.23%] and component 6.72%, while saving only 1.03% RSS. Breadth-first also preserves progressive shallow coverage. |
| H31 | A latency-bound walk needs more in-flight metadata operations than the six-worker warm-small knee. Calibrating aggregate chunk service time over the first 16k entries should select sixteen workers in the slow state and retain six in the fast state. | slow cold wall down 5–10%; fast wall and resources unchanged | **Confirmed for the portable high-latency path** (exp-015–021): service-time calibration improved 720k cold-index wall 5.31% and producer wall 10.09%. H52 confirms that the same trigger correctly remains at six after bulk metadata removes the per-entry wait. |
| H52 | H26 removed the per-entry metadata wait that made sixteen workers the pre-bulk 720k knee. On the bulk backend, six workers should now match or beat deeper fixed pools while using less CPU and memory, and the H31 service-time trigger should remain inactive. | 6-worker large-tree wall no worse than 8/12/16; CPU, context switches, and RSS lower | **Confirmed** (exp-025): sixteen workers regressed indexed wall 19.19%, producer wall 12.65%, total CPU 107–117%, and RSS about 33%. Eight was neutral in the exploratory curve, and automatic calibration remained at six. |
| H54 | The macOS bulk reader creates and drops one `Vec<Entry>` per directory: 7,350 allocations at 60k and 88,201 at 720k. Retaining the staging vector in each reader and draining it after a successful complete-directory parse should reuse capacity without weakening atomic fallback. | cold/warm `user_cpu_ns` and faults down; at least one primary wall/component down 3%; RSS neutral | **Refuted at 60k** (exp-028): cold-index wall +0.21%, producer +1.32%, warm −0.85%; predicted CPU/fault reductions were absent and producer RSS/faults regressed. Reverted without a 720k run. |
| H55 | A 256 KiB `getattrlistbulk` buffer should reduce repeat calls in wide directories versus H26’s 64 KiB buffer. | cold wall/component and system CPU down at least 3%; warm may compose; account for about 1.1 MiB more capacity across six workers | **Refuted at 60k and 1M** (exp-029/039): the 1M revisit changed indexed wall by +2.22% [−1.62%, +8.19%], with component, RSS, and faults all moving the wrong way. |
| H57 | Breadth-first scheduling and bulk enumeration may have moved the optimal worker depth above the automatic policy on the heterogeneous 1M tree. | indexed wall down at least 3%; CPU/RSS proportional | **Refuted** (exp-036): eight workers gained only 1.30% while CPU rose 33.5%; twelve and sixteen workers regressed wall 2.46% and 10.65%. Automatic/six remains the operating point. |
| H58 | On the portable backend, splitting metadata work from very wide directory reads into small stealable chunks may expose parallelism that directory-level scheduling cannot, as `dua` 2.41.1 does with four-entry jobs. | portable/Linux wall and system CPU down at least 3%; queue wait and RSS bounded | **Queued** (`fdu-r9he`). Profile first; preserve region order/progress and do not add a queue dependency merely to screen it. |
| H71 | Rearranging the Linux enumeration and metadata layer — raw `getdents64`, narrow `statx` masks, or io_uring-batched `statx` — reduces warm wall time, as the macOS bulk reader did. | warm wall down at least 3% against a `getdents64`+`statx` control | **Refuted on the scouting rig** ([Linux first measurements](../research/research-2026-08-13-linux-first-measurements.md)): all masked and raw variants sat within ±1.6% of the control, and io_uring at queue depth 128 cost +327% warm and +78% controlled-cold. Rust’s standard library already issues `statx`+`getdents64`, so there is no enumeration gap to close. Re-test only on real hardware (`fdu-dzs0`). |
| H72 | The transient summary needs no directory or symlink attributes, so `d_type` can skip their `statx` calls entirely. | produced stat calls down by the directory share; warm wall down at least 3% on a directory-heavy tree | **Accepted on a symlink-heavy nominated tree** (exp-153, quiet `/usr` `--no-controls` aggregate −9.01% [−12.52%, −6.30%]; 22% dirs+symlinks; RSS flat). **Rejected on a source tree** (exp-152, quiet reconstructible `linux-v6.12` −1.63% [−3.33%, −0.72%], same class as the earlier −1.4% on 6.4% directories). Engine kept (`f841662c`). Transient measurement needs `--no-controls` on both arms (H107). `one_filesystem` still stats directories. The skip is a no-op where `d_type` is `DT_UNKNOWN`, and the `stats` counter does not see the fallback stat. Unmeasured on macOS. `fdu-i2f3` stays the standing bead. |
| H73 | Sorting each directory’s entries by `d_ino` before statting turns random inode reads into near-sequential ones on ext4 and btrfs. | controlled-cold wall down substantially; warm unchanged | **Unresolved** (`fdu-lf3v`). The scouting rig measured −2.3% cold with an interval crossing zero and +6.8% warm from the sort itself, but its guest-cold reads were host-cached, so the cold claim was untestable there. Needs bare metal, and any implementation must stay behind a cold-suspected trigger. |
| H76 | Linux cold scans are under-parallelized: `diskus` runs three times the core count and the automatic policy’s thresholds were calibrated on APFS. | controlled-cold wall down at least 3% at the swept depth; warm unchanged | **Queued** (`fdu-tk1b`). The scouting rig measured `diskus` 22.8% ahead of the summary plan cold while tying warm. Sweep depth per regime and filesystem rather than inheriting the APFS constants. |
| H77 | Both fdu and dumac pay at least one directory open plus one bulk call across 110,369 directories, and exp-045/046 profiles put about 95% of worker samples there. macOS `searchfs` reads the volume catalog without opening each directory, removing that per-directory work rather than shaving it. | macOS cold and warm wall down substantially at near-million scale, with exact oracle parity | **Speculative, unscreened** (`fdu-9716`). Needs parent-id tree reconstruction, subtree scoping, a permission-semantics audit, non-UTF-8 handling, and probe-and-fallback. Prototype standalone before any production path. |
| H96 | If the slow suffix of a mixed-phase APFS scan benefits from deeper concurrency, a fixed worker count above six should identify a useful hardware bound before any controller is designed. | one of 8, 10, or 16 fixed workers beats 6 on mixed-phase wall by at least 3% | **Refuted** (exp-059): eight workers were 35.55% *slower* than six, and ten and sixteen worse still — the knee is below the performance-core count, not above it. Recorded at the time as `H87-fixed-worker-knee`, before the registry assigned H87 to the `spawn_save` deep clone; renumbered here so no id means two things. |
| H97 | Collecting a bounded worker-policy and backend trace should cost no more than 3% of scan wall time when explicitly enabled, which is what makes the adaptive scheduler observable at all. | scan wall within the +3% non-regression margin with diagnostics on | **Confirmed** on both retained-state plans: transient Summary measured −0.55% [−1.09%, +0.17%] in exp-056; cold FullIndex/default-tree measured −3.48% [−11.88%, +1.43%] in exp-090. Both upper bounds stay inside the margin. Recorded as `H86-observability` before the registry assigned H86 to the structural consumer rewrite; renumbered here. |
| H98 | Revisiting the 16,384-entry service-time decision should detect a late slow phase on APFS without losing more than 3% wall or crossing the pre-registered resource limits. | mixed-phase wall no worse than −3%, every resource gate held | **Refuted** (exp-057): +58.49% [+49.94%, +66.38%], and CPU, system-CPU, RSS, and scheduler-pressure gates all exceeded. Recorded as `H86-repeated-windows`; renumbered here. |
| H99 | Staged expansion gated by useful ready work should correct the late slow-phase sensitivity without the contention cost of jumping straight to 16 workers. | mixed-phase wall no worse than −3% with gates held, beating H98’s immediate jump | **Refuted** (exp-058): +60.73% [+49.80%, +67.33%] — worse than the form it was designed to improve on, and over the CPU, system-CPU, and scheduler-pressure gates. Together with H96 and H98 this closes deeper APFS concurrency as a direction: the knee sits below six workers, not above it. Recorded as `H86-staged-gated`; renumbered here. |

### Index and allocation

| # | Hypothesis | Predicted effect | Status |
| --- | --- | --- | --- |
| H5 | `normalize()` allocates a `Vec<OsString>` per path, and the caller allocates the `PathBuf` it parses. Per entry that is several allocations for information the walker already had. Allocator is 17.6% of baseline self time. | `user_cpu_ns` down, `minor_faults` down | **Confirmed** (exp-004): −9.4% warm revalidate, −17.8% snapshot load. No effect on the cold path, which is syscall-bound. |
| H6 | `merge_upward` walks to the root for every entry, merging a `RollUp` that owns a `BTreeMap<String, ExtTally>`. Extension tallies are merged O(depth) times per file. | `user_cpu_ns` down | **Confirmed via H18** (exp-008): interning the keys to `u32` ids made cold-scan-index 15.7% faster. The per-directory-accumulation half (the registry’s H13) is still open. |
| H7 | Children are `BTreeMap<OsString, EntryId>`; a hash map with a cheap hasher would beat comparison-based lookup at node_modules fan-out. Needs no new dependency: FxHash is ~15 lines. | `user_cpu_ns` down | **Absorbed pending a leftover profile.** Unmeasured on its own. exp-101 compacted detached child topology (−7.7% `default-tree`). Re-screen only if a current-engine profile still shows child-map lookup on the shipped path. |
| H14 | The exclusive reconcile path re-derives child expectations through path joins and root descents that the shared-handle path already reads off entry ids. | warm `user_cpu_ns`, `minor_faults` down | **Confirmed** (exp-007, `92d6212`): first run was underpowered under load-average-17 noise; the quiet 20-trial re-run measured warm-revalidate wall −7.09% [−8.92, −5.76]. |
| H18 | Extension tallies keyed by owned `String` cost ~523k clones and string-keyed descents per 60k scan; interning to `u32` ids makes merges integer work. | cold `user_cpu_ns` down, RSS down | **Confirmed** (exp-008, `bb1529d`): cold-scan-index −15.65% [−32.8, −0.8] even in a noisy run. |
| H32 | The snapshot loader reads the whole image twice — once for CRC, once to parse; folding the digest into the parse removes a full pass. | `warm-snapshot-load` component −15–25% | **Confirmed on its pre-registered signal** (exp-009, `9f4f029`): load component −12.38% [−22.85, −4.71] on the quiet re-run; wall diluted by probe spawn and oracle overhead, per the accept-rule exception above. |
| H17 | Replacing the transient per-directory expectation map with a sorted claim-list (and deferring path joins) removes per-entry allocation on the warm sweep. | warm `user_cpu_ns`, `minor_faults` down | **Refuted at 60k-warm** (exp-010): −0.03% [−1.37, +1.64]. After H14 the map already read straight off entry ids; the residue is noise next to one `fstatat` per entry. |
| H13 | Accumulating consecutive same-parent insert contributions and merging once per run cuts upward merges ~7×. | cold `user_cpu_ns` down | **Refuted after H18** (exp-011): −2.53% [−8.39, +0.23]. Interning had already removed the expensive part of each merge — the two hypotheses competed for the same cost, and interning captured it alone. Re-test if content-tier reducers make roll-ups heavy again. |
| H8 | The observation batch allocates a `PathBuf` per op and then clones it. Moving instead of cloning removes one allocation per entry. | `user_cpu_ns`, `minor_faults` | **Refuted** (exp-003): removing ~120,000 clones per scan changed nothing measurable. The allocator cost is in the producer, not in apply. |
| H51 | The portable producer clones every relative `PathBuf` into its observation even though non-directory entries can transfer ownership; retaining a second path is necessary only for directories added to the frontier. | cold producer `user_cpu_ns`, `minor_faults`, then wall | **Refuted** (exp-016): cold-index wall −0.44% [−5.30%, +1.52%], with CPU also unclear; peak RSS and minor faults instead regressed about 4%. The allocator can reuse the short-lived original buffer, so moving it changes which allocation stays live without reducing measured work. |
| H19–H22 | Pack reusable full-index entries: inline arena storage, one stored name, directory-only roll-ups, and compact identities/revisions. The post-CLI 1M result spends about 631 MiB peak RSS, 44% above `origin/main`. | substantial peak RSS and fault reduction; wall neutral or at least one arm ≥3% faster | **Absorbed into H86** (exp-091–102). Do not run piecemeal; see H111. |
| H59 | A cache-off report might retain only state required by the complete requested view set, as `pdu` discards subtrees below its output depth. | large RSS reduction and wall down at least 3%, with byte-identical output | **Confirmed, topology-sensitive** (exp-040): heterogeneous wall −14.56% [−18.55%, −9.04%], RSS −95.28%, and one stable semantic hash. Exact-final-binary uniform-tree replications retained the CPU/RSS mechanism but measured only 1.8–2.8% wall. |
| H62 | Rich summaries can reduce inside scan workers rather than materializing file paths and sending observation batches through one consumer. | wall/user CPU/channel work down at least 3%; exact summary hash | **Refuted as production code** (exp-041): user CPU fell 36.23% and RSS 34.77%, but wall improved only 1.38%; the independent 720k replication was 1.26%. Reverted after the H63 composition also failed. |
| H63 | A macOS bulk request derived from rich-summary requirements can omit index-only fields and avoid copying names for files. | system/user CPU and wall down at least 3%; strict parser and portable fallback parity | **Refuted in composition with H62** (exp-042): wall changed +1.86% [−1.96%, +4.56%] despite 50.96% lower user CPU and 39.70% lower RSS. Both layers were reverted. |
| H64 | A selected-total projection can gather only the requested size metric for a workload matched to dumac. | beat or match dumac wall with exact fdu path-accounting oracle | **Refuted** (exp-044): the full narrow-reader and in-buffer-folding composition changed wall −1.15% [−2.24%, +0.44%] and did not beat dumac despite halving user CPU; all prototype API and engine code was reverted. |
| H65 | Removing the index consumer may move the reduction-only worker-depth knee above six. | 6/8/10/12/16 curve; wall down at least 3% with bounded CPU/RSS | **Refuted** (exp-043): eight workers’ promising 901k screen did not replicate at 720k (+0.67% wall [−1.56%, +3.99%]); CPU rose 40.66%. Automatic/six remains shared by transient and indexed scans. |
| H66 | An unfiltered cache-off tree-only request can fold file observations into exact directory roll-ups and retain directory topology without file records. | byte-identical tree; wall down at least 3% or decisive RSS reduction without meaningful latency regression at 60k and near-million scale | **Queued** (`fdu-sk7v`). The planner must fall closed for cache, filters, multiple views, watch, or reusable-index requests; compare the Linux arm with dut’s rendered-tree job. |
| H60 | Cold bootstrap workers can build disjoint local subtree arenas and splice them plus one roll-up at region completion, replacing one path operation per entry through the single consumer. | cold-index component/user CPU and channel allocation down; end-to-end wall down at least 3%; RSS bounded | **Absorbed into H86** (exp-091–102). The directory-shaped detached bootstrap is the form that shipped; do not splice a second arena path. |
| H61 | A completed bootstrap can live in a dense immutable base while subsequent changes use a sparse overlay and bounded compaction, avoiding the full mutable-entry overhead on nearly every record. | million-scale RSS down at least 40% plus cold indexed wall down at least 3% or a decisive warm/query win | **Queued after H19–H22** (`fdu-f67r`). Preserve stable identities, exact snapshots, all views, progressive publication, errors, deltas, and watch semantics. |
| H74 | Producers allocate paths and observation batches that the consumer frees, which is the cross-thread pattern glibc `malloc` handles worst. A different global allocator should recover that cost where the scan is not syscall-bound. | transient-summary wall down at least 3%; RSS increase bounded at million scale | **Confirmed for one tier only, and not adopted.** A local mimalloc build on 450k entries measured the aggregate tier at −23.03% [−28.36%, −16.72%], the index tier at +3.66% [−17.62%, +17.53%] (spans zero), and snapshot load at −0.81% [−26.42%, +38.01%] (spans zero). The load result is the interaction to remember: `fdu-91ts` removed roughly four of five per-record allocations structurally first, so the allocator had nothing left to win there — the same competition H13 lost to H18. Peak RSS on the aggregate tier rose 18.1→43.3 MB, +139% on the tier whose whole pitch is low memory. Not adopted: it is a C-building dependency for a one-tier win, unmeasured on macOS, and H85 may capture the same cost without it. |
| H85 | The aggregate tier’s cost is not allocation *volume* but glibc’s cross-thread free path: workers allocate, one consumer frees. Returning drained batch buffers to their producing worker would make each arena allocated and freed on one thread, capturing H74’s win without a dependency or its memory cost. | transient-summary wall down at least 20%, i.e. comparable to mimalloc; peak RSS no worse than today | **Rejected against its 20% bar** (exp-150, quiet). H86 detached arenas did not consume `RetainedState::Summary`; the leftover identity is real. Recycle on `--no-controls` `aggregate-summary` moved quiet reconstructible `linux-v6.12` −4.98% [−5.92%, −4.33%] and incomplete quiet `linux-450k` −11.31% (n=7). Peak RSS flat. That is not mimalloc’s −23%. Do not lower the 20% bar. Do not adopt mimalloc. The 3% keep of the same patch is H147 / exp-151. Unmeasured on macOS. `fdu-h7sw` stays the standing bead. |
| H86 | The remaining consumer cost is the representation, not any one part of it: boxed `BTreeMap` entries, twice-stored names, per-op `PathBuf`s, per-entry ancestor merges, and the channel are one decision wearing seven hypothesis numbers (S1–S4, H19–H22, H60, `fdu-2ubt`). An oracle-checked spike (`explorations/benchmarks/spikes/arena_spike.rs`) holding worker-local arena entries, one name arena, per-directory tallies, and a single bottom-up roll-up runs the 450k Linux tree in ~199 ms / ≤23 MiB where the tree view spends ~849 ms / ~279 MiB, so the composite — measured as **one structural experiment**, exp-022 precedent — has a measured ceiling rather than an argued one. Intermediate forms pay conversion costs the end state deletes, which is why the pieces must not be gated separately. | cold-scan-index wall down at least 50% and peak RSS down at least 60% on the 450k Linux subject; engine digests byte-identical at every worker count via the differential harness | **Landed as a Darwin composite; Linux floor stage rejected.** exp-091–102 implemented the detached bootstrap on the shipped engine (mixed accepts; exp-101 `default-tree` −7.7%). exp-103 on a 4-core virtualized Linux host: relative gates passed (`default-tree` −31.7%, `cold-scan-index` −18.2%) and the floor/RSS gates failed. Floor-anchored targets still stand: index ≤1.4× floor, aggregate ≤1.25× on real subjects, p95/median spread ≤1.5×, RSS ≤3× `arena_spike`. That unfinished stage is H111 / `fdu-xde5`, not a reason to restart the rewrite. See [the structural-headroom review](../research/research-2026-08-15-consumer-structural-headroom.md). |
| H87 | `spawn_save` deep-clones the entire index synchronously before its thread spawns, so the clone sits on the render path of every cache-writing run — the first-run default shape, not only the changed-warm path. Measured: `--cache off` 860 ms vs `--cache refresh` 1,341 ms on the 450k Linux subject. Sharing the index with the writer (Arc, or serialize-before-return) removes it. | cache-writing end-to-end wall down at least 10% on the 450k subject; `--cache off` unchanged | **Confirmed on Linux, at its predicted size** (exp-063): the new `cold-open-save` job measured wall −10.50% [−21.96%, −8.11%], component −17.26%, and peak RSS −35.26% [−38.16%, −33.08%] — the second copy of the index disappearing. `cold-scan-index`, which writes no cache, was the placebo and did not move. **Validated on macOS/APFS** (`fdu-m4r6`): a cross-branch paired A/B over a 494,031-entry tree measured the cache-writing CLI path −174 ms (−4.3%), 95% CI [−418, −60], user-CPU −254 ms, on an uncontrolled host — conservative, since host noise widens rather than narrows that interval. |
| H88 | Snapshot CRC-32C is computed one byte at a time through a lookup table over a ~28.7 MB image on both save and load; slicing-by-8 needs no unsafe and hardware CRC32C (SSE 4.2 / ARMv8) is a follow-up behind runtime detection. | `warm-snapshot-load` and `cold-snapshot-save` component down at least 3% | **Confirmed on the pre-registered signal, on Linux** (exp-061): save component −12.20% [−36.02%, −0.10%], load component −2.02% [−7.00%, −0.34%], both walls improved with intervals below zero; accepted for ~55 dependency-free lines under the exp-009 exception. The digest is bit-identical by construction, but the speed claim is Linux evidence: the macOS A/B recorded on `fdu-m4r6` exercised this change inside H87’s confirmed interval, with no separate component measurement yet; the hardware-CRC32C follow-up (ARMv8 first, so a macOS agent’s item) is `fdu-6kyn`. |
| H89 | `derive_ext` allocates a `Vec` per file, validates it with `String::from_utf8`, and `intern_ext` resolves it by string comparison — per file, for an id that directory-listing extension runs make nearly constant. A one-slot `(bytes, ExtId)` memo beside the parent memo removes the allocation, the UTF-8 pass, and most lookups. | cold-scan-index `user_cpu_ns` down and wall down at least 3%, alone or folded into H86 | **Refuted on Linux** (exp-060): wall +1.59% [−1.62%, +6.08%] and user CPU regressed +1.42% [+0.39%, +3.98%] — the memo’s own extraction and compare cost what derive-and-intern saved, the H51/H62 shape on a new site. The reasoning is glibc-specific, so the refutation is Linux-scoped; `fdu-m4r6` notes the optional libmalloc re-screen. The headroom accrues to H86, where arena entries intern from batch context. |
| H90 | `apply_baseline` clones each batch’s effective ops — `PathBuf`s included — into the journal, then `establish_baseline` clears it: one cloned-and-freed path per entry per cold scan. exp-003 refuted the invasive twin-loop form on macOS at 60k before the consumer was the bottleneck; the residue is a one-flag change. | cold-scan-index `minor_faults` and `user_cpu_ns` down; wall likely under the bar alone, expected to ride with H86 | **Confirmed beyond its own prediction, on Linux** (exp-062): cold wall −5.06% [−6.03%, −3.54%] on the confirming re-run (−4.62% first), user CPU −6%; the first run’s RSS and warm alarms did not reproduce, and the reproducing context-switch increase costs no wall or CPU. exp-003’s macOS refutation was of a twin-loop form on a pre-consumer-bottleneck build; a parameter on the shared loop measures differently three campaigns later. **macOS re-screen** (`fdu-m4r6`): a tie on an uncontrolled host — median −11 ms, 95% CI [−159, +133], user-CPU −53 ms — the consumer-side saving sits below the kernel-bound noise floor there; direction right, not a regression. A quiet macOS number is still missing if this claim is ever load-bearing on Darwin; H86 has since changed the consumer, so a re-screen must use the current engine, not the 2026-08 binary. |
| H91 | The observation channel is unbounded `std::sync::mpsc` while producers outrun the consumer ~4× on Linux, so queued batches are an unmeasured store at exactly the moment RSS peaks; a bounded channel caps it. Measure occupancy first. | peak RSS down on 450k+ trees with wall unchanged; superseded if H86 removes the channel | **Measure occupancy first** (`fdu-0pzh`). H86 changed the cold path; do not bind the channel until a current-engine occupancy trace says the queue is still the RSS peak. This id was also used by exp-077 (accepted) for a different claim; that artifact does not settle this one. |
| H92 | Snapshot load re-derives what save discarded — roll-ups re-merged per record, extensions re-interned — though both are deterministic functions of the tree the snapshot pins. Persisting them converts load from re-derivation to adoption. | `warm-snapshot-load` component down several-fold on the 450k subject | **Queued** (`fdu-yr23`); composes with H78 (`fdu-pdra`) and H35 per-block checksums. |
| H93 | The release profile already takes fat LTO and one codegen unit; profile-guided optimization on the branchy consumer code typically returns another 5–15% with no source change. | cold-scan-index and warm-revalidate wall down at least 3% under the loop; adopt into release builds only if the interval clears | **Screened as H148 / exp-154.** Do not mint another meaning for this id. Linux quiet accept on both named jobs; `[profile.release]` unchanged. `fdu-pdne` stays open for release-pipeline adoption. |
| H78 | H10’s remaining half: once load stops rebuilding the tree per record, the residue is parse-and-allocate. A format whose on-disk layout is usable directly, with roll-ups persisted rather than recomputed, makes warm open bound by the reconcile walk instead of the load. | `warm-snapshot-load` component down several-fold; warm open below cold-scan wall on Linux | **Queued after `fdu-91ts`** (`fdu-pdra`). Preserve exact snapshot semantics, a completeness boundary in the format version, endianness and alignment discipline, and allocation that is never sized from untrusted counts. |

### Content analysis

| # | Hypothesis | Predicted effect | Status |
| --- | --- | --- | --- |
| H79 | The basic analyzer always starts a scoped worker pool, even for a few hundred files. On the immutable 233-file self-host corpus, thread bootstrap and synchronization account for more profile samples than allocation. Running auto-selected workloads of at most 512 files and 8 MiB inline should remove that fixed cost without changing large-tree parallelism or an explicit worker request. | Self-host `content-basic` wall and component down at least 3%; CPU, RSS, and semantic digest no worse; large-tree automatic and explicit parallel paths unchanged | **Refuted** (exp-047): inline analysis regressed self-host wall 66.34% and the content component 92.93%; serial reads saved aggregate CPU but discarded useful I/O parallelism. Reverted. |
| H80 | `BasicAccumulator::push_text` is the largest named analyzer cost in the frozen SLOC profile because it computes prose-only word, paragraph, and logical-word statistics for code files and discards them afterward. Selecting its prose collectors from the already-known content family should remove that work without changing admission or line semantics. | Immutable self-host `code-sloc` wall and component down at least 3%; CPU and semantic digest no worse; `content-basic`, cache-hit, golden, and unit semantics unchanged | **Refuted** (exp-048): the 12-pair `code-sloc` wall interval crossed zero and the median failed the 3% bar; cache-hit and basic jobs were neutral. Reverted. |
| H81 | `markdown-prose-v1` knows the admitted file size before reading but grows its retained parser buffer from zero. Reserving the bounded file size once should remove repeated growth and copying from the Markdown path. | Generated `markdown-prose` wall and component down at least 3% with both intervals below zero; peak RSS, document-cache-hit, semantic digest, goldens, and self-host behavior no worse | **Refuted** (exp-049): Markdown wall moved −3.55%, but its paired interval [−14.49%, +7.45%] crossed zero; cache-hit behavior was neutral. Most files already fit one 64 KiB read, so the hint removed too little work. Reverted. |
| H82 | `BasicAccumulator::push()` allocates and copies every read chunk into a temporary vector even when no split UTF-8 sequence is pending. Decoding ordinary complete chunks in place should remove one allocation and one full byte copy per read while retaining the carry path for boundary splits. | Generated `text-prose` and `markdown-prose` wall and component down at least 3% with intervals below zero on the primary Markdown job; peak RSS, cache-hit, semantic digests, chunk-boundary tests, goldens, and self-host behavior no worse | **Confirmed** (exp-050, `2fef9bf`): the 32-pair Markdown run improved wall 12.04% [−16.46%, −8.38%], component 13.67%, user CPU 12.24%, and peak RSS 9.12%. Plain text, self-host wall, and cache hits were neutral; all semantic oracles passed. |
| H94 | `ContentIndex::merge_ancestors` walks every ancestor of every file and does an independent `BTreeMap<PathBuf, ContentRollUp>` descent at each level, so a warm content open pays O(depth × log n) `compare_components` calls per file plus one `to_path_buf()` per ancestor per file even when the roll-up already exists. The map is only ever point-queried, so its ordering is unobservable and it can be a `HashMap`. | `content-cache-hit` wall and component down at least 3% with both intervals below zero; RSS no worse; content digest and rendered views identical | **Confirmed, well past its prediction** (`fdu-cq7t`): wall −25.42% [−26.51%, −24.46%] and component −27.13% [−29.00%, −26.24%] over 24 pairs on a 15,977-file tree; RSS +0.5%, neutral. Instructions −34.53%, and `merge_ancestors` inclusive 43.73% → 14.07% of profile (−78.9% absolute). The `--depth 12` multi-view JSON render is byte-identical, so intermediate roll-ups are verified and not only the root total. **Re-measured against main 44 commits later** (exp-065): reproduces on its own regenerated subject and transfers to a dense real tree at −25.78% [−26.74%, −24.52%] warm. The cold `content-basic` figure recorded alongside it (−13.40%) does not transfer — −2.38% on a dense tree — because that subject is depth 16 and 22.6× sparse. |
| H95 | Both tiers of the type cascade are `GENERATED_RULES.iter().filter(..).max_by_key(..)`, and `max_by_key` never short-circuits, so every file pays all 65 rules and 167 extension strings. Classification also runs twice per warm file: once to build each candidate, once again in `apply_analysis`’s staleness guard. Two `LazyLock` hash tables make both call sites cheap without touching the public candidate contract. | `content-cache-hit` wall and component down at least 3% with both intervals below zero; RSS no worse; classification byte-identical against the scan over every declared rule key | **Confirmed on the warm path; its cold-transfer prediction refuted** (`fdu-9dcj`): warm wall −5.08% [−6.39%, −3.60%] and component −5.44% [−7.27%, −4.11%] over 40 pairs against the post-H94 base; `classify_path_with_prefix` −41.4% absolute. The predicted transfer to the analysis path did not survive: `content-basic` read −4.20% [−6.10%, −0.06%] at 24 pairs and −2.34% [−5.05%, −0.64%] at 40, direction right but below the bar once settled — a worked example of why a 24-pair reading is not a result. exp-065 makes the same point from the other side: the cold-path figure H95 was denied is subject-shaped too, reading −2.38% on a dense tree where the generated one gave −13.56%. |
| H102 | `ContentIndex::files` is a `BTreeMap<PathBuf, _>`, and `PathBuf` orders component by component, re-parsing both sides at every node of every descent: on a 52k-file warm content open, `compare_components` and `Components::next` were a third of the profile. Ordering the same map by the path’s bytes makes each comparison one `memcmp`, keeps the order deterministic for the sidecar, and keeps subtree invalidation a contiguous prefix range. | `content-cache-hit` wall down at least 15% on a dense real checkout; content digest unchanged; cold content jobs unchanged | **Confirmed, larger than predicted** (exp-069): `content-cache-hit` −31.00% [−31.43%, −27.80%] on the metabrowser clone, `code-sloc-cache-hit` and `document-cache-hit` −30%, cold jobs unchanged, RSS flat, digest identical; `content-query` −67.25% unpredicted, the same comparisons on the metrics views’ per-file lookup. Next increment named by exp-069: `Path::hash` and SipHash on the roll-up `HashMap` and on the candidate map the sidecar loader builds (`content_cache.rs`), 8% of its warm profile between them. The roll-up half was **taken and refuted as H103** (exp-104); the loader half is untested and, at two full-path hashes per file against one per ancestor per file, is expected to be smaller. The Windows separator fixes that followed were re-measured against this result (exp-070): the warm job is unaffected, so the figure above describes what ships. |
| H103 | `ContentIndex::rollups` is a `HashMap<PathBuf, _>` under `RandomState`, so every ancestor of every file pays `Path`’s component-walking `Hash` — one `Hasher::write` per component after re-parsing the path — and then SipHash-1-3, whose collision resistance buys nothing for a point-queried map keyed by the user’s own paths. Keying it by the byte-ordered `PathKey` exp-069 already built and hashing with an FxHash-style mixer makes each lookup one `write` over a slice. | `content-cache-hit` wall down at least 3% with the interval below zero on a dense real checkout; digest unchanged; RSS no worse | **Refuted — mechanism confirmed, effect absent** (exp-104): instructions fell 1.69% on a 102k-entry kernel checkout and 3.18% on a 3k-entry one, digests byte-identical, but wall was **+0.05% [−0.82%, +0.86%]** over 40 interleaved pairs and component and RSS were flat. A tight interval centred on zero, not an underpowered reading. Two things transfer. In the regime measured (virtualized 4-core Linux, warm-steady; unmeasured on Apple Silicon and bare metal) the warm content open is **not instruction-bound**: 219M instructions off a 12.9B run moved neither wall nor CPU, plausibly because what it removed was high-IPC and what remains is memory-stalled (no IPC was recorded), so a later hypothesis on this tier whose mechanism is “fewer instructions” should be screened against this result rather than against the 3% bar. And the saving’s share is **subject-shaped**: about 2,000 instructions per entry on both subjects, against everything else costing about 2× per entry on the kernel checkout, so the share fell from 3.18% to 1.69% and a screening subject overstates it about 2×; the subjects differ in shape as well as size, and what makes up the doubling was not profiled. That points the tier’s remaining cost at layout and allocation, which is what H78/H83 and `fdu-jxhk` already say. |

### Warm start

| # | Hypothesis | Predicted effect | Status |
| --- | --- | --- | --- |
| H9 | Warm revalidation is currently *slower* than a cold scan. Reconciliation does a full walk plus expectation lookups plus a snapshot load, so the cache costs more than it saves. | `warm-revalidate` wall below `cold-scan-index` wall | **Closed on Linux for opened/cached serving; does not apply to `fdu PATH`.** H75 made a verified warm open faster than a cold scan on Linux. The default one-shot is a different job: a metadata snapshot cannot cheapen a full walk, so `--cache auto` may skip the load (H108). Re-measure the *opened* warm path on quiet macOS before claiming H9 there; do not treat a second CLI one-shot that stays `cold scan` as a regression. |
| H12 | After H14 elided exclusive no-op applies and H26/H53 batched metadata, workers can compare bounded directory waves against one immutable baseline and send only changes through the delta contract. This revisits exp-002 without its single-consumer funnel. | 60k warm wall down at least 15% with its interval below zero; reconciliation component down at least 25%; exact parity and RSS increase no greater than 10% | **Confirmed** (exp-030): four-worker waves improve warm wall 30.25% at 60k and 59.53% at 720k; reconciliation component falls 50.31%/72.55%, 60k RSS rises 3.29%, and large RSS improves 0.99%. Shared/scoped/one-worker paths retain serial arbitration. |
| H56 | exp-030’s post-profile attributes about 13% of 60k warm samples to scoped thread startup/waiting. Quadrupling the directory wave should amortize that residue while keeping both deferred changes and progressive publication bounded. | 60k warm wall or component down at least 3% with its interval below zero; RSS increase no greater than 5%; exact parity | **Refuted at 60k** (exp-031): 4,096-directory waves changed warm wall +1.64% [−3.88%, +10.07%] and component +13.24%; CPU/context-switch signals were unclear. Reverted without a 720k run. |
| H10 | Snapshot load is ~320 ms of the warm start. A format whose on-disk layout can be used without rebuilding the tree would make the warm path open-latency-bound instead of parse-bound. | `warm-snapshot-load` wall down | **Largely addressed without a format change** (exp-005, then `fdu-91ts`): the loader was rediscovering, per record, a parent it already held. Inserting beneath the known `EntryId` measured Linux load −51.9% [−53.2%, −51.0%]. What is left for H78 is the parse-and-allocate residue, now a much smaller share. |
| H11 | `revalidate` builds a `BTreeSet<OsString>` of seen names per directory, cloning every name. Comparing against the index’s existing sorted children directly would remove that. | `user_cpu_ns` down on warm jobs | **Not a target, resolved without measuring.** The clone is real, but `scan::revalidate` has no production call site: `open` uses `reconcile`, and even the probe’s `revalidate` job calls `reconcile`. It is a public observation-only reference API exercised only by this crate’s tests, so the change would speed up nothing a user runs — and it is the one function whose clarity matters more than its speed, because its job is to be the obviously-correct reference the parallel paths are checked against. Re-open only if it acquires a caller. |
| H53 | Full reconciliation still uses portable enumeration plus one `fstatat` per entry even though H26’s audited macOS reader returns the same complete stat-tier contract in bulk. Reusing it per directory should remove the warm profile’s 29.25% `fstatat` and 6.76% `getdirentries64` costs while preserving complete-directory fallback. | `warm-revalidate` wall and component down at least 3%; `system_cpu_ns` down; oracle parity at 60k and, if scale-sensitive, 720k | **Confirmed on macOS** (exp-026): warm wall −18.97% at 60k and −34.39% at 720k; large component −39.05%, CPU −44.06%, system CPU −53.97%, RSS neutral. Direct, shared, and scoped reconciliation reuse the existing reader. |
| H75 | H9’s inversion persists on Linux, where no bulk reader hides it: snapshot load rebuilds every record through the full apply path, reconciliation re-stats every entry, and a quiet warm open still deep-clones the index and rewrites a byte-equivalent snapshot. Removing the load and save bookends should make warm open beat a cold scan. | verified warm open below cold-scan wall on Linux; warm RSS no higher than cold | **Confirmed and closed.** Both bookends are gone. `fdu-maxn` removed the byte-identical rewrite and the clone it required (−20.6% [−21.2%, −16.6%], RSS 411→195 MB); `fdu-91ts` removed the per-record path rediscovery in the loader (load −51.9% [−53.2%, −51.0%], warm open −41.9% [−43.3%, −40.6%]). At 450,463 entries a warm open now runs **762 ms against a 984 ms cold scan — 22.6% faster, with lower RSS** (191 vs 278 MB), where it began this campaign 69% slower. The cold path is untouched: +0.8% [−2.6%, +4.3%]. `fdu-niuz` still owns the clone on the *changed* path, which no longer sits on the quiet warm run. |
| H83 | The content sidecar rebuilds per-record state on load exactly as the metadata snapshot does, so warm content runs are bound by restoring precomputed metrics rather than by analysis. | `--cache only` content load component down several-fold; warm content wall below the profile-independent floor | **Open; apply/install scoped down.** Sidecar load was about 25 µs/file against 3 µs for a metadata record (`fdu-78q6`). H102 took the file-map order (−31% warm). Path::hash / SipHash was **refuted as H103** (exp-104). H112 (exp-109) split restore: apply 63% (whole-loop timer: apply wrapped the whole restore loop), candidates 25%, parse 8.5%. Parse-speed is a dead end. Phase timers kept. H113 (exp-110) rejected the duplicate completeness walk on wall; H125 took restore-count completeness. H114 (exp-111) rejected the type-id `String` alloc (−0.56%). H115 (exp-112) accepted one bottom-up pass after restore inserts (−9.69%). Engine kept. H116 (exp-114) rejected the candidate-install HashMap cut on wall (+8.70%; user CPU −15.65%). Engine reverted. H120 (exp-117) accepted streaming parse-into-apply (−10.13% RSS). H121 (exp-120) re-profiled: apply 43% (narrower apply-only timer from `e667b739`; HashMap remove and fingerprint outside apply), candidates 48%, parse 7%; no stage ≥50% of restore. H129 (exp-128) accepted restore-without-classify (−13.11% wall). Do not retry H116. First-pass apply shape was rejected as H118. Restore-walk `path_of` was H131. H149 (exp-155, quiet Linux) re-profiled after leftover apply-timer expansion: apply 60–62% of restore (apply timed from `candidates.remove`) is HashMap remove plus fingerprint now in-bucket, not a new mechanism. The three apply shares use three timer definitions and are not a time series. What remains is H78/H92 format, not another apply/install increment. |
| H84 | `ADAPTIVE_SCAN_SLOW_WORK_NS_PER_ENTRY` was placed between APFS regimes of ~18, 22 and 42 µs per entry, but the Linux warm floor is about 1.5 µs, so the adaptive unlock never fires on Linux and an automatic scan stays at its six-worker cap in every regime the threshold was meant to separate. | calibration never crossing the threshold on a Linux warm scan; a `--threads` sweep finding a knee above six | **Confirmed silent; named jobs not a 3% win** (exp-146, uncontrolled). ~2 µs/entry vs 30 µs; expansions 0; outcome held; start 4 / reserve 8. `--threads 8` on default `aggregate-summary` +1.75% [+0.13%, +4.15%] on `linux-v6.12` and **+7.12% [+3.72%, +11.30%] quiet regression on nominated `/usr`** (exp-149); `cold-scan-index` +0.25%. `--no-controls` aggregate is a warm sign (−5.42% quiet on `linux-v6.12`; **−10.06% quiet on nominated `/usr`**, exp-148; −10.45% quiet / −17.51% at 16 on 450k screening) and is not a shipped constant. Adaptive qualification inferior on `minor_faults`. Do not change `PORTABLE` to `measured`. Do not lower the unlock threshold (that would regress the default path). `fdu-tk1b` / `fdu-lf3v` still size the cold scalar on bare metal. |
| S1 | `apply_upsert` resolved every entry’s parent by splitting the path into a component vector and descending from the root, one `BTreeMap` lookup per level, to reach a directory the walker was standing in when it produced the record. A walker reports a directory’s children consecutively, so remembering the previous upsert’s parent answers almost every entry with one path comparison. | cold-scan-index wall down at least 15% | **Confirmed, at a different number than predicted** (exp-051, `fdu-ypk2`). Wall fell 7.35% [−10.42%, −6.12%]; the index-build *component* fell 16.6%, which is what the 15% prediction actually described. Stating a component prediction against a wall-clock accept rule is the mistake to avoid repeating. `normalize` instructions fell 89%, so the memo hits; the remaining gap to the loader’s −51.9% is the producer’s per-entry `PathBuf`, which needs a batch-shaped observation (`fdu-2ubt`). |
| H100 | The default command never reads its snapshot for a metadata query, yet the cold-scan path rewrites it on every run: serialization is deterministic, so an unchanged tree encodes to the bytes already on disk, and the full write, `F_FULLFSYNC` and rename replace a file with itself. Comparing the encoded bytes against the page-cached file before writing removes that cost on the repeated run and cannot go stale, because the bytes are the same bytes. | `default-tree` wall down at least 15% on the 175k subject; `default-tree-first` and `cold-scan-index` unchanged; RSS flat | **Confirmed, smaller than predicted** (exp-067): `default-tree` −10.61% [−14.85%, −6.05%] at 16 trials, the other two jobs unchanged, RSS flat, the snapshot left in place on every candidate trial. The write was about 40 ms of the run, not the 70 ms the render and write share. |
| H101 | The command line renders its report into an 8 KiB buffer and joins the snapshot writer — serialization, `F_FULLFSYNC`, rename, index teardown — before that buffer is flushed, so a default depth-2 tree reaches the terminal only after all of it completes. Flushing before the join moves no work and changes no bytes; it changes when the user sees them. | time to first stdout byte on the command line down by the join’s duration; total wall unchanged | **Confirmed** (exp-068): first byte −7.54% [−8.55%, −5.18%] on a repeated run and −12.47% [−15.66%, −9.84%] on a first run over 175k entries, total wall unchanged; the report now lands 41–49 ms before exit. Parts 2 and 3 of `fdu-n75m` (teardown off the exit path, the fsync policy) remain, bounded by those 41 ms. |
| H199 | A sidecar per unit ([#241](https://github.com/jlevy/fdu/pull/241)) restores three record sets for a warm `--analyze all`, and each set decodes, checks, and hashes every record’s path again: on 5,060 files, about four more allocations and two more path hashes per file than format 8’s single sidecar, which put the warm `--analyze all` open about 1 to 1.3 µs per file behind it (`FDU_COUNTERS=1`, 15 interleaved runs). One save writes every set from one list of records, so carrying each path’s bytes and slot position from the first set to the later ones by position, decoding and looking up only where the bytes differ, should remove that repeated work. | `all-units-cache-hit` against `dad0703d` on the 5,060-file tree: wall −3% or better with the interval below zero; `content-cache-hit` (one set) unchanged within noise; against base `d08f3713`, the cost left is reading and checksumming three images, 2.2 MiB where format 8 read 1.2 MiB | **Registered** (2026-12-01), built as `bf6e99e4`. |

### Rejected or superseded

Recorded in the ledger with the numbers that killed them.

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
Its [current standing](performance-loop-runbook.md#current-standing-2026-09-18) records
standing best, regime, and subjects;
[Current Pickup](performance-loop-runbook.md#current-pickup-2026-09-30) owns the next-up
order. Evidence qualification is explicit: `PERF_STAGE`, `PERF_HOST_REGIME`,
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
  --variant "candidate=target/release/examples/perf_probe --no-controls" \
  --trials 12 --name exp-NNN-aggregate
```

`make perf-compare` cannot express that: `CONTROL` can carry the flag, but the candidate
variant is fixed to the bare probe, so a Make-driven `aggregate-summary` round measures
the observing plan for the candidate, which is the index before `fdu-1ovb` and the
classifying transient plan after it.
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
