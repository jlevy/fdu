# Parser Qualification Evidence: C and C++ (`fdu-c-cpp`)

**Date:** 2027-01-01

**Extractor:** `fdu-c-cpp` v1 (`crates/fdu-core/src/structure/structure_c_lex.rs`,
`structure_c_header.rs`, `structure_c_cpp.rs`, and
`structure_c_cpp/c_cpp_declarator.rs`)

**Engine Commit:** `c0ba4289b` (`feat/c-cpp-extractor-core`, Stack #529)

**Toolchain:** Rust `1.100.0` (pinned in `rust-toolchain.toml`), `arm64-apple-darwin`

**Runbook:**
[Language Parser Qualification Standard and Runbook](../../guides/parser-qualification.md)

## Executive Summary

`fdu-c-cpp` qualified iteratively over six passes against two independent oracles:

1. **Apple Clang 21.0.0 (`clang-2100.1.1.101`)** AST dumps
   (`-fsyntax-only -Xclang -ast-dump=json`) paired with `clang -E` active-line
   attribution across **390 unique real compilable upstream files** (391 per-pass
   comparisons: `cpython` 160 `.c` files, `cpython` 109 `Include/*.h` headers via
   `Include/Python.h`, 12 additional standalone-compiled `Include/*.h` headers — 13
   standalone compiled total with `pytypedefs.h` in both buckets — `zstd/lib/` 89 files,
   and `fmt` 20 files; 21,196 Clang AST entity comparisons), plus **22 Clang-compiled
   C11, C23, CRLF, and C++20 stress fixtures**.
2. **`tree-sitter-c` `0.24.2` and `tree-sitter-cpp` `0.23.4`** whole-repository CST
   sweeps across **2,216 supported C and C++ files (43.76 MiB)** spanning four pinned
   upstream codebases (`cpython`, `zstd`, `fmt`, and `electron/shell`).

By Pass 6 (`c0ba4289b`, unifying lexing in `structure_c_lex.rs`, replacing raw-byte `.h`
scanning with a pull-based token classifier, eliminating speculative declarator rewind,
and resolving every finding in PR #528 Reviews A–D and PR #530 Reviews A–B), `fdu-c-cpp`
panicked zero times, admitted **100% of valid C and C++ translation units**
(`2,185 / 2,216` admitted; all 31 unreliable files are verified non-C/C++ files that
Clang also rejects), achieved **0 remaining unattributed real parser bugs** across the
390-file Clang AST corpus and 22-file stress suite, and verified linear O(N) runtime and
bounded peak RSS in release mode across every adversarial reproducer (`C1`–`C8`,
`D1`–`D3`).

## Pinned Corpora and Reconciled File Denominator

| Repository | Upstream URL | Pinned Commit SHA | Focus | Supported Files | Supported Size (MiB) | Initial Spike Files (Size MiB) |
| --- | --- | --- | --- | ---: | ---: | ---: |
| `cpython` | `https://github.com/python/cpython` | `92dbd07ec05e72c5d101e9e30638ae77b8ba844d` (`92dbd07`) | C99/C11 headers and runtime | 1,154 | 32.35 | 1,154 (32.35) |
| `zstd` | `https://github.com/facebook/zstd` | `9943ea1f2693dc150750b9b90ab728544431091d` (`9943ea1`) | Systems C and `contrib/pzstd` C++ | 282 | 5.59 | 284 (5.80) |
| `fmt` | `https://github.com/fmtlib/fmt` | `d7148382a8d8d2407a1a11e5cb05980b06999232` (`d714838`) | Modern C++11–C++23 and modules | 77 | 2.50 | 77 (2.50) |
| `electron/shell` | `https://github.com/electron/electron` (`shell/`) | `1c1c13234f606f80b5684d4846f4ab52df4a9d28` (`v22.3.26`) | Chromium-style C++20 code | 703 | 3.32 | 703 (3.32) |
| **Total** | — | — | — | **2,216** | **43.76** | **2,218 (43.97)** |

**Reconciling 2,216 (43.76 MiB) versus 2,218 (43.97 MiB):** The initial `fdu-lwqq` spike
included `.inl`, matching two zstd raw byte-array tables (0.21 MiB combined:
`build/single_file_libs/examples/testcard-dxt1.inl` and `testcard-zstd.inl`). Because
`.inl` is excluded from `StructureLanguage`’s 14 C/C++ extensions, the exact supported
denominator is **2,216 files (43.76 MiB)**.

## Replay Commands and AST Projection Specification

- **`fdu` command:**
  `fdu --cache=off --no-gitignore --extract=graph --graph-lang=c,cpp --allow-partial --format=json <repo>`
- **Compiler AST oracle (Apple clang `21.0.0`, `clang-2100.1.1.101`,
  `arm64-apple-darwin25.5.0`):**
  - `zstd/lib/` (89 compiled `.c` and `.h`):
    `clang -x c -std=c11 -fsyntax-only -Xclang -ast-dump=json -DZSTD_MULTITHREAD -Ilib -Ilib/common -Ilib/compress -Ilib/decompress -Ilib/dictBuilder -Ilib/legacy -Ilib/deprecated <file>`
  - `fmt` (20 compiled `src/*.cc` and `include/fmt/*.h`):
    `clang++ -x c++ -std=c++20 -fsyntax-only -Xclang -ast-dump=json -Iinclude <file>`
    (with `-x c -std=c11` for `include/fmt/fmt-c.h`)
  - `cpython` (160 `.c`, 13 standalone `.h`, and 109 `Include/*.h` via
    `Include/Python.h` with generated `pyconfig.h`):
    `clang -x c -std=c11 -fsyntax-only -Xclang -ast-dump=json -DPy_BUILD_CORE -I<build> -IInclude -IInclude/internal -IInclude/internal/mimalloc -IObjects -IPython -IParser -IModules -IModules/expat <file>`
  - Synthetic stress suite (22 self-contained files): `-x c -std=c11`, `-x c -std=c23`,
    and `-x c++ -std=c++20`.
  - Active preprocessor line filtering: matching `clang -E` pass per file to distinguish
    active lines from inactive `#ifdef` branches.
- **Projection and diff criteria:** Project Clang AST nodes (`NamespaceDecl`,
  `CXXRecordDecl`/`RecordDecl`, `EnumDecl`, `FieldDecl`/`EnumConstantDecl`,
  `TypedefDecl`/`TypeAliasDecl`, `ConceptDecl`,
  `CXXConstructorDecl`/`CXXDestructorDecl`, `CXXMethodDecl`/`CXXConversionDecl`,
  `FunctionDecl`, and top-level/static `const` `VarDecl`) belonging to the target file
  to `fdu.graph/1` kinds, matching by normalized name and start line (`<= 15` line
  window), and comparing `(kind, parent, start/end line_span, inherits, imports)`.
  Remaining deltas are partitioned into macro-expanded Clang nodes, inactive-branch
  `fdu` nodes, pre-registered non-goals, and real parser defects.
- **Whole-repository CST oracle:** `tree-sitter` `0.26.13`, `tree-sitter-c` `0.24.2`,
  and `tree-sitter-cpp` `0.23.4` (external scratch probe only; zero production
  dependency).

## Convergence History (Pass 1 through Pass 6)

- **Pass 1 (`fdu-lwqq` spike baseline):** Evaluated `tree-sitter-c`/`cpp`, `lang-c`,
  `clang-sys`, and an initial pure-Rust prototype across all four repos; `tree-sitter`
  emitted CST `ERROR` nodes on 44–68% of `zstd`/`fmt`/`cpython` and broke 4 of 5
  `CROSS_TARGETS`, establishing the pure-Rust architecture.
- **Pass 2–Pass 3 (initial PR #528 implementation):** Built full C/C++ extraction and
  ran the first 390-file Apple Clang 21 AST oracle sweep, surfacing 10+ stress-suite
  defects, 30 missing initializer `#include` edges, 22 dropped hidden friends, 62
  misclassified constructors, 13 dropped by-value struct fields, and 61 multi-line span
  deltas.
- **Pass 4–Pass 5 (`0fa69e912`):** Resolved all Pass 3 AST discrepancies, Review A
  Blockers/Highs (`#if 0` nesting, fail-closed EOF, `.h` disambiguation, O(N)
  `class [[`), and confirmed 2,185/2,216 admission.
- **Pass 6 (`c0ba4289b`, final):** Unified lexing and preprocessor guards into
  `structure_c_lex.rs` (16-byte `Token`), rewrote `structure_c_header.rs` as a
  pull-based token classifier, replaced speculative declarator rewind with single-pass
  `c_cpp_declarator.rs`, resolved all PR #528 Reviews A–D (`A1`–`A11`, `B1`–`B13`,
  `C1`–`C8`, `D1`–`D3`) and PR #530 Review B (`B2`–`B3`), and re-verified all 2,216
  files and all 390 unique Clang-compiled upstream files.

### Whole-Corpus Admission, Throughput, and `.h` Classification (Pass 6, `c0ba4289b`)

| Corpus | Supported Files | Admitted | Unreliable (Verified Non-C/C++) | Entities | Relations | Debug Wall Time (s) | `.h` Classification (`c` / `cpp`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `cpython` (`92dbd07`) | 1,154 | 1,137 | 17 | 59,515 | 5,411 | 6.01 | 641 C / 0 C++ (100% C) |
| `zstd` (`9943ea1`) | 282 | 282 | 0 | 11,164 | 1,633 | 0.30 | 103 C / 13 C++ (all 13 `pzstd`, 100%) |
| `fmt` (`d714838`) | 77 | 77 | 0 | 10,169 | 1,149 | 0.52 | 2 C / 25 C++ (100%) |
| `electron/shell` (`1c1c132`) | 703 | 689 | 14 | 14,373 | 6,894 | 0.49 | 4 C / 343 C++ (100% of C/C++ headers) |
| **Total** | **2,216** | **2,185** | **31** | **95,221** | **15,087** | **7.32** | — |

**Exact accounting of all 31 unreliable files (none are valid standalone C or C++):**

- **25 Objective-C Cocoa `.h` headers** (`@interface ... @end`, rejected by `clang -x c`
  and `clang++ -x c++`): 14 in
  `electron/shell/browser/{mac,notifications/mac,ui/cocoa}/` and 11 in
  `cpython/{Mac/PythonLauncher,Platforms/Apple/testbed}/`.
- **4 raw comma-separated array-body fragments**
  (`cpython/Modules/expat/{ascii,iascii,latin1,utf8}tab.h`).
- **2 non-C source files:** `cpython/Lib/test/clinic.test.c` (Argument Clinic DSL
  fixture) and `cpython/Misc/platform_triplet.c` (configure shell probe).

### Apple Clang 21 AST Deep Oracle: Pass 3 vs. Pass 5 vs. Pass 6 (390 Unique Files)

Across all 390 unique compilable upstream files (391 per-pass bucket evaluations;
`cpython` 160 `.c` [10,952 Clang entities], `cpython` 13 standalone `.h` [45], `cpython`
109 `Include/*.h` via `Python.h` [2,719], `fmt` 20 files [2,790], `zstd/lib` 89 files
[4,690]):

| Metric (390 Unique Compilable Upstream Files) | Pass 3 (Initial #528) | Pass 5 (`0fa69e912`) | Pass 6 (`c0ba4289b`) | Notes / Resolution |
| --- | ---: | ---: | ---: | --- |
| Missing `#include` edges inside initializers (`xmltok.c`) | 4 headers / 30 edges | **0** | **0** | Single-pass preproc handling in `c_cpp_declarator.rs` |
| Dropped hidden-friend inline definitions (`fmt`) | 22 | **0** | **0** | Emit `{...}`-bodied `friend` defs as `Function` (`"friend"`) |
| Misclassified `{fmt}` constructors (`method` vs `constructor`) | 62 | **0** | **0** | Strip `<...>` before `rsplit("::")` and support macro prefixes |
| Dropped by-value `struct`/`union` fields (`cpython`) | 13 | **0** | **0** | Separate elaborated record specifiers from declarators |
| `cpython` 160 `.c`: `kind_mm` / `parent_mm` / `inh_mm` / `inc_miss` | 0 / 0 / 0 / 30 | **0 / 0 / 0 / 0** | **0 / 0 / 0 / 0** | 9,993 matched (3 orphan file-scope anon-struct fields removed per B2) |
| `cpython` 160 `.c`: `span_mm` (total) | 31+ | 16 | **15** | Improved by 1 via generalized macro-line reset |
| `cpython` 13 standalone `.h`: matched / all mismatches | 45 / 0 | **45 / 0** | **45 / 0** | 100% exact match |
| `cpython` 109 `Include/*.h` via `Python.h`: `kind_mm` / `parent_mm` / `span_mm >= 2` | 0 / 0 / 5 | **0 / 0 / 0** | **0 / 0 / 0** | 2,531 matched, 0 kind/parent/span mismatches |
| `fmt` 20 files: matched / `inc_miss` / `missing_hidden_friend` | — | **2,665 / 0 / 0** | **2,665 / 0 / 0** | Bit-for-bit identical after lexer unification and refactor |
| `zstd/lib` 89 files: matched / `kind_mm` / `parent_mm` / `inh_mm` | — | **4,469 / 0 / 0 / 0** | **4,469 / 0 / 0 / 0** | Bit-for-bit identical across 4,469 matched entities |
| 22-file C11 / C23 / CRLF / C++20 Clang stress suite (real bugs) | 10+ | **0** | **0** | Zero real parser bugs |

**Pre-registered non-goal accounting for remaining Clang AST deltas:**

- **Macro expansion and renaming:** 1,286 macro-generated Clang AST nodes (`PyExpat_*`,
  `ZSTD_XXH*`, `_PyCode_DEF`, `FMT_BEGIN_NAMESPACE` expanding to `namespace v12`).
- **Function-type typedef prototypes:** 69 declarations in `cpython/Modules/expat/`
  (`static Processor prologProcessor;`) requiring a semantic type table.
- **Anonymous-type named fields and file-scope anonymous structs (Review A A14, Review B
  B2):** Named anonymous inner fields (`struct { int x; } inner;`: 3 in `zstd`, 9 in
  `fmt`, 16 in `cpython`) emit `Field inner` without promoting `x`, and file-scope
  anonymous structs (`static struct { ... } state_freelists;` in `Python/pystate.c`, 3
  fields) emit no orphan `Field` with `parent: None`.
- **Mutable pointers to `const` (Review A A14):** `const T *ptr;` is a mutable pointer,
  not a `Constant` binding; `int *const q = 0;` and `const` values emit `Constant`.
- **Template specialization names:** `fdu-c-cpp` preserves source-written template
  arguments (`formatter<std::tm, Char>`, `operator std::vector<int>`) rather than
  Clang’s canonicalized internal spellings.

## Release-Mode O(N), Peak-RSS, and Adversarial Verification (`c0ba4289b`)

Verified on the release binary (`cargo build --release --bin fdu`, median of 3 runs,
`/usr/bin/time -l` peak RSS on macOS) and latched as permanent unit tests in
`structure_c_cpp.rs` and `structure_c_header.rs`:

| Adversarial Probe (PR #528 Review C / D) | Size | Pass 5 (`0fa69e912`) | Pass 6 (`c0ba4289b`) | Status |
| --- | ---: | --- | --- | --- |
| `C1a`: `typedef int x __attribute__((a))*16K y;` (`.c`) | 296.9 KiB | 12,045.9 ms | **45.7 ms** (12.7 MiB RSS) | **263× faster**, O(N) |
| `C1b`: `struct S { int x MACRO(0)*16K y; };` (`.c`) | 140.6 KiB | 4,083.7 ms | **20.9 ms** (11.1 MiB RSS) | **195× faster**, O(N) |
| `C2a`: `namespace <100B>::...` × 4K (`.cpp`) | 390.6 KiB | 908.2 ms / 823.6 MiB RSS | **19.3 ms / 9.4 MiB RSS** (`Capped`, rc=2) | **87× less RAM**, capped |
| `C3`: `int x0(0), ..., x31999(0);` (`.cpp`) | 332.9 KiB | 2,261.2 ms | **30.8 ms** (20.4 MiB RSS) | **73× faster**, O(N) |
| `C4a`/`C4b`: `#define X \'` × 64K (`.c` / `.h` filter) | 125.0 KiB | 2,588.1 ms / 2,454.4 ms | **16.1 ms / 21.7 ms** (9.0 MiB RSS) | **113–160× faster**, O(N) |
| `C5`: 4 MiB dense `;` tokens (`.c`) | 4,096.0 KiB | 204.8 MiB RSS (48 B `Token`) | **76.9 MiB RSS** (16 B `Token`) | **2.7× lower RSS** |
| `D1`: 9,999 `#include`s + 200K `typedef enum{};` | 3,309.4 KiB | 2,314.4 ms | **111.3 ms** (31.4 MiB RSS) | **21× faster**, O(1) cleanup |
| `D2a`: 4 MiB `{` in `.h` (`--graph-lang=cpp`) | 4,096.0 KiB | 110.2 MiB RSS | **12.8 MiB RSS** | **8.6× lower RSS** |
| `D2b`: `struct S {` + 120×`a(` + 3.5 MiB string (`.h`) | 3,418.2 KiB | 467.3 ms | **26.3 ms** (12.1 MiB RSS) | **18× faster**, bounded |
| `D3`: 50K nested `[` in `f(...)` / 50K `#ifdef` | 97.7 / 781.3 KiB | Admitted (bypassed 256 cap) | **16.7 / 16.2 ms** (`Capped`, rc=2) | Uniform 256 cap enforced |

Fail-closed EOF (unterminated block comments, strings, raw strings, braces, parens,
`#if`, `catch (...)`, `static_assert`, explicit template instantiations, and truncated
declarations) and worker-boundary `structure.language` validation are pinned across
`fdu-core`, CLI contract tests, portable `tryscript` goldens (`cli-graph.tryscript.md`),
and Python wheel parity tests.

## Seeded Human Sanity Sample (Seed `20270101`)

A deterministic random sample of **50 entities** and **50 edges** drawn across all four
pinned corpora verified `50 / 50` exact span bounds and name slices (`49 / 50` exact
source declarations; `1 / 50` in `zstd/zlibWrapper/examples/minigzip.c:332` exercised
the pre-preprocessor `_Z_OF((...))` K&R macro non-goal) and `50 / 50` exact edge spans
and targets.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
