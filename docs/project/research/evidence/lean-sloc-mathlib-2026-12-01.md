# Evidence: Lean Source Lines on Mathlib, fdu, tokei, and scc, 2026-12-01

fdu’s Lean counter (`code-sloc-v1` version 4) against tokei 14.0.0, tokei 15.0.0, and
scc 4.1.0, each run once over Mathlib on one host and compared file by file.
This measures accuracy only, in the manner of the
[source-line counter survey](../research-2026-09-29-sloc-tools-survey.md#file-by-file);
it is not a benchmark.

## Setup

- Mathlib `90d586a3d82a9821cf9b5c784a2743cbe1f65b0f` (committed 2026-12-01T14:58:42Z), a
  shallow clone with no `.lake/` build output: 9,356 `.lean` files, the same set for
  every tool.
- fdu built with its release profile at `2547851d`, the change that adds Lean with
  review A’s fixes, on macOS arm64. The first run, from the change before those fixes,
  gave the same counts.
- tokei 14.0.0 from Homebrew.
- tokei 15.0.0 (published 2026-09-06) and scc 4.1.0 (2026-09-07), both past the
  [14-day cool-off](../../../../SUPPLY-CHAIN-SECURITY.md), built from source into a
  scratch prefix with `cargo install --locked` and `go install`. scc runs with
  `--include-ext lean` and its large-file limits raised, so it drops no file.

Each fdu list row carries the sorted metric as `sort_value`.
[join.py](../../../../explorations/lean-sloc/join.py) joins the three lists and tokei’s
`Lean.reports` by path into each file’s code, comment, and blank lines from both tools,
and prints the totals below.
[scc_as_tokei.py](../../../../explorations/lean-sloc/scc_as_tokei.py) rewrites scc’s
per-file report in tokei’s shape, so join.py compares scc the same way.
[Reproducing](#reproducing) has every command.

## Totals

| Tool | Code | Comment | Blank |
| --- | ---: | ---: | ---: |
| fdu | 1,613,612 | 429,370 | 438,194 |
| tokei 14.0.0 | 1,610,964 | 432,035 | 438,177 |
| tokei 15.0.0 | 1,610,964 | 432,035 | 438,177 |
| scc 4.1.0 | 1,613,260 | 429,739 | 438,177 |

| Against fdu | Files with equal code, comment, and blank | Code lines apart | Comment lines apart | Blank lines apart |
| --- | ---: | ---: | ---: | ---: |
| tokei 14.0.0 | 8,846 of 9,356 | 2,648 | 2,665 | 55 |
| tokei 15.0.0 | 8,846 of 9,356 | 2,648 | 2,665 | 55 |
| scc 4.1.0 | 9,341 of 9,356 | 352 | 369 | 55 |

tokei 15.0.0 counts every Mathlib file as tokei 14.0.0 does, so what follows says
“tokei” for both. In every file where a tool differs from fdu, fdu counts more code
lines.

## Disagreements

The differences fall into three constructs.
Each was reduced to a file of one to four lines in
[minimal/](../../../../explorations/lean-sloc/minimal/), and every tool counted it; the
tuples are (code, comment, blank).
The last column counts the Mathlib files holding the construct and the code lines by
which tokei differs there.
Three files hold two constructs, so the file counts add up to 513.

| Construct | Minimal file | fdu | tokei | scc | Mathlib files, code lines |
| --- | --- | --- | --- | --- | --- |
| Code after a multi-line comment closes | [close.lean](../../../../explorations/lean-sloc/minimal/close.lean): `@[to_additive /-- doc`, `more -/]`, `def t := 1` | (3, 0, 0) | (2, 1, 0) | (3, 0, 0) | 495, tokei −2,292 |
| A comment marker inside a string | [marker.lean](../../../../explorations/lean-sloc/minimal/marker.lean): `def s := "/-"`, `def t := 1`, `-- c` | (2, 1, 0) | (1, 2, 0) | (1, 2, 0) | 11, tokei −337 |
| A blank line inside a multi-line string | [blank.lean](../../../../explorations/lean-sloc/minimal/blank.lean): `def s := "a`, blank, `b"`, `def t := 1` | (4, 0, 0) | (3, 0, 1) | (3, 0, 1) | 7, tokei −19 |

- **Code after a close:** tokei counts the line on which a multi-line comment closes as
  a comment, whatever follows the close.
  The survey found the same defect in C. Mathlib writes an additive lemma’s docstring
  inside its attribute, so the line that closes a multi-line docstring often ends in
  code, as at `Mathlib/Algebra/AffineMonoid/Irreducible.lean:31`:
  `elements of the submonoid it generates. -/]`.
  `Mathlib/GroupTheory/Congruence/Defs.lean` loses 44 code lines this way.
  Mathlib’s own long-declaration linter counts such a line as code: its test
  `MathlibTest/Linter/LongDeclaration.lean` expects four code lines from a declaration
  whose `-/skip` line is one of them.
  fdu is right, and scc counts the line as fdu does.
- **Marker in a string:** tokei and scc read no Lean strings, so a `/-` inside one opens
  a comment that runs to the next `-/`, and a string line that begins with `--` is a
  comment to them. Lean reads the string first.
  `Mathlib/Tactic/Linter/Whitespace.lean:158`, `L.dropPrefix? "/--"`, puts tokei in a
  comment where Lean has code, and tokei counts 140 fewer code lines in that file.
  The blank lines in such a stretch are comments to tokei: 36 lines in three files.
  fdu is right.
- **Blank line in a string:** fdu counts every line of a multi-line string as code, as
  it does in the other languages it counts; tokei and scc see no string and count a
  blank line. This is a convention, and the long-declaration linter shares fdu’s:
  multiline tokens such as string literals contribute “all their lines, including blank
  lines within them” (`Mathlib/Tactic/Linter/LongDeclaration.lean:25`).

scc therefore differs from fdu only where a string is involved.
Its 15 files are all among the 17 that still differ from tokei once the closes are split
off ([Method](#method)). In 11 of them scc counts exactly what tokei counts.
In the other four, and in the two of the 17 where scc agrees with fdu, scc counts one or
two lines as code that tokei counts as comment, as its rule for a close predicts.
The two that were read, `Mathlib/Tactic/AdaptationNote.lean:42` and
`Mathlib/Tactic/Linter/Header.lean:133`, close with a `-/` inside a string, followed by
code, a comment that a marker inside a string opened on the line before.

### Every Minimal File

[minimal_counts.py](../../../../explorations/lean-sloc/minimal_counts.py) tabulates
every tool’s counts for each file in
[minimal/](../../../../explorations/lean-sloc/minimal/):

| File | Construct | fdu | tokei 14.0.0 | tokei 15.0.0 | scc 4.1.0 |
| --- | --- | --- | --- | --- | --- |
| `blank.lean` | blank line inside a multi-line string | (4,0,0) | (3,0,1) | (3,0,1) | (3,0,1) |
| `blankblock.lean` | blank line inside a block comment | (1,3,0) | (1,3,0) | (1,3,0) | (1,3,0) |
| `charquote.lean` | a `'"'` character literal | (2,1,0) | (2,1,0) | (2,1,0) | (2,1,0) |
| `close.lean` | code after a multi-line comment closes | (3,0,0) | (2,1,0) | (2,1,0) | (3,0,0) |
| `dashstring.lean` | `--` inside a one-line string | (2,0,0) | (2,0,0) | (2,0,0) | (2,0,0) |
| `docslash.lean` | a comment that opens with `/--/` | (1,2,0) | (3,0,0) | (3,0,0) | (3,0,0) |
| `endclose.lean` | a line that ends in a closed block comment | (1,1,0) | (1,1,0) | (1,1,0) | (1,1,0) |
| `guillemet.lean` | a `«»` name holding `"` | (1,1,0) | (1,1,0) | (1,1,0) | (1,1,0) |
| `interp.lean` | a marker in a string nested in an interpolation | (1,2,0) | (1,2,0) | (1,2,0) | (1,2,0) |
| `marker.lean` | a comment marker inside a string | (2,1,0) | (1,2,0) | (1,2,0) | (1,2,0) |
| `rawstring.lean` | a raw string `r"\"` followed by a comment | (2,1,0) | (2,1,0) | (2,1,0) | (2,1,0) |
| `startclose.lean` | a closed block comment, then code, on one line | (1,1,0) | (1,1,0) | (1,1,0) | (1,1,0) |

A comment that opens with `/--/` is a documentation comment to Lean, which then reads to
the next `-/`, so fdu’s (1, 2, 0) for `docslash.lean` is Lean’s; tokei and scc close the
comment on the opener’s own `-/`. Mathlib has no such line.

### What fdu Does Not Read

fdu reads `s!"…"`, `m!"…"`, and every other interpolated string as an ordinary string.
In Lean a `{…}` inside one is a term, which may hold its own strings, so a comment
marker inside such a nested string is misread: every tool counts `interp.lean`,
`def s := s!"{f "/-"}"`, `def t := 1`, `-- c`, as (1, 2, 0), where Lean has (2, 1, 0).
Whether `{` starts a term depends on the parser, not on the token before the string
(`throwError "…"` interpolates without `!`), so a lexer cannot always tell.

Two additional lexer limits came from source review against the pinned Lean parser.
An escaped name followed by `.r`, as in `«x».r`, can lose its dotted-name context, so
the following quote may open a raw string (`fdu-6v5d`). Lean raw strings with more than
255 hash marks use a delimiter longer than the shared opener accepts (`fdu-uqt5`).
Neither case was identified in the retained Mathlib sample.
[Review D](https://github.com/jlevy/fdu/pull/239#issuecomment-7362323973)

[brace_search.py](../../../../explorations/lean-sloc/brace_search.py) lists Mathlib’s
lines on which a `{` is followed, before the next `}`, by a string holding `--`, `/-`,
or `-/`. It finds 12, each read and annotated in
[results/brace-search.tsv](../../../../explorations/lean-sloc/results/brace-search.tsv).
Six are structure instances such as `{ cmd := "git", args := #["diff", "--quiet"] }`,
whose strings are plain strings that fdu reads as Lean does, and three are commented
out. Three are interpolations, and none changes a count:
`Mathlib/Tactic/Linter/Header.lean:124` and `:133` nest `"-/"`, which outside a comment
is code to every tool, and `scripts/mk_all.lean:98` nests `" --git"` on a line that is
already code, where fdu’s misread ends at the end of the line, as Lean’s string does.

## Method

The join found the 510 files.
Neither tool looks ahead, so a file’s first k lines carry the counts of those lines, and
[firstdiff.py](../../../../explorations/lean-sloc/firstdiff.py) searches k for the first
line on which the two tools part in each file.
For 493 files that line was a multi-line comment’s close followed by `]`.
[neutralize.py](../../../../explorations/lean-sloc/neutralize.py) moved any text that
follows a `-/` onto a line of its own; counted again, those 493 files agreed on all
three counts, and 17 did not: exactly the files whose first differing line was something
else. [alllines.py](../../../../explorations/lean-sloc/alllines.py) then classified each
line of those 17 with both tools, as the difference between the counts of its file’s
first k and first k − 1 lines, and found 395 differing lines.

[classify_lines.py](../../../../explorations/lean-sloc/classify_lines.py) assigns each
line to a construct by a rule on the two tools’ classes and the line’s text, given in
its docstring, and
[results/residual-lines.tsv](../../../../explorations/lean-sloc/results/residual-lines.tsv)
lists every line with both classes and its assignment: 3 after a comment closes, 373 in
or after a marker inside a string, and 19 blank lines in strings.
The rule is a reading aid, not an oracle, and was checked by reading:

- The 22 lines of the two smaller classes were each read.
- The 373 lie in 11 files.
  In each, the first of them was read, and is on or just after a line that holds a
  comment marker inside a string; the others were not each read.
- scc, which also reads no Lean strings but counts code after a close as fdu does,
  counts 11 of the 17 files exactly as tokei does, so their differences from fdu come
  from strings, not closes.

The two TSVs quote Mathlib’s lines, which Mathlib publishes under the Apache License
2.0.

### Reproducing

The scripts read the corpus and the tools’ reports and write only the outputs named on
their command lines; run them from a scratch directory outside the checkout, with `fdu`
built from this repository and tokei 14.0.0 on `PATH`. `$FDU_REPO` is this repository’s
checkout, and `$TOOLS` holds tokei 15.0.0 and scc 4.1.0.

```shell
git init mathlib4
git -C mathlib4 fetch --depth 1 https://github.com/leanprover-community/mathlib4 \
  90d586a3d82a9821cf9b5c784a2743cbe1f65b0f
git -C mathlib4 checkout --quiet FETCH_HEAD
scripts="$FDU_REPO/explorations/lean-sloc"

# Count both ways and join (prints the totals and agreement above).
count() {  # count CORPUS PREFIX
  (cd "$1" && tokei --types Lean --output json .) > "$2tokei.json"
  for metric in code_lines comment_lines code_blank_lines; do
    (cd "$1" && fdu --cache off --analyze code --view list --sort "$metric" \
      --format json --limit all --size apparent .) > "$2fdu-$metric.json"
  done
  python3 -I "$scripts/join.py" "$2tokei.json" "$2fdu-code_lines.json" \
    "$2fdu-comment_lines.json" "$2fdu-code_blank_lines.json" "$2disagree.tsv"
}
count mathlib4 ""

# tokei 15.0.0 and scc 4.1.0 against the same fdu lists.
(cd mathlib4 && "$TOOLS/tokei" --types Lean --output json .) > tokei15.json
python3 -I "$scripts/join.py" tokei15.json fdu-code_lines.json \
  fdu-comment_lines.json fdu-code_blank_lines.json disagree-tokei15.tsv
(cd mathlib4 && "$TOOLS/scc" --by-file --format json --include-ext lean \
  --large-byte-count 1000000000 --large-line-count 1000000000 .) > scc.json
python3 -I "$scripts/scc_as_tokei.py" scc.json scc-as-tokei.json
python3 -I "$scripts/join.py" scc-as-tokei.json fdu-code_lines.json \
  fdu-comment_lines.json fdu-code_blank_lines.json disagree-scc.tsv

# The first differing line of each of the 510 files (about 2 minutes here).
python3 -I "$scripts/firstdiff.py" "$(command -v fdu)" mathlib4 disagree.tsv firstdiff.tsv

# Split text after `-/` onto its own line, count again, and keep the 17 still apart.
python3 -I "$scripts/neutralize.py" mathlib4 disagree.tsv split close-split
count split split-
tail -n +2 split-disagree.tsv | cut -f1 > residual.txt

# Every differing line of those 17 (about 2 minutes here), and its construct.
python3 -I "$scripts/alllines.py" "$(command -v fdu)" mathlib4 residual.txt residual-lines.tsv
python3 -I "$scripts/classify_lines.py" residual-lines.tsv residual-lines-classified.tsv

# Markers in strings inside braces.
python3 -I "$scripts/brace_search.py" mathlib4 brace.tsv

# Every tool on every minimal file (prints the table above, less its construct column).
mkdir minimal
(cd "$scripts/minimal" && tokei --types Lean --output json .) > minimal/tokei.json
(cd "$scripts/minimal" && "$TOOLS/tokei" --types Lean --output json .) > minimal/tokei15.json
(cd "$scripts/minimal" && "$TOOLS/scc" --by-file --format json --include-ext lean .) \
  > minimal/scc.json
python3 -I "$scripts/scc_as_tokei.py" minimal/scc.json minimal/scc-as-tokei.json
for metric in code_lines comment_lines code_blank_lines; do
  (cd "$scripts/minimal" && fdu --cache off --analyze code --view list --sort "$metric" \
    --format json --limit all --size apparent .) > "minimal/fdu-$metric.json"
done
python3 -I "$scripts/minimal_counts.py" minimal/fdu-code_lines.json \
  minimal/fdu-comment_lines.json minimal/fdu-code_blank_lines.json \
  "tokei 14.0.0=minimal/tokei.json" "tokei 15.0.0=minimal/tokei15.json" \
  "scc 4.1.0=minimal/scc-as-tokei.json"
```

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
