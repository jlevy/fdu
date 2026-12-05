# Native Frontend Probes

These executables compare parser-backed extraction with independent references before
choosing a production backend.
They use their own locked Cargo workspace so the experiment does not link parsers into
FDU’s ordinary scan.

| Probe | Candidate | Independent comparison |
| --- | --- | --- |
| Python declarations and written imports | Ruff parser 0.0.23 | CPython 3.12.13 AST and tokenizer |
| Python written declaration attributes | Ruff parser 0.0.23 | CPython 3.12.13 AST and original bytes |
| Python direct class members | Ruff parser 0.0.23 | CPython 3.12.13 AST and tokenizer |
| Python authored function signatures | Ruff parser 0.0.23 | CPython 3.12.13 AST and original identifier bytes |
| Python PEP 695 type parameter declarations | Ruff parser 0.0.23 | CPython 3.12.13 AST and original identifier bytes |
| JavaScript and TypeScript top-level declarations and written imports | Oxc 0.159.0 | TypeScript 5.9.3 and the Oxc 0.95.0 corpus reference |
| JavaScript and TypeScript named lexical entities | Oxc 0.159.0 | TypeScript 5.9.3 |
| JavaScript and TypeScript written class members | Oxc 0.159.0 | TypeScript 5.9.3 |
| JavaScript and TypeScript computed class keys | Oxc 0.159.0 | TypeScript 5.9.3 original expression spans |
| JavaScript and TypeScript raw template spans | Oxc 0.159.0 | Oxc 0.95.0 corpus reference and hand-labelled Rust fixtures |

The corpus drivers pass the same original bytes to the candidate and references.
Each binary exits with status 2 without facts when it refuses a source input.
Byte spans are half-open ranges in the original UTF-8 source.
JavaScript accepts JSX for its registered extensions in this experiment.
The `.cjs` profile parses a script, so Oxc rejects static module imports in `.cjs` even
when TypeScript accepts their syntax.
An admission difference fails strict replay.
Python preserves source-spelled declarations and uses the CPython AST spelling for
import aliases, while retaining the original byte ranges in both cases.

The Python import record contains the statement kind, module, relative depth, lexical
declaration owner, statement range and named alias ranges.
The JavaScript and TypeScript records include the raw quoted span, decoded specifier and
statement-level type-only flag.
Binding, target resolution and production graph composition have their own qualification
work.

The Python attribute projection associates each declaration with the written docstring
slice, ordered decorator expression ranges, and ordered positional class base expression
ranges. The raw docstring preserves escaping and adjacent literal spelling, so callers
can recover authored text directly from the source bytes.

The JavaScript and TypeScript entity projection covers named function and class
declarations at any nesting depth, plus TypeScript interfaces, type aliases, and enums.
Every occurrence carries the decoded name and its original identifier range.
Its owner is the identifier start of the closest enclosing declaration in the syntax
tree, or null.
For example, a function inside a class decorator is contained by the class
and may start before the class name.
This relation describes syntax containment.
Name lookup uses separate binding evidence.
Each overload has a separate occurrence.
Methods, anonymous declarations, and function and class expressions can enclose
occurrences and do not introduce an owner.

