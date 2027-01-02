# Machine Output and Directory Inventories

All reports use `fdu.report/15`, including metadata-only and content-analyzed reports.
Cache status uses `fdu.cache/4`, raw watch changes use `fdu.stream/3`, graph exports use
`fdu.graph/1` (unfiltered) or negotiated `fdu.graph/2` (filtered or metric-enriched),
and scan-free capability discovery uses `fdu.capabilities/1`. Check `schema` and
`section_versions` before decoding.
See the
[schema version rubric](project/guides/release-process.md#machine-output-schema-versions)
for compatibility and version decisions.

## Report Schema and Section Versions

Every `fdu.report/15` document carries a `section_versions` map in its JSON and YAML
envelope and in its JSONL header record.
The map records `"envelope"` (the common status, provenance, request, coverage, bounds,
totals, and row-measure contract) alongside each emitted section’s view name, valued by
the report revision in which that section’s contract last changed.

Strict consumers should accept both `fdu.report/14` (no `section_versions` map) and
`fdu.report/15` or newer envelopes by checking `section_versions["envelope"]` and
`section_versions[view]` only for the sections they consume.
A future envelope that bumps only unconsumed sections or adds new sections remains
readable without waiting for a consumer update.

| Component | Version | Last change |
| --- | --- | --- |
| `envelope` | `15` | `section_versions`, `request.extension_level`, `request.include_ignored_from` |
| `list` | `15` | `portable_path` and optional `ignored_from` on rows; tree projection adds node fields |
| `summary` | `15` | `symlinks`, `others`, `incomplete_dirs`, and owner `children_complete` |
| `volumes` | `14` | Unchanged from `fdu.report/14` |
| `ages` | `14` | Unchanged from `fdu.report/14` |
| `tree` | `15` | `portable_path`, `symlinks`, `others`, `incomplete_dirs`, `children_complete`, optional `ignored_from`, and explicit symlink or other leaves |
| `families` | `14` | Unchanged from `fdu.report/14` |
| `types` | `14` | Unchanged from `fdu.report/14` |
| `extensions` | `15` | `level` (`raw`, `logical`, or `canonical`) |
| `languages` | `14` | Unchanged from `fdu.report/14` |
| `code` | `14` | Unchanged from `fdu.report/14` |
| `documents` | `14` | Unchanged from `fdu.report/14` |
| `largest` | `15` | `portable_path` and optional `ignored_from` |
| `recent` | `15` | `portable_path` and optional `ignored_from` |
| `files` | `15` | `portable_path` and optional `ignored_from` |

Content analysis does not select another schema.
`request.analyze` lists the analyzers the request enabled, whether `--analyze` named
them or a content view implied them, so `--view=code` and `--analyze=code` serialize one
request; `analysis.analyze` and the content sidecar identity follow it.
`request.views` and `request.omitted_views` are the views shown and the ones `full` had
to drop. `request.extension_level` records the `extensions` granularity (`raw`,
`logical`, or `canonical`), and `request.include_ignored_from` records whether list and
tree rows emit opt-in `ignored_from` ancestor depth.
`request.time` names the one clock every time in the report reads: `changed`, the
default, the newer of modification and status change, or `modified`. `selected` and
`scanned` are on every report, each `{files, dirs, bytes, allocated}` over every root:
`selected` is what a summary of the same selection reports, the files the selection
admits or covers, and `scanned` is everything the scan retained.
They are equal when the selection filters nothing.
Under `--ignored=exclude` or `--ignored=only` the scan itself keeps only that part of
the tree, so `scanned` is what that scan retained of it, not the whole tree, and the
note names the scan:
`note: selected 12 of the 4,296 files an --ignored=exclude scan retained, …`. Under
`--ignored=only` that is the ignored entries alone, not the unignored directories the
scan walks through to reach them or the `.gitignore` files it reads.
A selection by the same ignored state the scan applied narrows nothing it retained, and
`selected` then equals `scanned`. A filtered tree’s root row is 100% of `selected`, not
of the tree; text reports say so in
`note: selected 2,951 of 27,060 files, 704 MiB of 1.8 GiB` when the two differ, and a
time-bounded selection that admitted everything says so too, as
`note: selected all 2 files, 98 KiB`.

## Recursive Trees and Hidden Content

For a full recursive roll-up, use `--view tree --full` without a scan-depth restriction.
Fully observed trees then have `remainder: null` and no omission records.
Check `status.complete` independently: unrestricted display cannot repair an unreadable
directory or incomplete discovery.

Each bounded tree section includes a shared `remainder`: recursive `files`, apparent
`bytes`, `allocated` bytes, and applicable `reasons` for usage outside the displayed
root-level rows. A displayed directory represents its whole subtree, even when its
children are hidden by a display bound; those children do not enter the section
remainder again. Unknown totals are `null`, never zero.
Text prints the same size and root share in the remainder row’s columns, followed by
`… and N more files`. The section’s `limits` give exact bound values.
Per-node `omissions` retain detailed first-exclusion boundaries: `entries` counts direct
hidden roots, while `files` counts regular files throughout those hidden subtrees.
The root’s direct rows and section remainder partition its selected usage; never sum
parent and child directory totals.
See the [output design system](project/architecture/fdu-output-design.md).

## List Rows

```shell
fdu ~/projects --kind dir --include node_modules --before 30d --format json
```

The default List in JSON, JSONL, or YAML exposes complete matching rows unless an
explicit limit bounds them.
A flat section has `view: list`, a `files` array, and `bound`, which is null when no
rows were omitted. A bounded section gives shown/total counts.
A bounded `recent` section with no sort chosen ranks gitignored files last: it fills its
rows with files no rule ignores, newest first, before any ignored one, and lists the
rows it chose newest first.
When that passed over gitignored files that order ahead of its last row by time, the
section gives their number as `ignored_demoted`, which is absent otherwise.
`--sort` is strict, so a sorted `recent` section is in that order alone and, like one
from a report that read no rules, carries no `ignored_demoted`.
`--view tree --format json` gives the `tree` hierarchy with explicit limits and
omissions. A Python List requested in Tree format also serializes its stored tree
projection as a `tree` object, so inspect the payload key as well as `view`.

| Field | Meaning |
| --- | --- |
| `path`, optional `path_raw` | Relative path and lossless platform-tagged identity for non-Unicode paths |
| `portable_path` | Canonical root-relative portable path (`/` separator, `%` as `%25`, backslash as `%5C`) |
| `kind` | `file`, `dir`, `symlink`, or `other` |
| `bytes` | Apparent bytes; a directory sums eligible regular-file contents |
| `allocated` | Allocated bytes under the same accounting |
| `time_ns` | The entry’s time on the report’s clock (`request.time`), in signed epoch nanoseconds; a directory uses the newest eligible root/descendant time |
| `files`, `dirs` | Directory descendant counts, excluding the matching root; null for other kinds |
| `complete` | Whether a directory’s eligible subtree was listed in full; false makes `bytes`, `allocated`, `files`, `dirs`, and its times lower bounds and `age_ns` null; null for other kinds |
| `age_ns` | Signed age of `time_ns` at `age_reference_ns`; negative for a future time, null if the reference cannot be represented or the subtree is incomplete |
| `time_at` | `time_ns` as an RFC 3339 UTC instant to the nanosecond, or null when the subtree is incomplete and `time_ns` only a lower bound |
| `mtime_ns` | Modification time in signed epoch nanoseconds, whatever the report’s clock; a directory uses the newest of the entries `time_ns` counts |
| `changed_ns` | Change time, the newer of modification and status change, in signed epoch nanoseconds, whatever the report’s clock; a directory uses the newest of the entries `time_ns` counts; null for any other entry whose status change was not observed, as in a watch record |
| `ignored` | Boolean classification, or null when rules were unobserved or governing classification is unknown |
| `ignored_from` | Present when requested (`include_ignored_from=True` in Rust/Python): `"unknown"`, `"not_ignored"`, or 0-based depth of the first effectively ignored component |
| `sort_value` | Value of the requested content sort metric, or null when absent/unavailable |
| `classification` | For a regular file: stable file type, family, detection source/confidence, and generated/vendor/documentation flags; null for other kinds |
| `metrics` | Present when the request enabled content analysis: a measure object per population ([below](#row-measures)); null for a symlink or other entry |
| `estimates` | Present under words analysis: the pooled word estimates per population ([below](#row-measures)); null where `metrics` is |
| `type_mix` | Present when the request set a type mix: a directory row’s files by file type ([below](#row-measures)); null for every other row |

The request’s nullable `sort_metric` identifies the content metric used to rank rows.
Unavailable values sort last in either direction, with deterministic path ties.
`--sort time` orders rows by `time_ns`, newest first.
On the change clock, a file whose status change was not observed is timed by its
modification time, a lower bound of its change time, while its `changed_ns` stays null.
With both raw clocks, one listing finds what no window can: an arrival that kept old
content times is a row whose `changed_ns` is recent and whose `mtime_ns` is old.

The envelope’s `age_reference_ns` is the request instant every age is measured from, in
epoch nanoseconds, and `age_reference_at` is the same instant as RFC 3339 UTC; both are
null when it cannot be represented.
When representable, `age_ns = age_reference_ns - time_ns`. Re-rendering a Report never
samples another clock.
A one-shot report samples the instant before its walk, so a file written during the walk
can show a small negative age.
A watch measures each repaint from that repaint’s own instant, so ages stay current over
a long session, while the time windows it selects by stay the absolute bounds its
request resolved when it was built.
`provenance.generated_at` describes report generation and `provenance.scan_started_at`
is a conservative lower bound for a later `--since` selection, not a complete change
log: deletions are not selected, and under `--time modified` neither are files copied or
restored with older modification times.
Neither should be substituted for the age reference.
Signed age can exceed an i64 even though each timestamp fits one.
Use an integer-preserving parser; nanosecond values exceed JavaScript’s exact binary64
integer range.
Each RFC 3339 field is the readable twin of an exact `*_ns` field, never a
replacement for it.

Directory metrics apply exclusions throughout the subtree before positive name/kind,
size, and time predicates.
They include directory and symlink activity but no directory inode or symlink bytes.
Nested matching roots may overlap; summary/grouped totals count the covered union once.
These are activity times on the report’s clock and counted bytes, not last-use or
uniquely reclaimable-space claims.
Native entry/lookup APIs retain inode metadata.

Summary, tree, and extension rows report `ignored` as null when their contributing scope
includes an entry whose governing `.gitignore` rules could not be verified.
Known sibling tree rows retain their exact ignored subtotals.
The report notes this condition; null never means zero ignored entries.

## Tree Nodes

A tree section’s `tree` is its root node, and every node lists its `children` in the
section’s sort order.

| Field | Meaning |
| --- | --- |
| `name` | Final path component, or `.` for the root |
| `path`, optional `path_raw` | Relative path, empty for the root, and lossless platform-tagged identity for non-Unicode paths |
| `portable_path` | Canonical root-relative portable path, empty for the root |
| `kind` | `dir`, `file`, or `symlink` / `other` when explicitly named in `--kind` / `Filter.kinds` |
| `entry_ignored` | This entry’s own `.gitignore` classification, or null when its governing controls were not observed or could not be verified |
| `ignored_from` | Present when requested: `"unknown"`, `"not_ignored"`, or 0-based depth of the first effectively ignored component |
| `bytes`, `allocated` | Apparent and allocated bytes of the regular files the row counts (or the entry’s own bytes for an explicit symlink or other leaf) |
| `files`, `dirs` | Regular files and directories the row counts beneath it; a file counts itself |
| `symlinks`, `others` | Descendant symlinks and other non-regular entries counted beneath a directory (or self for an explicit leaf) |
| `incomplete_dirs` | Descendant directories whose listing is incomplete; combine with `children_complete` for the owner directory itself |
| `children_complete` | Whether this directory’s own direct listing completed; null for non-directories |
| `ignored` | The part of those tallies `.gitignore` rules ignore, or null when governing rules were unobserved or unverified |
| `newest_file_time_ns` | Newest time, on the report’s clock, among the regular files the row counts, or null when it counts none |
| `time_ns` | Newest time, on the report’s clock, among every entry the row counts, of any kind; null when it counts none |
| `complete` | Whether a directory’s subtree was listed in full; false makes its tallies and `time_ns` lower bounds; null for a file |
| `age_ns` | Signed age of `time_ns` at `age_reference_ns`; null when the row counts nothing, its subtree is incomplete, or the reference cannot be represented |
| `time_at` | `time_ns` as an RFC 3339 UTC instant to the nanosecond; null when `time_ns` is null or only a lower bound |
| `classification` | For a file node, the object a list row carries; null for a directory |
| `metrics`, `estimates`, `type_mix` | As on a list row, present on the same requests ([below](#row-measures)) |
| `truncated` | Whether display bounds withheld any child |
| `omissions` | First-exclusion records for the children display bounds withheld ([below](#tree-bounds)) |
| `children` | The rows displayed beneath this one |

A row counts its own entry when the selection admits it, and every entry beneath it that
its tallies count. The report root is a traversal boundary, never an admitted entry, so
its own time never counts.
`time_ns` includes directory and symlink activity: deleting or renaming a file changes
no surviving file’s time but does change its directory, and an install that preserves
archive times, as npm and `tar` do, is dated by its directories even under
`--time modified`. Under a selection that admits everything, a directory’s `time_ns` is
its list row’s, so `--long` and the tree agree; under a filter each follows its own
row’s population. `newest_file_time_ns` keeps its files-only meaning, which a summary
reports too. `--sort time` orders tree rows by `time_ns`, the age the text column shows.
An omission or remainder carries no time.

## Row Measures

```shell
fdu ~/projects --analyze code --view tree --type-mix 5 --format json
```

A list row and a tree node carry every metric the request asked for, in the shape
[File Rollup Format v0.1](https://github.com/jlevy/metabrowser/blob/main/docs/project/architecture/file-rollup-format/file-rollup-format.md)
gives a rollup. `metrics` maps two populations to a measure object each: `all`, every
regular file the row counts under the selection, and `unignored`, the part no
`.gitignore` rule ignores.
`unignored` is null where the row’s ignored share is unknown: when control state was not
observed, or when a file it counts has an unknown classification.
An empty directory keeps that null when controls were not observed.
On a tree node it is null exactly where `ignored` is.

A measure object holds `files`, `bytes`, and `allocated_bytes`, then every additive
content metric the requested analyzers own, by its registry name: `physical_lines`,
`blank_lines`, `nonblank_lines`, and `raw_words` under lines; `code_lines`,
`comment_lines`, and `code_blank_lines` under code; and `paragraphs` and `visible_words`
under words. A metric no file of the population measured is null, never zero, so a
directory of prose has null `code_lines`. Measures add up: a directory’s `all` is the
sum of its files’, and its `unignored` the sum of its unignored files’.

Under content analysis, each measure also holds `coverage`, keyed by enabled analyzer
unit (`lines`, `code`, and `words` as requested).
Each unit has `measured_files`, `missing_records`, and `outcomes`, a sparse map of known
reasons such as `analyzed`, `text_only`, `invalid_utf8`, `binary`, and `unsupported`.
Outcomes plus missing records account for every regular file in that population;
measured files include `analyzed` and `text_only`. A file with no current record counts
as missing for each enabled unit.
For example, two source files, only one valid UTF-8, can have `code_lines: 7` with
`coverage.code: {measured_files: 1, missing_records: 0, outcomes: {analyzed: 1, invalid_utf8: 1}}`.
The sum remains useful, and its coverage shows the omitted contribution even when
display bounds hide that file.
Metadata-only type mixes omit `coverage`.

`estimates` maps the same populations to `logical_words`, `visible_logical_words`, and
`document_words`. They come from pooled statistics, which do not add up across files, so
they are kept apart from the measures.
They describe the subset identified by that population’s `metrics` words coverage, not
necessarily a numerical lower bound on the whole population’s estimate.
A grouped row’s `pages` is `document_words` over `words_per_page`; rows do not repeat
it.

A list row’s `sort_value` is unchanged by these fields and equal to them: under an
additive `--sort` metric it is `metrics.all`’s value of it, and under a pooled one
`estimates.all`’s.

`--type-mix N` (`Selection(type_mix=N)` in Python) breaks every directory row of a list,
files, or tree view down by the file type its files are classified as, over every file
the row counts, and the request echoes it as `type_mix`, null for `all`. It is off by
default and refused without such a view.
The type and family match the file row’s retained content detection, falling back to
name rules when no record is held.
Existing grouped type views and document-word projection retain their name-based
semantics. `type_mix.types` lists `{file_type, family, metrics}`, ranked by the greatest
file or byte share in any population, then by byte share, then file share, then type.
Past N, `others` holds the exact sum of the rest and their number as
`omitted_distinct_values`; it is null when nothing was left out.
The types and `others` add up to the row.
Their measures carry the same per-population coverage, including missing records, so the
remainder preserves analyzer omissions as well as partial sums.

Text, tree, paths, and long output show none of these fields.
A report that enables no content analysis and no type mix computes none of them, and its
rows have none of these keys.

## Tree Bounds

Each tree section states `limits`: `depth`, `min_share`, `breadth`, and `rows`. A null
integer bound means unlimited; `min_share` is an exact percentage string.
The default is depth 5, share `1%`, and unlimited breadth and rows.
`tree` is null when no data row is admitted, including `--limit=0`. A node’s
`entry_ignored` remains independent of its selected-subtree `ignored` tally, including
for empty directories and zero-byte files.

Sections and nodes carry `omissions`. Each item names `reason` (`share`, `breadth`,
`depth`, or `rows`), the number of direct child roots omitted in `entries`, the
recursive regular-file count in `files`, and the `bytes`/`allocated` remainder.
Counts and sizes are null when unknown.
Each omission belongs to its first excluding bound, so these disjoint child subtrees can
be counted without double counting.
The root denominator and aggregate totals are unchanged by display bounds.

## Several Roots

A report over several roots (`fdu docs src`, or `fdu.report([...])` in Python) has the
same schema, with these differences; a report over one root has none of them.

- The envelope’s `root` is null, and `roots` lists each root in the caller’s order:
  `label`, the path as given and normalized by its components (with `label_raw` when it
  is not Unicode), and `path`, the canonical directory (with `path_raw`). Exactly one of
  `root` and `roots` is set.
- List rows, `status.errors` items, `ignore_rules.refusals` items, and a volume row’s
  `also_entered` items begin with `root`, the position of their root in `roots`, and a
  volume row has one before its `path`. Their `path` stays relative to that root, so
  `roots[root].path` joined with `path` names the entry, and an absolute label never
  makes a relative path absolute.
- A tree section has `tree: null`, then `total`, then `trees`. `total` is the merged
  root row: the tree node fields from `bytes` through `time_at` (including `symlinks`,
  `others`, `incomplete_dirs`, and `children_complete`), with no `name`, `path`, or
  `kind`, since no entry is the total; it is null when the row limit is zero.
  Its `time_ns` is the newest of the roots’ and `complete` holds when every root is.
  `trees` holds, in display order, `{root, tree, remainder}` for each root the row limit
  kept: `tree` is that root’s ordinary tree, its root node named by the label with an
  empty `path`, and `remainder` what its own bounds hid.
  The section’s `omissions` and `remainder` describe the root rows the row limit cut.
- A `summary` section emits `files`, `dirs`, `symlinks`, `others`, `incomplete_dirs`,
  `children_complete`, `bytes`, `allocated`, `ignored`, and `newest_file_time_ns`.
- An `extensions` section emits `level` (`raw`, `logical`, or `canonical`) beside
  `extensions`, `bound`, and `share_omitted`.
- Every share and bound is over the union: a row’s share is of `total`, and the row
  limit counts the total as the first row.

A root node never counts its root’s own time, as a single report’s root does not, so its
sizes, counts, `time_ns`, and `complete` equal those of the root node of that root’s own
report. Its `name` is the root’s label, and its children are those whose share of the
combined total reaches the threshold, so it can show fewer rows than that report does.

## Code Overview

`--view=code`, and `--analyze=code` with no view, give a `view: code` section with a
`code` object. It states `population`, `share_metric: code_lines`, `analyzed_languages`,
`selected` totals, `non_ignored` and `ignored` population totals when available, an
`unknown` tally, `unclassified_files`, and the complete `languages` table unless an
explicit display bound applies.
`unclassified_files` counts selected regular files whose detected family is unknown;
known document, data, and other non-code families are excluded from that count.
Each language row includes its selected and population totals and an exact share
fraction.
Code, grouped metric, and extension sections expose `share_omitted`: the number
of rows removed by an explicit `min_share` before the section row limit.
Their `bound.total` counts rows eligible after that filter and before the row limit.
Thus the number of groups before either display bound is `bound.total + share_omitted`
when `bound` is present, or the displayed row count plus `share_omitted` when it is
null. Use `--min-share 0%` to restore share-filtered rows and `--limit all` to restore
rows removed by a row cap.
Selected aggregate totals stay unchanged by both display bounds.
A grouped metric section’s share denominator is the sum of every row’s numerator before
either bound, which is also the total row’s share.
For `document_words` it can differ from the total row’s own `document_words` and
`pages.words`, in either direction: logical words are derived after pooling, so a pooled
total of mixed formats is not the sum of its rows.
Each grouped metric row, and its total row, carries a `detection` object: `sources` and
`confidence` count its files by how their type was detected, and `flags` counts its
files detected as `generated`, `vendored`, or `documentation` (under a `doc`, `docs`, or
`documentation` directory, or named like a README, CHANGELOG, or CONTRIBUTING file).
Human rows show the generated and vendored counts but not the documentation count.

A code tally has `source_files`, `analyzed_files`, `code_lines`, `comment_lines`,
`blank_lines`, `missing_records`, and a `coverage` reason map.
A counted zero is distinct from an unsupported analyzer or a missing record.
Language shares use measured selected code lines; inspect coverage before treating that
denominator as complete.

`request.scope.population` states the retained discovery population.
A one-shot derives it from `--ignored`; a narrowed query over a broad retained index may
hold more facts.
The cache entry identity includes population and the control fingerprint
that governs pruned admission.
Cache status reports these fields too.

The envelope’s `ignore_rules` is null when controls were not observed.
Otherwise it states `applied` files, accepted `rules` counted per governing location,
`refused` files, limits, and bounded refusal details.
A refusal names its rule file by the path git opens, `<dir>/.gitignore`, even where a
case-insensitive volume stores that file as `.GITIGNORE`. These counts describe retained
control state and do not imply every rule file was reread on a cache-only run.

## Age Profiles

An `ages` section has `bands` and `total`, by age on the clock `request.time` names.
`bands` always holds all nine bands, newest first, empty ones included: `future`,
`under 1h`, `1h to 1d`, `1d to 7d`, `7d to 30d`, `30d to 90d`, `90d to 1y`, `1y to 3y`,
and `over 3y`. `future` holds a time at or after `age_reference_ns`, which is taken
before the walk, so a file written while the walk runs is there as well as one dated
ahead of the clock. The bands add up to the selection’s `summary`; where the selection
admits files alone, each band is also the window its edges name, selected with
`--kind file`.

| Field | Meaning |
| --- | --- |
| `band` | The band’s label |
| `since_age_ns`, `before_age_ns` | The band’s window as ages at `age_reference_ns`, for a selection that admits files alone the files `--kind file --since <since_age> --before <before_age>` selects; null where the window is open |
| `since_ns`, `before_ns`, `since_at`, `before_at` | The same edges as epoch nanoseconds and RFC 3339 instants |
| `files`, `bytes`, `allocated` | The regular files in the band |
| `ignored` | The band’s gitignored files, bytes, and allocated bytes, or null when rules were unobserved or a counted file’s classification is unknown |
| `cumulative` | The same tallies for this band and every newer one |

`total` holds the same tallies over every band: what `summary` reports for the same
selection.

## Volumes

A `volumes` section has `observed_at_ns` and `observed_at`, when capacity was read, and
`volumes`, one row per filesystem the report touches, ordered by its path.

| Field | Meaning |
| --- | --- |
| `device` | The device the walk identified the filesystem by |
| `root`, `path`, optional `path_raw` | Where the report entered the filesystem, relative to its root; the root itself is an empty path. Entered at several paths, the first by absolute path |
| `also_entered` | Every other path the report entered it at, in the same order, each `{root, path, path_raw}` as a row names one; empty when there is none |
| `filesystem` | The type by name, or on Linux, which gives a number, the common types by name (`ext2/3/4`, `xfs`, `tmpfs`, `overlay`, and others) and any other as its number |
| `capacity_bytes`, `available_bytes` | Size and the bytes an unprivileged writer can still use; null when unknown |
| `shares_pool` | Whether available space is shared with other volumes of an APFS container, btrfs filesystem, or ZFS pool |
| `unknown_reason` | Why capacity is unknown, or null |
| `counted` | The regular files this report counted on the filesystem: `files`, `bytes`, `allocated` |

Capacity is observed when the report is read and never stored.
No row adds to another, and `counted` never sums to what is in use.

## Coverage and Formats

Inspect `status.complete`, `status.coverage`, `status.errors`, and
`status.errors_omitted` separately from `provenance.freshness`, `provenance.source`,
per-tier provenance, ignore-rule coverage, and section bounds.
Display folding is not incomplete scanning; an incomplete scan cannot establish a whole
subtree’s absence or size.
A directory row says so itself: `complete` is false at a `--scan-depth` boundary, for a
directory an opened root has not listed yet, and for a failed subtree or an ancestor of
one. A partial cold scan retains completeness for successfully listed siblings; an
unscoped failure leaves the whole tree incomplete.
Such a row’s sizes and counts are lower bounds, its `age_ns` is null, and no `since` or
`before` bound matches it on either clock, because a lower-bound maximum is not an age;
`min_size` still can, since a lower bound at or above the minimum proves the true size
is too. A cache-only result carries staleness in report provenance and preserves the
snapshot’s directory completeness.
A snapshot is published only from a complete scan, but an unlisted directory at its
scan-depth boundary still has `complete: false` and unknown age.
Content metric coverage remains separate from metadata completeness.

Tree and flat List are different report projections over the same selection.
Set format on `ReadSpec`/`Query` before reading.
A detached Report can change serialization, and a flat one can alternate Paths and Long.
Changing a folded tree into a complete flat inventory requires another report from the
retained index. Rust rendering returns a Result; Python raises InvalidArgumentError for
incompatible conversion.

Paths contains one path per line, control characters escaped and everything else, the
separator and a literal backslash included, verbatim; it is lossy, so byte identity
lives in `path_raw` here.
Long contains size, signed human age, and path.
They omit the performance footer; CLI bound, rule, coverage, cache-only, and watch
invalidation notices go to stderr.
The exact nanoseconds and native path identity belong to machine output.
Automatic Text and machine formats support grouped/mixed views; explicit Tree/Paths/Long
require one compatible list section.
Largest/recent retain their file ranking and support Paths and Long.
Cache-status human aliases render its table.
A List watch repaints snapshots.
A Files watch first writes an ordinary report (`fdu.report/15` in machine formats), then
streams raw changes (`fdu.stream/3`) in Text or machine formats; explicit Tree, Paths,
and Long repaint snapshots instead.
Aggregate views also repaint reports.
An `upsert` gives both raw clocks, `mtime_ns` and, where the entry’s status change was
observed, `changed_ns`, the time a window on the default clock admitted it by; a
`remove` or `invalidate` gives neither.
An `invalidate` change means incremental state is no longer sufficient: rebuild or
resynchronize the inventory before relying on subsequent changes.
A consumer must handle the initial report and the change-record schema separately.
Creating, removing, or renaming an entry also moves its directory’s own modification
time, so a Files watch follows that change with an `upsert` record for the directory,
unless it is the scan root or the selection leaves directories out.
It is an ordinary `fdu.stream/3` record.

## Code-Structure Graphs (`fdu.graph/1` and `fdu.graph/2`)

```shell
fdu . --extract=graph --format=jsonl
fdu . --extract=graph --ignored=exclude --include='*.py' --format=jsonl
fdu . --extract=graph --graph-metrics --ignored=exclude --format=jsonl
fdu . --extract=graph --graph-lang=python,typescript,rust --format=json
fdu . --extract=metadata-graph --format=json
```

`fdu.graph/1` and `fdu.graph/2` stream one immutable prepared capture’s directory and
regular-file inventory and, under `--extract=graph` (or Python
`PreparedGraph.write_graph(include_structure=True)`), in-process code-structure
declarations and written relationships across Python, JavaScript/JSX, TypeScript/TSX,
Rust, and Lean 4.

- **Schema negotiation:** Unfiltered exports without `--graph-metrics` keep
  `fdu.graph/1` byte-compatible for existing readers.
  Filtered exports (`--ignored`, unified selection filters on capture or export) and
  single-pass metric-enriched exports (`--graph-metrics` / `include_metrics=True`)
  negotiate `fdu.graph/2`.
- **JSON (`--format=json`):** one document with keys `schema` (`"fdu.graph/1"` or
  `"fdu.graph/2"`), `inventory`, `nodes`, `edges`, and `summary`.
- **JSON Lines (`--format=jsonl`, default):** one `header` record (`schema`,
  `inventory`), followed by `node` records, `edge` records, and a terminal `summary`
  record.
- **Header (`inventory`):** `roots` (`key` `r0..`, `label`, `path`, `report_position`,
  `status`, `provenance`, `ignore_rules`), `snapshot` join token (matching
  `PreparedGraph.snapshot`), `producers` (`id`, `version`, `languages`), and `scope`
  (`offsets: "original-source-bytes"`, active `languages`, and protective `limits`).
- **Node records:** directory (`d:<root>:...`) and file (`f:<root>:...`) nodes plus
  declaration entity nodes (`e:<file_key>:<idx>`) carrying `kind` (`namespace`, `class`,
  `interface`, `trait`, `struct`, `enum`, `union`, `type_alias`, `impl`, `function`,
  `method`, `constructor`, `field`, `constant`), `lsp_kind`, `name`, `parent`, `file`,
  `language`, `byte_span`, `name_span`, `line_span`, and `modifiers`.
- **Edge records:** `kind` (`imports`, `inherits`, `implements`, `type_ref`), `source`
  (enclosing entity key or file key), `target`, `language`, and `byte_span`.
- **Terminal `summary`:** `complete`, `nodes`, `edges`, and `coverage`
  (`admitted_files`, `inapplicable_files`, `unread_files`, `unsupported_files`,
  `truncated_files`, `capped_files`, `unreliable_files`, `inventory_complete`,
  `controls_complete`, `unseen_files`, `units`, and `links`). Note that wire
  `unreliable_files` and `unread_files` correspond to Rust/Python `parse_error_files`
  and `io_error_files`.

### `fdu.graph/1` to `fdu.graph/2` Delta

| Surface | `fdu.graph/1` | `fdu.graph/2` |
| --- | --- | --- |
| `inventory.scope` | `projection`, `selection: "all-retained"`, `analyze`, `limits` | Adds `include_structure`, `include_metrics`, `filtered`, structured `filter` (`capture` and `export`), and enabled content units in `analyze` |
| Directory and file nodes | `key`, `kind`, `root`, `path`, optional `path_raw`, `parent`, `attrs` | Adds canonical root-relative `portable_path`, `selected`, and `structural_context` (ancestor directories emitted solely for parent-chain integrity carry `selected: false, structural_context: true`) |
| File nodes | Same fields as directory nodes | Adds detected `language` (`python`, `javascript`, `jsx`, `typescript`, `tsx`, `rust`, `lean`, or `null`), `extraction` (`{disposition, reason}` or `null`), and when `--graph-metrics` is enabled, `classification` and per-file `metrics` (`status`, `lines`, and requested `code` and `words` unit outcomes) |
| `summary.coverage` | Extraction and inventory/control counters | Adds `selected_dirs`, `structural_context_dirs`, and `selected_files` reconciling `selected_files == admitted_files + inapplicable_files + unread_files + unsupported_files + capped_files + unreliable_files` when structure is enabled, plus content units in `coverage.units` when metrics are enabled |

### Complete-Envelope Stream Verification

Consumers reading JSON or JSON Lines graph streams must verify the complete envelope
alongside process exit status before trusting totals:

1. Exactly one `header` record with a recognized `schema` (`fdu.graph/1` or
   `fdu.graph/2`).
2. Strictly ordered records with referential integrity: every node’s non-null `parent`
   appeared in an earlier node record, and every edge’s `source` appeared in a node
   record.
3. Exactly one terminal `summary` record whose `nodes` and `edges` counts match the
   actual emitted record counts.
4. Inspect `summary.complete`, `summary.coverage`, and the process exit code together;
   never treat an empty stream or a stream missing its terminal `summary` (such as an
   early exit 2 or broken pipe) as complete.

## Capabilities Descriptor (`fdu.capabilities/1`)

```shell
fdu --capabilities --format=json
fdu --capabilities --format=yaml
```

`fdu --capabilities` prints a scan-free machine-readable descriptor generated from the
same `fdu-core` declarations as Python `fdu.capabilities()` without requiring or reading
any `PATH`. It reports `schema` (`"fdu.capabilities/1"`), `core_version`, optional
CLI-only `cli_version` (present on `fdu --capabilities`, omitted from library
`Capabilities::render_json()` and Python `fdu.capabilities()`), `schemas` (`report`,
`report_envelope_version`, `report_section_versions`, `graph`, `stream`, `cache`,
`capabilities`), compiled `build_features` (`watch`, `structure`), `graph_extract_modes`
(`["metadata-graph", "graph"]` when `structure` is compiled in, otherwise
`["metadata-graph"]`), `graph_metrics` (`true`), `graph_encodings`,
`structure_dialects`, `ignore_modes`, `cache_policies`, `analysis`, `views`, `formats`,
and `extraction_defaults`.

See [the graph extraction guide](project/guides/graph-extraction.md) for Rust, Python,
and CLI examples, [the usage guide](usage.md) for filter grammar and examples, and
[the surface architecture](project/architecture/fdu-surface-architecture.md) for schema
ownership and parity validation.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
