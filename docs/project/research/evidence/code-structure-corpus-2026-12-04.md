# Whole-Source Scanner Results

The fixture tests isolate syntax rules.
This pass checks how often those rules still produce a complete answer in real projects,
where an unsupported construct near the top of a file can hide many valid records later
in the file. The completed native comparisons use original whole inputs on both sides.
They keep facts after a scanner stop in the native denominator and count native
rejections separately.

## Results

An exact file reached EOF and matched every fact in the stated projection.
The parenthetical count requires at least one native fact.
Missing and extra facts compare original half-open byte spans on all native-accepted
files, including partial reads.

| Projection and corpus | Files | Input bytes | Exact files (with facts) | Native rejections | Matched / native facts | Missing | Extra |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Rust function names, FDU core | 83 | 5,548,485 | 83 (80) | 0 | 4,507 / 4,507 | 0 | 0 |
| Rust function names, eza | 66 | 651,242 | 66 (61) | 0 | 688 / 688 | 0 | 0 |
| Python declarations, Metabrowser | 269 | 5,188,292 | 67 (43) | 0 | 1,431 / 5,745 | 4,314 | 0 |
| Python declarations, FDU | 181 | 3,369,032 | 78 (70) | 0 | 811 / 3,901 | 3,090 | 0 |
| JavaScript template spans, Metabrowser | 538 | 15,260,935 | 170 (87) | 0 | 10,464 / 62,838 | 52,374 | 0 |
| TypeScript template spans, tbd | 391 | 4,755,522 | 85 (29) | 0 | 1,983 / 24,279 | 22,296 | 0 |
| TypeScript declarations, tbd | 391 | 4,755,522 | 220 (112) | 0 | 785 / 1,491 | 706 | 0 |

The TypeScript rows measure different facts on the same input.
The declaration and template probes use distinct scanner implementations.
These counts describe their source projections and do not measure calls, bindings,
cyclomatic complexity, or graph completeness.

### Rust Function Names

The observer matched both trees on Rust-analyzer’s unexpanded `FN` nodes, including
methods, nested items, and conditionally compiled items.
Macro token-tree text and macro expansion are outside the projection.
A raw name excludes the `r#` introducer from its identity span.
All 149 files had identical observations, stop state, and per-line and total metrics
across nine chunk and window settings and matched the corresponding empty sink.
Rustfmt provided a separate syntax check.
Full function envelopes have a separate fixture replay.

### Python Declarations

CPython AST and tokenizer projections compared class, function, and asynchronous
function identities, parents, name spans, and declaration and header ranges.
The observer stopped in 305 files at an unsupported header.
The first stop involved a bare keyword-only separator in 131 files, a simple default
literal in 66, an ellipsis in 46, and a variadic parameter in 26. These frequencies can
guide fixture selection.
Each complete source had identical observations and counters in the two read schedules,
and its counters matched the corresponding empty sink.
A repeated run reproduced the two comparison JSON files byte for byte.

The retained receipts separate declaration kinds.
FDU’s Python scope has no native asynchronous-function denominator.
Every matched record includes its original ranges and parent.

| Python Corpus | Classes | Functions | Asynchronous Functions |
| --- | ---: | ---: | ---: |
| FDU | 160 / 488 | 651 / 3,413 | No native instances |
| Metabrowser | 463 / 927 | 891 / 4,044 | 77 / 774 |

### JavaScript and TypeScript Templates

The shared-classifier candidate compared template delimiters, replacement delimiters,
and raw template spans to Oxc.
It emitted no extra facts in the two corpora.
Source context stopped observation in 674 files.
The first stops were an angle token in 415 files, a root slash in 245, a hashbang in 8,
a slash within a replacement in 5, and unverified template context in 1. An unfinished
outer template can discard earlier boundary facts.
Of the 74,670 missing native spans, 24 end at or before the first stop offset.

The JavaScript corpus includes 161 application source files outside the vendor
directory, 112 vendored assets, and 265 DOM tests.
Those groups respectively matched 1,437 of 11,568, 762 of 18,807, and 8,265 of 32,463
native template facts.
All files agreed between the two replay schedules and the corresponding empty sink.

### TypeScript Declaration Prototype

The standalone probe compared top-level named functions and generic variable arrows.
The comparison also checked the role and grouping of matched function overloads.
Of the 171 incomplete files, 148 stopped at function syntax outside the prototype’s
top-level form, 22 at increment or decrement slash context, and one at a JSX expression
child. One missing declaration ended before the stop.
The project replay counted incomplete outputs and retained records separately from the
fixture-only exactness tests.

