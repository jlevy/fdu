"""Collect compiler evidence for Python class-base name lookup without execution."""

from __future__ import annotations

import argparse
import ast
import codecs
import dis
import hashlib
import io
import json
import subprocess
import sys
import tokenize
import types
import warnings
from bisect import bisect_left
from collections import Counter, defaultdict
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_text_atomic
from compare_python_corpus import read_blob
from compare_python_source_resolution import source_inventory

LEXICAL_LOADS = {
    "LOAD_NAME": "namespace_lookup",
    "LOAD_GLOBAL": "global_lookup",
    "LOAD_FAST": "fast_local",
    "LOAD_FAST_CHECK": "fast_local",
    "LOAD_DEREF": "closure_cell",
    "LOAD_CLASSDEREF": "namespace_or_cell",
    "LOAD_FROM_DICT_OR_DEREF": "namespace_or_cell",
    "LOAD_FROM_DICT_OR_GLOBALS": "namespace_or_global",
}


class UnsupportedSourceEncoding(ValueError):
    """The oracle cannot express original byte spans for this source encoding."""


def read_refusal_baseline(path, revision, inventory_digest, inventory):
    if path is None:
        return {}
    baseline = json.loads(path.read_bytes())
    if (
        baseline["source_commit"] != revision
        or baseline["source_manifest_sha256"] != inventory_digest
    ):
        raise ValueError("refusal baseline does not identify the admitted inventory")
    refusals = {}
    for record in baseline["refusals"]:
        name = PurePosixPath(record["path"])
        if (
            name in refusals
            or name.suffix != ".py"
            or name not in inventory
            or inventory[name] != record["git_blob"]
            or record["reason"] not in {"compiler_refused", "unsupported_encoding"}
        ):
            raise ValueError(f"invalid refusal baseline record for {name}")
        refusals[name] = record["reason"]
    return refusals


def original_base_evidence(source, name, expected_refusal):
    try:
        bases = class_base_loads(source, name)
    except (SyntaxError, UnsupportedSourceEncoding) as error:
        reason = (
            "unsupported_encoding"
            if isinstance(error, UnsupportedSourceEncoding)
            else "compiler_refused"
        )
        if reason != expected_refusal:
            raise
        return {"bases": [], "refusal": reason}
    if expected_refusal is not None:
        raise ValueError(
            f"expected {expected_refusal} in {name}, but CPython accepted it"
        )
    return {"bases": bases}


def source_span(node, raw_line_starts, bom_length):
    """CPython columns count UTF-8 bytes; keep the original prefix and newlines."""
    start_prefix = bom_length if node.lineno == 1 else 0
    end_prefix = bom_length if node.end_lineno == 1 else 0
    return [
        raw_line_starts[node.lineno - 1] + node.col_offset + start_prefix,
        raw_line_starts[node.end_lineno - 1] + node.end_col_offset + end_prefix,
    ]


def compound_receiver(base):
    """Accept one optional subscription on a dotted chain rooted in a name."""
    node = base.value if isinstance(base, ast.Subscript) else base
    segments = []
    while isinstance(node, ast.Attribute):
        segments.append(node.attr)
        node = node.value
    if not isinstance(node, ast.Name):
        return None
    segments.append(node.id)
    return node, list(reversed(segments))


def subscript_openings(source, starts, bom):
    # Tokenize decoded universal lines so comments and strings cannot supply the
    # opening bracket. Token columns count characters; AST columns count bytes.
    decoded = io.StringIO(source.decode("utf-8-sig"), newline=None)
    return [
        starts[token.start[0] - 1]
        + len(token.line[: token.start[1]].encode())
        + (bom if token.start[0] == 1 else 0)
        for token in tokenize.generate_tokens(decoded.readline)
        if token.type == tokenize.OP and token.string == "["
    ]


def instruction_position(node):
    return (node.lineno, node.end_lineno, node.col_offset, node.end_col_offset)


