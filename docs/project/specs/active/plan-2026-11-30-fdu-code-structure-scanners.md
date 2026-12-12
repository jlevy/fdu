# Plan: Code Structure from fdu-Owned Scanners

**Date:** 2026-11-30

**Author:** fdu project, with Claude Opus 5.5

**Status:** Draft, with the staged scope recorded below.
Layers 1 to 3 can land independently.
The private retention and verified-source controls are part of qualifying the design.
The public scanner contract still needs the review recorded in `fdu-zhcm`. Backend
selection and release qualification have their own gates.

## Overview

fdu should show what is inside a codebase, not only how big it is: the modules, types,
classes, functions, and docstrings in each file, how files import one another, and
totals of all of that rolled up by directory, so a treemap can be sized by definitions
as easily as by bytes and a separate tool can draw an outline or a file dependency
graph. Call graphs follow the initial structure rollout.

The drafts already support batch metadata and explicit Python declaration exports.
This plan specifies the broader structure analysis and its release gates.
[Graph extraction overview](../../guides/graph-extraction.md)

The first prototypes extend fdu’s streaming line counters with small structure scanners.
The counters already track strings, comments, raw strings, heredocs, and regular
expressions. The prototypes add bracket or indentation stacks and use them to place
declarations, doc comments, and imports at the right nesting.
Reusing the counter could keep common requests cheap and let graph analysis reuse the
scan and per-file cache.
The original-file comparisons show that recovering declarations from lexical events
alone can miss entire regions of valid source.
The backend decision is open for each language until an implementation passes the
accuracy and performance gates.

The native frontends provide ground truth for the advertised projections.
CPython’s `ast` module, Oxc, rust-analyzer’s syntax crate, and Lean’s `.ilean` files
produce independent facts in the test harness.
If a language needs a parser in production, the qualification suite must still use an
independent oracle for facts otherwise tested only by replaying the same parser.

The planned report presents scanner results as **one graph**. Directories, files, and
entities such as types, classes, functions, methods, and fields become nodes.
Containment connects folders, files, and their contents.
Edges describe direct dependencies such as imports, inheritance, and type uses within
and across files. Rows gain entity tallies, the number of classes, functions, and so on
per file and per directory, beside code lines, and entities have a metrics slot for
later measures such as complexity.
Structure records are generated on request.
The performance gate bounds the cost on other requests.

