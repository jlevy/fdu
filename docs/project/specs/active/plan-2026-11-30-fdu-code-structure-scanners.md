# Plan: Code Structure from fdu-Owned Scanners

**Date:** 2026-11-30

**Author:** fdu project, with Claude Opus 5.5

**Status:** Draft, for external design review.
Layers 1 to 3 implement its first phase, which needs nothing from that review; layer 4
and above start only after the review approves the plan (`fdu-zhcm`), which then closes
in a small change of its own.
It turns the
[code structure research](../../research/research-2026-11-30-code-structure-and-semantic-indexes.md)
into one focused approach, chosen by the maintainer after that research and its review.

## Overview

fdu should show what is inside a codebase, not only how big it is: the modules, types,
classes, functions, and docstrings in each file, how files import one another, and
totals of all of that rolled up by directory, so a treemap can be sized by definitions
as easily as by bytes and a separate tool can draw an outline, a file dependency graph,
or an approximate call graph.

The approach is to grow fdu’s own streaming line counter into **small, fdu-owned
structure scanners**, one per language, rather than to embed full parsers.
fdu’s counter already tracks strings, comments, raw strings, heredocs, and regular
expressions for 15 languages, 16 once layer 1 (#239) adds Lean, which is most of what
makes lexing hard. A scanner adds a bracket or indentation stack and recognizes
declarations, doc comments, and imports at the right nesting.
For rollups and visualization, 98–100% accuracy is enough, and a scanner that reaches it
is fast, has no dependencies, runs in the same pass as line counting, and caches per
file like everything fdu already analyzes.

Full parsers still have a role: as **test oracles**. Python’s own `ast` module, oxc,
rust-analyzer’s syntax crate, and Lean’s `.ilean` files measure each scanner’s accuracy
on real corpora in a harness outside the engine, and never ship.

What the scanners find is assembled into **one graph**, reported as a view of fdu’s
ordinary report: directories, files, and every entity (types, classes, functions,
methods, fields, and the rest) as nodes, containment from folders down to members, and
direct dependencies (imports, inheritance, type uses, calls) as edges, within and across
files.
Rows gain entity tallies, the number of classes, functions, and so on per file and
per directory, beside code lines, and entities have a metrics slot for later measures
such as complexity. Every part costs nothing unless it is requested.

The cache already lets structure be added without cost to what is cached today: layer 2
(#241) gives each analyzer unit its own cached records, so asking for structure never
evicts line counts, and a file is analyzed again only when it changes or when an
analyzer its unit depends on does.

## Goals

- **Accurate enough to trust a rollup.** Per language and per kind, type and callable
  entities found with at least 99% recall and precision against an oracle on a real
  corpus; members, values, doc attachment, relations, and imports at least 98%. Each
  language’s accuracy is stated per facet (entities, in-file edges, imports, and
  cross-file edges) in the analyzer’s entry in every report’s `analysis`: `complete`
  only where the oracle harness measured that facet at its target, `partial` where it
  measured it below, and `unmeasured` where no oracle has graded it yet
  ([coverage and accuracy](#coverage-and-accuracy)).
- **Every mappable entity, not only functions.** Each scanner extracts the declarations
  a visualizer draws as nodes: modules and namespaces, types of every form (classes,
  structs, enums, interfaces, traits, unions, type aliases, Lean structures and
  inductives), their fields, members, and variants, functions and methods, constants and
  module-level values, and implementation blocks, with containment and the inheritance
  and implementation facts that connect types.
  The [entity model](#entity-model) fixes the kinds and what counts as each.
- **JavaScript, TypeScript, Python, Rust, and Lean 4** first, each tested on its own
  corpus against its own oracle, through one scanner framework that makes each further
  language a scanner plus its corpus, not a new dependency.
- **Fast and compatible with fdu’s content pass.** Scanners read the same 64 KiB chunks
  the line counter reads, in the same pass, with bounded memory per file and no file
  size cap. Structure costs nothing unless it is requested, and when it is, the marginal
  cost over `--analyze=code` stays within a budget the first measurement sets.
- **Idempotent and cached by file.** The same files give byte-identical output.
  A file is scanned again only when its metadata fingerprint changes, exactly as line
  counts are today, and changing one analyzer’s identity, version, or options
  invalidates only the record sets that depend on it: its own unit’s, and those of units
  that declare it as an input.
- **Tallied and rolled up like every other metric.** Entity counts per kind (classes,
  functions, methods, interfaces, and the rest), documented entities, and doc-comment
  lines appear on every file and directory row beside code lines, on the command line as
  well as in JSON, and partition by population, so treemaps and the languages view can
  use them.
- **Room for per-entity measures.** Entity nodes carry a metrics slot, filled in the
  first version only with each entity’s line span, and designed for later measures such
  as function length and cyclomatic complexity without a schema change.
- **One graph, in the ordinary report.** Directories, files, and every entity come out
  as nodes of one `graph` view of `fdu.report`, with
  [one documented shape](#the-graph-view), containment from folders down to members, and
  relations as edges, carrying the envelope, provenance, and tree status every report
  carries, identical through the Rust and Python APIs and fdu’s JSON output.
  A report consumer draws a graph of every entity across every file, nested in its files
  and folders, without parsing source or knowing a language.
  Metabrowser’s route to it is [open](#python-and-metabrowser).
- **One answer on every surface.** The engine owns the capability; the command line and
  the Python package present it through the `Query`, `Selection`, and `ViewSpec` values
  every report uses, and the golden corpus and Python parity cover it.

## Non-Goals

- **Type checking or cross-package resolution.** Which overload a call reaches, inferred
  types, and edges into dependencies are resolved semantics; importing them from SCIP
  indexes and `.ilean` files is a follow-on (`fdu-q4hv`, `fdu-3nno`).
- **Embedding full parsers in fdu.** oxc, the ruff parser, rust-analyzer’s crates, and
  tree-sitter are not runtime dependencies.
  They may be test oracles.
- **Language servers.** No LSP client.
- **Exact call graphs.** Calls are recorded as written and matched by name, labelled as
  such; they are good enough to draw, not to prove.
- **Opened-root serving.** Content analysis at an opened root, and paged reads of the
  graph there, are separate engine work (`fdu-77wc`); this plan serves one-shot reports,
  retained indexes, the command line, and Python.
- **Macro and attribute expansion.** Items generated by Rust macros, Lean attributes
  such as `@[to_additive]`, or TypeScript decorators are not seen; output is labelled
  source-declared.

## Background

### What fdu Does Now

The content pass (`crates/fdu-core/src/content.rs`) reads each candidate file in 64 KiB
chunks and feeds the requested analyzers: `content-basic-v1` for lines and raw words,
`code-sloc-v1` for code, comment, and blank lines, and the prose analyzers for words.
`code-sloc-v1` is a streaming state machine per language that classifies a line in
pieces over a bounded window, so a one-line minified file costs a worker the window, not
the file.
Its metrics are registered in one table, `METRICS`, each owned by a requestable
unit (`AnalysisSet`) and an analyzer identity.

Results are cached in a content sidecar beside the metadata snapshot.
Each record is keyed by the file’s metadata fingerprint and admitted only if that
fingerprint still matches the live file, so an unchanged file is never read again.
On `main`, the sidecar holds **one analyzer set per root**: its identity is the engine,
entry tier, analyzer set, options, and analyzer versions, and a request whose identity
differs reads every file again and replaces it
([engine architecture](../../architecture/fdu-engine-architecture.md#content-index-and-sidecar)).
On a checkout of this repository holding its build output (39,370 files, as review A
measured it at the time), `--analyze=code`, then `words`, then `code` read every file
three times, about 7 s each, before a fourth `code` run served from the cache in 1.4 s.
A structure analyzer added to that design would make structure and line counts evict
each other, which is why layer 2 replaces it
([cache](#cache-one-record-set-per-analyzer-unit)).

### Why Scanners, Not Parsers

The research measured the alternatives
([research, Rust-native front ends](../../research/research-2026-11-30-code-structure-and-semantic-indexes.md#rust-native-language-front-ends)):

- **Native parser crates** (oxc, `ruff_python_parser`, `ra_ap_syntax`) are accurate and
  pure Rust, but bring 137 crate versions new to fdu, add 2.76 MB to every binary and
  wheel, ship breaking releases weekly, and need the whole file in memory, which breaks
  the chunked content pass.
  A probe holding them built clean in 65 to 84 s per front end and 78 s for all three,
  one run each, so those figures give the order of a minute beside fdu’s own 112 s, not
  a measured marginal cost.
- **tree-sitter** compiles C, which `make cross-lint` and the release stability pass
  cannot check for the Windows and 32-bit Linux targets without cross C toolchains, and
  its throughput is unpublished.
- **Language servers** cost a request per file and gigabytes per server.

A scanner gives up the last 1–2% of accuracy, mostly in constructs a rollup or a picture
does not depend on, and keeps everything fdu is built on: one pass, bounded memory, no
dependencies, per-file caching, and its own release cadence.
Editors support half of that argument: they draw outline views from per-file extraction
rather than from the language server, and Zed and Helix do it with tree-sitter queries
over each file. That favors extracting structure per file, as this plan does; it says
nothing about scanners against parsers, since those editors use parsers.

### Reading of the Request

The maintainer asked for an approach where “everything is native”, covering the common
languages accurately with room to add more, fast and compatible with what fdu already
does. This plan reads “native” as fdu-native: code fdu owns, in Rust, inside the engine,
presented through the command line and the Python package like every other capability.
If “native Python” was meant literally (scanners written in Python), the
[open questions](#open-questions) say what would change.

## Design

### Approach

One new requestable unit, **structure**, with one analyzer identity,
`code-structure-v1`, that runs in the existing content pass beside `code-sloc-v1` and
reads that counter’s lexical state, which it declares as an input
([scanner framework](#scanner-framework)). It has two outputs per file:

1. **Additive metrics**, registered in `METRICS` like code lines, so every row carries
   them and they roll up and partition by population.
2. **A structure record**: the file’s symbols, its doc comments, and its edges as
   written, interned and compact, cached per file and read by the structure views and
   the export. For a project configuration file the link pass reads, the record holds the
   keys it needs instead.

Cross-file facts (which file an import names) are derived at report time by a bounded
link pass that reads only cached per-file records, configuration included, and is never
cached as a whole-tree artifact, so a changed file invalidates only its own record and
the link pass is recomputed from records that are all current.

### Components

#### Entity Model

An **entity** is a named declaration that a treemap, outline, or graph can place as a
node. Every scanner emits the same record for each one: kind, name, parent entity
(containment), start and end line, byte span, name line, a capped signature prefix,
attached doc text, visibility where the language marks it, modifiers (`async`, `static`,
`abstract`, `export`, `pub`, `private`, `noncomputable`), and decorators or attributes
as written. The file is the root of each file’s tree; directories come from the file
table, not from entities.

Kinds are one vocabulary across languages, each mapped to one LSP `SymbolKind` so
outline consumers can render them without a table of their own:

| Kind | LSP `SymbolKind` | JavaScript | TypeScript | Python | Rust | Lean 4 |
| --- | --- | --- | --- | --- | --- | --- |
| `namespace` | Namespace (3) |  | `namespace`, `module` blocks |  | `mod name { … }` and `mod name;` | `namespace … end` |
| `class` | Class (5) | `class` declarations and named class expressions | the same, `abstract` marked | `class` |  | `class` |
| `interface` | Interface (11) |  | `interface` |  |  |  |
| `trait` | Interface (11) |  |  |  | `trait` |  |
| `struct` | Struct (23) |  |  |  | `struct` | `structure` |
| `enum` | Enum (10) |  | `enum`, `const enum` |  | `enum` | `inductive` |
| `union` | Struct (23) |  |  |  | `union` |  |
| `type_alias` | TypeParameter (26) |  | `type X = …` | `type X = …` (PEP 695), `X: TypeAlias = …` | `type` | `abbrev` whose body is a type, when the scanner can tell; otherwise `function` |
| `impl` | Object (19) |  |  |  | `impl Type`, `impl Trait for Type`, named by both | `instance`, named or synthesized from its class and type |
| `function` | Function (12) | `function` declarations; `const`/`let`/`var` bound to an arrow function or function expression; default-exported anonymous functions, named `default` | the same, overload signatures folded into one entity with an overload count | `def`, `async def` outside a class | `fn` outside an `impl` or `trait` | `def`, `abbrev` |
| `method` | Method (6) | class methods, getters, setters, static methods | the same, plus interface method signatures | `def` directly in a class body other than `__init__`, with `@staticmethod`, `@classmethod`, and `@property` recorded as decorators | `fn` in an `impl` or `trait` |  |
| `constructor` | Constructor (9) | `constructor` | `constructor` | `__init__` |  | the constructor of a `structure` or `class` (`mk` unless named) |
| `field` | Field (8) | class fields | class fields and interface properties | annotated or assigned names directly in a class body | named and tuple struct fields | `structure` and `class` fields |
| `variant` | EnumMember (22) |  | `enum` members |  | `enum` variants | `inductive` constructors |
| `constant` | Constant (14) |  |  |  | `const`, `static` |  |
| `variable` | Variable (13) | module-level `const`, `let`, `var` bound to anything but a function or class | the same | module-level assignments and annotated assignments to simple names |  |  |
| `theorem` | Constant (14) |  |  |  |  | `theorem`, `lemma` |
| `axiom` | Constant (14) |  |  |  |  | `axiom`, `opaque` |
| `macro` | Function (12) |  |  |  | `macro_rules!`, `macro` | `macro`, `syntax`, `notation` with a name |

Where LSP has no kind of its own, the mapping follows rust-analyzer’s for the Rust kinds
(`trait`, `union`, `type_alias`, `impl`, `macro`), and Lean’s theorems and axioms map to
Constant because that is what Lean’s environment calls every declaration.
Each construct maps to exactly one kind: a Lean `inductive`’s constructors are its
variants, and only a `structure` or `class` has a `constructor`.

**Scope rule.** Entities are emitted at module, namespace, type, `impl`, `trait`, and
`instance` scope. Inside a function or method body, only named function and class
declarations are emitted, with the enclosing function as parent; local variables,
closures, lambdas, and anonymous expressions never are.
Lean `example` and anonymous `instance` blocks without a synthesized name, and `section`
blocks, are not entities, and no entity tally counts them; their lines stay in the code
counts. The oracle harness applies the same rule to each parser’s tree, so the scanner
and its oracle count the same things.

#### Relationships

Entities are related by **direct dependencies**: a function on the types in its
signature and the functions it calls, a class on what it extends, a field on its type.
Six edge kinds cover them, the same in every language:

| Edge | From → to | JavaScript, TypeScript | Python | Rust | Lean 4 |
| --- | --- | --- | --- | --- | --- |
| `imports` | file → file, or file → external module | `import`, `export … from`, `import()`, `require()` | `import`, `from … import` | `use`, `mod name;`, `extern crate` | `import`, `public import` |
| `extends` | type → type | `class … extends`, interface `extends` | class bases | trait supertraits | structure and class `extends` |
| `implements` | type or `impl` → interface, trait, or class | `implements` | (none; bases are `extends`) | `impl Trait for Type`, `#[derive(…)]` | the class an `instance` provides |
| `uses_type` | entity → type | type names in annotations, generics, return types, field types, and type alias bodies | names in parameter, return, and field annotations | names in parameter, return, field, `impl` target, and alias types | names in a declaration’s signature |
| `calls` | callable → callable | `name(`, `new Name(`, `this.name(`, `Name.name(` in a body | `name(`, `self.name(`, `Name.name(` in a body | `name(`, `Type::name(`, `self.name(` in a body | (see `references`) |
| `references` | entity → entity |  |  |  | a known declaration’s name in a body, since Lean application has no call syntax |

Lean’s `open` is not an edge: it brings a namespace’s names into scope, so the scanner
records it as scope for resolving names, as it records the names a Python or TypeScript
import brings in.

**Within a file, edges are resolved by the scanner.** A name is looked up in the
enclosing scopes, then the file’s own top-level entities, then the names its imports
bring in. All of that depends only on the file’s bytes, so in-file edges are part of the
cached per-file record and cost nothing on a warm run.
An edge whose target is in the same file is `resolved` with both endpoints known; one
whose name came from an import is `pending`, left for the link pass; one with no binding
is `unresolved` and keeps its text.
`pending` exists only in the per-file record: the link pass turns every pending edge
into one of the four values an answer carries.
The scanner holds no list of a language’s globals or built-ins, so a call such as
`console.log` or `print` has no binding and is `unresolved`; `external` means only that
the name came from an import whose target lies outside the tree.

**Across files, the link pass finishes them** (below): it resolves the import, finds the
named entity in the target file, and sets the edge’s target.
Method calls on values whose type the scanner cannot know (`x.area()` with `x` a
parameter) resolve only when exactly one candidate in the importing closure has that
name, and are otherwise `ambiguous`, with the number of candidates recorded.

Edges are aggregated per source, target, and kind with an occurrence `count`. Every edge
carries `via: syntax` until semantic joins (`fdu-q4hv`, `fdu-3nno`) can upgrade it.

**What is out of reach, and labelled so.** Entities generated by Rust macros and derive
expansion, Lean attributes such as `@[simps]` and `@[to_additive]`, TypeScript and
Python decorators that rewrite a class, `setattr` and other dynamic definitions, and
members added to a JavaScript prototype at run time.
The accuracy report lists these per language as source-declared limits, and the
analyzer’s `accuracy` is graded on source-declared entities only
([coverage and accuracy](#coverage-and-accuracy)).

#### Scanner Framework

A scanner is a streaming state machine per language, fed the same chunks as the line
counter, with this contract:

- **Shared lexing, declared as an input.** A scanner consumes the line counter’s lexical
  state (inside a string, a comment, a raw string, a heredoc, a regular expression)
  rather than re-deriving it, so string and comment handling has one implementation and
  one fixture corpus. The counter hands token boundaries to the scanner through a sink
  that is a type parameter of its state machine: a run without structure instantiates
  the empty sink, which compiles to nothing, so `--analyze=code` alone does the work it
  does today. Exposing tokens changes no count, so it does not move `code-sloc-v1`’s
  version. But a structure record is a function of the file’s bytes, the scanner, *and*
  the lexer, so the structure unit declares `code-sloc-v1` as an input
  ([declared inputs](#cache-one-record-set-per-analyzer-unit)). A lexing fix that moves
  `code-sloc-v1` therefore misses the structure set as well as the code set.
  Such fixes are likely: the counter lexes TypeScript, TSX, and JSX as JavaScript today
  (`content_code_metrics.rs`), and correcting that changes line counts and entities
  together. Giving each scanner its own lexer would keep the two units’ versions apart,
  at the price of two lexers to keep in step, which is the drift one lexer exists to
  prevent.
- **Bounded state.** A nesting stack (brackets, or indentation for Python), a
  look-behind for declaration keywords and the identifier after them, a **look-ahead
  buffer** holding a pending declaration header, and the pending doc comment.
  The look-ahead buffer decides what the first tokens cannot:
  `const f = async <T,>(x: T): Promise<T> => …` is a function only once `=>` follows its
  parameter list and return type; a Rust `impl<T: A<B>> Trait for Type where …` is named
  only at its `{`; and folding TypeScript overloads or attaching decorators holds a
  declaration open until the next one.
  Memory per file is bounded by the stack cap, the look-ahead cap, and the symbol cap,
  not by file size. A header longer than the look-ahead cap, nesting deeper than the
  stack cap, or more entities than the symbol cap records what it saw and counts the
  file as `capped` in the row’s structure coverage
  ([coverage and accuracy](#coverage-and-accuracy)), never a silent truncation.
- **Tallies past the caps.** The tallies count every entity the scanner recognizes,
  including those past the symbol cap, since a count needs constant state; only the
  record stops growing.
  A file capped this way therefore has more entities in its tallies than entity nodes in
  a graph, and its `capped` outcome says so.
  An entity the scanner cannot recognize, under a header past the look-ahead cap or
  nested below the stack cap, is not counted, so the same outcome marks the file’s
  tallies as lower bounds.
- **Caps that can be lifted.** The caps on symbols per file, signature bytes, and doc
  bytes bound the record set, so they are options of the structure unit and part of its
  identity, which layer 2 already admits per unit; a request that lifts them re-analyzes
  the structure set and the sets of units that declare structure as an input, such as
  the entity metrics. The stack and look-ahead caps protect a worker’s memory against
  adversarial input, as the counter’s line window does, so they are not liftable, and
  layer 4 records them in the principles as a deliberate exception beside the Markdown
  bound. Their values come from the layer 4 measurement.
  [Open question 4](#open-questions) asks whether every cap should be such an exception
  instead.
- **Output.** Entity records as the [entity model](#entity-model) defines them;
  relations and edges as written; and the additive counts.
- **Registration and dialect.** Scanners register per file type, like the counter’s
  syntax table. A file type without a scanner reports structure as unsupported, not as
  zero symbols. Where one file type spans dialects, the scanner takes the dialect from
  the file’s final extension, which the content pass passes beside the file type: `.ts`,
  `.mts`, and `.cts` are TypeScript, where `<T>(x)` is a type assertion; `.tsx` is
  TypeScript with elements, where it is not; and `.js`, `.mjs`, `.cjs`, and `.jsx` are
  JavaScript with elements allowed, since JavaScript has no prefix `<` for them to
  confuse. Classification, the `languages` view, and the type-rules fingerprint do not
  change, and a cached record already belongs to one path, extension included.

#### Language Scanners

| Language | Declarations | Docs | Edges as written | Known hazards |
| --- | --- | --- | --- | --- |
| Python | `def`, `async def`, `class` at statement start; nesting by indentation; decorators attached; class-body and module-level assignments (open question 6) | Docstring: the first statement of a module, class, or function body when it is a string literal | `import`, `from … import` (with relative level); calls `name(` inside a body | f-string nesting (PEP 701), line continuations, `match` as a soft keyword, definitions under `if TYPE_CHECKING` |
| TypeScript, JavaScript, TSX, JSX | `function`, `class`, `interface`, `type … =`, `enum`, `namespace`, `module`; class members; `const`/`let` bound to an arrow function or function expression; `export` and `export default` forms | The `/** … */` block immediately before a declaration | `import … from`, `export … from`, `import()`, `require()`; calls | JSX text and attributes, generic `<` against comparison, template literal nesting, overload signatures, decorators; dialect by extension |
| Rust | `fn`, `struct`, `enum`, `union`, `trait`, `impl` (with trait and self type), `mod`, `type`, `const`, `static`, `macro_rules!`; nesting by braces | `///`, `//!`, `/** */`, and `#[doc = …]` | `use` trees, `mod name;`, `extern crate`; calls | Items generated by macros, `r#` identifiers, `where` clauses, closures |
| Lean 4 | `def`, `theorem`, `lemma`, `abbrev`, `instance`, `structure`, `class`, `inductive`, `axiom`, `opaque`, `example` after attributes and modifiers; `namespace`, `section`, `end` | `/--` and `/-!` | `import`, `public import`; `open` as scope, not an edge | Notation, macros, and attributes that generate declarations; `h'` identifiers |

JavaScript and TypeScript share one scanner, with the dialect taken from the extension:
TypeScript adds type syntax (annotations, interfaces, type aliases, enums, namespaces,
generics), and JSX and TSX add element syntax.
They are measured as separate languages on separate corpora, so a TypeScript-only hazard
cannot hide a JavaScript regression or the reverse.
Lean needs `.lean` classified and counted first, which layer 1 (#239) does (`fdu-e1nf`,
`fdu-l3eo`). Later languages take the counter’s existing syntax table as their start:
Go, Java, C, C++, C#, Ruby, Shell, and the rest each need a scanner and a corpus.

#### Cache: One Record Set per Analyzer Unit

Layer 2 (`fdu-mla0`, #241) made the content sidecar one record set per analyzer unit,
each in a file of its own beside the snapshot (`<key>.<unit>.analysis.bin`, content
format 9). Each set is admitted under its own identity: the engine, the entry tier
(which holds the type rules), and that unit’s analyzers, versions, and options.
`lines` is the base: its record carries the file’s fingerprint, bytes, detection, and
line counts, and every other unit’s record is composed onto it.
A request loads only the sets of the units it names, reads a file only for the units
whose set lacks a current record of it, and writes back only the sets it changed.
Each set has its own bound of 512 MiB and 5,000,000 records; a set over it is not
written, and the warning names its unit.
The
[engine architecture](../../architecture/fdu-engine-architecture.md#content-index-and-sidecar)
describes the composition and its trust boundary as layer 2 rewrites that section.

Structure is a fourth unit with one addition: a **declared input**. Its records depend
on `code-sloc-v1`’s lexer as well as on its own scanners.
The rule, stated once here and referred to everywhere else in this plan: **a unit’s
identity covers every analyzer its records are computed from, so each declared input’s
identity, version, and options join the dependent unit’s identity.** The structure
unit’s identity therefore holds `code-sloc-v1`’s beside `code-structure-v1`’s, and the
entity-metric unit ([below](#entity-tallies-and-entity-metrics)) declares structure and
`code-sloc-v1` the same way, so lifting a structure cap misses the entity-metric set
too. The rule qualifies a sentence in the principles, “The analyzers are independent”: a
metric’s value for a file depends only on the file and its own analyzer *and that
analyzer’s declared inputs*, still never on which other analyzers a request ran.
The principles require the amendment before the change, so layer 4 amends that sentence
in the
[design principles](../../architecture/fdu-design-principles.md#one-scan-many-views)
first and then states the rule in the engine architecture where it registers the unit.

What this guarantees:

- **No eviction across units.** A code run leaves the structure set intact and a
  structure run leaves the code set intact, so switching between them, or between code
  and words, reads each unit’s files once.
  Layer 2 measured it on its own checkout of this repository (4,990 files):
  `--analyze=code`, then `words`, `code`, and `words` opened 4,818, 4,818, 0, and 0
  files, two full reads, one per unit, where the one-set sidecar opened 4,818 on every
  run.
- **Version changes reach exactly the units they affect.** A `code-structure-v1` version
  bump misses the structure set alone; a `code-sloc-v1` bump misses the code and
  structure sets; a lines change, which every record is composed onto, misses every set.
- **Idempotent output.** Records are deterministic functions of the file’s bytes and the
  versions in their unit’s identity; restore rebuilds roll-ups in a fixed order; the
  same files give the same bytes out, cached or cold.
  The path-independence test’s `units` phase, which layer 2 added, is extended to
  structure, and a cached-against-cold differential runs on every corpus.
- **Bounded storage.** The structure set has its own bound beside the others’, set from
  the record size per source megabyte that layer 4 measures.
  A set over its bound is not written, and the report says the cache was skipped.
- **Write cost.** Each set is written whole whenever one of its records changes, as
  [Write Every File Whole](../../architecture/fdu-design-principles.md#write-every-file-whole)
  requires. That is cheap for line counts: all three sets take 2.2 MiB on this
  repository. A structure set holds names, signatures, doc text, and edges for every
  entity, so on Mathlib’s hundreds of thousands of declarations one changed file could
  rewrite a large file.
  Layer 4 measures the structure set’s bytes per source megabyte, its total, and its
  write time after a one-file change, on this repository and on Mathlib, before setting
  the caps. If that write exceeds the speed budget, the set splits into shards by a hash
  of each file’s parent directory, each a file written whole under the same identity, so
  one changed file rewrites one shard.
- **Tallies held apart.** Every directory holds each unit’s tally inline (`MetricTally`
  in `content_index.rs`). The structure tally, about 25 counts, is held out of line and
  allocated only when a request names structure, so a code-only run’s directories stay
  the size they are.

The per-unit split changed the content format, so the first analyzed run after upgrading
reads every file once, as any format change does.

#### Link Pass

At report time, when the graph asks for cross-file edges, the link pass resolves each
import as written to a file in the tree, then resolves each `pending` relationship edge
to an entity in that file.
It reads only per-file records.
Project configuration is among them: in the content pass, the structure unit extracts
the keys each language’s resolution needs from the files that hold them, cached and
fingerprinted like any record:

| Language | Configuration files | Keys |
| --- | --- | --- |
| Python | `pyproject.toml` | Source roots: setuptools `package-dir` and `packages.find.where`, maturin `python-source`, Hatch’s wheel `packages`, and Poetry’s `packages` |
| TypeScript, JavaScript | `tsconfig.json`, `jsconfig.json` | `compilerOptions.baseUrl`, `compilerOptions.paths`, `extends` |
| Rust | `Cargo.toml` | `[package] name`, `[lib] path`, `[[bin]] path` |
| Lean | `lakefile.toml`, `lakefile.lean` | Each library’s `srcDir` and `roots` from `lakefile.toml`; from `lakefile.lean`, only the package root |

Each extractor is a bounded lexical reader of the named keys, registered by file name,
not a general parser: `tsconfig.json` is JSON with comments and trailing commas, which
the counter’s JavaScript lexing already reads, and the TOML keys are read by a bounded
reader of the named tables and keys, as `manifest_toml` reads the type-rules manifest
without a TOML dependency.
An `extends` chain is followed across records, at most eight levels and never round a
cycle; one that leaves the tree, such as a shared configuration in a dependency outside
the scan, is named in a note on the graph section.
A `lakefile.lean` is Lean code, which the extractor does not evaluate, so it contributes
the package root as the source directory, and a note on the section says that a
library’s own `srcDir` was not read.

Resolution, per language:

- **Python:** relative imports by package directory; absolute imports from the source
  roots above, or else from the nearest directories holding the top-level package, found
  from `__init__.py` files.
  A module resolves to `name.py`, then `name/__init__.py`, then a stub, `name.pyi` or
  `name/__init__.pyi`, then a compiled extension (`name.*.so`, `name.*.pyd`). So
  `from . import _native` in fdu’s own package resolves to `_native.pyi`, the only
  tracked file of that extension module.
  A name whose top-level package is not in the tree is `external`; one that is, but has
  no matching file, is `unresolved`.
- **TypeScript and JavaScript:** relative specifiers with the standard extension and
  index rules, then `paths` and `baseUrl`; a bare specifier neither maps is `external`.
- **Rust:** `mod name;` to `name.rs` or `name/mod.rs`; `use crate::…` against the module
  tree those files form from the crate root (`[lib] path`, or else `src/lib.rs` or
  `src/main.rs`); a `use` of a crate whose `[package] name` is in the tree resolves to
  that crate’s root, and other crates are `external`.
- **Lean:** module names to files under the source directories, `.lean` by default.

Each edge records `resolution` (`resolved`, `ambiguous`, `external`, `unresolved`) and
`via: syntax`. Nothing from the link pass is cached; it is a pure function of current
per-file records, configuration records included, so a changed `tsconfig.json` changes
the answer exactly as a changed source file does, and the report stays a pure reader
([Views Are Readers](../../architecture/fdu-design-principles.md#views-are-readers)). It
resolves only the edges whose source the answer keeps ([bounds](#bounds-and-defaults)),
so its work follows the answer’s size, not the tree’s.

#### The Graph View

The scanners’ entities, the file table, and the directory tree are assembled into one
graph: **every directory, file, and entity is a node, and every node has one parent**,
so containment runs from the root folder through subfolders and files down to classes,
methods, and fields as a single tree.
[Relationships](#relationships) between nodes, within a file or across files, are edges
in the same section.

**The graph is a view of the ordinary report.** `--view graph` is a `ViewSpec`, and its
section sits in the `reports` array of an `fdu.report` envelope beside any other view
the request names, so `--view tree,graph` returns both from one scan and one analysis
pass. It carries what every fdu answer carries: the request, `status` (`complete`,
`errors`, and coverage), `provenance` (`source`, `freshness`, and timestamps),
`analysis` (each analyzer’s identity and version), and, over several roots, the
envelope’s `roots`: each root’s directory is then a node whose `parent` is null, and
every node begins with `root`, its root’s position in `roots`, as list rows do.
Directory and file nodes are the tree view’s rows, with every field a tree row has:
`kind` (`dir` or `file`), sizes and counts, `complete` (false marks a directory’s
tallies as lower bounds), `entry_ignored`, the `ignored` tallies, times, and, from layer
3, the file’s classification and every requested metric.
A graph built over an unreadable subtree therefore says so exactly as the tree does.
The graph adds `id` and `parent` to those rows, and entity nodes beneath the files.
The same section is what the Rust API returns, what Python constructs its values from,
and what `--format json` writes; nothing about it depends on which surface asked.

**The graph implies no analysis.** Without structure, it still has something to show:
the directory and file nodes, with containment and the
[node bound](#bounds-and-defaults), which is the heaviest-first treemap a client such as
Metabrowser’s asks for.
So the graph has a metadata meaning, and by the principles’ rule
([cost flows one way](../../architecture/fdu-design-principles.md#one-scan-many-views))
naming it never turns a metadata report into a read of every file.
Entity nodes and edges appear when the request’s analysis includes structure
(`--analyze=structure`); without it the section has directory and file nodes only, no
edges, and a note naming `--analyze=structure`, as a view `full` omitted for lack of
analysis is named.
The `symbols` and `imports` presets show nothing without structure, so
they imply it, as `code` implies the code analyzer.

For `fdu --analyze=code,structure --view graph --size apparent --format json` over a
small TypeScript project, the section reads as below.
The envelope is elided, the directory and file nodes show only some of their tree-row
fields, and `metrics` takes whatever shape layer 3 gives every row.

```json
{
  "view": "graph",
  "limits": {"nodes": 4000, "edges": 4000, "depth": null, "min_share": null,
             "breadth": null, "entity_depth": null},
  "kinds": ["dir", "file", "namespace", "class", "interface", "trait", "struct",
            "enum", "union", "type_alias", "impl", "function", "method",
            "constructor", "field", "variant", "constant", "variable", "theorem",
            "axiom", "macro"],
  "edge_kinds": ["imports", "extends", "implements", "uses_type", "calls",
                 "references"],
  "nodes": [
    {"id": 0, "parent": null, "kind": "dir", "name": ".", "path": "",
     "bytes": 2652, "complete": true,
     "metrics": {"code_lines": 75, "entities": 5, "entities_interface": 1,
                 "entities_class": 1, "entities_method": 2, "entities_function": 1}},
    {"id": 1, "parent": 0, "kind": "dir", "name": "src", "path": "src",
     "bytes": 2652, "complete": true,
     "metrics": {"code_lines": 75, "entities": 5, "entities_interface": 1,
                 "entities_class": 1, "entities_method": 2, "entities_function": 1}},
    {"id": 2, "parent": 1, "kind": "file", "name": "shapes.ts", "path": "src/shapes.ts",
     "bytes": 2140, "classification": {"file_type": "typescript", "family": "code"},
     "metrics": {"code_lines": 61, "entities": 4, "entities_interface": 1,
                 "entities_class": 1, "entities_method": 2}},
    {"id": 3, "parent": 2, "kind": "class", "name": "Circle",
     "key": "src/shapes.ts Circle#", "lines": [8, 20], "bytes": 410,
     "modifiers": ["export"], "metrics": {"lines": 13}},
    {"id": 4, "parent": 3, "kind": "method", "name": "area",
     "key": "src/shapes.ts Circle#area().", "lines": [15, 17], "bytes": 61,
     "metrics": {"lines": 3}},
    {"id": 5, "parent": 2, "kind": "interface", "name": "Shape",
     "key": "src/shapes.ts Shape#", "lines": [3, 6], "bytes": 72,
     "doc": "A closed figure.", "modifiers": ["export"], "metrics": {"lines": 4}},
    {"id": 6, "parent": 5, "kind": "method", "name": "area",
     "key": "src/shapes.ts Shape#area().", "lines": [5, 5], "bytes": 16,
     "metrics": {"lines": 1}},
    {"id": 7, "parent": 1, "kind": "file", "name": "draw.ts", "path": "src/draw.ts",
     "bytes": 512, "classification": {"file_type": "typescript", "family": "code"},
     "metrics": {"code_lines": 14, "entities": 1, "entities_function": 1}},
    {"id": 8, "parent": 7, "kind": "function", "name": "totalArea",
     "key": "src/draw.ts totalArea().", "lines": [3, 9], "bytes": 190,
     "signature": "function totalArea(shapes: Shape[]): number",
     "metrics": {"lines": 7}}
  ],
  "edges": [
    {"from": 3, "to": 5, "kind": "implements", "text": "Shape",
     "resolution": "resolved", "via": "syntax", "count": 1},
    {"from": 7, "to": 2, "kind": "imports", "text": "./shapes",
     "resolution": "resolved", "via": "syntax", "count": 1},
    {"from": 8, "to": 5, "kind": "uses_type", "text": "Shape",
     "resolution": "resolved", "via": "syntax", "count": 1},
    {"from": 8, "kind": "calls", "text": "console.log",
     "resolution": "unresolved", "via": "syntax", "count": 1},
    {"from": 8, "kind": "calls", "text": "s.area",
     "resolution": "ambiguous", "candidates": 2, "via": "syntax", "count": 1}
  ],
  "omitted": {"nodes": 0, "edges": 0}
}
```

`s.area` is `ambiguous` because two methods named `area` are in the importing closure:
`Circle`’s and the `Shape` interface’s signature.
Each row also carries its content coverage, with a `structure` entry beside `lines` and
`code` ([coverage and accuracy](#coverage-and-accuracy)), elided here.

The rules that keep it parseable by anyone:

- **Nodes have one shape.** `id`, `parent`, `kind`, and `name` are always present.
  Directory and file nodes carry the tree-row fields above.
  Entity nodes carry `key`, `lines`, `bytes`, `doc`, `signature`, `visibility`,
  `modifiers`, `decorators`, and `metrics`, each omitted when empty rather than `null`,
  since most entities have no doc, decorators, or modifiers.
  A node the selection rejected but the answer keeps as the container of nodes it
  admits, such as a class under `--kind method`, carries `admitted: false`; the field is
  absent on every admitted node, so a client can always tell what the request selected
  from what holds it. A client that knows only `id`, `parent`, `kind`, and `name` can
  draw the whole tree.
- **Containment is `parent`, not edges.** It is a tree by construction, so a treemap, an
  outline, or a nested graph layout needs nothing else.
  The node-link adapter (`fdu-gjdc`) writes `contains` edges for tools that want
  containment as edges.
- **Ids are positions; keys are identity.** `id` is the node’s index in this section, in
  pre-order, with each parent’s children in the section’s sort order as the tree view
  lists them: largest first by default, ties broken by name for entries and by start
  line for entities. `key` (the research’s path-plus-descriptor key with its
  disambiguator) is stable across runs, for diffing two answers or caching on the
  client.
- **Edges have one shape too.** `from`, `kind`, `text`, `resolution`, `via`, and `count`
  are always present; `to` is present when the target is a node in this section;
  `candidates` counts an `ambiguous` edge’s possible targets; and `target_omitted: true`
  marks an edge whose target exists but a bound or the selection left out.
  `text` is the target as written.
  `resolution` is one of `resolved`, `ambiguous`, `external`, and `unresolved`; the
  selection takes a set of them, so they need no order.
  Edges are listed by source `id`, then kind in vocabulary order, then target `id` or
  `text`. In-file and cross-file edges are the same records: a client that wants only
  one file’s internal structure keeps the edges whose endpoints share that file.
- **Bounded, with exact remainders.** See [bounds and defaults](#bounds-and-defaults).
- **Deterministic.** The same files and request give the same bytes, cached or cold.
- **Versioned with the report.** The section is part of `fdu.report`. Adding an optional
  field or a kind is compatible; renaming a field or changing its meaning bumps the
  report schema, which the goldens hold.
  [Machine output](../../../machine-output.md) documents the section, with a JSON Schema
  for it that tier 1 checks every graph golden against
  ([tier 1](#tier-1-fixture-goldens) names the command).
  Graph clients therefore follow report schema versions; the compact export (`fdu-1blp`)
  is the answer for clients that want the graph smaller.
- **Every format.** JSON and YAML serialize the same value, and JSON Lines writes the
  section as one line, as it writes every section.
  Text and `--format tree` render the containment as an outline in the tree view’s
  layout, entity rows indented under their files with kind and line range, and close
  with a note counting the edges by kind and resolution; the edges themselves are in the
  machine formats. `--format paths` and `--format long` have no rendering for entities
  and refuse the graph by name.

#### Coverage and Accuracy

Two different questions, answered in the two places fdu already answers them:

- **What happened to each file** is content coverage, per row and per unit, in the shape
  rows already carry for `lines` and `code` (outcome counts such as
  `{"analyzed": 5, "binary": 2}`). Structure adds a `structure` entry with the outcomes
  `analyzed`, `unsupported` (a file type with no scanner), and `capped` (a protective
  cap stopped recognition, or the symbol cap stopped the record, so the file’s tallies
  are lower bounds or exceed its entity nodes).
  A directory’s entry sums its files’, as every coverage entry does.

- **How far to trust a scanner** is a property of the scanner’s version, not of the
  tree, so it belongs with the analyzer’s identity: `code-structure-v1`’s entry in the
  envelope’s `analysis.analyzers` carries `accuracy`, per language and per facet
  (`entities`, `in_file_edges`, `imports`, and `cross_file_edges`), each `complete`,
  `partial`, or `unmeasured`, as the [goals](#goals) define them.
  The values are a table compiled into the analyzer from the last accuracy report for
  its version, so they never depend on the files scanned.
  For TypeScript once its scanner is graded at target, the entry would read:

  ```json
  {"id": "code-structure-v1", "version": 1,
   "inputs": [{"id": "code-sloc-v1", "version": 4}],
   "accuracy": {"typescript": {"entities": "complete", "in_file_edges": "complete",
                               "imports": "complete",
                               "cross_file_edges": "unmeasured"}}}
  ```

  Cross-file relationship edges stay `unmeasured` for every language but Lean until a
  resolved oracle exists (`fdu-q4hv`), and the label says exactly that rather than
  marking the whole language partial.

#### Bounds and Defaults

The graph has a default bound of its own, because it answers a different question from
the tree’s, and it is a **new bound in the request model**, not a composition of the
tree’s depth, breadth, share, and row bounds.

- **Nodes are kept heaviest first, with containment kept.** The section keeps nodes by
  best-first expansion from the root: a node becomes eligible once its parent is kept,
  and the first eligible node in the sort key’s own direction is kept next, ties broken
  as `id` order breaks them.
  For size and every metric sort that direction is largest first, which is what
  “heaviest” means here; for `--sort time` it is newest first; for `--sort name` it is
  name order, which keeps a lexical prefix of each level and is rarely what a drawing
  wants. A node that lacks the sort key ranks last.
  `--reverse` reverses only the order siblings are listed in, and so their ids; it never
  changes which nodes survive, so a reversed graph never keeps the lightest nodes.
  Entities rank by their byte span under either size metric, since a span has no
  allocation. This is how Metabrowser’s treemap expands folders.
  It is not the tree view’s row limit, which is a pre-order cut that can spend every row
  inside one directory
  ([research](../../research/research-2026-11-30-code-structure-and-semantic-indexes.md#what-metabrowsers-treemap-requires));
  the engine architecture rejects a pre-order cut for tree pages for the same reason.
- **4,000 nodes by default.** The default answers “what are the 4,000 heaviest
  directories, files, and declarations under this root, each with its parent?”
  4,000 is Metabrowser’s own default budget, at which it measured a 0.76 MB response
  built in about 23 ms on a 35,790-file repository: a size a browser lays out.
- **4,000 edges by default.** The default answers “which dependencies of those nodes are
  strongest?”: the edges whose source is kept, heaviest by `count`, ties in edge order.
  About one edge per node keeps a drawing legible.
  Layer 9 measures edges per kept node on the tier 3 corpora and confirms or changes
  both numbers before the view ships.
- **One flag lifts both.** `--limit N` sets both bounds and `--limit all` returns the
  complete graph. `--depth`, `--min-share`, and `--breadth` bound the directory and file
  rows as they do in the tree, and entity depth bounds nesting below each file; all four
  default to unbounded in the graph, so the node budget is its one default bound.
- **Exact remainders.** A kept node that lost children carries `omissions` as tree rows
  do, one record per excluding bound, with the entries, files, bytes, and entities it
  withheld, so a drawing can show “and 312 more”.
  The section’s `omitted` counts the nodes and edges every bound dropped.
  An edge whose target a bound or the selection left out keeps its `text` and carries
  `target_omitted`.
- **The link pass follows the answer.** It resolves only the edges whose source is kept,
  so its work is proportional to the answer, not to the tree, and it needs no budget of
  its own. It runs whenever the answer holds edges, since every edge kind but `imports`
  can cross files; `--edges none` is the one request that skips it.
- **Before the link pass exists.** Layer 9 ships the graph before layer 10 adds the link
  pass. Its answers leave every `pending` edge out, count them in `omitted` as
  `pending_edges`, and say in a note that cross-file resolution is not yet available, so
  no edge an answer carries changes meaning when layer 10 resolves the rest.

#### Python and Metabrowser

**Python** reads the graph as it reads every report:
`fdu.report(root, query, analysis=…)` for one answer, or `fdu.open(root, analysis=…)`
for an `Index` whose `report(query)` answers repeated graph queries without reading
files again. Python constructs its values from the same answer, field for field.
Each answer is bounded like every report, and a client zooms in by asking again with a
subtree selection, which the per-file cache makes cheap.
There are no graph pages: page continuations belong to an opened root
([engine architecture](../../architecture/fdu-engine-architecture.md#reads-queries-and-paging)),
and an opened root runs no analyzers, so paged graph reads belong to `fdu-77wc`, with
content analysis at an opened root.

**Metabrowser** consumes fdu through an opened root, and its
[provider plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-08-23-inventory-provider-refactor-and-fdu-adoption.md)
rules out both routes above: it lists parsing fdu reports as a non-goal and forbids a
second inventory beside the opened root.
So the graph reaches Metabrowser only through one of two changes: content analysis and
graph reads at an opened root (`fdu-77wc`), or a change to Metabrowser’s provider plan
(its bead `mb-hej8`) that lets code views hold an `Index` opened with structure analysis
beside the opened root.
[Open question 8](#open-questions) asks which.
Since the graph implies no analysis, its metadata form is the heaviest-first,
node-budgeted tree `fdu-77wc` describes, so the treemap half of `fdu-77wc` needs the
node bound at an opened root, not content analysis there; only code-sized maps and
entities need the content tier.
Until it is settled, the graph serves report consumers, and Metabrowser is the client it
is designed for rather than its first.

#### Requesting the Graph

The graph carries the raw data, not a layout: every field a client might sort, group,
filter, or project on is a named key on the node or edge, so organizing the display is
the client’s choice and needs nothing fdu has not already written.

It is requested through the model every report uses: a `Query` holding a `Selection` and
`views: Vec<ViewSpec>`, which the command line and Python construct as they do for every
view, so the graph inherits their defaults, validation, and parity, and there is no
second request type.
Each control has a home on an existing
[axis](../../architecture/fdu-design-principles.md#six-axes-no-one-off-flags):

| Control | Axis | Command line | Default | Meaning |
| --- | --- | --- | --- | --- |
| The view | View | `--view graph` |  | `ViewSpec::Graph`; `symbols` and `imports` are presets over it ([views](#views-and-export)) |
| Metrics | Content | `--analyze` | the units the request names | `graph` implies nothing, since it has a metadata meaning; entities and edges need `--analyze=structure`. `symbols` and `imports` imply `structure`, as `code` implies the code analyzer |
| Subtrees | Selection | `--include`, `--exclude` | everything | Which subtrees’ nodes are returned. A selection over the scanned root, never a scope: files outside it are still scanned, so an edge leaving the selection resolves and is marked `target_omitted` |
| Node kinds | Selection | `--kind class,function` | every kind | Today’s entry kinds (`file`, `dir`, `symlink`, `other`) extended with the entity kinds; each family is filtered only when the list names one of its kinds, and a rejected node is still kept, marked `admitted: false`, as the container of nodes the selection admits |
| Edge kinds | Selection, new | `--edges imports,calls`, or `--edges none` | every kind | Which relationships are returned |
| Resolutions | Selection, new | `--resolution resolved,ambiguous` | all four | Which resolutions a returned edge may have |
| Entity depth | Selection, new | `--entity-depth 1` | unbounded | Nesting below the file: 0 is no entities, 1 top-level entities, 2 adds their members |
| Bounds | Selection | `--limit`, `--depth`, `--min-share`, `--breadth` | 4,000 nodes and 4,000 edges | [Bounds and defaults](#bounds-and-defaults) |
| Order | Selection | `--sort`, `--reverse` | size | `--sort` decides which nodes survive the node bound and the sibling order; `--reverse` reverses only the sibling order ([bounds](#bounds-and-defaults)) |

Three new Selection values, because none composes from what exists: `--kind` names what
a record is, not which relations it has, so edge kinds and resolutions need values of
their own; and `--depth` bounds the directory tree, while an entity’s nesting is
independent of how deep its file sits.
Each belongs to Selection because it decides which retained facts the query considers,
never what is scanned or cached, so narrowing one costs no re-analysis.
Layer 9 adds them to the principles’ axis table with the view, as the principles require
of a change to the query surface.
The flag spellings are proposals for review.
Two keys an earlier draft carried are not part of this request: a selection by language
([open question 10](#open-questions)), and a projection of fields, which belongs to
every report and so to `fdu-1blp`.

**One query, one answer.** The selection applies to every view of the request: under
`--kind class`, a tree row’s `entities` tally counts only classes
([One Query, One Answer](../../architecture/fdu-design-principles.md#one-query-one-answer-whichever-view-reports-it)).
So, with the bounds lifted, the graph’s *admitted* entity nodes of each kind equal the
matching tally, with one stated exception: in a file whose structure coverage is
`capped`, the tally also counts the entities past the symbol cap, which have no node.
Containers kept with `admitted: false` are not counted, since the selection rejected
them.

**Pay only for what is asked.** Each layer runs only when a request needs it, as fdu’s
other analyses do:

| Request | Work done |
| --- | --- |
| No `structure` in the analysis, whatever the view, `--view graph` included | None. Scanners do not run, the token sink compiles to nothing, and the structure record set is not loaded; a graph holds directory and file nodes from the index alone. |
| `--analyze=structure` with a list or tree view | Scanners on changed files only (others hit the cache); tallies roll up on rows. |
| `--view symbols`, or a structure graph with `--edges none` | The above, plus entity records read from the cache and assembled into nodes; no link pass. |
| A structure graph with any edge kind (its default), or `--view imports` | The above, plus the link pass over the kept nodes’ edges. |
| An entity metric from a later analyzer, such as complexity | The entity-metric unit’s record set, beside structure’s. |

**`--view full` and `--analyze=all`.** `full` is every summary view, and leaves out
unbounded enumerations such as `files`. `graph`, `symbols`, and `imports` enumerate
entities and edges, so `full` leaves them out too, and they are asked for by name.
Whether `--analyze=all` includes structure is [open question 9](#open-questions); the
recommendation is that it does, since `all` names the analyzer registry.

#### Entity Tallies and Entity Metrics

**Tallies on every row.** With `--analyze=structure`, every file and directory row
carries entity counts the way it carries code lines: `entities` in total,
`entities_<kind>` for each kind present (`entities_class`, `entities_function`,
`entities_method`, `entities_interface`, and so on), the groupings `types` (class,
interface, trait, struct, enum, union, type alias), `callables` (function, method,
constructor), and `documented` (entities with attached doc text), and
`doc_comment_lines`. Names use underscores, never dots, so each is one key in any path
or projection (`metrics.all.entities_class`). They are additive, so they roll up by
directory and partition by population like every other metric, and each is a `--sort`
key. The command line shows a compact tally beside the line counts (`entities`, `types`,
`callables`, and `documented`) in the list, tree, and languages views.
`entities` counts every kind, so Lean’s theorems and axioms, most of Mathlib’s
declarations, are in it, and `--sort entities_theorem` ranks by them.
JSON and the Python API carry every per-kind count.

**Metrics on entities.** Entity nodes have a `metrics` object of the same form as files.
The first version fills one entry, `lines` (the entity’s line span), which costs nothing
because the scanner already records ranges.
The slot is designed for more, each registered as an **entity metric** beside `METRICS`:

| Registry field | Meaning |
| --- | --- |
| `name` | The key, such as `cyclomatic` |
| `owner` | The requestable unit. Entity metrics share one, `entity-metrics`, with one `AnalysisSet` bit and one record set: `AnalysisSet` is a `u8` whose bits are persisted, and lines, code, words, structure, and this unit use five of its eight |
| `analyzer` | Identity and version, such as `code-complexity-v1`, part of the unit’s identity |
| `inputs` | The analyzers its records are computed from, `code-structure-v1` and `code-sloc-v1`, whose identities, versions, and options join the unit’s identity under the [declared-input rule](#cache-one-record-set-per-analyzer-unit) |
| `applies_to` | Kinds that carry it, such as `function`, `method`, and `constructor` |
| `rollup` | `sum`, which makes it an additive measure that partitions by population; `max`, which places it beside the measures, as pooled estimates are, because a maximum does not [partition](../../architecture/fdu-design-principles.md#a-roll-up-partitions-what-it-reports-on); or none |

Likely entries, none in the first version: `code_lines` and `comment_lines` within an
entity (the line counter’s classification attributed to ranges), `parameters`,
`statements`, `max_nesting`, and `cyclomatic` and `cognitive` complexity.
Each is a lexical count over a callable’s body (branch keywords and short-circuit
operators, for cyclomatic) that the scanners’ token stream already supports.
Adding one moves the entity-metric unit’s version, which re-analyzes that unit’s set
once and touches no other unit’s records; an unrequested entity metric is absent, never
zero.
A `sum` metric’s total per file and directory, such as total cyclomatic complexity,
appears among each row’s measures; a `max` metric’s, such as the longest function per
directory, appears beside them.

#### Views and Export

- **`graph` view**: the [graph](#the-graph-view) above, on every surface: directory and
  file nodes alone without structure, and entities and edges with it.
- **`symbols` preset**: `graph --edges none` with structure implied, restricted to
  entity nodes before the node bound applies, shown as rows of path, kind, name, parent,
  line range, and whether it is documented.
  It is a named preset over `graph`, as `largest` is over `files`, not separate
  machinery.
- **`imports` preset**: `graph --entity-depth 0 --edges imports` with structure implied,
  restricted to file nodes, shown as rows of importing and imported path.
  It needs the link pass, so it lands with it.
- **Row metrics** (`fdu-ew7q`, with `fdu-kxnb` and `fdu-a51g`): list and tree rows carry
  every requested metric, entity tallies included, so
  `--analyze=code,structure --view tree` sizes and colors a treemap by code lines,
  classes, functions, or documentation coverage.
- **Compact export** (`fdu-1blp`): a field projection for every report and a columnar
  serialization of the same answer, the graph’s nodes and edges as columns with an
  intern table for strings, entities and their edges in per-file chunks so a consumer
  replaces one file’s chunk when one file changes.
- **Adapters** (`fdu-gjdc`): CodeCharta, flat `id`/`parent`, and node-link JSON, as
  small converters over the export unless a plan review decides one is a format.

#### Row Metrics (Layer 3)

The decisions `fdu-ew7q` builds on, recorded before its code:

- **Schema.** `fdu.report/14`. Release 0.7.0 carries `/13`, and this layer lands after
  it.
- **Measure objects.** A row’s `metrics` maps each population to a measure object, as
  [File Rollup Format v0.1](https://github.com/jlevy/metabrowser/blob/main/docs/project/architecture/file-rollup-format/file-rollup-format.md)
  does. The populations are `all`, every regular file the row counts under the selection,
  and `unignored`, the part no `.gitignore` rule ignores, which is null where a row’s
  `ignored` share is: when no rule was read, or a counted file’s classification is
  unknown. They are the names of the engine’s maintained partitions (`PartitionRollUp`)
  and of Metabrowser’s rollups.
  Each measure object holds `files`, `bytes`, and `allocated_bytes`, then every additive
  metric the request’s analyzers own, under its registry name: `physical_lines`,
  `blank_lines`, `nonblank_lines`, `raw_words`, `code_lines`, `comment_lines`,
  `code_blank_lines`, `paragraphs`, and `visible_words`. A metric that no file of the
  population measured is null, never zero, as `sort_value` is.
- **Pooled estimates beside them.** `estimates` maps the same populations to
  `logical_words`, `visible_logical_words`, and `document_words` under words analysis.
  They do not partition, so they are not measures.
  The registry says which metric is which (`MetricDef::rollup`, `sum` or `pooled`), so
  no reader keeps its own list.
  `pages` is `document_words` over the words per page, which grouped rows already give;
  rows do not repeat it.
- **Which rows.** Every list row (`list`, `files`, `largest`, and `recent`) and every
  tree node carries `metrics` when the request enables content analysis, and `estimates`
  under words; a symlink or other row has null, since it counts no regular file.
  A metadata-only report’s rows are unchanged: they already carry files, bytes, and
  allocated bytes, a tree row its `ignored` share, and a list directory row’s ignored
  share would be a pass a metadata report must not pay for.
  The total row of a tree over several roots, and tree omissions and remainders, carry
  no content measures in this layer.
- **Classification on tree file nodes.** Every tree node has `classification`, the
  object a list row carries (file type, family, detection source and confidence, and
  flags), null on a directory, from the same source: the content record’s detection
  where one is held, else the type rules.
- **Type mix.** A directory row can carry `type_mix`, its files broken down by the file
  type its file nodes’ classification names, over every file the row counts, so the mix
  partitions the row. A new Selection value enables it: `--type-mix N` or `all`, Python
  `Selection(type_mix=N)`, off by default and refused without a list, files, or tree
  view. Each entry is `{file_type, family, metrics}` with the row’s populations.
  Entries are ranked by File Rollup Format’s bounded-fallback rule (greatest file or
  byte share in any population, then byte share, then file share, then the type), and
  past N one `others` carries the exact sum and `omitted_distinct_values`. The request
  echoes `type_mix` when it is set, null for `all`.
- **Rust and Python.** `FileRow` and `TreeNode` gain one `measures` field, an
  `Option<Box<RowMeasures>>` read through `metrics()`, `estimates()`, and `type_mix()`
  methods, and `TreeNode` gains `classification`. One box rather than three keeps a flat
  row at the 192 bytes its size test pins, so a listing that measures nothing pays no
  memory for the fields.
  The new types (`RowMeasures`, `RowMetrics`, `Measure`, `RowEstimates`, `Estimate`,
  `TypeMix`, `TypeShare`, `TypeOthers`) are `#[non_exhaustive]` and built only by the
  engine, since layer 4 adds entity tallies to them.
  `MetricDef` gains `rollup` and becomes non-exhaustive.
  `Selection::type_mix` and `ReadSpec::type_mix` are new.
  Python mirrors each as a frozen dataclass, a `Measure`’s content metrics in a `values`
  mapping, so a later metric needs no new attribute.
- **`sort_value`.** Unchanged: the same field on list rows only, with the same value and
  null rule. Under an additive `--sort` metric it equals `metrics.all.<metric>`, under a
  pooled one `estimates.all.<metric>`. Tree nodes gain no `sort_value`, since their
  measures carry the value.
- **Cost.** Nothing runs unless the request enables content analysis or a type mix: then
  one pass over the files the selection counts adds each into the displayed rows among
  its ancestors, and nothing else.
  The one addition every tree pays is a type-rule lookup per displayed file node, which
  every list row already pays.
- **Human output.** Unchanged.
  Row measures and the type mix are in machine output and the Python models;
  [open question 13](#open-questions) asks whether text should show them.

### API Changes

- **Layer 1 (#239), built:** a `lean` file type for `.lean` and `.hlean`; Lake’s
  `.olean` and the `.olean.server` and `.olean.private` parts classified `bytecode`, and
  `.ilean` classified `json`; `code-sloc-v1` version 4, which counts Lean, and a new
  type-rules fingerprint, so content cached by an earlier build is counted again once.
- **Layer 2 (#241), built, breaking:** content format 9 with one sidecar per unit
  (`<key>.<unit>.analysis.bin`), and cache status `fdu.cache/4`, whose row `content` is
  a list with one entry per sidecar naming its `unit` (`lines`, `code`, `words`, or
  `null` for the earlier format’s single sidecar), empty where `fdu.cache/3` had `null`.
  In Rust, `CacheStatus::content` is a `Vec<ContentStatus>`, `ContentStatus` gains
  `unit: Option<SidecarUnit>`, `ContentUnit` and `SidecarUnit` are public,
  `content_cache_path` takes the unit, `load_content_cache` and `save_content_cache`
  take the metadata snapshot path, and `CachePaths::analysis` is a method taking the
  unit. Both enums are `#[non_exhaustive]` and `ContentUnit::ALL` is a slice, so layer
  4’s unit, and a shard should a set be split, are additive.
  In Python, `CacheStatus.content` is a tuple of `ContentStatus`, each with a `unit`
  (`ContentUnit | str | None`), and `ContentUnit` (`LINES`, `CODE`, `WORDS`) is new.
- **Engine, layers 3 to 11:** every requested metric on every row (layer 3);
  `AnalysisSet::STRUCTURE` and `ContentUnit::STRUCTURE`, analyzer `code-structure-v1`
  with its declared input, and the structure sidecar; `METRICS` entries for the
  [tallies](#entity-tallies-and-entity-metrics) (`entities`, `entities_<kind>`, `types`,
  `callables`, `documented`, `doc_comment_lines`); an entity-metric registry holding
  `lines`; the structure record type; configuration records; the link pass;
  `ViewSpec::Graph` with the `Symbols` and `Imports` presets; Selection’s entity kinds
  beside its entry kinds, and its edge kinds, resolutions, and entity depth; and the
  graph section of the report; per-row `structure` coverage and the analyzer entry’s
  `inputs` and `accuracy` ([coverage and accuracy](#coverage-and-accuracy)). The report
  schema moves to its next version for the row metrics and again for the graph section,
  unless both land in one release.
- **Command line:** `--analyze=structure`, implied by `--view symbols` and `imports`, as
  content views already imply their analysis, and not by `--view graph`, which has a
  metadata meaning; entity kinds as `--kind` values; `--edges`, `--resolution`, and
  `--entity-depth`; the tallies in `--sort` and the default columns; the export format.
- **Python:** the same `Query`, `Selection`, and `View` values with the new members;
  graph sections constructed from the same answer, with no pages; the tallies on rows;
  and `ContentUnit.STRUCTURE`.

## Implementation Plan

Three phases, landed as one stack of pull requests on `main`, each layer a review unit
that `make check` passes on its own.
The research and this plan (PR #229) are the bottom layer.
Beads are not PRs; each layer names the beads it closes.

| Layer | Pull request | Beads |
| --- | --- | --- |
| 0 | Research and this plan, as Draft (#229) | None open; the research bead, `fdu-daig`, closed on 2026-11-30 |
| 1 | Lean sources classified and their lines counted (#239) | `fdu-e1nf`, `fdu-l3eo` |
| 2 | Per-analyzer content record sets (#241) | `fdu-mla0` |
| 3 | Every requested metric on every row | `fdu-ew7q` |
| 4 | Scanner framework, structure unit, tallies, and the Python scanner, its accuracy labelled unmeasured until layer 5 measures it | `fdu-7osi`, `fdu-kxnb`, `fdu-a51g` |
| 5 | Accuracy harness and speed budget | `fdu-mxr2` |
| 6 | JavaScript and TypeScript scanner | `fdu-2bdl` |
| 7 | Rust scanner | `fdu-tloq` |
| 8 | Lean scanner | `fdu-labw` |
| 9 | The `graph` view and the `symbols` preset | `fdu-1a5s` |
| 10 | Configuration records, cross-file link pass, and the `imports` preset | `fdu-qkpq` |
| 11 | Compact export and adapters | `fdu-1blp`, `fdu-gjdc` |

The design review is not a layer.
`fdu-zhcm` stays open until the external review approves the plan, then closes in a
small change of its own that marks the plan approved.
Layers 1 through 3 are phase 1 and need nothing from that review, so they can merge once
#229 does; layer 4 and above wait on it.
Layer 4 ships the Python scanner before the harness that grades it, so the analyzer’s
`accuracy` labels every Python facet `unmeasured` until layer 5 runs; swapping the two
layers would leave the harness nothing to grade.
The SCIP and `.ilean` spikes (`fdu-q4hv`, `fdu-3nno`) and Metabrowser’s path
(`fdu-77wc`) sit outside the stack, and entity metrics (`fdu-twc0`) come after it.

### Phase 1: Rows, Lean Lines, and Per-Analyzer Cache

Valuable without any structure: treemaps from report rows, Lean repositories legible,
and an end to re-reading the tree when the requested analysis changes.

- [x] Per-analyzer content record sets, with the path-independence and cached-against-
  cold tests extended (`fdu-mla0`).
- [ ] Every requested metric on every list and tree row, file types on tree nodes, and
  per-population content totals (`fdu-ew7q`).
- [x] Classify Lean sources and Lake artifacts (`fdu-e1nf`).
- [x] Count Lean code, comment, and blank lines, with a differential against tokei and
  scc on Mathlib (`fdu-l3eo`). #239 ran tokei 14.0.0, tokei 15.0.0, and scc 4.1.0
  ([open question 12](#open-questions)).

### Phase 2: Structure Scanners

- [ ] Scanner framework, the entity model, the structure unit with its declared input
  and its record set, and the Python scanner, with its tier 1 fixtures and `.entities`
  goldens written first, and the tier 2 invariants (`fdu-7osi`); entity tallies per kind
  on every file and directory row, with command-line columns and `--sort` keys,
  doc-comment lines among them (`fdu-kxnb`, `fdu-a51g`); the structure set’s size and
  write cost measured on this repository and Mathlib.
- [ ] The tier 3 oracle harness and tier 4 speed budget, outside the engine’s dependency
  graph, run by `make structure-accuracy` and not by `make check` (`fdu-mxr2`): the
  pinned corpus manifest, oracles, known limits, review sheets, and the accuracy report
  per language and per kind.
- [ ] The JavaScript and TypeScript scanner, with its tier 1 fixtures (`fdu-2bdl`).
- [ ] The Rust scanner, with its tier 1 fixtures (`fdu-tloq`).
- [ ] The Lean scanner, with its tier 1 fixtures (`fdu-labw`).
- [ ] The `graph` view and the `symbols` preset: directory, file, and entity nodes with
  containment, in-file relationship edges, entity `lines`, the Selection values, and the
  bounds, on every surface, with the section’s JSON Schema, goldens, and Python parity
  (`fdu-1a5s`).

### Phase 3: Edges and Export

- [ ] Configuration records, the link pass with per-language import resolution,
  cross-file relationship edges in the graph, the `imports` preset, and the tier 2
  resolution checks (`fdu-qkpq`).
- [ ] Field projection and the compact columnar export (`fdu-1blp`).
- [ ] Adapters for CodeCharta, flat `id`/`parent`, and node-link JSON (`fdu-gjdc`).

### Later: Entity Metrics

Outside this plan, but designed for by the entity-metric registry: per-entity code
lines, parameters, nesting, and cyclomatic and cognitive complexity, in the
entity-metric unit (`fdu-twc0`).

## Testing Strategy

Testing runs in four tiers, from small hand-written files whose answers are known
exactly to large external repositories where accuracy is measured statistically.
The first two run in `make check`; the last two are Make targets outside it, as the
performance loop is, because they need network access, gigabytes of source, and minutes.

| Tier | Runs on | Proves | Where |
| --- | --- | --- | --- |
| 1. Fixture goldens | Small committed files per language | Exact entities, edges, tallies, and graph output for every construct and hazard | `make check`, every surface |
| 2. Self-check | This repository | Real-world sanity: internal imports resolve, invariants hold, warm equals cold | `make check` |
| 3. External corpora | Pinned commits of public repositories, two or more per language | Accuracy per language and per kind against an oracle | `make structure-accuracy`, before each scanner release |
| 4. Cache and speed | The tier 3 corpora, cold, warm, and after edits | Only changed files are rescanned; marginal cost within budget | `make perf-compare`, recorded in the ledger |

### Tier 1: Fixture Goldens

Golden testing is the backbone: committed fixture files, committed expected output, and
a diff on every change, through the same tryscript goldens and Python parity as every
other fdu answer.

**Fixture layout.** A new tree, `tests/golden/fixtures/structure-project/`, has one
directory per language.
Each holds small files that each exercise one group of constructs, plus a multi-file
project whose files only make sense together:

```
structure-project/
  javascript/  classes.js  functions.js  modules.mjs  commonjs.cjs  component.jsx
               hazards.js     regex against division, template nesting, ASI
               shapes/        index.js  circle.js  draw.js
  typescript/  types.ts  classes.ts  overloads.ts  namespaces.ts  decorators.ts
               generics.ts  component.tsx  declarations.d.ts
               hazards.ts     generic < against comparison, satisfies, abstract
               app/           tsconfig.json  tsconfig.base.json
                              src/shapes.ts  src/draw.ts  src/util/index.ts
  python/      classes.py  functions.py  docstrings.py  typing_695.py  models.py
               hazards.py     PEP 701 f-strings, continuations, match, TYPE_CHECKING
               pkg/           pyproject.toml  __init__.py  shapes.py  draw.py
                              _ext.pyi  sub/__init__.py  sub/rel.py
  rust/        items.rs  traits.rs  impls.rs  docs.rs  macros.rs
               hazards.rs     raw strings, r# identifiers, where clauses, nested comments
               crate/         Cargo.toml  src/lib.rs  src/shapes.rs  src/draw/mod.rs
  lean/        Basic.lean  Structures.lean  Instances.lean  Docs.lean
               Hazards.lean   notation, attributes, h' identifiers, nested comments
               lakefile.toml  Shapes/Circle.lean  Shapes/Area.lean
               legacy/        lakefile.lean  Legacy/Basic.lean
```

The multi-file projects exercise what one file cannot: cross-file imports (with
`tsconfig.json` paths through an `extends` chain, Python relative imports and a stub
with no source, the Rust `mod` tree, and Lake modules from both lakefile forms), and
`extends`, `implements`, `uses_type`, and `calls` edges that cross files.
Every file is valid source in its language, written for this fixture rather than copied
from a third party, and says in a header comment what it exercises.
Each kind in the [entity model](#entity-model) table, each edge kind in
[relationships](#relationships), each doc form, and each hazard in the language table
appears at least once; a coverage test fails if a mapped kind has no fixture.

**Two kinds of golden.**

- **Per-file entity goldens** in `fdu-core`. Beside each fixture file, a `.entities`
  text file lists what the scanner must emit, one line per entity and edge, in a stable
  form a reviewer can read:

  ```
  class      Circle   parent=-        lines=8-20   doc=no  mods=export
  method     area     parent=Circle   lines=15-17  doc=no
  edge implements  Circle -> Shape       resolution=resolved
  edge calls       totalArea -> s.area   resolution=pending
  ```

  This is the per-file record before the link pass, so its resolutions include
  `pending`, which no answer carries.
  A Rust test scans each fixture and diffs against its `.entities` file.
  These are the scanners’ unit tests: one file, one construct group, and a failure that
  points at a line. Regeneration writes a candidate that is read and accepted by hand,
  never blindly.

- **End-to-end tryscript goldens** in `tests/golden/cli-structure.tryscript.md`, over
  the whole fixture tree: `--analyze=structure` tallies in the list, tree, and languages
  views; `--view symbols`; `--view graph --format json` without structure (directory and
  file nodes only, with the note) and with it, with and without each selection
  (`--kind`, with its `admitted: false` containers, `--edges`, `--resolution`,
  `--entity-depth`, `--include`); bounds, `omissions`, and `omitted` counts; resolved
  cross-file edges in each multi-file project; the text and `--format tree` outline; and
  per-row structure coverage and the analyzer’s `accuracy`. Python parity replays the
  same requests through the Python API.

- **Schema validation.** Every graph golden is validated against the section’s JSON
  Schema. softschema 0.6.0, which the gate pins in the benchmark environment’s `dev`
  group (`explorations/benchmarks/pyproject.toml`), validates only documents with YAML
  frontmatter: `softschema validate --schema S report.json` stops with “missing
  --contract because the document has no YAML frontmatter”, and with `--contract` it
  still reports `no_frontmatter`. Review C found that 0.9.1 validates a plain JSON
  report as
  `softschema validate --profile pure-yaml --contract fdu:Report/<n> --status enforced --schema S report.json`,
  exiting 0 on a conforming document and 1 on a violating one.
  So layer 9 raises that pin to a release with the `pure-yaml` profile, run through the
  same `uv run --project explorations/benchmarks --group dev` environment as
  `perf-schema-check`; softschema is first-party, so the cool-off does not hold it back.

**Streaming and determinism tests over the same fixtures**, so every new fixture
strengthens them without new test code:

- **Chunk boundaries.** Each fixture is fed to the scanner split into two chunks at
  every byte offset, and at line windows of one and three bytes, as layer 1’s counter
  tests feed theirs, and once through the content pass at its production 64 KiB chunks;
  the entity output must be identical every time.
  No chunk-size seam is added to the content pass.
- **Order and cache independence.** One worker and many, cold and warm, give
  byte-identical output; the path-independence harness covers structure requests.
- **Line counts unchanged.** The line counter’s fixtures and goldens must not move when
  it starts exposing token boundaries to the scanners.
- **Invariants.** One node with a null `parent` per requested root; every other `parent`
  an earlier `id`; every edge endpoint present or counted in `omitted`; a directory’s
  tallies equal the sum over its files; every node carrying `admitted: false` has an
  admitted descendant; and, with the bounds lifted (`--limit all`), the count of
  admitted entity nodes of each kind equals the matching `entities_<kind>` tally, under
  the default selection and under `--kind`, in every file whose structure coverage is
  not `capped`. A capped fixture asserts the other side: its tally exceeds its nodes by
  exactly the entities past the symbol cap.
- **Cache units.** A structure version bump leaves code records hit; a `code-sloc-v1`
  version bump misses the structure set as well as the code set; a record set over its
  bound is skipped and reported.

### Tier 2: Self-Check on This Repository

This repository holds four of the five languages: Rust crates, the Python package and
test harnesses, TypeScript in `packages/cli-animate`, and JavaScript in `scripts/`. A
self-check, like `content-selfcheck`, runs fdu on its own checkout and asserts what must
be true of any healthy codebase, without a golden that every source edit would churn:

- Every `.rs` file under a crate’s `src/` is reached from `lib.rs` or `main.rs` through
  resolved `mod` edges.
- Every relative import in `scripts/` and `packages/cli-animate/src/`, and every `fdu.`
  import in the Python package, resolves to a file in the tree; `from . import _native`
  resolves to its stub, `_native.pyi`.
- The graph invariants hold, and a cold and a warm run are byte-identical.

The first scanner brings the invariant and warm-against-cold checks; the two resolution
checks need the link pass, so they land with it (`fdu-qkpq`). Lean has no source here;
tiers 1 and 3 cover it.
Public Rust items with their docs are checked in tier 3, against `ra_ap_syntax` on this
repository, since rustdoc’s JSON output needs a nightly toolchain the gate does not
have.

### Tier 3: External Corpora

The end-to-end corpora come first.
The
[code analysis differential runbook](../../guides/code-analysis-differential-runbook.md)
already measures `--analyze=code` against tokei and scc on fdu, Metabrowser, and
Mathlib, with tbd for TypeScript, from exported tracked files; symbol and import
extraction is differential-tested on the same corpora, so a scanner’s first accuracy run
reuses their pinned commits, export steps, and divergence classes.

Each language is also measured on at least two public repositories, pinned by commit and
chosen for permissive licenses, size, and coverage of the language’s modern syntax:

| Language | Corpora | Why these | Oracle |
| --- | --- | --- | --- |
| JavaScript | Node.js `lib/`; Preact | CommonJS and ES modules at scale; JSX | oxc, JavaScript and JSX source types; `oxc_resolver` for imports |
| TypeScript | TypeScript `src/compiler/`; Excalidraw | the language’s own compiler, with overloads and namespaces; a TSX application | oxc, TypeScript and TSX source types; `oxc_resolver` for imports |
| Python | CPython `Lib/`; Pydantic | the standard library, with every era of syntax; typed modern code | Python’s `ast`, with `symtable` for in-file edges and the import system for imports |
| Rust | this repository; Rust `library/`; ripgrep | fdu’s own style; `core` and `std`, with heavy macros and traits; an application | `ra_ap_syntax`; hand-labelled samples for edges |
| Lean 4 | Mathlib; Lean core `src/Init/` | the largest Lean corpus; the core library’s notation and attributes | `.ilean` declarations, references, and imports; a hand-labelled sample for kinds |

**Corpora are fetched, never vendored.** A manifest,
`tests/structure_accuracy/corpora.toml`, lists each repository’s URL, commit, license,
language, and subpaths.
`make structure-accuracy` fetches each at its commit into a cache directory outside the
checkout (`FDU_CORPUS_DIR`), so no third-party source is committed and every result
names exactly what it measured.

**The oracle harness** (`fdu-mxr2`) is a Cargo package in `tests/structure_accuracy/`
with its own `Cargo.lock`, outside the workspace: the root `Cargo.toml` lists it under
`[workspace] exclude`, so oxc, `oxc_resolver`, and `ra_ap_syntax` never enter the
engine’s dependency graph.
`scripts/check-supply-chain.mjs` reads that lock file beside the root one, so the oracle
crates keep the 14-day cool-off.
For each corpus the harness runs fdu and the oracle, maps the oracle’s tree through the
entity model’s mapping and scope rule, and compares entity sets by file, kind, name,
parent, and start line, and edge sets by kind and endpoints.

**What it writes.** A JSON result per corpus and a generated Markdown accuracy report,
committed as evidence the way the performance ledger is, with recall and precision per
language and per kind, per edge kind, and the speed figures from tier 4. The target
fails when a threshold is missed:

- 99% recall and precision for every type and callable kind (`class`, `interface`,
  `trait`, `struct`, `enum`, `union`, `type_alias`, `impl`, `function`, `method`,
  `constructor`, `theorem`).
- 98% for members and values (`field`, `variant`, `constant`, `variable`), doc
  attachment, relations, and imports.
- 95% precision for edges marked `resolved`, with in-file and cross-file edges measured
  separately, since their oracles differ:
  - **In-file edges:** against `oxc_semantic` for JavaScript and TypeScript, `symtable`
    for Python, and `.ilean` references for Lean; Rust’s on a hand-labelled sample.
  - **Imports:** against `oxc_resolver` for JavaScript and TypeScript, Python’s import
    system with the corpus’s source roots on its path, and `.ilean` direct imports for
    Lean; Rust’s `mod` and crate edges on a hand-labelled sample.
  - **Cross-file relationship edges** (calls, type uses, and inheritance across files):
    against `.ilean` references for Lean.
    The other languages’ oracles resolve names within one file only, so their precision
    is reported as unmeasured until the SCIP join (`fdu-q4hv`) gives a resolved oracle.

**Lean needs two more rules.** `.ilean` records declaration names and ranges but no
kinds, so names, ranges, and parents are graded against it, and kinds are graded per
kind, never pooled: a random sample of Mathlib is mostly theorems, so a pooled error
rate would say nothing about `class`, `structure`, or `inductive`. The kind oracle is
doc-gen4’s declaration kinds on Lean core’s `src/Init/` and one Mathlib subtree, which
between them hold every kind.
Where doc-gen4 is not run, a seeded hand-labelled sample stratified by kind stands in:
300 declarations of each kind, or every one of a kind that has fewer, where no error in
300 rules out a 1% error rate at 95% confidence.
And `.ilean` also lists declarations no source keyword introduces: auto-named instances,
structure projections, and `@[to_additive]` copies.
The harness matches by range, not by name: a declaration whose range another already has
counts once, one whose range is a field’s name grades that field, and one whose range
covers no declaration the scope rule admits is listed as generated and excluded, with
its count in the report.
The first run records which of these forms Mathlib actually has.

**Every disagreement goes somewhere.** Either it is fixed and its minimized source
becomes a new tier 1 fixture, so `make check` catches the regression from then on, or it
is recorded in `tests/structure_accuracy/known-limits.toml` with the construct, the
reason, and an example, as `known-violations.toml` does for path independence.
The report lists known limits beside the figures, so a reader sees what the percentages
exclude.

**A human sanity sample.** For each corpus the harness also writes a review sheet: a
fixed, seeded sample of 50 entities and 50 edges, each with its source lines beside the
extracted record. A person reads it once per scanner version and records the verdicts.
It catches errors the oracle shares with the scanner, such as a mapping rule that is
wrong on both sides.
Drawing a corpus’s graph is the visual form of the same check.

### Tier 4: Cache and Speed on Real Trees

On the tier 3 corpora, with `FDU_COUNTERS=1`, beside the differential runbook’s cache
check, which holds the code unit to cold-equals-cached and to an unchanged answer under
`--analyze=all`:

- A warm `--analyze=structure` run reads no file, and touching one file rescans exactly
  that file. Compared by `key`, not by `id` (ids are positions, so a changed entity count
  shifts every later one), the answer is unchanged outside that file’s nodes, its
  ancestors’ sizes and tallies, and the edges into and out of it, except an `ambiguous`
  edge elsewhere whose candidate count the file’s names change.
- Alternating `--analyze=code` and `--analyze=structure` rereads nothing after the first
  run of each.
- The structure set’s bytes per source megabyte, its total, and its write time after a
  one-file change are recorded beside its warm-load time, on this repository and on
  Mathlib ([write cost](#cache-one-record-set-per-analyzer-unit)).
- The marginal cost of `structure` over `code`, cold and warm, is recorded with
  `make perf-record`. `--analyze=code` alone must not regress: with the token sink
  compiled away and the structure tally out of line, the expected difference is zero.

## Rollout Plan

Each phase lands behind no flag beyond the request itself: structure is computed only
when requested. Release notes call out:

- **Layer 1:** Lean counted; `code-sloc-v1` version 4 and the new type-rules fingerprint
  count cached content again once.
- **Layer 2 (breaking):** content format 9, whose first analyzed run reads every file
  once; `fdu.cache/4` and the Rust and Python cache-status types
  ([API changes](#api-changes)). An older build does not recognize the per-unit sidecars
  and never clears them, so clear the cache before downgrading.
- **Layer 3:** the report schema’s next version, for row metrics.
- **Phase 2:** the accuracy report per language, and each language’s facets labelled
  `complete`, `partial`, or `unmeasured` in the analyzer’s `accuracy`; the report schema
  version for the graph section; that `--view graph` reads no file unless the request
  names structure; and whatever [open question 9](#open-questions) decides for
  `--analyze=all`.
- **Every structure analyzer change** re-analyzes the structure set once, and every
  `code-sloc-v1` change re-analyzes the code and structure sets.

## Open Questions

1. **“Native Python”.** This plan reads it as fdu-native Rust presented through Python.
   If scanners in Python were meant, they would run outside the engine’s pass, lose the
   shared lexing and the cache, and the command line could not present them; the
   recommendation is Rust.
2. **Where doc-comment lines live.** In the structure unit (no change to
   `code-sloc-v1`’s identity) or the code unit (available with plain `--analyze=code`,
   one version bump). The plan puts them in structure.
3. **Does `--analyze=code` imply structure counts?** Cheaper for users, but it makes
   every code run pay for the scanners.
   The plan keeps them separate and measures the cost before deciding.
4. **Scanner caps.** The record caps (symbols per file, signature bytes, doc bytes) and
   the protective caps (nesting stack, look-ahead) each change what a file’s record
   holds, so each must be liftable or recorded as a deliberate exception.
   (a) The record caps are options of the structure unit, in its identity, lifted by one
   Content-axis flag (proposed `--analysis-limits all`) that could also retire the
   Markdown exception; the protective caps are recorded as an exception, since they
   bound worker memory on adversarial input.
   (b) Every cap is recorded as an exception, with no flag.
   Recommendation: (a), the design above, because the request model needs analyzer
   options to retire the Markdown exception anyway, and layer 2 already scopes options
   per unit. The values come from the layer 4 measurement either way.
5. **Calls.** Name-matched calls are noisy (constructors, method calls on values,
   shadowing). Ship them in phase 3, or start with imports and type references only.
6. **Python module-level values.** Every module-level assignment is a `variable` entity
   in the model, which makes large configuration modules noisy.
   The alternative is to emit only names in `__all__`, annotated names, and upper-case
   constants.
7. **Nested definitions.** The scope rule emits named functions and classes inside
   function bodies. Visualizers may prefer them hidden by default; the view could filter
   them while the record keeps them.
8. **Metabrowser’s route to the graph.** (a) Content analysis and paged graph reads at
   an opened root, with re-analysis on verified change (`fdu-77wc`). (b) A change to
   Metabrowser’s provider plan (`mb-hej8`) so its code views hold an `Index` opened with
   structure analysis beside the opened root.
   Recommendation: (a), decided with Metabrowser’s plan.
   (b) would reach a code map sooner, but costs a second walk and a second inventory,
   which is why that plan forbids them.
9. **`--analyze=all`.** (a) It includes structure: `all` names the analyzer registry,
   and existing `all` runs then pay for the scanners and show the tallies.
   (b) It stays lines, code, and words, and structure is always named.
   Either way, two consequences follow, which the decision should state:
   - `AnalysisSet::ALL` is defined today as every registered analyzer, which is code and
     words, so a request for `code,words` canonicalizes to `all` and serializes as `all`
     in `request.analyze` (`content_model.rs`, with tests).
     Under (a), `code,words` stops being `all`: existing `code,words` requests report
     `code,words`, and the goldens that show it move.
     Under (b), `ALL` must be redefined as a fixed set rather than the registry.
   - Under (a), `all` either includes the later entity-metrics unit or does not; the
     rule that `all` names the registry says it does, so `all` grows again when that
     unit lands. Recommendation: (a), including entity metrics, called out in the release
     notes, since an `all` that means “all but one” is a name that misleads.
     The case against: a scripted `--analyze=all` grows in cost on upgrade, and the
     release note is the only signal.
10. **A selection by language.** An earlier draft’s graph request had `languages`.
    `--include` globs cover most uses, but not a type decided by content, such as a
    script found by its shebang.
    (a) Add a file-type selection, such as `--type python,rust`, as a Selection value
    for every view. (b) Leave it out.
    Recommendation: (b) for this plan, and (a) when a second view needs it, so it
    arrives as a selection over every view rather than a graph-only key.
11. **Landing this plan.** (a) Land #229 with the plan marked Draft and `fdu-zhcm` open,
    as this revision does, so layers 1 to 3 merge without waiting on the design review.
    (b) Move the plan out of the bottom layer into a pull request of its own above layer
    2, which takes merges, since no branch in the stack is rebased.
    Recommendation: (a); (b) if a plan under `specs/active` should only ever hold
    approved plans.
12. **The Lean differential.** Resolved by option (b), running scc on Mathlib before
    #239 merges. `fdu-l3eo` asked for a differential against tokei 15 and scc 4.x, and
    #239 first ran tokei 14.0.0 alone.
    Its review A then had it run tokei 15.0.0 and scc 4.1.0 on the same Mathlib commit.
    tokei 15 counts every file as tokei 14 does: all 510 disagreeing files of 9,356
    trace to three constructs, two that tokei misreads (code after a multi-line comment
    closes, and a comment marker inside a string) and one, a blank line inside a
    multi-line string, where the tools follow different conventions.
    scc agrees with fdu on 9,341 of the 9,356 files, and its 15 are among the 17 that
    the comment-close split leaves.
    The bead’s acceptance is met as written, as review B on #239 confirmed.
13. **Row metrics in human output.** Layer 3 leaves text unchanged: a tree or list shows
    its size columns, and a row’s content measures and type mix are in machine output
    and the Python models only.
    (a) Keep it so, as layer 3 does.
    (b) Show requested content metrics as tree and list columns, as layer 4 plans for
    the entity tallies. Recommendation: (a) until layer 4 designs the tally columns, so
    the columns arrive once.
14. **Measure objects in metadata-only reports.** Layer 3 adds `metrics` to rows only
    when the request enables content analysis.
    (a) Keep it so. Every metadata row already carries files, bytes, and allocated bytes,
    the object would repeat them on every row of every report (the size cost
    [A3](https://github.com/jlevy/fdu/pull/229) measured), and a list directory row’s
    `unignored` share would need a pass that a metadata report does not take today.
    (b) Add it to every row, so a consumer reads one shape.
    Recommendation: (a). The case against: a treemap consumer of a metadata report reads
    two shapes, top-level fields there and measure objects under analysis.
15. **Names.** (a) `all` and `unignored` for the populations, as the engine’s partitions
    and Metabrowser name them; the alternative is `selected`, which says that every row
    counts only what the selection admits.
    (b) `type_mix` for the per-directory breakdown the bead calls a language mix, keyed
    by file type over every file.
    A mix of the code languages alone, as `--view languages` counts, would leave most of
    a documentation or data directory in its remainder, and a consumer can drop the
    other families by each entry’s `family`. The case against: “language” is the bead’s
    word, and `--type-mix` is one more flag.
    Recommendation: as built, reviewed with the flag spelling.
16. **Null inside a measure object.** File Rollup Format requires each measure to be a
    nonnegative integer; layer 3 writes null for a requested metric that no file of the
    population measured, because the principles forbid presenting an unmeasured value as
    zero. (a) Keep null, the `sort_value` rule.
    (b) Write zero and give each measure object analyzed-file counts per unit.
    Recommendation: (a), raised with File Rollup Format’s next revision.
17. **Measures on totals and omissions.** The several-roots tree `total` and the tree’s
    omissions and remainder carry files and bytes but no content measures in layer 3.
    (a) Add them with the compact export (`fdu-1blp`). (b) Add them now, which makes
    `TreeTotal` lose `Copy`, a breaking change for no consumer yet.
    Recommendation: (a).
18. **Measures nobody shows.** A report is built before it is rendered, and Python reads
    its models whatever the format, so a content report rendered as text still measures
    its rows, one pass over the counted files into the displayed rows, and `--type-mix`
    is accepted with text output, which shows none of it.
    (a) Keep it so: one answer for every format and surface.
    (b) Skip row measures when the command line renders text, and refuse `--type-mix`
    there. Recommendation: (a), unless the paired timings in `fdu-fxnx` show the pass
    costs a warm-cache content report more than noise.

## References

- [Code structure research](../../research/research-2026-11-30-code-structure-and-semantic-indexes.md),
  its
  [encoding and size evidence](../../research/evidence/code-structure-encodings-2026-11-30.md),
  and reviews A and B on PR #229
- [Source-line counters survey](../../research/research-2026-09-29-sloc-tools-survey.md)
  and the
  [code-sloc engine decision](../../reports/report-2026-08-13-code-sloc-engine-decision.md)
- [Engine architecture](../../architecture/fdu-engine-architecture.md),
  [design principles](../../architecture/fdu-design-principles.md),
  [surface architecture](../../architecture/fdu-surface-architecture.md),
  [machine output](../../../machine-output.md)
- Beads: epics `fdu-0dc4` and `fdu-2h8m`; the phase beads named above

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