### Prototype Regression Found by the Manual Run

The portable prototype replay extended the declaration check to the 538 JavaScript files
in Metabrowser. It found five false names at top-level generator declarations.
The prototype interpreted the `*` between `function` and the identifier as the name.
The corrected scanner accepts the generator marker at that point and requires a real
name and parameter-list opener.
In the same 538 files, all five false spans disappeared and five native names matched.
The two TypeScript projections held their prior counts.

| Prototype Corpus | Full Files | Partial Files | Matched / Native Declarations | Matched / Native Raw Template Spans | Extra Spans |
| --- | ---: | ---: | ---: | ---: | ---: |
| Metabrowser JavaScript | 183 | 355 | 1,234 / 4,957 | 5,332 / 20,946 | 0 |
| tbd TypeScript | 220 | 171 | 785 / 1,491 | 3,225 / 8,093 | 0 |

Full files in this table reached EOF. The report retains exact facts and unmatched facts
per file and facet. Its raw-template row is from the standalone prototype.
The shared-classifier template comparison above also projects delimiter and replacement
spans.

### Independent JavaScript and TypeScript Declaration Check

The TypeScript Compiler API 5.9.3 and Oxc 0.95.0 agreed on all 4,957 JavaScript and
1,491 TypeScript declaration records across the same 929 original files.
Both source manifests matched the earlier replays.
There were no rejected files or differences in names, byte ranges, overload groups or
roles. This projection covers top-level named functions and directly initialized generic
arrows. The separate scanner comparison still found 3,723 missing JavaScript and 706
missing TypeScript declarations.

