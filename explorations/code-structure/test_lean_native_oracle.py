"""Check pinned Lean syntax fixtures and whole files from the release source tree.

An explicit existing Lean executable is required for native checks. --check-fixtures
only checks source identities and handwritten name spans, and reports that limitation.
The selected native tier installs nothing, writes no compiler outputs, and never loads
Mathlib imports or elaborates the input fixtures. The optional corpus tier builds an
ignored FDU unit test and compares import spans and written modifiers in whole upstream
Init/Data files. A separate body cohort compares direct declaration syntax with the
compiler's packaged .ilean selection ranges. Self-authored newline controls compile
into temporary .ilean files to check original-byte selections independently.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent
FIXTURE = ROOT / "fixtures" / "lean-native" / "cases.json"
ADAPTER = ROOT / "lean-native-oracle.lean"
COMMAND = "Lean.Parser.Command."
CORPUS = "Init/Data"
CORPUS_DIGEST = "0a75490967dc57227a9b5e156c0b4f06a0702229ad4684a5cefb252eb62b74e1"
CORPUS_IMPORTS = 2_782
IMPORT_FLAGS = ("public", "meta", "all")
BODY_KINDS = {"def": "definition", "theorem": "theorem"}
BODY_SYNTAX_KINDS = frozenset(COMMAND + kind for kind in BODY_KINDS.values())
BODY_UNMEASURED = [
    "commands other than direct def and theorem declarations",
    "declarations within command wrappers, mutual groups, or terms",
    "generated or elaborator-created declarations",
    "body and signature spans, attributes, documentation, and relationships",
    "non-Init distributions, including Mathlib",
]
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


def import_occurrences(header: dict, source: bytes):
    """Read the original token leaves of the pinned Lean import grammar."""
    for node in descendants(header):
        if node.get("kind") == "Lean.Parser.Module.import":
            name, name_span = only_ident(node, source)
            words = []
            for child in descendants(node):
                if child["type"] == "atom":
                    require(child["span"] is not None, "Native import token lacks original span")
                    start, end = child["span"]
                    word = source[start:end].decode("utf-8")
                    require(word == child["text"].strip(), "Native import token spelling changed")
                    words.append(word)
            require(
                "import" in words
                and words
                == [word for word in ("public", "meta", "import", "all") if word in words],
                f"Unexpected native import tokens: {words}",
            )
            flags = tuple(flag in words for flag in IMPORT_FLAGS)
            yield name, name_span, span(node), flags


def import_projection(header: dict, source: bytes) -> list:
    return [
        ["import", name, name_span, command_span]
        for name, name_span, command_span, _ in import_occurrences(header, source)
    ]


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


def body_syntax(result: dict, source: bytes) -> list[dict]:
    """Project direct declarations and written namespace commands from parsed syntax."""
    commands = result["commands"]
    require(
        result["mode"] == "module"
        and result["bytes"] == len(source)
        and bool(commands)
        and commands[-1].get("kind") == COMMAND + "eoi"
        and span(commands[-1]) == [len(source), len(source)],
        "Incomplete Lean body input",
    )
    scopes = []
    declarations = []
    for command in commands:
        kind = command.get("kind", "").removeprefix(COMMAND)
        if kind in {"namespace", "section", "end"}:
            # The label is the last grammar child, after any section modifiers.
            names = [
                node for node in descendants(command["children"][-1]) if node["type"] == "ident"
            ]
            require(len(names) <= 1, "Ambiguous written Lean scope")
            label = only_ident(names[0], source)[0] if names else None
            if kind == "end":
                require(
                    bool(scopes) and scopes[-1][1] == label,
                    "Lean scope end does not match its opener",
                )
                scopes.pop()
            else:
                require(
                    kind != "namespace" or label is not None,
                    "Lean namespace lacks its written name",
                )
                scopes.append((kind, label))
        elif kind == "declaration":
            authored = [
                node for node in command["children"] if node.get("kind") in BODY_SYNTAX_KINDS
            ]
            if not authored:
                continue
            require(len(authored) == 1, "Ambiguous direct Lean declaration")
            declaration = authored[0]
            names = [
                node for node in declaration["children"] if node.get("kind") == COMMAND + "declId"
            ]
            require(
                len(names) == 1 and bool(names[0]["children"]),
                "Lean declaration lacks its written name",
            )
            name, selection = only_ident(names[0]["children"][0], source)
            namespace = [label for scope_kind, label in scopes if scope_kind == "namespace"]
            declarations.append(
                {
                    "kind": declaration["kind"].removeprefix(COMMAND),
                    "name": name,
                    "name_span": selection,
                    "compiler_name": ".".join([*namespace, name]),
                    "written_namespace": namespace,
                }
            )
    return declarations


def ilean_declarations(payload: dict, source: bytes, module: str) -> tuple[list[dict], int]:
    """Convert compiler selection ranges from UTF-16 columns to original byte offsets."""
    require(
        payload["version"] == 5 and payload["module"] == module,
        "Wrong Lean compiler metadata identity",
    )
    lines = source.split(b"\n")
    starts = [0]
    for line in lines[:-1]:
        starts.append(starts[-1] + len(line) + 1)

    def offset(line: int, column: int) -> int:
        require(0 <= line < len(lines) and column >= 0, "Invalid .ilean position")
        encoded = lines[line].decode("utf-8").encode("utf-16-le")
        require(2 * column <= len(encoded), "Invalid .ilean UTF-16 column")
        return starts[line] + len(encoded[: 2 * column].decode("utf-16-le").encode("utf-8"))

    declarations = []
    for name, positions in payload["decls"].items():
        require(len(positions) == 8, "Invalid .ilean declaration range")
        first_line, first_column, last_line, last_column = positions[4:]
        start = offset(first_line, first_column)
        end = offset(last_line, last_column)
        prefix = source[starts[first_line] : start]
        # This cohort writes direct command keywords on the name's line.
        # The .ilean compiler record supplies the selection, and the original
        # byte prefix supplies the written keyword.
        keyword = re.search(rb"\b(def|theorem)[ \t]+$", prefix)
        if keyword is None or not prefix or prefix[:1].isspace():
            continue
        require(first_line == last_line and start < end, "Lean name selection is not a token")
        require(
            offset(*positions[:2]) <= start < end <= offset(*positions[2:4]),
            "Lean selection lies outside its declaration",
        )
        declarations.append(
            {
                "kind": BODY_KINDS[keyword[1].decode("ascii")],
                "name": source[start:end].decode("utf-8"),
                "name_span": [start, end],
                "compiler_name": name,
            }
        )
    declarations.sort(key=lambda row: row["name_span"])
    require(
        len({tuple(row["name_span"]) for row in declarations}) == len(declarations),
        "Duplicate .ilean name span",
    )
    return declarations, len(payload["decls"]) - len(declarations)


def verify_ilean_projection() -> None:
    # An astral character before a non-ASCII identifier distinguishes bytes,
    # code points and UTF-16 code units. The axiom is outside the body cohort.
    name = "\N{GREEK SMALL LETTER GAMMA}"
    raw = f"/- 🦀 -/ def {name} := 1\naxiom Outside : Nat\n".encode()
    payload = {
        "version": 5,
        "module": "Control",
        "decls": {name: [0, 9, 0, 19, 0, 13, 0, 14], "Outside": [1, 0, 1, 19, 1, 6, 1, 13]},
    }
    expected = [{"kind": "definition", "name": name, "name_span": [15, 17], "compiler_name": name}]
    require(ilean_declarations(payload, raw, "Control") == (expected, 1), "Wrong .ilean control")
    payload["decls"][name][5] = 4
    try:
        ilean_declarations(payload, raw, "Control")
    except UnicodeDecodeError:
        return
    raise ValueError("Accepted .ilean selection inside an astral character")


def declaration_candidate(lean: Path, root: Path, names: list[str]) -> list[dict]:
    process = invoke(lean, "--run", str(ADAPTER), "declaration-corpus", *names, cwd=root)
    require(
        process.returncode == 0 and not process.stderr, "Lean declaration candidate batch failed"
    )
    rows = [json.loads(line) for line in process.stdout.splitlines()]
    require([row["file"] for row in rows] == names, "Lean candidate file inventory changed")
    return rows


def verify_declaration_scope_controls(lean: Path, root: Path) -> None:
    # Pinned elaborator semantics: one frame per Name component, including sections.
    # Each tuple gives exact authored names and namespace labels, not compiler IDs.
    accepted = {
        "eof-namespace": ("namespace Open\ndef eof := 1\n", [("eof", ["Open"])]),
        "eof-section": ("namespace N\nsection s.t\ndef eof := 1\n", [("eof", ["N"])]),
        "qualified-end": (
            "namespace A\nnamespace B\ndef inner := 1\nend A.B\ndef outer := 2\n",
            [("inner", ["A", "B"]), ("outer", [])],
        ),
        "compound-namespace": (
            "namespace A.B.C\ndef deep := 1\nend C\ndef middle := 2\nend A.B\ndef outer := 3\n",
            [("deep", ["A.B.C"]), ("middle", ["A.B"]), ("outer", [])],
        ),
        "compound-section": (
            "namespace A.B\nsection s.t\ndef first := 1\nend t\ndef second := 2\n"
            "end s\nnamespace C\ndef third := 3\nend B.C\ndef fourth := 4\nend A\n",
            [("first", ["A.B"]), ("second", ["A.B"]), ("third", ["A.B", "C"]), ("fourth", ["A"])],
        ),
        "interleaved-qualified-end": (
            "namespace A\nsection S\nnamespace B.C\ndef inner := 1\nend S.B.C\ndef outer := 2\nend A\n",
            [("inner", ["A", "B.C"]), ("outer", ["A"])],
        ),
        "unnamed-section": (
            "namespace A\nsection\nnamespace B\ndef inner := 1\nend B\nend\ndef outer := 2\nend A\n",
            [("inner", ["A", "B"]), ("outer", ["A"])],
        ),
        "quoted-components": (
            "namespace «A.B».«C.D»\ndef \N{GREEK SMALL LETTER ALPHA} := 1\nend «C.D»\ndef \N{GREEK SMALL LETTER BETA} := 2\nend «A.B»\ndef \N{GREEK SMALL LETTER GAMMA} := 3\n",
            [
                ("\N{GREEK SMALL LETTER ALPHA}", ["«A.B».«C.D»"]),
                ("\N{GREEK SMALL LETTER BETA}", ["«A.B»"]),
                ("\N{GREEK SMALL LETTER GAMMA}", []),
            ],
        ),
        "quoted-prefix": (
            "namespace «Plain».«with.dot»\ndef inner := 1\nend «with.dot»\ndef outer := 2\nend Plain\n",
            [("inner", ["«Plain».«with.dot»"]), ("outer", ["«Plain»"])],
        ),
        "quoted-section": (
            "namespace A\nsection «s.t».u\ndef inner := 1\nend u\nend «s.t»\nend A\n",
            [("inner", ["A"])],
        ),
        "quoted-empty-section": ("section «»\ndef inner := 1\nend\n", [("inner", [])]),
        "zero-open-scopes": ("namespace A.B\nsection «s.t»\n", []),
    }
    rejected = {
        "unmatched-end": "def before := 1\nend\n",
        "unmatched-named-end": "def before := 1\nend A\n",
        "unnamed-end-of-named": "namespace A\ndef before := 1\nend\n",
        "wrong-end": "namespace A\ndef before := 1\nend B\n",
        "too-many-components": "namespace A\ndef before := 1\nend Z.A\n",
        "jump-unnamed": "namespace A\nsection\ndef before := 1\nend A\n",
        "wrong-qualified-end": "namespace A.B\ndef before := 1\nend A.C\n",
        "split-quoted-label": "namespace «A.B»\ndef before := 1\nend A.B\n",
        "joined-unquoted-label": "namespace A.B\ndef before := 1\nend «A.B»\n",
        "jump-named-section": "namespace A\nsection S\nnamespace B\ndef before := 1\nend A.B\n",
        "surplus-end": "namespace A.B\ndef before := 1\nend B\nend A\nend\n",
    }
    sources = {**{name: source for name, (source, _) in accepted.items()}, **rejected}
    for name, source in sources.items():
        filename = f"scope-{name}.lean"
        (root / filename).write_text(source, encoding="utf-8")
        compiled = invoke(lean, filename, cwd=root)
        require(
            (compiled.returncode == 0) == (name in accepted),
            f"Pinned Lean scope admission changed: {name}: {compiled.stdout!r} {compiled.stderr!r}",
        )
    rows = declaration_candidate(lean, root, [f"scope-{name}.lean" for name in sources])
    for name, row in zip(sources, rows, strict=True):
        if name in rejected:
            require(
                row["status"] == "unavailable" and row["declarations"] == [] and row["diagnostic"],
                f"Lean scope error published partial declarations: {name}",
            )
            continue
        source, declarations = accepted[name]
        raw = source.encode("utf-8")
        expected = []
        for written, namespace in declarations:
            token = written.encode("utf-8")
            start = raw.index(b"def " + token) + len(b"def ")
            expected.append(
                {
                    "kind": "definition",
                    "name": written,
                    "name_span": [start, start + len(token)],
                    "written_namespace": namespace,
                    "written_qualified_name": ".".join([*namespace, written]),
                }
            )
        require(
            row["status"] == "accepted"
            and row["bytes"] == len(raw)
            and row["declarations"] == expected,
            f"Lean scope projection changed: {name}: {row}",
        )


def verify_declaration_newline_controls(lean: Path, root: Path) -> None:
    # The compiler normalizes CRLF even inside quoted names. Expected written
    # facts still come from original bytes, independently of its UTF-16 ranges.
    unicode_source = (
        "/- 🦀 -/ namespace «\N{GREEK SMALL LETTER ALPHA}.😀».β\n"
        "def \N{GREEK SMALL LETTER GAMMA} : Nat := 1\n"
        "theorem «δ😀» : True := True.intro\n"
        "end β\ndef ε : Nat := 2\nend «\N{GREEK SMALL LETTER ALPHA}.😀»\n"
    )
    unicode_facts = [
        ("definition", "\N{GREEK SMALL LETTER GAMMA}", ["«\N{GREEK SMALL LETTER ALPHA}.😀».β"]),
        ("theorem", "«δ😀»", ["«\N{GREEK SMALL LETTER ALPHA}.😀».β"]),
        ("definition", "ε", ["«\N{GREEK SMALL LETTER ALPHA}.😀»"]),
    ]
    accepted = {
        "lf": (unicode_source, unicode_facts),
        "crlf": (unicode_source.replace("\n", "\r\n"), unicode_facts),
        "mixed": (unicode_source.replace("\n", "\r\n", 3), unicode_facts),
        "no-final-newline": (
            unicode_source.replace("\n", "\r\n").removesuffix("\r\n"),
            unicode_facts,
        ),
        "quoted-lf": ("def «a\nβ😀» : Nat := 1\n", [("definition", "«a\nβ😀»", [])]),
        "quoted-crlf": ("def «a\r\nβ😀» : Nat := 1\n", [("definition", "«a\r\nβ😀»", [])]),
        "quoted-partial-scope": (
            "namespace «A\r\nβ😀».C\ndef inner : Nat := 1\nend C\ndef after : Nat := 2\n"
            "end «A\nβ😀»\ndef outside : Nat := 3\n",
            [
                ("definition", "inner", ["«A\r\nβ😀».C"]),
                ("definition", "after", ["«A\r\nβ😀»"]),
                ("definition", "outside", []),
            ],
        ),
        "lone-cr-data": (
            '/- \N{GREEK SMALL LETTER ALPHA}\r😀 -/ def «a\rβ» : Nat := 1\n-- \N{GREEK SMALL LETTER ALPHA}\r😀\ndef text : String := "\N{GREEK SMALL LETTER ALPHA}\r😀"\n',
            [("definition", "«a\rβ»", []), ("definition", "text", [])],
        ),
        "zero": ("namespace A\r\nsection\r\n", []),
    }
    rejected = {
        "lone-cr-whitespace": b"def before := 1\rdef after : Nat := 2\n",
        "bom-lf": b"\xef\xbb\xbfdef before := 1\n",
        "bom-crlf": b"\xef\xbb\xbfdef before := 1\r\n",
        "malformed-tail": b"def before := 1\r\ndef broken := (\r\n",
        "different-lone-cr-scope": "namespace «A\rβ»\ndef before := 1\nend «A\nβ»\n".encode(),
        "invalid-utf8": b"def before := 1\r\n\xff",
    }
    sources = {**{name: source.encode() for name, (source, _) in accepted.items()}, **rejected}
    files = [f"Newline{index}.lean" for index in range(len(sources))]

    def offset(raw: bytes, line: int, column: int) -> int:
        lines = raw.split(b"\n")
        require(0 <= line < len(lines) and column >= 0, "Invalid newline metadata position")
        encoded = lines[line].decode().encode("utf-16-le")
        require(2 * column <= len(encoded), "Invalid newline metadata UTF-16 column")
        return sum(len(previous) + 1 for previous in lines[:line]) + len(
            encoded[: 2 * column].decode("utf-16-le").encode()
        )

    compiled_selections = {}
    for (name, raw), filename in zip(sources.items(), files, strict=True):
        (root / filename).write_bytes(raw)
        metadata = Path(filename).with_suffix(".ilean")
        compiled = invoke(lean, "-i", str(metadata), filename, cwd=root)
        require(
            (compiled.returncode == 0) == (name in accepted),
            f"Pinned Lean newline admission changed: {name}: {compiled.stdout!r} {compiled.stderr!r}",
        )
        if name in rejected:
            require(not (root / metadata).exists(), f"Rejected Lean source wrote metadata: {name}")
            continue
        payload = json.loads((root / metadata).read_bytes())
        require(
            payload["version"] == 5 and payload["module"] == Path(filename).stem,
            "Wrong Lean newline metadata identity",
        )

        selections = []
        for positions in payload["decls"].values():
            require(len(positions) == 8, "Invalid newline metadata range")
            start, finish = offset(raw, *positions[4:6]), offset(raw, *positions[6:8])
            require(0 <= start < finish <= len(raw), "Newline selection outside original")
            selections.append((raw[start:finish].decode(), [start, finish]))
        compiled_selections[name] = sorted(selections, key=lambda row: row[1])
    rows = declaration_candidate(lean, root, files)
    for (name, raw), row in zip(sources.items(), rows, strict=True):
        if name in rejected:
            require(
                row["status"] == "unavailable" and row["declarations"] == [] and row["diagnostic"],
                f"Lean newline refusal published partial declarations: {name}",
            )
            continue
        expected = []
        for kind, written, namespace in accepted[name][1]:
            keyword = b"def " if kind == "definition" else b"theorem "
            token = written.encode()
            start = raw.index(keyword + token) + len(keyword)
            expected.append(
                {
                    "kind": kind,
                    "name": written,
                    "name_span": [start, start + len(token)],
                    "written_namespace": namespace,
                    "written_qualified_name": ".".join([*namespace, written]),
                }
            )
        require(
            compiled_selections[name] == [(item["name"], item["name_span"]) for item in expected],
            f"Compiler original-byte newline selections differ: {name}",
        )
        require(
            row["status"] == "accepted"
            and row["bytes"] == len(raw)
            and row["declarations"] == expected,
            f"Lean candidate original-byte newline facts changed: {name}: {row}",
        )


def verify_declaration_position_controls(lean: Path, root: Path) -> None:
    # Exercise unreachable malformed parser positions without adding a public
    # oracle mode. The copied module can call its own private mapping helpers.
    mapping_samples = [
        "",
        "\n",
        "\r\n",
        "\r\r\n",
        "\r\n\r\n",
        "\n\r\n\r",
        "\N{GREEK SMALL LETTER ALPHA}😀\r\nβ\n",
        "«A\r\nB».C",
        "\N{GREEK SMALL LETTER ALPHA}" * 128 + "\r\n" + "😀" * 64,
        "x\r\n" * 128,
        "x\n" * 128,
    ]
    checks = r"""
