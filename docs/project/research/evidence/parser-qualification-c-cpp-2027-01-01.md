# Parser Qualification Evidence: C and C++ (`fdu-c-cpp`)

**Date:** 2027-01-01

**Extractor:** `fdu-c-cpp` v1 (`crates/fdu-core/src/structure/structure_c_cpp.rs` and
`crates/fdu-core/src/structure/structure_c_header.rs`)

**Engine Commit:** `0fa69e912` (`feat/c-cpp-extractor-core`, Stack #529)

**Toolchain:** Rust `1.100.0` (pinned in `rust-toolchain.toml`), `arm64-apple-darwin`

**Runbook:**
[Language Parser Qualification Standard and Runbook](../../guides/parser-qualification.md)

## Executive Summary

`fdu-c-cpp` was qualified iteratively over five passes against two independent oracles:

1. **Apple Clang 21.0.0 (`clang-2100.1.1.101`)** AST dumps
   (`-fsyntax-only -Xclang -ast-dump=json`) paired with `clang -E` active-line
   attribution across **378 real compilable upstream files (21,196 Clang AST entities)**
   in `cpython`, `zstd`, and `fmt`, plus **22 Clang-compiled C11, C23, CRLF, and C++20
   stress fixtures**.
2. **`tree-sitter-c` `0.24.2` and `tree-sitter-cpp` `0.23.4`** whole-repository CST
   sweeps across **2,216 supported C and C++ files (43.97 MiB)** spanning four pinned
   upstream codebases (`cpython`, `zstd`, `fmt`, and `electron/shell`).

By Pass 5, all 30+ real parser, disambiguator, and export defects identified across Pass
1 through Pass 4 (including every Blocker, High, and Medium finding from PR #530 Review
A and independent AST, Rust correctness, and adversarial audits) were fixed with
permanent regression tests.
Across all 2,216 supported C and C++ files, `fdu-c-cpp` panicked zero times, admitted
**100% of valid C and C++ translation units** (`zstd` 282/282, `fmt` 77/77, `cpython`
1,137/1,154, `electron/shell` 689/703, with the 31 unreliable files consisting strictly
of non-C/C++ files sharing `.h` or `.c` extensions that Clang also rejects), and
achieved **0 remaining unattributed real parser bugs** across the 378-file Clang AST
corpus and 22-file stress suite.

## Pinned Corpora and Reconciled File Denominator

| Repository | Upstream URL | Pinned Commit SHA | Tag / Focus | Supported C and C++ Files | Initial Spike Total | Size (MiB) |
| --- | --- | --- | --- | ---: | ---: | ---: |
| `cpython` | `https://github.com/python/cpython` | `92dbd07ec05e72c5d101e9e30638ae77b8ba844d` (`92dbd07`) | C99/C11 headers and runtime | 1,154 | 1,154 | 32.35 |
| `zstd` | `https://github.com/facebook/zstd` | `9943ea1f2693dc150750b9b90ab728544431091d` (`9943ea1`) | Systems C and `contrib/pzstd` C++ | 282 | 284 | 5.80 |
| `fmt` | `https://github.com/fmtlib/fmt` | `d7148382a8d8d2407a1a11e5cb05980b06999232` (`d714838`) | Modern C++11–C++23 and C++20 modules | 77 | 77 | 2.50 |
| `electron/shell` | `https://github.com/electron/electron` (`shell/`) | `1c1c13234f606f80b5684d4846f4ab52df4a9d28` (`v22.3.26`) | Chromium-style C++20 application code | 703 | 703 | 3.32 |
| **Total** | — | — | — | **2,216** | **2,218** | **43.97** |

**Reconciling 2,216 versus 2,218 files (`zstd` 282 versus 284):** The initial `fdu-lwqq`
spike included `.inl` when scanning `zstd`, matching two raw C byte-array data tables
(`build/single_file_libs/examples/testcard-dxt1.inl` and
`build/single_file_libs/examples/testcard-zstd.inl`). Because `.inl` files are excluded
from `StructureLanguage`’s 14 C and C++ extensions (`.c`, `.h`, `.cc`, `.cpp`, `.cxx`,
`.hh`, `.hpp`, `.hxx`, `.ipp`, `.tpp`, `.ixx`, `.cppm`, `.c++`, `.h++`), the exact
supported file denominator across the four repositories is **2,216**.

## Oracle Versions and Compiler Commands

- **Compiler AST oracle:** Apple clang `21.0.0` (`clang-2100.1.1.101`,
  `arm64-apple-darwin25.5.0`)
  - `zstd/lib/` (89 compiled `.c` and `.h` files):
    `clang -x c -std=c11 -fsyntax-only -Xclang -ast-dump=json -Ilib -Ilib/common -Ilib/dictBuilder -Ilib/legacy`
  - `fmt` (20 compiled `src/*.cc` and `include/fmt/*.h` files):
    `clang++ -x c++ -std=c++20 -fsyntax-only -Xclang -ast-dump=json -Iinclude`
  - `cpython` (160 `.c` files and 109 `Include/*.h` headers via `Include/Python.h`,
    using generated `pyconfig.h`):
    `clang -x c -std=c11 -fsyntax-only -Xclang -ast-dump=json -IInclude -IInclude/internal -I.`
  - Synthetic stress suite (22 self-contained files): `-x c -std=c17`, `-x c -std=c23`,
    and `-x c++ -std=c++20`
  - Active preprocessor line filtering: matching `clang -E` invocation on each compiled
    translation unit so inactive `#ifdef` branches are separated from active AST nodes.
- **Whole-repository CST oracle:** `tree-sitter` `0.26.13`, `tree-sitter-c` `0.24.2`,
  and `tree-sitter-cpp` `0.23.4` (external scratch probe only; zero production
  dependency).
- **`fdu` invocation under test:**
  `fdu --cache=off --no-gitignore --extract=graph --graph-lang=c,cpp --allow-partial --format=json <repo>`

## Convergence History (Pass 1 through Pass 5)

### Whole-Corpus Admission, Throughput, and `.h` Classification (2,216 Supported Files)

| Corpus | Supported Files | Admitted | Unreliable (Verified Non-C/C++) | Entities | Relations | Debug Wall Time (s) | `.h` Classification (`c` / `cpp`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `cpython` (`92dbd07`) | 1,154 | 1,137 | 17 | 59,472 | 5,411 | 1.92 | 630 C / 0 C++ (100% C) |
| `zstd` (`9943ea1`) | 282 | 282 | 0 | 11,169 | 1,633 | 0.20 | 99 C / 13 C++ (all 13 `pzstd`, 100%) |
| `fmt` (`d714838`) | 77 | 77 | 0 | 10,243 | 1,149 | 0.13 | 1 C (`fmt-c.h`) / 25 C++ (100%) |
| `electron/shell` (`1c1c132`) | 703 | 689 | 14 | 14,177 | 6,894 | 0.26 | 4 C / 343 C++ (100% of C/C++ headers) |
| **Total** | **2,216** | **2,185** | **31** | **95,061** | **15,087** | **2.51** | — |

**Exact accounting of all 31 unreliable files (none are valid standalone C or C++):**

- **25 Objective-C Cocoa `.h` headers** (`@interface ... @end`, rejected by `clang -x c`
  and `clang++ -x c++`): 14 in
  `electron/shell/browser/{mac,notifications/mac,ui/cocoa}/` and 11 in
  `cpython/{Mac/PythonLauncher,Platforms/Apple/testbed}/`.
- **4 raw comma-separated array-body table fragments**
  (`cpython/Modules/expat/{ascii,iascii,latin1,utf8}tab.h`, included inside array
  initializers rather than standalone translation units).
- **2 non-C source files:** `cpython/Lib/test/clinic.test.c` (Argument Clinic DSL test
  fixture) and `cpython/Misc/platform_triplet.c` (configure shell probe without C
  declarations).

All valid C and C++ files across all four repositories—including
`cpython/Include/Python.h` (using MSVC `__pragma(warning(push/pop))`) and
`cpython/Include/internal/pycore_fileutils_windows.h` (which opens
`#ifdef __cplusplus extern "C" {` without a closing brace in upstream CPython)—are
admitted cleanly with zero panics.

### Apple Clang 21 AST Deep Oracle: Pass 3 (Pre-Hardening) vs. Pass 5 (Post-Hardening)

Across the 378 compilable real upstream files (`cpython` 160 `.c`, 13 standalone
headers, and 109 `Include/*.h` via `Python.h`, `zstd` 89 files, and `fmt` 20 files;
21,196 Clang AST entities total):

| Metric (378 Compilable Upstream Files) | Pass 3 (Initial PR #528) | Pass 5 (`0fa69e912`) | Defect Class Resolved |
| --- | ---: | ---: | --- |
| Missing `#include` edges inside array initializers (`xmltok.c`, 4 headers / 30 edges) | 4 unique / 30 edges | **0** | Preprocessor handling inside `parse_member_or_const_declarators` and `skip_to_semi` |
| Dropped hidden-friend inline definitions (`fmt`) | 22 | **0** | Emit `{...}`-bodied `friend` definitions as `Function` (`"friend"`) |
| Misclassified constructors in `{fmt}` (`method` instead of `constructor`) | 62 | **0** | Strip `<...>` before `rsplit("::")` and allow macro prefixes (`FMT_CONSTEXPR`) |
| Dropped by-value `struct`/`union` fields (`cpython`) | 13 | **0** | Separate elaborated type specifiers from declarators (`try_parse_record_definition`) |
| Dropped or misnamed trailing-attribute functions (`Py_GCC_ATTRIBUTE` / `__attribute__`) | 7 | **0** | Chained leading macro wrapper floor and strict post-param attribute validation |
| Dropped `class FMT_SO_VISIBILITY(...) format_error` and `inherits` edge (`fmt`) | 1 class and 1 edge | **0** | Leading visibility macro skip in `try_parse_record_definition` |
| Dropped C++11 `T&&` prototypes (`fmt/os.h`, 4 in `electron/shell`) | 5 | **0** | Dedicated `TokenKind::AmpAmp` for `&&` |
| Dropped un-prefixed conversion operator prototypes (`fmt/format.h:451`) | 1 | **0** | Admit conversion prototypes without return-type prefix |
| Phantom constants from RHS template commas (`fmt`) and `FMT_ZMIJ_DEFAULT` fields | 6 | **0** | Bounded RHS `<...>` lookahead and macro default-initializer stop |
| Misnamed bare function typedefs (`Processor`, `PROLOG_HANDLER`) and `PyAPI_DATA(T *)` | 3 | **0** | Gate parenthesized pointer declarator recursion on `*` before ident followed by `(` or `[` |
| `CPython Include/*.h` (109 headers) `span_mm` (`>= 2` lines) | 5 | **0** | Anonymous-record `decl_start` and standalone macro line resets |
| `CPython Include/*.h` (109 headers) `extra_active` | 14 | **8** | 7 macro placeholders (`PY_FOREACH_*`, `PyDescr_COMMON`) plus 1 inactive-macro line |
| `CPython` `.c` (160 files) `span_mm` (`>= 2` lines) | 31 | **12** | Standalone macro line skipping (`WRAP_BINARY`, `FMT_BEGIN_NAMESPACE`, `C(...)`) |
| `fmt` (20 files) `span_mm` (`>= 2` lines) | 25 | **6** | Brace-init constructor spans (`S() : x{1} { ... }`) and macro-line resets |
| `zstd` (89 files) `kind_mm` / `parent_mm` / `inh_mismatches` | 0 / 0 / 0 | **0 / 0 / 0** | 100% kind, parent, and inheritance agreement across 4,469 matched entities |
| 22-file C11 / C23 / CRLF / C++20 Clang stress suite (real parser bugs) | 10+ cascading bugs | **0** | Function-try-blocks, `operator,`, leading/trailing `requires`, inline struct return functions, `(*get_arr(int))[4]`, `(*signal(...))(int)`, line-spliced names/includes/comments, `template<bool B = 1 < 2>` |

**Accounting for remaining Pass 5 Clang AST deltas (all pre-registered non-goals or
intentional projection differences):**

- **Macro expansion and renaming:** Macro-generated AST declarations (1,286 Clang nodes,
  such as `PyExpat_*`, `ZSTD_XXH*`, `_PyCode_DEF`, and `FMT_BEGIN_NAMESPACE` expanding
  to `namespace v12`) are intentionally outside pre-preprocessor source-declared
  extraction.
- **Function-type typedef prototypes:** 69 declarations in `cpython/Modules/expat/` of
  the form `static Processor prologProcessor;` (where `Processor` is a function-type
  typedef) require a semantic type table and are intentionally out of scope.
- **Anonymous-type named fields (Review A A14):** Subfields inside
  `struct O { struct { int x; } inner; };` (3 in `zstd/huf_compress.c`, 9 in
  `fmt/fmt-c.h`, 16 in `cpython`) emit `Field inner` on `O` and intentionally do not
  promote `x` as a sibling of `inner` on `O` (unlike promoted C11 anonymous
  `struct { int x; };` with no trailing declarator).
- **Mutable pointers to `const` (Review A A14):** `const T *ptr;` (for example
  `PyImport_FrozenModules` and `Py_hexdigits`) is a mutable pointer rather than a
  top-level constant binding, whereas `int *const q = 0;` and
  `PyAPI_DATA(const unsigned int) _Py_ctype_table[256];` emit `Constant`.
- **Template partial-specialization naming:** `fdu-c-cpp` retains source-written
  template arguments in specialization names (`struct formatter<std::tm, Char>` and
  `operator std::vector<int>`), whereas Clang’s AST uses canonicalized internal names
  (`formatter` and `operator type-parameter-0-0`).

## Adversarial, Bounds, and Fail-Closed Verification

All adversarial and contract probes are permanently latched in
`crates/fdu-core/src/structure/` and `crates/fdu/tests/cli_graph_export_contract.rs`:

- **O(N) scaling proof:** Doubling repeated unclosed `class [[` (multiline and
  single-line) verifies lookahead bytes visited stay bounded within
  `<= 2 * input.len()`. Malformed `struct a:<;` and `struct a:}` repeated 2,000 times
  finish linearly in milliseconds.
- **Uniform `MAX_NESTING_DEPTH = 256`:** Deeply nested namespaces (400 levels) and
  deeply nested parentheses inside a function body (300 levels) both return
  `FileOutcome::Capped` atomically without stack overflow.
- **Atomic budget caps:** Tiny `max_entities_per_file = 2` limits cap long `typedef`,
  multi-declarator, and nested `namespace` lists incrementally without unbounded
  temporary buffering.
- **Fail-closed EOF contract:** Truncated `typedef struct { int x;`, `int f(void) {`,
  unterminated strings/chars/comments/raw strings, and unfinished declarations at EOF
  return `FileOutcome::ParseError`, emit zero entities and zero edges, and exit `2` on
  the CLI without `--allow-partial`.
- **Worker language boundary:** Custom extractors returning a mismatched
  `FileStructure.language` are rejected at the worker boundary as
  `FileOutcome::Unsupported` with zero emitted records.

## Seeded Human Sanity Sample (Seed `20270101`)

A deterministic random sample of **50 entities** and **50 edges** drawn across all four
pinned corpora (`cpython`, `zstd`, `fmt`, `electron/shell`) was verified against the
original source bytes:

- **Entities:** **50 / 50** passed exact
  `0 <= byte_span.start <= name_span.start <= name_span.end <= byte_span.end <= file_len`
  bounds and name-slice verification.
  Manual inspection confirmed 49 of 50 were exact source declarations; 1 of 50
  (`zstd/zlibWrapper/examples/minigzip.c:332`,
  `void file_uncompress _Z_OF((char *file));`) illustrates the pre-preprocessor non-goal
  where an ancient K&R compatibility macro (`_Z_OF`) wraps the parameter list of
  `file_uncompress`.
- **Edges:** **50 / 50** passed exact `byte_span` bounds and written target verification
  across quoted local includes, angled system/repo includes, and inheritance edges.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
