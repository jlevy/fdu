# Code Structure Extraction by Language

FDU’s released CLI and libraries expose inventory and content metrics.
The structure work in the scanner stack uses private Rust test observers, standalone
parser probes, and diagnostic graph exports.
These have narrower contracts than the proposed structure analyzer.
Use the tables below to see which fields each tool actually produces and which
comparisons establish their accuracy.
[Scanner plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md) ·
[QA runbook](scanner-qa-runbook.md) ·
[Pinned corpus evidence](../research/evidence/code-structure-corpus-2026-12-04.md)

## Coordinates and Coverage

Observer ranges are zero-based, half-open byte ranges in the original file.
Where the observer reports only a range, spelling comes from slicing that file.
The QA drivers retain the file identity, source digest, native frontend and projection.
A stop records the first diagnostic byte and a reason.
The diagnostic byte can follow the start of an uncommitted record.
The full-file comparison still counts every applicable native fact after a stop as
missing unless the observer emitted it.

A **native expectation** is a fact from an independent frontend.
A **fixture comparison** checks a selected syntax example.
A **whole-file comparison** checks the named projection on original project files.
These evidence types are useful for different questions.
For example, a matched module specifier establishes a written import occurrence.
Resolving where that import leads requires target evidence.

## Current Extraction and Observations

| Language | Entity or occurrence kinds | Fields produced | Relationship evidence |
| --- | --- | --- | --- |
| Python | Class, function, asynchronous function | `kind`, source-spelled `name`, `parent`, declaration `span`, `name_span`, `header_end` | Lexical containment by parent declaration. The diagnostic graph joins entities to their files. |
| JavaScript | Named top-level function, including supported generators. The shared probe also recognizes its bounded generic-arrow form when the selected source grammar permits it. | Function `kind`, `name`, identifier `start` and `end`, `group`, `role`. Arrow records contain `kind`, `name`, `start` and `end`. | The prototype emits top-level declarations. Oxc independently supplies native import expectations. |
| TypeScript | Named top-level function signature, implementation or supported generator, and a bounded generic arrow assigned to a simple `const` or `let` name | Same as JavaScript. `role` distinguishes overload signatures from implementations. `group` is the source byte of the first name in the adjacent overload group. | Same as JavaScript. Type-only import and re-export statements can be tagged in the native expectation. |
| Rust | Function-name occurrence. A separate fixture observer emits a bounded complete function item. | Name range and `raw` flag. Complete-item fixtures carry `item`, `name`, `parameters` and `body` ranges. | The corpus associates each function name with its source file. Methods and nested functions count as function names. |
| Lean 4 | Import occurrence. Separate declaration fixtures cover definition, theorem and axiom names. | Import name and command ranges. Declaration kind and name range. | The header replay identifies the written module name. Its target remains unmeasured. |

### Python

The declaration range starts at `class`, `def` or `async` and extends to the last
verified body token.
`header_end` is the byte immediately after the header colon.
`parent` is the byte where the enclosing emitted declaration starts, or null at module
scope. Control-flow suites can affect layout without replacing that parent.
Methods and constructors still appear as function or asynchronous-function records.
The observer keeps a declaration only after confirming its close.

The bounded header grammar handles qualified and generic class bases, named parameters
with bounded type annotations and unions, including argument lists in `Callable`, and
simple qualified-name or empty-call defaults.
It recognizes `/`, bare `*`, `*args`, and `**kwargs` in supported signatures.
Other headers, including those with numeric and string defaults, can still stop the
observer. Decorators, docstrings, fields, assignments, base-class edges, annotation
edges, imports and calls are outside this replay’s output.

