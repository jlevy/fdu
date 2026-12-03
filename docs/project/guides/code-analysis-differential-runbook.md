# Code Analysis Differential Runbook: fdu Against tokei and scc on Real Corpora

A manual procedure for the claim that `fdu --analyze=code` counts each language’s files,
code, comment, and blank lines within a stated margin of the established counters, on
real repositories in Rust, Python, JavaScript, TypeScript, shell, and Lean, and that
every difference outside that margin has a named, documented cause.
It also checks the two other ways the same answer reaches a user: a cached run must
equal a cold one, and the Python package must return the command line’s per-language
totals.

**Status: draft, with a recorded four-corpus run.** The first run found a cache-test
assumption and remaining line-count differences
([evidence](../research/evidence/code-analysis-differential-2026-12-01.md)). The margins
below remain proposed until the follow-up checks complete.

The method extends two earlier studies rather than repeating them: the
[source-line counter survey](../research/research-2026-09-29-sloc-tools-survey.md) (the
C family on the Linux kernel) and the
[Lean evidence](../research/evidence/lean-sloc-mathlib-2026-12-01.md) (Mathlib).
Divergence classes keep the names those documents gave them.

## When It Runs

- Before a release that changes the code counter (`code-sloc-v1`), the file-type rules,
  or the content cache.
