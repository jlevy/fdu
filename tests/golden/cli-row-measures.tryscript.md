---
sandbox: true
path:
  - $FDU_BIN
env:
  FORCE_COLOR: "0"
  LANG: C
  LC_ALL: C
  NO_COLOR: "1"
  TZ: UTC
patterns:
  JSON_SEP: '(?:/|\\\\)'
  AGE_NS: '-?\d+'
  RFC3339: '\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{9}Z'
  ALLOCATED: '\d+'
  MTIME_NS: '-?\d+'
  SCAN_PATH: '[^\r\n]+'
---
# Row Measures in JSON Lines

## Bounded Type Mix Keeps Partial Counts and an Exact Remainder

The row limit displays the source directory and its largest file.
The directory still counts all three files.
Its single named type is Rust, with one successful measurement and one invalid UTF-8
outcome. The remainder contains the Markdown file.
The separately displayed Rust file has its own estimates and a null type mix.

```console
$ node -e "const fs=require('node:fs'); fs.mkdirSync('row-metrics-project/src',{recursive:true}); fs.writeFileSync('row-metrics-project/src/good.rs','// Keep this source larger than the guide.\nfn main() {}\n'); fs.writeFileSync('row-metrics-project/src/guide.md','# Guide\n\nTwo words.\n'); fs.writeFileSync('row-metrics-project/src/bad.rs',Buffer.from([255,10])); console.log('row metrics fixture prepared')"
row metrics fixture prepared
? 0
```