#eval show IO Unit from do
  let source := declarationSource "α\r\n😀" (FileMap.ofString "α\n😀")
  let position := fun mapping byte =>
    match mapping >>= (originalDeclarationPosition · ⟨byte⟩) with
    | .ok mapped => toJson mapped.byteIdx
    | .error _ => Json.null
  let slice := fun mapping first last =>
    match mapping >>= (originalDeclarationSlice · ⟨first⟩ ⟨last⟩) with
    | .ok (text, start, finish) => Json.mkObj [
        ("text", toJson text), ("span", toJson #[start, finish])]
    | .error _ => Json.null
  let truncated := declarationSource "α" (FileMap.ofString "α\n😀")
  let changed := declarationSource "β\r\n😀" (FileMap.ofString "α\n😀")
  let empty := declarationSource "" (FileMap.ofString "")
  let badMap := declarationSource "α\r\n😀"
    { source := "α\n😀", positions := #[0, ⟨2⟩, ⟨7⟩] }
  let missingLine := declarationSource "α\r\n😀"
    { source := "α\n😀", positions := #[0, ⟨7⟩] }
  let extraLine := declarationSource "α\r\n😀"
    { source := "α\n😀", positions := #[0, ⟨3⟩, ⟨7⟩, ⟨7⟩] }
  let samples : Array String := MAPPING_SAMPLES
  let mut valid := 0
  let mut invalid := 0
  for original in samples do
    let normalized := FileMap.ofString original.crlfToLf
    let originalMap := FileMap.ofString original
    let .ok mapping := declarationSource original normalized
      | throw (IO.userError "canonical mapping refused")
    for byte in [:normalized.source.utf8ByteSize + 2] do
      let pos : String.Pos.Raw := ⟨byte⟩
      if String.Pos.Raw.isValid normalized.source pos then
        let logical := normalized.toPosition pos
        let expected := originalMap.ofPosition logical
        unless originalMap.toPosition expected == logical do
          throw (IO.userError "reference mapping did not round trip")
        match originalDeclarationPosition mapping pos with
        | .ok mapped =>
          unless mapped == expected do
            throw (IO.userError "indexed mapping differs from FileMap bridge")
        | .error _ => throw (IO.userError "indexed mapping refused valid boundary")
        valid := valid + 1
      else
        match originalDeclarationPosition mapping pos with
        | .error _ => pure ()
        | .ok _ => throw (IO.userError "indexed mapping admitted invalid UTF-8 boundary")
        invalid := invalid + 1
  IO.println (Json.mkObj [
    ("equivalence_valid", toJson valid), ("equivalence_invalid", toJson invalid),
    ("positions", toJson ((List.range 9).map (position source))),
    ("slices", toJson [
      slice source 0 2, slice source 2 3, slice source 3 7, slice source 0 7,
      slice source 0 0, slice source 3 2, slice source 1 2, slice source 3 8, slice source 3 4]),
    ("clamped", position truncated 3),
    ("changed", slice changed 0 2),
    ("empty_eof", position empty 0),
    ("bad_map", position badMap 0),
    ("missing_line", position missingLine 0),
    ("extra_line", position extraLine 0)]).compress
"""  # noqa: RUF001 -- Intentional Unicode byte-boundary controls.
    checks = checks.replace(
        "MAPPING_SAMPLES",
        "#["
        + ", ".join(json.dumps(sample, ensure_ascii=False) for sample in mapping_samples)
        + "]",
    )
    normalized_samples = [sample.replace("\r\n", "\n") for sample in mapping_samples]
    valid_boundaries = sum(len(sample) + 1 for sample in normalized_samples)
    invalid_boundaries = sum(
        len(sample.encode("utf-8")) - len(sample) + 1 for sample in normalized_samples
    )
    adapter = root / "PositionControls.lean"
    adapter.write_text(ADAPTER.read_text() + checks)
    completed = invoke(lean, str(adapter), cwd=root)
    require(
        completed.returncode == 0 and not completed.stderr,
        f"Lean position controls failed: {completed.stdout!r} {completed.stderr!r}",
    )
    require(
        json.loads(completed.stdout)
        == {
            "equivalence_valid": valid_boundaries,
            "equivalence_invalid": invalid_boundaries,
            "positions": [0, None, 2, 4, None, None, None, 8, None],
            "slices": [
                {"text": "\N{GREEK SMALL LETTER ALPHA}", "span": [0, 2]},
                {"text": "\r\n", "span": [2, 4]},
                {"text": "😀", "span": [4, 8]},
                {"text": "\N{GREEK SMALL LETTER ALPHA}\r\n😀", "span": [0, 8]},
                *[None] * 5,
            ],
            "clamped": None,
            "changed": None,
            "empty_eof": 0,
            "bad_map": None,
            "missing_line": None,
            "extra_line": None,
        },
        "Lean mapping accepted invalid positions or changed original byte slices",
    )


def verify_declaration_candidate_controls(lean: Path) -> None:
    name = "\N{GREEK SMALL LETTER ALPHA}"
    sources = {
        "unicode.lean": f"namespace X\n\ndef {name} : Nat := 1\n\nend X\n".encode(),
        "malformed.lean": b"def before : Nat := 1\ndef broken := (\n",
        "bad-utf8.lean": b"\xff",
        "zero.lean": b"open Nat\n",
    }
    with tempfile.TemporaryDirectory(prefix="lean-declaration-control-") as scratch:
        root = Path(scratch)
        for filename, raw in sources.items():
            (root / filename).write_bytes(raw)
        positive, malformed, invalid_utf8, zero = declaration_candidate(lean, root, list(sources))
        verify_declaration_scope_controls(lean, root)
        verify_declaration_newline_controls(lean, root)
        verify_declaration_position_controls(lean, root)
    token = name.encode()
    start = sources["unicode.lean"].index(token)
    require(
        positive["status"] == "accepted"
        and positive["declarations"]
        == [
            {
                "kind": "definition",
                "name": name,
                "name_span": [start, start + len(token)],
                "written_namespace": ["X"],
                "written_qualified_name": f"X.{name}",
            }
        ],
        "Lean candidate changed a multibyte declaration or owner",
    )
    require(
        all(
            row["status"] == "unavailable" and row["declarations"] == [] and row["diagnostic"]
            for row in (malformed, invalid_utf8)
        ),
        "Lean candidate published a prefix of an unavailable file",
    )
    require(zero["status"] == "accepted" and zero["declarations"] == [], "Lean zero file lost")


def verify_body_corpus(
    source_root: Path, ilean_root: Path, report: Path, lean: Path | None
) -> None:
    verify_ilean_projection()
    manifest = json.loads(FIXTURE.with_name("body-corpus.json").read_text(encoding="utf-8"))
    require(
        manifest["schema"] == 1
        and manifest["lean_version"] == "4.36.0"
        and manifest["lean_commit"] == "611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9"
        and manifest["supported_kinds"] == list(BODY_KINDS.values()),
        "Lean body corpus pin changed",
    )
    cases = manifest["files"]
    paths = [case["file"] for case in cases]
    require(len(paths) == 4 and paths == sorted(set(paths)), "Lean body corpus inventory changed")
    results = []
    comparisons = Counter()
    for case in cases:
        name = case["file"]
        raw = (source_root / name).read_bytes()
        require(
            len(raw) == case["bytes"] and hashlib.sha256(raw).hexdigest() == case["sha256"],
            f"Lean body source changed: {name}",
        )
        module_path = Path(name).with_suffix("")
        module = ".".join(module_path.parts)
        compiled = (ilean_root / module_path.with_suffix(".ilean")).read_bytes()
        expected, outside = ilean_declarations(json.loads(compiled), raw, module)
        by_kind = Counter(row["kind"] for row in expected)
        require(by_kind == case["compiler_by_kind"], f"Lean body denominator changed: {name}")
        kind, witness_name, symbol, written_scope = case["witness"]
        require(
            any(
                (row["kind"], row["name"], row["compiler_name"]) == (kind, witness_name, symbol)
                for row in expected
            ),
            f"Missing compiled Lean body witness: {name}",
        )
        comparisons.update(by_kind)
        current = {
            "file": name,
            "bytes": len(raw),
            "source_sha256": case["sha256"],
            "ilean_sha256": hashlib.sha256(compiled).hexdigest(),
            "compiler_by_kind": dict(by_kind),
            "compiler_outside_projection": outside,
            "compiler_declarations": expected,
            "status": "metadata_checked",
        }
        if lean is not None:
            try:
                observed = body_syntax(native(lean, "module", name, raw), raw)
            except (ValueError, subprocess.TimeoutExpired) as error:
                current.update(status="native_refused", diagnostic=str(error))
            else:
                comparable = [
                    {key: value for key, value in row.items() if key != "written_namespace"}
                    for row in observed
                ]
                has_scope = any(
                    row["compiler_name"] == symbol and row["written_namespace"] == written_scope
                    for row in observed
                )
                current.update(
                    status="exact" if comparable == expected and has_scope else "mismatch",
                    syntax_declarations=observed,
                )
        results.append(current)
    require(
        set(comparisons) == set(BODY_KINDS.values()), "Lean body corpus has an empty supported kind"
    )
    summary = {
        "schema": 1,
        "lean_version": manifest["lean_version"],
        "lean_commit": manifest["lean_commit"],
        "files": len(results),
        "bytes": sum(row["bytes"] for row in results),
        "compiler_by_kind": dict(comparisons),
        "syntax_status": dict(Counter(row["status"] for row in results)),
        "unmeasured": BODY_UNMEASURED,
    }
    if lean is not None:
        verify_declaration_candidate_controls(lean)
        candidate = declaration_candidate(lean, source_root, paths)
        for row, projection in zip(results, candidate, strict=True):
            expected = (
                [
                    {
                        ("written_qualified_name" if key == "compiler_name" else key): value
                        for key, value in record.items()
                    }
                    for record in row["syntax_declarations"]
                ]
                if row["status"] == "exact"
                else None
            )
            exact = (
                projection["status"] == "accepted"
                and projection["bytes"] == row["bytes"]
                and projection["declarations"] == expected
            )
            row["native_declaration_candidate"] = projection
            row["candidate_exact"] = exact
        summary["candidate_exact_files"] = sum(row["candidate_exact"] for row in results)
        summary["candidate_exact_records"] = sum(
            len(row["native_declaration_candidate"]["declarations"])
            for row in results
            if row["candidate_exact"]
        )
    report.parent.mkdir(parents=True, exist_ok=True)
    report.write_text(
        json.dumps({"summary": summary, "files": results}, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps(summary, sort_keys=True), flush=True)
    if lean is not None:
        differing_files = [row["file"] for row in results if row["status"] != "exact"]
        require(
            not differing_files,
            f"Native Lean body declaration comparison differs: {differing_files}",
        )
        require(
            summary["candidate_exact_files"] == len(results),
            "Lean native declaration candidate disagrees with the pinned reference",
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
            case ["import", a, b, c, d, public, meta, all_] if (
                current is not None and "stop" not in current
            ):
                flags = (public, meta, all_)
                require(all(flag in {"true", "false"} for flag in flags), f"Invalid import: {row}")
                current["imports"].append(
                    ((int(a), int(b), int(c), int(d)), tuple(flag == "true" for flag in flags))
                )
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
    expected_rows = list(import_occurrences(native["header"], source))
    expected = {(*identifier, *command): flags for _, identifier, command, flags in expected_rows}
    require(len(expected) == len(expected_rows), f"Duplicate native span: {name}")
    actual = dict(scan["imports"])
    require(len(actual) == len(scan["imports"]), f"Duplicate scanner span: {name}")
    for start, end, command_start, command_end in actual:
        require(0 <= command_start <= start < end <= command_end <= position, f"Bad range: {name}")
    missing = sorted(expected.keys() - actual.keys())
    false = sorted(actual.keys() - expected.keys())
    common = sorted(expected.keys() & actual.keys())
    flag_disagreements = [
        {
            "spans": key,
            "native": dict(zip(IMPORT_FLAGS, expected[key], strict=True)),
            "scanner": dict(zip(IMPORT_FLAGS, actual[key], strict=True)),
        }
        for key in common
        if actual[key] != expected[key]
    ]
    unexpected_missing = [row for row in missing if row[3] <= unverified]
    if false or unexpected_missing or flag_disagreements:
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
        "matched": len(common) - len(flag_disagreements),
        "matched_names_and_spans": len(common),
        "native_written_flags": {
            flag: sum(flags[index] for flags in expected.values())
            for index, flag in enumerate(IMPORT_FLAGS)
        },
        "missing": missing,
        "false": false,
        "flag_disagreements": flag_disagreements,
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
                {"type": "atom", "text": "import", "span": [start, start + 6]},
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
        "imports": [(first, (False, False, False))],
    }
    partial = compare_header(native, scan, source)
    require(partial["status"] == "partial_header", "Mistook pending line for a complete import")
    require(partial["missing"] == [second], "Lost the pending import from the denominator")
    earlier = compare_header(native, {**scan, "imports": []}, source)
    require(earlier["status"] == "mismatch", "Missed an omission on a confirmed line")
    shifted = compare_header(native, {**scan, "imports": [((8, 12, 0, 12), (False,) * 3)]}, source)
    require(shifted["status"] == "mismatch", "Accepted an incorrect import span")
    for index, flag in enumerate(IMPORT_FLAGS):
        changed_flags = tuple(i == index for i in range(len(IMPORT_FLAGS)))
        changed = compare_header(native, {**scan, "imports": [(first, changed_flags)]}, source)
        require(
            changed["status"] == "mismatch"
            and changed["matched_names_and_spans"] == 1
            and changed["matched"] == 0
            and len(changed["flag_disagreements"]) == 1,
            f"Accepted an incorrect written {flag} modifier at an exact span",
        )


def pinned_header_sources(root: Path) -> dict[str, bytes]:
    names = sorted(path.relative_to(root).as_posix() for path in (root / CORPUS).rglob("*.lean"))
    sources = {name: (root / name).read_bytes() for name in names}
    require(len(names) == 508, "Pinned Init/Data file count changed")
    require(sum(map(len, sources.values())) == 7_043_301, "Pinned Init/Data byte count changed")
    digest = hashlib.sha256()
    for name, source in sources.items():
        digest.update(name.encode("utf-8") + b"\0" + hashlib.sha256(source).digest())
    require(digest.hexdigest() == CORPUS_DIGEST, "Pinned Init/Data source bytes changed")
    return sources


def verify_header_corpus(
    lean: Path, work: Path, source_commit: str, *, require_exact: bool
) -> None:
    work.mkdir(parents=True, exist_ok=True)
    replay = work / "lean-corpus-scanner.tsv"
    report = work / "lean-corpus-report.json"
    replay.unlink(missing_ok=True)
    report.unlink(missing_ok=True)
    root = release_source_root(lean)
    sources = pinned_header_sources(root)
    names = list(sources)
    source_bytes = sum(map(len, sources.values()))
    manifest = work / "lean-corpus-manifest.txt"
    manifest.write_text("\n".join(names) + "\n", encoding="utf-8")
    env = {
        **os.environ,
        "FDU_LEAN_CORPUS_ROOT": str(root),
        "FDU_LEAN_CORPUS_MANIFEST": str(manifest),
        "FDU_LEAN_CORPUS_OUTPUT": str(replay),
    }
    env.pop("FDU_LEAN_BENCHMARK_SINGLE_SCHEDULE", None)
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
        "scope": f"{CORPUS} import names, command spans and written flags; module bodies unverified",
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
        "matched_names_and_spans": sum(row.get("matched_names_and_spans", 0) for row in results),
        "native_written_flags": {
            flag: sum(row.get("native_written_flags", {}).get(flag, 0) for row in results)
            for flag in IMPORT_FLAGS
        },
        "flag_disagreements": sum(len(row.get("flag_disagreements", [])) for row in results),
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
        require(
            summary["native_imports"] == summary["matched"] == CORPUS_IMPORTS,
            "Pinned Lean import denominator changed",
        )
        require(all(summary["native_written_flags"].values()), "Unmeasured written import flag")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--lean", type=Path, help="Already provisioned v4.36.0 executable")
    mode.add_argument(
        "--check-fixtures", action="store_true", help="Source preflight only; no Lean"
    )
    mode.add_argument(
        "--check-body-ilean",
        nargs=3,
        type=Path,
        metavar=("SOURCE_ROOT", "ILEAN_ROOT", "REPORT"),
        help="Read pinned source and compiler metadata without running Lean",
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
    parser.add_argument(
        "--body-corpus-report", type=Path, help="Compare the pinned whole-file body corpus"
    )
    args = parser.parse_args()
    if args.body_corpus_report is not None and args.lean is None:
        parser.error("--body-corpus-report requires --lean")
    if args.check_body_ilean is not None:
        verify_body_corpus(*args.check_body_ilean, lean=None)
        return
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
    written = FIXTURE.with_name("WrittenImportFlags.lean")
    written_source = written.read_bytes()
    written_header = native(lean, "header", written.name, written_source)
    require(
        [
            (name, flags)
            for name, _, _, flags in import_occurrences(written_header["header"], written_source)
        ]
        == [
            ("Demo.Private", (False, False, True)),
            ("Demo.Runtime", (False, True, False)),
            ("Demo.More", (False, True, True)),
            ("Demo.Public", (True, True, False)),
            ("Demo.Sort.Basic", (True, False, False)),
            ("Demo.Sort", (False, False, False)),
        ],
        "Written Lean import fixture disagrees with native modifier atoms",
    )
    require(
        [
            flags
            for _, _, _, flags in import_occurrences(qualified_header["header"], qualified_source)
        ]
        == [(False, False, False), (True, False, False), (False, True, True)],
        "Qualified keyword roots changed native import modifiers",
    )
    print("Matched all six valid combinations of written Lean import modifiers")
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
        b"module\npublic import all Demo.Core\n",
        b"module\npublic meta import all Demo.Core\n",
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
    if args.body_corpus_report is not None:
        source_root = release_source_root(lean)
        verify_body_corpus(
            source_root, source_root.parent.parent / "lib" / "lean", args.body_corpus_report, lean
        )
    if args.corpus_work_dir is not None:
        verify_header_corpus(
            lean,
            args.corpus_work_dir.resolve(),
            fixture["lean_commit"],
            require_exact=args.require_exact_headers,
        )


if __name__ == "__main__":
    main()
