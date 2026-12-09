# Code Structure Scanner QA Runbook

Run this after a scanner, shared lexer, or structural projection lands.
Check the exact landed commit and compare the same original source bytes against an
independent native frontend.
Fixture tests catch a specific syntax regression.
Whole-source runs show how often an unsupported construct stops the scanner before it
reaches otherwise supported code.
[First whole-source results](../research/evidence/code-structure-corpus-2026-12-04.md)

## 1. Record the Build and Choose the Checks

Work from the checkout you intend to test.
Use a fresh result directory on a writable scratch volume and keep the final evidence
outside disposable scratch.
Each checkout gets its own Cargo target directory.
Run the commands in Bash.

```shell
set -euo pipefail
fdu_repo=$(git rev-parse --show-toplevel)
cd "$fdu_repo"
scanner_commit=$(git rev-parse HEAD)
: "${QA_SCRATCH_PARENT:?Set QA_SCRATCH_PARENT to a writable scratch directory}"
test -d "$QA_SCRATCH_PARENT" && test -w "$QA_SCRATCH_PARENT"
qa=$(mktemp -d "$QA_SCRATCH_PARENT/fdu-scanner-qa.XXXXXX")
: "${QA_EVIDENCE_PARENT:?Choose an existing durable evidence directory}"
evidence=$(mktemp -d "$QA_EVIDENCE_PARENT/fdu-scanner-qa.XXXXXX")
mkdir -p "$qa/tmp" "$qa/target" "$qa/uv" "$qa/results"
export TMPDIR="$qa/tmp" CARGO_TARGET_DIR="$qa/target" UV_CACHE_DIR="$qa/uv"
export PYTEST_ADDOPTS='-o tmp_path_retention_policy=failed -o tmp_path_retention_count=1'
git status --short
printf '%s\n' "$scanner_commit" > "$qa/results/scanner-commit.txt"
rustc --version
uname -sm
```

Resolve uncommitted tracked changes before using the commit as the identity of a run.
Take the Rust and uv versions from the checkout’s
[build instructions](../../../AGENTS.md).
Record the native tools’ versions and the effective analyzer options with the results.
If a build will not fit on the local volume, use a prepared runner and record its host
with the evidence.

| Change | Checks to Run |
| --- | --- |
| One language’s observer or projection | Fixture tests, native fixture oracle, and the corresponding pinned full-file replay |
| Shared lexer or scanner interface | Fixture tests and all available language replays, including chunk and empty-sink controls |
| Public reports, cache, or graph export | Check the handoff gate and run the applicable serving and parity checks |
| Performance-sensitive code | Run the separate paired comparison in step 6 after correctness is verified |

```shell
make test-structure-fixtures
cargo test --locked -p fdu-core --lib --no-default-features content_code_metrics
```

These commands exercise the checked-in witnesses and the ordinary shared counters.
A fixture pass establishes the behavior of those cases, including their boundary and
failure controls. Keep that output even when a later native tool or whole-source job
fails.

## 2. Use the Same Source Snapshots

Make the public Git objects below available locally, by using an existing clone or
fetching the exact commit into a scratch checkout.
The pinned corpus should stay fixed while the scanner commit changes.
An updated corpus requires its own baseline.

