# Code Structure Acceptance Evidence

Use this matrix to decide which extraction capabilities can be enabled in FDU. Each
result names its candidate, independent reference, input denominator, and compared
fields. An exact probe result qualifies that projection over the recorded inputs.
Production graph acceptance requires the same records through the shared engine and its
public surfaces. [Scanner QA runbook](../guides/scanner-qa-runbook.md)

## Language Comparisons

| Language and projection | Pinned reference | Verified result and replay |
| --- | --- | --- |
| Rust function declarations and authored use leaves | rust-analyzer 0.3.3049 with rustfmt 1.11.0 syntax guard | Syn 2.0.119 matched 149/149 FDU and eza originals for 5,195 complete function records, including item, name, parameter, body or semicolon spans and lexical owner. The separate use-leaf projection matched 149/149 originals and 2,713 ordered records. [Function replay](https://github.com/jlevy/fdu/actions/runs/47335830100) · [Use replay](https://github.com/jlevy/fdu/actions/runs/47357034743) |
| Python written declaration attributes | CPython 3.12.13 AST and tokenizer | Ruff-based extraction over verified bytes matched 181/181 FDU and 269/269 Metabrowser originals and all 9,646 declaration records in the attribute projection. It checks raw documentation, decorator expressions and positional bases. [Verified-source replay](https://github.com/jlevy/fdu/actions/runs/47357034743) |
| Python supervised compile admission | CPython 3.12.13 direct compilation of verified original bytes | The private Rust supervisor matches all 2,257 FDU, Metabrowser and CPython Lib originals, with 2,240 admissions and 17 refusals. All returned byte counts and SHA-256 receipts match. Graph capture eligibility and installed extraction require separate evidence. [Compiler admission QA](../guides/scanner-qa-runbook.md#python-compiler-admission-and-extraction) |
| Python authored class base binding | CPython 3.12.13 compiler, symbol table and source-file finder | The same-file and imported projections compare all 832 base outcomes on 377 FDU, Metabrowser and Pydantic originals. The configured import-root trial has 36 cross-file links. The distinct CPython library census covers 1,807 originals and preserves refusals. [Binding and corpus replay](../guides/scanner-qa-runbook.md#python-class-base-binding-evidence) |
| Python retained private graph | CPython 3.12.13 AST, symbol table and source-file finder for the relevant projections | Both literal wire encodings agreed with the independent qualifier over five capture revisions, including a frozen read after mutation. The fixture has three initial files, eight nodes and one inheritance occurrence. The edited and deleted exports retain the checked binding outcomes in the wire edge. [Literal graph replay](https://github.com/jlevy/fdu/actions/runs/47477679289) · [Checked-negative edge replay](https://github.com/jlevy/fdu/actions/runs/47482277642) |
| JavaScript authored entities | TypeScript 5.9.3 Compiler API with registered dialect options | Native Oxc 0.159.0 and SWC Next 0.7.0 matched the complete authored entity projection on 538/538 Metabrowser originals, including 83 files with zero entities. The receipt checks 14,916 entity kinds, names, byte ranges and lexical owners. [Original entities replay](https://github.com/jlevy/fdu/actions/runs/47463568386) |
| JavaScript direct ESM declaration targets | TypeScript 5.9.3 Compiler API and Node 24.18.0 syntax guard | The direct relative-source projection compares 538 Metabrowser and two yocto-queue originals, including 1,594 named links in Metabrowser. It keeps original module-literal and declaration anchors. [ESM replay and controls](../guides/scanner-qa-runbook.md#javascript-esm-declaration-targets) |
| TypeScript authored entities | TypeScript 5.9.3 Compiler API with registered dialect options | The same Oxc and SWC candidates matched 391/391 tbd originals and 2,260 ordered entities. The denominator includes 84 files with zero entities. [Original entities replay](https://github.com/jlevy/fdu/actions/runs/47463568386) |
| TypeScript interface and enum members | TypeScript 5.9.3 Compiler API, isolated syntax profile | Complete ordered member rows matched across 404/404 tbd, Radix, compiler, VS Code and declaration-library originals, including accepted empty rows. The comparison checks admission, owners, kinds, flags, names, and retained byte ranges. [Member replay](https://github.com/jlevy/fdu/actions/runs/47477784388) |
| TypeScript parser admissions | TypeScript 5.9.3 syntactic source-file diagnostics | The 365-case matrix crosses written bindings, class constructor names and index parameters with five filename types. Raw SWC matched 333/365 admissions, with 15 extra admissions and 17 extra refusals. The adapted SWC candidate matched all 365 fixtures, including 140 refusals. It also matched all 3,520 authored entity records on 404/404 pinned originals. [Raw admission](https://github.com/jlevy/fdu/actions/runs/47477784388) · [Adapted admission and entity replay](https://github.com/jlevy/fdu/actions/runs/47482316305) |
| TypeScript and TSX class-expression members | TypeScript 5.9.3 isolated compiler syntax and original AST | The opt-in SWC Next profile matches 606 projections and 16 refusals across 622 registered originals, including 34 carriers and 33 members. A separate 406-source generator constructor matrix recovers 120 agreements in both member and entity projections. The strict frontend retains its original answers. [Class-expression QA](../guides/scanner-qa-runbook.md#plain-typescript-class-expression-members) |
| TypeScript alias and heritage references | TypeScript 5.9.3 Compiler API, isolated source inventories | The alias cohort checks 1,618 reference occurrences across 403 originals, including the explicitly empty witness, with five qualified direct cross-file type targets. The separate heritage projection compares 693 written occurrences across 400 originals. [Imported type replay](../guides/scanner-qa-runbook.md#typescript-imported-type-declaration-targets) · [Heritage replay](../guides/scanner-qa-runbook.md#typescript-heritage-references) |
| Lean import headers | Lean 4.36.0 official parser | Exact on 508/508 original Init/Data sources and 2,782 written import records. [Header replay](https://github.com/jlevy/fdu/actions/runs/47434138877) |
| Lean direct authored definitions and theorems | Lean 4.36.0 syntax and shipped `.ilean` declaration metadata | Native references agree on 48 definitions and 42 theorems in four originals. The bounded FDU observer stops at `module` in all four, with 0 matched, 90 missing, and 0 extra. [Native body reference](https://github.com/jlevy/fdu/actions/runs/47335940815) · [FDU observer replay](../guides/scanner-qa-runbook.md#lean-declaration-bodies) |
| Lean direct declaration candidate | Lean 4.36.0 official parser and independent source-bound `.ilean` selections | Four originals and 90 ordered records match. Another 508-file replay matches 21,545 written name, kind and byte-span facts on 487 accepted originals, including 115 zero results. A separate 40-source newline matrix has 21 admissions, 19 refusals and 47 exact records. Imported grammar and the installed producer remain open. [Native declaration QA](../guides/scanner-qa-runbook.md#lean-native-declaration-candidate) |

When refreshing a row, preserve the raw replay with the source revision, input and
executable digests, fixture counts, and exact whole-file results.
Record native refusal and unavailable projections explicitly.
Accepted empty files remain part of the denominator.
The runbook lists the focused refusal, mutation, and wrong-target controls for each
projection.
[Whole-source corpus history](../research/evidence/code-structure-corpus-2026-12-04.md)

## Production Qualification

The next exact comparison for every enabled projection uses the production producer on
the registered corpus and controls.
Add a separate receipt for each capability spelled out in the
[extraction plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#exactness-delivery).
Rust project target resolution, Python import and base binding, JavaScript module and
class relationships, TypeScript type links, and Lean module-body coverage each need
their own comparison.
A declaration comparison establishes only its recorded fields.

The shared gate exercises Rust, CLI, and Python entry points over the same qualified
inventory. It compares report file keys, graph entities and relationships, success and
failure outcomes, coverage, and JSON and JSON Lines.
It also checks cold, warm, frozen and edited captures, interrupted output, downstream
validation, and ignored or unsupported inputs.
The draft batch implementation shares one capture across its report, metadata export,
and explicitly selected Python declarations.
The broader relationship and live serving gates remain open.
See the implemented route and the owning beads before treating a finite replay as a
release qualification.
[Graph extraction overview](../guides/graph-extraction.md) ·
[Graph export QA](../guides/scanner-qa-runbook.md#5-check-a-graph-export) ·
[Release work](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#release-qualification-and-review)

## Performance Qualification

Compare an exact production candidate with the pinned references at equivalent work
boundaries. Record parsing, projection, validation and transport separately where the
measurement can isolate them.
Controlled paired evidence must cover each language and the cold, warm, edited and
streamed production routes.
Apply the `+3%` noninferiority guard to ordinary metadata, code and word requests and
use the registered budgets for graph work.
[Language performance benchmarks](../guides/scanner-performance-benchmarks.md)

In `0.8.0`, code-structure extraction ships in-process behind the `structure` build
feature across Python, JavaScript/JSX, TypeScript/TSX, Rust, and Lean 4 (retiring the
earlier provisional Oxc/SWC external probe prototype).
Controlled per-language comparisons, production graph costs, ordinary-request guards,
and published evidence are tracked in the main performance loop and
[performance progress report](performance-progress.md).
[Performance loop](../guides/performance-loop.md)

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
