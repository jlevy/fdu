# Language Parser Qualification Standard and Runbook

Every built-in code-structure extractor in `fdu`
(`fdu_core::structure::StructureExtractor`) must qualify against independent,
authoritative reference parsers across real-world upstream codebases before a pull
request adding or materially changing that parser leaves draft status.

This requirement applies uniformly to **every built-in language**—both in-tree pure-Rust
parsers (`fdu-lean`, `fdu-c-cpp`) and AST visitors wrapping third-party Rust parser
crates (`ruff-python`, `oxc-js-ts`, `syn-rust`). Wrapping a proven third-party parser
prevents tokenization bugs, not projection bugs: parent attribution across anonymous
scopes, missing relationship forms, span boundaries, and truncated-input handling still
fail in visitor code unless tested differentially against an independent oracle on real
source.

## When Qualification Is Mandatory

Run the full qualification procedure and commit (or update) the dated evidence record
under `docs/project/research/evidence/parser-qualification-<lang>-<date>.md` whenever a
change:

- adds a new built-in `StructureLanguage` dialect or `StructureExtractor`,
- changes lexing, preprocessing, scope or parent tracking, declaration or edge
  extraction, or ambiguous-extension disambiguation (such as `.h`), or
- changes fail-closed error handling, nesting guards, or per-file extraction limits for
  an existing parser.

Small targeted bug fixes to an existing parser still add minimal permanent regression
tests in `crates/fdu-core/src/structure/` and re-verify the affected oracle checks;
update the evidence record when the fix changes corpus-level accuracy or scope behavior.

## Reference-Oracle Policy

1. **Independence from `fdu`’s own backend.** The oracle must not be the same parser
   library `fdu` embeds.
   Using `syn` to verify `syn-rust`, or `oxc_parser` to verify `oxc-js-ts`, hides shared
   grammar assumptions and cannot falsify parser or dialect defects.
2. **Outside production dependencies.** Reference compilers, language toolchains, and
   comparison parser crates (such as `clang`, `tsc`, `python3`, `lean`, or
   `tree-sitter`) never enter `fdu-core`’s workspace `Cargo.lock` or shipped wheels.
   Any standalone Rust comparison probe lives outside the workspace (or under
   `[workspace] exclude` with its own audited `Cargo.lock`).
3. **Pinned external corpora, never vendored.** Export real-world upstream repositories
   at pinned commit SHAs (for example via `git clone` or `git archive` into a scratch
   directory outside the checkout) so every measurement is reproducible without bloating
   the repository.

### Independent Oracle Matrix by Language

| Language / Dialects | `fdu` Built-in Backend | Independent Reference Oracle | Recommended Pinned Corpora (at least 2 to 4 repos) |
| --- | --- | --- | --- |
| Python (`.py`, `.pyi`) | `ruff-python` (`ruff_python_parser`) | CPython `compile()`, `ast`, and `symtable` | `python/cpython` (`Lib/`), `pydantic/pydantic`, `fdu` (`crates/fdu-py/`) |
| JavaScript and JSX (`.js`, `.mjs`, `.cjs`, `.jsx`) | `oxc-js-ts` (`oxc_parser`) | TypeScript compiler (`tsc --allowJs --jsx preserve --noLib --noResolve`) or Acorn / Babel (not `oxc`) | `nodejs/node` (`lib/`), `preactjs/preact`, `fdu` (`scripts/`) |
| TypeScript and TSX (`.ts`, `.mts`, `.cts`, `.tsx`) | `oxc-js-ts` (`oxc_parser`) | Official TypeScript compiler (`tsc`, syntactic `createSourceFile` with `ScriptTarget.Latest`, `JsxEmit.Preserve`) | `microsoft/TypeScript` (`src/compiler/`), `excalidraw/excalidraw`, `jlevy/tbd` |
| Rust (`.rs`) | `syn-rust` (`syn`) | `ra_ap_syntax` or `rustc` AST (`-Z ast-json` / `rustc_ast`, not `syn`) | `fdu`, `rust-lang/rust` (`library/`), `BurntSushi/ripgrep` |
| Lean 4 (`.lean`, `.hlean`) | `fdu-lean` (in-tree pure Rust) | Official `lean` parser / `.ilean` metadata plus stratified per-kind sampling (so `theorem` volume does not mask `structure`, `class`, `inductive`, or `instance` defects) | `leanprover-community/mathlib4`, Lean 4 core (`src/Init/`) |
| C and C++ (`.c`, `.h`, `.cc`, `.cpp`, `.cxx`, `.hh`, `.hpp`, `.hxx`, `.ipp`, `.tpp`, `.ixx`, `.cppm`, `.c++`, `.h++`) | `fdu-c-cpp` (in-tree pure Rust) | `clang` and `clang++ -fsyntax-only -Xclang -ast-dump=json` paired with `clang -E` active-line attribution on compilable real files and synthetic stress fixtures, plus `tree-sitter-c` and `tree-sitter-cpp` whole-repo CST sweep | `python/cpython`, `facebook/zstd`, `fmtlib/fmt`, `electron/electron` (`shell/`) |
| Any future language | New `StructureExtractor` | Official compiler or authoritative independent parser named in the feature’s plan spec before implementation starts | At least 2 to 4 pinned diverse, permissively licensed upstream repositories covering idioms across language versions |

