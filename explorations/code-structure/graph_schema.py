"""Print a self-contained draft schema for a graph document or JSON Lines record."""

import argparse
import json
from pathlib import Path


def graph_schema(shape: str) -> dict:
    schema_path = (
        Path(__file__).resolve().parents[2]
        / "docs/project/specs/active/schemas/graph-export.schema.json"
    )
    schema = json.loads(schema_path.read_text(encoding="utf-8"))
    schema["$ref"] = f"#/$defs/{shape}"
    if shape == "record":
        schema["title"] = "Draft FDU graph stream record"
        schema["description"] = "Permissive structural contract for one JSON Lines record."
    return schema


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("shape", choices=("document", "record"))
    shape = parser.parse_args().shape
    print(json.dumps(graph_schema(shape), indent=2))


if __name__ == "__main__":
    main()
