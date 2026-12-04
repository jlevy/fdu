"""Qualify authored Rust use leaves against pinned rust-analyzer on original bytes.

No expansion or target resolution. Each record retains its use-keyword-through-semicolon
range, written visibility, optional root `::`, innermost leaf/local-path ranges, ordered
path-component fragments (including inherited group prefixes), name and optional alias.
`self`, raw identifiers and `_` aliases remain written; no spelling is resolved.
Empty groups have no leaves. Function-local and cfg-disabled imports remain present.

--self-test checks independent hand-labelled fixtures and fail-closed controls.
--output additionally replays every registered original from the FDU and eza Git objects.
An optional --candidate selects the independent Syn probe; no executable is built here.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import compare_rust_corpus as corpus
import test_rust_native_oracle as oracle
from compare_rust_native_candidate import (
    CORPORA,
    INPUT_FIELDS,
    INPUT_SHA256,
    compare_records,
    invoke,
)
from test_rust_function_records import span, validate_tree_spans

ROOT = Path(__file__).resolve().parent
FIXTURE = ROOT / "fixtures/rust-native/use-records.expected.json"


def direct(node, kind):
    return [child for child in node.get("children", []) if child["kind"] == kind]


def fragment(node, source):
    start, end = span(node)
    corpus.require(0 <= start < end <= len(source), "Invalid use fragment range")
    return {"text": source[start:end].decode("utf-8"), "span": [start, end]}


def project(tree, source):
    """Independent native syntax traversal; candidate output is never consulted."""
    validate_tree_spans(tree)
    previous = oracle.NAMED_KINDS
    oracle.NAMED_KINDS = set()
    try:
        oracle.project(tree, source)
    finally:
        oracle.NAMED_KINDS = previous
    leaves = []

    def path_parts(path):
        parts = []
        absolute = None
        for child in path.get("children", []):
            if child["kind"] == "PATH":
                parts, absolute = path_parts(child)
            elif child["kind"] == "PATH_SEGMENT":
                names = direct(child, "NAME_REF")
                roots = direct(child, "COLON2")
                corpus.require(len(names) == 1 and len(roots) <= 1, "Unmodelled native use path")
                if roots:
                    corpus.require(not parts and absolute is None, "Repeated absolute use prefix")
                    absolute = span(roots[0])
                parts.append(fragment(names[0], source))
        corpus.require(bool(parts), "Empty native use path")
        return parts, absolute

    def use_tree(node, inherited, absolute, use_span, visibility):
        paths = direct(node, "PATH")
        groups = direct(node, "USE_TREE_LIST")
        stars = direct(node, "STAR")
        renames = direct(node, "RENAME")
        corpus.require(
            all(len(values) <= 1 for values in (paths, groups, stars, renames)),
            "Repeated use-tree field",
        )
        parts, root = path_parts(paths[0]) if paths else ([], None)
        if not paths:
            roots = direct(node, "COLON2")
            corpus.require(len(roots) <= 1, "Repeated absolute use prefix")
            root = span(roots[0]) if roots else None
        if root is not None:
            corpus.require(
                not inherited and absolute is None, "Nested absolute path beneath a prefix"
            )
            absolute = root
        path = [*inherited, *parts]
        if groups:
            corpus.require(not stars and not renames, "Grouped use has a terminal or alias")
            for child in direct(groups[0], "USE_TREE"):
                use_tree(child, path, absolute, use_span, visibility)
            return
        corpus.require(bool(parts) or bool(stars), "Use leaf lacks name or glob")
        if stars:
            corpus.require(not renames, "Glob use has an alias")
            name = fragment(stars[0], source)
            path.append(name)
        else:
            name = parts[-1]
        alias = None
        if renames:
            names = direct(renames[0], "NAME") + direct(renames[0], "UNDERSCORE")
            corpus.require(len(names) == 1, "Use alias lacks a unique written name")
            alias = fragment(names[0], source)
        leaf_span = span(node)
        local_path_span = [leaf_span[0], name["span"][1]]
        corpus.require(
            use_span[0]
            < leaf_span[0]
            <= name["span"][0]
            < name["span"][1]
            <= leaf_span[1]
            < use_span[1],
            "Use leaf is outside its directive",
        )
        leaves.append(
            {
                "kind": {"self": "self", "*": "glob"}.get(name["text"], "named"),
                "use_span": use_span,
                "visibility": visibility,
                "absolute": absolute,
                "leaf_span": leaf_span,
                "local_path_span": local_path_span,
                "path": path,
                "name": name,
                "alias": alias,
            }
        )

    def visit(node):
        if node["kind"] == "USE":
            keywords, semicolons = direct(node, "USE_KW"), direct(node, "SEMICOLON")
            trees, visibilities = direct(node, "USE_TREE"), direct(node, "VISIBILITY")
            corpus.require(
                len(keywords) == len(semicolons) == len(trees) == 1 and len(visibilities) <= 1,
                "Invalid native use item",
            )
            use_span = [span(keywords[0])[0], span(semicolons[0])[1]]
            visibility = fragment(visibilities[0], source) if visibilities else None
            use_tree(trees[0], [], None, use_span, visibility)
            return
        for child in node.get("children", []):
            visit(child)

    visit(tree)
    leaves.sort(key=lambda row: row["leaf_span"])
    corpus.require(
        len({tuple(row["leaf_span"]) for row in leaves}) == len(leaves), "Duplicate native use leaf"
    )
    return leaves


def self_test(analyzer, rustfmt, candidate):
    fixture = json.loads(FIXTURE.read_bytes())
    cases = fixture["cases"]
    corpus.require(fixture["schema"] == 1 and bool(cases), "Missing use fixtures")
    corpus.require(len({case["id"] for case in cases}) == len(cases), "Duplicate use fixture")
    passed = []
    checked_native_corruption = False
    for case in cases:
        corpus.require(case["status"] in {"accepted", "syntax_rejected"}, "Unknown fixture status")
        source = case["source"].encode("utf-8")
        if case["status"] == "syntax_rejected":
            try:
                oracle.syntax_guard(rustfmt, source)
                project(oracle.native_tree(analyzer, source), source)
            except ValueError:
                pass
            else:
                raise ValueError(f"Native accepted malformed use fixture: {case['id']}")
            if candidate is not None:
                actual, _ = invoke(candidate, source)
                corpus.require(actual is None, "Candidate accepted malformed whole file")
        else:
            oracle.syntax_guard(rustfmt, source)
            tree = oracle.native_tree(analyzer, source)
            if not checked_native_corruption:
                malformed = copy.deepcopy(tree)
                malformed["end"][0] += 1
                missing = copy.deepcopy(tree)
                missing["children"].pop(0)
                duplicate = copy.deepcopy(tree)
                duplicate["children"].insert(0, duplicate["children"][0])
                for label, bad in (
                    ("native_incomplete_range", malformed),
                    ("native_missing_syntax", missing),
                    ("native_duplicate_syntax", duplicate),
                ):
                    try:
                        project(bad, source)
                    except ValueError:
                        passed.append(label)
                    else:
                        raise ValueError(f"Accepted corrupted native syntax: {label}")
                checked_native_corruption = True
            expected = case["records"]
            corpus.require(
                compare_records(project(tree, source), expected)["status"] == "exact",
                f"Native hand-labelled use fixture differs: {case['id']}",
            )
            if candidate is not None:
                actual, _ = invoke(candidate, source)
                if case.get("candidate_status") == "unsupported":
                    corpus.require(
                        actual is None, "Candidate unexpectedly admitted unsupported native syntax"
                    )
                else:
                    corpus.require(
                        compare_records(actual, expected)["status"] == "exact",
                        f"Candidate hand-labelled use fixture differs: {case['id']}",
                    )
            if expected:
                for key, changed in (
                    ("path", []),
                    ("name", {"text": "wrong", "span": [0, 1]}),
                    ("alias", None),
                    ("visibility", None),
                    ("leaf_span", [0, 1]),
                    ("local_path_span", [0, 1]),
                    ("absolute", [0, 1]),
                ):
                    bad = copy.deepcopy(expected)
                    bad[0][key] = changed
                    if bad != expected:
                        corpus.require(
                            compare_records(bad, expected)["status"] != "exact",
                            f"Gate accepted changed {key}",
                        )
                for bad in (expected[:-1], expected + expected[:1], expected[::-1]):
                    if bad != expected:
                        corpus.require(
                            compare_records(bad, expected)["status"] != "exact",
                            "Gate accepted missing/duplicate/reordered leaves",
                        )
        passed.append(case["id"])
    return passed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-analyzer", type=Path, required=True)
    parser.add_argument("--rustfmt", type=Path, required=True)
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--repo", type=Path, default=Path.cwd())
    parser.add_argument("--eza-repo", type=Path)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if bool(args.output) != bool(args.eza_repo):
        parser.error("--output and --eza-repo must be supplied together")
    if not args.self_test and args.output is None:
        parser.error("request --self-test or --output")
    pins = json.loads(oracle.FIXTURE.read_bytes())
    oracle.verify_rust_analyzer(args.rust_analyzer, pins)
    oracle.verify_version(args.rustfmt, pins["rustfmt"])
    binaries = {"rust_analyzer": args.rust_analyzer, "rustfmt": args.rustfmt}
    if args.candidate is not None:
        binaries["candidate"] = args.candidate
    checksums = {
        key: hashlib.sha256(path.read_bytes()).hexdigest() for key, path in binaries.items()
    }
    controls = self_test(args.rust_analyzer, args.rustfmt, args.candidate) if args.self_test else []
    if args.output is None:
        print(json.dumps({"controls_passed": controls}, indent=2))
        return 0
    repositories = {"fdu-core": args.repo, "eza-src": args.eza_repo}
    inputs = []
    sources = []
    for label, commit, prefix in CORPORA:
        corpus.require(
            corpus.revision(repositories[label], commit) == commit, "Pinned commit missing"
        )
        for path, blob in corpus.entries(repositories[label], commit, prefix):
            source = corpus.git(repositories[label], "cat-file", "blob", blob)
            inputs.append(
                dict(
                    zip(
                        INPUT_FIELDS,
                        (
                            label,
                            commit,
                            path,
                            blob,
                            len(source),
                            hashlib.sha256(source).hexdigest(),
                        ),
                        strict=True,
                    )
                )
            )
            sources.append(source)
    corpus.require(corpus.digest(inputs) == INPUT_SHA256, "Registered original inventory changed")
    rows = []
    totals = Counter()
    for identity, source in zip(inputs, sources, strict=True):
        row = dict(identity)
        try:
            oracle.syntax_guard(args.rustfmt, source)
            expected = project(oracle.native_tree(args.rust_analyzer, source), source)
            row.update(status="native_only", native=expected)
            totals["native_records"] += len(expected)
            if args.candidate is not None:
                actual, diagnostic = invoke(args.candidate, source)
                if actual is None:
                    row.update(status="candidate_refused", diagnostic=diagnostic)
                else:
                    row.update(compare_records(actual, expected), candidate=actual)
                    if row["status"] == "exact":
                        totals["exact_records"] += len(expected)
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            row.update(status="unverified", diagnostic=str(error))
        totals["files"] += 1
        totals["bytes"] += len(source)
        totals[row["status"] + "_files"] += 1
        rows.append(row)
    corpus.require(
        checksums
        == {key: hashlib.sha256(path.read_bytes()).hexdigest() for key, path in binaries.items()},
        "Executable changed during replay",
    )
    report = {
        "schema": 1,
        "projection": "rust-authored-use-leaves-v1",
        "input_sha256": INPUT_SHA256,
        "tools": {
            "rust_analyzer": pins["rust_analyzer"],
            "rustfmt": pins["rustfmt"],
            "executable_sha256": checksums,
        },
        "projector_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "fixture_sha256": hashlib.sha256(FIXTURE.read_bytes()).hexdigest(),
        "controls_passed": controls,
        "summary": totals,
        "files": rows,
        "unmeasured": [
            "Cargo targets, binding/type/macro namespaces and name resolution",
            "macro expansions and extern crate declarations",
            "attributes, lexical owners and empty-group syntax",
            "runtime memory and performance",
        ],
        "candidate_limits": [
            "Syn retains nested absolute paths inside groups as unmodelled syntax; the whole source is refused",
            "All other Syn Verbatim syntax is refused, including after a successfully parsed use",
        ],
    }
    native_facts = [
        {**{key: row[key] for key in INPUT_FIELDS}, "records": row.get("native")} for row in rows
    ]
    reference = {
        "input_sha256": INPUT_SHA256,
        "native_facts_sha256": corpus.digest(native_facts),
        "files": totals["files"],
        "bytes": totals["bytes"],
        "records": totals["native_records"],
    }
    report["native_reference"] = reference
    registered = json.loads(FIXTURE.read_bytes())["corpus"]
    report["native_reference_exact"] = reference == registered
    args.output.parent.mkdir(parents=True, exist_ok=True)
    corpus.write_text_atomic(args.output, json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(totals, sort_keys=True))
    corpus.require(
        reference == registered, "Native use facts differ from the registered denominator"
    )
    expected_status = "exact_files" if args.candidate is not None else "native_only_files"
    return int(totals[expected_status] != totals["files"])


if __name__ == "__main__":
    sys.exit(main())
