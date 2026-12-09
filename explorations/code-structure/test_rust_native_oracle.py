"""Replay pinned Rust sources against an explicitly selected native oracle.

Usage: python3.12 -I -B test_rust_native_oracle.py RUST_ANALYZER RUSTFMT [--self-test]
Both executables must already exist. This optional tier installs and builds nothing.

The fixture records raw syntax, including cfg-disabled items and a nested static.
Its ordered native token kinds and half-open byte spans are pinned by a JSON digest;
declaration kinds, names, spans and containing declarations are recorded explicitly.
Syntax-node spans can include attributes and doc comments. No macro expansion, name
resolution, production scanner parity, corpus accuracy or performance is established here.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import platform
import subprocess
from collections.abc import Callable
from copy import deepcopy
from pathlib import Path

ROOT = Path(__file__).parent
FIXTURE = ROOT / "fixtures" / "rust-native" / "admission.expected.json"
NAMED_KINDS = {
    "CONST",
    "ENUM",
    "FN",
    "MACRO_DEF",
    "MACRO_RULES",
    "MODULE",
    "RECORD_FIELD",
    "STATIC",
    "STRUCT",
    "TRAIT",
    "TRAIT_ALIAS",
    "TYPE_ALIAS",
    "UNION",
    "VARIANT",
}


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def digest(value: object) -> str:
    encoded = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    return hashlib.sha256(encoded).hexdigest()


def verify_source(source: bytes, expected: dict) -> None:
    source.decode("utf-8")
    identity = expected["source"]
    require(len(source) == identity["bytes"], "Source byte count changed")
    blob = b"blob " + str(len(source)).encode("ascii") + b"\0" + source
    require(
        hashlib.sha1(blob, usedforsecurity=False).hexdigest() == identity["blob"],
        "Source Git blob changed",
    )
    require(hashlib.sha256(source).hexdigest() == identity["sha256"], "Source SHA-256 changed")


def invoke(binary: Path, *arguments: str, source: bytes = b"") -> subprocess.CompletedProcess:
    return subprocess.run(
        [str(binary), *arguments],
        input=source,
        capture_output=True,
        cwd=FIXTURE.parent,
        timeout=30,
        check=False,
    )


def verify_version(binary: Path, expected: str) -> None:
    result = invoke(binary, "--version")
    require(
        result.returncode == 0 and not result.stderr, f"Cannot query {binary}: {result.stderr!r}"
    )
    actual = result.stdout.decode("utf-8").strip()
    require(actual == expected, f"Native version mismatch: {actual!r}; expected {expected!r}")


def verify_rust_analyzer(binary: Path, expected: dict) -> None:
    version = expected["rust_analyzer"]
    if platform.system() == "Linux" and platform.machine() == "x86_64":
        # The release's Linux binary omits the commit from its version output.
        # Match its exact executable bytes before invoking it.
        linux = expected["rust_analyzer_linux_x86_64"]
        with binary.open("rb") as stream:
            sha256 = hashlib.file_digest(stream, "sha256").hexdigest()
        require(sha256 == linux["binary_sha256"], "Wrong Linux rust-analyzer executable digest")
        version = linux["version"]
    verify_version(binary, version)


def syntax_guard(rustfmt: Path, source: bytes) -> None:
    # `rust-analyzer parse` recovers malformed syntax without exposing diagnostics.
    # rustfmt's exit status supplies a separate parser-only validity guard.
    result = invoke(rustfmt, "--emit", "stdout", "--edition", "2024", source=source)
    require(
        result.returncode == 0 and not result.stderr,
        f"Rust syntax guard rejected input: {result.stderr.decode('utf-8', errors='replace')}",
    )


def project(tree: dict, source: bytes) -> dict:
    """Keep raw syntax facts; offsets come from native nodes, never name searches."""
    tokens = []
    declarations = []
    offset = 0
    require(tree["kind"] == "SOURCE_FILE", "Native root is not SOURCE_FILE")
    require([tree["start"][0], tree["end"][0]] == [0, len(source)], "Native root span changed")

    def visit(node: dict, parent: list | None = None) -> None:
        nonlocal offset
        kind = node["kind"]
        start, end = node["start"][0], node["end"][0]
        require(0 <= start <= end <= len(source), f"Invalid native {kind} span: {start}:{end}")
        require(kind != "ERROR", f"Native ERROR node at {start}:{end}")
        children = node.get("children", [])
        if node["type"] == "Token":
            require(start == offset, f"Native token gap or overlap at {offset}:{start}")
            require(
                source[start:end] == node["text"].encode("utf-8"), f"Native token text at {start}"
            )
            tokens.append([kind, start, end])
            offset = end
        else:
            require(node["type"] == "Node", f"Unknown native node type: {node['type']}")
        if kind in NAMED_KINDS:
            names = [child for child in children if child["kind"] == "NAME"]
            require(len(names) == 1, f"Expected one declaration name for {kind} at {start}")
            name_start, name_end = names[0]["start"][0], names[0]["end"][0]
            require(start <= name_start < name_end <= end, f"Name outside {kind} at {start}")
            name = source[name_start:name_end].decode("utf-8")
            declarations.append([kind, name, [name_start, name_end], [start, end], parent])
            parent = [kind, start, end]
        elif kind == "IMPL":
            # Impl blocks have no NAME child, but they contain the method declarations.
            parent = [kind, start, end]
        for child in children:
            visit(child, parent)

    visit(tree)
    require(offset == len(source), "Native tokens do not cover the complete source")
    return {"tokens": tokens, "declarations": declarations}


def native_tree(binary: Path, source: bytes) -> dict:
    result = invoke(binary, "parse", "--json", source=source)
    require(result.returncode == 0 and not result.stderr, f"Native parse failed: {result.stderr!r}")
    return json.loads(result.stdout)


def native_projection(binary: Path, source: bytes) -> dict:
    return project(native_tree(binary, source), source)


def compare(actual: dict, expected: dict) -> None:
    require(len(actual["tokens"]) == expected["tokens"]["count"], "Native token count changed")
    actual_digest = digest(actual["tokens"])
    require(
        actual_digest == expected["tokens"]["sha256"],
        f"Native token kinds or byte spans changed: {actual_digest}",
    )
    require(actual["declarations"] == expected["declarations"], "Native declarations changed")


def verify_function_consumer_names(
    binary: Path, rustfmt: Path, admission_declarations: list
) -> None:
    """Check the same native name-span rows as the shared Rust consumer tests."""
    fixtures = ROOT.parent.parent / "crates" / "fdu-core" / "tests" / "fixtures"
    fixture = fixtures / "rust-scanner-functions.rs"
    fixture_source = fixture.read_bytes()
    syntax_guard(rustfmt, fixture_source)
    fixture_declarations = native_projection(binary, fixture_source)["declarations"]
    rows = []
    for label, declarations in (
        ("fixture", fixture_declarations),
        ("admission", admission_declarations),
    ):
        for kind, name, (start, end), _, _ in declarations:
            if kind != "FN":
                continue
            raw = name.startswith("r#")
            if raw:
                start += 2
                name = name.removeprefix("r#")
            rows.append(f"{label}\t{name}\t{start}\t{end}\t{str(raw).lower()}")
    expected = fixture.with_suffix(".tsv").read_text(encoding="utf-8").splitlines()
    require(rows == expected, "Native function-consumer name spans changed")
    print(f"Matched {len(rows)} native Rust function name spans for consumer replay")


def envelope_row(fixture: str, node: dict, source: bytes, origin: int = 0) -> str:
    children = {}
    for kind in ("NAME", "PARAM_LIST", "BLOCK_EXPR"):
        matches = [child for child in node["children"] if child["kind"] == kind]
        require(len(matches) == 1, f"Expected one {kind} child in {fixture}")
        children[kind] = matches[0]
    name = children["NAME"]
    spelling = source[name["start"][0] : name["end"][0]].decode("ascii")
    fields = [fixture, spelling]
    for part in (node, name, children["PARAM_LIST"], children["BLOCK_EXPR"]):
        fields.extend(str(part[key][0] - origin) for key in ("start", "end"))
    return "\t".join(fields)


def verify_function_envelopes(
    binary: Path, rustfmt: Path, admission_tree: dict, admission_source: bytes
) -> None:
    fixtures = ROOT.parent.parent / "crates" / "fdu-core" / "tests" / "fixtures"
    fixture = fixtures / "rust-function-envelopes.rs"
    canonical = fixture.read_bytes()
    rows = []
    for label, source in (
        ("fixture", canonical),
        ("fixture-crlf", canonical.replace(b"\n", b"\r\n")),
    ):
        syntax_guard(rustfmt, source)
        tree = native_tree(binary, source)
        project(tree, source)
        nodes = [node for node in tree["children"] if node["kind"] == "FN"]
        require(len(nodes) == 4, "Expected four direct Rust fixture function nodes")
        rows.extend(envelope_row(label, node, source) for node in nodes)
    # The main oracle verifies the complete admission.rs blob before reaching here.
    # Use the original tree node, then rebase its ranges to the observer's input slice.
    candidates = [
        node
        for node in admission_tree["children"]
        if node["kind"] == "FN" and [node["start"][0], node["end"][0]] == [4992, 5139]
    ]
    require(len(candidates) == 1, "Pinned direct admission.rs item span changed")
    rows.append(envelope_row("admission-is_hidden", candidates[0], admission_source, origin=4992))
    expected = fixture.with_suffix(".tsv").read_text(encoding="utf-8").splitlines()
    require(rows == expected, f"Native function envelopes changed: {rows!r}")
    print(f"Matched {len(rows)} native Rust item, name, parameter, and body spans")


def rejected(label: str, action: Callable[[], None], message: str) -> None:
    try:
        action()
    except ValueError as error:
        require(message in str(error), f"{label} failed for an unexpected reason: {error}")
        return
    raise ValueError(f"Negative probe was accepted: {label}")


def negative_probes(
    source: bytes, expected: dict, actual: dict, binary: Path, rustfmt: Path
) -> None:
    changed_source = source.replace(b"fn decide(", b"fn revise(", 1)
    require(changed_source != source, "Source mutation did not hit its declaration")
    rejected("source identity", lambda: verify_source(changed_source, expected), "Git blob changed")
    # This valid, equal-length rename preserves token kinds and offsets. Native name
    # comparison must still fail even when source-identity checking is bypassed.
    syntax_guard(rustfmt, changed_source)
    changed_native = native_projection(binary, changed_source)
    rejected(
        "native declaration rename",
        lambda: compare(changed_native, expected),
        "declarations changed",
    )
    for label in (
        "token kind",
        "token span",
        "declaration name span",
        "declaration parent",
        "missing declaration",
    ):
        changed = deepcopy(actual)
        message = "declarations changed"
        if label == "token kind":
            changed["tokens"][0][0] = "COMMENT"
            message = "token kinds"
        elif label == "token span":
            changed["tokens"][0][2] -= 1
            message = "token kinds"
        elif label == "declaration name span":
            changed["declarations"][0][2][0] += 1
        elif label == "declaration parent":
            method = next(row for row in changed["declarations"] if row[1] == "keep_all")
            method[4] = None
        else:
            changed["declarations"].pop()
        rejected(label, lambda changed=changed: compare(changed, expected), message)
    rejected("malformed Rust", lambda: syntax_guard(rustfmt, b"fn {"), "syntax guard rejected")
    print(
        "8 negative probes rejected: source identity, native rename, token kind/span, "
        "name span, parent, missing declaration, malformed Rust"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rust_analyzer", type=Path, help="Existing pinned rust-analyzer executable")
    parser.add_argument("rustfmt", type=Path, help="Existing pinned rustfmt executable")
    parser.add_argument("--self-test", action="store_true", help="Also reject deliberate mutations")
    args = parser.parse_args()
    expected = json.loads(FIXTURE.read_text(encoding="utf-8"))
    require(expected["status"] == "pending_production_scanner", "Unexpected evidence status")
    source = (FIXTURE.parent / expected["source"]["file"]).read_bytes()
    verify_source(source, expected)
    binary, rustfmt = args.rust_analyzer.resolve(strict=True), args.rustfmt.resolve(strict=True)
    verify_rust_analyzer(binary, expected)
    verify_version(rustfmt, expected["rustfmt"])
    syntax_guard(rustfmt, source)
    tree = native_tree(binary, source)
    actual = project(tree, source)
    compare(actual, expected)
    verify_function_consumer_names(binary, rustfmt, actual["declarations"])
    verify_function_envelopes(binary, rustfmt, tree, source)
    if args.self_test:
        negative_probes(source, expected, actual, binary, rustfmt)
    print(
        f"Matched {len(actual['tokens'])} native token spans "
        f"and {len(actual['declarations'])} named declarations"
    )
    print(f"Source Git blob {expected['source']['blob']}; SHA-256 {expected['source']['sha256']}")
    print(
        "Scope: pinned fixture and real-file Rust syntax; "
        "production FDU parity and corpus accuracy remain unmeasured"
    )


if __name__ == "__main__":
    main()
