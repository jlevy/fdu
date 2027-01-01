# Plan: C and C++ Code-Structure Graph Extraction

**Date:** 2027-01-01

**Status:** Active

**Author:** fdu project

## Overview

`fdu --extract=graph` currently extracts code-structure declarations and source-declared
relationships across Python (`ruff-python`), JavaScript, JSX, TypeScript, and TSX
(`oxc-js-ts`), Rust (`syn-rust`), and Lean 4 (`fdu-lean`). Every language implements one
shared `fdu_core::structure::StructureExtractor` trait in `fdu-core`, registers in
`StructureRegistry::builtin()`, and emits one uniform `fdu.graph/1` entity and edge
vocabulary across the Rust engine, the `fdu` command line, and the `fdu` Python package.

This plan specifies adding **C** (`c`) and **C++** (`cpp`) together as built-in
languages under a single unified extractor (`fdu-c-cpp`), including:

- empirical evaluation of C and Rust parser libraries (`fdu-lwqq`),
- unified C and C++ dialect handling and content-aware `.h` header disambiguation,
- preprocessor-aware lexing, declaration parsing, and relationship extraction for C89
  through C23 and C++11 through C++23,
- an explicit **iterative real-world corpus validation pass** across multiple
  significant upstream C and C++ codebases (`cpython`, `zstd`, `fmt`, and
  `electron/shell`) verified differentially against independent `clang`/`clang++`
  compiler AST and `tree-sitter-c`/`tree-sitter-cpp` CST oracles, and
- end-to-end integration across `fdu-core`, `fdu` CLI, `fdu` Python, documentation,
  portable goldens, and Python parity.

## Goals

- **Unified C and C++ support in one extractor.** Handle C (`StructureLanguage::C`,
  `"c"`) and C++ (`StructureLanguage::Cpp`, `"cpp"`, aliases `c++`, `cxx`, `cc`, `hpp`)
  together in one `CCppExtractor` (`id = "fdu-c-cpp"`, `version = 1`) so shared
  preprocessor syntax, C-compatible C++ code, and `.h` headers behave consistently
  without duplicating lexical or declaration logic.
- **Accurate `.h` header disambiguation with zero extra file reads.** Distinguish C
  headers (including headers with `#ifdef __cplusplus extern "C" {` compatibility
  guards) from C++ `.h` headers (Google, Chromium, LLVM, and `{fmt}` style) using the
  already-verified source bytes read for extraction, respecting explicit
  `--graph-lang=c` or `--graph-lang=cpp` filters cleanly.
- **Pure-Rust, zero C toolchain, cross-lint clean.** Preserve `fdu-core`’s zero-C-build
  policy behind the optional `structure` build feature so `make cross-lint` passes on
  every target in `CROSS_TARGETS` (`x86_64-apple-darwin`, `x86_64-pc-windows-msvc`,
  `i686-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-gnu`),
  source distributions build without a C compiler, and binary wheels gain no C parser
  table bloat or unsafe FFI surface.
- **Real-world accuracy validated iteratively against independent oracles.** Converge
  parser accuracy across both self-contained compiler fixtures and four real-world
  codebases (`cpython`, `zstd`, `fmt`, `electron/shell`) using `clang`/`clang++`
  (`-Xclang -ast-dump=json`) and `tree-sitter-c`/`tree-sitter-cpp` as independent
  reference oracles before completing the implementation.
- **Three surfaces, one engine.** Land all extraction capability in `fdu-core` first,
  expose it uniformly through CLI (`--graph-lang`) and Python (`languages=(...)`), and
  preserve portable goldens, Python parity, and `fdu-core --no-default-features`
  library-only builds.
- **Strict bounds and linear-time safety.** Enforce O(N) lexing and parsing, explicit
  recursion and nesting bounds, exact original-source byte and line spans across
  backslash line splices and CRLF endings, and every `ExtractionLimits` and
  `MAX_FILE_RELATION_TARGET_BYTES` cap.

## Non-Goals

- **Macro expansion or full preprocessing.** Expanding `#define` bodies, evaluating
  arbitrary `#if` arithmetic expressions, or resolving system header search paths (`-I`,
  `compile_commands.json`) is outside per-file source-declared extraction.
  Declarations generated solely by macro expansion (for example, X-macro tables or
  token-pasted names) are not synthesized; output remains source-declared, matching Rust
  (`syn-rust`) and Lean 4 (`fdu-lean`).
- **Cross-file `#include` or C++20 `import` link resolution.** Recording written
  `RelationKind::Imports` targets belongs in this change; resolving include paths across
  files is deferred to the cross-file link pass.
- **Objective-C and Objective-C++ (`.m`, `.mm`).** Objective-C `@interface` and
  `@implementation` syntax is separate from C and C++ and stays out of scope.
- **Changes to `crates/fdu-core/rules/file-types.toml`.** Existing file-type
  classification rules (`c = ["c", "h"]`,
  `cpp = ["cc", "cpp", "cxx", "hh", "hpp", "hxx"]`) and `type_rules_fingerprint` remain
  unchanged so existing snapshots, caches, and file-type goldens are unaffected.
- **Function-body call graphs or `type_ref` edges.** Extraction emits declarations,
  containment, `#include`/`import` edges, and class/struct `inherits` edges matching the
  existing `fdu.graph/1` contract.

## Spike Findings and Backend Selection (`fdu-lwqq`)

Before committing to a parser architecture, spike `fdu-lwqq` evaluated every viable Rust
and C library candidate empirically on Rust `1.100.0` (the pinned repository toolchain)
and benchmarked `tree-sitter-c` and `tree-sitter-cpp` across 2,218 files (43.97 MiB)
from `cpython` (`92dbd07`), `zstd` (`9943ea1`), `fmt` (`d714838`), and `electron/shell`
(`1c1c132`, tag `v22.3.26`). Of those 2,218 initial spike files, 2,216 match the 14
supported C and C++ extensions; the 2-file difference is two `.inl` data-table files in
`zstd` (`build/single_file_libs/examples/testcard-dxt1.inl` and
`build/single_file_libs/examples/testcard-zstd.inl`) intentionally excluded from the
extension set below.

### Candidate Comparison

