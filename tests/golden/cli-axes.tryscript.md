---
sandbox: true
path:
  - $FDU_BIN
fixtures:
  - bin
  - fixtures/project
  - fixtures/extension-levels
env:
  FORCE_COLOR: "0"
  LANG: C
  LC_ALL: C
  NO_COLOR: "1"
  TZ: UTC
  XDG_CACHE_HOME: .cache
patterns:
  AGE_BLANK: ' +'
  AGE: '\s*-?[0-9]{1,3}(?:,[0-9]{3})*(?:s|m|h|d|mo|y)'
  AGE_YEARS: '\s*[0-9]{1,3}(?:,[0-9]{3})*'
  AGE_NS: '-?\d+'
  ALLOCATED: '\d+'
  # Paths are reported with the platform's own separator, so the separator is matched
  # rather than asserted. Every other character of the path still has to be exact.
  SEP: '[/\\]'
  # The same separator inside a JSON string, where Windows' backslash is escaped.
  JSON_SEP: '(?:/|\\\\)'
  MTIME_NS: '-?\d+'
  SCAN_PATH: '[^\r\n]+'
  OS_ERROR: '[^\r\n]+'
  RFC3339: '\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{9}Z'
  SOURCE: 'cold_scan|warm_revalidate'
  HUMAN_SIZE: '\s*[0-9]{1,3}(?:,[0-9]{3})*(?:\.[0-9]+)? (B|KiB|MiB|GiB|TiB|PiB)'
  # A volume row reads the host's filesystem, so its capacity, share in use, available
  # space, type, device, and observation instant are matched; its path (`.` for the root,
  # `""` in machine output), its layout, and what the report counted are pinned.
  CAPACITY: '\s*[0-9]{1,3}(?:,[0-9]{3})*(?:\.[0-9]+)? (?:B|KiB|MiB|GiB|TiB|PiB)'
  IN_USE: '\s*(?:<1%|[0-9]{1,3}%|—) in use'
  # The root's own row is `.`, as every view names it, then its type, if the host has one.
  FS_TYPE: '(?:  \([^)\r\n]+\))?'
  POOL: '(?:, shared with the other volumes of its pool)?'
  FS_NAME: '(?:"[^"]*"|null)'
  DEVICE: '\d+'
  HOST_BYTES: '\d+'
  OBSERVED_NS: '\d+'
  BOOL: 'true|false'
  PERF_TIME: '[\d.]+ (ns|µs|ms|s)'
  PERF_RATE: '[0-9]{1,3}(?:,[0-9]{3})* files/s \(\d+\.\d{3} GiB/s\)'
---
# The Five Axes Compose

Each axis is exercised on its own, then in combination.
Sizes and timestamps vary by filesystem and clock, so they are matched by named patterns
rather than elided — the field stays visible in a diff, which is the point of a golden.

## View: One Scan, Four Shapes

### Summary Is One Aggregate Row

```console
$ fdu --cache off --view summary --size apparent project
     269 B  7 files, 3 directories (128 B gitignored)
! note: totals include gitignored sizes
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Types Use Stable Classification IDs

Exact filenames, compound extensions, and ordinary extensions resolve through the
compiled type rules.
The extensionless `Makefile` therefore remains visible as `make`.

```console
$ fdu --cache off --view types --size apparent project
     128 B   47.6%  archive            1 file
      71 B   26.4%  markdown           2 files
      36 B   13.4%  rust               2 files
      28 B   10.4%  make               1 file
       6 B    2.2%  unknown            1 file
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Extensions Preserve the Original Raw Grouping

Compound extensions fold to their full tail, so `archive.tar.gz` is `.tar.gz` rather
than `.gz`.

The rows are a partition of the tree rather than a selection from it, so they sum to
what the summary reports.
A name with no extension — `Makefile` here, and `.gitignore` or `README` elsewhere —
goes under `(none)` rather than dropping out of the roll-up, which is what the view used
to do: three rows totalling 235 bytes reported on a tree of 263, with nothing in the
output to say which 28 bytes were unaccounted for.
The label is parenthesised and dot-free, and a derived extension always carries its dot,
so the two can never collide.

```console
$ fdu --cache off --view extensions,summary --size apparent project
EXTENSIONS
     128 B  .tar.gz      1 file (128 B gitignored)
      71 B  .md          2 files
      36 B  .rs          2 files
      34 B  (none)       2 files

SUMMARY
     269 B  7 files, 3 directories (128 B gitignored)
! note: totals include gitignored sizes
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Extensions Are Raw, Not File Rollup’s Logical Extensions

A file name has three extension levels, and this view uses the raw one.
Three of these names would land on a different pile at File Rollup Format’s logical
level, which admits only ASCII alphanumeric components and keeps up to two: `file.c++`
and `notes.md~` would fall under `(none)`, and `release.v2.zip` would be `.v2.zip`.
`archive.tar.gz` is `.tar.gz` at every level.
The `classify` module documentation tabulates all three levels.

```console
$ fdu --cache off --view extensions --size apparent extension-levels
      40 B  .tar.gz      1 file
      32 B  .zip         1 file
      25 B  .c++         1 file
      10 B  .md~         1 file