## Required Verification Dimensions

Aggregate entity counts and file-admission rates are necessary sanity signals, never
proof of parser correctness.
Every qualification pass must check all six dimensions below.

### 1. Pre-Registered Projection Scope

Before running the oracle, document the exact mapping from language constructs to
`fdu.graph/1` `EntityKind`, `RelationKind`, modifiers, and intentional non-goals (such
as macro-expanded declarations, function-local bindings, or cross-file import
resolution). Pre-registering scope ensures exclusions are design contracts rather than
post-hoc excuses for parser gaps.

### 2. Record-Level Entity and Relationship Equivalence

Compare individual extracted records—never totals alone—against the reference oracle:

- **Entity tuples:**
  `(file, language, kind, name, parent_chain, byte_span, name_span, line_span, modifiers)`.
- **Relationship tuples:** `(file, language, kind, source, target, byte_span)` for
  `imports`, `inherits`, and `implements`.
- **Structural invariants:** every `parent < idx`, every lexically nested child falls
  within its parent’s span, every `rel.source < entities.len()`, no empty entity names,
  and zero impossible parent relationships across conditional compilation branches or
  anonymous scopes.

### 3. Malformed and Truncated Fail-Closed Contract

Verify that syntactically truncated or severely unbalanced inputs fail closed with
`FileOutcome::ParseError` (`unreliable_files`), emit **zero** entities and **zero**
edges from the failing file, and exit `2` on the CLI unless `--allow-partial` is passed:

- unterminated block comments, ordinary strings, character literals, and raw strings,
- unclosed braces, parentheses, brackets, or scope blocks at EOF,
- unfinished declarations truncated at EOF before their terminating delimiter, and
- invalid UTF-8 bytes classified as `FileOutcome::Unsupported` (never panicked or
  misread as `IoError`).

### 4. Ambiguous-Extension and Dialect-Filter Accuracy

For any extension shared across dialects (such as `.h` between C and C++):

- verify both filter directions (`--graph-lang=c` and `--graph-lang=cpp`) and the
  unfiltered run using exact `(file, kind, name, parent, language)` and edge tuples,
  never count-only assertions that can pass while admitting the wrong file,
- test edge cases where language keywords overlap across versions or standards (such as
  C23 `constexpr` and `nullptr`, C identifiers named `noexcept` or `class`, disabled
  `#if 0` arms, negated `#ifndef __cplusplus ... #else` guards, and string literals
  inside preprocessor directives),
- verify cold-versus-warm invariance (identical output before and after `--view=code`),
  and
- document the explicit fallback rule for inherently ambiguous files.

### 5. Adversarial Complexity, Nesting, and Resource Bounds

Prove that untrusted inputs cannot cause quadratic runtime, stack overflow, or unbounded
memory growth:

- **O(N) scaling probes:** double adversarial inputs (repeated unclosed attributes such
  as `class [[`, malformed base clauses such as `struct a:<;` and `struct a:}`, deep
  conditional chains, and long strings or comments) and assert linear work bounds.