The diagnostic JSON and JSON Lines graph encodes directory and file nodes and
declaration nodes. A file node carries its key, root key, relative path, directory
parent, source SHA-256 and producer coverage.
An entity node carries its key, owning file key, parent key, kind, name, producer and
declaration, name and header positions.
This producer emits no edges, and identifies its revision using the input receipt
digest. It exercises lexical containment and source ownership in both transports.
Its source-completeness flag describes observer completion and read-schedule agreement.
The native comparison reports missing or wrong records separately.
[Python declaration observer](../../../crates/fdu-core/src/content/content_code_metrics/python/tokens/declarations.rs)
·
[Diagnostic graph replay](../../../explorations/code-structure/replay_python_graph_qa.py)

### JavaScript and TypeScript

The standalone prototype recognizes a restricted top-level grammar with optional named
`export`. It emits each overload signature and implementation separately.
The generic arrow subset uses a single bound name and an unambiguous `<Name,>` prefix.
Async and default-exported functions, nested declarations, class members, ordinary arrow
bindings, function expressions and general TSX remain outside that subset.
Declaration positions cover the identifier.
The header, parameters, body, parent, documentation and modifiers have no fields in
these records.

The prototype also emits `regex`, `division`, `jsx_text` and `template_raw` span
records. Those are lexical facts.
The large-file run measures declarations and `template_raw`. A separate experimental
shared classifier measures template openers, closers, raw segments, and replacement
delimiters against Oxc.
That separate projection includes context stops at ambiguous root angles and slashes.
[Standalone probe](../../../explorations/code-structure/typescript-scanner-prototype.rs)
·
[Whole-file Oxc comparison](../../../explorations/code-structure/compare_js_ts_corpus.mjs)

The **Oxc native import oracle** reads static imports, re-exports with a source
specifier, and dynamic imports whose argument is a quoted string literal.
Its fields are `kind`, `start`, `end`, `raw` including the quotes, decoded `specifier`,
and `statementTypeOnly`. It gives a baseline for a future FDU edge producer.
Computed dynamic imports, type queries and `require` are excluded.
Neither declaration probe grades type relationships, references or import resolution.
[Native import oracle](../../../explorations/code-structure/collect_js_ts_import_oracle.mjs)

### Parser Candidates

The standalone parser candidates compare broader written facts on the same original
files and report each facet independently.

| Language | Additional fields | Scope |
| --- | --- | --- |
| Python | Import kind, module, level, lexical owner, statement and alias ranges. Raw docstring slice and range, decorator expression ranges, and positional class base expression ranges. | Docstrings are the first plain string expression in a declaration suite. Decorator ranges start after `@`. Base ranges include starred arguments. Keyword arguments and resolved types are separate facts. |
| JavaScript | Named function and class declaration kind, decoded name, original identifier range, and enclosing projected declaration’s identifier start. | Includes nested declarations and named default exports. A method, expression, or anonymous declaration does not establish an owner. |
| TypeScript | JavaScript declaration fields plus interfaces, type aliases, and enums. | Each overload signature and implementation is a separate occurrence. Written source forms do not imply bindings or merge declarations. |

[Parser probe scope and replay](../../../explorations/code-structure/native-frontends/README.md)

### Written Class Members

The class member comparison follows authored occurrences.
A name can appear more than once before a later graph layer groups overloads or resolves
bindings.

| Language | Kinds and source evidence | Scope |
| --- | --- | --- |
| Python | `method`, `constructor`, `field`, source-spelled identifier, original identifier range, class declaration start and an async flag. `__init__` uses CPython’s normalized identifier for constructor classification. | Immediate class suite. Direct assignments and annotations to individual names count, including chained assignment targets. Instance mutation, unpacking, augmented assignment and nested control-flow suites do not contribute fields. |
| JavaScript and TypeScript | `method`, `constructor`, `getter`, `setter`, `field`, written property key range and text, owning class identifier start and `static` flag. An auto-accessor contributes a written field. | Immediate members of named class declarations, including nested declarations. Property keys can be identifiers, private names, literals or computed expressions. Static blocks, class expressions, interface signatures and parameter properties require other projections. |

The JavaScript and TypeScript record identifies the special constructor declaration.
A static method spelled `constructor` remains a method.
Computed keys keep the original expression text and range inside the brackets.
Leading and trailing trivia are outside that range.
A computed key spelled `["constructor"]` remains a written method.
The two pinned positive originals require an independently observed key in JavaScript
and in TypeScript.

