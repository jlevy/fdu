# Plan: Code Structure from fdu-Owned Scanners

**Date:** 2026-11-30

**Author:** fdu project, with Claude Opus 5.5

**Status:** Draft, for external design review before any implementation.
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
expressions for 15 languages, which is most of what makes lexing hard.
A scanner adds a bracket or indentation stack and recognizes declarations, doc comments,
and imports at the right nesting.
For rollups and visualization, 98–100% accuracy is enough, and a scanner that reaches it
is fast, has no dependencies, runs in the same pass as line counting, and caches per
file like everything fdu already analyzes.

Full parsers still have a role: as **test oracles**. Python’s own `ast` module, oxc,
rust-analyzer’s syntax crate, and Lean’s `.ilean` files measure each scanner’s accuracy
on real corpora in a harness outside the engine, and never ship.

What the scanners find is assembled into **one graph with one small schema**:
directories, files, and every entity (types, classes, functions, methods, fields, and
the rest) as nodes, containment from folders down to members, and direct dependencies
(imports, inheritance, type uses, calls) as edges, within and across files.
Rows gain entity tallies, the number of classes, functions, and so on per file and per
directory, beside code lines, and entities have a metrics slot for later measures such
as complexity. Every part costs nothing unless it is requested.

The plan also fixes the cache so structure can be added without cost to what is cached
today: each analyzer gets its own cached records, so asking for structure never evicts
line counts, and nothing is recomputed unless the file itself changed.

## Goals

- **Accurate enough to trust a rollup.** Per language and per kind, type and callable
  entities found with at least 99% recall and precision against an oracle on a real
  corpus; members, values, doc attachment, relations, and imports at least 98%. A
  language whose scanner misses its target ships as partial, and coverage says so.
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
  counts are today, and changing one analyzer’s version or request invalidates only that
  analyzer’s records.
- **Tallied and rolled up like every other metric.** Entity counts per kind (classes,
  functions, methods, interfaces, and the rest), documented entities, and doc-comment
  lines appear on every file and directory row beside code lines, on the command line as
  well as in JSON, and partition by population, so treemaps and the languages view can
  use them.
- **Room for per-entity measures.** Entity nodes carry a metrics slot, filled in the
  first version only with each entity’s line span, and designed for later measures such
  as function length and cyclomatic complexity without a schema change.
