# Research: Code Structure, Symbols, and Semantic Indexes

**Date:** 2026-11-30

**Author:** fdu project, with Claude Code and delegated source surveys

**Status:** Complete research; implementation proposed.
No engine behavior changes with this document.

## Overview

fdu counts files, bytes, and code, comment, and blank lines per file and per directory,
for 15 languages. This brief asks how to go up a level, for two use cases:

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

- **The treemap case is an output problem, not an analysis problem.** fdu already
  computes every number it needs.
  What is missing is rows that carry every requested metric: today’s JSON gives one
  content metric per run, as `sort_value`, and the tree view drops it.
  The rows are also about 9 times larger than a columnar encoding of the same fields,
  which a compact format serializing the same answer would fix.
- **Code structure splits cleanly by cost.** Per-file facts (definitions, docstrings,
  imports and calls as written) fit fdu’s per-file content cache exactly.
  Resolved facts (which definition a call reaches, inherited types) depend on other
  files and on project configuration, so they are batch artifacts keyed by project
  identity. fdu should compute the first and import the second.
- **Language servers are the wrong substrate for bulk extraction.** The protocol has no
  whole-project request and forbids batching, so a dump costs a round trip per file and
  per symbol, against servers that hold 4 to 16 GB on large repositories.
  Offline indexes in SCIP, which every relevant server ecosystem can now produce, are
  the batch route. LSP fits a live, opened root later.
- **Where structure extraction lives is decided by the minimum Rust version.** oxc, the
  ruff parser, and rust-analyzer’s syntax crate require Rust 1.98, and tree-sitter 0.27
  requires 1.90, against fdu’s 1.85. Native front ends therefore need a fourth crate or
  a raised minimum. tree-sitter 0.26 (Rust 1.84) and `syn` fit inside `fdu-core` behind a
  build feature, at a cost in speed and accuracy that a spike must measure.
