# Evidence: Lean Source Lines on Mathlib, fdu and tokei, 2026-12-01

fdu’s Lean counter (`code-sloc-v1` version 4) and tokei 14.0.0, run once over Mathlib on
one host and compared file by file.
This measures accuracy only, in the manner of the
[source-line counter survey](../research-2026-09-29-sloc-tools-survey.md#file-by-file);
it is not a benchmark.
scc was not installed and tokei 15 was not available, so tokei 14.0.0 is the only
reference.

## Setup

- Mathlib `90d586a3d82a9821cf9b5c784a2743cbe1f65b0f` (committed 2026-12-01T14:58:42Z), a
  shallow clone with no `.lake/` build output: 9,356 `.lean` files, the same set for
  both tools.
- fdu built with its release profile from the change that adds Lean, on macOS arm64.
- tokei 14.0.0 from Homebrew.

Each fdu list row carries the sorted metric as `sort_value`.
[join.py](../../../../explorations/lean-sloc/join.py) joins the three lists and tokei’s
`Lean.reports` by path into each file’s code, comment, and blank lines from both tools,
and prints the totals below.
[Reproducing](#reproducing) has every command.

## Totals

| Tool | Code | Comment | Blank |
| --- | ---: | ---: | ---: |
| fdu | 1,613,612 | 429,370 | 438,194 |
| tokei 14.0.0 | 1,610,964 | 432,035 | 438,177 |

| Files with equal code, comment, and blank | Code lines apart | Comment lines apart | Blank lines apart |
| ---: | ---: | ---: | ---: |
| 8,846 of 9,356 | 2,648 | 2,665 | 55 |

In each of the 510 files that differ, fdu counts more code lines than tokei.

## Disagreements

The differences fall into three constructs.
Each was reduced to a file of one to four lines, and both tools counted it; the tuples
are (code, comment, blank).
The last column counts the Mathlib files holding the construct and the code lines by
which tokei differs there.
Three files hold two constructs, so the file counts add up to 513.

| Construct | Minimal file | fdu | tokei | Mathlib files, code lines |
| --- | --- | --- | --- | --- |
| Code after a multi-line comment closes | `@[to_additive /-- doc`, `more -/]`, `def t := 1` | (3, 0, 0) | (2, 1, 0) | 495, tokei −2,292 |
| A comment marker inside a string | `def s := "/-"`, `def t := 1`, `-- c` | (2, 1, 0) | (1, 2, 0) | 11, tokei −337 |
| A blank line inside a multi-line string | `def s := "a`, blank, `b"`, `def t := 1` | (4, 0, 0) | (3, 0, 1) | 7, tokei −19 |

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
  fdu is right.
- **Marker in a string:** tokei 14.0.0 reads no Lean strings, so a `/-` inside one opens
  a comment that runs to the next `-/`, and a string line that begins with `--` is a
  comment to it. Lean reads the string first.
  `Mathlib/Tactic/Linter/Whitespace.lean:158`, `L.dropPrefix? "/--"`, puts tokei in a
  comment where Lean has code, and tokei counts 140 fewer code lines in that file.
  The blank lines in such a stretch are comments to tokei: 36 lines in three files.
  fdu is right.
- **Blank line in a string:** fdu counts every line of a multi-line string as code, as
  it does in the other languages it counts; tokei sees no string and counts a blank
  line. This is a convention, and the long-declaration linter shares fdu’s: multiline
  tokens such as string literals contribute “all their lines, including blank lines
  within them” (`Mathlib/Tactic/Linter/LongDeclaration.lean:25`).

### Constructs Both Tools Count Alike

Each of these was checked with a minimal file, with the same counts from both tools: a
`'"'` character literal; a `«»` name holding `"`; a raw string `r"\"` followed by a
comment; `--` inside a one-line string; a line that ends in a closed block comment; a
line that starts with a closed block comment and continues with code; and a blank line
inside a block comment, which both count as a comment.

A comment that opens with `/--/` is a documentation comment to Lean, which then reads to
the next `-/`; fdu counts `/--/ x`, `-/`, `def y := 1` as (1, 2, 0), and tokei, which
closes the comment on the opener’s own `-/`, as (3, 0, 0). Mathlib has no such line.

### What fdu Does Not Read

fdu reads `s!"…"`, `m!"…"`, and every other interpolated string as an ordinary string.
In Lean a `{…}` inside one is a term, which may hold its own strings, so a comment
marker inside such a nested string is misread: fdu and tokei both count
`def s := s!"{f "/-"}"`, `def t := 1`, `-- c` as (1, 2, 0), where Lean has (2, 1, 0).
Whether `{` starts a term depends on the parser, not on the token before the string
(`throwError "…"` interpolates without `!`), so a lexer cannot always tell.
A search of Mathlib’s single lines for a quoted marker inside braces finds three, and
none changes a count: `Mathlib/Tactic/Linter/Header.lean:124` and `:133` nest `"-/"`,
which outside a comment is code to both tools, and `scripts/mk_all.lean:98` nests
`" --git"` on a line that is already code, where fdu’s misread ends at the end of the
line, as Lean’s string does.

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
first k and first k − 1 lines, and found 395 differing lines: 3 after a comment closes,
373 in or after a marker inside a string, and 19 blank lines in strings.
Each was read and assigned to its class by hand.

### Reproducing

The scripts read the corpus and the two tools’ reports and write only the outputs named
on their command lines; run them from a scratch directory outside the checkout, with
`fdu` built from this repository and tokei 14.0.0 on `PATH`. `$FDU_REPO` is this
repository’s checkout.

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

# The first differing line of each of the 510 files (about 2 minutes here).
python3 -I "$scripts/firstdiff.py" "$(command -v fdu)" mathlib4 disagree.tsv firstdiff.tsv

# Split text after `-/` onto its own line, count again, and keep the 17 still apart.
python3 -I "$scripts/neutralize.py" mathlib4 disagree.tsv split close-split
count split split-
tail -n +2 split-disagree.tsv | cut -f1 > residual.txt

# Every differing line of those 17 (about 2 minutes here).
python3 -I "$scripts/alllines.py" "$(command -v fdu)" mathlib4 residual.txt residual-lines.tsv
```

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
