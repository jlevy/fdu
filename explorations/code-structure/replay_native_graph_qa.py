"""Stream independently qualified written entities and imports into a diagnostic graph."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from graph_verify import COVERAGE_OUTCOMES, SCHEMA, GraphVerifier
from replay_python_graph_qa import ROOT, entity_key, path_key

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import open_atomic


def checked_source(archive, row, path_field):
    name = row[path_field]
    path = PurePosixPath(name)
    if not path.parts or path.is_absolute() or path.as_posix() != name or ".." in path.parts:
        raise ValueError(f"invalid source name: {name!r}")
    source = archive.joinpath(*path.parts).read_bytes()
    if (len(source), hashlib.sha256(source).hexdigest()) != (row["bytes"], row["sha256"]):
        raise ValueError(f"source bytes differ from qualification: {name}")
    return name, source


def invoke(probe, arguments, raw):
    completed = subprocess.run(
        [probe, *arguments], input=raw, capture_output=True, check=True, timeout=30
    )
    return json.loads(completed.stdout)


def node(file, producer, kind, name, begin, end, owner, **fields):
    return {
        "key": entity_key(file, begin),
        "kind": "entity",
        "entity_kind": kind,
        "name": name,
        "name_span": [begin, end],
        "file": file,
        "producer": producer,
        "parent": entity_key(file, owner) if owner is not None else file,
        **fields,
    }


def python_facts(probe, raw, file, producer):
    declarations = invoke(probe, ["--stdin"], raw)
    declaration_names = {row[3]: row[5] for row in declarations}
    nodes = [
        node(
            file,
            producer,
            kind,
            name,
            name_start,
            name_end,
            declaration_names[parent] if parent is not None else None,
            span=[start, finish],
            header_end=header,
        )
        for kind, name, parent, start, finish, name_start, name_end, header in declarations
    ]
    imports = invoke(probe, ["--imports", "--stdin"], raw)
    return nodes, [(begin, end) for _, _, _, _, begin, end, _ in imports]


def javascript_facts(probe, raw, name, file, producer):
    entities = invoke(probe, ["--entities", "--stdin", name], raw)["entities"]
    imports = invoke(probe, ["--stdin", name], raw)["imports"]
    return [
        node(file, producer, row["kind"], row["name"], row["start"], row["end"], row["owner"])
        for row in entities
    ], [(row["start"], row["end"]) for row in imports]


def expected_rows(receipt, probe_sha256, import_receipt):
    if "cases" in receipt:
        rows = receipt["cases"]
        if (
            receipt["candidate"]["executableSha256"] != probe_sha256
            or receipt["authoredEntityComparison"]["summary"]["exactCompleteFiles"] != len(rows)
            or receipt["writtenImportComparison"]["summary"]["exactCompleteFiles"] != len(rows)
        ):
            raise ValueError("JavaScript replay requires exact entity and import qualification")
        result = []
        for row in rows:
            facets = (row["authoredEntities"], row["imports"])
            if not row["complete"] or any(
                facet["nativeFacts"] != facet["matched"]
                or any(
                    facet[field]
                    for field in ("missing", "extra", "metadataDisagreements", "orderMismatch")
                )
                for facet in facets
            ):
                raise ValueError(f"file is not exactly qualified: {row['source']}")
            result.append((row, *(facet["nativeFacts"] for facet in facets)))
        return result
    if import_receipt is None:
        raise ValueError("Python replay requires its separate written-import qualification")
    rows = receipt["files"]
    if (
        receipt["projection"] != "python-source-declarations-v1"
        or import_receipt["projection"] != "python-source-imports-v1"
        or receipt["source_manifest_sha256"] != import_receipt["source_manifest_sha256"]
        or any(
            report["candidate_executable_sha256"] != probe_sha256
            for report in (receipt, import_receipt)
        )
    ):
        raise ValueError("both Python receipts must identify the same sources and probe")
    result = []
    for row, imports in zip(rows, import_receipt["files"], strict=True):
        if (row["path"], row["sha256"], row["status"]) != (
            imports["path"],
            imports["sha256"],
            "exact",
        ) or imports["status"] != "exact":
            raise ValueError(f"Python file is not exactly qualified: {row['path']}")
        result.append((row, row["native_records"], imports["native_records"]))
    return result


def write_graph(output, probe, archive, raw_receipt, raw_import_receipt):
    receipt = json.loads(raw_receipt)
    import_receipt = json.loads(raw_import_receipt) if raw_import_receipt is not None else None
    javascript = "cases" in receipt
    language = receipt["language"] if javascript else "python"
    producer = f"diagnostic.native-{language}"
    digest = hashlib.sha256(probe.read_bytes()).hexdigest()
    roots = [{"key": ROOT, "label": language}]
    rows = expected_rows(receipt, digest, import_receipt)
    if not rows:
        raise ValueError("graph replay needs a nonempty qualified inventory")
    declaration_digest = hashlib.sha256(raw_receipt).hexdigest()
    qualification = {"entities_and_imports" if javascript else "entities": declaration_digest}
    if raw_import_receipt is not None:
        qualification["imports"] = hashlib.sha256(raw_import_receipt).hexdigest()
    inventory = {
        "roots": roots,
        "revision": hashlib.sha256(json.dumps(qualification, sort_keys=True).encode()).hexdigest(),
        "scope": {
            "mode": "diagnostic-native-authored",
            "qualification_sha256": qualification,
            "unmeasured": ["production_capture", "resolution", "class_members"],
        },
        "producers": [{"id": producer, "version": 1}],
    }
    verifier = GraphVerifier(SCHEMA, inventory)

    def write_json(file, record):
        file.write(json.dumps(record, ensure_ascii=True, separators=(",", ":")) + "\n")

    dirs = set()
    files = set()
    node_count = 0
    edge_count = 0
    with (
        open_atomic(output, "x", encoding="utf-8", newline="\n") as stream,
        tempfile.TemporaryFile(mode="w+t", encoding="utf-8", newline="\n") as edge_stream,
    ):
        write_json(
            stream,
            {"record": "header", "schema": SCHEMA, "inventory": inventory},
        )

        def write_node(record):
            nonlocal node_count
            verifier.add_node(record)
            write_json(stream, {"record": "node", "node": record})
            node_count += 1

        for row, expected_entities, expected_imports in rows:
            name, raw = checked_source(archive, row, "source" if javascript else "path")
            if name in files:
                raise ValueError(f"duplicate qualified source: {name}")
            files.add(name)
            parts = name.split("/")
            parent = None
            for depth in range(len(parts)):
                directory = "/".join(parts[:depth])
                key = path_key("d", directory)
                if key not in dirs:
                    write_node(
                        {
                            "kind": "dir",
                            "key": key,
                            "path": directory,
                            "root": ROOT,
                            "parent": parent,
                        }
                    )
                    dirs.add(key)
                parent = key
            file = path_key("f", name)
            write_node(
                {
                    "kind": "file",
                    "key": file,
                    "path": name,
                    "root": ROOT,
                    "parent": parent,
                    "source_sha256": row["sha256"],
                    "coverage": [{"producer": producer, "outcome": "complete"}],
                }
            )
            nodes, imports = (
                javascript_facts(probe, raw, name, file, producer)
                if javascript
                else python_facts(probe, raw, file, producer)
            )
            if (len(nodes), len(imports)) != (expected_entities, expected_imports):
                raise ValueError(f"projected graph denominator differs: {name}")
            for record in nodes:
                write_node(record)
            for begin, end in imports:
                if not 0 <= begin < end <= len(raw):
                    raise ValueError(f"invalid import source range: {name}:{begin}")
                write_json(
                    edge_stream,
                    {
                        "record": "edge",
                        "edge": {
                            "from": file,
                            "kind": "imports",
                            "text": raw[begin:end].decode("utf-8"),
                            "span": [begin, end],
                            "resolution": "unresolved",
                            "producer": producer,
                        },
                    },
                )
                edge_count += 1
        edge_stream.seek(0)
        verifier.check_nodes()
        for line in edge_stream:
            verifier.add_edge(json.loads(line)["edge"])
            stream.write(line)
        summary = {
            "complete": True,
            "nodes": node_count,
            "edges": edge_count,
            "coverage": {f"{outcome}_files": 0 for outcome in COVERAGE_OUTCOMES},
        }
        verifier.check_summary(summary)
        write_json(stream, {"record": "summary", "summary": summary})
    return {"files": len(files), "nodes": node_count, "written_import_edges": edge_count}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--qualification", type=Path, required=True)
    parser.add_argument("--imports", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    imports = args.imports.read_bytes() if args.imports is not None else None
    result = write_graph(
        args.output,
        args.probe.resolve(strict=True),
        args.source,
        args.qualification.read_bytes(),
        imports,
    )
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