! perf: took [PERF_TIME] to walk 4 files (107 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Files Keep One Path per Row

The report section keeps one path per row; the one-shot text footer follows it.
Programmatic consumers use a machine format, which omits transient performance data.

```console
$ fdu --cache off --view files --kind file --size apparent project
.gitignore
Makefile
README.md
dist[SEP]acorn-0.1.0.tar.gz
docs[SEP]FAQ.MD
src[SEP]alpha.rs
src[SEP]omega.rs
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Tree Reports Every Directory’s Roll-Up

```console
$ fdu --cache off --view tree --size apparent --depth all project
██████████   100%       269 B  [AGE]  . 7 files (128 B gitignored)
█████░░░░░    48%       128 B  [AGE]    dist/ 1 file (128 B gitignored)
█████░░░░░    48%       128 B  [AGE]      acorn-0.1.0.tar.gz (128 B gitignored)
██░░░░░░░░    18%        48 B  [AGE]    README.md
█░░░░░░░░░    13%        36 B  [AGE]    src/ 2 files
█░░░░░░░░░     7%        18 B  [AGE]      alpha.rs
█░░░░░░░░░     7%        18 B  [AGE]      omega.rs
█░░░░░░░░░    10%        28 B  [AGE]    Makefile
█░░░░░░░░░     9%        23 B  [AGE]    docs/ 1 file
█░░░░░░░░░     9%        23 B  [AGE]      FAQ.MD
░░░░░░░░░░     2%         6 B  [AGE]    .gitignore
! note: totals include gitignored sizes
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Several Views Come Back in Request Order, From One Scan

More than one view in a text report means more than one block of similar-looking rows,
so each is introduced by an all-caps header naming the view that produced it.
The header is what makes request order legible instead of something the reader has to
remember; a single-view report has nothing to disambiguate and stays bare.

```console
$ fdu --cache off --view summary,types --size apparent --limit 1 project
SUMMARY
     269 B  7 files, 3 directories (128 B gitignored)

TYPES  (1 of 5)
     128 B   47.6%  archive            1 file
! note: totals include gitignored sizes
! tip: show more: --limit=all
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

## Selection: Filters Are Query-Time, Not Scan-Time

### Include Narrows by Glob

```console
$ fdu --cache off --view files --include "*.rs" project
src[SEP]alpha.rs
src[SEP]omega.rs
! note: selected 2 of 7 files, [HUMAN_SIZE] of [HUMAN_SIZE]
! perf: took [PERF_TIME] to walk 7 files ([HUMAN_SIZE]) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Brace Globs Survive Because Pattern Flags Are Repeatable

A comma-split would shred `*.{md,rs}`, which is why only closed vocabularies are lists.

```console
$ fdu --cache off --view files --include "*.{md,rs}" project
README.md
src[SEP]alpha.rs
src[SEP]omega.rs
! note: selected 3 of 7 files, [HUMAN_SIZE] of [HUMAN_SIZE]
! perf: took [PERF_TIME] to walk 7 files ([HUMAN_SIZE]) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Exclude Beats Include

```console
$ fdu --cache off --view files --include "*.{md,rs}" --exclude "src/**" project
README.md
! note: selected 1 of 7 files, [HUMAN_SIZE] of [HUMAN_SIZE]
! perf: took [PERF_TIME] to walk 7 files ([HUMAN_SIZE]) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Kind Selects What an Entry Is

```console
$ fdu --cache off --view files --kind dir project
dist
docs
src
! note: selected 4 of 7 files, [HUMAN_SIZE] of [HUMAN_SIZE]
! perf: took [PERF_TIME] to walk 7 files ([HUMAN_SIZE]) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Every Tally Counts Only What the Selection Admits

A directory is an entry like any other, so a selection that rejects it must leave it out
of the count as well as out of the listing.
`--kind file` used to answer “6 files, 3 directories”, which disagreed with the files
view over the very same query — the walk counted every directory it descended into
rather than every directory the selection kept.
Descending is still unconditional: rejecting a directory hides it from the tally, never
what is underneath it.

```console
$ fdu --cache off --view summary --kind file --size apparent project
     269 B  7 files, 0 directories (128 B gitignored)
! note: totals include gitignored sizes
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --view summary --kind dir --size apparent project
     187 B  4 files, 3 directories (128 B gitignored)
! note: totals include gitignored sizes
! note: selected 4 of 7 files, 187 B of 269 B
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Min-Size Follows the Selected Metric

```console
$ fdu --cache off --view files --kind file --min-size 100 --size apparent project
dist[SEP]acorn-0.1.0.tar.gz
! note: selected 1 of 7 files, 128 B of 269 B
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Sort and Limit Compose Into a Top-N, With No Dedicated View

```console
$ fdu --cache off --view files --kind file --sort size --limit 2 --size apparent project
dist[SEP]acorn-0.1.0.tar.gz
README.md
! note: display limits: 2 of 7 rows shown
! tip: show more: --limit=all
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Reverse Flips Whatever Order Is in Effect

```console
$ fdu --cache off --view files --kind file --sort size --reverse --limit 2 --size apparent project
.gitignore
src[SEP]omega.rs
! note: display limits: 2 of 7 rows shown
! tip: show more: --limit=all
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Depth Bounds the Rendered Tree, Not the Scan

`--depth 0` keeps du’s meaning: totals for the root and nothing beneath it.

```console
$ fdu --cache off --view tree --depth 0 --size apparent project
██████████   100%       269 B  [AGE]  . 7 files (128 B gitignored)
██████████   100%       269 B  [AGE_BLANK]    … and 7 more files
! note: totals include gitignored sizes and descendants
! note: display limits: depth 0
! tip: show more: --depth=all
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Every Row Says How Much of It .gitignore Ignores

`project/.gitignore` ignores `dist/`, so the summary, every tree row, and every
extension row end with the part of their size those rules ignore.
The share is left off a row with nothing ignored, and the performance line counts the
rule files read, which is what separates a row with nothing ignored from a report that
read no rules.

```console
$ fdu --cache off --view summary,tree,extensions --size apparent project
SUMMARY
     269 B  7 files, 3 directories (128 B gitignored)

TREE
██████████   100%       269 B  [AGE]  . 7 files (128 B gitignored)
█████░░░░░    48%       128 B  [AGE]    dist/ 1 file (128 B gitignored)
█████░░░░░    48%       128 B  [AGE]      acorn-0.1.0.tar.gz (128 B gitignored)
██░░░░░░░░    18%        48 B  [AGE]    README.md
█░░░░░░░░░    13%        36 B  [AGE]    src/ 2 files
█░░░░░░░░░     7%        18 B  [AGE]      alpha.rs
█░░░░░░░░░     7%        18 B  [AGE]      omega.rs
█░░░░░░░░░    10%        28 B  [AGE]    Makefile
█░░░░░░░░░     9%        23 B  [AGE]    docs/ 1 file
█░░░░░░░░░     9%        23 B  [AGE]      FAQ.MD
░░░░░░░░░░     2%         6 B  [AGE]    .gitignore

EXTENSIONS
     128 B  .tar.gz      1 file (128 B gitignored)
      71 B  .md          2 files
      36 B  .rs          2 files
      34 B  (none)       2 files
! note: totals include gitignored sizes
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Ignored Entries Are a Selection, and Sizes Follow It

`--ignored exclude` reports only what no rule ignores, so the wholly ignored `dist`
subtree is absent and rows rank by what is left.
`--ignored only` reports the other side, and a row that is all ignored does not repeat
its size as a share.

```console
$ fdu --cache off --view summary,tree --ignored exclude --size apparent project
SUMMARY
     141 B  6 files, 2 directories

TREE
██████████   100%       141 B  [AGE]  . 6 files
███░░░░░░░    34%        48 B  [AGE]    README.md
███░░░░░░░    26%        36 B  [AGE]    src/ 2 files
█░░░░░░░░░    13%        18 B  [AGE]      alpha.rs
█░░░░░░░░░    13%        18 B  [AGE]      omega.rs
██░░░░░░░░    20%        28 B  [AGE]    Makefile
██░░░░░░░░    16%        23 B  [AGE]    docs/ 1 file
██░░░░░░░░    16%        23 B  [AGE]      FAQ.MD
░░░░░░░░░░     4%         6 B  [AGE]    .gitignore
! perf: took [PERF_TIME] to walk 6 files (141 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --view summary,tree --ignored only --size apparent project
SUMMARY
     128 B  1 file, 1 directory

TREE
██████████   100%       128 B  [AGE]  . 1 file
██████████   100%       128 B  [AGE]    dist/ 1 file
██████████   100%       128 B  [AGE]      acorn-0.1.0.tar.gz
! perf: took [PERF_TIME] to walk 2 files (134 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Machine Rows Mark Each Entry, and Null Means No Rule Was Read

A file row carries `ignored: true` or `false`, so the question “which files do the rules
cover?” is one listing.
Under `--ignored only`, `scanned` counts what the rules cover, not the directories
walked to reach it or the `.gitignore` read, so the same selection narrows nothing and
has no note. Under `--no-gitignore` no rule is read, and every share is `null` rather
than a zero.

```console
$ fdu --cache off --view files --ignored only --kind file --format jsonl --size apparent project
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "files": 15}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "only"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["files"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 1, "dirs": 0, "bytes": 128, "allocated": [ALLOCATED]}, "scanned": {"files": 1, "dirs": 1, "bytes": 128, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 1, "rules": 1, "refused": 0, "refusals": []}, "analysis": null}
{"view": "files", "bound": null, "files": [{"path": "dist[JSON_SEP]acorn-0.1.0.tar.gz", "portable_path": "dist/acorn-0.1.0.tar.gz", "kind": "file", "bytes": 128, "allocated": [ALLOCATED], "time_ns": [MTIME_NS], "files": null, "dirs": null, "complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "mtime_ns": [MTIME_NS], "changed_ns": [MTIME_NS], "ignored": true, "sort_value": null, "classification": {"file_type": "archive", "family": "binary", "source": "compound_extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}}]}
? 0
```

```console
$ fdu --cache off --view summary --no-gitignore --format json --size apparent project
{
  "schema": "fdu.report/15",
  "section_versions": {"envelope": 15, "summary": 15},
  "generator": "fdu 0.8.1",
  "root": "[SCAN_PATH]",
  "age_reference_ns": [AGE_NS],
  "age_reference_at": "[RFC3339]",
  "request": {
    "scope": {
      "max_depth": null,
      "follow_symlinks": false,
      "one_filesystem": false,
      "exclude_special": false,
      "read_controls": false,
      "population": "include"
    },
    "analyze": [],
    "size": "apparent",
    "time": "changed",
    "sort_metric": null,
    "views": ["summary"],
    "omitted_views": []
  },
  "status": {
    "complete": true,
    "coverage": {"kind": "complete"},
    "errors": [],
    "errors_omitted": 0
  },
  "selected": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]},
  "scanned": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]},
  "provenance": {
    "source": "cold_scan",
    "freshness": "fresh",
    "scan_started_at": "[RFC3339]",
    "generated_at": "[RFC3339]",
    "tiers": {
      "entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]},
      "content": null
    }
  },
  "ignore_rules": null,
  "analysis": null,
  "reports": [
    {
      "view": "summary",
      "summary": {
        "files": 7,
        "dirs": 3,
        "symlinks": 0,
        "others": 0,
        "incomplete_dirs": 0,
        "children_complete": true,
        "bytes": 269,
        "allocated": [ALLOCATED],
        "ignored": null,
        "newest_file_time_ns": [MTIME_NS]
      }
    }
  ]
}
? 0
```

### Recent Ranks Gitignored Files Last

`recent` answers “what changed recently?”, and a dependency install writes many newer
files than the work around it.
So when no sort is chosen, the view fills its bound with files no rule ignores, newest
first, and only then with gitignored ones, and shows the page newest first.
Here `deps/` holds the two newest files: the newer, `deps/b.js`, fills the fourth row,
and the note counts `deps/a.js`, which time alone would have shown.
Machine output gives the same count as the section’s `ignored_demoted`.

```console
$ node -e "const fs=require('node:fs'); const at=(p,y)=>fs.utimesSync(p,new Date(y+'-01-01T00:00:00Z'),new Date(y+'-01-01T00:00:00Z')); fs.mkdirSync('recent/src',{recursive:true}); fs.mkdirSync('recent/deps'); for (const [p,c,y] of [['recent/.gitignore','deps/\n',2001],['recent/src/main.rs','fn main() {}\n',2003],['recent/notes.md','# Notes\n',2004],['recent/deps/a.js','a()\n',2005],['recent/deps/b.js','b()\n',2006]]) { fs.writeFileSync(p,c); at(p,y); } console.log('recent fixture prepared')"
recent fixture prepared
? 0
```

```console
$ fdu --cache off --view recent --time modified --limit 4 --size apparent recent
2006-01-01T00:00:00.000000000Z  deps[SEP]b.js
2004-01-01T00:00:00.000000000Z  notes.md
2003-01-01T00:00:00.000000000Z  src[SEP]main.rs
2001-01-01T00:00:00.000000000Z  .gitignore
! note: display limits: 4 of 5 rows shown
! note: gitignored files rank last: 1 newer not shown
! tip: show more: --limit=all
! perf: took [PERF_TIME] to walk 5 files (35 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

Reading no rules is the scope that ranks by time alone.

```console
$ fdu --cache off --view recent --time modified --limit 4 --size apparent --no-gitignore recent
2006-01-01T00:00:00.000000000Z  deps[SEP]b.js
2005-01-01T00:00:00.000000000Z  deps[SEP]a.js
2004-01-01T00:00:00.000000000Z  notes.md
2003-01-01T00:00:00.000000000Z  src[SEP]main.rs
! note: display limits: 4 of 5 rows shown
! tip: show more: --limit=all
! perf: took [PERF_TIME] to walk 5 files (35 B) at [PERF_RATE]; gitignore not read; content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

`--sort` is strict, on `recent` as on every view: `--sort time` is time order alone,
with no note.

```console
$ fdu --cache off --view recent --time modified --limit 4 --size apparent --sort time recent
2006-01-01T00:00:00.000000000Z  deps[SEP]b.js
2005-01-01T00:00:00.000000000Z  deps[SEP]a.js
2004-01-01T00:00:00.000000000Z  notes.md
2003-01-01T00:00:00.000000000Z  src[SEP]main.rs
! note: display limits: 4 of 5 rows shown
! tip: show more: --limit=all
! perf: took [PERF_TIME] to walk 5 files (35 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

Every other key is as strict.
`--sort size --reverse` puts the smallest files first, so the two gitignored ones lead
the page, again with no note.

```console
$ fdu --cache off --view recent --time modified --limit 4 --size apparent --sort size --reverse recent
2006-01-01T00:00:00.000000000Z  deps[SEP]b.js
2005-01-01T00:00:00.000000000Z  deps[SEP]a.js
2001-01-01T00:00:00.000000000Z  .gitignore
2004-01-01T00:00:00.000000000Z  notes.md
! note: display limits: 4 of 5 rows shown
! tip: show more: --limit=all
! perf: took [PERF_TIME] to walk 5 files (35 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### A Selection by Ignored State Needs the Rules

```console
$ fdu --cache off --no-gitignore --ignored only project
fdu: --ignored=only needs .gitignore classification, and --no-gitignore turned it off; drop one of them
? 2
```

### A Rule File the Budget Refuses Is Named, and Sizes Stay Exact

A `.gitignore` with a line over the 16 KiB line limit is refused rather than ending the
scan.
The note names where the split is not exact and the flag that raises the limit that
fired, not the other one.

```console
$ node -e "const fs=require('node:fs'); fs.mkdirSync('long-rule'); fs.writeFileSync('long-rule/.gitignore', 'x'.repeat(16385) + '\n'); fs.writeFileSync('long-rule/kept.txt', 'kept\n')"
? 0
```

```console
$ fdu --cache off --view summary --size apparent long-rule
    16 KiB  2 files, 0 directories
! note: ignore classification incomplete: 1 ignore file not applied (1 with a line over the 16 KiB line limit); affected: .
! note: gitignored subtotals are unavailable where governing rules could not be verified
! tip: apply refused ignore files: raise --gitignore-line-limit above 16 KiB, or set it to all
! perf: took [PERF_TIME] to walk 2 files (16 KiB) at [PERF_RATE]; 0 gitignore rules (1 file), 1 refused; content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

## Format: Every View in Every Serialization

### JSON Carries the Versioned Envelope

```console
$ fdu --cache off --view summary --format json --size apparent project
{
  "schema": "fdu.report/15",
  "section_versions": {"envelope": 15, "summary": 15},
  "generator": "fdu 0.8.1",
  "root": "[SCAN_PATH]",
  "age_reference_ns": [AGE_NS],
  "age_reference_at": "[RFC3339]",
  "request": {
    "scope": {
      "max_depth": null,
      "follow_symlinks": false,
      "one_filesystem": false,
      "exclude_special": false,
      "read_controls": true,
      "population": "include"
    },
    "analyze": [],
    "size": "apparent",
    "time": "changed",
    "sort_metric": null,
    "views": ["summary"],
    "omitted_views": []
  },
  "status": {
    "complete": true,
    "coverage": {"kind": "complete"},
    "errors": [],
    "errors_omitted": 0
  },
  "selected": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]},
  "scanned": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]},
  "provenance": {
    "source": "cold_scan",
    "freshness": "fresh",
    "scan_started_at": "[RFC3339]",
    "generated_at": "[RFC3339]",
    "tiers": {
      "entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]},
      "content": null
    }
  },
  "ignore_rules": {
    "limits": {"budget": 4194304, "line_limit": 16384},
    "applied": 1,
    "rules": 1,
    "refused": 0,
    "refusals": []
  },
  "analysis": null,
  "reports": [
    {
      "view": "summary",
      "summary": {
        "files": 7,
        "dirs": 3,
        "symlinks": 0,
        "others": 0,
        "incomplete_dirs": 0,
        "children_complete": true,
        "bytes": 269,
        "allocated": [ALLOCATED],
        "ignored": {"files": 1, "dirs": 1, "bytes": 128, "allocated": [ALLOCATED]},
        "newest_file_time_ns": [MTIME_NS]
      }
    }
  ]
}
! note: totals include gitignored sizes
? 0
```

### JSONL Is One Document per Line

```console
$ fdu --cache off --view types --format jsonl --size apparent --limit 1 project
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "types": 14}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["types"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]}, "scanned": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 1, "rules": 1, "refused": 0, "refusals": []}, "analysis": null}
{"view": "types", "metrics": {"group": "type", "share_metric": "apparent_bytes", "bound": {"shown": 1, "total": 5}, "share_omitted": 0, "total": {"id": "total", "family": "unknown", "files": 7, "bytes": 269, "allocated": [ALLOCATED], "share": {"numerator": 269, "denominator": 269}, "metrics": {}, "coverage": {}, "detection": {"sources": {"exact_filename": 1, "compound_extension": 1, "extension": 4, "unknown": 1}, "confidence": {"certain": 6, "heuristic": 1}, "flags": {"generated": 0, "vendored": 0, "documentation": 2}}}, "rows": [{"id": "archive", "family": "binary", "files": 1, "bytes": 128, "allocated": [ALLOCATED], "share": {"numerator": 128, "denominator": 269}, "metrics": {}, "coverage": {}, "detection": {"sources": {"compound_extension": 1}, "confidence": {"certain": 1}, "flags": {"generated": 0, "vendored": 0, "documentation": 0}}}]}}
! note: display limits: 1 of 5 rows shown
! tip: show more: --limit=all
? 0
```

### YAML Quotes Only What Would Be Ambiguous

```console
$ fdu --cache off --view summary --format yaml --size apparent project
schema: fdu.report/15
section_versions: {envelope: 15, summary: 15}
generator: "fdu 0.8.1"
root: [SCAN_PATH]
age_reference_ns: [AGE_NS]
age_reference_at: "[RFC3339]"
request:
  scope:
    max_depth: null
    follow_symlinks: false
    one_filesystem: false
    exclude_special: false
    read_controls: true
    population: include
  analyze: []
  size: apparent
  time: changed
  sort_metric: null
  views: [summary]
  omitted_views: []
