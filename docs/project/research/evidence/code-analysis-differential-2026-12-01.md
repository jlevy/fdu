# Evidence: Code Analysis Differential, fdu Against tokei and scc, 2026-12-01

**Status: incomplete.** This file holds a smoke run of the
[code analysis differential runbook](../../guides/code-analysis-differential-runbook.md)
on one corpus, made to exercise the script, and the list of runs still to do.
No margin below is a recorded result for any fdu commit.

## Smoke Run: tbd

The script’s `collect`, `firstdiff` (TypeScript against scc), and `compare` ran on
[tbd](https://github.com/jlevy/tbd) at `0006467f`, 788 tracked files, exported with
`git archive`.

The fdu binary was a release build reporting `0.6.0-dev+g3d744ce93.dirty`, taken from
another worktree of this stack, not built from this branch; its counts are what the
smoke run found, not evidence about any commit.
tokei 14.0.0 (Homebrew), tokei 15.0.0, and scc 4.1.0 are the binaries the
[Lean evidence](lean-sloc-mathlib-2026-12-01.md) used.

| Language | Tool | Files | Code | Comment | Blank | Δ code | Δ comment | Δ blank |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| JavaScript | fdu | 15 | 3,043 | 799 | 305 |  |  |  |
|  | tokei 14, tokei 15, scc | 15 | 3,043 | 799 | 305 | 0.00% | 0.00% | 0.00% |
| Shell | fdu | 8 | 1,689 | 483 | 227 |  |  |  |
|  | tokei 14, tokei 15, scc | 8 | 1,689 | 483 | 227 | 0.00% | 0.00% | 0.00% |
| TypeScript | fdu | 391 | 98,991 | 18,644 | 13,352 |  |  |  |
|  | tokei 14, tokei 15, scc | 391 | 99,402 | 18,411 | 13,174 | −0.41% | +1.27% | +1.35% |

Every figure is within the proposed margins.
The three reference tools agree with each other on every tbd file; fdu differs from all
three on 14 of the 391 TypeScript files, by 493 code, 275 comment, and 218 blank lines
in all.

`firstdiff` against scc found a differing line in each of the 14:

| Class | Files | Example |
| --- | ---: | --- |
| `quote-in-regex` | 12 | `packages/tbd/tests/gray-matter.test.ts:88`, `/from\s+['"]gray-matter['"]/`: scc opens a string at the `'` inside the regular expression and counts the blank line at 92 as code |
| `blank-in-string` | 1 | `packages/tbd/tests/cli-policy.test.ts:614`, a blank line in a template literal that nests another template literal inside `${…}` |
| `quote-in-regex` (parser-confirmed) | 1 | `packages/tbd/tests/watch-beads-shortcut.test.ts:142` is a blank line between two tests. Regex literals on lines 139 and 140 contain backticks. |

Three of the 12 `quote-in-regex` files were first reported unattributed, because the
rule did not look inside bracket classes such as `['"]`; the rule was fixed and the
self-test covers those three openers.
The counts above are by the fixed rule, read off the windows, not from a second probe
run. Oxc parser 0.95.0 parsed the pinned tbd file without errors.
Line 142 is outside every template-literal range, and the literals on lines 139 and 140
are regular expressions.
The Rust counter’s regex test now covers a reduced input with a blank line after both
literals at every byte split.
Published fdu 0.7.0 measured three code lines and one blank in the reduced input.
Both scc 4.1.0 and tokei 14.0.0 measured four code lines and no blanks.
On the pinned file, the harness now finds the short reproducing window starting at line
139 and classifies the discrepancy as `quote-in-regex` for both peers.

The same spot check compared `crates/fdu-core/src/admission.rs` from fdu 0.7.0 with
tokei 14.0.0. Tokei omits a standalone `//!` marker from its count.
The harness classifies line 2 as `doc-comment-markdown`. With scc 4.1.0, it reports
`docstring-as-comment` on line 1 of both `crates/fdu-py/tests/conftest.py` from fdu
0.7.0 and `devtools/__init__.py` from Metabrowser at `0047ed0a`.

On these four files, the published wheel returned the CLI’s totals for all three
languages. The cache check held with ignore processing on and off, and `--analyze=all`
kept the code totals.
These were individual source files.

## First Recorded Four-Corpus Run

[Hosted run 46946047698](https://github.com/jlevy/fdu/actions/runs/46946047698) built
candidate `7d479b834` on Linux and exported the four pinned trees.
The artifact holds executable versions and hashes, the corpus revisions, raw reports,
per-tool attribution tables, the cache checks, and the wheel parity result.
The references are tokei 14.0.0, tokei 15.0.0, and scc 4.1.0.

| Corpus | Tracked files | Language measures inside at least one peer margin | Measures outside every peer’s margin |
| --- | ---: | ---: | --- |
| fdu | 1,305 | 42/48 | Code, comments, and blanks for JavaScript and shell |
| Metabrowser | 2,642 | 16/18 | JavaScript comments and blanks |
| tbd | 788 | 9/9 | None |
| Mathlib | 9,531 | 8/9 | Shell blanks |

Every cached code report matched its cold report, and `--analyze=all` kept the code
totals. The wheel and CLI agreed on all 16 languages in the fdu corpus.
The cache test still exited unsuccessfully.
Both ignore modes shared one directory and the second mode reused validated content
where the harness expected a fresh scan.
The harness now starts each mode in its own empty directory.
A local four-file rerun passed every cache action with this fix.

Three additional reference conventions explain recorded differences.
In the fdu detection fixture, the Rust editor modeline in `script.inc` puts the file in
fdu’s Rust population, while scc omits it.
In Mathlib’s `scripts/grind_unused_lemmas.sh` line 56, a hash-prefixed line belongs to a
shell here-document.
The peers count it as a comment.
A minimal here-document confirmed that scc counts the hash line as a comment and a blank
body line as blank where fdu counts both as heredoc code.
In fdu’s `scripts/check-uv-version.test.mjs` line 15, Oxc confirms a blank outside a
template. The preceding return contains a quoted string inside a nested template.

The Metabrowser run also found a defect in fdu itself.
On line 39 of the pinned Mermaid `chunk-SVHOGJPR.mjs`, the apparent block comment is raw
text in a nested template.
The three-line reduction has three code lines according to the Oxc parse.
Published fdu 0.7.0 reports two code lines and one comment (`fdu-x189`). The other
vendor windows still need individual attribution before this corpus passes.

## Still to Do

- [x] Build the exact candidate and run the peer, cache, and wheel comparisons on the
  pinned trees. Retain the first run’s results.
- [ ] Rerun the full check with isolated cache histories and the additional attribution
  rules.
- [ ] Correct nested-template lexing and investigate the other unexplained JavaScript
  vendor windows. Confirm or revise the proposed margins against the next recorded runs.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
