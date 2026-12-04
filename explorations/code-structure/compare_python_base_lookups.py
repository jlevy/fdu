"""Compare the Ruff class-base scope candidate with pinned CPython lookup evidence."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_text_atomic
from collect_python_binding_oracle import original_base_evidence, read_refusal_baseline
from compare_python_corpus import read_blob
from compare_python_source_resolution import source_inventory

EXACT_OUTCOMES = {"exact", "exact_attribute", "exact_subscript"}


def qualification_passed(counts):
    return bool(counts.keys() & EXACT_OUTCOMES) and counts.keys() <= (
        EXACT_OUTCOMES | {"unsupported_expression"}
    )


def expected_lookup(oracle):
    if oracle["outcome"] == "unsupported_expression":
        return "unsupported_expression"
    loads = oracle["compiler_loads"]
    compound = oracle.get("compound")
    root = (
        compound["segments"][0] if compound is not None else oracle.get("authored_name")
    )
    if len(loads) > 1 and root != "__classdict__":
        # Generic scopes inside a class load its synthetic namespace before an actual
        # name lookup at the same source span. Only the final user-name load is compared.
        loads = [
            load
            for load in loads
            if not (
                load["opcode"] == "LOAD_DEREF"
                and load["compiler_name"] == "__classdict__"
            )
        ]
    if len(loads) != 1:
        return None
    [load] = loads
    if load["code_object"] == "<module>":
        return "module_lookup"
    if load["lookup"] == "fast_local" or (
        load["lookup"] == "closure_cell" and load["binding_storage"] == "local_cell"
    ):
        return "local_slot"
    if load["lookup"] == "closure_cell":
        return "enclosing_slot"
    return load["lookup"]


def compare_source(candidate, source, oracle):
    result = subprocess.run(
        [candidate, "--base-lookups", "--stdin"],
        input=source,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if result.returncode:
        raise ValueError(
            f"candidate refused a pinned source ({result.returncode}): "
            + result.stderr.decode("utf-8", errors="replace")
        )
    return compare_rows(oracle, json.loads(result.stdout))


def compare_rows(oracle, actual):
    expected = sorted(oracle, key=lambda record: record["base_span"])
    if not isinstance(actual, list) or len(actual) != len(expected):
        raise ValueError(
            f"class-base denominator differs: {len(expected)} oracle records"
        )
    rows = []
    for native, observed in zip(expected, actual, strict=True):
        anchor = {
            "class_name": native["class_name"],
            "base_ordinal": native["base_ordinal"],
            "span": native["base_span"],
            "name": native.get("authored_name"),
            "text": native["source_text"],
        }
        compound = native.get("compound")
        lookup = expected_lookup(native)
        identity_exact = (
            all(observed.get(key) == value for key, value in anchor.items())
            and observed.get("compound") == compound
        )
        if not identity_exact or (
            lookup is not None and observed.get("lookup") != lookup
        ):
            status = "mismatch"
        elif lookup is None:
            status = native["outcome"]
        elif lookup == "unsupported_expression":
            status = "unsupported_expression"
        elif compound is not None:
            status = "exact_" + compound["kind"]
        else:
            status = "exact"
        rows.append(
            {
                "status": status,
                "expected": {
                    **anchor,
                    **({"compound": compound} if compound is not None else {}),
                    "lookup": lookup,
                },
                "candidate": observed,
            }
        )
    return rows


def compare_inventory(candidate, repo, inventory, oracle, refusals):
    files = []
    counts = Counter()
    oracle_files = oracle["files"]
    paths = [path.as_posix() for path in sorted(inventory) if path.suffix == ".py"]
    if paths != [file["path"] for file in oracle_files]:
        raise ValueError(
            "oracle source denominator differs from the admitted inventory"
        )
    with subprocess.Popen(
        ["git", "-C", str(repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as git:
        for file in oracle_files:
            path = PurePosixPath(file["path"])
            blob = inventory[path]
            source = read_blob(git, blob)
            if (
                blob != file["git_blob"]
                or hashlib.sha256(source).hexdigest() != file["sha256"]
            ):
                raise ValueError(f"oracle source differs: {file['path']}")
            # The oracle is a durable receipt, not an authority over altered rows.
            # Replay it against the pinned interpreter before testing the candidate.
            evidence = original_base_evidence(source, file["path"], refusals.get(path))
            if evidence["bases"] != file["bases"] or evidence.get(
                "refusal"
            ) != file.get("refusal"):
                raise ValueError(f"compiler oracle record differs: {file['path']}")
            record = {"path": file["path"], "git_blob": blob}
            if "refusal" in evidence:
                files.append({**record, "refusal": evidence["refusal"], "records": []})
                continue
            rows = compare_source(candidate, source, evidence["bases"])
            counts.update(row["status"] for row in rows)
            files.append({**record, "records": rows})
        git.stdin.close()
        if git.wait() != 0:
            raise RuntimeError("Git source read failed")
    return files, counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--oracle", required=True, type=Path)
    parser.add_argument("--import-root", required=True, type=PurePosixPath)
    parser.add_argument("--inventory-prefix", required=True, type=PurePosixPath)
    parser.add_argument("--refusal-baseline", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    if (
        not __debug__
        or sys.implementation.name != "cpython"
        or sys.version_info[:3] != (3, 12, 13)
    ):
        parser.error("this comparison requires CPython 3.12.13 without optimization")
    receipt_bytes = args.oracle.read_bytes()
    oracle = json.loads(receipt_bytes)
    if oracle["projection"] != "python-class-base-compiler-references-v1":
        parser.error("expected the CPython class-base compiler receipt")
    revision, inventory = source_inventory(
        args.repo, oracle["source_commit"], args.import_root, args.inventory_prefix
    )
    inventory_digest = hashlib.sha256(
        "".join(
            f"{blob}\t{path.as_posix()}\n" for path, blob in sorted(inventory.items())
        ).encode()
    ).hexdigest()
    if inventory_digest != oracle["source_manifest_sha256"]:
        parser.error("qualified source inventory differs from the compiler receipt")
    refusals = read_refusal_baseline(
        args.refusal_baseline, revision, inventory_digest, inventory
    )
    candidate = args.candidate.resolve(strict=True)
    files, counts = compare_inventory(candidate, args.repo, inventory, oracle, refusals)
    summary = {"files": len(files), "bases": sum(counts.values()), "outcomes": counts}
    if refusals:
        summary["file_refusals"] = Counter(
            file["refusal"] for file in files if "refusal" in file
        )
    report = {
        "projection": "python-class-base-references-v1",
        "source_commit": revision,
        "source_manifest_sha256": inventory_digest,
        "oracle_sha256": hashlib.sha256(receipt_bytes).hexdigest(),
        "candidate_executable_sha256": hashlib.sha256(
            candidate.read_bytes()
        ).hexdigest(),
        "summary": summary,
        "files": files,
    }
    write_text_atomic(args.output, json.dumps(report, indent=2) + "\n")
    print(json.dumps(summary, sort_keys=True))
    return int(not qualification_passed(counts))


if __name__ == "__main__":
    raise SystemExit(main())
