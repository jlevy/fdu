# Evidence: Code-Structure Export Encodings, 2026-11-30

Raw output of the two measurement scripts cited by the
[code structure research brief](../research-2026-11-30-code-structure-and-semantic-indexes.md).
Both measure encoding size only, on one host, once; neither is a benchmark.

## fdu List Rows

fdu 0.6.0 on this repository at the brief’s revision, then
[report_row_sizes.py](../../../../explorations/code-structure/report_row_sizes.py):

```shell
fdu . --view list --analyze=code --sort code_lines --format json --limit all \
  --ignored=exclude --cache=off > list.json
python3 -I explorations/code-structure/report_row_sizes.py list.json
```

1,477 rows; the six fields are path, kind, bytes, files, `sort_value` (code lines), and
file type. “Every field, columnar” flattens nested objects into dotted columns and keeps
the rest of the report document.

| Encoding | Raw | gzip -6 |
| --- | ---: | ---: |
| List JSON as written (indented) | 1,127,417 B | 74,551 B |
| Same JSON, whitespace removed | 727,165 B | 68,015 B |
| Same answer, every field, columnar | 395,451 B | 59,053 B |
| Six fields, row objects | 213,645 B | 25,522 B |
| Six fields, columnar | 129,523 B | 21,652 B |

## Directory Tree Encodings

[encoding_sizes.py](../../../../explorations/code-structure/encoding_sizes.py) on
`~/.rustup` (3,427 directories, 73,928 files), zstd 1.5.7 and Apple gzip, macOS arm64:

| Encoding | Raw | gzip -6 | zstd -3 | zstd -19 |
| --- | ---: | ---: | ---: | ---: |
| nested.json | 5.75 MB | 0.48 MB | 0.41 MB | 0.28 MB |
| nested-minimal.json | 3.55 MB | 0.44 MB | 0.38 MB | 0.26 MB |
| nested-positional.json | 2.47 MB | 0.41 MB | 0.37 MB | 0.26 MB |
| paths.jsonl | 9.70 MB | 0.52 MB | 0.50 MB | 0.35 MB |
| rows.json | 2.76 MB | 0.44 MB | 0.44 MB | 0.30 MB |
| columnar.json | 2.60 MB | 0.36 MB | 0.29 MB | 0.21 MB |
| tables.sqlite | 2.73 MB | 0.86 MB | 0.83 MB | 0.65 MB |

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