### TypeScript Constructor Parameter Properties

The native candidate emits a record for each written parameter property in an
implemented constructor of a named class declaration, including a nested declaration.
The record identifies the owning class and keeps the parameter identifier and its
original UTF-8 byte range.
It preserves the written accessibility and the presence of `readonly`, `override`, and
the optional marker.
A written type annotation or default expression carries its byte range.

Oxc and TypeScript agree on all 37 properties across 400 original TypeScript and TSX
files from the pinned tbd, VS Code, Radix, and TypeScript compiler cohorts.
The same parser comparison exercises a labelled TSX fixture and refuses malformed
property syntax before returning any rows.
Constructor overload signatures and class expressions are outside this projection.
Emit-time fields and resolved override targets require separate comparisons.

### Python Function Signatures

The native candidate emits one record per written `def` or `async def`, including
methods, nested functions and empty signatures.
The defining keyword anchors the record in the original file.
Each parameter keeps its written name, byte range and one of the five Python parameter
roles. Annotations, defaults and the return annotation carry the expression range
reported by the parser.
The comparison matches these facts against CPython 3.12.13 on 12,016 signatures across
629 original files. Lambdas, inferred types and resolved references have separate
qualification work.

### Python Type Parameter Declarations

The Python 3.12 candidate separately projects PEP 695 type parameters on written
`class`, `def`, `async def` and `type` declarations.
Each ordered record contains
`[owner_kind, owner_start, index, kind, name, name_span, bound_span, constraints_span, constraint_element_spans]`.
The owner starts at its defining keyword, including `async`; the zero-based index is its
position in that owner’s type parameter list.
Kinds are `type_var`, `type_var_tuple` and `param_spec`.

Names retain their original spelling and UTF-8 byte range, even when CPython normalizes
the identifier with NFKC. A bound carries its expression range.
Constraints carry both the tuple expression range and ordered element expression ranges;
a parenthesized single bound remains a bound.
Absent bounds and constraint tuples are `null`, and absent constraint elements are an
empty list. These are parser-reported original byte ranges, not inferred types or
resolved names.

Python 3.13 type parameter defaults are refused.
The comparison matches 118 declarations across five original CPython 3.12.13 files,
including all three parameter kinds and all four owner forms.
The ordinary declaration and function-signature projections keep their existing shapes.
This separate projection does not change the production reader or framed worker
protocol.

### Rust

The whole-source observer confirms an ASCII function name when `fn NAME` reaches `(` or
`<`. A raw identifier sets `raw` and keeps the `r#` introducer outside the range.
The comparison counts methods, nested items and conditionally compiled syntax.
Macro token-tree contents and generated items are outside its scope.

The complete-item fixture uses direct `fn` and `pub fn` with simple named parameters and
a bounded header.
It verifies complete item, parenthesized parameter list and braced body
ranges after closure.
This checks the envelope rather than the semantics of parameters, return types or body
expressions. Whole-corpus qualification currently covers names and their ranges.
[Rust name observer](../../../crates/fdu-core/src/content/content_code_metrics/rust_tokens.rs)
·
[Complete-item fixture](../../../crates/fdu-core/src/content/content_code_metrics/rust_tokens/function_envelope.rs)

#### Written Use Leaves

The native comparison emits a record for each written name, glob or `self` leaf in a
Rust `use` tree. Each record keeps the containing use item and leaf byte ranges, written
visibility, aliases and original ranges of path segments, including inherited prefixes
from surrounding brace groups.
Separate leaf records preserve repeated occurrences of the same path.

Syn and rust-analyzer agree on all 2,713 records across 149 original FDU and eza files.
The candidate refuses a whole file when Syn cannot represent a written form, such as an
absolute path nested inside a group.
The pinned rust-analyzer refuses a leading UTF-8 BOM, which keeps BOM inputs outside the
native comparison. Macro expansion, target resolution and production graph admission
require separate evidence.
[Whole-source comparison](../../../explorations/code-structure/test_rust_use_records.py)

