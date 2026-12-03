"""Check handwritten candidate snapshots without running a structure scanner."""

from __future__ import annotations

import argparse
import ast
import io
import json
import re
import subprocess
import sys
import tokenize
from copy import deepcopy
from pathlib import Path

KINDS = {
    "namespace",
    "class",
    "interface",
    "trait",
    "struct",
    "enum",
    "union",
    "type_alias",
    "impl",
    "function",
    "method",
    "constructor",
    "field",
    "variant",
    "constant",
    "variable",
    "theorem",
    "axiom",
    "macro",
}
CASES = {
    "Lean.lean": "lean",
    "LeanHazards.lean": "lean",
    "javascript.js": "javascript",
    "python.py": "python",
    "python-hazards.py": "python",
    "rust.rs": "rust",
    "rust-hazards.rs": "rust",
    "typescript.ts": "typescript",
    "typescript-hazards.tsx": "typescript",
}
LEXICAL_CONTEXTS = {"comment", "string", "regex", "template_text", "jsx_text", "jsx_attribute"}


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def token_offset(source: bytes, position: list[int], text: str) -> int:
    line, column = position
    lines = source.splitlines(keepends=True)
    require(1 <= line <= len(lines) and column >= 0, f"Invalid position: {position}")
    encoded = text.encode("utf-8")
    require(bool(encoded), "Empty token")
    require(
        column + len(encoded) <= len(lines[line - 1].rstrip(b"\n")),
        f"Token crosses a line: {text!r} at {position}",
    )
    offset = sum(map(len, lines[: line - 1])) + column
    require(source[offset : offset + len(encoded)] == encoded, f"Token mismatch: {text!r} at {position}")
    return offset


def verify_case(case: dict, source: bytes) -> int:
    source.decode("utf-8")
    require(b"\r" not in source, "Fixture source must use raw UTF-8 with LF newlines")
    require(case["status"] == "pending_production_scanner", "Candidate status changed")
    require(case["evidence_source"] == "handwritten_from_scanner_plan", "Unexpected evidence source")
    require(CASES.get(case["source"]) == case["language"], "Unexpected source/language pair")
    entities = case["entities"]
    require(bool(entities) and bool(case["exclusions"]), "Empty fixture expectations")
    by_id = {entity["id"]: entity for entity in entities}
    require(len(by_id) == len(entities), "Duplicate entity ID")
    require(any(entity["parent"] is not None for entity in entities), "Missing containment case")
    seen = set()
    for entity in entities:
        require(entity["kind"] in KINDS, f"Unknown kind: {entity['kind']}")
        start, end = entity["span"]
        require(0 <= start < end <= len(source), f"Invalid span: {entity['id']}")
        source[:start].decode("utf-8")
        source[start:end].decode("utf-8")
        require(not source[start:end].startswith((b" ", b"\n", b"\t")), "Leading span whitespace")
        require(not source[start:end].endswith((b" ", b"\n", b"\t")), "Trailing span whitespace")
        lines = [source[:start].count(b"\n") + 1, source[: end - 1].count(b"\n") + 1]
        require(entity["lines"] == lines, f"Line/span mismatch: {entity['id']}")
        name_start = token_offset(source, entity["name_at"], entity["name"])
        require(
            start <= name_start < name_start + len(entity["name"].encode("utf-8")) <= end,
            f"Name outside declaration: {entity['id']}",
        )
        if entity["parent"] is not None:
            require(entity["parent"] in by_id, f"Unknown parent: {entity['parent']}")
            require(entity["parent"] in seen, "Parent must precede child")
            parent_span = by_id[entity["parent"]]["span"]
            require(
                parent_span[0] <= start and end <= parent_span[1] and parent_span != entity["span"],
                f"Parent must strictly contain child: {entity['id']}",
            )
        seen.add(entity["id"])
    entity_positions = {tuple(entity["name_at"]) for entity in entities}
    excluded_positions = {}
    for excluded in case["exclusions"]:
        offset = token_offset(source, excluded["at"], excluded["text"])
        require(bool(excluded["reason"]), "Exclusion needs a reason")
        require(offset not in excluded_positions, "Duplicate exclusion position")
        excluded_positions[offset] = excluded
        if "lexical_context" in excluded:
            require(excluded["lexical_context"] in LEXICAL_CONTEXTS, "Unknown lexical context")
        require(tuple(excluded["at"]) not in entity_positions, "Excluded token also names an entity")
    for fake in re.finditer(rb"\bFake[A-Za-z]+\b", source):
        require(fake.start() in excluded_positions, f"Missing fake-declaration exclusion: {fake.group()!r}")
        require(
            "lexical_context" in excluded_positions[fake.start()],
            f"Missing fake-declaration lexical context: {fake.group()!r}",
        )
    return len(entities)


def negative_probes(case: dict, source: bytes) -> None:
    failures = (
        "missing parent",
        "wrong name column",
        "duplicate ID",
        "parent after child",
        "trailing span whitespace",
        "duplicate exclusion",
    )
    for failure in failures:
        broken = deepcopy(case)
        if failure == "missing parent":
            broken["entities"][-1]["parent"] = "absent"
        elif failure == "wrong name column":
            broken["entities"][0]["name_at"][1] += 1
        elif failure == "duplicate ID":
            broken["entities"][1]["id"] = broken["entities"][0]["id"]
        elif failure == "parent after child":
            broken["entities"].reverse()
        elif failure == "trailing span whitespace":
            broken["entities"][0]["span"][1] += 1
        else:
            broken["exclusions"].append(broken["exclusions"][0])
        try:
            verify_case(broken, source)
        except ValueError:
            continue
        raise ValueError(f"Negative probe was accepted: {failure}")
    print(f"{len(failures)} consistency negative probes rejected: {', '.join(failures)}.")