| Candidate | Scope | New Crates / Binary Impact | `make cross-lint` (5 `CROSS_TARGETS`) | Preprocessor and Real-World Behavior | Verdict |
| --- | --- | --- | --- | --- | --- |
| `tree-sitter` `0.26.13` + `tree-sitter-c` `0.24.2` + `tree-sitter-cpp` `0.23.4` | C and C++ | +24 crates (incl. `cc`, `regex`); **4.4 MiB** release binary; 30.1 s cold build; unsafe C FFI | **FAILS 4 of 5 targets** (`x86_64-pc-windows-msvc` missing `stdio.h`/`stdlib.h`; Linux `i686`/`musl`/`aarch64` missing cross-`gcc`) | 1.9–3.8 MiB/s; emits CST syntax `ERROR` nodes on **68.5%** of `cpython`, **44.4%** of `zstd`, **53.2%** of `fmt`, **15.9%** of `electron/shell` | **Rejected for production**; retained as independent CST oracle in spike harness |
| `lang-c` `0.15.1` | C11 only (no C++) | Pure Rust, unmaintained since 2023-09-04 | Would pass Rust check, but unusable for C++ | Requires external `cpp` preprocessor (`lang_c::driver`); fails on raw unpreprocessed C (`#include`, `#ifdef`, macros, GNU/MSVC attributes) | **Rejected** |
| `clang-sys` `1.9.1` / `clang-ast` `0.1.36` | C and C++ | Requires host `libclang` / LLVM + `compile_commands.json` | Fails portable wheel / sdist / zero-filesystem-access contract | Accurate only with full project include paths and build flags | **Rejected for production**; `clang`/`clang++ -Xclang -ast-dump=json` used as independent compiler AST oracle |
| In-tree pure-Rust `structure_c_cpp.rs` | C (C89–C23) and C++ (C++11–C++23) unified | **0 new crates**; ~0 MiB bloat; 100% safe Rust; matches `structure_lean.rs` | **Passes 5 of 5 targets** | Handles unpreprocessed C/C++ idioms (`PyAPI_FUNC(...)`, `PyObject_HEAD`, `FMT_BEGIN_NAMESPACE`, `#ifdef __cplusplus`, `#ifdef`/`#else` brace splits) cleanly by construction | **Selected** |

### Why `tree-sitter-c` and `tree-sitter-cpp` Failed Real-World Corpora

In spike `fdu-lwqq`, `ts-probe` parsed four upstream repositories with `tree-sitter-c`
`0.24.2` and `tree-sitter-cpp` `0.23.4`:

| Corpus | Files | Size (MiB) | `tree-sitter` Time (s) | Throughput (MiB/s) | Files with CST Errors | Total Error Nodes | Representative Failure Idioms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `cpython` (`92dbd07`) | 1,154 | 32.35 | 8.540 | 3.8 | **791 / 1,154 (68.5%)** | 13,047 | `PyObject_HEAD`, `PyAPI_FUNC(PyObject*)`, `#ifdef __cplusplus extern "C" {` |
| `zstd` (`9943ea1`) | 284 (282 supported and 2 `.inl`) | 5.80 | 3.117 | 1.9 | **126 / 284 (44.4%)** | 2,754 | Macro-guarded `#include`, inline export macros, `.inl` data fragments |
| `fmt` (`d714838`) | 77 | 2.50 | 0.834 | 3.0 | **41 / 77 (53.2%)** | 1,759 | `FMT_BEGIN_NAMESPACE`, `FMT_BEGIN_EXPORT`, `[[gnu::...]]`, `#if FMT_HAS_INCLUDE(<version>)` |
| `electron/shell` (`1c1c132`) | 703 | 3.32 | 1.124 | 3.0 | **112 / 703 (15.9%)** | 570 | `WINAPI`, `#if BUILDFLAG(...)` conditional blocks inside namespaces |

Two conclusions follow directly from this measurement:

1. **Zero C toolchains is non-negotiable.** `crates/fdu-core/Cargo.toml` requires
   pure-Rust parsers behind `--features structure`, and `make cross-lint` fails
   immediately on 4 of 5 `CROSS_TARGETS` when `cc-rs` tries to compile `tree-sitter`’s C
   sources.
2. **Unpreprocessed C and C++ need macro-tolerant, preprocessor-aware declaration
   recovery.** A rigid GLR grammar without macro-prefix and conditional-compilation
   handling produces error nodes on more than half of `cpython` and `fmt`. An in-tree
   pure-Rust preprocessor-aware lexer and scope/declaration parser matches
   `structure_lean.rs`’s zero-dependency architecture, preserves 100% safe Rust and
   5-target cross-lint compliance, is expected to run substantially faster than GLR
   parsing (to be verified in Pass 1), and can be iteratively tuned against both
   `clang`/`clang++` and `tree-sitter` until real-world extraction matches accurately.

### `.h` Header Disambiguation Spike Results

Spike `fdu-lwqq` tested comment-, string-, backslash-continuation-, and
`#ifdef __cplusplus`-aware `.h` classification across all 1,165 `.h` headers in the four
corpora:

| Corpus | Total `.h` | Classified C | Classified C++ | Notes |
| --- | ---: | ---: | ---: | --- |
| `cpython` | 660 | 658 (660 with directive continuation stripping) | 2→0 | Remaining 2 had multi-line `#define` bodies containing C++ keywords; backslash-continued directive stripping makes `cpython` 660/660 C |
| `zstd` | 117 | 104 | 13 | All 13 C++ headers are `contrib/pzstd/**/*.h` (100% exact) |
| `fmt` | 27 | 2 | 25 | The 2 C headers are `include/fmt/fmt-c.h` (the C API header) and `include/fmt/base.h` (one-line `#include "core.h"`) |
| `electron/shell` | 361 | 11 | 350 | The 11 non-C++ headers are 3 pure C headers (`electron_library_main.h`, `uv_stdio_fix.h`, `resource.h`) and 8 Objective-C Cocoa headers (`NSColor+Hex.h`, etc.) |

## Architecture and Design

### 1. Language Enum, Extensions, and Aliases

Extend `StructureLanguage` in `crates/fdu-core/src/structure.rs`:

| Variant | Canonical `as_str()` | CLI / Python Aliases (`from_name`) | Path Extensions (`from_path_extension`) |
| --- | --- | --- | --- |
| `StructureLanguage::C` | `"c"` | `"c"` | `.c`, `.h` (`.h` subject to content disambiguation) |
| `StructureLanguage::Cpp` | `"cpp"` | `"cpp"`, `"c++"`, `"cxx"`, `"cc"`, `"hpp"` | `.cc`, `.cpp`, `.cxx`, `.hh`, `.hpp`, `.hxx`, `.ipp`, `.tpp`, `.ixx`, `.cppm`, `.c++`, `.h++` |

