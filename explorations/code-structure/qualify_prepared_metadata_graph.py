"""Qualify the prepared metadata graph bytes emitted by the public Rust writer."""

from __future__ import annotations

import argparse
import io
import json
import sys
from datetime import datetime
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from graph_verify import verify_document, verify_json_lines
from qualify_captured_python_graph_revisions import native_records, validate_export_shapes
from qualify_captured_python_module_inventory import (
    canonical,
    digest,
    strict_json,
    write_text_atomic,
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def against_capture(document):
    # The capture freezes filesystem facts and observation provenance. The time a
    # caller generated an encoding is the only per-read field in this fixture.
    for root in document["inventory"]["roots"]:
        datetime.fromisoformat(root["provenance"].pop("generated_at"))
    return canonical(document)


def graph_key(root, path, kind):
    return f"{kind}:{root}:u:{path.encode('utf-8').hex()}"


def follow_report_files(document, report):
    roots = document["inventory"]["roots"]
    positions = {root["report_position"]: root for root in roots}
    require(set(positions) == set(range(len(roots))), "report root positions differ")
    report_roots = report.get("roots") or [{"path": report["root"]}]
    require(len(report_roots) == len(roots), "report root count differs")
    for index, original in enumerate(report_roots):
        require(original["path"] == positions[index]["path"], "canonical root path differs")
    expected = {}
    for row in report["reports"][0]["files"]:
        require(row["kind"] == "file", "report does not contain regular files only")
        root = positions[row.get("root", 0)]["key"]
        key = graph_key(root, row["path"], "f")
        require(key not in expected, "report contains a repeated file key")
        expected[key] = row["bytes"]
    observed = {
        node["key"]: node["attrs"]["size"] for node in document["nodes"] if node["kind"] == "file"
    }
    require(expected == observed, "graph files or retained sizes differ from report")
    return len(expected)


def qualify(phase, document_raw, lines, report_raw):
    document = strict_json(document_raw)
    complete = phase == "complete"
    require(verify_document(document) is complete, "unexpected graph document completeness")
    require(
        verify_json_lines(io.StringIO(lines.decode("utf-8"))) is complete,
        "unexpected graph stream completeness",
    )
    rows = native_records(lines)
    inventory = document["inventory"]
    roots = inventory["roots"]
    require(inventory["snapshot"] == inventory["revision"], "capture identity differs")
    require(
        inventory["scope"]["selection"] == "all-retained"
        and inventory["scope"]["analyze"] == []
        and inventory["producers"] == []
        and document["edges"] == [],
        "metadata export reports language work or an unexpected selection",
    )
    require(
        all(
            root["status"]
            == {
                "complete": True,
                "coverage": {"kind": "complete"},
                "errors": [],
                "errors_omitted": 0,
            }
            and root["provenance"]["source"] == "cold_scan"
            for root in roots
        ),
        "unexpected metadata capture status or provenance",
    )
    for root in roots:
        rules = root["ignore_rules"]
        refusals = (
            [] if complete else [{"root": root["key"], "path": ".gitignore", "reason": "budget"}]
        )
        require(
            rules is not None
            and rules["applied"] == rules["rules"] == 0
            and rules["refused"] == len(refusals)
            and rules["refusals"] == refusals
            and (complete or rules["limits"]["budget"] == 0),
            "root control evidence differs from the fixture's completeness",
        )
    coverage = document["summary"]["coverage"]
    require(
        coverage["inventory_complete"] is True
        and coverage["controls_complete"] is complete
        and coverage["unseen_files"] == coverage["unread_files"] == 0
        and coverage["units"] == coverage["links"] == [],
        "metadata and control evidence are not distinguished",
    )
    by_root = {root["key"]: PurePosixPath(root["path"]).name for root in roots}
    paths = {(by_root[node["root"]], node["kind"], node["path"]) for node in document["nodes"]}
    for node in document["nodes"]:
        root, path = node["root"], node["path"]
        kind = "d" if node["kind"] == "dir" else "f"
        require(node["key"] == graph_key(root, path, kind), "entry key differs from its path")
        parent = None if not path else graph_key(root, path.rpartition("/")[0], "d")
        require(node["parent"] == parent, "entry parent differs from its path")
    sizes = {
        (by_root[node["root"]], node["path"]): node["attrs"]["size"]
        for node in document["nodes"]
        if node["kind"] == "file"
    }
    if complete:
        require(
            sizes
            == {
                ("alpha", "docs/readme.txt"): 5,
                ("alpha", "same.txt"): 5,
                ("beta", "extra.txt"): 5,
                ("beta", "same.txt"): 4,
            },
            "metadata sizes differ from the original fixture",
        )
        require(
            [(by_root[root["key"]], root["report_position"]) for root in roots]
            == [("alpha", 1), ("beta", 0)],
            "canonical root order differs from report positions",
        )
        require(
            paths
            == {
                ("alpha", "dir", ""),
                ("alpha", "dir", "docs"),
                ("alpha", "file", "docs/readme.txt"),
                ("alpha", "file", "same.txt"),
                ("beta", "dir", ""),
                ("beta", "file", "extra.txt"),
                ("beta", "file", "same.txt"),
            },
            "unexpected files or directories in the full inventory",
        )
    else:
        require(
            [(root["key"], by_root[root["key"]], root["report_position"]) for root in roots]
            == [("r0", "partial", 0)],
            "refused-control fixture root differs",
        )
        require(
            sizes == {("partial", ".gitignore"): 9, ("partial", "source.txt"): 4},
            "refused-control sizes differ from the original fixture",
        )
        require(
            paths
            == {
                ("partial", "dir", ""),
                ("partial", "file", ".gitignore"),
                ("partial", "file", "source.txt"),
            },
            "unexpected files or directories in the refused-control inventory",
        )

    count = follow_report_files(document, strict_json(report_raw))
    from_lines = {
        "schema": rows[0]["schema"],
        "inventory": rows[0]["inventory"],
        "nodes": [row["node"] for row in rows if row["record"] == "node"],
        "edges": [row["edge"] for row in rows if row["record"] == "edge"],
        "summary": rows[-1]["summary"],
    }
    require(
        against_capture(document) == against_capture(from_lines),
        "document differs from the ordered graph stream",
    )
    return {
        "complete": complete,
        "files": count,
        "nodes": len(document["nodes"]),
        "document_sha256": digest(document_raw),
        "jsonl_sha256": digest(lines),
        "report_sha256": digest(report_raw),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exports", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    phases = ("complete", "refused-controls")
    exports = {
        phase: tuple(
            (args.exports / phase / name).read_bytes() for name in ("graph.json", "graph.jsonl")
        )
        for phase in phases
    }
    validate_export_shapes(exports)
    result = {
        "schema": 1,
        "phases": {
            phase: qualify(
                phase, *exports[phase], (args.exports / phase / "report.json").read_bytes()
            )
            for phase in phases
        },
    }
    write_text_atomic(args.output, json.dumps(result, indent=2) + "\n")
    print(canonical(result))


if __name__ == "__main__":
    main()
