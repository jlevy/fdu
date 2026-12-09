# Code Structure Extraction by Language

FDU’s released CLI and libraries expose inventory and content metrics.
The scanner draft exposes batch metadata and explicit Python declaration exports.
Private Rust test observers, standalone parser probes, and diagnostic graph exports
qualify additional projections for the proposed structure analyzer.
The tables list the fields each tool produces and the comparisons that establish their
accuracy. [Graph extraction overview](graph-extraction.md) ·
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

## Current Native and Retained Evidence

The native candidates compare original source bytes with independent frontends, with a
separate denominator for each projection.
Exactness applies to those registered records; it does not qualify every entity or
relationship in the language.
The private retained Python path additionally exercises FDU’s verified read, content
commit and graph writer.
The draft batch API exposes the narrower metadata and explicit Python declaration
projections. The general `--analyze=graph` report and its relationship producers remain
separate delivery work.

| Language | Current measured projection | Whole-file evidence |
| --- | --- | --- |
| Python | Declaration kind, written name, lexical owner, complete declaration and name ranges, header boundary; separate imports and raw attribute projections | 9,646 declarations and 5,166 imports in 450 FDU and Metabrowser files; attributes cover the same declarations |
| JavaScript | Top-level declarations; nested named function and class identities; written imports and raw template spans | 4,957 top-level records and 14,916 named lexical entities in 538 Metabrowser files |
| TypeScript | JavaScript projections plus named interfaces, type aliases and enums | 1,491 top-level records and 2,260 named lexical entities in 391 tbd files; separate compiler originals supply enum positives |
| Rust | Complete function records, written use leaves, and non-associated type aliases with original ranges and lexical owners | 5,195 function records, 2,713 use leaves, and 39 aliases across 149 FDU and eza files |
| Lean 4 | Import names, command ranges and written `public`, `meta` and `all` flags | 2,782 imports in 508 Init/Data files; the separate body reference is described below |

JSX and TSX have additional whole-file cohorts: 12 Preact files, six Radix files, and
two TypeScript compiler files for enums.
Their receipts stay separate from the main JS/TS counts.
A positive witness in one dialect does not qualify another dialect.
[Corpus replay and dialect pins](../../../explorations/code-structure/native-frontends/README.md)

### Native Entity and Attribute Fields

| Language | Fields | Scope |
| --- | --- | --- |
| Python | Import kind, module, level, lexical owner, statement and alias ranges. Raw docstring slice and range, decorator expression ranges, and positional class base expression ranges. | Docstrings are the first plain string expression in a declaration suite. Decorator ranges start after `@`. Base ranges include starred arguments. Keyword arguments and resolved types are separate facts. |
| JavaScript | Named function and class declaration kind, decoded name, original identifier range, and enclosing projected declaration’s identifier start. | Includes nested declarations and named default exports. A method, expression, or anonymous declaration does not establish an owner. |
| TypeScript | JavaScript declaration fields plus interfaces, type aliases, and enums. | Each overload signature and implementation is a separate occurrence. Written source forms do not imply bindings or merge declarations. |

[Parser probe scope and replay](../../../explorations/code-structure/native-frontends/README.md)

### JavaScript Module Arrow Bindings

The separate projection records direct `var`, `let` and `const` bindings in the source
file’s statement list, including named-exported statements.
Every admitted name immediately initializes an arrow.
Records carry the decoded binding name, original name, arrow and body byte ranges,
declaration kind, and written `async` and export flags.
The source statement list establishes scope because some nested callbacks have no named
declaration owner.

