# Correctness Runbook: Warm Against Cold on a Real Tree

A standing manual procedure for the claim that caching changes performance and never
semantics. It builds a tree holding every file kind the platform supports, asks the same
requests cold, warm, and cache-only, and compares the answers—while also proving the
cache actually served.

This complements the
[path-independence harness](../../../tests/path_independence/README.md) rather than
duplicating it. The harness replays a synthetic fixture on every commit; this runs
rarely, by hand, over kinds nobody enumerated when the fixture was written.
For code-structure parser correctness against independent reference compilers across
real repositories, see the sibling
[parser qualification runbook](parser-qualification.md).

Two principles govern it.
[Caching Improves Performance, Never Semantics](../architecture/fdu-design-principles.md#caching-improves-performance-never-semantics)
is the property under test.
[Model Every Key Concept Explicitly, in One Place](../architecture/fdu-design-principles.md#model-every-key-concept-explicitly-in-one-place)
is why the oracle is always a cold answer to the request that was asked, never the
warmer’s.

## The Check That Makes the Rest Worth Running

A warm-against-cold comparison cannot fail usefully on its own.
**A cache that never serves scans cold both times and matches.** This is not
hypothetical: with snapshot serving hard-wired to refuse, the path-independence subset
ran 884 cases with zero failures, because a miss simply scans cold and compares equal.

So every case records the mechanism as well as the answer, read from the report’s
`provenance.source` and `provenance.freshness`, or for content from
`provenance.tiers.content.source`, and the expectation differs by request:

| Request | Second run reports | Why |
| --- | --- | --- |
| Metadata only | `cold_scan` | A metadata walk is cheap, so it re-walks by design. Its proof that the snapshot a `--cache on` run left serves is the `--stale-ok` run, which must exit 0, report `cache_only`, and label the answer `stale`. |
| Analysis, named by `--analyze …` or implied by a content view | content tier `revalidated` | The content sidecar is the expensive tier and is the one that must serve. The report-level `warm_revalidate` only says the entries came from a snapshot. |
| `--stale-ok` | `cache_only` | Serves without verifying, and labels the answer stale. |

Which row a request falls in is read from its cold answer’s `request.analyze`, the
analyzer set the engine enabled, and never from its arguments.
`--view code` names no `--analyze` and still enables code analysis, so a script that
looked for `--analyze` in its own argv would hold that request to the metadata row and
never check that its sidecar serves.

A run whose answers all match but whose mechanism column is wrong has proved nothing.
The first time this procedure ran, every invocation was failing on an unknown flag and
the answer comparison still reported zero mismatches; the mechanism column is what
caught it.

**Every clause of that check has to be reachable**, which is not automatic.
An earlier version guarded the cache-only check with `only_rc == 0`, and the engine
either serves `cache_only` or exits 1—so against a build that never wrote a snapshot,
cache-only exited 1, the check was skipped, and seventeen of the twenty-three cases
printed `ok` against a cache that never served.
Verify each pass by breaking the thing it watches.
Over the refusal-free tree, a wrapper that rewrites `--cache on` to `--cache off` must
make both scripts exit 1. In `warm_cold.py` every case fails: each metadata case reports
`NO-SNAPSHOT`, and each analysis case reports `NOT-WARM(scanned)`, because its `auto`
run scans and then writes a snapshot, which the `--stale-ok` run finds.
`cross_warm.py` holds to serving only pairs whose warmer stored every unit the ask
enables, and each of those reports `NOT-WARM(scanned)`. Over the refusal tree, a wrapper
that answers `--stale-ok` with the cold output relabeled `cache_only` must make every
case report `PARTIAL-STORED` and `--refusals-only` exit 1. A partial answer exits 2, so
a check that trusted a zero exit would have called that stored snapshot `withheld`; the
first version of this pass did.
The two wrappers are `tests/correctness/break_no_snapshot.py` and
`tests/correctness/break_partial_stored.py`: name one as `FDU_BIN`, and the real binary
as `FDU_REAL`. A script exits 1 when any one case fails, so read the table as well as
the status: every case must be caught.
`cross_warm.py` prints the number of `pairs held to serving`, which is how many
`NOT-WARM` rows the first break must produce; `make release-stability` checks all three
counts.

## Running It

Before a release, `make release-stability` runs all three passes and both breaks against
the installed candidate, the refusal pass as `nobody` when it runs as root; see the
release process’s [Stability Pass](release-process.md#stability-pass).
By hand, against a build of the checkout:

```shell
make build
python3 tests/correctness/build_tree.py /tmp/fdu-correctness/tree
FDU_BIN=target/debug/fdu python3 tests/correctness/warm_cold.py --refusals-only /tmp/fdu-correctness/tree
python3 tests/correctness/build_tree.py --without-refusals /tmp/fdu-correctness/served
FDU_BIN=target/debug/fdu python3 tests/correctness/warm_cold.py /tmp/fdu-correctness/served
FDU_BIN=target/debug/fdu python3 tests/correctness/cross_warm.py /tmp/fdu-correctness/served
```

As root, also run the tests that mount real automounts (direct autofs triggers, an
indirect map with keys made and removed on request, and debugfs’s `tracing`) and hold
`volumes` to asking capacity only where the walk listed and the mount table shows the
path mounted, never through an expired trigger or key, and a walk that mounts a trigger
to one row for it. Run them as
[step 3 of the Linux host gate](linux-host-gate.md#3-automount-and-mount-tests-as-root)
does: built as your user, the binary run as root with `--nocapture`, its log outside the
checkout, and a count of `skipped:` that must be 0. Without `--nocapture` a test that
cannot mount returns early and reads as a pass, as every one does in CI, which runs
unprivileged.

**The serving proof needs a tree without refusals.** An unreadable file or unlistable
directory makes every answer partial for an unprivileged user, and a partial scan never
writes the entry tier: a snapshot missing an entry would be served as the tree’s totals
on the next run. So over the full tree the check is the refusal path: every answer is
partial, warm matches cold, and cache-only finds nothing stored (`withheld`).
`--refusals-only` asserts exactly that: a case is withheld only when cache-only exits 1
with nothing on stdout, any answer it does print is compared with cold, and a case that
comes back complete fails, which is what a run whose refusals were not effective looks
like. The same kinds without their refusal bits are complete, so the second run must
serve every case and fails any case that comes back partial.
Every report’s `age_ns` is checked against its own `age_reference_ns` and `time_ns`, on
list rows and on tree nodes at every depth, because ages move with the reference instant
and are not comparable across runs, and the reference instant must fall within the
invocation that produced the report.
A tree node that counts no entry, or whose subtree was not listed in full, must have a
null age.
`age_reference_at`, the same instant rendered, is set aside with it; each row’s
`time_at` is compared like any other field.
An age band’s edges as instants (`since_ns`, `before_ns`, `since_at`, `before_at`) and a
volume’s `available_bytes` and `observed_at` are set aside too, since each is read at
the run rather than from the tree; a band’s tallies and a volume’s capacity and counted
bytes are compared.

Keep the socket path short.
A Unix socket path is limited to about 104 bytes on macOS, so a tree under a long
scratch path reports `socket` absent.

`build_tree.py` prints which kinds it managed to create.
A kind the platform refuses is reported absent rather than skipped silently, because a
run that quietly built fewer kinds looks exactly like a run that passed.
It removes and rebuilds the target directory, chmod-ing its way past the 0o000 entry
first: re-running into an existing tree made every `link`, `symlink`, `mkfifo` and
`mknod` raise `FileExistsError`, which is an `OSError`, so a second run reported six
kinds as “platform refused” and printed a truthful-looking eleven of seventeen.

**No single run can honestly report every kind, and the script says which one you are
in.** Device nodes need `CAP_MKNOD`, so they need root; mode bits are ignored by root,
so as root the unreadable file and unlistable directory exercise nothing and
`permission-denied-effective` reports absent.
Build the tree as root for the device nodes, then run the comparison as an unprivileged
user for the refusal paths.

## When It Runs

Before tagging a release, and after any change to cache identity, serving, or
reconciliation. On a pull request, the [Linux host gate](linux-host-gate.md) runs it
through the stability pass, refusal pass included, on a real machine.
It is not on a timer and not in `make check`: it needs a built binary, a constructed
tree, privilege on both sides of the root boundary, and minutes rather than seconds.
Record each run per *Recording a Result* below, so that “when did anyone last actually
check this” has an answer.

## What the Tree Holds

Regular files across sizes including empty; a sparse file, where apparent size and
allocated blocks must disagree; hard links, both within one directory and split across
two, so attribution can be wrong in two distinguishable ways; symlinks that are
relative, absolute, to a directory, dangling, self-cyclic and mutually cyclic; FIFOs,
Unix sockets, and character and block device nodes; setuid, setgid and sticky bits; an
unreadable file and an unlistable directory; names carrying spaces, quotes, brackets,
braces, backslashes, colons, commas, tabs, newlines, leading dashes, flag-like prefixes,
non-ASCII and emoji, and a name that is not valid UTF-8 at all; case-colliding names,
which stay distinct here and collapse on a case-insensitive filesystem; a forty-level
chain, a two-hundred-character component, a five-hundred-entry directory, and an empty
one; and nested `.gitignore` files with both an ignored file and an ignored directory.

Two notes on what a run can and cannot establish:

- **Permission denial needs a non-root user.** Root ignores the mode bits, so the
  unreadable file and unlistable directory only exercise the refusal path when the run
  drops privileges.
- **Hard links need a decided policy first.** `fdu-579b` is still open, so “the same
  before and after” is not yet the right oracle for them: both answers could be
  consistently wrong. Pin the attribution rule, then test against it.

## The Cross-Warm Matrix

`cross_warm.py` asks one request after warming with a different one.
This is the shape that produced `fdu-gija`: `--analyze lines` after `--analyze all` once
reported metrics nobody requested and moved `document_words`, and `--analyze lines`
after `--analyze code` read an `Unsupported` record whose line counts had been discarded
at store time. Both passed their own tests, because those tests asserted cache hits
rather than answers.

It compares the full report body and `analysis.analyze` against a cold answer to the
request that was asked, and when the warmer stored every analyzer unit the ask names it
requires the ask’s content tier to report `revalidated`: each unit keeps its own sidecar
(`fdu-mla0`), so a wider warmer serves a narrower ask, and only a pair whose ask names a
unit the warmer did not run may read files.
The field’s documented meaning is what the report *requested*, so answering with the
warmer’s wider set is itself the defect—a warm `--analyze lines` after `--analyze all`
must report `["lines"]`, never the stored set.

A request’s analyzer set has two sources: what `--analyze` names, and what its content
views imply (`code` implies code, `documents` implies words).
So both sides of the matrix reach analysis both ways, and the set that decides whether a
pair must serve is each side’s own `request.analyze`: the warmer’s from its own report,
the ask’s from its cold answer.
`--analyze lines --view documents` enables lines and words, so it must be served from
the sidecar `--analyze words` or `--view documents` stored, and not from the one
`--analyze lines` stored.
An earlier copy of the script read `--analyze` from argv, and held exactly that pair the
wrong way round: it failed the lines warmer, which correctly read every file again, and
never checked the words warmer.

Check that the oracle discriminates before trusting a green run: the expected
`analysis.analyze` differs per request (`["lines"]`, `["lines","code"]`,
`["lines","code","words"]`), so a build that served the warmer’s set would show.

## Recording a Result

Record the regime, not just the verdict: platform, host (bare metal or virtualized),
filesystem, and cache state decide what a result is evidence about.
A run on one platform is inherited, not proven, on the others—`cfg(target_os = …)` code
in `scan.rs`, `lib.rs`, `platform_tuning.rs` and `counters/process.rs` means a Linux run
validates none of the macOS walk, and `make cross-lint` only proves it compiles.

The macOS half—`~/Library` under TCC, APFS case-insensitivity and cloning, and iCloud
dataless files that a read can materialize—is tracked separately as `fdu-q098`.

### Last Recorded Run

The 0.8.1 stability pass on 2026-12-24 tested commit
`49e64a57c12e572ed531d774304876e55bc1837b` (tree
`029e009679b4cc92f87a0df9247581e2f5ffc4a2`). The verified
`fdu-0.8.1-cp312-abi3-macosx_11_0_arm64.whl` rehearsal wheel reported `fdu 0.8.1`. The
host was a bare-metal Apple Silicon Mac running macOS 26.5.2 on APFS. All runs were
unprivileged and each case used a fresh cache directory.

The refusal tree held 14 kinds and the served tree held 13. Both omitted `chardev`,
`blockdev`, and `non-utf8-name`. There were 30 cases in each tree and 90 cross-warm
pairs.

| Pass | Result |
| --- | --- |
| `--refusals-only`, refusal tree, as an unprivileged user | 30 of 30 cases partial and withheld; 0 answer mismatches, 0 mechanism failures, 0 stale reference instants; exit status 0 |
| `warm_cold.py`, complete tree | 30 of 30 served `cache_only` and labelled `stale`; 0 answer mismatches, 0 mechanism failures, 0 stale reference instants; exit status 0 |
| `cross_warm.py`, complete tree | 90 of 90 pairs matched the cold answer; 0 violations; exit status 0 |

Each pass was checked by breaking it:

- **No snapshot stored.** A wrapper turned `--cache on` into `--cache off`:
  `warm_cold.py` exited 1, 30 of 30 cases caught (21 `NO-SNAPSHOT`, 9 `NOT-WARM`);
  `cross_warm.py` exited 1, 47 of 47 same-analyzer pairs `NOT-WARM`.
- **Partial answer stored.** A wrapper answered `--stale-ok` with the cold output
  relabeled `cache_only`: `warm_cold.py --refusals-only` exited 1, 30 of 30 cases
  `PARTIAL-STORED`.

The
[0.8.1 stability report](../reports/report-2026-12-24-release-0.8.1-stability-pass.md)
records each case (prior macOS release passes:
[0.8.0 report](../reports/report-2026-12-15-release-0.8.0-stability-pass.md),
[earlier 0.8.0 RC report](../reports/report-2026-12-09-release-0.8.0-stability-pass.md),
and
[0.7.0 stability report](../reports/report-2026-12-01-release-0.7.0-stability-pass.md)).

### Previous Run: 0.6.0 Release on Linux

The 0.6.0 release pass tested release commit `4450be7e58b1e87a3d2b0fc8ffc0e8646e5b7a09`
(tree `2d4612556db40fae7fc7cba10f55e42434c5650d`), the merge of
[#213](https://github.com/jlevy/fdu/pull/213), in two runs on one host on 2026-11-12,
both at #213’s head, `bf4981b9976ec0810fdde2a58841b9bb5618fd89`, whose tree the release
commit has. The first was the whole stability pass, unprivileged; the second ran the
candidate and correctness stages again as root, so that the trees held device nodes.
Both candidates were the wheel built from that commit,
`fdu-0.6.0-cp312-abi3-manylinux_2_34_x86_64.whl`, reporting `fdu 0.6.0-dev+gbf4981b99`.
Every pass and both deliberate breaks passed in both runs, with the same counts as the
earlier, untagged candidate’s pass, recorded in the
[2026-11-11 report](../reports/report-2026-11-11-release-0.6.0-stability-pass.md).

**Regime.**

- **Host.** A 4-vCPU Linux x86_64 virtual machine (Firecracker, kernel 6.18.44), not
  bare metal.
- **Filesystem.** ext4, with the trees under a short scratch directory every user can
  reach.
- **Privilege.** The first run was an ordinary user with neither `FDU_TEST_ALLOW_*`
  waiver, so its refusal pass was refused by mode bits for real.
  The second ran as root with `FDU_TEST_ALLOW_NO_PERMISSION_BITS=1` declared, and its
  refusal pass ran as `nobody`.
- **Cache state.** A fresh cache directory for every case.

**Kinds.** Unprivileged, the refusal tree held 15 kinds and the served tree 14, both
lacking the character and block devices only root can make.
As root, the refusal tree held 16 kinds and lacked `permission-denied-effective`, which
root cannot experience, and the served tree held all 16. There were 30 cases and a
cross-warm matrix of 8 warmers by 9 asks.

| Pass | Unprivileged | As root, the refusal pass as `nobody` |
| --- | --- | --- |
| `--refusals-only`, refusal tree | 30 of 30 cases partial and withheld; 0 answer mismatches, 0 mechanism failures, 0 stale reference instants | The same, as `nobody` |
| `warm_cold.py`, complete tree | 30 of 30 served `cache_only` and labelled `stale`; 0 answer mismatches, 0 mechanism failures, 0 stale reference instants | The same |
| `cross_warm.py`, complete tree | 72 of 72 pairs matched the cold answer; 0 violations | The same |

The deliberate breaks confirmed the checks reject incorrect serving, in both runs:

- **No snapshot stored.** A wrapper turned `--cache on` into `--cache off`.
  `warm_cold.py` exited 1 and caught all 30 cases: 21 `NO-SNAPSHOT` and 9 `NOT-WARM`.
  `cross_warm.py` exited 1 and caught all 17 same-analyzer pairs as `NOT-WARM`.
- **Partial answer stored.** A wrapper relabeled cold output as `cache_only` for
  `--stale-ok`. All 30 cases reported `PARTIAL-STORED`, and `--refusals-only` exited 1.

Every case of both runs is retained in the
[0.6.0 release stability-pass report](../reports/report-2026-11-12-release-0.6.0-stability-pass.md),
the earlier candidate’s in
[its report](../reports/report-2026-11-11-release-0.6.0-stability-pass.md), and the
0.5.0 run in [its report](../reports/report-2026-10-14-release-0.5.0-stability-pass.md).
`fdu-579b` has not decided hard-link attribution; these checks establish warm/cold
agreement, not that counting policy’s correctness.

### Branch Run: One Report Time on Linux

On 2026-11-09, the change that gave every report one clock and kept each directory’s
newest time on both was checked by hand at its pull request’s build, before release.
The regime was the 0.5.0 release pass’s: a 4-vCPU Firecracker VM, ext4, root, and a
fresh cache per case.
The served tree held all 16 kinds.
`warm_cold.py` served 26 of 26 cases `cache_only`, with 0 answer mismatches, 0 mechanism
failures, and 0 stale reference instants.
`cross_warm.py` held 17 pairs to serving with 0 violations.
The refusal pass and the deliberate breaks were not run.
This sandbox gives even `nobody` read access to a mode-000 file, so no user there can
experience a refusal; the next release’s `make release-stability` runs both.
The [0.6.0 release pass](#previous-run-060-release-on-linux) ran both as an unprivileged
user.

On 2026-11-11, the same pull request’s fixes for its review F were checked the same way,
in the same regime, at a build of `e2f451e7` with four cases added for one report time:
`ages`, a `--kind file --since 1h` window, `--time modified`, and `volumes`.
`warm_cold.py` served 30 of 30 cases `cache_only`, with 0 answer mismatches, 0 mechanism
failures, and 0 stale reference instants, and `cross_warm.py` matched 72 of 72 pairs, 17
of them held to serving, with 0 violations.
The automount test passed as root.
The refusal pass and the breaks were again not run, for the same reason.

On 2026-11-11, the fixes for review G (a walk records a directory it enters across a
device from its listing’s descriptor, capacity is asked only where the counted
filesystem is still mounted, and an unverified root keeps its recorded device) were
checked the same way, in the same regime, at a build of `046597c7`. `warm_cold.py`
served 30 of 30 cases `cache_only`, with 0 answer mismatches, 0 mechanism failures, and
0 stale reference instants, and `cross_warm.py` matched 72 of 72 pairs, 17 of them held
to serving, with 0 violations.
The three automount tests passed as root, among them the one whose automounter mounts a
tmpfs and expires it.
The refusal pass and the breaks were again not run, for the same reason.

On 2026-11-11, the fixes for review H (capacity below a root is gated on the mount
table, a walk records its root’s device and a snapshot keeps it, and a kernel automount
point is read as its listing finds it) were checked the same way, in the same regime, at
a build of `9d74ace1`. `warm_cold.py` served 30 of 30 cases `cache_only`, with 0 answer
mismatches, 0 mechanism failures, and 0 stale reference instants, and `cross_warm.py`
matched 72 of 72 pairs, 17 of them held to serving, with 0 violations.
The seven automount tests passed as root, none skipped: among them an indirect map whose
expired key is removed, a report rooted at an indirect map, and debugfs’s `tracing`. The
refusal pass and the breaks were again not run, for the same reason.

### Previous Run: 0.5.0 Candidate on macOS

On 2026-10-12, against the 0.5.0 preparation tree `67e3ca0f` (commit `d08624879`), all
three passes and both breaks passed on a bare-metal M1 Pro, macOS 26.5.2, APFS, as an
unprivileged user, with 26 cases and 72 cross-warm pairs.
The refusal tree held 14 kinds and the served tree 13: `chardev` and `blockdev` need
root, and APFS refuses a name that is not valid UTF-8. The full record is in the
[0.5.0 candidate stability-pass report](../reports/report-2026-10-12-release-0.5.0-stability-pass.md).
Earlier runs remain in the
[0.4.0 report](../reports/report-2026-10-09-release-0.4.0-stability-pass.md) (macOS) and
the [0.3.0 report](../reports/report-2026-09-30-release-0.3.0-stability-pass.md)
(Linux).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
