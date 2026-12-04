"""Project native Rust FN ranges and lexical owners on original whole files.

Optional, dependency-free oracle tier; installs and builds nothing. Supply the pinned
--rust-analyzer and --rustfmt. --self-test checks hand-labelled valid/malformed inputs.
For the original corpus also supply --eza-repo and --output; --repo defaults to cwd.

This is native evidence awaiting a scanner, not production structure accuracy. Names
include raw, nested and cfg-disabled syntax, excluding macro token trees/expansion.
Item spans are native FN spans, including attached attributes/docs where the parser
includes them. Owners are the nearest SOURCE_FILE, MODULE, IMPL, TRAIT or FN node;
these lexical anchors do not establish project reachability or resolved graph parents.
Only a direct associated FN in an impl/trait is labelled method.
All ranges are zero-based, half-open offsets in original UTF-8 bytes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import compare_rust_corpus as corpus
from atomic_write import write_text_atomic

ROOT = Path(__file__).resolve().parent
FIXTURE = ROOT / "fixtures/rust-native/function-records.expected.json"
SOURCE_COMMIT = "f400fc843e329301ba5c3e252a4afa2762ec5427"
OWNERS = {"SOURCE_FILE", "MODULE", "IMPL", "TRAIT", "FN"}


def span(node):
    return [node["start"][0], node["end"][0]]


def validate_tree_spans(node):
    """Native syntax nodes must be exact lossless wrappers around their children."""
    start, end = span(node)
    children = node.get("children", [])
    if node["type"] == "Token":
        corpus.require(not children, "Native token unexpectedly has children")
        return
    corpus.require(node["type"] == "Node", "Unknown native syntax element type")
    cursor = start
    for child in children:
        child_start, child_end = span(child)
        corpus.require(
            child_start == cursor and child_start <= child_end <= end,
            f"Native child does not partition {node['kind']} at {start}:{end}",
        )
        validate_tree_spans(child)
        cursor = child_end
    corpus.require(cursor == end, f"Native children do not cover {node['kind']} at {start}:{end}")


def project(tree, source, oracle):
    # Retain the existing ERROR rejection, byte coverage and token/text checks.
    # Its generic named-item projection cannot admit anonymous Rust constants.
    validate_tree_spans(tree)
    previous = oracle.NAMED_KINDS
    oracle.NAMED_KINDS = {"FN"}
    try:
        names = oracle.project(tree, source)["declarations"]
    finally:
        oracle.NAMED_KINDS = previous
    records = []

    def visit(node, owner, parent_kind=None):
        if node["type"] != "Node":
            return
        kind = node["kind"]
        children = node.get("children", [])
        if kind == "FN":
            parts = {}
            for part in ("NAME", "PARAM_LIST", "BLOCK_EXPR", "SEMICOLON"):
                matches = [child for child in children if child["kind"] == part]
                corpus.require(len(matches) <= 1, f"Repeated {part} in FN at {span(node)}")
                parts[part] = matches[0] if matches else None
            corpus.require(parts["NAME"] is not None, "FN has no name")
            corpus.require(parts["PARAM_LIST"] is not None, "FN has no parameter list")
            corpus.require(
                (parts["BLOCK_EXPR"] is None) != (parts["SEMICOLON"] is None),
                "FN must end in exactly one body or semicolon",
            )
            item = span(node)
            name = span(parts["NAME"])
            spelling = source[slice(*name)].decode("utf-8")
            raw = spelling.startswith("r#")
            if raw:
                name[0] += 2
                spelling = spelling[2:]
            parameters = span(parts["PARAM_LIST"])
            ending = "body" if parts["BLOCK_EXPR"] is not None else "semicolon"
            end = span(parts["BLOCK_EXPR"] or parts["SEMICOLON"])
            corpus.require(
                item[0] <= name[0] < name[1] <= parameters[0] < parameters[1] <= end[0]
                and end[0] < end[1] == item[1],
                f"Unordered FN parts at {item}",
            )
            corpus.require(source[parameters[0] : parameters[0] + 1] == b"(", "Bad params")
            corpus.require(source[parameters[1] - 1 : parameters[1]] == b")", "Bad params")
            corpus.require(
                source[end[0] : end[0] + 1] == (b"{" if ending == "body" else b";"),
                "Wrong FN terminator",
            )
            corpus.require(
                source[end[1] - 1 : end[1]] == (b"}" if ending == "body" else b";"),
                "Wrong FN terminator end",
            )
            owner_span = span(owner)
            corpus.require(owner_span[0] <= item[0] < item[1] <= owner_span[1], "FN outside owner")
            records.append(
                {
                    "kind": (
                        "method"
                        if parent_kind == "ASSOC_ITEM_LIST" and owner["kind"] in {"IMPL", "TRAIT"}
                        else "function"
                    ),
                    "name": spelling,
                    "raw": raw,
                    "item": item,
                    "name_span": name,
                    "parameters": parameters,
                    "body": end if ending == "body" else None,
                    "semicolon": end if ending == "semicolon" else None,
                    "owner": {"kind": owner["kind"], "span": owner_span},
                }
            )
        next_owner = node if kind in OWNERS else owner
        for child in children:
            visit(child, next_owner, kind)

    visit(tree, tree)
    verify_native_names(records, names)
    return records


def verify_native_names(records, declarations):
    """Keep every ordered name identity from the validated native projection."""
    expected = []
    for kind, spelling, (start, end), _, _ in declarations:
        corpus.require(kind == "FN", "Unexpected kind in native FN name projection")
        raw = spelling.startswith("r#")
        expected.append([spelling[2:] if raw else spelling, start + (2 if raw else 0), end, raw])
    actual = [[record["name"], *record["name_span"], record["raw"]] for record in records]
    compare(actual, expected)


def compare(actual, expected):
    corpus.require(actual == expected, "Native FN records differ from expected records")


def expect_rejection(operation, label):
    try:
        operation()
    except ValueError:
        return
    raise AssertionError(f"Control was accepted: {label}")


def self_test(oracle, analyzer, rustfmt):
    fixtures = json.loads(FIXTURE.read_bytes())
    passed = []
    for case in fixtures["cases"]:
        source = case["source"].encode("utf-8")
        if case["status"] == "syntax_rejected":
            expect_rejection(lambda source=source: oracle.syntax_guard(rustfmt, source), case["id"])
        else:
            oracle.syntax_guard(rustfmt, source)
            actual = project(oracle.native_tree(analyzer, source), source, oracle)
            compare(actual, case["records"])
        passed.append(case["id"])

    # Mutations exercise comparison, not just native parsing. Each must differ even
    # when its name still matches or its aggregate record count remains unchanged.
    actual = fixtures["cases"][0]["records"]
    changes = {
        "shifted_item": lambda rows: rows[0]["item"].__setitem__(0, rows[0]["item"][0] + 1),
        "shifted_parameters": lambda rows: rows[0]["parameters"].__setitem__(0, 0),
        "shifted_body": lambda rows: rows[0]["body"].__setitem__(1, 0),
        "shifted_semicolon": lambda rows: rows[2]["semicolon"].__setitem__(0, 0),
        "wrong_owner": lambda rows: rows[1].__setitem__("owner", rows[0]["owner"]),
        "wrong_kind": lambda rows: rows[0].__setitem__("kind", "method"),
        "missing": lambda rows: rows.pop(),
        "duplicate": lambda rows: rows.append(deepcopy(rows[0])),
    }
    for label, change in changes.items():
        mutated = deepcopy(actual)
        change(mutated)
        expect_rejection(lambda mutated=mutated: compare(mutated, actual), label)
        passed.append(label)
    source = fixtures["cases"][0]["source"].encode("utf-8")
    tree = oracle.native_tree(analyzer, source)
    declarations = [row for row in oracle.project(tree, source)["declarations"] if row[0] == "FN"]
    # Mutate an already-validated reference to prove project itself checks every
    # ordered identity field, even when no historical name receipt is supplied.
    identity_changes = {
        "native_name_spelling": lambda rows: rows[0].__setitem__(1, "wrong"),
        "native_name_span": lambda rows: rows[0][2].__setitem__(0, rows[0][2][0] + 1),
        "native_name_raw": lambda rows: (
            rows[0].__setitem__(1, "r#" + rows[0][1]),
            rows[0][2].__setitem__(0, rows[0][2][0] - 2),
        ),
        "native_name_order": lambda rows: rows.reverse(),
    }
    for label, change in identity_changes.items():
        mutated = deepcopy(declarations)
        change(mutated)
        reference = SimpleNamespace(
            NAMED_KINDS={"FN"},
            project=lambda _tree, _source, names=mutated: {"declarations": names},
        )
        expect_rejection(lambda reference=reference: project(tree, source, reference), label)
        passed.append(label)
    malformed = deepcopy(tree)

    def shift_name_wrapper(node):
        if node["kind"] == "FN":
            name = next(child for child in node["children"] if child["kind"] == "NAME")
            name["start"][0] += 1
            return True
        return any(shift_name_wrapper(child) for child in node.get("children", []))

    corpus.require(shift_name_wrapper(malformed), "Control has no NAME wrapper")
    expect_rejection(lambda: project(malformed, source, oracle), "shifted_native_name_wrapper")
    passed.append("shifted_native_name_wrapper")
    names = [[record["name"], *record["name_span"], record["raw"]] for record in actual]
    row = {
        "corpus": "fixture",
        "path": "owners.rs",
        "commit": "fixture",
        "git_blob": "fixture",
        "bytes": 206,
        "sha256": "fixture",
        "status": "accepted",
        "records": actual,
    }
    pins = {"rust_analyzer": "fixture", "rustfmt": "fixture"}
    receipt = {
        **pins,
        "scanner": {"selection": "fixture"},
        "files": [
            {
                **row,
                "native_status": "accepted",
                "complete": True,
                "ordered_exact": True,
                "parity": True,
                "stop": None,
                "native": names,
                "functions": names,
            }
        ],
    }
    verify_name_receipt(json.dumps(receipt).encode(), [row], pins)
    for label, field, value in (
        ("receipt_changed_input", "sha256", "different"),
        ("receipt_missing_name", "functions", names[:-1]),
        ("receipt_partial", "complete", False),
    ):
        mutated = deepcopy(receipt)
        mutated["files"][0][field] = value
        data = json.dumps(mutated).encode()
        expect_rejection(lambda data=data: verify_name_receipt(data, [row], pins), label)
        passed.append(label)
    for field in ("complete", "ordered_exact", "parity"):
        for suffix, value in (("string_false", "false"), ("integer_one", 1)):
            mutated = deepcopy(receipt)
            mutated["files"][0][field] = value
            data = json.dumps(mutated).encode()
            label = f"receipt_{field}_{suffix}"
            expect_rejection(lambda data=data: verify_name_receipt(data, [row], pins), label)
            passed.append(label)
    return passed


def verify_name_receipt(data, rows, pins):
    """Bind a previous scanner receipt to exactly these original inputs and names."""
    receipt = json.loads(data)
    for tool in ("rust_analyzer", "rustfmt"):
        corpus.require(receipt[tool] == pins[tool], f"Name receipt {tool} pin differs")
    prior = {(row["corpus"], row["path"]): row for row in receipt["files"]}
    corpus.require(
        len(prior) == len(receipt["files"]) == len(rows), "Name receipt file set differs"
    )
    for row in rows:
        old = prior.pop((row["corpus"], row["path"]), None)
        corpus.require(old is not None, "Name receipt lacks an input")
        for key in ("commit", "git_blob", "bytes", "sha256"):
            corpus.require(row[key] == old[key], f"Name receipt input {key} differs")
        corpus.require(
            row["status"] == "accepted"
            and old["native_status"] == "accepted"
            and old["complete"] is True
            and old["ordered_exact"] is True
            and old["parity"] is True
            and old["stop"] is None,
            "Name receipt or current native projection is incomplete",
        )
        names = [[record["name"], *record["name_span"], record["raw"]] for record in row["records"]]
        compare(names, old["native"])
        compare(names, old["functions"])
    return {
        "sha256": hashlib.sha256(data).hexdigest(),
        "files": len(rows),
        "matched_names": sum(len(row["records"]) for row in rows),
        "scope": "Historical name-only scanner receipt; no current scanner range/owner comparison",
        "scanner": receipt["scanner"],
    }


def summarize(rows):
    accepted = [row for row in rows if row["status"] == "accepted"]
    records = [record for row in accepted for record in row["records"]]
    return {
        "files": len(rows),
        "bytes": sum(row["bytes"] for row in rows),
        "native_accepted": len(accepted),
        "unverified": len(rows) - len(accepted),
        "rejections": dict(Counter(row["status"] for row in rows if row["status"] != "accepted")),
        "zero_comparable_files": sum(not row["records"] for row in accepted),
        "native_functions": len(records),
        "kinds": dict(Counter(record["kind"] for record in records)),
        "owners": dict(Counter(record["owner"]["kind"] for record in records)),
        "bodies": sum(record["body"] is not None for record in records),
        "semicolons": sum(record["semicolon"] is not None for record in records),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path.cwd())
    parser.add_argument("--source-commit", default=SOURCE_COMMIT)
    parser.add_argument("--eza-repo", type=Path)
    parser.add_argument("--eza-commit", default=corpus.EZA_COMMIT)
    parser.add_argument("--rust-analyzer", type=Path, required=True)
    parser.add_argument("--rustfmt", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument(
        "--name-receipt", type=Path, help="Optional prior compare_rust_corpus.py JSON"
    )
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if bool(args.eza_repo) != bool(args.output):
        parser.error("--eza-repo and --output must be supplied together")
    if not args.self_test and not args.output:
        parser.error("request --self-test, a corpus --output, or both")
    if args.name_receipt and not args.output:
        parser.error("--name-receipt requires a corpus --output")
    oracle = corpus.native_module()
    pins = json.loads((ROOT / "fixtures/rust-native/admission.expected.json").read_bytes())
    analyzer = args.rust_analyzer.resolve(strict=True)
    rustfmt = args.rustfmt.resolve(strict=True)
    oracle.verify_version(analyzer, pins["rust_analyzer"])
    oracle.verify_version(rustfmt, pins["rustfmt"])
    controls = self_test(oracle, analyzer, rustfmt) if args.self_test else []
    if not args.output:
        print(json.dumps({"controls_passed": controls}, indent=2))
        return 0

    rows = []
    for label, repo, revision, prefix in (
        ("fdu-core", args.repo, args.source_commit, "crates/fdu-core/src"),
        ("eza-src", args.eza_repo, args.eza_commit, "src"),
    ):
        commit = corpus.revision(repo, revision)
        entries = list(corpus.entries(repo, commit, prefix))
        corpus.require(entries, f"No Rust inputs in {label} at {commit}")
        for path, blob in entries:
            source = corpus.git(repo, "cat-file", "blob", blob)
            actual_blob = hashlib.sha1(
                b"blob " + str(len(source)).encode("ascii") + b"\0" + source,
                usedforsecurity=False,
            ).hexdigest()
            corpus.require(actual_blob == blob, f"Git blob mismatch: {path}")
            row = {
                "corpus": label,
                "commit": commit,
                "path": path,
                "git_blob": blob,
                "bytes": len(source),
                "sha256": hashlib.sha256(source).hexdigest(),
                "records": None,
            }
            rows.append(row)
            try:
                source.decode("utf-8")
                oracle.syntax_guard(rustfmt, source)
            except ValueError as error:
                row.update(status="syntax_rejected", error=str(error))
                continue
            except (OSError, subprocess.TimeoutExpired) as error:
                row.update(status="oracle_error", error=str(error))
                continue
            try:
                records = project(oracle.native_tree(analyzer, source), source, oracle)
                row.update(status="accepted", records=records)
            except ValueError as error:
                row.update(status="projection_unavailable", error=str(error))
            except (OSError, subprocess.TimeoutExpired) as error:
                row.update(status="oracle_error", error=str(error))
    summary = {
        label: summarize([row for row in rows if row["corpus"] == label])
        for label in ("fdu-core", "eza-src")
    }
    inputs = [
        {key: row[key] for key in ("corpus", "commit", "path", "git_blob", "bytes", "sha256")}
        for row in rows
    ]
    report = {
        "status": "native_only_pending_scanner",
        "scope": __doc__,
        "edition": "2024 parser syntax guard, not Cargo target/edition resolution",
        "rust_analyzer": pins["rust_analyzer"],
        "rustfmt": pins["rustfmt"],
        "adapter_sources_sha256": {
            name: hashlib.sha256((ROOT / name).read_bytes()).hexdigest()
            for name in (
                Path(__file__).name,
                "compare_rust_corpus.py",
                "test_rust_native_oracle.py",
                "fixtures/rust-native/admission.expected.json",
            )
        },
        "fixture_sha256": hashlib.sha256(FIXTURE.read_bytes()).hexdigest(),
        "input_sha256": corpus.digest(inputs),
        "facts_sha256": corpus.digest(rows),
        "controls_passed": controls,
        "summary": summary,
        "files": rows,
    }
    receipt_failed = False
    if args.name_receipt:
        try:
            report["name_receipt"] = verify_name_receipt(args.name_receipt.read_bytes(), rows, pins)
        except ValueError as error:
            report["name_receipt"] = {"status": "mismatch", "error": str(error)}
            receipt_failed = True
            print(f"Name receipt mismatch: {error}", file=sys.stderr)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    write_text_atomic(
        args.output, json.dumps(report, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    print(
        json.dumps(
            {
                "summary": summary,
                "input_sha256": report["input_sha256"],
                "facts_sha256": report["facts_sha256"],
            },
            indent=2,
        )
    )
    return int(receipt_failed or any(row["status"] != "accepted" for row in rows))


if __name__ == "__main__":
    raise SystemExit(main())
