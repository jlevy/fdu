# fdu Output Design

## Purpose

A reader should immediately distinguish measured results, missing information, actions,
and execution cost.
Keep the output concise without removing the facts needed to debug an
unexpected result. This contract applies to the CLI, installed wheel, Python report
rendering, and watch reports.

The implementation rules are documented beside
[the shared renderer](../../../crates/fdu-core/src/report_format.rs),
[the diagnostic collector](../../../crates/fdu-core/src/report_format/report_epilogue.rs),
and `write_report_diagnostics` in [the CLI](../../../crates/fdu/src/cli.rs).
Keep those comments and this guide consistent.

## Row Styling

Human output calls the classification `gitignored` and its complement `non-gitignored`.
This describes gitignore matching, not whether the run skipped files.
The CLI keeps `--ignored` and structured field names remain unchanged.

Names that use cyan are bright cyan and bold, except directories whose own path is
gitignored directly or through a gitignored ancestor: those use regular cyan without
bold. Containing gitignored files alone does not change a directory name; file-name
colors are unchanged.
Names shown in white or gray retain those colors.
Directory names have a gray trailing `/`, except `.` and `..`; regular file names do
not. Path and structured formats keep their original path values.
Sizes of at least 1 GiB are bold, including gray parenthetical sizes and performance
details. The threshold uses exact bytes, before rounding.
Zero sizes such as `0 B` are gray.
Other smaller sizes and file counts use the ordinary foreground color.
Percentages below 1% are gray, using the exact ratio before rounding.
These styles apply wherever human output presents those values, with one addition: the
tree’s size column, and only it, is colored by magnitude, after kash’s file listings
with the tiers moved up to trees whose totals run to terabytes.

| Tree size | Style |
| --- | --- |
| Under 16 KiB, zero included | Gray |
| 16 KiB to under 1 MiB | Blue |
| 1 MiB to under 1 GiB | Ordinary foreground, as before |
| 1 GiB to under 100 GiB | Bold bright green |
| 100 GiB and up | Bold yellow |

Every other size, including list rows, grouped views, parenthetical details, the
progress line, and cache status, keeps the rule above.
Size and age colors, like every style here, appear only when color is on; plain output
is unchanged. Tree rows put the share bar first, then the percentage of the selected
root, size, age, and indented filename.
Keep these columns aligned across directory, file, and remainder rows.