### Lean 4

Header mode recognizes optional `module` and `prelude`, then `import` with supported
ASCII module names. With `module`, it accepts `public` then `meta` before `import`, and
`all` after `import` when `public` is absent.
The command range starts at the first modifier or `import` and ends at the module name.
The trailing line-comment case can commit at LF or EOF. Inline block or documentation
comments, raw CR and unsupported module names can still stop the observer.
The records carry name and command ranges.
Import flags and target resolution have no fields in this replay.

A standalone declaration fixture reads limited `def`, `theorem` and `axiom` forms.
It tracks simple namespace and section state to check the source context without
emitting parent records.
The fixed-Init module fixture additionally recognizes a single
`public def NAME : Nat := DECIMAL` after the supported Init header.
These fixtures carry name ranges.
Corpus-wide declaration extraction, attributes, docs, namespace containment, generated
entities, and resolved targets require separate evidence.
[Lean observer](../../../crates/fdu-core/src/content/content_code_metrics/lean_declarations.rs)
·
[Native header comparison](../../../explorations/code-structure/test_lean_native_oracle.py)

## What the Whole-File Checks Cover

- The Rust result covers 5,195 function names and name spans in 149 files.
  Complete function-item ranges have separate fixture evidence.
- The bounded Python scanner matched 5,335 of 9,646 declaration records in 450 files,
  including exact name, kind, parent and ranges.
  Coverage remains partial.
- The JavaScript project comparison used 373 `.js` and 165 `.mjs` files.
  All 1,234 matched declaration records are function implementations.
  The TypeScript comparison used 390 `.ts` and one `.mts` file.
  Its 785 matches are function records, and the three native generic arrows were all
  missing from the probe output.
  JSX and TSX have targeted fixtures, with no files of either extension in these two
  corpus measurements.
- The Lean corpus comparison matched all 2,782 import names and command spans in 508
  files. Declaration kinds and body grammar have narrower fixture evidence.

[Per-corpus native denominators and stop reasons](../research/evidence/code-structure-corpus-2026-12-04.md)

## Planned Graph Contract

The proposed shared entity record adds the source file and containment identity,
declaration and name coordinates, a capped signature prefix, attached docs, visibility,
modifiers, source-written decorators or attributes, and an overload count where
applicable. These attributes depend on what each language can establish from source.
The planned relationship kinds are `imports`, `extends`, `implements` and `uses_type`.
Each published edge will need source occurrence evidence and an independently qualified
outcome for target resolution.
[Entity fields and vocabulary](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#entity-model)
·
[Relationships and resolution](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#relationships)

| Language | Planned declaration kinds | Planned relationship sources |
| --- | --- | --- |
| Python | Classes, functions, methods, constructors, fields, module variables, type aliases | Imports, class bases and type annotations |
| JavaScript | Classes, functions, methods, constructors, fields, module variables | Imports, re-exports, dynamic imports, `require`, class bases |
| TypeScript | JavaScript kinds plus namespaces, interfaces, type aliases, enums and variants | JavaScript sources plus interface bases, `implements`, and type references |
| Rust | Modules, functions, methods, structs, enums, unions, traits, impls, type aliases, fields, variants, constants, macros | Use trees, module declarations, `extern crate`, supertraits, impls, derives and type references |
| Lean 4 | Namespaces, functions, theorems, axioms, structures, classes, inductive types, instances, type aliases, constructors, fields, variants, named syntax and macro declarations | Imports, structure and class bases, instance classes and declaration-signature type references |

The production graph writer, shared report and export capture, and cross-file link pass
are separately tracked.
Completeness and accuracy need evidence by language, dialect and facet.
A correct function-name projection or a structurally valid graph does not qualify other
entities or resolved edges.
Calls and cyclomatic complexity have separate design and measurement work.
[Delivery map](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#delivery-map)

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
