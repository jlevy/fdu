"""Compare the FDU private Python observer with CPython AST and tokenize."""

from __future__ import annotations

import argparse
import ast
import codecs
import hashlib
import io
import json
import os
import subprocess
import sys
import tokenize
import unicodedata
from bisect import bisect_left
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_bytes_atomic, write_text_atomic

KINDS = {ast.ClassDef: "class", ast.FunctionDef: "function", ast.AsyncFunctionDef: "async_function"}
TRIVIA = {
    tokenize.COMMENT,
    tokenize.DEDENT,
    tokenize.ENDMARKER,
    tokenize.INDENT,
    tokenize.NEWLINE,
    tokenize.NL,
}
FIELDS = ["kind", "name", "parent", "start", "end", "name_start", "name_end", "header_end"]
DEFAULT_DECLARATION_LIMIT = 128
DECLARATION_LIMIT_ENV = "FDU_PYTHON_CORPUS_DECLARATION_LIMIT"


def entries(repo, commit, directories):
    listing = subprocess.check_output(
        ["git", "-C", str(repo), "ls-tree", "-r", "-z", commit, "--", *directories]
    )
    for raw in listing.split(b"\0"):
        if not raw:
            continue
        metadata, path = raw.split(b"\t", 1)
        mode, kind, blob = metadata.decode("ascii").split()
        if path.endswith(b".py") and kind == "blob" and mode in {"100644", "100755"}:
            yield {"path": os.fsdecode(path), "git_blob": blob}


def read_blob(process, blob):
    process.stdin.write(blob.encode("ascii") + b"\n")
    process.stdin.flush()
    returned_blob, kind, length = process.stdout.readline().split()
    assert (returned_blob.decode("ascii"), kind) == (blob, b"blob")
    source = process.stdout.read(int(length))
    separator = process.stdout.read(1)
    assert len(source) == int(length) and separator == b"\n"
    git_header = f"blob {length.decode('ascii')}\0".encode("ascii")
    assert hashlib.sha1(git_header + source, usedforsecurity=False).hexdigest() == blob
    return source


def native(source, filename):
    try:
        module = ast.parse(source, filename=filename)
    except (SyntaxError, ValueError, RecursionError) as error:
        return None, {"stage": "ast", "kind": type(error).__name__, "message": str(error)}, None

    native_count = sum(type(node) in KINDS for node in ast.walk(module))
    try:
        encoding, _ = tokenize.detect_encoding(io.BytesIO(source).readline)
        if encoding not in {"utf-8", "utf-8-sig"}:
            return (
                None,
                {"stage": "projection", "kind": "NonUtf8", "message": encoding},
                native_count,
            )
        with io.TextIOWrapper(io.BytesIO(source), encoding=encoding, newline=None) as text:
            events = [
                event
                for event in tokenize.generate_tokens(text.readline)
                if event.type not in TRIVIA
            ]
    except (SyntaxError, UnicodeError, tokenize.TokenError) as error:
        return (
            None,
            {"stage": "tokenize", "kind": type(error).__name__, "message": str(error)},
            native_count,
        )

    starts = []
    lines = source.splitlines(keepends=True)
    byte = 0
    for raw_line in lines:
        starts.append(byte)
        byte += len(raw_line)
    if lines and lines[0].startswith(codecs.BOM_UTF8):
        starts[0] += len(codecs.BOM_UTF8)
        lines[0] = lines[0][len(codecs.BOM_UTF8) :]
    line_text = [None if line.isascii() else line.decode("utf-8") for line in lines]

    def position(coordinate):
        line, column = coordinate
        text = line_text[line - 1]
        return starts[line - 1] + (column if text is None else len(text[:column].encode()))

    def start(node):
        return starts[node.lineno - 1] + node.col_offset

    try:
        offsets = [position(event.start) for event in events]
        records = []

        def walk(node, parent=None):
            kind = KINDS.get(type(node))
            if kind is not None:
                begin = start(node)
                end = starts[node.end_lineno - 1] + node.end_col_offset
                first = bisect_left(offsets, begin)
                assert offsets[first] == begin
                keyword = first + int(kind == "async_function")
                assert events[keyword].string == ("class" if kind == "class" else "def")
                name = events[keyword + 1]
                assert name.type == tokenize.NAME
                assert unicodedata.normalize("NFKC", name.string) == node.name
                first_body = node.body[0]
                decorators = getattr(first_body, "decorator_list", [])
                body_start = start(decorators[0] if decorators else first_body)
                last = bisect_left(offsets, body_start)
                terminator = next(
                    event
                    for event in reversed(events[keyword + 2 : last])
                    if event.type == tokenize.OP and event.string == ":"
                )
                name_start, name_end = position(name.start), position(name.end)
                header_end = position(terminator.end)
                assert source[name_start:name_end].decode("utf-8") == name.string
                assert begin <= name_start < name_end < header_end <= end <= len(source)
                records.append(
                    (kind, name.string, parent, begin, end, name_start, name_end, header_end)
                )
                parent = begin
            for child in ast.iter_child_nodes(node):
                walk(child, parent)

        walk(module)
        assert len(records) == native_count
        return sorted(records, key=lambda row: row[3]), None, native_count
    except (AssertionError, IndexError, RecursionError, StopIteration) as error:
        return (
            None,
            {"stage": "projection", "kind": type(error).__name__, "message": str(error)},
            native_count,
        )