status:
  complete: true
  coverage: {kind: complete}
  errors: []
  errors_omitted: 0
selected: {files: 7, dirs: 3, bytes: 269, allocated: [ALLOCATED]}
scanned: {files: 7, dirs: 3, bytes: 269, allocated: [ALLOCATED]}
provenance:
  source: cold_scan
  freshness: fresh
  scan_started_at: "[RFC3339]"
  generated_at: "[RFC3339]"
  tiers:
    entries: {source: scanned, freshness: fresh, observed_at_ns: [MTIME_NS]}
    content: null
ignore_rules:
  limits: {budget: 4194304, line_limit: 16384}
  applied: 1
  rules: 1
  refused: 0
  refusals: []
analysis: null
reports:
  -
    view: summary
    summary:
      files: 7
      dirs: 3
      symlinks: 0
      others: 0
      incomplete_dirs: 0
      children_complete: true
      bytes: 269
      allocated: [ALLOCATED]
      ignored: {files: 1, dirs: 1, bytes: 128, allocated: [ALLOCATED]}
      newest_file_time_ns: [MTIME_NS]
! note: totals include gitignored sizes
? 0
```

## Errors Name the Value and the Fix

An agent should be able to correct a command from its rejection alone.

### An Unknown View Lists Every Valid One

```console
$ fdu --cache off --view bogus project
fdu: invalid --view "bogus": expected one of list, summary, volumes, ages, tree, families, types, extensions, languages, code, documents, largest, recent, files, full
? 2
```

### The Unreleased View Alias Is Rejected

```console
$ fdu --cache off --view docs project
fdu: invalid --view "docs": expected one of list, summary, volumes, ages, tree, families, types, extensions, languages, code, documents, largest, recent, files, full
? 2
```

### A Repeated View Is a Typo, Not a No-Op

```console
$ fdu --cache off --view tree,tree project
fdu: invalid --view "tree,tree": "tree" appears more than once
? 2
```

### An Empty List Entry Is Rejected

```console
$ fdu --cache off --view tree,,types project
fdu: invalid --view "tree,,types": empty entry in the list
? 2
```

### An Unknown Format Lists Every Valid One

```console
$ fdu --cache off --format xml project
fdu: invalid --format "xml": expected one of text, tree, paths, long, json, jsonl, yaml
? 2
```

### Fractional Ages Point at the Compound Spelling

```console
$ fdu --cache off --since 1.5h project
fdu: invalid time "1.5h": fractional ages are not supported; write them as compounds, as in `1h30m` rather than `1.5h`
? 2
```

### Calendar Units Point at Days

```console
$ fdu --cache off --before 3months project
fdu: invalid time "3months": calendar units are not supported because they are not a fixed length; use days, as in `91d`
? 2
```

### Local Timestamps Ask for an Offset Rather Than Guessing

Guessing UTC would answer a prompt in another timezone hours off, in silence.

```console
$ fdu --cache off --since 2026-08-10 project
fdu: invalid time "2026-08-10": local date and time are not supported yet because resolving one needs a time-zone database; write an RFC 3339 timestamp with an offset, as in `2026-08-10T12:30:00Z` or `2026-08-10T12:30:00-08:00`, or use `@` epoch seconds
? 2
```

### An Unknown Size Unit Lists the Accepted Ones

```console
$ fdu --cache off --min-size 10X project
fdu: invalid size "10X": unknown size unit "X"; use B, K/KB, M/MB, G/GB, T/TB, P/PB, or the binary forms KiB, MiB, GiB, TiB, PiB
? 2
```

### A Malformed Glob Says Which Delimiter Is Unmatched

```console
$ fdu --cache off --include "{a,b" project
fdu: invalid pattern "{a,b": unmatched `{` in pattern
? 2
```

### A Bad Bound Names Both Accepted Forms

```console
$ fdu --cache off --depth two project
fdu: invalid --depth "two": expected a whole number or `all`
? 2
```

### A Renamed Flag or Sort Key Names Its Replacement

0.6.0 renamed the time-window flags and the time sort key, and changed the clock they
read. Each old spelling is refused with the new one and the setting that reads the old
clock. None is an alias: nothing is scanned.

```console
$ fdu --cache off --kind file --modified-since 24h project
! fdu: --modified-since was renamed --since in 0.6.0, and the window reads change time unless --time=modified is given
? 2
```

```console
$ fdu --cache off --kind dir --modified-before=30d project
! fdu: --modified-before was renamed --before in 0.6.0, and the window reads change time unless --time=modified is given
? 2
```

```console
$ fdu --cache off --view files --sort mtime project
! fdu: invalid --sort "mtime": mtime was renamed time in 0.6.0, and it orders by change time unless --time=modified is given
? 2
```

## Mode: Cache Policy Is Explicit, and Never Silently Stale

Every report says which tier answered it, so no policy can quietly serve old data.

### `--cache on` Scans Cold and Leaves a Snapshot

```console
$ fdu --cache on --view tree --format jsonl --size apparent project
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "tree": 15}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["tree"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]}, "scanned": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 1, "rules": 1, "refused": 0, "refusals": []}, "analysis": null}
{"view": "tree", "limits": {"depth": 5, "min_share": "1%", "breadth": null, "rows": null}, "tree": {"name": ".", "path": "", "portable_path": "", "kind": "dir", "entry_ignored": false, "bytes": 269, "allocated": [ALLOCATED], "files": 7, "dirs": 3, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 1, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "dist", "path": "dist", "portable_path": "dist", "kind": "dir", "entry_ignored": true, "bytes": 128, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 0, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "acorn-0.1.0.tar.gz", "path": "dist[JSON_SEP]acorn-0.1.0.tar.gz", "portable_path": "dist/acorn-0.1.0.tar.gz", "kind": "file", "entry_ignored": true, "bytes": 128, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 0, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "archive", "family": "binary", "source": "compound_extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, {"name": "README.md", "path": "README.md", "portable_path": "README.md", "kind": "file", "entry_ignored": false, "bytes": 48, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "markdown", "family": "prose", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": true}}, "truncated": false, "omissions": [], "children": []}, {"name": "src", "path": "src", "portable_path": "src", "kind": "dir", "entry_ignored": false, "bytes": 36, "allocated": [ALLOCATED], "files": 2, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "alpha.rs", "path": "src[JSON_SEP]alpha.rs", "portable_path": "src/alpha.rs", "kind": "file", "entry_ignored": false, "bytes": 18, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "rust", "family": "code", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}, {"name": "omega.rs", "path": "src[JSON_SEP]omega.rs", "portable_path": "src/omega.rs", "kind": "file", "entry_ignored": false, "bytes": 18, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "rust", "family": "code", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, {"name": "Makefile", "path": "Makefile", "portable_path": "Makefile", "kind": "file", "entry_ignored": false, "bytes": 28, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "make", "family": "code", "source": "exact_filename", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}, {"name": "docs", "path": "docs", "portable_path": "docs", "kind": "dir", "entry_ignored": false, "bytes": 23, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "FAQ.MD", "path": "docs[JSON_SEP]FAQ.MD", "portable_path": "docs/FAQ.MD", "kind": "file", "entry_ignored": false, "bytes": 23, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "markdown", "family": "prose", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": true}}, "truncated": false, "omissions": [], "children": []}]}, {"name": ".gitignore", "path": ".gitignore", "portable_path": ".gitignore", "kind": "file", "entry_ignored": false, "bytes": 6, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "unknown", "family": "unknown", "source": "unknown", "confidence": "heuristic", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, "omissions": [], "remainder": null}
! note: totals include gitignored sizes
? 0
```

### The Next Run Scans Cold Again, Because Reading Cannot Pay

A one-shot report never loads the snapshot for a metadata query: revalidating one stats
every entry regardless, so the load would be added to the walk, never instead of it.
Under `auto` it writes nothing either, because no later report reads what it would
store; the snapshot `on` left stays for the stale answer below.
Sessions opened through the library hold their index and do amortise the load; this is
the one-shot contract only.

```console
$ fdu --view tree --format jsonl --size apparent project
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "tree": 15}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["tree"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]}, "scanned": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 1, "rules": 1, "refused": 0, "refusals": []}, "analysis": null}
{"view": "tree", "limits": {"depth": 5, "min_share": "1%", "breadth": null, "rows": null}, "tree": {"name": ".", "path": "", "portable_path": "", "kind": "dir", "entry_ignored": false, "bytes": 269, "allocated": [ALLOCATED], "files": 7, "dirs": 3, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 1, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "dist", "path": "dist", "portable_path": "dist", "kind": "dir", "entry_ignored": true, "bytes": 128, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 0, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "acorn-0.1.0.tar.gz", "path": "dist[JSON_SEP]acorn-0.1.0.tar.gz", "portable_path": "dist/acorn-0.1.0.tar.gz", "kind": "file", "entry_ignored": true, "bytes": 128, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 0, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "archive", "family": "binary", "source": "compound_extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, {"name": "README.md", "path": "README.md", "portable_path": "README.md", "kind": "file", "entry_ignored": false, "bytes": 48, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "markdown", "family": "prose", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": true}}, "truncated": false, "omissions": [], "children": []}, {"name": "src", "path": "src", "portable_path": "src", "kind": "dir", "entry_ignored": false, "bytes": 36, "allocated": [ALLOCATED], "files": 2, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "alpha.rs", "path": "src[JSON_SEP]alpha.rs", "portable_path": "src/alpha.rs", "kind": "file", "entry_ignored": false, "bytes": 18, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "rust", "family": "code", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}, {"name": "omega.rs", "path": "src[JSON_SEP]omega.rs", "portable_path": "src/omega.rs", "kind": "file", "entry_ignored": false, "bytes": 18, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "rust", "family": "code", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, {"name": "Makefile", "path": "Makefile", "portable_path": "Makefile", "kind": "file", "entry_ignored": false, "bytes": 28, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "make", "family": "code", "source": "exact_filename", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}, {"name": "docs", "path": "docs", "portable_path": "docs", "kind": "dir", "entry_ignored": false, "bytes": 23, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "FAQ.MD", "path": "docs[JSON_SEP]FAQ.MD", "portable_path": "docs/FAQ.MD", "kind": "file", "entry_ignored": false, "bytes": 23, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "markdown", "family": "prose", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": true}}, "truncated": false, "omissions": [], "children": []}]}, {"name": ".gitignore", "path": ".gitignore", "portable_path": ".gitignore", "kind": "file", "entry_ignored": false, "bytes": 6, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "unknown", "family": "unknown", "source": "unknown", "confidence": "heuristic", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, "omissions": [], "remainder": null}
! note: totals include gitignored sizes
? 0
```

### `--stale-ok` Answers Without Touching the Tree, and Says It Is Stale

```console
$ fdu --stale-ok --view tree --format jsonl --size apparent project
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "tree": 15}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["tree"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]}, "scanned": {"files": 7, "dirs": 3, "bytes": 269, "allocated": [ALLOCATED]}, "provenance": {"source": "cache_only", "freshness": "stale", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "cached", "freshness": "stale", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 1, "rules": 1, "refused": 0, "refusals": []}, "analysis": null}
{"view": "tree", "limits": {"depth": 5, "min_share": "1%", "breadth": null, "rows": null}, "tree": {"name": ".", "path": "", "portable_path": "", "kind": "dir", "entry_ignored": false, "bytes": 269, "allocated": [ALLOCATED], "files": 7, "dirs": 3, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 1, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "dist", "path": "dist", "portable_path": "dist", "kind": "dir", "entry_ignored": true, "bytes": 128, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 0, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "acorn-0.1.0.tar.gz", "path": "dist[JSON_SEP]acorn-0.1.0.tar.gz", "portable_path": "dist/acorn-0.1.0.tar.gz", "kind": "file", "entry_ignored": true, "bytes": 128, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 1, "dirs": 0, "bytes": 128, "allocated": [ALLOCATED]}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "archive", "family": "binary", "source": "compound_extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, {"name": "README.md", "path": "README.md", "portable_path": "README.md", "kind": "file", "entry_ignored": false, "bytes": 48, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "markdown", "family": "prose", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": true}}, "truncated": false, "omissions": [], "children": []}, {"name": "src", "path": "src", "portable_path": "src", "kind": "dir", "entry_ignored": false, "bytes": 36, "allocated": [ALLOCATED], "files": 2, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "alpha.rs", "path": "src[JSON_SEP]alpha.rs", "portable_path": "src/alpha.rs", "kind": "file", "entry_ignored": false, "bytes": 18, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "rust", "family": "code", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}, {"name": "omega.rs", "path": "src[JSON_SEP]omega.rs", "portable_path": "src/omega.rs", "kind": "file", "entry_ignored": false, "bytes": 18, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "rust", "family": "code", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, {"name": "Makefile", "path": "Makefile", "portable_path": "Makefile", "kind": "file", "entry_ignored": false, "bytes": 28, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "make", "family": "code", "source": "exact_filename", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}, {"name": "docs", "path": "docs", "portable_path": "docs", "kind": "dir", "entry_ignored": false, "bytes": 23, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": true, "children_complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": null, "truncated": false, "omissions": [], "children": [{"name": "FAQ.MD", "path": "docs[JSON_SEP]FAQ.MD", "portable_path": "docs/FAQ.MD", "kind": "file", "entry_ignored": false, "bytes": 23, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "markdown", "family": "prose", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": true}}, "truncated": false, "omissions": [], "children": []}]}, {"name": ".gitignore", "path": ".gitignore", "portable_path": ".gitignore", "kind": "file", "entry_ignored": false, "bytes": 6, "allocated": [ALLOCATED], "files": 1, "dirs": 0, "symlinks": 0, "others": 0, "incomplete_dirs": 0, "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0}, "newest_file_time_ns": [MTIME_NS], "time_ns": [MTIME_NS], "complete": null, "children_complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "classification": {"file_type": "unknown", "family": "unknown", "source": "unknown", "confidence": "heuristic", "flags": {"generated": false, "vendored": false, "documentation": false}}, "truncated": false, "omissions": [], "children": []}]}, "omissions": [], "remainder": null}
! note: totals include gitignored sizes
! warn: stale answer: served from the snapshot without filesystem verification; drop --stale-ok for a fresh answer
? 0
```

### Retired Policies Name Their Replacement

```console
$ fdu --cache only project
fdu: invalid --cache "only": answering from the snapshot alone is now --stale-ok
? 2
```

```console
$ fdu --cache refresh project
fdu: invalid --cache "refresh": removed; use on, which also writes after a one-shot report
? 2
```

```console
$ fdu --cache read-only project
fdu: invalid --cache "read-only": removed; auto no longer writes after a one-shot metadata report, and off reads nothing
? 2
```

### A Stale Answer Needs a Policy That Reads

```console
$ fdu --cache off --stale-ok project
fdu: --stale-ok answers from the snapshot, which --cache off never reads; drop one of them
? 2
```

### An Unknown Policy Lists Every Valid One

```console
$ fdu --cache sometimes project
fdu: invalid --cache "sometimes": expected one of auto, on, off
? 2
```

### The Unreleased Cache Alias Is Rejected

```console
$ fdu --cache readonly project
fdu: invalid --cache "readonly": expected one of auto, on, off
? 2
```

## Old Build Directories Use Subtree Size and Latest Activity

An old directory containing a recently modified file is excluded.
Empty old directories still match.
The paths are complete and size-ranked; long adds the same size and age.
The fixture dates its directories to 2000 by modification time, which a copy keeps; no
test can backdate a change time, so these sessions read `--time modified`.

```console
$ node bin/directory-builds.cjs
? 0
```

```console
$ fdu --cache off --size apparent --kind dir --include .venv --include node_modules --include target --before 30d --time modified --format paths builds
c[SEP]target
b[SEP]node_modules
a[SEP].venv
empty[SEP].venv
! note: selected 3 of 4 files, 150 B of 240 B
? 0
```

```console
$ fdu --cache off --size apparent --kind dir --include .venv --include node_modules --include target --before 30d --time modified --long builds
      70 B [AGE_YEARS]y c[SEP]target
      50 B [AGE_YEARS]y b[SEP]node_modules
      30 B [AGE_YEARS]y a[SEP].venv
       0 B [AGE_YEARS]y empty[SEP].venv
