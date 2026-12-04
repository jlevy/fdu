"""Compare a whole-file Python extraction candidate with independent CPython facts."""

from __future__ import annotations

import argparse
import ast
import codecs
import hashlib
import io
import json
import subprocess
import sys
import tokenize
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_corpus import entries, identity, native, read_blob, write_text_atomic


def native_syntax_records(source, filename, projection):
    try:
        tree = ast.parse(source, filename=filename)
        encoding, _ = tokenize.detect_encoding(io.BytesIO(source).readline)
        if encoding not in {"utf-8", "utf-8-sig"}:
            raise ValueError(f"original byte projection unavailable for {encoding}")
    except (SyntaxError, ValueError, RecursionError) as error:
        return None, {"kind": type(error).__name__, "message": str(error)}, None

    starts = []
    offset = 0
    for line in source.splitlines(keepends=True):
        starts.append(offset)
        offset += len(line)
    if starts and source.startswith(codecs.BOM_UTF8):
        starts[0] += len(codecs.BOM_UTF8)

    declaration_records = {}
    if projection in {"attributes", "members"}:
        declarations, error, count = native(source, filename)
        if error is not None:
            return None, error, count
        declaration_records = {row[3]: row for row in declarations}

    def start(node):
        return starts[node.lineno - 1] + node.col_offset

    def end(node):
        return starts[node.end_lineno - 1] + node.end_col_offset

    def span(node):
        return [start(node), end(node)]

    records = []

    def class_members(node, owner):
        for member in node.body:
            if isinstance(member, (ast.FunctionDef, ast.AsyncFunctionDef)):
                _, name, _, _, _, name_start, name_end, _ = declaration_records[start(member)]
                kind = "constructor" if member.name == "__init__" else "method"
                records.append(
                    [
                        kind,
                        name,
                        name_start,
                        name_end,
                        owner,
                        isinstance(member, ast.AsyncFunctionDef),
                    ]
                )
            if isinstance(member, (ast.Assign, ast.AnnAssign)):
                targets = member.targets if isinstance(member, ast.Assign) else [member.target]
                for target in targets:
                    if isinstance(target, ast.Name):
                        begin, finish = span(target)
                        written = source[begin:finish].decode("utf-8")
                        records.append(["field", written, begin, finish, owner, False])

    def walk(node, parent=None):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            parent = start(node)
            if projection == "attributes":
                kind, name, *_ = declaration_records[parent]
                first = node.body[0]
                docstring = None
                if (
                    isinstance(first, ast.Expr)
                    and isinstance(first.value, ast.Constant)
                    and isinstance(first.value.value, str)
                ):
                    begin, finish = span(first.value)
                    docstring = [begin, finish, source[begin:finish].decode("utf-8")]
                decorators = [span(decorator) for decorator in node.decorator_list]
                bases = (
                    [span(base) for base in node.bases] if isinstance(node, ast.ClassDef) else []
                )
                records.append([kind, name, parent, docstring, decorators, bases])
            if projection == "members" and isinstance(node, ast.ClassDef):
                class_members(node, parent)
        if projection == "imports" and isinstance(node, (ast.Import, ast.ImportFrom)):
            is_from = isinstance(node, ast.ImportFrom)
            aliases = [[name.name, name.asname, start(name), end(name)] for name in node.names]
            records.append(
                [
                    "from_import" if is_from else "import",
                    node.module if is_from else None,
                    node.level if is_from else 0,
                    parent,
                    start(node),
                    end(node),
                    aliases,
                ]
            )
        for child in ast.iter_child_nodes(node):
            walk(child, parent)

    walk(tree)
    records.sort(key=lambda row: row[4] if projection == "imports" else row[2])
    return records, None, len(records)


