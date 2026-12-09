# Language Performance Benchmarks

Use these workloads to rerun a parser or extractor optimization without changing its
inputs or output contract.
The [scanner QA runbook](scanner-qa-runbook.md) proves which facts each candidate
extracts. The [performance loop](performance-loop.md) governs timing, pairing, host
conditions, and decisions about whether to keep a change.

Keep the original source inventory and reference tool versions while tuning a candidate.
A change in dialect, corpus, reference implementation, output contract, or timing
boundary establishes a new baseline.
Freeze those inputs before sampling and keep the raw paired trials for future
comparisons.

## Reference Workloads

Run each language as a separate workload so changes in one cannot hide a regression in
another. The source pins are in the
[original corpus evidence](../research/evidence/code-structure-corpus-2026-12-04.md) and
its linked QA commands.

| Language | Originals and first comparable output | Speed reference | Validation reference |
| --- | --- | --- | --- |
| Python | 181 FDU and 269 Metabrowser sources. Compare written declarations, exact UTF-8 ranges, and lexical owners. Time captured import resolution and dependency qualification separately on their own roots. | Ruff’s Rust parser and the same normalized declaration projection. | CPython 3.12.13 `ast` for syntax and occurrence facts, and its filesystem finder for the captured import inventory. [Ruff parser](https://github.com/astral-sh/ruff/tree/main/crates/ruff_python_parser) · [CPython AST](https://docs.python.org/3.12/library/ast.html) |
| JavaScript | 538 Metabrowser sources, with ESLint, Preact and Node as separate dialect cohorts. Compare authored declarations, then time class expressions and written imports with their own receipts. | Native Oxc. Use a direct Rust adapter for a parser-only baseline and record binding or JSON transport as part of any Node adapter run. | Pinned TypeScript Compiler API for written facts and Node syntax checks for applicable module or script admission. [Oxc parser](https://oxc.rs/docs/contribute/parser.html) · [TypeScript Compiler API](https://github.com/microsoft/TypeScript/wiki/Using-the-Compiler-API) |
| TypeScript | 391 tbd sources plus separate Radix TSX, compiler enum and ES5 declaration cohorts. Start with authored declarations. Time interface and enum records in their own cells, including the zero-member originals. | Native Oxc on the corresponding TS or TSX dialect and identical projected facts. | Pinned TypeScript Compiler API for syntax, binding and selected resolution facts. Full project diagnostics get their own command and scope. [Oxc parser](https://oxc.rs/docs/contribute/parser.html) · [TypeScript Compiler API](https://github.com/microsoft/TypeScript/wiki/Using-the-Compiler-API) |
| Rust | 149 FDU and eza sources. Compare complete written function records and then the separately qualified use leaves. | rust-analyzer’s `ra_ap_syntax` for in-process syntax, and Syn as the current FDU trial. | The pinned rust-analyzer syntax tree with the rustfmt syntax guard for the existing reference. A `cargo check` run includes compilation and resolved project diagnostics in a separate workload. [rust-analyzer syntax](https://rust-lang.github.io/rust-analyzer/syntax/index.html) |
| Lean 4 | 508 original Init/Data sources for import names, byte ranges and written modifiers. Use the four pinned direct-body originals only for the declaration fields that have an independent witness. | Lean 4.36.0’s own `Lean.Parser.parseHeader` on the same original headers. | Compare the parsed header tokens and use the shipped `.ilean` metadata for direct body identities. Put imported module loading and elaboration in a separate workload. [Lean header parser](https://github.com/leanprover/lean4/blob/v4.36.0/src/Lean/Parser/Module.lean) · [Lean frontend](https://github.com/leanprover/lean4/blob/v4.36.0/src/Lean/Elab/Frontend.lean) |

Oxc supplies the qualified JavaScript and TypeScript candidate.
SWC Next 0.7.0 led Oxc’s November 2026 published CPU benchmark on its two fixtures.
Treat it as the next speed comparison for each language once it can reproduce the same
projected rows from FDU’s originals.
Run JavaScript and TypeScript separately.
For a Node adapter comparison, include lazy AST decoding and convert UTF-16 offsets to
the same UTF-8 anchors.
The upstream Rust API is experimental.
[Oxc parser comparison](https://github.com/oxc-project/bench-javascript-parser-written-in-rust#summary)
· [SWC Next parser API](https://next.swc.rs/api/javascript/parser)

Use the native TypeScript 7 compiler for a future whole-project diagnostics comparison.
Keep the pinned 5.9.3 Compiler API for the current exact source records; its stable
embedded API and finite syntax workload differ from project checking.
[TypeScript 7 release](https://devblogs.microsoft.com/typescript/announcing-typescript-7-0/)

## Run the Same Work at Each Boundary

1. **Qualify the answer.** Run the language QA command for the same source and
   executable. Compare normalized ordered rows, including source ranges, owners, flags,
   and zero-record files.
   Include refused and incomplete files in the correctness receipt.
   Register the common comparable scope before timing.
2. **Measure parsing and projection.** Time preloaded source bytes in one process.
   Measure parsing alone and parsing plus the exact projection as separate arms.
   The existing Python, JavaScript and TypeScript native probes accept `--benchmark`.
   The shared driver verifies the executable digest, original bytes, and per-file fact
   counts before recording alternating trials.
   [Native parser benchmark command](../../../explorations/code-structure/native-frontends/README.md#measure-parser-and-projection-cost)
3. **Measure the complete command.** Time startup, original source reads, parsing,
   extraction, applicable linking, and normalized output.
   Measure time to first output and time to final output for streaming.
   Include file scope, bytes read and written, process count, and retained facts.
   A reference adapter that emits a full syntax tree or runs a syntax guard has extra
   work. Record its elapsed stages so the comparison can show where the cost comes from.
4. **Measure validation separately.** Use the same accepted, refused, and corrupted
   cases with each validator.
   Measure language syntax admission and source-parity checks separately from graph
   output validation. For JSON and JSON Lines, time softschema or a pinned JSON Schema
   implementation on identical structural checks.
   Time file-key joins, parent links, edge endpoints, and summary checks with the graph
   verifier as a separate stage.
   Record file size, record count, and position of the first invalid record for refusal
   measurements. [Graph export QA](scanner-qa-runbook.md#5-check-a-graph-export)
5. **Measure other requests.** Recheck default inventory, code-only, words, warm
   multi-unit requests, and the documented warm and single-edit cases as each production
   analyzer comes online.
   Reuse the same code-only control and the plan’s existing +3% upper-bound guard.
   Measure on an exact release build with its normal entry points.
   [Registered speed and acceptance rules](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#comparable-frontend-baselines-and-the-performance-loop)

## Run the Adapter and Validation Timers

The native corpus workflow runs two alternating pairs on the already qualified originals
for Python, JavaScript, TypeScript and Rust.
The Lean workflow runs its header adapter separately.
Both retain raw samples with the parity receipts.
Shared runner results check that the commands and denominators still work.
Register a host and rerun the longer commands below when deciding whether to keep an
optimization.

For in-process JavaScript and TypeScript timings, use the native benchmark command above
after the QA replay on the exact binary.
Time each language separately and preserve its qualification receipt.

Before timing Oxc and SWC Next over projected declarations, compare both parsers with
the pinned TypeScript reference.
Compare each ordered entity kind, name, byte range and lexical owner.
A parser refusal discards all records for the file.

```shell
tools=explorations/code-structure/native-frontends
node "$tools/entity-pair.mjs" "$TYPESCRIPT_PACKAGE_DIR" \
  "$binaries/javascript-probe" "$source1" "$source2"
```

Build that probe with the `swc-next-benchmark` build feature.
For the original JavaScript and TypeScript populations, bind the comparison to the
digest and complete file inventory from the existing native qualification.

```shell
node "$tools/entity-corpus.mjs" "$TYPESCRIPT_PACKAGE_DIR" \
  "$binaries/javascript-probe" "$corpus" "$original_qualification" \
  "$source_manifest_sha256" "$evidence/swc-entity-parity.json"
```

The report retains every original, including files with no entities.
A disagreement retains the evidence and fails qualification.
Comparative declaration timing requires complete equality first.

The hosted dialect replay also uses this check on the registered original JSX, TSX,
compiler enum, computed-member and constructor-parameter-property witnesses.
Each cohort keeps its own file and entity denominator.

The projected-work instrument measures parsing, parsing plus the complete declaration
projection, and both followed by AST and arena destruction.
It checks the same ordered rows before sampling and after each timed arm.
Run it from the qualified corpus root using the file list from the exact executable’s
independent receipt.

```shell
"$JAVASCRIPT_PROBE" --benchmark-entity-pair "$rounds" -- "$source1" "$source2"
```

This command emits wall timings and a source and entity checksum per file.
The timing wrapper verifies both the original receipt and its independent Oxc, SWC Next
and TypeScript entity comparison for the same executable.

```shell
python3.12 -I -B "$tools/benchmark-corpus.py" \
  --source "$corpus" --probe "$JAVASCRIPT_PROBE" --rounds "$rounds" \
  --qualification "$original_qualification" \
  --entity-pair-qualification "$evidence/swc-entity-parity.json"
```

The hosted workflow uses two alternating pairs after both languages qualify.
Process CPU and RSS include both parsers, preflight and record checks.
The resulting shared-runner receipt is exploratory.
The performance ledger requires controlled host and sample evidence.

For per-backend CPU and peak memory, launch one backend per process on the same
qualified file list.

```shell
"$JAVASCRIPT_PROBE" --benchmark-entity-arm oxc "$rounds" -- "$source1" "$source2"
"$JAVASCRIPT_PROBE" --benchmark-entity-arm swc-next "$rounds" -- "$source1" "$source2"
```

Each process reads the corpus, checks one preflight and one warmup pass, and samples
only the selected backend.
Whole-process CPU and RSS include startup, source loading, all passes, record validation
and serialization.

On a controlled Darwin or Linux host, collect alternating pairs on one qualified
JavaScript or TypeScript cell at a time.
Keep the quiet host and the approved scratch configuration in place throughout the run.
Use the build receipt for this executable and the SHA-256 recorded when it was built.
The native build helper prints that digest.
The hosted benchmark manifest stores it in `native_javascript_build_receipt_sha256`.

```shell
PYTHONPATH=explorations python3.12 -B -m benchmarks.realtree.native_frontends \
  --probe "$JAVASCRIPT_PROBE" --source "$corpus" \
  --qualification "$original_qualification" \
  --entity-qualification "$evidence/swc-entity-parity.json" \
  --build-receipt "$evidence/native-javascript-build.json" \
  --build-receipt-sha256 "$native_build_receipt_sha256" \
  --host-regime quiet --inner-rounds "$rounds" \
  > "$evidence/native-process-comparison.json"
```

The collector binds the probe executable, both independent qualification receipts, the
original file inventory and each file’s ordered record checksum.
It verifies the build receipt and executable before sampling and rechecks their bytes at
each identity boundary.
Supply both build flags together.
A diagnostic run that omits both flags records the missing build binding.
The output retains raw observations, child resources and the native wall stages.
A pressure violation or child failure excludes its entire pair.
A source, executable or qualification change invalidates the cell.
Exit 3 reports an inconclusive cell and preserves the observations for diagnosis.
A complete cell is controlled exploratory evidence.
Archive the run, original qualification, ordered entity qualification and any linked
build receipt in the repository before recording.
Use the standard `make perf-record` command with
`--primary-job native-authored-entity-process` and name the original inventory recipe
with `--corpus-provenance`. Pass both qualification paths and the build receipt when one
was bound.

```shell
make perf-record ARGS="--run $archived_run --id $experiment_id \
  --title 'Native TypeScript declaration comparison' --decision baseline \
  --control Oxc --candidate 'SWC Next' --primary-job native-authored-entity-process \
  --corpus-provenance '$corpus_recipe' --corpus-reconstructible \
  --original-qualification $archived_original_qualification \
  --entity-qualification $archived_entity_qualification \
  --build-receipt $archived_build_receipt \
  --reason 'Measure identical declarations under the quiet host regime'"
```

The recorder recomputes statistics and verifies all the retained receipt bindings.
An inconclusive outcome keeps the invalid sample counts and reasons, with no headline
comparison. A missing interval from too few valid pairs remains missing.
The ledger and generated performance report display these workloads under the native
component contract. Run the ordinary-request guard separately on production FDU.

For Python, the paired command reads and verifies the captured Git blobs once before
warming the two arms.
Each pass starts one worker and includes framed request and reply transport, the
declaration projection, and worker shutdown.
The CPython arm uses the AST and tokenizer to construct the same written declaration
records. The workflow keeps FDU’s 181 files and Metabrowser’s 269 files as separate
timing cohorts.

```shell
tools=explorations/code-structure/native-frontends
python3.12 -I -B "$tools/benchmark-python-declarations.py" \
  --candidate "$binaries/python-probe" --repo "$FDU_REPO" \
  --qualification "$evidence/python-fdu-declarations.json" --rounds 12 \
  > "$evidence/python-fdu-declaration-adapter-baseline.json"
```

Repeat with `--repo "$METABROWSER_REPO"` and `python-metabrowser-declarations.json`.

Pre-validate each timing receipt against the exact qualification, source repository and
worker executable. The check reconstructs the ordered CPython declarations and verifies
input, output, executable and harness digests, as well as the alternating timing pairs.
Use CPython 3.12.13 for both steps.

```shell
python3.12 -I -B "$tools/validate-python-declaration-timing.py" \
  --timing-receipt "$evidence/python-fdu-declaration-adapter-baseline.json" \
  --qualification "$evidence/python-fdu-declarations.json" \
  --repo "$FDU_REPO" --candidate "$binaries/python-probe"
```

Pass `--adapter-revision` with the original full harness commit when checking an
archived receipt. The preflight marks version 1 timing receipts as exploratory.
Admission to the performance ledger also requires the controlled host and per-sample
observations described in the
[performance loop](performance-loop.md#publishing-the-evidence).

For the JavaScript and TypeScript command path, compare the existing native worker with
the pinned TypeScript Compiler API. Both adapters read the qualified files and serialize
the same ordered entities in memory.
The native arm includes JSON framing and IPC. The Compiler API arm includes its
independent syntax check.
The timed pass starts with both adapters warm.

```shell
tools=explorations/code-structure/native-frontends
node "$tools/benchmark-js-ts-entity-adapters.mjs" --language javascript \
  --source "$METABROWSER_JAVASCRIPT_ARCHIVE" --qualification "$evidence/javascript.json" \
  --probe "$binaries/javascript-probe" --probe-sha256 "$JAVASCRIPT_PROBE_SHA256" \
  --typescript "$TYPESCRIPT_PACKAGE_DIR" --rounds 12 \
  > "$evidence/javascript-entity-adapter-baseline.json"
```

Repeat with `--language typescript`, the pinned tbd TypeScript archive, and
`typescript.json`.

A timed-out request fails the comparison.
Cleanup first requests termination, then forces it if the worker remains live at the
deadline. The adapter waits for the owned process to exit before returning the original
error. A clean close also requires exit before the adapter returns a successful receipt.
The lifecycle tests cover both cooperative and non-cooperative workers.

For Rust, use the function-record receipt from the
[Rust QA run](scanner-qa-runbook.md#rust-function-names-and-records).
The end-to-end arms include original Git blob reads and byte-exact normalized records.
The reference additionally runs rustfmt and transports the full syntax tree.

```shell
tools=explorations/code-structure/native-frontends
python3.12 -I -B "$tools/benchmark-rust-function-records.py" \
  --candidate "$binaries/rust-probe" --rust-analyzer "$RUST_ANALYZER" \
  --rustfmt "$RUSTFMT" --native-receipt "$evidence/rust-function-records.json" \
  --repo "$FDU_REPO" --eza-repo "$EZA_REPO" \
  > "$evidence/rust-function-adapter-baseline.json"
```

For Lean, use the pinned release and a prebuilt optimized fdu-core test binary.
Build the test with
`cargo test --locked --release -p fdu-core --lib --no-default-features --no-run` in the
worktree’s own target directory.
Use the emitted `fdu_core` test executable as `$lean_scanner_test`. The runner checks
the native header facts and verifies that a single FDU replay emits the same rows as the
QA schedules. During timing, FDU’s classifier consumes each full file with its observing
sink. The Lean parser consumes the header prefix and emits the header tree in JSON. Both
arms read the same source files.
Neither arm elaborates the source files or loads their imports.

```shell
python3.12 -B explorations/code-structure/benchmark_lean_headers.py \
  --lean "$LEAN_BIN" --fdu-test "$lean_scanner_test" \
  --fdu-commit "$FDU_BUILD_COMMIT" --work "$qa" \
  > "$evidence/lean-header-adapter-baseline.json"
```

The Lean CI smoke checks that the runner still accepts the complete source inventory and
produces a receipt. It uses two pairs on a shared host.

For graph validation, use the locked benchmark environment and an existing verified JSON
or JSON Lines export.
The structural and integrity arms both read the original serialized bytes.
Structural schema validation and graph consistency check different properties, so report
their costs independently.

```shell
UV_PROJECT_ENVIRONMENT="$qa/schema-tools" uv run --project explorations/benchmarks \
  --frozen --only-group dev python -B explorations/code-structure/benchmark_graph_validation.py \
  jsonl "$GRAPH_JSONL" > "$evidence/graph-validation-baseline.json"
```

## Retain Evidence for the Next Iteration

For each cell, retain tool and source hashes, workload scope, input bytes and fact
count, raw wall and user/system CPU samples, throughput, peak RSS, and the host and
cache regime. Measure ordinary files and larger inputs, including bundled sources where
they belong to the language corpus.
Run warmups and interleave the same fixed number of control and candidate trials.
Keep exploratory timings from shared CI separate from performance decisions on a
controlled host.

For an optimization, use the profile to name the stage affected, compare its new and old
builds against each other, and rerun the independent reference to keep the speed target
visible. Record the experiment with the existing ledger.
[Initial adapter and validator pilot results](../research/evidence/code-structure-benchmark-pilots-2026-12-04.md)
· [Performance experiment publishing](performance-loop.md#publishing-the-evidence)

### Preserve original tool output for replay

The tool-comparison command accepts `--observations-dir` with a fresh directory outside
the measured tree.
It retains each setup, warmup and timed invocation in execution order,
including failed samples.
The private bundle contains original stdout and stderr bytes and raw wait counters.
Compression and duplicate verification use fixed-size buffers even for large graph
output. Capture uses private directories and files and requires directory-relative I/O
and hard-link support.
These requirements apply only when capture is requested.
The public comparison remains redacted.
Keep the bundle in external evidence storage because its original environment, working
directory and output can contain machine-local paths.

A completed bundle has a `fdu.tool-observations/1` manifest with the comparison file
digest and ordered observation references.
Interrupted runs can leave individual observations for diagnosis.
The sealed manifest requires the setup and timed identities to agree with the completed
comparison.
Resource counters preserve their native units and feed replay separately from
the derived statistics.
Peak RSS describes the largest individual process high-water value within the wait
accounting scope.
[Observation manifest contract](../specs/active/schemas/tool-observations.schema.json)

### Replay a sealed comparison offline

Run the verifier against the exact comparison JSON file and its private directory.
Keep those files and their directory entries fixed until replay finishes.
The read limit applies separately to each compressed blob, and the total output limit
covers decoded bytes across the recorded invocations.
It rechecks observation and blob membership, native resource conversion, sample order,
and the published comparison statistics.
Pass explicit `--binary TOOL=PATH` mappings to verify every measured executable’s
digest. The verifier reads the supplied artifacts without launching them.

```shell
PYTHONPATH=explorations python3.12 -B -m benchmarks.realtree.tool_observation_replay \
  "$comparison_json" "$private_observations" \
  --binary "baseline=$baseline_binary" --binary "candidate=$candidate_binary" \
  > "$evidence/tool-observation-audit.json"
```

A `structurally-consistent` result establishes the binding and arithmetic for this
capture. Use the independent workload oracle, host and cache evidence, and registered
budgets when deciding whether to publish a performance result.
[Audit result contract](../specs/active/schemas/tool-observation-audit.schema.json)

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
