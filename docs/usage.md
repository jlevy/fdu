# Using fdu

fdu scans a directory tree, or several as one report, and can answer several questions
about it: directory sizes, totals, recent or large files, how the space divides by age,
how full the disk is, file kinds and languages, physical lines, standard lines of code,
and prose volume. The command keeps the scan, analysis, selection, and presentation
choices separate so each option has one meaning.

## Start with the Current Directory

```shell
fdu .
```

This is the default report:

- `list` view in `tree` format
- allocated filesystem bytes
- largest entries first
- up to five entry levels, including significant file leaves
- entries contributing at least 1% of the selected root size
- no breadth or section-row cap
- metadata only; regular file bodies are not opened
- hidden and ignored entries included

fdu reads per-directory `.gitignore` files by default so it can annotate ignored byte
shares. Reading the rules does not exclude the entries they match.

For lines of code by language and words by document type, from one scan:

```shell
fdu . --view=code,documents
```

`code` and `documents` are the views that read file contents: naming either runs the
analyzer it shows, so `--view=code` or `--view=documents` gives one report alone.
Every other view is metadata-only.

These commands cover the other common questions:

```shell
fdu . --ignored=exclude
fdu . --view=summary
fdu . --view=languages
fdu . --view=families,types,extensions
fdu . --view=recent --limit=10
```

`--analyze` is the extra control for analysis a view does not imply, such as code lines
in the language rows or physical lines across every language:

```shell
fdu . --analyze=code --view=languages
fdu . --analyze=lines --view=languages
```

## Report on Several Paths

```shell
fdu docs src
```

Several paths are one report: what `fdu docs` and `fdu src` would answer, added.
Sizes, counts, rows, shares, and display bounds are taken over every root together,
once, so `--limit 20` is twenty rows of the union and a 1% share is 1% of the total.

```console
$ fdu docs src
██████████   100%      40 MiB     2m  (total) 1,212 files
██████░░░░    62%      25 MiB     2m    docs/ 496 files
███░░░░░░░    28%      11 MiB     4d      experiments/ 312 files
████░░░░░░    38%      15 MiB     2m    src/ 716 files
```

- The tree starts with a `(total)` row, then each root as a row named by how it was
  given, whatever its share; `--depth` counts below each root, and `--breadth` never
  hides one. Roots are ordered as rows are, by size unless `--sort` says otherwise.
- A root row’s age never counts the root’s own time, as one root’s never does, so the
  `docs` row reads what `fdu docs` shows at its root; `fdu .` can show a younger
  `docs/`, whose own time it counts.
  The total’s age is the newest of the roots’.
- Flat listings print each path after its root’s label, as `find docs src` does:
  `docs/guide.md`.
- Each root reads its own `.gitignore` files, as it would alone; a rule in a shared
  parent applies to neither.
- Globs containing `/`, and the documentation and vendored classification, read each
  root’s own relative paths, not the labelled text: over `fdu docs src`,
  `--exclude 'project/**'` excludes `docs/project`, while `--exclude 'docs/**'` excludes
  nothing, since neither root holds a `docs` directory.
  A file at the top of `docs` is not classified as documentation, as it is not when
  `docs` is scanned alone.
- Every PATH is a directory: `fdu *` stops at the first file it meets, and `fdu */`
  names only the directories here.
  `fdu */` is refused in its turn where one directory here is a symlink to another, as a
  Linux virtualenv’s `lib64 -> lib` is (`lib64 is the same directory as lib`): name the
  directories without the link, `fdu bin include lib`, or walk their parent once, as
  below.
- A root equal to or inside another is refused, naming both, since its paths would count
  twice: `fdu src src/core` exits 2. Before any walk the check compares canonical paths,
  which sees through a symlink, and on Unix device and inode numbers, which sees a root
  whose own path runs through an alias of another (`/Users/me` beside
  `/System/Volumes/Data/Users` on macOS). A root that is itself an alias into another
  root’s tree, such as a bind mount, or `/usr/local` beside `/System/Volumes/Data` on
  macOS, is found on Unix when the walk of the other root enters it, and the report is
  refused then, also with exit status 2; a walk that stops above it, at `--scan-depth`
  or at a filesystem boundary under `--one-filesystem`, counted nothing twice and is not
  refused. Windows compares canonical paths only, so an alias such as a `subst` drive
  goes unnoticed there.
  The check before the walk is conservative: `fdu / /mnt/usb --one-filesystem` is
  refused although the walk would not have entered the second.
- Each root is walked separately, and every walk pays a fixed cost however little it
  holds, so many small roots can be slower than one walk of their parent.
  With at least eight roots for each worker, small roots share the workers, one each.
  A root that proves too large for one worker, past 256 entries or a megabyte of content
  to analyze, is set aside once that much is read, and walked afterwards with all of
  them; once more roots have been set aside than finished, or one for each worker in a
  row, the rest are walked one after another as with fewer roots.
  With `--ignored` other than `include` and no analysis, the roots are always walked one
  after another. The answer never depends on any of this.
  To see every entry here one level down in one walk, use
  `fdu --depth 1 --min-share 0% .`, which also counts hidden entries and the files here,
  both of which `*/` leaves out, and does not walk the target of a symlink here, which
  `*/` names as a root.
- Each root’s snapshot lives where that root’s own would, under one cache directory, and
  none is written until every root has been walked.
- `--watch`, `--cache-status`, and `--cache-clear` take one PATH.