def class_base_loads(source, name):
    lines = source.splitlines(keepends=True)
    encoding, _ = tokenize.detect_encoding(iter(lines).__next__)
    if encoding not in {"utf-8", "utf-8-sig"}:
        raise UnsupportedSourceEncoding(
            f"original UTF-8 lookup positions unavailable for {encoding}"
        )
    tree = ast.parse(source, filename=name)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", SyntaxWarning)
        code = compile(source, name, "exec", dont_inherit=True, optimize=0)
    starts = [0]
    for line in lines:
        starts.append(starts[-1] + len(line))
    bom = len(codecs.BOM_UTF8) if source.startswith(codecs.BOM_UTF8) else 0
    classes = sorted(
        (node for node in ast.walk(tree) if isinstance(node, ast.ClassDef)),
        key=lambda node: (node.lineno, node.col_offset),
    )

    written_bases = [
        (node, ordinal, base, compound_receiver(base))
        for node in classes
        for ordinal, base in enumerate(node.bases)
    ]
    anchors = {
        instruction_position(receiver[0])
        for _, _, _, receiver in written_bases
        if receiver is not None
    }
    openings = (
        subscript_openings(source, starts, bom)
        if any(
            receiver is not None and isinstance(base, ast.Subscript)
            for _, _, base, receiver in written_bases
        )
        else []
    )
    evidence = defaultdict(list)
    pending = [code]
    while pending:
        code = pending.pop()
        pending.extend(
            value for value in code.co_consts if isinstance(value, types.CodeType)
        )
        for instruction in dis.get_instructions(code):
            if (
                instruction.opname not in LEXICAL_LOADS
                or tuple(instruction.positions) not in anchors
            ):
                continue
            evidence[tuple(instruction.positions)].append(
                {
                    "code_object": code.co_qualname,
                    "code_first_line": code.co_firstlineno,
                    "instruction_offset": instruction.offset,
                    "opcode": instruction.opname,
                    "compiler_name": instruction.argval,
                    "binding_storage": (
                        "local_cell"
                        if instruction.argval in code.co_cellvars
                        else "free_cell"
                        if instruction.argval in code.co_freevars
                        else None
                    ),
                    "lookup": LEXICAL_LOADS[instruction.opname],
                }
            )

    records = []
    for node, ordinal, base, receiver in written_bases:
        span = source_span(base, starts, bom)
        row = {
            "class_name": node.name,
            "class_start": source_span(node, starts, bom)[0],
            "base_ordinal": ordinal,
            "base_span": span,
            "source_text": source[slice(*span)].decode("utf-8"),
        }
        if receiver is None:
            row.update(outcome="unsupported_expression", compiler_loads=[])
        else:
            root, segments = receiver
            matches = evidence[instruction_position(root)]
            outcome = {0: "no_load", 1: "observed_load"}.get(
                len(matches), "multiple_loads"
            )
            row.update(outcome=outcome, compiler_loads=matches)
            if isinstance(base, ast.Name):
                row["authored_name"] = root.id
            else:
                type_arguments_span = None
                if isinstance(base, ast.Subscript):
                    value_end = source_span(base.value, starts, bom)[1]
                    index = bisect_left(openings, value_end)
                    if index == len(openings) or openings[index] >= span[1]:
                        raise ValueError("subscript opening is outside its AST span")
                    type_arguments_span = [openings[index], span[1]]
                row["compound"] = {
                    "kind": "subscript"
                    if isinstance(base, ast.Subscript)
                    else "attribute",
                    "segments": segments,
                    "root_span": source_span(root, starts, bom),
                    "type_arguments_span": type_arguments_span,
                }
        records.append(row)
    return records


def collect(repo, commit, inventory, refusals):
    counts = Counter()
    lookup_kinds = Counter()
    files = []
    with subprocess.Popen(
        ["git", "-C", str(repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as git:
        for path, blob in sorted(inventory.items()):
            if path.suffix != ".py":
                continue
            source = read_blob(git, blob)
            evidence = original_base_evidence(
                source, path.as_posix(), refusals.get(path)
            )
            records = evidence["bases"]
            counts.update(row["outcome"] for row in records)
            lookup_kinds.update(
                row["compiler_loads"][0]["lookup"]
                for row in records
                if row["outcome"] == "observed_load"
            )
            files.append(
                {
                    "path": path.as_posix(),
                    "git_blob": blob,
                    "sha256": hashlib.sha256(source).hexdigest(),
                    **evidence,
                }
            )
        git.stdin.close()
        if git.wait() != 0:
            raise RuntimeError(f"Git source read failed for {commit}")
    return files, counts, lookup_kinds


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--import-root", required=True, type=PurePosixPath)
    parser.add_argument("--inventory-prefix", required=True, type=PurePosixPath)
    parser.add_argument("--source-manifest-sha256", required=True)
    parser.add_argument("--refusal-baseline", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    if (
        not __debug__
        or sys.implementation.name != "cpython"
        or sys.version_info[:3] != (3, 12, 13)
    ):
        parser.error(
            "this compiler oracle requires CPython 3.12.13 without optimization"
        )
    revision, inventory = source_inventory(
        args.repo, args.commit, args.import_root, args.inventory_prefix
    )
    inventory_digest = hashlib.sha256(
        "".join(
            f"{blob}\t{path.as_posix()}\n" for path, blob in sorted(inventory.items())
        ).encode()
    ).hexdigest()
    if inventory_digest != args.source_manifest_sha256:
        parser.error(f"source manifest differs: {inventory_digest}")
    refusals = read_refusal_baseline(
        args.refusal_baseline, revision, inventory_digest, inventory
    )
    files, outcomes, lookup_kinds = collect(args.repo, revision, inventory, refusals)
    summary = {
        "files": len(files),
        "written_bases": sum(outcomes.values()),
        "outcomes": outcomes,
        "observed_lookup_kinds": lookup_kinds,
    }
    if refusals:
        summary["file_refusals"] = Counter(
            file["refusal"] for file in files if "refusal" in file
        )
    receipt = {
        "projection": "python-class-base-compiler-references-v1",
        "oracle": "CPython 3.12.13 compile and dis",
        "source_commit": revision,
        "source_manifest_sha256": inventory_digest,
        "summary": summary,
        "files": files,
    }
    write_text_atomic(args.output, json.dumps(receipt, indent=2) + "\n")
    print(json.dumps(summary, sort_keys=True))
    return int(outcomes["observed_load"] == 0)


if __name__ == "__main__":
    raise SystemExit(main())