def compare(binary, source, expected, error, projection):
    mode = [] if projection == "declarations" else [f"--{projection}"]
    result = subprocess.run(
        [binary, *mode, "--stdin"], input=source, capture_output=True, check=False, timeout=30
    )
    if result.returncode == 2:
        if result.stdout:
            raise ValueError("refused candidate emitted facts")
        return {
            "status": "candidate_rejected",
            "diagnostic": result.stderr.decode("utf-8", errors="replace").strip(),
            "native_error": error,
            "missing": expected,
        }
    result.check_returncode()
    observed = json.loads(result.stdout)
    width = {"attributes": 6, "members": 6, "imports": 7, "declarations": 8}[projection]
    if not isinstance(observed, list) or any(
        not isinstance(row, list) or len(row) != width for row in observed
    ):
        raise ValueError(f"candidate must return a {projection} record array")
    if error is not None:
        return {"status": "oracle_unavailable", "native_error": error, "extra": observed}

    expected_rows = [list(row) for row in expected]

    def key(row):
        if projection == "imports":
            return row[0], row[4], row[5]
        if projection in {"attributes", "members"}:
            return row[0], row[1], row[2]
        return identity(row)

    wanted = {key(row): row for row in expected_rows}
    if len(wanted) != len(expected_rows):
        raise ValueError("native declaration identity is not unique")
    missing = wanted.copy()
    extra = []
    disagreements = []
    matched = 0
    for row in observed:
        native_row = missing.pop(key(row), None)
        if native_row is None:
            extra.append(row)
        elif json.dumps(native_row) != json.dumps(row):
            disagreements.append({"native": native_row, "candidate": row})
        else:
            matched += 1
    exact = json.dumps(expected_rows) == json.dumps(observed)
    return {
        "status": "exact" if exact else "mismatch",
        "matched": matched,
        "native_records": len(expected_rows),
        "missing": list(missing.values()),
        "extra": extra,
        "different": disagreements,
        "order_mismatch": not exact and not (missing or extra or disagreements),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--source-manifest-sha256", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument(
        "--verified-source-dir",
        type=Path,
        help="use the original bytes staged from FDU's verified-source corpus capture",
    )
    parser.add_argument(
        "--projection",
        choices=["declarations", "imports", "attributes", "members"],
        default="declarations",
    )
    parser.add_argument("directories", nargs="+")
    args = parser.parse_args()
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("this comparison requires CPython 3.12.13 without optimization")

    binary = args.candidate.resolve(strict=True)
    commit = subprocess.check_output(
        ["git", "-C", str(args.repo), "rev-parse", "--verify", f"{args.commit}^{{commit}}"],
        text=True,
    ).strip()
    records = sorted(entries(args.repo, commit, args.directories), key=lambda row: row["path"])
    inventory = hashlib.sha256(
        "".join(f"{row['git_blob']}\t{row['path']}\n" for row in records).encode(
            "utf-8", errors="surrogateescape"
        )
    ).hexdigest()
    if not records or inventory != args.source_manifest_sha256:
        parser.error(f"source inventory does not match the registered digest: {inventory}")

    totals = Counter()
    attribute_counts = Counter()
    member_kinds = Counter()
    with subprocess.Popen(
        ["git", "-C", str(args.repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as git:
        for record in records:
            source = read_blob(git, record["git_blob"])
            candidate_source = source
            if args.verified_source_dir is not None:
                candidate_source = (args.verified_source_dir / record["path"]).read_bytes()
                if source != candidate_source:
                    raise ValueError(f"captured bytes differ from the Git blob: {record['path']}")
            if args.projection == "declarations":
                expected, error, native_count = native(source, record["path"])
            else:
                expected, error, native_count = native_syntax_records(
                    source, record["path"], args.projection
                )
            outcome = compare(binary, candidate_source, expected, error, args.projection)
            record.update(bytes=len(source), sha256=hashlib.sha256(source).hexdigest(), **outcome)
            totals["files"] += 1
            totals[record["status"] + "_files"] += 1
            totals["native_records"] += native_count or 0
            totals["exact_records"] += outcome.get("matched", 0)
            if args.projection == "attributes" and expected is not None:
                counts = {
                    "docstrings": sum(
                        docstring is not None for _, _, _, docstring, _, _ in expected
                    ),
                    "decorators": sum(len(decorators) for _, _, _, _, decorators, _ in expected),
                    "positional_bases": sum(len(bases) for _, _, _, _, _, bases in expected),
                }
                record["native_attribute_counts"] = counts
                attribute_counts.update(counts)
            if args.projection == "members" and expected is not None:
                counts = Counter(row[0] for row in expected)
                record["native_member_kinds"] = counts
                member_kinds.update(counts)
        git.stdin.close()
        if git.wait() != 0:
            raise RuntimeError("Git source read failed")
    receipt = {
        "schema": 1,
        "projection": f"python-source-{args.projection}-v1",
        "oracle": {"name": "CPython AST and tokenize", "version": sys.version.split()[0]},
        "candidate_executable_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "source_commit": commit,
        "source_manifest_sha256": inventory,
        "summary": totals,
        "files": records,
    }
    if args.verified_source_dir is not None:
        receipt["candidate_input"] = "verified-fdu-source"
    if args.projection == "attributes":
        receipt["native_attribute_counts"] = attribute_counts
    if args.projection == "members":
        receipt["native_member_kinds"] = member_kinds
    write_text_atomic(
        args.output, json.dumps(receipt, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    print(json.dumps(totals, sort_keys=True))
    return int(totals["exact_files"] != totals["files"])


if __name__ == "__main__":
    sys.exit(main())
