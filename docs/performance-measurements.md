# fdu Performance Measurements

This page has the measurements the README’s [Speed](../README.md#speed) section links
to: each run’s engine, date, host, intervals, and memory, what each tool returns, and
throughput figures. The experiment records under
[project/experiments](project/experiments/) hold the raw evidence; the CI-gated
[performance progress report](project/reports/performance-progress.md),
[interactive charts](project/reports/performance-evidence/index.html), and
[experiment ledger](project/reports/report-2026-08-10-fdu-performance-experiments.md)
hold the current 248-experiment record (while
[report-2026-08-20-fdu-performance-evidence.md](project/reports/report-2026-08-20-fdu-performance-evidence.md)
is preserved as the historical snapshot through `exp-223`).

## Release 0.8.1 vs. 0.8.0 (Campaign 3)

Campaign 3 compared the 0.8.1 engine directly against 0.8.0 across 20 interleaved pairs
per job (3 warm-ups, zero invalid samples, warm OS page cache, exact output parity
across 20 CLI shapes).
Default metadata walks stay level while graph extraction, warm snapshots, content
analysis, report rendering, and multi-root scans drop sharply in wall time and peak
memory.

### Linux (4-vCPU x86_64 Firecracker VM, ext4, quiet)

Records:
[exp-249](project/experiments/exp-249-linux-tier-1-against-v0-8-0-on-the-kernel-tree-metadata-and-.md)–[exp-257](project/experiments/exp-257-linux-tier-1-graph-extraction-against-v0-8-0-over-586-crates.md).

| Job | Subject | 0.8.0 | 0.8.1 | Paired Wall Δ [95% CI] | Peak RSS |
| --- | --- | ---: | ---: | ---: | --- |
| Graph extraction | 586 crates (30.8k entries) | 33.87 s | 9.75 s | **−71.7%** [−72.7, −71.0] | 336 → 359 MiB |
| Graph extraction | fdu source (1.6k entries) | 961 ms | 349 ms | **−64.5%** [−65.6, −61.3] | 45 → 87 MiB |
| Tree of 586 roots | 586 crates as separate roots | 180 ms | 47 ms | **−73.6%** [−74.5, −73.1] | — |
| Warm snapshot load | Linux v6.12 (92.5k entries) | 334 ms | 124 ms | **−61.4%** [−63.2, −59.3] | — |
| Warm revalidate | Linux v6.12 | 397 ms | 204 ms | **−51.4%** [−53.2, −48.2] | — |
| Alternating units, cached | Linux v6.12 | 823 ms | 453 ms | **−45.5%** [−47.5, −44.5] | 123 → 92 MiB |
| Code analysis, cached | Linux v6.12 | 441 ms | 257 ms | **−42.0%** [−42.1, −41.3] | 118 → 84 MiB |
| Text and prose, cold | Linux v6.12 | 2,533 ms | 1,624 ms | **−36.3%** [−37.3, −35.4] | 88 → 79 MiB |
| Type-mix row measures | Linux v6.12 | 222 ms | 157 ms | **−28.7%** [−30.2, −26.5] | — |
| Code analysis, cold | Linux v6.12 | 5,886 ms | 4,651 ms | **−22.1%** [−24.6, −19.2] | 88 → 79 MiB |
| `--long` rendering | Linux v6.12 | 476 ms | 377 ms | **−20.4%** [−23.0, −19.4] | 108 → 99 MiB |
| Warm revalidate | 1M generated entries | 2,567 ms | 2,369 ms | **−8.4%** [−9.5, −7.4] | 399 → 192 MiB |
| Default tree | Linux v6.12 | 59.5 ms | 61.0 ms | level: +0.4% [−3.6, +6.0] | — |

Real CLI serialization of the Linux v6.12 tree to a file takes 0.80× of 0.8.0’s wall
time as JSON, 0.84× as JSONL, and 0.83× as YAML (0.82×–0.86× to a pipe; 25 interleaved
pairs, equal output byte count).

### macOS (10-core Apple M1 Pro, exploratory uncontrolled desktop)

Records:
[exp-258](project/experiments/exp-258-macos-tier-1-and-linux-fixes-against-v0-8-0-on-rustup-toolch.md)–[exp-262](project/experiments/exp-262-macos-tier-1-and-linux-fixes-520-crate-roots-against-v0-8-0.md).

| Job | Subject | 0.8.0 | 0.8.1 | Paired Wall Δ [95% CI] | Peak RSS |
| --- | --- | ---: | ---: | ---: | --- |
| Graph extraction | 16.7k crate files | 34.41 s | 7.72 s | **−78.8%** [−80.4, −77.4] | 317 → 425 MiB |
| Graph extraction | fdu source (1.6k entries) | 876 ms | 201 ms | **−76.9%** [−77.2, −76.2] | 48 → 112 MiB |
| Warm snapshot load | frozen crates (32.5k entries) | 163 ms | 65 ms | **−60.1%** [−60.3, −59.6] | 22 → 11 MiB |
| Alternating units, cached | frozen crates | 392 ms | 168 ms | **−57.0%** [−57.6, −54.6] | 67 → 49 MiB |
| Code analysis, cached | frozen crates | 219 ms | 106 ms | **−51.4%** [−51.7, −51.2] | 61 → 48 MiB |
| Tree of 520 roots | 520 crates as separate roots | 303 ms | 162 ms | **−46.2%** [−47.3, −45.5] | 19 → 17 MiB |
| `--paths` rendering | rustup toolchains (78.4k) | 793 ms | 511 ms | **−36.0%** [−39.1, −33.8] | 132 → 125 MiB |
| `--long` rendering | rustup toolchains | 940 ms | 657 ms | **−30.5%** [−32.0, −28.0] | 132 → 124 MiB |
| Type-mix row measures | rustup toolchains | 386 ms | 297 ms | **−21.2%** [−24.6, −18.9] | 53 → 25 MiB |
| Default tree | rustup toolchains | 278 ms | 286 ms | level: +1.7% [−3.9, +5.1] | 13 → 13 MiB |

## How the Runs Are Measured

- **One-shot reports.** Each tool runs its own command once per sample.
  fdu runs its default command, `fdu PATH`, which neither reads nor writes its cache, so
  a repeated run costs the same.
  The one exception is the repeated source-line count, which measures that cache.
- **Warm caches.** The filesystem cache holds the tree before timing starts.
  Each cell discards its first runs as warm-ups.
- **Paired and interleaved.** Each tool’s run alternates with an adjacent fdu run.
  A percentage is the median of those paired differences, with its 95% bootstrap
  interval. +25% means 1.25× as long as fdu.
- **Same answer.** The harness checks every run’s answer and counts any tool whose total
  disagrees with fdu’s as a semantic mismatch; every run here had none.
  Source-line counters recognize different languages, so there the harness requires
  instead that each tool give one answer across all its samples.
- **Different work.** The tools do not return the same thing, so each table names what
  each one returns. fdu’s default tree reads every `.gitignore` in the tree to label
  ignored shares, which no other tool here does; `fdu --no-gitignore PATH` is the
  like-for-like command when that work should be left out.
  [What fdu does that its peers do not](#what-fdu-does-that-its-peers-do-not) counts the
  rest.

## Throughput

### Disk Usage

Each rate divides the generated million-entry tree’s 875,000 regular files, or its
2,986,741,760 allocated bytes, by fdu’s median wall time for its default report.
Both are metadata rates: sizing a file reads none of its contents.

| Platform | fdu build | Median | Files/s | GB/s |
| --- | --- | ---: | ---: | ---: |
| Linux | 0.3.0 ([exp-202](project/experiments/exp-202-linux-the-0-3-0-release-end-to-end-the-default-tree-48-faste.md)) | 0.951 s | 920k | 3.1 |
| macOS | pre-0.2.0 (`a5c0ab46`) | 6.4 s | 137k | 0.47 |

The runs behind each row are under [Linux](#linux) and [macOS](#macos).

### Source-Line Counting

On 2026-09-30, on the Linux host below, the published 0.3.0 wheel
(`fdu-0.3.0-cp312-abi3-manylinux_2_17_x86_64.manylinux2014_x86_64.whl`) was installed
with `uv tool install` and run through its `fdu` command, a Python launcher for the
native extension, so each time includes Python’s startup.
The wheel’s SHA-256 is
`bdb979aac8907b09e1a74729b7f6b9cb81d8cc7c93aa41418f4eec54b2c954d8`, as the release’s
`SHA256SUMS` lists it; the harness documents hash the launcher, not the wheel.
The subject was a copy of the Linux v6.12 source without `.git`, 86,618 files and
1,476,498,481 bytes, measured as the
[SLOC tools survey](project/research/research-2026-09-29-sloc-tools-survey.md#methodology)’s
“ignore rules off” arm: 3 warm-ups and 12 adjacent pairs per peer.

| Tool and run | Median | Files/s | GB/s read | CPU time | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| **fdu** `--analyze=code --cache=off`, first run | **8.20 s** | **10.6k** | **0.18** | 31.0 s | 110 MiB |
| **fdu** `--analyze=code`, repeated with its cache | **0.55 s** | **158k** | — | 0.72 s | 138 MiB |
| scc 4.1.0 | 1.37 s | — | — | 5.3 s | 233 MiB |
| tokei 15.0.0 | 2.17 s | — | — | 8.4 s | 152 MiB |

Against the adjacent fdu run, scc took 83% less time [−84%, −83%] and tokei 73% less
[−74%, −73%] than fdu’s first run, and 154% more [+148%, +158%] and 297% more
[+285%, +311%] than its repeated run.
A repeated run reads no contents when no file has changed: it revalidates each file’s
metadata and serves the counts it cached, so it has no read rate.
scc and tokei have no rates here because they read only the files of the languages they
recognize, 81,820 and 81,894 of the 86,618. fdu counted 26,312,541 code lines in 61,451
files of the languages it recognizes, one file and six lines fewer than the survey’s
engine, which took a Documentation config file for C. The survey measured that earlier
engine at 7.92 s against scc’s 1.24 s, in another session.
The harness documents are in the evidence directory:
[first run](project/research/evidence/sloc-tool-comparison-2026-09-30-0.3.0-no-ignore.json.gz)
and
[repeated](project/research/evidence/sloc-tool-comparison-2026-09-30-0.3.0-cached.json.gz).

## Linux

The host is a 4-vCPU virtual machine (Firecracker, kernel 6.18) on ext4, otherwise
quiet.

### The 0.5.0 Development Build

The historical tables below describe the named releases and hosts; they do not establish
the peer standing of 0.5.0 through 0.8.1, which have not been timed against these
third-party tools. In
[exp-217](project/experiments/exp-217-linux-h193-the-age-column-costs-the-dense-tree-s-default-com.md),
20 pairs per tool on 2026-10-10 after a container restart (guest kernel
`6.18.44-fc-v114`) found no resolved lead over `pdu --max-depth 2` or diskus on either
`node-modules-dense` or the Linux v6.12 source, for the 0.5.0 development build or
0.4.0. The generated million-entry tree retained its leads.
The earlier real-tree lead intervals from exp-202 were not reproduced on that guest
build, so they should not be used as current release claims.

One-root summary performance also remains unresolved on the dense tree.
The quiet two-arm
[exp-220](project/experiments/exp-220-linux-h195-quiet-rerun-one-root-s-summary-5-3-slower-on-the-.md)
measured a paired median change of +5.28% [+2.27%, +7.62%] between the several-roots
head and its base. That interval crosses the registered +3% non-inferiority margin: it
establishes neither non-inferiority nor inferiority at that margin.
The estimated change ranges from about +3.5% to +5.3% across estimators; attribution
remains open. These measurements describe the development commits named in the
experiments. A timed run of the 0.5.0 candidate,
[exp-222](project/experiments/exp-222-linux-h198-the-0-5-0-candidate-s-dense-summary-is-level-with.md),
put this summary at −0.22% [−3.50%, +3.89%] against the several-roots base.
That is still inconclusive at +3%, and exp-220’s +5.28% did not reproduce.

### The 0.3.0 Engine, Three Trees

On 2026-09-30, 20 pairs per tool per tree
([exp-202](project/experiments/exp-202-linux-the-0-3-0-release-end-to-end-the-default-tree-48-faste.md)):

| Tree | fdu 0.3.0 | fdu 0.2.1 | pdu | pdu `--max-depth 2` | diskus |
| --- | ---: | ---: | ---: | ---: | ---: |
| Linux v6.12 source, 92k entries | **0.110 s** | 0.215 s, +94.7% [+85.8%, +112.4%] | 0.124 s, +15.3% [+12.0%, +19.3%] | 0.118 s, +9.7% [+1.8%, +12.2%] | 0.123 s, +16.8% [+3.3%, +20.5%] |
| `node_modules`, 80k entries | **0.106 s** | 0.126 s, +20.5% [+18.3%, +22.4%] | 0.126 s, +18.2% [+15.2%, +23.0%] | 0.119 s, +11.5% [+1.9%, +18.9%] | 0.117 s, +12.1% [+9.3%, +16.5%] |
| generated, 1M entries | **0.951 s** | 1.131 s, +20.6% [+17.9%, +21.7%] | 1.196 s, +25.3% [+20.5%, +27.7%] | 1.125 s, +18.8% [+15.0%, +19.7%] | 1.171 s, +23.9% [+20.4%, +28.4%] |

What each returns:

- **fdu:** its default tree, five levels deep with a 1% share floor, and every
  `.gitignore` read to label ignored shares.
- **pdu:** a ten-level tree with a 1% floor; at `--max-depth 2`, the root and its
  children.
- **diskus:** one total.

The release engine’s default tree holds 57.3 MiB at its peak on the million-entry tree,
where 0.2.1 held 292.7 MiB.

**Host regime.** On the real trees every tool’s median was 29% to 38% above its figure
in exp-201, earlier the same day, and 0.2.1 was level with `pdu --max-depth 2` on the
million-entry tree, where earlier runs had pdu about 11% ahead of it.
So about ten points of fdu’s 19% lead there are probably the session rather than fdu.
On the real trees,
[exp-201](project/experiments/exp-201-linux-the-pdu-track-end-to-end-the-default-tree-3-and-9-fast.md)
measured the leads at 13% and 15% over pdu, 3% and 10% over `pdu --max-depth 2`, and 12%
and 11% over diskus.

### Every Tool, the Million-Entry Tree

On 2026-09-29, the same host and tree, with the engine that preceded the release’s last
performance changes (`ebc06c78`):

| Tool | Work returned | Median | Time vs. fdu | Peak RSS |
| --- | --- | ---: | ---: | ---: |
| **fdu** | default tree | **1.09 s** | baseline | 58 MiB |
| pdu `--max-depth 2` | the root and its children | 1.06 s | −3% | ≤ 54 MiB |
| pdu | ten-level tree, 1% floor | 1.14 s | +4% | 93 MiB |
| diskus | one total | 1.16 s | +7% | ≤ 54 MiB |
| dust | one allocated-byte total | 1.75 s | +62% | 446 MiB |
| gdu | ten largest files | 2.81 s | +158% | 596 MiB |
| GNU `du` 9.4 | one total, serial | 2.85 s | +160% | ≤ 54 MiB |
| ncdu 1.19 | full-tree JSON export to `/dev/null` | 3.00 s | +174% | ≤ 54 MiB |
| dua | the root’s children and a total | 3.65 s | +234% | ≤ 54 MiB |

Every interval excludes zero.
A peak of ≤ 54 MiB is a bound, not a measurement: Linux carries a process’s peak memory
across `exec`, so a tool smaller than the harness reports the harness’s peak.
The [Linux comparison](project/reports/report-2026-09-27-fdu-linux-tool-comparison.md)
has versions, CPU time, and the protocol.

### What fdu Does That Its Peers Do Not

Counted, not timed: `strace -f -c` of each tool’s command, one warm run each, on
2026-10-10
([exp-217](project/experiments/exp-217-linux-h193-the-age-column-costs-the-dense-tree-s-default-com.md)
has the files). Every tool asks the kernel for one metadata call per entry and one open
and listing per directory; what differs is small.

| Calls on `node_modules` (80k entries, 9,439 directories) | `statx` | `fstat` | `openat` | `getdents64` |
| --- | ---: | ---: | ---: | ---: |
| fdu 0.5.0, `fdu PATH` | 79,963 | 4 | 9,447 | 18,878 |
| fdu 0.4.0 | 72,075 | 4 | 9,447 | 18,878 |
| pdu, either mode | 79,967 | 9,443 | 9,452 | 18,879 |
| diskus | 79,961 | 9,443 | 9,448 | 18,879 |

| Calls on the Linux v6.12 source (92k entries, 358 `.gitignore`) | `statx` | `fstat` | `openat` | `read` |
| --- | ---: | ---: | ---: | ---: |
| fdu 0.5.0, `fdu PATH` | 92,838 | 4 | 6,136 | 730 |
| fdu 0.5.0, `fdu --no-gitignore PATH` | 92,480 | 4 | 5,777 | 13 |
| pdu, either mode | 92,484 | 5,773 | 5,782 | 28 |
| diskus | 92,478 | 5,773 | 5,778 | 15 |

- **Metadata.** Like pdu and diskus, fdu states every entry, directories and symlinks
  included. 0.4.0 stated about 7,900 fewer here, because its tree took a directory’s kind
  from the listing; 0.5.0’s age column needs each directory’s own time, so it states
  them as the peers do.
  fdu skips the `fstat` the C library’s directory reader makes on every directory it
  opens.
- **`.gitignore`.** The one extra I/O: each rules file is stated, opened, and read, 358
  of them in the kernel tree and none in `node_modules`. `--no-gitignore` removes it,
  leaving fdu’s calls the peers’ minus their `fstat` per directory.
- **In memory.** fdu classifies every entry against the rules it read; keeps, for each
  directory, files, directories, apparent and allocated bytes, the newest file, the
  newest activity, and the ignored share; and renders a tree with bars, shares, and
  ages. pdu keeps a size per node and renders a tree; diskus keeps one total.
  This work is user-space time and shows in wall time only where it is on the critical
  path.

There is no switch for the rest: the age column has none, by the
[six-axes rule](project/architecture/fdu-design-principles.md#six-axes-no-one-off-flags),
and its cost is that of the directory `statx` the peers also make.

## macOS

On 2026-09-28, an M1 Pro’s internal APFS SSD, the same generated million-entry tree,
with a pre-0.2.0 build of fdu (`a5c0ab46`) under heavy background load: an exploratory
session on an uncontrolled host, which the
[performance loop](project/guides/performance-loop.md#host-pressure-regimes) treats as
exploration rather than a claim.
That build made a reusable index and rendered a ten-row tree; its default `fdu PATH`
measured the same within 0.1%. No macOS comparison has run on the current engine; the
planned cells are exp-203 onward in the
[platform review](project/research/research-2026-09-29-platform-review-of-the-linux-round.md).

| Tool | Work returned | Median | Time vs. fdu | Files/s | GB/s |
| --- | --- | ---: | ---: | ---: | ---: |
| **fdu** | reusable exact index and ten-row tree | **6.4 s** | baseline | **137k** | **0.47** |
| dumac | allocated-byte total | 6.9 s | +9% | 127k | 0.43 |
| diskus 0.9.0 | one total | 9.3 s | +42% | 94k | 0.32 |
| pdu 0.24.0 | the root’s total (`--max-depth 1`) | 9.2 s | +49% | 96k | 0.33 |
| dust 1.2.4 | allocated-byte total | 11.0 s | +57% | 79k | 0.27 |
| dua 2.41.1 | the root’s children and a total | 10.4 s | +61% | 84k | 0.29 |
| gdu 5.36.1 | ten largest files | 10.5 s | +67% | 83k | 0.28 |
| BSD `du` | one total, serial | 55.6 s | +801% | 16k | 0.054 |
| GNU `du` 9.9 | one total, serial | 68.0 s | +960% | 13k | 0.044 |
| ncdu 2.9.2 | full-tree JSON export to `/dev/null` | 67.3 s | +968% | 13k | 0.044 |

Percentages are paired medians, so their order can differ from the medians’.
Rates count regular files and their disk space, not file-content reads; `k` means
thousands and GB is decimal.
The [macOS comparison](project/reports/report-2026-09-26-fdu-live-tool-comparison.md)
has methodology, memory use, confidence intervals, and exact results.

## Windows

Windows builds and passes the test suite in CI, and has no performance measurements.

## Multi-View Reports

Building several reports from one index has its own result.
In an exploratory macOS benchmark on a 137,085-entry tree, building the unfiltered
Types, Families, Languages, and Documents views 100 times from an already line-analyzed
index took 12.0 s, against 29.9 s before shared metric resolution: about 120 ms instead
of 299 ms per report
([exp-159](project/experiments/exp-159-share-content-metric-resolution-across-views.md)).
It applies only to unfiltered requests with several metric views; the default disk-usage
command and single-view analysis are unaffected.
A quiet confirming run failed to qualify on a loaded host, so the result stands as
exploratory; it predates the 0.3.0 engine, and its Linux magnitude is unmeasured.

## When the Cache Pays

Every figure above except the repeated source-line count is a one-shot report.
The
[cache economics brief](project/research/research-2026-09-27-cache-economics-and-default-plans.md)
covers when fdu’s snapshot cache and a retained index pay on each platform.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