Extension handling details:

- Match extensions case-insensitively (`eq_ignore_ascii_case`), matching existing
  extractors (note that uppercase `.C` and `.H` in legacy Unix repos map via the same
  case-insensitive rule; note `.C` is occasionally legacy C++ on case-sensitive Unix, so
  keeping `.c`/`.h` aligned with `file-types.toml` where `c = ["c", "h"]` preserves
  cross-surface consistency).
- Do **not** include `.inl` unconditionally as C++: in `zstd`, `.inl` files hold raw C
  byte tables (`testcard-dxt1.inl`), whereas in C++ projects `.inl` holds inline
  template definitions.
  Treat `.inl` as content-disambiguated alongside `.h` only if needed, or exclude `.inl`
  from unambiguous C++ and keep `.h` as the single ambiguous header extension while
  including unambiguous C++ template/module extensions (`.ipp`, `.tpp`, `.ixx`, `.cppm`,
  `.c++`, `.h++`). Keeping `.inl` out of ambiguous scope initially avoids misclassifying
  raw C data fragments in `zstd` as parseable translation units; this can be revisited
  if real corpora warrant it.
- Keep `crates/fdu-core/rules/file-types.toml` unchanged so `type_rules_fingerprint`,
  snapshot caches, and file-type tests remain untouched.
- Update `StructureLanguage::from_path_and_type` so fallback classification (`"c"` →
  `StructureLanguage::C`, `"cpp"` → `StructureLanguage::Cpp`) aligns with
  `from_path_extension`. Because `from_path_and_type` checks `from_path_extension`
  before falling back to `file_type`, calling
  `from_path_and_type(Path::new("foo.h"), "cpp")` intentionally defaults `.h` to
  `StructureLanguage::C` without reading bytes; `graph_structure_export.rs` supersedes
  that extension guess via verified-source disambiguation whenever
  `is_ambiguous_c_header` matches.
- Keep `structure_c_lex.rs` and `structure_c_header.rs` zero-dependency and compiled
  unconditionally (outside `#[cfg(feature = "structure")]`) so `--no-default-features`
  library builds with custom `StructureExtractor` registrations receive identical `.h`
  verified-source disambiguation.
- Register `CCppExtractor` (`id = "fdu-c-cpp"`, `version = 1`,
  `languages() = &[StructureLanguage::C, StructureLanguage::Cpp]`) in
  `StructureRegistry::builtin()` behind `#[cfg(feature = "structure")]`.

### 2. Content-Aware `.h` Header Disambiguation

In `crates/fdu-core/src/graph/graph_structure_export.rs`:

1. **Candidate dispatch:** Define `is_ambiguous_c_header(path: &Path) -> bool` returning
   `true` for `.h` (case-insensitive).
   When either `StructureLanguage::C` or `StructureLanguage::Cpp` is in `languages` and
   has a registered extractor, admit `.h` files for verified-source reading rather than
   marking them `Inapplicable` before inspecting their bytes.
   (When a custom `StructureRegistry` only registers one of `C` or `Cpp`, or when the
   caller filters to `--graph-lang=cpp` alone, `.h` files are still read once, resolved
   to `C` or `Cpp`, and dropped as `FileOutcome::Inapplicable` if the resolved dialect
   is not active.)

2. **Zero extra I/O:** Inside `run_extraction_task`, after `read_verified_source_into`
   fills `source_buf`, if the task is an ambiguous `.h` header, run
   `classify_c_or_cpp_header(source_buf) -> StructureLanguage`.
   - If the resolved dialect is not in the active `languages` set (or has no extractor
     in `registry`), return `FileOutcome::Inapplicable` immediately.
   - Otherwise invoke the extractor with the resolved `StructureLanguage` (`C` or
     `Cpp`), and record that resolved `language` inside the returned
     `FileStructure.language`.

3. **Wire language tagging:** In `ExportEmitState::apply_outcome`, tag emitted entity
   nodes and pending edges using `structure.language` (from the admitted
   `FileStructure`) rather than the pre-read dispatch guess.
   For non-`.h` files, `structure.language` equals the dispatched language; for `.h`
   files, every node and edge in a C++ `.h` header carries `"language": "cpp"`, and
   every node and edge in a C `.h` header carries `"language": "c"`.