def verify_python(case: dict, source: bytes) -> None:
    tree = ast.parse(source, filename=case["source"])
    lines = source.splitlines(keepends=True)

    def offset(line: int, column: int) -> int:
        return sum(map(len, lines[: line - 1])) + column

    def span(node: ast.AST) -> list[int]:
        return [offset(node.lineno, node.col_offset), offset(node.end_lineno, node.end_col_offset)]

    rows = []
    assigned = set()
    masks = []

    def walk(node: ast.AST, parent: dict | None = None) -> None:
        entity = None
        if isinstance(node, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            name = node.name
            kind = "class" if isinstance(node, ast.ClassDef) else "function"
            if kind == "function" and parent is not None and parent["kind"] == "class":
                kind = "constructor" if name == "__init__" else "method"
            column = lines[node.lineno - 1].index(name.encode("utf-8"), node.col_offset)
            entity = dict(kind=kind, name=name, name_at=[node.lineno, column])
        elif isinstance(node, (ast.Assign, ast.AnnAssign)) and (
            parent is None or parent["kind"] == "class"
        ):
            targets = node.targets if isinstance(node, ast.Assign) else [node.target]
            for target in targets:
                if not isinstance(target, ast.Name):
                    continue
                identity = (None if parent is None else tuple(parent["name_at"]), target.id)
                if identity in assigned:
                    continue
                assigned.add(identity)
                entity = dict(
                    kind="variable" if parent is None else "field",
                    name=target.id,
                    name_at=[target.lineno, target.col_offset],
                )
        if entity is not None:
            entity["span"] = span(node)
            entity["parent"] = None if parent is None else parent["name_at"]
            rows.append(entity)
            parent = entity
        if isinstance(node, ast.Constant) and isinstance(node.value, str):
            masks.append(("string", *span(node)))
        for child in ast.iter_child_nodes(node):
            walk(child, parent)

    walk(tree)
    by_id = {entity["id"]: entity for entity in case["entities"]}
    wanted = [
        dict(
            kind=entity["kind"],
            name=entity["name"],
            name_at=entity["name_at"],
            span=entity["span"],
            parent=None if entity["parent"] is None else by_id[entity["parent"]]["name_at"],
        )
        for entity in case["entities"]
    ]
    require(rows == wanted, f"Python AST entity kinds, spans or parents disagree: {case['source']}")
    text = source.decode("utf-8")
    for token in tokenize.generate_tokens(io.StringIO(text).readline):
        if token.type == tokenize.COMMENT:
            line, column = token.start
            start = offset(line, len(text.splitlines()[line - 1][:column].encode("utf-8")))
            masks.append(("comment", start, start + len(token.string.encode("utf-8"))))
    for excluded in case["exclusions"]:
        if "lexical_context" not in excluded:
            continue
        start = token_offset(source, excluded["at"], excluded["text"])
        require(
            any(
                context == excluded["lexical_context"]
                and begin <= start < start + len(excluded["text"].encode("utf-8")) <= end
                for context, begin, end in masks
            ),
            f"Python lexical context disagrees: {excluded['text']}",
        )


def python_negative_probes(case: dict, source: bytes) -> None:
    for failure in ("fake entity", "wrong lexical context"):
        broken = deepcopy(case)
        if failure == "fake entity":
            broken["entities"][0]["name"] = "FakePythonString"
        else:
            broken["exclusions"][0]["lexical_context"] = "string"
        try:
            verify_python(broken, source)
        except ValueError:
            continue
        raise ValueError(f"Python negative probe was accepted: {failure}")
    print("2 Python AST negative probes rejected: fake entity, wrong lexical context.")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--oxc-package", type=Path, help="Existing oxc-parser@0.95.0 package directory")
    parser.add_argument(
        "--self-test", action="store_true", help="Also reject damaged snapshots in memory"
    )
    args = parser.parse_args()
    require(sys.version_info >= (3, 12), "Python 3.12 or newer is required for the PEP 701 fixture")
    directory = Path(__file__).resolve().parent
    cases = []
    for path in sorted(directory.glob("*.expected.json")):
        case = json.loads(path.read_text(encoding="utf-8"))
        require(Path(case["source"]).name == case["source"], "Source must be in the fixture directory")
        source = (directory / case["source"]).read_bytes()
        count = verify_case(case, source)
        if case["language"] == "python":
            verify_python(case, source)
            if args.self_test and case["source"] == "python.py":
                negative_probes(case, source)
            elif args.self_test:
                python_negative_probes(case, source)
        cases.append(case)
        print(f"{case['source']}: {count} candidate entities, coordinates and parent references agree.")
    require(
        len(cases) == len(CASES) and {case["source"] for case in cases} == CASES.keys(),
        "Expected the complete nine-case selection",
    )
    if args.oxc_package is not None:
        subprocess.run(
            [
                "node",
                str(directory / "verify_oxc.cjs"),
                str(args.oxc_package.resolve()),
                str(directory),
                str(args.self_test).lower(),
            ],
            check=True,
        )
    print(f"Checked {len(cases)} candidate snapshots; production scanner comparison remains pending.")


if __name__ == "__main__":
    main()