Fixture controls cover asynchronous and nested forms, escaped and non-BMP names,
overload boundaries, and the JSX/TSX grammar decision.
The two frontends can disagree on dialect admission.
For example, TypeScript accepts JSX in a `.js` file where Oxc’s extension selection
rejects it. The corpus result covers the frozen inputs and projection.
Use independent labels and separate corpora to qualify more dialects, nested records,
attributes and relationships.
[Declaration cross-check procedure](../../guides/scanner-qa-runbook.md#javascript-and-typescript)

### Lean Import Headers

Lean 4.36.0 parsed all 508 files under `Init/Data`, totaling 7,043,301 bytes, for import
names and command ranges.
The scanner matched 1,875 of 2,782 native import spans and emitted no extra spans.
It reached EOF in 64 header-only inputs, matched the full import header in another 313,
and had partial header evidence in 131. No native header was rejected.
All files agreed across three read schedules and matched the corresponding empty sink.

The scanner commits an import at the line ending or EOF. An unsupported trailing comment
can therefore stop recognition after the import tokens without committing the import.
The initial comparison flagged this in four files.
The report records both the diagnostic byte and the start of the unverified line.
All 907 missing imports remain in the native denominator, including the four on those
stopped lines. Missing imports on earlier confirmed lines and false spans still fail the
comparison.

Lean module bodies can depend on syntax installed by imports.
They have their own qualification scope.

### Trailing Line Comments

The next QA iteration used the classifier’s line-comment signal to keep a pending import
until LF or EOF. A trailing line comment on an import no longer discards the command and
the rest of its header.
Inline block and documentation comments, unsupported commands and raw CR retain their
existing refusal cases.

Replaying the same 508 original files recovered 16 import occurrences.
The match count rose from 1,875 to 1,891 of 2,782, with 891 missing and zero false
spans. Three more files had exact headers, raising that count from 313 to 316. The 64
header-only sources and all empty-sink and chunk controls were unchanged.
The local replay reconstructed the native sets from the earlier hosted spans, including
the missing spans. The hosted Lean job reruns the independent parser.

## Python File Ownership and Containment

The runbook translated the two original Python observer receipts into diagnostic graph
JSON and JSON Lines.
It used planned root-relative UTF-8 file keys and reconstructed source parents from the
emitted graph before comparison with CPython.
Both transports passed the structural and cross-record checks.

| Python Corpus | File Nodes | Directory Nodes | Exact / Native Declarations | Missing | False or Wrong Parent |
| --- | ---: | ---: | ---: | ---: | ---: |
| FDU | 181 | 47 | 811 / 3,901 | 3,090 | 0 |
| Metabrowser | 269 | 24 | 1,431 / 5,745 | 4,314 | 0 |

Changing a nested declaration’s parent to its file left valid graph references.
The independent native comparison caught the changed parent.
Both original graphs have complete transports and partial source coverage.
The diagnostic producer only exercises file ownership, declaration containment and
source ranges. It does not supply production capture tokens, imports, calls or other
edges.

## Rust Function Records

The same pinned rust-analyzer and rustfmt runs supplied complete native records for
5,195 function items across the original 149 files.
Each record includes declaration, identifier and parameter-list byte ranges, and a body
or semicolon range. The lexical owner is the nearest source file, module, impl, trait or
enclosing function syntax node.
The Rust corpus includes 5,098 bodies and 97 semicolon declarations.
The syntax owners distinguish 2,210 methods from 2,985 other functions, including 31
nested functions whose closest owner is another function.
The historical FDU name receipt agrees on all 5,195 original name records.

The native receipt establishes the denominator for a subsequent scanner replay.
Full-item, ownership and relationship parity each need their own comparison.
[Replay procedure](../../guides/scanner-qa-runbook.md#rust-function-names-and-records)

## Native JavaScript and TypeScript Import Occurrences

Oxc accepted every file in the two pinned snapshots.
The reference records keep the module specifier’s original quoted span and raw spelling
alongside its decoded value.
String-literal dynamic imports have their own denominator.
These runs count written references and leave FDU extraction and target resolution
unmeasured.

| Corpus | Files Accepted | Static Imports | Export-From | Literal Dynamic Imports |
| --- | ---: | ---: | ---: | ---: |
| Metabrowser JavaScript | 538 | 1,202 | 4 | 76 |
| tbd TypeScript | 391 | 2,487 | 14 | 49 |

The TypeScript projection marks 243 statement-level type-only occurrences.
Computed dynamic imports, type queries and `require` calls are outside this projection.
The same manifests as the declaration and template runs identify the original source
bytes.

## Hosted Follow-up on Python and Lean

The hosted checks ran pull request #303 at head ffcb28ef with test merge 7285d8eb. Both
Python corpus manifests and all source digests matched the original run.
All 2,242 previously exact records survived, and the two read schedules and empty-sink
metrics agreed on every file.

| Python Corpus | Exact Files | Exact Declarations | Missing | Extra or Wrong Range or Parent |
| --- | ---: | ---: | ---: | ---: |
| FDU | 121 / 181 | 1,737 / 3,901 | 2,164 | 0 |
| Metabrowser | 151 / 269 | 3,287 / 5,745 | 2,458 | 0 |
| Both | 272 / 450 | 5,024 / 9,646 | 4,622 | 0 |

| Python Corpus | Classes | Functions | Asynchronous Functions |
| --- | ---: | ---: | ---: |
| FDU | 225 / 488 | 1,512 / 3,413 | No native instances |
| Metabrowser | 714 / 927 | 2,333 / 4,044 | 240 / 774 |

The added forms include positional-only, keyword-only and variadic parameter markers and
ellipsis in supported annotation and default expressions.
Unsupported headers still stopped 177 files, and the declaration cap stopped one.
The full projection therefore remains below target.
[Hosted CPython comparison](https://github.com/jlevy/fdu/actions/runs/47302824607)

The Lean observer matched all 2,782 import names and command spans in the 508 pinned
files. It completed 68 header-only files and verified the full import header before a
body stop in the other 440. No import occurrence was missing or extra.
The comparison covers source names and spans.
Modifier flags, resolved targets and module bodies have separate projections.
[Hosted Lean comparison](https://github.com/jlevy/fdu/actions/runs/47302824521)

### Python Callable Follow-up

Draft head 36a22da5, tested in stack merge b4fd828f, added supported Callable annotation
argument lists and checked compiler-rejected parameter bindings.
The same original manifests produced 5,335 exact declarations out of 9,646. All
schedules and empty-sink metrics agreed.
The emitted facts matched their native identities, spans and parents.
There were 154 partial files and 4,311 missing records.

| Python Corpus | Exact Files | Exact Declarations | Missing |
| --- | ---: | ---: | ---: |
| FDU | 127 / 181 | 1,800 / 3,901 | 2,101 |
| Metabrowser | 169 / 269 | 3,535 / 5,745 | 2,210 |
| Both | 296 / 450 | 5,335 / 9,646 | 4,311 |

Of the remaining first stops, 55 are string or bytes defaults, 38 are numeric defaults,
20 are Python 3.12 type-parameter lists, 18 are tuples and 15 are quoted annotation or
class-base arguments.
Seven have other unsupported forms.
One file hit the 128-declaration observer limit.
Ten files contain over 128 native records.
Keep capacity controls separate from full-source qualification.
[Hosted CPython follow-up](https://github.com/jlevy/fdu/actions/runs/47305149036)

The same draft retained all 2,782 exact Lean header records and added a native fixture
for adjacent qualified keyword names.
[Hosted Lean follow-up](https://github.com/jlevy/fdu/actions/runs/47305149043)

## Native Parser Trials

The standalone parser candidates preserve the original Python, JavaScript and TypeScript
source inventories. The same bytes go to each probe and its reference frontend.
These trials compare emitted records including source spans, containment where
projected, and record order.
They require every input to finish.

| Probe and original corpus | Files | Exact declarations | Exact written imports | Exact raw template spans |
| --- | ---: | ---: | ---: | ---: |
| Ruff parser 0.0.23, Python in FDU | 181 | 3,901 / 3,901 | 1,670 / 1,670 | — |
| Ruff parser 0.0.23, Python in Metabrowser | 269 | 5,745 / 5,745 | 3,496 / 3,496 | — |
| Oxc 0.159.0, JavaScript in Metabrowser | 538 | 4,957 / 4,957 | 1,282 / 1,282 | 20,946 / 20,946 |
| Oxc 0.159.0, TypeScript in tbd | 391 | 1,491 / 1,491 | 2,550 / 2,550 | 8,093 / 8,093 |

Python uses CPython 3.12.13 for declaration and import facts.
JavaScript and TypeScript use TypeScript 5.9.3 alongside the Oxc 0.95.0 reference for
top-level declarations and written imports.
Raw template spans also have hand-labelled fixtures.
The table covers the registered projections.
Wider JavaScript and TypeScript nesting and entity kinds, declaration attributes,
resolved relationships, and production graph and performance parity require separate
evidence.
[Probe replay](../../../../explorations/code-structure/native-frontends/README.md)

## Source and Tool Pins

Each corpus includes regular tracked files with the selected source extension.
No outside source is vendored for this pass.

| Source | Scope | Commit |
| --- | --- | --- |
| [FDU](https://github.com/jlevy/fdu) | Rust under `crates/fdu-core/src`; Python under `crates/fdu-py/python/fdu`, `explorations`, `tests` and `scripts` | `f400fc843e329301ba5c3e252a4afa2762ec5427` |
| [eza](https://github.com/jlevy/eza) | Rust under `src` | `0e544f764cfd8e774f5c602a690d677bc3f15315` |
| [Metabrowser](https://github.com/jlevy/metabrowser) | Python under `src/metabrowser`; JavaScript under `src/metabrowser` and `tests/dom` | `0047ed0abd7037421d2295b3165a7b24de5b912f` |
| [tbd](https://github.com/jlevy/tbd) | TypeScript under `packages/tbd` | `0006467fa4533d20aed5640b4cb396cb7d7ff204` |
| [Lean](https://github.com/leanprover/lean4) | Lean under `src/Init/Data` | `611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9` |

FDU and tbd use MIT, eza uses EUPL-1.2 with additional source attributions, Metabrowser
uses AGPL-3.0 with per-asset notices, and Lean uses Apache-2.0. The reference frontends
are CPython 3.12.13, Oxc 0.95.0, Rust-analyzer 0.3.3049 (`682a84e95b`) with rustfmt
1.11.0 (`0ef1bc3860`), and Lean 4.36.0. The first results table uses the FDU pin above
except for the shared JavaScript and TypeScript template candidate at local experimental
commit `6862c7c73bca1182a3958ee58f19f80b4d72d177`. The later prototype regression table
uses the generator fix at `c5e09d4194872ec5bbbc8cb1dd4b7071f9175819`, which includes the
original-file diagnostics and corpus driver.

Use the ignored Python library test and
[corpus driver](../../../../explorations/code-structure/compare_python_corpus.py) to
replay the pinned Python trees.
Build the FDU library test target, then pass the resulting test executable as
`--observer`. The driver exports regular Git blobs, prints the summary, and writes
per-file comparisons outside the checkout.

The [native Lean workflow](../../../../.github/workflows/lean-native.yml) checks the
release archive digest before running the native adapter and corpus replay.
The
[scanner plan](../../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#tier-3-external-corpora)
defines the separate fixture, corpus accuracy, and speed gates.

The [scanner QA runbook](../../guides/scanner-qa-runbook.md) gives the post-merge replay
procedure and the evidence to retain.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
