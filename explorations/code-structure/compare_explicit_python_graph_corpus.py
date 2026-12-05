"""Replay the explicit production Python provider over independently pinned originals."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_corpus import identity, native, write_text_atomic
from compare_retained_python_corpus import (
    COHORTS,
    PRODUCER,
    check_receipt,
    file_hash,
    limits_for,
    stage_originals,
)
from stage_verified_source_corpus import relative_path

TEST = "content::content_analysis::source_capture_tests::explicit_python_corpus::explicit_python_corpus"
SOURCE = b"def f(): pass\n"
CONTROL_SOURCES = {
    "empty": b"",
    "syntax-refused": b"def incomplete(",
    "source-byte-limit": SOURCE,
    "retained-byte-limit": SOURCE,
    "changed-source": SOURCE,
    "unknown-population": SOURCE,
    "non-python": b"notes\n",
}
CONTROL_STATUS = {
    "empty": ("prepared", None),
    "syntax-refused": ("refused", {"category": "provider", "reason": "Failed"}),
    "source-byte-limit": (
        "refused",
        {"category": "admission", "reason": "SourceBytes"},
    ),
    "retained-byte-limit": (
        "refused",
        {"category": "admission", "reason": "RetainedBytes"},
    ),
    "changed-source": (
        "refused",
        {"category": "source", "reason": "changed_during_read"},
    ),
    "unknown-population": ("refused", {"category": "population", "reason": "unknown"}),
    "non-python": ("inapplicable", None),
}
ROOT = Path(__file__).resolve().parents[2]


def exact(left, right):
    return json.dumps(left, sort_keys=True) == json.dumps(right, sort_keys=True)


def retained_declaration_charge(originals, declarations, row_bytes):
    """Account for admitted source, declaration rows and both retained native paths."""
    if type(row_bytes) is not int or row_bytes <= 0:
        return None
    return (
        sum(map(len, originals.values()))
        + declarations * row_bytes
        + sum(2 * len(os.fsencode(Path(*relative_path(name).parts))) for name in originals)
    )


def declaration_diff(expected, observed):
    """Preserve every absent, additional, malformed, changed, and reordered witness."""
    missing = {identity(row): row for row in expected}
    extra, different, malformed = [], [], []
    matched = 0
    if not isinstance(observed, list):
        return {
            "exact": False,
            "malformed": [observed],
            "missing": expected,
            "extra": [],
            "different": [],
            "order_mismatch": False,
            "matched": 0,
        }
    for position, row in enumerate(observed):
        if (
            not isinstance(row, list)
            or len(row) != 8
            or not isinstance(row[0], str)
            or not isinstance(row[1], str)
            or (row[2] is not None and type(row[2]) is not int)
            or any(type(value) is not int for value in row[3:])
        ):
            malformed.append({"position": position, "row": row})
            continue
        prior = missing.pop(identity(row), None)
        if prior is None:
            extra.append(row)
        elif not exact(prior, row):
            different.append({"expected": prior, "observed": row})
        else:
            matched += 1
    same = exact(expected, observed)
    return {
        "exact": same,
        "matched": matched,
        "missing": list(missing.values()),
        "extra": extra,
        "different": different,
        "malformed": malformed,
        "order_mismatch": not same and not (missing or extra or different or malformed),
    }


def records(lines):
    rows, errors = [], []
    for number, line in enumerate(lines, 1):
        if not line.endswith("\n"):
            errors.append({"line": number, "error": "unterminated record"})
        try:
            value = json.loads(line)
            if not isinstance(value, dict):
                raise ValueError("record is not an object")
            rows.append(value)
        except (ValueError, TypeError) as error:
            errors.append({"line": number, "error": str(error)})
    return rows, errors


def validate_capture(lines, receipt, originals, mode, limits):
    rows, errors = records(lines)
    header = rows[0] if rows and rows[0].get("record") == "header" else {}
    summary = rows[-1] if rows and rows[-1].get("record") == "summary" else {}
    for name, okay in {
        "header": bool(header)
        and header.get("schema") == "fdu.explicit-python-preparation-proof/1",
        "mode": header.get("mode") == mode,
        "source manifest": header.get("source_manifest_sha256")
        == receipt["source_manifest_sha256"],
        "limits": exact(header.get("limits"), limits),
        "snapshot": isinstance(header.get("snapshot"), str)
        and header["snapshot"].startswith("fdu-capture-"),
        "terminal summary": bool(summary),
    }.items():
        if not okay:
            errors.append({"error": f"invalid {name}"})
    pins = {row["path"]: row for row in receipt["files"]}
    seen, files = set(), []
    observed_order = []
    body = rows[1 if header else 0 : -1 if summary else None]
    for position, record in enumerate(body, 1):
        name = record.get("file")
        if (
            record.get("record") != "file"
            or not isinstance(name, str)
            or name not in pins
            or name in seen
        ):
            errors.append(
                {
                    "position": position,
                    "file": name,
                    "error": "unexpected, duplicate, or misplaced file record",
                }
            )
            continue
        seen.add(name)
        observed_order.append(name)
        pin = pins[name]
        source = originals[name]
        expected, oracle_error, count = native(source, name)
        detail = {
            "path": name,
            "sha256": pin["sha256"],
            "git_blob": pin["git_blob"],
            "bytes": len(source),
            "oracle_records": count,
            "oracle_error": oracle_error,
            "observed_status": record.get("status"),
            "errors": [],
        }
        wanted_key = "f:r0:u:" + os.fsencode(Path(*relative_path(name).parts)).hex()
        fingerprint = record.get("fingerprint")
        checks = {
            "status": record.get("status") == "prepared",
            "no refusal": "refusal" not in record,
            "no source text": "source" not in record,
            "snapshot": record.get("snapshot") == header.get("snapshot"),
            "revision": type(record.get("revision")) is int and record["revision"] >= 0,
            "entry": isinstance(record.get("entry"), str) and bool(record["entry"]),
            "root": record.get("root") == "r0" and record.get("report_position") == 0,
            "file key": record.get("file_key") == wanted_key,
            "producer": (
                record.get("producer"),
                record.get("version"),
                record.get("options"),
            )
            == (PRODUCER, 1, 0),
            "original bytes": record.get("source_matches_original") is True,
            "source SHA": record.get("source_sha256")
            == pin["sha256"]
            == hashlib.sha256(source).hexdigest(),
            "expected SHA": record.get("expected_source_sha256") == pin["sha256"],
            "source bytes": record.get("bytes") == pin["bytes"] == len(source),
            "fingerprint size": isinstance(fingerprint, dict)
            and fingerprint.get("size") == len(source),
        }
        detail["errors"].extend(key for key, okay in checks.items() if not okay)
        if record.get("refusal") is not None:
            detail["refusal"] = record["refusal"]
        detail["comparison"] = declaration_diff(expected or [], record.get("declarations"))
        detail["exact"] = (
            not detail["errors"] and oracle_error is None and detail["comparison"]["exact"]
        )
        files.append(detail)
    for name in sorted(pins.keys() - seen):
        errors.append({"file": name, "error": "missing file outcome"})
    wanted_order = sorted(
        pins,
        key=lambda name: tuple(os.fsencode(part) for part in relative_path(name).parts),
    )
    if observed_order != wanted_order:
        errors.append(
            {
                "error": "native component preorder differs",
                "expected": wanted_order,
                "observed": observed_order,
            }
        )
    count = sum(row["native_records"] for row in pins.values())
    expected_bytes = sum(map(len, originals.values()))
    charged = retained_declaration_charge(originals, count, summary.get("row_bytes"))
    summary_checks = {
        "snapshot": summary.get("snapshot") == header.get("snapshot"),
        "file accounting": (
            summary.get("files"),
            summary.get("prepared"),
            summary.get("inapplicable"),
            summary.get("refused"),
        )
        == (len(pins), len(pins), 0, 0),
        "declarations": summary.get("declarations") == count,
        "source reads": summary.get("bytes_read") == expected_bytes,
        "retained bytes": charged is not None
        and summary.get("retained_bytes") == charged
        and charged <= limits["retained_bytes"],
        "worker reuse": summary.get("worker_starts") == 1,
        "original equality": summary.get("all_source_bytes_match") is True,
        "metric report": summary.get("metric_report_preserved") is True,
        "metric readiness": header.get("metric_cache_ready") is (mode == "metric-ready")
        and summary.get("metric_cache_ready_before") is (mode == "metric-ready")
        and summary.get("metric_cache_ready_after") is (mode == "metric-ready"),
        "metadata store": summary.get("metadata_store_absent") is (mode == "metadata"),
        "identity": (
            summary.get("producer"),
            summary.get("version"),
            summary.get("options"),
        )
        == (PRODUCER, 1, 0),
        "limits": exact(summary.get("limits"), limits),
    }
    errors.extend({"error": f"summary {key}"} for key, okay in summary_checks.items() if not okay)
    return {
        "exact": not errors and len(files) == len(pins) and all(row["exact"] for row in files),
        "snapshot": header.get("snapshot"),
        "summary": summary,
        "errors": errors,
        "files": files,
        "empty_sources": sum(not source for source in originals.values()),
        "zero_declaration_files": sum(row["native_records"] == 0 for row in pins.values()),
    }


def validate_controls(lines):
    rows, errors = records(lines)
    header = bool(rows) and rows[0] == {
        "record": "header",
        "schema": "fdu.explicit-python-preparation-controls/1",
    }
    terminal = bool(rows) and rows[-1] == {"record": "summary", "cases": len(CONTROL_STATUS)}
    if not header:
        errors.append({"error": "invalid control header"})
    if not terminal:
        errors.append({"error": "invalid control summary"})
    outcomes, summaries, seen_files = {}, {}, set()
    case_files = {case: [] for case in CONTROL_STATUS}
    for row in rows[1 if header else 0 : -1 if terminal else None]:
        case = row.get("case")
        if not isinstance(case, str) or case not in CONTROL_STATUS:
            errors.append({"error": "unknown control", "row": row})
            continue
        if row.get("record") == "case-summary":
            if case in summaries:
                errors.append({"error": "duplicate control summary", "case": case})
            summaries[case] = row
        elif row.get("record") == "file":
            name = row.get("file")
            if not isinstance(name, str):
                errors.append({"error": "invalid control file", "row": row})
                continue
            key = (case, name)
            if key in seen_files:
                errors.append({"error": "duplicate control file", "case": case, "file": name})
            seen_files.add(key)
            case_files[case].append(row)
            if name == ("notes.txt" if case == "non-python" else "source.py"):
                outcomes[case] = row
        else:
            errors.append({"error": "unexpected control record", "row": row})
    for case, (status, refusal) in CONTROL_STATUS.items():
        end = summaries.get(case, {})
        primary = "notes.txt" if case == "non-python" else "source.py"
        wanted_files = [".gitignore", primary] if case == "unknown-population" else [primary]
        expected = (
            (1, 0, 0)
            if status == "prepared"
            else (0, 0, 1)
            if status == "inapplicable"
            else (0, 1, 0)
        )
        if case == "unknown-population":
            expected = (0, 1, 1)
        parser_required = case in {"empty", "syntax-refused", "retained-byte-limit"}
        expected_limits = limits_for({"files": 8, "declarations": 32768})
        if case == "source-byte-limit":
            expected_limits["source_bytes"] = len(CONTROL_SOURCES[case]) - 1
        if case == "retained-byte-limit":
            expected_limits["retained_bytes"] = 1
        stats = {
            "prepared": expected[0],
            "refused": expected[1],
            "inapplicable": expected[2],
            "files": len(wanted_files),
            "declarations": 0,
            "retained_bytes": 2 * len(os.fsencode(primary)) if case == "empty" else 0,
            "worker_starts": int(parser_required),
            "bytes_read": len(CONTROL_SOURCES[case]) if parser_required else 0,
        }
        checks = {
            "file population": [row["file"] for row in case_files[case]] == wanted_files,
            "admission limits": exact(end.get("limits"), expected_limits),
            "summary identity": exact(
                [end.get("producer"), end.get("version"), end.get("options")], [PRODUCER, 1, 0]
            ),
        }
        checks.update(
            {key: type(end.get(key)) is int and end[key] == value for key, value in stats.items()}
        )
        errors.extend({"case": case, "error": key} for key, okay in checks.items() if not okay)
        for row in case_files[case]:
            name = row["file"]
            if name not in wanted_files:
                continue
            ignored = name == ".gitignore"
            wanted_status, wanted_refusal = ("inapplicable", None) if ignored else (status, refusal)
            source = b"*.py\n" if ignored else CONTROL_SOURCES[case]
            expected_sha = None if ignored else hashlib.sha256(source).hexdigest()
            prepared = wanted_status == "prepared"
            fingerprint = row.get("fingerprint")
            checks = {
                "status": row.get("status") == wanted_status,
                "refusal": exact(row.get("refusal"), wanted_refusal)
                if wanted_status == "refused"
                else "refusal" not in row,
                "no declarations": row.get("declarations") == [],
                "no source text": "source" not in row,
                "source admission": row.get("source_matches_original") is prepared
                and row.get("source_sha256", False) == (expected_sha if prepared else None),
                "expected source": row.get("expected_source_sha256", False) == expected_sha,
                "source bytes": type(row.get("bytes")) is int and row["bytes"] == len(source),
                "fingerprint size": isinstance(fingerprint, dict)
                and type(fingerprint.get("size")) is int
                and fingerprint["size"] == len(source),
                "snapshot": isinstance(row.get("snapshot"), str)
                and row["snapshot"].startswith("fdu-capture-")
                and row["snapshot"] == end.get("snapshot"),
                "identity": exact(
                    [row.get("producer"), row.get("version"), row.get("options")], [PRODUCER, 1, 0]
                ),
                "revision": type(row.get("revision")) is int and row["revision"] >= 0,
                "entry": isinstance(row.get("entry"), str) and bool(row["entry"]),
                "root": row.get("root") == "r0"
                and type(row.get("report_position")) is int
                and row["report_position"] == 0,
                "file key": row.get("file_key") == "f:r0:u:" + os.fsencode(name).hex(),
            }
            errors.extend(
                {"case": case, "file": name, "error": key}
                for key, okay in checks.items()
                if not okay
            )
    return {
        "exact": not errors,
        "errors": errors,
        "outcomes": outcomes,
        "summaries": summaries,
    }


def run_request(reader, probe, root, output, pin, mode, limits, *, test=TEST):
    env = os.environ | {
        "FDU_VERIFIED_PYTHON_PROBE": str(probe),
        "FDU_EXPLICIT_PYTHON_ROOT": str(root),
        "FDU_EXPLICIT_PYTHON_OUTPUT": str(output),
        "FDU_EXPLICIT_PYTHON_PIN": str(pin),
        "FDU_EXPLICIT_PYTHON_MODE": mode,
        "FDU_EXPLICIT_PYTHON_BYTES": str(limits["retained_bytes"]),
        "FDU_EXPLICIT_PYTHON_FILES": str(limits["retained_files"]),
        "FDU_EXPLICIT_PYTHON_DECLARATIONS": str(limits["retained_declarations"]),
    }
    try:
        run = subprocess.run(
            [str(reader), "--ignored", "--exact", test, "--nocapture"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
            timeout=1800,
        )
        error = (
            None
            if run.returncode == 0
            and f"test {test} ... ok" in run.stdout
            and "1 passed" in run.stdout
            else "reader failed or did not execute the exact test"
        )
        return {
            "returncode": run.returncode,
            "stdout": run.stdout,
            "stderr": run.stderr,
            "error": error,
        }
    except subprocess.TimeoutExpired as error:

        def decode(value):
            return value.decode(errors="replace") if isinstance(value, bytes) else value or ""

        return {
            "returncode": None,
            "stdout": decode(error.stdout),
            "stderr": decode(error.stderr),
            "error": "reader deadline exceeded",
        }


def executable_artifact(rows, name, binary, manifest):
    artifacts = [
        row
        for row in rows
        if row.get("reason") == "compiler-artifact"
        and row.get("target", {}).get("name") == name
        and row.get("executable")
        and Path(row["executable"]).resolve() == binary.resolve()
        and Path(row.get("manifest_path", "")).resolve() == manifest.resolve()
    ]
    if len(artifacts) != 1:
        raise ValueError(f"build receipt must identify exactly this {name} executable and manifest")
    return artifacts[0]


def build_provenance(reader, reader_receipt, probe, native_receipt):
    def artifact(path, name, binary, manifest):
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        observed = executable_artifact(rows, name, binary, manifest)
        return {
            "executable_sha256": file_hash(binary),
            "cargo_messages_sha256": file_hash(path),
            "profile": observed["profile"],
            "features": observed["features"],
            "package_id": observed["package_id"],
        }

    def git(*args):
        return subprocess.check_output(["git", "-C", str(ROOT), *args], text=True).strip()

    native_root = ROOT / "explorations/code-structure/native-frontends"
    result = {
        "source_commit": git("rev-parse", "HEAD"),
        "source_tree": git("rev-parse", "HEAD^{tree}"),
        "source_clean": not git("status", "--porcelain", "--untracked-files=no"),
        "cargo_lock_sha256": file_hash(ROOT / "Cargo.lock"),
        "native_manifest_sha256": file_hash(native_root / "Cargo.toml"),
        "native_lock_sha256": file_hash(native_root / "Cargo.lock"),
        "reader": artifact(reader_receipt, "fdu_core", reader, ROOT / "crates/fdu-core/Cargo.toml"),
        "probe": artifact(native_receipt, "python-probe", probe, native_root / "Cargo.toml"),
        "rustc": subprocess.check_output(["rustc", "-Vv"], text=True).strip(),
    }
    if (
        result["reader"]["profile"].get("test") is not True
        or result["probe"]["profile"].get("test") is not False
    ):
        raise ValueError("expected a reader test executable and a native parser binary")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in (
        "cohort",
        "repo",
        "qualification",
        "reader",
        "probe",
        "scratch",
        "output",
        "raw-dir",
        "reader-build",
        "native-build",
    ):
        parser.add_argument(
            "--" + name,
            required=True,
            **({"choices": COHORTS} if name == "cohort" else {"type": Path}),
        )
    args = parser.parse_args()
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("requires CPython 3.12.13 with assertions enabled")
    for binary in (args.reader, args.probe):
        if not binary.is_absolute() or not binary.is_file() or not os.access(binary, os.X_OK):
            parser.error("reader and probe must be explicit absolute executable paths")
    if args.output.exists() or args.raw_dir.exists():
        parser.error("receipt and raw directory must be fresh; prior evidence is never overwritten")
    qualification = args.qualification.read_bytes()
    receipt = json.loads(qualification)
    cohort = COHORTS[args.cohort]
    check_receipt(receipt, cohort)
    provenance = build_provenance(args.reader, args.reader_build, args.probe, args.native_build)
    if receipt.get("candidate_executable_sha256") != provenance["probe"]["executable_sha256"]:
        raise ValueError("selected probe differs from the source qualification executable")
    args.raw_dir.mkdir(parents=True)
    limits = limits_for(cohort)
    pin = receipt | {
        "controls": {
            name: {"sha256": hashlib.sha256(source).hexdigest()}
            for name, source in CONTROL_SOURCES.items()
        }
    }
    pin_path = args.raw_dir / "input-pin.json"
    write_text_atomic(pin_path, json.dumps(pin, indent=2) + "\n", encoding="utf-8")
    result = {
        "schema": 1,
        "scope": "explicit-production-python-provider-whole-project",
        "cohort": args.cohort,
        "source_commit": cohort["commit"],
        "source_manifest_sha256": cohort["inventory"],
        "qualification_sha256": hashlib.sha256(qualification).hexdigest(),
        "input_pin_sha256": file_hash(pin_path),
        "oracle": {"name": "CPython AST and tokenize", "version": "3.12.13"},
        "build": provenance,
        "modes": {},
    }
    with tempfile.TemporaryDirectory(prefix="explicit-python-", dir=args.scratch) as temporary:
        root = Path(temporary) / "originals"
        stage_originals(args.repo, cohort, receipt, root)
        originals = {
            row["path"]: root.joinpath(*relative_path(row["path"]).parts).read_bytes()
            for row in receipt["files"]
        }
        for mode in ("metadata", "metric-ready", "controls"):
            raw = args.raw_dir / f"{mode}.jsonl"
            run = run_request(args.reader, args.probe, root, raw, pin_path, mode, limits)
            for stream in ("stdout", "stderr"):
                write_text_atomic(
                    args.raw_dir / f"{mode}.{stream}.txt", run[stream], encoding="utf-8"
                )
            if raw.is_file():
                with raw.open(encoding="utf-8", newline="") as stream:
                    checked = (
                        validate_controls(stream)
                        if mode == "controls"
                        else validate_capture(stream, receipt, originals, mode, limits)
                    )
                checked["raw_sha256"] = file_hash(raw)
            else:
                checked = {
                    "exact": False,
                    "errors": [{"error": "reader did not preserve a raw report"}],
                }
            for name, original in originals.items():
                if root.joinpath(*relative_path(name).parts).read_bytes() != original:
                    checked["errors"].append(
                        {"file": name, "error": "staged original changed during replay"}
                    )
                    checked["exact"] = False
            checked["run"] = {
                key: value for key, value in run.items() if key not in {"stdout", "stderr"}
            }
            checked["exact"] &= run["error"] is None
            result["modes"][mode] = checked
    result["exact"] = provenance["source_clean"] and all(
        mode["exact"] for mode in result["modes"].values()
    )
    first, second = (
        result["modes"]["metadata"].get("snapshot"),
        result["modes"]["metric-ready"].get("snapshot"),
    )
    result["independent_snapshots"] = bool(first and second and first != second)
    result["exact"] &= result["independent_snapshots"]
    write_text_atomic(args.output, json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(
        json.dumps(
            {
                "cohort": args.cohort,
                "exact": result["exact"],
                "modes": {name: value["exact"] for name, value in result["modes"].items()},
            },
            sort_keys=True,
        )
    )
    return 0 if result["exact"] else 1


if __name__ == "__main__":
    sys.exit(main())