- **One clean graph for any client.** Directories, files, and every entity come out as
  nodes in [one small, documented schema](#graph-schema), with containment from folders
  down to members and relations as edges, identical through the Rust and Python APIs and
  fdu’s JSON output. A client such as Metabrowser draws a graph of every entity across
  every file, nested in its files and folders, without parsing source or knowing a
  language.
- **One answer on every surface.** The engine owns the capability; the command line and
  the Python package present it, and the golden corpus and Python parity cover it.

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
- **Metabrowser’s opened-root path.** Content analysis at an opened root is separate
  engine work (`fdu-77wc`); this plan serves reports, the command line, and Python.
- **Macro and attribute expansion.** Items generated by Rust macros, Lean attributes
  such as `@[to_additive]`, or TypeScript decorators are not seen; output is labelled
  source-declared.

## Background

### What fdu does now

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
But the sidecar holds **one analyzer set per root**: its identity is the engine, entry
tier, analyzer set, options, and analyzer versions, and a request whose identity differs
reads every file again and replaces it
([engine architecture](../../architecture/fdu-engine-architecture.md#content-index-and-sidecar)).
On this repository, `--analyze=code`, then `words`, then `code` read all 39,370 files
three times, about 7 s each, before a fourth `code` run served from the cache in 1.4 s.
Adding a structure analyzer to that design would make structure and line counts evict
each other.

### Why scanners, not parsers

The research measured the alternatives
([research, Rust-native front ends](../../research/research-2026-11-30-code-structure-and-semantic-indexes.md#rust-native-language-front-ends)):

- **Native parser crates** (oxc, `ruff_python_parser`, `ra_ap_syntax`) are accurate and
  pure Rust, but bring 137 crate versions new to fdu, add 2.76 MB to every binary and
  wheel, take 78 s of clean release build on their own, ship breaking releases weekly,
  and need the whole file in memory, which breaks the chunked content pass.
- **tree-sitter** compiles C, which `make msrv` and `make cross-lint` cannot check
  without cross C toolchains, and its throughput is unpublished.
- **Language servers** cost a request per file and gigabytes per server.

A scanner gives up the last 1–2% of accuracy, mostly in constructs a rollup or a picture
does not depend on, and keeps everything fdu is built on: one pass, bounded memory, no
dependencies, per-file caching, and its own release cadence.
Editors make the same trade for their outline views; Zed and Helix draw outlines from
per-file queries, not from the language server.

### Reading of the request

The maintainer asked for an approach where “everything is native”, covering the common
languages accurately with room to add more, fast and compatible with what fdu already
does. This plan reads “native” as fdu-native: code fdu owns, in Rust, inside the engine,
presented through the command line and the Python package like every other capability.
If “native Python” was meant literally (scanners written in Python), the
[open questions](#open-questions) say what would change.

## Design

### Approach

One new requestable unit, **structure**, with one analyzer identity,
`code-structure-v1`, that runs in the existing content pass beside `code-sloc-v1`. It
has two outputs per file:

1. **Additive metrics**, registered in `METRICS` like code lines, so every row carries
   them and they roll up and partition by population.
2. **A structure record**: the file’s symbols, its doc comments, and its edges as
   written, interned and compact, cached per file and read by the structure views and
   the export.

Cross-file facts (which file an import names) are derived from cached per-file records
by a bounded link pass at report time, never cached as a whole-tree artifact, so a
changed file invalidates only its own record and the link pass is recomputed from
records that are all current.

### Components

#### Entity model

An **entity** is a named declaration that a treemap, outline, or graph can place as a
node. Every scanner emits the same record for each one: kind, name, parent entity
(containment), start and end line, name line, a capped signature prefix, attached doc
text, visibility where the language marks it, modifiers (`async`, `static`, `abstract`,
`export`, `pub`, `private`, `noncomputable`), and decorators or attributes as written.
The file is the root of each file’s tree; directories come from the file table, not from
entities.

Kinds are one vocabulary across languages, each mapped to its nearest LSP `SymbolKind`
so outline consumers can render them without a table of their own:

| Kind | JavaScript | TypeScript | Python | Rust | Lean 4 |
| --- | --- | --- | --- | --- | --- |
| `namespace` |  | `namespace`, `module` blocks |  | `mod name { … }` and `mod name;` | `namespace … end` |
| `class` | `class` declarations and named class expressions | the same, `abstract` marked | `class` |  | `class` |
| `interface` |  | `interface` |  |  |  |
| `trait` |  |  |  | `trait` |  |
| `struct` |  |  |  | `struct` | `structure` |
| `enum` |  | `enum`, `const enum` |  | `enum` | `inductive` |
| `union` |  |  |  | `union` |  |
| `type_alias` |  | `type X = …` | `type X = …` (PEP 695), `X: TypeAlias = …` | `type` | `abbrev` whose body is a type, when the scanner can tell; otherwise `function` |
| `impl` |  |  |  | `impl Type`, `impl Trait for Type`, named by both | `instance`, named or synthesized from its class and type |
| `function` | `function` declarations; `const`/`let`/`var` bound to an arrow function or function expression; default-exported anonymous functions, named `default` | the same, overload signatures folded into one entity with an overload count | `def`, `async def` outside a class | `fn` outside an `impl` or `trait` | `def`, `abbrev` |
| `method` | class methods, getters, setters, static methods | the same, plus interface method signatures | `def` directly in a class body, with `@staticmethod`, `@classmethod`, and `@property` recorded as decorators | `fn` in an `impl` or `trait` |  |
| `constructor` | `constructor` | `constructor` | `__init__` |  | constructors of an `inductive` or `structure` (`mk` by default) |
| `field` | class fields | class fields and interface properties | annotated or assigned names directly in a class body | named and tuple struct fields | `structure` and `class` fields |
| `variant` |  | `enum` members |  | `enum` variants | `inductive` constructors |
| `constant` |  |  |  | `const`, `static` |  |
| `variable` | module-level `const`, `let`, `var` bound to anything but a function or class | the same | module-level assignments and annotated assignments to simple names |  |  |
| `theorem` |  |  |  |  | `theorem`, `lemma` |
| `axiom` |  |  |  |  | `axiom`, `opaque` |
| `macro` |  |  |  | `macro_rules!`, `macro` | `macro`, `syntax`, `notation` with a name |

**Scope rule.** Entities are emitted at module, namespace, type, `impl`, `trait`, and
`instance` scope. Inside a function or method body, only named function and class
declarations are emitted, with the enclosing function as parent; local variables,
closures, lambdas, and anonymous expressions never are.
Lean `example` and anonymous `instance` blocks without a synthesized name, and `section`
blocks, are counted but are not entities.
The oracle harness applies the same rule to each parser’s tree, so the scanner and its
oracle count the same things.

#### Relationships

Entities are related by **direct dependencies**: a function on the types in its
signature and the functions it calls, a class on what it extends, a field on its type.
Six edge kinds cover them, the same in every language:

| Edge | From → to | JavaScript, TypeScript | Python | Rust | Lean 4 |
| --- | --- | --- | --- | --- | --- |
| `imports` | file → file, or file → external module | `import`, `export … from`, `import()`, `require()` | `import`, `from … import` | `use`, `mod name;`, `extern crate` | `import` |
| `extends` | type → type | `class … extends`, interface `extends` | class bases | trait supertraits | structure and class `extends` |
| `implements` | type or `impl` → interface, trait, or class | `implements` | (none; bases are `extends`) | `impl Trait for Type`, `#[derive(…)]` | the class an `instance` provides |
| `uses_type` | entity → type | type names in annotations, generics, return types, field types, and type alias bodies | names in parameter, return, and field annotations | names in parameter, return, field, `impl` target, and alias types | names in a declaration’s signature |
| `calls` | callable → callable | `name(`, `new Name(`, `this.name(`, `Name.name(` in a body | `name(`, `self.name(`, `Name.name(` in a body | `name(`, `Type::name(`, `self.name(` in a body | (see `references`) |
| `references` | entity → entity |  |  |  | a known declaration’s name in a body, since Lean application has no call syntax |

**Within a file, edges are resolved by the scanner.** A name is looked up in the
enclosing scopes, then the file’s own top-level entities, then the names its imports
bring in. All of that depends only on the file’s bytes, so in-file edges are part of the
cached per-file record and cost nothing on a warm run.
An edge whose target is in the same file is `resolved` with both endpoints known; one
whose name came from an import is left for the link pass; one with no binding is
`unresolved` and keeps its text.

**Across files, the link pass finishes them** (below): it resolves the import, finds the
named entity in the target file, and sets the edge’s target.
Method calls on values whose type the scanner cannot know (`x.area()` with `x` a
parameter) resolve only when exactly one candidate in the importing closure has that
name, and are otherwise `ambiguous` with the candidates counted.

Edges are aggregated per source, target, and kind with an occurrence `count`. Every edge
carries `via: syntax` until semantic joins (`fdu-q4hv`, `fdu-3nno`) can upgrade it.

**What is out of reach, and labelled so.** Entities generated by Rust macros and derive
expansion, Lean attributes such as `@[simps]` and `@[to_additive]`, TypeScript and
Python decorators that rewrite a class, `setattr` and other dynamic definitions, and
members added to a JavaScript prototype at run time.
Coverage lists these per language as source-declared limits.

#### Scanner framework

A scanner is a streaming state machine per language, fed the same chunks as the line
counter, with this contract:

- **Shared lexing.** It consumes the line counter’s lexical state (inside a string, a
  comment, a raw string, a heredoc, a regular expression) rather than re-deriving it, so
  string and comment handling has one implementation and one fixture corpus.
  The counter exposes token boundaries to the scanner; its own counts do not change, and
  `code-sloc-v1`’s version does not move.
- **Bounded state.** A nesting stack (brackets, or indentation for Python) capped in
  depth, a short look-behind for declaration keywords and the identifier after them, and
  the pending doc comment.
  Memory per file is bounded by the stack cap and the symbol cap, not by file size; a
  file that exceeds either records what it saw and a coverage reason, never a silent
  truncation.
- **Output.** Entity records as the [entity model](#entity-model) defines them;
  relations and edges as written; and the additive counts.
- **Registration.** Scanners register per file type, like the counter’s syntax table.
  A file type without a scanner reports structure as unsupported, not as zero symbols.

#### Language scanners

| Language | Declarations | Docs | Edges as written | Known hazards |
| --- | --- | --- | --- | --- |
| Python | `def`, `async def`, `class` at statement start; nesting by indentation; decorators attached; class-body and module-level assignments (open question 7) | Docstring: the first statement of a module, class, or function body when it is a string literal | `import`, `from … import` (with relative level); calls `name(` inside a body | f-string nesting (PEP 701), line continuations, `match` as a soft keyword, definitions under `if TYPE_CHECKING` |
| TypeScript, JavaScript, TSX, JSX | `function`, `class`, `interface`, `type … =`, `enum`, `namespace`, `module`; class members; `const`/`let` bound to an arrow function or function expression; `export` and `export default` forms | The `/** … */` block immediately before a declaration | `import … from`, `export … from`, `import()`, `require()`; calls | JSX text and attributes, generic `<` against comparison, template literal nesting, overload signatures, decorators |
| Rust | `fn`, `struct`, `enum`, `union`, `trait`, `impl` (with trait and self type), `mod`, `type`, `const`, `static`, `macro_rules!`; nesting by braces | `///`, `//!`, `/** */`, and `#[doc = …]` | `use` trees, `mod name;`, `extern crate`; calls | Items generated by macros, `r#` identifiers, `where` clauses, closures |
| Lean 4 | `def`, `theorem`, `lemma`, `abbrev`, `instance`, `structure`, `class`, `inductive`, `axiom`, `opaque`, `example` after attributes and modifiers; `namespace`, `section`, `end` | `/--` and `/-!` | `import`, `public import`, `open` | Notation, macros, and attributes that generate declarations; `h'` identifiers |

JavaScript and TypeScript share one scanner with a dialect flag: TypeScript adds type
syntax (annotations, interfaces, type aliases, enums, namespaces, generics), and JSX and
TSX add element syntax.
They are measured as separate languages on separate corpora, so a TypeScript-only hazard
cannot hide a JavaScript regression or the reverse.
Lean needs `.lean` classified and counted first (`fdu-e1nf`, `fdu-l3eo`). Later
languages take the counter’s existing syntax table as their start: Go, Java, C, C++, C#,
Ruby, Shell, and the rest each need a scanner and a corpus.

#### Cache: one record set per analyzer

The content sidecar becomes **per analyzer unit** (`fdu-mla0`). Each unit (lines, code,
words, structure) keeps its own records under its own identity: engine, entry tier, that
unit’s analyzers and versions, and that unit’s options.
A request loads the record sets of the units it names, analyzes only the files whose
fingerprint no longer matches in a set it needs, and writes back only the sets it
changed.

What this guarantees:

- **No eviction across units.** `--analyze=code` after `--analyze=structure` reuses the
  code records; switching between code and words no longer reads the tree again.
- **Version changes stay local.** A `code-structure-v1` version bump misses the
  structure set alone.
- **Idempotent output.** Records are deterministic functions of the file’s bytes and the
  analyzer version; restore rebuilds roll-ups in a fixed order; the same files give the
  same bytes out, cached or cold.
  The existing path-independence test is extended to structure, and a
  cached-against-cold differential runs on every corpus.
- **Bounded storage.** The structure set has its own caps, set from the measured record
  size per source megabyte, beside today’s 512 MiB and 5,000,000-record caps for the
  others. A set over its cap is not written, and the report says the cache was skipped.

The per-unit split is a format change (`FORMAT_VERSION` moves), so the first run after
upgrading reads every file once, as any format change does.
It is valuable on its own: the three full reads measured above become one.

#### Link pass

At report time, when a structure view or the export asks for cross-file edges, the link
pass resolves each import as written to a file in the tree, then resolves each
relationship edge the scanner left pending to an entity in that file:

- Python: relative imports by package directory; absolute imports by the nearest
  directories holding the top-level package, found from `__init__.py` files and
  `pyproject.toml` source roots.
- TypeScript and JavaScript: relative specifiers with the standard extension and index
  rules, and `tsconfig.json` `baseUrl` and `paths` when present.
- Rust: `mod name;` to `name.rs` or `name/mod.rs`; `use crate::…` against the module
  tree those files form.
- Lean: module names to files under the Lake source directory, `.lean` by default.

Each edge records `resolution` (`resolved`, `ambiguous`, `external`, `unresolved`) and
`via: syntax`. The pass is bounded by an edge budget in the request; over budget, it
counts what it dropped.
Nothing from the link pass is cached; it is a pure function of current per-file records.

#### Graph schema

The scanners’ entities, the file table, and the directory tree are assembled into one
graph: **every directory, file, and entity is a node, and every node has one parent**,
so containment runs from the root folder through subfolders and files down to classes,
methods, and fields as a single tree.
Directory and file nodes are fdu’s existing tree rows, with the same paths, file types,
and rolled-up metrics `--view tree` reports; the graph adds entity nodes beneath the
files. [Relationships](#relationships) between nodes, within a file or across files, are
edges in the same document.
The same graph is what the Rust API returns, what the Python API returns as plain
objects, and what `fdu --view graph --format json` writes; nothing about it depends on
which surface asked.

```json
{
  "schema": "fdu.graph/1",
  "root": ".",
  "kinds": ["directory", "file", "namespace", "class", "interface", "trait", "struct",
            "enum", "union", "type_alias", "impl", "function", "method", "constructor",
            "field", "variant", "constant", "variable", "theorem", "axiom", "macro"],
  "edge_kinds": ["imports", "extends", "implements", "uses_type", "calls",
                 "references"],
  "nodes": [
    {"id": 0, "parent": null, "kind": "directory", "name": ".", "path": "."},
    {"id": 1, "parent": 0, "kind": "directory", "name": "src", "path": "src"},
    {"id": 2, "parent": 1, "kind": "file", "name": "shapes.ts", "path": "src/shapes.ts",
     "language": "typescript", "metrics": {"bytes": 2140, "code_lines": 61, "entities": 3,
     "entities.interface": 1, "entities.class": 1, "entities.method": 1}},
    {"id": 3, "parent": 2, "kind": "interface", "name": "Shape",
     "key": "src/shapes.ts Shape#", "lines": [3, 6], "doc": "A closed figure."},
    {"id": 4, "parent": 2, "kind": "class", "name": "Circle",
     "key": "src/shapes.ts Circle#", "lines": [8, 20], "modifiers": ["export"]},
    {"id": 5, "parent": 4, "kind": "method", "name": "area",
     "key": "src/shapes.ts Circle#area().", "lines": [15, 17],
     "metrics": {"lines": 3}},
    {"id": 6, "parent": 1, "kind": "file", "name": "draw.ts", "path": "src/draw.ts",
     "language": "typescript", "metrics": {"bytes": 512, "code_lines": 14, "entities": 1,
     "entities.function": 1}},
    {"id": 7, "parent": 6, "kind": "function", "name": "totalArea",
     "key": "src/draw.ts totalArea().", "lines": [3, 9],
     "signature": "function totalArea(shapes: Shape[]): number",
     "metrics": {"lines": 7}}
  ],
  "edges": [
    {"from": 4, "to": 3, "kind": "implements", "text": "Shape",
     "resolution": "resolved", "via": "syntax", "count": 1},
    {"from": 6, "to": 2, "kind": "imports", "text": "./shapes",
     "resolution": "resolved", "via": "syntax", "count": 1},
    {"from": 7, "to": 3, "kind": "uses_type", "text": "Shape",
     "resolution": "resolved", "via": "syntax", "count": 1},
    {"from": 7, "to": 5, "kind": "calls", "text": "s.area",
     "resolution": "resolved", "via": "syntax", "count": 1},
    {"from": 7, "kind": "calls", "text": "console.log",
     "resolution": "external", "via": "syntax", "count": 1}
  ],
  "omitted": {"nodes": 0, "edges": 0},
  "coverage": {"typescript": {"scanner": "code-structure-v1", "status": "complete"}}
}
```

The rules that keep it parseable by anyone:

- **Nodes have one shape.** `id`, `parent`, `kind`, and `name` are always present;
  `path` on directories and files; `language` and `metrics` on files (and rolled-up
  `metrics` on directories); `key`, `lines`, `doc`, `signature`, `visibility`,
  `modifiers`, and `decorators` on entities, each omitted when empty, never `null`. A
  client that knows only `id`, `parent`, `kind`, and `name` can draw the whole tree.
- **Containment is `parent`, not edges.** It is a tree by construction, so a treemap, an
  outline, or a nested graph layout needs nothing else.
  The node-link adapter (`fdu-gjdc`) writes `contains` edges for tools that want
  containment as edges.
- **Ids are positions; keys are identity.** `id` is the node’s index in this answer, in
  a fixed pre-order: directories and files sorted by name, entities in source order.
  `key` (the research’s path-plus-descriptor key with its disambiguator) is stable
  across runs, for diffing two answers or caching on the client.
- **Edges have one shape too.** `from`, `kind`, `text`, `resolution`, `via`, and `count`
  are always present; `to` is present when the target is a node in this answer.
  `text` is the target as written; `resolution` is `resolved`, `ambiguous`, `external`,
  or `unresolved`; `via` is `syntax` until semantic joins exist.
  In-file and cross-file edges are the same records: a client that wants only one file’s
  internal structure keeps the edges whose endpoints share that file.
- **Bounded, with exact remainders.** A request may filter by subtree, kinds, and entity
  depth, and caps nodes and edges.
  What a cap drops is counted in `omitted`, and per parent in an `omitted` child count
  on the node that lost children, so a drawing can show “and 312 more”.
  An edge to an omitted node keeps its `text` and is marked `target_omitted`.
- **Deterministic.** The same files and request give the same bytes, cached or cold.
- **Versioned.** `fdu.graph/1` is a schema of its own, documented in
  [machine output](../../../machine-output.md) with a JSON Schema file checked by the
  goldens. Adding an optional field or a kind is compatible; renaming or changing a
  field’s meaning bumps the version.

**How Metabrowser gets it.** Through the Python API: a scan request naming the structure
analysis returns the graph as plain lists of nodes and edges, read in bounded pages, the
same objects the JSON writes.
Metabrowser draws every entity across every file nested in its folders, and edges for
imports, inheritance, and calls between them.
Live updates at an opened root stay with `fdu-77wc`; until then Metabrowser asks again
and the per-file cache makes that cheap.

**At scale.** Mathlib has hundreds of thousands of declarations.
The default request caps the graph and keeps the largest subtrees first, as fdu’s
bounded views already do, and the client asks for a subtree to zoom in.
`--limit all` (and its API equivalent) returns the complete graph, and the compact
export (`fdu-1blp`) writes the same nodes and edges as columns for clients that want
everything at once.

#### Graph API and keys

The graph carries the raw data, not a layout: every field a client might sort, group,
filter, or project on is a named key on the node or edge, so organizing the display is
the client’s choice and needs nothing fdu has not already written.
One request type, the same on every surface, says what to compute and what to return:

| Request key | Command line | Default | Meaning |
| --- | --- | --- | --- |
| `scope` | positional paths | the root | Subtrees whose nodes are returned; edges leaving them keep `text` and are marked `target_omitted` |
| `node_kinds` | `--kinds class,function` | all | Entity kinds to return; directories and files on the path to a returned entity are always kept |
| `edge_kinds` | `--edges imports,calls` | all | Relationship kinds to return; empty for containment only |
| `resolution` | `--resolution resolved` | all | Lowest resolution an edge must have |
| `languages` | `--languages python,rust` | all | Languages whose entities are returned |
| `entity_depth` | `--entity-depth 1` | unlimited | Nesting below the file: 1 is top-level entities, 2 adds their members |
| `fields` | `--fields id,parent,kind,name,metrics.lines` | all | Projection of node and edge keys; `id`, `parent`, `from`, `to`, and `kind` are always kept |
| `metrics` | `--analyze` units | requested units | Which file, directory, and entity metrics appear |
| `limit_nodes`, `limit_edges` | `--limit`, `--edge-limit` | bounded | Caps, or `all` for the complete graph |
| `order` | `--sort` | tree pre-order | Which nodes survive a cap: any node metric, heaviest first, with containment kept |

The request lives in `fdu-core` as a `GraphRequest`; Python takes the same keys as
`GraphOptions`, and the command line presents them as flags, inventing none.
The flag spellings above are proposals for review.
The node and edge keys in the [graph schema](#graph-schema) are the API’s field names on
every surface: a Python client reads `node["metrics"]["entities.class"]` where a JSON
client reads the same path.
Every key and every metric name is listed in one registry beside `METRICS`, documented
in the JSON Schema, and covered by the goldens, so a key cannot appear on one surface
only.

**Pay only for what is asked.** Each layer runs only when a request needs it, as fdu’s
other analyses do:

| Request | Work done |
| --- | --- |
| No `structure` in `--analyze`, no structure view | None. Scanners do not run and the structure record set is not loaded. |
| `--analyze=structure` with a list or tree view | Scanners on changed files only (others hit the cache); tallies roll up on rows. |
| `--view symbols` or `--view graph`, in-file edges only | The above, plus entity records read from the cache and assembled into nodes. |
| Cross-file `edge_kinds` | The above, plus the bounded link pass. |
| An entity metric from a later analyzer, such as complexity | That analyzer’s own unit and record set, nothing else. |

#### Entity tallies and entity metrics

**Tallies on every row.** With `--analyze=structure`, every file and directory row
carries entity counts the way it carries code lines: `entities` in total,
`entities.<kind>` for each kind present (`entities.class`, `entities.function`,
`entities.method`, `entities.interface`, and so on), the groupings `types` (class,
interface, trait, struct, enum, union, type alias), `callables` (function, method,
constructor), and `documented` (entities with attached doc text), and
`doc_comment_lines`. They are additive, so they roll up by directory and partition by
population like every other metric, and each is a `--sort` key.
The command line shows a compact tally beside the line counts (`types`, `callables`, and
`documented`) in the list, tree, and languages views; JSON and the Python API carry
every per-kind count.

**Metrics on entities.** Entity nodes have a `metrics` object of the same form as files.
The first version fills one entry, `lines` (the entity’s line span), which costs nothing
because the scanner already records ranges.
The slot is designed for more, each registered as an **entity metric** beside `METRICS`:

| Registry field | Meaning |
| --- | --- |
| `name` | The key, such as `cyclomatic` |
| `owner` | The requestable unit, such as `complexity`, with its own `AnalysisSet` bit and record set |
| `analyzer` | Identity and version, such as `code-complexity-v1`, which is its cache identity |
| `applies_to` | Kinds that carry it, such as `function`, `method`, and `constructor` |
| `rollup` | How it aggregates to parent entities, files, and directories: `sum`, `max`, or none |

Likely entries, none in the first version: `code_lines` and `comment_lines` within an
entity (the line counter’s classification attributed to ranges), `parameters`,
`statements`, `max_nesting`, and `cyclomatic` and `cognitive` complexity.
Each is a lexical count over a callable’s body (branch keywords and short-circuit
operators, for cyclomatic) that the scanners’ token stream already supports.
Because each lives in its own unit, adding one invalidates nothing already cached and
costs nothing unless requested; an unrequested entity metric is absent, never zero.
Rolled-up forms, such as total cyclomatic complexity per file or the longest function
per directory, appear on file and directory rows like the tallies.

#### Views and export

- **`graph` view**: the [graph schema](#graph-schema) above, on every surface.
- **Row metrics** (`fdu-ew7q`, with `fdu-kxnb` and `fdu-a51g`): list and tree rows carry
  every requested metric, entity tallies included, so
  `--analyze=code,structure --view tree` sizes and colors a treemap by code lines,
  classes, functions, or documentation coverage.
- **`symbols` view**: entities as rows (path, kind, name, parent, lines, documented),
  filterable by kind, sortable and bounded like every list, with exact remainders.
- **`imports` view**: the file dependency edges after the link pass, bounded.
- **Compact export** (`fdu-1blp`): a field projection and a columnar serialization of
  the same answer, the graph’s nodes and edges as columns with an intern table for
  strings, entities and their edges in per-file chunks so a consumer replaces one file’s
  chunk when one file changes.
- **Adapters** (`fdu-gjdc`): CodeCharta, flat `id`/`parent`, and node-link JSON, as
  small converters over the export unless a plan review decides one is a format.

### API Changes

- **Engine:** `AnalysisSet::STRUCTURE`, analyzer `code-structure-v1`; `METRICS` entries
  for the [tallies](#entity-tallies-and-entity-metrics) (`entities`, `entities.<kind>`,
  `types`, `callables`, `documented`, `doc_comment_lines`); an entity-metric registry
  holding `lines`; the structure record type; the link pass; `GraphRequest` and the
  graph answer (`fdu.graph/1`); and `symbols` and `imports` query sections.
  The report schema moves to its next version for the new row metrics.
- **Command line:** `--analyze=structure`, implied by `--view symbols`, `--view graph`,
  and `--view imports` as content views already imply their analysis; the
  [graph request flags](#graph-api-and-keys); the tallies in `--sort` and the default
  columns; the export format.
- **Python:** `GraphOptions` with the same keys, a graph answer of plain nodes and edges
  read in bounded pages, the tallies on rows, and `symbols` and `imports` report
  sections, with no eager whole-tree export across the boundary.

## Implementation Plan

Three phases, landed as one stack of pull requests on `main`, each layer a review unit
that `make check` passes on its own.
The research and this plan (PR #229) are the bottom layer.
Beads are not PRs; each layer names the beads it closes.

| Layer | Pull request | Beads |
| --- | --- | --- |
| 0 | Research and this plan | `fdu-daig`, `fdu-zhcm` |
| 1 | Lean sources classified and their lines counted | `fdu-e1nf`, `fdu-l3eo` |
| 2 | Per-analyzer content record sets | `fdu-mla0` |
| 3 | Every requested metric on every row | `fdu-ew7q` |
| 4 | Scanner framework, structure unit, tallies, and the Python scanner | `fdu-7osi`, `fdu-kxnb`, `fdu-a51g` |
| 5 | Accuracy harness and speed budget | `fdu-mxr2` |
| 6 | JavaScript and TypeScript scanner | `fdu-2bdl` |
| 7 | Rust scanner | `fdu-tloq` |
| 8 | Lean scanner | `fdu-labw` |
| 9 | Graph request, `symbols` and `graph` views | `fdu-1a5s` |
| 10 | Cross-file link pass and `imports` view | `fdu-qkpq` |
| 11 | Compact export and adapters | `fdu-1blp`, `fdu-gjdc` |

Layers 1 through 3 are phase 1 and need nothing from the design review; layer 4 and
above wait on it (`fdu-zhcm`). Entity metrics (`fdu-twc0`) come after the stack.

### Phase 1: Rows, Lean lines, and per-analyzer cache

Valuable without any structure: treemaps from report rows, Lean repositories legible,
and an end to re-reading the tree when the requested analysis changes.

- [x] Per-analyzer content record sets, with the path-independence and cached-against-
  cold tests extended (`fdu-mla0`).
- [ ] Every requested metric on every list and tree row, file types on tree nodes, and
  per-population content totals (`fdu-ew7q`).
- [ ] Classify Lean sources and Lake artifacts (`fdu-e1nf`).
- [ ] Count Lean code, comment, and blank lines, with a differential against tokei and
  scc on Mathlib (`fdu-l3eo`).

### Phase 2: Structure scanners

- [ ] The tier 3 oracle harness and tier 4 speed budget, outside the engine’s dependency
  graph, run by `make structure-accuracy` and not by `make check` (`fdu-mxr2`): the
  pinned corpus manifest, oracles, known limits, review sheets, and the accuracy report
  per language and per kind.
- [ ] Scanner framework, the entity model, the structure unit, its record set, and the
  JavaScript, TypeScript, Python, and Rust scanners, each with its tier 1 fixtures and
  `.entities` goldens written first, and the tier 2 self-check (`fdu-7osi`).
- [ ] The Lean scanner, with its tier 1 fixtures (`fdu-labw`).
- [ ] Entity tallies per kind on every file and directory row, with command-line columns
  and `--sort` keys, doc-comment lines among them (`fdu-kxnb`, `fdu-a51g`).
- [ ] `GraphRequest`, the `symbols` view, and the `graph` view: directory, file, and
  entity nodes with containment, in-file relationship edges, entity `lines`, on every
  surface, with the `fdu.graph/1` JSON Schema, goldens, and Python parity (`fdu-1a5s`).

### Phase 3: Edges and export

- [ ] The bounded link pass with per-language import resolution, cross-file relationship
  edges in the graph, and the `imports` view (`fdu-qkpq`).
- [ ] Field projection and the compact columnar export (`fdu-1blp`).
- [ ] Adapters for CodeCharta, flat `id`/`parent`, and node-link JSON (`fdu-gjdc`).

### Later: Entity Metrics

Outside this plan, but designed for by the entity-metric registry: per-entity code
lines, parameters, nesting, and cyclomatic and cognitive complexity, each its own
requestable unit (`fdu-twc0`).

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
               app/           tsconfig.json  src/shapes.ts  src/draw.ts  src/util/index.ts
  python/      classes.py  functions.py  docstrings.py  typing_695.py  models.py
               hazards.py     PEP 701 f-strings, continuations, match, TYPE_CHECKING
               pkg/           __init__.py  shapes.py  draw.py  sub/__init__.py  sub/rel.py
  rust/        items.rs  traits.rs  impls.rs  docs.rs  macros.rs
               hazards.rs     raw strings, r# identifiers, where clauses, nested comments
               crate/         Cargo.toml  src/lib.rs  src/shapes.rs  src/draw/mod.rs
  lean/        Basic.lean  Structures.lean  Instances.lean  Docs.lean
               Hazards.lean   notation, attributes, h' identifiers, nested comments
               lakefile.toml  Shapes/Circle.lean  Shapes/Area.lean
```

The multi-file projects exercise what one file cannot: cross-file imports (with
`tsconfig.json` paths, Python relative imports, the Rust `mod` tree, and Lake modules),
and `extends`, `implements`, `uses_type`, and `calls` edges that cross files.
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

  A Rust test scans each fixture and diffs against its `.entities` file.
  These are the scanners’ unit tests: one file, one construct group, and a failure that
  points at a line. Regeneration writes a candidate that is read and accepted by hand,
  never blindly.

- **End-to-end tryscript goldens** in `tests/golden/cli-structure.tryscript.md`, over
  the whole fixture tree: `--analyze=structure` tallies in the list, tree, and languages
  views; `--view symbols`; `--view graph --format json` with and without each filter
  (`--kinds`, `--edges`, `--entity-depth`, `--languages`, `--fields`); bounds and
  `omitted` counts; resolved cross-file edges in each multi-file project; and coverage.
  Python parity replays the same requests through the Python API, and every graph golden
  is validated against the `fdu.graph/1` JSON Schema.

**Streaming and determinism tests over the same fixtures**, so every new fixture
strengthens them without new test code:

- **Chunk boundaries.** A test seam sets the content pass’s chunk size; each fixture is
  scanned at every chunk size from 1 byte up to its length and at the production 64 KiB,
  and the entity output must be identical at every size.
- **Order and cache independence.** One worker and many, cold and warm, give
  byte-identical output; the path-independence harness covers structure requests.
- **Line counts unchanged.** The line counter’s fixtures and goldens must not move when
  it starts exposing token boundaries to the scanners.
- **Invariants.** One root; every `parent` an earlier `id`; every edge endpoint present
  or counted in `omitted`; a directory’s tallies equal the sum over its files; the count
  of entity nodes of each kind equals the matching `entities.<kind>` tally.
- **Cache units.** A structure version bump leaves code records hit, and a record set
  over its cap is skipped and reported.

### Tier 2: Self-Check on This Repository

This repository holds four of the five languages: Rust crates, the Python package and
test harnesses, TypeScript in `packages/cli-animate`, and JavaScript in `scripts/`. A
self-check, like `content-selfcheck`, runs fdu on its own checkout and asserts what must
be true of any healthy codebase, without a golden that every source edit would churn:

- Every `.rs` file under a crate’s `src/` is reached from `lib.rs` or `main.rs` through
  resolved `mod` edges.
- Every relative import in `scripts/` and `packages/cli-animate/src/`, and every `fdu.`
  import in the Python package, resolves to a file in the tree.
- A sample of public items from the rustdoc JSON appears as entities, with their docs
  attached.
- The graph invariants hold, and a cold and a warm run are byte-identical.

Lean has no source here; tiers 1 and 3 cover it.

### Tier 3: External Corpora

Each language is measured on at least two public repositories, pinned by commit and
chosen for permissive licenses, size, and coverage of the language’s modern syntax:

| Language | Corpora | Why these | Oracle |
| --- | --- | --- | --- |
| JavaScript | Node.js `lib/`; Preact | CommonJS and ES modules at scale; JSX | oxc, JavaScript and JSX source types |
| TypeScript | TypeScript `src/compiler/`; Excalidraw | the language’s own compiler, with overloads and namespaces; a TSX application | oxc, TypeScript and TSX source types |
| Python | CPython `Lib/`; Pydantic | the standard library, with every era of syntax; typed modern code | Python’s `ast`, with `symtable` for edges |
| Rust | this repository; Rust `library/`; ripgrep | fdu’s own style; `core` and `std`, with heavy macros and traits; an application | `ra_ap_syntax` |
| Lean 4 | Mathlib; Lean core `src/Init/` | the largest Lean corpus; the core library’s notation and attributes | `.ilean` declarations and references |

**Corpora are fetched, never vendored.** A manifest,
`tests/structure_accuracy/corpora.toml`, lists each repository’s URL, commit, license,
language, and subpaths.
`make structure-accuracy` fetches each at its commit into a cache directory outside the
checkout (`FDU_CORPUS_DIR`), so no third-party source is committed and every result
names exactly what it measured.

**The oracle harness** (`fdu-mxr2`) lives in `tests/structure_accuracy/` with its own
lock file, so oxc and `ra_ap_syntax` never enter the engine’s dependency graph.
For each corpus it runs fdu and the oracle, maps the oracle’s tree through the entity
model’s mapping and scope rule, and compares entity sets by file, kind, name, parent,
and start line, and edge sets by kind and endpoints.

**What it writes.** A JSON result per corpus and a generated Markdown accuracy report,
committed as evidence the way the performance ledger is, with recall and precision per
language and per kind, per edge kind, and the speed figures from tier 4. The target
fails when a threshold is missed:

- 99% recall and precision for every type and callable kind (`class`, `interface`,
  `trait`, `struct`, `enum`, `union`, `type_alias`, `impl`, `function`, `method`,
  `constructor`, `theorem`).
- 98% for members and values (`field`, `variant`, `constant`, `variable`), doc
  attachment, relations, and imports.
- 95% precision for edges marked `resolved`, compared with `oxc_semantic` for JavaScript
  and TypeScript, `symtable` for Python, and the `.ilean` reference graph for Lean.
  Rust edges, whose oracle does not resolve names, are checked on a hand-labelled sample
  until the SCIP join (`fdu-q4hv`) gives a resolved oracle.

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
Drawing a corpus’s graph in Metabrowser is the visual form of the same check.

### Tier 4: Cache and Speed on Real Trees

On the tier 3 corpora, with `FDU_COUNTERS=1`:

- A warm `--analyze=structure` run reads no file; touching one file rescans exactly that
  file, and the answer changes only in its nodes and the edges into and out of it.
- Alternating `--analyze=code` and `--analyze=structure` rereads nothing after the first
  run of each.
- The marginal cost of `structure` over `code`, cold and warm, is recorded with
  `make perf-record`; `--analyze=code` alone must not regress.

## Rollout Plan

Each phase lands behind no flag beyond the request itself: structure is computed only
when requested. Phase 1’s schema bump and cache format change are called out in release
notes; the first run after upgrading reads every file once.
The accuracy report per language ships with phase 2, and a language below target is
labelled partial in coverage until it reaches it.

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
4. **Structure record budget.** Caps on symbols per file, signature bytes, and doc
   bytes, set from the corpus measurements.
5. **`fdu.graph/1` as its own schema family.** The plan makes the graph a schema of its
   own, so clients depend on a small document rather than the whole report.
   The alternative is a `graph` section inside `fdu.report`, which keeps one schema but
   ties graph clients to report versions.
6. **Calls.** Name-matched calls are noisy (constructors, method calls on values,
   shadowing). Ship them in phase 3, or start with imports and type references only.
7. **Python module-level values.** Every module-level assignment is a `variable` entity
   in the model, which makes large configuration modules noisy.
   The alternative is to emit only names in `__all__`, annotated names, and upper-case
   constants.
8. **Nested definitions.** The scope rule emits named functions and classes inside
   function bodies. Visualizers may prefer them hidden by default; the view could filter
   them while the record keeps them.

## References

- [Code structure research](../../research/research-2026-11-30-code-structure-and-semantic-indexes.md),
  its
  [encoding and size evidence](../../research/evidence/code-structure-encodings-2026-11-30.md),
  and review A on PR #229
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