4. **Classification rules (`classify_c_or_cpp_header`):** One strictly O(N) pass over
   the verified UTF-8 bytes (all attribute and declaration lookaheads bounded so
   malformed `class [[` sequences never scan quadratically) that skips:
   - `//` line comments (including backslash-continued line comments) and `/* ... */`
     block comments,
   - string literals (`"..."`, including CRLF backslash continuations `\\\r\n`), C++ raw
     string literals (`R"delim(...)delim"` with bounded lookahead so C macro string
     concatenation never swallows the file), and character literals (`'...'`),
   - preprocessor directive lines (including quote-aware string skipping so
     `#define OPEN "/*"` never starts a block comment, and backslash-continued
     multi-line `#define` bodies),
   - `#if 0` and `#if (0)` disabled conditional arms (tracking `#elif`, `#elifdef`,
     `#elifndef`, `#else`, and `#endif`), and
   - C++-only `#ifdef __cplusplus`, `#if defined(__cplusplus)`, `#if __cplusplus`
     blocks, plus the `#else` branch of `#ifndef __cplusplus` /
     `#if !defined(__cplusplus)` guards (so dual C/C++ headers offering `extern "C" {`
     linkage guards or optional C++ helper wrappers stay `StructureLanguage::C`).

   Outside those skipped regions, return `StructureLanguage::Cpp` upon encountering any
   unambiguous C++-only construct:
   - `namespace` (at statement start, optionally preceded by `inline` or `export`)
   - `template` followed by `<` at statement start (avoiding C expressions such as
     `return template < 10;`)
   - `class` followed by an identifier and `{`, `:`, `;`, `final`, or a single
     export-macro/attribute token before `{` or `:` (avoiding C variables or parameters
     named `class`, and bounding `[[...]]` attribute skips to prevent quadratic scans)
   - `struct` or `class` with a C++ base-class clause
     (`struct Derived : [public|protected|private|virtual] Base {`)
   - member functions, constructors, or destructors declared inside a `struct` or
     `class` body (for example, `struct S { void f(); };` or `struct S { ~S(); };`),
     explicitly excluding C function-pointer fields (`void (*cb)(int);`), compiler
     attributes (`__attribute__((...))`, `_Alignas(...)`), and parenthesized array
     bounds (`char a[(sizeof(int))];`)
   - `operator` followed by an operator token or conversion type and `(` (outside
     function bodies and C typedef return-type positions)
   - `concept` followed by an identifier and `=`
   - `using namespace` or `using <ident> =`
   - `enum class <Ident>` or `enum struct <Ident>` followed by `{`, `:`, or `;`
     (requiring a tag identifier so valid C `enum class { A };` stays C)
   - whole-token `std::`, `consteval`, `constinit`, `static_cast<`, `reinterpret_cast<`,
     `dynamic_cast<`, `const_cast<`, or `extern "C++"` linkage blocks
   - `noexcept` only in C++ exception-specifier position—bare `noexcept` or
     `noexcept(...)` immediately following `)` (optionally after `const`, `volatile`,
     `&`, or `&&`), avoiding valid C17 identifiers such as `int noexcept(void);`
   - line-leading access specifiers `public:`, `private:`, `protected:` inside record
     scope (avoiding C `goto` labels inside `static inline` functions)
   - member-function qualifiers `override` or `final` following `)` (optionally after
     `const` or `noexcept`), plus `struct Name final {` record heads

   Otherwise fall back to `StructureLanguage::C`. Inherently ambiguous headers—including
   empty headers, include-guard-only headers, plain C/C++-valid prototypes, and headers
   using only C23-shared spellings (`constexpr`, `nullptr`) without any C++-only
   construct above—deliberately classify as `StructureLanguage::C`. Objective-C `.h`
   headers in mixed trees (containing `@interface`/`@protocol`/`@property`) remain out
   of scope: because `.h` falls back to C, malformed non-C Objective-C syntax fails
   closed with `FileOutcome::ParseError` (triggering CLI exit code 2 without
   `--allow-partial`) rather than emitting silent partial graphs.
   Note: When an already-classified index (e.g., from content analysis) runs, the
   verified-source classifier supersedes the 16 KiB heuristic on `.h` files so cold and
   warm graph exports produce byte-identical output regardless of whether prior content
   classification ran. Also note that `ExtractionLimits::max_total_files` counts
   candidate read attempts, including ambiguous `.h` headers read for dialect
   classification that are later marked `Inapplicable` under a single-dialect filter.

### 3. Unified C and C++ Lexer and Preprocessor Engine (`structure_c_cpp.rs`)

`crates/fdu-core/src/structure/structure_c_cpp.rs` implements a two-stage, zero-copy,
O(N) pure-Rust extractor modeled after `structure_lean.rs`:

#### Stage 1: Preprocessor-Aware Lexical Pass

- **Original byte offsets preserved everywhere:** Every token stores
  `ByteSpan { start, end }` in the original UTF-8 source buffer (never a mutated or
  spliced copy), and `LineIndex::new(source)` computes 1-based inclusive `LineSpan`
  values matching all other `fdu` extractors across LF, CRLF, and lone CR.
