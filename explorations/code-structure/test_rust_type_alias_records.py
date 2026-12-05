"""Qualify non-associated authored Rust type aliases on complete original sources.

Supply existing pinned rust-analyzer/rustfmt tools; an optional rust-probe candidate
uses --type-aliases --stdin. No build, macro expansion, binding or type resolution.
RHS-less foreign type declarations are excluded; foreign type bodies are refused by the
compiler-syntax profile. Direct trait/impl associated types are counted
separately, while item aliases inside
function and const bodies remain in the projection. Owners are the nearest original
SOURCE_FILE, MODULE, IMPL, TRAIT or FN syntax nodes, as for the function projection.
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
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import compare_rust_corpus as corpus
import test_rust_native_oracle as oracle
from compare_rust_native_candidate import (
    CORPORA,
    INPUT_FIELDS,
    INPUT_SHA256,
    compare_records,
    reject_constant,
    unique_keys,
)
from test_rust_function_records import OWNERS, span, validate_tree_spans

FIXTURE = Path(__file__).parent / "fixtures/rust-native/type-alias-records.expected.json"


class AliasProfileRefusal(ValueError):
    """Raw native parsers admitted syntax outside the shared alias profile."""


def project(tree, source):
    validate_tree_spans(tree)
    previous = oracle.NAMED_KINDS
    oracle.NAMED_KINDS = {"TYPE_ALIAS"}
    try:
        # Validate every token and reject ERROR nodes without requiring names on
        # unrelated anonymous const items, which are valid original Rust syntax.
        oracle.project(tree, source)
    finally:
        oracle.NAMED_KINDS = previous
    records = []
    associated = 0

    def visit(node, owner, parent_kind=None):
        nonlocal associated
        if node["type"] != "Node":
            return
        children = node.get("children", [])
        if node["kind"] == "TYPE_ALIAS":
            if parent_kind == "EXTERN_ITEM_LIST":
                # rust-analyzer and rustfmt admit a foreign type body, but pinned
                # rustc rejects it independently of extern_types instability.
                # A nested "=" in an attribute is not a written foreign RHS.
                if any(child["kind"] == "EQ" for child in children):
                    raise AliasProfileRefusal("foreign type declaration has a RHS")
                # RHS-less foreign declarations remain valid excluded syntax.
            elif parent_kind == "ASSOC_ITEM_LIST" and owner["kind"] in {"TRAIT", "IMPL"}:
                associated += 1
            else:

                def part(kind):
                    matches = [child for child in children if child["kind"] == kind]
                    corpus.require(len(matches) <= 1, f"Repeated {kind} in type alias")
                    return span(matches[0]) if matches else None

                item, name, equal, semi = span(node), part("NAME"), part("EQ"), part("SEMICOLON")
                corpus.require(
                    name is not None and equal is not None and semi is not None,
                    "Non-associated type alias lacks a name, RHS or semicolon",
                )
                rhs = [
                    child
                    for child in children
                    if child["type"] == "Node"
                    and child["kind"] != "WHERE_CLAUSE"
                    and child["start"][0] >= equal[1]
                ]
                corpus.require(len(rhs) == 1, "Type alias needs one written RHS type")
                rhs = span(rhs[0])
                where_clause = part("WHERE_CLAUSE")
                if where_clause is not None and where_clause[0] >= rhs[1]:
                    # Pinned rustc rejects this placement for free aliases. Check
                    # only that syntax boundary; do not typecheck the source.
                    raise AliasProfileRefusal(
                        "post-RHS where clause on a non-associated type alias"
                    )
                written = source[slice(*name)].decode("utf-8")
                raw = written.startswith("r#")
                if raw:
                    name[0] += 2
                    written = written[2:]
                corpus.require(
                    item[0]
                    <= name[0]
                    < name[1]
                    <= equal[0]
                    < equal[1]
                    <= rhs[0]
                    < rhs[1]
                    <= semi[0]
                    < semi[1]
                    == item[1],
                    "Unordered type alias spans",
                )
                owner_span = span(owner)
                corpus.require(
                    owner_span[0] <= item[0] < item[1] <= owner_span[1],
                    "Type alias is outside its owner",
                )
                corpus.require(source[slice(*semi)] == b";", "Wrong alias terminator")
                records.append(
                    {
                        "kind": "type_alias",
                        "name": written,
                        "raw": raw,
                        "item": item,
                        "name_span": name,
                        "generics": part("GENERIC_PARAM_LIST"),
                        "where_clause": where_clause,
                        "visibility": part("VISIBILITY"),
                        "rhs": rhs,
                        "semicolon": semi,
                        "owner": {"kind": owner["kind"], "span": owner_span},
                    }
                )
        next_owner = node if node["kind"] in OWNERS else owner
        for child in children:
            visit(child, next_owner, node["kind"])

    visit(tree, tree)
    return records, associated


def invoke(binary, source):
    result = subprocess.run(
        [str(binary), "--type-aliases", "--stdin"],
        input=source,
        capture_output=True,
        timeout=30,
        check=False,
    )
    if result.returncode == 2:
        corpus.require(
            not result.stdout and result.stderr.strip(),
            "Refused alias source needs a diagnostic without facts",
        )
        return None, result.stderr.decode("utf-8", errors="replace").strip()
    result.check_returncode()
    corpus.require(not result.stderr, "Successful alias candidate emitted a diagnostic")
    records = json.loads(
        result.stdout.decode("utf-8"), object_pairs_hook=unique_keys, parse_constant=reject_constant
    )
    corpus.require(isinstance(records, list), "Candidate must return an alias record array")
    return records, None


def native(analyzer, rustfmt, source):
    oracle.syntax_guard(rustfmt, source)
    return project(oracle.native_tree(analyzer, source), source)


def self_test(analyzer, rustfmt, candidate, profile_results=None):
    passed = []
    fixtures = json.loads(FIXTURE.read_bytes())
    positive = fixtures["cases"][0]["records"]
    for case in fixtures["cases"]:
        source = case["source"].encode("utf-8")
        if case["status"] == "profile_refused":
            # Keep raw native acceptance distinct from exact profile agreement.
            # project validates the complete native tree before applying the rule.
            oracle.syntax_guard(rustfmt, source)
            try:
                project(oracle.native_tree(analyzer, source), source)
            except AliasProfileRefusal as error:
                reason = str(error)
            else:
                raise ValueError(f"Native profile admitted unsupported syntax: {case['id']}")
            if candidate is not None:
                rows, _ = invoke(candidate, source)
                corpus.require(
                    rows is None, "Candidate admitted a refused compiler-syntax profile source"
                )
            if profile_results is not None:
                profile_results.append(
                    {
                        "case": case["id"],
                        "source_sha256": hashlib.sha256(source).hexdigest(),
                        "raw_rustfmt": "accepted",
                        "raw_rust_analyzer": "accepted",
                        "profile": "refused",
                        "candidate": "refused" if candidate is not None else "not_run",
                        "reason": reason,
                    }
                )
        elif case["status"] == "source_refused":
            try:
                native(analyzer, rustfmt, source)
            except ValueError:
                pass
            else:
                raise ValueError(f"Native accepted refused alias fixture: {case['id']}")
            if candidate is not None:
                rows, _ = invoke(candidate, source)
                corpus.require(rows is None, "Candidate admitted a refused complete source")
        else:
            expected, associated = native(analyzer, rustfmt, source)
            corpus.require(
                compare_records(expected, case["records"])["status"] == "exact",
                f"Native differs from independent labels: {case['id']}",
            )
            corpus.require(associated == case["associated_types"], "Associated-type census differs")
            if candidate is not None:
                actual, _ = invoke(candidate, source)
                corpus.require(
                    compare_records(actual, expected)["status"] == "exact",
                    f"Candidate differs from independent labels: {case['id']}",
                )
        passed.append(case["id"])
    for key, value in (
        ("kind", "associated_type"),
        ("name", "invented"),
        ("raw", 0),
        ("item", [0, 1]),
        ("name_span", [0, 1]),
        ("generics", [0, 1]),
        ("where_clause", [0, 1]),
        ("visibility", [0, 1]),
        ("rhs", [0, 1]),
        ("semicolon", [0, 1]),
        ("owner", {"kind": "MODULE", "span": [0, 1]}),
    ):
        forged = copy.deepcopy(positive)
        forged[0][key] = value
        corpus.require(
            compare_records(forged, positive)["status"] == "mismatch",
            f"Comparator accepted changed {key}",
        )
        passed.append(f"forged_{key}")
    for label, forged in (
        ("missing", positive[:-1]),
        ("duplicate", positive + positive[:1]),
        ("order", positive[::-1]),
    ):
        corpus.require(compare_records(forged, positive)["status"] == "mismatch", label)
        passed.append(label)
    extra = copy.deepcopy(positive)
    extra[0]["unqualified"] = True
    corpus.require(compare_records(extra, positive)["status"] == "mismatch", "extra record field")
    passed.append("extra_record_field")
    for label, status, stdout, stderr in (
        ("refused_prefix", 2, b"[]", b"refused"),
        ("refused_without_diagnostic", 2, b"", b""),
        ("crashed", 1, b"", b"failed"),
        ("duplicate_json_field", 0, b'[{"name":"A","name":"B"}]', b""),
        ("nonfinite_json", 0, b"[NaN]", b""),
        ("nonarray_json", 0, b"{}", b""),
    ):
        result = subprocess.CompletedProcess([], status, stdout, stderr)
        with patch("subprocess.run", return_value=result):
            try:
                invoke(Path("unused-alias-candidate"), b"type A = u8;")
            except (ValueError, subprocess.SubprocessError):
                passed.append(label)
            else:
                raise ValueError(f"Accepted malformed candidate transport: {label}")
    source = fixtures["cases"][0]["source"].encode()
    tree = oracle.native_tree(analyzer, source)
    for label in ("root_end", "missing_child", "duplicate_child"):
        bad = copy.deepcopy(tree)
        if label == "root_end":
            bad["end"][0] += 1
        elif label == "missing_child":
            bad["children"].pop()
        else:
            bad["children"].insert(0, copy.deepcopy(bad["children"][0]))
        try:
            project(bad, source)
        except ValueError:
            passed.append(label)
        else:
            raise ValueError(f"Accepted corrupt native tree: {label}")
    # Preserve the existing native-only admission difference under fdu-em6w.
    known = b"type Earlier = u8;\nuse {::a::B};\n"
    expected, _ = native(analyzer, rustfmt, known)
    corpus.require(len(expected) == 1, "Known native-only source lost its alias")
    if candidate is not None:
        actual, _ = invoke(candidate, known)
        corpus.require(actual is None, "Syn admission boundary changed without qualification")
        rows, _ = invoke(candidate, b"\xff")
        corpus.require(rows is None, "Invalid UTF-8 emitted facts")
    try:
        native(analyzer, rustfmt, b"\xff")
    except ValueError:
        pass
    else:
        raise ValueError("Native accepted invalid UTF-8")
    passed.extend(["known_native_only_absolute_use_fdu_em6w", "invalid_utf8"])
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
    if not args.self_test and not args.output:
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
    profile_results = []
    controls = (
        self_test(args.rust_analyzer, args.rustfmt, args.candidate, profile_results)
        if args.self_test
        else []
    )
    if not args.output:
        print(
            json.dumps({"controls_passed": controls, "profile_refusals": profile_results}, indent=2)
        )
        return 0
    repositories = {"fdu-core": args.repo, "eza-src": args.eza_repo}
    inputs, sources = [], []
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
    corpus.require(corpus.digest(inputs) == INPUT_SHA256, "Registered input inventory differs")
    totals, files = Counter(), []
    for identity, source in zip(inputs, sources, strict=True):
        row = dict(identity)
        try:
            expected, associated = native(args.rust_analyzer, args.rustfmt, source)
            row.update(status="native_only", native=expected, associated_types=associated)
            totals.update(
                native_records=len(expected),
                associated_types=associated,
                positive_files=bool(expected),
                zero_files=not expected,
            )
            if args.candidate is not None:
                actual, error = invoke(args.candidate, source)
                if actual is None:
                    row.update(status="candidate_refused", diagnostic=error)
                else:
                    row.update(compare_records(actual, expected), candidate=actual)
                    if row["status"] == "exact":
                        totals["exact_records"] += len(expected)
        except AliasProfileRefusal as error:
            row.update(status="profile_refused", raw_native_admission=True, diagnostic=str(error))
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            row.update(status="unverified", diagnostic=str(error))
        totals.update(files=1, bytes=len(source))
        totals[row["status"] + "_files"] += 1
        files.append(row)
    facts = [
        {**{key: row[key] for key in INPUT_FIELDS}, "records": row.get("native")} for row in files
    ]
    reference = {
        "input_sha256": INPUT_SHA256,
        "native_facts_sha256": corpus.digest(facts),
        "files": totals["files"],
        "bytes": totals["bytes"],
        "records": totals["native_records"],
        "positive_files": totals["positive_files"],
        "zero_files": totals["zero_files"],
        "associated_types": totals["associated_types"],
    }
    corpus.require(
        checksums
        == {key: hashlib.sha256(path.read_bytes()).hexdigest() for key, path in binaries.items()},
        "Executable changed during replay",
    )
    report = {
        "schema": 1,
        "projection": "rust-authored-non-associated-type-aliases-v1",
        "scope": "Unexpanded item aliases and written spans; nearest source/module/impl/trait/function owner; associated items excluded and counted; foreign declarations excluded",
        "syntax_profile": {
            "free_alias_where_clause": "pre-RHS only",
            "foreign_type_rhs": "absent",
            "compiler_semantic_check": False,
        },
        "profile_refusals": profile_results,
        "tools": {
            "rust_analyzer": pins["rust_analyzer"],
            "rustfmt": pins["rustfmt"],
            "syn": "2.0.119",
            "executable_sha256": checksums,
        },
        "projector_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "fixture_sha256": hashlib.sha256(FIXTURE.read_bytes()).hexdigest(),
        "native_reference": reference,
        "controls_passed": controls,
        "summary": totals,
        "files": files,
        "candidate_limits": [
            "Nested absolute grouped use syntax remains native-only under fdu-em6w; the whole source is refused"
        ],
        "unmeasured": [
            "Associated type records, type binding and target resolution",
            "Macro contents/expansion and compiler semantics",
            "Production graph admission and performance",
        ],
    }
    corpus.write_text_atomic(args.output, json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(totals, sort_keys=True))
    corpus.require(
        reference == json.loads(FIXTURE.read_bytes())["corpus"],
        "Native alias facts differ from the independently registered reference",
    )
    return int(totals["exact_files" if args.candidate else "native_only_files"] != totals["files"])


if __name__ == "__main__":
    sys.exit(main())
