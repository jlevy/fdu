"""Validate an FDU source capture against a pinned corpus before replaying facts."""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_bytes_atomic, write_text_atomic


def source_inventory(receipt):
    rows = receipt.get("cases")
    if rows is None:
        rows = receipt["files"]
        path_field = "path"
    else:
        path_field = "source"
    result = {row[path_field]: (row["bytes"], row["sha256"]) for row in rows}
    if not result or len(result) != len(rows):
        raise ValueError("expected a nonempty pinned inventory with unique file names")
    return result


def relative_path(name):
    path = PurePosixPath(name)
    if not path.parts or path.is_absolute() or path.as_posix() != name or ".." in path.parts:
        raise ValueError(f"invalid root-relative path: {name!r}")
    return path


def stage(capture, receipt, destination):
    inventory = source_inventory(receipt)
    totals = {"record": "summary", "files": 0, "bytes": 0}
    pending = inventory.copy()
    summary = None
    destination.mkdir(parents=True, exist_ok=False)
    for line in capture:
        if not line.endswith("\n"):
            raise ValueError("capture contains an incomplete JSON Lines record")
        record = json.loads(line)
        if summary is not None:
            raise ValueError("capture records followed the terminal summary")
        if record["record"] == "summary":
            summary = record
            continue
        if record["record"] != "source" or record["status"] != "committed":
            raise ValueError("expected revision-checked source records")
        name = record["file"]
        path = relative_path(name)
        source = record["source"].encode("utf-8")
        expected = pending.pop(name, None)
        actual = (len(source), hashlib.sha256(source).hexdigest())
        if expected != actual or record["bytes"] != len(source):
            raise ValueError(f"unexpected, duplicate, or different captured source: {name}")
        target = destination.joinpath(*path.parts)
        target.parent.mkdir(parents=True, exist_ok=True)
        write_bytes_atomic(target, source)
        totals["files"] += 1
        totals["bytes"] += len(source)
    if pending or summary != totals:
        raise ValueError("incomplete verified-source capture or mismatched terminal summary")
    return totals


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, required=True)
    parser.add_argument("--qualification", type=Path, required=True)
    parser.add_argument("--reader", type=Path, required=True)
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--output-dir", type=Path, required=True)
    args = parser.parse_args()
    qualification = args.qualification.read_bytes()
    receipt = json.loads(qualification)
    capture_hash = hashlib.sha256()

    def capture_lines(capture):
        for line in capture:
            capture_hash.update(line.encode("utf-8"))
            yield line

    with args.capture.open(encoding="utf-8", newline="") as capture:
        summary = stage(capture_lines(capture), receipt, args.output_dir)
    with args.reader.open("rb") as reader:
        reader_sha256 = hashlib.file_digest(reader, "sha256").hexdigest()
    report = {
        "schema": 1,
        "candidate_input": "verified-fdu-source",
        "reader_executable_sha256": reader_sha256,
        "capture_sha256": capture_hash.hexdigest(),
        "qualification_sha256": hashlib.sha256(qualification).hexdigest(),
        "source_inventory_sha256": receipt["sourceManifestSha256"]
        if "cases" in receipt
        else receipt["source_manifest_sha256"],
        "files": summary["files"],
        "bytes": summary["bytes"],
    }
    write_text_atomic(args.report, json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