- **Line splicing (`\` followed by `\n`or`\r\n`):** Handled transparently inside
  preprocessor directives, comments, strings, and identifier/token scans while keeping
  original byte offsets intact.
- **Comments:** `// ...` (respecting trailing `\` continuation) and `/* ... */`
  (non-nesting, per C/C++ standards).
- **Literals:**
  - Normal and prefixed strings (`"..."`, `L"..."`, `u8"..."`, `u"..."`, `U"..."`).
  - C++11 raw string literals (`R"delim(...)delim"`, `u8R"..."`, `LR"..."`, `uR"..."`,
    `UR"..."`) with bounded delimiter length (per C++ standard max 16 chars, safely
    bounded so malformed input never scans quadratically).
  - Character literals (`'a'`, `'\n'`, `'\x41'`, `L'x'`, `u8'x'`) cleanly distinguished
    from C++14 numeric digit separators (`1'000'000`, `0xFF'FF`, `0b1010'0101`): a `'`
    immediately inside a numeric literal is part of the number, never a character
    literal.
  - Numbers: decimal, hex (`0x`), binary (`0b`), octal, floats with exponents and hex
    floats (`0x1p4`), user-defined literal suffixes.
- **Operators and punctuation:** `::`, `->`, `->*`, `.*`, `<=>`, `...`, `<<`, `>>`,
  `<=`, `>=`, `==`, `!=`, `&&`, `||`, `[[`, `]]`, plus single-character delimiters `(`,
  `)`, `[`, `]`, `{`, `}`, `<`, `>`, `;`, `,`, `:`, `=`, `*`, `&`, `~`, `!`, `?`, `.`,
  `+`, `-`, `/`, `%`, `^`, `|`.
- **Preprocessor directives (`#` as first non-whitespace token on a physical line):**
  Consumed across any backslash line continuations and converted into structured
  `Directive` events inline in the token stream (preserving exact original byte spans):
  - **`#include <header>` and `#include "header"`** (and `#include_next`): emit
    `RelationKind::Imports` with target `"<header>"` for angled system includes and
    `"header"` (quotes stripped) for local quoted includes; macro-computed includes such
    as `#include FOO_HEADER` are skipped cleanly.
  - **`#define NAME(params...) body`**: emit `EntityKind::Function` with name `NAME` and
    modifier `"macro"` (file-scoped, `parent: None`).
  - **`#define NAME body`**: emit `EntityKind::Constant` with name `NAME` and modifier
    `"macro"` when the replacement body is non-empty after stripping comments and
    whitespace. Empty or comment-only object-like macros (`#define FOO_H /* guard */`,
    `#define FMT_MODULE`, `#define Py_BUILD_CORE`) are **not** emitted as constants,
    avoiding hundreds of include-guard false positives per repository.
    (Note: in C++, macro definitions follow lexical file position; emitting them at file
    scope `parent: None` reflects C/C++ preprocessor semantics where macros ignore
    namespaces and classes.)
  - **`#if 0` (and `#if (0)`)**: skip tokens up to the matching `#else`, `#elif`, or
    `#endif` via a 5-state conditional stack (`Normal`, `IfZeroSkipping`,
    `IfZeroActive`, `IfZeroDone`, `NestedSkipped`) so disabled code blocks do not emit
    dead declarations or unbalance braces, symbolic `#elif` transitions cleanly back to
    `Normal`, `#else` after `#if 0 ... #elif 1` is skipped, and unclosed
    `#if`/`#ifdef`/`#ifndef` blocks at EOF fail closed with `FileOutcome::ParseError`.
  - **Conditional branch brace reconciliation (`#if`/`#ifdef`/`#ifndef` / `#elif` /
    `#else` / `#endif`):** Maintain a preprocessor-branch stack that snapshots the
    parser’s scope/brace stack depth at `#if`/`#ifdef`/`#ifndef` across both declaration
    parsing and balanced-brace function-body skipping:
    - Recognizes the universal C header guard idiom
      `#ifdef __cplusplus\n extern "C" {\n #endif` … `#ifdef __cplusplus\n }\n #endif`
      (where `extern "C" {` opens a transparent linkage block rather than corrupting
      scope nesting).

    - Reconciles split-header and split-closing idioms like:

      ```c
      #ifdef _WIN32
      int foo(int a) {
      #else
      int foo(int a, int b) {
      #endif
          return a;
      }
      ```

      Without evaluating symbolic conditions, the first branch establishes the active
      brace depth change: if a branch changes scope/brace depth (`depth != depth_at_if`
      at `#elif` or `#else`), subsequent `#elif`/`#else` arms of that conditional are
      skipped up to `#endif` (emitting the first branch’s header once and preventing
      double-opened or double-closed braces from corrupting enclosing scopes or causing
      false EOF `ParseError` inside function bodies).
      When the first branch leaves brace depth unchanged, `#elif`/`#else` arms are
      parsed normally so alternate declarations remain visible.
  - Other directives (`#pragma`, `#undef`, `#error`, `#warning`, `#line`) are skipped
    cleanly to the end of their continued logical line.

#### Stage 2: Scope-Aware Declaration and Relation Parser

The parser walks the token stream linearly with an explicit scope stack (no unbounded
call-stack recursion; hard cap `MAX_NESTING_DEPTH = 256` on scope and delimiter nesting)
and produces `StructureEntity` and `StructureRelation` records matching the shared
`fdu.graph/1` vocabulary:

| Construct (C and C++) | `EntityKind` | Parent | Modifiers | Relations |
| --- | --- | --- | --- | --- |
| `namespace a { ... }`, `inline namespace v1 { ... }` | `Namespace` | enclosing namespace or file | `"inline"`, `"export"` | — |
| `namespace a::b::c { ... }` (C++17 nested) | nested `Namespace` chain `a` → `b` → `c` | each segment parents the next (matching TS `namespace A.B`) | `"inline"`, `"export"` | — |
| `namespace { ... }` (anonymous) and `extern "C" { ... }` | transparent scope wrapper (no entity) | inner declarations inherit outer parent | — | — |
| `export module my.mod;` / `module my.mod;` (C++20, excluding bare `module;`) | `Namespace` | file | `"module"`, optional `"export"` | — |
| `import <hdr>;` / `import "hdr";` / `import my.mod;` / `import :part;` (and `export import ...`, C++20) | — | — | — | `RelationKind::Imports` (targets `"<hdr>"`, `"hdr"`, `"my.mod"`, `":part"`) |
| `class Foo : public Base1, virtual ns::Base2<T> { ... };` | `Class` | enclosing namespace/type or file | `"template"`, `"final"`, `"export"` | `RelationKind::Inherits` (one per base, template args intact) |
| `struct Foo { ... };` and C `typedef struct { ... } Foo;` | `Struct` | enclosing namespace/type or file | `"template"`, `"final"`, `"typedef"` | `RelationKind::Inherits` (C++ bases) |
| `typedef struct _Tag { ... } Alias;` (including same-name `typedef struct Foo { ... } Foo;`) | `Struct` `"_Tag"` + `TypeAlias` `"Alias"` (both tag and alias emitted, matching Clang) | enclosing scope | `"typedef"` | — |
| `union U { ... };` and `typedef union { ... } U;` | `Union` | enclosing scope | `"template"`, `"typedef"` | — |
| `enum E { A, B };`, `enum class E : uint8_t { A, B };`, `typedef enum { ... } E;` | `Enum` | enclosing scope | `"scoped"` (for `enum class`/`struct`), `"typedef"` | — |
| Enumerators inside `enum` / `enum class` (`A = 1, B`) | `Field` | enclosing `Enum` | — | — |
| Data members inside `class`/`struct`/`union` (non-static fields including non-static `const` fields, non-const `static` data members, bitfields `int x : 3;`, function pointers `int (*cb)(int);`, multi-declarators `int a, b;`) | `Field` | enclosing `Class`/`Struct`/`Union` | `"static"`, `"const"`, `"mutable"`, plus C++ access (`"public"`/`"protected"`/`"private"` from C++ defaults and labels; omitted in C) | — |
| `typedef ... Alias;` (including function-pointer typedefs `typedef int (*fn_t)(int);`) | `TypeAlias` | enclosing scope | `"typedef"` | — |
| `using Alias = Type;` (including `template<...> using Alias = ...;`) | `TypeAlias` | enclosing scope | `"template"`, `"using"` | — |
| `template<...> concept Name = ...;` (C++20) | `Trait` | enclosing scope | `"concept"`, `"template"` | — |
| `Foo(...)` inside `class`/`struct` `Foo` (including member-initializer list `: a_(a), b_{b}`, `= default`, `= delete`) | `Constructor` | enclosing `Class`/`Struct` | `"explicit"`, `"constexpr"`, `"consteval"`, `"virtual"`, `"noexcept"`, `"template"`, `"default"`/`"delete"`, access | — |
| `~Foo()` inside `class`/`struct` `Foo` | `Method` | enclosing `Class`/`Struct` | `"destructor"`, `"virtual"`, `"override"`, `"final"`, `"noexcept"`, `"default"`/`"delete"`, access | — |
| Member functions inside `class`/`struct`/`union` (including `operator==`, `operator()`, `operator[]`, `operator<=>`, conversion `operator bool()`, pure virtual `= 0`, `override`, `final`, trailing return `auto f() -> T`) | `Method` | enclosing `Class`/`Struct`/`Union` | `"static"`, `"virtual"`, `"const"`, `"constexpr"`, `"consteval"`, `"inline"`, `"override"`, `"final"`, `"noexcept"`, `"template"`, `"pure_virtual"`, access | — |
| Out-of-line qualified definitions `Ret ns::Cls<T>::bar(...) { ... }`, `Cls<T>::Cls(...) { ... }`, `Cls::~Cls() { ... }` | `Constructor` (if last two segments match after stripping `<...>`), `Function` (if qualifier matches a namespace declared in the same file), else `Method` (syntax-only fallback for cross-file `ns::free_fn()`) | enclosing namespace or file (name preserves qualified form, e.g. `Cls::bar`, `Cls::Cls`, `Cls::~Cls`) | `"out_of_line"`, plus qualifiers (`"constexpr"`, `"inline"`, `"const"`, `"noexcept"`, `"template"`, `"destructor"`) | — |
| Free functions (definitions `{ ... }` and header prototypes `;`), including `PyAPI_FUNC(Ret) name(args)`, trailing return types `auto f(int) -> int`, K&R C definitions `int f(a, b) int a; int b; { ... }`, function-pointer-returning functions `void (*signal(int, void (*)(int)))(int)` | `Function` | enclosing namespace or file | `"static"`, `"inline"`, `"extern"`, `"constexpr"`, `"consteval"`, `"noexcept"`, `"template"`, `"export"`, `"prototype"` (for declarations without body) | — |
| File/namespace `const`, `constexpr`, `constinit` variables and `static const`/`static constexpr`/`static constinit` `class`/`struct` members (excluding function prototypes and non-const mutable globals) | `Constant` | enclosing scope | `"static"`, `"extern"`, `"const"`, `"constexpr"`, `"constinit"`, `"inline"`, plus C++ access on class members | — |
| `#define NAME value` (non-empty) | `Constant` | file | `"macro"` | — |
| `#define NAME(args) body` | `Function` | file | `"macro"` | — |

#### Tricky Real-World Disambiguation Rules

These rules address the exact hazards encountered in `cpython`, `zstd`, `fmt`, and
`electron/shell`:

1. **Forward declarations vs definitions:** `struct Foo;`, `class Bar;`,
   `enum Baz : int;`, and `struct Foo *make_foo(void);` have no `{ ... }` body after the
   tag name and are **never** emitted as `Struct`/`Class`/`Enum` entities (in
   `struct Foo *make_foo(void);`, `make_foo` is emitted as `Function`).
2. **Macro-wrapped return types vs standalone macro invocations:**
   - `PyAPI_FUNC(PyObject *) Py_GetConstant(unsigned int id);` and
     `Py_LOCAL_INLINE(int) helper(int x) { ... }` have
     `<MacroIdent>(<ret-tokens>) <Name>(<params>) ;|{`—recognize `<Name>` as `Function`!
   - `_Py_DECLARE_STR(list_err, "msg");`, `DISALLOW_COPY_AND_ASSIGN(App);`,
     `Py_VISIT(self->x);`, `static_assert(sizeof(int) == 4, "msg");`, and
     `FMT_END_NAMESPACE` have a single call (or bare identifier) with no return type and
     no following parameter list—reject as non-declarations so macro invocations never
     become phantom functions!
3. **Standalone macro prefixes before real declarations:** Macros like `ZSTDLIB_API`,
   `FMT_API`, `FMT_CONSTEXPR`, `FMT_BEGIN_NAMESPACE`, `FMT_BEGIN_EXPORT`,
   `PyMODINIT_FUNC`, `WINAPI`, `API_EXPORT`, `DEPRECATED`, and attributes
   `[[nodiscard]]`, `[[gnu::visibility("default")]]`, `__attribute__((...))`,
   `__declspec(dllexport)`, `alignas(...)` may precede any class, struct, enum,
   function, or field. Skip attributes and unrecognized uppercase/prefix qualifiers
   cleanly without losing synchronization.
4. **C++ direct-initialized variables vs function prototypes (the “most vexing parse”
   surface):** At file or namespace scope, `std::vector<int> v(10, 0);` or
   `Foo bar("hello", 42);` has literal/expression arguments inside `(...)`, whereas a
   function prototype `int foo(int a, const char *b);` or `void bar(void);` or
   `int baz();` has type-like parameter tokens (or empty `()`). Inside `(...)` of a
   `;`-terminated candidate, reject as a variable initialization if any top-level
   argument begins with a numeric, string, or character literal, `&`, `!`, `-`, `+`, or
   contains an assignment/comparison expression outside `= default_val` or template
   `<...>`. (A `{ ... }`-bodied function definition is unambiguous once `)` is followed
   by `{`, qualifiers `const`/`noexcept`/`override`/`final`/`->`/`requires`, or K&R
   parameter declarations followed by `{`.)
5. **Struct/class macro lines without semicolons:** Inside `struct`/`class` bodies,
   macros like `PyObject_HEAD`, `PyObject_VAR_HEAD`, `Q_OBJECT`, `GENERATED_BODY()`
   appear on their own line without `;`. When scanning a member declaration and a line
   contains a single standalone identifier (or `IDENT(...)`) followed on the next line
   by a known type/qualifier/keyword or another member declaration, resynchronize
   cleanly at the line boundary instead of merging `PyObject_HEAD` into the next field’s
   type!
6. **C++ template `<...>` balance:** Distinguish template parameter/argument lists
   `template<typename T, int N = (1 > 0)>` and `std::map<K, std::vector<V>>` from
   shift/comparison operators `<<`, `>>`, `<=`, `>=`, `<=>` by respecting nested
   `(...)`, `[...]`, `{...}` while matching `<` and `>`, and splitting `>>` when closing
   nested template argument lists (C++11 right-angle-bracket rule).
7. **Function bodies:** Skip function/method/constructor bodies in O(N) balanced-brace
   time without emitting local variables, lambdas, or inner statements (matching how
   `fdu` models function scope; optional future support for nested local structs stays
   explicitly out of scope for v1 to keep output clean and fast).
8. **Error, limit, and recursion handling:**
   - Reject files exceeding `limits.max_file_bytes` or `u32::MAX` with
     `FileOutcome::Capped`.
   - Reject invalid UTF-8 with `FileOutcome::Unsupported` via `decode_utf8`.
   - Enforce `MAX_NESTING_DEPTH = 256` uniformly across every scope and delimiter
     path—including `(`, `[`, `{`, and `<` nesting inside skipped function bodies,
     parameter lists, base-class lists, template brackets, and preprocessor conditional
     stacks—returning `FileOutcome::Capped` atomically on adversarial deeply nested
     inputs (never overflowing the stack).
   - Wire `StructureLanguage::C | StructureLanguage::Cpp` in `structure_preflight.rs`
     (returning `Ok(())` like `StructureLanguage::Lean` because `structure_c_cpp` is
     strictly iterative and enforces `MAX_NESTING_DEPTH` directly across its own
     preprocessor-and-raw-string-aware scanner).
   - Enforce `limits.max_entities_per_file`, `limits.max_relations_per_file`, and
     `MAX_FILE_RELATION_TARGET_BYTES` incrementally while collecting temporary item
     lists (namespace segments, typedef aliases, multi-declarator fields/constants, and
     anonymous typedef placeholders) so untrusted inputs cannot allocate unbounded
     intermediate buffers before `enforce_per_file_limits` runs.
   - Fail closed with `FileOutcome::ParseError` (zero leaked entities or edges) on
     unterminated lexical inputs outside `#if 0` (unterminated `/*` block comment,
     ordinary string/char literal, or C++ raw string literal), unclosed scopes or
     delimiters at EOF, or incomplete non-empty declarations truncated before `;` or
     `{`, while admitting valid unpreprocessed C and C++ (including split-header
     conditional idioms) cleanly.
   - Validate at the `graph_structure_export.rs` worker boundary that any admitted
     `FileStructure.language` matches the resolved active dialect before emission,
     rejecting mismatches as `FileOutcome::Unsupported` with zero leaked records.

## Iterative Real-World Corpus Validation Plan

Matching the repository’s planned parser qualification runbook
(`docs/project/guides/parser-qualification.md`, introduced in Layer 2) and how prior
languages were qualified against native compilers on real repositories
(`docs/project/research/evidence/code-structure-corpus-2026-12-04.md`), implementation
includes an explicit **multi-pass corpus iteration phase** before promoting the PRs out
of draft:

### Reference Corpora

| Corpus | Pinned Revision | Language Focus | Supported Files (Spike Total) | Why Included |
| --- | --- | --- | ---: | --- |
| `python/cpython` | `92dbd07ec05e` (`92dbd07`) | C99/C11 (`.c`, `.h`) | 1,154 (1,154) | Heavy production macros (`PyAPI_FUNC`, `PyObject_HEAD`, `Py_LOCAL_INLINE`), `typedef struct`, `#ifdef __cplusplus`, header prototypes, Clinic headers |
| `facebook/zstd` | `9943ea1f2693` (`9943ea1`) | Systems C and C++ (`pzstd`) | 282 (284 incl. 2 `.inl` tables) | Mixed C and C++ `.h` headers in one repository, compiler attributes, bitfields, inline functions, compilable with `clang -Ilib` |
| `fmtlib/fmt` | `d7148382a8d8` (`d714838`) | Modern C++11–C++23 (`.h`, `.cc`, `.cppm`) | 77 (77) | Templates, concepts, `constexpr`/`consteval`, C++20 modules (`module;`, `export module fmt;`), namespaces, operators, out-of-line methods, compilable with `clang++ -std=c++20 -Iinclude` |
| `electron/shell` | `1c1c13234f60` (`v22.3.26`) | Chromium-style C++20 (`.h`, `.cc`) | 703 (703) | Large application C++ with `.h` headers, deep namespaces, multiple inheritance, `override`/`final`, deleted constructors, `#if BUILDFLAG(...)` |
| **Total** | — | — | **2,216** (2,218 spike) | 43.97 MiB across four distinct C and C++ dialects and code styles |

### Independent Oracles

1. **Compiler AST oracle (`Apple clang 21.0.0`, `clang` and
   `clang++ -fsyntax-only -Xclang -ast-dump=json`):**
   - Run on a comprehensive self-contained C89/C11/C23 and C++11/14/17/20/23
     differential and adversarial stress suite (`-std=c17`, `-std=c23`, `-std=c++20`)
     covering every construct in the entity and relation tables above.
   - Run on real compilable upstream files from `zstd` (`lib/common`, `lib/compress`,
     `lib/decompress`, `lib/dictBuilder`, `lib/legacy` with
     `-x c -std=c11 -Ilib -Ilib/common -Ilib/dictBuilder -Ilib/legacy`), `fmt`
     (`src/*.cc`, `include/fmt/*.h` with `-x c++ -std=c++20 -Iinclude`), and `cpython`
     (compilable `.c` units and `Include/*.h` headers via `Python.h` with generated
     `pyconfig.h` and `-IInclude -IInclude/internal -I.`), paired with `clang -E`
     active-line attribution.
   - **Target:** 100% exact match on every source-declared entity kind, name, parent
     hierarchy, byte/line span, and inheritance edge (with macro-expanded synthetic AST
     nodes and inactive `#ifdef` branches explicitly separated and accounted for).
2. **Whole-repository CST oracle (`tree-sitter-c` `0.24.2` and `tree-sitter-cpp`
   `0.23.4`):**
   - Run across all 2,216 supported C and C++ files of `cpython`, `zstd`, `fmt`, and
     `electron/shell`.
   - On every file where `tree-sitter` parses cleanly (`errors == 0`), compare extracted
     `namespace`, `class`, `struct`, `union`, `enum`, `typedef`, `using`, `concept`,
     `function` definitions, `#include` imports, and `#define` macros entity-by-entity.
   - On files where `tree-sitter` fails (`errors > 0`, e.g. `cpython`’s `PyAPI_FUNC` and
     `fmt`’s `FMT_BEGIN_NAMESPACE`), spot-check and verify that `fdu-c-cpp` admits the
     file cleanly and extracts the real declarations `tree-sitter` missed.

### Iteration Protocol

1. **Pass 1 (Baseline):** Run compiled `fdu --extract=graph` across all four corpora and
   the `clang`/`clang++` oracle suite.
   Measure admission rate, throughput (MiB/s), `.h` classification accuracy, and record
   full categorized before-counts of missing, extra, wrong-kind, wrong-parent,
   wrong-span, and wrong-edge discrepancies.
2. **Pass 2+ (Targeted Fixes and Regression Tests):** Fix every real bug class exposed
   by prior passes (including K&R parameter lists, nested function-pointer declarations,
   struct-body macro lines, template-specialization constructors, trailing attributes,
   C++11 `T&&` rvalue prototypes, C++20 `requires` clauses, function-try-blocks,
   anonymous `struct`/`union` members, `#if 0`/`#else` stack reconciliation, and
   malformed EOF handling).
   Add a focused permanent unit test in `structure_c_cpp.rs` or `structure_c_header.rs`
   for every fixed real-world idiom.
3. **Convergence Gate:** Stop iterating only when:
   - The `clang`/`clang++` compiler AST oracle suite and compilable real `cpython`,
     `zstd`, and `fmt` files achieve **0 real parser bugs** across source-declared
     entities, parent chains, spans, and inheritance/import edges.
   - All 2,216 supported files across `cpython`, `zstd`, `fmt`, and `electron/shell`
     extract with **zero panics**, near-100% clean admission on valid source, and high
     throughput.
   - Every remaining difference vs `clang` or `tree-sitter` is mapped to a
     pre-registered non-goal (macro expansion, inactive `#ifdef` branches,
     function-local declarations, or typedef-only function declarations).
   - Commit the reproducible convergence record to
     `docs/project/research/evidence/parser-qualification-c-cpp-2027-01-01.md` with
     pinned SHAs, compiler flags, Pass 1 → Final pass before/after metrics, and seeded
     human sanity checks.
     Keep all compiler and `tree-sitter` oracle tools strictly outside production
     dependencies.

## Surface Integration Checklist

Every surface reads from `fdu-core`’s `StructureLanguage` and `StructureRegistry`:

| Layer | Files | Changes |
| --- | --- | --- |
| Core extractor (`fdu-core`) | `crates/fdu-core/src/structure/structure_c_lex.rs`, `crates/fdu-core/src/structure/structure_c_header.rs` (unconditional), `crates/fdu-core/src/structure/structure_c_cpp.rs` + `c_cpp_declarator.rs` (new) | Shared zero-dependency C/C++ lexer, O(N) `.h` C-vs-C++ dialect classifier, preprocessor-aware declaration/relation parser, unit, adversarial, and differential regression tests |
| Core registry, docs, and preflight | `crates/fdu-core/Cargo.toml`, `crates/fdu-core/src/lib.rs`, `crates/fdu-core/src/structure.rs`, `crates/fdu-core/src/structure/structure_preflight.rs` | `StructureLanguage::C`, `StructureLanguage::Cpp`, aliases, extensions, `StructureRegistry::builtin()` registration, updated crate and API docs |
| Core graph export | `crates/fdu-core/src/graph/graph_structure_export.rs` | Ambiguous `.h` verified-source dialect resolution, `structure.language == resolved_lang` validation, `structure.language` propagation to emitted entity nodes and edges, exact tuple and limit tests |
| CLI contract test | `crates/fdu/tests/cli_graph_export_contract.rs` | Add `"fdu-c-cpp"` to expected built-in producers; assert exact file/entity/edge/span tuples, `inventory.scope.languages`, `.h` filters, and malformed EOF exit-2 behavior |
| CLI help, docs, skill | `crates/fdu/src/cli.rs`, `crates/fdu/src/cli/cli_graph_extraction.rs`, `crates/fdu/src/skills/SKILL.md` | Document `c` and `cpp` (`c++`, `cxx`, `cc`, `hpp`) dialects and `.h` disambiguation consistently across `--help`, `--docs`, and `--skill` |
| Python package | `crates/fdu-py/python/fdu/_api.py`, `crates/fdu-py/README.md`, `crates/fdu-py/tests/test_prepared_graph.py` | Update `languages` docstring and README; add exact tuple, malformed-file, and JSON/JSONL filter tests across `.c`, `.h`, `.hpp`, `.cpp` |
| User, wire, crate, and architecture docs | `README.md`, `TODO.md`, `AGENTS.md`, `crates/fdu/README.md`, `crates/fdu-core/README.md`, `docs/machine-output.md`, `docs/usage.md`, `docs/README.md`, `docs/project/guides/graph-extraction.md`, `docs/project/guides/parser-qualification.md`, `docs/project/guides/release-process.md`, `docs/project/architecture/fdu-engine-architecture.md`, `docs/project/architecture/fdu-surface-architecture.md`, `docs/project/architecture/fdu-design-principles.md`, `docs/project/research/evidence/parser-qualification-c-cpp-2027-01-01.md` | Add `fdu-c-cpp` to language lists, document `fdu.graph/1` `.h` and `inventory.scope.languages` contracts, codify tiered multi-codebase standard-parser qualification, and commit the C/C++ qualification record |
| Goldens and Python parity | `tests/golden/cli-surface.tryscript.md`, `tests/golden/cli-graph.tryscript.md` (new), `tests/parity/deviations-python.diff` | Update `--help`, `--docs`, and `--skill` golden expectations, add portable full-output C/C++ `--extract=graph` `tryscript` goldens, and update only the `--docs` diff hunks in `deviations-python.diff` (preserving all Linux platform-dependent hunks intact) |

## Phased Delivery (Formal GitHub Stack)

Deliver this work as a three-layer formal GitHub stack (`gh stack`), where every layer
is self-contained and passes full CI:

- **Layer 0 (`plan/c-cpp-graph-extraction`):** This end-to-end plan specification and
  spike findings (`fdu-lwqq`).
- **Layer 1 (`feat/c-cpp-extractor-core`):** Shared unconditional `structure_c_lex.rs`
  and `structure_c_header.rs`, pure-Rust `structure_c_cpp.rs` (+ `c_cpp_declarator.rs`)
  extractor, `StructureLanguage::C` and `StructureLanguage::Cpp`, `.h` verified-source
  disambiguation in `graph_structure_export.rs`, preflight wiring,
  `cli_graph_export_contract.rs` update, full unit and adversarial test suite, and
  iterative convergence across `cpython`, `zstd`, `fmt`, and `electron/shell` against
  `clang`/`clang++` and `tree-sitter`.
- **Layer 2 (`feat/c-cpp-surfaces-and-docs`):** CLI help and skill text, Python API
  docstrings and tests, user and architecture documentation, `AGENTS.md` and
  `docs/project/guides/parser-qualification.md`, committed qualification evidence at
  `docs/project/research/evidence/parser-qualification-c-cpp-2027-01-01.md`, portable
  goldens (`cli-surface.tryscript.md` and `cli-graph.tryscript.md`), and Python parity
  `--docs` diff hunks.

## Verification Gates

Every implementation layer must pass before pushing:

- `make check` (fmt, clippy, unit and integration tests, `--no-default-features`
  lib-only build, module-name lint, docs format check, golden portability check, Python
  wheel and sdist smoke tests, Python parity)
- `make cross-lint` across all five targets in `CROSS_TARGETS` (`x86_64-apple-darwin`,
  `x86_64-pc-windows-msvc`, `i686-unknown-linux-gnu`, `x86_64-unknown-linux-musl`,
  `aarch64-unknown-linux-gnu`)
- All GitHub Actions CI checks green on every PR in the stack

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
