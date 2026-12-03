"""Check handwritten candidate snapshots without running a structure scanner."""

import argparse
import ast
import json
import subprocess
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
LANGUAGES = {"python", "typescript", "rust", "lean"}

# This is an optional, explicitly selected evidence tier. No parser is installed here.
OXC_CHECK = r"""
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { resolve } = require("node:path");
const { pathToFileURL } = require("node:url");
(async () => {
  const [directory, sourcePath, expectedPath] = process.argv.slice(1);
  const manifest = JSON.parse(readFileSync(resolve(directory, "package.json"), "utf8"));
  assert.equal(manifest.name, "oxc-parser");
  assert.equal(manifest.version, "0.95.0");
  const { parseSync } = await import(pathToFileURL(resolve(directory, manifest.main)).href);
  const source = readFileSync(sourcePath, "utf8");
  const { errors, program } = parseSync(sourcePath, source);
  assert.deepEqual(errors, []);
  const declarations = program.body.map((node) => node.declaration);
  assert.deepEqual(declarations.slice(0, 3).map((node) => node.type),
    ["TSDeclareFunction", "TSDeclareFunction", "FunctionDeclaration"]);
  const expected = JSON.parse(readFileSync(expectedPath, "utf8"));
  const [outer, inner, arrow, count] = expected.entities;
  assert.equal(outer.overloads, 2);
  assert.ok(declarations.slice(0, 3).every((node) => node.id.name === outer.name));
  const identifier = declarations[0].id;
  const [line, column] = outer.name_at;
  const prefix = source.split("\n").slice(0, line - 1).join("\n");
  const byteStart = Buffer.byteLength(prefix) + (line > 1 ? 1 : 0) + column;
  assert.equal(Buffer.byteLength(source.slice(0, identifier.start)), byteStart);
  assert.equal(Buffer.byteLength(source.slice(identifier.start, identifier.end)), 8);
  assert.equal(identifier.end - identifier.start, 6);
  const body = declarations[2].body.body;
  assert.equal(body[0].type, "FunctionDeclaration");
  assert.equal(body[0].id.name, inner.name);
  assert.equal(body[1].declarations[0].init.type, "ArrowFunctionExpression");
  assert.equal(declarations[3].declarations[0].id.name, arrow.name);
  assert.equal(declarations[3].declarations[0].init.type, "ArrowFunctionExpression");
  assert.equal(declarations[4].declarations[0].id.name, count.name);
  assert.equal(declarations[4].declarations[0].init.type, "Literal");
  console.log("oxc-parser 0.95.0: syntax, overloads, selected AST forms and UTF-8 name position agree.");
})().catch((error) => { console.error(error); process.exitCode = 1; });
"""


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
    entities = case["entities"]
    require(bool(entities) and bool(case["exclusions"]), "Empty fixture expectations")
    by_id = {entity["id"]: entity for entity in entities}
    require(len(by_id) == len(entities), "Duplicate entity ID")
    require(any(entity["parent"] is not None for entity in entities), "Missing containment case")
    for entity in entities:
        require(entity["kind"] in KINDS, f"Unknown kind: {entity['kind']}")
        start, end = entity["span"]
        require(0 <= start < end <= len(source), f"Invalid span: {entity['id']}")
        source[:start].decode("utf-8")
        source[start:end].decode("utf-8")
        lines = [source[:start].count(b"\n") + 1, source[: end - 1].count(b"\n") + 1]
        require(entity["lines"] == lines, f"Line/span mismatch: {entity['id']}")
        name_start = token_offset(source, entity["name_at"], entity["name"])
        require(
            start <= name_start < name_start + len(entity["name"].encode("utf-8")) <= end,
            f"Name outside declaration: {entity['id']}",
        )
        if entity["parent"] is not None:
            require(entity["parent"] in by_id, f"Unknown parent: {entity['parent']}")
            parent_span = by_id[entity["parent"]]["span"]
            require(
                parent_span[0] <= start and end <= parent_span[1] and parent_span != entity["span"],
                f"Parent must strictly contain child: {entity['id']}",
            )
    entity_positions = {tuple(entity["name_at"]) for entity in entities}
    for excluded in case["exclusions"]:
        token_offset(source, excluded["at"], excluded["text"])
        require(bool(excluded["reason"]), "Exclusion needs a reason")
        require(tuple(excluded["at"]) not in entity_positions, "Excluded token also names an entity")
    return len(entities)


def negative_probes(case: dict, source: bytes) -> None:
    for failure in ("missing parent", "wrong name column", "duplicate ID"):
        broken = deepcopy(case)
        if failure == "missing parent":
            broken["entities"][-1]["parent"] = "absent"
        elif failure == "wrong name column":
            broken["entities"][0]["name_at"][1] += 1
        else:
            broken["entities"][1]["id"] = broken["entities"][0]["id"]
        try:
            verify_case(broken, source)
        except ValueError:
            continue
        raise ValueError(f"Negative probe was accepted: {failure}")
    print("3 negative probes rejected: missing parent, wrong name column, duplicate ID.")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--oxc-package", type=Path, help="Existing oxc-parser@0.95.0 package directory")
    parser.add_argument(
        "--self-test", action="store_true", help="Also reject three damaged snapshots in memory"
    )
    args = parser.parse_args()
    directory = Path(__file__).resolve().parent
    cases = []
    for path in sorted(directory.glob("*.expected.json")):
        case = json.loads(path.read_text(encoding="utf-8"))
        require(Path(case["source"]).name == case["source"], "Source must be in the fixture directory")
        source = (directory / case["source"]).read_bytes()
        count = verify_case(case, source)
        if case["language"] == "python":
            tree = ast.parse(source, filename=case["source"])
            ast_names = sorted(
                node.name
                for node in ast.walk(tree)
                if isinstance(node, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef))
            )
            expected_names = sorted(
                entity["name"]
                for entity in case["entities"]
                if entity["kind"] in {"class", "function", "method", "constructor"}
            )
            require(ast_names == expected_names, "Python AST declaration names disagree")
            if args.self_test:
                negative_probes(case, source)
        cases.append(case)
        print(f"{case['source']}: {count} candidate entities, coordinates and parent references agree.")
    require(
        len(cases) == 4 and {case["language"] for case in cases} == LANGUAGES,
        "Expected exactly four language cases",
    )
    if args.oxc_package is not None:
        subprocess.run(
            [
                "node",
                "-e",
                OXC_CHECK,
                str(args.oxc_package.resolve()),
                str(directory / "typescript.ts"),
                str(directory / "typescript.expected.json"),
            ],
            check=True,
        )
    print(f"Checked {len(cases)} candidate snapshots; production scanner comparison remains pending.")


if __name__ == "__main__":
    main()