Use `javascript-probe --module-arrows <path>` for the separate JavaScript arrow
projection. It preserves the identifier, arrow and body ranges of an immediate
identifier-bound arrow in a top-level variable statement.
A separate census counts all written arrows, including forms outside this projection.
[Module arrow replay](../../../docs/project/guides/scanner-qa-runbook.md#javascript-module-arrow-bindings)

## Replay the Pinned Corpora

From the repository root, use the pinned Rust and Node versions and CPython 3.12.13. Use
a separate target directory and provide the local Metabrowser and tbd Git clones at the
commits listed in the
[scanner QA runbook](../../../docs/project/guides/scanner-qa-runbook.md).

```shell
tools=explorations/code-structure/native-frontends
make supply-chain
npm ci --ignore-scripts --prefix "$tools/references"
CARGO_TARGET_DIR="$qa/native-target" \
  cargo test --locked --manifest-path "$tools/Cargo.toml" --all-features
CARGO_TARGET_DIR="$qa/native-target" \
  cargo build --locked --manifest-path "$tools/Cargo.toml" --all-features --release
node "$tools/../test_typescript_declaration_oracle.mjs" \
  "$tools/references/node_modules/typescript" "$qa/native-target/release/javascript-probe"
PYTHON312=python3.12 bash "$tools/compare-corpora.sh" \
  "$qa" "$evidence" "$qa/native-target/release" "$PWD/$tools/references/node_modules" \
  "$METABROWSER_REPO" "$TBD_REPO"
```

Each driver checks the registered source inventory and writes a per-file receipt.
An exact measured projection requires a complete match in every file.
Scope and results remain separate for declarations, template spans, written imports,
named lexical entities, written class members, written declaration attributes, and
Python function signatures.
[Function signature fields and scope](../../../docs/project/guides/scanner-extraction-reference.md#python-function-signatures)

The hosted signature comparison also reads the original `asyncio`, `importlib`, `json`
and `unittest` files from CPython 3.12.13 and the Pydantic 2.11.7 package sources.
These cohorts exercise standard-library and typed-library signatures.
The workflow pins the source revisions and inventory digests.
[Class member fields and scope](../../../docs/project/guides/scanner-extraction-reference.md#written-class-members)

The separate type-parameter proof uses five positive whole files from the same pinned
CPython revision, including `test_type_params.py`, `test_type_aliases.py` and
`inspect_stringized_annotations_pep695.py`. It distinguishes declarations from PEP 695
snippets inside strings and fails a corpus with no positive declaration witness.
Run its labelled controls and original-source comparison with:

```shell
python3.12 -I -B explorations/code-structure/test_python_native_type_parameters.py \
  "$binaries/python-probe" --repo "$cpython_repo" --output "$reports/python-type-parameters.json"
```

The proof pins the revision and complete source inventory.
Its
[record fields and limits](../../../docs/project/guides/scanner-extraction-reference.md#python-type-parameter-declarations)
keep bound and constraint syntax separate from type inference and resolution.
The hosted native corpus workflow runs the same labelled controls and requires all 118
records from the five pinned originals.

## Measure Parser and Projection Cost

Use the optimized executables from the exact corpus replay.
The benchmark driver verifies the executable digest and the pinned source bytes before
measuring, and checks the bytes actually loaded and the per-file fact counts afterward.

```shell
python3.12 -I -B "$tools/benchmark-corpus.py" \
  --probe "$qa/native-target/release/javascript-probe" \
  --source "$metabrowser_javascript_archive" \
  --qualification "$evidence/javascript.json" --rounds 15 \
  > "$evidence/javascript-parser-baseline.json"
```

The source directory must contain the archived paths from the receipt.
For Python, use the matching `python-probe`, pinned project archive and
`*-declarations.json` receipt.
The paired arms compare parse-only with parse plus the named declaration or authored
entity projection. Both use preloaded source and alternate order after one warmup pair.
Each round checks the ordered facts against warmup outside the parser timer.
Both timers stop before the syntax tree is destroyed.
The outer receipt records peak RSS and CPU time for the process, including the preloaded
input and warmup facts.
Oxc additionally reports the maximum sampled arena capacity and used bytes across files
in each arm.

The parser denominator helps estimate the marginal cost of projection before wiring it
into the engine. The measurements exclude filesystem reading and report generation from
the per-arm timer. Run on a quiet host and keep production request timings and
bounded-worker memory measurements alongside this baseline.
[Performance loop](../../../docs/project/guides/performance-loop.md)

## Compare Oxc and SWC Next Parsing

Build the same optimized candidate with `--features swc-next-benchmark` and repeat the
original entity qualification with that executable.
Run the command above with `--parser-pair`, once for JavaScript and once for TypeScript.

The pair uses Oxc 0.159.0 and SWC Next 0.7.0 on the same preloaded files.
Both must accept the complete qualified population.
The receipt records the source mode and checksums, alternating pair order, and timings
before and after parser output and arena destruction.
The outer CPU and peak RSS apply to the whole paired process.

This measurement covers syntax parsing.
The independent authored entity receipt qualifies the inputs and Oxc’s projection.
SWC Next’s entity projection, language admission on refused sources, and complete worker
transport have separate gates.
The hosted two-pair runs check the measurement path.
Use a controlled host and the
[language performance runbook](../../../docs/project/guides/scanner-performance-benchmarks.md)
for comparison decisions.

## Exercise an Isolated Parser Worker

Use the supervised probe when evaluating parser failure recovery on macOS or Linux.
The supervisor sends UTF-8 frames to one reused worker.
JavaScript and TypeScript return the named lexical entity projection.
Python returns the declaration projection.
The source name selects the dialect when applicable.
The worker reads its source from the frame.

```shell
python3.12 -I -B "$tools/supervise-worker.py" \
  --probe "$qa/native-target/release/javascript-probe" --deadline 3 \
  "$metabrowser_javascript_archive/path/to/first.js" \
  "$metabrowser_javascript_archive/path/to/second.js"
```

The trial limits the child stack to 2 MiB and bounds request and response frames at 2
MiB and 4 MiB. The deadline covers sending and receiving one request.
A malformed, partial or timed-out reply discards that request and restarts the worker
before the next file.
Syntax refusals carry a request ID and leave the worker available.
The output identifies each refusal and exits nonzero if any file lacks a complete
result. Child heap limits, concurrency, packaging and production request timings remain
in `fdu-rsa1`.

## Replay JSX, TSX, and TypeScript Enum Sources

Use the additional cohorts to exercise syntax that needs its own coverage beyond the
JavaScript and TypeScript denominators above.
The selected files belong to three upstream projects and enter each comparison as whole
files.

| Cohort | Pinned scope | Why this scope |
| --- | --- | --- |
| JSX | 12 Preact browser lifecycle tests | State, class, and lifecycle examples contain JSX inside nested functions and methods. [Pinned directory](https://github.com/preactjs/preact/tree/05d9e9bfbf89fd0e9d2121f7b8eb92982fcc1295/test/browser/lifecycles) |
| TSX | 6 Radix Accordion, Dialog, and Tabs implementation and test files | These components use JSX alongside authored TypeScript types, generics, and imported React components. [Pinned package tree](https://github.com/radix-ui/primitives/tree/eb3a2b7091293e27df8f9ba906632d8daa3d81a3/packages/react) |
| TypeScript enums | 2 TypeScript 5.9.3 compiler files, `scanner.ts` and `types.ts` | The scanner and type definitions contain authored enum declarations alongside other named entities. [Pinned compiler directory](https://github.com/microsoft/TypeScript/tree/c63de15a992d37f0d6cec03ac7631872838602cb/src/compiler) |

The [source manifest](dialect-corpora.json) records each commit, path, Git blob ID, byte
length, SHA-256, and whole-cohort inventory digest.
Replay fetches the original blob bytes from GitHub at the pinned commit, validates them,
and compares each file under its original path.
The strict gate requires complete ordered matches for declarations, template spans,
written imports, and named lexical entities in every file.
A parser refusal fails the cohort.

Use the same built probe and oracle dependencies as the main replay.
This command uses the `gh` CLI to read the public pinned sources and needs access to the
GitHub API.

```shell
node "$tools/compare-dialect-corpora.mjs" \
  "$qa" "$evidence" "$qa/native-target/release" "$PWD/$tools/references/node_modules"
```

Each cohort writes an import reference, a strict per-file comparison, and a witness
receipt. The witness receipt reports files, bytes, lexical entity counts by kind, and
counts of JSX elements, self-closing elements, and fragments where applicable.
JSX counts come from the TypeScript syntax tree and establish that the cohort exercises
that grammar. The exact comparison grades the listed projections.
An empty dialect witness fails replay.
The hosted native frontend workflow saves these reports beside its other original-file
comparison artifacts.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