```console
$ fdu --cache off --analyze all --view list --type-mix 1 --format jsonl --sort size --limit 2 --size apparent -q row-metrics-project
{"schema": "fdu.report/15", "section_versions": {"envelope": 15, "list": 15}, "generator": "fdu 0.8.1", "root": "[SCAN_PATH]", "age_reference_ns": [AGE_NS], "age_reference_at": "[RFC3339]", "request": {"scope": {"max_depth": null, "follow_symlinks": false, "one_filesystem": false, "exclude_special": false, "read_controls": true, "population": "include"}, "analyze": ["lines", "code", "words"], "size": "apparent", "time": "changed", "sort_metric": null, "type_mix": 1, "views": ["list"], "omitted_views": []}, "status": {"complete": true, "coverage": {"kind": "complete"}, "errors": [], "errors_omitted": 0}, "selected": {"files": 3, "dirs": 1, "bytes": 78, "allocated": [ALLOCATED]}, "scanned": {"files": 3, "dirs": 1, "bytes": 78, "allocated": [ALLOCATED]}, "provenance": {"source": "cold_scan", "freshness": "fresh", "scan_started_at": "[RFC3339]", "generated_at": "[RFC3339]", "tiers": {"entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}, "content": {"source": "scanned", "freshness": "fresh", "observed_at_ns": [MTIME_NS]}}}, "ignore_rules": {"limits": {"budget": 4194304, "line_limit": 16384}, "applied": 0, "rules": 0, "refused": 0, "refusals": []}, "analysis": {"analyze": ["lines", "code", "words"], "type_rules_fingerprint": 13905742316352078227, "options_fingerprint": 12638149817160282822, "analyzers": [{"id": "content-basic-v1", "version": 1}, {"id": "code-sloc-v1", "version": 6}, {"id": "text-logical-v1", "version": 1}, {"id": "markdown-prose-v1", "version": 2}]}}
{"view": "list", "bound": {"shown": 2, "total": 4}, "files": [{"path": "src", "portable_path": "src", "kind": "dir", "bytes": 78, "allocated": [ALLOCATED], "time_ns": [MTIME_NS], "files": 3, "dirs": 0, "complete": true, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "mtime_ns": [MTIME_NS], "changed_ns": [MTIME_NS], "ignored": false, "sort_value": null, "classification": null, "metrics": {"all": {"files": 3, "bytes": 78, "allocated_bytes": [ALLOCATED], "coverage": {"lines": {"measured_files": 2, "missing_records": 0, "outcomes": {"analyzed": 2, "invalid_utf8": 1}}, "code": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1, "invalid_utf8": 1, "unsupported": 1}}, "words": {"measured_files": 2, "missing_records": 0, "outcomes": {"analyzed": 2, "invalid_utf8": 1}}}, "physical_lines": 5, "blank_lines": 1, "nonblank_lines": 4, "raw_words": 15, "code_lines": 1, "comment_lines": 1, "code_blank_lines": 0, "paragraphs": 3, "visible_words": 3}, "unignored": {"files": 3, "bytes": 78, "allocated_bytes": [ALLOCATED], "coverage": {"lines": {"measured_files": 2, "missing_records": 0, "outcomes": {"analyzed": 2, "invalid_utf8": 1}}, "code": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1, "invalid_utf8": 1, "unsupported": 1}}, "words": {"measured_files": 2, "missing_records": 0, "outcomes": {"analyzed": 2, "invalid_utf8": 1}}}, "physical_lines": 5, "blank_lines": 1, "nonblank_lines": 4, "raw_words": 15, "code_lines": 1, "comment_lines": 1, "code_blank_lines": 0, "paragraphs": 3, "visible_words": 3}}, "estimates": {"all": {"logical_words": 15, "visible_logical_words": 3, "document_words": 14}, "unignored": {"logical_words": 15, "visible_logical_words": 3, "document_words": 14}}, "type_mix": {"types": [{"file_type": "rust", "family": "code", "metrics": {"all": {"files": 2, "bytes": 58, "allocated_bytes": [ALLOCATED], "coverage": {"lines": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1, "invalid_utf8": 1}}, "code": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1, "invalid_utf8": 1}}, "words": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1, "invalid_utf8": 1}}}, "physical_lines": 2, "blank_lines": 0, "nonblank_lines": 2, "raw_words": 11, "code_lines": 1, "comment_lines": 1, "code_blank_lines": 0, "paragraphs": 1, "visible_words": 0}, "unignored": {"files": 2, "bytes": 58, "allocated_bytes": [ALLOCATED], "coverage": {"lines": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1, "invalid_utf8": 1}}, "code": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1, "invalid_utf8": 1}}, "words": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1, "invalid_utf8": 1}}}, "physical_lines": 2, "blank_lines": 0, "nonblank_lines": 2, "raw_words": 11, "code_lines": 1, "comment_lines": 1, "code_blank_lines": 0, "paragraphs": 1, "visible_words": 0}}}], "others": {"omitted_distinct_values": 1, "metrics": {"all": {"files": 1, "bytes": 20, "allocated_bytes": [ALLOCATED], "coverage": {"lines": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}, "code": {"measured_files": 0, "missing_records": 0, "outcomes": {"unsupported": 1}}, "words": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}}, "physical_lines": 3, "blank_lines": 1, "nonblank_lines": 2, "raw_words": 4, "code_lines": null, "comment_lines": null, "code_blank_lines": null, "paragraphs": 2, "visible_words": 3}, "unignored": {"files": 1, "bytes": 20, "allocated_bytes": [ALLOCATED], "coverage": {"lines": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}, "code": {"measured_files": 0, "missing_records": 0, "outcomes": {"unsupported": 1}}, "words": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}}, "physical_lines": 3, "blank_lines": 1, "nonblank_lines": 2, "raw_words": 4, "code_lines": null, "comment_lines": null, "code_blank_lines": null, "paragraphs": 2, "visible_words": 3}}}}}, {"path": "src[JSON_SEP]good.rs", "portable_path": "src/good.rs", "kind": "file", "bytes": 56, "allocated": [ALLOCATED], "time_ns": [MTIME_NS], "files": null, "dirs": null, "complete": null, "age_ns": [AGE_NS], "time_at": "[RFC3339]", "mtime_ns": [MTIME_NS], "changed_ns": [MTIME_NS], "ignored": false, "sort_value": null, "classification": {"file_type": "rust", "family": "code", "source": "extension", "confidence": "certain", "flags": {"generated": false, "vendored": false, "documentation": false}}, "metrics": {"all": {"files": 1, "bytes": 56, "allocated_bytes": [ALLOCATED], "coverage": {"lines": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}, "code": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}, "words": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}}, "physical_lines": 2, "blank_lines": 0, "nonblank_lines": 2, "raw_words": 11, "code_lines": 1, "comment_lines": 1, "code_blank_lines": 0, "paragraphs": 1, "visible_words": 0}, "unignored": {"files": 1, "bytes": 56, "allocated_bytes": [ALLOCATED], "coverage": {"lines": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}, "code": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}, "words": {"measured_files": 1, "missing_records": 0, "outcomes": {"analyzed": 1}}}, "physical_lines": 2, "blank_lines": 0, "nonblank_lines": 2, "raw_words": 11, "code_lines": 1, "comment_lines": 1, "code_blank_lines": 0, "paragraphs": 1, "visible_words": 0}}, "estimates": {"all": {"logical_words": 11, "visible_logical_words": 0, "document_words": 11}, "unignored": {"logical_words": 11, "visible_logical_words": 0, "document_words": 11}}, "type_mix": null}]}
? 0
```

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