Machine formats keep every path relative to its root and say which root it is under
([machine output](machine-output.md#several-roots)). Python takes a sequence:
`fdu.report(["docs", "src"])`.

## Choose a View

`--view` is a comma-separated list.
Multiple views share one scan and one requested content analysis; they do not cause
repeated filesystem walks.

| View | Answer |
| --- | --- |
| `list` | Matching entries; directory tree by default, flat paths or details on request |
| `tree` | The directory hierarchy, in structured output too |
| `summary` | One total for the selected tree |
| `ages` | The selected regular files in nine age bands on the report’s clock, newest first; the bands add up to `summary` |
| `volumes` | Each filesystem the report touches: capacity, share in use, available space, and what the report counted there |
| `families` | Broad code, prose, markup, data, binary, and unknown groups |
| `types` | Detected file types |
| `extensions` | Raw filename extensions; extensionless names use `(none)` |
| `languages` | Programming languages, metadata-only unless code analysis is enabled |
| `code` | Source-line overview, language and population totals, and coverage; runs code analysis |
| `documents` | Words and pages by document format; runs words analysis |
| `largest` | Twenty largest regular files by default |
| `recent` | Twenty most recently changed regular files by default; with no `--sort`, gitignored ones ranked last |
| `files` | Every selected entry in name order |
| `full` | Every applicable view but `list`, `files`, and `volumes` |

`largest` is a preset over `files`, `files --sort size --limit 20` restricted to regular
files. `--sort` is strict: an explicit key gives exactly that order on every view,
`recent` included. `--limit` overrides both views’ defaults.
Use `--limit=all` where a bounded view should print every row.

`recent` is a heuristic ranked view for what you changed lately: with no `--sort`, it
fills its rows with files no rule ignores before gitignored ones, because installing
dependencies writes thousands of files at once and time alone would answer with them.
It shows the rows it chose newest first, or oldest first under `--reverse`, so an
ignored file that fills a row sits among the others by its time.
When that passed over newer gitignored files, a note counts them
(`note: gitignored files rank last: 2 newer not shown`) and machine output gives the
count as `ignored_demoted`. `--ignored=include|exclude|only` still chooses which files
it ranks, and `--no-gitignore` or `--sort=time` gives time order alone.
`--depth` limits reported tree levels, not scan depth; `--scan-depth` limits what can be
scanned and therefore changes the cache scope.

Numeric content sorts such as `--sort=code_lines` require their analyzer.
Use `files`, `list`, `tree`, or a metric grouping such as `languages` or `code` for
these rankings. `extensions` groups metadata only and rejects content-metric sorts.
`--sort=time` orders tree, list, `files`, `largest`, `recent`, and `code` rows newest
first. `types`, `extensions`, `families`, `languages`, and `documents` rows carry no
time: beside a view that has one, as in `--view full`, they keep size order and a note
says so. `summary`, `ages`, and `volumes` have a fixed order, which no sort changes.
With only these views, the sort is refused.
The Code overview shows combined language totals; each row’s gitignored contribution
follows in gray parentheses, such as `(0 gitignored)`, with an unknown contribution
added only when some `.gitignore` could not be read or applied.

Sizes use allocated bytes by default.
Add `--size=apparent` for logical file lengths.

Each row of a grouped view (`families`, `types`, `languages`, or `documents`) shows a
size, a percentage, a label, and a file count.
Any further measure, such as lines, words, files detected as generated or vendored, or
files not analyzed and why, is a line of its own indented under the file count.
Structured formats also count each row’s documentation files: those under a `doc`,
`docs`, or `documentation` directory, or named like a README, CHANGELOG, or CONTRIBUTING
file.

The percentage column in grouped views normally shows byte share.
When code analysis is shown by language, it shows code-line share instead.
In `documents`, it shows document-word share.
Text output labels those two non-byte denominators; machine output always carries the
exact `share_metric`, numerator, and denominator.
The denominator is the sum of every row’s value before display bounds, so unbounded rows
add up to 100%, within display rounding.

## Choose a Format

The default output is the directory tree: `fdu .`, `fdu . --view list`, and
`fdu . --format tree` print the same bounded directory roll-ups.
Significant files appear as leaves alongside directory totals.
Each tree row shows a share bar, percentage of the selected root, size, age, then its
indented name. The single remainder row, when present, uses those same columns for
unlisted root branches, with a blank age, and ends `… and N more files`. A listed
directory already represents its entire subtree, even when descendants are not expanded.
Listed root branches plus the remainder account for the root total.
Unknown quantities are labeled unknown rather than estimated.
`--bar-size=20` widens the bar; `--bar-size=0` or a negative value hides it.
The default is 10 characters.
This affects human trees only.

A row’s age is how long ago anything it counts last changed: the newest time among its
own entry and every entry beneath it that it counts, files, directories, and symlinks
alike, so deleting or renaming a file makes its directory young and a freshly installed
tree reads as new even when its files keep archive times.
The time is the report’s one clock, change time unless `--time=modified` says otherwise
([below](#select-entries)). The scan root’s own time does not count.
With no filter, a directory’s age in the tree is its age in `--long`; under a filter,
each row ages only what it counts, so `--kind file --before 365d` never shows a row aged
`3d`. An age is `unknown` where part of the subtree was not listed, and `—` on a row
that counts nothing.
`--sort time` orders tree rows by this age.
Ages read in seconds, minutes, hours, days, months of 30.44 days (`mo`), and years of
365.25 days (`y`), floored, so `11mo` is under a year.
Time bounds take days, since a month has no fixed length: `--before 60d`, not `2mo`.

| Format | List output |
| --- | --- |
| `tree` or `--tree` | Directories and significant files; default depth 5 and 1% of selected root size |
| `paths` | Every matching path, safely escaped, one per line |
| `long` or `--long` | Every match with its size (allocated unless `--size` says otherwise), age, and path |
| `json`, `jsonl`, `yaml` | Structured matching entries with exact metrics and bounds |
| `text` | Automatic human presentation: tree for List, tables for grouped views |

Flat lists use size-descending order with deterministic path ties; `--sort name` gives
an alphabetic inventory.
`--sort time --reverse` puts oldest entries first.
`--limit N` caps data rows per section, including the root in a tree.
`--breadth N` caps immediate children per directory.
Both default to `all`, except that `largest` and `recent` show 20 rows.
`--type-mix N` breaks every directory row of a list or tree into its N leading file
types and an exact remainder, in machine output only.
Type mix is off by default.
See [Row Measures](machine-output.md#row-measures).
`--depth all` expands all levels and `--min-share 0%` admits all sizes.
Display bounds compose and leave aggregate measurements unchanged.
On a partial scan, verified small files and complete subtrees still obey the share
threshold against the observed root total.
Incomplete subtrees remain visible because their unseen contents could be significant;
where the tree shows one below the threshold, a note explains this exception.
An unrelated scan error does not disable pruning.

Shares compare exact values against the selected root total, including threshold
equality. A child at 1% of its parent but below 1% of the root is hidden by the default.
Omission rows name share, breadth, depth, or row limits; they do not consume data rows.
`--limit 0` shows no data rows, while `--depth 0` shows only the root.
Explicit hierarchy controls require a hierarchical view; `--scan-depth` independently
limits discovery. Paths and Long omit the performance footer; bounds, rule coverage,
stale-answer status, and watch invalidations are reported on stderr.
Paths is a lossy line-oriented listing: control characters are escaped so one row stays
one line, undecodable bytes become U+FFFD, and every other character, the platform
separator and a literal backslash included, is written verbatim.
Use machine output for exact native path identity when names contain undecodable bytes.

Tree, Paths, and Long require one compatible list view; grouped/mixed views and Full
accept automatic Text and machine formats.
Largest/recent keep regular-file ranking and support Paths and Long; use List with Tree
for directory roll-ups.
Conflicting format flags are usage errors.
Files keeps name ordering in flat formats; explicit Tree uses tree ordering.
The Tree view keeps its structured hierarchy output; explicit Paths/Long overrides it.
Full keeps its bounded digest and does not acquire an unbounded listing.

## Select Entries

Selection changes which retained entries contribute to a report.
It does not narrow the scan or cache scope.

Useful selections include:

```shell
fdu . --include='*.{rs,toml}'
fdu . --exclude='target/**'
fdu . --min-size=10MiB --max-size=1GiB
fdu . --subtree=crates/fdu-core --view=summary
fdu . --view=extensions --extension-level=logical
fdu . --kind=file --since=1h --view=files --sort=time
fdu . --kind=file --view=largest
```

`--max-size` caps apparent or allocated size symmetrically with `--min-size`.
`--subtree PATH` restricts selection to descendants of a root-relative directory while
keeping the root’s `.gitignore` scope intact (`src` never matches `src-old`).
`--extension-level raw|logical|canonical` selects how `--view extensions` groups
extensions (raw final suffix, multi-part logical extension such as `.tar.gz` or
`.v2.zip`, or registry canonical extension).
Embedded Rust and Python callers also compose `Filter` directly with ancestor-name,
basename/extension, registry `kind_ids`/`family_ids`/`group_ids`, `directory_metrics`,
and opt-in `include_ignored_from` provenance.

Quote glob patterns so the shell does not expand them before fdu sees them.
`--since` is inclusive and `--before` exclusive.
Releases before 0.6.0 spelled them `--modified-since` and `--modified-before`, and the
time sort `--sort mtime`; each is refused with its replacement named.
Size and time bounds test a directory’s eligible subtree, not its inode, and a directory
they match covers its contents in aggregate views.
Without `--kind`, `fdu . --since 7d` therefore lists every directory with activity this
week at its full size beside the files that changed, and `--view summary` counts
everything inside those directories; `--kind file` asks only for the files.

Every time a report reads is on one clock: its window, `--sort=time`, the tree’s age
column, `recent`, `ages`, and every row’s age.
By default it is **change time**, the newer of an entry’s modification time and its
status change time (`ctime`), which the operating system sets whenever the entry’s data
or metadata is written.
`--time=modified` reads **modification time** instead: content age, as `ls -l` shows.

| Question | Change time (default) | Modification time (`--time=modified`) |
| --- | --- | --- |
| What is new since yesterday? | Can over-include: a `chmod` looks new | Omits copies, extractions, and restores that keep old times |
| What is old enough to delete? | Holds back: a just-restored backup is not called stale | Calls a just-arrived copy of old content stale |

Change time is the default because both of its errors are the safe ones.
Use `--time=modified` after a bulk `chmod -R`, `chown -R`, or SELinux relabel, or a sync
client writing extended attributes, has moved every status change at once, or to compare
with `ls -l`.

Use it too in a tree whose files are hard-linked from elsewhere.
A link count is the file’s own metadata, so making or removing a hard link to a file
anywhere moves the change time of every other name it has.
Package managers that install by linking from a shared store do that on every install
and removal: `uv` on Linux and Windows, `pnpm` where the filesystem has no reflinks.
So do `cp -l` and `git clone --local`. Measured with `uv` 0.12.1 on ext4: after it
installed the same two packages into a second environment, 26 files (632 KiB) of the
first read as written since, and under `--time=modified` none did.
A watch, or an opened root that observes, reads a file’s change time again only where an
event names it: a link made outside the tree sends no event, and one made inside updates
the name it made, not the file’s other names.
Those keep their old change time until something reads them again, a change to them, a
refresh, or a new run, which reads them all.

### Find What Was Written Recently

When free space drops, look for the data written since it was last fine.
fdu keeps no history of past sizes, but every file records when it last changed, so one
scan with no saved state finds what was written in a window:

```shell
fdu ~ --kind=file --since=24h --view=tree,summary,largest
```

One walk answers three questions: the folders, largest first, their total, and the 20
largest files. Asked as three commands, each would walk the tree again.

The window reads change time, so it catches data that arrived carrying an older
modification time. `cp -p`, `rsync -a`, Finder and Explorer copies, `mv` from another
filesystem, and archive extraction keep the source’s modification times, downloads can
take the server’s (wget does by default), and Cargo stamps its extracted crate sources
with a fixed 2006 time: after a Cargo build that extracted 2,460 files (31 MiB),
`--since=2h` by modification time found only Cargo’s empty `.cargo-ok` markers, and by
change time found all of them.
Machine list rows carry both raw clocks, `mtime_ns` and `changed_ns`, so such arrivals
are the rows whose `changed_ns` is recent and whose `mtime_ns` is old.

Keep `--kind=file`, for the reason above: without it, a directory with any activity in
the window is admitted at its full size, and at home-folder scale nearly every top-level
directory has some activity in a day.
With it, each folder counts only the files written in the window.
The root row’s 100% is their total, not the tree’s; a `note: selected … of …` line says
how much of the scanned tree that is, and `note: selected all 2 files, 98 KiB` says a
window selected everything, which without `--kind file` it often does.
With `--kind=file` it means every file in the tree was written inside the window, so the
window separates nothing.
Narrow it, as in `--since=1h`, or read [`--view=ages`](#see-when-the-space-arrived),
whose `under 1h` and `1h to 1d` rows show when within the day the data arrived.

Leave `--min-size` off this question.
Growth is often many small files, and a size bound drops each of them from every
folder’s row and from the total.

A relative bound such as `24h` resolves once, at the report’s instant, which is taken
before the walk begins, so the same command run later asks about a different window.
To ask about one window again, or to compare two runs, give both bounds as RFC 3339
instants:

```shell
fdu ~ --kind=file --since=2026-11-11T08:00:00Z --before=2026-11-12T08:00:00Z
```

A window with no upper bound also admits files written while the walk runs;
`--before=now` leaves them out.

The result is data written in the window, not net growth:

- A file written in the window counts at its full size, so a 1 MB append to a 10 GB file
  counts 10 GB. The total is an upper bound on the growth those files caused.
- Deleted files are not in the walk, and a file that shrank counts at its new size, so
  space freed in the window is not subtracted and the total can exceed the space lost.
- A `chmod` or `chown` changes a file without growing it, so such a file counts too;
  after a bulk one, `--time=modified` reads content age instead.
  So does a file another name of which was linked or unlinked, which a `uv` or `pnpm`
  install elsewhere does to every file it shares with this tree.
- A file whose status change was not observed is timed by its modification time, a lower
  bound of its change time.
  On Windows, fdu reads change time from each entry’s own handle, so a file it could
  list but not open, such as a locked system file, has none.
  When a window or `ages` counted such a file, a note says how many:
  `note: 3 files have no observed status change, so their modification time stands for their change time`.
- Rows overlap: a folder’s row includes its subfolders, so rows do not add up.
  The root row and `--view=summary` give the total.
- Allocated bytes are counted per path.
  A file with several hard links counts at each of them, and clones can share blocks, so
  the total can exceed the space the writes took; see
  [Allocation and Shared Files](#allocation-and-shared-files).
- Space outside the scanned paths, in filesystem snapshots, or in deleted files that a
  process still holds open is in no walk.
  `df` reports the volume’s free space; fdu reports what the scanned tree holds.

`--sort=time` and `--view=recent` order rows by the same clock, newest first.

The walk reads every entry’s metadata once and needs no cache.
A home folder can hold millions of entries and take minutes, so start where growth is
likely: the project, `~/.cache`, `~/Library/Caches`, agent state such as `~/.claude` and
`~/.codex`, and the temporary directory, as several paths in one report if they do not
overlap.

One walk can answer many questions.
On the command line, add `--cache=on` to the first command, which leaves a snapshot of
the whole tree, and `--stale-ok` to each later one.
`DIR` below is a placeholder for a directory of your own:

```shell
fdu ~/.cache --cache=on --cache-dir=DIR --kind=file --since=24h --view=tree,summary,largest
fdu ~/.cache --stale-ok --cache-dir=DIR --kind=file --since=2026-11-11T08:00:00Z --before=2026-11-11T20:00:00Z
fdu ~/.cache --stale-ok --cache-dir=DIR --kind=dir --include=node_modules --long
```

`--stale-ok` answers any kind, window, or metadata view from the snapshot without
walking, and labels the answer stale, as [Understand the Cache](#understand-the-cache)
describes. Keep the path and the six Scope options (`--scan-depth`, `--one-filesystem`,
`--gitignore-budget`, `--gitignore-line-limit`, `--no-gitignore`, and `--ignored`) as
the first command had them: a snapshot answers its own scope, with the one exception
described under [Select by `.gitignore`](#select-by-gitignore).
Give the later windows absolute bounds, because a relative bound is measured from each
command’s own instant, not from the walk.

Give every command the same `DIR`: one you can write to, outside the scanned path.
The default, `~/.cache/fdu` on macOS and Linux and `%LOCALAPPDATA%/fdu` on Windows, is
inside `~`, and on macOS and Linux inside `~/.cache`: a snapshot left there is itself a
file written in the window, and the next fresh report of a path that holds it counts it.
A snapshot holds a record for every entry, about 57 bytes plus the entry’s name.
Measured on Linux, that is 72 bytes an entry on `/usr` (6.7 MiB for 97,602 entries,
whose names average 15 bytes) and 121 where names are 64-character hashes, as in a
content-addressed cache (2.3 MiB for 20,100 entries).
At those rates a tree of five million entries leaves about 340 to 580 MiB, so put the
directory on another volume when this one is nearly full, which is the usual reason for
asking.

In Python, scan the tree once and query the index; `fdu.scan` reads and writes no cache:

```python
from pathlib import Path

import fdu

index = fdu.scan(Path.home() / ".cache")
for window in ("1h", "24h", "7d"):
    report = index.report(
        fdu.Query(
            views=(fdu.View.SUMMARY,),
            selection=fdu.Selection(kinds=(fdu.EntryKind.FILE,), since=window),
        )
    )
    summary = report.sections[0].summary
    print(window, summary.files, summary.allocated)
```

Exact net change, with deletions, needs a report saved before the window began; the
[checkpoint design](project/specs/active/plan-2026-09-13-fdu-disk-usage-checkpoints.md#interim-workflow)
describes saving one, with the disk’s free space in the same file, and comparing it with
a later one. `--view ages` and `--view volumes`, below, profile every window at once and
put the disk’s free space beside the tree; the
[recent growth design](project/specs/active/plan-2026-11-08-fdu-recent-growth-and-volumes.md)
records how they were chosen.

### See When the Space Arrived

`--view ages` profiles the selected files by age, every window from one scan:

```shell
fdu ~ --view=ages
fdu ~ --view=tree,ages --kind=file --since=7d
```

On a Linux build container, during a day of Rust builds whose output is gitignored,
`fdu / --one-filesystem --view=ages` printed:

```text
   7.7 GiB   18.9%  under 1h     9,004 files (7.7 GiB gitignored)
    25 GiB   61.0%  1h to 1d     93,255 files (18 GiB gitignored)
   3.8 GiB    9.4%  7d to 30d    61,112 files (768 MiB gitignored)
   984 MiB    2.3%  30d to 90d   12,810 files
   551 MiB    1.3%  90d to 1y    7,147 files
   2.0 GiB    5.1%  1y to 3y     54,225 files (66 MiB gitignored)
   848 MiB    2.0%  over 3y      37,542 files (24 KiB gitignored)
```

The bands are fixed: `future`, `under 1h`, `1h to 1d`, `1d to 7d`, `7d to 30d`,
`30d to 90d`, `90d to 1y`, `1y to 3y`, and `over 3y`. A year is 365.25 days, as in the
tree’s age column.
`future` holds a time at or after the report’s instant, which is taken
before the walk begins, so a file written while the walk runs is in it too, beside one
dated ahead of the clock.
The rows add up to what `--view=summary` reports for the selection, whatever it is.
Where the selection admits files alone (no filter, an ignored state, `--exclude`,
`--kind=file`, or `--include` patterns no directory matches), each row is also what
`--kind=file` with the window it names selects, over the same selection, clock, and
instant: `--kind=file --since=24h --before=1h` for `1h to 1d`. A size, pattern, or kind
that a directory satisfies admits everything inside it, in the bands as in `summary`,
where the window with `--kind=file` would test each file alone.
Without `--kind=file`, a window admits whole directories with activity in it, which the
bands never do. An entry exactly on an edge falls in the newer band.
Text leaves empty bands out; JSON keeps every band, with its edges as ages
(`since_age_ns`, `before_age_ns`) and as instants (`since_ns`, `before_ns`, `since_at`,
`before_at`), its `files`, `bytes`, `allocated`, and `ignored` tallies, and a
`cumulative` tally of it and every newer band, which answers “how much changed within 30
days?” without adding rows.

The view is metadata only and composes with every selection: `--include='*.log'`
profiles the logs, `--ignored=only` the gitignored files, and
`--kind=dir --include=node_modules` the contents of every `node_modules`. Beside a tree,
the bands and the tree’s age column read the same clock, so a directory copied in
minutes ago is minutes old in both, and `--time=modified` dates both by content.
A `--watch` repaint measures the bands from its own instant, and a watch repaints when
the tree changes, so a file moves to an older band at the next repaint, and in an idle
tree keeps its band until something else changes.

### See How Full the Disk Is

`--view volumes` puts the disk beside the tree: each filesystem the report touches, its
capacity, the share in use, what is available, and what this report counted there.

```shell
fdu ~ --view=volumes
fdu ~ --view=volumes --scan-depth=0     # capacity alone, walking nothing
fdu ~ --view=tree,volumes               # where the space is, and how much is left
```

On a Linux build container, `fdu ~/.cargo --view=volumes` printed:

```text
   251 GiB   96% in use  .  (ext2/3/4)
                         10 GiB available
                         318 MiB counted by this report
```

Each filesystem is three lines, on every platform: capacity, share in use, the path
where the report entered it (`.` for the root, as every view names it), and its type;
what is available; and what the report counted there.
The share in use is `(capacity − available) / capacity`, the figure that matters when
space runs out and what `duf` shows, not the volume’s own used count, which `df` shows
and which differs on APFS. A walk without `--one-filesystem` can cross mounts below the
path, and each is a row; a filesystem reached at several paths is named by the first,
with a note naming up to three of the others, or counting them when there are more.
The type is a name on macOS and Windows, and on Linux, which gives a number, the common
ones by the name `mount` gives them (`ext2/3/4`, which share one number, `xfs`, `btrfs`,
`zfs`, `tmpfs`, `overlay`, `nfs`, `fuse`, and others) and any other as its number.

Capacity is read when the report is, with one `statfs` call per filesystem on Linux and
macOS and `GetDiskFreeSpaceExW` on Windows, and is never stored in the cache, so
`--stale-ok` still shows current capacity beside a stale tree.
Each call waits for its filesystem to answer, so a network filesystem that does not,
such as a hard NFS mount whose server is gone, delays a `volumes` report until it does,
`--stale-ok` included, though `--stale-ok` answers every other view from the snapshot
without waiting.
Such a call mounts an unmounted automount trigger and waits for it, as a
listing does, and so does any path through one, or a name an indirect map such as
`/home` or `/net` no longer holds once its key has expired.
So below the root fdu asks only where the walk listed, and where the operating system’s
mount table, which it reads without touching any path, lists a mount at exactly that
directory that is not an automount trigger (autofs); the device found there must then be
the one the walk recorded.
A filesystem kept at the scan depth, an automount that has expired since the walk, a
filesystem unmounted or numbered afresh, and a device boundary that is no mount point,
such as a btrfs subvolume, each keep their row and their counts with `capacity unknown`
and the reason, so a report never mounts what `--view tree` would not, except an
automount that expires between fdu’s read of the table and its call there: that window
is as long as the calls before it, so a slow network filesystem in the same report can
stretch it to seconds.
Each directory is looked up on its own, so a mount the table lists below one of these,
such as a tmpfs below a btrfs subvolume, is still asked.
The root is always asked, since you named it, and holds to the same device rule.
Many filesystems are numbered when they are mounted (tmpfs, overlayfs, btrfs subvolumes,
NFS, ZFS, FUSE), so after a remount or a reboot that numbers them afresh, `--stale-ok`
rows on them, the root’s included, read
`capacity unknown: not found on the device the walk recorded` until a fresh walk; the
tree beneath a renumbered root is still counted as one filesystem.
Under `--watch` it is read at each repaint, and a watch repaints when the tree changes,
so free space that moves while the tree does not is shown only at the next repaint.
Rows never add up. Available space can be shared within an APFS container, a btrfs
filesystem, or a ZFS pool, which the row’s available line says; and the bytes a report
counts never sum to what is in use, because snapshots, other volumes, purgeable space,
and deleted files still held open use space no walk sees.

### Find Old Environments and Build Directories

Directory kind is a filter, just like name/path and age:

```shell
fdu ~/projects --kind dir --include .venv --before 7d
fdu ~/projects --kind dir --include node_modules --before 30d --long
fdu ~/projects --kind dir --include target --before 30d --format paths
fdu ~/projects --kind dir --include .venv --include venv \
  --include node_modules --include target --before 30d \
  --format long --sort time --reverse
fdu ~/projects --kind dir --include .venv --before 30d --format json
```

Repeated includes form a union.
A pattern without a slash matches a basename; one with a slash matches the path relative
to the scan root. These names are conventions: `target` is Cargo’s default build
directory, but its name alone does not prove ownership.

Directory size sums eligible regular-file contents, excluding directory-inode and
symlink bytes. Its time is the newest on the root or an eligible descendant, including
directories and symlinks; an empty directory uses its own time.
Long displays age relative to one request instant (`30d`, `2h`, `3y`, or a negative age
for a future timestamp), on the same ladder as the tree.
A watch measures each repaint from its own instant.
It measures activity, not access time or last use.
By change time, the default, an environment copied or restored yesterday is a day old
however old its files are, so `--before 30d` never calls it stale; `--time=modified`
dates it by its content instead.
`--size apparent` switches to logical file lengths without changing matching semantics.

Exclusions apply throughout a matching directory’s subtree before size/age predicates.
Excluding a directory excludes its contents; a matching parent cannot bring them back.
`--ignored=exclude` subtracts ignored contents, while `--ignored=only` still traverses
structural unignored ancestors to discover ignored matches.
Matching a directory covers its eligible contents in summary and grouped views without
requiring descendant names to match.
Flat output emits matching entries only.
Nested matching roots are all shown, so their sizes can overlap; summary/grouped totals
count the covered union once.
The scan root provides context and is not itself a selectable descendant.
Hard links and shared extents are counted once for each path; sizes do not promise
uniquely reclaimable space.
Symlinks are never followed.

A directory whose subtree was not listed in full, at a `--scan-depth` boundary or in a
scan that finished with errors, reports a lower-bound size and an `unknown` age in
`long`, carries `complete: false` in machine output, and matches no time bound.
See the [machine-output reference](machine-output.md) for exact size, age, timestamp,
and completeness fields.
A retained index can answer narrower selections when its scope contains the needed
facts. One-shot ignored-population choices determine discovery and cache identity.

### Allocation and Shared Files

Allocated size is a sum over eligible regular-file paths.
On Unix it uses each file’s reported allocated blocks; Windows currently falls back to
apparent bytes. A hard-linked file contributes its reported allocation at every selected
path. For example, two paths to one 16 KiB allocated file produce a 32 KiB total.
Summary avoids counting overlapping selected directories twice, but does not merge
separate paths that refer to the same file.

Copy-on-write clones have different file identities while potentially sharing physical
blocks. Neither a sum of per-path allocations nor a future hard-link-aware total is a
promise of space freed by deletion.
Links outside the scan and shared extents can keep storage in use.

This matters for environments installed by uv: its current default link mode is clone on
macOS and Linux, and hardlink on Windows; the mode is configurable.
Cache and environment placement can also force copying across filesystems.
See [uv’s link-mode setting](https://docs.astral.sh/uv/reference/settings/#link-mode)
and [cache placement](https://docs.astral.sh/uv/concepts/cache/#cache-directory).

A unique-file allocation measure is planned separately in the
[checkpoint design](project/specs/active/plan-2026-09-13-fdu-disk-usage-checkpoints.md).
It is not an available size mode today.
The
[directory inventory assessment](project/specs/done/plan-2026-09-26-directory-inventory-accounting.md)
records current evidence and the remaining design work.

### Select by `.gitignore`

```shell
fdu . --ignored=exclude
fdu . --view=files --ignored=only --format=jsonl
```

`--ignored=include` is the default and reports both populations.
`exclude` prunes safely ignored subtrees and avoids reading ignored bodies.
`only` discovers ignored matches through non-ignored ancestors and reads only ignored
bodies for analysis.
Unknown classification cannot justify pruning.
These choices change totals, ordering, and `--min-size` together.

Unignored means what the observed rules leave.
fdu does not read trackedness, `.git/info/exclude`, `core.excludesFile`, or a global
ignore file. `.git` itself is unignored unless a rule names it.

The rules are the `.gitignore` files at or below the root you name, and none above it.
fdu never looks for a repository, so the same tree gets the same ignored set wherever it
sits. Three cases differ from git: outside any repository fdu still applies the tree’s
`.gitignore` files, where git applies none; for a subdirectory of a repository fdu does
not apply the `.gitignore` files above it, where git does; and a repository nested below
the root, such as a submodule, still gets the rules above it, where git in that
repository applies none of them.

Each directory’s rules come from `<dir>/.gitignore` as git opens it.
On a case-insensitive volume, which macOS and Windows use by default, a `.GITIGNORE` is
that file and its rules apply, as they do for git there; on a case-sensitive volume only
the exact name counts.
fdu names such a file `.gitignore` wherever it reports one, as `git check-ignore -v`
does. Pattern matching itself stays case-sensitive.

`recent` with no `--sort` ranks ignored entries last already; to leave them and
repository internals out of the most recent working files entirely:

```shell
fdu . --view=recent --limit=10 --ignored=exclude --exclude='.git/**'
```

Human rows label this subset as `(73 MiB gitignored)`: the amount is already included in
the row total, not additional usage.
`--no-gitignore` disables reading and applying the rules, so ignored shares are unknown.
It cannot be combined with either ignored-state selection.
What it saves is that reading: no `.gitignore` is opened and no rule is matched.

It is also its own snapshot scope.
A snapshot written under it holds no classification, so it cannot answer a default
request; a default snapshot holds the sizes it needs and can answer a
`--no-gitignore --stale-ok` request.
Each root keeps one snapshot, so a `--cache=on` run in either scope replaces the
other’s.

## Analyze File Contents

fdu opens regular file bodies only when the request asks for content analysis, in one of
two ways. A content view asks for the analysis it shows: `--view=code` runs the code
analyzer and `--view=documents` the words analyzer, because neither view has anything to
show without them.
`--analyze` names analyzers beyond what the views imply: code lines in
the `languages` rows, physical lines in `families` or `types`, or a run that only warms
the content cache.
Every other view, `full` included, is metadata-only unless `--analyze`
says otherwise, so choosing how to look at a tree never quietly turns into a read of
every file in it.

| Analyzer | Metrics |
| --- | --- |
| `none` | No analyzer beyond what the views imply; the default |
| `lines` | Physical, blank, and nonblank lines plus raw words |
| `code` | `lines` plus standard code, comment, and code-blank lines for supported languages |
| `words` | `lines` plus normalized and reader-visible prose words, paragraphs, and pages |
| `all` | Every shipped analyzer |

`code,words` runs both deeper analyzers in one streaming pass.
Both already include `lines`, so `code,words,lines` is equivalent and adds no work.
Use `lines` alone for physical text volume without language-specific code counting or
word normalization. `none` and `all` name the whole axis and cannot be combined with
another value. Files are analyzed through EOF, not truncated by size.
`--workers` bounds concurrent content-analysis reads and nothing else: the metadata walk
sizes its own thread pool, which no flag sets.
Under `code`, a code file in a language without a line-of-code counter is reported as
`unsupported` code coverage.
Its physical-line metrics remain available; code, comment, and code-blank counts are
unavailable.

The two directions are one table read both ways.
Naming analysis without a view chooses one that displays it: `code` selects `code`,
`words` selects `documents`, `lines` selects `families`, and `code,words` or `all`
select both `code` and `documents`. Naming `code` or `documents` as a view runs the
analyzer that selects it, so `fdu . --view=code` and `fdu . --analyze=code` are one
request, with the same cache sidecars and one answer.
An explicit `--view` always wins.
If it displays no content metric, fdu still performs the requested analysis and names
the view that would show it: `fdu . --analyze=code --view=summary` ends with
`note: code analysis not shown by summary` and `tip: show it: --view code`. If it
displays some of the analysis and not the rest, the note names the rest, and the tip
keeps your views: `fdu . --analyze=code --view=documents` ends with
`note: code analysis not shown by documents` and `tip: show it: --view documents,code`.

### Measurements, Views, and Headers

Analyzer names describe measurements; view names describe populations or groupings.
Section headers use the canonical view name, uppercased, whenever multiple views are
shown. Table column labels name the measurements.
A standalone report omits the redundant section header.

| Analysis | Default view and header | Population |
| --- | --- | --- |
| `lines` | `families` / `FAMILIES` | All selected files, grouped by detected family; readable text contributes lines |
| `code` | `code` / `CODE` | Selected code files, grouped by language; unsupported counters remain explicit |
| `words` | `documents` / `DOCUMENTS` | Selected prose and markup, grouped by type |
| `code,words` or `all` | `code,documents` / `CODE`, `DOCUMENTS` | Both populations, from one scan and analysis pass |

The `code` and `documents` rows read in both directions: those views imply their
analyzers.
`families` does not imply `lines`, because it is a metadata report without it.

The words analyzer also measures accepted text outside prose and markup.
Select `--analyze=words --view=types` to see those metrics across all detected types.
`--analyze=lines --view=languages` compares physical lines across code languages,
including languages without a code counter.
Code lines exclude comments and blanks, so they are a different metric from physical
lines.

For a word report, use `fdu . --view=documents`; `fdu . --analyze=words` is the same
request. `documents` is the population, not another name for the words analyzer, so
`--view=words` is refused with the view to use instead.
An index opened from Rust or Python holds exactly the analyzers it was opened with: a
read of it never adds one, and a content view it cannot answer is refused with the
analyzer named.

## Understand the Cache

No ordinary view requires a cache.
The first command on a root can always scan it.

Metadata-only one-shot reports still have to inspect current metadata: an in-place file
edit changes no parent-directory timestamp.
Under `--cache=auto`, the default, such a report therefore neither loads a metadata
snapshot, which cannot make it cheaper, nor writes one, which no later report reads.
Content analysis, `--watch`, and a retained index from the Rust or Python `open` do
read, revalidate, and write it.
Use `--cache=on` to leave a snapshot after a one-shot report, for a later `--stale-ok`
answer or a warm watch.
A snapshot is written only from a complete scan.
Over a tree with an unreadable directory, `--allow-partial` changes the exit status and
still writes none, so `--stale-ok` has nothing from that run to answer from; an earlier
complete snapshot, if there is one, stays in place.

Content results are different.
They live in one sidecar per analyzer unit (`lines`, `code`, `words`), each keyed by
that unit’s analyzers and semantic options.
After the metadata check, fdu restores compatible results for unchanged files and opens
only changed or newly eligible bodies.
A request uses the sidecars of the units it names, whichever runs wrote them, and
replaces only those it changed: `--analyze=code` then `--analyze=words` then
`--analyze=code` reads each file once for code and once for words, and the third run
reads nothing.

Run the same analysis twice to see the distinction:

```shell
fdu . --view=code
fdu . --view=code
```

The gray performance footer reports metadata source, content bytes read, fresh and
cached analysis counts, total ignore files, and accepted rules.
Rules count each governing location, including repeated rule sources and negations, and
exclude comments, blank lines, and rejected patterns.
Refused files are named separately.

Total files/s and binary GiB/s divide walked files and represented size by the same
elapsed wall-clock duration shown first in the `perf:` line.
Represented size uses the selected apparent or allocated measure; it is not disk-read
bandwidth. Actual content-read throughput uses bytes read and the content-analysis
duration. On an unchanged tree the second run can show zero content bytes read and every
analysis record cached, while metadata verification still occurs.

| Policy | Behavior |
| --- | --- |
| `auto` | Read and write where this kind of run gains from it: analysis, `--watch`, and retained indexes from `open`, not one-shot metadata reports |
| `on` | Read and write where `auto` does, and also write after one-shot metadata reports |
| `off` | Neither read nor write fdu cache data |

`--stale-ok` answers from the snapshot without touching the source tree, and the run
fails on a miss rather than silently falling back to scanning.
The answer is labelled stale: machine formats report `provenance.source: cache_only` and
`freshness: stale`, and every format, plain text included, adds one line to stderr that
`--quiet` keeps:

```text
warn: stale answer: served from the snapshot without filesystem verification; drop --stale-ok for a fresh answer
```

A verified answer, cold or warm, never carries it.
`--stale-ok` also requires compatible content data when analysis is requested, and it
cannot be combined with `--cache=off` or `--watch`. Earlier releases accepted
`--cache=only`, `refresh`, and `read-only`; each is refused with its replacement named.
Use `fdu --cache-status=all` to inspect cache files and `fdu --cache-clear=all` to
remove current, stale, and recognized leftover fdu data.
Unrecognized files are never removed.

The cache defaults to `~/.cache/fdu` on macOS and Linux, and `%LOCALAPPDATA%/fdu` on
Windows. `--cache-dir DIR` wins over `FDU_CACHE_DIR`; otherwise `XDG_CACHE_HOME/fdu`
overrides the platform default.
Overrides name the exact directory.
Status and clear use this same resolution.

Each canonical root has `<16-hex-key>.metadata.bin`, holding filesystem facts and ignore
controls, and an optional `<16-hex-key>.<unit>.analysis.bin` per analyzer unit, holding
derived counts and classifications.
These disposable binary files do not store source-file bodies.
Use cache status to inspect their roots, scope, and freshness.
Human cache status uses the same binary size units as reports, such as
`57 MiB metadata, 115 MiB content`; JSON and YAML retain exact byte counts.

The [cache design](project/guides/cache-design.md) explains snapshot scopes,
verification costs, atomic writes, and cleanup rules.

## Extract Code-Structure Graphs

```shell
fdu . --extract=graph                                        # all supported languages, JSONL
fdu . --extract=graph --format=json                          # standalone JSON document
fdu . --extract=graph --graph-lang=python,typescript,rust    # dialect filter
fdu . --extract=graph --graph-metrics --ignored=exclude      # single-pass fdu.graph/2 with metrics
fdu . --extract=graph --graph-max-file-bytes=1048576 --graph-max-files=5000
fdu . --extract=metadata-graph --format=json                 # paths and metadata only
fdu --capabilities --format=json                             # scan-free capability descriptor
```

`--extract=graph` streams `fdu.graph/1` (unfiltered) or negotiated `fdu.graph/2`
(filtered or with `--graph-metrics`) records containing retained directories, files,
declaration entities, and written relationships (`imports`, `inherits`, `implements`)
across Python, JavaScript/JSX, TypeScript/TSX, Rust, and Lean 4 using pure-Rust
in-process parsers. `--extract=metadata-graph` exports directory and file metadata only,
reading no source bodies, and works even in builds without the `structure` build
feature.

`--graph-lang` accepts `python` (`py`), `javascript` (`js`), `jsx`, `typescript` (`ts`),
`tsx`, `rust` (`rs`), and `lean` (`lean4`). Scope flags (`--scan-depth`,
`--one-filesystem`, `--no-gitignore`, `--gitignore-budget`, `--gitignore-line-limit`),
selection filters (`--ignored`, `--include`, `--exclude`, `--min-size`, `--max-size`,
`--size`, `--since`, `--before`, `--time`, `--kind`, `--subtree`), `--graph-metrics`
(with `--analyze` and `--workers`), `--graph-max-file-bytes`, `--graph-max-files`, cache
flags (`--cache`, `--stale-ok`, `--cache-dir`), `--format=json|jsonl`,
`--allow-partial`, `--color`, and `--quiet` apply; report-display and `--watch` flags
are refused. Check the terminal `summary.complete` and `summary.coverage` fields; an
incomplete export exits 2 unless `--allow-partial` is set.

See [machine output](machine-output.md#code-structure-graphs-fdugraph1) for the wire
schema and [graph extraction](project/guides/graph-extraction.md) for Python and Rust
examples.

## Output and Automation

```shell
fdu . --view=summary,types --format=json
fdu . --view=files --format=jsonl
fdu . --watch --view=files --format=jsonl
```

Text is for people. JSON, JSON Lines, and YAML carry versioned schemas and omit the
text-only performance footer.
Integer fields that exceed 2^53—fingerprints, option hashes, and nanosecond
timestamps—lose precision in JavaScript `JSON.parse` and any other IEEE 754 binary64
consumer. Read them as strings, or use a parser that preserves integers, if exact
identity matters. Results go to stdout; diagnostics go to stderr.
The command never prompts or pages.

A run that takes longer than half a second shows one progress line on stderr while it
works, and erases it before anything else is written:

```text
⠼ ~/wrk/github  Scanning        412,309 files ·    12,041 dirs ·   38 GiB  3.1 s
⠧ ~/wrk/github  Analyzing      24%  12,044 / 50,110 files  7.9 s
```

Counts are right-aligned in columns wide enough for seven figures and sizes in columns
wide enough for `1023 GiB`, so the line holds still as they grow.
Its bytes are measured as the answer’s are, allocated unless `--size apparent`: a sparse
disk image can be terabytes apparent and megabytes allocated.

It is drawn only for a person at an interactive terminal: stderr must be a terminal,
`TERM` must be set and not `dumb` (Windows consoles set no `TERM`, so there an unset or
empty one is accepted and the console’s escape-sequence support is the test), and `CI`
must be unset or empty.
Otherwise nothing is drawn, whatever the flag says, so pipes, files, logs, CI, and
agents never see it and need no flag.
`--progress=auto` (the default) also skips it for JSON, JSON Lines, and YAML;
`--progress=always` draws it for those too, and `--progress=never` turns it off.
`--color` and `NO_COLOR` decide only whether it is colored.
Ctrl-C while it is drawn erases the line, prints `fdu: interrupted`, and ends the
process by the interrupt signal, so the shell reports status 130 and a calling script
stops.

Check `complete` and `errors` before trusting totals, `freshness` and `source` before
presenting them as current, row or section bounds before assuming exhaustiveness, and
metric `coverage` before presenting analysis as complete.
`--stale-ok` is the only mode that can return stale freshness.

Exit status 0 is complete success.
Status 1 is a fatal filesystem or cache failure.
Status 2 is invalid usage or a partial result; useful partial output remains on stdout.
Every request fdu refuses is invalid usage, whatever the reason: a value no grammar
accepts, a rule between two flags, a scan scope this build cannot honour, such as
`--one-filesystem` where the platform has no device identity, and roots that overlap,
whether the paths show it before any walk or a walk finds it.
`--allow-partial` accepts an operationally partial result and returns 0.

`--watch` streams changes from a retained index.
Creating, removing, or renaming an entry also changes its directory’s own modification
time, so under `--view files` the record for that change is followed by an `upsert` for
the directory, unless it is the scan root or the selection leaves directories out, and a
watched tree ages the directory as a one-shot report does.
A hard link is the exception: making or removing one moves the change time of every
other name of the file, which no event names, so those names keep their old change time
until they are next read; a link made outside the watched tree sends no event at all.
A directory fdu cannot read is reported under `--watch` as in a one-shot report, so
`--allow-partial` accepts it, and the watch observes everything else.
On Linux it also observes the directory, and reads it again, once it becomes readable;
on macOS and Windows what it holds waits for a change inside it or a refresh.
`--interval` throttles rendering, not change detection; an idle tree performs no polling
scan. On macOS, the kernel reports writes to a file only when it is closed, so watch
shows a file held open for writing as of its last close; a one-shot report reads its
current size. The duration uses the same age grammar as `--since`: `2s`, `200ms`,
`1h30m`. Fractional ages such as `0.2s` are still rejected.
Content analysis is one-shot and cannot be combined with watch mode.

Run `fdu --docs` for the offline guide and `fdu --help` for every flag.

## Agent Skill

From the project that should use the skill, run:

```shell
uvx --no-build fdu@latest --install-skill
```

This needs [uv](https://docs.astral.sh/uv/) and a compatible prebuilt wheel, but no
persistent `fdu` command or Rust compilation.
It writes `.agents/skills/fdu/SKILL.md` and `.claude/skills/fdu/SKILL.md` under the git
root of the current directory, or under the current directory when it is not in a
repository; `--agent-base DIR` writes `DIR/skills/fdu/SKILL.md` instead, for one agent’s
user scope such as `~/.claude`. It reports each file as installed, updated, or
unchanged, replaces only files it generated, and refuses a `SKILL.md` written by hand
with exit 2. Deleting those directories uninstalls it.
The generated file is the complete agent-facing usage contract and does not depend on
the installing session’s prompt or memory.
The skill prefers an `fdu` on `PATH` whose version matches its generation stamp.
Its fallback pins the package release version with `uvx --isolated --no-build`, and may
be used only after that release is published.
A development-generated skill requires its matching local executable until publication;
it never substitutes an older version or `@latest`. Installing the skill does not
install the command.
The zero-install fallback follows uv’s `exclude-newer` policy; see the
[installation note](../README.md#other-ways-to-install) if a just-published release is
filtered. To keep the command on `PATH`, run `uv tool install --no-build fdu` and later
`uv tool upgrade --no-build fdu`. `fdu --skill` prints the portable agent-facing
contract. The skill names the build that wrote it, so re-run the installer after
upgrading `fdu`.

## Quiet Diagnostics

Use `--quiet` (or `-q`) to suppress notes, tips, performance lines, and progress while
keeping the same result output.
Warnings and errors remain visible on stderr, including the one that marks a
`--stale-ok` answer stale, and exit status still reports incomplete or failed results.
Structured output retains its facts.

```shell
fdu . --quiet
fdu . --view tree --full --format json --quiet
```

## Find Files and Export Complete Inventories

`--full` lifts all display bounds.
Use it for a complete recursive hierarchy or a flat inventory with directory roll-ups:

```shell
# Every directory and regular file, with recursive directory totals.
fdu . --view tree --full --format json

# Every directory as one row with recursive bytes, allocation, and file counts.
fdu . --view list --kind dir --full --sort name --format json

# Every regular file as one row with its own size and times.
fdu . --view files --kind file --full --format json

# Paths only, like a recursive find/fd search.
fdu . --kind file --include '*.rs' --full --sort name --format paths
fdu . --kind dir --include node_modules --full --sort name --format paths

# The same directory search, with recursive usage and age.
fdu . --kind dir --include node_modules --full --long
```

For these inventory and search tasks, fdu can replace a `find` or `fd` invocation while
also providing usage totals:

| Search | `find` | `fd` | fdu |
| --- | --- | --- | --- |
| All regular files | `find . -type f` | `fd --unrestricted --type f . .` | `fdu . --kind file --full --format paths` |
| Rust filenames | `find . -type f -name '*.rs'` | `fd --unrestricted --case-sensitive --glob '*.rs' .` | `fdu . --kind file --include '*.rs' --full --format paths` |
| Dependency directories | `find . -type d -name node_modules` | `fd --unrestricted --type d --glob node_modules .` | `fdu . --kind dir --include node_modules --full --format paths` |

These examples compare matched paths, not ordering or byte-for-byte path spelling.
fdu includes hidden and ignored content by default; `fd --unrestricted` makes that
population explicit.
fdu’s `--ignored exclude` applies its per-directory `.gitignore` contract, not every
ignore source supported by fd.
Selection uses globs, not fd’s default regular expressions or find’s expression
language. fdu does not provide find’s `-exec` actions.
Paths output escapes control characters for display; use JSON/JSONL/YAML with native
path identity for robust programmatic consumption, not a newline pipeline for arbitrary
filenames.

Nested directory rows overlap: a parent’s recursive usage includes its descendants.
Do not sum those rows; add `--view list,summary` for a path-union total.
A file row has its own usage, not a recursive tally.
`--full` does not enable file-body analysis, change ignored population, or override
`--scan-depth`. Inspect completeness independently of display bounds.
Explicit flags override the shorthand, for example `--full --depth=3`.

## Complete Recursive Output

Use `fdu . --view tree --format json --full` for a full recursive roll-up.
`--full` is shorthand for `--depth=all --breadth=all --limit=all --min-share=0%`.
Explicit limits override it regardless of flag order: `--full --depth=3` expands all
rows through depth three.
The view selection is unchanged (`--view full` selects multiple views and has a
different purpose). Scan scope, ignored population, and analysis are also unchanged;
unreadable directories still make coverage incomplete.
With complete discovery and no exclusions, every directory and regular file appears,
`remainder` is null, and there are no omission notes or tips.

## Output and Diagnostics

Formatted results go to stdout.
Notes, warnings, and suggestions go to stderr as `note:`, `warn:`, and `tip:` lines; a
human text/tree report ends stderr with `perf:`. JSON, JSONL, YAML, paths, and long rows
remain cleanly consumable by other programs.
Warnings retain their cause and affected path, and partial results retain their exit
status. Flag suggestions appear once at the end rather than beside every omitted row.
Omitted sizes name the omitted contents and are already included in directory totals.
See the [output design](project/architecture/fdu-output-design.md) for category
ordering, colors, omission alignment, and diagnostic detail.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
