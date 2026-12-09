"""Qualify private retained Python declarations against pinned originals and CPython."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from atomic_write import open_atomic
from collect_python_module_class_links import class_links
from compare_python_corpus import (
    entries,
    native,
    read_blob,
    write_bytes_atomic,
    write_text_atomic,
)
from compare_python_imported_class_links import compiler_projection
from compare_python_native_candidate import compare, native_syntax_records
from qualify_retained_python_graph import qualify_graph
from stage_verified_source_corpus import relative_path, validated_capture

COHORTS = {
    "fdu": {
        "commit": "f400fc843e329301ba5c3e252a4afa2762ec5427",
        "inventory": "4a5006cc3e6ed59936f04be194ef584a4b0d4b7b7af505fac823d2ffae60dbfd",
        "roots": ["crates/fdu-py/python/fdu", "explorations", "tests", "scripts"],
        "files": 181,
        "declarations": 3901,
        "bytes": 3369032,
    },
    "metabrowser": {
        "commit": "0047ed0abd7037421d2295b3165a7b24de5b912f",
        "inventory": "ea01a80938b0252ed944bff9e458e6197e880cb2c8413c99ac176ae96b269b03",
        "roots": ["src/metabrowser"],
        "files": 269,
        "declarations": 5745,
        "bytes": 5188292,
    },
}
TEST = "content::content_analysis::source_capture_tests::retained_python_corpus::retained_python_corpus"
PRODUCER = "ruff-python-parser-0.0.23/py312/declarations"
GRAPH_PRODUCER = "ruff-python-parser-0.0.23/py312/class-graph"
IMPORT_PRODUCER = "ruff-python-parser-0.0.23/py312/import-graph-facts"
DEPENDENCY_PRODUCER = "ruff-python-parser-0.0.23/py312/import-dependency-facts"
SUMMARY_FIELDS = frozenset(
    {
        "declarations",
        "retained_bytes",
        "row_bytes",
        "worker_starts",
        "metrics_preserved",
        "producer",
        "version",
        "options",
        "limits",
    }
)


def file_hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def limits_for(cohort):
    # This is a qualification allowance, not a production default or an RSS bound.
    return {
        "source_bytes": 2 * 1024 * 1024,
        "declarations": 32768,
        "retained_bytes": 8 * 1024 * 1024,
        "retained_files": cohort["files"],
        "retained_declarations": cohort["declarations"],
    }


def check_receipt(receipt, cohort):
    rows = receipt["files"]
    inventory = hashlib.sha256(
        "".join(f"{row['git_blob']}\t{row['path']}\n" for row in rows).encode()
    ).hexdigest()
    if (
        receipt["schema"] != 1
        or receipt["projection"] != "python-source-declarations-v1"
        or receipt["oracle"]
        != {"name": "CPython AST and tokenize", "version": "3.12.13"}
        or receipt["source_commit"] != cohort["commit"]
        or receipt["source_manifest_sha256"] != cohort["inventory"]
        or inventory != cohort["inventory"]
        or receipt["summary"]
        != {
            "files": cohort["files"],
            "exact_files": cohort["files"],
            "native_records": cohort["declarations"],
            "exact_records": cohort["declarations"],
        }
        or len(rows) != cohort["files"]
        or len({row["path"] for row in rows}) != len(rows)
        or sum(row["bytes"] for row in rows) != cohort["bytes"]
        or sum(row["native_records"] for row in rows) != cohort["declarations"]
        or any(
            row["status"] != "exact"
            or row["matched"] != row["native_records"]
            or row["missing"]
            or row["extra"]
            or row["different"]
            or row["order_mismatch"]
            for row in rows
        )
    ):
        raise ValueError(
            "qualification is not the complete exact pinned declaration corpus"
        )


def qualify_import_facts(record, source, name, limit, *, dependencies=False):
    expected = compiler_projection(source, PurePosixPath(name))
    classes = sorted(expected["classes"].items())
    imported = dict(record["import_facts"])
    dependency_totals = {}
    if dependencies:
        wanted, error, count = native_syntax_records(source, name, "imports")
        if error is not None or json.dumps(
            imported.pop("dependencies", None)
        ) != json.dumps(wanted):
            raise ValueError(f"{name}: retained written import dependencies differ")
        aliases = [alias for row in wanted for alias in row[6]]
        if count > limit or len(aliases) > limit:
            raise ValueError(f"{name}: retained dependency facts exceed their limit")
        owned_names = [row[1] for row in wanted]
        for name_and_alias in aliases:
            owned_names.extend(name_and_alias[:2])
        dependency_totals = {
            "statement": count,
            "alias": len(aliases),
            "dependency_utf8_bytes": sum(
                len(label.encode("utf-8")) for label in owned_names if label is not None
            ),
        }
    local = record["class_bases"]
    if json.dumps(imported, sort_keys=True) != json.dumps(
        {"classes": classes, "bases": expected["bases"]}, sort_keys=True
    ):
        raise ValueError(f"{name}: retained imported-base or direct class facts differ")
    if json.dumps(local, sort_keys=True) != json.dumps(
        class_links(source, name), sort_keys=True
    ):
        raise ValueError(f"{name}: retained same-file base facts differ")
    totals = {
        "class_base": len(local),
        "import_base": len(expected["bases"]),
        "class_export": len(classes),
    }
    if any(count > limit for count in totals.values()):
        raise ValueError(f"{name}: retained relationship exceeds its fact limit")
    imports = [base for base in expected["bases"] if base["outcome"] == "import"]
    string_bytes = sum(
        len(class_name.encode("utf-8")) for class_name, _ in classes
    ) + sum(
        len((base[field] or "").encode("utf-8"))
        for base in imports
        for field in ("binding", "member", "module")
    )
    return (
        totals
        | dependency_totals
        | {
            "direct_imports": len(imports),
            "normalized_utf8_bytes": string_bytes,
        }
    )


def qualify_capture(
    capture, receipt, limits, binary, *, imports=False, dependencies=False
):
    prior = {row["path"]: row for row in receipt["files"]}
    rows = []
    path_bytes = 0
    previous = None
    summary_fields = (
        SUMMARY_FIELDS | {"relationship_row_bytes"} if imports else SUMMARY_FIELDS
    )
    if dependencies:
        summary_fields |= {"dependency_row_bytes"}
    fields = {"record", "file", "file_key", "status", "bytes", "source", "declarations"}
    if imports:
        fields |= {"class_bases", "import_facts"}
    for record in validated_capture(capture, receipt, summary_fields=summary_fields):
        if record["record"] == "summary":
            summary = record
            break
        if set(record) != fields:
            raise ValueError("unexpected retained-source fields")
        name = record["file"]
        file_key = "f:r0:u:" + os.fsencode(Path(*relative_path(name).parts)).hex()
        if record["file_key"] != file_key:
            raise ValueError(
                f"{name}: retained source is joined to the wrong report file"
            )
        if previous is not None and previous >= name:
            raise ValueError("retained files are not in canonical path order")
        previous = name
        source = record["source"].encode("utf-8")
        pin = prior[name]
        blob = hashlib.sha1(
            f"blob {len(source)}\0".encode() + source, usedforsecurity=False
        ).hexdigest()
        if blob != pin["git_blob"]:
            raise ValueError(f"{name}: original Git blob differs")
        expected, error, count = native(source, name)
        if error is not None or count != pin["native_records"]:
            raise ValueError(f"{name}: CPython declaration inventory differs: {error}")
        if json.dumps(record["declarations"]) != json.dumps(expected):
            raise ValueError(
                f"{name}: retained ownership, byte ranges, or ordered rows differ"
            )
        if len(source) > limits["source_bytes"] or count > limits["declarations"]:
            raise ValueError(f"{name}: admitted source exceeds per-file allowance")
        full_source = compare(binary, source, expected, error, "declarations")
        if full_source["status"] != "exact" or full_source["matched"] != count:
            raise ValueError(
                f"{name}: current full-source candidate differs: {full_source}"
            )
        rows.append(
            {
                "path": name,
                "file_key": file_key,
                "git_blob": blob,
                "bytes": len(source),
                "sha256": pin["sha256"],
                "retained_declarations": count,
                "cpython_declarations": count,
                "full_source_declarations": full_source["matched"],
                "status": "exact",
            }
        )
        if imports:
            rows[-1]["relationship_facts"] = qualify_import_facts(
                record, source, name, limits["declarations"], dependencies=dependencies
            )
        path_bytes += len(name.encode("utf-8"))
    count = sum(row["retained_declarations"] for row in rows)
    # Charge the core's reported row size, source, and the shared stored path spelling.
    # This excludes allocator metadata, transient validation, worker memory and RSS.
    if type(summary["row_bytes"]) is not int or summary["row_bytes"] <= 0:
        raise ValueError("invalid retained row size")
    expected_summary = {
        "record": "summary",
        "files": len(rows),
        "bytes": sum(row["bytes"] for row in rows),
        "declarations": count,
        "retained_bytes": sum(row["bytes"] for row in rows)
        + count * summary["row_bytes"]
        + path_bytes,
        "row_bytes": summary["row_bytes"],
        "worker_starts": 1,
        "metrics_preserved": True,
        "producer": (DEPENDENCY_PRODUCER if dependencies else IMPORT_PRODUCER)
        if imports
        else PRODUCER,
        "version": 1,
        "options": 0,
        "limits": limits,
    }
    if imports:
        widths = summary["relationship_row_bytes"]
        if (
            not isinstance(widths, dict)
            or set(widths)
            != {
                "class_base",
                "class_export",
                "import_base",
            }
            or any(type(width) is not int or width <= 0 for width in widths.values())
        ):
            raise ValueError("invalid retained relationship row sizes")
        expected_summary["relationship_row_bytes"] = widths
        expected_summary["retained_bytes"] += sum(
            sum(
                row["relationship_facts"][kind] * width
                for kind, width in widths.items()
            )
            + row["relationship_facts"]["normalized_utf8_bytes"]
            for row in rows
        )
    if dependencies:
        widths = summary["dependency_row_bytes"]
        if (
            not isinstance(widths, dict)
            or set(widths) != {"statement", "alias"}
            or any(type(width) is not int or width <= 0 for width in widths.values())
        ):
            raise ValueError("invalid retained dependency row sizes")
        expected_summary["dependency_row_bytes"] = widths
        expected_summary["retained_bytes"] += sum(
            sum(
                row["relationship_facts"][kind] * width
                for kind, width in widths.items()
            )
            + row["relationship_facts"]["dependency_utf8_bytes"]
            for row in rows
        )
    if json.dumps(summary, sort_keys=True) != json.dumps(
        expected_summary, sort_keys=True
    ):
        raise ValueError(
            "retained accounting, identity, metrics, worker count, or limits differ"
        )
    if (
        summary["files"] > limits["retained_files"]
        or count > limits["retained_declarations"]
        or summary["retained_bytes"] > limits["retained_bytes"]
    ):
        raise ValueError("retained store exceeds the whole-request allowance")
    return {"summary": summary, "files": rows}


def stage_originals(repo, cohort, receipt, destination):
    selected = sorted(
        entries(repo, cohort["commit"], cohort["roots"]), key=lambda row: row["path"]
    )
    if selected != [
        {key: row[key] for key in ("path", "git_blob")} for row in receipt["files"]
    ]:
        raise ValueError("Git tree differs from pinned qualification inventory")
    destination.mkdir()
    with subprocess.Popen(
        ["git", "-C", str(repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as git:
        for row in receipt["files"]:
            source = read_blob(git, row["git_blob"])
            if (len(source), hashlib.sha256(source).hexdigest()) != (
                row["bytes"],
                row["sha256"],
            ):
                raise ValueError(f"{row['path']}: pinned Git blob content differs")
            target = destination.joinpath(*relative_path(row["path"]).parts)
            target.parent.mkdir(parents=True, exist_ok=True)
            write_bytes_atomic(target, source)
        git.stdin.close()
        if git.wait() != 0:
            raise ValueError("Git original-source read failed")


def run_request(reader, probe, root, output, limits, *, format_name="capture"):
    env = os.environ | {
        "FDU_VERIFIED_SOURCE_ROOT": str(root),
        "FDU_VERIFIED_SOURCE_OUTPUT": str(output),
        "FDU_VERIFIED_PYTHON_PROBE": str(probe),
        "FDU_RETAINED_PYTHON_BYTES": str(limits["retained_bytes"]),
        "FDU_RETAINED_PYTHON_FILES": str(limits["retained_files"]),
        "FDU_RETAINED_PYTHON_DECLARATIONS": str(limits["retained_declarations"]),
        "FDU_RETAINED_PYTHON_FORMAT": format_name,
    }
    return subprocess.run(
        [str(reader), "--ignored", "--exact", TEST, "--nocapture"],
        env=env,
        capture_output=True,
        text=True,
        check=False,
        timeout=1800,
    )


def same_bytes(left, right):
    with left.open("rb") as first, right.open("rb") as second:
        while block := first.read(65536):
            if block != second.read(len(block)):
                return False
        return not second.read(1)


def repeat_request(reader, probe, root, work, limits, format_name):
    outputs = [work / f"{format_name}-{index}.jsonl" for index in range(2)]
    for output in outputs:
        run = run_request(reader, probe, root, output, limits, format_name=format_name)
        if run.returncode != 0 or f"test {TEST} ... ok" not in run.stdout:
            raise ValueError(
                f"retained {format_name} request failed: {run.stdout}\n{run.stderr}"
            )
    if not same_bytes(*outputs):
        raise ValueError(
            f"fresh retained {format_name} requests did not produce identical bytes"
        )
    return outputs[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cohort", choices=COHORTS, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--qualification", type=Path, required=True)
    parser.add_argument("--reader", type=Path, required=True)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--graph-output", type=Path)
    parser.add_argument("--import-facts", action="store_true")
    parser.add_argument("--import-dependencies", action="store_true")
    args = parser.parse_args()
    if args.graph_output and args.graph_output.resolve() == args.output.resolve():
        parser.error("graph and receipt outputs must use different paths")
    if (
        not __debug__
        or sys.implementation.name != "cpython"
        or sys.version_info[:3] != (3, 12, 13)
    ):
        parser.error("requires CPython 3.12.13 with assertions enabled")
    for binary in (args.reader, args.probe):
        if (
            not binary.is_absolute()
            or not binary.is_file()
            or not os.access(binary, os.X_OK)
        ):
            parser.error(
                "reader and probe must be explicit trusted absolute executable files"
            )
    qualification = args.qualification.read_bytes()
    receipt = json.loads(qualification)
    cohort = COHORTS[args.cohort]
    check_receipt(receipt, cohort)
    limits = limits_for(cohort)
    hashes = {"reader": file_hash(args.reader), "probe": file_hash(args.probe)}
    with tempfile.TemporaryDirectory(
        prefix="retained-python-", dir=args.scratch
    ) as temporary:
        work = Path(temporary)
        root = work / "originals"
        stage_originals(args.repo, cohort, receipt, root)
        capture = repeat_request(args.reader, args.probe, root, work, limits, "capture")
        with capture.open(encoding="utf-8", newline="") as stream:
            result = qualify_capture(stream, receipt, limits, args.probe)
        graph = repeat_request(
            args.reader, args.probe, root, work, limits, "graph-jsonl"
        )
        with graph.open(encoding="utf-8", newline="") as stream:
            result["class_graph"] = qualify_graph(
                stream, result["files"], root, GRAPH_PRODUCER
            )
        if not result["class_graph"]["resolved_edges"]:
            raise ValueError(
                "retained class graph has no positively verified inheritance anchors"
            )
        result["class_graph"]["sha256"] = file_hash(graph)
        formats = ("capture", "graph-jsonl")
        for requested, format_name, result_key, dependencies in (
            (args.import_facts, "import-facts", "import_facts", False),
            (
                args.import_dependencies,
                "import-dependencies",
                "import_dependencies",
                True,
            ),
        ):
            if not requested:
                continue
            formats += (format_name,)
            imported = repeat_request(
                args.reader, args.probe, root, work, limits, format_name
            )
            with imported.open(encoding="utf-8", newline="") as stream:
                qualified = qualify_capture(
                    stream,
                    receipt,
                    limits,
                    args.probe,
                    imports=True,
                    dependencies=dependencies,
                )
            kinds = ("class_base", "class_export", "import_base", "direct_imports")
            if dependencies:
                kinds += ("statement", "alias")
            counts = {
                kind: sum(row["relationship_facts"][kind] for row in qualified["files"])
                for kind in kinds
            }
            if not counts["direct_imports"] or (
                dependencies and not counts["statement"]
            ):
                raise ValueError("retained import comparison lacks positive witnesses")
            result[result_key] = {
                "deterministic": True,
                "capture_sha256": file_hash(imported),
                "counts": counts,
                **qualified,
            }
        for format_name in formats:
            refused = work / f"refused-{format_name}.jsonl"
            failure = run_request(
                args.reader,
                args.probe,
                root,
                refused,
                limits | {"retained_bytes": 1},
                format_name=format_name,
            )
            if (
                failure.returncode == 0
                or refused.exists()
                or "AppliedWithoutDeclarations(RetainedBytes)"
                not in failure.stdout + failure.stderr
                or f"test {TEST} ... FAILED" not in failure.stdout
            ):
                raise ValueError(
                    f"{format_name}: one-byte allowance failed to refuse atomically: {failure}"
                )
        if hashes != {"reader": file_hash(args.reader), "probe": file_hash(args.probe)}:
            raise ValueError("executable bytes changed during qualification")
        if args.graph_output:
            with (
                graph.open("rb") as source,
                open_atomic(args.graph_output, "wb") as dest,
            ):
                shutil.copyfileobj(source, dest, length=65536)
        result.update(
            {
                "schema": 1,
                "scope": "private-test-only-retained-python-declarations",
                "source_commit": cohort["commit"],
                "source_manifest_sha256": cohort["inventory"],
                "qualification_sha256": hashlib.sha256(qualification).hexdigest(),
                "prior_candidate_sha256": receipt["candidate_executable_sha256"],
                "executable_sha256": hashes,
                "oracle": receipt["oracle"],
                "fresh_requests": 2,
                "capture_sha256": file_hash(capture),
                "deterministic_capture_bytes": True,
                "deterministic_graph_bytes": True,
                "one_byte_refusal": {
                    "reason": "RetainedBytes",
                    "output_published": False,
                },
                "limits_scope": "source, rows and path spellings; excludes allocation overhead, transient memory, workers and RSS",
            }
        )
        write_text_atomic(
            args.output, json.dumps(result, indent=2) + "\n", encoding="utf-8"
        )
    print(json.dumps(result["summary"], sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
