"""Compare Syn envelopes with the retained independent rust-analyzer corpus facts.

Reads pinned Git blobs and sends those exact bytes to an existing candidate executable.
The reference is the complete native-only receipt from test_rust_function_records.py;
its registered input and fact digests cannot be replaced with candidate output.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_rust_corpus import digest, entries, git, require, revision, write_text_atomic

INPUT_SHA256 = "6ea0168ed8c70abeef75a1e91ce974afd1c6f51e93266f938e5bacd7506bfc87"
FACTS_SHA256 = "5b1b51d445c002434e52022d2c4203dfb04a59511325d8ea161d4abec7896652"
CORPORA = (
    ("fdu-core", "f400fc843e329301ba5c3e252a4afa2762ec5427", "crates/fdu-core/src"),
    ("eza-src", "0e544f764cfd8e774f5c602a690d677bc3f15315", "src"),
)
INPUT_FIELDS = ("corpus", "commit", "path", "git_blob", "bytes", "sha256")


def validate_reference(receipt, expected_input=INPUT_SHA256, expected_facts=FACTS_SHA256):
    rows = receipt["files"]
    require(receipt["status"] == "native_only_pending_scanner", "Need independent native facts")
    require(bool(rows), "Empty reference inventory")
    inputs = [{key: row[key] for key in INPUT_FIELDS} for row in rows]
    require(
        digest(inputs) == receipt["input_sha256"] == expected_input,
        "Reference original input inventory differs from the registered digest",
    )
    require(
        digest(rows) == receipt["facts_sha256"] == expected_facts,
        "Reference function facts differ from the registered independent digest",
    )
    identities = [(row["corpus"], row["path"]) for row in rows]
    require(len(set(identities)) == len(rows), "Duplicate reference source")
    require(all(row["status"] == "accepted" for row in rows), "Reference contains unverified files")
    return rows


def compare_records(actual, expected):
    require(isinstance(actual, list), "Candidate must emit a function record array")
    # Canonical JSON preserves bool-vs-number distinctions that Python equality loses.
    exact = digest(actual) == digest(expected)
    different = [
        {"index": index, "native": native, "candidate": candidate}
        for index, (native, candidate) in enumerate(zip(expected, actual, strict=False))
        if digest(native) != digest(candidate)
    ]
    return {
        "status": "exact" if exact else "mismatch",
        "native_records": len(expected),
        "candidate_records": len(actual),
        "different": different,
        "missing_tail": expected[len(actual) :],
        "extra_tail": actual[len(expected) :],
    }


def invoke(binary, source):
    result = subprocess.run(
        [str(binary), "--stdin"], input=source, capture_output=True, timeout=30, check=False
    )
    if result.returncode == 2:
        require(not result.stdout, "Refused source emitted partial facts")
        return None, result.stderr.decode("utf-8", errors="replace").strip()
    result.check_returncode()
    require(not result.stderr, "Successful candidate emitted diagnostics")
    return json.loads(
        result.stdout.decode("utf-8"), object_pairs_hook=unique_keys, parse_constant=reject_constant
    ), None


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"Duplicate JSON field: {key}")
        result[key] = value
    return result


def reject_constant(value):
    raise ValueError(f"Non-JSON constant: {value}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--native-receipt", type=Path, required=True)
    parser.add_argument("--repo", type=Path, default=Path.cwd())
    parser.add_argument("--eza-repo", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    binary = args.candidate.resolve(strict=True)
    candidate_sha256 = hashlib.sha256(binary.read_bytes()).hexdigest()
    reference_bytes = args.native_receipt.read_bytes()
    reference = json.loads(reference_bytes)
    rows = validate_reference(reference)
    pins = json.loads(
        (Path(__file__).parent / "fixtures/rust-native/admission.expected.json").read_bytes()
    )
    for tool in ("rust_analyzer", "rustfmt"):
        require(reference[tool] == pins[tool], f"Reference {tool} version differs")
    repositories = {"fdu-core": args.repo, "eza-src": args.eza_repo}
    source_inventory = []
    for label, commit, prefix in CORPORA:
        require(revision(repositories[label], commit) == commit, "Pinned commit unavailable")
        source_inventory.extend(
            (label, commit, path, blob)
            for path, blob in entries(repositories[label], commit, prefix)
        )
    require(
        source_inventory
        == [(row["corpus"], row["commit"], row["path"], row["git_blob"]) for row in rows],
        "Git original inventory differs from reference, including order or duplicate files",
    )

    results = []
    totals = Counter()
    for reference_row in rows:
        row = {key: reference_row[key] for key in INPUT_FIELDS}
        source = git(repositories[row["corpus"]], "cat-file", "blob", row["git_blob"])
        require(
            len(source) == row["bytes"] and hashlib.sha256(source).hexdigest() == row["sha256"],
            f"Original bytes differ: {row['path']}",
        )
        expected = reference_row["records"]
        try:
            actual, refusal = invoke(binary, source)
            if actual is None:
                outcome = {"status": "candidate_refused", "diagnostic": refusal}
            else:
                outcome = compare_records(actual, expected)
                row["records"] = actual
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            outcome = {"status": "candidate_error", "diagnostic": str(error)}
        row.update(outcome)
        totals["files"] += 1
        totals["bytes"] += len(source)
        totals["native_records"] += len(expected)
        totals[row["status"] + "_files"] += 1
        if row["status"] == "exact":
            totals["exact_records"] += len(expected)
        results.append(row)
    require(
        hashlib.sha256(binary.read_bytes()).hexdigest() == candidate_sha256,
        "Candidate executable changed during the replay",
    )
    report = {
        "schema": 1,
        "projection": "rust-source-function-envelopes-v1",
        "scope": "Unexpanded syntax; nearest source/module/impl/trait/function owner, no resolution",
        "candidate": {"parser": "syn", "version": "2.0.119", "executable_sha256": candidate_sha256},
        "reference": {
            "receipt_sha256": hashlib.sha256(reference_bytes).hexdigest(),
            "input_sha256": INPUT_SHA256,
            "facts_sha256": FACTS_SHA256,
            "rust_analyzer": reference["rust_analyzer"],
            "rustfmt": reference["rustfmt"],
        },
        "comparator_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "summary": totals,
        "files": results,
    }
    write_text_atomic(args.output, json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(totals, sort_keys=True))
    return int(totals["exact_files"] != totals["files"])


if __name__ == "__main__":
    sys.exit(main())