def read_observer(path, requested_declaration_limit=None):
    files = {}
    declaration_limit = None
    for line in path.read_text(encoding="utf-8").splitlines():
        row, *columns = line.split("\t")
        if row == "LIMIT":
            if declaration_limit is not None or files or len(columns) != 1:
                raise ValueError("invalid declaration limit attestation in observer output")
            declaration_limit = int(columns[0])
            if declaration_limit < 1:
                raise ValueError("nonpositive declaration limit attested by observer")
            continue
        index, window, *fields = columns
        key = int(index), int(window)
        match row:
            case "F":
                size, reason, offset, *counts, metric_parity = fields
                assert len(counts) == 8 and key not in files
                files[key] = {
                    "bytes": int(size),
                    "stop": None if reason == "-" else reason,
                    "stop_offset": int(offset),
                    "metrics": list(map(int, counts[:4])),
                    "empty_sink_metrics": list(map(int, counts[4:])),
                    "metric_parity": metric_parity == "true",
                    "declarations": [],
                }
            case "D":
                kind, name, parent, *span = fields
                record = (kind, name, None if parent == "-" else int(parent), *map(int, span))
                files[key]["declarations"].append(record)
            case _:
                raise ValueError(f"unexpected observer row {row!r}")
    if requested_declaration_limit is not None and declaration_limit is None:
        raise ValueError("observer did not attest the requested declaration limit")
    expected = (
        DEFAULT_DECLARATION_LIMIT
        if requested_declaration_limit is None
        else requested_declaration_limit
    )
    if declaration_limit is not None and declaration_limit != expected:
        raise ValueError(
            f"observer attested declaration limit {declaration_limit}, expected {expected}"
        )
    return files, declaration_limit


def identity(record):
    return record[0], record[1], record[5], record[6]