! note: selected 3 of 4 files, 150 B of 240 B
? 0
```

### A Time Bound Without a Kind Covers Directory Contents

Size and time bounds test a directory’s eligible subtree, and a directory they match
covers its contents in aggregate views.
The fixture created the top-level directories moments ago, so each of them has recent
activity of its own and covers everything beneath it: the summary counts every file in
the tree, where `--kind file --time modified` counts only the one file whose content was
written recently.
A time bound that selected everything says so, so the whole tree is not
read as written in the window.

```console
$ fdu --cache off --size apparent --since 30d --view summary builds
     240 B  4 files, 10 directories
! note: selected all 4 files, 240 B
! perf: took [PERF_TIME] to walk 4 files (240 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --size apparent --since 30d --kind file --time modified --view summary builds
      90 B  1 file, 0 directories
! note: selected 1 of 4 files, 90 B of 240 B
! perf: took [PERF_TIME] to walk 4 files (240 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

### Change Time Finds What Kept an Old Modification Time

The fixture stamped every payload with a 2000 modification time, as a copy that keeps
its source’s times does, and then touched one of them back to now.
Every time fdu reads is change time by default, the newer of modification and status
change, so all four arrived moments ago.
`--time modified` reads content age instead, by which one file is recent and three are
2000’s.

```console
$ fdu --cache off --size apparent --since 30d --kind file --view summary builds
     240 B  4 files, 0 directories
! note: selected all 4 files, 240 B
! perf: took [PERF_TIME] to walk 4 files (240 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --size apparent --since 30d --kind file --time modified --view summary builds
      90 B  1 file, 0 directories
! note: selected 1 of 4 files, 90 B of 240 B
! perf: took [PERF_TIME] to walk 4 files (240 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

The same window under each clock: nothing in the tree is a month old by change time, and
the three copies are by modification time.

```console
$ fdu --cache off --before 30d --kind file --sort name --format paths builds
! note: selected 0 of 4 files, [HUMAN_SIZE] of [HUMAN_SIZE]
? 0
```

```console
$ fdu --cache off --before 30d --time modified --kind file --sort name --format paths builds
a[SEP].venv[SEP]payload
b[SEP]node_modules[SEP]payload
c[SEP]target[SEP]payload
! note: selected 3 of 4 files, [HUMAN_SIZE] of [HUMAN_SIZE]
? 0
```

Every tree, list, and code row carries the time its column shows, so a tree sorts by it;
a type, extension, family, language, or document row carries none.
Beside a view the sort orders, as in `--view full`, those rows keep size order and a
note says so; asked for alone, the sort is refused rather than falling back to name
order.

```console
$ fdu --cache off --view tree,extensions --depth 0 --size apparent --sort time project
TREE
██████████   100%       269 B  [AGE]  . 7 files (128 B gitignored)
██████████   100%       269 B  [AGE_BLANK]    … and 7 more files

EXTENSIONS
     128 B  .tar.gz      1 file (128 B gitignored)
      71 B  .md          2 files
      36 B  .rs          2 files
      34 B  (none)       2 files
! note: totals include gitignored sizes and descendants
! note: display limits: depth 0
! note: extension rows carry no time, so they keep size order
! tip: show more: --depth=all
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --view types --sort time builds
fdu: invalid --sort "time": type, extension, family, language, and document rows carry no time: sort tree, list, files, largest, recent, or code rows by time
? 2
```

A view whose rows have a fixed order, `summary`, `ages`, or `volumes`, is ordered by no
sort, so it may sit beside a time sort; with only such views the sort would order
nothing, and it is refused rather than accepted and ignored.

```console
$ fdu --cache off --size apparent --view tree,ages --depth 0 --sort time builds
TREE
██████████   100%       240 B  [AGE]  . 4 files
██████████   100%       240 B  [AGE_BLANK]    … and 4 more files

AGES
     240 B  100.0%  under 1h     4 files
! note: totals include descendants
! note: display limits: below 1% of root, depth 0
! tip: show more: --min-share=0% --depth=all
! perf: took [PERF_TIME] to walk 4 files (240 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --view summary,ages --sort time builds
fdu: invalid --sort "time": summary, age band, and volume rows have a fixed order: sort tree, list, files, largest, recent, or code rows by time
? 2
```

### Ages Profile the Selection on the Report’s Clock

`--view ages` puts the selected files in fixed bands by age.
Every payload here arrived moments ago, so by change time all four are under an hour
old; by modification time the three copies are over three years old.
Text leaves empty bands out; machine output keeps every band, with its edges as ages and
as instants and a cumulative tally.

```console
$ fdu --cache off --size apparent --view ages builds
     240 B  100.0%  under 1h     4 files
! perf: took [PERF_TIME] to walk 4 files (240 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --size apparent --view ages --time modified builds
      90 B   37.5%  under 1h     1 file
     150 B   62.5%  over 3y      3 files
! perf: took [PERF_TIME] to walk 4 files (240 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

A band shows its gitignored part as a summary row does, and the report says, as a
summary does, that its sizes include it.

```console
$ fdu --cache off --size apparent --view ages project
     269 B  100.0%  under 1h     7 files (128 B gitignored)
! note: totals include gitignored sizes
! perf: took [PERF_TIME] to walk 7 files (269 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --size apparent --view ages --format jsonl builds
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "ages": 14}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["ages"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 4, "dirs": 10, "bytes": 240, "allocated": [ALLOCATED]}, "scanned": {"files": 4, "dirs": 10, "bytes": 240, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 0, "rules": 0, "refused": 0, "refusals": []}, "analysis": null}
{"view": "ages", "bands": [{"band": "future", "since_age_ns": 0, "before_age_ns": null, "since_ns": [MTIME_NS], "before_ns": null, "since_at": "[RFC3339]", "before_at": null, "files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}, {"band": "under 1h", "since_age_ns": 3600000000000, "before_age_ns": 0, "since_ns": [MTIME_NS], "before_ns": [MTIME_NS], "since_at": "[RFC3339]", "before_at": "[RFC3339]", "files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}, {"band": "1h to 1d", "since_age_ns": 86400000000000, "before_age_ns": 3600000000000, "since_ns": [MTIME_NS], "before_ns": [MTIME_NS], "since_at": "[RFC3339]", "before_at": "[RFC3339]", "files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}, {"band": "1d to 7d", "since_age_ns": 604800000000000, "before_age_ns": 86400000000000, "since_ns": [MTIME_NS], "before_ns": [MTIME_NS], "since_at": "[RFC3339]", "before_at": "[RFC3339]", "files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}, {"band": "7d to 30d", "since_age_ns": 2592000000000000, "before_age_ns": 604800000000000, "since_ns": [MTIME_NS], "before_ns": [MTIME_NS], "since_at": "[RFC3339]", "before_at": "[RFC3339]", "files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}, {"band": "30d to 90d", "since_age_ns": 7776000000000000, "before_age_ns": 2592000000000000, "since_ns": [MTIME_NS], "before_ns": [MTIME_NS], "since_at": "[RFC3339]", "before_at": "[RFC3339]", "files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}, {"band": "90d to 1y", "since_age_ns": 31557600000000000, "before_age_ns": 7776000000000000, "since_ns": [MTIME_NS], "before_ns": [MTIME_NS], "since_at": "[RFC3339]", "before_at": "[RFC3339]", "files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}, {"band": "1y to 3y", "since_age_ns": 94672800000000000, "before_age_ns": 31557600000000000, "since_ns": [MTIME_NS], "before_ns": [MTIME_NS], "since_at": "[RFC3339]", "before_at": "[RFC3339]", "files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}, {"band": "over 3y", "since_age_ns": null, "before_age_ns": 94672800000000000, "since_ns": null, "before_ns": [MTIME_NS], "since_at": null, "before_at": "[RFC3339]", "files": 0, "bytes": 0, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}, "cumulative": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}], "total": {"files": 4, "bytes": 240, "allocated": [ALLOCATED], "ignored": {"files": 0, "bytes": 0, "allocated": [ALLOCATED]}}}
? 0
```

### Volumes Put the Disk Beside the Tree

`--view volumes` gives each filesystem the report touches three lines: its capacity,
share in use, path, and type; what is available; and what this report counted there.
Capacity is the host’s, read when the report is, so it is matched here, while the layout
and the counted bytes are pinned.
`--scan-depth 0` reads capacity alone.

```console
$ fdu --cache off --size apparent --view volumes builds
[CAPACITY]  [IN_USE]  .[FS_TYPE]
                         [CAPACITY] available[POOL]
                         240 B counted by this report
! perf: took [PERF_TIME] to walk 4 files (240 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --size apparent --view volumes --scan-depth 0 builds
[CAPACITY]  [IN_USE]  .[FS_TYPE]
                         [CAPACITY] available[POOL]
                         0 B counted by this report
! perf: took [PERF_TIME] to walk 0 files (0 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --size apparent --view volumes --format jsonl builds
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "volumes": 14}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["volumes"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 4, "dirs": 10, "bytes": 240, "allocated": [ALLOCATED]}, "scanned": {"files": 4, "dirs": 10, "bytes": 240, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 0, "rules": 0, "refused": 0, "refusals": []}, "analysis": null}
{"view": "volumes", "observed_at_ns": [OBSERVED_NS], "observed_at": "[RFC3339]", "volumes": [{"device": [DEVICE], "path": "", "also_entered": [], "filesystem": [FS_NAME], "capacity_bytes": [HOST_BYTES], "available_bytes": [HOST_BYTES], "shares_pool": [BOOL], "unknown_reason": null, "counted": {"files": 4, "bytes": 240, "allocated": [ALLOCATED]}}]}
? 0
```

A filesystem entered at several paths, here two roots in one sandbox, is one row named
by the first, and what it counted is under all of them.
The note names the others, and machine output lists each in `also_entered`, as a row’s
path is written, so a consumer can find where the row’s bytes are.

```console
$ fdu --cache off --size apparent --view volumes builds/a builds/b
[CAPACITY]  [IN_USE]  builds[SEP]a[FS_TYPE]
                         [CAPACITY] available[POOL]
                         80 B counted by this report
! note: the filesystem at builds[SEP]a was also entered at builds[SEP]b
! perf: took [PERF_TIME] to walk 2 files (80 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

```console
$ fdu --cache off --size apparent --view volumes --format jsonl builds/a builds/b
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "volumes": 14}, "generator": "fdu 0.8.1", "root": null, "roots": [{"label": "builds[JSON_SEP]a", "path": "[SCAN_PATH]"}, {"label": "builds[JSON_SEP]b", "path": "[SCAN_PATH]"}], "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["volumes"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 2, "dirs": 2, "bytes": 80, "allocated": [ALLOCATED]}, "scanned": {"files": 2, "dirs": 2, "bytes": 80, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 0, "rules": 0, "refused": 0, "refusals": []}, "analysis": null}
{"view": "volumes", "observed_at_ns": [OBSERVED_NS], "observed_at": "[RFC3339]", "volumes": [{"device": [DEVICE], "root": 0, "path": "", "also_entered": [{"root": 1, "path": ""}], "filesystem": [FS_NAME], "capacity_bytes": [HOST_BYTES], "available_bytes": [HOST_BYTES], "shares_pool": [BOOL], "unknown_reason": null, "counted": {"files": 2, "bytes": 80, "allocated": [ALLOCATED]}}]}
! note: the filesystem at builds[SEP]a was also entered at builds[SEP]b
? 0
```

### A Directory at the Scan-Depth Boundary Has an Unknown Age

With `--scan-depth 2`, each `.venv` is retained but never listed.
Its size is a lower bound and its age is unknown, so it matches no modification bound,
and the row says so rather than reading as empty and old; the scope note goes to the
diagnostic stream, where a path listing keeps stdout to paths.

```console
$ fdu --cache off --size apparent --scan-depth 2 --kind dir --include .venv --sort name --long builds
       0 B  unknown a[SEP].venv
       0 B  unknown d[SEP].venv
       0 B  unknown empty[SEP].venv
! note: scanned to depth 2 only; totals cover that scope
? 0
```

```console
$ fdu --cache off --size apparent --scan-depth 2 --kind dir --include .venv --before 30d --format paths builds
! note: scanned to depth 2 only; totals cover that scope
? 0
```

```console
$ fdu --cache off --size apparent --scan-depth 2 --kind dir --include .venv --sort name --format jsonl builds
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "list": 15}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": 2, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": [], "size": "apparent", "time": "changed", "sort_metric": null, "views": ["list"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 0, "dirs": 3, "bytes": 0, "allocated": [ALLOCATED]}, "scanned": {"files": 0, "dirs": 10, "bytes": 0, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": null}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 0, "rules": 0, "refused": 0, "refusals": []}, "analysis": null}
{"view": "list", "bound": null, "files": [{"path": "a[JSON_SEP].venv", "portable_path": "a/.venv", "kind": "dir", "bytes": 0, "allocated": 0, "time_ns": [MTIME_NS], "files": 0, "dirs": 0, "complete": false, "age_ns": null, "time_at": null, "mtime_ns": [MTIME_NS], "changed_ns": [MTIME_NS], "ignored": false, "sort_value": null, "classification": null}, {"path": "d[JSON_SEP].venv", "portable_path": "d/.venv", "kind": "dir", "bytes": 0, "allocated": 0, "time_ns": [MTIME_NS], "files": 0, "dirs": 0, "complete": false, "age_ns": null, "time_at": null, "mtime_ns": [MTIME_NS], "changed_ns": [MTIME_NS], "ignored": false, "sort_value": null, "classification": null}, {"path": "empty[JSON_SEP].venv", "portable_path": "empty/.venv", "kind": "dir", "bytes": 0, "allocated": 0, "time_ns": [MTIME_NS], "files": 0, "dirs": 0, "complete": false, "age_ns": null, "time_at": null, "mtime_ns": [MTIME_NS], "changed_ns": [MTIME_NS], "ignored": false, "sort_value": null, "classification": null}]}
? 0
```

## A Row’s Age Is the Same on Every Route

The fixture stamps each time in the middle of its unit, so the ages read exactly.
`installed/` was installed three days ago from an archive that kept its files’
one-year-old times. Its own time is its newest activity, so it reads `3d`, where its
files alone would read `1y`. `docs/` holds a file newer than the directory, and the
root’s own time never counts, so the root reads the newest of its rows.
The fixture stamps modification times, which is all a test can backdate, so these
sessions read `--time modified`; by change time every row is moments old.

```console
$ node bin/directory-ages.cjs
? 0
```

The default tree is answered from the folded one-shot index.

```console
$ fdu --time modified --cache off --size apparent --depth all ages
██████████   100%       900 B   3d  . 3 files
████░░░░░░    44%       400 B   3d    installed/ 1 file
████░░░░░░    44%       400 B   1y      pkg/ 1 file
████░░░░░░    44%       400 B   1y        index.js
███░░░░░░░    33%       300 B  2mo    docs/ 1 file
███░░░░░░░    33%       300 B  2mo      notes.md
██░░░░░░░░    22%       200 B   1y    old/ 1 file
██░░░░░░░░    22%       200 B   1y      data.bin
! perf: took [PERF_TIME] to walk 3 files (900 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

`--cache on` builds the full index it can store, and shows the same ages.

```console
$ fdu --time modified --cache on --size apparent --depth all ages
██████████   100%       900 B   3d  . 3 files
████░░░░░░    44%       400 B   3d    installed/ 1 file
████░░░░░░    44%       400 B   1y      pkg/ 1 file
████░░░░░░    44%       400 B   1y        index.js
███░░░░░░░    33%       300 B  2mo    docs/ 1 file
███░░░░░░░    33%       300 B  2mo      notes.md
██░░░░░░░░    22%       200 B   1y    old/ 1 file
██░░░░░░░░    22%       200 B   1y      data.bin
! perf: took [PERF_TIME] to walk 3 files (900 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

`--long` measures each directory as a list row, and gives each the same age again.

```console
$ fdu --time modified --cache off --size apparent --kind dir --long ages
     400 B       3d installed
     400 B       1y installed[SEP]pkg
     300 B      2mo docs
     200 B       1y old
? 0
```

## Several Roots Report as One

`fdu project extension-levels` is what `fdu project` and `fdu extension-levels` would
answer, added: a `(total)` row, then each root as a row named by how it was given, with
every share of the total.

```console
$ fdu --cache off --size apparent project extension-levels
██████████   100%       376 B  [AGE]  (total) 11 files (128 B gitignored)
███████░░░    72%       269 B  [AGE]    project/ 7 files (128 B gitignored)
███░░░░░░░    34%       128 B  [AGE]      dist/ 1 file (128 B gitignored)
███░░░░░░░    34%       128 B  [AGE]        acorn-0.1.0.tar.gz (128 B gitignored)
█░░░░░░░░░    13%        48 B  [AGE]      README.md
█░░░░░░░░░    10%        36 B  [AGE]      src/ 2 files
░░░░░░░░░░     5%        18 B  [AGE]        alpha.rs
░░░░░░░░░░     5%        18 B  [AGE]        omega.rs
█░░░░░░░░░     7%        28 B  [AGE]      Makefile
█░░░░░░░░░     6%        23 B  [AGE]      docs/ 1 file
█░░░░░░░░░     6%        23 B  [AGE]        FAQ.MD
░░░░░░░░░░     2%         6 B  [AGE]      .gitignore
███░░░░░░░    28%       107 B  [AGE]    extension-levels/ 4 files
█░░░░░░░░░    11%        40 B  [AGE]      archive.tar.gz
█░░░░░░░░░     9%        32 B  [AGE]      release.v2.zip
█░░░░░░░░░     7%        25 B  [AGE]      file.c++
░░░░░░░░░░     3%        10 B  [AGE]      notes.md~
! note: totals include gitignored sizes
! perf: took [PERF_TIME] to walk 11 files (376 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

A root row never counts the root’s own time, as one root never does: `ages/installed`
reads `1y`, what `fdu ages/installed` shows at its root, where `fdu ages` shows its
`installed/` row at `3d`. The total is the newest activity under any root.

```console
$ fdu --time modified --cache off --size apparent --depth 1 ages/installed ages/docs
██████████   100%       700 B  2mo  (total) 2 files
██████░░░░    57%       400 B   1y    ages[SEP]installed/ 1 file
██████░░░░    57%       400 B   1y      pkg/ 1 file
████░░░░░░    43%       300 B  2mo    ages[SEP]docs/ 1 file
████░░░░░░    43%       300 B  2mo      notes.md
! note: display limits: depth 1
! tip: show more: --depth=all
! perf: took [PERF_TIME] to walk 2 files (700 B) at [PERF_RATE]; 0 gitignore rules (0 files); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

Flat rows are bounded once over every root, and text prints each path after its root’s
label, as `find project extension-levels` does.

```console
$ fdu --cache off --view files --kind file --sort size --limit 4 --size apparent project extension-levels
project[SEP]dist[SEP]acorn-0.1.0.tar.gz
project[SEP]README.md
extension-levels[SEP]archive.tar.gz
extension-levels[SEP]release.v2.zip
! note: display limits: 4 of 11 rows shown
! tip: show more: --limit=all
! perf: took [PERF_TIME] to walk 11 files (376 B) at [PERF_RATE]; 1 gitignore rule (1 file); content read 0 B; analysis 0 fresh, 0 cached; cold scan
? 0
```

By name, rows of different roots order by label and then by path, so the listing reads
as sorted; by name rather than by size here, since allocated sizes differ by platform.

```console
$ fdu --cache off --format paths --kind file --sort name project extension-levels
extension-levels[SEP]archive.tar.gz
extension-levels[SEP]file.c++
extension-levels[SEP]notes.md~
extension-levels[SEP]release.v2.zip
project[SEP].gitignore
project[SEP]Makefile
project[SEP]README.md
project[SEP]dist[SEP]acorn-0.1.0.tar.gz
project[SEP]docs[SEP]FAQ.MD
project[SEP]src[SEP]alpha.rs
project[SEP]src[SEP]omega.rs
? 0
```

Machine formats name the roots in the envelope, where `root` is null, and keep every
path relative to its root: the tree section has a `total` and one tree per root, each
carrying its own remainder.

```console
$ fdu --time modified --cache off --view tree --depth all --size apparent --format json ages/installed ages/docs
{
  "schema": "fdu.report/15",
  "section_versions": {"envelope": 15, "tree": 15},
  "generator": "fdu 0.8.1",
  "root": null,
  "roots": [
    {
      "label": "ages[JSON_SEP]installed",
      "path": "[SCAN_PATH]"
    },
    {
      "label": "ages[JSON_SEP]docs",
      "path": "[SCAN_PATH]"
    }
  ],
  "age_reference_ns": [AGE_NS],
  "age_reference_at": "[RFC3339]",
  "request": {
    "scope": {
      "max_depth": null,
      "follow_symlinks": false,
      "one_filesystem": false,
      "exclude_special": false,
      "read_controls": true,
      "population": "include"
    },
    "analyze": [],
    "size": "apparent",
    "time": "modified",
    "sort_metric": null,
    "views": ["tree"],
    "omitted_views": []
  },
  "status": {
    "complete": true,
    "coverage": {"kind": "complete"},
    "errors": [],
    "errors_omitted": 0
  },
  "selected": {"files": 2, "dirs": 1, "bytes": 700, "allocated": [ALLOCATED]},
  "scanned": {"files": 2, "dirs": 1, "bytes": 700, "allocated": [ALLOCATED]},
  "provenance": {
    "source": "cold_scan",
    "freshness": "fresh",
    "scan_started_at": "[RFC3339]",
    "generated_at": "[RFC3339]",
    "tiers": {
      "entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]},
      "content": null
    }
  },
  "ignore_rules": {
    "limits": {"budget": 4194304, "line_limit": 16384},
    "applied": 0,
    "rules": 0,
    "refused": 0,
    "refusals": []
  },
  "analysis": null,
  "reports": [
    {
      "view": "tree",
      "limits": {"depth": null, "min_share": "1%", "breadth": null, "rows": null},
      "tree": null,
      "total": {
        "bytes": 700,
        "allocated": [ALLOCATED],
        "files": 2,
        "dirs": 1,
        "symlinks": 0,
        "others": 0,
        "incomplete_dirs": 0,
        "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
        "newest_file_time_ns": [MTIME_NS],
        "time_ns": [MTIME_NS],
        "complete": true,
        "children_complete": true,
        "age_ns": [AGE_NS],
        "time_at": "[RFC3339]"
      },
      "trees": [
        {
          "root": 0,
          "tree": {
            "name": "ages[JSON_SEP]installed",
            "path": "",
            "portable_path": "",
            "kind": "dir",
            "entry_ignored": false,
            "bytes": 400,
            "allocated": [ALLOCATED],
            "files": 1,
            "dirs": 1,
            "symlinks": 0,
            "others": 0,
            "incomplete_dirs": 0,
            "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
            "newest_file_time_ns": [MTIME_NS],
            "time_ns": [MTIME_NS],
            "complete": true,
            "children_complete": true,
            "age_ns": [AGE_NS],
            "time_at": "[RFC3339]",
            "classification": null,
            "truncated": false,
            "omissions": [],
            "children": [
              {
                "name": "pkg",
                "path": "pkg",
                "portable_path": "pkg",
                "kind": "dir",
                "entry_ignored": false,
                "bytes": 400,
                "allocated": [ALLOCATED],
                "files": 1,
                "dirs": 0,
                "symlinks": 0,
                "others": 0,
                "incomplete_dirs": 0,
                "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
                "newest_file_time_ns": [MTIME_NS],
                "time_ns": [MTIME_NS],
                "complete": true,
                "children_complete": true,
                "age_ns": [AGE_NS],
                "time_at": "[RFC3339]",
                "classification": null,
                "truncated": false,
                "omissions": [],
                "children": [
                  {
                    "name": "index.js",
                    "path": "pkg[JSON_SEP]index.js",
                    "portable_path": "pkg/index.js",
                    "kind": "file",
                    "entry_ignored": false,
                    "bytes": 400,
                    "allocated": [ALLOCATED],
                    "files": 1,
                    "dirs": 0,
                    "symlinks": 0,
                    "others": 0,
                    "incomplete_dirs": 0,
                    "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
                    "newest_file_time_ns": [MTIME_NS],
                    "time_ns": [MTIME_NS],
                    "complete": null,
                    "children_complete": null,
                    "age_ns": [AGE_NS],
                    "time_at": "[RFC3339]",
                    "classification": {
                      "file_type": "javascript",
                      "family": "code",
                      "source": "extension",
                      "confidence": "certain",
                      "flags": {"generated": false, "vendored": false, "documentation": false}
                    },
                    "truncated": false,
                    "omissions": [],
                    "children": []
                  }
                ]
              }
            ]
          },
          "remainder": null
        },
        {
          "root": 1,
          "tree": {
            "name": "ages[JSON_SEP]docs",
            "path": "",
            "portable_path": "",
            "kind": "dir",
            "entry_ignored": false,
            "bytes": 300,
            "allocated": [ALLOCATED],
            "files": 1,
            "dirs": 0,
            "symlinks": 0,
            "others": 0,
            "incomplete_dirs": 0,
            "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
            "newest_file_time_ns": [MTIME_NS],
            "time_ns": [MTIME_NS],
            "complete": true,
            "children_complete": true,
            "age_ns": [AGE_NS],
            "time_at": "[RFC3339]",
            "classification": null,
            "truncated": false,
            "omissions": [],
            "children": [
              {
                "name": "notes.md",
                "path": "notes.md",
                "portable_path": "notes.md",
                "kind": "file",
                "entry_ignored": false,
                "bytes": 300,
                "allocated": [ALLOCATED],
                "files": 1,
                "dirs": 0,
                "symlinks": 0,
                "others": 0,
                "incomplete_dirs": 0,
                "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
                "newest_file_time_ns": [MTIME_NS],
                "time_ns": [MTIME_NS],
                "complete": null,
                "children_complete": null,
                "age_ns": [AGE_NS],
                "time_at": "[RFC3339]",
                "classification": {
                  "file_type": "markdown",
                  "family": "prose",
                  "source": "extension",
                  "confidence": "certain",
                  "flags": {"generated": false, "vendored": false, "documentation": false}
                },
                "truncated": false,
                "omissions": [],
                "children": []
              }
            ]
          },
          "remainder": null
        }
      ],
      "omissions": [],
      "remainder": null
    }
  ]
}
? 0
```

A root equal to or inside another is refused, naming both as given, because its paths
would count twice; a missing root fails as one root always has.

```console
$ fdu --cache off project project/src
! fdu: project[SEP]src is inside project; name one or the other
? 2
```

```console
$ fdu --cache off project ./project/
! fdu: .[SEP]project is the same directory as project; name one or the other
? 2
```

```console
$ fdu --cache off project missing
! fdu: I/O error at missing: [OS_ERROR]
? 1
```

Every PATH is a directory, so `fdu *` stops at the first file; the refusal names the
file as given and the command that names only the directories.

```console
$ fdu --cache off project project/README.md
! fdu: project[SEP]README.md is a file; fdu reports on directories (to name only the directories here: fdu */)
? 1
```

With one root, a delivery no route can carry is refused before the root is found to be a
file, as it was before several roots existed.

```console
$ fdu project/README.md --cache off --stale-ok
! fdu: --stale-ok answers from the snapshot, which --cache off never reads; drop one of them
? 2
```

The cache lifecycle acts on one root’s snapshot, so it takes one PATH.

```console
$ fdu --cache-status project extension-levels
! fdu: --cache-status takes one PATH; 2 were given
? 2
```
