# Upstream Gap Ledger for Embedding fdu (2026-11-30)

## Verdict

An embedder that keeps a large root open and serves a live file browser from it needs
three things from fdu: every re-query cheap, the entry stream incremental, and every
answer honest about what it omits.
On top of stack #228, fdu meets most of that.
The ledger below records 38 gaps, G1 to G38, where a caller of an opened root would
otherwise write workaround code, pay a full walk for a small change, or show an answer
fdu cannot vouch for.
Three are fixed by #219 and #220, the stack’s lowest open layers (G21, G22, G23); two
needed only a decision, which the maintainer made on 2026-11-30 (G13 under Q7, G17 under
Q8), and #230 states both rules; two fold into other items (G4, G10). Each of the rest
is phrased as a problem for any fdu caller and is an item in one of two plans, which own
the work, its order, and its decision; the maintainer decided every one by 2026-12-01,
and the semantics plan’s
[pull request map](../specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md#pull-request-map)
names the pull request that carries each:

- [Core efficiency and concurrency](../specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md):
  changes that keep every answer and make it cheaper.
- [Query semantics, change following, paging, and observation](../specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md):
  changes to what a read can ask for or return, with the
  [recommended order](../specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md#recommended-order-both-plans)
  and the
  [decisions](../specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md#decisions-both-plans)
  for both plans.

The motivating embedder is Metabrowser, whose Python inventory provider sets the
baseline below.
Its integration with fdu is being closed and will be rebuilt on the fixed
fdu, as Metabrowser’s plan
([jlevy/metabrowser#1003](https://github.com/jlevy/metabrowser/pull/1003), merged as
`1f362faf`) lays out, so its current composition is evidence, never a requirement: no
gap is assigned work that would serve only that composition.

## Revisions and Citation Keys

| Key | Ref | Commit |
| --- | --- | --- |
| `fdu@top` | `claude/metabrowser-up-3-reconciled-gaps` as of 2026-11-30, then the top of stack #228 (#218, #222, #224, #225, #226, #227, #219, #220) | `ffe42586` |
| `mb@main` | Metabrowser `main`, the Python provider | `c135618ae` |
| `mb@records` | Metabrowser `claude/mb-groundwork-1-records`, the integration retrospective and its measurements, under `docs/project/reviews/evidence/fdu-integration-2026-11-30/` | `c03b53ecf` |
| `mb@1003` | Metabrowser `main` at the base of jlevy/metabrowser#1003, the plan to rebuild its inventory backend on fdu (merged as `1f362faf` on 2026-12-02), which [review A](https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255) checked each need against | `f5cc74682` |
| `#215` | jlevy/fdu#215, the embedder’s proposed changes F1–F28 and joint decisions 1–12 | open |

Paths without a key are under `fdu@top`. The key is a snapshot: on 2026-12-01 the
stack’s lower six layers merged into `main` at `f7e82cf1`, the branch the key names
moved on with #220’s later review rounds, and seven layers, #230 to #235 and #242, now
sit above #220. Citations hold at `ffe42586`; the plans’ Item States carry where each
gap stands now. Every branch named `claude/*` was searched for the obvious markers of
each fix (`max_commits`, `ChangeDetail`, `on_moved`, `node_budget`, leaf-count fields, a
prefix predicate, `gil_used`, columnar accessors) before a gap was recorded as
uncovered.

## Probes

Each probe ran against `fdu@top`, built with
`cargo build -p fdu-core --features watch --tests`, `cargo build -p fdu`, and a debug
`maturin build` of the abi3 wheel installed in a scratch virtual environment.
The probe scripts are not committed; each row states its setup.

| # | Probe | Result |
| --- | --- | --- |
| P1 | Refresh an unchanged file, then a changed one | Unchanged: version 3 to 5 through **two state-only commits** (freshness `fresh` to `reconciling`, then `verified` and back to `fresh`), dirtying `.`, `d`, and `d/a.txt`. Changed: three commits |
| P2 | Discover a directory of 300 files | Default batch: one commit of 300 changes, `all_dirty=True`. `batch_size=64`: commits of 64, 64, 64, 64, and 44, none all-dirty |
| P3 | `rm -r` that directory, then `refresh(["big"])` | One commit of 301 `Removed` changes, `all_dirty=True`, plus two state-only commits |
| P4 | One read of 17 `Lookup`s | `OpenedIndexLimitError: read request contains 17 projections; limit is 16` |
| P5 | Flat page over `a\b.txt`, `a%c.txt`, and `a]d.txt` | Portable paths `a%25c.txt`, `a\b.txt`, `a]d.txt`: the backslash is not escaped |
| P6 | Open a root over Metabrowser’s shipped `recommended-file-types.toml` (`mb@main`) | Opens; `b.min.js` classifies as logical `.min.js`, kind `javascript`. #218 reads schema 5 |
| P7 | A directory outside any repository holding `.gitignore` files (command line) | fdu ignores `x.log`, `proj/trace.log`, and `proj/build/**`, while `git status` reports no repository. `proj/` itself is not ignored |
| P8 | The same tree after `git init`, served from `proj/`, with a new `proj/z.log` | git ignores `proj/z.log` through the root’s `*.log`; fdu, serving `proj/`, does not |
| P9 | Observed open as an unprivileged user with `a/locked` at mode 000 | Opens and reaches `watching` with coverage `partial` (inaccessible). `RollUp("a")` is 1 file and 5 bytes with nothing marking a lower bound; the `Tree("a")` page is `complete=True`, with row `a/locked` at `children_complete=False`; `Lookup("a/locked/inner.txt")` is unknown (inaccessible). After `chmod 755`, `inner.txt` appears and coverage becomes complete without a write inside (Linux, inotify) |
| P10 | Opened `recent` report, limit 1, over an old unignored file and a newer file under an ignored `node_modules/` | Returns `node_modules/dep.js`: ignored entries are not ranked last |
| P11 | `dir(fdu.opened)` | Only `UTC` and `_ENTRY_KINDS`: no bound is exported |

Nothing was probed on macOS or Windows, and the inotify watch-limit path was read, not
run, because exhausting `fs.inotify.max_user_watches` affects the whole host.

## The Baseline: How the Embedder Keeps Views Live

Metabrowser’s Python provider is the behavior a rebuilt integration is measured against.
Where fdu’s rule is the better design, the integration adapts to it (Q7, Q8); where the
provider’s is better, fdu changes (Q9). Paths in this section are under `mb@main`.

- **One change feed.** Every retained-state write becomes one batch of canonical dirty
  paths, the paths of retained files that became directories or symlinks, and dirty
  query kinds. Past 1,024 paths the batch is all-dirty (`contract.py:98`,
  `python_inventory.py:4479`). The walker emits 256 operations at a time
  (`settings.py:136`), so discovery never reaches that bound; a directory removal emits
  one path per removed entry, so removing more than 1,024 entries is all-dirty there
  too.
- **One bundled reread.** The browser’s event stream rereads every dirty path in a
  single read of up to 1,024 entry queries (`events_route.py:493-497`,
  `contract.py:102`) and sends upserts and removes.
  A reset, an all-dirty batch, or any unknown presence ends the stream and makes the
  browser rebuild from a snapshot (`events_route.py:481-486, 509-514`).
- **Aggregates re-queried.** Roll-ups, trees, recent files, and root tallies are fetched
  again when a change touches their path.
  Most of those re-queries are full passes in Python too; two are incremental: the
  roll-up reuses per-directory subtree aggregates and evicts only the changed ancestor
  chain, and the root summary reuses a memo while the version moves.

So a caller needs each re-query cheap and the entry stream incremental.
It does not need a general delta API, which matches fdu’s design: the journal is “reread
guidance, not an application row replica” (`fdu-engine-architecture.md`).

## Per-View Incremental Update on `fdu@top`

| View | How fdu answers | Cost of one update | What remains, with its gap |
| --- | --- | --- | --- |
| Entry | `Lookup` per dirty path from each commit’s `impact.dirty_paths` (exact paths plus every ancestor) | Incremental, O(depth) per path | One read holds at most 16 lookups (G1). All-dirty past 256 paths, counting ancestors (G2). Polls are unbounded and decoded per change (G3) |
| Directory | `Tree` and `Continue`, output-bounded over the maintained child order | Incremental through the entry stream; a full listing pages | A page chain fails on any commit (G6; U9 lands before the rebuild, Q24) |
| Catalog | `Flat` and `Aggregate`, at most 4,096 rows per page | Incremental through the entry stream; a bulk listing pages and fails under churn | G6, whose fix, U9, lands before the rebuild (Q24): the embedder’s catalog asks for pages of `budget.max_files` rows (`mb@1003`: `events_route.py:1430`); a filtered view cannot test dirty paths against its selection (G5) |
| Filtered tree | `Report(tree, selection)`: one walk, complete or refused at its limit | A full walk per re-query | Cost (G27, G30, G31); one selection model (U1); symlinks listed when a selection names them, U3’s strict fix, which lands before the rebuild because some of the embedder’s filters keep symlinks, such as one that only hides ignored files (Q24; `mb@1003`: `python_inventory.py:2669-2675`) |
| Grouped tree | One report per group, so one walk per group | One walk per group | U2, a group tally (G15), a cost item (Q24); U11 if measured. A symlink is in no type group, and the embedder’s grouping, which puts every symlink in `other` (`mb@1003`: `python_inventory.py:2585-2586`), changes to match (Q25) |
| Roll-up | `Report(tree, extensions, types)` over the root, or a subtree once U6 lands | A full subtree walk, where the Python provider is incremental | U6, the node budget, U4 (G29). The per-directory raw-extension and semantic tallies fdu already maintains (`index.rs:248-256, 848-851`) are read by no projection. A folder’s dominant key (U10) stays parked: the embedder drops its per-directory treemap coloring under fdu (Q18), and with it the order of equal-sized folder cells by type (`mb@1003`: `treemap-layout.js:244` colors a folder by `dominant_ext`, and `:257` orders cells of equal value by it) |
| Navigation | Summary and raw extensions maintained; types walked; one summary per recency window | Several walks per read | U4, which lands before the rebuild because the embedder’s shell reads navigation at startup through the root `/api/tree`, and `/api/index/meta` and `/api/capabilities` also read it (Q24; `mb@1003`: `app.js:1963`, `server.py:3326-3341`, `events_route.py:1049-1064, 1566, 1591`); A3; G15, a cost item (Q24). The semantics plan reads Q24’s U4 as its view level, as the maintainer confirmed on 2026-12-02 |
| Recent | `Report(recent)`: a walk with bounded selection after #227, native paths | Re-query, a walk | Ranking (G9), U1’s portable rows, A3’s descent; G11, which lands before the rebuild because the embedder’s recent view includes ignored files and marks their ignored folders (Q24; `mb@1003`: `server.py:3044`, `recent.py:47`) |
| Diagnostics | `Diagnostics` and `state()` | Constant | Bounds are not exported (G35) |

The journal is exact (`EffectiveChange`, `engine_contract.rs:1590`) and keyed by native
`PathBuf`. It carries no portable path, ignored flag, or classification on `Inserted` or
`Updated`, so every change needs a reread, which is the design and is cheap once G1
lands.

## The Ledger

Size: S is one small pull request, M several days, L a week or more.
“Strict” is an improvement for every caller with no rule changed; “design” needed the
maintainer’s decision, numbered Q1 to Q25 and all decided by 2026-12-01, in the plans’
[decisions](../specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md#decisions-both-plans).

### A. Change Stream and Incremental Updates

| # | Gap | What any caller sees | Cause in fdu | Plan item and bead | Size | Kind |
| --- | --- | --- | --- | --- | --- | --- |
| G1 | No batched lookup (#215 F5) | A follower rereads every dirty path, but a read of 17 lookups is refused (P4), so a larger reread splits into reads at different versions | `MAX_READ_PROJECTIONS = 16` (`engine_contract.rs:769`); `Lookup` takes one path (`:943`) | Semantics plan G1, `fdu-x510` | S | Strict |
| G2 | Dirty paths count ancestors and stop at 256 (#215 F7, decision 9) | Removing or renaming about 250 entries, or a `.gitignore` edit that reclassifies them, is one all-dirty commit, so every follower rebuilds from a snapshot (P3). Discovery stays under it only with `batch_size` at about 200 or less (P2) | `MAX_DIRTY_PATHS = 256` (`engine_contract.rs:1696`); ancestors count toward it (`index.rs:7198-7219`) | Semantics plan G2, `fdu-toux`; decided (Q4) | M | Design |
| G3 | Unbounded change polls | A poll returns every retained commit, decoded per change with the GIL held: about 26 µs per change, 775 ms to follow discovery at 51k entries and 2.6 s at 301k | `ChangeRequest` has only `after` and `timeout` (`engine_contract.rs:1197-1202`) | Core plan item 6, `fdu-bxrr`; after the public-types step (Q3, decided) | S–M | Strict |
| G4 | Impact-only polls drop kind transitions | A follower keyed by kind learns that a file became a directory or symlink only from commit bodies, which an impact poll omits | `engine_contract.rs:1590-1660` | Folded into G2: the path is in the impact, and its `Lookup` answers the new kind | — | — |
| G5 | No selection-evaluating reread | A caller keeping a filtered view current must reimplement selection or rerun a full `Flat` scan per version | `Lookup` takes no selection | Semantics plan G5, `fdu-1hva` | S | Strict |
| G6 | Continuations fail on any commit (#215 F26, decision 1) | A complete paged listing cannot finish while discovery or observation commits, so callers retry whole assemblies | `ContinuationStale` (`read.rs:134`); `fdu-engine-architecture.md` paging rules | Semantics plan U9, `fdu-ciw9`; decided (Q5); lands before the rebuild (Q24) | M | Design |
| G7 | A change wait cannot be cancelled (#215 F25) | A cancelled async bridge waits out its own timeout, so callers poll with short timeouts | The wait wakes only on a commit, close, or timeout (`opened/journal.rs:121-140`) | Semantics plan G7, `fdu-ete1`; #232 | S | Strict |
| G8 | A no-op refresh moves the version twice | Each refresh that finds nothing changed invalidates version-keyed caches and pins twice (P1) | The refresh brackets freshness in two state-only commits; the test checks only that no fact commit happens (`opened.rs:5781-5795`) | Semantics plan G8, `fdu-37a3`; #233 | S | Strict; session goldens change |

### B. Semantics

| # | Gap | What any caller sees | Cause in fdu | Plan item and bead | Size | Kind |
| --- | --- | --- | --- | --- | --- | --- |
| G9 | `recent` does not rank ignored entries last | A newer ignored file, such as a fresh dependency install, outranks the caller’s own work (P10). A caller wanting its own work first runs `ignored=exclude` and `ignored=only` and merges them, doubling the walk and the charge | The row order has no ignored key (`query_report.rs:5148-5200`), though the architecture’s ranked-recency contract demotes ignored entries “in every branch” of the `recent` view with no sort chosen | Semantics plan G9, `fdu-lzxo`; decided (Q2; `--sort` strict, 2026-12-01); #235 | S | Design: the command line’s `--view recent` output, with no `--sort`, changes where ignored files are newer |
| G10 | No literal path-prefix predicate | A caller holding a path prefix as a string must translate it into anchored globs, escaping every glob metacharacter and every way an escape can continue | No prefix predicate; U6’s `under` names a directory only | Folded into U6, `fdu-uan9`; decided (Q1) | S | Strict |
| G11 | Rows do not say which ancestor makes them ignored | A caller that shows why a row is ignored looks up its ancestors in a second read and validates that read against the journal | Rows carry only their own `ignored` (`query_report.rs:1380`) | Semantics plan G11, `fdu-u5x5`; decided (Q12); lands before the rebuild (Q24) | S | Design: replaces a non-goal in bounded form |
| G12 | A POSIX backslash is not escaped (#215 F2, decision 6) | `a\b.txt` keeps its backslash (P5): a portable path then holds a Windows separator, and fdu’s own ancestor-name validation refuses any value holding `\`, so such a directory cannot be named in a filter. A provider that escapes it orders pages differently whenever a sibling has a byte from 0x26 to 0x5B at that position | `push_text` escapes only `%` (`opened/read.rs:1131-1143`) | Semantics plan G12, `fdu-q4qg`; decided (Q9) | M | Design, breaking |
| G13 | Ignore rules outside any repository | fdu applies every `.gitignore` at or below the root, with no repository detection (P7); git applies none outside a repository | A documented rule (`control.rs:9-19`); an opened root always reads controls | Semantics plan G13–G14, `fdu-qxjo`; decided (Q7); #230 states the rule | — | Decision only |
| G14 | Ignore rules above the root (#215 F21, decision 8) | Serving a repository subdirectory yields a different ignored set from git’s (P8) | Nothing above the root is read (`control.rs:9-12`) | Semantics plan G13–G14, `fdu-qxjo`; decided (Q7) | M | Design |
| G15 | No group tally | A caller can select by registry group (U2) but not tally by it, so it folds `types` rows into groups by parsing the registry itself | `types` and `families` views only | Semantics plan G15, `fdu-xgkg`; decided (Q19); a cost item that can follow, since U2 answers each group’s tally as one `summary` report (Q24) | S | Design: a new view |
| G16 | No per-directory subtree completeness (#215 F6) | Totals over an unreadable descendant are lower bounds that do not say so: `a` reports 1 file and `complete=True` while `a/locked` is unreadable (P9). A caller must withhold every total until the root completes, which never happens with one unreadable directory, or show lower bounds as exact | `RollUpSummary` has no completeness (`index.rs:216-239`); `children_complete` covers only a directory’s own listing (`engine_contract.rs:922`) | Semantics plan G16, `fdu-0gyj` | M | Strict |
| G17 | Work-budget edge | fdu stays complete when the work limit is reached without a refusal; a provider that stops at `>=` reports incompleteness at the same budget | Deliberate: a projection “remains complete until additional admissible work is actually refused” (`fdu-engine-architecture.md`) | No fdu work; decided (Q8); #230 states the rule | — | Decision only |
| G18 | Planned semantics | Symlinks missing from the tree (U3), emptiness needing a probe (U8), selection by classification (U2), one selection model and portable rows (U1), the extension level (U4), a node-budget tree, subtree scope (U6) | — | Semantics plan Phases 1 and 2; U3’s strict fix and U4 land before the rebuild (Q24), U4 as its view level by the semantics plan’s reading, as the maintainer confirmed on 2026-12-02; a symlink is in no type group and is listed and counted on its own (Q25) | M–L | Mixed |

### C. Observation

| # | Gap | What any caller sees | Cause in fdu | Plan item and bead | Size | Kind |
| --- | --- | --- | --- | --- | --- | --- |
| G19 | Observer loss makes the root `failed` (#215 F3, decision 7) | A root whose discovery completed becomes unusable when its watcher dies, though its data is valid as of its version and `refresh` still works | `ObservationTransition::Failed` sets `LifecyclePhase::Failed` (`index.rs:3263-3268`; `opened.rs:574-586`) | Semantics plan G19–G20, `fdu-61o0`; decided (Q6) | S–M | Design |
| G20 | An observed open fails on any non-refusal watch error | An inotify watch limit (`ENOSPC`), `EMFILE`, or a refusal under kqueue or a link-following scope fails `open`, so a caller reopens unobserved | `Watcher::for_scope(..)?` (`opened.rs:713, 755`); `WatchPlan::cover` (`watch.rs:303-313`) | Semantics plan G19–G20, `fdu-61o0`; decided (Q6) | S | Design |
| G21 | A directory that arrives after the watch limit is exhausted is silently unobserved | It is relisted once and never watched, while the root reports `watching` and `fresh` | #219 escalates the registration error without recording it for retry (`watch.rs:492-516`); #220 retires the observation gap once reconciliation reads past it (`index.rs:3474-3500`). Read, not probed | Fixed on #220 after `fdu@top` (`c676f62d`, `fdu-30of`): a failed registration stays reported until it is watched | S–M | Strict |
| G22 | Watch refusals below the root | — | — | Fixed by #219 on Linux inotify for scopes that follow no link (P9). kqueue and link-following scopes still fail, which is G20 | — | — |
| G23 | A link to a directory shared its target’s watch | — | — | Fixed by #219: the native watcher follows a link only where the scope does (`watch.rs:593-616`) | — | — |
| G24 | A directory made readable on macOS or Windows | Its contents wait for an unrelated change inside it, or a refresh. Linux works after #219 (P9) | `fdu-engine-architecture.md`, Native Observation | Semantics plan, `fdu-e5z2` | S–M | Strict |
| G25 | No remote-filesystem detection or polling backend (#215 F20, F28, decision 12) | On NFS, SMB, FUSE, or bind mounts, missing native events leave fdu silently stale; a caller’s own poller feeding `refresh()` would be a second watcher, which the contract forbids | Observation never consults the filesystem type, though `capacity.rs` reads the mount table. `fdu-rhu3` was closed as implemented, but no polling backend exists on `main` or the stack | Semantics plan G25, `fdu-njx8`; decided (Q20) | S–M, then M | Design |
| G26 | A panic is a `BaseException` and poisons the root | A caller’s per-root error handling must catch `BaseException` | `fdu-py/python/fdu/opened.py:1450-1456` (documented) | Semantics plan G26, `fdu-e0dm`; decided (Q21); #234 | S | Design |

### D. Cost

| # | Gap | What any caller sees | Cause in fdu | Plan item and bead | Size | Kind |
| --- | --- | --- | --- | --- | --- | --- |
| G27 | A walking report holds the index guard | A commit waited 764 ms to 6.8 s behind walking reads | `read_with` holds the guard for every projection (`read.rs:33`) | Core plan item 1, `fdu-p7q1`: work on `claude/wip-wt-fdu-lock` (`74cb3350`), based on `main` | L | Strict |
| G28 | Work ceiling | Filtered reports are refused above about 500k entries; unfiltered multi-view reports above about 333k | #224 charges a filtered report two passes where directories can match (`read.rs:412-421`) against `MAX_PAGE_WORK` (`engine_contract.rs:773`); unfiltered views charge a pass each, and `extensions` is charged its entries though it reads the interned tally (`read.rs:425-455`) | Partly #224, merged (`fdu-me3z`, review fixes `fdu-izps`; follow-up `fdu-5ao5`); core plan A3; decided (Q10) | S–M | Design |
| G29 | A roll-up tree costs a walk | 1.0–1.4 s at 51k entries and 13 s at 301k, 10 to 30 times the Python provider’s incremental roll-up | The report walks the subtree; the maintained per-directory tallies are read by no projection | Semantics plan U6, U4, node budget; decided (Q15, Q16); U4 lands before the rebuild (Q24) as its view level, as the maintainer confirmed on 2026-12-02 | L | Design |
| G30 | Several filtered reports take several walks | Eight filtered reports in one read took 3.5 s at 301k after #227 | One walk per report projection | Core plan A3, `fdu-6wo3`; U11 (`fdu-9zjw`) waits for a measurement, by decision (Q14) | M | Strict |
| G31 | The rest of the selected-walk cost | Glob matching allocates per component (56% of a `tree` with `include`); `ignored=exclude` adds passes; a filtered `recent` builds a row per listed entry | `query_glob.rs` is unchanged by #227 | Core plan A7: `fdu-uat2`, `fdu-gz6f` | S–M | Strict |
| G32 | Binding cost per row | Per-row Python objects for every page row | Rows are objects | Rows as tuples, #226 (`fdu-6cmy`); the columnar accessor (`fdu-g20s`) waits for a second caller, by decision (Q18) | M | Strict |
| G33 | Memory, 733 B/entry | 220.8 MB at 301k entries | Names and paths stored several times, arena slack, an unread recency order | Core plan item 5: A6 `fdu-5d6e` (`8ef2db2d`), A5 `fdu-xp09` (`a20034c3`), A4 `fdu-moka` (work on `claude/wip-wt-fdu-mem`, `39b5d892`), A3 `fdu-6wo3` | M–L | Strict |
| G34 | Opened discovery on macOS | Opened discovery lists through portable `read_dir` and a stat per entry everywhere but glibc Linux; unmeasured on macOS | `scan.rs:1664-1714`; the `getattrlistbulk` reader serves one-shot scans only (#215 F16) | Core plan item 7, `fdu-5ymf` | M | Strict |

### E. Surface and Packaging

| # | Gap | What any caller sees | Cause in fdu | Plan item and bead | Size | Kind |
| --- | --- | --- | --- | --- | --- | --- |
| G35 | Bounds are not exported (#215 F24) | Python callers hardcode 16, 4,096, 1,000,000, 256, 64, and 1,024 (P11) | `fdu.opened` exports no bound (P11); the native module exports only the one-shot watch interval’s, `MIN_` and `MAX_WATCH_INTERVAL_SECONDS` (`fdu-py/src/lib.rs:1576-1577`) | Semantics plan G35, `fdu-bosc`; #231 | S | Strict |
| G36 | No free-threaded wheel; the sdist failed on new Rust | A free-threaded interpreter builds the sdist, which failed on Rust 1.100 | `abi3-py312` only (`fdu-py/Cargo.toml:34`) | The release-packaging plan: `fdu-q81h`, whose sdist fix #236 merged into `main` (`fdu-470s`: the pinned Rust 1.100 is the floor, and the sdist builds on every stable Rust), and `fdu-8fu0` (free-threaded wheels) | M | Strict |
| G37 | `prioritize` limits (#215 F4) | At most 64 paths, each call replaces the set, and no depth, so a chunked list keeps only its last chunk | `opened.rs:37, 312-317` | Semantics plan G37, `fdu-4oti`; decided (Q22); #230 states the replacement rule | S | Design (minor) |
| G38 | Registry classification profile (#215 F1, decision 5) | A presentation-only registry change still needs an fdu release; #218 reads schema 5 (P6) | `classify/file_rollup_manifest.rs` | Semantics plan G38, `fdu-3j0w`; decided (Q23) | S–M | Design |

## Measured Costs and Their Status

| Measured cost | On the stack (`fdu@top`) | Remaining gap |
| --- | --- | --- |
| Whole rows built before selection | Fixed by #222 (A1): counting 300,002 files went from 358 to 48 ms. #225 (A2) leaves two allocations per row | None |
| Selected `Report` walks, 6,400–19,300 instructions per entry | Partly, by #227: the control lookup per directory, paths spelled in place, bounded `recent`, `largest`, and `files` selection without a full sort, interned extension buckets | G30, G31 |
| Roll-up, 10 to 30 times the Python provider | Not fixed | G29 |
| Grouped trees, 2.5 to 5 times | Partly (#227) | G30, G15 |
| Navigation after a change, 2.5 to 4 times | Partly (#227) | G30, G15 |
| Recent, 2 to 5 times | Partly (#227) | G9 doubles the walk until #235 lands; A3 |
| Filtered tree, about 1 time (up to 1.5 times slower on recency or size) | Partly (#227) | G31 |
| Binding: 897 ms against 91 ms in process | Partly, by #226; change batches are still dictionaries | G32, G3 |
| Read-guard stalls | Not on the stack | G27 |
| Work ceiling | Partly, by #224 | G28 |
| Memory, 733 B/entry | Not on the stack | G33 |
| Journal follow, 26 µs per change | Not fixed | G3 |
| `open` blocking on watch registration: 1.45 s plus up to 1.5 s of reconciliation | Not fixed; the Python provider’s watcher does the same | Listing-derived registrations (`fdu-eru0`) |
| macOS discovery throughput | Not fixed | G34 |

These figures are the integration retrospective’s (`mb@records`), measured on synthetic
trees under load.
They locate causes; none is a recorded performance-loop result, and the
stack’s pull requests claim only the allocation and instruction counts their tests
guard.

## What This Ledger Did Not Cover

- **Platforms:** no probe ran on macOS or Windows.
- **#215 items outside the probes:** F18 (deterministic test seams in `fdu-py`), F19
  (the conformance packet, `fdu-ekga`), F22 (retained versions, a fallback only), F23 (a
  wheel SBOM), and F27 (a differently spelled path on a case-insensitive volume).
  F27 is the one that could change an answer: it should be probed on such a volume
  before a caller refreshes by path there.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