| Source and Commit | Files in the Baseline | Scope |
| --- | ---: | --- |
| [FDU at `f400fc84`](https://github.com/jlevy/fdu/tree/f400fc843e329301ba5c3e252a4afa2762ec5427) | Rust 83, Python 181 | Rust in `crates/fdu-core/src`. Python in `crates/fdu-py/python/fdu`, `explorations`, `tests`, and `scripts`. |
| [eza at `0e544f76`](https://github.com/jlevy/eza/tree/0e544f764cfd8e774f5c602a690d677bc3f15315) | Rust 66 | `src` |
| [Metabrowser at `0047ed0a`](https://github.com/jlevy/metabrowser/tree/0047ed0abd7037421d2295b3165a7b24de5b912f) | Python 269, JavaScript 538 | Python in `src/metabrowser`. JavaScript in `src/metabrowser` and `tests/dom`, including vendored assets. |
| [tbd at `0006467f`](https://github.com/jlevy/tbd/tree/0006467fa4533d20aed5640b4cb396cb7d7ff204) | TypeScript 391 | `packages/tbd` |
| [Lean at `611c117b`](https://github.com/leanprover/lean4/tree/611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9) | Lean 508 | `Init/Data` in the Lean 4.36.0 release’s bundled sources |

Run the oracle and scanner on the same Git blob bytes.
Avoid source generators, newline conversion, cropping a file to its successful prefix,
or rescanning fewer files after a failure.
A trimmed prefix can reproduce a defect for diagnosis.
Keep that result separate from the whole-source comparison.

## 3. Run the Language Checks

The
[native frontend probe](../../../explorations/code-structure/native-frontends/README.md)
replays Python and JavaScript or TypeScript parser candidates on the same registered
original files.
Read those receipts separately from the streaming observer results below.
Require complete per-file agreement for Python declaration attributes, written class
members, and nested JavaScript and TypeScript entities as well as declarations, imports
and template spans. The probe fixtures cover syntax that the registered corpora may
contain only sparsely, including JSX, escaped identifiers, and Python docstrings with
concatenation and CRLF.

### Verified Reader Handoff

After changes to source opening, reads or observation commit, rerun the native
comparisons on bytes from FDU’s verified reader.
Begin with the normal native replay and keep its qualification receipts.
Use the same optimized probe binaries for the reader replay.
This checks the engine-to-parser input boundary before structure facts are stored in the
production graph.

```shell
cargo test --locked -p fdu-core --lib --no-default-features --no-run \
  --message-format=json > "$qa/verified-reader-build.jsonl"
export FDU_VERIFIED_SOURCE_TEST=$(jq -ser '
  [.[] | select(.reason == "compiler-artifact" and .target.name == "fdu_core"
      and .profile.test and .executable != null) | .executable]
  | if length == 1 then .[0] else error("expected one fdu_core test executable") end
' "$qa/verified-reader-build.jsonl")
export FDU_VERIFIED_QUALIFICATION_DIR="$evidence"
tools=explorations/code-structure/native-frontends
PYTHON312=python3.12 bash "$tools/compare-corpora.sh" \
  "$qa" "$evidence/verified-reader" "$qa/native-target/release" \
  "$PWD/$tools/references/node_modules" "$METABROWSER_REPO" "$TBD_REPO"
```

The ignored Rust test scans each pinned archive and writes its original bytes only after
the index accepts the corresponding observation.
The staging script checks the complete inventory, per-file SHA-256, and the stream’s
terminal counts before the parser comparison runs.
Its handoff receipt records the reader binary, raw capture and original qualification
digests. The captures contain source text and stay in scratch.
Keep the resulting fact receipts with the first replay and the build identity.

Use the [extraction reference](scanner-extraction-reference.md) to identify the exact
fields and relationships a check can grade.

Supply the existing native tools directly.
The version checks in the drivers keep a tool upgrade from being mistaken for a scanner
change. Run from the FDU checkout with the shell variables from step 1 still set.

### Prepared Python Graph Export

Replay both public Rust encodings after changing the prepared writer, capture identity
or declaration wire contract.
The fixture pairs every path and captured size with a metadata graph from the same
prepared capture. It preserves the original BOM and CRLF bytes for a separate comparison
of every declaration, span and owner with CPython.
The source-byte cap and unread file controls retain file identities and end with partial
summaries and no declarations.

```shell
FDU_PYTHON_GRAPH_QA="$evidence/prepared-python-graph" "$FDU_VERIFIED_SOURCE_TEST" \
  --ignored --exact graph::graph_python_export::graph_python_export_tests::emit_prepared_python_graph_qa
UV_PROJECT_ENVIRONMENT="$qa/graph-schema-tools" \
  uv run --project explorations/benchmarks --frozen --only-group dev --python "$PYTHON312" \
  python -I -B explorations/code-structure/qualify_prepared_python_graph.py \
  "$evidence/prepared-python-graph" "$evidence/prepared-python-graph-qualification.json"
```

Use a fresh output directory for each capture.
The fixture checks serialization and typed coverage of the public Rust writer.
The original-repository replay through the selected Ruff provider separately checks
extraction with a metadata capture and with a ready metric cache.
It uses the original declaration and build receipts from the
[Native Frontend Corpus workflow](../../../.github/workflows/native-frontend-corpus.yml).
Keep the paired graph encodings, metadata graph and writer report for each mode.
The comparator rederives declarations, owners, original-byte ranges and admission totals
from the same pinned source files.

Build the reader and the Python probe from the same candidate checkout.
The reader starts the probe with `--declaration-worker-v1` for the explicit replay.
Run the handshake check with the reader and the native probe’s declaration worker tests
before repeating the whole-project replay.
A protocol, producer or options mismatch must refuse the source before any source frame
is written. A negotiated worker must still finish a later valid source after a source
refusal. The older diagnostic commands retain their own wire shapes.

For file destinations, use the prepared graph creation methods and compare the result
with the stream writer over the same capture.
The methods publish a synced file under a new name, so a pre-existing file, symlink or
concurrent writer keeps its destination.
Prepare the capture before staging the output, even when it is inside the scanned root.
A complete file can still report partial source coverage.
Use a directory that supports hard links for atomic creation, or supply your own stream
writer. Check an existing destination and a staged write failure.
Neither may publish a truncated graph.
In a writable directory, verify that the private staging file is also removed.
Filesystem failures during cleanup can leave a private sibling for later removal.

### Command-Line Graph Export

Prepare a fixture directory named `extract`. The three ordinary invocations still report
on that directory. Pass the explicit extraction flag to stream a graph.
The graph stream defaults to JSON Lines.
Use `--format=json` for a single document.

```shell
fdu extract
fdu -- extract
fdu ./extract
fdu --extract=graph ./extract > metadata.jsonl
```

Graph extraction uses every retained directory and regular file within the requested
scan scope. Report-only selectors and format controls cannot filter the export.
Choose Python declarations by passing the unit, the absolute trusted worker path, and
all five admission limits.
Choose a fresh output path outside the scanned tree when redirecting stdout.

```shell
fdu --extract=graph --format=jsonl --graph-unit=python-declarations \
  --graph-python-worker="$PYTHON_DECLARATION_PROBE" \
  --graph-source-bytes=65536 --graph-declarations=512 \
  --graph-retained-bytes=1048576 --graph-retained-files=100 \
  --graph-retained-declarations=4096 ./extract > declarations.jsonl
```

Select compile-only admission by adding `--graph-python-compiler="$PYTHON312"` to that
command. Use the absolute path to a trusted CPython 3.12.13 executable with its standard
library. The compiler checks the verified original bytes before the declaration worker
runs. A refused source still has a file row, with coverage instead of entities.
The graph identifies this provider separately.
Omitting the option selects the original Ruff-only provider.

Join file keys and original byte extents against the ordinary file report.
Replay both wire encodings and a source cap.
Check the terminal coverage and the exit status for partial extraction.
A broken or short export stream must fail.
Verify the same invocations through the console script from the installed wheel.

### Installed Wheel Graph Export

Install the candidate wheel in a fresh CPython 3.12.13 environment away from the
checkout. The native frontend workflow’s installed Python graph step builds the wheel,
selects the exact declaration probe and runs `compare_installed_python_graph_corpus.py`
against the FDU and Metabrowser Git pins.
Keep the wheel and both cohorts’ raw graph, metadata graph and ordinary reports.
The driver checks the installed package against the wheel’s files and verifies that
report sizes, graph keys and declaration byte ranges refer to the same originals.

The hosted workflow stores the wheel, installed API and CLI receipts, and their raw
graph and report files in `native-frontend-installed-graph`. Use it with the
original-file qualification and Rust writer receipts in `native-frontend-corpora`. Check
the archived file digests before using the results as replay evidence.

Use `fdu.prepare_graph(...)` to keep an immutable inventory.
Read that capture’s ordinary file report with `report()` and write metadata or Python
declarations to a new path with `write_metadata` or `write_python`. The latter requires
an absolute path to the trusted declaration worker and all five `PythonAdmissionLimits`.
The compiler-backed provider requires a declaration worker with typed encoding refusals.
If CPython admits an original whose encoding is outside the declaration projection, the
entire file receives `unsupported_encoding`. A declaration count beyond the caller’s
limit receives `capped` coverage, with no declarations published for that file.

To select the same compiler-backed provider, pass the executable path as the optional
`compiler` keyword to `write_python`. Exercise a refused source and an unavailable
compiler when qualifying this path.
Run both graph encodings, a warm ordinary metric capture and the source cap control.
After an edit, check the held capture’s refusal and a fresh capture’s new declaration.

### Retained Python Declaration Handoff

After changes to private producer admission or retained access, run the same original
Python cohorts through one real Index per request.
The test uses the verified content callback and its existing metrics commit, retains
every admitted file, then exports declarations from the completed store.
Each file’s declaration record carries the file key joined to the real report from the
same immutable Index.
Compare the report keys with a graph inventory walk and consume each report row once.
The comparator independently derives the expected key from the original native path and
refuses a record attached to another file’s key.
CPython checks all eight declaration fields, including the owner anchor and original
byte ranges.
The driver also compares the current full-source worker output and the prior
receipt’s file, blob and declaration counts.

```shell
python3.12 -I -B explorations/code-structure/test_compare_retained_python_corpus.py
for cohort in fdu metabrowser; do
  repo="$fdu_repo"
  if [[ "$cohort" == metabrowser ]]; then repo="$METABROWSER_REPO"; fi
  python3.12 -I -B explorations/code-structure/compare_retained_python_corpus.py \
    --cohort "$cohort" --repo "$repo" \
    --qualification "$evidence/python-$cohort-declarations.json" \
    --reader "$FDU_VERIFIED_SOURCE_TEST" --probe "$qa/native-target/release/python-probe" \
    --scratch "$qa" --output "$evidence/retained-python-$cohort.json" \
    --graph-output "$evidence/retained-python-$cohort-graph.jsonl" \
    --import-facts --import-dependencies
done
```

Require all 181 FDU originals with 3,901 declarations and all 269 Metabrowser originals
with 5,745 declarations.
Each cohort runs twice in fresh requests; complete captures must be byte-identical, each
request must use one worker process, and ordinary metrics must remain unchanged.
A third request with a one-byte retention allowance must explicitly refuse admission and
publish no capture. Executable hashes are checked before and after the replay and
retained in its report.

The writer also streams a `fdu.graph/1` JSON Lines fixture from an owned capture.
Its scope covers retained classes whose lexical owner is the file and every authored
base of those classes.
Each class uses its report file key as both `file` and `parent`. The half-open byte
ranges are `start` through `end` and `name_start` through `name_end`. `header_end` gives
the original header boundary.

The writer streams all nodes before it walks the retained inventory again to emit
`inherits` edges. Each edge carries the original expression text, half-open byte span,
and zero-based `base_ordinal`. It uses an earlier same-file class as `to` when that
binding is unique and supported by the source.
Multiple writes are `ambiguous`. Compound expressions, opaque module bindings, and bases
without a prior same-file class stay `unresolved`. The `binding_outcome` records the
specific reason. Imported targets are qualified separately.

Two fresh graph requests must produce identical bytes.
The comparator checks stream framing, directory ancestry, report membership, class
nodes, and every inheritance occurrence against CPython and the original bytes.
A separate one-byte request must leave the graph output unpublished.
The declaration receipt still covers nested classes and functions.
The fixture’s fixed revision label identifies its test scope.
Public capture tokens have a separate design and acceptance gate.

| Original cohort | Class nodes | Base occurrences | Same-file targets |
| --- | ---: | ---: | ---: |
| FDU | 483 | 262 | 36 |
| Metabrowser | 927 | 450 | 113 |

Pass `--import-facts` to qualify the separate import worker.
In one native parse it supplies the declarations, same-file base decisions, direct
imported-base witnesses and eligible direct class declarations.
The witness stores the normalized binding, imported name and module, relative level, and
original import item range.
It provides the inputs needed to resolve an authored import without rerunning the parser
or reopening a source file.

The comparator checks every retained record and charges the original paths, row storage
and normalized UTF-8 strings against the request allowance.
A one-byte allowance must refuse the whole result and publish no file.
Two fresh import-fact captures must produce identical bytes.
The original corpora include the following retained records.
The base totals include nested declarations so the standalone capture can account for
its full source population.

| Original cohort | Base records | Eligible class declarations | Direct import witnesses |
| --- | ---: | ---: | ---: |
| FDU | 266 | 479 | 44 |
| Metabrowser | 450 | 927 | 213 |

Pass `--import-dependencies` to check every written import statement and alias in the
same retained capture, including imports inside functions, classes, and conditional
suites.
The CPython comparison checks the import form, module and relative level, lexical
owner, normalized names, and original byte ranges.
In fresh requests, require identical capture bytes and atomic refusal under the one-byte
limit.

| Original cohort | Import statements | Import aliases |
| --- | ---: | ---: |
| FDU | 1,670 | 2,373 |
| Metabrowser | 3,496 | 6,570 |

These records provide the source occurrences for a bounded module-dependency map.
Module resolution and cycle detection take the captured inventory as additional input.

Cross-file target resolution must also qualify the import root, metadata inventory and
target class in the same capture.
These witness counts describe authored source facts.
Resolved cross-file graph edges have their own evidence requirement.

### Captured Python Import Roots

Use the captured module comparison when changing path selection, inventory coverage or
relative import handling.
Stage the pinned originals with `qualify_captured_python_module_inventory.py stage`,
then run the same retained Python reader with
`FDU_RETAINED_PYTHON_FORMAT=import-modules`. Supply the capture-relative import root and
metadata-entry count from the stage manifest through `FDU_RETAINED_PYTHON_IMPORT_ROOT`
and `FDU_RETAINED_PYTHON_METADATA_ENTRIES`. The hosted workflow records the full
invocation.

The manifest keeps all tracked files and directories below the root, including
directories that contain only non-Python data.
Source bytes for regular Python files stay exact.
Regular non-Python placeholders supply names and kinds for this metadata test.
The module runner writes each captured path and kind, then every source file’s direct
imported-base lookups, and a terminal count.
The qualifier checks staged inventory closure and regenerates the original lookup
requests with CPython.
It uses the pinned interpreter’s source file finder to check each choice without
executing imports.

| Original import root | Metadata entries | Python files | Lookups | Source here | External | Initializer occurrences |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| FDU package | 8 | 4 | 39 | 1 | 38 | 1 |
| Metabrowser source | 654 | 269 | 213 | 24 | 189 | 42 |

Each lookup’s `initializers` contains the captured source paths in root-to-leaf order.
A regular package contributes its initializer, even if a later component is unavailable.
A namespace contributes no initializer.
The qualifier requires the complete ordered list for every lookup, including empty
lists, before totaling the occurrences.
These paths describe source discovery.
The cycle analysis separately determines which initializers may already be active for an
importer.

Relative imports in this slice require ASCII Python identifier spellings for the package
directory components inferred from the capture.
Written Unicode module names retain their independently qualified parser spellings.

A complete `pkg/__init__.py` takes precedence over a sibling `pkg.py`. A namespace
directory can contribute a package path even when it contains only data.
A matched symlink or compiled-loader file at a candidate location gives an explicit
refusal. A narrowed or stale root and a metadata-entry budget below the actual count
refuse the whole result.
These comparisons establish module choices.
Joining them to retained class declarations and qualifying cycles remain separate.

### Written Python Import Loads

Use the same staged import roots and retained runner with
`FDU_RETAINED_PYTHON_FORMAT=import-loads`. Add `--written-imports` to the qualifier.
Check one module choice per name in an `import` statement and one base module choice per
`from` statement. Each written from-import alias also gets a record.

| Original import root | Plain import names | From bases | From aliases | Exact records | Initializer occurrences |
| --- | ---: | ---: | ---: | ---: | ---: |
| FDU package | 6 | 39 | 215 | 260 | 23 |
| Metabrowser source | 798 | 2,698 | 5,772 | 9,268 | 2,879 |

A regular or namespace package supports a possible child lookup for a single name.
Python may use an existing package attribute first.
Keep the child choice conditional, including when the file exists.
A star import or an unqualified package records the specific exclusion.
Each record preserves its original statement range and owner, with the written alias and
range where applicable.
The qualifier matches the complete ordered records against CPython.

### Python Module Identity and Prerequisites

Use `FDU_RETAINED_PYTHON_FORMAT=import-prerequisites` and qualify with
`--module-prerequisites`. This mode joins every importer, source destination and
initializer to a file key from the captured report.
A namespace has a module name and directory path.

Infer an importer name from its original ASCII Python file path under the chosen root.
The finder must select the same file for that name.
A shadowed source keeps its file key and inferred name with `unselected` coverage.
A path outside the inference grammar records `unsupported_name`. An explicit load can
select the same file under a second name, such as `pkg` and `pkg.__init__`. Keep their
module identities distinct.

Each written occurrence keeps its earlier lookup, explicit destination and ordered
initializer list.
Mark an implicit initializer as an already introduced ancestor only for
a qualified importer in that package.
An explicitly requested package stays a destination even when the same file also appears
as an ancestor initializer.

| Original import root | Qualified importers | Source destinations | Ancestor initializer occurrences | Other prerequisites |
| --- | ---: | ---: | ---: | ---: |
| FDU package | 4 | 17 | 23 | 0 |
| Metabrowser source | 269 | 1,577 | 2,480 | 399 |

The independent qualifier checks file keys and role order for all 9,528 written lookup
occurrences. Held-out cases include two names selecting one initializer, a shadowed
source file and a valid initializer before a missing terminal.

The test allows 2 MiB of source and 32,768 declarations per file, and 8 MiB of charged
retained payload per request.
File and total declaration limits equal each pinned cohort’s counts.
Charged payload includes original source, typed rows and both stored path spellings; it
excludes allocation overhead, temporary validation, parser workers and RSS. These are
qualification limits, not production defaults.
Preparation and worker launch remain test-only, with no public graph route.
Keep production resource and performance qualification separate.

### Python Module Cycles

Set `FDU_RETAINED_PYTHON_FORMAT=import-cycles` for the same captured import roots and
worker. This test mode keeps the original prerequisite rows and appends a cycle record
before the summary. Source vertices are ordered by name and file key.
A namespace has no source vertex.
A source targeted under another name has its own vertex and receives unavailable
outgoing coverage unless that exact name and file key have an importer record.
An importer with no qualified name keeps its source row and contributes no edges.

The primary relation keeps explicit source destinations and known initializer
prerequisites after excluding implicit ancestor initializers.
The possible relation also admits conditional source choices for from-import members.
Both retain self-loops.
An unsupported choice, a missing local primary choice, or a star exclusion makes that
importer’s coverage incomplete.
A conditional member may name an attribute, so an absent child source does not add an
edge. These are static dependencies from the captured source inventory.
Runtime loader behavior and imported class links have separate qualification.

Use explicit positive caps for `FDU_RETAINED_PYTHON_CYCLE_VERTICES`,
`FDU_RETAINED_PYTHON_CYCLE_OCCURRENCES`, `FDU_RETAINED_PYTHON_CYCLE_EDGES`,
`FDU_RETAINED_PYTHON_CYCLE_KEY_BYTES` and `FDU_RETAINED_PYTHON_CYCLE_TRAVERSAL_WORDS`.
The edge cap charges repeated witnesses before deduplication.
Refusal leaves no published cycle capture.

```shell
"$PYTHON312" -I -B explorations/code-structure/qualify_captured_python_module_cycles.py \
  --cohort "$cohort" --repo "$repo" --capture-root "$captured" --manifest "$manifest" \
  --runner-output "$cycles_raw" --output "$cycles_result"
```

The independent oracle first qualifies the original lookup rows and then computes
components by intersecting forward and reverse reachability.
These are the pinned reference totals.
The native workflow compares every vertex, ordered edge, and component, including
acyclic singleton vertices.

| Original import root | Vertices | Lookup occurrences | Primary edges | Possible edges | Vertices in primary cycles | Vertices in possible cycles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| FDU package | 4 | 260 | 10 | 10 | 3 | 3 |
| Metabrowser source | 269 | 9,268 | 1,435 | 1,504 | 48 | 56 |

### Python Authored Base Targets

Set `FDU_RETAINED_PYTHON_FORMAT=authored-base-targets` with the same captured import
roots and limits as the module-cycle run.
It adds one `authored_base_targets` record before the cycle record.
Each observed base keeps its original byte range and ordinal.
A direct imported base also carries the binding, imported name, module, relative level
and alias range.

A link requires the matching prior written `from` item, a qualified source module and
its exact captured file key, and one eligible direct class declaration in that file.
The target retains the module name, file, file key and class start byte.
Failed module lookup, unavailable source, unqualified identity and absence of a unique
direct class remain explicit outcomes.

The linked row’s two vertex indices refer to the adjacent qualified cycle graph.
Cycle membership and incomplete outgoing coverage describe the source graph.
They do not establish which imports execute first or what value a class decorator
returns. The record labels the link `authored_declaration` and runtime availability
`unassessed`.

```shell
FDU_RETAINED_PYTHON_FORMAT=authored-base-targets FDU_VERIFIED_SOURCE_OUTPUT="$authored_raw" \
  "$FDU_VERIFIED_SOURCE_TEST" --ignored --exact \
  content::content_analysis::source_capture_tests::retained_python_corpus::retained_python_corpus
"$PYTHON312" -I -B explorations/code-structure/qualify_captured_python_authored_base_targets.py \
  qualify --cohort "$cohort" --repo "$repo" --capture-root "$captured" --manifest "$manifest" \
  --runner-output "$authored_raw" --output "$authored_result"
```

The CPython oracle reads the pinned originals and checks all written import choices,
cycle rows, base outcomes and target anchors.
The reference inventory contains 52 bases and one link in the four FDU package files,
and 450 bases and 21 links in the 269 Metabrowser files.
Use the `reference` action with no runner output to compute the reference alone.
The receipt lists every per-base outcome.

### Python Cross-File Edges in the Retained Graph

After the authored-base run, replay its capture as two graph streams.
The unlinked run is a control.
It emits the same complete file inventory and the same file-owned classes as the linked
run. Both use the retained import-dependency producer.
Files outside the selected Python sources appear as inventory nodes without Python
coverage.

Use the same capture root, import root, worker, and limits from the authored-base run.

```shell
test_name=content::content_analysis::source_capture_tests::retained_python_corpus::retained_python_corpus
FDU_RETAINED_PYTHON_FORMAT=unlinked-authored-graph-jsonl FDU_VERIFIED_SOURCE_OUTPUT="$unlinked_raw" \
  "$FDU_VERIFIED_SOURCE_TEST" --ignored --exact "$test_name"
FDU_RETAINED_PYTHON_FORMAT=authored-graph-jsonl FDU_VERIFIED_SOURCE_OUTPUT="$linked_raw" \
  "$FDU_VERIFIED_SOURCE_TEST" --ignored --exact "$test_name"
"$PYTHON312" -I -B explorations/code-structure/qualify_captured_python_cross_file_graph.py \
  --cohort "$cohort" --repo "$repo" --capture-root "$captured" --manifest "$manifest" \
  --authored "$authored_result" --baseline "$unlinked_raw" --graph "$linked_raw" \
  --output "$linked_result"
```

The test joins a base by source file key, class start byte, base ordinal, and retained
base span.
The target must be an emitted class node with the qualified file key and class
start byte. An undersized cycle budget refuses the capture before it publishes the
stream.

The independent comparator rechecks the pinned Git originals with CPython and compares
every node and edge in both streams.
It requires exactly one cross-file link in FDU and 21 in Metabrowser, within the same 52
and 450 base records.
For each qualified stream, the comparator assembles the same ordered nodes, edges,
inventory and summary into a standalone graph document and runs its integrity verifier.
The receipt records both the original stream digest and the derived document digest for
each arm. The public export entry points retain a separate cross-surface qualification.
A resolved authored import carries `binding_outcome: authored_imported_class` and
`runtime_availability: unassessed` in the private replay.
A checked lookup that fails keeps its reason, such as `missing_local`, as the binding
outcome on an unresolved edge.
Its source occurrence stays visible and the edge has no target.
Unchecked occurrences carry their raw result.

### Python Graph Revisions

Replay the private graph across warm reads, one-file replacement, and deletion with the
pinned Python worker.
The test uses a three-file package in which `Child` imports `Base`. Replacing `Base`
with `Replacement` at the same byte offset keeps the class key available and invalidates
the earlier imported-base proof.

```shell
test_name=content::content_analysis::source_capture_tests::retained_python_corpus::retained_python_graph_revisions
mkdir -p -- "$revision_exports"
FDU_VERIFIED_SOURCE_OUTPUT="$revision_streams" FDU_VERIFIED_GRAPH_EXPORTS="$revision_exports" \
  "$FDU_VERIFIED_SOURCE_TEST" --ignored --exact "$test_name"
UV_PROJECT_ENVIRONMENT="$qa/graph-schema-tools" \
  uv run --project explorations/benchmarks --frozen --only-group dev --python "$PYTHON312" \
  python -I -B explorations/code-structure/qualify_captured_python_graph_revisions.py \
  --runner-output "$revision_streams" --exports-dir "$revision_exports" --output "$revision_report"
```

| Capture | Sources read | Authored base |
| --- | ---: | --- |
| Cold | 3 | Links to the captured `Base` |
| Warm | 0 | Same link and graph bytes |
| Replaced | 1 | Unresolved because the target file lacks the written name |
| Deleted | 0 | Unresolved because the target module is missing locally |
| Frozen original | 0 | Original link and graph bytes |

The retained reader compares edited and deleted graphs with fresh scans.
Rust writes both JSON and JSON Lines from the same capture for each phase.
The independent qualifier checks both schemas and each emitted record against its
CPython-derived class nodes, file joins, edge ranges and outcomes.
The receipt records the literal document and stream digests and the source coverage.
Cold, warm and frozen captures must reproduce the literal bytes for each encoding.
The stale proof controls try the original positive result against the edited capture and
the edited refusal against the deleted capture.
Both require refusal before the first byte.
A fresh read of each revision retains its own checked outcome in JSON and JSON Lines.
This verifies reuse of the in-process retained index.
The public graph paths and disk cache reopening have separate qualification runs.

### Graph and Report Path Identity

Scan reports display paths as text.
Distinct native paths can have the same display string when their byte or wide-unit
sequences cannot be represented as Unicode.
Use the file key and `path_raw` from the same capture to join files.
A graph parent also refers to its encoded key.

```shell
cargo test --locked -p fdu-core --lib --no-default-features \
  report_format::shared_capture_probe::report_and_graph_wire_disambiguate_colliding_native_names \
  -- --exact
```

The fixture compares the actual report JSON and private graph stream.
The Unix case covers invalid UTF-8 names and a literal backslash.
The Windows case constructs wide names in the index so it does not depend on creating
those files on disk.
Both verify distinct file keys, the nested parent key and the completion totals.

### Python Declarations

Use CPython 3.12.13 and set `METABROWSER_REPO` to the local clone.
Build the Rust library test executable once and pass its path to the corpus driver.
The driver extracts the pinned Git blobs and runs both chunk schedules.

```shell
cargo test --locked -p fdu-core --lib --no-default-features --no-run \
  --message-format=json > "$qa/build.jsonl"
observer=$(jq -ser '
  [.[] | select(.reason == "compiler-artifact" and .target.name == "fdu_core"
      and .profile.test and .executable != null) | .executable]
  | if length == 1 then .[0] else error("expected one fdu_core test executable") end
' "$qa/build.jsonl")
driver=explorations/code-structure/compare_python_corpus.py
python3.12 -I -B "$driver" --repo "$METABROWSER_REPO" \
  --commit 0047ed0abd7037421d2295b3165a7b24de5b912f \
  --scanner-commit "$scanner_commit" --observer "$observer" \
  --output-dir "$qa/python-metabrowser" src/metabrowser
python3.12 -I -B "$driver" --repo "$fdu_repo" \
  --commit f400fc843e329301ba5c3e252a4afa2762ec5427 \
  --scanner-commit "$scanner_commit" --observer "$observer" \
  --output-dir "$qa/python-fdu" crates/fdu-py/python/fdu explorations tests scripts
cp "$qa/python-metabrowser/comparison.json" "$qa/results/python-metabrowser.json"
cp "$qa/python-fdu/comparison.json" "$qa/results/python-fdu.json"
```

Read both summaries.
Look for changes in native acceptance, AST declaration count, comparable spans, exact
per-file records, stop reasons, and counter agreement.
The default run writes evidence for diagnosis even when records differ.
Hosted CI uses `--check-observed` to require native verification of emitted declarations
and agreement across read schedules.
It also pins both inventory digests.
Hosted CI also passes `--declaration-limit 256` for these pinned corpora.
The largest native file has 210 declarations.
The observer attests the effective limit in its receipt, and the driver rejects a
missing or different attestation for an explicit limit.
Leave the option out to reproduce the historical 128-record run.
The low-cap library fixture checks explicit incomplete behavior separately.
Incomplete coverage still needs the strict test in step 4.

### Python Written Type Aliases

Use CPython 3.12.13 and the built Ruff 0.0.23 Python probe.
The independent oracle parses and compiles original bytes, then uses `tokenize` to
recover the full written RHS, including outer grouping.
It does not execute a project or infer type aliases from assignments.

```shell
python3.12 -I -B explorations/code-structure/test_python_written_type_aliases.py "$python_probe"
python3.12 -I -B explorations/code-structure/compare_python_native_candidate.py \
  --candidate "$python_probe" --projection type-aliases --repo "$fdu_repo" \
  --commit f400fc843e329301ba5c3e252a4afa2762ec5427 \
  --source-manifest-sha256 4a5006cc3e6ed59936f04be194ef584a4b0d4b7b7af505fac823d2ffae60dbfd \
  --output "$evidence/python-fdu-type-aliases.json" \
  crates/fdu-py/python/fdu explorations tests scripts
```

The native workflow compares both complete registered populations.

| Corpus | Original files | Alias-positive files | Aliases | Zero-alias files |
| --- | ---: | ---: | ---: | ---: |
| FDU | 181 | 2 | 8 | 179 |
| Metabrowser | 269 | 71 | 182 | 198 |
| CPython positive witnesses | 4 | 4 | 37 | 0 |

The CPython witnesses use commit `3bb231a6a5dc02b95658877318bf61501a7209e9` and manifest
`2439d219a1874bc1e6b0b583063f11a0de329d53e4b45805bee4bed930165287`:
`Lib/test/test_type_aliases.py`, `Lib/test/test_type_params.py`,
`Lib/test/typinganndata/mod_generics_cache.py`, and `Lib/typing.py`. These are actual
AST statements, including 27 nested class/function owners.
Syntax inside string fixtures contributes no alias record.
Async ownership has separate labelled controls.

The full 1,807-file CPython Lib replay uses Git-blob manifest
`f8c75fe4587b81f021225a6fc506a6cee28561e8b5bab0ec58f73843c45b96b9`. Run the same
comparator with the CPython pin, that manifest, and `Lib` as the selected directory.
Expect 1,787 exact files with 37 aliases, and 20 matching source refusals.
Hosted CI also compares every refused path and blob against the
[CPython refusal inventory](../../../explorations/code-structure/native-frontends/python-cpython-lib-refusals.json).

The controls distinguish the parent scope of a comprehension’s first iterable from its
implicit body, a synchronous lambda from its enclosing scope, and forbidden assignment
expressions anywhere in a comprehension iterable.
CPython refuses lambdas and comprehensions in the RHS, bound or constraint of an alias
whose nearest lexical body is a class.
An alias in one of that class’s methods has its own function scope.
The controls check both outcomes and require a whole-file refusal even when an earlier
valid alias precedes the error.
They also check the CPython 3.12 future-import prefix and byte ranges under the
alternate comparison operator.
An unrelated module-level `return` is still a compiler-admission disagreement.
Record additional disagreements with their original source identity.

Classic assignments, `TypeAlias` annotations and annotation reference targets are
separate projections.
This proof does not change public producer registration or the declaration worker.

### Python Compiler Admission and Extraction

Add `--compiler-admission` to the pinned Python declaration or written-alias replay to
record compile-only admission separately from encoding eligibility and raw extraction.
The reference compiles the original bytes with CPython 3.12.13 in `exec` mode, using
`flags=0`, `dont_inherit=True`, and `optimize=0`. It discards the code object.
The replay records whether the bytes fit the UTF-8 projection and retains the
candidate’s ordered records even when the compiler would prevent them from being
published. This diagnostic mode does not change the installed provider.

On the 1,807-file CPython `Lib` alias replay, 1,787 files match the combined profile and
contain all 37 alias records.
CPython refuses 17 files.
Three more compile successfully under other encodings and remain outside the UTF-8 byte
projection. The command returns nonzero for those encoding exclusions.
CI checks their exact paths and blob identities against the registered refusal
inventory. An operational candidate error remains visible even when CPython refuses the
source. [Native corpus workflow](../../../.github/workflows/native-frontend-corpus.yml)

Reference projection failures use the same unavailable outcome even when the compiler
refuses the file. A failed range assertion or token lookup yields evidence about the
reference extractor, while the encoding decision remains separate.
The returned faults have independent refusal and acceptance controls.
The repair leaves all six registered reports byte-identical across 4,514 observations.

On the same inputs, the raw class and function projection accepts eight compiler-refused
future-directive controls.
Seven of them emit 14 records in total.
The combined QA status keeps them compiler-refused even when the raw projection matches
the AST reference. The declared UTF-8 comparison matches all 75,455 class and function
records in the 1,787 admitted files.
These are standalone probe results.

Run the separate byte, no-execution, and profile controls with the pinned interpreter.

```shell
python3.12 -I -B explorations/code-structure/test_python_compiler_admission.py
```

The private compiler endpoint adds a separate transport test.
Run it with the pinned CPython 3.12.13 installed by uv.

```shell
uv run --no-project --python 3.12.13 python -I -B -S \
  explorations/code-structure/test_python_compiler_worker.py -v
```

The tests start the endpoint as a subprocess, check the versioned hello, and compare the
admission result and byte receipt with direct compilation.
Controls cover the default integer conversion limit and exact byte transfer for BOM,
CRLF, non-ASCII and encoding-cookie inputs.
A refusal leaves the process available for the next file.
A frame fault ends the process without a result for that request.

Compare compile admission and graph capture eligibility separately.
A byte stream can compile successfully under its own encoding cookie and still fall
outside the UTF-8 graph projection.
The native corpus workflow runs these transport controls on the same pinned interpreter
as the direct compiler comparison.

The standalone endpoint matches direct compilation on all 2,257 registered originals.
The compiler accepts 2,240 and refuses 17. Count the three capture-encoding exclusions
separately even though their bytes compile successfully.

Run the private Rust supervisor checks against the same absolute trusted CPython path.

```shell
FDU_QA_CPYTHON312="$PYTHON312" cargo test --locked -p fdu-core --lib \
  --no-default-features graph_python_worker_compiler:: -- --include-ignored
```

The test supervisor embeds the fixed compile endpoint and uses the declaration worker’s
direct-child transport with a smaller reply bound.
Verify the negotiated profile, request IDs, original-byte limits, typed replies, and the
independent byte receipt.
The pinned-runtime test is opt-in so ordinary Rust tests require no Python runtime.
Installed graph requests still use their separately selected provider.

To replay verified compiler originals through the Rust supervisor, use an immutable QA
pack and a fresh receipt path in the task’s scratch directory.
Build the test executable from the checkout under review.

```shell
FDU_QA_CPYTHON312="$PYTHON312" FDU_QA_COMPILER_PACK="$pack" \
  FDU_QA_COMPILER_RECEIPTS="$receipts" \
  cargo test --locked -p fdu-core --lib --no-default-features \
  graph::graph_python_worker::replay_compiler_verified_originals \
  -- --exact --ignored --test-threads=1
```

The pack starts with a bounded JSON header identified by
`fdu.python-compiler-supervisor-replay/1`. Each case stores a sequence number, byte
count, SHA-256 and the expected direct compiler result, followed by its exact source
bytes. Check the pack against pinned Git blobs and record its digest before replay.
A mismatch produces a retained failing row.
A malformed pack withholds the receipt.

On Linux or macOS, the portable driver builds the pack from local Git objects and
compares the Rust receipt to direct compilation.
Set `supervisor_test` to the absolute unit-test executable reported by
`cargo test --no-run` with the build options above.
Record and supply the interpreter and test executable SHA-256 digests, and point each
repository variable at a clone containing the pinned corpus commit.
Use a fresh output directory for each run.

```shell
"$PYTHON312" -I -B -S explorations/code-structure/replay_python_compiler_supervisor.py \
  --python "$PYTHON312" --python-sha256 "$python_sha256" \
  --test-binary "$supervisor_test" --test-binary-sha256 "$supervisor_test_sha256" \
  --repo "fdu=$fdu_repo" --repo "metabrowser=$metabrowser_repo" \
  --repo "cpython=$cpython_repo" --output "$supervisor_output"
```

Check `report.json` for a complete report with all registered originals, and keep it
with the pack digest and Rust receipts.
The driver verifies the pinned Git inventory before accepting any cohort.
A missing blob or invalid receipt leaves the run unqualified.
The driver checks and hashes the same bounded receipt snapshot.
If the retained receipt changes before qualification, the report preserves the
observations and records the run as unavailable (`fdu-l5tu`). An explicit `--corpus`
selection is useful when diagnosing a cohort and cannot satisfy the full population
gate.

The separate Rust replay matches all 2,257 pinned originals in one worker session with
2,240 admissions and 17 refusals.
Each reply’s byte count and digest match the original.
Keep graph encoding eligibility and compiler admission as separate observations.
Use the hosted smoke test for the real-process, timeout and protocol fault controls, and
the full replay for original populations.

The explicit core provider test exercises one prepared capture with both pinned workers
and both graph encodings.
Select the trusted native declaration probe and `CPython` executables by absolute path.

```shell
FDU_QA_CPYTHON312="$PYTHON312" FDU_QA_PYTHON_DECLARATIONS="$python_probe" \
  cargo test --locked -p fdu-core --lib --no-default-features \
  compiled_provider_qualifies_the_same_verified_bytes_before_graph_emission \
  -- --include-ignored
```

Compare the compiler-refused file, the next admitted file, an accepted zero-declaration
file and a capture-refused input.
Both graph outputs preserve the same coverage and producer identity, and the admitted
entity retains the original BOM-relative byte range.
Verify that the capture’s ordinary metric report is unchanged.
The installed CLI and Python replay is a separate step.

### Rust Function Names and Records

Set `RUST_ANALYZER` to rust-analyzer 0.3.3049 and `RUSTFMT` to rustfmt 1.11.0. The
fixture projection checks native function names and the smaller set of complete function
envelopes. Its negative controls must catch shifted ranges and missing facts.

```shell
python3 -I -B explorations/code-structure/test_rust_native_oracle.py \
  "$RUST_ANALYZER" "$RUSTFMT" --self-test
```

For the full corpus, set `EZA_REPO` to the local eza clone and reuse the `observer`
executable from the Python build step.
If running Rust alone, run just that build block first.
The executable must come from the tested scanner checkout.

```shell
rust_status=0
python3 -I -B explorations/code-structure/compare_rust_corpus.py \
  --repo "$fdu_repo" --source-commit f400fc843e329301ba5c3e252a4afa2762ec5427 \
  --scanner-commit "$scanner_commit" --observer "$observer" \
  --rust-analyzer "$RUST_ANALYZER" --rustfmt "$RUSTFMT" \
  --eza-repo "$EZA_REPO" --eza-commit 0e544f764cfd8e774f5c602a690d677bc3f15315 \
  --scratch "$qa" --output "$evidence/rust-corpus.json" \
  2>&1 | tee "$qa/results/rust-corpus.log" || rust_status=$?
printf 'Rust replay exit status %s\n' "$rust_status"
```

The driver writes its report before returning a nonzero status for partial or mismatched
comparisons. Use the report to investigate why a file changed status.

The whole-source baseline measures names and name spans on unexpanded Rust syntax.
Include methods, nested items, and conditionally compiled items.
Keep macro token-tree contents and expansions outside that denominator.
Body and parameter ranges are a separate projection.
Build the native denominator for complete function items with the same explicit frontend
pins. Use the saved name receipt to check that the fuller projection preserves every
previous name and input byte range.

```shell
python3 -I -B explorations/code-structure/test_rust_function_records.py \
  --self-test --repo "$fdu_repo" \
  --rust-analyzer "$RUST_ANALYZER" --rustfmt "$RUSTFMT" \
  --eza-repo "$EZA_REPO" --name-receipt "$evidence/rust-corpus.json" \
  --output "$evidence/rust-function-records.json"
```

The receipt includes complete item, name, and parameter ranges, plus either a body or a
semicolon range. Its lexical owner is the nearest source file, module, impl, trait, or
enclosing function syntax node.
The comparison to the previous FDU receipt covers names.
Compare every envelope field with the independent Syn candidate.
The candidate keeps original byte coordinates and uses token boundaries when attaching
ordinary comments to an item.
This matters when a Rust function or its enclosing item has leading comments that
rust-analyzer includes in its span.

```shell
tools=explorations/code-structure/native-frontends
CARGO_TARGET_DIR="$qa/rust-native-target" CARGO_BUILD_BUILD_DIR="$qa/rust-native-build" \
  cargo build --manifest-path "$tools/Cargo.toml" --locked --release \
  --no-default-features --features rust --bin rust-probe
rust_probe="$qa/rust-native-target/release/rust-probe"
python3 -I -B explorations/code-structure/test_compare_rust_native_candidate.py \
  --candidate "$rust_probe" --rust-analyzer "$RUST_ANALYZER" --rustfmt "$RUSTFMT" \
  --output "$evidence/rust-function-controls.json"
python3 -I -B explorations/code-structure/compare_rust_native_candidate.py \
  --candidate "$rust_probe" --native-receipt "$evidence/rust-function-records.json" \
  --repo "$fdu_repo" --eza-repo "$EZA_REPO" --output "$evidence/rust-function-candidate.json"
```

The pinned corpus has 149 original files and 5,195 complete function records.
The candidate is separate from the FDU engine.
The comparison grades lexical owner and function envelope fields.
Project target resolution and run-time performance have their own checks.

### Rust Written Type Aliases

Reuse the pinned rust-analyzer, rustfmt, FDU and eza sources and the `rust_probe` from
the function comparison.
The reference traverses rust-analyzer syntax on the original text.
The independent Syn candidate parses the same bytes through `--type-aliases --stdin`.
Compare complete byte spans and lexical owners, including zero-result files.
The driver checks the independently recorded corpus digest and fails if any candidate
record is missing, extra, or different.

```shell
python3 -I -B explorations/code-structure/test_rust_type_alias_records.py \
  --candidate "$rust_probe" --rust-analyzer "$RUST_ANALYZER" --rustfmt "$RUSTFMT" \
  --self-test --repo "$fdu_repo" --eza-repo "$EZA_REPO" \
  --output "$evidence/rust-type-alias-candidate.json"
```

The registered comparison expects 149 original files, 39 complete records in 21 files,
128 zero-record files, and 26 associated aliases counted separately.
The fixture controls exercise raw and multibyte names, original ranges, nested owners,
and malformed-source refusals.
Check that a right-hand-side-free foreign type yields zero alias rows and preserves a
neighboring ordinary alias.
A right-hand side on a foreign type is a separate whole-source refusal under the Rust
1.100.0 compiler profile.
The test distinguishes rustc’s diagnostic for the illegal body from the instability
diagnostic for the foreign type declaration itself.

Use Rust 1.100.0 to check where-clause placement too.
It refuses a free alias with a post-RHS where clause and accepts an associated
implementation type with a pre-RHS where clause with a deprecation warning.
Syn currently refuses the latter file, including its neighboring ordinary aliases
(`fdu-d7gm`). Record raw rust-analyzer and rustfmt acceptance separately from the
compiler profile and require whole-file refusals to publish zero records.
The unchanged default function projection supplies a separate regression check.
Follow the
[extraction reference](scanner-extraction-reference.md#written-non-associated-type-aliases)
for the exact fields and scope.

### Rust Dependency Targets

Run the fixture through Cargo’s compiler and metadata projection before testing the FDU
linker. The fixture uses an explicit library name and source path, a package name with a
hyphen, local and workspace aliases, and an explicit `package` entry matching the
dependency’s own name.
A decoy package shares the provider’s package name.
The oracle compares the dependency names and original library paths that Cargo makes
available to the importing crate.
It also checks that static and C-compatible library outputs alone cannot provide a Rust
import.

```shell
python3 -I -B explorations/code-structure/test_rust_crate_link_oracle.py
```

The fixture has no registry dependencies.
It establishes Cargo’s targets for these cases.
FDU’s linker needs its own comparison against those targets, including refusal when the
inventory or configuration is incomplete.

### Python Source Module Targets

Run the boundary controls with pinned CPython 3.12.13. The comparison parses original
Git blobs and queries CPython’s source-file finder with their directory and path names.
It never imports the project.
Use an explicit import root and a SHA-256 pin of the complete comparison inventory.
Compare runtime target decisions independently from the recorded graph stub candidates.

```shell
python3.12 -I -B explorations/code-structure/test_python_source_resolution.py
```

The native corpus workflow replays the configured FDU, Metabrowser and Pydantic package
inventories. Its receipt includes each module query, exact target outcome and stub
candidate separately.
These tests qualify module lookup in one registered source root.
Imported member resolution, several source roots and compiled module precedence have
separate acceptance.

### Python Class-Base Binding Evidence

Use the pinned CPython 3.12.13 compiler and disassembler to establish where it loads a
written base name.
A later local assignment produces a local load that checks whether the
slot is initialized.
An enclosing parameter uses a local slot, a nonlocal uses a closure cell, and a class
body can consult its namespace.
A PEP 695 declaration can load a type parameter in the compiler’s separate generic
scope.

```shell
python3.12 -I -B explorations/code-structure/test_python_binding_oracle.py
```

The corpus runner records original byte spans and the compiler’s code object, name and
opcode for each simple base name or the root name of a supported compound base.
The three pinned packages contain 832 written bases across 377 files.
The oracle finds one lookup class for every base after accounting for the compiler’s
synthetic namespace loads.
A dotted base records its ordered identifier segments and root byte range.
A subscript on a name or dotted base also records the original range from the opening
bracket through the closing bracket.
The segments use Python’s normalized identifiers, and the expression text preserves the
original spelling. A compiler optimization may remove an unreachable load.
Its absence is visible in the receipt and does not establish that a name is unbound.

The standalone Ruff candidate (`python-probe --base-lookups`) independently derives
lookup classes from declarations and binding facts.
It distinguishes locals, enclosing cells, globals, and dynamic class namespaces.
The comparison accounts for a local that became a cell and for the compiler’s synthetic
class dictionary load in generic scopes.
Ordinary module loads share one class because this proof models an imported module with
a single namespace.

Run the candidate controls with the executable from the locked native build:

```shell
python3.12 -I -B explorations/code-structure/test_python_base_lookups.py "$python_probe"
```

The original-file comparisons require exact records for all 779 simple names, 26 dotted
bases, and 27 subscripted bases.
The controls include parameters, explicit global and nonlocal, later assignments and
annotations, pattern and exception bindings, PEP 695 scopes, original newline and
Unicode spellings, and comments containing a bracket.
A call, an operator, or a compound receiver such as `Base[T].Part` remains an explicit
unsupported expression.
A class namespace may still fall back at runtime.
The graph must preserve that uncertainty when its admitted facts cannot determine a
target.

The larger check covers all 1,807 tracked `.py` files under the pinned CPython `Lib/`
tree, including the test suite.
It compares 12,515 supported bases and records 72 expressions outside the supported
receiver shapes. The file baseline pins the Git blob of each of 17 compiler refusal
fixtures and three unsupported encoding fixtures.
Every other file must compile, and each listed refusal must recur.
The test fails if a supported record is missing, extra, mismatched, or lacks a compiler
lookup witness.

Use this evidence when checking that an extractor recognizes shadowing by local values
before emitting graph targets.
An opcode describes lookup behavior.
The production resolver still needs to establish which modeled entity or import the name
denotes.

#### Same-File Class Links

The pinned FDU, Metabrowser, and Pydantic cohorts contain 377 original Python files and
832 authored bases. The Python compiler oracle and the Ruff probe agree on every row,
including 268 links to an earlier class declaration and four cases with multiple
authored writes. The pinned CPython library adds 1,807 originals, 12,587 authored bases,
and 2,931 links, with 20 explicitly refused files.
Each receipt pins its outcome totals.

The standalone same-file comparison links a simple base name on a direct module-level
class to an earlier, direct class declaration in the same file.
The name must have exactly one authored module write.
The result records the source class, the base occurrence and the target’s original class
keyword byte offset.
Nested owners, generic lookup scopes, and dotted or subscripted bases keep explicit
outside-scope outcomes in this comparison.

Rebindings and deletes make a name ineligible, including syntactic writes in conditional
code. An explicit global declaration for that binding or a wildcard import leaves the
binding opaque. Inside classes and their methods, the compiler symbol table accounts for
private names such as `__Base` binding to `_Owner__Base`. These rules define an authored
source link. Decorator execution, dynamic writes, and imported members require separate
evidence.

```shell
python3.12 -I -B explorations/code-structure/test_python_module_class_links.py "$python_probe"
```

The corpus runner also compares the original byte anchors of the admitted targets.

#### Imported Class Links

A simple base on a direct module class can link through one preceding, uniquely written
`from` import to a direct class declaration in another pinned source file.
The comparison preserves the base anchor, the imported item’s byte range and the target
class keyword’s location.
CPython’s `FileFinder` checks paths in a mirror of the verified source names.
The candidate resolves paths from the admitted inventory and derives eligible
declarations from Ruff’s parsed source.
Neither side executes a module.

The three pinned Python inventories compare 832 base outcomes and 1,460 eligible class
declarations across 377 files.
There are 36 cross-file links.
Other outcomes cover absent modules and names, ambiguous writes, and bases outside the
supported shape. A name supplied through a re-export, package loading, or a dynamically
computed attribute needs its own qualification.

```shell
python3.12 -I -B explorations/code-structure/test_python_imported_class_links.py "$python_probe"
```

### JavaScript and TypeScript

Set `OXC_PACKAGE_DIR` to an existing `oxc-parser` 0.95.0 package directory, and use the
project’s pinned Node version.
The template command checks the native witnesses for competing lexical goals.
The prototype command checks the bounded TypeScript scanner using independent Oxc
declarations and lexical spans.

```shell
node explorations/code-structure/test_javascript_template_facts.mjs "$OXC_PACKAGE_DIR"
rustc --edition=2024 -D warnings \
  explorations/code-structure/typescript-scanner-prototype.rs \
  -o "$qa/typescript-probe"
node explorations/code-structure/test_typescript_scanner.mjs \
  "$OXC_PACKAGE_DIR" "$qa/typescript-probe"
```

To assert exact projection on a specific whole file, export its original blob and add
that path to the last command.
Keep the extension so Oxc selects the source grammar.
This strict witness fails if the scanner stops.
Use the corpus driver below when you need stops and partial facts across the project.

For a full pass with the shipped prototype, set `METABROWSER_REPO` and `TBD_REPO` to
clones that contain the pinned commits.
Export just the scoped paths, then pass the roots to the corpus driver.
It records each native parse rejection and scanner stop, continues to the next file, and
writes separate declaration and template-raw counts.

```shell
mkdir -p "$qa/metabrowser-js" "$qa/tbd-ts"
git -C "$METABROWSER_REPO" archive 0047ed0abd7037421d2295b3165a7b24de5b912f \
  src/metabrowser tests/dom | tar -xf - -C "$qa/metabrowser-js"
git -C "$TBD_REPO" archive 0006467fa4533d20aed5640b4cb396cb7d7ff204 \
  packages/tbd | tar -xf - -C "$qa/tbd-ts"

driver=explorations/code-structure/compare_js_ts_corpus.mjs
node "$driver" "$OXC_PACKAGE_DIR" "$qa/typescript-probe" \
  "$qa/metabrowser-js" javascript "$qa/results/metabrowser-js-prototype.json"
node "$driver" "$OXC_PACKAGE_DIR" "$qa/typescript-probe" \
  "$qa/tbd-ts" typescript "$qa/results/tbd-ts-prototype.json"
```

Check the printed file and byte counts and each saved `sourceManifestSha256`. A
difference means the exported paths or bytes changed, so it needs diagnosis before
comparison. The pinned manifest digests are:

- JavaScript: `8f17fc6ca1b6897258b773af1e62f93307732e3f84f9d7500a6b7f8bd3aa4f41`
- TypeScript: `4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6`

The TypeScript declaration row is comparable with the original prototype result.
Use the first full prototype template-raw run as its own baseline.
The earlier whole-source template rows compare replacement delimiters and raw spans on
the shared classifier and should keep their own comparison history.

For a declaration cross-check, set `TYPESCRIPT_PACKAGE_DIR` to an existing TypeScript
5.9.3 package installation.
Run its fixture controls, then add `--typescript-oracle "$TYPESCRIPT_PACKAGE_DIR"` to
both whole-corpus commands.

```shell
node explorations/code-structure/test_typescript_declaration_oracle.mjs "$TYPESCRIPT_PACKAGE_DIR"
```

The comparison preserves each frontend’s diagnostics and exits nonzero if either
reference cannot supply the same top-level declaration facts on every original file.
Both frontends report written names, ranges and overload grouping.
Their language boundaries can differ, such as TypeScript accepting JSX in a `.js` file.
Investigate those cases against the registered dialect and independent labels.
The cross-check qualifies only the declared oracle projection.
Scanner coverage, template spans, nested declarations and module targets still have
separate checks.

To establish the native module-occurrence denominator on the same archives, run the Oxc
import oracle. It keeps the original quoted span and decoded specifier, and separates
static imports, export-from statements, and string-literal dynamic imports.
It does not load any modules.

```shell
oracle=explorations/code-structure/collect_js_ts_import_oracle.mjs
node "$oracle" "$OXC_PACKAGE_DIR" "$qa/metabrowser-js" javascript \
  "$qa/results/metabrowser-js-import-oracle.json"
node "$oracle" "$OXC_PACKAGE_DIR" "$qa/tbd-ts" typescript \
  "$qa/results/tbd-ts-import-oracle.json"
```

Record these facts as native expectations.
Grade import recall and target resolution when a corresponding FDU producer emits those
facets.

#### JavaScript Module Arrow Bindings

The private arrow, class-expression and function-expression comparisons share whole-file
admission checks. Oxc checks the binding, reference, label, and property-name roles
before a file can contribute records.
The existing contextual checks also cover await and yield in formal parameters and class
static blocks. A nested function body gets its own context, and computed class keys use
the enclosing context.

The held-out suite checks plain script and module admission independently with Node
24.18.0. It compares extracted records with TypeScript and the pinned Oxc reference for
accepted inputs. JSX has separate syntax controls.
A refused file emits no occurrence rows.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  JAVASCRIPT_PROBE="$qa/native-target/release/javascript-probe" \
  node --test explorations/code-structure/test_javascript_module_arrow_semantic_admission.mjs
```

The import-binding controls distinguish local import names from the exported spelling.
They check module declarations and block `var` declarations that bind in the module.
Block lexical bindings and declarations inside functions and classes have separate
scopes.

The separate named-entity and parser timing commands keep their existing workloads.
Measure the added semantic admission pass explicitly when comparing optional extraction
costs.

Compare the full arrow census as well as the admitted records.
An admitted arrow immediately initializes one identifier in a variable statement in the
source file’s statement list.
A named export wrapper keeps that statement eligible.
Parentheses around the initializer keep it outside the projection.
Parentheses within the arrow body remain in the reported body range.

| Original cohort | Files | Written arrows | Direct identifier bindings | Admitted module bindings |
| --- | ---: | ---: | ---: | ---: |
| Metabrowser | 538 | 16,370 | 1,689 | 318 |
| ESLint | 392 | 1,010 | 1 | 0 |
| Preact JSX tests | 12 | 315 | 35 | 0 |
| Preact JSX demo | 1 | 5 | 1 | 1 |
| Node | 3 | 51 | 4 | 1 |

Replay with the pinned TypeScript and Oxc packages, the compiled native probe and the
exact staged cohort root.
The driver checks the pinned source manifest.

```shell
node explorations/code-structure/compare_javascript_module_arrows.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$qa/native-target/release/javascript-probe" \
  metabrowser "$qa/metabrowser-js" "$qa/results/metabrowser-module-arrows.json"
```

Use the corresponding `eslint`, `preact`, `preact-demo` and `node` cohort names for the
other roots. The Preact browser tests have 35 identifier-bound arrows inside callbacks
and zero admitted module bindings.
The separately pinned Preact demo contributes the module-level `HookView` arrow whose
body contains JSX inside a nested callback.
[Preact JSX original](https://github.com/preactjs/preact/blob/05d9e9bfbf89fd0e9d2121f7b8eb92982fcc1295/demo/mobx.jsx)

#### JavaScript Class Expressions

This comparison checks each written class expression in source order.
The row carries the expression’s original byte range, the optional internal identifier,
any immediate identifier binding from `var`, `let`, or `const`, and the nearest
enclosing named function or class declaration when present.
A binding does not supply the class’s internal name.
Parenthesized initializers, destructuring and later assignments stay outside the direct
binding projection.

Use the same TypeScript and Oxc package pins as the arrow comparison.
The four pinned cohorts include zero-expression files and total 945 originals.
The independent parsers agree on 453 expressions, including 41 internal names, 350
direct bindings, and 48 enclosing declaration anchors.
Use the native probe to qualify the candidate on those same bytes.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_javascript_class_expressions.mjs
node explorations/code-structure/compare_javascript_class_expressions.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$javascript_probe" \
  eslint "$qa/eslint/lib" "$qa/results/javascript-eslint-class-expressions.json"
```

The full workflow checks Metabrowser, ESLint, Preact, and the pinned Node fixture
separately. Require `status: exact` on each native receipt.
The reference-only command accepts `-` as the probe and reports `reference_exact`.

#### JavaScript Class Expression Members

The member projection uses the same four pinned ordinary JavaScript and JSX cohorts.
Match every immediate authored member against TypeScript 5.9.3 and Oxc 0.95.0, including
the expression owner, written key and original half-open byte spans.
The native Oxc 0.159 candidate keeps the surrounding class expression, including
anonymous carriers and all zero-expression files.
Static block spans sit alongside member records because a block has no written property
key.

| Corpus | Original files | Expressions | Written members | Static blocks |
| --- | ---: | ---: | ---: | ---: |
| Metabrowser | 538 | 438 | 2,904 | 559 |
| ESLint | 392 | 12 | 50 | 0 |
| Preact JSX | 12 | 2 | 6 | 0 |
| Node | 3 | 1 | 1 | 0 |

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR"   JAVASCRIPT_PROBE="$javascript_probe"   node --test explorations/code-structure/test_javascript_class_expression_members.mjs
node explorations/code-structure/compare_javascript_class_expression_members.mjs   "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$javascript_probe"   eslint "$qa/eslint/lib" "$qa/results/javascript-eslint-class-expression-members.json"
```

Require `status: exact` with the actual native probe on each source corpus.
Preserve diagnostics, original hashes, all 837 zero-expression files, 14 carriers with
no counted members, and the static block spans.
A malformed source must not emit a prefix of a class.
This replay qualifies authored JS and JSX membership.
Public graph materialization and TSX have their own acceptance work.

#### JavaScript Class Expression Method Async

The `--class-expression-async` probe mode adds the authored `async` boolean to every
ordinary method in the complete class-expression member projection.
Other member kinds retain their records without this facet.
The existing member mode keeps its output unchanged.

| Corpus | Original files | Ordinary methods | Async methods |
| --- | ---: | ---: | ---: |
| Metabrowser | 538 | 2,283 | 43 |
| ESLint | 392 | 38 | 0 |
| Preact JSX | 12 | 4 | 0 |
| Node | 3 | 0 | 0 |

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  JAVASCRIPT_PROBE="$javascript_probe" FDU_REQUIRE_NATIVE_CLASS_EXPRESSION_ASYNC=1 \
  node --test explorations/code-structure/test_javascript_class_expression_async.mjs
node explorations/code-structure/compare_javascript_class_expression_members.mjs --async \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$javascript_probe" \
  eslint "$qa/eslint/lib" "$qa/results/javascript-eslint-class-expression-async.json"
```

Replay all four pinned cohorts and require `status: exact`, including every zero-result
file and every false flag.
Compare complete ordered members, source keys, byte ranges, owners and counters against
both TypeScript 5.9.3 and Oxc 0.95.0. Retain the raw reports and executable identity.
Controls distinguish an authored modifier from `async()` names, fields with async
initializers, nested methods and evaluated computed keys.
Invalid suffixes and invalid `await` contexts must refuse the entire source, retaining
the native diagnostic.
Generator facts have no qualified positive original witnesses in this population; this
mode does not emit them.
TS/TSX, runtime behavior and public graph delivery have separate acceptance work.

#### Plain TypeScript Class Expression Members

The private `--typescript-class-expression-members` probe mode uses SWC Next 0.7.0 under
the existing `typescript-5.9.3-syntactic/1` admission profile.
Build the qualification probe with its existing `swc-next-benchmark` build feature.
The profile’s TypeScript 5.9.3 syntactic diagnostics remain normative; Oxc 0.95.0
provides an independent AST witness without its semantic diagnostic pass.
Any admission or ordered-record disagreement fails the strict comparison.

The pinned inventory is every immediate `.ts` original in TypeScript’s
`tests/cases/conformance/classes/classExpressions` directory at commit
`c63de15a992d37f0d6cec03ac7631872838602cb`. The 15 whole physical files contain 22
carriers and 19 immediate written members; 14 files have carriers and one has none.
The 391 tbd originals, two compiler files and one VSCode file add 394 zero-carrier
witnesses. `typescript-class-expression-corpus.json` pins all positive-cohort paths, Git
blobs, byte counts and SHA-256 hashes.
Upstream test directives are source comments, never file-splitting instructions.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  JAVASCRIPT_PROBE="$javascript_probe" FDU_REQUIRE_NATIVE_TYPESCRIPT_CLASS_EXPRESSIONS=1 \
  node --test explorations/code-structure/test_typescript_class_expression_members.mjs
node explorations/code-structure/compare_typescript_class_expression_members.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$javascript_probe" \
  typescript-class-expressions "$qa/typescript-class-expressions" \
  "$qa/results/typescript-class-expression-members.json"
```

Require all 409 originals, including empty carriers and zero-result files.
Compare every original UTF-8 key range, kind, static/computed flag and immediate owner,
plus named and anonymous carrier ranges, internal names and counters.
Overload signatures remain separate written occurrences; constructor parameter
properties do not become additional body-member records.
Static blocks have separate spans, and an unsupported body member such as an index
signature retains its span and prevents a complete-member verdict.
No async or generator facet, type resolution, runtime behavior or public graph admission
is qualified here. Existing JavaScript modes retain their output.

A separate admission audit keeps every immediate `.ts` original from the parent
`tests/cases/conformance/classes` directory at the same commit.
`typescript-class-root-audit.json` pins the complete 16-file Git tree membership,
original identities and per-frontend outcomes.
Fourteen originals match exactly, with 10 carriers and 9 members; seven of those files
have no carriers. `nestedClassDeclaration.ts` is jointly refused.
`awaitAndYieldInProperty.ts` is accepted by the normative compiler, which retains one
carrier and four computed fields.
Native now matches those records; Oxc still refuses the source.
The audit receipt retains all three frontend observations, including the compiler’s
complete records for that disagreement.
Its compiler totals are 11 carriers and 13 members across 15 admitted originals.

```shell
node explorations/code-structure/audit_typescript_class_expression_members.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$javascript_probe" \
  "$qa/typescript-class-root" "$qa/results/typescript-class-root-admission-audit.json"
node explorations/code-structure/test_typescript_class_expression_admission_audit.mjs \
  "$qa/results/typescript-class-root-admission-audit.json"
```

The dialect workflow replays this audit separately from the strict 409-file gate.
`audit_matched` means the pinned exact, refusal and disagreement outcomes were
reproduced; it is not an exact qualification.
Each original pins all three ordered projections or diagnostic observations.
The audit checks both file identity and normalized observation digests.
Oxc codeframe rendering may vary while its diagnostic messages and byte labels must
match. Missing refusal evidence and matching record omissions across all frontends fail
the audit.

Escaped generator keys such as `*\u0063onstructor()` remain ordinary methods under the
compiler profile, with their original key bytes and nested class ownership.
Oxc’s refusal of these controls remains visible independently of native/compiler record
agreement.

The mode accepts `.ts`, `.mts`, `.cts` and `.tsx`, including `.d.ts` names.
Reference extraction uses explicit `plain` and `tsx` selectors; the 409-file
three-parser gate remains plain TypeScript.

The separate `typescript-class-expression-admission-corpus.json` registry freezes all
622 physical originals from seven pinned cohorts: 391 tbd, six Radix TSX, two compiler
enum files, one VSCode computed-member file, 15 class-expression files, 16 class-root
files and 191 JSX-directory TSX files.
The last population is every immediate `.tsx` original in the pinned upstream Git tree,
including invalid syntax and zero-record files.
CI verifies that tree membership before staging bytes and checks every original’s path,
Git blob, size and SHA-256 hash.
No directives are interpreted and no physical source is split into virtual files.

The strict compiler-admission gate compares native with normative TypeScript 5.9.3
syntactic diagnostics and complete ordered records.
Across all 622 originals, it requires 606 exact projections and 16 matching whole-file
refusals, with 34 carriers and 33 members.
The 191 TSX originals require 176 projections (175 zero-carrier files and one carrier
with one member) and 15 refusals.
The class-root subset now contributes 15 exact projections, with 11 carriers and 13
members, and one matching refusal.
These counts describe compiler/native agreement; the existing three-parser class-root
audit still reports 14 exact files, one refusal and one Oxc admission disagreement.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  JAVASCRIPT_PROBE="$javascript_probe" \
  node --test explorations/code-structure/test_typescript_class_expression_tsx.mjs \
    explorations/code-structure/test_typescript_empty_declaration_parameters.mjs \
    explorations/code-structure/test_typescript_tsx_generic_arrow_admission.mjs \
    explorations/code-structure/test_typescript_contextual_computed_keys.mjs
node explorations/code-structure/compare_typescript_class_expression_admission.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$javascript_probe" \
  typescript-jsx-conformance "$qa/typescript-jsx-conformance" \
  "$qa/results/typescript-jsx-compiler-admission.json"
node explorations/code-structure/test_typescript_class_expression_compiler_audit.mjs \
  "$qa/results/typescript-jsx-compiler-admission.json"
```

Replay each registered cohort using its registry name and staged source root.
The native workflow runs tbd through `compare-corpora.sh` and the remaining six through
`compare-dialect-corpora.mjs`. The compiler gate and independent Oxc audit have separate
verdicts. Each original pins compiler/native observations and a separate normalized Oxc
digest; only Oxc codeframe presentation is omitted.
A changed Oxc observation fails the audit even when compiler/native agreement survives.
`tsxTypeArgumentResolution.tsx` is compiler/native-admitted and Oxc-refused; TypeScript
diagnostic 1099 for empty JSX type arguments is semantic.
`unicodeEscapesInJsxtags.tsx` has a matching compiler/native syntax refusal while the
Oxc JavaScript binding throws during lazy AST serialization.
That operational failure remains `frontend_error`, never a syntax-refusal vote.
`jsxParsingError1.tsx` is admitted by both TypeScript and the Oxc JavaScript reference;
the retained native Oxc scout refusal is a separate frontend observation.

Admission exceptions require the exact pinned SWC diagnostic and its surviving AST
witness. Raw JSX text containing `>` or `}` is rejected; entities, string attributes,
comments and expression containers are tested separately.
Controls cover empty type arguments in JSX and in references, type queries, imports,
calls, constructors, instantiations, heritage and generic constraints.
`test_typescript_class_expression_tsx.mjs` compares complete class records under the
pinned compiler and native probe.
It includes nested closing tokens, adjacent equals signs, TSX comment boundaries and
unrelated syntax errors after a valid witness.
The native entity tests also check that ordinary SWC parsing retains its strict refusal
and that the explicit compiler profile preserves full entity records.
Empty declaration type parameters have a distinct diagnostic (`fdu-7t7x`). The focused
test compares complete entity and class-member records for retained empty declaration
lists. It covers a closing token shared with an alias equals sign, TSX comment
boundaries, and refusal of empty generic arrows.

An empty declaration must not make an unrelated invalid construct admissible.

The numeric string controls exercise ordinary strings, quoted property keys, directives,
imports and exports, type literals, and strings inside JSX and template expressions.
Under the pinned compiler profile, a standalone zero escape remains valid.
An escaped backslash also preserves the following written digits.
Other numeric escape spellings refuse the entire source.
Keep raw JSX attributes, template quasis, regex bodies and comments as separate
controls, along with the unchanged strict SWC route.
The 1,950-case context replay includes 435 repaired false admissions and leaves the 622
registered TypeScript originals and separate 409-source strict comparison unchanged.

The held-out empty JSX attribute qualification ran both native compiler projections on
314 sources. Expect 254 typed admissions, including 162 repaired refusals, 44 matching
typed syntax refusals, and 16 ordinary JavaScript controls that retain their
unsupported-profile result.
Compare full ordered entity and member records, including written byte positions, and
require identical raw SWC and Oxc observations across the matrix.
Keep empty child expressions, nonempty attributes, comment-only attributes, and
unrelated syntax errors in the controls.
TypeScript 5.9.3 emits diagnostic 17000 during semantic checking.
The isolated syntax query used for these controls admits the empty attributes.

The same comparison exercises generator methods whose written key is `constructor`.
Check the native member kind, raw key bytes and lexical owner together with complete
entity extraction through the method body.
Bare, escaped and quoted keys are distinct spellings.
An async generator keeps the original method and its nested records.
Verify that unrelated malformed syntax still withholds the entire projection and that
the strict SWC probe reports its original constructor diagnostics.

The held-out matrix recovers 120 of 406 sources in both compiler-profile projections.
Compare the written escape spellings separately from decoded key names.
The constructor-key matrix checks 84 legacy octal refusals and 154 valid controls in
both compiler projections, including declaration signatures, identity, hexadecimal and
Unicode escapes, line continuations, and a doubled backslash.
Other keys retain their separate lexer qualification.
Keep ambient bodies and the remaining accessor and private-name disagreements in the
inventory while qualifying them separately.
The composition fixtures place TSX single-parameter arrows and TypeScript computed class
keys after an otherwise eligible empty list.
A comma inside a comment does not resolve TSX ambiguity.
Real commas, constraints, defaults and ordinary TS arrows have independent accepted
controls. For computed keys, compare the explicit compiler profile in scripts, modules,
declaration files and export expressions.
The compiler’s declaration-file basename rule applies only in this profile, including
bare `.d.ts`, `.d.mts` and `.d.cts`. Preserve byte ranges, valid async and
ordinary-function neighbors, and refusal of each complete invalid file in both native
projections.

Missing, duplicated or substituted originals, record changes shared by both agreeing
frontends, missing refusal diagnostics, timeouts and malformed native output cannot
qualify. The finite TSX population is the scope of fdu-1f90; it does not establish
universal syntax admission or a public graph capability.

#### JavaScript Function Expressions

This projection records every explicitly written function expression, including
anonymous callbacks and named function expressions.
Keep the expression, body, and `function` keyword byte ranges, the authored `async` and
generator flags, and any written internal name.
A direct identifier binding requires the expression to be the immediate initializer in a
`var`, `let`, or `const` declaration.
The owner is the nearest enclosing named function or class declaration.

The two independent parsers match 10,806 expressions across 945 original Metabrowser,
ESLint, Preact, and Node files.
The 832 zero-occurrence files remain part of the denominator.
The references separately count 8,862 method functions and 17,746 arrows.
An authored expression nested inside a method body still counts.
The originals include 30 async expressions and five generators.
The tests supply positive async-generator and JSX child witnesses.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_javascript_function_expressions.mjs
node explorations/code-structure/compare_javascript_function_expressions.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$javascript_probe" \
  eslint "$qa/eslint/lib" "$qa/results/javascript-eslint-function-expressions.json"
```

Use `-` for the probe to check reference agreement alone.
Native qualification requires `status: exact` with the same original bytes and complete
occurrence records.

#### JavaScript ESM Declaration Targets

A relative import path identifies a file.
A declaration link also identifies the exact name that file exports and the byte range
of the declaration behind it.
This comparison joins the qualified path by the original module-literal span, then
compares the imported name, local name, and target declaration using half-open UTF-8
byte ranges.
Default import syntax supplies the exported name `default` without a written
imported name token.

TypeScript and Oxc independently project named top-level function, class, and variable
identifiers, including same-file aliases in an export list.
A binding with multiple authored module declarations has an explicit outcome, since
there is no unique declaration range to link.
A default expression and an anonymous default declaration receive their own outcomes.
Namespace and empty imports, remote re-exports, star forwarding, and unavailable exports
also have explicit outcomes.
The check accounts for literal dynamic import occurrences separately.

The comparator regenerates both complete upstream receipts from the pinned source and
checks the original file hashes again before joining a declaration.
Node checks ESM syntax without linking or evaluating the source.
The hosted job reuses all 538 Metabrowser files and both yocto-queue files from the
relative-path check.
The yocto-queue default import supplies an original named class declaration witness.
[Node module syntax check](https://nodejs.org/download/release/v24.18.0/docs/api/vm.html#class-vmsourcetextmodule)

Metabrowser contributes 1,594 named links, with 557 function and 1,037 variable
declarations.
The original files also exercise 461 imports without bindings, 140 bindings
with absolute or URL paths, and one same-file export of an imported binding.
The held-out controls cover namespace and star cases, anchor spelling, and refusal of
forged inputs for both upstream receipts.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --experimental-vm-modules --experimental-import-meta-resolve \
    --test explorations/code-structure/test_compare_javascript_esm_declaration_targets.mjs
node --experimental-import-meta-resolve \
  explorations/code-structure/compare_javascript_esm_relative_targets.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$qa/metabrowser-js" \
  8f17fc6ca1b6897258b773af1e62f93307732e3f84f9d7500a6b7f8bd3aa4f41 \
  "$qa/results/metabrowser-js-import-oracle.json" "$qa/results/metabrowser-js-esm-paths.json"
node --experimental-vm-modules --experimental-import-meta-resolve \
  explorations/code-structure/compare_javascript_esm_declaration_targets.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$qa/metabrowser-js" \
  8f17fc6ca1b6897258b773af1e62f93307732e3f84f9d7500a6b7f8bd3aa4f41 \
  "$qa/results/metabrowser-js-import-oracle.json" "$qa/results/metabrowser-js-esm-paths.json" \
  "$qa/results/metabrowser-js-esm-declaration-targets.json"
```

#### TypeScript Interface Members

The interface and enum references qualify the entire file before emitting members.
Their held-out controls check decorator and declaration order, quoted external modules
within ambient scope, and the parser’s await context for resource declarations.
Oxc 0.159 rejects `declare export` within one statement.
A real statement separator can leave an ordinary `declare` expression followed by a
separate export. The references also match Oxc’s statement restrictions at an ambient
file root and within named ambient namespaces.
Leading string directives are permitted.
Direct statements in quoted external modules and global augmentations use their own
scope. These comparisons qualify the native syntax projection.
The TypeScript compiler’s whole-project diagnostics are a separate workload.
A refused file emits no member records.

An internal namespace rejects module imports, module re-exports, export assignments and
global namespace exports.
Local aliases and named exports remain valid.
The filename `.d.ts` alone uses ordinary source initialization rules in the native
parser. A file such as `package.d.ts` enters ambient context, as does an explicit
`declare` form where the parser permits it.

Type-only import aliases require an external module reference.
In an already ambient namespace or module, a redundant direct `declare` is refused.
The native parser handles export and decorator forms through their own declaration
rules.

The focused tests put valid member declarations after syntax controls in the same file.
An invalid declaration elsewhere in the file must prevent the member records from being
published. Controls cover ambient variable and class field initializers, bodyless
overloads versus implementations, generators, abstract members, field definite
assignment, static `prototype`, and trailing commas after rest parameters.
They also include accepted counterparts such as unannotated ambient `const`
initializers, auto-accessor initializers, and ordinary generators with bodies.
Class-member controls distinguish an access modifier from a private identifier and check
whether a declaration admits `declare`. A constructor can have a parameter property
followed by a separate rest argument.
The rest argument itself cannot be a parameter property.
The suite also exercises constructor modifiers, accessor parameter counts, rest defaults
and optionality, and variable definite assignments.
Class and object accessor controls include an explicit `this` parameter.
Type-signature accessors have a separate rule.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
JAVASCRIPT_PROBE="$qa/native-target/release/javascript-probe" \
  node --test explorations/code-structure/test_compare_typescript_interface_members.mjs \
    explorations/code-structure/test_compare_typescript_enum_members.mjs
```

Run the comparator on the pinned tbd, Radix TSX and TypeScript compiler originals with
the compiled probe. It matches complete authored signature records and retains the
expected occurrence count even when the candidate refuses or drops a record.

| Original cohort | Files | Properties | Methods | Call signatures | Construct signatures | Index signatures | Total members |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| tbd | 391 | 1,943 | 60 | 0 | 0 | 2 | 2,005 |
| Radix TSX | 6 | 52 | 2 | 0 | 0 | 0 | 54 |
| TypeScript compiler | 2 | 1,831 | 1,139 | 4 | 0 | 3 | 2,977 |
| TypeScript 5.9.3 ES5 declaration library | 1 | 230 | 487 | 22 | 70 | 18 | 827 |

The hosted driver checks the full ES5 declaration library from the installed TypeScript
5.9.3 package as a separate byte-pinned original.

```shell
node explorations/code-structure/compare_typescript_interface_members.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$qa/tbd-ts" \
  4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6 \
  "$qa/results/tbd-typescript-interface-members.json" \
  --native-probe "$qa/native-target/release/javascript-probe"
```

The interface identifier and member ordinal distinguish overloads and separately written
interfaces with the same name.
Preserve the original half-open byte ranges and the optional and readonly flags.
Direct accessors are explicitly unsupported.
Controls check construct signatures, malformed index parameters and modifiers, and
changes to the record order, owner and ranges.

#### TypeScript Parser Admission Differences

Use the reduced syntax controls to compare the pinned TypeScript, older npm Oxc, and
native Oxc parser outcomes directly.
The fixture includes both directions of refusal and examples that parse with only a
separate checker diagnostic.

```shell
node explorations/code-structure/compare_typescript_syntax_admission.mjs \
  --typescript-dir "$TYPESCRIPT_PACKAGE_DIR" --legacy-oxc-dir "$OXC_PACKAGE_DIR" \
  --native-probe "$qa/native-target/release/javascript-probe"
```

Add `--aligned-oxc-dir` with the separately audited npm Oxc 0.159.0 package directory to
evaluate version alignment.
The report preserves that arm as unmeasured when the package is absent.
Recheck whole-file members before changing the production qualification scope.

Pass `--compare-swc-next` to include the independent SWC Next result from a probe built
with the `swc-next-benchmark` build feature.
Compare each parser’s raw admission and diagnostics before selecting a graph backend.
For a combined report, pass both options.
CI retains it as `typescript-parser-admission-aligned-oxc.json`.

The [native replay from PR #405](https://github.com/jlevy/fdu/actions/runs/47470474075)
covers 20 deliberate agreement and disagreement cases.
TypeScript 5.9.3 defines the proposed syntax profile.

| Parser | Cases agreeing with the compiler |
| --- | ---: |
| SWC Next 0.7.0 | 19 of 20 |
| Native Oxc 0.159.0 | 10 of 20 |
| npm Oxc 0.159.0 | 10 of 20 |
| npm Oxc 0.95.0 | 5 of 20 |

The two Oxc 0.159.0 bindings agree on all 20. Both admit definite-assignment markers in
two loop bindings and reserved names in four class index parameters that the compiler
and SWC reject. Both refuse decorated rest parameters in three free functions that the
compiler and SWC admit under syntactic diagnostics.
A bare escaped constructor name is the remaining case where SWC admits a file the
compiler rejects.

These fixtures target parser differences.
Pass `--fixture-set contexts` with both optional parsers to replay the 365-case grid in
`typescript-parser-admission-contexts.json`. The grid crosses loop and standalone
bindings, escaped and ordinary constructor names, and index parameter names in classes,
class expressions, interfaces and type literals with five TypeScript filename forms.
The report preserves every source, diagnostic and parser decision.
Its counts record extra admissions, extra refusals and unmeasured cases against the
compiler for each family.
A syntactic refusal must emit zero accepted records.

The expanded comparison registers 170 neighboring syntax cases and all 102 declaration
files in the TypeScript 5.9.3 package.
The candidate preserves a separate receipt for each input, including the parser outcome
and all ordered authored entities.
After qualifying diagnostic spans against the recovered syntax tree, the SWC Next 0.7.0
candidate matches 124 accepted neighbors and 45 refusals.
It matches all 4,741 entities in the declaration package, including all 25 accepted
zero-entity files.

The remaining neighbor is `index/await-in-async-function/declaration-bom`. TypeScript
accepts the declaration file under the isolated syntactic profile and retains the
ambient function body.
SWC discards that body while parsing.
Suppressing its diagnostic would still omit nested declarations.
The unresolved case remains a refusal in the candidate receipt until a frontend
preserves its complete facts.

To qualify the proposed profile, replay the original TypeScript and TSX files, the
declaration library and the extension fixtures for `.ts`, `.tsx`, `.mts`, `.cts` and
declaration files. Retain each original file and its admission even when it produces no
records. A passing fixture for an admitted file compares complete projected records with
byte ranges, owners and edges.
A passing refusal preserves the diagnostic and produces zero records.
Keep the syntax, checker and projection outcomes in their own fields.

Use the compiler-profile corpus driver to compare the complete ordered interface and
enum records from the original bytes with their native candidate.
The hosted workflow uses the pinned tbd sources, Radix TSX, TypeScript enum and alias
witnesses, a VSCode fixture and the TypeScript ES5 declaration library.
It publishes each cohort’s report, retaining accepted zero-member files, refusals,
unsupported facets and the first exact record mismatch.

```shell
node explorations/code-structure/compare_typescript_compiler_profile_corpus.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$javascript_probe" "$cohort" \
  "$source_manifest_sha256" "$qa/results/compiler-profile-corpus.json"
```

A malformed or unavailable native probe fails the comparison.
Exploratory results retain genuine syntax and member differences.
Pass `--require-exact` when the cohort is expected to qualify without missing facets.

#### TypeScript Enum Members

The comparison follows every written enum member in original source order and identifies
its owning enum declaration by identifier start and member ordinal.
Member ranges leave out commas.
Keys keep their original byte ranges and text, including quotes or backticks and
excluding computed-key brackets.
An initializer carries its written range, including any parentheses.

The pinned TypeScript compiler cohort contains 1,483 members and 1,012 initializer
ranges. The unchanged tbd and Radix cohorts supply 397 zero-member files.
Identifiers are the only positive key kind in those originals.
Held-out fixtures check plain and computed strings and computed templates, nested and
duplicate declarations, modifier admission, and invalid keys.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  JAVASCRIPT_PROBE="$javascript_probe" FDU_REQUIRE_NATIVE_ENUM_MEMBERS=1 \
  node --test explorations/code-structure/test_compare_typescript_enum_members.mjs
```

The native frontend workflow compares the complete original records and checks the
source manifests even for the zero cohorts.
This probe keeps written initializers available for a separate comparison of enum values
and references.

#### TypeScript Heritage References

The TypeScript compiler and Oxc compare each written `extends` and `implements`
reference on a named class declaration or interface.
Records carry the declaring identifier’s byte anchor, the relationship kind, the
authored reference shape and range, and the ranges of its top-level type arguments.
The comparison includes nested declaration owners.
An anonymous class or class expression contributes an exclusion count for its
references. An expression in an admitted `extends` clause is preserved as written.
Resolving it to a declaration requires separate binding evidence.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_compare_typescript_heritage.mjs
node explorations/code-structure/compare_typescript_heritage.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$qa/tbd-ts" \
  4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6 \
  "$qa/results/tbd-typescript-heritage.json"
```

Hosted checks cover 693 references in 400 original files from tbd, Radix, TypeScript,
and VS Code. The total is 106 class extensions, three implementations, and 584 interface
extensions, with 27 type arguments across 19 references.
Every original reference in these inventories uses an identifier.
The held-out TSX and refusal cases exercise qualified names, expressions, Unicode
ranges, anonymous or expression carriers, and malformed clauses.

#### TypeScript Type-Alias References

TypeScript and Oxc compare every written type reference in a named alias’s right-hand
side, including aliases inside functions and namespaces.
The alias identifier’s first byte identifies the owner, so two declarations with the
same name retain separate occurrences.
Each occurrence records its half-open UTF-8 byte range, written qualified name and
ordered identifier segments, and the full angle-bracket envelope and its top-level
argument spans when present.
These ranges preserve comments, escapes, and spacing where they occur in the written
name or argument envelope.

The right-hand side includes written references to local generic parameters.
Identifying the declaration bound to a reference requires a separate binding pass.
The projection starts after the alias’s `=`, so the alias’s own generic constraints and
defaults are outside its scope.
`typeof`, `import(...)`, and `typeof import(...)` are counted as separate carrier kinds.
Ordinary type references inside those carriers’ generic arguments still count.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_compare_typescript_alias_references.mjs
node explorations/code-structure/compare_typescript_alias_references.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$qa/tbd-ts" \
  4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6 \
  "$qa/results/tbd-typescript-alias-references.json"
```

The hosted job requires 1,618 references across 402 original files from tbd, Radix, and
TypeScript. The receipt includes 443 qualified names and 165 argument items in 146
generic uses. Three
[pinned compiler test files](../../../explorations/code-structure/native-frontends/typescript-alias-import-witness.json)
witness both import carrier kinds using their complete Git blob bytes.
The VS Code file has a separate `alias-reference-zero` receipt and must have zero
references under `--expect-zero`. The default replay requires a positive reference count
and exact agreement for every file in the pinned inventory.

#### TypeScript Alias Binding Evidence

A written reference identifies an occurrence; a graph edge also needs evidence for what
that occurrence names.
The alias binding oracle asks TypeScript 5.9.3’s public `TypeChecker` for the source
declarations behind every qualified-name segment.
Each file with references gets a separate `Program` with `noLib`, `noResolve`, and an
in-memory host that exposes only that file.
Other corpus files cannot contribute script globals, imports cannot load code, and no
source executes.

The input is the exact TypeScript/Oxc alias-reference receipt above.
The oracle checks the complete file inventory, original byte hashes, and every written
record before producing a binding receipt.
It retains all source anchors and adds an ordered `bindings` array alongside each
reference’s `name.parts`. Each item has the segment’s original UTF-8 `start`, `end`, and
`text`, plus an outcome:

| Outcome | Evidence recorded |
| --- | --- |
| `in_file_declaration` | All named original declaration sites returned for that symbol, including merged declarations and type parameters belonging to functions, mapped types, or conditional types |
| `alias_type_parameter` | A type parameter declared by a type alias, with that alias’s name anchor in `aliasOwner` |
| `source_import_binding` | The authored import binding and its written module or entity-name origin, import form, and type-only flag |
| `unavailable` | A reason such as `no_authored_symbol` or `qualified_import_target_out_of_scope` |

Declaration records contain a compiler syntax `kind`, declaration range, and written
`name` range and text, all within the same original file.
Named imports also retain the original imported name.
The final segment gives the whole reference’s outcome; preceding segments preserve the
path used to reach it.
For `React.Component`, an imported `React` remains a source import binding, and
`Component` is unavailable in this proof.
Following import aliases would require separate module and project evidence, so the
oracle keeps that boundary even for `import Alias = Namespace` written in the same file.
An unavailable compiler symbol also cannot prove that a name is absent from a real
project, whose libraries and other files are outside this host.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_typescript_alias_binding_oracle.mjs
node explorations/code-structure/collect_typescript_alias_binding_oracle.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$qa/tbd-ts" \
  4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6 \
  "$qa/results/tbd-typescript-alias-references.json" \
  "$qa/results/tbd-typescript-alias-bindings.json"
```

The registered cohorts retain all 1,618 references and the separate zero witness across
403 original files. Terminal outcomes are 1,471 in-file declaration observations, 39
alias type parameters, 14 source import bindings, and 94 unavailable results.
Of those unavailable results, 69 continue beyond an import and 25 have no authored
symbol in the isolated host.
All 2,061 name segments retain their own outcomes.
These compiler observations supply expectations for a binding-aware extractor.
TypeScript can return one symbol with both value and type declarations, and can return a
symbol even for semantically invalid duplicate aliases.
The receipt preserves the compiler’s declared sites without asserting a unique valid
graph endpoint. Semantic validity, public graph edges, and project or runtime target
resolution still need their own evidence.

#### TypeScript Alias Parameter Identities

The Oxc candidate resolves one part of the binding receipt independently: whether a
reference’s first written name segment names an alias’s own generic parameter.
It receives only Oxc and the original source bytes.
The comparator reads the compiler receipt afterward and checks every written occurrence
and root anchor, including the negative cases.
This prevents a matcher from reporting success by retaining only the known parameter
uses or copying the compiler’s declaration identities.

Each reference retains its written record and adds `rootBinding`:

| Field | Meaning |
| --- | --- |
| `start`, `end`, `text` | The first written name segment in original UTF-8 bytes |
| `outcome: alias_type_parameter` | This standalone name resolves to an alias-owned parameter under the qualified lexical rules |
| `declarations` | Every matching parameter declaration’s kind, complete range, name range and text, and `aliasOwner` name anchor |
| `outcome: other_binding` | The root is not an alias-owned parameter; this does not identify its actual target |
| `compilerBindings` on the reference | The full original compiler observations, kept separately from the candidate result |

Standalone type names look through the alias’s parameter scope.
Function, constructor, method and call-signature generics shadow that scope throughout
their constraints, defaults and uses.
A mapped key shadows throughout its mapped type, including its constraint.
An `infer` parameter shadows in its own constraint.
It also shadows the true branch of the nearest conditional whose `extends` operand
contains that declaration.
Inside an outer `extends`, nested conditional check, true and false operands remain part
of the outer inference scope; the nested `extends` operand has its own scope.
The name does not enter its owner’s false branch.
Qualified roots such as `T` in `T.Member` use namespace lookup, so they do not resolve
to the alias’s parameter `T`. Imports and mixed import/namespace symbols remain separate
compiler observations.
Expression scopes inside an alias RHS, such as a function body in a computed key, fail
with `unsupported_scope` rather than guessing across local declarations.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_compare_typescript_alias_parameters.mjs
node explorations/code-structure/compare_typescript_alias_parameters.mjs \
  "$OXC_PACKAGE_DIR" "$qa/tbd-ts" \
  4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6 \
  "$qa/results/tbd-typescript-alias-bindings.json" \
  "$qa/results/tbd-typescript-alias-parameters.json"
```

The gate requires all 1,618 roots across 403 original files, including the separate
zero-reference witness, with zero disagreements.
It qualifies 39 parameter uses: four in tbd, three in Radix, 31 in the compiler
originals, and one in the import-type witnesses.
The other 1,579 roots retain their compiler observations: 1,471 in-file declarations, 83
source import bindings and 25 unavailable roots.
Seven held-out control groups cover scope, constraints, nested inference, qualified
names, mixed imports, escaped names, duplicate parameters, byte anchors and tampering.
This is a parameter-identity proof; other binding targets and public graph edges still
need separate qualification.

#### TypeScript Direct Type Declaration Targets

A written type name needs a declaration identity before it can become a graph link.
Matching its spelling alone is insufficient: an import, a generic parameter, or a merged
declaration can use the same name.
This candidate proves a limited source-only lookup independently of the compiler.
It supports unqualified type references in direct source-level alias bodies and a unique
direct class, interface, type alias or enum declaration in that same file.
Forward declarations and self references are included.

The Oxc candidate builds its binding census, scope exclusions and target identities from
original bytes and Oxc syntax alone.
A separate TypeScript AST walk checks those structural facts independently, without a
type checker. Only then does the comparator require every eligible target to match the
retained compiler binding receipt.
Both missing links and wrong links fail; every excluded occurrence remains in the
original denominator with its compiler observations.

Each written reference adds `directTarget` and retains `compilerBindings` separately:

| Field | Meaning |
| --- | --- |
| `outcome: linked` | This eligible occurrence names the recorded same-source declaration |
| `target.kind` | `class`, `interface`, `type_alias` or `enum` |
| `target.start`, `target.end` | Complete original declaration range in UTF-8 bytes, including export modifiers and decorators |
| `target.name` | Original written name range and text, including any identifier escapes |
| `outcome: excluded`, `reason` | An explicit boundary of this proof, not a missing or invalid type claim |
| `sourceBindings`, `scopeProblems` on each file | Authored direct bindings and any source-wide scope exclusions |

Qualified names, aliases in nested scopes, alias parameters, and references inside
conditional, mapped or signature type scopes are excluded.
Expression scopes inside alias bodies are excluded as well.
Imports, duplicate declarations and all same-name source bindings stay separate,
including legal declaration merges and mixed import/local names.
Top-level control flow or blocks can introduce hoisted bindings; a file containing those
forms, a global augmentation, or a namespace export needs a broader scope proof.
Type-local exclusions are intentionally conservative, even where a particular occurrence
might be safe to link.
They do not narrow the independently tested alias-parameter candidate above.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_compare_typescript_direct_type_targets.mjs
node explorations/code-structure/compare_typescript_direct_type_targets.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$qa/tbd-ts" \
  4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6 \
  "$qa/results/tbd-typescript-alias-bindings.json" \
  "$qa/results/tbd-typescript-direct-type-targets.json"
```

The five pinned cohorts retain all 1,618 occurrences across 403 originals, including the
separate zero witness, with zero disagreements.
They qualify 1,057 target occurrences: 14 in tbd, 12 in Radix and 1,031 in the compiler
originals. These comprise 888 interface, 167 type-alias and two enum links.
Class targets have held-out controls but no positive occurrence in these corpora.
The remaining 561 occurrences retain their exclusion reasons and compiler evidence.
Seven held-out groups cover forward targets, modifiers, decorators, merges, mixed
imports, shadowing, local and augmented scopes, escaped names, byte anchors, syntax
refusal and deliberate receipt or candidate corruption.
This establishes identities within the isolated compiler host; project resolution,
semantic validity, excluded binding forms and production graph admission need further
qualification.

#### TypeScript Imported Type Declaration Targets

An import path identifies a source file, but a graph link also needs the declaration
exported under the requested name.
This comparison joins a simple reference in a direct alias body to its unique named
import and then to a unique, directly exported class, interface, type alias or enum.
It uses the already-qualified inventory-only Bundler lookup: case-sensitive relative
paths, extension substitution and directory indexes, without package or project
configuration. The result is evidence for that profile, not a claim about an arbitrary
project’s configured imports.

The Oxc candidate uses only original syntax, the captured path inventory and the
independent inventory resolver.
A separate TypeScript AST walk checks eligibility and asks the compiler’s path resolver
for the source file.
Finally, a public `Program` and `TypeChecker` resolve the reference through its import
alias and compare the actual declaration’s file, kind and original byte anchors.
The compiler host receives the complete pinned inventory, never files selected by the
candidate. It cannot read configuration, packages or source outside that inventory.

Every original reference remains in the receipt with its isolated `compilerBindings`.
The new `importedTarget` records:

| Field | Meaning |
| --- | --- |
| `outcome` | `linked` or `excluded` from this import-target projection |
| `reason` | The exclusion boundary, present for excluded rows |
| `binding` | The authored named-import declaration, local name, imported name, module literal and type-only flag, using the [binding receipt fields](#typescript-alias-binding-evidence) |
| `target.source` | The declaration’s path within the pinned inventory |
| `target.kind` | `class`, `interface`, `type_alias` or `enum` |
| `target.start`, `target.end`, `target.name` | Complete declaration and written name ranges in original UTF-8 bytes, plus the written name text |
| `compilerTarget` on a linked reference | The independently resolved compiler declaration, required to match the candidate exactly |

The source scope exclusions from the direct type-target proof still apply.
Default, namespace and import-equals bindings, qualified uses, package requests, missing
files and indirect exports do not become declaration links.
Merged declarations and duplicate export names are excluded.
A captured string-named module declaration that resolves to the target file excludes
that file from this proof, because augmentation can add declaration sites elsewhere.
An explicit direct export takes precedence over star exports.
The lookup stops at a declaration; it does not expand its type, follow re-exports or
assert that recursive aliases are semantically valid.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_compare_typescript_imported_type_targets.mjs
node explorations/code-structure/compare_typescript_imported_type_targets.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$qa/tbd-ts" \
  4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6 \
  "$qa/results/tbd-typescript-alias-bindings.json" \
  "$qa/results/tbd-typescript-imported-type-targets.json"
```

The five original cohorts retain all 1,618 references across 403 files, including the
separate zero witness, with zero disagreements.
There are 12 source-import uses within the qualified direct-alias scope.
Five tbd uses resolve to three interface and two type-alias declarations in other
captured files. Six package imports and one module absent from the compiler slice remain
excluded. The other references retain their existing scope boundaries; same-file targets
and alias parameters have their own proofs above.
Seven control groups cover all four target kinds, original anchors, import forms,
resolution precedence, source and target scopes, augmentations, cycles, deliberate
missing links, wrong compiler identities and corrupted receipts.
Production graph admission and real project configuration remain separate work.

#### CommonJS Written Calls

Use Node 24.18.0 and the pinned TypeScript 5.9.3 package.
The oracle compiles the function body with the CommonJS wrapper’s parameters before
collecting written call facts from the TypeScript AST. Compilation checks the source
without evaluating the body or loading its modules.

The proof compares calls whose callee is the identifier `require`, including an
optionally parenthesized identifier.
Records include the complete call and identifier byte ranges, argument count, optional
call flag, and the first argument’s shape.
For quoted strings they preserve the exact source text and decoded value.
Member calls such as `module.require(...)` and constructed calls are outside this
projection. A written call can refer to a shadowing parameter or a reassigned function.
Use separate binding and target evidence before admitting an import edge.

The hosted run exports `package.json` and `lib/` from ESLint commit
`e2772811a8595d161870835ff04822b25a2cdf45`, verifies the package’s CommonJS role, and
requires all 392 original files to match.
The denominator is 819 written calls, including 816 quoted arguments and three other
expressions. Controls exercise optional and spread calls, missing and extra arguments,
shadowed names, Unicode and malformed source.
Node validates strict mode before the comparison accepts legacy literal syntax.
The TypeScript oracle refuses some Node-admitted sources with Annex B HTML comments.
Those refusals fail a corpus comparison and supply no partial records.

The compiler binding oracle uses a virtual CommonJS wrapper and equates the symbol at
each original callee anchor with the wrapper parameter when they share an identity.
All 819 calls in the pinned ESLint inventory refer to that parameter in the compiler’s
binding table. Held-out cases exercise local shadowing and unavailable compiler evidence
inside `with`. Reassigning the parameter changes the possible value while its symbol
identity stays the same.
These records supply independent expectations for a binding-aware extractor.
Resolving module targets still requires separate evidence.

```shell
mkdir -p "$qa/eslint" "$qa/results"
git -C "$ESLINT_REPO" archive e2772811a8595d161870835ff04822b25a2cdf45 \
  package.json lib | tar -xf - -C "$qa/eslint"
jq -e '.type == "commonjs"' "$qa/eslint/package.json"
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" JAVASCRIPT_PROBE="$javascript_probe" \
  node --test explorations/code-structure/test_compare_javascript_commonjs_requires.mjs
node explorations/code-structure/compare_javascript_commonjs_requires.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$javascript_probe" "$qa/eslint/lib" \
  83a1f0efec9fd923f15de15990801540e3efbec782e968dcd446df737d1e5428 \
  "$qa/results/eslint-commonjs-requires.json"
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" \
  node --test explorations/code-structure/test_javascript_commonjs_binding_oracle.mjs
node explorations/code-structure/collect_javascript_commonjs_binding_oracle.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$qa/eslint/lib" \
  83a1f0efec9fd923f15de15990801540e3efbec782e968dcd446df737d1e5428 \
  "$qa/results/eslint-commonjs-bindings.json"
```

#### CommonJS Relative Source Targets

Run the path comparison on the same ESLint archive and both receipts above.
A request qualifies when the compiler binds the call’s identifier to the wrapper
parameter and the call has one quoted argument without optional call syntax.
The lookup tests what the default loader would resolve if called with that string.
Establishing the value of `require` at runtime is a separate analysis.

The inventory resolver checks the written file path first, then appends `.js`, `.json`,
and `.node` in that order.
Directory fallback checks the same suffixes on `index`. A final slash, `.` or `..`
requests a directory.
Percent escapes remain literal path spelling.
Node’s `createRequire(...).resolve` independently checks those outcomes in a mirror of
empty files so the comparison can test path discovery without loading code.
[Node CommonJS lookup rules](https://nodejs.org/download/release/v24.18.0/docs/api/modules.html#all-together)

The target pin covers all 398 regular files in `lib/`. The occurrence pin covers its 392
JavaScript sources. The hosted check accounts for all 819 written calls.
Before resolving a path, the comparison reruns the pinned TypeScript binding oracle on
the original bytes and requires every call and binding to agree with the joined
receipts. It compares 664 paths, with 633 suffix matches, 20 directory indexes, and 11
exact paths. The other calls account for 39 built-ins, 99 bare requests, 14 outside the
registered tree, and three expression arguments.
The held-out controls exercise missing files, path spelling, package configuration, and
a path that would leave and re-enter the mirror.
Package and `node_modules` lookup require their own evidence.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" \
  node --test explorations/code-structure/test_compare_javascript_commonjs_relative_targets.mjs
node explorations/code-structure/compare_javascript_commonjs_relative_targets.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$qa/eslint/lib" \
  83a1f0efec9fd923f15de15990801540e3efbec782e968dcd446df737d1e5428 \
  e67fe0306f93d0a713e7d19045574e944fecbcc15d14857ab4483fe4f4b856d0 \
  "$qa/results/eslint-commonjs-requires.json" "$qa/results/eslint-commonjs-bindings.json" \
  "$qa/results/eslint-commonjs-relative-targets.json"
```

#### CommonJS Export Assignments

Replay the same 392-file ESLint source inventory.
Node compiles each file in CommonJS wrapper grammar without running the body.
TypeScript and Oxc then independently compare writes rooted at the authored
`module.exports` and `exports` spellings.
[Node CommonJS wrapper](https://nodejs.org/download/release/v24.18.0/docs/api/modules.html#the-module-wrapper)

A direct simple assignment such as `module.exports = Handler` or `exports.run = run`
links the written right-hand identifier when the wrapper scope gives it one authored
top-level function, class, or variable declaration.
Competing direct declarations and wrapper-scoped `var` declarations in nested statements
yield `multiple_declarations` because there is no unique name range.
A property write on a function or variable preserves its lexical declaration anchor.

An ordinary function declaration in a sloppy block, labelled statement, or conditional
can also introduce an outer binding through Annex B. The replay retains written
assignments and marks same-name receivers or values `annex_b_binding_unqualified`. This
boundary includes potential lexical barriers whose full Annex B behavior the replay does
not model. Strict-mode blocks and declarations inside other functions or classes leave
the wrapper’s anchors eligible.
[ECMAScript Annex B block functions](https://tc39.es/ecma262/multipage/additional-ecmascript-features-for-web-browsers.html#sec-block-level-function-declarations-web-legacy-compatibility-semantics)

An object literal on the right preserves its first-level property, shorthand, method,
accessor, spread, and prototype-setter occurrences.
Identifier values may point to a local declaration.
Dynamic keys keep their written range, and repeated keys keep their separate
occurrences. The comparison records embedded assignments, compound writes, optional
receivers, and direct occurrences of wrapper rebinding separately.
The assignment span retains the written envelope.
The left range begins at the target inside any enclosing parentheses and preserves its
interior trivia. The receipt describes authored syntax and lexical anchors.
The runtime identity of the receiver and the module’s final exports require separate
analysis. Node initializes `exports` from `module.exports`, and later assignments can
change either reference independently.
[Node exports shortcut](https://nodejs.org/download/release/v24.18.0/docs/api/modules.html#exports-shortcut)

The original inventory has 386 whole-value assignments and eight named property writes.
One file has no assignment in this projection.
The 342 object literals expose 799 authored members.
The direct assignments supply 20 unique lexical anchors, and their object members supply
another 155. The originals contain no wrapper declarations or out-of-scope assignment
forms in this census.
Held-out cases cover those forms, shadowing, duplicate declarations, and malformed
inputs.
Node and Oxc accept Annex B HTML comment tokens in the controls, while TypeScript
refuses them.
Those inputs produce a visible disagreement and fail a whole-corpus gate if
present in its inventory.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_compare_javascript_commonjs_exports.mjs
node explorations/code-structure/compare_javascript_commonjs_exports.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" "$qa/eslint/lib" \
  83a1f0efec9fd923f15de15990801540e3efbec782e968dcd446df737d1e5428 \
  "$qa/results/eslint-commonjs-exports.json"
```

#### JavaScript and JSX Class Heritage

The comparison records every class `extends` expression, including nested declarations
and named and anonymous class expressions.
`owner` stores the declaration or expression scope, the opening brace’s byte offset, and
the owner’s name and range when present.
`reference` stores the expression shape and original byte range, plus a separate
identifier name and range for a simple base inside or outside parentheses.
Member accesses, calls, and other computed bases keep their expression range.
`extends null` has its own outcome.

TypeScript resolves identifier symbols inside an isolated source file.
Oxc independently indexes class declarations by their immediate source or block
statement list, including function bodies and class static blocks.
The two projections agree on a lexical target when both declarations share that list.
`target` records the outcome and, for an eligible link, the written declaration name and
range plus its order of `earlier`, `later`, or `self`. A later or self binding can be in
the temporal dead zone when evaluated.
An earlier binding can already have been reassigned.
An anchor therefore describes lexical binding identity.
Evaluation, class expression scopes, switch cases, ancestor scope traversal, and
imported targets have separate qualification boundaries.
[ECMAScript class definition evaluation](https://tc39.es/ecma262/multipage/ecmascript-language-functions-and-classes.html#sec-runtime-semantics-classdefinitionevaluation)

Run the held-out tests and the ESLint original-source gate with the pinned frontends.
The CommonJS replay compiles the wrapper syntax without running it.
The JSX replay runs the frontends in module grammar and keeps refused inputs in the
census.

```shell
TYPESCRIPT_DIR="$TYPESCRIPT_PACKAGE_DIR" OXC_DIR="$OXC_PACKAGE_DIR" \
  node --test explorations/code-structure/test_compare_javascript_class_extends.mjs
node explorations/code-structure/compare_javascript_class_extends.mjs \
  "$TYPESCRIPT_PACKAGE_DIR" "$OXC_PACKAGE_DIR" commonjs "$qa/eslint/lib" \
  83a1f0efec9fd923f15de15990801540e3efbec782e968dcd446df737d1e5428 \
  "$qa/results/eslint-class-extends.json"
```

The native frontend workflow pins the original population and outcome counts for each
cohort.

- ESLint `lib` contributes 392 files, 30 occurrences, and six same-file class anchors.
- The selected Node.js `v24.18.0` sources are `lib/internal/blob.js`,
  `lib/internal/errors.js`, and `lib/internal/url.js`. They contribute three files and
  15 occurrences with zero eligible class anchors.
- The Preact lifecycle JSX cohort contributes 12 files, 154 occurrences, and three
  same-block anchors. The workflow reuses the existing exact JSX inventory.

The per-file receipts include source hashes and the zero-occurrence files.
[Native frontend corpus workflow](../../../.github/workflows/native-frontend-corpus.yml)

### Lean Import Headers

Set `LEAN_BIN` to the absolute path to the official Lean 4.36.0 executable, with bundled
sources under the prefix reported by `--print-prefix`. The workflow verifies the Linux
release archive digest.
The driver verifies the installed Lean version and commit, then pins the source
inventory and bytes before comparing spans.
[Lean CI](../../../.github/workflows/lean-native.yml)

```shell
python3 -I -B explorations/code-structure/test_lean_native_oracle.py --check-fixtures
lean_status=0
python3 -I -B explorations/code-structure/test_lean_native_oracle.py \
  --lean "$LEAN_BIN" --corpus-work-dir "$qa/results/lean" \
  2>&1 | tee "$qa/results/lean.log" || lean_status=$?
printf 'Lean replay exit status %s\n' "$lean_status"
```

The first command checks fixture identities and comparator controls.
The second checks native syntax and the 508-file import corpus.
The result keeps the diagnostic stop offset and the first unverified byte.
An inline comment, for example, can stop the observer before it commits the import on
that line. A verified header says nothing about a body that depends on imported syntax.

If using CI evidence, open the **Lean native syntax** run for the exact tested commit
and download the `lean-header-corpus` artifact.
A different commit can reproduce an older baseline but cannot verify the landed change.

### Lean Declaration Bodies

The declaration corpus uses four original Init/Data modules with 48 direct definitions
and 42 direct theorems.
Lean syntax and the bundled `.ilean` metadata independently supply the authored name
ranges. The bounded FDU observer receives the same original bytes.
Its test replays two input schedules and compares ordinary code metrics with and without
the observer.

Use the test binary from the tested revision and the source directory reported by
`lean --print-prefix`. The native body report comes from the Lean workflow artifact or a
local
`test_lean_native_oracle.py --lean "$LEAN_BIN" --body-corpus-report "$native_report"`
run. The [Lean workflow](../../../.github/workflows/lean-native.yml) shows how to make
the FDU test binary available to this comparison.

```shell
python3 -I -B explorations/code-structure/compare_lean_body_observer.py \
  --source-root "$("$LEAN_BIN" --print-prefix)/src/lean" \
  --native-report "$native_report" --fdu-test "$scanner" \
  --fdu-commit "$scanner_commit" --output-dir "$evidence/lean-body"
```

Keep `lean-body-observer.json` with the raw replay log and the native body receipt.
Missing declarations and the first scanner stop are retained even when the legacy
observer emits no rows.
The initial replay stops at `module` in all four files and matches zero of 90 names.
Add `--require-exact` when evaluating a candidate for qualification.
It requires complete sources and ordered record equality and retains the comparison
report on failure. The run refuses to publish a comparison if the verified reference,
test executable or source bytes change during replay.

### Lean Native Declaration Candidate

Use the same verified Lean 4.36.0 distribution as the header and body checks.
The native candidate projects direct definitions and theorems from each parsed source
without serializing its full syntax tree.
It reuses Lean’s parser and keeps the written namespace and name separate from the
compiler’s own declaration identity.

```shell
python3 -I -B explorations/code-structure/test_lean_native_oracle.py \
  --lean "$LEAN_BIN" --body-corpus-report "$evidence/lean-native-declarations.json"
```

The strict comparison checks complete ordered records on four originals with 90 native
reference declarations.
The scope controls independently run the pinned elaborator on small checked fixtures to
verify namespace endings and source spellings.
The candidate itself parses each source with the fixed, trusted `Init` environment.
It does not elaborate the original files or load their imports.

The larger pinned `Init/Data` replay accepted 487 of 508 sources.
It matched all 21,545 emitted direct names, kinds and byte spans against `.ilean`
definition references.
These include 115 zero-record files.
The remaining 21 sources need additional parser context.
The declaration candidate uses Lean’s CRLF normalization for parsing and maps validated
positions back to the original file (`fdu-9ikl`). Names, namespace prefixes and byte
spans refer to the original bytes, including CRLF inside quoted identifiers.
The separate 40-source newline matrix matches 21 admissions and 19 refusals, with 47
exact complete records.
All 508 earlier LF outputs are unchanged.
The original-position index records only the carriage returns removed from CRLF. The
normalized offset already identifies the original byte on LF-only input.
For CRLF, add the number of removed bytes strictly before the offset.
This maps the boundary before a normalized newline to the start of the original CRLF
pair. The position controls compare 737 valid UTF-8 boundaries against the prior Lean
`FileMap` bridge and reject 338 invalid boundaries.
Measure the cost of this mapping separately from parsing using the same accepted source
and record population (`fdu-sgdx`). The comparison tracks 131 declarations inside
wrappers or mutual groups separately.
Use the [extraction reference](scanner-extraction-reference.md#lean-4) for compiler
identity, source scope and publication boundaries.

## 4. Decide What the Results Establish

Check the [acceptance evidence](../reports/report-2026-12-05-scanner-acceptance.md) for
the current reference pins and exact results.
Update the row for each capability after the replay and keep the original comparison
receipt.

For a qualification run, add `--require-exact` to the Python and JS/TS corpus commands,
or `--require-exact-headers` to the Lean corpus command.
The Rust corpus command already fails on an inexact file.
These checks write their per-file evidence before returning a failure.
Each covers the projection named in the command, so the release also checks the complete
registry of advertised facets against production output.
[Exactness delivery](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#exactness-delivery)

Record one row per language, dialect, and projection.
Include the number of files and bytes attempted, native acceptance and projection
availability, exact files with at least one fact, exact files with zero facts, native
fact count, matched, missing, and extra facts, and counts and byte offsets for scanner
stops.

| Observation | Decision |
| --- | --- |
| Native input, projected scope, or tool identity changed | Record a new baseline or rerun the old pins before attributing a delta to FDU. |
| A checked fixture changes, an emitted source span is false, or metric and chunk schedules disagree | Investigate and record a minimal reproduction. Keep the changed projection unqualified until its evidence is repaired. |
| A file ends with a trusted prefix or an explicit unsupported construct | Keep it partial. Include native facts after the stop as missing in the full corpus total. A matching prefix can still prove its retained facts. |
| A previously verified fact disappears or first stops move earlier | Record which files and spans lost coverage. Check whether the change corrects an old false claim or introduced a regression. |
| The same named facet gains exact matches with its denominator intact | Record the improvement and the remaining exclusions. Apply the plan’s exact qualification requirements before release. |

Inspect the first changed file and the first differing original byte range before
reviewing totals. Keep counts for comparator failures, native rejections, and native
acceptance with an unavailable projection separate.
Include tool commands, versions, source and scanner commits, options, digests, and links
to per-file evidence in the QA record.
For each unresolved discrepancy, retain a pinned path and byte range and link its
tracking issue.
[Accuracy and corpus criteria](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#tier-3-external-corpora)

For a Python discrepancy, substitute the corpus and path from the summary to print the
saved native declarations, both stop information and the exact differences.

```shell
jq --arg path src/metabrowser/activity.py '
  .files[] | select(.path == $path)
  | {path, git_blob, bytes, native_error, native_declarations,
     observer, observer_alternate, decl_comparison}
' "$qa/results/python-metabrowser.json"
```

A brief QA record can use this form.

```text
Scanner commit / observer binary digest:
Baseline commit / comparison record:
Native tool versions and analyzer options:
Corpus commit, inventory digest, files and bytes:
Projection:
Native accepted / rejected / projection unavailable:
Whole-file exact (with facts / without facts):
Native facts / matched / missing / extra:
First changed stop or span (path and byte range):
Split/window and EmptySink results:
Artifacts, repro commands, and tracking issues:
Speed evidence, if run:
```

## 5. Check a Graph Export

Run the graph checks when the tested checkout exposes a writer for the requested
projection. Record the exact export request and its matching report from one prepared
capture. Graph coverage and export validity answer different questions.
A stream can finish and validate while most source files remain partial.
Use the installed softschema 0.9.1 CLI for the structural flags below.
Two independently prepared requests do not establish a shared capture.

```shell
make test-graph-export
graph_schema=docs/project/specs/active/schemas/graph-export.schema.json
tool_dir=explorations/code-structure
softschema validate --schema "$graph_schema" --contract fdu:GraphExport/v1 \
  --profile pure-yaml --status permissive --require structural "$GRAPH_JSON"
python3 -I -B "$tool_dir/graph_verify.py" json "$GRAPH_JSON"
python3 -I -B "$tool_dir/graph_verify.py" jsonl "$GRAPH_JSONL"
python3 -I -B "$tool_dir/graph_schema.py" record > "$qa/graph-record.schema.json"
UV_PROJECT_ENVIRONMENT="$qa/schema-tools" uv run --project explorations/benchmarks \
  --frozen --only-group dev python -I -B - "$qa/graph-record.schema.json" "$GRAPH_JSONL" <<'PYCODE'
import json
import sys
from pathlib import Path
from jsonschema.validators import validator_for

schema = json.loads(Path(sys.argv[1]).read_bytes())
validator = validator_for(schema)(schema)
with Path(sys.argv[2]).open(encoding="utf-8") as stream:
    for number, line in enumerate(stream, start=1):
        error = next(validator.iter_errors(json.loads(line)), None)
        if error is not None:
            raise SystemExit(f"record {number}: {error.message}")
PYCODE
```

The stream verifier checks references, parent chains, producer keys and the terminal
summary through EOF. The last command validates each line against `fdu:GraphRecord/v1`
with the locked schema engine.
Retain a short witness for JSON and JSON Lines equivalence on the same capture before
testing a large export.
[Draft graph schema and coverage contract](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#bulk-graph-format)

### Native Metadata Graph Writer

Run the public Rust writer and retain both wire encodings and a report from each
prepared fixture. The complete fixture has two roots in reversed report order and a
filename shared by both roots.
The partial fixture refuses an observed ignore file while keeping the retained inventory
and its regular files available.

```shell
export FDU_PREPARED_GRAPH_QA="$qa/results/prepared-metadata-graph"
"$FDU_VERIFIED_SOURCE_TEST" --ignored --exact \
  graph::graph_export::tests::emit_prepared_metadata_graph_qa
UV_PROJECT_ENVIRONMENT="$qa/graph-schema-tools" \
  uv run --project explorations/benchmarks --frozen --only-group dev --python "$PYTHON312" \
  python -I -B explorations/code-structure/qualify_prepared_metadata_graph.py \
  "$FDU_PREPARED_GRAPH_QA" "$qa/results/prepared-metadata-graph-qualification.json"
```

The qualifier validates both compiled schema roots and the graph integrity checks.
It matches each file key and its retained size with the report, checks parent keys and
controlled fixture facts, and compares both ordered graph encodings.
Only the generation timestamp varies between serializations of one capture.
Keep the raw streams and the qualification receipt with the exact native build.
This fixture exercises the metadata writer before adding language producers.

### Diagnostic Graph from Qualified Native Facts

Use the diagnostic writer to exercise the graph contract before the engine exposes graph
export. It joins exact named entities and written imports to each qualified source file.
The graph keeps original byte anchors and marks written import targets unresolved.
Its header identifies the qualification receipts.
Production capture identity, class member graphs, and target resolution remain separate
checks.

```shell
python3.12 -I -B "$tool_dir/replay_native_graph_qa.py" \
  --probe "$qa/native-target/release/javascript-probe" \
  --source "$METABROWSER_JAVASCRIPT_ARCHIVE" \
  --qualification "$evidence/javascript.json" \
  --output "$evidence/javascript-graph.jsonl"
python3.12 -I -B "$tool_dir/graph_verify.py" jsonl "$evidence/javascript-graph.jsonl"
```

For Python, use the declaration receipt with `--qualification` and its corresponding
written-import receipt with `--imports`. The source directory must contain the original
paths in the receipts, or the byte-identical tree staged by the verified reader.
The writer checks the source bytes, the probe identity and both denominators before
publishing a complete framed stream.
Run the structural schema check above on the saved export as well as the cross-record
verifier.

| Graph Evidence | Manual Check |
| --- | --- |
| File identity and report join | Compare root-relative file keys, capture token and effective scope. Try the same relative path under two roots and an ignored directory. Confirm per-file tally equality where both projections cover the same population. |
| Entity kind, name, source span and containment | Compare native source identities and parents on the pinned files. Check nested declarations and duplicate names under different owners. Keep unmeasured span and kind facets visible. |
| Import and other edge occurrences | Compare kind, original occurrence and text before grading targets. Record unsupported constructs and unresolved or external outcomes. A resolved target requires its own oracle and denominator. |
| Explicit limits and stream continuity | Exercise unread inputs, stopped scanners, record caps, and selected-out targets. Require one terminal summary and reconcile its emitted records and coverage with the stream. |
| Cold, warm and updated captures | Confirm warm reuse produces the same facts and outcomes. Change one input, then check the affected file, summaries and edges and verify capture identity changes appropriately. |

Grade the actual emitted fields.
For example, native Python declarations can grade observed parentage, and native Lean
headers can grade original import names and ranges.
Seeing an import string does not establish its resolved target.
The JS/TS prototype and Rust name scanner cover narrower projections than a graph
writer. The plan’s exact qualification requirements and separate native oracles apply
when the corresponding producer emits the facet.
[Accuracy criteria](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#coverage-and-accuracy)

The current private Python replay can exercise ownership before a production writer is
available. Take the receipts generated in step 3 and run this diagnostic graph
translation.
Point `GRAPH_JSON` and `GRAPH_JSONL` at one generated pair to run the schema
and framing commands above.

```shell
graph_qa=explorations/code-structure/replay_python_graph_qa.py
for corpus in fdu metabrowser; do
  graph_status=0
  python3 -I -B "$graph_qa" --receipt "$qa/results/python-$corpus.json" \
    --output-dir "$qa/results/$corpus-python-graph" \
    2>&1 | tee "$qa/results/$corpus-python-graph.log" || graph_status=$?
  printf '%s diagnostic graph exit status %s\n' "$corpus" "$graph_status"
done
```

The diagnostic output connects observed declarations to their file keys and parents and
compares that ownership with the CPython receipt.
It keeps missing native facts in the counts.
Production capture, edge emission, resolution and report-join evidence require their
corresponding producers.
[First graph ownership evidence](../research/evidence/code-structure-corpus-2026-12-04.md#python-file-ownership-and-containment)

## 6. Check Ordinary Work and Speed Separately

Check that the exact landed commit passed the repository’s required handoff gate.
This manual QA supplements `make check` and its CLI, Rust, and Python parity checks.
For caching or serving changes, also exercise warm and cold requests and confirm the
warm path served. [Cache correctness runbook](correctness-runbook.md)

If the change can affect the ordinary path or adds a scanner to a request, register the
exact corpus, requests, equal-output condition, and host before timing.
Use the paired, interleaved performance loop for default, code-only, and applicable warm
requests. Collect counters separately from timings.
Compare to a native frontend only on cases specified in advance that project comparable
work. Keep the larger correctness run and its partial files in the evidence even when
they fall outside a registered speed comparison.
[Language benchmark matrix](scanner-performance-benchmarks.md) ·
[Performance loop](performance-loop.md)

## 7. Save the QA Evidence

Keep failed-run logs and any reports alongside successful ones.
Save command output with `2>&1 | tee "$qa/results/<check>.log"` and keep the pipeline
exit status via Bash’s `pipefail`. Copy the result files out of scratch before cleaning
it. The evidence directory from step 1 is outside the checkout and disposable scratch.

```shell
cp -R "$qa/results/." "$evidence/"
printf 'Evidence directory %s\n' "$evidence"
```

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
