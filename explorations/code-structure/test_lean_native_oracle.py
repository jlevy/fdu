"""Check pinned Lean syntax fixtures and whole files from the release source tree.

An explicit existing Lean executable is required for native checks. --check-fixtures
only checks source identities and handwritten name spans, and reports that limitation.
The selected native tier installs nothing, writes no compiler outputs, and never loads
Mathlib imports or elaborates the input fixtures. The optional corpus tier builds an
ignored FDU unit test and compares import ranges in whole upstream Init/Data files.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent
FIXTURE = ROOT / "fixtures" / "lean-native" / "cases.json"
ADAPTER = ROOT / "lean-native-oracle.lean"
COMMAND = "Lean.Parser.Command."
CORPUS = "Init/Data"
CORPUS_DIGEST = "0a75490967dc57227a9b5e156c0b4f06a0702229ad4684a5cefb252eb62b74e1"
SCANNER_TEST = (
    "content::content_code_metrics::lean_declarations::lean_header_replay::lean_large_header_corpus"
)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def verify_source(case: dict, source: bytes) -> None:
    source.decode("utf-8")
    require(len(source) == case["bytes"], f"Source length changed: {case['file']}")
    require(hashlib.sha256(source).hexdigest() == case["sha256"], "Source SHA-256 changed")
    blob = b"blob " + str(len(source)).encode("ascii") + b"\0" + source
    require(
        hashlib.sha1(blob, usedforsecurity=False).hexdigest() == case["blob"],
        "Source Git blob changed",
    )


def source_for(case: dict) -> bytes:
    source = (FIXTURE.parent / case["file"]).read_bytes()
    verify_source(case, source)
    for kind, name, name_span, syntax_span in case["names"]:
        start, end = name_span
        require(source[start:end].decode("utf-8") == name, f"Handwritten name span: {kind} {name}")
        require(syntax_span[0] <= start < end <= syntax_span[1], "Name outside command span")
    return source


def descendants(node: dict):
    yield node
    for child in node.get("children", []):
        yield from descendants(child)


def only_ident(node: dict, source: bytes) -> tuple[str, list[int]]:
    names = [child for child in descendants(node) if child["type"] == "ident"]
    require(len(names) == 1, "Selected native name node must contain one identifier")
    name = names[0]
    require(name["span"] is not None, "Selected name lacks original source information")
    start, end = name["span"]
    require(
        source[start:end].decode("utf-8") == name["text"], "Native identifier byte span changed"
    )
    return name["text"], name["span"]


def selected(node: dict, kind: str) -> dict:
    matches = [child for child in descendants(node) if child.get("kind") == kind]
    require(len(matches) == 1, f"Expected one native {kind} node")
    return matches[0]


def span(node: dict) -> list[int]:
    ranges = [child["span"] for child in descendants(node) if child.get("span") is not None]
    require(bool(ranges), "Native command lacks original token spans")
    return [min(value[0] for value in ranges), max(value[1] for value in ranges)]


def import_projection(header: dict, source: bytes) -> list:
    names = []
    for node in descendants(header):
        if node.get("kind") == "Lean.Parser.Module.import":
            name, name_span = only_ident(node, source)
            names.append(["import", name, name_span, span(node)])
    return names


def projection(result: dict, source: bytes) -> list:
    require(result["bytes"] == len(source), "Native byte length changed")
    if result["mode"] == "header":
        return import_projection(result["header"], source)
    require(result["mode"] == "module", "Unknown native mode")
    names = []
    for command in result["commands"]:
        kind = command.get("kind")
        if kind == COMMAND + "namespace":
            name, name_span = only_ident(command, source)
            names.append(["namespace", name, name_span, span(command)])
        elif kind == COMMAND + "notation":
            name, name_span = only_ident(selected(command, COMMAND + "namedName"), source)
            names.append(["notation", name, name_span, span(command)])
        elif kind == COMMAND + "declaration":
            choices = [
                node
                for node in descendants(command)
                if node.get("kind")
                in {COMMAND + "axiom", COMMAND + "definition", COMMAND + "theorem"}
            ]
            if choices:
                require(len(choices) == 1, "Ambiguous supported declaration")
                declaration = choices[0]
                name, name_span = only_ident(selected(declaration, COMMAND + "declId"), source)
                names.append(
                    [declaration["kind"].removeprefix(COMMAND), name, name_span, span(command)]
                )
    return names


def invoke(
    lean: Path, *arguments: str, source: bytes = b"", cwd: Path = ROOT
) -> subprocess.CompletedProcess:
    env = os.environ.copy()
    # The explicit release executable must use its own shipped library environment.
    for key in ("LEAN_PATH", "LEAN_SRC_PATH", "LEAN_SYSROOT"):
        env.pop(key, None)
    return subprocess.run(
        [str(lean), *arguments],
        input=source,
        capture_output=True,
        cwd=cwd,
        env=env,
        timeout=60,
        check=False,
    )


def native(lean: Path, mode: str, filename: str, source: bytes) -> dict:
    result = invoke(lean, "--run", str(ADAPTER), mode, filename, source=source)
    require(
        result.returncode == 0 and not result.stderr,
        f"Native Lean rejected {filename}: {result.stdout!r} {result.stderr!r}",
    )
    return json.loads(result.stdout)


def compare_names(actual: list, expected: list) -> None:
    require(actual == expected, f"Native name or command spans changed: {actual}")


def verify_import_spans(actual: list) -> None:
    rows = []
    for kind, name, (start, end), (command_start, command_end) in actual:
        require(kind == "import", f"Unexpected header projection: {kind}")
        rows.append(f"{name}\t{start}\t{end}\t{command_start}\t{command_end}")
    expected = FIXTURE.with_name("import-spans.tsv").read_text(encoding="utf-8")
    require(rows == expected.splitlines(), "Lean consumer native import spans changed")


def module_pilot_fixture() -> tuple[Path, bytes, list]:
    path = FIXTURE.with_name("InitModulePilot.lean")
    source = path.read_bytes()
    rows = []
    snapshot = FIXTURE.with_name("module-pilot.tsv").read_text(encoding="utf-8")
    for row in snapshot.splitlines():
        kind, name, *numbers = row.split("\t")
        start, end, command_start, command_end = map(int, numbers)
        require(0 <= command_start <= start < end <= command_end <= len(source), "Invalid span")
        require(source[start:end].decode("utf-8") == name, f"Pilot source name changed: {name}")
        rows.append([kind, name, [start, end], [command_start, command_end]])
    require([row[0] for row in rows] == ["import", "definition"], "Unexpected pilot records")
    return path, source, rows


def release_source_root(lean: Path) -> Path:
    result = invoke(lean, "--print-prefix")
    require(result.returncode == 0 and not result.stderr, "Cannot query Lean release prefix")
    prefix = Path(result.stdout.decode().strip())
    require(prefix.is_absolute(), "Lean release prefix must be absolute")
    return prefix / "src" / "lean"


def verify_release_sources(lean: Path, cases: list) -> None:
    release_sources = release_source_root(lean)

    for case in cases:
        filename = case["file"]
        source = (release_sources / filename).read_bytes()
        verify_source(case, source)
        changed = bytes([source[0] ^ 1]) + source[1:]
        try:
            verify_source(case, changed)
        except ValueError as error:
            require(str(error) == "Source SHA-256 changed", "Wrong one-bit mutation failure")
        else:
            raise ValueError("Changed Lean release source was accepted")

        result = native(lean, "module", filename, source)
        actual = projection(result, source)
        require(
            [row[:3] for row in actual] == case["names"],
            f"Native release names or byte spans changed in {filename}: {actual}",
        )
        print(
            f"{filename}: matched {len(actual)} native name spans on {len(source)} complete bytes"
        )


def scanner_rows(output: Path) -> dict[str, dict]:
    files: dict[str, dict] = {}
    current = None
    for row in output.read_text(encoding="utf-8").splitlines():
        match row.split("\t"):
            case ["file", name, size, complete]:
                require(name not in files and complete in {"true", "false"}, f"Invalid file: {row}")
                current = {"bytes": int(size), "complete": complete == "true", "imports": []}
                files[name] = current
            case ["import", *offsets] if current is not None and "stop" not in current:
                require(len(offsets) == 4, f"Invalid import: {row}")
                current["imports"].append(tuple(map(int, offsets)))
            case ["stop", offset, reason] if current is not None and "stop" not in current:
                current["stop"] = (int(offset), reason)
            case _:
                raise ValueError(f"Invalid scanner replay row: {row}")
    return files


def compare_header(native: dict, scan: dict, source: bytes) -> dict:
    size = len(source)
    name = native["file"]
    require(native["bytes"] == scan["bytes"] == size, f"Whole input size changed: {name}")
    stop = scan.get("stop")
    require(scan["complete"] == (stop is None), f"Inconsistent scanner completion: {name}")
    position = size if stop is None else stop[0]
    require(0 <= position <= size, f"Invalid scanner stop: {name}: {stop}")
    # The header observer commits only at LF or EOF. A stop in trailing trivia can
    # therefore leave an import on the same physical line unconfirmed.
    unverified = size if stop is None else source.rfind(b"\n", 0, position) + 1
    result = {
        "file": name,
        "bytes": size,
        "scanner_stop": stop,
        "scanner_unverified_from": unverified,
        "observed": len(scan["imports"]),
    }
    if native["rejected"]:
        return {**result, "status": "native_rejected"}
    body = native["bodyOffset"]
    require(0 <= body <= size, f"Invalid native body offset: {name}")
    expected = {
        (*identifier, *command)
        for _, _, identifier, command in import_projection(native["header"], source)
    }
    actual = set(scan["imports"])
    require(len(actual) == len(scan["imports"]), f"Duplicate scanner span: {name}")
    for start, end, command_start, command_end in actual:
        require(0 <= command_start <= start < end <= command_end <= position, f"Bad range: {name}")
    missing = sorted(expected - actual)
    false = sorted(actual - expected)
    unexpected_missing = [row for row in missing if row[3] <= unverified]
    if false or unexpected_missing:
        status = "mismatch"
    elif missing or position < body:
        status = "partial_header"
    elif scan["complete"]:
        status = "complete_source" if body == size else "unconfirmed_body"
    else:
        status = "exact_header"
    return {
        **result,
        "status": status,
        "native_body_offset": body,
        "native_imports": len(expected),
        "matched": len(expected & actual),
        "missing": missing,
        "false": false,
    }


def verify_header_comparison() -> None:
    source = b"import First\nimport Second -- comment\n"
    first = (7, 12, 0, 12)
    second = (20, 26, 13, 26)
    imports = [
        {
            "type": "node",
            "kind": "Lean.Parser.Module.import",
            "children": [
                {"type": "atom", "span": [start, start + 6]},
                {"type": "ident", "span": [a, b], "text": source[a:b].decode()},
            ],
        }
        for a, b, start, _ in (first, second)
    ]
    native = {
        "file": "commented.lean",
        "bytes": len(source),
        "rejected": False,
        "bodyOffset": len(source),
        "header": {"type": "node", "children": imports},
    }
    scan = {
        "bytes": len(source),
        "complete": False,
        "stop": (source.index(b"--"), "UnsupportedCommand"),
        "imports": [first],
    }
    partial = compare_header(native, scan, source)
    require(partial["status"] == "partial_header", "Mistook pending line for a complete import")
    require(partial["missing"] == [second], "Lost the pending import from the denominator")
    earlier = compare_header(native, {**scan, "imports": []}, source)
    require(earlier["status"] == "mismatch", "Missed an omission on a confirmed line")
    shifted = compare_header(native, {**scan, "imports": [(8, 12, 0, 12)]}, source)
    require(shifted["status"] == "mismatch", "Accepted an incorrect import span")


def verify_header_corpus(
    lean: Path, work: Path, source_commit: str, *, require_exact: bool
) -> None:
    work.mkdir(parents=True, exist_ok=True)
    replay = work / "lean-corpus-scanner.tsv"
    report = work / "lean-corpus-report.json"
    replay.unlink(missing_ok=True)
    report.unlink(missing_ok=True)
    root = release_source_root(lean)
    names = sorted(path.relative_to(root).as_posix() for path in (root / CORPUS).rglob("*.lean"))
    sources = {name: (root / name).read_bytes() for name in names}
    source_bytes = sum(map(len, sources.values()))
    require(len(names) == 508 and source_bytes == 7_043_301, "Pinned Init/Data inventory changed")
    digest = hashlib.sha256()
    for name, source in sources.items():
        digest.update(name.encode("utf-8") + b"\0" + hashlib.sha256(source).digest())
    require(digest.hexdigest() == CORPUS_DIGEST, "Pinned Init/Data source bytes changed")
    manifest = work / "lean-corpus-manifest.txt"
    manifest.write_text("\n".join(names) + "\n", encoding="utf-8")
    env = {
        **os.environ,
        "FDU_LEAN_CORPUS_ROOT": str(root),
        "FDU_LEAN_CORPUS_MANIFEST": str(manifest),
        "FDU_LEAN_CORPUS_OUTPUT": str(replay),
    }
    subprocess.run(
        [
            "cargo",
            "test",
            "--locked",
            "-p",
            "fdu-core",
            "--lib",
            "--no-default-features",
            SCANNER_TEST,
            "--",
            "--ignored",
            "--exact",
        ],
        cwd=ROOT.parent.parent,
        env=env,
        check=True,
        timeout=600,
    )
    observed = scanner_rows(replay)
    require(list(observed) == names, "Scanner omitted, reordered, or added corpus files")
    native_result = invoke(lean, "--run", str(ADAPTER), "header-corpus", *names, cwd=root)
    require(
        native_result.returncode == 0 and not native_result.stderr,
        f"Native Lean batch failed: {native_result.stderr!r}",
    )
    native = [json.loads(line) for line in native_result.stdout.splitlines()]
    require([row["file"] for row in native] == names, "Native corpus outputs changed")
    results = [compare_header(row, observed[row["file"]], sources[row["file"]]) for row in native]
    summary = {
        "scope": f"{CORPUS} import names and command spans; module bodies unverified",
        "source_repository": "https://github.com/leanprover/lean4",
        "source_commit": source_commit,
        "source_digest": CORPUS_DIGEST,
        "files": len(names),
        "bytes": source_bytes,
        "status": dict(sorted(Counter(row["status"] for row in results).items())),
        "scanner_stops": dict(
            sorted(
                Counter(
                    row["scanner_stop"][1] for row in results if row["scanner_stop"] is not None
                ).items()
            )
        ),
        "native_imports": sum(row.get("native_imports", 0) for row in results),
        "accepted_without_imports": sum(row.get("native_imports") == 0 for row in results),
        "matched": sum(row.get("matched", 0) for row in results),
        "missing": sum(len(row.get("missing", [])) for row in results),
        "false": sum(len(row.get("false", [])) for row in results),
    }
    report.write_text(
        json.dumps({"summary": summary, "files": results}, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps(summary, sort_keys=True), flush=True)
    require(summary["native_imports"] > 0 and summary["matched"] > 0, "No native comparisons")
    require(not summary["status"].get("mismatch"), "Whole-source Lean header mismatch")
    if require_exact:
        require(
            all(row["status"] in {"complete_source", "exact_header"} for row in results),
            "Native Lean import comparison differs or has an incomplete header",
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--lean", type=Path, help="Already provisioned v4.36.0 executable")
    mode.add_argument(
        "--check-fixtures", action="store_true", help="Source preflight only; no Lean"
    )
    parser.add_argument(
        "--print-keywords", action="store_true", help="Print native ASCII word tokens"
    )
    parser.add_argument(
        "--corpus-work-dir",
        type=Path,
        help="Also compare original Init/Data headers and save the full report here",
    )
    parser.add_argument(
        "--require-exact-headers", action="store_true", help="Fail on any inexact corpus header"
    )
    args = parser.parse_args()
    verify_header_comparison()
    if args.corpus_work_dir is not None and args.lean is None:
        parser.error("--corpus-work-dir requires --lean")
    if args.require_exact_headers and args.corpus_work_dir is None:
        parser.error("--require-exact-headers requires --corpus-work-dir")
    fixture = json.loads(FIXTURE.read_text(encoding="utf-8"))
    sources = [source_for(case) for case in fixture["cases"]]
    pilot_path, pilot_source, pilot_expected = module_pilot_fixture()
    require(len(sources) == 3, "Expected both Lean fixtures and the Mathlib header")
    if args.check_fixtures:
        verify_import_spans(
            next(case["names"] for case in fixture["cases"] if case["mode"] == "header")
        )
        print("3 source identities and 12 handwritten name spans checked; native Lean was NOT run")
        print("2 fixed-Init module name spans checked against source bytes")
        return
    lean = args.lean.resolve(strict=True)
    for flag, expected in (
        ("--short-version", fixture["lean_version"]),
        ("--githash", fixture["lean_commit"]),
    ):
        result = invoke(lean, flag)
        require(result.returncode == 0 and not result.stderr, f"Cannot query Lean {flag}")
        require(result.stdout.decode().strip() == expected, f"Lean pin mismatch: {flag}")
    result = invoke(lean, "--run", str(ADAPTER), "keywords", "<keywords>")
    require(
        result.returncode == 0 and not result.stderr,
        f"Lean keyword query failed: {result.stdout!r} {result.stderr!r}",
    )
    keywords = sorted(
        {
            token
            for token in json.loads(result.stdout)
            if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_']*", token)
        }
    )
    if args.print_keywords:
        print(f"Native ASCII Lean keywords: {' '.join(keywords)}")
    expected_keywords = FIXTURE.with_name("reserved-words.txt").read_text(encoding="utf-8")
    require(keywords == expected_keywords.splitlines(), "Pinned Lean ASCII word tokens changed")
    print(f"Matched {len(keywords)} native Lean ASCII word tokens")
    declaration_rows = []
    for case, source in zip(fixture["cases"], sources, strict=True):
        result = native(lean, case["mode"], case["file"], source)
        actual = projection(result, source)
        compare_names(actual, case["names"])
        if case["mode"] == "header":
            verify_import_spans(actual)
        for kind, name, (start, end), _ in actual:
            if kind == "notation":
                break
            if kind in {"axiom", "definition", "theorem"}:
                declaration_rows.append(
                    f"{Path(case['file']).name}\t{kind}\t{name}\t{start}\t{end}"
                )
        changed = [row.copy() for row in actual]
        changed[0] = [*changed[0][:2], [0, 1], changed[0][3]]
        try:
            compare_names(changed, case["names"])
        except ValueError as error:
            require("Native name or command spans changed" in str(error), "Wrong mutation failure")
        else:
            raise ValueError("Changed native name span was accepted")
        print(f"{case['file']}: matched {len(actual)} native names and command spans")
    expected_rows = FIXTURE.with_name("declaration-names.tsv").read_text(encoding="utf-8")
    require(
        declaration_rows == expected_rows.splitlines(), "Lean consumer native name spans changed"
    )
    print(f"Matched {len(declaration_rows)} native Lean declaration name spans for consumer replay")
    pilot = native(lean, "module", pilot_path.name, pilot_source)
    pilot_actual = import_projection(pilot["header"], pilot_source) + projection(
        pilot, pilot_source
    )
    compare_names(pilot_actual, pilot_expected)
    print("Matched 2 native import and declaration spans on the complete fixed-Init module")
    qualified = FIXTURE.with_name("QualifiedImportKeywords.lean")
    qualified_source = qualified.read_bytes()
    qualified_header = native(lean, "header", qualified.name, qualified_source)
    compare_names(
        projection(qualified_header, qualified_source),
        [
            ["import", "Sort.Basic", [22, 32], [15, 32]],
            ["import", "all.Init", [47, 55], [33, 55]],
            ["import", "Sort.Meta", [72, 81], [56, 81]],
        ],
    )
    print("Matched native header spans for qualified keyword roots")
    for invalid in (
        b"def broken := (\n",
        b"axiom forall : Type\n",
        b"axiom A : forall\n",
        b"axiom A : nomatch\n",
        b"axiom Good\t: Type\n",
    ):
        malformed = invoke(lean, "--run", str(ADAPTER), "module", "invalid.lean", source=invalid)
        require(malformed.returncode != 0, f"Malformed Lean was accepted: {invalid!r}")
    suffix = invoke(
        lean, "--run", str(ADAPTER), "header", "body.lean", source=b"module\n\ndef body := 1\n"
    )
    require(suffix.returncode != 0, "Header mode accepted a body")
    for invalid in (
        b"public import Demo.Core\n",
        b"import Demo.Core\r\n",
        b"import Demo.Core\r",
        b"import\tDemo.Core\n",
        b"/-! doc comment -/\nimport Demo.Core\n",
        b"import Demo.Core\n/- unterminated\n",
    ):
        malformed = invoke(lean, "--run", str(ADAPTER), "header", "invalid.lean", source=invalid)
        require(malformed.returncode != 0, f"Malformed Lean header was accepted: {invalid!r}")
    release_cases = fixture["release_cases"]
    require(len(release_cases) == 2, "Expected two full Lean release sources")
    verify_release_sources(lean, release_cases)
    print("Native scope: two FDU fixtures, one Mathlib header and two complete Lean release files")
    if args.corpus_work_dir is not None:
        verify_header_corpus(
            lean,
            args.corpus_work_dir.resolve(),
            fixture["lean_commit"],
            require_exact=args.require_exact_headers,
        )


if __name__ == "__main__":
    main()