- **Uniform nesting bounds:** verify `MAX_NESTING_DEPTH` (256) caps deeply nested
  delimiters on every path—including inside skipped function bodies, expressions, and
  template argument lists—atomically with `FileOutcome::Capped` and without stack
  overflow.
- **Pre-budgeted collection caps:** test tiny `max_entities_per_file`,
  `max_relations_per_file`, `max_file_bytes`, and `MAX_FILE_RELATION_TARGET_BYTES`
  limits on long multi-declarator lists to confirm atomic capping without unbounded
  temporary buffering.
- **CRLF, CR, BOM, and line splices:** verify identical names, edges, and exact byte and
  line spans under LF, CRLF, UTF-8 BOM, and language-supported line continuations.

### 6. Three-Surface Parity

Run the same polyglot fixture (including malformed files and dialect filters) across
`fdu-core`, the `fdu` CLI, and the installed `fdu` Python wheel in both JSON and JSON
Lines encodings, asserting exact record equivalence across surfaces.

## Iterative Convergence Protocol

1. **Pass 1 (Baseline):** Run the compiled `fdu --extract=graph` binary and the
   independent oracle across the synthetic differential suite and all pinned upstream
   corpora. Record exact baseline counts of admitted, unreliable, unsupported, and capped
   files, throughput, and categorized discrepancies (`missing`, `extra`, `wrong_kind`,
   `wrong_parent`, `wrong_span`, `wrong_edge`).
2. **Pass 2 through Pass N (Fix and Latch):** For every real parser defect uncovered by
   the oracle, fix the root cause and add a minimal permanent unit test under
   `crates/fdu-core/src/structure/` so the defect cannot regress.
   Re-run the full oracle suite after each batch of fixes.
3. **Convergence Gate:** Stop iterating only when all four conditions hold:
   - **Zero panics** across all pinned corpora and adversarial probes.
   - **Zero unattributed real parser bugs** on the reference-compiler differential suite
     and compilable upstream files for every in-scope construct.
   - **Every remaining discrepancy** on whole-repository sweeps maps cleanly to a
     pre-registered non-goal (such as macro expansion, inactive `#ifdef` branches, or
     non-language files sharing an extension such as Objective-C `.h` headers) with
     exact counts and verified examples.
   - **Seeded human sanity review:** inspect a deterministic random sample (at least 50
     entities and 50 edges printed alongside their original source slices across the
     corpora) once per parser version to catch blind spots shared by both `fdu` and the
     oracle.

## Committed Evidence Artifact

Commit one dated qualification record per language pass at
`docs/project/research/evidence/parser-qualification-<lang>-<date>.md` containing:

1. `fdu` commit SHA, Rust toolchain version, and oracle tool versions with exact flags.
2. Pinned upstream repository URLs, commit SHAs, and exact reconciled file and byte
   counts (explicitly explaining any excluded extensions such as `.inl`).
3. Reproducible commands or harness reference for replaying the comparison.
4. Pass 1 through Final pass before-and-after discrepancy tables covering admission,
   unreliable files, throughput, and per-category accuracy (`missing`, `extra`,
   `wrong_kind`, `wrong_parent`, `wrong_span`, `wrong_edge`).
5. Pre-registered non-goal breakdown for any remaining non-zero oracle deltas.
6. Results of the seeded 50-entity and 50-edge human sanity sample and adversarial O(N),
   nesting, and fail-closed EOF checks.

## Related Documents

- [Graph extraction guide](graph-extraction.md): supported languages, dialects, limits,
  and API usage
- [Design principles](../architecture/fdu-design-principles.md#parsers-qualify-against-independent-oracles-on-real-codebases):
  why independent multi-codebase qualification is an engine invariant
- [Correctness runbook](correctness-runbook.md): warm-versus-cold cache correctness on
  real filesystem trees
- [Release process](release-process.md): pre-release gate requiring qualification
  evidence for new or modified built-in extractors
- [C and C++ qualification evidence](../research/evidence/parser-qualification-c-cpp-2027-01-01.md):
  completed convergence record for `fdu-c-cpp`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