The per-analyzer cache in layer 2 (#241) separates existing metric units.
The planned structure sidecar can use that boundary to preserve line counts when a
producer changes. The current batch declaration writer reads verified source for each
request and keeps its results outside the sidecar.

## Goals

- **Exact structure for supported input.** Before release, every required dialect,
  entity kind, attribute and relationship facet must match its independent reference on
  registered original-file corpora and fixtures.
  Any missing, extra or mismatched fact, stopped file, or unavailable required
  comparison blocks qualification.
  Reports carry `at_target`, `below_target` or `unmeasured` for each measured facet.
  [Coverage and accuracy](#coverage-and-accuracy)
- **Every mappable entity, not only functions.** Each scanner extracts the declarations
  a visualizer draws as nodes: modules and namespaces, types of every form (classes,
  structs, enums, interfaces, traits, unions, type aliases, Lean structures and
  inductives), their fields, members, and variants, functions and methods, constants and
  module-level values, and implementation blocks, with containment and the inheritance
  and implementation facts that connect types.
  The [entity model](#entity-model) fixes the kinds and what counts as each.
- **JavaScript, TypeScript, Python, Rust, and Lean 4** first, each tested on its own
  corpus against its own oracle, through a shared framework for file identity, result
  records and coverage.
- **Fast and compatible with fdu’s content pass.** The streaming candidate reads the
  same 64 KiB chunks as the line counter and bounds working state per file.
  Measure peak memory, cold scan cost and warm reuse for every backend.
  Graph analysis must preserve performance for ordinary requests and stay within its own
  measured budget.
- **Idempotent and cached by file.** The same files give byte-identical output.
  A file is scanned again only when its metadata fingerprint changes, exactly as line
  counts are today, and changing one analyzer’s identity, version, or options
  invalidates only the record sets that depend on it: its own unit’s, and those of units
  that declare it as an input.
- **Tallied and rolled up like every other metric.** Entity counts per kind (classes,
  functions, methods, interfaces, and the rest), documented entities, and lines of
  attached documentation appear on every file and directory row beside code lines, on
  the command line as well as in JSON, and partition by population, so treemaps and the
  languages view can use them.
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
  Metabrowser’s route to it is [deferred](#python-and-metabrowser).
- **One answer on every surface.** The engine owns the capability; the command line and
  the Python package present it through the `Query`, `Selection`, and `ViewSpec` values
  every report uses, and the golden corpus and Python parity cover it.

## Non-Goals

- **Type checking or cross-package resolution.** Which overload a call reaches, inferred
  types, and edges into dependencies are resolved semantics; importing them from SCIP
  indexes and `.ilean` files is a follow-on (`fdu-q4hv`, `fdu-3nno`).
- **Language servers.** No LSP client.
- **Call graphs and Lean body references.** These have a later analyzer unit, a
  reference budget and a separate oracle.
  See the [decision register](#decision-register).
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

### Structure Backend Trade-offs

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

A streaming scanner can reuse a source pass and bound its working state.
When valid source makes it stop, compare three ways to restore complete coverage:
improve the scanner, use a verified fallback at a proved boundary, or parse complete
files for that dialect.
All candidates face the same source-fact, throughput, portability and peak-memory gates.
Zed and Helix use tree-sitter queries to extract outlines per file, which illustrates
how per-file caching can work with a parser backend too.

The JavaScript and TypeScript prototype stops in common function forms, including
top-level async functions, nested declarations, and function expressions.
It can also lose the expression context needed to distinguish regular expressions from
division. Evaluate an Oxc parser plus a thin projection in isolation before deciding
whether to ship a parser.
Check its declaration facts against the TypeScript Compiler API and hand-labelled
dialect boundaries, then compare requested throughput and memory on the same files.
Grade the top-level compatibility projection separately from a named lexical entity
projection that includes nested functions and classes and TypeScript interfaces, type
aliases, and enums. Keep JSX and TSX corpus coverage and relationship targets in their
own acceptance cells.

The structure analyzer lives in `fdu-core`; the CLI and Python consume its records
through the shared query and report APIs.
Backend selection remains under `fdu-kako`.

The first integration candidate passes verified source bytes to a bounded native helper
and admits the reply through the engine’s existing observation boundary.
The helper lets fdu recover if a parser exceeds its stack or must be terminated.
The engine still owns inventory identity, eligibility, budgets and coverage.
Qualify helper startup and reuse, child and aggregate memory, timeouts, and packaging on
every advertised target before choosing this route for production.
The in-process and streaming alternatives remain subject to the same measurements.

## Design

### Approach

One new requestable unit, **structure**, uses the identity `code-structure-v1` and runs
beside `code-sloc-v1`. The streaming candidate consumes the counter’s lexical state and
declares that input in its identity ([scanner framework](#scanner-framework)). Each
selected backend declares the inputs it uses.
The unit has two outputs per file:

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
(containment), start and end line, byte span, name line and byte column, a capped
signature prefix, attached doc text, visibility where the language marks it, modifiers
(`async`, `static`, `abstract`, `export`, `pub`, `private`, `noncomputable`), and
decorators or attributes as written.
The file is the root of each file’s tree; directories come from the file table, not from
entities. Declaration lines are 1-based and inclusive.
Byte spans are 0-based and half-open.
The name’s line is 1-based and its byte column is 0-based within that line, so consumers
can join descriptions to source bytes.
Overloads retain the number of folded signatures in `overloads`.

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
| `field` | Field (8) | class fields | class fields and interface properties | annotated or assigned names directly in a class body, excluding instance attributes in `__init__` | named and tuple struct fields | `structure` and `class` fields |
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
declarations are emitted, with the enclosing function as parent.
Local variables, closures, lambdas, and anonymous expressions are outside the model.
Python emits each module-level simple name once, excluding augmented assignments and
tuple targets. Nested named definitions contribute to the tallies and remain visible in
the default outline, where a client can filter them by parent kind.
Lean `example` and anonymous `instance` blocks without a synthesized name, and `section`
blocks, are not entities, and no entity tally counts them; their lines stay in the code
counts. The oracle harness applies the same rule to each parser’s tree, so the scanner
and its oracle count the same things.

#### Relationships

Entities are related by **direct dependencies**: a function on the types in its
signature, a class on what it extends, and a field on its type.
Four edge kinds cover the initial structure unit across languages:

| Edge | From → to | JavaScript, TypeScript | Python | Rust | Lean 4 |
| --- | --- | --- | --- | --- | --- |
| `imports` | file → file, or file → external module | `import`, `export … from`, `import()`, `require()` | `import`, `from … import` | `use`, `mod name;`, `extern crate` | `import`, `public import` |
| `extends` | type → type | `class … extends`, interface `extends` | class bases | trait supertraits | structure and class `extends` |
| `implements` | type or `impl` → interface, trait, or class | `implements` | (none; bases are `extends`) | `impl Trait for Type`, `#[derive(…)]` | the class an `instance` provides |
| `uses_type` | entity → type | type names in annotations, generics, return types, field types, and type alias bodies | names in parameter, return, and field annotations | names in parameter, return, field, `impl` target, and alias types | names in a declaration’s signature |

Lean’s `open` is not an edge: it brings a namespace’s names into scope, so the scanner
records it as scope for resolving names, as it records the names a Python or TypeScript
import brings in.

**Resolve bindings before graph entities.** Each scanner retains bounded scope and
binding facts independently of emitted entity payloads.
A binding records its scope, name, language namespace and visibility region, and whether
it names an entity, an import, or something outside the entity model.
Parameters, type parameters, local variables, assignments and aliases can therefore
block lookup without becoming graph nodes or contributing to entity tallies.
Scopes likewise need not be entities.

Lookup follows the language’s scope and namespace rules, including Python’s whole-scope
local bindings and explicit `global` and `nonlocal` declarations, and the distinct type
and value namespaces where applicable.
A known nearest binding stops outer-scope fallback even when it has no entity target.
For example, in `def outer(Base):` followed by `class Child(Base):`, `Child` must not
extend a module-level `Base` entity.
A supported import alias keeps its import origin until a rebinding invalidates it; an
assignment cannot leave a stale import target attached to that name.
Repeated assignments update the retained binding fact without creating another entity;
lookup may use a declaration order or alias target only when the supported syntax
establishes it. Reassignment, conditional binding or alias semantics the scanner cannot
establish produce `incomplete_input` with reason `unsupported_binding`, without guessing
an outer entity or following an arbitrary assignment.
The oracle mapping applies these lookup rules separately from its entity scope filter.

**Within a file, edges are resolved by the scanner.** The scanner finishes lookup over
the retained binding facts at end of file, so a later Python local assignment can block
an earlier reference’s apparent module binding.
A uniquely established entity target is `resolved`; an import binding is `pending`, left
for the link pass. A complete lookup with no binding is `unresolved` with reason
`no_binding`; a known binding outside the entity model is `unresolved` with reason
`non_entity_binding`. Both keep the original reference text and have no entity endpoint.
An incomplete relevant scope or target table gives `incomplete_input`, even if a kept
outer entity has the requested spelling.
These facts, their coverage and the in-file outcomes depend only on the file’s bytes, so
they are part of the cached per-file record.
`pending` exists only in that record; the link pass assigns its final outcome.

**Across files, the link pass finishes them** (below).
It resolves the import, then looks up the named binding and entity in the target file.
A unique target is `resolved` only when the relevant search is complete.
Multiple matching targets are `ambiguous` with an exact candidate count only when all
relevant candidate tables are complete.
Partial knowledge gives `incomplete_input` and no exact candidate count, including when
one known candidate remains.
`external` identifies an import established to lie outside the requested root under the
supported resolution rules, not a target merely missing from retained records.

After lookup, aggregate occurrences only when their source, kind, target or target text,
and resolution evidence agree.
Evidence includes the reasons for incomplete results and any exact candidate count.
Their occurrence `count` is the sum for that group.
Every edge carries `via: syntax` until semantic joins (`fdu-q4hv`, `fdu-3nno`) can
upgrade it.

**What is out of reach, and labelled so.** Entities generated by Rust macros and derive
expansion, Lean attributes such as `@[simps]` and `@[to_additive]`, TypeScript and
Python decorators that rewrite a class, `setattr` and other dynamic definitions, and
members added to a JavaScript prototype at run time.
The accuracy report lists these per language as source-declared limits, and the
analyzer’s `accuracy` is graded on source-declared entities only
([coverage and accuracy](#coverage-and-accuracy)).

#### Scanner Framework

The streaming candidate is a state machine per language, fed the same chunks as the line
counter. Any backend must preserve source capture, coverage, and report contracts.
The token-sink rules below apply when a backend consumes the line counter’s lexical
state.

- **Shared lexing, declared as an input.** A scanner consumes the line counter’s lexical
  state (inside a string, a comment, a raw string, a heredoc, a regular expression)
  rather than re-deriving it, so string and comment handling has one implementation and
  one fixture corpus. The counter hands token boundaries to the scanner through a sink
  that is a type parameter of its state machine: a run without structure instantiates
  the empty sink. The lexer computes any needed dialect and context identically with
  either sink, and the scanner never feeds state back into it.
  Layer 4 verifies that the empty-sink build preserves the code-only work and answers
  before any scanner merges.
  Exposing tokens changes no count, so it does not move `code-sloc-v1`’s version.
  But a structure record is a function of the file’s bytes, the scanner, *and* the
  lexer, so the structure unit declares `code-sloc-v1` as an input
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
  Bound pending references per file as well as the stack, look-ahead, symbol record,
  signature and doc buffers.
  Retain the source anchor, lexical scope, binding namespace and visibility context
  needed to look up each occurrence.
  The same source entity, kind and spelling can name two different bindings.
  A pending group can count repeated occurrences only when every input to their lookup
  is equivalent. Use the bounded tables for forward references at end of file, then group
  by the resolved evidence.
  When a pending record is omitted at its cap, preserve the truncation outcome and do
  not add it to a retained edge merely because its spelling matches.
  Cap handling reports an outcome for every affected file.

- **Binding and target knowledge.** Bound scope, binding and target-identity tables
  separately from entity payload and tally-deduplication tables.
  Keep completeness for each relevant scope and namespace; after a binding cap, a
  missing name is unknown and cannot trigger outer-scope fallback.
  If a scope itself cannot be retained, a bounded file-level marker covers the affected
  lookups. A shortened name cannot stand in for a complete binding identity.
  Lost recognition context makes the affected binding and target knowledge incomplete
  even if the retained prefix looks well formed.
  A payload cap may omit an entity while its bounded identity remains known.
  If lookup still proves that target uniquely, the graph may use its existing omitted
  target form with a concrete identity; once the identity table or recognition is
  capped, it cannot invent the missing identity.
  Retain these coverage facts with the per-file payload and validate their composition
  with its summary. A tally-only request need not load the binding tables.

- **Exact tallies and limits.** Record caps stop retaining new entities, references, or
  text, while recognition continues with bounded state.
  Output-record and text caps alone yield `truncated` and preserve exact tallies.
  Bound the identity table used for repeated Python assignments and any other
  deduplicated declarations separately from the output record cap.
  Once the identity table fills, retain the exact count for known identities and stop
  admitting new ones. Mark the tally `capped` as a lower bound.
  A later assignment to a known name still counts only once.
  A protective stack or look-ahead cap stops recognition and marks affected tallies
  `capped`, as lower bounds.
  If lexical or nesting context is lost, keep the trusted prefix and record
  `unreliable`. Python resumes at a verified top-level dedent.
  Brace languages resume at a lexer-confirmed top-level declaration boundary.
  Where no such boundary is established, stop structure recognition for that file.
  The lexer and its code and line answers continue normally.

- **Caps at launch.** Record and protective caps are fixed for the scanner version.
  Record the cap outcomes with each file and the deliberate limits in the design
  principles. The deferred Content-axis control will need a request echo, unit identity,
  retained-index refusal, and equivalent Rust, Python and CLI behavior.

- **Output.** Entity records as the [entity model](#entity-model) defines them;
  relations and edges as written; and the additive counts.

- **Registration and dialect.** Scanners register per file type, like the counter’s
  syntax table. The lexer receives the same dialect in code-only and structure runs.
  A file type without a scanner reports structure as unsupported, not as zero symbols.
  Where one file type spans dialects, the scanner takes the dialect from the file’s
  final extension, which the content pass passes beside the file type: `.ts`, `.mts`,
  and `.cts` are TypeScript, where `<T>(x)` is a type assertion.
  `.tsx` is TypeScript with elements.
  `.jsx` is JavaScript with elements.
  Confirm JSX admission for `.js`, `.mjs`, and `.cjs` before registering their
  qualification cells.
  The TypeScript compiler and Oxc’s filename selection already disagree on a JSX-in-JS
  fixture, so neither tool’s extension default can make the product decision.
  Classification, the `languages` view, and the type-rules fingerprint do not change,
  and a cached record already belongs to one path, extension included.

#### Python Scanner Input

The first Python scanner needs source boundaries in addition to the committed lexical
fragments in #269. Test these boundaries against CPython’s tokenizer before freezing the
shared interface (`fdu-og5l`). A counter can classify a physical line as code without
knowing where a Python statement ends or a suite starts.
A scanner that treats those lines as statements would interpret a declaration-looking
string, comment, or continuation as a real declaration.

| Input to the scanner | Required information |
| --- | --- |
| Normal-code tokens | Identifier and keyword spellings, literal and punctuation boundaries, and half-open byte spans in the input. Keep enough operator information to distinguish delimiter nesting, semicolons, decorators, and header colons. A soft keyword is an identifier until its statement context establishes its role. |
| String and comment boundaries | Lexical mode and source span. Keep adjacent literals distinct. For an f-string, distinguish literal text from replacement fields and nested strings. A name inside a replacement field has expression context and cannot start a statement. The scanner can distinguish a first-statement string from a comment without reparsing quote delimiters. |
| Logical lines and suites | Separate physical newlines from statement endings. Continuations through brackets or backslashes do not start a new statement. Report suite entry and exit from Python indentation after a logical line, with explicit end-of-file dedents. A semicolon separates simple statements where Python permits it. |
| Loss of context | Identify the last confirmed boundary. If lexical or protective limits prevent recognizing a boundary, mark the affected structure evidence incomplete. Keep counting through the existing code-only path and use the recovery rules above. |

Token spans refer to original bytes, including LF, CRLF, lone CR, and multi-byte
identifiers. Normalize physical newlines for the CPython oracle and map its coordinates
back to the original bytes.
Preserve offsets across an initial UTF-8 byte-order mark.
Synthetic EOF events have an empty span at EOF. The producer must emit the same events
in source order for a whole input and for every byte split, including inside a
multi-byte character, a newline, a token, or a quoted delimiter.
Temporary token memory is bounded.
When a token spelling exceeds its limit, report that identification is incomplete and
keep its source span if the end is known.
An incomplete prefix cannot serve as a complete name.
The consumer may validate declaration syntax or maintain bounded scopes, while the
shared lexer owns quotes, comments, and logical line boundaries.

Check that `async def` inside a decorated suite has the same context under every split.
Repeat with CRLF and lone CR, an explicit continuation, a multiline bracketed header,
adjacent strings, and declaration-looking text inside a nested f-string.
Use the existing
[recovery cases](../../../../explorations/code-structure/fixtures/bounds/README.md) for
a missing delimiter and a verified return to module scope.
The classifier reports literal and f-string field boundaries in source order.
The shared literal fixture checks the same original delimiter spans against CPython and
the FDU stream. The ordinary string classifier preserves escaped physical newlines and
escaped triple quotes (`fdu-qoav`, `fdu-t2sz`). Normal-code tokens, logical lines, and
suite transitions still need production replay in `fdu-og5l`. Entity recognition and
output comparisons remain in `fdu-7osi`.

#### Language Scanners

The [extraction reference](../../guides/scanner-extraction-reference.md) records the
current observer output and its evidence.
This section specifies the target scope.

| Language | Declarations | Docs | Edges as written | Known hazards |
| --- | --- | --- | --- | --- |
| Python | `def`, `async def`, `class` at statement start; nesting by indentation; decorators attached; class-body and module-level assignments | Docstring: the first statement of a module, class, or function body when it is a string literal | `import`, `from … import` (with relative level) | f-string nesting (PEP 701), line continuations, `match` as a soft keyword, definitions under `if TYPE_CHECKING` |
| TypeScript, JavaScript, TSX, JSX | `function`, `class`, `interface`, `type … =`, `enum`, `namespace`, `module`; class members; `const`/`let` bound to an arrow function or function expression; `export` and `export default` forms | The `/** … */` block immediately before a declaration | `import … from`, `export … from`, `import()`, `require()` | JSX text and attributes, generic `<` against comparison, template literal nesting, overload signatures, decorators; dialect by extension |
| Rust | `fn`, `struct`, `enum`, `union`, `trait`, `impl` (with trait and self type), `mod`, `type`, `const`, `static`, `macro_rules!`; nesting by braces | `///`, `//!`, `/** */`, and `#[doc = …]` | `use` trees, `mod name;`, `extern crate` | Items generated by macros, `r#` identifiers, `where` clauses, closures |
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

Structure is a fourth unit.
The streaming backend has a **declared input** because its records consume
`code-sloc-v1`’s lexer.
Other backend candidates must identify the inputs they actually use and preserve the
same source capture for composed records.
The rule, stated once here and referred to everywhere else in this plan: **a unit’s
identity covers every analyzer its records are computed from, so each declared input’s
identity, version, and options join the dependent unit’s identity.** A lexer-derived
producer declares `code-sloc-v1`. A whole-source parser declares its parser, dialect,
projection and effective options.
Shared file verification alone adds no dependency on the line counter’s lexical state.
The entity-metric unit ([below](#entity-tallies-and-entity-metrics)) declares structure
and every analyzer whose output it consumes, so lifting a relevant structure cap misses
the dependent set too.
The rule qualifies a sentence in the principles, “The analyzers are independent”: a
metric’s value for a file depends only on the file and its own analyzer *and that
analyzer’s declared inputs*, still never on which other analyzers a request ran.
The principles require the amendment before the change, so layer 4 amends that sentence
in the
[design principles](../../architecture/fdu-design-principles.md#one-scan-many-views)
first and then states the rule in the engine architecture where it registers the unit.

Normalize a structure request to the units the qualified backend requires.
A backend using the line counter’s lexical state can obtain code results from the same
pass. A parser reading verified source needs the shared lines record for sidecar
composition and can share the read with code when both are requested.
Requesting `code` by itself leaves structure alone.
A dependent record also carries a digest of the specific input record it used.
Composition checks the digest as well as identity and fingerprint, so independently
saved records for two contents with the same filesystem fingerprint cannot be joined by
ordinal.

What this guarantees:

- **No eviction across units.** A code run leaves the structure set intact.
  A structure run can populate missing code records without evicting existing units.
  After a structure run, a code request reuses its records.
  An existing code record alone cannot satisfy a later structure request.
  Layer 2 measured it on its own checkout of this repository (4,990 files):
  `--analyze=code`, then `words`, `code`, and `words` opened 4,818, 4,818, 0, and 0
  files, two full reads, one per unit, where the one-set sidecar opened 4,818 on every
  run.
- **Version changes reach exactly the units they affect.** A `code-structure-v1` version
  bump misses the structure set and units that consume it.
  A `code-sloc-v1` bump misses code and the structure records that consume its lexer.
  A lines change misses every set composed onto the lines record.
- **Idempotent output.** Records are deterministic functions of the file’s bytes and the
  versions in their unit’s identity; restore rebuilds roll-ups in a fixed order; the
  same files give the same bytes out, cached or cold.
  The path-independence test’s `units` phase, which layer 2 added, is extended to
  structure, and a cached-against-cold differential runs on every corpus.
- **Bounded storage.** The structure set has its own bound beside the others’, set from
  the record size per source megabyte that layer 4 measures.
  A set over its bound is not written, and the report says the cache was skipped.
- **Storage and serving.** Store the fixed-size outcomes and tallies apart from the
  variable entity and reference payload, under one structure identity.
  A tally-only request loads only the first.
  A one-shot entity view loads the payload before serving the report.
  A retained `Index` opened with structure holds both in its snapshot, and reporting
  reads that snapshot without cache I/O. Validate the record digest when composing the
  two. Invalid or absent payload is a miss for a request that needs it and does not turn
  an otherwise valid tally into an empty record.
- **Write cost.** Each file is written whole as the engine’s
  [atomic write rule](../../architecture/fdu-design-principles.md#write-every-file-whole)
  requires. Layer 4 measures bytes per source megabyte, total retained index memory, warm
  loads and one-file rewrites on CPython’s `Lib/` before fixing provisional caps.
  Layer 8 checks the total and shard decision on Mathlib.
  If whole-file rewrites miss the registered budget, choose a stable parent-directory
  shard with an atomic generation marker and verify fallback from mixed generations.
  Until then, the `.ilean` spike estimates Lean reference volume without requiring a
  Lean scanner.
- **Tallies held apart.** Store structure roll-ups in a registry-indexed side table
  allocated only on a structure request.
  Directory and per-file structures on the unrequested path gain no pointer or named
  field for structure.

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
| TypeScript, JavaScript | `tsconfig.json`, `tsconfig.*.json`, `jsconfig.json`, `package.json` | `compilerOptions.baseUrl`, `compilerOptions.paths`, `extends`, workspace package `name` |
| Rust | `Cargo.toml` | Package identity, workspace membership, library name and source path, binary paths, and bounded dependency keys described below |
| Lean | `lakefile.toml`, `lakefile.lean` | Each library’s `srcDir` and `roots` from `lakefile.toml`; from `lakefile.lean`, only the package root |

Each extractor reads only the named keys, under a bound, for its registered file names
and patterns. A `tsconfig.json` is JSON with comments and trailing commas, which the
counter’s JavaScript lexing already reads, and the TOML keys are read by a bounded
reader of the named tables and keys, as `manifest_toml` reads the type-rules manifest
without a TOML dependency.
An `extends` chain follows retained records up to eight levels and stops at an
unregistered target or a cycle; one that leaves the tree, such as a shared configuration
in a dependency outside the scan, is named in a note on the graph section.
A `lakefile.lean` contributes its package root without execution and is also scanned as
Lean source when admitted.
A configuration-only file has an extraction outcome for the link pass and retains its
ordinary content coverage.
The extractor distinguishes complete absence of a supported key from an unread, capped,
malformed or unsupported relevant mapping.
Only complete absence permits the documented default; a capped `paths` table or
incomplete `extends` chain must not silently become an empty configuration.
A workspace package name is unique only after the relevant inventory and package-name
records have been checked completely; a duplicate search over partial records cannot
prove uniqueness.

Resolution, per language:

- **Python:** relative imports by package directory; absolute imports from the source
  roots above, or else from the nearest directories holding the top-level package, found
  from `__init__.py` files.
  Within one source root, CPython’s source-file finder prefers the regular package
  `name/__init__.py` to the sibling module `name.py`. A directory that has neither can
  supply a namespace portion.
  A file module cannot supply submodules even when a directory of the same name exists.
  A name whose top-level component is outside the admitted inventory is `external`. A
  missing child of a known package is `unresolved`. Keep a graph stub target separate
  from a runtime target.
  For example, `from . import _native` in fdu’s package has no admitted source module,
  but its written submodule candidate has a tracked stub at `_native.pyi`.
  `from package.module import member` supplies an explicit module target and says
  nothing about where the runtime member comes from.
  Search across several source roots, stub-only package chains, bytecode and compiled
  extension precedence need separate qualifications.
- **TypeScript and JavaScript:** relative specifiers with the standard extension and
  index rules, then `paths` and `baseUrl`; a bare specifier neither maps is `external`.
- **Rust:** resolve `mod name;` to `name.rs` or `name/mod.rs`. Resolve `use crate::…`
  against the module tree of the source’s library or binary target.
  Resolve a source-visible dependency name through the importing package’s own
  dependency map.
- **Lean:** module names to files under the source directories, `.lean` by default.

**Rust dependency names.** A Cargo package name identifies a package.
An ordinary dependency uses `[lib] name` when present, or the package name with hyphens
converted to underscores.
A dependency specified with `package = "…"` uses its manifest key with the same
normalization, even if the key and package name have the same spelling.
Check for an admitted Rust-linkable library target at `[lib] path` or `src/lib.rs`. A
binary entry point establishes its own local `crate::` tree.

The first supported map covers unconditional `[dependencies]` entries with a local
`path`, including an explicit `package` rename.
It also covers `workspace = true` when the importing package has a verified workspace
and the corresponding `[workspace.dependencies]` entry supplies an admitted local path.
Resolve an inherited path relative to the workspace manifest.
Check the target package identity and library root against admitted records.
For example, `ui-kit = { package = "design-system", path = "../design" }` makes
`use ui_kit::…` depend on the library of `design-system` in `../design`. Other packages
of the same name in the scan cannot satisfy that lookup.

Retain the keys needed to establish these facts.
They include `[package] name`, `workspace` and `autolib`, `[lib] name`, `path`,
`crate-type` and `proc-macro`, the supported `[[bin]]` paths, workspace membership and
dependency keys, and each dependency’s `package`, `path`, `workspace` and `optional`
fields. A library with only foreign-linkable outputs such as `cdylib` or `staticlib`
cannot supply a Rust import.
Procedural macro dependency semantics require their own qualification.
Scope the map to the importing target.
If inherited settings, conditional dependencies, source overrides, or lexical bindings
can change the target and the available evidence cannot settle them, report
`incomplete_input`. Classify a dependency as `external` only when its origin and the
complete supported lookup establish that it lies outside the inventory.
Cargo and build scripts are unnecessary for the product lookup.
Use Cargo’s native metadata to check the fixture targets.

These rules apply only with complete evidence for the relevant search inside the
requested root and scope.
Reuse the inventory’s present, absent and unknown distinction
([engine architecture](../../architecture/fdu-engine-architecture.md#every-answer-is-bounded-and-honest));
unknown inventory is not proof that a module is external.
Each lookup checks inventory and control coverage, required configuration, binding
coverage, and target-identity coverage along every search branch that could change its
answer. An unrelated unreadable subtree need not invalidate a lookup whose complete
search excludes it. A known target cannot establish uniqueness if another applicable
branch remains unknown.

| Claim | Required evidence |
| --- | --- |
| `resolved` | One target identity and complete relevant lookup, including competing bindings, candidate files and configuration. The target payload may be omitted if its concrete identity is retained. |
| `ambiguous` with `candidates` | Complete relevant search with more than one distinct matching target; the count is exact. |
| `unresolved` | Complete relevant lookup proves no modeled target, or proves a nearest non-entity binding. The reason distinguishes absence from `non_entity_binding`. |
| `external` | Complete supported mapping and inventory search establish that the import is outside the root; no unread, refused or unexamined relevant boundary remains. |
| `incomplete_input` | Required input knowledge is partial or unsupported; no negative, unique-target or exact-candidate claim is justified. |
| `budget_exhausted` | The link pass stopped before finishing the required visits or candidate work within its separate work bound. |

An `incomplete_input` edge carries an explicit reason naming the affected input:
`inventory_coverage`, `control_coverage`, `configuration_coverage`, `binding_coverage`,
`target_coverage`, or `unsupported_binding`. Bound reason details without dropping the
fact of incompleteness.
An unreadable package directory, a refused configuration or a protective scanner cap is
an input reason, even if the linker has ample work budget left.
If both incomplete inputs and exhausted link work affect an edge, preserve both causes;
`budget_exhausted` must not erase an already known input reason.
Layers 9 and 10 finalize the reason fields and their wire validation before shipping
these draft outcomes; this plan does not extend the prototype export schema.

Each edge records its resolution and `via: syntax`. Nothing from the link pass is
cached; it is a pure function of current retained inventory, controls and per-file
records, configuration and coverage included, so a changed `tsconfig.json` or changed
coverage changes the answer exactly as a changed source file does.
The report stays a pure reader
([Views Are Readers](../../architecture/fdu-design-principles.md#views-are-readers)). It
resolves edges from kept sources and obeys the [link work bound](#bounds-and-defaults).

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

**Metadata graph view.** Without structure, it still has something to show: the
directory and file nodes, with containment and the [node bound](#bounds-and-defaults),
which is the heaviest-first treemap a client such as Metabrowser’s asks for.
So the graph has a metadata meaning, and by the principles’ rule
([cost flows one way](../../architecture/fdu-design-principles.md#one-scan-many-views))
naming it never turns a metadata report into a read of every file.
Entity nodes and edges appear when the request’s analysis includes structure
(`--analyze=graph`); without it the section has directory and file nodes only, no edges,
and a note naming `--analyze=graph`, as a view `full` omitted for lack of analysis is
named. The `symbols` and `imports` presets show nothing without structure, so they imply
it, as `code` implies the code analyzer.

For `fdu --analyze=code,graph --view graph --size apparent --format json` over a small
TypeScript project, the section reads as below.
The envelope is elided, the directory and file nodes show only some of their tree-row
fields. The sample shows an excerpt of the `all` population.
Actual row metrics also carry the `unignored` population where it applies and all
requested keys.

```json
{
  "view": "graph",
  "limits": {"nodes": 4000, "edges": 4000, "depth": null, "min_share": null,
             "breadth": null, "entity_depth": null},
  "kinds": ["dir", "file", "symlink", "other", "namespace", "class", "interface", "trait", "struct",
            "enum", "union", "type_alias", "impl", "function", "method",
            "constructor", "field", "variant", "constant", "variable", "theorem",
            "axiom", "macro"],
  "edge_kinds": ["imports", "extends", "implements", "uses_type"],
  "nodes": [
    {"id": 0, "parent": null, "kind": "dir", "name": ".", "path": "",
     "bytes": 2652, "complete": true,
     "metrics": {"all": {"code_lines": 75, "entities": 5, "entities_interface": 1,
                 "entities_class": 1, "entities_method": 2, "entities_function": 1}}},
    {"id": 1, "parent": 0, "kind": "dir", "name": "src", "path": "src",
     "bytes": 2652, "complete": true,
     "metrics": {"all": {"code_lines": 75, "entities": 5, "entities_interface": 1,
                 "entities_class": 1, "entities_method": 2, "entities_function": 1}}},
    {"id": 2, "parent": 1, "kind": "file", "name": "shapes.ts", "path": "src/shapes.ts",
     "bytes": 2140, "classification": {"file_type": "typescript", "family": "code"},
     "metrics": {"all": {"code_lines": 61, "entities": 4, "entities_interface": 1,
                 "entities_class": 1, "entities_method": 2}}},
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
     "metrics": {"all": {"code_lines": 14, "entities": 1, "entities_function": 1}}},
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
     "resolution": "resolved", "via": "syntax", "count": 1}
  ],
  "omitted": {"nodes": 0, "edges": 0}
}
```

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
  line for entities. `key` identifies the same node across answers.
  Layer 9 freezes its grammar, including Q9’s portable paths, root identity, punctuation
  escaping, and same-name disambiguators.
  The sample keys illustrate that contract.
  The fixtures and corpus checks reject duplicate keys before this wire field ships.
- **Edges have one shape too.** `from`, `kind`, `text`, `resolution`, `via`, and `count`
  are always present; `to` is present when the target is a node in this section;
  `candidates` is the exact count from a complete ambiguous lookup; and
  `target_omitted: true` marks a uniquely established target whose payload a bound or
  the selection left out.
  A resolved omitted target requires a concrete `target_key` and keeps `target_ancestor`
  when a kept ancestor exists.
  The key identifies the omitted node; the ancestor id is a presentation anchor.
  Unknown target identity is `incomplete_input`, never a resolved edge with a fabricated
  key. The bulk export likewise requires its concrete target key in `to` even when
  `target_omitted` is true.
  Rejected container nodes do not gain edges solely because they are kept for their
  descendants. `text` is the target as written.
  `resolution` is `resolved`, `ambiguous`, `external`, `unresolved`, `incomplete_input`,
  or `budget_exhausted`, with the input reasons defined by the [link pass](#link-pass);
  the selection takes a set of them, so they need no order.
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
  with an edge count by kind and resolution on standard output; the edges themselves are
  in the machine formats.
  `--format paths` and `--format long` have no rendering for entities and refuse the
  graph by name.

#### Coverage and Accuracy

File outcomes, resolution knowledge and measured accuracy answer separate questions:

- **What happened to each file** is per-unit content coverage.
  An `analyzed` file has reliable tallies and complete retained records within the
  requested scope. `unsupported` means its type has no scanner.
  `truncated` preserves exact tallies with shortened text or omitted entity/reference
  records. `capped` means protective limits left lower-bound tallies.
  `unreliable` reports lost nesting context and counts only the trusted prefix and any
  safely recovered records.
  Readers can distinguish a measured zero from an unmeasured file.
  Directory coverage sums known file outcomes; unknown files below an unreadable
  directory remain unknown in inventory coverage, not zero unread files.

- **Resolution knowledge** records completeness for the inventory, controls,
  configuration, scopes and target tables a lookup needs.
  Exact entity tallies do not prove complete binding or target tables: a file may count
  a declaration whose identity was not retained.
  Conversely, shortened doc text need not make lookup incomplete if all required
  identities and bindings remain known.
  Preserve these distinctions through cold scans, retained records and warm replay.
  Report input incompleteness separately from link-work exhaustion and from the graph’s
  display omissions; each affected edge keeps the applicable reason.

- **Measured accuracy** is per effective analyzer identity, language, and facet
  (`entities`, `in_file_edges`, `imports`, and `cross_file_edges`). The analyzer’s
  `accuracy` entries are `at_target`, `below_target`, or `unmeasured`. Generate them
  from committed strict oracle results and fail `make check` on drift.
  Use the registry that determines the
  [unit identity](#cache-one-record-set-per-analyzer-unit) to record the scanner and
  every declared analyzer input, including transitive inputs, with their effective
  versions and options.
  Record the dialects the cell covers, the source-to-entity or edge mapping contract,
  the resolver for facets that use it, and the limits that can change the measured
  result. Evidence from a TSX-only run cannot grade a TypeScript cell or stand in for a
  cell covering both dialects.
  The language/facet label rolls up separately registered dialect cells; it can report a
  measured failure in TSX while the TypeScript cell remains unmeasured.
  The evidence producer records these values from the run.
  The label generator compares them with the current effective values for that cell.

  Register the applicable language, dialect, facet and kind cells, their required
  measures and thresholds before measuring a corpus.
  Entity applicability follows the [entity model](#entity-model); edge applicability
  follows the supported relationship kinds for each language and facet.
  Record an explicit reason for an inapplicable cell, and pin the corpus aggregation and
  sampling plan before the run.
  An applicable kind with no corpus examples remains required; an empty measurement
  cannot remove it from the denominator or turn it into an inapplicable kind.
  Unsupported oracle coverage leaves the required cell `unmeasured`.

  Grade each required measure independently under the
  [tier 3 sample rule](#tier-3-external-corpora).
  A cell is `below_target` if a required comparison has a known discrepancy or
  explicitly incomplete scanner coverage, even when another measure is missing or
  sparse. A cell reaches `at_target` only with complete scope and exact agreement on
  every adequately sampled measure.
  If required comparison coverage is unavailable, report `unmeasured` unless a known
  failure already decides the result.
  Keep the kind and dialect detail in the committed evidence and accuracy report; the
  public shape remains one label per language and facet.

  Reuse a measured label only when the full identity matches and the strict oracle
  evidence qualifies. A missing identity component, changed lexer option or version, or
  other mismatch leaves the cell `unmeasured`, even if the scanner’s version stayed the
  same. Comparison uses the effective option values and treats the declared inputs as a
  set keyed by analyzer identity.
  Presentation settings that cannot change the measured entities or relations do not
  enter the identity. This lets unrelated report changes preserve evidence while a lexer
  change invalidates it alongside cached structure records.

  For TypeScript once its scanner is graded at target, the entry would read:

  ```json
  {"id": "code-structure-v1", "version": 1,
   "inputs": [{"id": "code-sloc-v1", "version": 4}],
   "accuracy": {"typescript": {"entities": "at_target", "in_file_edges": "at_target",
                               "imports": "at_target",
                               "cross_file_edges": "unmeasured"}}}
  ```

  Cross-file relationship edges stay `unmeasured` for every language but Lean until a
  resolved oracle exists (`fdu-q4hv`), and the label says exactly that rather than
  assigning one accuracy label to the whole language.

Roll up the fixed required cells after the identity check:

| Required cells for a language and facet | Facet label |
| --- | --- |
| At least one cell with a matching effective identity is `below_target` | `below_target`, including when other required cells are unmeasured |
| A nonempty set, with every required cell `at_target` | `at_target` |
| Missing cells, zero or insufficient samples, unsupported oracle coverage, or an empty required set, without a measured failure | `unmeasured` |

Qualified functions cannot qualify an unmeasured namespace, axiom or macro cell, and
evidence for one dialect cannot qualify another.

#### Bounds and Defaults

The graph uses the same best-first node budget as the tree under
[Q16](plan-2026-11-30-fdu-query-semantics-paging-observation.md), tracked in `fdu-g27f`.
Share its request field, flag, canonical-name byte tie rule, omission reason, and
remainder accounting.
A metadata graph adds stable keys and a parent reference to the budgeted entry tree.
An analyzed graph adds entity nodes and relationship edges.
Layer 9 depends on the shared budget and admission behavior.

- **Node budget.** Use 4,000 as the graph’s starting default for the shared node budget.
  Graph admission inherits the same best-first rule as tree.
  Reverse affects sibling output order only.
  Entity sizes use their byte span.
  Graph text has an independent budget for returned signature and doc text per node.
  Measure the default structure ranking on a working checkout with build and dependency
  outputs before choosing it in layer 9.

- **Edge budget.** Start with 4,000, kept-source edges, resolved before unresolved and
  then highest count with stable ties.
  Keep a separate remainder for excluded edges.
  The view confirms the defaults on tier 3 corpora and on the working checkout.

- **Other bounds.** `--limit` keeps its row meaning and does not set graph budgets.
  Depth, breadth, and minimum share bound the entry tree as usual.
  Entity depth independently limits nesting below the file.
  Unbounded fixture comparisons lift both graph budgets and entity depth.

- **Exact remainders.** Retained nodes carry shared tree omissions and graph entity
  remainders. A resolved edge with an omitted target requires the target’s concrete
  stable key and keeps the nearest kept ancestor id where one exists.
  The section counts known omitted nodes and edges; it does not turn unknown target
  identities or undiscovered files into exact omission counts.

- **Link work.** Resolve only edges of kept sources, within each requested root.
  The import closure follows direct and transitive edges independently of the visible
  subtree and can be larger than the graph.
  Layer 10 specifies its visit bound, re-export and glob behavior, and a separate
  `budget_exhausted` outcome for edges it could not reach.
  Measure the work on Mathlib and TypeScript before setting defaults.
  `--edges none` skips the link pass.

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

**Metabrowser** consumes fdu through an opened root.
Its
[provider plan](https://github.com/jlevy/metabrowser/blob/main/docs/project/specs/active/plan-2026-08-23-inventory-provider-refactor-and-fdu-adoption.md)
sets the inventory ownership boundary.
The initial structure release serves the command line and Python through their existing
report paths. A follow-on design for `fdu-77wc` can evaluate live content retention,
re-analysis and paging once the common graph section and stable keys have shipped.
The metadata treemap can use the shared Q16 node budget without waiting for content
serving.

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
| The view | View | `--view graph` |  | `ViewSpec::Graph` and the list-shaped `symbols` and `imports` sections ([views](#views-and-export)) |
| Metrics | Content | `--analyze` | the units the request names | `graph` implies nothing, since it has a metadata meaning; entities and edges need `--analyze=graph`. `symbols` and `imports` imply `structure`, as `code` implies the code analyzer |
| Subtrees | Selection | `--include`, `--exclude` | everything | Which subtrees’ nodes are returned. A selection over the scanned root, never a scope: files outside it are still scanned, so an edge leaving the selection resolves and is marked `target_omitted` |
| Node kinds | Selection | `--entity-kind class,function` | every kind | Entity admission filters content tallies and graph nodes. Entry admission remains `--kind file,dir,symlink,other`. Keep rejected ancestors needed for containment as `admitted: false`. |
| Edge kinds | Selection, new | `--edges imports,uses_type`, or `--edges none` | every kind | Which relationships are returned |
| Resolutions | Selection, new | `--resolution resolved,ambiguous` | all labels | Which resolutions a returned edge may have |
| Entity depth | Selection, new | `--entity-depth 1` | unbounded | Nesting below the file: 0 is no entities, 1 top-level entities, 2 adds their members |
| Bounds | Selection | shared node budget, edge budget, `--depth`, `--min-share`, `--breadth` | 4,000 nodes and 4,000 edges | [Bounds and defaults](#bounds-and-defaults) |
| Order | Selection | `--sort`, `--reverse` | size | `--sort` decides which nodes survive the node bound and the sibling order; `--reverse` reverses only the sibling order ([bounds](#bounds-and-defaults)) |

Use
[Q1’s admission and projection split](plan-2026-11-30-fdu-query-semantics-paging-observation.md).
Entity kind is a separate content admission field on the request.
An entity follows its file’s counted population under entry admission, including files
counted through a selected directory.
Edges, resolution, and entity depth shape the graph projection only.
Every surface refuses entity admission by name when the normalized request has no
structure unit. Implied structure from a view counts toward that requirement.
An opened root or retained index without structure refuses that admission even when a
request names it. Q1 entry filters and U2 file types remain common across views.
Field projection belongs to `fdu-1blp`.

**One query, one answer.** Under `--entity-kind class`, the matching row population
counts only admitted classes.
With both graph budgets and entity depth lifted, admitted nodes reconcile to the
matching per-kind tally on reliable records.
A truncated record can have an exact tally larger than its retained nodes.
Containers kept solely for admitted descendants do not contribute to the tally.

**Pay only for what is asked.** Each layer runs only when a request needs it, as fdu’s
other analyses do:

| Request | Work done |
| --- | --- |
| No `structure` in the analysis, whatever the view, `--view graph` included | None. Scanners do not run, the empty sink is used, and the structure record set stays unloaded; a graph holds directory and file nodes from the index alone. |
| `--analyze=graph` with a list or tree view | Scanners on changed files only. Load outcomes and tallies from warm records, without the entity payload. |
| `--view symbols`, or a structure graph with `--edges none` | The above, plus entity records retained in the snapshot and assembled into nodes, without a link pass. |
| A structure graph with any edge kind (its default), or `--view imports` | The above, plus the link pass over the kept nodes’ edges. |
| An entity metric from a later analyzer, such as complexity | The entity-metric unit’s record set, beside structure’s. |

**Presets.** `--view=full` selects summary views.
Request enumerations such as `files`, `graph`, `symbols`, and `imports` by name.
`--analyze=all` stays fixed to lines, code and words.
`--analyze=metrics` is an alias for the same normalized request and default views.
`--analyze=graph` selects the structure unit and defaults to a bounded graph view once
that view ships. An explicit view chooses the projection.
The request echo names the normalized analyzer units.
See [Reports and Extraction](#reports-and-extraction) for staged defaults.

#### Entity Tallies and Entity Metrics

**Tallies on every row.** Extend the layer 3 `metrics` population objects (`all`,
`unignored`) with additive `entities`, one `entities_<kind>` for every registered kind,
`entities_types`, `entities_callables`, `entities_documented`, and `doc_lines`. Expose
the requested keys on each file and directory row.
A measured count with no matches is zero.
A population with no structure measurement uses null.
Coverage carries lower bounds and omitted records separately.
`entities_documented` counts all admitted entities with attached documentation in that
population, with `entities` as its denominator.
`doc_lines` counts attached documentation and can overlap `code_lines` in Python and
`comment_lines` in Rust.

Layer 4 leaves the list and tree text layouts in the
[output design](../../architecture/fdu-output-design.md) intact.
These rows carry structure in machine output and expose it to the existing sort path.
Grouped text adds `entities`, types, callables and documented counts on one continuation
line after its code and text measures.
Exercise these summary reports with an explicit view until the graph preset and its
default ship together.
See [Reports and Extraction](#reports-and-extraction).

**Metrics on entities.** An entity node carries a flat `metrics` object.
Structure owns `lines`, its inclusive span.
Entity metrics from later analyzers appear beside it without adding a population wrapper
to entity nodes. The slot is designed for more, each registered as an **entity metric**
beside `METRICS`:

| Registry field | Meaning |
| --- | --- |
| `name` | The key, such as `cyclomatic` |
| `owner` | The requestable unit. Entity metrics share one, `entitymetrics`, with one analysis bit and one record set. Widen the persisted `AnalysisSet` in the content API transition below layer 4 to leave room for future units |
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
- **`symbols` section** lists admitted entity rows.
  Each row carries `path`, entity `key`, a nullable `parent_key`, `name`, `kind`, and
  the line range. `parent_key` can refer to an omitted entity.
  The graph’s parent-id invariant applies only to graph sections.
- **`imports` section** lists file import rows with a source path, the import text,
  resolution, and the target path when resolved.
  Sort and limit the rows through the report model.
  The section never requires graph node positions.
- **Row metrics** (`fdu-ew7q`, with `fdu-kxnb` and `fdu-a51g`): list and tree rows carry
  every requested metric, entity tallies included, so `--analyze=code,graph --view tree`
  sizes and colors a treemap by code lines, classes, functions, or documentation
  coverage.
- **Bulk graph export** (`fdu-ijee`) streams file-linked graph records for batch tools.
  See [Bulk Graph Format](#bulk-graph-format).
- **Compact export** (`fdu-1blp`): a field projection for every report and a columnar
  serialization of the same answer, the graph’s nodes and edges as columns with an
  intern table for strings, entities and their edges in per-file chunks so a consumer
  replaces one file’s chunk when one file changes.
- **Adapters** (`fdu-gjdc`): CodeCharta, flat `id`/`parent`, and node-link JSON, as
  small converters over the export unless a plan review decides one is a format.

#### Row Metrics (Layer 3)

The decisions `fdu-ew7q` builds on, recorded before its code:

- **Schema.** Use `fdu.report/14`. Release 0.7.0 emits `fdu.report/13`. Layer 3 adds
  `classification` to every tree node, including metadata-only reports.
  The existing tree request therefore returns a changed row shape outside a documented
  extension point. The same draft identifier can carry additional changes until its first
  release.
  [Version rubric](../../guides/release-process.md#machine-output-schema-versions)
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
- **Measurement coverage.** An analyzed measure carries `coverage` by enabled analyzer
  unit. Each unit records `measured_files`, `missing_records`, and its sparse outcome
  counts. This applies to both populations, type shares, and the exact type remainder.
  Partial sums and pooled word estimates describe their measured subset.
  Metadata-only type mixtures omit the coverage map.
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
  The new types (`RowMeasures`, `RowMetrics`, `Measure`, `MeasureCoverage`,
  `RowEstimates`, `Estimate`, `TypeMix`, `TypeShare`, `TypeOthers`) are
  `#[non_exhaustive]` and built only by the engine, since layer 4 adds entity tallies to
  them. `MetricDef` gains `rollup` and becomes non-exhaustive.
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
  [row metric question 13](#row-metric-questions) asks whether text should show them.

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
  [tallies](#entity-tallies-and-entity-metrics), including `doc_lines`; an entity-metric
  registry holding `lines`; the structure record type; configuration records; the link
  pass; `ViewSpec::Graph` with the `Symbols` and `Imports` presets; Selection’s entity
  kinds beside its entry kinds, and its edge kinds, resolutions, and entity depth; and
  the graph section of the report; per-row `structure` coverage and the analyzer entry’s
  `inputs` and `accuracy` ([coverage and accuracy](#coverage-and-accuracy)). The report
  compatibility decision for each released shape follows the
  [version rubric](../../guides/release-process.md#machine-output-schema-versions).
- **Command line.** Retain `--analyze=all` for lines, code and words.
  Add `--analyze=metrics` as an alias for the same normalized request and default views.
  `--analyze=graph` selects structure, which `symbols` and `imports` also imply.
  A bare `--view=graph` uses the metadata index.
  Selection gains `--entity-kind`, `--edges`, `--resolution`, and `--entity-depth`. The
  full-scope artifact requires an explicit export request.
- **Python:** the same `Query`, `Selection`, and `View` values with the new members;
  graph sections constructed from the same answer, with no pages; the tallies on rows;
  and `ContentUnit.STRUCTURE`.

**Public Rust types.** Before layer 4, in the release that takes the layer 2 and 3 API
changes, take the content-side non-exhaustive transition once.
Review `CoverageReason`, `FileAnalysis`, `MetricTally`, `AnalyzerTally`,
`ContentRollUp`, `ContentProvenance`, `AnalyzerProvenance`, `AnalysisRequest`, `Basis`,
`RequestSpec`, `ReadSpec`, `MetricRow`, and `ReportMetricValues` against
[the surface architecture](../../architecture/fdu-surface-architecture.md).
Keep `CodeAccumulator` concrete while making its sink-hosting machine private.
Replace extensible analyzer tuples with named entries.
Hold coverage and tallies by registry position, so a new unit or entity kind adds no
named Rust field.
New kinds, resolutions, graph and structure records and accuracy labels
start non-exhaustive.
Define their wire labels once in the engine and expose their vocabulary to Python
through `contract()`.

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
| 3 | Every requested metric on every row (#247) | `fdu-ew7q` |
| 4 | Private producer integration, structure unit, tallies and Python implementation | `fdu-7osi`, `fdu-anxf`, `fdu-kxnb`, `fdu-a51g` |
| 5 | Accuracy harness and speed budget | `fdu-mxr2` |
| 6 | JavaScript and TypeScript scanner | `fdu-2bdl` |
| 7 | Rust scanner | `fdu-tloq` |
| 8 | Lean scanner | `fdu-labw` |
| 9 | The `graph` view and the `symbols` preset | `fdu-1a5s` |
| 10 | Configuration records, cross-file link pass, and the `imports` preset | `fdu-qkpq` |
| 11 | Compact export and adapters | `fdu-1blp`, `fdu-gjdc` |

Record the design disposition for the public scanner contract in a small change that
closes `fdu-zhcm`. The independent qualification work can proceed through private
integration checkpoints before that disposition.
The first checkpoint (`fdu-anxf`) retains one Python declaration producer’s records
after the same metadata version and classification checks the content index already
uses. Exercise it with the verified-source helper on classes and synchronous and
asynchronous function declarations.
A failed or stale reply cannot supply a retained graph result, and replacing a producer
result cannot double its counts.
The public request additionally requires qualified backend, storage, coverage and
delivery behavior. The first structure release includes only facets whose production
implementation passes the exactness gates in this plan.
The SCIP and `.ilean` spikes (`fdu-q4hv`, `fdu-3nno`) and Metabrowser’s path
(`fdu-77wc`) sit outside the stack, and entity metrics (`fdu-twc0`) come after it.

### Release Qualification and Review

The batch path already exports the retained metadata inventory and explicitly selected
Python declarations through Rust, the command line, and Python.
The release gate covers only supported work, with a separate receipt for each language,
projection, and surface.
A prepared capture enables stable file joins even when an applicable source lacks a
complete result. The general graph report and live Metabrowser serving have their own
bounds and maturity requirements.
[Implemented graph path](../../guides/graph-extraction.md)

| Work | Evidence Still Required | Tracking |
| --- | --- | --- |
| Supported language facts | Record admission and complete original-byte fields against pinned references for every enabled facet. Keep zero records, refusals and unavailable comparisons distinct. | `fdu-l22g`, `fdu-b1k1` |
| Python batch extraction | Qualify installed compiler selection and typed encoding refusals on the registered originals. Check source identity, ordered facts, and identical coverage in both encodings. | `fdu-scty`, `fdu-61lj` |
| Other language producers | Finish JavaScript and TypeScript declaration and relationship contracts, and Rust and Lean source-declared coverage. Give each unresolved parser behavior a reproduction and owner. | `fdu-4uhi`, `fdu-cmer`, `fdu-qqfp`, `fdu-p62m` |
| Production graph and consumers | Reconcile files, entities, and edges across surfaces and revisions, measure bounded report output, and verify Metabrowser’s opened-root contract. | `fdu-23kl`, `fdu-1a5s`, `fdu-g27f`, `fdu-77wc` |
| Reviews and performance | Review the assembled writer path, record exact comparison and finding dispositions, and run controlled equal-work benchmarks and the ordinary-request guard. | `fdu-qxkw`, `fdu-fsan`, `fdu-rf5d`, `fdu-o1vs` |

Read the [acceptance evidence](../../reports/report-2026-12-05-scanner-acceptance.md)
and the [QA runbook](../../guides/scanner-qa-runbook.md) before promoting a producer.
The [guided stack](https://github.com/jlevy/fdu/pull/365) locates implementation and
review artifacts. GitHub readiness opens review.
Merge readiness also requires the applicable review passes, tracked finding
dispositions, and exact checks.

### Delivery Map

The rows identify the work that can proceed independently and the dependencies that must
be satisfied before building the next layer.
The layer checklist below defines implementation tests.
The semantic work is tracked under `fdu-0dc4`, with current status and ownership in its
beads. Follow the [guided review](https://github.com/jlevy/fdu/pull/365) and its
[continuation](https://github.com/jlevy/fdu/pull/463) for review order and evidence.

| Work | PR boundary and status | Tracking |
| --- | --- | --- |
| Foundations | Research, Lean line counts, per-analyzer caching, differential validation, and report rows are implemented in open PRs #229, #239, #241, #244, and #247. Rust API extensibility is in draft #254. Finish the measurements and corpus checks below before making release claims. | `fdu-e1nf`, `fdu-l3eo`, `fdu-mla0`, `fdu-54v2`, `fdu-ew7q`, `fdu-m4ox` |
| Draft graph acceptance | Draft #255 checks that an export can be joined and reconciled internally. The writer has its own delivery item. | `fdu-m0td`, `fdu-ijee` |
| Scanner feasibility evidence | The TypeScript probe has an oxc comparison in #258. Candidate fixture expectations are in #259, #262, #263 and #265. Carry the same expectations into production replay, byte-split and cross-surface tests. | `fdu-s5dg`, `fdu-plbz`, `fdu-7osi` |
| Empty sink and shared lexer events | Draft #269 isolates the private counting machine. Verify the [Python input boundaries](#python-scanner-input) for a producer using those events. Complete the preregistered timing matrix before landing or shipping the shared-lexer refactor. | `fdu-xwit`, `fdu-av9g`, `fdu-og5l`, `fdu-7oxa` |
| Scanner design disposition | Review #267 for deterministic ownership, #268 for lexical shadowing and incomplete target knowledge, and #266 and #270 for accuracy identity and rollups. #254 implements and checks the Rust content API transition. Require the relevant event tests for a producer using the shared lexer, and ordinary-request performance evidence for every backend. | `fdu-zhcm`, `fdu-79bb`, `fdu-88sx`, `fdu-sx04`, `fdu-jx8n`, `fdu-m4ox`, `fdu-xwit` |
| Scanner implementation and measurement | Test private producer retention before freezing the public scanner contract. Define qualification by kind and facet, then qualify the production implementation for Python, JavaScript and TypeScript, Rust, and Lean. Recheck ordinary-request costs as each language lands. | Layers 4–8, `fdu-7osi`, `fdu-anxf`, `fdu-mxr2`, `fdu-g7ua`, `fdu-2bdl`, `fdu-tloq`, `fdu-labw` |
| Native reference and speed evidence | Compare FDU with a pinned frontend on identical source and metrics, first on fixtures and then on corpora. Put each language through the paired performance loop with a code-only control and a comparable frontend baseline. | `fdu-i1ac`, `fdu-fsan`, `fdu-mxr2` |
| Metrics preset acceptance | Keep the released `--analyze=all` preset fixed to lines, code and words. Add `--analyze=metrics` as an equivalent alias and verify ordinary requests before and after explicit graph work. | `fdu-25n3` |
| Graph reports and linking | Land bounded graph reports after the shared Q16 node budget. Define Rust dependency-alias resolution before implementing the linker. Bound import-closure and candidate work separately from the report budget. | Layers 9–10, `fdu-g27f`, `fdu-1a5s`, `fdu-rfl4`, `fdu-qkpq` |
| Batch export | The prepared writer supports draft metadata and explicit Python declaration exports. [CLI delivery #437](https://github.com/jlevy/fdu/pull/437) and [installed corpus QA #451](https://github.com/jlevy/fdu/pull/451) exercise those paths. Cross-file relationship export depends on producer ownership and the link pass. Qualify its references, equal-scope joins, and large-dump behavior. | `fdu-nfox`, `fdu-02p2`, `fdu-knnm`, `fdu-jx8n`, `fdu-ijee` |
| Field projection and adapters | Field projection and the columnar format can proceed once their report and graph tables are ready. Adapters build on those tables and the compact format. | `fdu-1blp`, `fdu-gjdc` |
| Metabrowser and later analysis | Prepare the row totals, classification, type bounds and parity handoff after #247 lands. Metabrowser #1009 provides the downstream conformance reference. Live opened-root graph retention, imported indexes, calls and complexity have separate design or evidence requirements. | `fdu-uyup`, `fdu-77wc`, `fdu-q4hv`, `fdu-3nno`, `fdu-twc0`, [Metabrowser #1009](https://github.com/jlevy/metabrowser/pull/1009) |

The foundation evidence can move in parallel with the design:

- **Lean counting.** Finish the quiet-host code-off comparison and track the edge cases
  for escaped dotted names and raw-string delimiters.
  `fdu-h6c4`, `fdu-f871`, `fdu-6v5d`, `fdu-uqt5`
- **Cache and row overhead.** Measure the final warm cache path and row costs.
  Track administration scaling, the retained cross-history fixture, and coarse timestamp
  handling separately.
  `fdu-2wke`, `fdu-qfer`, `fdu-fxnx`, `fdu-2qck`, `fdu-0rak`
- **Corpus comparison.** Repair the remaining JavaScript lexical-goal cases, then rerun
  the hardened four-corpus gate.
  Keep evidence about file paths distinct from evidence that includes every directory in
  an inventory. `fdu-x189`, `fdu-54v2`, `fdu-c0hf`

Run the paired timing work on a quiet host after builds and other local gates drain.
The scanner approval, graph-export decisions, and corpus and performance evidence use
their own beads even when one pull request carries related changes.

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
  ([Lean differential](#recorded-lean-differential)).

### Phase 2: Structure Scanners

#### Execution Plan (2026-12-11): Cleanup and Language-Extensible 5-Language Extraction

Following the oracle acceptance work
([acceptance evidence](../../reports/report-2026-12-05-scanner-acceptance.md)), backend
selection (`fdu-kako`) is closed in favor of **pure-Rust in-process parsers** behind an
optional `structure` Cargo build feature in `fdu-core` (default-on in `fdu` CLI and
`fdu-py`, zero extra crates for minimal `fdu-core --no-default-features` embedders):

- **Python:** `ruff_python_parser 0.0.23` (`ruff_python_ast`, `ruff_text_size`)
- **JavaScript / JSX / TypeScript / TSX:** `oxc_parser 0.159.0` (`oxc_allocator`,
  `oxc_ast`, `oxc_ast_visit`, `oxc_span`)
- **Rust:** `syn 2.0.119` (`full`, `visit`) + `proc-macro2 1.0.107` (`span-locations`)
- **Lean 4:** in-tree pure-Rust scanner extending `lean_declarations.rs`

All five languages plug into one language-agnostic `StructureExtractor` trait and
`StructureRegistry` in `crates/fdu-core/src/structure/`, emitting the shared entity and
relation vocabulary over `fdu.graph/1` across Rust, CLI (`fdu --extract=graph`), and
Python (`PreparedGraph.write_graph()`). The experimental Python-hardcoded CLI flags
(`--graph-unit=python-declarations`, `--graph-python-worker`, `--graph-python-compiler`,
mandatory limit flags), subprocess IPC, abandoned lexical declaration scanners,
test-only `*_probe.rs` / `source_capture_tests/` modules,
`explorations/code-structure/`, and prototype corpus CI workflows are pruned before
`0.8.0` is cut.

Tracked execution milestones for `0.8.0` (under `fdu-o1vs`):

- [x] **Cleanup and extensible framework (`fdu-evl2`):** prune extraneous prototype
  scaffolding (~96k lines), add the `structure` build feature with vetted pure-Rust
  parser crates, define `StructureExtractor` / `StructureRegistry` / unified
  `EntityKind` & `RelationKind`, and expose the language-agnostic `fdu.graph/1` writer
  across `fdu-core`, CLI (`--extract=graph`), and `fdu-py` (`write_graph`).
- [x] **Python extractor (`fdu-ddzz`, depends on `fdu-evl2`):** implement
  `structure_python.rs` via `ruff_python_parser` (classes, functions, methods,
  constructors, type aliases, constants, imports, base-class inheritance).
- [x] **JS / JSX / TS / TSX extractor (`fdu-vcip`, depends on `fdu-evl2`):** implement
  `structure_js_ts.rs` via `oxc_parser` across all four dialects (namespaces, classes,
  interfaces, enums, type aliases, functions, methods, constructors, fields, constants,
  imports, extends, implements).
- [x] **Rust extractor (`fdu-44qi`, depends on `fdu-evl2`):** implement
  `structure_rust.rs` via `syn` (modules, structs, enums, unions, traits, type aliases,
  impls, functions, methods, constants/statics, `use` imports).
- [x] **Lean 4 extractor (`fdu-sa2o`, depends on `fdu-evl2`):** implement
  `structure_lean.rs` (in-tree pure-Rust Lean 4 scanner: namespaces, structures,
  inductives, classes, instances, abbrevs/defs/theorems, `import` headers).
- [ ] **Polyglot integration and `0.8.0` refresh (`fdu-2g3n`, depends on all four):**
  register all five languages in `StructureRegistry`, add polyglot goldens and Python
  parity tests across Rust/CLI/Python, update docs and release notes, verify
  `make check` / `make cross-lint` / `make audit` / `make supply-chain`, and refresh the
  `0.8.0` rehearsal and stability pass before tagging.

Structure sidecar caching, `--analyze=graph` / `--view=graph,symbols,imports`, the
cross-file link pass, and compact columnar/adapter exports follow strictly additively in
`0.9.0` on top of this same `StructureRegistry`.

#### Historical Phase 2 Checklist (Superseded Where Noted Above)

- [ ] Before layer 4, complete the content-side Rust type transition and register the
  TypeScript prototype against oxc.
  Exercise JSX text, regex position, template interpolation, generic arrows and
  overloads before committing the shared scanner contract.
  Keep the prototype outside engine dependencies (`fdu-s5dg`).

- [ ] Qualify the empty token sink (`fdu-xwit`) separately before landing the
  shared-lexer refactor.
  A verified whole-source parser does not consume that sink.
  Layer 4 adds the producer framework and Python implementation, structure records and
  tallies, and the cross-surface fixture contract.
  Verify ordinary-request noninferiority for the selected backend.
  Write the four languages’ tier 1 expectations (`fdu-plbz`) before freezing the
  contract, and keep expectations pending for scanners that have yet to land.
  Measure CPython `Lib/` retained bytes and one-file write cost before selecting
  provisional limits.

- [ ] Layer 5 implements the pinned corpus manifest and oracle harness in
  `make structure-accuracy` (`fdu-mxr2`). `make check` verifies generated accuracy
  metadata against committed evidence and runs the fixture and malformed-input checks
  without fetching corpora.

- [ ] Layer 8 confirms caps and storage size on the Lean scanner’s actual Mathlib
  records. Layer 9 settles graph and preset shapes, target keys, and ranking using the
  shared Q16 budget. Layer 10 settles link-pass work limits and measures them on Mathlib
  and the TypeScript compiler.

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
- [ ] The bulk graph document and JSON Lines export, with both contracts and the replay
  checks in [Bulk Graph Format](#bulk-graph-format) (`fdu-ijee`).
- [ ] Field projection and the compact columnar export (`fdu-1blp`).
- [ ] Adapters for CodeCharta, flat `id`/`parent`, and node-link JSON (`fdu-gjdc`).

### Later: Entity Metrics

Outside this plan, but designed for by the entity-metric registry: per-entity code
lines, parameters, nesting, and cyclomatic and cognitive complexity, in the
entity-metric unit (`fdu-twc0`).

## Testing Strategy

A feature-only test can miss damage to an existing analyzer.
The unchecked matrix below is a set of exit criteria.
Each new user-facing request needs a Rust fixture, the corresponding CLI golden, and a
Python parity result when that surface exposes it.
Cache outcomes compare normalized cold and warm answers across the same sources.

| Concern | Required falsifying test |
| --- | --- |
| Lexer isolation | On every supported dialect and fixture, compare lines and code outcomes before and after the sink refactor and with structure disabled or enabled. Run the same assertion for every fixture at every two-way byte split. |
| Storage composition | Mix code-only, tally-only structure and graph requests in both orders. Verify zero content reads after the first structure scan on unchanged files. Corrupt, remove, and replace one payload with a same-fingerprint record from different content. The digest check must refuse the mismatch. |
| Bounds and recovery | Exceed the symbol, reference, signature and doc caps individually and verify `truncated` with exact tallies. Exceed stack and look-ahead caps and check `capped` lower bounds. Fill the identity table, then repeat both a retained name and a name beyond the cap. Assert lower-bound counting with no duplicated name. Drop a closer, then supply another top-level declaration; assert safe recovery where the dialect defines it and `unreliable` otherwise. |
| Binding lookup | In separate Python fixtures, shadow a module `Base` with an enclosing parameter and with a function-local assignment after `class Child(Base)`. Neither edge may resolve to the module entity. Exercise TypeScript and Rust type-parameter shadowing, type versus value namespaces, block scopes, `global` and `nonlocal`, import aliases and reassignment. Assert `non_entity_binding` for a known non-entity target and `unsupported_binding` where syntax cannot establish the target, without adding entity nodes. Repeat at every two-way byte split. |
| Mixed bindings in one entity | In TypeScript, use `class Base {}; type Pair = [Base, <Base>() => Base]`. Require separately counted `uses_type` occurrences for the module class and the non-entity type parameter. Repeat with a cap that removes knowledge of the inner binding. It must remain incomplete rather than increasing the resolved edge count. Replay with split input and restored records. |
| Partial target tables | Place the sought declaration after the payload cap: with complete lookup and retained identity, require a resolved omitted target with its concrete key. Then cap binding or identity retention before it, and separately cap recognition; require `incomplete_input` with the affected reason, no fabricated target and no exact candidate count. Cap an inner binding scope before a shadowing declaration and forbid fallback to a kept outer entity. |
| Partial resolution search | Keep one matching candidate and make another applicable candidate table incomplete; forbid uniqueness. Make the top-level package directory unreadable with zero failed file opens; require `inventory_coverage`, not `external`. Cap a relevant configuration mapping or its `extends` chain before the needed key; require `configuration_coverage`, not the default mapping. Complete each search in the control case and assert the resulting resolved, ambiguous, unresolved or external answer. |
| Resolution reasons and replay | With ample link work, incomplete input stays `incomplete_input`; with complete inputs and exhausted work, it is `budget_exhausted`. Exercise both causes on one edge and preserve both. Compare normalized cold and warm answers, including reasons, candidate counts, omitted-target identity and file and directory coverage, under the same partial inventory, configuration and table evidence. A cache hit must not upgrade unknown to absent. |
| Malformed and chunked input | In `make check`, run deterministic seeded mutations and byte input through every scanner and supported configuration reader. Assert no panic, capped state, chunk-invariant outcomes, and linear work using operation counters. Double long synthetic inputs around protective limits to catch quadratic rescans. |
| API and identity | Validate node keys are unique, parent ids precede children, and byte positions are stable across cache hits and pre-order changes. Check null versus zero, selected versus unselected ancestry, and the named refusal for entity admission without structure in Rust, Python and the CLI. Verify that changing only a declared input’s version or effective option returns `unmeasured` at the same scanner version. |
| Performance | Before layer 4 lands, run paired default metadata, code cold and warm, words, and warm `all` gates. Register the no-regression margin and corpus before measuring. Later language layers repeat those gates to detect work in other languages. |

Testing runs in four tiers.
The external corpus tier compares every registered input file and fact against its
reference. The first two tiers run in `make check`. The last two use separate Make
targets because they need network access, large source trees, and dedicated time for
measurement.

| Tier | Runs on | Proves | Where |
| --- | --- | --- | --- |
| 1. Fixture goldens | Small committed files per language | Exact agreement on the supported lexical spans, entities, edges, and shared metrics. The CLI and Python also replay the same graph output. | `make check`, every surface |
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
`extends`, `implements`, and `uses_type` edges that cross files.
The Rust fixture gives a library a name and a source path distinct from its package
defaults. Import it by its library name, by a local alias and by an inherited workspace
alias in separate fixture cases.
Use Cargo metadata to check the source-visible names and target paths.
Include an unreferenced package with the same display name and a case with unavailable
workspace configuration to check target isolation and refusal.
Every source file is valid in its language, written for this fixture rather than copied
from a third party, and says in a header comment what it exercises.
The multi-file fixtures also include bindings that emit no entity, payload and identity
caps before a requested target, an unreadable candidate directory, and capped
configuration. Permission and limit seams induce the partial outcomes without requiring
invalid source. The parser oracle retains scope and binding information before applying
the shared entity filter; an entity-only oracle cannot validate shadowing.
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
  edge uses_type   totalArea -> Shape    resolution=pending
  ```

  This is the per-file record before the link pass, so its resolutions include
  `pending`, which no answer carries.
  Binding fixtures also assert resolution reasons and scope and target completeness;
  excluded parameters and local bindings affect lookup without appearing as entities.
  A Rust test scans each fixture and diffs against its `.entities` file.
  These are the scanners’ unit tests: one file, one construct group, and a failure that
  points at a line. Regeneration writes a candidate that is read and accepted by hand,
  never blindly.

- **End-to-end tryscript goldens** in `tests/golden/cli-structure.tryscript.md`, over
  the whole fixture tree: `--analyze=graph` tallies in the list, tree, and languages
  views; `--view symbols`; `--view graph --format json` without structure (directory and
  file nodes only, with the note) and with it, with and without each selection
  (`--kind`, with its `admitted: false` containers, `--edges`, `--resolution`,
  `--entity-depth`, `--include`); bounds, `omissions`, and `omitted` counts; resolved
  cross-file edges in each multi-file project; the text and `--format tree` outline; and
  per-row structure coverage and the analyzer’s `accuracy`. Python parity replays the
  same requests through the Python API.

- **Schema validation.** Give each machine format a softschema contract and a field
  reference before it ships.
  JSON and YAML report documents share the report contract.
  JSON Lines report records, watch changes and cache status have their own contracts.
  The bounded graph view belongs to the report contract.
  The bulk graph uses the [draft export schema](schemas/graph-export.schema.json) and
  the stream invariants below.
  Compact export and adapter formats need a contract for their emitted shape.
  Validate the full machine golden payloads and test invalid variants.
  The benchmark tooling needs a softschema version with `pure-yaml` validation for plain
  JSON and YAML. Review C exercised 0.9.1. Run through that pinned environment with
  `--require structural` so that a skipped schema check fails the test.

**Streaming and determinism tests over the same fixtures**, so every new fixture
strengthens them without new test code:

- **Chunk boundaries.** Each fixture is fed to the scanner split into two chunks at
  every byte offset, and at line windows of one and three bytes, as layer 1’s counter
  tests feed theirs, and once through the content pass at its production 64 KiB chunks;
  the entity output must be identical every time.
  No chunk-size seam is added to the content pass.
- **Order and cache independence.** One worker and many, cold and warm, give
  byte-identical output; the path-independence harness covers structure requests.
  Replay partial per-file records with the same verified partial inventory and
  configuration evidence, and compare content, coverage and resolution reasons.
  Test retained reports and supported persisted records separately; a snapshot format
  that cannot represent partial inventory must refuse saving it, not restore it as
  complete. Reuse must not depend on a prior run having retained more target payload.
- **Line counts unchanged.** The line counter’s fixtures and goldens must not move when
  it starts exposing token boundaries to the scanners.
- **Invariants.** One node with a null `parent` per requested root; every other `parent`
  an earlier `id`; every edge endpoint present or counted in `omitted`; a directory’s
  tallies equal the sum over its files; every node carrying `admitted: false` has an
  admitted descendant; and, with the node budget, edge budget, and entity depth lifted,
  the count of admitted entity nodes of each kind equals the matching `entities_<kind>`
  tally, under the default selection and under entry and entity admission, for files
  with reliable complete records.
  A truncated fixture asserts that its exact tally exceeds the retained nodes by the
  number omitted at the symbol cap.
- **Cache units.** A structure version bump leaves code records reusable.
  Compare a lexer-derived owner and an independent parser owner after a `code-sloc-v1`
  change. Require a miss for the owner that consumes the lexer and a hit for the owner
  with the same effective inputs.
  A record set over its bound is skipped and reported.

### Tier 2: Self-Check on This Repository

This repository holds four of the five languages: Rust crates, the Python package and
test harnesses, TypeScript in `packages/cli-animate`, and JavaScript in `scripts/`. A
self-check, like `content-selfcheck`, runs fdu on its own checkout and asserts what must
be true of any healthy codebase, without a golden that every source edit would churn:

- Every `.rs` file under a crate’s `src/` is reached from `lib.rs` or `main.rs` through
  resolved `mod` edges.
- The `fdu_core` dependency of the CLI resolves to the `fdu-core` package’s library.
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

#### Native Frontend Agreement

For every language and dialect in the scanner rollout, run an independent native
frontend on the same fixtures as the FDU lexer and scanner (`fdu-i1ac`). Feed both sides
through a common specification of the requested metrics.
Keep the frontend adapter independent of the FDU implementation.
Use the same projection on the pinned corpora, with separate coverage for each dialect
and construct. Backfill this evidence for the existing line-count languages as their
adapters are ready. Publish which comparisons each language can currently support.
The
[whole-source scanner results](../../research/evidence/code-structure-corpus-2026-12-04.md)
record the first multi-file pass and the constructs that most often stop observation.
Use the [scanner QA runbook](../../guides/scanner-qa-runbook.md) to replay the pins and
record post-merge results.

| Language | Reference for lexical facts | Reference for structure |
| --- | --- | --- |
| Python | [CPython’s tokenizer](https://docs.python.org/3.12/library/tokenize.html) for spans, lexical modes, logical lines and indentation. Use the Python input fixtures for byte mapping and recovery. | CPython `ast` and `symtable`, with the source-declaration and binding rules from this plan. |
| JavaScript, JSX | The pinned Oxc parser used by the [fixture probe](#typescript-oracle-fixture), with the relevant source type. Take comment, string, regular expression, template and JSX ranges from its parsed source wherever the adapter can establish them. | The same parser’s AST, with the source dialect kept in the result. |
| TypeScript, TSX | Pinned Oxc lexical witnesses where the adapter can establish the span. | The pinned TypeScript compiler for syntax admission and supported structure projections, as described in the [proposed syntax profile](#proposed-typescript-syntax-profile). Preserve the Oxc comparison to quantify candidate grammar differences. |
| Rust | [`rustc_lexer`](https://github.com/rust-lang/rust/blob/main/compiler/rustc_lexer/src/lib.rs) for source token kinds and lengths on supported text. | Rust-analyzer’s `ra_ap_syntax` for declarations and containment. |
| Lean 4 | The Lean parser’s [original token positions](https://lean-lang.org/doc/reference/latest/Notations-and-Macros/Defining-New-Syntax/#source-positions), with hand-labelled comment and literal cases where its output does not expose a distinction. | Original syntax for source-declared kinds and spans, with the separately labelled `.ilean` evidence below. |

Normalize a verified lexical span to its kind and half-open range in the original bytes.
Preserve any boundaries the scanner consumes.
When a reference uses a different indexing scheme, test the conversion with Unicode, a
byte-order mark, and each supported newline form.
Compare the supported spans and the projected per-file code, comment, and blank-line
counts. Apply FDU’s counting rules to the reference spans.
For example, mixed code and comment lines count as code on both sides.
For structure, compare the chosen entity measures alongside the source identities and
containment behind them.
Equal totals can conceal a missed declaration and a false one.

Require exact agreement on those projected facts for supported fixtures.
Keep reference projections small enough to commit and replay in CI. Regenerate them with
the pinned adapter when their expectations change, and use deliberately changed examples
to test the comparison.
Each scanner replay must preserve its answer across byte splits and window sizes.
For large corpora, report exact-match files, mismatched spans and metrics, and the files
and bytes for which either side has no comparable evidence.
Keep filenames and minimized reproductions for discrepancies.
A rejected input, unsupported frontend feature, or unverified recovery range gets an
explicit outcome.
Use hand-labelled recovery fixtures where the reference frontend cannot
give a trustworthy span.
Keep lexical agreement separate from the measured entity and edge accuracy below.

#### Proposed TypeScript Syntax Profile

Use the pinned TypeScript compiler to define raw TypeScript admission.
The qualification adapter calls TypeScript 5.9.3’s syntactic diagnostic API on the
original bytes with the file’s real extension and an isolated program.
This keeps a file’s admission reproducible without resolving its imports or reading
project configuration.
Use `ScriptTarget.Latest`, JSX preservation, `noLib`, `noResolve` and `allowJs` as in
the
[compiler adapter](../../../../explorations/code-structure/collect_typescript_declaration_oracle.mjs).
A checker diagnostic belongs to a separate test.
For accepted files, the entity and relationship contracts define what the graph must
extract and report.

The
[parser admission replay](../../guides/scanner-qa-runbook.md#typescript-parser-admission-differences)
shows disagreement in both directions.
A filter over Oxc can reject a tree the compiler would refuse, but it cannot recover a
tree that Oxc refused to parse.
Qualify SWC Next against the compiler profile as another candidate.
Run the original corpora and held-out fixtures before choosing a backend.
The backend choice also requires the controlled performance results below.

For each candidate, compare the raw admission verdict, then compare each declared
projection on the same admitted source.
Record parser recovery, unsupported projections and checker diagnostics as separate
outcomes. Keep the prior Oxc compatibility projection available to reproduce earlier
comparisons, and derive the compiler profile’s projection exclusions from the declared
entity contract. Include empty files and verify that a syntax refusal publishes no
recovered records even when valid declarations precede the error.
Verify the complete sorted or source-ordered records with the facet’s specified ordering
and compare resolved graph edges against their independent reference.

The pinned SWC version drops ambient function bodies even when TypeScript retains a body
under the isolated syntactic profile.
Matching an error’s location to a surviving node can establish an admission exception
only when the surviving tree preserves every requested fact.
A fixture with an authored declaration inside the ambient body tests that requirement.
Qualify a frontend that preserves the full tree, starting with the pinned TypeScript
compiler, and measure the cost and coverage of its use before choosing the production
route.

In the graph adapter, parse each admitted file once and use that result for all
requested declaration and relationship facets.
A separate member extractor cannot change the file’s syntax verdict.
The profile and the producer identity belong to retained analysis compatibility so a
cached file cannot carry a result from a different admission rule.
Keep the compiler adapter in qualification and include ordinary requests in the
end-to-end performance comparison.

#### Corpora and Structure Accuracy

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
| TypeScript | TypeScript `src/compiler/`; Excalidraw | the language’s own compiler, with overloads and namespaces; a TSX application | The TypeScript compiler for proposed syntax and structure projections; `oxc_resolver` for the existing import comparison. |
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
language and per kind, per edge kind, and the speed figures from tier 4. Record the
[effective identity](#coverage-and-accuracy) with every graded cell.
The harness checks thresholds on the measured corpora.
The standard check regenerates the labels from the committed evidence and checks them
against the generated table without fetching or rerunning the corpora.
Replay the identity-mismatch cases from
`explorations/code-structure/test_accuracy_identity.py` and the missing-kind, empty,
sparse and failing-measure cases from
`explorations/code-structure/test_accuracy_rollup.py` through the production label
generator in the accuracy harness (`fdu-mxr2`). These standard-library candidate
contract checks do not qualify a scanner.
The accuracy target fails when a required measured cell misses a threshold, and reports
unmeasured cells separately without treating them as passing.
Every required entity kind has the same exact recall and precision target:

| Entity kinds | Recall and precision target |
| --- | --- |
| `namespace`, `class`, `interface`, `trait`, `struct`, `enum`, `union`, `type_alias`, `impl`, `function`, `method`, `constructor`, `theorem`, `axiom`, `macro`, `field`, `variant`, `constant`, `variable` | 100% |

Grade source-declared macros and report generated expansions as separate exclusions.
Require exact doc attachment, relations and import occurrence evidence.
Compare each claimed resolution and its target independently of the source occurrence.
An unresolved or external result must have the outcome and evidence the registered
projection requires.
Keep in-file and cross-file resolution separate because their oracles differ:

- **In-file edges:** against `oxc_semantic` for JavaScript and TypeScript, `symtable`
  for Python, and `.ilean` references for Lean; Rust’s on a hand-labelled sample.
- **Imports:** against `oxc_resolver` for JavaScript and TypeScript, a Python filesystem
  finder that never imports corpus modules, and `.ilean` direct imports for Lean; Rust’s
  `mod` and crate edges on a hand-labelled sample.
- **Cross-file relationship edges** (type uses and inheritance across files): against
  `.ilean` references for Lean.
  The other languages’ oracles resolve names within one file only, so their precision is
  reported as unmeasured until the SCIP join (`fdu-q4hv`) gives a resolved oracle.

**Lean needs two more rules.** `.ilean` records declaration names and ranges but no
kinds, so names, ranges, and parents are graded against it, and kinds are graded per
kind, never pooled: a random sample of Mathlib is mostly theorems, so a pooled error
rate would say nothing about `class`, `structure`, or `inductive`. The kind oracle is
doc-gen4’s declaration kinds on Lean core’s `src/Init/` and one Mathlib subtree, which
between them hold every kind.
During development, a seeded hand-labelled sample stratified by kind can show where more
oracle work is needed.
Release qualification needs independent evidence for the complete registered kind
census, whether it comes from doc-gen4 or reviewed labels.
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
Keep known limits in the strict denominators.
Exclude only declarations outside the source-declared scope shared by the scanner and
oracle. Report counts and reasons for those exclusions.
A passing recall measure still needs at least 300 oracle instances, and a passing
precision measure needs at least 300 emitted predictions.
The same floor applies to resolved predictions.
A zero or sparse denominator cannot qualify a cell.
Any known disagreement fails even below the sample floor.
Record an observed empty result separately from an unavailable projection.
Require integer equality on matched and total facts for every required measure.
A corpus with a stop, omitted file, unknown projection or unsupported in-scope construct
cannot qualify. Apply the same rule before the [facet roll-up](#coverage-and-accuracy).
Keep dialects and kinds separate so a fully measured function cell cannot qualify an
unmeasured kind.

For a release comparison, pin the input inventory before running the candidate, compare
the whole original file bytes, and require matching expected and observed records by
file, source range and semantic identity.
Validate attached attributes, parent identity, duplicate multiplicity and edge
resolution separately so a matching aggregate cannot hide errors.
Run held-out examples as well as the regression corpus.
Exclusions require a documented scope rule fixed before the run.
A compiler rejection, tool error or unmeasured required projection remains visible and
blocks the gate. Pin Python to an interpreter new enough for its pinned corpus, and run
Lean/doc-gen4 on an approved toolchain with recorded provenance.
Fetched corpus configuration and binary caches are never executed or installed by
`make check`. Include the harness lockfile in both the cool-off check and `make audit`.

**A human sanity sample.** For each corpus the harness also writes a review sheet: a
fixed, seeded sample of 50 entities and 50 edges, each with its source lines beside the
extracted record. A person reads it once per scanner version and records the verdicts.
It catches errors the oracle shares with the scanner, such as a mapping rule that is
wrong on both sides.
Drawing a corpus’s graph is the visual form of the same check.

### Tier 4: Cache and Speed on Real Trees

Run the cache checks on the tier 3 corpora alongside the differential runbook’s
cold-versus-cached check.
Use `FDU_COUNTERS=1` to collect attribution separately from paired wall-time samples.
Keep the existing `--analyze=all` fixtures and replay the same units through the
proposed `--analyze=metrics` alias.
Acceptance (`fdu-25n3`) requires equal normalized requests, default views, rendered
answers, cache identities and work counters through Rust, the command line and Python,
before and after an explicit graph request.

The registered empty-sink comparison (`fdu-7oxa`) isolates the observer seam.
Measure the full delivery separately (`fdu-i15j`). The initial warm-cache regression
predates the positional join.
The current sidecar implementation needs paired evidence (`fdu-j5jh`).

- A warm `--analyze=graph` run reads no file, and touching one file rescans exactly that
  file. Compared by `key`, not by `id` (ids are positions, so a changed entity count
  shifts every later one), the answer is unchanged outside that file’s nodes, its
  ancestors’ sizes and tallies, and the edges into and out of it, except an `ambiguous`
  edge elsewhere whose candidate count the file’s names change.
- A first `structure` scan warms `lines`, `code`, and `structure`. Follow it with
  `code`, then tally-only `structure`, then an entity view.
  Confirm that the first two do not load entity payload, and that a warm entity view
  reads no source file.
- Record source megabytes, retained index bytes, tally and payload sizes, warm load
  time, and atomic rewrite time after a one-file change on CPython in layer 4. Repeat on
  the applicable oracle corpora as scanners land and confirm limits on Mathlib in layer
  8\.
- Before layer 4 merges, use `make perf-compare` with paired interleaved runs and the
  existing noninferiority rule.
  The 95% interval’s upper bound for the unrequested paths must be at most +3%. Include
  the default tree, cold and warm code, words, and warm `all`. Expand the matrix with
  `structure`, `graph`, `symbols`, and `imports` as their jobs become available.
  Record the marginal cold and warm structure cost.
  The provisional cold scanner CPU budget is twice the code-only baseline on the same
  pinned corpus. If it is missed, profile and revise the scanner or explicitly reconsider
  the scanner choice before approving that language’s rollout.

#### Comparable Frontend Baselines and the Performance Loop

Run the existing FDU loop for every language as it comes online (`fdu-fsan`). The
[language benchmark matrix](../../guides/scanner-performance-benchmarks.md) pins the
reference tools, original corpora, and the stages to time for each language.
Register the pinned file set, byte count, source dialect, build and frontend identities,
metric projection, requested analyzer units, and host and cache regimes before timing.
Require equal projected answers for a registered same-work comparison.
In the structure-to-code-only comparison, structure’s additional output is the work
being measured. Keep the full registered corpus in the timing evidence, including
recovery and unsupported strata.
For a native frontend comparison, report differences in output or covered work and limit
the same-work interpretation to strata registered before sampling.
Do not derive a speed conclusion by dropping disagreements after a run.
Run correctness and timing separately so verifying the answer does not change the
measured work.

Measure three comparisons:

| Comparison | Evidence and target |
| --- | --- |
| Existing FDU paths | Keep the current +3% paired wall-time upper-bound guard for unrequested work. Repeat the default, code, words, and warm multi-unit requests when adding a language or changing its lexer. |
| New FDU work | On the same cold files, report lexer and scanner CPU per source MiB and total wall time. Compare structure with code-only using the provisional 2× cold CPU budget above. Measure warm reuse, a one-file edit, bytes written, and how much of the existing cache stays usable. |
| Native frontend baseline | Compare in-process lexing or parsing plus the same metric projection on the same byte buffers. Aim for comparable speed or a clear improvement. Use oxc for JavaScript and TypeScript, the Ruff parser as a Rust-native Python speed reference, and `rustc_lexer` or `ra_ap_syntax` for the corresponding Rust stages. For Lean, time the Lean parser separately from imports and elaboration when a comparable adapter is available. Record any remaining mismatch in work or coverage before using a number as evidence. |

Record wall time, user and system CPU time, throughput, peak RSS and allocation counts
where supported. Report measured retained bytes and peak working state separately from
full-process RSS. Include normal files, declaration-heavy source, and large or minified
files. Report workload-level totals and the spread across file-size strata so that fast
small files cannot hide a slow large-file path.
A separate end-to-end run includes file reads, linking, and output.
Keep process startup and cache setup explicit in that run.
A parser-only baseline cannot decide the performance of the whole command.

For paired process comparisons, retain original stdout and stderr bytes and native wait
counters outside the measured tree.
Bind the private observations to the comparison and its setup, warmup and timed schedule
so a later replay can verify output identity and derived statistics.
[The benchmark guide](../../guides/scanner-performance-benchmarks.md#preserve-original-tool-output-for-replay)
describes capture. The
[offline replay](../../guides/scanner-performance-benchmarks.md#replay-a-sealed-comparison-offline)
checks hashes, sample order, resource conversion and reported statistics without running
the recorded commands (`fdu-0aqo`). A performance claim also requires independent
workload validation, host qualification and a registered comparison budget (`fdu-oup4`,
`fdu-rf5d`, `fdu-fsan`). When the harness records per-arm results without enough valid
pairs, keep the raw receipt and an absent paired change.
A zero change requires a measured paired result (`fdu-1dwn`).

A native JavaScript or TypeScript benchmark worker can still consume resources after a
deadline if it ignores the initial termination signal.
The adapter must await worker exit before finishing the failed comparison.
Keep the original failure and cover graceful exit and forced termination before
collecting more timing evidence (`fdu-nfhz`).

Use the [performance runbook](../../guides/performance-loop-runbook.md) and
[performance loop](../../guides/performance-loop.md).
Start with a rough comparable run, then profile any material gap.
Collect counters in a separate attribution run and use paired, interleaved quiet runs
for a claim. Register the practical comparison margin before taking timed samples.
For changes to unrequested paths, use the existing acceptance rule above.
For a native baseline, a measured gap outside the registered margin stays open until
profiling and another controlled run explain or close it.
Keep inconclusive, rejected and accepted experiments in the existing ledger.
After a revision, rerun the affected fixture and corpus projections and the paired
performance jobs before marking the language qualified.

## Rollout Plan

The first structure release requires exact evidence for each advertised dialect, entity
kind, attribute and relationship facet across JavaScript, TypeScript, Python, Rust and
Lean 4. A draft may record a lower result to guide fixes.
The release gate admits only complete, exact evidence on the pinned original corpora and
registered fixtures.
Its precision claim is scoped to the declared source model and tested inputs.

### Exactness Delivery

The native frontend trials under `fdu-kako` use a locked Ruff or Oxc parser in a
standalone executable and reuse the frozen source inventories and independent frontend
comparisons. This isolates the backend choice from the shared production read, content
sidecar, and graph writer.
Use the measured projections to choose a backend after scope, memory, portability and
ordinary-request performance checks.
[Native frontend replay](../../../../explorations/code-structure/native-frontends/README.md)

The parser qualification records nested named entities and their lexical owners for
JavaScript and TypeScript.
The Python qualification grades raw docstrings, decorator expressions, and positional
class base expressions against the original bytes.
The initial replay matched 14,916 JavaScript entities in 538 files, 2,260 TypeScript
entities in 391 files, and the attribute rows of all 9,646 Python declarations in 450
files. These projections can exercise the graph model before linking.
Methods and fields, decoded docstrings, reference occurrences, and resolved targets
still have separate gates.

The opt-in written alias projection checks both extraction and source admission.
Use the complete pinned CPython Lib inventory, including the files the compiler refuses,
and compare the ordered written records on admitted files.
Future directives and alias-expression scopes have independent compiler controls.
The explicit compiler-admission QA mode records CPython syntax and binding refusal,
UTF-8 eligibility, raw extraction and operational failure separately (`fdu-irim`). This
keeps a compiler-accepted file outside the UTF-8 projection distinct from a compiler
refusal, even when both produce zero records.
It also records an extraction failure after compiler admission.
Production runtime selection and admission remain separate.
[Compiler admission QA](../../guides/scanner-qa-runbook.md#python-compiler-admission-and-extraction)
The tentative whole-file admission backend is an explicit persistent CPython 3.12.13
worker that compiles the same bytes supplied to the native projection.
The targeted controls show that AST parsing and symbol-table construction alone miss
compiler refusals. Admission must finish before any projected records are published.
Qualify trusted runtime selection, versioned request identity, source encoding, process
bounds and installed throughput before deciding on production use (`fdu-a3b3`,
`fdu-lrij`). Keep the independently measured extraction and ordinary request paths
available.
[Written alias QA](../../guides/scanner-qa-runbook.md#python-written-type-aliases)

The standalone endpoint under `fdu-0bd4` qualifies the private
`fdu.python-compiler-worker/1` protocol independently of Rust integration.
A bounded JSON hello identifies the compile profile, effective integer conversion limit
and frame limits. A request is a big-endian payload length, a strictly increasing
four-byte identifier and up to 2 MiB of original source.
The endpoint compiles those bytes and discards the code object.
Its JSON reply separates accepted source, refused source and operational unavailability,
with a byte count and a digest for QA.

Raw source framing makes capacity depend on source length alone.
It preserves compiler observations for sources that the graph capture’s UTF-8
eligibility rules exclude, and avoids escape-dependent frame overhead.
Runtime trust comes from selecting and qualifying the executable and its standard
library. The supervised Rust QA client (`fdu-oxvc`) uses the bounded direct-child
transport. The original-file replay matches direct compilation on all 2,257 pinned
sources and verifies receipt byte counts and digests.
The portable driver reconstructs the inputs from checked Git inventories for FDU,
Metabrowser, and CPython, and keeps capture-encoding exclusions separate from compiler
refusals.

A separate core provider candidate uses both an explicitly selected CPython runtime and
the existing Ruff declaration worker (`fdu-noj0`). The source read and its original byte
slices still belong to the prepared capture.
The provider holds the bounded declaration request, compiles those same source bytes and
publishes declaration facts only after both stages accept.
One per-file wait budget covers both child exchanges and their handshakes.
The distinct producer identity identifies the two-stage admission and extraction
contract without changing existing identities or the graph wire version.

Installed executable selection and controlled comparisons against direct compilation
remain to be qualified.

The standalone Python class-base comparison grades the root name’s lookup class, ordered
dotted identifiers, and the authored subscription range.
It requires exact records for 779 simple names, 26 dotted bases, and 27 subscripted
bases across 377 pinned files.
The compiler supplies the lexical lookup class, and the source receipt preserves the
complete expression without evaluating its attributes or type arguments.
Calls, operators, and receivers with an intermediate subscription stay unqualified.
Resolved graph targets still require a source model that can prove the declaration or
import behind the root and its members.
[Python binding QA](../../guides/scanner-qa-runbook.md#python-class-base-binding-evidence)

The same-file link comparison resolves a simple module class base to an earlier class
declaration only when the name has a single authored module write.
Comparing the target keyword’s original byte offset catches links to the wrong
declaration even when names match.
The independent compiler symbol table accounts for explicit globals, including
class-private names that refer to mangled module bindings.
[Same-file class-link QA](../../guides/scanner-qa-runbook.md#same-file-class-links)

A preceding direct `from` import adds a separate source-only path from a simple base to
another file’s unique direct class declaration.
The comparison combines original import anchors, a bounded source inventory and matching
class offsets. CPython’s file finder independently supplies the module path.
A re-export, dynamic attribute, namespace loader, or more involved base expression needs
further linking evidence.
[Imported class-link QA](../../guides/scanner-qa-runbook.md#imported-class-links)

The JavaScript class heritage proof compares original `extends` spans across CommonJS
and JSX grammar, including nested and anonymous class owners.
It checks a finite lexical edge when the owner and the named class declaration share an
immediate source or block statement list.
The declaration anchor keeps source order so a future or self binding remains visible.
That identity is useful for graph navigation even when evaluation could encounter the
temporal dead zone or a reassigned value.
Class expressions and computed bases keep their written ranges, and imports and
cross-scope target lookup have separate qualification requirements.
This proof is tracked in `fdu-3u09` under JavaScript parity `fdu-4uhi`.
[JavaScript class heritage QA](../../guides/scanner-qa-runbook.md#javascript-and-jsx-class-heritage)

The plain TypeScript class-expression member proof uses the existing compiler syntactic
profile and a SWC Next AST projection, with independent TypeScript and Oxc references.
The complete 15-file upstream class-expression cohort contributes 22 carriers and 19
immediate written members; 394 existing non-TSX originals add zero witnesses.
Signatures remain written occurrences, unsupported member shapes retain ranges, and
strict comparisons reject admission differences.
A separate 16-original class-root audit retains exact, refused and divergent outcomes,
including the computed await/yield fields that compiler and native accept while Oxc
refuses them. That audit preserves its per-original normalized observations and does not
extend the strict 409-file three-parser population.
The finite compiler-admission layer under `fdu-1f90` registers all 622 originals across
seven cohorts, including every one of the 191 pinned JSX-directory TSX originals.
It requires native/compiler agreement on 606 projections (34 carriers and 33 members)
and 16 whole-file refusals; the TSX subset is 176 projections and 15 refusals.
Oxc refusals and lazy serialization failure have a separate pinned audit verdict.
Empty type arguments follow the compiler syntactic profile in JSX and in the non-JSX
contexts registered under `fdu-lkpz`. The native candidate requires an empty argument
list in the retained AST and the pinned diagnostic at its closing token.
SWC emits that diagnostic before splitting combined tokens, so a nested close or a
following equals sign can share the diagnostic span.
TSX still distinguishes an adjacent closing-tag token from a comment.
The focused controls compare the full class-member projection and keep malformed
surrounding syntax refused.
The private carrier and member proof is tracked in `fdu-db4f`.

A retained empty declaration parameter list can satisfy the separate pinned diagnostic
in the compiler profile (`fdu-7t7x`). A 1,138-case replay brings 445 controls into exact
agreement and preserves the 308 exact projections and 357 agreed refusals.
Empty generic arrows remain refused.
An eligible empty list can conceal unrelated parser disagreements in the same file.
Composition controls verify the separate TSX generic-arrow rule (`fdu-eg8k`) and
computed-key await contexts (`fdu-01f8`) in both compiler-profile projections.
The candidate validates disjoint source-level key spans as expressions when the pinned
compiler does not enter an await context.
Declaration filenames retain that distinction without changing the strict frontend’s
dialect, and explicit export expressions retain their separate await context.
The extra parse covers each original key byte at most once, plus a pair of wrapper bytes
per key. Measure the cost separately before promoting this approach.
A written generator with a constructor-spelled key keeps the method role even when SWC
initially labels it a constructor (`fdu-ixe7`). The compiler profile requires the
original identifier or string key, retained generator flag and exact diagnostic span.
A retained async generator can also account for the associated async diagnostic.
A retained quoted key must also have a spelling that agrees with the compiler.
The generator witness withholds the constructor exception for a numeric string escape so
a decoded constructor name cannot hide a legacy octal diagnostic (`fdu-800q`). Separate
controls match 84 whole-file refusals and preserve 154 valid projections.
Both native projections recover the same 120 of 406 held-out controls, with unchanged
strict SWC results. The 622 registered originals keep 606 exact projections and 16
matching refusals. These facts qualify the written member kind and source records.
The full async or generator attribute census and public graph delivery have separate
acceptance checks.

Class role recovery (`fdu-jftg`), U+200B lexer trivia (`fdu-oyrg`), and ambient function
bodies (`fdu-abeq`) remain open.
The constructor accessors and non-generator async constructor controls remain under
`fdu-miyi`. The private key spelled `#constructor` has its own syntactic qualification
(`fdu-ptwa`). Numeric escapes in other keys and strings remain a separate lexer
qualification (`fdu-nt9k`). The compiler-profile candidate detects them over original
ordinary string spans in the retained parser tree.
The decoded value can hide a legacy escape, so the check uses the bytes authored in the
file.
JSX attribute text, template quasis, and regular expression bodies follow their own
grammar. The 1,950-case replay resolves all 435 numeric-escape false admissions while
preserving the strict raw result for every source.
This change qualifies those roles and leaves the independent admission gaps tracked
above. The isolated TypeScript syntactic profile accepts empty and comment-only JSX
attribute expressions.
TypeScript reports diagnostic 17000 in the semantic pass, so a full compiler check has a
different contract. The candidate admits the original tree only when the exact SWC
diagnostic falls within the braces of an empty JSX attribute value.
The AST role keeps JSX children and unrelated syntax errors outside that rule.
The 314-source qualification matrix verifies original AST records and byte spans across
both native compiler projections (`fdu-e184`). Independent review reproduced two
inherited gaps. U+200B in JSX containers also fails as ordinary token trivia
(`fdu-oyrg`). Empty `const` and `var` declarations get semantic diagnostic 1123 and form
a separate syntactic admission case (`fdu-foxk`).
[Plain TypeScript class-expression QA](../../guides/scanner-qa-runbook.md#plain-typescript-class-expression-members)

The TypeScript alias-parameter candidate compares an Oxc lexical-scope walk against the
isolated compiler binding receipt on every authored alias RHS reference.
The five cohorts contain 1,618 root anchors and 39 alias-parameter uses across 403
originals, including the separate zero witness.
Generic signatures, mapped keys and conditional inference have explicit shadowing rules;
qualified names use a separate namespace lookup.
The candidate preserves other compiler bindings without claiming their targets and
refuses expression scopes inside alias bodies that require broader lexical resolution.
Project resolution, non-parameter targets and public graph admission remain separate
work under `fdu-cmer`; this candidate is tracked in `fdu-68tl`.
[Alias parameter QA](../../guides/scanner-qa-runbook.md#typescript-alias-parameter-identities)

The direct type-target candidate adds independent same-source declaration identities for
simple unqualified references in direct alias bodies.
Oxc and a separate TypeScript AST walk determine eligibility from authored structure;
the existing compiler receipt then checks the target kind, full declaration range and
written name anchor.
Forward declarations are included.
All 1,618 original occurrences remain in the denominator: 1,057 link to unique direct
interfaces, aliases or enums, and 561 retain explicit exclusions.
Class links are qualified by held-out controls, with no corpus positives yet.
Local and type-local scopes, qualified names, imports, merges and conflicting source
bindings require separate evidence before admission.
This source-only proof is tracked in `fdu-5pzg`; broader linking and production graph
admission remain under `fdu-cmer`.
[Direct type-target QA](../../guides/scanner-qa-runbook.md#typescript-direct-type-declaration-targets)

The named-import target proof joins qualified direct alias uses to actual exported type
declarations within the captured inventory.
Oxc derives the source binding, relative target path and direct export independently; a
closed TypeScript program checks the resulting declaration identity.
The previously qualified inventory-only Bundler profile supplies path semantics without
loading project or package configuration.
All 403 originals and 1,618 references remain visible.
Five uses add cross-file declaration targets; package imports, a missing captured
module, indirect exports and unqualified scopes remain explicit exclusions.
Target module augmentations and merged declarations need broader binding evidence.
This proof is tracked in `fdu-lpnm`, with production graph admission still separate.
[Imported type-target QA](../../guides/scanner-qa-runbook.md#typescript-imported-type-declaration-targets)

#### Retained Python Class Graph

The private verification path reads source once and projects declaration and base facts
from the same native parse.
A verified commit retains both projections together under the request’s bounded payload
allowance. The graph reuses report file keys and writes the class and file nodes before
it emits relationship records.
A second walk of the same retained index keeps the writer from buffering all edges.

The original FDU and Metabrowser cohorts qualify every base occurrence of a class owned
by its file. A unique earlier class in that file can be a resolved target.
The graph records ambiguous and unresolved bases with their original text and range.
Imported inheritance targets require both verified module resolution and the target
class in the same capture.
This work tracks same-file inheritance under `fdu-tagj`. Public export remains subject
to the graph acceptance gates.
[Retained Python verification](../../guides/scanner-qa-runbook.md#retained-python-declaration-handoff)

#### Retained Python Imported Bases

The import producer retains authored import witnesses and eligible direct class
declarations from the same verified parse as declarations and bases.
This allows the linker to reuse existing source facts.
Tests compare normalized binding and module names, relative levels, original ranges and
declared class anchors against CPython.
Retained byte accounting covers the related rows and owned strings.
This private handoff is tracked in `fdu-kd6y`.

The cross-file link experiment takes one explicit relative import root in the same
capture under `fdu-j2d2`. Module choice reads the complete retained metadata beneath
that root. This preserves package precedence when parser facts for an initializer are
unavailable. Directories containing only data can still supply namespace paths.
The private comparison under `fdu-gijs` checks the captured index inventory against a
pinned Git manifest and compares each module choice with CPython’s source file finder.
The lookup also retains the ordered source package initializers along its path,
including initializers encountered before a later refusal.
A cycle analysis needs those prefixes because importing a nested module can execute an
ancestor initializer before reaching the named file.
The source lookup leaves the importer’s activation state to the cycle pass.
[Captured Python import-root QA](../../guides/scanner-qa-runbook.md#captured-python-import-roots)

A resolved edge also requires an eligible class anchored by a report-joined file node
under the same producer preparation.
Refused, capped, stale or unavailable target facts need explicit outcomes.

Keep re-exports and dynamic loaders outside the direct source claim.
Before counting cross-file targets, qualify import cycles using bounded module
dependencies, including imports in package initializers.
An inheritance-only view cannot detect those cycles.
The private dependency capture supplies written statements and aliases from the same
verified parse as declarations and bases.
It includes imports outside inheritance, including nested and conditional imports.
This qualifies the original occurrences.
The same captured finder records each plain import name and each from-import base.
A from-import name can request a package attribute or a child module.
Preserve the possible child choice separately and keep star and unsupported package
cases explicit. The prerequisite projection joins each selected source to the captured
report and preserves the qualified module name alongside its file key.
Two names can load the same file as distinct logical modules.
The source projection labels implicit initializer occurrences for a qualified importer’s
package ancestors and keeps explicit targets and failed-terminal prefixes.
The linker needs to qualify bounded cycle outcomes and coverage before emitting imported
class identities. For that qualification (`fdu-ubow`), keep two source adjacency
relations. The primary relation retains explicit destinations and known initializer
prerequisites. The possible relation also includes conditional member choices.
Bound vertex keys, occurrence and edge witnesses, and traversal workspace independently.
The candidate uses an iterative component walk.
The independent oracle compares complete components and explicit self-loops via mutual
reachability. Retain outgoing coverage alongside each module identity so an alternate
name cannot silently borrow another name’s facts.
A separate check will evaluate which imported class links can use this topology.
[Module cycle qualification](../../guides/scanner-qa-runbook.md#python-module-cycles)
[Module identity qualification](../../guides/scanner-qa-runbook.md#python-module-identity-and-prerequisites)
[Written import dependency checks](../../guides/scanner-qa-runbook.md#retained-python-declaration-handoff)
The planned link describes an authored class identity.
Runtime object identity and dynamic mutation have separate evidence requirements.

#### Outstanding Parity Work

A reproduced disagreement keeps the affected facet open until the independent oracle and
the candidate agree on admission and every advertised fact.
Keep the original Git source identity and the smallest control that exhibits the
disagreement.
When the candidate and its oracle use a similar adapter, check the compiler
directly so a shared input or normalization error cannot hide a discrepancy.

| Scope | Disagreement or missing evidence | Tracking |
| --- | --- | --- |
| Python alias admission | Class-owned annotation expressions, PEP 263 cookies on physical lines, and compiler binding checks beyond the native syntax tree | `fdu-uabx`, `fdu-lrij`, `fdu-a3b3` |
| Python production graph | Complete declared entities and attributes, lexical and cross-file edges, and coverage after a native worker refuses a file | `fdu-xhmz`, `fdu-23kl` |
| JavaScript and JSX | Whole-source admission, declared entity and attribute census, and exact relationship targets per registered dialect | `fdu-4uhi`, `fdu-b1k1` |
| TypeScript and TSX | Class roles, lexer trivia, ambient bodies, remaining constructor and private-name syntax, and the full declared entity and edge census | `fdu-cmer`, `fdu-jftg`, `fdu-oyrg`, `fdu-abeq`, `fdu-miyi`, `fdu-ptwa`, `fdu-nt9k`, `fdu-e184`, `fdu-foxk` |
| Rust | Broader declaration kinds and written relationships beyond the exact function-record population | `fdu-qqfp` |
| Lean | Body declarations, scopes, attributes, relationships, and Mathlib coverage beyond registered headers and declaration witnesses | `fdu-cz6w`, `fdu-p62m`, `fdu-labw` |
| Graph qualification fixtures | Reconcile root scan and control outcomes with the graph summary. Pin the original refused-control file inventory and sizes, and require complete capture ID and native identity spellings in both export schemas. | `fdu-n2gs`, `fdu-nl17`, `fdu-092a` |
| Graph consumers | Exact row, JSON, JSONL and installed-surface parity on the same capture, plus downstream opened-root graph serving | `fdu-23kl`, `fdu-77wc` |

The [QA runbook](../../guides/scanner-qa-runbook.md) and the acceptance beads hold the
pinned corpora, test commands and per-projection receipts.
The [guided review](https://github.com/jlevy/fdu/pull/365) follows the current stack
heads. Add new discrepancies to their language or production bead and link the retained
reproducer before considering a change in supported scope.

#### Native Parser Resource Limits

Before selecting a backend in `fdu-kako`, qualify parsing, projection and syntax-tree
destruction at the stack size and concurrency of the content worker.
A source byte cap bounds the input buffer.
A deeply nested expression or a long flat chain can still build deeper syntax than the
parser or visitor can process within that stack.

In a 105-case arm64 macOS trial at 2 MiB, the pinned probes completed 89 comparison
cases exactly, refused three malformed sources and aborted on 13 stack overflows.
The largest input was 65,614 bytes.
Oxc backtraces identified both parser and visitor recursion.
The first failing examples completed at 8 MiB. That rerun locates pressure in the tested
cases. Production still needs a recoverable bound for accepted inputs.

Compare guarded in-process execution with a bounded helper that reads verified source
frames. The analyzer identity, extraction rules and coverage must be the same on either
route. A supervisor must correlate every response with its request, discard a partial or
rejected response, and preserve other files when one parser fails.
Measure any cross-process cost using a reused worker, since launching a parser per file
changes the workload.
Track aggregate memory, child heap enforcement, timeout and restart behavior, and
installation across Rust, CLI and Python under `fdu-rsa1` and `fdu-yjmg`.

The explicit Python declaration replay selects an absolute Ruff probe path.
On startup the probe flushes a bounded identity frame naming the protocol, producer,
version and options.
The parent validates it before sending original source.
A mismatch stops the handoff so the graph can attribute facts only to a compatible
producer. The same worker then serves correlated declaration requests without receiving
filesystem paths to open.
This verifies protocol compatibility with a caller-selected trusted executable.
The declaration identity is separate from filesystem isolation, child resource
enforcement and package distribution.

The Rust adapter takes a caller-selected absolute executable and owns at most one child
at a time per export.
It checks a hello before the child receives source, caps message and declaration sizes,
and allows up to three launch attempts across the export.
The worker knows the source dialect and bytes.
It has no source path to reopen.
This transport assumes a trusted executable that keeps its pipe handles in the direct
child.

The original-byte and JSON request budgets are separate.
Escapes and the envelope count toward the wire limit, so a source can fit the byte
budget and still exceed the frame budget.
Refusing that file preserves the captured inventory and keeps its graph coverage
distinct from an empty declaration list.

The next installed Python operation is a full-retained declaration export over one
prepared capture. It will stream from the Rust writer and accept the retained scope
directly. Report preview limits apply to the report from a capture, so the export cannot
accept them as file filters.
Broader selection and graph views have separate requests in
[Reports and Extraction](#reports-and-extraction).
The explicit worker and installed Python runner are tracked in `fdu-etdq` and
`fdu-f2h0`.

#### Whole-Source Baselines

The whole-source QA baseline found 5,195 of 5,195 Rust function names, 2,242 of 9,646
Python declarations, 1,234 of 4,957 JavaScript declarations, 785 of 1,491 TypeScript
declarations and 1,891 of 2,782 Lean import occurrences.
These are distinct projections.
Each unfinished lane must rerun the same corpus with zero missing, extra and mismatched
facts, then qualify the other kinds and relationships it exposes.
[Baseline and tool pins](../../research/evidence/code-structure-corpus-2026-12-04.md)

Hosted qualification now matches all 2,782 Lean import names, command spans and written
flags on 508 original Init/Data files.
Import targets still need evidence.
The separate Lean body reference agrees with bundled `.ilean` metadata on 90 direct
names across four originals.
The bounded FDU body observer stops at `module` in every original, with zero matched
names and 90 missing.
The opt-in native syntax candidate matches all 90 ordered records on the four originals.
A separate 508-file probe confirms 21,545 supported name/kind/span facts across 487
accepted files with fixed `Init`. Keep imported parser context, command wrappers, and
written versus normalized identity in separate acceptance rows (`fdu-juy8`, `fdu-6zdq`,
`fdu-oarl`). The declaration candidate matches Lean’s CRLF normalization while mapping
validated positions back to original byte slices (`fdu-9ikl`). Independent controls
check admitted names, ranges, and written scope prefixes, including line breaks inside
quoted identifiers. The 40-source newline matrix matches all admissions and refusals and
47 full records. The original-position index (`fdu-sgdx`) validates the two inputs once
and stores only omitted carriage returns.
LF-only endpoint mapping uses the same byte offset.
CRLF uses a binary search for the count of omitted bytes before each endpoint.
The fixed replay compares that map with the prior Lean `FileMap` translation and
preserves the 508 LF outputs.
Measure elapsed time and peak memory separately before drawing a performance conclusion.
Production graph publication remains separate.
[Lean declaration QA](../../guides/scanner-qa-runbook.md#lean-native-declaration-candidate)

An earlier Python follow-up improved from 2,242 to 5,335 exact declaration records out
of 9,646, with 4,311 missing and zero false or mismatched records.
The standalone Syn candidate matches the rust-analyzer reference on all 5,195 Rust
function records in 149 original files.
The comparison covers name, parameters, complete item, body or semicolon, and lexical
owner ranges. The opt-in Syn alias projection matches the independent rust-analyzer
reference on all 39 written non-associated type aliases across the same 149 original
files, including 128 files with zero aliases.
It compares complete original spans and lexical ownership.
The reference records 26 associated aliases separately.
An extern block’s foreign type has no alias right-hand side.
Track it separately from both ordinary and associated aliases.
The free-alias syntax profile follows pinned rustc for the position of the where clause
and retains raw parser differences in its controls.
Production alias emission, other Rust declaration kinds and resolved relationships still
need separate evidence.
[Rust alias QA](../../guides/scanner-qa-runbook.md#rust-written-type-aliases)
[Hosted follow-up](../../research/evidence/code-structure-corpus-2026-12-04.md#hosted-follow-up-on-python-and-lean)

| Work | Acceptance | Beads |
| --- | --- | --- |
| Exact contract and independent corpus registry | Whole-file census, dialect kinds and fields, missing/duplicate/wrong-parent/wrong-target controls, held-out fixtures | `fdu-aace`, `fdu-b1k1` |
| Python | Fix header coverage and qualify the full registered census separately from the cap witness. Then finish the declared entities, attributes and edges. | `fdu-h94z`, `fdu-v9cs`, `fdu-xhmz` |
| JavaScript and TypeScript | Qualify each dialect including JSX and TSX, using original files and independent references | `fdu-4uhi`, `fdu-cmer` |
| Rust | Preserve exact function and non-associated alias records and qualify the remaining kinds, fields and edge projections | `fdu-qqfp`, `fdu-f9st` |
| Lean | Preserve the exact import header projection. Match the native declaration-body census with an opt-in candidate before expanding containment and source-declared relationships, including a pinned Mathlib cohort. | `fdu-cz6w`, `fdu-y74c`, `fdu-p62m` |
| Implementation choice | Choose the scanner or parser approach per dialect with identical correctness and performance evidence | `fdu-kako` |
| Production export | Exact contained nodes, occurrences and targets, same-capture file and report joins, JSON and JSONL parity, cold and warm behavior | `fdu-23kl`, `fdu-ijee`, `fdu-qkpq` |
| Release | Ordinary-path noninferiority, cross-platform build, full stability pass, independent review, immutable artifact and installed smoke checks | `fdu-qxkw`, `fdu-rf5d`, `fdu-o1vs` |

Track these steps under `fdu-l22g`. Register their acceptance cells in the
[QA runbook](../../guides/scanner-qa-runbook.md), then attach real production evidence
to the tested build.
Layer 9 also verifies source-derived keys and record budgets.
Layer 10 qualifies supported glob and re-export forms and the link-work bound.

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
  `at_target`, `below_target`, or `unmeasured` in the analyzer’s `accuracy`; the report
  graph projection and its report schema decision; and the new `--analyze=graph` preset.
  Add `--analyze=metrics` as an alias for the retained `--analyze=all` preset, with the
  same lines, code and words request and default views.
  Structure stays explicit.
- **Phase 3.** Describe the bulk graph schema and how batch tools identify a complete
  stream and read coverage.
- **Analyzer changes** re-analyze the affected record sets once.
  A `code-sloc-v1` change reaches structure only where the producer declares it as an
  input.

## Decision Register

Tentative choices describe the scope proposed for the first structure release.
Open decisions need the evidence or design review named below.
The draft remains under review in `fdu-zhcm`. [Rollout Plan](#rollout-plan) describes
when each choice affects users.

### Tentative Scope

| Review question | Proposed choice | Rationale |
| --- | --- | --- |
| 4. Scanner caps | Fix record and protective caps by scanner version. Report a per-file outcome when a cap is hit. | A cap can limit retained detail or stop recognition. The outcome lets consumers distinguish exact counts from lower bounds. User-adjustable limits would also change cache identity and retained-index behavior. |
| 5. Relationships | Start with imports, inheritance, implementation and type edges. Defer call edges and Lean body references. | Those first edges come from declaration or import syntax. Calls and body references would need their own oracle, work and storage limits, and cache identity. |
| 8. Metabrowser | Share a graph shape between one-shot reports and retained Python indexes. Use Q16 for metadata treemaps. | Both report paths have analyzed content available. An opened root needs a separate design for live retention and stays under `fdu-77wc`. |
| 9. Analysis presets | Keep `--analyze=all` fixed to lines, code and words. Add `--analyze=metrics` as an equivalent alias. Select structure explicitly with `--analyze=graph`. | Existing requests retain their meaning and defaults. New analyzers are enabled explicitly. Acceptance is tracked in `fdu-25n3`. See [Reports and Extraction](#reports-and-extraction). |

### Open Decisions

| Decision | Evidence or dependency | Tracking |
| --- | --- | --- |
| Choose a structure backend per advertised dialect. | **Decided (2026-12-11):** pure-Rust in-process parsers behind Cargo `structure` feature (`ruff_python_parser 0.0.23`, `oxc_parser 0.159.0`, `syn 2.0.119`, in-tree `lean_declarations.rs`), adding ~2.8–3.0 MB uncompressed (~1.3–1.4 MB wheel) with zero C toolchains and zero cost when disabled. | `fdu-kako` (closed) |
| Confirm JSX admission for JavaScript extensions. | Register the dialect before measurement. Test the same written JSX section under `.js`, `.mjs`, `.cjs`, and `.jsx` with both native references and independent labels. | `fdu-b1k1`, `fdu-kako` |
| Choose Python whole-file compiler admission. | Prototype an explicit, persistent CPython worker over the same captured bytes as the native projection. Verify the runtime, scope and encoding behavior, failure handling and installed comparison cost. | `fdu-a3b3`, `fdu-lrij` |
| Qualify the proposed compiler-defined TypeScript syntax profile. | Replay the original inventories and held-out dialect fixtures against the compiler and each candidate. Require whole-file admission, complete records and cross-file edges for the declared facets, then compare candidate resource use. See [Proposed TypeScript Syntax Profile](#proposed-typescript-syntax-profile). | `fdu-fxsj`, `fdu-koba` |
| Approve the scanner contract for framework implementation. | Finish the content-side Rust type transition, compare an extraction prototype against independent native evidence, write the tier 1 fixture expectations, and qualify ordinary-request performance. If the delivery exposes shared-lexer events, verify code-only performance with the empty token sink. Record the design review separately. | `fdu-7osi`, `fdu-zhcm` |
| Set per-file caps and choose sidecar granularity. | Measure retained bytes, load time, and the write after a one-file edit on CPython `Lib/`. Check the chosen limits on Mathlib in layer 8. | `fdu-7osi`, `fdu-labw` |
| Qualify reported entities and set the scanner speed budget. | Run the pinned corpus harness per language and facet. Measure cold scanner CPU and warm reuse against the code-only path. See [Coverage and Accuracy](#coverage-and-accuracy) and [Tier 4](#tier-4-cache-and-speed-on-real-trees). | `fdu-mxr2` |
| Set shared graph admission, stable keys, ranking and returned text and edge budgets. | Settle shared admission under [Q16](plan-2026-11-30-fdu-query-semantics-paging-observation.md), then verify stable keys and truncation with the layer 9 graph fixtures. | `fdu-g27f`, `fdu-1a5s` |
| Choose supported configuration, glob and re-export forms and cap link work. | Measure the link pass on Mathlib and the TypeScript compiler, and check that exhausting the bound is visible in the output. | `fdu-qkpq` |
| Decide how to serve live content graphs from opened roots. | First land the graph shape and stable keys. Evaluate how the same inventory can serve live content, refreshes and paging. | `fdu-77wc` |
| Finalize the graph export request and extractor registration contract. | Confirm the CLI spelling with path fixtures, then compare a report and an extraction from the same retained index. Test multiple producers, an incomplete extraction and a bounded graph projection. | `fdu-nfox`, `fdu-1a5s` |

### Reports and Extraction

The working choice is optional graph analysis with three outputs over one inventory in
`fdu-core`. Ordinary metadata and metric requests keep their existing scope, results,
and cost.

| Request | Output | Work |
| --- | --- | --- |
| `--analyze=all` or `--analyze=metrics` | The existing lines, code and words reports and default views | The same normalized request over the fixed lines, code and words analyzer units |
| `--analyze=graph --view=tree` | Graph-derived measures by file and directory, such as function counts and, when requested and supported, cyclomatic complexity | Read summary records. Use separately named totals and maxima for complexity. |
| `--analyze=graph` | A bounded graph by default, for outlines and relationship views | Load the entity and relationship records the chosen view needs. An explicit `--view` chooses a different projection. |
| Explicit bulk extraction | The available graph across the requested roots and selection, with record-level coverage | Read the retained records and link the available graph. Emit the export incrementally. |

FDU v0.7.0 exposes `--analyze=all` for the fixed lines, code and words units.
The scanner draft adds `--analyze=metrics` as an alias for that preset.
Both normalize to the same request and default views, answers, cache identities and work
counters. The shared grammar and ordinary-request acceptance are tracked in `fdu-kmow`.
Acceptance after explicit graph requests remains in `fdu-25n3`. New analyzers require
explicit selection. In the planned report, bare `--view=graph` produces the metadata
projection.

| Stage | Preset handling and defaults |
| --- | --- |
| Before the feature release | The released `--analyze=all` spelling selects lines, code and words. |
| Layers 4 through 8 | Exercise structure summaries through explicit views. These layers are integration checkpoints for explicit structure requests and the equivalent metrics alias. The public graph default first ships with layer 9. |
| Feature release with layer 9 | Retain `--analyze=all` and add `--analyze=metrics` as an alias for the same fixed lines, code and words request and default views. `--analyze=graph` selects structure and chooses the bounded graph when the view is implicit. |

Combine graph with named units such as `--analyze=graph,words` by taking their
normalized union. The graph is still the implicit projection.
Any explicit view wins.
Rust and Python use the engine’s same normalization rules, and the request echo names
the analyzer units in that normalized set.

The draft implements `--extract=graph` as a separate batch request with metadata and
explicit Python declaration projections.
The flag preserves the positional grammar.
`fdu extract` continues to report on a path named `extract`. The batch request defaults
to JSON Lines and accepts `--format=json`. It rejects report-only selectors before
opening a root.
[Command-line QA](../../guides/scanner-qa-runbook.md#command-line-graph-export)

The engine owns admission, execution, and serialization.
The CLI supplies normalized roots and scan scope.
Rust and Python can reuse a prepared capture for a file report and export.
The graph covers the retained scan scope independently of the file report’s view and row
limits. The export uses the inventory’s root-relative file keys and carries the
[shared capture](#shared-capture-and-file-identity) that supplied its facts.
Matching report rows and graph files can be joined on those file keys.
The graph’s separate output contract can evolve independently of report rows.

**Extractor registration.** The proposed contract (`fdu-jx8n`) gives each supported
source dialect one declaration owner and each `(source dialect, relationship kind)` at
most one relationship owner.
Register built-in Rust extractors by their effective identity, declared inputs and
ownership claims. Core validates missing or overlapping declaration claims and
overlapping relationship claims before invoking an extractor.
A dialect without a declaration scanner is unsupported by that analysis.
An unclaimed relationship kind cannot yield a measured zero.

The declaration owner supplies entity identity, parentage and counts.
It also folds language-specific declarations such as TypeScript overloads.
A relationship owner may refer to declarations, and it cannot add to or replace their
inventory or counts.
It supplies distinct source occurrences to the core record sink.
An occurrence identity is scoped to the file, owner and relationship kind.
It uses the source anchor and a stable within-anchor discriminator when the syntax
admits more than one occurrence there.
Core validates file and producer ownership, and it rejects conflicting entity records or
a repeated occurrence identity in an admitted producer result.
A repeated emission cannot add to a count.
Restoring the already accepted result from cache installs one result for that file and
producer. A failed owner records its failure and leaves dependent evidence incomplete.

Core owns file keys, retention limits, output order and linking against the inventory.
Apply limits in a fixed producer order and use stable source order within each owner’s
logical record stream.
A worker’s completion order cannot decide which records survive.
Admission must remain bounded when a declaration needs a later closing token to finish
its span.
Reserve or rank by its stable source position before choosing the retained set.
Sort retained records by the graph order for output, and spend link work in canonical
file and reference order.
Keeping these orders explicit gives the same bounded result when file workers are
reordered or an accepted record set is restored.

A declaration summary depends on its owner’s effective identity and declared inputs.
A linked relationship also depends on its relationship owner, relevant target
declaration evidence and configuration.
Use those dependencies when accepting cached records or linked results.
A changed owner invalidates the results it supplies and their consumers.
Unrelated line and word records remain independently usable.

Per-dialect ownership keeps counts attributable when multiple extractors handle the same
file. Use the first language scanner to exercise registration.
Runtime plugin loading and combining different interpretations of the same declaration
or relationship kind need a separate composition contract.

The
[ownership proof](../../../../crates/fdu-core/src/content/structure_ownership_probe.rs)
(`fdu-cna3`) uses the existing analyzer identity and provenance types.
It checks registration before a source callback, stages each result for whole-producer
admission, and keeps payloads by canonical producer and source order.
The result slots include file, dialect and producer identity.
Warm admission also checks the producer’s claims for that dialect and the core’s
admission limits. Display caps belong to a separate projection.
A dialect without a declaration owner returns an unavailable outcome.
Its fixtures cover duplicate occurrences, reordered completion, capped detail, warm
replacement and declared-input changes.
A protective observation limit refuses the producer result and leaves dependent counts
incomplete. The prototype also checks reuse of the engine’s line and word records.
Source parsing, pending declaration recognition, production coverage records and the
public registration contract need their own qualification.

| Ownership test | Required result |
| --- | --- |
| Register two declaration owners or two owners for the same dialect and relationship kind | Return a registration error before extraction starts. |
| Emit an unclaimed record or repeat an admitted entity key or occurrence identity | Refuse the producer result and preserve incomplete dependent coverage. Counts never include the duplicate. |
| Shuffle concurrent file completion while crossing a per-file record cap | Keep the same records, tallies and coverage. The result agrees with the serial order. |
| Give a file an entity cap of one. The outer declaration starts first and closes last, after a nested declaration. Repeat with enough nested declarations to reach the separate protective limits. | Retain the outer declaration in the fully recognized case. Both entities count and coverage records omitted detail. In the protective-limit case, return the applicable lower bound without exceeding the pending-state limits. |
| Give a file an edge cap of one and configure two owners of distinct relationship kinds. Vary which finishes first, including finishing the second registered owner first. | Retain the first occurrence in canonical producer and source order. Both occurrences count on complete recognition, coverage records omitted detail, and pending records stay within the working limits. |
| Restore a warm cache result and repeat the request | Retain one copy of the producer’s facts and occurrence counts. |
| Change an owner, a relevant target declaration table or its configuration | Invalidate the affected dependent results. Check that unrelated line and word sets still hit. |

Before freezing the interface, test report/extract parity across Rust, Python and CLI,
including a small project with two same-name functions in different files, an ignored
directory, and an import whose target changes after a configuration edit.
Verify that the report’s function total matches the extracted graph where coverage is
complete and both requests select the same population.
Changing an extractor version should refresh its records and affected consumers while
preserving unrelated metric caches.

#### Shared Capture and File Identity

An exact join between a report row and a bulk graph fact needs two identifiers.
A file key identifies a path under a requested root.
A capture token establishes that both readers used the same immutable metadata, content
records, and evidence.
Passing around a file key alone would let a client join facts from before and after a
file changed.

The proposed contract (`fdu-02p2`) uses one root manifest for both readers.
Assign `r0`, `r1`, and so on by sorting the validated canonical roots by their
platform-tagged native path encoding.
Map each position in the report’s root order to its manifest key.
Display labels stay independent of identity.
Reordering the same set of roots preserves their keys.
Adding or removing a root can change the manifest’s ordinals.

Use `f:<root-key>:<encoding>:<hex>` for files and `d:<root-key>:<encoding>:<hex>` for
directories. The payload comes from the report’s existing lossless root-relative path.
Use `b` with `path_raw.encoding=unix-bytes`, `w` with
`path_raw.encoding=windows-wtf16le`, or `u` with UTF-8 bytes when there is no
`path_raw`. Use lowercase hex.
Preserve the existing path’s separators, case, and normalization.
A root has an empty relative path.
These keys describe paths, so replacing a file at the same path preserves its key and
renaming it changes the key.

Allocate a namespaced opaque `snapshot` token for each prepared capture.
The token carries no path, clock, or data digest.
The two readers hold the same captured state including the metadata, admitted content,
effective analyzer inputs, and coverage.
Hydrating content in an open index can change the captured answer without advancing the
[metadata clock](../../architecture/fdu-engine-architecture.md#content-index-and-sidecar).
The next preparation must get a new token while the existing capture keeps its previous
facts. Independent preparation, including two CLI invocations, does not provide a shared
token. Use an existing immutable snapshot lifetime if it can pin the required derived
state. Test the lifetime and incremental writer together before choosing an API that can
hold state across slow output.

Equal tokens and file keys permit an exact fact join.
An aggregate comparison also requires an equal normalized population, time reference,
and relevant analyzer selection.
The request model supplies these values to both consumers.
Preview admission may suppress rows without changing which files contribute to totals.

The retained-index proof (`fdu-4iuk`) reads the real report and independently walks the
same retained indexes for graph file keys.
A caller can reorder two roots with the same relative filename or bound a file list
without changing the identity of a file that remains visible.
The proof also checks native path encodings and reads the same requested line analysis
before and after hydration advances the content tier at one metadata clock.
An in-process allocation distinguishes the two captures, and copy-on-write keeps the
earlier test index alive.
This exercises the join and the capture lifetime.
The production wire token, bounded retention across slow output, and resource costs need
separate evidence.

#### Export Coverage and Freshness

The proposed contract (`fdu-knnm`) uses the capture’s normalized request, tree status,
report provenance and per-tier freshness, and ignore-control evidence.
Keep the shared status and provenance models and the bounds on retained operational
issues. Remap root references through the manifest.
The export reports its unit and link coverage in addition to the captured inventory
evidence.

For each selected file, the requested unit defines whether that file is applicable and
whether an applicable result is supported.
An unsupported source dialect contributes a visible unsupported outcome for a requested
graph unit. A file outside a unit’s applicable population is explicitly accounted for as
inapplicable. Metadata-only extraction requests no content unit.
Carry the effective producer identities, including declared inputs, and the applicable
analyzer qualification separately.

A valid terminal summary establishes complete framing to the reader.
The writer returns success only after its required writes and flush succeed.
If it detects an error before emitting a summary, it stops without sending one.
A later write or flush failure can happen after summary bytes reach the reader, and the
writer still returns that failure.
A receiver that needs confirmation of the operation must also check the writer’s
completion status or the file publication protocol.

The summary’s `complete` value requires complete requested inventory and control
evidence, complete applicable requested unit outcomes, and no dropped requested graph
payload or link work.
An unsupported applicable dialect, a cap, or an inaccessible directory can therefore
produce a complete stream with partial evidence.
Unseen files from a directory that could not be listed have an unknown count even when
zero known files failed to open.
A stale capture can supply complete evidence about its earlier state.
A fresh capture can have partial evidence.
Neither freshness nor completeness establishes accuracy against an oracle.

| Acceptance case | Required result |
| --- | --- |
| Reverse two roots containing the same relative file path | Change their report positions and preserve their distinct file keys. |
| Render paths with lossy-display collisions, a literal POSIX backslash, and a Windows unpaired surrogate | Keep the original native identities distinct through both readers. |
| Hydrate content without a metadata commit and prepare again | The original capture stays immutable. The second token differs even though the metadata clock matches. Read slowly and check that the writer holds neither a lock across output nor a second whole graph. |
| Reopen a root independently, or compare views with different time or ignored populations | Independent tokens do not establish a shared fact join. Within one capture, equal keys survive a different projection, while aggregate equality requires the same selected population. |
| Leave a subtree unreadable with zero failed file opens. Separately refuse a control file, request an unsupported dialect, and cap retained records. | Keep each cause visible. None can become complete through omitted issue details. Report the unseen-file count as unknown where the inventory cannot establish it. |
| Export an otherwise complete stale capture from cache only | The successful export preserves stale provenance. |
| Fail the sink before the summary, then separately fail the last write or flush after the summary bytes are visible | The writer returns an error in both cases. A detected early failure leaves no summary. In the late case the reader may verify framing, while the writer still reports failure. |

These decisions set requirements for the final report/extract contract and writer
(`fdu-nfox`, `fdu-ijee`). The prototype example below exercises the diagnostic grammar.
Replay and validate both schema roots when adopting shared capture fields.

#### Bulk Graph Format

[`fdu.graph/1` draft document schema](schemas/graph-export.schema.json) validates a
standalone JSON or YAML graph with the `fdu:GraphExport/v1` softschema contract.
Validate each JSON Lines record using `fdu:GraphRecord/v1` and the schema printed by
`python3 explorations/code-structure/graph_schema.py record` from the repository root.
The two schemas share definitions and have distinct validation roots.
Use `--profile pure-yaml`, `--status permissive` and `--require structural` for both.
JSON and YAML encode the same document containing `inventory`, `nodes`, `edges`, and
`summary`. JSON Lines writes one header, then nodes and edges, then one terminal
summary. A batch reader validates each line and checks the stream as a whole.

The prepared metadata writer identifies its scope with
`projection: retained-directories-and-regular-files`. That projection requires a
`snapshot`, normalized metadata scope, and root paths, `report_position`, status,
provenance and ignore-control evidence in the inventory.
It requests no content analyzers or producers.
The schemas type native identities, retained node `attrs`, and summary inventory and
control completeness, including a nullable `unseen_files` count.
The metadata writer emits empty unit and link coverage lists.
Diagnostic receipts keep their earlier required fields.

The prepared Rust Python writer takes an explicit provider and uses the projection
`retained-directories-and-regular-files-with-python-declarations`. Both projections
share the same capture, native path keys, and retained attributes.
The Python projection adds one declaration unit with a producer version, options and
admission limits. Each file records an outcome, including inapplicable files and
refusals. A refusal retains the original file node and its evidence and emits zero
entities.

Entities cover authored classes, functions, direct class methods and `__init__`
constructors. The `async` flag is explicit.
The name is the original spelling, and `start`, `end`, `name_start`, `name_end` and
`header_end` index the verified original byte buffer.
The parent refers to the nearest enclosing declaration or the file.
File-local containment needs no separate edge record.
Import, base and other cross-file relationships have their own coverage and
qualification.

Structural validation checks each value in isolation.
Prepared-export replay must also compare the document and stream inventories, `snapshot`
and `revision`, root identities and report positions, status, provenance and controls,
node attributes, and summary coverage.
Only provenance’s `generated_at` is observational between writes of one capture.
Reference integrity, count equality and complete-evidence conditions require the
stateful verifier; the schemas do not establish them.

| Data | Meaning |
| --- | --- |
| Inventory | Root keys and labels, selection and scope in `scope`, the inventory revision used by the export, and the producer identities and versions. Join to a report prepared from the same inventory and compare the selection for tally equality. |
| Directory and file nodes | A stable `key`, root key, root-relative `path`, optional lossless `path_raw`, and parent key. The root has an empty path and null parent. File `coverage` identifies the affected producers and outcomes. A null producer names a file-level outcome such as an unread file. |
| Entity nodes | A stable entity key, owning file key, parent key, entity kind, name and producer. The file key maps back to the report’s file row. |
| Relationships | Stable source key, relation kind, original reference text, resolution and producer. A resolved edge gives the stable target key. A target outside the selection carries `target_omitted: true`. |
| Summary | Counts of emitted node and edge records and file coverage by outcome. File outcome counts can overlap across producers. `complete` is false when eligible requested data was missed or limited by an extraction or link budget. A terminal summary shows that the writer reached the end, including when coverage is partial. |

This diagnostic example illustrates the planned relationship records with an external
TypeScript import. For the current batch writer, see the
[metadata example](../../guides/graph-extraction.md#run-a-metadata-export).

```jsonl
{"record":"header","schema":"fdu.graph/1","inventory":{"roots":[{"key":"demo","label":"demo"}],"revision":"demo-1","scope":{},"producers":[{"id":"typescript","version":1}]}}
{"record":"node","node":{"key":"demo:","kind":"dir","root":"demo","path":"","parent":null}}
{"record":"node","node":{"key":"demo:api.ts","kind":"file","root":"demo","path":"api.ts","parent":"demo:","coverage":[{"producer":"typescript","outcome":"complete"}]}}
{"record":"node","node":{"key":"demo:api.ts:read","kind":"entity","file":"demo:api.ts","parent":"demo:api.ts","entity_kind":"function","name":"read","producer":"typescript"}}
{"record":"edge","edge":{"from":"demo:api.ts","kind":"imports","text":"node:fs","resolution":"external","producer":"typescript"}}
{"record":"summary","summary":{"complete":true,"nodes":3,"edges":1,"coverage":{"unread_files":0,"unsupported_files":0,"truncated_files":0,"capped_files":0,"unreliable_files":0}}}
```

The verifier checks stream framing, unique node keys, valid root and producer keys,
endpoint and parent references, and summary counts.
An export missing its terminal summary fails the completion check.
The document validator rejects a header record, and the record validator rejects a
standalone graph document.
Validate whole-document references and counts as well.
The preview’s node and edge budgets govern the preview.
Bulk extraction reports its own protective limits and unsupported or unreliable files.
Exercise a large tree through a line-by-line consumer, check the same inventory through
JSON and JSON Lines, and measure exporter memory and throughput.
The writer emits records from the retained graph without building another full copy.

The [sink proof](../../../../crates/fdu-core/src/report_format/graph_sink_probe.rs)
(`fdu-eeht`) streams metadata records from a detached real index.
A blocked header write permits a concurrent observation commit, while the completed
stream retains its earlier inventory.
The checks cover early write failure, a failed final write after valid summary bytes,
flush failure, short writes and interruptions.
The detached snapshot is a measured copying baseline.
The [allocation controls](../../../../crates/fdu-core/tests/graph_stream_allocations.rs)
measure preparation and flat retained-name traversal separately from materializing file
names. Those counters measure cumulative allocation requests.
The production capture still needs peak live memory, content graph coverage, and scale
qualification.

##### Verifier Prototype

The [graph verifier](../../../../explorations/code-structure/graph_verify.py) checks the
draft’s cross-record invariants after structural validation with softschema.
Run it from the repository root with
`python3 explorations/code-structure/graph_verify.py jsonl graph.jsonl`, or use `json`
for a standalone JSON document.
The prototype accepts JSON and JSON Lines.
Use softschema for YAML structure.

The JSON Lines reader keeps one record at a time, with a node index for checking
references and containment.
Coverage counts each file once per outcome, even if several producers report that
outcome. A file classified as inapplicable to a requested unit can appear in a complete
export. An unsupported result for an applicable file makes coverage partial.
`graph_verify.py` exits 0 when a partial export passes its checks and reports partial
coverage. `fdu --extract=graph` exits 2 by default when extraction succeeds with partial
coverage. `--allow-partial` accepts that result.
A missing terminal summary or any record after it fails verification.

### TypeScript Oracle Fixture

The [oxc fixture probe](../../../../explorations/code-structure/typescript-oracle.mjs)
records how a pinned parser represents TSX text, generic arrows, division, regexes,
nested templates and overloads.
It also checks UTF-16 parser positions against UTF-8 byte spans for a non-BMP
identifier. These assertions establish reference cases for the scanner prototype.
The separate comparison against scanner output will test whether it can reproduce them.

Run the probe from the repository root with Node.js and the directory of an existing
`oxc-parser@0.95.0` package installation:

```sh
node explorations/code-structure/typescript-oracle.mjs "$oracle_package_dir"
```

### Recorded Lean Differential

The Lean differential included scc on Mathlib before #239 merges.
`fdu-l3eo` asked for a differential against tokei 15 and scc 4.x, and #239 first ran
tokei 14.0.0 alone. Its review A then had it run tokei 15.0.0 and scc 4.1.0 on the same
Mathlib commit.
tokei 15 counts every file as tokei 14 does: all 510 disagreeing files of
9,356 trace to three constructs, two that tokei misreads (code after a multi-line
comment closes, and a comment marker inside a string) and one, a blank line inside a
multi-line string, where the tools follow different conventions.
scc agrees with fdu on 9,341 of the 9,356 files, and its 15 are among the 17 that the
comment-close split leaves.
The bead’s acceptance is met as written, as review B on #239 confirmed.

## Row Metric Questions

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
