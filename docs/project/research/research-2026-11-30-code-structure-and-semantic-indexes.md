# Research: Code Structure, Symbols, and Semantic Indexes

**Date:** 2026-11-30

**Author:** fdu project, with Claude Code and delegated source surveys

**Status:** Complete research; implementation proposed.
No engine behavior changes with this document.
Revised the same day after an independent design review (review A on PR #229), which
corrected the size figures, the cache and placement claims, and the recommended order,
and again for the decision to move fdu’s minimum Rust to 1.100, which settles where the
native front ends can live.
After that, the maintainer chose [Option F](#option-f-fdu-owned-streaming-scanners),
small fdu-owned scanners with the parsers kept as test oracles; the
[plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md) carries it.
The findings and options below are kept as researched.

## Overview

fdu counts files, bytes, and code, comment, and blank lines per file and per directory,
for 15 languages, 16 once the plan’s first layer adds Lean.
This brief asks how to go up a level, for two use cases:

1. **Treemap-ready rollups.** Every directory and file with its file count, bytes, and
   code lines, exported compactly enough that another program can draw a treemap sized
   by any of the three and colored by language.
2. **Code structure.** The modules, types, classes, functions, and docstrings inside
   each file, with the edges between them where they can be found (imports, calls, type
   references, inheritance), exported as concise, normalized JSON so that separate tools
   can draw call graphs, type-dependency graphs, and structure views.

Python, TypeScript, Rust, and Lean 4 are the required languages, with a path to more.
Speed is the governing constraint: a design that gives up fdu’s walk speed, per-file
cache, or incremental update is not acceptable, though cross-file semantics may be batch
work if that is much simpler.

The short answers:

- **The treemap case starts as an answer-model change.** Today’s JSON gives one content
  metric per run, as `sort_value`, and the tree view serializes none.
  Rows that carry every requested metric need new roll-up state (per-population content
  totals, a per-directory language mix), not a new analyzer.
  The rows are verbose too, but most of their size is fields a treemap does not need: a
  [field projection](#treemap-rollups-from-fdu-today) is the large saving, and a
  columnar layout of the same answer saves far less.
- **Code structure splits by cost, but not cleanly by cache.** Per-file facts
  (definitions, docstrings, imports and calls as written) have the shape of fdu’s
  per-file content records.
  The content cache, though, holds one analyzer set per root, so a structure analyzer
  and line counts would evict each other.
  That has to be decided before structure is cached.
  Resolved facts (which definition a call reaches, inherited types) depend on other
  files and on project configuration, so they are batch artifacts.
  fdu should compute the first and import the second.
- **Language servers are the wrong substrate for bulk extraction.** The protocol has no
  whole-project request, so a dump is a request per file for symbols and per symbol for
  references, each costing server work, against servers that hold 4 to 16 GB on large
  repositories. This verdict is argued from the protocol and published figures; the
  [SCIP spike](#next-steps) measures it.
  Offline indexes in SCIP are the batch route.
  LSP fits a live, opened root later.
- **With fdu moving to Rust 1.100, the native front ends can live in `fdu-core`.** oxc,
  the ruff parser, and rust-analyzer’s syntax crate need Rust 1.98, so the move removes
  the minimum-version obstacle, and they are pure Rust, so they pass the cross-target
  checks that a C build would break.
  Their cost is weight and churn: 129 crates fdu does not use today, and weekly breaking
  releases. tree-sitter still compiles C, so it is the extension path for other
  languages, not the core of the required four.
  A sibling tool on `fdu-core` remains the alternative if that weight should stay out of
  fdu.
- **Small fdu-owned scanners avoid that cost, and were chosen.** fdu’s line counter
  already lexes strings, comments, raw strings, heredocs, and regular expressions for 15
  languages; adding a nesting stack and declaration recognition per language finds
  definitions, docstrings, and imports accurately enough for rollups and pictures, in
  the same 64 KiB streaming pass, cached per file, with no dependency.
  The native parsers become accuracy oracles in a harness outside the engine.
  See [Option F](#option-f-fdu-owned-streaming-scanners) and the
  [plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md).
- **Lean is the outlier.** fdu does not recognize `.lean` files at all, no Rust parser
  exists, and the tree-sitter grammar is unproven; but Lean’s own `.ilean` files hold a
  declaration-level reference graph and ship in Mathlib’s cache, so Lean’s semantic tier
  is cheaper than its syntactic one.
  An [epic](#next-steps) adds Lean to the counter now; its structure work joins the
  structure tier.
- **Editors already solved fast per-file structure.** Zed draws its outline from
  tree-sitter queries, not the language server, and JetBrains answers project symbol
  search from per-file stub indexes built from each file alone.
- **Metabrowser is the first consumer, through an opened root, not a report.** Its plan
  rules out parsing fdu reports, and an opened root runs no analyzers.
  Code-line treemaps there need a rollup projection and a content tier at an opened
  root, which is engine work of its own, tracked separately from the report changes.

## Questions to Answer

1. Can fdu’s output drive treemaps by files, bytes, and code lines today, and what is
   missing?
2. Which tiers of code-structure data exist, what does each cost, and which fit fdu’s
   speed and per-file cache?
3. Are LSP-based stacks fast enough, and in which mode: incremental or batch?
   How do editors such as Zed show structure before a server answers?
4. For Python, TypeScript, Rust, and Lean, what is the best structural source and the
   best semantic source?
5. What should the export look like for visualizers?
6. What do Metabrowser’s treemap and Lean support require of fdu?

## Scope

This brief continues a line of work and does not repeat it.
The [content-metrics research](research-2026-08-12-fast-file-content-metrics.md)
designed the analyzer ladder; the
[codebase analysis brief](research-2026-09-26-codebase-analysis.md) fixed the counter
and the ignored populations; the
[source-line counters survey](research-2026-09-29-sloc-tools-survey.md) measured fdu
against scc and tokei and holds the language-coverage and cold-path speed gaps.
Read them for line counting; this brief starts where they deferred structure.
The [research index](README.md) lists the whole line.

**Included:**

- fdu 0.6.0 machine output, measured on this repository.
- Syntactic tools: tree-sitter and its grammars, Universal Ctags, ast-grep,
  repository-map tools, and tree-sitter metrics crates.
- Rust-native front ends: oxc, swc, biome, the ruff and ty crates, rust-analyzer’s
  crates, `syn`, and tsrs.
- Language servers and their Rust crates; offline index formats (SCIP, LSIF, Kythe,
  Glean, stack-graphs, CodeQL); Lean’s own outputs.
- How Zed, Helix, Neovim, JetBrains IDEs, Sublime Text, and VS Code get structure
  without a server.
- Interchange and visualization formats, with a local size measurement.
- Metabrowser at `32575b5` (2026-11-30): its treemap, File Rollup Format v0.1, and Lean
  plan.

**Excluded:** prototypes, parser throughput on a common corpus (the
[first step](#next-steps)), cost estimates, complexity scores, and Git history.

Versions, dates, and minimum Rust versions were read from crates.io, GitHub releases,
and primary documentation on 2026-11-30; the surprising ones were checked twice.
Figures marked *unpublished* have no primary source and must be measured before a
decision relies on them.

## Findings

### Treemap Rollups from fdu Today

A treemap needs, for every directory and file, a parent, a name, the sizing values, and
a color key. fdu 0.6.0 can supply most of this:

```shell
fdu PATH --view list --analyze=code --sort code_lines --format json --limit all
```

Each row has `path`, `kind`, `files`, `bytes`, `allocated`, `ignored`, the file’s
`classification` (type and family, which give a color), and `sort_value`, the code lines
of the file or of the directory’s subtree.
On this repository that run took 0.55 s for 1,470 rows.

Five things are missing:

- **One content metric per run.** `sort_value` holds whichever metric the rows were
  sorted by. Comment and blank lines, or code lines and words together, need separate
  runs and a join by path.

- **The tree view drops it.** `--view tree --sort code_lines` orders nodes by code lines
  but serializes no metric on them, so a nested consumer must rebuild the hierarchy from
  list paths.

- **Tree file nodes carry no classification**, so a tree consumer cannot color by
  language either.

- **No language mix per directory, and one population per metric.** A file row has its
  type; a directory row has no per-language breakdown, which a treemap needs to color a
  directory it does not expand.
  Under `--ignored=include` a directory row carries one `sort_value` and no ignored
  share of it. Both are new roll-up state: the engine’s content roll-up holds one total
  per directory today (`ContentRollUp` in `content_index.rs`).

- **Size.** The rows average 763 bytes, because every row repeats about 20 keys, several
  time fields, and the full path.
  Re-encoding the 1,477 rows separates three effects
  ([script](../../../explorations/code-structure/report_row_sizes.py),
  [result](evidence/code-structure-encodings-2026-11-30.md)):

| Encoding of the 1,477 rows | Raw | gzip -6 |
| --- | ---: | ---: |
| fdu 0.6.0 list JSON as written (indented) | 1,127,417 B | 74,551 B |
| Same JSON, whitespace removed | 727,165 B | 68,015 B |
| Same answer, every field, columnar | 395,451 B | 59,053 B |
| Six fields (path, kind, bytes, files, code lines, file type), row objects | 213,645 B | 25,522 B |
| Six fields, columnar | 129,523 B | 21,652 B |

The 8.7-times gap from the first row to the last is 1.55 times from indentation, 3.4
times from dropping every field but six, and 1.65 times from layout.
A compact format that serializes the same answer must keep every field, so against
compact JSON it saves about 1.8 times raw and 13% gzipped.
The large lever is a **field projection**: the caller asking for the six fields it
needs, which is part of the request, not of the format.
Metabrowser’s positional file entries are such a projection.
These are one measurement on one repository, not a benchmark.

The Rust API reaches one per-directory content total through queries.
A second request serves from the content cache only when it names the same analyzer set
as the first; a different set reads every file again ([Key Insights](#key-insights)).

### What Metabrowser’s Treemap Requires

Metabrowser plans to replace its Python inventory with fdu
([its provider plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-08-23-inventory-provider-refactor-and-fdu-adoption.md)),
so its treemap is the first consumer to design for.
From its source:

- **Sizing and color.** The treemap sizes rectangles by bytes or by file count and
  colors them by file-type family, with hues taken from GitHub linguist colors.
  It has no code-line sizing yet.
- **A node budget, heaviest first.** One rollup emits at most a budget of nodes, 4,000
  by default, expanding the heaviest folders first to a depth of 3 by default and 12 at
  most. An unexpanded folder carries `children: null` with full-subtree totals, and a
  capped folder carries a `rest` bucket.
  Its settings record why: at 4,000 nodes on a 35,790-file repository the response was
  0.76 MB of JSON, 0.09 MB gzipped, built in about 23 ms.
- **A compact encoding.** With `encoding=compact`, a folder’s files arrive as positional
  entries, `[name, size, mtime, ext, gitignored]`, instead of objects, which roughly
  halves the response (0.79 MB to 0.43 MB at 4,000 nodes).
- **Populations.** Every directory node carries total and unignored files and bytes, so
  the Show ignored toggle never refetches.
- **Progressive state.** A node is `pending` or `complete`, so the map lays out whatever
  is indexed so far.
- **File Rollup Format v0.1.** Its
  [format](https://github.com/jlevy/metabrowser/blob/main/docs/project/architecture/file-rollup-format/file-rollup-format.md)
  separates type definitions, classification, and conserved rollups.
  Each row carries named populations, each a measure object with required `files` and
  `bytes`, and “additional nonnegative integer measures belong in the same measure
  object”. The format requires every measure to be conserved, so additive metrics such as
  code lines can join files and bytes without a new format version, while fdu’s pooled
  estimates (`document_words`, `pages`), which
  [do not partition](../architecture/fdu-design-principles.md#a-roll-up-partitions-what-it-reports-on),
  cannot. fdu’s type rules already use the same `[[kind]]` manifest shape.

**How Metabrowser will reach fdu.** Its
[provider plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-08-23-inventory-provider-refactor-and-fdu-adoption.md)
lists calling the fdu command line or parsing fdu reports as a non-goal.
It consumes fdu through the Python package and an opened handle (`read`, `changes`,
`refresh`, `prioritize`, `close`), and its treemap comes from a rollup query on that
handle. Two consequences follow:

- **A new report format never reaches it.** Report-shaped changes serve the command
  line, `fdu.report` consumers, and batch scripts.
  Metabrowser needs a native rollup projection at an opened root.
- **An opened root runs no analyzers.** Its basis fixes the content analysis set to none
  (`opened.rs`), and progressive discovery runs without content analysis
  ([engine architecture](../architecture/fdu-engine-architecture.md)). Code-line sizing
  in Metabrowser therefore needs a content tier at an opened root, re-analyzing verified
  changes through `apply_analysis`, or a decision that code-sized maps are a batch
  answer there.

Some requirements map onto existing fdu concepts: populations onto `--ignored`, and
`pending` onto coverage.
The node budget does not.
fdu’s tree row limit is a pre-order cut: on this checkout’s `crates` directory,
`--view tree --limit 12 --depth all --min-share 0%` spent three of its twelve rows on 4
KiB files eight levels deep, each under 1% of the root, before its remainder row.
A heaviest-first budget with an exact remainder is a new bound in the request model, not
a composition of `--depth`, `--breadth`, `--min-share`, and `--limit`.

### Four Tiers of Code Structure

| Tier | Example sources | Answers | Cost | Fits fdu’s per-file cache |
| --- | --- | --- | --- | --- |
| Lexical | fdu’s counter, Universal Ctags, a Lean declaration scanner | Line classes, tokens, declarations that start a line, doc comments | Streaming, one pass | Yes |
| Syntactic | tree-sitter, oxc, the ruff parser, `ra_ap_syntax`, `syn` | Definitions with kinds and nesting, signatures, docstrings, imports and calls as written | Per file, no project | Yes |
| Resolved | rust-analyzer, ty, Pyrefly, TypeScript 7, `.ilean`, SCIP indexes | Which definition a reference reaches, call graphs, type hierarchies, types, cross-package edges | Whole-project type check: seconds to minutes, gigabytes | Output is per file, but its validity depends on other files and configuration |
| Kernel | `lean4export`, jixia, LeanDojo | Proof-term dependencies, goals | A full build or more | Per module, keyed by Lake’s hashes |

The line between syntactic and resolved is the line this design follows.
A syntactic edge says “this function contains a call to something named `render`”; a
resolved edge says which `render`. Visualizers can draw both, provided each edge says
which it is.

Import edges straddle the line.
An import as written (`from .report import render`, `use crate::report`) is syntactic,
but the file it names depends on project configuration: `tsconfig.json` paths, Python
package roots, the Rust module tree, and Lake source directories.
A file dependency graph needs that resolution, so the plan must say, per language, which
imports fdu resolves and what configuration it reads.

### Syntactic Tier: tree-sitter and Its Ecosystem

**tree-sitter** is the common substrate of every multi-language extractor surveyed.

- **Core:** [tree-sitter](https://crates.io/crates/tree-sitter) 0.27.2 (2026-11-07, MIT)
  declares Rust 1.90
  ([Cargo.toml](https://github.com/tree-sitter/tree-sitter/blob/v0.27.2/Cargo.toml)).
  The 0.26.13 library crate declares Rust 1.77 (its workspace, which covers the
  command-line tool, declares 1.84). 0.26.13 shipped on 2026-08-23 and 0.27.0 a week
  later; 0.27 has had two patch releases since and 0.26 none, so a pin on 0.26 is a pin
  on a line that appears to have stopped.
  WASM grammars pull in wasmtime and cranelift, far heavier than native grammars.
- **Grammars** are separate crates depending on `tree-sitter-language` `^0.1`, so they
  decouple from the core version only until a grammar needs a newer one:
  `tree-sitter-language` 0.1.8 and later declare Rust 1.90, so at Rust 1.85 grammars
  resolve 0.1.7, from 2026-02. The official Python, TypeScript/TSX, Rust, Go, C, C++,
  and Java grammars are MIT and ship `queries/tags.scm`. TypeScript’s crate is 0.23.2,
  from 2024-11.
- **Build cost:** each grammar is a generated `parser.c` compiled with `cc`, so every
  platform build needs a C toolchain, and so does `cargo check`, which runs build
  scripts. The runtime and hand-written external scanners are C as well, run over
  untrusted files. The family is `tree-sitter`, `tree-sitter-language`, `cc`, `regex`,
  `regex-syntax`, `streaming-iterator`, a build-time `serde_json`, and one crate per
  grammar. Generated sources run from 1.6 MB (Go) through 8.7 MB (TypeScript) to 25.9 MB
  (C++). Compiled, six mainstream grammars add about 6 MB to a binary (measured from
  PyPI wheels on macOS arm64; an unpublished local figure).
- **`tags.scm`** marks `@definition.*`, `@reference.*`, `@name`, and an optional `@doc`
  ([code navigation](https://tree-sitter.github.io/tree-sitter/4-code-navigation.html)).
  The shipped queries are inconsistent: JavaScript and Go capture doc comments; Python,
  Rust, TypeScript, and Java do not, and Python’s cannot see docstrings at all.
  An extractor needs its own queries.
  [tree-sitter-tags](https://crates.io/crates/tree-sitter-tags) 0.27.2 runs them.
- **Throughput and memory are unpublished.** Incremental reparsing after an editor edit
  is fast, but a walker sees whole new files, not edits, so that strength does not apply
  to fdu.
- **Bundles:**
  [tree-sitter-language-pack](https://github.com/xberg-io/tree-sitter-language-pack)
  1.28.0 claims 371 languages and a `process()` extractor, but by default downloads
  parsers at first use and loads them dynamically, and now substitutes little-used forks
  for the Python, Rust, and Java grammars.
  Both conflict with the [supply-chain policy](../../../SUPPLY-CHAIN-SECURITY.md).

**Other syntactic tools:**

| Tool | Version | Fit for fdu |
| --- | --- | --- |
| [Universal Ctags](https://github.com/universal-ctags/ctags) | 6.2.1, 2025-10 | GPL-2.0, so subprocess only; JSON output needs a libjansson build; no Lean parser |
| [ast-grep](https://github.com/ast-grep/ast-grep) | 0.51.3, 2026-11 | A pattern matcher over tree-sitter; redundant for extraction; Rust 1.90 |
| [rust-code-analysis](https://github.com/mozilla/rust-code-analysis) | crate 0.0.25, 2023-01 | Per-function complexity metrics; MPL-2.0, outside `deny.toml`’s allowlist |
| [big-code-analysis](https://github.com/dekobon/big-code-analysis) | 2.6.0, 2026-11 | Active fork of the above, same license |
| [sem-core](https://crates.io/crates/sem-core), [codanna](https://github.com/bartolli/codanna), [symgraph](https://github.com/grahambrooks/symgraph) | active, 2026 | Rust extractors on tree-sitter; symgraph re-indexes by content hash and exports JSONL, the closest analogue to this proposal |

Repository-map tools for language models (Aider, repomix, code2prompt) are all
tree-sitter plus per-language queries.
None publishes throughput, and none supports Lean.

### Rust-Native Language Front Ends

Hand-written, per-language front ends are the fast and accurate alternative to
tree-sitter where they exist:

| Language | Front end | What it gives per file | Version, minimum Rust | Stability |
| --- | --- | --- | --- | --- |
| TypeScript, JavaScript | [oxc_parser](https://crates.io/crates/oxc_parser), [oxc_semantic](https://docs.rs/oxc_semantic/latest/oxc_semantic/) | AST, an import/export module record, scopes, symbols, and resolved local references | 0.161.0, Rust 1.98 | Weekly releases with breaking changes |
| TypeScript imports | [oxc_resolver](https://crates.io/crates/oxc_resolver) | ESM and CommonJS resolution of import specifiers to files | 11.24.3, Rust 1.95 | Stable major |
| Python | [ruff_python_parser](https://crates.io/crates/ruff_python_parser), `ruff_python_ast` | AST, error-tolerant | 0.0.23, Rust 1.98 | “Internal component crate”; no stability guarantee; pin exactly |
| Rust | [ra_ap_syntax](https://crates.io/crates/ra_ap_syntax) | Lossless, error-tolerant tree for one file, independent of the rest of rust-analyzer | 0.0.369, Rust 1.98 | Weekly releases |
| Rust | [syn](https://crates.io/crates/syn) | Items, impls, traits, doc attributes | 3.0.10, Rust 1.71 | Stable; fails a whole file on one syntax error |
| Lean 4 | none | — | — | — |

The oxc benchmark parses `cal.com.tsx` in 2.8 ms and `typescript.js` in 17.5 ms on one
thread of an Apple M3 Max
([benchmark repository](https://github.com/oxc-project/bench-javascript-parser-written-in-rust));
Ruff’s parser takes 26.6 ms for its `large/dataset.py` benchmark
([Ruff 0.4.0](https://astral.sh/blog/ruff-v0.4.0)). Neither states bytes per second, so
neither can yet be compared with fdu’s own counter, which parsed 1.48 MB in 9.46 ms on
one thread, about 156 MB/s
([engine decision](../reports/report-2026-08-13-code-sloc-engine-decision.md)).

Heavier tiers exist but are project-scoped: `ty_python_semantic` with salsa, rust-
analyzer’s `ra_ap_hir` with Cargo metadata, and
[tsrs](https://github.com/oxc-project/tsrs), a two-month-old Rust port of TypeScript
7.1’s checker published as prerelease crates requiring Rust 1.100. stc is archived, and
ezno cannot yet check existing projects.

**The build gates and the dependency weight decide where this code lives.** fdu’s
minimum Rust was 1.85 when this brief was written and is 1.100 since PR #236
(`fdu-otdl`), a maintainer decision of 2026-11-30 made for reasons beyond this brief.
At 1.100 every front end above fits, including tree-sitter 0.27 (Rust 1.90),
`oxc_resolver` (1.95), and tsrs (1.100), so the minimum version no longer constrains
placement.
The gates still do: `make cross-lint` checks five targets from one host, among
them `x86_64-pc-windows-msvc` and `i686-unknown-linux-gnu`, on the stated property that
checking needs no toolchain for the other platforms, and the release stability pass
requires every one of them.
(PR #236 also removed the separate `make msrv` gate and CI’s minimum-Rust job.)
Review A probed a scratch crate whose build script compiles one C file with `cc`:
`cargo check` passed for the macOS targets and failed for `x86_64-pc-windows-msvc` (no
`lib.exe`) and `i686-unknown-linux-gnu` (no cross `gcc`). No C is compiled anywhere in
the workspace today.
The native front ends do not have this problem.
Resolving `oxc_parser`, `oxc_semantic`, and `oxc_allocator` 0.161.0,
`ruff_python_parser` 0.0.23, and `ra_ap_syntax` 0.0.369 together gives 142 crates with
no `cc`, `cmake`, `bindgen`, or `-sys` crate among them, so they are pure Rust.
129 of those 142 were not in fdu’s lock file, which held 79 crates.io versions when this
was measured and holds 70 since `main` was merged in; 15 are oxc’s and 11 ruff’s or
rust-analyzer’s. Their minimums also keep climbing (ruff’s parser went from 1.97 to 1.98
at 0.0.23), so fdu either raises its own minimum in step or holds a front end at an
older release.

**Size.** A probe that calls each front end on real files, built with fdu’s release
profile (fat LTO, one codegen unit, stripped) on macOS arm64, measured what each adds to
a binary ([evidence](evidence/code-structure-encodings-2026-11-30.md#front-end-size)):

| Built with fdu’s release profile | Binary | gzip -9 | Clean release build | Build output |
| --- | ---: | ---: | ---: | ---: |
| fdu 0.6.0 standalone command line | 4.92 MB | 2.05 MB | 112 s | 94 MB |
| fdu 0.6.0 Python native module, published (command line and library together) | 4.17 MB | wheels 2.2–2.5 MB | — | — |
| Added by `oxc_parser` and `oxc_semantic` | 1.09 MB |  | 84 s alone |  |
| Added by `ruff_python_parser` | 1.35 MB |  | 74 s alone |  |
| Added by `ra_ap_syntax` | 0.33 MB |  | 65 s alone |  |
| **Added by all three** | **2.76 MB** | **1.27 MB** | **78 s alone** | **343 MB** |

The three costs add with almost no sharing.
The command line would grow from about 4.9 to 7.7 MB and the Python module from about
4.2 to 6.9 MB, a 55–65% increase that is small in absolute terms; a wheel download would
grow from about 2.2 to 3.5 MB. These are floors: the extractor’s own visitors and tables
add to them. The crate sources a Rust consumer downloads add 137 crate versions and 16.8
MB compressed, against the 79 crates.io versions and about 21 MB in fdu’s lock file when
this was measured. Each clean build ran once, and all three front ends together built
faster than oxc alone, so the build times give the order of a minute per front end, not
a measured marginal cost.
The combined build was not measured; expect fdu’s clean build and the `make check` gate
to grow substantially, since the final LTO link runs on one codegen unit.

Who pays depends on the surface:

- **A Rust library consumer** pays nothing with the build feature off: Cargo neither
  downloads nor compiles optional dependencies that are not enabled.
- **The Python package** cannot select compiled features at install time, and fdu ships
  one native module (`_native.abi3.so`) behind both the `fdu` command and `import fdu`.
  If the published wheel enables extraction, every Python user pays the 2.8 MB,
  Metabrowser included, whether or not they extract structure.
  Disabling it in the wheel alone would break the rule that every surface gives the same
  answer. The alternative is a second Python package with its own native module, which is
  Option E.
- **At run time**, code that is never called is mapped but not paged in, so scans that
  do not extract structure should see no memory change.

Binary size is therefore not the deciding cost.
Build time, the dependency count, and upgrade churn are.

There are three placements:

- **Inside `fdu-core`, behind a deletable build feature**, as `watch` is: oxc for
  TypeScript and JavaScript, the ruff parser for Python, `ra_ap_syntax` for Rust, and
  fdu’s own Lean scanner.
  Pure Rust, so every gate still passes.
  This keeps three crates and gives the command line and Python the capability at the
  declared minimum. tree-sitter, for languages beyond the required four, would sit behind
  a second build feature that the cross-target checks cannot cover without cross C
  toolchains, or in the sibling tool.
- **A fourth crate**, depending on `fdu-core`. The design principles allow a new crate
  only for an external consumer or
  [a boundary the compiler must enforce](../architecture/fdu-design-principles.md#three-crates-not-more).
  At one minimum Rust there is no such boundary, and dependency weight alone does not
  qualify, so a build feature does the same job with less surface.
- **A sibling tool on `fdu-core`**, outside the fdu workspace: it takes the walk,
  classification, and file identity from `fdu-core` and owns its parsers, any C
  toolchain, and its release cadence.
  It is weighed as [Option E](#option-e-a-sibling-structure-tool-on-fdu-core).

### Language Servers

**The protocol.** LSP 3.18 offers the right requests: `documentSymbol`,
`workspace/symbol`, `references`, call hierarchy, type hierarchy, and semantic tokens
([specification](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.18/specification/)).
It has no whole-project request, and clients “must not send JSON-RPC requests in
batches”. That forbids batch arrays, not pipelining: a client may have many requests in
flight. A full extraction is still a request per file for symbols and per symbol for
references and calls, and the cost is the server’s work per request, its memory, and the
project setup it needs, more than round trips.

**The servers:**

| Server | Status | Scale | Batch output | Incremental |
| --- | --- | --- | --- | --- |
| rust-analyzer | weekly releases | 12–16 GB reported on large workspaces ([discussion](https://github.com/rust-lang/rust-analyzer/discussions/20871)); no persistent cache, so every start is cold ([#4712](https://github.com/rust-lang/rust-analyzer/issues/4712)) | `scip`, `lsif`, `analysis-stats` subcommands, unstable | salsa, in LSP mode |
| TypeScript 7 (native) | 7.0 on 2026-07-08; 7.1 beta | Builds 8–12 times faster; VS Code’s language service fell from 5.2 to 4.2 GB ([announcement](https://devblogs.microsoft.com/typescript/announcing-typescript-7-0/)) | none; 7.0 has no API, 7.1 adds one consumed from Node | yes |
| ty (Astral) | beta, 0.0.115 | Edit-to-diagnostics in 4.7 ms on PyTorch, against 386 ms for Pyright ([Astral](https://astral.sh/blog/ty)) | none | salsa |
| Pyrefly (Meta) | 1.5.1 (2026-11-30) | 1.85M lines/s on 166 cores, vendor figure ([pyrefly.org](https://pyrefly.org/)) | `check --report-scip`, an experimental JSON dependency graph | yes |
| Pyright, basedpyright | 1.1.414, 1.40.2 | the baseline the others compare against | none | yes |
| Lean 4 (`lake serve`) | 4.36.0 | per-file elaboration | `references`, workspace symbols, call hierarchy, and module imports answered from `.ilean` files without elaboration ([Watchdog.lean](https://github.com/leanprover/lean4/blob/master/src/Lean/Server/Watchdog.lean)); `documentSymbol` elaborates the file | per file |

Warm per-request latency for `documentSymbol` and `references` on a large repository is
unpublished for every server.

**Headless drivers:** [multilspy](https://github.com/microsoft/multilspy) (Python, MIT,
11 servers); [Serena](https://github.com/oraios/serena), whose SolidLSP layer is MIT and
the rest GPL-3.0, with adapters for rust-analyzer, Pyright, Pyrefly, and Lean;
[leanclient](https://github.com/oOo0oOo/leanclient) for `lake serve`. In Rust, a client
is [async-lsp](https://github.com/oxalica/async-lsp) 0.2.4 with the metamodel-generated
[gen-lsp-types](https://crates.io/crates/gen-lsp-types) 0.11.0, which rust-analyzer and
tower-lsp-server have adopted; `lsp-types` is effectively superseded.
No maintained Rust crate drives many servers at once.

**Verdict.** LSP is built for an editor asking about one position after one edit, and
the fast servers are fast at exactly that.
For a whole-tree dump it multiplies requests, needs each project’s real configuration,
and holds gigabytes per language.
It belongs in a later live mode over an opened root, not in an fdu report.
This verdict is argued from the protocol and published figures, not measured here; the
SCIP spike (`fdu-q4hv`) records `rust-analyzer scip` on this repository (time, peak
memory, index size) and one pipelined `documentSymbol` pass beside it.

### What Editors Do Before the Language Server Answers

Editors show an outline the moment a file opens, long before a server has indexed
anything. How they do it is the closest prior art for a fast per-file extractor:

| Editor | Per-file structure | Project symbol index | Reusable query license |
| --- | --- | --- | --- |
| [Zed](https://github.com/zed-industries/zed) | tree-sitter `outline.scm` by default; LSP `documentSymbol` only if enabled ([default settings](https://github.com/zed-industries/zed/blob/main/assets/settings/default.json)) | none of its own; LSP `workspace/symbol` | built-in queries GPL-3.0; the Lean extension Apache-2.0 |
| [Helix](https://github.com/helix-editor/helix) | tree-sitter `tags.scm`, 77 languages | none persistent: walks with the `ignore` crate, greps for the query, parses the matching files ([syntax.rs](https://github.com/helix-editor/helix/blob/master/helix-term/src/commands/syntax.rs)) | MPL-2.0, file-level |
| Neovim | [aerial.nvim](https://github.com/stevearc/aerial.nvim)’s tree-sitter queries, with LSP kinds set per capture; LSP fallback | none built in | aerial MIT; nvim-treesitter Apache-2.0, with no outline queries |
| JetBrains | its own parsers; per-file **stub trees** of declarations only | persistent stub and file-based indexes, plus prebuilt **shared indexes** | not query-based |
| Sublime Text | syntax scopes marked as symbols in metadata files | persistent background index of definitions and references, no LSP ([indexing](https://www.sublimetext.com/docs/indexing.html)) | permissive |
| VS Code | none without an extension: the outline comes from a symbol provider or LSP | provider-dependent | — |

Four lessons follow:

- **Outline queries beat tags queries.** Zed’s captures (`@item`, `@name`, `@context`,
  `@annotation` for doc comments and attributes, nesting by range containment) answer
  “modules, types, methods, docstrings” directly; `tags.scm` flattens everything into a
  fixed list of definition kinds
  ([Zed’s convention](https://github.com/zed-industries/zed/blob/main/docs/src/extensions/languages.md)).
  fdu should define its own outline capture set and write its queries against it,
  starting from the MIT grammar-shipped tags, aerial’s MIT queries, and the Apache-2.0
  Zed Lean extension, never from Zed’s GPL built-ins.
- **fdu’s per-file content records have the shape of a JetBrains stub index.** JetBrains
  requires that stub data depend only on the file’s own content, carry a version that
  invalidates old entries, hold declarations rather than bodies, and intern names;
  symbol search runs over those stubs before any resolution, and stale keys are verified
  on read
  ([stub indexes](https://plugins.jetbrains.com/docs/intellij/stub-indexes.html)). fdu’s
  records follow the same rules.
  The difference is that JetBrains keeps one index per kind of stub, each with its own
  version, where fdu’s sidecar holds one analyzer set ([Key Insights](#key-insights)). A
  project symbol index is then a reduce over cached per-file facts, which neither Zed
  nor Helix has.
- **Prebuilt shared indexes are the same idea as importing `.ilean` and SCIP.**
  JetBrains ships indexes for JDKs and lets a team publish project indexes, matched by
  IDE version
  ([shared indexes](https://www.jetbrains.com/help/idea/2026.3/shared-indexes.html));
  one third-party measurement cut first indexing of kubernetes from 2 min 40 s to 22 s
  ([Coder](https://coder.com/blog/faster-jetbrains-ides-with-shared-indexes)). Mathlib’s
  `.ilean` cache is a shared index that already exists.
- **Every editor that handles Lean uses the same experimental grammar, or none.** Zed’s
  and Helix’s Lean support uses Julian/tree-sitter-lean; lean.nvim uses regular
  expressions and the server’s semantic tokens.
  None has a better answer than a lexical outline plus the server’s `.ilean` data.

Editors pin each grammar by revision and keep its queries beside it; Zed compiles
extension grammars to WebAssembly and loads them with wasmtime, an extensibility path
whose dependency weight argues against it for fdu.

### Offline Semantic Indexes

- **SCIP** is the interchange format the semantic tier has converged on.
  It moved to independent governance on 2026-03-25, with Meta, Uber, and Sourcegraph on
  its steering committee
  ([announcement](https://sourcegraph.com/blog/the-future-of-scip)), and is at
  [scip-code/scip](https://github.com/scip-code/scip) v0.10.0. The
  [`scip` crate](https://crates.io/crates/scip) 0.10.0 needs only Rust 1.81 and pins
  `protobuf =3.7.2`. An index is a stream of per-file Documents, each with occurrences,
  symbols, and relationships; symbols are strings such as
  `scheme manager package version descriptors`, deliberately denormalized because
  integer IDs in LSIF made indexer bugs break whole repositories
  ([design](https://github.com/scip-code/scip/blob/main/docs/DESIGN.md)). Producers:
  `rust-analyzer scip`, Pyrefly `--report-scip`, scip-python (a Pyright fork on Node),
  and scip-typescript 0.6.2, which still runs on the TypeScript 6 API. Four properties
  shape any join
  ([`scip.proto`](https://github.com/scip-code/scip/blob/v0.10.0/scip.proto)):
  - **No project identity.** `Metadata` holds the protocol version, the tool’s name,
    version, and arguments, the project root, and a text encoding; no hash, commit, or
    lock-file digest.
  - **Position encoding is per document**: UTF-8, UTF-16, or UTF-32 code units, set by
    the indexer’s implementation language.
    Converting columns needs the line text.
  - **No call edge.** A call graph is derived from reference occurrences that fall
    inside a definition’s optional enclosing range.
  - **Symbols name packages and modules, not paths**, so they never equal a path-based
    key. A join is by document path and definition range.
- **LSIF** is superseded by SCIP. **Kythe** is pre-1.0 and slow-moving.
  **Glean** is a Haskell server over RocksDB, not embeddable.
  **stack-graphs** was archived on 2025-09-09. **CodeQL**’s command-line terms allow
  only open-source code, research, and query testing, which rules it out for a general
  tool.

Every index here depends on the whole project, so its validity follows project identity
(lock files, configuration, toolchain version, tree digest), never one file’s content.
Since SCIP does not record that identity, a staleness rule must be one fdu can check:
index time against file times, a spot check that each joined definition range still
holds the symbol’s name, or a revision the caller supplies.
Joined edges carry the rule that admitted them.

### Lean 4

- **fdu today.** `.lean` is not a recognized type in 0.6.0, so a Lean repository is
  unknown files with no code lines.
- **Lexical rules.** Line comments start with `--`, block comments `/- -/` nest, and
  `/--` and `/-!` begin documentation
  ([Lean reference](https://lean-lang.org/doc/reference/latest/Source-Files-and-Modules/#comments)).
  tokei and scc define only the comments, not strings or doc comments.
  A primed identifier such as `h'` must not open a character literal.
- **Linguist and Metabrowser.** Linguist has Lean (`.lean`, `.hlean`, color `#3d6ac9`)
  and Lean 4 grouped under it.
  Metabrowser mirrors that, ports the official Lean 4 grammar for highlighting, leaves
  `lean-toolchain` as text, and proposes a Docs view rendered from doc comments in the
  source alone, with no toolchain
  ([its plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-11-25-lean-language-support.md)).
- **Syntactic tier.** No Rust Lean parser exists.
  [Julian/tree-sitter-lean](https://github.com/Julian/tree-sitter-lean) parses
  declarations with attributes and modifiers, namespaces, and sections, but excludes
  user notation and macros, treats doc comments as unattached trivia, has no release,
  and generates a 49 MB `parser.c`. Its parse rate on Mathlib is unpublished.
- **Lexical extraction** is good for source-declared commands: a declaration keyword at
  the start of a line after optional `@[…]` attributes and modifiers, plus the namespace
  and section stack and the new module syntax (`module`, `public import`). It cannot see
  what attributes and macros generate: `@[to_additive]` derives additive copies of
  theorems, and `@[simps]` and `deriving` add more.
  Its output must be labelled source-declared.
- **Lean’s own outputs are the semantic tier, and they are cheap.**
  - `.ilean` files are JSON, format version 6, holding `version`, `module`,
    `directImports`, `references`, and `decls`: a module’s direct imports, declaration
    ranges, and every reference tagged with the declaration it occurs in
    ([References.lean](https://github.com/leanprover/lean4/blob/master/src/Lean/Server/References.lean)).
    Mathlib’s cache ships them for every module
    ([Cache/IO.lean](https://github.com/leanprover-community/mathlib4/blob/master/Cache/IO.lean)),
    so `lake exe cache get`, about three minutes, provides a declaration graph that a
    full build, about an hour on a laptop, would otherwise produce.
    Four limits shape a reader.
    A file names a module, not a path, so the join to fdu’s rows goes through the Lake
    source directories. It has no declaration kinds or docstrings; joining fdu’s lexical
    declarations to its declaration ranges by line supplies kinds without a build.
    The format is internal (a third-party reader is still at version 5), so a reader
    gates on the version and reports an unknown one as unavailable.
    And the files sit under `.lake/`, which is ignored, so an `--ignored=exclude` scan
    prunes them and a reader takes them as an explicit input.
    Mathlib’s total `.ilean` size and reference count are not yet measured.
  - [doc-gen4](https://github.com/leanprover/doc-gen4) writes a SQLite `api-docs.db`
    with declaration kinds, types, docstrings, and ranges, after a build.
  - [jixia](https://github.com/frenzymath/jixia) emits per-file JSON with types and a
    reference graph, but needs a jixia built on the exact toolchain.
  - `lean4export` (in core since 4.35.0) exports proof-term dependencies.
- **Scale.** On 2026-11-30, Mathlib had more than 9,000 files and about 142,000
  definitions and 297,000 theorems
  ([statistics](https://mathlib.org/mathlib_stats.html)); the counts move daily.

### Export Formats and Their Consumers

**Code-structure formats:**

- **SCIP** is occurrence-level protobuf with string symbol IDs and no first-party Python
  binding. It is the right thing to import, and the wrong thing for a visualizer to read.
- **LSP `SymbolKind`** is the most widely shared kind vocabulary: 26 values from File to
  TypeParameter, with no Trait, Macro, TypeAlias, or Union
  ([metamodel](https://github.com/microsoft/vscode-languageserver-node/blob/main/protocol/metaModel.json)).
  Glean’s language-neutral kinds add exactly those
  ([codemarkup](https://github.com/facebookincubator/Glean/blob/main/glean/schema/source/codemarkup.types.angle)).
- **Universal Ctags JSON** is denormalized name-only records.
  **Sourcetrail**’s archived SQLite schema has the useful precedent of a definition kind
  of NONE, IMPLICIT, or EXPLICIT, which records honestly that a reference had no
  definition.

**Visualization inputs:**

- **CodeCharta**’s cc.json 2.x
  ([format](https://github.com/MaibornWolff/codecharta/blob/main/dev_docs/cc-json-2.0-format.md),
  vis-2.11.0 on 2026-11-10) is the closest match: a file and folder tree, a metrics
  lens, and a dependency lens with file edges and a logical layer of per-file
  declarations and declaration edges, all with open lower-case vocabularies, gzipped as
  `.cc.json.gz`.
- **Treemap libraries** take flat `id`/`parent` rows (d3 `stratify`, Plotly with
  `branchvalues: "total"`, which matches fdu’s rolled-up directory values) or nested
  `children` (d3 `hierarchy`, ECharts).
- **ncdu JSON** is the disk-usage tree format other tools write; gdu adds its rollups in
  extra keys that ncdu ignores.
- **Graphs:** node-link JSON (`nodes` with `id`, `edges` with `source`, `target`, and a
  kind) maps directly onto Cytoscape.js, which nests module, type, and method through a
  `parent`, and onto d3-force.
  DOT is what dependency-cruiser, pydeps, and cargo-modules emit.
  dependency-cruiser’s `couldNotResolve` flag is another precedent for honest edges.

**Encoding size.** The
[encoding script](../../../explorations/code-structure/encoding_sizes.py) writes one
tree’s file names and sizes in seven encodings.
Six also store directories and parentage explicitly.
The JSON Lines variant carries only file paths and sizes, so it cannot reconstruct empty
directories. Its row shows the cost of repeated paths and is outside the comparison of
equivalent inventories.
On a Rust toolchain directory (`~/.rustup`, 3,427 directories and 73,928 files):

| Encoding | Raw | gzip -6 | zstd -3 | zstd -19 |
| --- | ---: | ---: | ---: | ---: |
| Nested objects with `type` and `attributes` keys (cc.json 1.x style) | 5.75 MB | 0.48 MB | 0.41 MB | 0.28 MB |
| Nested, minimal d3 `hierarchy` form | 3.55 MB | 0.44 MB | 0.38 MB | 0.26 MB |
| Nested, files as positional entries (Metabrowser’s compact shape) | 2.47 MB | 0.41 MB | 0.37 MB | 0.26 MB |
| JSON Lines with full paths, files only | 9.70 MB | 0.52 MB | 0.50 MB | 0.35 MB |
| Row arrays with a header | 2.76 MB | 0.44 MB | 0.44 MB | 0.30 MB |
| Columnar arrays with a parent table | 2.60 MB | 0.36 MB | 0.29 MB | 0.21 MB |
| SQLite, vacuumed | 2.73 MB | 0.86 MB | 0.83 MB | 0.65 MB |

Among the layouts that retain the complete inventory, nested positional entries are the
smallest raw, columnar arrays the smallest compressed, by 10–20%. zstd saves another
20–40% over gzip. Size alone does not choose a layout.
What argues for columnar tables with a parent table is identity: rows with stable IDs
that symbol and edge tables can reference, which a nested tree does not give.
Parse time and memory in a consumer were not measured.
The earlier list comparison shows the larger cost is fields, not layout.

## Key Insights

- **fdu’s comparative advantage is the walk, the cache, and the rollup, not the type
  checker.** The design that keeps fdu fast makes it a join layer: it computes cheap
  per-file facts itself, imports expensive project-level facts from the tools that
  already produce them, and rolls up both by directory.
- **The per-file model is right; the cache that stores it is not ready.** Salsa pays for
  derived cross-file queries; tree-sitter’s incremental reparse pays for editor edits.
  fdu sees whole new file contents and already reopens only changed files, and
  JetBrains’ stub indexes show the per-file shape works at scale.
  But fdu’s content sidecar holds records of one analyzer set per root and admits a
  request only on an equal identity
  ([engine architecture](../architecture/fdu-engine-architecture.md)). On this checkout
  with one cache directory, fdu 0.6.0 run with `--analyze=code`, then `words`, then
  `code`, then `code` again read all 39,370 files three times, about 7 s each, and
  served only the fourth run from the cache, in 1.4 s. A cached structure analyzer would
  evict line counts and be evicted by them, and bumping any analyzer’s version would
  miss the whole sidecar, line counts included.
  The sidecar is also written whole and capped at 512 MiB and 5,000,000 records;
  line-count records are a few integers, and symbol records with names, signatures, and
  docstrings are not. Per-analyzer tiers, a proven projection from a wider set, or no
  cached symbol tables in a first version is a decision to make before caching structure
  (`fdu-mla0`).
- **Missing must never read as absent.** A name-matched edge is not a resolved one, an
  unattempted edge kind is not “no dependency”, and a language without an extractor is
  not a file with no symbols.
  This is the existing rule that
  [a value nobody requested is absent, not zero](../architecture/fdu-design-principles.md#caching-improves-performance-never-semantics),
  applied to graphs: every edge says how it was found, and coverage says what was
  attempted.
- **Lean inverts the usual cost order.** For most languages, syntax is cheap and
  semantics expensive.
  For Lean, syntax is extensible and hard to parse, while the compiler’s reference index
  is a cached artifact.
  A lexical scanner plus `.ilean` is better than any parser.
- **The treemap work does not wait for the structure work.** Metrics on every row need
  new roll-up state but no new analysis, and every later table hangs from those rows.
  It serves report consumers directly; Metabrowser needs the same measures through an
  opened root.
- **Cheap decisions should precede the expensive spike.** The cache question and the
  semantic joins are cheaper to settle than a five-parser benchmark, and each changes
  what that benchmark must measure.

## Comparison Matrix

Recommended source for each language and tier, as decided in the
[plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md).
The per-file column names the scanner and the oracle that measures it; the research
originally recommended the oracles themselves as front ends
([Option B](#option-b-an-fdu-owned-structure-analyzer)).

| Language | Lines (fdu today) | Per-file structure | Resolved edges (batch, imported) | Live (later) |
| --- | --- | --- | --- | --- |
| Python | ✅ | fdu scanner; oracle: Python’s `ast` | Pyrefly `--report-scip` | ty over LSP |
| TypeScript | ✅ | fdu scanner, with fdu import resolution; oracle: `oxc_parser` + `oxc_semantic` | scip-typescript now; a TypeScript 7 or tsrs indexer when one exists | TypeScript 7 over LSP |
| Rust | ✅ | fdu scanner; oracle: `ra_ap_syntax` | `rust-analyzer scip` | rust-analyzer over LSP |
| Lean 4 | ❌ not recognized | fdu scanner; oracle: `.ilean` declarations | `.ilean` v6, joined by module name and declaration range to the scanner’s declarations, which supply kinds | `lake serve`, from `.ilean` |
| Others | 11 more languages | an fdu scanner per language, added with its corpus | any SCIP indexer | that language’s server |

## Options Considered

### Option A: Metrics on Every Row, Then a Projection and a Compact Format

**Description:** three separable changes in `fdu-core`, presented by every surface.

1. **The answer model** (`fdu-ew7q`): list and tree rows carry every requested metric
   (files, bytes, allocated bytes, and each requested content metric per population),
   not one `sort_value`; tree file nodes carry their classification; and directories can
   carry a per-language breakdown.
   That is the next report schema version, and new roll-up state: per-population content
   totals and a per-directory language mix.
   Measure objects hold additive metrics only; pooled estimates sit beside them.
2. **A field projection** in the request: the caller names the fields it needs.
   This is the large size lever.
3. **A compact columnar format** (`fdu-1blp`): `--format` gains a serialization of the
   same answer as named columnar tables with a parent-id directory table.
   Because
   [formats are serializations, not features](../architecture/fdu-design-principles.md#formats-are-serializations-not-features),
   it must parse back to the same value as the JSON report, and it can drop rows only
   through the same display bounds and exact remainders every format honors.
   Compression is left to a pipe and the HTTP layer; no surface owns a codec today, and
   the workspace has no compression crate.
   Nanosecond integers exceed JavaScript’s exact range, as
   [machine output](../../machine-output.md) warns, so a format aimed at browsers
   projects them out or writes them as strings.

The surface architecture already tracks a packed-buffer or columnar Python export as
`fdu-g20s` (optional, needing demand and evidence), and the
[2026-10-13 Python boundary review](../reviews/review-2026-10-13-python-rust-boundary.md)
weighs NumPy columns and Arrow batches with their lifetime and nullability costs.
The wire format and that buffer export should share one column schema.
The principles also warn against an eagerly exported inventory replica across the Python
boundary, so interactive clients get tables through bounded reads, not a whole export.

**Pros:**

- Change 1 serves the treemap use case for every report consumer with no new analysis.
- One answer model: no second export to keep in parity, and the existing goldens and
  Python parity cover it.
- File Rollup Format’s extensible measures already fit it.
- The directory and file tables become the spine that structure tables reference.

**Cons:**

- A report schema bump and golden churn across surfaces, and wider rows make today’s
  JSON larger before a projection makes it smaller.
- New roll-up state, not only output.
- It does not reach Metabrowser, which reads an opened root (`fdu-77wc`).
- The columnar container saves little over compact JSON for the same fields; its case is
  stable row IDs for symbol and edge tables, so it should wait until those are measured.

### Option B: An fdu-Owned Structure Analyzer

**Description:** per-file extraction of symbols, docstrings, and syntactic edges as a
new analyzer inside the fdu workspace, cached by file identity and front-end version
once the content cache can hold more than one analyzer set (`fdu-mla0`). At Rust 1.100
(`fdu-otdl`) both variants fit `fdu-core` behind a deletable build feature:

- **Native:** native front ends for the required languages (oxc, the ruff parser,
  `ra_ap_syntax`) and an fdu lexical scanner for Lean.
  Pure Rust.
- **tree-sitter:** tree-sitter 0.27 with fdu-owned queries for Python, TypeScript, and
  Rust, and the fdu Lean scanner.
  Compiles C.

A combination is likely: native front ends for the required four, and tree-sitter behind
its own build feature, or in the sibling tool, for the languages after them.

**Pros:**

- Fast, per file, and independent of project configuration or builds.
- Answers the structure use case for every language, including those with no index.
- Shares fdu’s goldens, parity harness, cache, and single install.

**Cons:**

- The native variant brings three weekly-breaking dependency families (oxc, ruff,
  rust-analyzer), 129 crates new to fdu, each pinned exactly.
  Their minimum Rust keeps rising, so every upgrade may also move fdu’s minimum.
  It adds about 2.8 MB to every binary and Python wheel that enables it, 137 crate
  versions to the build, and about a minute of clean release build on its own (65 to 84
  s per front end in single runs).
- The tree-sitter variant brings the first C into the workspace, which `make cross-lint`
  and the release stability pass cannot check without cross C toolchains, and C scanners
  run over untrusted files.
- The 14-day cool-off keeps them about two weeks behind upstream at all times.
- Syntactic edges are name-matched, so call graphs are approximate in both variants,
  though `oxc_semantic` resolves references within a file.
- **Memory model.** Today’s content pass reads 64 KiB chunks over a bounded window and
  never skips a file by size.
  Every candidate parser needs the whole file and a tree several times its size, so the
  analyzer needs a per-file size cap.
  That would be a second truncation the request cannot lift, beside the Markdown one the
  principles record as a deliberate exception, unless the cap is part of the request’s
  content identity. Either way, coverage must count the files it skipped.
- **The link pass needs a bound.** Resolving imports and joining per-file facts is work
  over the whole tree, and every fdu answer is bounded.

**Native against tree-sitter:** tree-sitter has one dependency family, one query
language, uniform output, and every new language costs a grammar and a query file.
It gives up oxc’s scoped references and accuracy, Python docstrings without custom
queries, and possibly speed: tree-sitter’s throughput is unpublished.
With the minimum at 1.100, the native variant is, inferred from its dependency list, the
only one that passes every gate this repository runs; no branch wiring it in has shown
it. So it is the default for the required languages, subject to the spike’s speed,
memory, and recall figures.

### Option C: Delegate Structure to Language Servers

**Description:** drive each language’s server headlessly and collect `documentSymbol`,
references, and hierarchies.

**Pros:**

- Resolved, editor-grade answers with no parser maintenance in fdu.

**Cons:**

- No bulk request: a request per file and per symbol, each costing server work even when
  pipelined; gigabytes per server; every project must be configured and often built;
  cold starts. Incompatible with fdu’s speed bar, on the published figures; the SCIP
  spike measures one server.

### Option D: Import Offline Indexes as Optional Joins

**Description:** read SCIP indexes and Lean `.ilean` files that other tools produced,
and upgrade syntactic edges to resolved ones.
SCIP joins by document path and definition range, deriving calls from reference
occurrences inside enclosing ranges; `.ilean` joins by module name through the Lake
source directories, taking kinds from fdu’s lexical declarations.

**Pros:**

- Resolved semantics with no type checker in fdu; the `scip` crate fits fdu’s minimum
  Rust.
- Batch and opt-in, with each joined edge labelled by the staleness rule that admitted
  it.
- A cheap, read-only spike on one SCIP index and Mathlib’s `.ilean` set settles the key,
  the position encoding, edge granularity, and table sizes before any schema is fixed.

**Cons:**

- Staleness: SCIP records no project identity, so fdu can only check it indirectly.
- Coverage depends on which indexers the user ran, and indexes need a configured,
  buildable project.
- Each source adds a dependency: the `scip` crate pins `protobuf`, and `.ilean` is JSON,
  which the workspace has no parser for.
  fdu either hand-writes a bounded JSON reader, as it did for TOML, or takes one.

### Option E: A Sibling Structure Tool on `fdu-core`

**Description:** structure extraction ships as its own tool, outside the fdu workspace,
depending on `fdu-core` as any library consumer does.
fdu supplies the spine: the walk, classification, file identity, the file table with
stable IDs, and bounded reads.
The sibling owns the parsers, queries, link pass, index importers, and adapters, with
its own dependency list, any C toolchain, and its own release cadence.

**Pros:**

- fdu’s gates and dependency list are untouched.
  With the minimum at 1.100 this is mainly about keeping 129 fast-moving crates, and
  tree-sitter’s C, out of fdu.
- Matches the stated preference against putting everything in fdu, and the principle
  that a new crate needs an external consumer.
- Parser upgrades ship on the sibling’s cadence, not fdu’s.

**Cons:**

- No shared golden corpus or parity harness: “every surface gives the same answer” stops
  at the boundary.
- A second cache, or a public analyzer-extension API on `fdu-core` with a semver
  promise. A build feature is less surface than an extension API.
- Users install two things to answer one question, where the request was for one command
  line that emits the JSON.

### Option F: fdu-Owned Streaming Scanners

**Description:** Option B without the parsers.
Each required language gets a small streaming scanner in `fdu-core` that reuses the
`code-sloc-v1` lexer’s state (strings, comments, raw strings, heredocs, regular
expressions), adds a capped bracket or indentation stack, and recognizes declarations,
doc comments, and imports at the right nesting.
Calls and type references are recorded as written.
The native parsers measure each scanner’s accuracy on real corpora, in a harness with
its own lock file, and never ship.
Added after the review, at the maintainer’s direction; the
[plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md) details it.

**Pros:**

- No dependency, binary-size, build-time, or minimum-Rust cost, and no upstream churn.
- Keeps the content pass as it is: 64 KiB chunks, bounded memory, no size cap, and
  structure computed in the same read as line counts.
- Caches per file like every analyzer; incremental by construction.
- One answer on every surface, through the existing goldens and parity harness.
- A new language costs a scanner and a corpus, starting from the counter’s syntax table.

**Cons:**

- Accuracy is 98–100%, not 100%: TypeScript generics against comparisons, JSX, template
  literals, Python f-strings, and Lean notation are the hard cases, and the oracle
  harness has to show the target is met per language.
- No scoped references: calls match by name, as in tree-sitter, where `oxc_semantic`
  would resolve them within a file.
- Macro-, attribute-, and decorator-generated items are invisible, as in every syntactic
  option.
- fdu owns the maintenance of each scanner as its language evolves.

**Against the parsers:** a rollup or a picture changes little when 1% of definitions are
missing, and coverage says which languages are partial; the parsers’ 2.8 MB, 137 crates,
weekly breaking releases, and whole-file memory are paid on every build and every file.

## Recommendations

These were the research’s recommendations before the decision for
[Option F](#option-f-fdu-owned-streaming-scanners); 4, 5, and 6 are superseded by the
[plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md), which keeps the
others’ order: rows, Lean, and the per-analyzer cache first, then the scanners, then
edges and export. In order, each with the case against it:

1. **Ship the answer-model half of Option A first, with Lean classification and counting
   beside it** (`fdu-ew7q`, `fdu-e1nf`, `fdu-l3eo`). Every later table needs rows that
   carry every requested metric, and nothing still open about structure changes those
   rows. Name populations and measures as File Rollup Format does.
   Lean in the counter is independent and makes Lean repositories legible in every
   existing view. *Against:* two schema bumps instead of one if the compact format
   follows soon, and wider rows make today’s JSON larger first.
   A field projection is small and may ride along to offset that.
2. **Add additive structure counts before structure tables** (`fdu-a51g`, `fdu-kxnb`):
   doc-comment lines, definitions by kind, documented definitions, per file, in the
   metrics registry. They fit today’s fixed-size records, roll up like code lines, and
   give the treemap and the languages view new measures at once.
   *Against:* counts draw no call or type graph, and a lexical count misses TypeScript
   arrow functions, macro-generated Rust items, and attribute-generated Lean theorems,
   so it may be a detour that still ends at the parser decision.
   Label them source-declared.
3. **Decide how the content cache holds more than one analyzer** (`fdu-mla0`) before any
   cached structure analyzer: per-analyzer tiers, a proven projection from a wider
   stored set, or no cached symbol tables in a first version.
   *Against:* extraction on demand gives up the incremental update that was preferred,
   and per-analyzer tiers reopen projection work the principles treat carefully; the
   original ordering avoided touching the cache until there was something worth caching.
4. **Run the semantic-join spikes before fixing the structure schema** (`fdu-3nno`,
   `fdu-q4hv`): one `rust-analyzer scip` run on fdu and Mathlib’s `.ilean` set, joined
   to an fdu file table in a throwaway script.
   That settles the key, the position encoding, edge granularity, and table sizes, and
   tests whether call and type graphs for the required languages need fdu’s own
   resolution at all. *Against:* it front-loads the path users will reach last.
   Indexes need a configured, buildable project and go stale, while fdu’s value is an
   answer with no setup, and outlines and docstrings, half the structure goal, need no
   resolution. *Superseded:* the plan fixes the key, the positions, and the edge
   granularity from what its own scanners emit, which needs no index:
   path-plus-descriptor keys, line ranges, and edges aggregated per source, target, and
   kind. Semantic joins then upgrade edges the scanners already wrote, marked
   `via: semantic`, so neither spike blocks the schema, and both sit outside the plan’s
   stack.
5. **Measure the front ends with the gates as an exit criterion** (`fdu-mxr2`): marginal
   wall time through fdu’s content pipeline end to end (a cold `--analyze=code` run here
   read content at 41–61 MiB/s across workers, against the counter’s 156 MB/s
   single-thread kernel figure), peak memory per file, recall against a hand-checked
   sample, structure-record bytes per source megabyte against the sidecar caps, build
   time, and binary size, with each placement wired into a branch where `make check` and
   `make cross-lint` must pass.
   It runs at the 1.100 minimum (`fdu-otdl`). *Against:* a five-parser benchmark is the
   most expensive item here; with tree-sitter failing the cross-target checks, it can
   narrow to the native front ends plus one tree-sitter grammar for comparison.
   *Superseded:* `fdu-mxr2` is now the scanners’ oracle harness and speed budget.
6. **Choose placement in a plan** (`fdu-zhcm`). With the minimum at 1.100, the default
   is Option B’s native variant inside `fdu-core`, behind a deletable build feature:
   oxc, the ruff parser, and `ra_ap_syntax` are pure Rust and fit the minimum, so the
   capability keeps fdu’s single install, goldens, parity harness, and cache, with the
   Lean scanner and the additive counts beside it.
   tree-sitter, for later languages, goes behind its own build feature or into a sibling
   tool, since it compiles C. *Against:* 129 new crates and three weekly-breaking
   dependency families in the engine’s build, upgrades that may move fdu’s minimum each
   time, a longer build, and about 2.8 MB more in every binary and wheel, Metabrowser’s
   included; Option E keeps all of that out of fdu at the cost of a second install,
   cache, and test harness.
   If the spike shows the weight or churn is too high, Option E is the fallback.
   *Superseded:* the plan places fdu-owned scanners (Option F) in `fdu-core`, with no
   build feature needed since they add no dependency.
   Whatever the placement, extraction runs only on request, is bounded per file, and
   must not add cost to `--analyze=code`, whose cold path is already six times scc’s CPU
   (`fdu-xpwv`).
7. **Add the compact columnar format after symbol and edge tables are measured**
   (`fdu-1blp`). Its case is stable row IDs, not size.
   *Against:* compact output was asked for by name, and a compact JSON writer for
   today’s rows is small.
8. **Settle the Metabrowser path with Metabrowser’s plan open** (`fdu-77wc`): a native
   rollup projection at an opened root, a heaviest-first budget, and, for code-line
   sizing, a content tier there.
   *Against:* that is a large change to the commit path, and the refusal it would
   replace exists so a live root never reports stale metrics as fresh.
   A code-sized map refreshed on demand from a batch report may be all Metabrowser
   needs, though its plan rules that out today.
9. **Leave language servers to a later live mode** for opened roots, with async-lsp and
   gen-lsp-types, and only after the batch tiers exist.

### Proposed Export Shape

A sketch to settle in the plan (`fdu-zhcm`), after the join spikes measure real symbol
and edge tables, not a contract:

- **Container:** the compact format of Option A, named columnar tables (each column an
  array, all columns of a table the same length), compressed by a pipe or the HTTP
  layer. It serializes the report answer, so it carries the report schema’s identity, and
  symbol and edge tables are new parts of that answer when structure extraction runs.
  Whether they warrant a schema family of their own, as stream and cache status have, is
  a question for the plan.
  A chunk-streaming JSON Lines variant would be a new contract: today’s `--format jsonl`
  writes one line per section, two lines for the 1,477-row list above.
- **Chunks per file for structure.** Symbol and edge rows live in per-file chunks with
  file-local indices, so a consumer can replace one changed file’s chunk without
  renumbering the rest.
  Global row indices are fine for `dirs` and `files`, which a one-file edit does not
  renumber.
- **`meta`:** schema, generator, root, request, populations, the type registry identity,
  the kind vocabulary with its LSP and SCIP mapping, and coverage per language: which
  extractor ran, at what version, which edge kinds it attempts, and which files a size
  cap skipped. Positions are 0-based lines and UTF-8 byte columns; imported SCIP
  positions, whose encoding varies per document, are converted using the line text.
- **`dirs`:** parent, name, and rolled-up files, bytes, allocated bytes, and requested
  additive metrics per population.
- **`files`:** directory, name, type, and per-file metrics.
- **`strings`:** an optional intern table for names, signatures, and docstrings.
- **`symbols`:** enclosing symbol, kind, name, start and end lines, name line,
  signature, docstring, visibility, and a stable `key`.
- **`edges`:** source symbol or file, kind (`imports`, `calls`, `references_type`,
  `inherits`, `implements`, `overrides`), target symbol or none, target text as written,
  target module, `resolution` (`resolved`, `ambiguous`, `external`, `unresolved`), `via`
  (`syntax` or `semantic`, naming the source index and its staleness rule), and `count`.
  Edges default to one row per source, kind, and target with an occurrence count;
  occurrence-level edges are a request option, since they change size by a large factor.

Kinds are an open lower-case vocabulary based on LSP’s, extended with `trait`, `union`,
`macro`, `type_alias`, and `impl`, plus Lean’s `theorem`, `instance`, `structure`, and
`inductive`, each mapped to its nearest LSP number.
The string `key`, a path plus a SCIP-style descriptor chain such as
`src/report.rs Report#render().`, is what diffs and joins use.
A path and descriptor chain alone collide for TypeScript overloads, two trait impls of
one method on one type, Python redefinitions and property setters, and Lean instances
without a source name, so the key carries a disambiguator: the impl’s target trait where
there is one, else the ordinal among same-named siblings in source order.
Joins to SCIP and `.ilean` go by path or module and definition range, never by key.
Containment comes from `files.dir` and `symbols.parent`, not edges.
**Bounds and edges.** When display bounds or selection drop a file row, edges into it
keep their target text and resolution with the target marked omitted, and coverage
counts them; an edge never points at nothing silently.
Nanosecond times are projected out or written as strings.
Shape changes follow the report schema rule: a field’s name, type, or meaning changing
bumps the version, and goldens hold it.
One JSON object holding Mathlib’s reference edges may not parse in a browser, which the
`.ilean` measurement will show.

Call graphs are `edges` of kind `calls`; type-dependency graphs are `references_type`,
`inherits`, and `implements`; structure views nest `symbols` by `parent` under the file
and directory tables.
All three are consumer code.

## Next Steps

Research is `fdu-daig`; review A’s findings are tracked under `fdu-ed9n`. Two epics
carry the work, in the order of the
[plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md), which links each
bead below except the semantic-join spikes and Metabrowser’s path:

**Lean 4 support, `fdu-2h8m`:**

- [ ] Classify Lean sources and Lake artifacts (`fdu-e1nf`).
- [ ] Count Lean code, comment, and blank lines, with a differential on Mathlib
  (`fdu-l3eo`). Layer 1 ran tokei 14.0.0; scc was not run, which the plan’s open
  questions take up.
- [ ] Spike: read `.ilean` files for declarations, references, and imports, after
  measuring Mathlib’s `.ilean` set (`fdu-3nno`).
- [ ] The Lean structure scanner (`fdu-labw`); it belongs to the structure tier and is
  listed here because it is Lean’s.

**Code structure tier, `fdu-0dc4`:**

- [ ] Plan review: the
  [plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md) (`fdu-zhcm`),
  open until an external design review approves it.
- [ ] Per-analyzer content record sets (`fdu-mla0`), so structure and line counts never
  evict each other.
- [ ] Every requested metric on every row (`fdu-ew7q`): the treemap use case.
- [ ] The scanner framework, the structure unit, and the Python scanner (`fdu-7osi`),
  with entity tallies per kind on every row and doc-comment lines (`fdu-kxnb`,
  `fdu-a51g`).
- [ ] Scanner oracle harness and speed budget (`fdu-mxr2`), once there is a scanner to
  grade.
- [ ] The JavaScript and TypeScript scanner (`fdu-2bdl`).
- [ ] The Rust scanner (`fdu-tloq`).
- [ ] The graph view: directory, file, and entity nodes, containment, and in-file edges
  (`fdu-1a5s`).
- [ ] Configuration records, the cross-file link pass, relationship edges, and the
  `imports` preset (`fdu-qkpq`).
- [ ] Entity metrics such as function length and complexity, later (`fdu-twc0`).
- [ ] Spike: import SCIP indexes as semantic joins (`fdu-q4hv`), outside the plan’s
  stack.
- [x] Raise fdu’s minimum Rust to 1.100 (`fdu-otdl`), landed in PR #236; no longer
  needed by this work.
- [ ] Field projection and the compact columnar format (`fdu-1blp`), after the graph’s
  cross-file edges; shares its column schema with `fdu-g20s`.
- [ ] Treemap and graph adapters: CodeCharta, flat `id`/`parent`, node-link
  (`fdu-gjdc`).
- [ ] Metabrowser’s treemap through an opened root (`fdu-77wc`), with Metabrowser’s
  provider plan; the plan’s open questions ask whether the graph reaches Metabrowser
  this way.

The Lean counter, the per-analyzer cache, and the row metrics need nothing from the plan
review; the scanners and the additive counts they produce wait on it.

## Methodology

- fdu measurements used the released 0.6.0 binary on this repository with `--cache=off`:
  the list command above with `--ignored=exclude`, and the tree and files views for
  comparison. The row-size decomposition comes from the committed
  [row-size script](../../../explorations/code-structure/report_row_sizes.py); the
  cache-identity run used one `--cache-dir` across four runs.
- The encoding table comes from the committed
  [encoding script](../../../explorations/code-structure/encoding_sizes.py), run with
  zstd 1.5.7 and Apple gzip on 2026-11-30; it measures encoding overhead only.
  Both outputs are recorded in
  [the evidence file](evidence/code-structure-encodings-2026-11-30.md).
- The front-end size probe, whose source and commands are in the
  [evidence file](evidence/code-structure-encodings-2026-11-30.md#front-end-size), was
  built five ways (none, each front end alone, all three) and fdu’s command line once,
  each from a clean target directory with the release profile and stable Rust 1.98. The
  dependency counts come from `cargo tree` over the same pins, the source sizes from the
  cached `.crate` files.
- An independent design review (review A on PR #229) rechecked about 50 external claims
  against primary sources, corrected three, and probed the `cc` build-script behavior
  across four targets; this revision takes its corrections and reruns its local
  measurements on this checkout.
- Metabrowser was read at commit `32575b5` from a shallow clone in `attic/`, which is
  not committed: its treemap decoder, rollup models and settings, File Rollup Format,
  and Lean plan.
- Five delegated surveys read primary sources for the syntactic tools, the Rust front
  ends, the language servers and indexes, editors, and the interchange formats; this
  document rechecked Zed’s outline default and query licenses, minimum Rust versions on
  crates.io, the tree-sitter and Lean grammar sizes, the `.ilean` format version in
  Lean’s source, the stack-graphs archive, SCIP’s release, Pyrefly’s SCIP flag, and the
  `lean4export` deprecation.
  Where the surveys disagreed (one reported `.ilean` version 5 from a third-party
  reader), Lean’s source was taken.
- Not measured: parser throughput on a common corpus, LSP request latency, rust-analyzer
  `scip` time on a large workspace, the Lean server’s memory on Mathlib, the Lean
  tree-sitter grammar’s parse rate on Mathlib, Mathlib’s `.ilean` size, symbol and edge
  table sizes, consumer parse time for any encoding, and fdu’s build time with the front
  ends added.

## References

- Predecessors:
  [fast file-type and content metrics](research-2026-08-12-fast-file-content-metrics.md),
  [codebase analysis](research-2026-09-26-codebase-analysis.md), and the
  [source-line counters survey](research-2026-09-29-sloc-tools-survey.md); the
  [research index](README.md)
- fdu: [machine output](../../machine-output.md),
  [design principles](../architecture/fdu-design-principles.md),
  [surface architecture](../architecture/fdu-surface-architecture.md),
  [engine architecture](../architecture/fdu-engine-architecture.md),
  [Python and Rust boundary review](../reviews/review-2026-10-13-python-rust-boundary.md),
  [supply-chain policy](../../../SUPPLY-CHAIN-SECURITY.md)
- Metabrowser:
  [File Rollup Format](https://github.com/jlevy/metabrowser/blob/main/docs/project/architecture/file-rollup-format/file-rollup-format.md),
  [Lean plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-11-25-lean-language-support.md),
  [fdu provider plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-08-23-inventory-provider-refactor-and-fdu-adoption.md)
- Primary sources are linked beside each finding.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