- When a language is added, on a corpus that holds it.
- When a structure scanner lands: the
  [code structure plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#tier-3-external-corpora)
  measures symbol and import extraction on these same corpora.

Run the four-corpus comparison separately.
It needs the pinned repositories and peer tools.
The regular `make check` runs the harness self-test through `python-check`. Run just the
self-test with `make test-code-analysis-differential`.

## Prerequisites

| Tool | Version | Source |
| --- | --- | --- |
| fdu | the commit under test | `make release`, with a target directory this checkout owns |
| tokei | 14.0.0 | Homebrew |
| tokei | 15.0.0 | `cargo install --locked tokei --version 15.0.0`, past the [14-day cool-off](../../../SUPPLY-CHAIN-SECURITY.md) |
| scc | 4.1.0 | `go install` at the v4.1.0 tag, past the cool-off |
| Python | 3.12 or later | for the script, stdlib only |
| fdu Python package | the commit under test | `make parity-venv`, for the Python check only |

cloc and pygount are not used: neither was installed on the recording host, and the
survey found nothing either would add for these languages.
Record each tool’s version and SHA-256; `collect` writes both into its manifest.
Give each collection a fresh output directory outside its corpus.
Its manifest binds the relative paths and file contents, binary hashes, and raw report
hashes. `firstdiff` checks that identity before probing and stamps the table with it.
`compare` accepts only tables from the same collection.

Run heavy steps under the host’s shared lock if other measurements are in progress, and
keep corpora, tool output, and the cache directory outside the checkout.

## Corpora

Each corpus is a public repository at a pinned commit, exported with `git archive` so
that it holds exactly the tracked files: no `.git`, no `node_modules`, no virtual
environments, nothing gitignored.
Every tool then runs with its ignore handling off and walks the same population.

| Corpus | Commit | Languages it exercises |
| --- | --- | --- |
| fdu, [github.com/jlevy/fdu](https://github.com/jlevy/fdu) | the commit under test | Rust, Python, TypeScript (`packages/cli-animate`), JavaScript (`scripts/`), shell |
| Metabrowser, [github.com/jlevy/metabrowser](https://github.com/jlevy/metabrowser) | `0047ed0a` | Python, JavaScript (`.js`, `.mjs`), Swift, shell; one TypeScript declaration file and no Rust |
| tbd, [github.com/jlevy/tbd](https://github.com/jlevy/tbd) | `0006467f` | TypeScript (390 files), JavaScript, shell |
| Mathlib, [github.com/leanprover-community/mathlib4](https://github.com/leanprover-community/mathlib4) | `90d586a3` | Lean 4 (9,356 files) |

Metabrowser was expected to cover TypeScript and Rust, but at this commit it holds one
`.d.ts` file and no Rust, so tbd is the TypeScript corpus.

```shell
work=/path/outside/the/checkout   # corpora, reports, and the cache directory
mkdir -p "$work/corpora"
export_corpus() {  # export_corpus NAME URL COMMIT
  git init --quiet "$work/src-$1"
  git -C "$work/src-$1" fetch --quiet --depth 1 "$2" "$3"
  mkdir -p "$work/corpora/$1"
  git -C "$work/src-$1" archive FETCH_HEAD | tar -x -C "$work/corpora/$1"
}
export_corpus metabrowser https://github.com/jlevy/metabrowser 0047ed0abd7037421d2295b3165a7b24de5b912f
export_corpus tbd https://github.com/jlevy/tbd 0006467fa4533d20aed5640b4cb396cb7d7ff204
export_corpus mathlib https://github.com/leanprover-community/mathlib4 90d586a3d82a9821cf9b5c784a2743cbe1f65b0f
mkdir -p "$work/corpora/fdu" && git archive HEAD | tar -x -C "$work/corpora/fdu"
```

An existing clone can be exported the same way with `git -C CLONE archive COMMIT`; it
reads the clone and changes nothing in it.

## Running It

The script is
[differential.py](../../../explorations/code-analysis-differential/differential.py).
Check it first:

```shell
python3 -I explorations/code-analysis-differential/differential.py --self-test
```

Then, per corpus (`$c` is its name):

```shell
script=explorations/code-analysis-differential/differential.py
fdu=$CARGO_TARGET_DIR/release/fdu   # or target/release/fdu

# 1. Every tool once, with JSON output (seconds; about a minute for Mathlib).
python3 -I "$script" collect "$work/corpora/$c" "$work/out/$c" --fdu "$fdu" \
  --tool tokei14="$(command -v tokei)" --tool tokei15="$TOOLS/tokei" \
  --tool scc="$TOOLS/scc" --label "$c"

# 2. For each file a tool counts differently, a differing line and the window
#    that reproduces it, attributed to a class. Once per tool; --language narrows it.
for tool in scc tokei14 tokei15; do
  python3 -I "$script" firstdiff "$work/out/$c" --corpus "$work/corpora/$c" --tool "$tool"
done

# 3. The tables, the margins, and every unattributed difference. Exits 1 on a failure.
python3 -I "$script" compare "$work/out/$c" --corpus "$work/corpora/$c" \
  --json "$work/out/$c/result.json" --markdown "$work/out/$c/tables.md"

# 4. Cached equals cold, with a fresh cache per ignore mode. Exits 1 on a failure.
python3 -I "$script" cache "$work/corpora/$c" --fdu "$fdu" \
  --cache-dir "$work/cache-$c" --json "$work/out/$c/cache.json"

# 5. The Python package's per-language totals against the command line's (one corpus
#    suffices; run with the interpreter that has the package installed).
crates/fdu-py/.venv-parity/bin/python -I "$script" python "$work/corpora/$c" "$work/out/$c"
```

The comparison needs at least one peer and at least one matched file.
A missing count for a recognized language is unattributed.
A peer’s failure to list an extension alone gives no reason for the omission.
A first-difference exemption needs a registered line class that applies to the language
and peer, and a recorded witness.

`firstdiff` runs each tool once per probe, about 40 runs per differing file; on a corpus
with hundreds of differing files, narrow it with `--language` or `--max-files` first.
For Mathlib, the Lean evidence already attributed every differing file; rerun
`firstdiff` there only to confirm that its classes still hold.

## The Margins

Per corpus and per language that fdu counts, against at least one reference tool:

| Check | Margin | Why |
| --- | --- | --- |
| Files in the language | Equal after population classes: every file one side counts and the other does not is attributed to a named class | Which files a language holds is a rule, not a measurement; an unattributed file is a classification bug on one side |
| Code lines | Within 2% (floor 10 lines) | On the Linux C family the three tools agree within 0.02%, and on Mathlib within 0.2%; 2% leaves room for real conventions without hiding a broken construct |
| Comment lines | Within 5% (floor 10 lines) | The tools differ by convention here: scc counts Python docstrings as comments, and tokei reads Rust doc comments as embedded Markdown |
| Blank lines | Within 5% (floor 10 lines) | Blank lines inside strings and doc comments are a convention, as above |
| Differing files | Every file whose counts differ from a tool is attributed by `firstdiff` to a named class, when the language is outside the margin of every tool | A margin met by cancellation is not agreement; a missed margin is explained or it is a bug |
| Cached equals cold | Identical code view JSON, less delivery fields; the second cached run’s content tier `revalidated` | [Caching improves performance, never semantics](../architecture/fdu-design-principles.md#caching-improves-performance-never-semantics); the provenance check is what proves the cache served, as in the [correctness runbook](correctness-runbook.md#the-check-that-makes-the-rest-worth-running) |
| `--analyze=all` after `--analyze=code` | The code section unchanged | Adding analyzers must not change the code unit’s answer |
| Python surface | Each language’s files, code, comment, and blank equal to the command line’s | [Every surface gives the same answer](../architecture/fdu-surface-architecture.md) |

“At least one reference tool” because no single tool is the oracle: scc and tokei each
have defects the survey reproduced, and each disagrees with the other by convention.
The margin is a screen; agreement is established file by file.

## Reading the Results

`compare` prints two Markdown tables per corpus.
The first gives each language’s files and lines from fdu and from each tool, with the
delta in percent; a `✗` marks a figure outside the margin of that tool.
The second gives, per tool, the population differences by class, how many files both
count, how many of those agree on all three counts, the lines apart, and the classes
`firstdiff` assigned.
The report groups a file’s whole difference under the class of the line `firstdiff`
found. It assigns one class per file.

tokei’s figures include the lines it attributes to embedded languages, as its own
`(Total)` row does; its JSON moves them out of the file’s language.

Where a figure is outside the margin, read the `firstdiff` TSV: each row has the line on
which the tools part, each tool’s class for it, and a reproducing window ending at that
line. The search checks the nearest eight starts in order of window length, then bisects
longer windows if needed.
Differences that cancel can hide an earlier differing line or a shorter window from
bisection.

## Divergence Classes

| Class | Kind | Whose reading departs | What it is | First recorded |
| --- | --- | --- | --- | --- |
| `shebang-script` | population | the tool | A file without a recognized extension that fdu classifies by its `#!` line | this runbook |
| `modeline` | population | the tool | An editor modeline lets fdu identify a file the tool omits | this runbook |
| `extension-unknown-to-tool` | population | the tool | An extension fdu maps to the language that the tool does not know | this runbook |
| `extension-unknown-to-fdu` | population | fdu | An extension the tool maps to the language that fdu does not know, such as `.inl` | survey |
| `tool-other-language` | population | convention | An extension the tools assign to different languages, such as a `.h` file read as C++ | survey |
| `docstring-as-comment` | lines | convention | scc counts a Python docstring as comment; fdu and tokei count it as code | survey |
| `code-after-close` | lines | tokei | The line on which a multi-line comment closes counts as comment whatever code follows | survey, Lean evidence |
| `code-between-comments` | lines | tokei | A line that starts with a closed block comment and ends with another counts as comment | survey |
| `marker-in-string` | lines | the tool | A comment marker inside a string opens a comment in a tool that does not read the strings | Lean evidence |
| `quote-in-regex` | lines | the tool | A quote inside a JavaScript or TypeScript regular expression literal opens a string | this runbook |
| `quote-in-nested-template` | lines | the tool | A quote in a nested JavaScript template keeps a peer’s string open past its end | this runbook |
| `comment-in-heredoc` | lines | the tool | A hash-prefixed line in shell here-document body text counts as a comment | this runbook |
| `blank-in-string` | lines | convention | A blank line inside a multi-line string: fdu counts code, the tool counts blank | Lean evidence |
| `doc-comment-markdown` | lines | convention | tokei reads Rust doc comments as Markdown. It may count an empty marker as blank or omit it | this runbook |
| `form-feed` | lines | scc | scc counts a line holding only a form feed as code | survey |

The script’s `CLASSES` and `RULES` hold the same list; a rule names a class from the
window’s text and the two tools’ classes, and is a reading aid, not an oracle.
A class enters this table only after an example was read and, for a new one, reduced to
a file of a few lines that every tool counted.

## When a Language Is Out of Margin

1. Run `firstdiff` for that language against each tool, and read every `UNATTRIBUTED`
   row: the window shows the construct.
2. Reduce it to a file of one to five lines and count it with every tool, as the
   [Lean evidence’s minimal files](../../../explorations/lean-sloc/minimal/) do.
3. Decide what the language says.
   If fdu is wrong, file a bead with the minimal file and fix it with that file as a
   fixture; if a tool is wrong or the language does not decide, add a class here and a
   rule to the script.
4. Rerun `compare`. A margin met only after a class was added says so in the evidence.

## Recording a Result

Write each run up as an evidence file,
`docs/project/research/evidence/code-analysis-differential-<date>.md`, with the fdu
commit, every tool’s version and SHA-256, each corpus’s commit, the tables `compare`
printed, the cache and Python results, and each class’s count with an example
`path:line`. Keep the raw tool output out of the repository; it lists every file of the
corpus.

### Last Recorded Run

The first recorded four-corpus comparison used `7d479b834`. See the
[recorded results](../research/evidence/code-analysis-differential-2026-12-01.md#first-recorded-four-corpus-run)
for the measured margins, wheel parity, and open discrepancies.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