def compare(record, first, second, summary):
    summary["files_attempted"] += 1
    summary["bytes_attempted"] += record["bytes"]
    assert first["bytes"] == second["bytes"] == record["bytes"]
    schedule_agreement = first == second
    metric_parity = (
        all(
            outcome["metric_parity"] and outcome["metrics"] == outcome["empty_sink_metrics"]
            for outcome in (first, second)
        )
        and first["metrics"] == second["metrics"]
    )
    summary["files_with_agreeing_schedules"] += schedule_agreement
    summary["files_with_empty_sink_parity"] += metric_parity
    summary["observer_complete_files"] += first["stop"] is None
    if first["stop"] is not None:
        summary["observer_partial_files"] += 1
        summary["stop_reasons"][first["stop"]] += 1
    record["observer"] = first
    record["schedule_agreement"] = schedule_agreement
    record["metric_parity"] = metric_parity
    if not schedule_agreement:
        record["observer_alternate"] = second
    if record["native_ast_declaration_count"] is None:
        reason = record["native_error"]["kind"]
        summary["native_reject_files"] += 1
        summary["native_reject_bytes"] += record["bytes"]
        summary["native_reject_kinds"][reason] += 1
        return
    summary["native_accepted_files"] += 1
    summary["native_accepted_bytes"] += record["bytes"]
    summary["native_ast_declarations"] += record["native_ast_declaration_count"]
    if record["native_error"] is not None:
        summary["projection_unavailable_files"] += 1
        summary["projection_unavailable_bytes"] += record["bytes"]
        summary["projection_unavailable_declarations"] += record["native_ast_declaration_count"]
        summary["projection_unavailable_stages"][record["native_error"]["stage"]] += 1
        return
    summary["comparable_files"] += 1
    summary["comparable_bytes"] += record["bytes"]
    native_by_id = {identity(decl): decl for decl in record["native_declarations"]}
    scanner_by_id = {identity(decl): decl for decl in first["declarations"]}
    assert len(native_by_id) == len(record["native_declarations"])
    assert len(scanner_by_id) == len(first["declarations"])
    wanted, actual = set(native_by_id), set(scanner_by_id)
    common = wanted & actual
    different = sorted(key for key in common if native_by_id[key] != scanner_by_id[key])
    record["decl_comparison"] = {
        "identity_matches": len(common),
        "missing": sorted(wanted - actual),
        "false": sorted(actual - wanted),
        "span_or_parent_mismatches": different,
    }
    summary["native_declarations"] += len(wanted)
    summary["observer_declarations_on_comparable_files"] += len(actual)
    summary["matched_identities"] += len(common)
    summary["missing_identities"] += len(wanted - actual)
    summary["false_identities"] += len(actual - wanted)
    summary["exact_matched_full_declarations"] += len(common) - len(different)
    summary["same_identity_span_or_parent_mismatches"] += len(different)
    if (
        schedule_agreement
        and metric_parity
        and not different
        and wanted == actual
        and first["stop"] is None
    ):
        summary["exact_complete_files"] += 1
        summary["exact_complete_bytes"] += record["bytes"]
        summary["exact_complete_files_with_declarations"] += bool(wanted)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--scanner-commit", required=True)
    parser.add_argument("--observer", type=Path, required=True)
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--source-manifest-sha256", help="Require this registered source inventory")
    parser.add_argument(
        "--declaration-limit",
        type=int,
        help=(
            "Maximum retained declarations per file in the diagnostic observer "
            f"(default: {DEFAULT_DECLARATION_LIMIT})"
        ),
    )
    checks = parser.add_mutually_exclusive_group()
    checks.add_argument(
        "--require-exact", action="store_true", help="Fail unless every file is exact and complete"
    )
    checks.add_argument(
        "--check-observed",
        action="store_true",
        help="Fail on unverified emitted records or schedule disagreement, allowing incomplete coverage",
    )
    parser.add_argument("directories", nargs="+")
    args = parser.parse_args()
    if args.declaration_limit is not None and args.declaration_limit < 1:
        parser.error("--declaration-limit must be positive")
    if not __debug__:
        parser.error("run without optimization so evidence checks stay enabled")
    if sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("this comparison requires CPython 3.12.13")
    commit = subprocess.check_output(
        ["git", "-C", str(args.repo), "rev-parse", "--verify", f"{args.commit}^{{commit}}"],
        text=True,
    ).strip()
    records = sorted(entries(args.repo, commit, args.directories), key=lambda item: item["path"])
    assert records
    source_manifest_sha256 = hashlib.sha256(
        "".join(f"{item['git_blob']}\t{item['path']}\n" for item in records).encode(
            "utf-8", errors="surrogateescape"
        )
    ).hexdigest()
    if (
        args.source_manifest_sha256 is not None
        and source_manifest_sha256 != args.source_manifest_sha256
    ):
        parser.error(
            f"source inventory differs from the registered digest: {source_manifest_sha256}"
        )
    args.output_dir.mkdir(parents=True, exist_ok=False)
    input_dir = args.output_dir / "input"
    input_dir.mkdir()
    with subprocess.Popen(
        ["git", "-C", str(args.repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as process:
        for index, record in enumerate(records):
            source = read_blob(process, record["git_blob"])
            write_bytes_atomic(input_dir / f"{index:05}.py", source)
            record["bytes"] = len(source)
            record["sha256"] = hashlib.sha256(source).hexdigest()
            (
                record["native_declarations"],
                record["native_error"],
                record["native_ast_declaration_count"],
            ) = native(source, record["path"])
        process.stdin.close()
        status = process.wait()
        assert status == 0

    raw = args.output_dir / "observer.tsv"
    observer_env = os.environ | {
        "FDU_PYTHON_CORPUS_INPUT": str(input_dir),
        "FDU_PYTHON_CORPUS_COUNT": str(len(records)),
        "FDU_PYTHON_CORPUS_OUTPUT": str(raw),
    }
    if args.declaration_limit is None:
        observer_env.pop(DECLARATION_LIMIT_ENV, None)
    else:
        observer_env[DECLARATION_LIMIT_ENV] = str(args.declaration_limit)
    subprocess.run(
        [str(args.observer), "--ignored", "python_declaration_corpus"],
        env=observer_env,
        check=True,
    )
    try:
        outputs, declaration_limit = read_observer(raw, args.declaration_limit)
    except ValueError as error:
        parser.error(str(error))
    summary = Counter(
        {
            "stop_reasons": Counter(),
            "native_reject_kinds": Counter(),
            "projection_unavailable_stages": Counter(),
        }
    )
    assert len(outputs) == 2 * len(records)
    for index, record in enumerate(records):
        compare(record, outputs[index, 0], outputs[index, 1], summary)
    assert summary["files_attempted"] == (
        summary["native_accepted_files"] + summary["native_reject_files"]
    )
    assert summary["native_accepted_files"] == (
        summary["comparable_files"] + summary["projection_unavailable_files"]
    )
    assert summary["native_ast_declarations"] == (
        summary["native_declarations"] + summary["projection_unavailable_declarations"]
    )
    manifest = {
        "source_commit": commit,
        "source_directories": args.directories,
        "source_manifest_sha256": source_manifest_sha256,
        "scanner_commit": args.scanner_commit,
        "oracle": {"name": "CPython AST and tokenize", "version": sys.version.split()[0]},
        "declaration_fields": FIELDS,
        "identity_fields": ["kind", "name", "name_start", "name_end"],
        "metric_fields": ["physical_lines", "code_lines", "comment_lines", "code_blank_lines"],
        "schedules": [{"chunk": 137, "window": 1}, {"chunk": 65536, "window": 65536}],
    }
    if declaration_limit is not None:
        manifest["declaration_limit"] = declaration_limit
    output = {"manifest": manifest, "summary": summary, "files": records}
    write_text_atomic(
        args.output_dir / "comparison.json",
        json.dumps(output, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    print(json.dumps({"manifest": manifest, "summary": summary}, indent=2))
    if args.check_observed and (
        summary["comparable_files"] != summary["files_attempted"]
        or summary["files_with_agreeing_schedules"] != summary["files_attempted"]
        or summary["files_with_empty_sink_parity"] != summary["files_attempted"]
        or summary["false_identities"]
        or summary["same_identity_span_or_parent_mismatches"]
    ):
        print("Python emitted declaration or schedule could not be verified", file=sys.stderr)
        return 1
    if args.require_exact and summary["exact_complete_files"] != summary["files_attempted"]:
        print("Python declaration projection differs or is incomplete", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