- **Lean is the outlier.** fdu does not recognize `.lean` files at all, no Rust parser
  exists, and the tree-sitter grammar is unproven; but Lean’s own `.ilean` files hold a
  declaration-level reference graph and ship in Mathlib’s cache, so Lean’s semantic tier
  is cheaper than its syntactic one.
  An [epic](#next-steps) adds Lean end to end.
- **Editors already solved fast per-file structure.** Zed draws its outline from
  tree-sitter queries, not the language server, and JetBrains answers project symbol
  search from per-file stub indexes built from each file alone, which is the shape of
  fdu’s content cache.
- **Metabrowser is the first consumer.** Its treemap and File Rollup Format set concrete
  requirements: populations, extensible measures, a heaviest-first node budget with an
  exact remainder, and positional file entries.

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

Four things are missing:

- **One content metric per run.** `sort_value` holds whichever metric the rows were
  sorted by. Comment and blank lines, or code lines and words together, need separate
  runs and a join by path.

- **The tree view drops it.** `--view tree --sort code_lines` orders nodes by code lines
  but serializes no metric on them, so a nested consumer must rebuild the hierarchy from
  list paths.

- **No language mix per directory.** A file row has its type; a directory row has no
  per-language breakdown, which a treemap needs to color a directory it does not expand.

- **Size.** The rows average 761 bytes, because every row repeats about 20 keys, several
  time fields, and the full path.
  The same six fields as columnar arrays came to 84 bytes per row:

| Encoding of the 1,470 rows | Raw | gzip |
| --- | ---: | ---: |
| fdu 0.6.0 list JSON | 1,120,005 B | 71,052 B |
| Columnar: path, kind, bytes, files, code lines, file type | 124,846 B | 21,267 B |

These are this one measurement, not a benchmark.
Paths were not yet prefix-compressed into a parent table, which shrinks them further.

The Rust API reaches per-directory code metrics through queries; the gap is the export,
not the engine. The two-pass shape also costs nothing extra: one analyzed scan with
`--cache` lets the second request serve from the content cache.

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
  object”. Code lines can therefore join files and bytes without a new format version.
  fdu’s type rules already use the same `[[kind]]` manifest shape.

Every one of these maps onto an fdu concept: populations onto `--ignored`, the node
budget onto display bounds with exact remainders, `pending` onto progressive delivery
and coverage. The treemap export should be shaped so Metabrowser’s rollup route can be
served by fdu directly.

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

### Syntactic Tier: tree-sitter and Its Ecosystem

**tree-sitter** is the common substrate of every multi-language extractor surveyed.

- **Core:** [tree-sitter](https://crates.io/crates/tree-sitter) 0.27.2 (2026-11-07, MIT)
  declares Rust 1.90; 0.26.13 declares 1.84
  ([Cargo.toml](https://github.com/tree-sitter/tree-sitter/blob/v0.27.2/Cargo.toml)).
  WASM grammars pull in wasmtime and cranelift, far heavier than native grammars.
- **Grammars** are separate crates depending only on `tree-sitter-language`, so they
  decouple from the core version.
  The official Python, TypeScript/TSX, Rust, Go, C, C++, and Java grammars are MIT and
  ship `queries/tags.scm`. TypeScript’s crate is 0.23.2, from 2024-11.
- **Build cost:** each grammar is a generated `parser.c` compiled with `cc`, so every
  platform build needs a C toolchain.
  Generated sources run from 1.6 MB (Go) through 8.7 MB (TypeScript) to 25.9 MB (C++).
  Compiled, six mainstream grammars add about 6 MB to a binary (measured from PyPI
  wheels on macOS arm64; an unpublished local figure).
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
| TypeScript imports | [oxc_resolver](https://crates.io/crates/oxc_resolver) | ESM and CommonJS resolution of import specifiers to files | 11.24.3 | Stable major |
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

**The minimum Rust version, not the dependency count, decides where this code lives.**
Cargo’s `rust-version` applies to a whole package.
Every front end above except `syn` needs a newer compiler than fdu’s 1.85, so a build
feature on `fdu-core` would either raise the core’s minimum or leave the feature
unbuildable at the declared minimum.
There are three ways out:

- **A fourth crate** with its own `rust-version`, depending on `fdu-core`. The design
  principles allow a new crate only for an external consumer or
  [a boundary the compiler must enforce](../architecture/fdu-design-principles.md#three-crates-not-more);
  a minimum-Rust split is such a boundary, but each crate also costs a version, a
  publish, and a semver promise.
- **Raise fdu’s minimum to 1.98**, which puts the burden on every library consumer for
  the sake of an optional capability, and moves again with each weekly front-end bump.
- **Stay inside `fdu-core`** with tree-sitter 0.26.x (Rust 1.84), `syn` (1.71), and
  fdu’s own Lean scanner behind a deletable build feature, as `watch` is.
  This keeps three crates and the current minimum, and gives up oxc’s scoped references
  and the ruff parser.

### Language Servers

**The protocol.** LSP 3.18 offers the right requests: `documentSymbol`,
`workspace/symbol`, `references`, call hierarchy, type hierarchy, and semantic tokens
([specification](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.18/specification/)).
It has no whole-project request, and clients “must not send JSON-RPC requests in
batches”. A full extraction is a round trip per file for symbols and per symbol for
references and calls.

**The servers:**

| Server | Status | Scale | Batch output | Incremental |
| --- | --- | --- | --- | --- |
| rust-analyzer | weekly releases | 12–16 GB reported on large workspaces ([discussion](https://github.com/rust-lang/rust-analyzer/discussions/20871)); no persistent cache, so every start is cold ([#4712](https://github.com/rust-lang/rust-analyzer/issues/4712)) | `scip`, `lsif`, `analysis-stats` subcommands, unstable | salsa, in LSP mode |
| TypeScript 7 (native) | 7.0 on 2026-07-08; 7.1 beta | Builds 8–12 times faster; VS Code’s language service fell from 5.2 to 4.2 GB ([announcement](https://devblogs.microsoft.com/typescript/announcing-typescript-7-0/)) | none; 7.0 has no API, 7.1 adds one consumed from Node | yes |
| ty (Astral) | beta, 0.0.115 | Edit-to-diagnostics in 4.7 ms on PyTorch, against 386 ms for Pyright ([Astral](https://astral.sh/blog/ty)) | none | salsa |
| Pyrefly (Meta) | 1.5.0 | 1.85M lines/s on 166 cores, vendor figure ([pyrefly.org](https://pyrefly.org/)) | `check --report-scip`, an experimental JSON dependency graph | yes |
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
For a whole-tree dump it multiplies round trips, needs each project’s real
configuration, and holds gigabytes per language.
It belongs in a later live mode over an opened root, not in an fdu report.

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
- **fdu’s content cache already has the shape of a JetBrains stub index.** JetBrains
  requires that stub data depend only on the file’s own content, carry a version that
  invalidates old entries, hold declarations rather than bodies, and intern names;
  symbol search runs over those stubs before any resolution, and stale keys are verified
  on read
  ([stub indexes](https://plugins.jetbrains.com/docs/intellij/stub-indexes.html)). Those
  are fdu’s cache rules already.
  A project symbol index is then a reduce over cached per-file facts, which neither Zed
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
  [`scip` crate](https://crates.io/crates/scip) 0.10.0 needs only Rust 1.81. An index is
  a stream of per-file Documents, each with occurrences, symbols, and relationships;
  symbols are strings such as `scheme manager package version descriptors`, deliberately
  denormalized because integer IDs in LSIF made indexer bugs break whole repositories
  ([design](https://github.com/scip-code/scip/blob/main/docs/DESIGN.md)). Producers:
  `rust-analyzer scip`, Pyrefly `--report-scip`, scip-python (a Pyright fork on Node),
  and scip-typescript 0.6.2, which still runs on the TypeScript 6 API.
- **LSIF** is superseded by SCIP. **Kythe** is pre-1.0 and slow-moving.
  **Glean** is a Haskell server over RocksDB, not embeddable.
  **stack-graphs** was archived on 2025-09-09. **CodeQL**’s command-line terms allow
  only open-source code, research, and query testing, which rules it out for a general
  tool.

Every index here depends on the whole project, so it is keyed by project identity (lock
files, configuration, toolchain version, tree digest), never by one file’s content.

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
  - `.ilean` files are JSON, format version 6, with a module’s direct imports,
    declaration ranges, and every reference tagged with the declaration it occurs in
    ([References.lean](https://github.com/leanprover/lean4/blob/master/src/Lean/Server/References.lean)).
    Mathlib’s cache ships them for every module
    ([Cache/IO.lean](https://github.com/leanprover-community/mathlib4/blob/master/Cache/IO.lean)),
    so `lake exe cache get`, about three minutes, provides a declaration graph that a
    full build, about an hour on a laptop, would otherwise produce.
  - [doc-gen4](https://github.com/leanprover/doc-gen4) writes a SQLite `api-docs.db`
    with declaration kinds, types, docstrings, and ranges, after a build.
  - [jixia](https://github.com/frenzymath/jixia) emits per-file JSON with types and a
    reference graph, but needs a jixia built on the exact toolchain.
  - `lean4export` (in core since 4.35.0) exports proof-term dependencies.
- **Scale.** Mathlib has more than 9,000 files, 142,410 definitions, and 297,400
  theorems ([statistics](https://mathlib.org/mathlib_stats.html)).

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
tree’s directory names, parents, file names, and sizes in five encodings.
On a Rust toolchain directory (`~/.rustup`, 3,427 directories and 73,928 files):

| Encoding | Raw | gzip -6 | zstd -3 | zstd -19 |
| --- | ---: | ---: | ---: | ---: |
| Nested objects (cc.json 1.x, d3 `hierarchy`) | 5.75 MB | 0.48 MB | 0.41 MB | 0.28 MB |
| JSON Lines with full paths | 9.70 MB | 0.52 MB | 0.50 MB | 0.35 MB |
| Row arrays with a header | 2.76 MB | 0.44 MB | 0.44 MB | 0.30 MB |
| **Columnar arrays with a parent table** | **2.60 MB** | **0.36 MB** | **0.29 MB** | **0.21 MB** |
| SQLite, vacuumed | 2.73 MB | 0.86 MB | 0.83 MB | 0.65 MB |

Columnar arrays are 2.2 times smaller than nested objects raw, 25% smaller gzipped, and
zstd saves another 20–40% over gzip.
Compression closes most of the gap on disk; columnar layout still matters for parse time
and memory in the consumer, which holds the raw form.
The earlier list-JSON comparison shows the larger cost is fdu’s per-row verbosity, not
nesting.

## Key Insights

- **fdu’s comparative advantage is the walk, the cache, and the rollup, not the type
  checker.** The design that keeps fdu fast makes it a join layer: it computes cheap
  per-file facts itself, imports expensive project-level facts from the tools that
  already produce them, and rolls up both by directory.
- **The per-file cache is already the right incremental model.** Salsa pays for derived
  cross-file queries; tree-sitter’s incremental reparse pays for editor edits.
  fdu sees whole new file contents and already reopens only changed files.
  Per-file facts cached like line counts, plus a link pass over cached facts recomputed
  on demand, gives incremental update without either framework.
  JetBrains’ stub indexes are the proof at scale that this shape works.
- **Missing must never read as absent.** A name-matched edge is not a resolved one, an
  unattempted edge kind is not “no dependency”, and a language without an extractor is
  not a file with no symbols.
  This is the existing
  [unavailable-is-not-zero rule](../architecture/fdu-design-principles.md) applied to
  graphs: every edge says how it was found, and coverage says what was attempted.
- **Lean inverts the usual cost order.** For most languages, syntax is cheap and
  semantics expensive.
  For Lean, syntax is extensible and hard to parse, while the compiler’s reference index
  is a cached artifact.
  A lexical scanner plus `.ilean` is better than any parser.
- **The treemap work does not wait for the structure work.** It needs no new analysis,
  serves Metabrowser’s switch to fdu, and fixes an export cost that every later table
  would inherit.

## Comparison Matrix

Recommended source for each language and tier:

| Language | Lines (fdu today) | Per-file structure | Resolved edges (batch, imported) | Live (later) |
| --- | --- | --- | --- | --- |
| Python | ✅ | `ruff_python_parser` pinned exactly, with a small fdu binder; tree-sitter-python as a fallback | Pyrefly `--report-scip` | ty over LSP |
| TypeScript | ✅ | `oxc_parser` + `oxc_semantic`; `oxc_resolver` for import edges | scip-typescript now; a TypeScript 7 or tsrs indexer when one exists | TypeScript 7 over LSP |
| Rust | ✅ | `ra_ap_syntax` (error-tolerant), or `syn` at a lower minimum Rust | `rust-analyzer scip` | rust-analyzer over LSP |
| Lean 4 | ❌ not recognized | fdu lexical declaration scanner | `.ilean` v6, joined with doc-gen4’s `api-docs.db` | `lake serve`, from `.ilean` |
| Others | 11 more languages | tree-sitter with fdu-owned queries | any SCIP indexer | that language’s server |

## Options Considered

### Option A: Metrics on Every Row, and a Compact Format

**Description:** two changes in `fdu-core`, presented by every surface.
First, the answer model: list and tree rows carry every requested metric (files, bytes,
allocated bytes, and each requested content metric per population), not one
`sort_value`, with optional per-directory language breakdowns.
That is the next report schema version.
Second, a compact columnar format: `--format` gains a serialization of the same answer
as named columnar tables with a parent-id directory table, written plain, zstd, or gzip.
Because
[formats are serializations, not features](../architecture/fdu-design-principles.md#formats-are-serializations-not-features),
it must parse back to the same value as the JSON report, and it can drop rows only
through the same display bounds and exact remainders every format honors.
Metabrowser’s heaviest-first node budget is such a bound.

**Pros:**

- Serves the treemap use case completely, with no new analysis or dependency.
- One answer model: no second export to keep in parity, and the existing goldens and
  Python parity cover it.
- File Rollup Format’s extensible measures and Metabrowser’s compact encoding already
  fit it.
- The directory and file tables become the spine that structure tables reference.

**Cons:**

- A report schema bump and golden churn across surfaces.
- A columnar writer beside the existing field walk in `report_format.rs`.

### Option B: An fdu-Owned Structure Analyzer

**Description:** per-file extraction of symbols, docstrings, and syntactic edges as a
new analyzer, cached in the content cache by file identity and front-end version.
Two variants, decided by the spike:

- **Hybrid:** native front ends for the required languages (oxc, the ruff parser,
  `ra_ap_syntax`), an fdu lexical scanner for Lean, and tree-sitter with fdu-owned
  queries as the extension mechanism, in a fourth crate with its own minimum Rust.
- **Inside the core:** tree-sitter 0.26.x with fdu-owned queries for Python, TypeScript,
  and Rust (or `syn` for Rust), and the fdu Lean scanner, behind a deletable build
  feature in `fdu-core`.

**Pros:**

- Fast, per file, incremental through the existing cache, and independent of project
  configuration or builds.
- Answers the structure use case for every language, including those with no index.

**Cons:**

- The hybrid brings three weekly-breaking dependency families (oxc, ruff, rust-analyzer)
  plus a C toolchain for tree-sitter, each pinned exactly, each upgrade a coordinated
  minimum-Rust bump, and a fourth crate.
- The 14-day cool-off keeps them about two weeks behind upstream at all times.
- Syntactic edges are name-matched, so call graphs are approximate in both variants.

**The case for the core variant:** one dependency family, one query language, uniform
output, no new crate, no minimum-Rust change, and every new language costs a grammar and
a query file.
It gives up oxc’s scoped references and accuracy, Python docstrings without
custom queries, and possibly speed: tree-sitter’s throughput is unpublished and may be
well below the native parsers’.
That trade should be decided by measurement, not preference.

### Option C: Delegate Structure to Language Servers

**Description:** drive each language’s server headlessly and collect `documentSymbol`,
references, and hierarchies.

**Pros:**

- Resolved, editor-grade answers with no parser maintenance in fdu.

**Cons:**

- No bulk request; round trips per file and per symbol; gigabytes per server; every
  project must be configured and often built; cold starts.
  Incompatible with fdu’s speed bar.

### Option D: Import Offline Indexes as Optional Joins

**Description:** read SCIP indexes and Lean `.ilean` files that other tools produced,
match their documents to fdu’s file rows by path, and upgrade syntactic edges to
resolved ones.

**Pros:**

- Resolved semantics with no type checker in fdu; the `scip` crate fits fdu’s minimum
  Rust.
- Batch, opt-in, and explicit about the project identity it came from.

**Cons:**

- Staleness: an index describes the tree it was built from, so it must record and check
  that identity.
- Coverage depends on which indexers the user ran.

## Recommendations

1. **Build Option A first.** It is the whole treemap use case, a direct step toward
   Metabrowser running on fdu, and the base every structure table hangs from.
   Name populations and measures as File Rollup Format does so Metabrowser can adopt it
   without translation.
   CodeCharta cc.json and a flat `id`/`parent` table are adapters; whether they are fdu
   formats or small converters over the compact format is a question for the plan.
2. **Add Lean to the counter now**, through the epic below.
   It is independent of everything else and makes Lean repositories legible in every
   existing view.
3. **Before choosing structure front ends, measure them.** One spike runs oxc,
   `ruff_python_parser`, `ra_ap_syntax`, `syn`, and tree-sitter (Python, TypeScript,
   Rust) over the same real trees against fdu’s counter, recording bytes per second,
   peak memory, extraction recall against a hand-checked sample, and binary size, under
   the [performance loop](../guides/performance-loop.md).
   Choose between Option B’s hybrid and core variants on that evidence, and prefer the
   core variant unless the native front ends are clearly faster or more accurate.
   tree-sitter 0.26.x must be among the candidates, since only it fits the current
   minimum Rust.
4. **Build Option B as an analyzer**, presented by the command line and Python.
   If the spike chooses the hybrid, update the
   [design principles](../architecture/fdu-design-principles.md#three-crates-not-more)
   and the [surface architecture](../architecture/fdu-surface-architecture.md) for a
   fourth crate first. Extraction runs only on request, is bounded per file (size cap,
   node budget, cancellation), and caches by file identity plus front-end and query
   versions. It must not add cost to `--analyze=code`, whose cold path is already six
   times scc’s CPU (`fdu-xpwv`).
5. **Import, do not compute, resolved semantics** (Option D): `.ilean` first, because it
   is free for Mathlib and has no dependency, then SCIP.
6. **Leave language servers to a later live mode** for opened roots, with async-lsp and
   gen-lsp-types, and only after the batch tiers exist.

### Proposed Export Shape

A sketch to settle in the implementation plan, not a contract:

- **Container:** the compact format of Option A, one JSON object of named columnar
  tables (each column an array, all columns of a table the same length), plain, zstd, or
  gzip; a JSON Lines variant streams table chunks for very large trees.
  It serializes the report answer, so it carries the report schema’s identity, and
  symbol and edge tables are new parts of that answer when the structure analyzer runs.
  Whether they warrant a schema family of their own, as stream and cache status have, is
  a question for the plan.
- **`meta`:** schema, generator, root, request, populations, the type registry identity,
  position encoding (UTF-8 bytes, 0-based lines, as SCIP), the kind vocabulary with its
  LSP and SCIP mapping, and coverage per language: which extractor ran, at what version,
  and which edge kinds it attempts.
- **`dirs`:** parent, name, and rolled-up files, bytes, allocated bytes, and requested
  metrics per population.
  Row index is the ID.
- **`files`:** directory, name, type, and per-file metrics.
- **`strings`:** an optional intern table for names, signatures, and docstrings.
- **`symbols`:** file, enclosing symbol, kind, name, start and end lines, name line,
  signature, docstring, visibility, and a stable `key`.
- **`edges`:** source symbol or file, kind (`imports`, `calls`, `references_type`,
  `inherits`, `implements`, `overrides`), target symbol or none, target text as written,
  target module, `resolution` (`resolved`, `ambiguous`, `external`, `unresolved`), and
  `via` (`syntax` or `semantic`, naming the source index).

Kinds are an open lower-case vocabulary based on LSP’s, extended with `trait`, `union`,
`macro`, `type_alias`, and `impl`, plus Lean’s `theorem`, `instance`, `structure`, and
`inductive`, each mapped to its nearest LSP number.
Integer IDs are positional and fast but unstable across runs; the string `key`, a path
plus a SCIP-style descriptor chain such as `src/report.rs Report#render().`, is what
diffs and joins use.
Containment comes from `files.dir` and `symbols.parent`, not edges.
Shape changes follow the report schema rule: a field’s name, type, or meaning changing
bumps the version, and goldens hold it.

Call graphs are `edges` of kind `calls`; type-dependency graphs are `references_type`,
`inherits`, and `implements`; structure views nest `symbols` by `parent` under the file
and directory tables.
All three are consumer code.

## Next Steps

Research is `fdu-daig`. Two epics carry the work:

**Lean 4 support, `fdu-2h8m`:**

- [ ] Classify Lean sources and Lake artifacts (`fdu-e1nf`).
- [ ] Count Lean code, comment, and blank lines, with a differential against tokei and
  scc on Mathlib (`fdu-l3eo`).
- [ ] Separate documentation-comment lines in code counts (`fdu-a51g`).
- [ ] A lexical Lean declaration and doc-comment extractor (`fdu-labw`), after the
  structure schema.
- [ ] Spike: read `.ilean` files for declarations, references, and imports (`fdu-3nno`).

**Code structure tier, `fdu-0dc4`:**

- [ ] Every requested metric on every row, and a compact columnar format (`fdu-ew7q`):
  the treemap use case, first.
- [ ] Treemap and graph adapters: CodeCharta, flat `id`/`parent`, node-link
  (`fdu-gjdc`).
- [ ] Spike: measure the structure front ends against fdu’s counter (`fdu-mxr2`).
- [ ] The structure analyzer and its symbol and edge tables (`fdu-7osi`), after the
  export and the spike.
- [ ] Spike: import SCIP indexes and `.ilean` as semantic joins (`fdu-q4hv`).

The Lean counter work and the row-metrics export are independent and can start now.

## Methodology

- fdu measurements used the released 0.6.0 binary on this repository with `--cache=off`:
  the list command above with `--ignored=exclude`, and the tree and files views for
  comparison. The columnar comparison re-encoded the same rows in Python.
- The encoding table comes from the committed script, run once with zstd 1.5.7 and Apple
  gzip on 2026-11-30; it measures encoding overhead only.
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
  `scip` time on a large workspace, the Lean server’s memory on Mathlib, and the Lean
  tree-sitter grammar’s parse rate on Mathlib.

## References

- Predecessors:
  [fast file-type and content metrics](research-2026-08-12-fast-file-content-metrics.md),
  [codebase analysis](research-2026-09-26-codebase-analysis.md), and the
  [source-line counters survey](research-2026-09-29-sloc-tools-survey.md); the
  [research index](README.md)
- fdu: [machine output](../../machine-output.md),
  [design principles](../architecture/fdu-design-principles.md),
  [surface architecture](../architecture/fdu-surface-architecture.md),
  [supply-chain policy](../../../SUPPLY-CHAIN-SECURITY.md)
- Metabrowser:
  [File Rollup Format](https://github.com/jlevy/metabrowser/blob/main/docs/project/architecture/file-rollup-format/file-rollup-format.md),
  [Lean plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-11-25-lean-language-support.md),
  [fdu provider plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-08-23-inventory-provider-refactor-and-fdu-adoption.md)
- Primary sources are linked beside each finding.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