Initializer parentheses, destructuring, nested arrows, callbacks and assignments stay in
the broader arrow census.
The five pinned JavaScript cohorts contain 320 admitted bindings across 946 originals.
The Preact tests cover excluded nested JSX bindings.
The separately pinned Preact demo supplies a positive module binding whose body contains
JSX inside a nested callback.
[Original-cohort checks](scanner-qa-runbook.md#javascript-module-arrow-bindings)

### JavaScript Class Expressions

Each written expression has an original byte range and may carry its own identifier, a
direct identifier binding, and an enclosing named declaration.
These attributes stay separate so an anonymous class bound to a named variable retains
its written spelling.
Bindings require the expression to be the immediate initializer of a `var`, `let`, or
`const` identifier. A class expression itself does not establish a named declaration
owner for descendants.

The independent references agree on 453 expressions across 945 frozen originals.
A separate projection matches every immediate written class-expression member.
It uses the start of the expression as the owner, which works for anonymous and nested
classes.
Each member has a kind, written key text and byte range, and static and computed
flags. The carrier preserves the expression range and optional internal name.
Static blocks retain their own ranges alongside the member list.
The original replay matches 2,961 members, 559 static blocks and all 837 zero-expression
files, including six members in two Preact JSX expressions.
An opt-in async facet records an authored boolean on each ordinary method while
retaining the same complete carriers and member records.
The four cohorts contain 2,325 such methods, including 43 async methods.
A method named `async` remains false; constructors, accessors and function-valued fields
have no method async facet.
Generator facts and TypeScript/TSX qualification remain separate work.
Broader binding resolution and public graph integration have separate qualification
work. [Class expression replay](scanner-qa-runbook.md#javascript-class-expressions)

### JavaScript Function Expressions

The authored occurrence record carries the expression, body, and `function` keyword
ranges, plus async and generator flags.
The internal name, direct identifier binding, and nearest enclosing named declaration
retain separate byte anchors.
Parentheses and other wrappers remain distinct from direct initializers.
Method syntax and arrows have their own counts.

Independent references agree on 10,806 authored expressions across 945 originals.
The projection describes written forms and lexical containment.
Binding resolution and public graph entities have separate qualification work.
[Function expression replay](scanner-qa-runbook.md#javascript-function-expressions)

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

### TypeScript Interface Members

The interface projection records every written immediate property, method, call,
construct and index signature on a named interface.
A record carries its interface’s identifier start, source ordinal, member range, written
key where present, optional and readonly flags, and written type range.
Keys retain original spelling, including the expression range inside a computed key.

An overload or a member of a repeated interface declaration keeps its own source
identity. Inherited and inferred members lie outside this projection.
Direct accessors have an explicit unsupported outcome.
The three pinned Git cohorts contain 5,036 member occurrences across 399 originals.
The separately pinned TypeScript 5.9.3 ES5 declaration library contributes 827 records,
including 70 construct signatures.
[Interface-member replay](scanner-qa-runbook.md#typescript-interface-members)

### TypeScript Enum Members

Written enum members carry the owning declaration identifier start, ordinal, original
member and key ranges, key spelling, and an optional initializer range.
Repeated names and members of distinct enum declarations remain separate records.
The independent references agree on the 1,483 member records across 399 pinned
originals, including the zero-member tbd and Radix cohorts.
Constant values, declaration merging, resolved targets and retained graph entities each
require their own comparison.
[Enum member replay](scanner-qa-runbook.md#typescript-enum-members)

### Plain TypeScript Class Expression Members

A separate opt-in native projection uses SWC Next 0.7.0 under the existing TypeScript
compiler syntactic profile.
TypeScript 5.9.3 and Oxc 0.95.0 independently extract the ordered carriers and immediate
written members from the same original bytes.
All 15 pinned TypeScript `classExpressions` originals match: 22 carriers, including five
named and five with no members, and 19 members.
Another 394 non-TSX originals qualify the zero-carrier cases.

Each member retains its original key bytes, range, kind, static/computed flags and
owning class-expression start.
Overload signatures remain separate occurrences.
Static blocks have separate spans; an unknown member shape retains its span and prevents
complete-member qualification.
Class declarations and constructor parameter properties do not add body members to this
projection.

A separate audit retains all 16 plain-TypeScript originals in the parent `classes`
directory: 14 files agree across all three parsers, one is jointly refused, and
`awaitAndYieldInProperty.ts` agrees between compiler and native while Oxc refuses it.
That original retains one carrier and four computed fields.
The audit keeps every original and its normalized frontend observations; it does not
extend the strict 409-file three-parser qualification.

A separate compiler-admission registry qualifies 622 pinned physical originals across
seven cohorts, including all 191 immediate `.tsx` originals in TypeScript’s JSX
conformance directory and the six Radix files.
Native and TypeScript agree on 606 projections (34 carriers and 33 members) and 16
whole-file refusals.
The 191-file TSX cohort contributes 176 projections, of which 175 contain no carriers,
and 15 matching refusals.
Oxc refusals and its lazy AST serialization failure remain separately pinned audit
observations. The compiler syntactic profile accepts the tested empty type arguments in
JSX, references, calls and other type-argument positions.
Native admission requires the corresponding retained empty AST node and pinned parser
diagnostic. Empty declaration parameters use a separate AST witness and diagnostic.
The profile still refuses empty generic arrows.
Generator declarations with a constructor-spelled key use the method kind on the
qualified original-byte controls.
This includes the tested escaped and quoted spellings and the async-generator form.
Whole-dialect admission, async and generator attributes, type resolution and public
graph delivery still have separate qualification requirements.
[TypeScript and TSX replay](scanner-qa-runbook.md#plain-typescript-class-expression-members)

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

### Python Written Type Aliases

The opt-in `--type-aliases` probe projects authored Python 3.12 `type` statements.
Each ordered record is
`[kind, written_name, parent, statement_span, name_span, written_rhs_span]`, with
`kind: type_alias` and half-open original UTF-8 byte spans.
Names keep their source spelling even when CPython normalizes the identifier.
The parent is the defining keyword of the nearest authored class or function, including
`async`; a module-owned alias has a `null` parent.
Compound suites preserve that owner.

The written RHS starts at the first syntax token after `=` and ends with the statement.
It preserves outer grouping, internal whitespace and comments, and excludes a trailing
semicolon or comment.
CPython’s independent tokenizer establishes this interval because its expression AST can
omit outer parentheses.
The existing type-parameter projection identifies alias parameters with the same
statement-start owner anchor.

The registered FDU and Metabrowser populations match all 190 aliases across 450 original
files, including all 377 zero-alias files.
The 1,807-file CPython Lib population yields 37 exact aliases in 1,787 admitted original
files, with 27 class or function owners and 20 matching refusals.
Compiler-admission controls cover Python 3.12 future directives and the expression
scopes inside type aliases, including eager comprehensions, generators, and lambdas.
Whole-file compiler checks outside these scopes remain separate.
Classic assignment aliases, resolved annotation references and public graph admission
require separate qualification.
The declaration, association and framed worker projections retain their existing forms.
[Written alias replay](scanner-qa-runbook.md#python-written-type-aliases)

### Python Bindings and Private Retention

Base lookup and target identity have separate proofs.
Ruff and CPython agree on all 832 bases in 377 FDU, Metabrowser and Pydantic files: 779
simple names, 26 dotted receivers and 27 subscriptions.
The root lookup, ordered normalized segments and original subscription envelope do not
imply a resolved compound target.
The larger CPython Lib comparison grades 12,515 supported bases, keeps 72 dynamic
receivers explicit, and pins 20 refused files within its 1,807-file inventory.

The same-file comparison qualifies 268 links to an earlier direct class among the 832
bases; CPython Lib adds 2,931 such links.
A separate imported-class proof qualifies 36 links through a preceding unique `from`
import.
Re-exports, dynamic attributes, multiple source roots and broader loader behavior
remain separate work.
[Binding, same-file and imported-class evidence](scanner-qa-runbook.md#python-class-base-binding-evidence)

The private retained producer keeps declarations and bases from verified original bytes
under the same revision and producer lease.
Its JSON Lines graph uses real report file keys from the same immutable Index.
Across 450 FDU and Metabrowser files it emits 1,410 file-owned classes and all 712 base
occurrences, including 149 resolved same-file `inherits` edges.
Nested classes and functions remain in the declaration capture but are outside this
graph’s node selection.
Unresolved and ambiguous bases keep their original expression text, range, ordinal and
binding outcome.

The separate retained import-facts draft adds normalized binding, imported name, module,
relative level and original import-item ranges, together with eligible direct class
anchors. Its FDU capture contains 44 import witnesses and 479 eligible class
declarations; Metabrowser contains 213 witnesses and 927 declarations.
These 257 witnesses retain inputs for a later cross-file join.
Resolving graph edges also requires qualifying import roots, the target inventory and
target classes within the same capture.
[Retained declaration, graph and import-fact checks](scanner-qa-runbook.md#retained-python-declaration-handoff)

The private authored-base target comparison joins direct `from` imports to eligible
class declarations in the same immutable source inventory.
It carries the original base range and ordinal, the written alias and module request,
and the target module name, captured file key and declaration start byte.
A link also names the two module vertices in the cycle record.
The reference expects 22 direct links across 502 base occurrences in the pinned FDU
package and Metabrowser import roots.
The link records authored declaration identity and leaves runtime availability
unassessed.
[Authored base target replay](scanner-qa-runbook.md#python-authored-base-targets)

### JavaScript and TypeScript Relationship Proofs

These standalone comparisons retain authored occurrences and exact byte anchors.
They are independent of the private Python graph writer.

| Projection | Measured evidence | Boundary |
| --- | --- | --- |
| JavaScript ESM declaration targets | 1,594 links in Metabrowser and one named-class target in yocto-queue | Finite relative paths and eligible named declarations; namespace imports, remote re-exports, star forwarding and runtime evaluation need other evidence |
| CommonJS calls and paths | 819 written calls in 392 ESLint files; 664 relative source paths | Wrapper binding evidence and default-loader path discovery do not establish the runtime value of `require`; bare-package lookup is separate |
| CommonJS exports | 394 assignments, 799 object members and 175 unique lexical anchors in those ESLint files | Authored assignments and local declarations; receiver mutation and final runtime exports are not inferred |
| JavaScript class heritage | 199 written extensions and nine local class anchors across 407 original ESLint, Node and Preact files | The finite declaration lookup stays in the same source or block statement list. Original ranges and declaration order keep later and self references explicit. Runtime superclass values and broader lookup need separate evidence. |
| TypeScript relative module paths | 1,486 relative targets among 2,550 written occurrences in 391 tbd files; three Radix TSX targets | Pinned Bundler resolution over the admitted inventory; package lookup and project configuration need other evidence |
| TypeScript heritage | 693 references in 400 originals: 106 class extensions, three implementations and 584 interface extensions | Written occurrence and type-argument ranges; target resolution is separate, and every original reference in this cohort is an identifier |
| TypeScript alias RHS references | 1,618 occurrences across 403 originals, including a separate zero witness | Own parameter constraints/defaults and annotations outside alias bodies are separate projections |
| TypeScript alias targets | 39 alias-parameter identities and a separate 1,057 direct same-source type targets | Direct targets comprise 888 interfaces, 167 aliases and two enums; class targets have fixtures but no corpus positives |

The direct type-target comparison retains 561 explicit exclusions.
Qualified names, imports, nested or type-local scopes, declaration merges and
conflicting source bindings need further qualification.
The compiler’s isolated one-file host supplies binding expectations; it does not resolve
a project or prove semantic validity.
[ESM and TypeScript checks](scanner-qa-runbook.md#javascript-esm-declaration-targets) ·
[TypeScript path comparison](../../../explorations/code-structure/compare_typescript_relative_targets.mjs)
· [CommonJS checks](scanner-qa-runbook.md#commonjs-written-calls)

### Rust

The standalone Syn candidate agrees with the pinned rust-analyzer reference on all 5,195
complete function records across 149 original FDU and eza files.
Records contain item, name and parameter ranges, either a body or semicolon range, and
the nearest source-file, module, impl, trait or function owner.
Methods, nested items and conditionally compiled syntax remain in the denominator.
Macro token-tree contents and expansions are excluded.

The earlier bounded observer checks names and raw-identifier spelling; its small
complete-item fixtures are not the evidence for these native corpus envelopes.
Broader declaration kinds, signature type references, resolved use targets and
production admission still need separate qualification.
[Rust name observer](../../../crates/fdu-core/src/content/content_code_metrics/rust_tokens.rs)
· [Native function records](scanner-qa-runbook.md#rust-function-names-and-records)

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

#### Written Non-Associated Type Aliases

The opt-in Rust probe emits one `type_alias` per written `type` item that has a
right-hand side. Each row contains the written identifier and raw-identifier flag, the
item and name spans, the right-hand side and semicolon spans, and spans for explicit
visibility, generic parameters and the where clause when present.
The nearest source file, module, function, impl, or trait supplies the lexical owner.
All spans are half-open UTF-8 byte ranges in the submitted source.
The name span excludes the `r#` prefix, which is recorded by the flag.

Whole-file comparison against pinned rust-analyzer matched 39 aliases in 21 of 149 FDU
and eza files. The other 128 originals contain zero records.
The reference separately counts 26 associated aliases.
A foreign type declared inside an extern block has no right-hand side or associated
owner, so it has its own category.

Rust permits a free alias’s where clause before its right-hand side.
The pinned rust-analyzer and rustfmt accept a clause after the right-hand side, but
rustc 1.100.0 rejects that placement for free aliases.
The alias admission profile preserves the raw reference outcome separately and refuses
the source. Associated types have a separate syntax rule.
Macro expansion, type target resolution, and production graph emission still need
evidence. [Rust alias QA](scanner-qa-runbook.md#rust-written-type-aliases)

### Lean 4

The header observer and pinned Lean parser agree on all 2,782 import occurrences in 508
original Init/Data files, including name and command ranges and written flags: 1,326
`public`, ten `meta` and 190 `all` occurrences.
These flag populations can overlap.
The command range starts at the first modifier or `import` and ends at the module name.
The replay checks the complete header; it does not resolve imported modules or extract
the declarations in their bodies.
[Native header comparison](../../../explorations/code-structure/test_lean_native_oracle.py)

A separate body reference compares Lean’s full syntax traversal with source-bound
`.ilean` metadata for 90 direct `def` and `theorem` declarations across four pinned
originals. It checks declaration identity and name selection ranges.
This is an independent reference comparison, not FDU body extraction.
Body and signature spans, other declaration kinds, command wrappers, generated entities
and Mathlib remain outside that proof.
[Body corpus](../../../explorations/code-structure/fixtures/lean-native/body-corpus.json)
·
[Native comparison and exclusions](../../../explorations/code-structure/test_lean_native_oracle.py)

The bounded FDU declaration fixtures cover limited `def`, `theorem` and `axiom` forms,
with simple namespace/section context and one fixed-Init public definition.
They do not establish corpus-wide extraction of body declarations, attributes,
documentation or resolved relationships.
[Lean observer](../../../crates/fdu-core/src/content/content_code_metrics/lean_declarations.rs)

#### Native Direct Declaration Candidate

The opt-in Lean 4.36.0 parser candidate projects a direct `def` or `theorem` as a kind,
written name, original byte span, written namespace grouping, and displayed written
qualified name. It runs with the release’s fixed `Init` parser environment.
The pinned four-file comparison matches all 90 ordered records with the native syntax
and `.ilean` reference.
Parsed `Name` components govern how nested and qualified scopes close.
Written grouping preserves source labels and quoting, including when a qualified close
removes only part of a group.
The declaration candidate parses with Lean’s normal CRLF handling and validates each
selected position back against the original file.
It reconstructs written names and namespace prefixes from original slices, including
newlines inside quoted identifiers.

On 508 original Init/Data files, 487 sources provide 21,545 emitted declarations with
exact independent name, kind, and byte-span evidence.
The other 21 need parser context beyond fixed `Init`. The `.ilean` definition reference
provides selection spans, while its `decls` map alone omits some written declarations.
The compiler’s normalized name is separate from the written name, particularly for
private visibility, `_root_`, and quoted identifiers.
The metadata does not verify written namespace grouping on the larger corpus.
Wrapper and mutual declarations, resolved links, and installed graph emission need
separate qualification.
[Native Lean declaration QA](scanner-qa-runbook.md#lean-native-declaration-candidate)

### Remaining Language Coverage

| Language | Categories still requiring qualification or implementation |
| --- | --- |
| Python | Module variables and type-alias entities; annotation-reference targets; decoded documentation; broader compound and imported-base resolution; Python 3.13 type-parameter defaults |
| JavaScript | General arrow bindings and public graph entities for function expressions and class-expression members; wider declaration/body envelopes and signature attributes; cross-scope and cross-file inheritance targets and broader package/re-export linking |
| TypeScript | JavaScript gaps plus namespace extraction and retained enum and interface member entities; annotation references beyond alias RHS; qualified, merged, imported and type-local targets |
| Rust | Other declaration kinds including associated types and foreign type declarations, signature and type relationships, use targets, and production graph emission |
| Lean 4 | FDU body extraction beyond limited fixtures, declaration kinds beyond the native reference’s direct definitions/theorems, imported targets and source relationships |

Across languages, public graph requests, persistence, report/export equivalence on all
three surfaces, worker packaging and resource bounds, and production performance have
separate gates.
The measured records above do not imply those delivery gates have passed.
[Exactness and delivery plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#exactness-delivery)

## Historical Bounded Scanner Projections

These observers remain useful for lexical and read-schedule controls.
Their restricted grammars and historical recall figures do not describe the native
candidates above.

| Language | Entity or occurrence kinds | Fields produced | Relationship evidence |
| --- | --- | --- | --- |
| Python | Class, function, asynchronous function | `kind`, source-spelled `name`, `parent`, declaration `span`, `name_span`, `header_end` | Lexical containment by parent declaration. The diagnostic graph joins entities to their files. |
| JavaScript | Named top-level function, including supported generators. The shared probe also recognizes its bounded generic-arrow form when the selected source grammar permits it. | Function `kind`, `name`, identifier `start` and `end`, `group`, `role`. Arrow records contain `kind`, `name`, `start` and `end`. | The prototype emits top-level declarations. Oxc independently supplies native import expectations. |
| TypeScript | Named top-level function signature, implementation or supported generator, and a bounded generic arrow assigned to a simple `const` or `let` name | Same as JavaScript. `role` distinguishes overload signatures from implementations. `group` is the source byte of the first name in the adjacent overload group. | Same as JavaScript. Type-only import and re-export statements can be tagged in the native expectation. |
| Rust | Function-name occurrence. A separate bounded fixture observer emits a complete function item. | Name range and `raw` flag. Complete-item fixtures carry `item`, `name`, `parameters` and `body` ranges. | The corpus associates each function name with its source file. Methods and nested functions count as function names. |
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
Neither bounded declaration probe grades type relationships, references or import
resolution.
[Native import oracle](../../../explorations/code-structure/collect_js_ts_import_oracle.mjs)

### Historical Whole-File Measurements

- The Rust result covers 5,195 function names and name spans in 149 files.
  This is the bounded name observer; the separate native candidate now qualifies
  complete envelopes as recorded above.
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
- The Lean header comparison reached all 2,782 import names and command spans in 508
  files. The current flag comparison and separate native body reference are recorded
  above.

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