The age column sits between size and name, as `--long` puts age between size and path.
It is right-aligned to the widest age cell in its section, with two-space gutters on
either side, and its width is measured on visible text, so a gray cell pads like a plain
one. A row’s age is the newest time, on the report’s one clock (change time unless
`--time modified`), among the entries it counts, of any kind, never the report root’s
own time; [machine output](../../machine-output.md#tree-nodes) states the definition.
A known age is colored by recency, after kash’s file listings, on the same ladder that
picks its unit: under a minute bold bright red, under an hour bold yellow, under a day
bold bright green, under a display month bold cyan, under a display year blue, and older
gray. A time ahead of the reference takes the newest tier.
The age and size colors are the only styles the tree adds; every other cell keeps its
style, and `--long` and the other flat formats stay plain.
An age whose subtree was not listed in full is the gray word `unknown`, as `--long`
prints it, because a lower-bound maximum is not an age.
A row that counts no entry, such as an empty root, shows a gray `—`, as a missing
percentage does. The remainder row’s age cell is blank: it stands for rows the bounds
hid, most of which the folded one-shot tier counted without keeping a time, and its
parent row’s age already covers them.
A section with no rows has no age column.
There is no flag to hide it; `--bar-size 0` remains the only column control.
Write `attic/ 3,508 files (43 MiB gitignored)`: file counts are outside parentheses,
while embedded gitignored amounts are parenthesized and gray.
The gitignored amount is a subset already included in the row total, not additional
usage.
For example, `224 MiB ... (73 MiB gitignored)` means 224 MiB overall, including 73
MiB classified by `.gitignore` rules.
Secondary breakdowns follow the same convention, such as
`477,298 lines (439,949 nonblank, 37,349 blank)` with the parenthetical detail gray.
Apply these roles consistently across human report views.

## Grouped Rows

The grouped views (`types`, `families`, `languages`, `documents`, and `ages`) share one
row layout. A row’s first line holds its size, share, label, and file count.
Each further measure goes on its own line below, in a fixed order: lines with their
breakdown, words with pages, the generated and vendored counts, then each coverage
reason other than analyzed.
A continuation line leaves the size, share, and label columns blank and starts two
columns right of the file count, so it reads as a breakdown of that tally:

```text
    39 MiB   77.6%  rst                4,064 files
                                         834,425 lines (633,499 nonblank, 200,926 blank)
                                         4,390,955 words (17,563.8 pages)
   5.0 MiB   12.8%  xml                130 files
                                         84,380 lines (82,696 nonblank, 1,684 blank)
                                         723,951 words (2,895.8 pages)
```

A row with only a file count stays on one line.
The count of documentation files, those under a `doc`, `docs`, or `documentation`
directory or named like a README, CHANGELOG, or CONTRIBUTING file, is in machine output
only (`detection.flags.documentation`): in DOCUMENTS nearly every file is one, and a
line under a document row would read as a measure of the documents themselves.
Stacking makes a row as wide as its widest measure rather than all of them together.
On one line, the Linux kernel’s DOCUMENTS rows reached 154 columns; stacked, the
standard output of its `--view code,documents` report is at most 88 columns wide.
The `perf:` line on standard error is about 210 columns.
Every continuation in a section starts at one column, because the label column is padded
to the section’s widest label.
The code overview is a table with a column per measure, so neither its rows nor its
TOTAL row stack; the grouped views print no total row in text.
Stacking is human output only: machine formats keep one record per row.
In `ages` the label is the band (`under 1h`, `1h to 1d`, … `over 3y`), newest first in a
fixed order rather than by size, and text leaves empty bands out; machine output keeps
every band.

## Volume Rows

Each filesystem in `volumes` is three lines on every platform, whatever is known of it:

```text
   251 GiB   96% in use  .  (ext2/3/4)
                         10 GiB available
                         318 MiB counted by this report
   unknown               trig
                         capacity unknown: the walk did not list this directory
                         0 B counted by this report
```

The first line holds the capacity, the share in use, the path where the report entered
the filesystem, named as every view names its rows (`.` for a root, after its label over
several roots), and the filesystem’s type, gray, in parentheses.
The second line gives the available space, followed on an APFS, btrfs, or ZFS row by
`, shared with the other volumes of its pool`, gray.
The third gives what this report counted there.
Unlike a grouped row’s, the continuation lines are not a breakdown of the first: each is
its own fact about the filesystem, and no line adds to another row’s, which is why the
section has no total.
Where capacity is unknown, the capacity cell reads `unknown`, gray, the share cell is
empty, and the second line gives the reason; a share of a zero-sized filesystem reads
`—`, as every undefined share does.
The layout never varies, so a golden pins it with named patterns for the host’s values.

## Content Reports and Names

Analyzer names describe measurements (`lines`, `code`, `words`); view names identify the
population or grouping (`families`, `code`, `documents`). Multi-view headers use the
uppercase view name.
Metric labels belong in table columns or in a note naming the percentage’s denominator,
so document-word percentages cannot be mistaken for byte percentages.
A single view’s note names the measure alone; beside other views it names every non-byte
denominator with its sections, the code table’s included, so no table borrows another’s,
and a section it does not name shares bytes.
Sections that share a denominator are listed under it once, in first-seen order
(`code lines (CODE, LANGUAGES)`):

```text
note: percentages are shares of code lines (CODE, LANGUAGES), document words (DOCUMENTS)
```

Display-limit notes name their section the same way (`2 rows below min share in TYPES`),
but each section keeps its own entry, so equal counts in different views stay distinct
and are not read as one sum.
See the [analysis mapping](../../usage.md#measurements-views-and-headers).
The mapping reads both ways for the two views with no metadata meaning: `code` and
`documents` each request their analyzer, so `--view code,documents` is the one-flag form
of `--analyze code,words`, and the vocabulary split costs a reader nothing.
When analysis and views do not match, the epilogue names the remedy in the other
vocabulary, each as one note and one runnable tip:

```text
note: code analysis not shown by summary
tip: show it: --view code
note: full omits code, documents without analysis
tip: include them: --analyze all
```

Analysis is named analyzer by analyzer against what each selected view displays
(`ViewSpec::shows`), so analysis one view shows and another does not still gets a note,
and its tip keeps the caller’s views and adds the ones that show the rest
(`note: code analysis not shown by documents`, `tip: show it: --view documents,code`).

The code overview is one table with aligned code-line, share, comment, blank,
analyzed-file, and language columns.
Primary cells in the TOTAL row are bold; parenthetical population details keep the
shared gray secondary role.
Each row and TOTAL show only the gitignored share, as in `(0 gitignored)`, because the
row value already includes it; the non-gitignored complement is never repeated.
An unknown share, from a `.gitignore` that could not be read or applied, is added only
when nonempty: `(20 gitignored, 10 unknown)`. TOTAL uses the complete selected
population, including rows hidden by display limits.
Unmeasured SLOC displays a dash, distinct from a measured zero.
File coverage states how much was analyzed.
Coverage context is a set of notes after the result, not lines below the table, and
totals are not repeated as a second report:

```text
note: 15 languages analyzed, gitignored files excluded
note: not analyzed: 2 unsupported
note: 22 files with unclassified type
```

Machine output preserves the existing code overview model.

## Number Formatting

Human integer counts use comma grouping consistently: `13,580 files`, `1,234 rules`, and
`205,709 files/s`. Reports, notes, progress, and performance use the shared
`human_count` formatter; its `human_count_u128` implementation also handles wide rate
calculations without losing precision.
This is the single policy point for future localization or ungrouped display.
Do not add grouping at individual call sites.
Human byte quantities use the shared binary size formatter (`B`, `KiB`, `MiB`, `GiB`,
and larger units), including cache-status rows, stale and leftover cache files, and
cleanup summaries. Colored sizes use `styled_bytes` so zero and large-size emphasis
cannot diverge between commands, except the tree size column: `tree_size_cell` applies
the magnitude tiers in [Row Styling](#row-styling).
Do not print grouped raw bytes in human output where a scaled size is intended.

Structured formats retain exact numeric byte values, and executable flag values retain
their parser syntax.
Durations, percentages, and scaled byte units keep their own precision rules.

Human ages use the one shared `human_age` formatter, in the tree’s age column and in
`--long`. It climbs one ladder, and each unit holds until the next one’s length:

| Age | Shown as |
| --- | --- |
| under 60 s | seconds, `42s` |
| under 60 min | minutes, `59m` |
| under 24 h | hours, `23h` |
| under 30.44 d | days, `30d` |
| under 365.25 d | months of 30.44 days, `11mo` |
| otherwise | years of 365.25 days, `3y` |

No cell reads `0mo` or `0y`, and an old tree reads `12y` rather than `4,382d`. The
amount is floored toward zero and signed: a future time reads `-5m`, and one less than a
second ahead reads `-0s`. Below a century a cell is at most four characters and a sign.
Months and years are display units only; the age grammar refuses them, because a window
needs a fixed length, and its refusal names the days the unit stands for.

## Streams and Categories

Formatted results belong on stdout.
Human diagnostics belong on stderr, including when stdout is redirected or contains
JSON, JSONL, YAML, paths, long rows, or an `--extract` `fdu.graph/1` stream.
A library renderer returns only the formatted result; notes, the report’s own warnings,
and tips are exposed separately for the caller to route.

The result itself holds only result rows, column headings, and multi-view section
headers.
Any other explanation (what a percentage measures, how much was analyzed, what a
display limit hid, how to see more) is a classified `note:` or `tip:` line after the
result, never an unprefixed line inside or above it.
A multi-view section header may carry its own row bound, as in `LANGUAGES (6 of 11)`; a
single-view report has no header, so its bound is a display-limit note.

Keep every line as short as its facts allow, and merge lines that say related things:
one note for what totals include, one for every display limit that hid something, and
one runnable tip that lifts them all.

Use short lines with these prefixes, without category headings or empty categories:

| Category | Meaning | Terminal style |
| --- | --- | --- |
| `note:` | Coverage, interpretation, and limitations of the result | Gray, not bold |
| `warn:` | An operation failed or could not complete, or nothing verified the answer; useful results may remain | Yellow, not bold |
| `tip:` | A specific action or option that changes the result or reveals more detail | Gray, not bold |
| `perf:` | Observed execution work and elapsed time | Gray, not bold |
| Error | A fatal or usage error, using the command’s established error rendering | Red and bold |

For a successful or partial report, emit notes, warnings, tips, then performance.
Performance closes a human text/tree report; machine and path formats do not add an
unsolicited performance footer.
Watch repaints have no final one-shot performance total.
Preserve failure exit status and diagnostic details when output fails or a background
cache save fails.

Add brief interpretation notes by default when the displayed facts can be misread:
gitignored values are included in totals, and directory totals already include their
descendants, hidden ones among them
(`note: totals include gitignored sizes and descendants`). Emit each clarification once
per report. `--quiet` (`-q`) suppresses notes, tips, performance lines, and transient
progress.
It preserves result stdout, warnings, errors, completeness and freshness facts,
and exit status. Machine reports keep their structured facts; quiet controls diagnostic
presentation.

A fact the reader must not miss is therefore a warning, not a note.
The one the engine owns marks an answer the snapshot gave without filesystem
verification, which only `--stale-ok` (Python `stale_ok`) requests.
It appears on every format, between notes and tips, and names the surface’s own option
for a fresh answer:

```text
warn: stale answer: served from the snapshot without filesystem verification; drop --stale-ok for a fresh answer
```

A verified answer, cold or warm, carries none.
The performance footer’s `cache only` restates the same fact as execution cost, and
quiet removes it, so it cannot be the marker.

The engine’s own notes follow the notes the epilogue derives from the result (what
totals include, what percentages measure, display limits), in this order where several
apply. Six belong to selection, time, ranking, and capacity:

1. Selection coverage, when a selection narrowed what the scan retained, or a time bound
   admitted everything: `note: selected 2,951 of 27,060 files, 704 MiB of 1.8 GiB`, or
   `note: selected all 2 files, 98 KiB`.
2. A `volumes` read given no capacity observation, which only a library caller can make:
   `note: capacity unknown: this read was given no capacity observation (pass what observe_volumes observed to the reader)`.
3. A filesystem entered at more than one path:
   `note: the filesystem at . was also entered at t1`, naming up to three others and
   counting more.
4. Files a change-time window or `ages` timed by modification, because their status
   change was not observed:
   `note: 3 files have no observed status change, so their modification time stands for their change time`.
5. A time sort beside rows that carry no time:
   `note: type and extension rows carry no time, so they keep size order`, ending
   `size order, reversed` under `--reverse`, which reverses those rows too.
6. Gitignored files `recent` passed over to rank them last with no sort chosen, when its
   row bound left any out that time alone would have shown before its last row:
   `note: gitignored files rank last: 2 newer not shown`, `older` under `--reverse`. The
   row-limit tip beside it already shows them.

One more follows them, for a tree that shows a directory it could not list in full below
its share threshold:
`note: incomplete subtrees remain visible below the size threshold`. A note that
explains an exception prints only where the result shows the exception.
A selection that gives that directory no row, a bound that hides the row, or a share
that reaches the threshold leaves nothing to explain, so the note is read from the
rendered rows, not from whether the scan listed everything.

Apply color using stderr’s terminal state for diagnostics and stdout’s terminal state
for results.
Honor the existing color option and `NO_COLOR`. Redirected streams are plain
by default; explicit forced color remains supported.
Machine data never contains ANSI escapes.

## Omitted Rows

Colored tree bars use green solid blocks (`█`) for non-gitignored usage, green
dark-shade blocks (`▓`) for gitignored usage, and dim green light-shade blocks (`░`) for
the unused width. Bars default to ten cells; `--bar-size` sets the width.
Zero or negative values hide the bar and its following gutter.
The filled width is rounded against the selected root, then its cells are divided by the
row’s gitignored proportion.
This keeps a predominantly gitignored one-cell bar shaded instead of losing that
population to independent rounding.
Whole cells are an approximation: numeric amounts are exact at their displayed
precision; increase `--bar-size` for finer resolution.
Widths above 4,096 are rejected before allocating the decorative bar.
Rust `RenderOptions.bar_size` and Python `Report.render(bar_size=...)` expose the same
rendering capability.
Machine formats ignore bar width.
Unknown ignore classification uses green `▒` blocks for unclassified usage rather than
claiming either population.
Uncolored bars retain their plain block glyphs.

Each tree has at most one remainder line below its selected root.
Only its `… and` prefix is gray; the file count uses normal foreground, and percentages
and sizes use the same styling as ordinary rows, including gray shares below 1%, gray
zero sizes, and bold sizes of at least 1 GiB. It uses the same bar, percentage, and size
columns as tree rows, with a blank age cell; its name column reads `… and N more files`.
The bar and percentage show the combined hidden share of the selected root.

```text
█░░░░░░░░░    12%     1.2 MiB         … and 12,345 more files
```

The size and recursive file count cover unlisted immediate branches of the selected
root.
A listed directory represents its entire recursive total, even when descendants are
not expanded; those descendants do not contribute again to the remainder.
For a complete tree, listed root-child totals plus the remainder equal the root total.
The root row provides context and is not subtracted from itself.
When no root children are listed, the remainder can equal the entire root.
Nested omission boundaries still explain display limits without inflating this summary.
Count regular files inside hidden directories, not just their directory roots.
A machine omission boundary’s `entries` field counts direct hidden roots (files or
directories); it is distinct from `files`. Unknown measurements remain `null` in
structured output. Text uses `unknown` in the size column and
`… and more files (count unknown)` for an unknown count.
An unknown hidden size has a blank bar and `—` percentage.
As with ordinary rows, percentages use the observed root total; partial scan diagnostics
remain essential when coverage is incomplete.

The core `TreeRemainder` model supplies every format.
JSON, JSONL, and YAML tree sections expose `remainder` with `files`, `bytes`,
`allocated`, and the applicable `reasons` in stable order.
`remainder: null` means all root branches are represented; descendants may still be
collapsed under listed directories.
The existing `limits` fields provide the corresponding bound values; per-node
`omissions` retain detailed boundaries for debugging.
The report schema has used this root-branch accounting for the remainder since
`fdu.report/10`.

Explain accounting and applicable bounds once at the end, then offer one remedy:

```text
note: totals include descendants
note: display limits: below 1% of root, depth 5
tip: show more: --min-share=0% --depth=all
```

The share threshold applies to individual entries against the selected root, not to the
combined hidden amount.
Grouped views list what a bound hid in the same note (`8 rows below min share`,
`2 of 15 rows shown`), and beside other views each count names its section
(`2 rows below min share in TYPES`). Collect bounds from actual omissions, deduplicate
across views, and never sum remainders across views whose contents may overlap.
The tip names each lifted bound once, in a fixed order, as one command line (or one
call’s keyword arguments on the Python surface).

### Several Roots

A tree over several roots has no single root row.
Its first row is `(total)`, the merged root rows, at depth zero with no trailing slash
and a full bar; each root follows one level in, named by its label (`docs/`, `/`, `.`),
then its own rows. Every share is of the total.
Each root’s remainder line sits below that root’s rows at its children’s depth, and the
root rows the row limit cut get one remainder line at the roots’ depth.
Under `--limit 0` there is no total row, and the one remainder line covers every root,
as it covers one root.
The age column is as wide as the widest cell of the whole section: the total row and
every root’s tree.

```text
██████████   100%      40 MiB     2m  (total) 1,212 files
██████░░░░    62%      25 MiB     2m    docs/ 496 files
█░░░░░░░░░    14%     5.4 MiB             … and 108 more files
████░░░░░░    38%      15 MiB     2m    src/ 716 files
```

Flat text, `paths`, and `long` print each path after its root’s label, `docs/guide.md`,
and a status warning names a path the same way.
The display-limit note says `below 1% of total`, and a zero total
`total size is zero, so shares are undefined`. The `perf:` line sums every root’s walk
and names each root’s tier when they differ: `cold scan (docs), cache only (src)`. The
progress line names the root being walked and its position, `src (2/3)`, eliding a long
label and keeping the position whole.

A complete recursive export is a normal use case:

```shell
fdu . --view tree --format json --full
```

`--full` expands to `--depth=all --breadth=all --limit=all --min-share=0%`. Explicit
bounds override the shorthand regardless of flag order.
It does not change selection, population, analysis, or scan scope.

On a fully readable tree with unrestricted discovery, this shows every directory and
regular file, keeps the same aggregate measurements, returns `remainder: null`, and
emits no omission notes or tips.
Display bounds do not control scan completeness: `--scan-depth`, unreadable directories,
and other discovery restrictions still apply.

## Progress Timer

Transient progress and `perf:` share elapsed-time formatting and rounding rules.
A gray `·` separates progress facts from elapsed time, including between the total size
and the timer. Progress uses one decimal place for seconds, such as `151.3 s`; the final
performance summary retains two decimals.
Neither switches to minute or hour notation.
Progress always displays seconds to the nearest tenth, including `0.5 s` for a subsecond
frame. The final summary retains adaptive subsecond units.

After more than five seconds, progress frames with walk counters append gray cumulative
throughput, for example `151.3 s (40,858 files/s, 1.400 GiB/s)`. Rates divide observed
file counts and the displayed size measure by actual elapsed time; GiB/s uses binary
gigabytes and describes represented filesystem usage, not content read or physical
device throughput. Rates stay hidden through five seconds and in phases without walk
facts. Narrow terminals may omit rates to preserve the main progress facts.

Progress waits 500 ms before its first frame and redraws at most ten times per second.
The timer and rates use already available progress counters; rendering does not add
filesystem traversal or per-file work.

## Performance Summary

Start with elapsed wall-clock time, followed by work and throughput:

```text
perf: took 66.0 ms to walk 13,580 files (225 MiB) at 205,757 files/s (3.329 GiB/s); 675 gitignore rules (44 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
```

Use parentheses for associated quantities, such as bytes after a file count and ignore
files after their rule count.
Slashes belong only in rate units.
Total rates use the same wall-clock sample as the displayed duration; GiB/s describes
represented file size, not measured storage bandwidth.
Content-read rates describe bytes actually read.
When ignore rules were not read, say `gitignore not read` rather than presenting zero as
an observed count.

## Useful Diagnostics

Keep each diagnostic self-contained: identify what happened, where it happened, and the
relevant cause or limit.
Put a path and the operating-system error on the same warning line where available.
Keep facts separate from suggestions.

```text
note: ignore classification incomplete: 1 ignore file not applied (1 with a line over the 16 KiB line limit); affected: vendor
warn: vendor/private: Permission denied
tip: apply refused ignore files: raise --gitignore-line-limit above 16 KiB, or set it to all
```

Bound path lists and retained error details, stating how many were omitted.
When a structured format contains additional retained detail, suggest the exact existing
format option. Do not invent a verbose flag, promise unretained detail, or imply that
rerunning will necessarily resolve a permission or filesystem failure.

A refused ignore file makes classification incomplete; it does not by itself make size
measurements inaccurate.
Preserve that distinction in the note and structured result.
Name an ignore file by its directory in a note, and by the path git opens,
`<dir>/.gitignore`, in structured output, whichever spelling a case-insensitive volume
stores: one directory’s rules then read the same on every route and every platform.
A display limit hides rows but does not reduce totals or filesystem work.

## Ownership and Enforcement

The engine owns facts, display omissions, actionable suggestions, and the warnings that
describe the answer itself (`report_warnings`, Python `Report.warnings`). Diagnostic
categories are explicit values; frontends do not recover them by parsing rendered text.
Surface vocabulary supplies option names, so Python suggestions name Python arguments.
The CLI adds run telemetry and operational warnings, then routes each category to
stderr.

Use one shared golden corpus for CLI and installed Python results.
Expected stdout and stderr are recorded separately.
Preserve portable timestamp, allocation, and rate patterns; inspect golden changes
rather than accepting host-specific recordings.

Focused tests enforce tree-column alignment, exact omitted sizes, missing-size wording,
one tip naming each applicable bound once, category ordering, terminal color roles,
stdout/stderr separation, clean machine parsing, and unchanged partial-result exit
status. Include multiple directories and multiple views so deduplication is exercised.

Validation belongs to the existing golden, parity, terminal, and full `make check`
gates.
A formatting change is not allowed to weaken the assertions about measured results
or to classify unexplained Python/CLI differences as harmless telemetry.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
