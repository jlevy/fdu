# 0.8.0 Stability Pass — 2026-12-15

This is the full record of the 0.8.0 release checklist’s stability pass (step 2 of the
[release process](../guides/release-process.md#the-steps)), written by
`make release-stability` using the verified wheel from the
[GitHub rehearsal](https://github.com/jlevy/fdu/actions/runs/49327099144). The summaries
belong beside the procedures, in the
[QA playbook’s Current Status](../../../tests/qa/cli-installed-e2e.qa.md#current-status-last-update-2026-12-15)
and the
[correctness runbook’s Last Recorded Run](../guides/correctness-runbook.md#last-recorded-run);
this report keeps every table they summarize.

## Verdict

The pass tested commit `d580ec93c9fa81cc705735321f45ef3ebf95540f`, tree
`3d12386817d5d035a7b9cc26f348082b48ca708c`. A release commit with that tree inherits
every result here by tree identity; check it with `git rev-parse <commit>^{tree}` before
tagging. Nothing failed, and nothing was skipped.

| Gate or phase | Verdict |
| --- | --- |
| `make check` | Passed: `make check` exited 0 |
| `make cross-lint` | Passed: `make cross-lint` exited 0: linted x86_64-apple-darwin, x86_64-pc-windows-msvc, i686-unknown-linux-gnu, x86_64-unknown-linux-musl, aarch64-unknown-linux-gnu |
| `make semver-check` | Passed: `make semver-check` exited 0: fdu-core 0.8.0: starts a new compatibility series; nothing to check; fdu 0.8.0: starts a new compatibility series; nothing to check |
| `make release-rehearse` | Passed: `make release-rehearse` exited 0 |
| Candidate | Passed: `fdu --version` printed `fdu 0.8.0`, from `fdu-0.8.0-cp312-abi3-macosx_11_0_arm64.whl` |
| QA harness, phases 1–5 and 8 | Passed: 49 checks: 48 ok, 1 warn, 0 fail |
| QA phase 6, terminal progress | Pending: a person has not watched a real window, and Windows has not run. Terminal tests passed: 3 tests ran against the candidate; exit status 0; pty probe passed: 38 of 38 checks passed |
| QA phase 7, peer agreement self-test | Passed: 13 readings agree exactly; 0 failed; exit status 0 |
| QA phase 7, peer agreement on real trees | Passed: 26 of 26 readings on 2 trees agree exactly, 0 `UNEXPLAINED`; Every reading is explained; exit status 0 |
| Correctness, refusal tree as an unprivileged user | Passed: 30 of 30 cases partial and withheld; 0 answer mismatches, 0 mechanism failures, 0 stale reference instants; exit status 0 |
| Correctness, served tree | Passed: 30 of 30 served `cache_only` and labelled `stale`; 0 answer mismatches, 0 mechanism failures, 0 stale reference instants; exit status 0 |
| Correctness, cross-warm matrix | Passed: 90 of 90 pairs matched the cold answer; 0 violations; exit status 0 |
| Correctness, break: no snapshot stored | Passed: `warm_cold.py` exited 1, 30 of 30 cases caught (21 `NO-SNAPSHOT`, 9 `NOT-WARM`); `cross_warm.py` exited 1, 47 of 47 same-analyzer pairs `NOT-WARM` |
| Correctness, break: partial answer stored | Passed: `warm_cold.py --refusals-only` exited 1, 30 of 30 cases `PARTIAL-STORED` |

## Regime

- **Host.** Darwin arm64, 10 CPUs, kernel 25.5.0, running as an unprivileged user.
  The Mac ran macOS 26.5.2 (build 25F84) on bare-metal Apple Silicon with internal APFS
  for local fixtures and correctness trees and an external scratch volume for the Cargo
  target directory and `uv` package cache.
  Other local workloads ran during the gate, so the timings describe this run.
- **Declared preconditions.** none.
- **Candidate.** The given `fdu-0.8.0-cp312-abi3-macosx_11_0_arm64.whl` wheel, which the
  rehearsal’s SHA256SUMS lists and whose release directory records the commit, installed
  with `uv tool install` into an isolated tool directory; `fdu --version` printed
  `fdu 0.8.0`.
- **Peers.** du (GNU coreutils) 9.9, Dust 1.2.4, pdu 0.24.0, dua 2.41.1, diskus 0.9.0.
- **Trees.** small: `fdu checkout`; medium: `medium fixture repository`; medium analyze:
  `medium fixture source`; large: `uv package cache`; progress: `/Applications`;
  progress analyze: `/opt/homebrew`; peer 1: `fdu checkout`; peer 2:
  `Cargo registry sources`.
- **Correctness trees.** tree: 14 kinds present, 3 absent (chardev, blockdev,
  non-utf8-name); served: 13 kinds present, 3 absent (chardev, blockdev, non-utf8-name).
- **Tooling.** The QA and correctness scripts at `d580ec93c`.

## Reproduce

```shell
export COMMIT=d580ec93c9fa81cc705735321f45ef3ebf95540f
export RELEASE=<a directory outside any checkout>
export FDU_QA_SMALL='fdu checkout'
export FDU_QA_MEDIUM='medium fixture repository'
export FDU_QA_MEDIUM_ANALYZE='medium fixture source'
export FDU_QA_LARGE='uv package cache'
export FDU_QA_PROGRESS_TREE=/Applications
export FDU_QA_PROGRESS_ANALYZE=/opt/homebrew
export FDU_QA_PEER_TREES='fdu checkout:Cargo registry sources'
make release-stability
```

## Notes

- **Build-gate environment.** The local `gates` stage ran with
  `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_INCREMENTAL=0`,
  and with local shell `NPM_CONFIG_BEFORE` / `NPM_CONFIG_MINIMUM_RELEASE_AGE` overrides
  unset so `npm` applied the repository’s `.npmrc` and `supply-chain-policy.json`
  (matching hosted CI). The final `check` step ran with `RUST_TEST_THREADS=4` under
  `caffeinate -i` after restarting a wedged host `fseventsd` daemon.
- **Expected `on-lines-2` warning.** In Phase 3 (`cache-analyze`), `on-lines-2` logged
  an informational `warn` (`0.090s` vs `0.090s`) because in 0.8.0 `on-code-1` populates
  per-unit sidecars so `on-lines-1` was already 100% warm (`fresh=0; cached=7825`,
  `0.090s`) before `on-lines-2` ran.
- **PTY probe fixtures.** `pty-probe` used `/Applications` and `/opt/homebrew` because
  release `fdu 0.8.0` completed smaller local trees below the probe’s `1.0 s` and
  `2.0 s` frame-observation floors.

## Full Tables

Paths are replaced by the labels above.

### Installed-CLI harness (fdu 0.8.0)

| Phase | Name | Verdict | Exit | Real s | RSS MiB | Note |
| --- | --- | --- | ---: | ---: | ---: | --- |
| sanity | help | ok | 0 | 0.020 | 17.8 |  |
| sanity | version | ok | 0 | 0.020 | 17.3 |  |
| sanity | docs | ok | 0 | 0.020 | 17.6 |  |
| sanity | skill | ok | 0 | 0.020 | 17.6 |  |
| views | tree-cold | ok | 0 | 0.270 | 21.9 | cold scan; fresh=0; cached=0 |
| views | tree-warm | ok | 0 | 0.070 | 21.7 | cold scan; fresh=0; cached=0 |
| views | summary | ok | 0 | 0.050 | 21.1 | cold scan; fresh=0; cached=0 |
| views | languages | ok | 0 | 0.070 | 28.4 | cold scan; fresh=0; cached=0 |
| views | families | ok | 0 | 0.050 | 28.2 | cold scan; fresh=0; cached=0 |
| views | types | ok | 0 | 0.060 | 28.2 | cold scan; fresh=0; cached=0 |
| views | extensions | ok | 0 | 0.060 | 24.4 | cold scan; fresh=0; cached=0 |
| views | documents | ok | 0 | 0.580 | 50.5 | cold scan; fresh=7825; cached=0 |
| views | recent | ok | 0 | 0.050 | 28.3 | cold scan; fresh=0; cached=0 |
| views | largest | ok | 0 | 0.040 | 28.5 | cold scan; fresh=0; cached=0 |
| views | files | ok | 0 | 0.060 | 31.7 | cold scan; fresh=0; cached=0 |
| views | full | ok | 0 | 0.070 | 29.0 | cold scan; fresh=0; cached=0 |
| views | combo-kinds | ok | 0 | 0.050 | 28.3 | cold scan; fresh=0; cached=0 |
| views | exclude-ignored-summary | ok | 0 | 0.170 | 33.7 | cold scan; fresh=0; cached=0 |
| views | depth-limit-tree | ok | 0 | 0.060 | 21.4 | cold scan; fresh=0; cached=0 |
| views | scan-depth-1-summary | ok | 0 | 0.020 | 18.7 | cold scan; fresh=0; cached=0 |
| views | json-summary | ok | 0 | 0.040 | 21.4 |  |
| views | yaml-summary | ok | 0 | 0.040 | 21.1 |  |
| cache-analyze | off-code-1 | ok | 0 | 0.300 | 40.3 | cold scan; fresh=7825; cached=0 |
| cache-analyze | off-code-2 | ok | 0 | 0.200 | 41.2 | cold scan; fresh=7825; cached=0 |
| cache-analyze | off-lines-1 | ok | 0 | 0.350 | 39.4 | cold scan; fresh=7825; cached=0 |
| cache-analyze | off-lines-2 | ok | 0 | 0.210 | 39.1 | cold scan; fresh=7825; cached=0 |
| cache-analyze | off-cache-status | ok | 0 | 0.020 | 17.8 |  |
| cache-analyze | on-code-1 | ok | 0 | 0.250 | 43.9 | cold scan; fresh=7825; cached=0 |
| cache-analyze | on-code-2 | ok | 0 | 0.090 | 41.8 | warm revalidation; fresh=0; cached=7825 |
| cache-analyze | on-lines-1 | ok | 0 | 0.090 | 40.9 | warm revalidation; fresh=0; cached=7825 |
| cache-analyze | on-lines-2 | warn | 0 | 0.090 | 39.8 | warm revalidation; fresh=0; cached=7825; second run not materially faster (0.090s vs 0.090s) |
| cache-analyze | on-cache-status | ok | 0 | 0.020 | 17.8 |  |
| analyze-extra | analyze-words | ok | 0 | 0.300 | 54.9 | warm revalidation; fresh=7825; cached=0 |
| analyze-extra | analyze-all | ok | 0 | 0.110 | 41.8 | warm revalidation; fresh=0; cached=7825 |
| analyze-extra | json-analyze-code | ok | 0 | 0.090 | 40.6 | physical_lines=214919 |
| analyze-extra | yaml-analyze-lines | ok | 0 | 0.080 | 37.6 |  |
| analyze-extra | text-analyze-code-summary | ok | 0 | 0.100 | 37.5 | warm revalidation; fresh=0; cached=7825 |
| watch | watch-sigint | ok | -2 | 3.019 |  | SIGINT after file create; elapsed=3.02s |
| medium | med-tree-cold | ok | 0 | 0.050 | 19.7 | cold scan; fresh=0; cached=0 |
| medium | med-tree-warm | ok | 0 | 0.030 | 19.7 | cold scan; fresh=0; cached=0 |
| medium | med-summary | ok | 0 | 0.020 | 19.2 | cold scan; fresh=0; cached=0 |
| medium | med-languages | ok | 0 | 0.020 | 20.2 | cold scan; fresh=0; cached=0 |
| medium | med-combo-kinds | ok | 0 | 0.020 | 20.2 | cold scan; fresh=0; cached=0 |
| medium | med-recent | ok | 0 | 0.020 | 20.2 | cold scan; fresh=0; cached=0 |
| medium | med-json-summary | ok | 0 | 0.020 | 19.2 |  |
| medium | med-analyze-code-subdir | ok | 0 | 0.150 | 23.5 | cold scan; fresh=505; cached=0 |
| medium | med-analyze-code-subdir-warm | ok | 0 | 0.020 | 20.5 | warm revalidation; fresh=0; cached=505 |
| large | large-summary-depth1 | ok | 0 | 0.020 | 18.7 | cold scan; fresh=0; cached=0 |
| large | large-summary-depth2 | ok | 0 | 0.020 | 19.0 | cold scan; fresh=0; cached=0 |

### Peer agreement self-test

#### `<scratch>/probe root`

fdu read 1.0 GiB allocated and 1.0 GiB apparent, exiting 2; across its 14 readings, one
before each tool and one at the end, the tree moved 0 B allocated and 0 B apparent.
fdu errors: 1 denied.

Measured from the tree: 1 hard-linked inodes, which per-path counting adds 24.0 KiB
allocated to; 4 symbolic links, 1.0 KiB apparent; 5 directories, 816 B apparent;
directories that could not be listed: 1 denied; entries that could not be stat’d: 0.

| Tool | Metric | Total | Δ vs fdu | Expected Δ | Made of | Verdict | Errors | Time |
| --- | --- | ---: | ---: | ---: | --- | --- | --- | ---: |
| GNU du -l | allocated | 1.0 GiB | +16.0 KiB | +16.0 KiB | symbolic links +16.0 KiB | agrees exactly | 1 denied | 0.0 s |
| GNU du | allocated | 1.0 GiB | -8.0 KiB | -8.0 KiB | hard links once -24.0 KiB, symbolic links +16.0 KiB | agrees exactly | 1 denied | 0.0 s |
| GNU du -l | apparent | 1.0 GiB | +1.0 KiB | +1.0 KiB | symbolic links +1.0 KiB | agrees exactly | 1 denied | 0.0 s |
| GNU du | apparent | 1.0 GiB | -18.5 KiB | -18.5 KiB | hard links once -19.5 KiB, symbolic links +1.0 KiB | agrees exactly | 1 denied | 0.0 s |
| dust | allocated | 1.0 GiB | -8.0 KiB | -8.0 KiB | hard links once -24.0 KiB, symbolic links +16.0 KiB | agrees exactly | 1 denied | 0.0 s |
| dust | apparent | 1.0 GiB | +1.8 KiB | +1.8 KiB | symbolic links +1.0 KiB, directories +816 B | agrees exactly | 1 denied | 0.0 s |
| pdu | allocated | 1.0 GiB | +16.0 KiB | +16.0 KiB | symbolic links +16.0 KiB | agrees exactly | 1 denied | 0.1 s |
| pdu | apparent | 1.0 GiB | +1.8 KiB | +1.8 KiB | symbolic links +1.0 KiB, directories +816 B | agrees exactly | 1 denied | 0.1 s |
| dua | allocated | 1.0 GiB | -20.0 KiB | -20.0 KiB | hard links once -24.0 KiB, symbolic links +4.0 KiB | agrees exactly | 1 unreadable, reason not given | 0.0 s |
| dua | apparent | 1.0 GiB | -19.0 KiB | -19.0 KiB | hard links once -19.5 KiB, symbolic links +37 B, directories +476 B | agrees exactly | 1 unreadable, reason not given | 0.0 s |
| diskus | allocated | 1.0 GiB | -8.0 KiB | -8.0 KiB | hard links once -24.0 KiB, symbolic links +16.0 KiB | agrees exactly | 1 unreadable, reason not given | 0.0 s |
| diskus | apparent | 1.0 GiB | -18.5 KiB | -18.5 KiB | hard links once -19.5 KiB, symbolic links +1.0 KiB | agrees exactly | 1 unreadable, reason not given | 0.0 s |
| BSD du | allocated | 1.0 GiB | -8.0 KiB | -8.0 KiB | hard links once -24.0 KiB, symbolic links +16.0 KiB | agrees exactly | 1 denied | 0.0 s |

GNU du -l also counts each subtree’s own directory and symbolic-link blocks, which fdu
does not: the walk measured 4.0 KiB of them across these 4 directories, and each row
must differ from fdu’s by its own.
Top-level directories whose allocated size does not agree with GNU du -l exactly: 0 of
4\.

Self-test: 13 readings agree exactly; 0 failed.

### Peer agreement on real trees

#### `fdu checkout`

fdu read 302.3 MiB allocated and 282.3 MiB apparent, exiting 0; across its 14 readings,
one before each tool and one at the end, the tree moved 0 B allocated and 0 B apparent.
fdu errors: none.

Measured from the tree: 0 hard-linked inodes, which per-path counting adds 0 B allocated
to; 0 symbolic links, 0 B apparent; 1,503 directories, 385.4 KiB apparent; directories
that could not be listed: none; entries that could not be stat’d: 0.

| Tool | Metric | Total | Δ vs fdu | Expected Δ | Made of | Verdict | Errors | Time |
| --- | --- | ---: | ---: | ---: | --- | --- | --- | ---: |
| GNU du -l | allocated | 302.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| GNU du | allocated | 302.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| GNU du -l | apparent | 282.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| GNU du | apparent | 282.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| dust | allocated | 302.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| dust | apparent | 282.6 MiB | +385.4 KiB | +385.4 KiB | directories +385.4 KiB | agrees exactly | none | 0.0 s |
| pdu | allocated | 302.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| pdu | apparent | 282.6 MiB | +385.4 KiB | +385.4 KiB | directories +385.4 KiB | agrees exactly | none | 0.1 s |
| dua | allocated | 302.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.0 s |
| dua | apparent | 282.6 MiB | +384.2 KiB | +384.2 KiB | directories +384.2 KiB | agrees exactly | none | 0.0 s |
| diskus | allocated | 302.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.0 s |
| diskus | apparent | 282.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.0 s |
| BSD du | allocated | 302.3 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |

Top-level directories whose allocated size does not agree with GNU du -l exactly: 0 of
15\.

#### `Cargo registry sources`

fdu read 481.8 MiB allocated and 417.0 MiB apparent, exiting 0; across its 14 readings,
one before each tool and one at the end, the tree moved 0 B allocated and 0 B apparent.
fdu errors: none.

Measured from the tree: 0 hard-linked inodes, which per-path counting adds 0 B allocated
to; 0 symbolic links, 0 B apparent; 4,389 directories, 1.3 MiB apparent; directories
that could not be listed: none; entries that could not be stat’d: 0.

| Tool | Metric | Total | Δ vs fdu | Expected Δ | Made of | Verdict | Errors | Time |
| --- | --- | ---: | ---: | ---: | --- | --- | --- | ---: |
| GNU du -l | allocated | 481.8 MiB | 0 B | 0 B | — | agrees exactly | none | 0.2 s |
| GNU du | allocated | 481.8 MiB | 0 B | 0 B | — | agrees exactly | none | 0.2 s |
| GNU du -l | apparent | 417.0 MiB | 0 B | 0 B | — | agrees exactly | none | 0.2 s |
| GNU du | apparent | 417.0 MiB | 0 B | 0 B | — | agrees exactly | none | 0.2 s |
| dust | allocated | 481.8 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| dust | apparent | 418.3 MiB | +1.3 MiB | +1.3 MiB | directories +1.3 MiB | agrees exactly | none | 0.1 s |
| pdu | allocated | 481.8 MiB | 0 B | 0 B | — | agrees exactly | none | 0.2 s |
| pdu | apparent | 418.3 MiB | +1.3 MiB | +1.3 MiB | directories +1.3 MiB | agrees exactly | none | 0.2 s |
| dua | allocated | 481.8 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| dua | apparent | 418.3 MiB | +1.3 MiB | +1.3 MiB | directories +1.3 MiB | agrees exactly | none | 0.1 s |
| diskus | allocated | 481.8 MiB | 0 B | 0 B | — | agrees exactly | none | 0.2 s |
| diskus | apparent | 417.0 MiB | 0 B | 0 B | — | agrees exactly | none | 0.1 s |
| BSD du | allocated | 481.8 MiB | 0 B | 0 B | — | agrees exactly | none | 0.2 s |

Top-level directories whose allocated size does not agree with GNU du -l exactly: 0 of
2\.

Every reading is explained.

### Phase 6 pty probe

```
fdu: <work>/bin/fdu
slow tree: /Applications
small tree: fdu checkout
analyze tree: /opt/homebrew

ok   slow scan exits 0 (2.5 s)
ok   slow scan draws frames (19 frames)
ok   first frame after about half a second (0.53 s)
ok   a frame says Scanning
     phases seen: ['Scanning']
ok   the last frame is erased before the report
ok   the report follows the erase, with no frame left in it
ok   every frame fits 100 columns (at most 99)
ok   no frame contains a newline
ok   file counts climb ([63702] to [505939])
ok   the counts hold their column while Scanning ([41])
     sample frame: ⠏ /Applications  Scanning        313,417 files ·    48,065 dirs ·   38 GiB · 1.5 s
ok   a small tree shows no indicator
ok   redirected stderr holds no carriage return or escape
ok   redirected stderr holds only note/warn/tip/perf lines (4 lines)
ok   nothing drawn on the terminal when stderr is a file
ok   --format json shows nothing
ok   --progress always --format json draws and erases
ok   --progress never shows nothing (text)
ok   --progress never shows nothing (json)
ok   --progress never shows nothing (yaml)
ok   CI=1 shows nothing
ok   TERM=dumb shows nothing
ok   NO_COLOR=1 keeps the animation
ok   NO_COLOR=1 frames carry no color
ok   without NO_COLOR the frames are colored
ok   Ctrl-C: dies by SIGINT (status 2; shell $? would be 130)
ok   Ctrl-C: prints fdu: interrupted
ok   Ctrl-C: the line is erased before the message
ok   Ctrl-C: no frame after the message
ok   60 columns: 197 frames fit, widest 57 ('⠹ /opt/h…ebrew  Scanning  103,105 files · 5.1 GiB · 0.7 s')
ok   40 columns: 179 frames fit, widest 13 ('⠸ Summarizing')
ok   30 columns: 198 frames fit, widest 13 ('⠙ Summarizing')
ok   20 columns: 234 frames fit, widest 13 ('⠧ Summarizing')
ok   19 columns: 244 frames fit, spinner and phase word only ('⠦ Summarizing')
ok   12 columns: 219 frames fit, spinner and phase word only ('⠹ Analyzing')
ok   narrowing mid-run shrinks every later frame without wrapping
ok   --analyze all shows Analyzing with a percentage ([0] to [99])
ok   the percentage climbs
ok   the analyze indicator is erased before the report

38 of 38 checks passed
```

### Terminal tests

```
...
----------------------------------------------------------------------
Ran 3 tests in 40.538s

OK
```

### Correctness: refusals

```
case                     cold   warm   only  warm source      only source  fresh   verdict
--------------------------------------------------------------------------------------------------------
default                     2      2      1  cold_scan        -            -       withheld
summary                     2      2      1  cold_scan        -            -       withheld
tree                        2      2      1  cold_scan        -            -       withheld
types                       2      2      1  cold_scan        -            -       withheld
extensions                  2      2      1  cold_scan        -            -       withheld
largest                     2      2      1  cold_scan        -            -       withheld
files                       2      2      1  cold_scan        -            -       withheld
size-apparent               2      2      1  cold_scan        -            -       withheld
size-allocated              2      2      1  cold_scan        -            -       withheld
sort-time                   2      2      1  cold_scan        -            -       withheld
sort-name                   2      2      1  cold_scan        -            -       withheld
depth-1                     2      2      1  cold_scan        -            -       withheld
scan-depth-2                2      2      1  cold_scan        -            -       withheld
min-size                    2      2      1  cold_scan        -            -       withheld
no-gitignore                2      2      1  cold_scan        -            -       withheld
exclude-ignored             2      2      1  cold_scan        -            -       withheld
one-filesystem              2      2      1  cold_scan        -            -       withheld
analyze-lines               2      2      1  cold_scan        -            -       withheld
analyze-code                2      2      1  cold_scan        -            -       withheld
analyze-words               2      2      1  cold_scan        -            -       withheld
analyze-all                 2      2      1  cold_scan        -            -       withheld
languages                   2      2      1  cold_scan        -            -       withheld
documents                   2      2      1  cold_scan        -            -       withheld
view-code                   2      2      1  cold_scan        -            -       withheld
view-documents              2      2      1  cold_scan        -            -       withheld
view-code-documents         2      2      1  cold_scan        -            -       withheld
ages                        2      2      1  cold_scan        -            -       withheld
since-kind-file             2      2      1  cold_scan        -            -       withheld
time-modified               2      2      1  cold_scan        -            -       withheld
volumes                     2      2      1  cold_scan        -            -       withheld

answer mismatches: 0
mechanism failures (cache did not serve): 0
stale reference instants: 0
cases the snapshot served: 0 of 30
```

### Correctness: served

```
case                     cold   warm   only  warm source      only source  fresh   verdict
--------------------------------------------------------------------------------------------------------
default                     0      0      0  cold_scan        cache_only   stale   ok
summary                     0      0      0  cold_scan        cache_only   stale   ok
tree                        0      0      0  cold_scan        cache_only   stale   ok
types                       0      0      0  cold_scan        cache_only   stale   ok
extensions                  0      0      0  cold_scan        cache_only   stale   ok
largest                     0      0      0  cold_scan        cache_only   stale   ok
files                       0      0      0  cold_scan        cache_only   stale   ok
size-apparent               0      0      0  cold_scan        cache_only   stale   ok
size-allocated              0      0      0  cold_scan        cache_only   stale   ok
sort-time                   0      0      0  cold_scan        cache_only   stale   ok
sort-name                   0      0      0  cold_scan        cache_only   stale   ok
depth-1                     0      0      0  cold_scan        cache_only   stale   ok
scan-depth-2                0      0      0  cold_scan        cache_only   stale   ok
min-size                    0      0      0  cold_scan        cache_only   stale   ok
no-gitignore                0      0      0  cold_scan        cache_only   stale   ok
exclude-ignored             0      0      0  cold_scan        cache_only   stale   ok
one-filesystem              0      0      0  cold_scan        cache_only   stale   ok
analyze-lines               0      0      0  warm_revalidate  cache_only   stale   ok
analyze-code                0      0      0  warm_revalidate  cache_only   stale   ok
analyze-words               0      0      0  warm_revalidate  cache_only   stale   ok
analyze-all                 0      0      0  warm_revalidate  cache_only   stale   ok
languages                   0      0      0  warm_revalidate  cache_only   stale   ok
documents                   0      0      0  warm_revalidate  cache_only   stale   ok
view-code                   0      0      0  warm_revalidate  cache_only   stale   ok
view-documents              0      0      0  warm_revalidate  cache_only   stale   ok
view-code-documents         0      0      0  warm_revalidate  cache_only   stale   ok
ages                        0      0      0  cold_scan        cache_only   stale   ok
since-kind-file             0      0      0  cold_scan        cache_only   stale   ok
time-modified               0      0      0  cold_scan        cache_only   stale   ok
volumes                     0      0      0  cold_scan        cache_only   stale   ok

answer mismatches: 0
mechanism failures (cache did not serve): 0
stale reference instants: 0
cases the snapshot served: 30 of 30
```

### Correctness: cross-warm

```
warmer           ask                   rc  analysis.analyze           verdict
------------------------------------------------------------------------------------------
W_none           a_lines                0  ['lines']                  ok
W_none           a_code                 0  ['lines', 'code']          ok
W_none           a_words                0  ['lines', 'words']         ok
W_none           a_all                  0  ['lines', 'code', 'words'] ok
W_none           a_metrics              0  ['lines', 'code', 'words'] ok
W_none           a_lines_documents      0  ['lines', 'words']         ok
W_none           a_code_languages       0  ['lines', 'code']          ok
W_none           a_view_code            0  ['lines', 'code']          ok
W_none           a_view_documents       0  ['lines', 'words']         ok
W_none           a_view_both            0  ['lines', 'code', 'words'] ok
W_lines          a_lines                0  ['lines']                  ok
W_lines          a_code                 0  ['lines', 'code']          ok
W_lines          a_words                0  ['lines', 'words']         ok
W_lines          a_all                  0  ['lines', 'code', 'words'] ok
W_lines          a_metrics              0  ['lines', 'code', 'words'] ok
W_lines          a_lines_documents      0  ['lines', 'words']         ok
W_lines          a_code_languages       0  ['lines', 'code']          ok
W_lines          a_view_code            0  ['lines', 'code']          ok
W_lines          a_view_documents       0  ['lines', 'words']         ok
W_lines          a_view_both            0  ['lines', 'code', 'words'] ok
W_code           a_lines                0  ['lines']                  ok
W_code           a_code                 0  ['lines', 'code']          ok
W_code           a_words                0  ['lines', 'words']         ok
W_code           a_all                  0  ['lines', 'code', 'words'] ok
W_code           a_metrics              0  ['lines', 'code', 'words'] ok
W_code           a_lines_documents      0  ['lines', 'words']         ok
W_code           a_code_languages       0  ['lines', 'code']          ok
W_code           a_view_code            0  ['lines', 'code']          ok
W_code           a_view_documents       0  ['lines', 'words']         ok
W_code           a_view_both            0  ['lines', 'code', 'words'] ok
W_words          a_lines                0  ['lines']                  ok
W_words          a_code                 0  ['lines', 'code']          ok
W_words          a_words                0  ['lines', 'words']         ok
W_words          a_all                  0  ['lines', 'code', 'words'] ok
W_words          a_metrics              0  ['lines', 'code', 'words'] ok
W_words          a_lines_documents      0  ['lines', 'words']         ok
W_words          a_code_languages       0  ['lines', 'code']          ok
W_words          a_view_code            0  ['lines', 'code']          ok
W_words          a_view_documents       0  ['lines', 'words']         ok
W_words          a_view_both            0  ['lines', 'code', 'words'] ok
W_all            a_lines                0  ['lines']                  ok
W_all            a_code                 0  ['lines', 'code']          ok
W_all            a_words                0  ['lines', 'words']         ok
W_all            a_all                  0  ['lines', 'code', 'words'] ok
W_all            a_metrics              0  ['lines', 'code', 'words'] ok
W_all            a_lines_documents      0  ['lines', 'words']         ok
W_all            a_code_languages       0  ['lines', 'code']          ok
W_all            a_view_code            0  ['lines', 'code']          ok
W_all            a_view_documents       0  ['lines', 'words']         ok
W_all            a_view_both            0  ['lines', 'code', 'words'] ok
W_metrics        a_lines                0  ['lines']                  ok
W_metrics        a_code                 0  ['lines', 'code']          ok
W_metrics        a_words                0  ['lines', 'words']         ok
W_metrics        a_all                  0  ['lines', 'code', 'words'] ok
W_metrics        a_metrics              0  ['lines', 'code', 'words'] ok
W_metrics        a_lines_documents      0  ['lines', 'words']         ok
W_metrics        a_code_languages       0  ['lines', 'code']          ok
W_metrics        a_view_code            0  ['lines', 'code']          ok
W_metrics        a_view_documents       0  ['lines', 'words']         ok
W_metrics        a_view_both            0  ['lines', 'code', 'words'] ok
W_view_code      a_lines                0  ['lines']                  ok
W_view_code      a_code                 0  ['lines', 'code']          ok
W_view_code      a_words                0  ['lines', 'words']         ok
W_view_code      a_all                  0  ['lines', 'code', 'words'] ok
W_view_code      a_metrics              0  ['lines', 'code', 'words'] ok
W_view_code      a_lines_documents      0  ['lines', 'words']         ok
W_view_code      a_code_languages       0  ['lines', 'code']          ok
W_view_code      a_view_code            0  ['lines', 'code']          ok
W_view_code      a_view_documents       0  ['lines', 'words']         ok
W_view_code      a_view_both            0  ['lines', 'code', 'words'] ok
W_view_documents a_lines                0  ['lines']                  ok
W_view_documents a_code                 0  ['lines', 'code']          ok
W_view_documents a_words                0  ['lines', 'words']         ok
W_view_documents a_all                  0  ['lines', 'code', 'words'] ok
W_view_documents a_metrics              0  ['lines', 'code', 'words'] ok
W_view_documents a_lines_documents      0  ['lines', 'words']         ok
W_view_documents a_code_languages       0  ['lines', 'code']          ok
W_view_documents a_view_code            0  ['lines', 'code']          ok
W_view_documents a_view_documents       0  ['lines', 'words']         ok
W_view_documents a_view_both            0  ['lines', 'code', 'words'] ok
W_view_both      a_lines                0  ['lines']                  ok
W_view_both      a_code                 0  ['lines', 'code']          ok
W_view_both      a_words                0  ['lines', 'words']         ok
W_view_both      a_all                  0  ['lines', 'code', 'words'] ok
W_view_both      a_metrics              0  ['lines', 'code', 'words'] ok
W_view_both      a_lines_documents      0  ['lines', 'words']         ok
W_view_both      a_code_languages       0  ['lines', 'code']          ok
W_view_both      a_view_code            0  ['lines', 'code']          ok
W_view_both      a_view_documents       0  ['lines', 'words']         ok
W_view_both      a_view_both            0  ['lines', 'code', 'words'] ok

pairs held to serving: 47
cross-warm violations: 0
```

### Correctness: break, no snapshot, warm against cold

```
case                     cold   warm   only  warm source      only source  fresh   verdict
--------------------------------------------------------------------------------------------------------
default                     0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
summary                     0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
tree                        0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
types                       0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
extensions                  0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
largest                     0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
files                       0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
size-apparent               0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
size-allocated              0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
sort-time                   0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
sort-name                   0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
depth-1                     0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
scan-depth-2                0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
min-size                    0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
no-gitignore                0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
exclude-ignored             0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
one-filesystem              0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
analyze-lines               0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
analyze-code                0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
analyze-words               0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
analyze-all                 0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
languages                   0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
documents                   0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
view-code                   0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
view-documents              0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
view-code-documents         0      0      0  cold_scan        cache_only   stale   NOT-WARM(scanned)
ages                        0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
since-kind-file             0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
time-modified               0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)
volumes                     0      0      1  cold_scan        -            -       NO-SNAPSHOT(rc=1)

answer mismatches: 0
mechanism failures (cache did not serve): 30
  - default: cache-only exited 1, so nothing was stored
  - summary: cache-only exited 1, so nothing was stored
  - tree: cache-only exited 1, so nothing was stored
  - types: cache-only exited 1, so nothing was stored
  - extensions: cache-only exited 1, so nothing was stored
  - largest: cache-only exited 1, so nothing was stored
  - files: cache-only exited 1, so nothing was stored
  - size-apparent: cache-only exited 1, so nothing was stored
  - size-allocated: cache-only exited 1, so nothing was stored
  - sort-time: cache-only exited 1, so nothing was stored
  - sort-name: cache-only exited 1, so nothing was stored
  - depth-1: cache-only exited 1, so nothing was stored
  - scan-depth-2: cache-only exited 1, so nothing was stored
  - min-size: cache-only exited 1, so nothing was stored
  - no-gitignore: cache-only exited 1, so nothing was stored
  - exclude-ignored: cache-only exited 1, so nothing was stored
  - one-filesystem: cache-only exited 1, so nothing was stored
  - analyze-lines: warm content tier scanned
  - analyze-code: warm content tier scanned
  - analyze-words: warm content tier scanned
  - analyze-all: warm content tier scanned
  - languages: warm content tier scanned
  - documents: warm content tier scanned
  - view-code: warm content tier scanned
  - view-documents: warm content tier scanned
  - view-code-documents: warm content tier scanned
  - ages: cache-only exited 1, so nothing was stored
  - since-kind-file: cache-only exited 1, so nothing was stored
  - time-modified: cache-only exited 1, so nothing was stored
  - volumes: cache-only exited 1, so nothing was stored
stale reference instants: 0
cases the snapshot served: 9 of 30
```

### Correctness: break, no snapshot, cross-warm

```
warmer           ask                   rc  analysis.analyze           verdict
------------------------------------------------------------------------------------------
W_none           a_lines                0  ['lines']                  ok
W_none           a_code                 0  ['lines', 'code']          ok
W_none           a_words                0  ['lines', 'words']         ok
W_none           a_all                  0  ['lines', 'code', 'words'] ok
W_none           a_metrics              0  ['lines', 'code', 'words'] ok
W_none           a_lines_documents      0  ['lines', 'words']         ok
W_none           a_code_languages       0  ['lines', 'code']          ok
W_none           a_view_code            0  ['lines', 'code']          ok
W_none           a_view_documents       0  ['lines', 'words']         ok
W_none           a_view_both            0  ['lines', 'code', 'words'] ok
W_lines          a_lines                0  ['lines']                  NOT-WARM(scanned)
W_lines          a_code                 0  ['lines', 'code']          ok
W_lines          a_words                0  ['lines', 'words']         ok
W_lines          a_all                  0  ['lines', 'code', 'words'] ok
W_lines          a_metrics              0  ['lines', 'code', 'words'] ok
W_lines          a_lines_documents      0  ['lines', 'words']         ok
W_lines          a_code_languages       0  ['lines', 'code']          ok
W_lines          a_view_code            0  ['lines', 'code']          ok
W_lines          a_view_documents       0  ['lines', 'words']         ok
W_lines          a_view_both            0  ['lines', 'code', 'words'] ok
W_code           a_lines                0  ['lines']                  NOT-WARM(scanned)
W_code           a_code                 0  ['lines', 'code']          NOT-WARM(scanned)
W_code           a_words                0  ['lines', 'words']         ok
W_code           a_all                  0  ['lines', 'code', 'words'] ok
W_code           a_metrics              0  ['lines', 'code', 'words'] ok
W_code           a_lines_documents      0  ['lines', 'words']         ok
W_code           a_code_languages       0  ['lines', 'code']          NOT-WARM(scanned)
W_code           a_view_code            0  ['lines', 'code']          NOT-WARM(scanned)
W_code           a_view_documents       0  ['lines', 'words']         ok
W_code           a_view_both            0  ['lines', 'code', 'words'] ok
W_words          a_lines                0  ['lines']                  NOT-WARM(scanned)
W_words          a_code                 0  ['lines', 'code']          ok
W_words          a_words                0  ['lines', 'words']         NOT-WARM(scanned)
W_words          a_all                  0  ['lines', 'code', 'words'] ok
W_words          a_metrics              0  ['lines', 'code', 'words'] ok
W_words          a_lines_documents      0  ['lines', 'words']         NOT-WARM(scanned)
W_words          a_code_languages       0  ['lines', 'code']          ok
W_words          a_view_code            0  ['lines', 'code']          ok
W_words          a_view_documents       0  ['lines', 'words']         NOT-WARM(scanned)
W_words          a_view_both            0  ['lines', 'code', 'words'] ok
W_all            a_lines                0  ['lines']                  NOT-WARM(scanned)
W_all            a_code                 0  ['lines', 'code']          NOT-WARM(scanned)
W_all            a_words                0  ['lines', 'words']         NOT-WARM(scanned)
W_all            a_all                  0  ['lines', 'code', 'words'] NOT-WARM(scanned)
W_all            a_metrics              0  ['lines', 'code', 'words'] NOT-WARM(scanned)
W_all            a_lines_documents      0  ['lines', 'words']         NOT-WARM(scanned)
W_all            a_code_languages       0  ['lines', 'code']          NOT-WARM(scanned)
W_all            a_view_code            0  ['lines', 'code']          NOT-WARM(scanned)
W_all            a_view_documents       0  ['lines', 'words']         NOT-WARM(scanned)
W_all            a_view_both            0  ['lines', 'code', 'words'] NOT-WARM(scanned)
W_metrics        a_lines                0  ['lines']                  NOT-WARM(scanned)
W_metrics        a_code                 0  ['lines', 'code']          NOT-WARM(scanned)
W_metrics        a_words                0  ['lines', 'words']         NOT-WARM(scanned)
W_metrics        a_all                  0  ['lines', 'code', 'words'] NOT-WARM(scanned)
W_metrics        a_metrics              0  ['lines', 'code', 'words'] NOT-WARM(scanned)
W_metrics        a_lines_documents      0  ['lines', 'words']         NOT-WARM(scanned)
W_metrics        a_code_languages       0  ['lines', 'code']          NOT-WARM(scanned)
W_metrics        a_view_code            0  ['lines', 'code']          NOT-WARM(scanned)
W_metrics        a_view_documents       0  ['lines', 'words']         NOT-WARM(scanned)
W_metrics        a_view_both            0  ['lines', 'code', 'words'] NOT-WARM(scanned)
W_view_code      a_lines                0  ['lines']                  NOT-WARM(scanned)
W_view_code      a_code                 0  ['lines', 'code']          NOT-WARM(scanned)
W_view_code      a_words                0  ['lines', 'words']         ok
W_view_code      a_all                  0  ['lines', 'code', 'words'] ok
W_view_code      a_metrics              0  ['lines', 'code', 'words'] ok
W_view_code      a_lines_documents      0  ['lines', 'words']         ok
W_view_code      a_code_languages       0  ['lines', 'code']          NOT-WARM(scanned)
W_view_code      a_view_code            0  ['lines', 'code']          NOT-WARM(scanned)
W_view_code      a_view_documents       0  ['lines', 'words']         ok
W_view_code      a_view_both            0  ['lines', 'code', 'words'] ok
W_view_documents a_lines                0  ['lines']                  NOT-WARM(scanned)
W_view_documents a_code                 0  ['lines', 'code']          ok
W_view_documents a_words                0  ['lines', 'words']         NOT-WARM(scanned)
W_view_documents a_all                  0  ['lines', 'code', 'words'] ok
W_view_documents a_metrics              0  ['lines', 'code', 'words'] ok
W_view_documents a_lines_documents      0  ['lines', 'words']         NOT-WARM(scanned)
W_view_documents a_code_languages       0  ['lines', 'code']          ok
W_view_documents a_view_code            0  ['lines', 'code']          ok
W_view_documents a_view_documents       0  ['lines', 'words']         NOT-WARM(scanned)
W_view_documents a_view_both            0  ['lines', 'code', 'words'] ok
W_view_both      a_lines                0  ['lines']                  NOT-WARM(scanned)
W_view_both      a_code                 0  ['lines', 'code']          NOT-WARM(scanned)
W_view_both      a_words                0  ['lines', 'words']         NOT-WARM(scanned)
W_view_both      a_all                  0  ['lines', 'code', 'words'] NOT-WARM(scanned)
W_view_both      a_metrics              0  ['lines', 'code', 'words'] NOT-WARM(scanned)
W_view_both      a_lines_documents      0  ['lines', 'words']         NOT-WARM(scanned)
W_view_both      a_code_languages       0  ['lines', 'code']          NOT-WARM(scanned)
W_view_both      a_view_code            0  ['lines', 'code']          NOT-WARM(scanned)
W_view_both      a_view_documents       0  ['lines', 'words']         NOT-WARM(scanned)
W_view_both      a_view_both            0  ['lines', 'code', 'words'] NOT-WARM(scanned)

pairs held to serving: 47
cross-warm violations: 47
  - W_lines -> a_lines: NOT-WARM(scanned)
  - W_code -> a_lines: NOT-WARM(scanned)
  - W_code -> a_code: NOT-WARM(scanned)
  - W_code -> a_code_languages: NOT-WARM(scanned)
  - W_code -> a_view_code: NOT-WARM(scanned)
  - W_words -> a_lines: NOT-WARM(scanned)
  - W_words -> a_words: NOT-WARM(scanned)
  - W_words -> a_lines_documents: NOT-WARM(scanned)
  - W_words -> a_view_documents: NOT-WARM(scanned)
  - W_all -> a_lines: NOT-WARM(scanned)
  - W_all -> a_code: NOT-WARM(scanned)
  - W_all -> a_words: NOT-WARM(scanned)
  - W_all -> a_all: NOT-WARM(scanned)
  - W_all -> a_metrics: NOT-WARM(scanned)
  - W_all -> a_lines_documents: NOT-WARM(scanned)
  - W_all -> a_code_languages: NOT-WARM(scanned)
  - W_all -> a_view_code: NOT-WARM(scanned)
  - W_all -> a_view_documents: NOT-WARM(scanned)
  - W_all -> a_view_both: NOT-WARM(scanned)
  - W_metrics -> a_lines: NOT-WARM(scanned)
  - W_metrics -> a_code: NOT-WARM(scanned)
  - W_metrics -> a_words: NOT-WARM(scanned)
  - W_metrics -> a_all: NOT-WARM(scanned)
  - W_metrics -> a_metrics: NOT-WARM(scanned)
  - W_metrics -> a_lines_documents: NOT-WARM(scanned)
  - W_metrics -> a_code_languages: NOT-WARM(scanned)
  - W_metrics -> a_view_code: NOT-WARM(scanned)
  - W_metrics -> a_view_documents: NOT-WARM(scanned)
  - W_metrics -> a_view_both: NOT-WARM(scanned)
  - W_view_code -> a_lines: NOT-WARM(scanned)
  - W_view_code -> a_code: NOT-WARM(scanned)
  - W_view_code -> a_code_languages: NOT-WARM(scanned)
  - W_view_code -> a_view_code: NOT-WARM(scanned)
  - W_view_documents -> a_lines: NOT-WARM(scanned)
  - W_view_documents -> a_words: NOT-WARM(scanned)
  - W_view_documents -> a_lines_documents: NOT-WARM(scanned)
  - W_view_documents -> a_view_documents: NOT-WARM(scanned)
  - W_view_both -> a_lines: NOT-WARM(scanned)
  - W_view_both -> a_code: NOT-WARM(scanned)
  - W_view_both -> a_words: NOT-WARM(scanned)
  - W_view_both -> a_all: NOT-WARM(scanned)
  - W_view_both -> a_metrics: NOT-WARM(scanned)
  - W_view_both -> a_lines_documents: NOT-WARM(scanned)
  - W_view_both -> a_code_languages: NOT-WARM(scanned)
  - W_view_both -> a_view_code: NOT-WARM(scanned)
  - W_view_both -> a_view_documents: NOT-WARM(scanned)
  - W_view_both -> a_view_both: NOT-WARM(scanned)
```

### Correctness: break, partial answer stored

```
case                     cold   warm   only  warm source      only source  fresh   verdict
--------------------------------------------------------------------------------------------------------
default                     2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
summary                     2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
tree                        2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
types                       2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
extensions                  2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
largest                     2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
files                       2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
size-apparent               2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
size-allocated              2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
sort-time                   2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
sort-name                   2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
depth-1                     2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
scan-depth-2                2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
min-size                    2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
no-gitignore                2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
exclude-ignored             2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
one-filesystem              2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
analyze-lines               2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
analyze-code                2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
analyze-words               2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
analyze-all                 2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
languages                   2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
documents                   2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
view-code                   2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
view-documents              2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
view-code-documents         2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
ages                        2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
since-kind-file             2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
time-modified               2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED
volumes                     2      2      2  cold_scan        cache_only   stale   PARTIAL-STORED

answer mismatches: 0
mechanism failures (cache did not serve): 30
  - default: a partial scan was served from the cache
  - summary: a partial scan was served from the cache
  - tree: a partial scan was served from the cache
  - types: a partial scan was served from the cache
  - extensions: a partial scan was served from the cache
  - largest: a partial scan was served from the cache
  - files: a partial scan was served from the cache
  - size-apparent: a partial scan was served from the cache
  - size-allocated: a partial scan was served from the cache
  - sort-time: a partial scan was served from the cache
  - sort-name: a partial scan was served from the cache
  - depth-1: a partial scan was served from the cache
  - scan-depth-2: a partial scan was served from the cache
  - min-size: a partial scan was served from the cache
  - no-gitignore: a partial scan was served from the cache
  - exclude-ignored: a partial scan was served from the cache
  - one-filesystem: a partial scan was served from the cache
  - analyze-lines: a partial scan was served from the cache
  - analyze-code: a partial scan was served from the cache
  - analyze-words: a partial scan was served from the cache
  - analyze-all: a partial scan was served from the cache
  - languages: a partial scan was served from the cache
  - documents: a partial scan was served from the cache
  - view-code: a partial scan was served from the cache
  - view-documents: a partial scan was served from the cache
  - view-code-documents: a partial scan was served from the cache
  - ages: a partial scan was served from the cache
  - since-kind-file: a partial scan was served from the cache
  - time-modified: a partial scan was served from the cache
  - volumes: a partial scan was served from the cache
stale reference instants: 0
cases the snapshot served: 0 of 30
```

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
